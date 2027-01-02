//! **What the animals look like this tick, for the renderer (WO28's `fv-draw`).** View only:
//! everything here copies out of the sim and nothing flows back.
//!
//! Each animal becomes one [`fv_draw::Figure`]. Roe, hare and fox come posed: their joints are
//! fv-draw's gaits on each species' measured body ([`build`], `standin::pose_built`), so they
//! stand at their real heights; give the renderer their limb thickness with [`radii`]. A caller
//! that moves a figure or changes its phase between ticks poses it again with [`joints`]. The
//! great tit comes without joints: the renderer poses it from where it stands, which way it
//! faces, its size, a [`Hint`] of what it is doing and its gait phase. Carcasses become dead
//! figures, lying.
//!
//! Frames: the sim's positions are centimetres on a flat 2D valley with a height per 8 m tile
//! (`Tile::z`, cm above the valley floor). Figures are in world cells (10 cm), z up, with the
//! ground between tile centres interpolated by [`ground_cm`] (a renderer drawing the valley's
//! ground should use the same function, so feet meet it).

use crate::body::{Animal, Food, Intent};
use crate::coat::coat;
use crate::sim::{Sim, EPOCH};
use crate::species::{Plan, ALL, FOX_I, HARE_I, ROE_I};
#[cfg(test)]
use crate::species::TIT_I;
use crate::units::*;
use crate::world::{degree_days, Carcass, Valley, CARCASS_ADD};
use fv_draw::standin::{pose_built, Ground, QuadBuild};
use fv_draw::{Figure, Hint, Shape};

/// Centimetres per world cell.
pub const CELL_CM: f32 = 10.0;
/// Figure ids: animals keep their id; carcasses are offset so the two never meet.
pub const CARCASS_ID: u64 = 1 << 32;
/// Above this ground speed (cm per tick) a bird is drawn flying, not hopping: 2 m/s.
pub const BIRD_FLY_CM: i32 = 3_000;
/// A bird in flight is drawn this high above the ground (cm), its own height picked from its id
/// so it holds a steady height from tick to tick: great tits fly low between bushes and trees.
pub const FLY_CM: std::ops::RangeInclusive<u32> = 150..=600;


/// Its measured body (world cells, 10 cm) for `fv_draw::standin::pose_built` (`fv_kinds::Skeleton`); `None` for a bird (fv-draw's is posed as it is).
pub fn build(sp: u8) -> Option<QuadBuild> {
    let (b, c) = (ALL.get(sp as usize)?.look.skeleton?, |mm: i32| mm as f32 / 100.0);
    Some(QuadBuild {
        shoulder_z: c(b.shoulder), hip_z: c(b.hip), half: c(b.half), fore: b.fore.map(c), hind: b.hind.map(c), top_drop: c(b.top_drop), top_side: c(b.top_side),
        neck: c(b.neck), neck_fwd: c(b.neck_fwd_pc), neck_up: c(b.neck_up_pc), head: c(b.head), tail: c(b.tail), lie_z: c(b.lying),
    })
}
/// An adult's length in cells, the figure's `size` (`fv_kinds::Look::length_mm`).
pub fn adult_size(sp: u8) -> f32 { ALL[sp as usize].look.length_mm as f32 / 100.0 }


/// The limb and body thickness (cells) for a figure of species `sp` posed with [`build`] at growth `k` (1 = adult, see [`growth`]), for the
/// renderer's `set_figure_radii` under the figure's id: each bone's (top, bottom), in `fv_draw::Plan::Quadruped`'s bone order. `None` for a
/// bird: fv-draw's shares.
pub fn radii(sp: u8, k: f32) -> Option<Vec<(f32, f32)>> {
    let b = ALL.get(sp as usize)?.look.skeleton?;
    let bones = b.body_r.into_iter().chain(b.neck_r).chain([b.head_r]).chain(b.tail_r).chain(b.fore_r).chain(b.fore_r).chain(b.hind_r).chain(b.hind_r);
    Some(bones.map(|(a, b)| (a as f32 / 100.0 * k, b as f32 / 100.0 * k)).collect())
}

/// How grown a figure of species `sp` is: its `size` over an adult's (1 = adult; a young animal or
/// a part-eaten carcass is smaller), the share every length of its [`build`] is scaled by.
pub fn growth(sp: u8, f: &Figure) -> f32 {
    (f.size / adult_size(sp)).clamp(0.05, 1.5)
}

/// A figure's joints as species `sp`: fv-draw's pose for its hint and phase on the species'
/// measured body ([`build`], scaled by [`growth`]), at its `at` and facing, feet on `ground(x, y)`
/// (cells). Empty for a species with no build (the renderer poses it itself).
pub fn joints(sp: u8, f: &Figure, ground: Ground) -> Vec<[f32; 3]> {
    let Some(b) = build(sp) else { return Vec::new() };
    if f.plan != fv_draw::Plan::Quadruped { return Vec::new() }
    let heading = if f.facing == [0.0, 0.0] { 0.0 } else { f.facing[1].atan2(f.facing[0]) };
    pose_built(f.plan, f.at, heading, f.size, f.hint, f.phase as f32 / 256.0, &f.shape, &b.scaled(growth(sp, f)), ground)
}

/// The ground height (cm) at any point: tile heights at tile centres, bilinear between them.
pub fn ground_cm(v: &Valley, x: f32, y: f32) -> f32 {
    let t = TILE_CM as f32;
    let (fx, fy) = (x / t - 0.5, y / t - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (ax, ay) = (fx - x0, fy - y0);
    let z = |tx: f32, ty: f32| {
        let (tx, ty) = ((tx as i32).clamp(0, v.w - 1), (ty as i32).clamp(0, v.h - 1));
        v.tiles[v.idx(tx, ty)].z as f32
    };
    let a = z(x0, y0) * (1.0 - ax) + z(x0 + 1.0, y0) * ax;
    let b = z(x0, y0 + 1.0) * (1.0 - ax) + z(x0 + 1.0, y0 + 1.0) * ax;
    a * (1.0 - ay) + b * ay
}

/// Where a point of the valley is, in world cells, on the ground.
pub fn at_cells(v: &Valley, x: i32, y: i32) -> [f32; 3] {
    [x as f32 / CELL_CM, y as f32 / CELL_CM, ground_cm(v, x as f32, y as f32) / CELL_CM]
}

/// What the measured body ([`build`]) leaves to fv-draw, as shares of its usual body of the plan (100): `fv_kinds::Look::shape`, without a
/// buck's antlers ([`roe_antlers`]: 100 span 0.2 of the length). Ears: 0.08 of the length is usual; a long-eared, plain-tailed body sits on its
/// haunches at rest. Leg, neck and tail lengths are the build's, so `legs` and `neck` stay 100 for the four-legged. Thickness is [`radii`]'s.
pub fn shape(sp: u8) -> Shape {
    let Some(k) = ALL.get(sp as usize) else { return Shape::default() };
    let s = k.look.shape;
    Shape { legs: s.legs, neck: s.neck, tail: s.tail, ears: s.ears, antlers: 0, girth: s.girth, bushy_tail: s.bushy_tail }
}

/// A roe buck's antler spread (0 = none) on a day of the year (0 = 1 January). Roe cast in
/// November–December (older bucks first), regrow in velvet over winter and have cleaned them by
/// April–May; hard antlers through the July–August rut (British Deer Society, "Deer antler
/// cycles"; wildlifeonline.me.uk, "Antler development summary"). So: none from mid-November
/// (day 320) to 1 December (335), growing from there to full by mid-April (day 105), full until
/// mid-November. Roe antlers stand ~20–25 cm on a 1.1 m body → 100 (see [`shape`]); a yearling's
/// (under two years) are short spikes, 50.
pub fn roe_antlers(doy: u32, age_d: u32) -> u8 {
    const CAST: u32 = 320;
    const REGROW: u32 = 335;
    const CLEAN: u32 = 105;
    let doy = doy % YEAR_D;
    let grown = if (CLEAN..CAST).contains(&doy) { 1.0 } else if (CAST..REGROW).contains(&doy) { 0.0 } else {
        // In velvet: days since regrowth began, over the days it takes.
        ((doy + YEAR_D - REGROW) % YEAR_D) as f32 / (CLEAN + YEAR_D - REGROW) as f32
    };
    let full = if age_d < 2 * YEAR_D { 50.0 } else { 100.0 };
    (full * grown).round() as u8
}

fn plan(sp: u8) -> fv_draw::Plan {
    match ALL[sp as usize].body.plan { Plan::Quadruped => fv_draw::Plan::Quadruped, Plan::Bird => fv_draw::Plan::Bird }
}

/// Body length in cells, scaled for a juvenile by the cube root of its lean share (length goes
/// as mass^⅓), never below a newborn's.
fn size_cells(sp: u8, lean: i64) -> f32 {
    let s = &ALL[sp as usize];
    let share = (lean.max(s.family.born_lean_mg) as f32 / s.body.lean_mg as f32).min(1.0);
    adult_size(sp) * share.cbrt()
}

/// Which way the animal looks: toward where it is going, away from what it flees, at what it
/// chases. `None` when it has nowhere to go (resting, alert, arrived): keep the last facing
/// ([`carry_facing`]), or use its `heading` if a caller sets one.
fn facing_of(sim: &Sim, a: &Animal) -> Option<[f32; 2]> {
    let (dx, dy) = match a.intent {
        Intent::Walk { x, y } | Intent::Forage { x, y, .. } => (x - a.x, y - a.y),
        Intent::Flee { from_x, from_y, .. } => (a.x - from_x, a.y - from_y),
        Intent::Chase { target } => {
            let j = sim.index_of(target)?;
            (sim.animals[j].x - a.x, sim.animals[j].y - a.y)
        }
        Intent::Rest | Intent::Sleep | Intent::Alert => return None,
    };
    let n = ((dx as f32).powi(2) + (dy as f32).powi(2)).sqrt();
    (n >= 1.0).then(|| [dx as f32 / n, dy as f32 / n])
}

/// A stable facing for a body with no direction yet: its `heading` (milliradians) if set, else
/// one picked from its id.
fn rest_facing(a: &Animal) -> [f32; 2] {
    let r = if a.heading != 0 { a.heading as f32 / 1000.0 } else { (a.id.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_536.0 * std::f32::consts::TAU };
    [r.cos(), r.sin()]
}

/// What the body is doing, as a drawing hint. Birds: flying above [`BIRD_FLY_CM`] a tick (or
/// fleeing or chasing), hopping when they move slower on the ground.
pub fn hint(a: &Animal) -> Hint {
    let bird = a.species().body.plan == Plan::Bird;
    if bird && a.moved > BIRD_FLY_CM { return Hint::Fly; }
    match a.intent {
        Intent::Sleep => Hint::Sleep,
        Intent::Rest => Hint::Rest,
        Intent::Alert => Hint::Alert,
        Intent::Forage { food: Food::Carcass(_), .. } => if a.moved > 0 && !bird { Hint::Walk } else { Hint::Eat },
        // Hunting rabbits: creeping low while it moves, still and watching when it stops. (Rabbits are
        // counted, not drawn, so there is none to be seen in front of it.)
        Intent::Forage { food: Food::Rabbits, .. } => if a.moved > 50 { Hint::Stalk } else { Hint::Stand },
        // Grazing is head-down in place; a forager moving more than half a metre this tick is
        // walking between bites.
        Intent::Forage { .. } => if bird && a.moved > 0 { Hint::Hop } else if a.moved > 50 { Hint::Walk } else { Hint::Graze },
        Intent::Walk { .. } => if a.moved == 0 { Hint::Stand } else if bird { Hint::Hop } else { Hint::Walk },
        Intent::Flee { .. } => if bird { Hint::Fly } else { Hint::Flee },
        Intent::Chase { .. } => if bird { Hint::Fly } else { Hint::Run },
    }
}

/// How high (cm) above the ground a bird with this id flies: in [`FLY_CM`], fixed per bird.
pub fn fly_cm(id: u32) -> f32 {
    let r = (id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40;
    (*FLY_CM.start() + (r % (*FLY_CM.end() - *FLY_CM.start() + 1) as u64) as u32) as f32
}

/// A living animal's shape: its species' ([`shape`]), with antlers on a mature roe buck in season.
pub fn animal_shape(sim: &Sim, a: &Animal) -> Shape {
    let mut s = shape(a.sp);
    if a.sp == ROE_I && !a.female && a.mature(sim.tick) { s.antlers = roe_antlers(sim.doy(), a.age_d(sim.tick)); }
    s
}

/// The valley's ground in world cells, for [`joints`]: [`ground_cm`] at a point in cells.
pub fn ground_cells(v: &Valley) -> impl Fn(f32, f32) -> f32 + '_ {
    move |x, y| ground_cm(v, x * CELL_CM, y * CELL_CM) / CELL_CM
}

/// One figure for a living animal.
pub fn animal_figure(sim: &Sim, a: &Animal) -> Figure {
    let hint = hint(a);
    let mut at = at_cells(&sim.valley, a.x, a.y);
    if hint == Hint::Fly { at[2] += fly_cm(a.id) / CELL_CM; }
    let (colours, marks) = coat(a.sp, sim.doy(), a.age_d(sim.tick), a.id);
    let mut f = Figure {
        id: a.id as u64,
        plan: plan(a.sp),
        at,
        joints: Vec::new(),
        hint,
        phase: (a.phase >> 8) as u8,
        size: size_cells(a.sp, a.lean),
        colours,
        facing: facing_of(sim, a).unwrap_or_else(|| rest_facing(a)),
        dead: 0,
        over_its_body: false,
        shape: animal_shape(sim, a),
        marks,
        held: [in_mouth(a.load.total()), None],
    };
    f.joints = joints(a.sp, &f, &ground_cells(&sim.valley));
    f
}

/// The food an animal carries home (`Animal::load`, mg dry), in its mouth: as long as so much
/// meat is, at 28 % dry and a body's shape (2.2 times as long as a cube of it is wide) [U]. Its
/// colour is a small animal's brown-grey fur, paler than life to show at that size: the load is kept as lean
/// and fat, not as what it was.
fn in_mouth(load_mg: i64) -> Option<fv_draw::Held> {
    if load_mg <= 0 { return None }
    let cm3 = load_mg as f32 / 1000.0 / 0.28;
    Some(fv_draw::Held { size: 2.2 * cm3.cbrt() / CELL_CM, colour: PREY, shape: fv_draw::HeldShape::Lump })
}
const PREY: [u8; 3] = [150, 132, 112];

/// One dead figure for a carcass: lying down, as big as it was when it died, `dead` rising from 1
/// when fresh to 255 by the valley's own clock for it: the warmth since (degree-days, of the
/// [`CARCASS_ADD`] it lasts) or the soft tissue rotted or eaten, whichever is further on. So it goes
/// in weeks in summer and months in winter. It loses its coat; it doesn't become a smaller animal.
pub fn carcass_figure(sim: &Sim, c: &Carcass) -> Figure {
    let sp = drawn_as(c.species);
    let day_of = |t: u32| t.saturating_sub(EPOCH) / DAY;
    let warmth = 254 * degree_days(day_of(c.died), day_of(sim.tick)).min(CARCASS_ADD) / CARCASS_ADD;
    // What is left of the tissue it died with, and so the lean it had then.
    let (lean, soft) = (c.body.get(Sub::Lean), c.body.get(Sub::Lean) + c.body.get(Sub::Fat));
    let start = c.start.max(soft).max(1);
    let dead = 1 + warmth.max(254 * (start - soft) / start) as u8;
    let lean_then = if soft > 0 { (lean as i128 * start as i128 / soft as i128) as i64 } else { start };
    let r = (c.id.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_536.0 * std::f32::consts::TAU;
    // The coat, and a buck's antlers, it died with: by the day and its age then.
    let (doy, age_d) = (c.died.saturating_sub(EPOCH) / DAY % YEAR_D, c.died.saturating_sub(c.born) / DAY);
    let (colours, marks) = coat(sp, doy, age_d, c.animal);
    let mut shape = shape(sp);
    if sp == ROE_I && !c.female && age_d >= ALL[ROE_I as usize].family.mature_d { shape.antlers = roe_antlers(doy, age_d); }
    let mut f = Figure {
        id: CARCASS_ID | c.id as u64,
        plan: plan(sp),
        at: at_cells(&sim.valley, c.x, c.y),
        joints: Vec::new(),
        hint: Hint::Rest,
        phase: 0,
        size: size_cells(sp, lean_then),
        colours,
        facing: [r.cos(), r.sin()],
        dead,
        over_its_body: false,
        shape,
        marks,
        held: [None, None],
    };
    f.joints = joints(sp, &f, &ground_cells(&sim.valley));
    f
}

/// Every animal, then every carcass, as figures for this tick.
pub fn figures(sim: &Sim) -> Vec<Figure> {
    let mut v: Vec<Figure> = sim.animals.iter().map(|a| animal_figure(sim, a)).collect();
    v.extend(sim.valley.carcasses.iter().map(|c| carcass_figure(sim, c)));
    v
}

/// The species a carcass is drawn as: a dead rabbit as a hare of its own weight, which comes to 40 cm long.
fn drawn_as(species: u8) -> u8 { if species == crate::world::RABBIT_BODY { HARE_I } else { species } }

/// The species of the figure with this id in [`figures`] (an animal's or a carcass's), for
/// [`joints`] and [`radii`]; `None` if neither is in the valley now.
pub fn species_of(sim: &Sim, id: u64) -> Option<u8> {
    if id & CARCASS_ID != 0 {
        let cid = (id & !CARCASS_ID) as u32;
        sim.valley.carcasses.iter().find(|c| c.id == cid).map(|c| drawn_as(c.species))
    } else {
        sim.index_of(id as u32).map(|i| sim.animals[i].sp)
    }
}

/// Keep last tick's facing for bodies that have no direction this tick (resting, alert, arrived),
/// so they don't snap to a default when they stop. `prev` and `now` are [`figures`] outputs.
pub fn carry_facing(sim: &Sim, prev: &[Figure], now: &mut [Figure]) {
    for (f, a) in now.iter_mut().zip(&sim.animals) {
        if facing_of(sim, a).is_some() { continue; }
        if let Some(p) = prev.iter().find(|p| p.id == f.id) { f.facing = p.facing; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fv_draw::Mark;
    use crate::drivers::Grazer;

    /// A fox carrying food home has it in its mouth, longer the more of it there is, and doesn't
    /// pounce with it there.
    #[test]
    fn food_carried_home_is_in_its_mouth() {
        let mut s = Sim::new(3, 10, 8);
        s.place(FOX_I, true, 500, 4_000, 3_000);
        s.animals[0].intent = Intent::Forage { x: 4_100, y: 3_000, food: Food::Voles };
        assert!(figures(&s)[0].held == [None, None] && mousers(&s).len() == 1);
        let long = |s: &mut Sim, mg: i64| { s.animals[0].load = crate::units::Mass::of(Sub::Lean, mg); figures(s)[0].held[0].unwrap().size };
        // A vole (7.5 g dry) and the most a fox takes (100 g).
        let (vole, most) = (long(&mut s, 7_500), long(&mut s, 100_000));
        assert!((0.5..0.8).contains(&vole) && (1.3..1.8).contains(&most), "{vole} {most}");
        assert!(mousers(&s).is_empty());
    }

    #[test]
    fn one_figure_per_animal_and_carcass() {
        let mut s = Sim::new(3, 10, 8);
        s.place(ROE_I, true, 2_000, 4_000, 3_000);
        s.place(HARE_I, false, 10, 4_200, 3_000);
        s.place(TIT_I, true, 500, 4_400, 3_000);
        s.close_books();
        s.kill(0, crate::sim::Cause::Age, &mut Grazer);
        let f = figures(&s);
        assert_eq!(f.len(), 3);
        let leveret = &f[0];
        assert!(leveret.size < adult_size(HARE_I) * 0.5, "a 10-day leveret is small: {}", leveret.size);
        let roe = &f[2];
        assert!(roe.dead > 0 && roe.id & CARCASS_ID != 0);
        assert!((roe.size - 11.5).abs() < 0.5, "{}", roe.size);
        for g in &f { assert!((g.facing[0].hypot(g.facing[1]) - 1.0).abs() < 1e-4); }
        // On the ground: z is the interpolated tile height.
        assert!((f[1].at[2] * CELL_CM - ground_cm(&s.valley, 4_400.0, 3_000.0)).abs() < 1e-3);
        // Markings and shape travel with the figure, the carcass's too.
        assert!(f[1].marks.iter().any(|m| m.0 == Mark::Breast) && f[1].shape.ears == 0);
        assert!(roe.marks.iter().any(|m| m.0 == Mark::Rump) && roe.shape.ears > 100);
        // Four-legged figures come posed (the carcass too, lying); the tit doesn't.
        assert_eq!(roe.joints.len(), fv_draw::Plan::Quadruped.joints());
        assert_eq!(leveret.joints.len(), fv_draw::Plan::Quadruped.joints());
        assert!(f[1].joints.is_empty());
        assert_eq!((species_of(&s, roe.id), species_of(&s, f[1].id)), (Some(ROE_I), Some(TIT_I)));
        assert!(f[0].shape.ears > 200);
    }

    /// Two weeks take a carcass much further in July than in January, at the size it died.
    #[test]
    fn a_carcass_goes_by_the_warmth() {
        let after = |doy: u32| {
            let mut s = Sim::new(3, 10, 8);
            s.tick = EPOCH + (365 + doy) * DAY;
            let id = s.place(ROE_I, true, 1_500, 4_000, 3_000);
            let alive = animal_figure(&s, &s.animals[0]).size;
            s.kill(id, crate::sim::Cause::Hunger, &mut Grazer);
            let mut dead = vec![];
            for _ in 0..14 {
                let f = carcass_figure(&s, &s.valley.carcasses[0]);
                assert!((f.size - alive).abs() < 0.2, "{} {alive}", f.size);
                dead.push(f.dead);
                s.tick += DAY;
                s.valley.day(s.year(), s.doy());
            }
            assert!(dead[0] == 1 && dead.windows(2).all(|p| p[1] >= p[0]), "{dead:?}");
            dead[13]
        };
        let (january, july) = (after(10), after(190));
        assert!(january < 60 && july > 150, "{january} {july}");
    }

    /// A carcass keeps the coat, tail tip and antlers it died with as the year goes on, whatever its
    /// own number: here in the middle of the roe's spring moult and the fox's, when a few days'
    /// shift would show.
    #[test]
    fn a_carcass_keeps_the_coat_it_died_in() {
        for doy in [135, 190, 262] {
            let mut s = Sim::new(3, 10, 8);
            s.tick = crate::sim::EPOCH + (365 + doy) * DAY;
            // Carcasses' numbers run apart from the animals'.
            let first = s.place(HARE_I, true, 900, 4_000, 3_000);
            s.kill(first, crate::sim::Cause::Hunger, &mut Grazer);
            let mut ids = vec![s.place(ROE_I, true, 30, 4_000, 3_000), s.place(ROE_I, false, 1_500, 4_200, 3_000)];
            for k in 0..40 { ids.push(s.place(FOX_I, k % 2 == 0, 500 + 13 * k, 4_100, 3_000)); ids.push(s.place(ROE_I, k % 2 == 0, 800 + 13 * k, 4_100, 3_000)); }
            let alive: Vec<Figure> = ids.iter().map(|&id| animal_figure(&s, &s.animals[s.index_of(id).unwrap()])).collect();
            let from = s.valley.carcasses.len();
            for &id in &ids { s.kill(id, crate::sim::Cause::Hunger, &mut Grazer); }
            s.tick += 120 * DAY;
            let dead: Vec<Figure> = s.valley.carcasses[from..].iter().map(|c| carcass_figure(&s, c)).collect();
            assert_eq!(dead.len(), alive.len());
            for (a, d) in alive.iter().zip(&dead) { assert_eq!((a.colours, &a.marks, a.shape), (d.colours, &d.marks, d.shape), "day {doy}") }
            // The cases are there: foxes with and without the tip, coats at different stages.
            let tips = alive.iter().filter(|f| f.shape.bushy_tail && f.marks.iter().any(|m| m.0 == Mark::TailTip)).count();
            assert!((20..40).contains(&tips), "{tips}");
        }
    }

    #[test]
    fn hints_and_flight() {
        let mut s = Sim::new(3, 10, 8);
        let tit = s.place(TIT_I, true, 500, 4_400, 3_000);
        let roe = s.place(ROE_I, false, 1_000, 4_000, 3_000);
        let fox = s.place(FOX_I, true, 900, 3_000, 3_000);
        s.close_books();
        let (ti, ri, fi) = (s.index_of(tit).unwrap(), s.index_of(roe).unwrap(), s.index_of(fox).unwrap());
        let ground = ground_cm(&s.valley, 4_400.0, 3_000.0) / CELL_CM;
        // On the ground, slower than 2 m/s: hopping, feet on the ground.
        s.animals[ti].intent = Intent::Walk { x: 5_000, y: 3_000 };
        s.animals[ti].moved = 500;
        let f = animal_figure(&s, &s.animals[ti]);
        assert_eq!(f.hint, Hint::Hop);
        assert!((f.at[2] - ground).abs() < 1e-3);
        // Faster: flying, 1.5–6 m up, the same height every tick.
        s.animals[ti].moved = 5_000;
        let f = animal_figure(&s, &s.animals[ti]);
        assert_eq!(f.hint, Hint::Fly);
        let up = (f.at[2] - ground) * CELL_CM;
        assert!((150.0..=600.0).contains(&up), "{up}");
        assert_eq!(animal_figure(&s, &s.animals[ti]).at, f.at);
        s.animals[ri].intent = Intent::Sleep;
        assert_eq!(hint(&s.animals[ri]), Hint::Sleep);
        s.animals[ri].intent = Intent::Rest;
        assert_eq!(hint(&s.animals[ri]), Hint::Rest);
        s.animals[fi].intent = Intent::Forage { x: 3_000, y: 3_000, food: Food::Carcass(9) };
        s.animals[fi].moved = 0;
        assert_eq!(hint(&s.animals[fi]), Hint::Eat);
        let f = animal_figure(&s, &s.animals[fi]);
        assert!(f.shape.bushy_tail && f.marks.iter().any(|m| m.0 == Mark::TailTip));
        // Hunting rabbits: a creep, and no grazing when it stops.
        s.animals[fi].intent = Intent::Forage { x: 3_000, y: 3_000, food: Food::Rabbits };
        assert_eq!(hint(&s.animals[fi]), Hint::Stand);
        s.animals[fi].moved = 400;
        assert_eq!(hint(&s.animals[fi]), Hint::Stalk);
    }

    /// The withers (the spine's joint plus the back's radius) over the ground, cm, of an adult
    /// standing square.
    fn withers_cm(sp: u8) -> f32 {
        use fv_draw::quadruped as q;
        let mut s = Sim::new(3, 10, 8);
        let id = s.place(sp, true, 1_500, 4_000, 3_000);
        let i = s.index_of(id).unwrap();
        s.animals[i].intent = Intent::Walk { x: 5_000, y: 3_000 };
        s.animals[i].moved = 0;
        let f = animal_figure(&s, &s.animals[i]);
        assert_eq!(f.hint, Hint::Stand);
        // The valley's tiles are steep: the ground under the shoulders, not under `at`.
        let sh = f.joints[q::SHOULDERS];
        let g = ground_cells(&s.valley)(sh[0], sh[1]);
        (sh[2] + radii(sp, growth(sp, &f)).unwrap()[1].1 - g) * CELL_CM
    }

    #[test]
    fn real_heights_at_the_withers() {
        // Roe 69–70 cm, fox 37 cm (proportions.md); the hare sits at rest, shoulder ~20 cm.
        let (roe, fox, hare) = (withers_cm(ROE_I), withers_cm(FOX_I), withers_cm(HARE_I));
        assert!((66.0..74.0).contains(&roe), "roe {roe} cm");
        assert!((34.0..40.0).contains(&fox), "fox {fox} cm");
        assert!((15.0..30.0).contains(&hare), "hare {hare} cm");
        // A half-length kid is posed half as tall.
        let mut s = Sim::new(3, 10, 8);
        let kid = s.place(ROE_I, true, 60, 4_000, 3_000);
        let f = animal_figure(&s, &s.animals[s.index_of(kid).unwrap()]);
        let k = growth(ROE_I, &f);
        assert!(k < 0.8, "{k}");
        let adult = build(ROE_I).unwrap();
        let mut a = f.clone();
        a.hint = Hint::Stand;
        let j = joints(ROE_I, &a, &ground_cells(&s.valley));
        let hips = j[fv_draw::quadruped::HIPS];
        let g = ground_cells(&s.valley)(hips[0], hips[1]);
        assert!((hips[2] - g - adult.hip_z * k).abs() < 0.05);
    }

    #[test]
    fn roe_antler_cycle() {
        // Full in summer (rut), none just after casting, half grown in velvet mid-winter.
        assert_eq!(roe_antlers(200, 1_500), 100);
        assert_eq!(roe_antlers(200, 500), 50);
        assert_eq!(roe_antlers(325, 1_500), 0);
        let jan = roe_antlers(10, 1_500);
        assert!(jan > 10 && jan < 60, "{jan}");
        // Only on mature bucks.
        let mut s = Sim::new(3, 10, 8);
        s.tick = crate::sim::EPOCH + 200 * DAY;
        let buck = s.place(ROE_I, false, 1_500, 4_000, 3_000);
        let doe = s.place(ROE_I, true, 1_500, 4_200, 3_000);
        let kid = s.place(ROE_I, false, 60, 4_400, 3_000);
        let sh = |id| animal_shape(&s, &s.animals[s.index_of(id).unwrap()]).antlers;
        assert_eq!((sh(buck), sh(doe), sh(kid)), (100, 0, 0));
    }
}

/// Vole a fox gets from one catch (mg dry): a field vole.
const VOLE_MG: i64 = 7_500;
/// Pounces that catch nothing, a tick of hunting voles, in ten thousand. Foxes catch on 18-73 % of
/// their pounces (Červený et al. 2011); at this rate they do so on about 70 % where a fox eats a
/// gram a tick, and 18 % where it catches one in 80 ticks.
const MISSES: u64 = 600;
/// How long each part takes on the screen (s), up to the end of it: creeping up, crouched, in the
/// air, its nose in the grass.
pub const MOUSING_S: [f32; 4] = [1.4, 1.9, 2.8, 4.1];
/// How much a pounce is squeezed (1: not at all) where a view takes `shown_s` over a tick.
pub fn mousing_pace(shown_s: f32) -> f32 { (shown_s / MOUSING_S[3]).clamp(1e-3, 1.0) }
/// The farthest a leap goes (cells).
const LEAP_CELLS: f32 = 18.0;

/// **An illustrated pounce**, for a view: the simulation tracks how much vole a fox eats, not each
/// leap, so say so where it is shown. A fox hunting voles between two ticks (its figures at each,
/// `prev` and `next`), `t` (0 … 1) of the way: where it is and what it is doing if it pounces in
/// this tick, else `None` and it is drawn as usual. `eaten_mg`: what it ate of vole this tick
/// (`Diag::voles_now`); on average one pounce lands for each vole's worth, and others miss
/// ([`MISSES`]). `shown_s`: how long the view takes over a tick; a pounce is squeezed into a
/// shorter one.
///
/// It depends on nothing but these, so a moment looks the same played to or jumped to. The figure
/// comes without joints ([`joints`] poses it), and is on the ground: the renderer draws the leap.
pub fn mousing(prev: &Figure, next: &Figure, tick: u32, eaten_mg: i64, shown_s: f32, t: f32) -> Option<Figure> {
    // (One that is getting up, or lying down after, has no time to: [`settling`].)
    if [prev, next].iter().any(|f| matches!(f.hint, Hint::Rest | Hint::Sleep)) { return None }
    // One draw a fox a tick: the caught, then the missed.
    let mut r = (next.id ^ (tick as u64) << 32).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    r = (r ^ r >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let caught = (eaten_mg.clamp(0, VOLE_MG) * 10_000 / VOLE_MG) as u64;
    if (r >> 32) % 10_000 >= caught + MISSES { return None }
    let whole = MOUSING_S[3];
    let k = mousing_pace(shown_s);
    // In the middle of the tick, walking up to it and away.
    let s = (t.clamp(0.0, 1.0) * shown_s - 0.5 * (shown_s - whole * k)) / k;
    if !(0.0..whole).contains(&s) && k >= 1.0 { return None }
    let way = (next.at[0] - prev.at[0]).hypot(next.at[1] - prev.at[1]);
    // How far along its way it is as the tick is walked evenly, before and after.
    let even = |s: f32| ((s * k + 0.5 * (shown_s - whole * k)) / shown_s).clamp(0.0, 1.0);
    let (from, to) = (even(0.0), even(whole));
    let leap = if way > 0.0 { (LEAP_CELLS / way).min(to - from) } else { 0.0 };
    let [creep, crouch, air, _] = MOUSING_S;
    let (hint, phase, along) = if s < creep {
        (Hint::Stalk, 0.0, from + (to - leap - from) * s / creep)
    } else if s < crouch {
        (Hint::Threat, 0.0, to - leap)
    } else if s < air {
        let u = (s - crouch) / (air - crouch);
        (Hint::Strike, 0.5 * u, to - leap * (1.0 - u))
    } else {
        (Hint::Strike, (0.5 + 0.5 * (s - air) / (whole - air)).min(0.999), to)
    };
    let mut f = prev.lerp(next, along);
    f.hint = hint;
    if way > 0.1 { f.facing = [(next.at[0] - prev.at[0]) / way, (next.at[1] - prev.at[1]) / way] }
    let (speed, period) = fv_draw::standin::gait_shaped(f.plan, f.size, hint, &f.shape);
    f.phase = ((if speed > 0.0 { (along - from) * way / (speed * period) } else { phase }).fract() * 256.0) as u8;
    f.joints.clear();
    Some(f)
}

/// The foxes that hunted voles in the tick just stepped, and how much vole (mg) each ate in it: the
/// ones [`mousing`] is for. Not one with food in its mouth.
pub fn mousers(sim: &Sim) -> Vec<(u32, i64)> {
    sim.animals.iter().filter(|a| a.sp == FOX_I && a.load.total() == 0 && matches!(a.intent, Intent::Forage { food: Food::Voles, .. }))
        .map(|a| (a.id, sim.diag.voles_now.iter().filter(|v| v.0 == a.id).map(|v| v.1).sum())).collect()
}

/// How long (s, on the screen) a fox turns on the spot before it drops [U].
const CIRCLE_S: f32 = 1.4;

/// An animal of species `sp` that lies down or gets up between two ticks, for a view: `prev` and
/// `next` are its figures at each, one lying and the other not, `t` (0 ... 1) how far between. It
/// walks its way and then lies down at the end of it, or gets up and then sets off, in the time the
/// view takes over a tick (`shown_s`; squeezed into a short one). `None` for any other pair, a bird,
/// or a carcass. The simulation has no such moment, only the state before and after.
///
/// It depends on nothing but these. The figure comes without joints ([`joints`] poses it).
pub fn settling(sp: u8, prev: &Figure, next: &Figure, shown_s: f32, t: f32) -> Option<Figure> {
    let lies = |f: &Figure| matches!(f.hint, Hint::Rest | Hint::Sleep);
    if lies(prev) == lies(next) || prev.dead > 0 || next.dead > 0 { return None }
    let (down, up) = ALL.get(sp as usize)?.look.lie_down_ms;
    let (down, up) = (down as f32 / 1000.0, up as f32 / 1000.0);
    let going_down = lies(next);
    let circle = if going_down && sp == FOX_I { CIRCLE_S } else { 0.0 };
    let whole = circle + if going_down { down } else { up };
    if whole <= 0.0 { return None }
    // Never more than four fifths of the tick, so what it walks isn't a jump.
    let k = (0.8 * shown_s / whole).clamp(1e-3, 1.0);
    let (s, still) = (t.clamp(0.0, 1.0) * shown_s, whole * k);
    let way = [next.at[0] - prev.at[0], next.at[1] - prev.at[1]];
    let far = way[0].hypot(way[1]);
    let walk = |along: f32, hint: Hint| {
        let mut f = prev.lerp(next, along);
        f.hint = hint;
        if far > 0.1 { f.facing = [way[0] / far, way[1] / far] }
        let (speed, period) = fv_draw::standin::gait_shaped(f.plan, f.size, hint, &f.shape);
        if speed > 0.0 { f.phase = ((along * far / (speed * period)).fract() * 256.0) as u8 }
        f
    };
    let mut f = if going_down {
        let since = (s - (shown_s - still)) / k;
        if since < 0.0 { walk(s / (shown_s - still), prev.hint) } else {
            let mut f = next.clone();
            if since < circle {
                // Once round a ring half its length across, back to where it was.
                let (a, r) = (std::f32::consts::TAU * since / circle, 0.25 * f.size);
                let (d, n) = (f.facing, [-f.facing[1], f.facing[0]]);
                for i in 0..2 { f.at[i] += r * (d[i] * a.sin() + n[i] * (1.0 - a.cos())) }
                f.facing = [0, 1].map(|i| d[i] * a.cos() + n[i] * a.sin());
                f.hint = Hint::Walk;
                let (speed, period) = fv_draw::standin::gait_shaped(f.plan, f.size, f.hint, &f.shape);
                f.phase = ((r * a / (speed * period)).fract() * 256.0) as u8;
            } else {
                f.hint = Hint::Settle;
                f.phase = (((since - circle) / down).min(1.0) * 255.0) as u8;
            }
            f
        }
    } else if s < still {
        let mut f = prev.clone();
        f.hint = Hint::Settle;
        f.phase = ((1.0 - s / still) * 255.0) as u8;
        f
    } else { walk((s - still) / (shown_s - still), next.hint) };
    f.joints.clear();
    Some(f)
}

#[cfg(test)]
mod settling_tests {
    use super::*;

    fn at(sp: u8, x: f32, hint: Hint) -> Figure {
        Figure { id: 5, plan: fv_draw::Plan::Quadruped, at: [x, 3.0, 5.0], hint, size: adult_size(sp), shape: shape(sp), facing: [1.0, 0.0], ..Figure::default() }
    }

    #[test]
    fn it_walks_there_then_lies_down_and_gets_up_then_goes() {
        for sp in [ROE_I, HARE_I, FOX_I] { for (far, shown) in [(20.0, 10.0), (20.0, 1.0), (0.0, 6.0)] {
            let run = |a: &Figure, b: &Figure| (0..=1000).map(|n| settling(sp, a, b, shown, n as f32 / 1000.0).unwrap()).collect::<Vec<_>>();
            let (from, to) = (at(sp, 0.0, Hint::Walk), at(sp, far, Hint::Rest));
            let down = run(&from, &to);
            let falls: Vec<u8> = down.iter().filter(|f| f.hint == Hint::Settle).map(|f| f.phase).collect();
            assert!(falls[0] < 20 && *falls.last().unwrap() > 235 && falls.windows(2).all(|p| p[1] >= p[0]), "{sp}: {falls:?}");
            assert!(down.iter().filter(|f| f.hint == Hint::Settle).all(|f| (f.at[0] - far).abs() < 1e-3));
            let up = run(&at(sp, 0.0, Hint::Sleep), &at(sp, far, Hint::Walk));
            let rises: Vec<u8> = up.iter().take_while(|f| f.hint == Hint::Settle).map(|f| f.phase).collect();
            assert!(rises[0] > 235 && *rises.last().unwrap() < 20 && up[0].at[0] == 0.0 && (up[1000].at[0] - far).abs() < 1e-3);
            // No jump in place either way (a frame is a thousandth of the tick).
            for way in [&down, &up] { for w in way.windows(2) { assert!((w[1].at[0] - w[0].at[0]).hypot(w[1].at[1] - w[0].at[1]) < 0.01 * far.max(1.0) + 0.05, "{sp} {far} in {shown}") } }
        } }
    }

    #[test]
    fn a_fox_turns_once_round_first() {
        let (a, b) = (at(FOX_I, 0.0, Hint::Walk), at(FOX_I, 0.0, Hint::Sleep));
        let turned: f32 = (0..1000).filter_map(|n| { let f = |n: i32| settling(FOX_I, &a, &b, 6.0, n as f32 / 1000.0).unwrap().facing; let (p, q) = (f(n), f(n + 1)); Some((p[0] * q[1] - p[1] * q[0]).asin()) }).sum();
        assert!((turned.abs() - std::f32::consts::TAU).abs() < 0.05, "{turned}");
    }

    #[test]
    fn only_a_change_between_lying_and_not_is_shown() {
        let f = |h| at(ROE_I, 0.0, h);
        for (a, b) in [(Hint::Walk, Hint::Graze), (Hint::Rest, Hint::Sleep), (Hint::Sleep, Hint::Sleep)] { assert!(settling(ROE_I, &f(a), &f(b), 5.0, 0.5).is_none()) }
        assert!(settling(TIT_I, &f(Hint::Walk), &f(Hint::Sleep), 5.0, 0.5).is_none());
        assert!(settling(ROE_I, &f(Hint::Walk), &Figure { dead: 1, ..f(Hint::Rest) }, 5.0, 0.5).is_none());
    }
}

#[cfg(test)]
mod mousing_tests {
    use super::*;

    fn fox(x: f32) -> Figure {
        Figure { id: 41, plan: fv_draw::Plan::Quadruped, at: [x, 3.0, 5.0], hint: Hint::Walk, size: 6.8, shape: shape(FOX_I), facing: [1.0, 0.0], ..Figure::default() }
    }

    #[test]
    fn pounces_land_as_often_as_voles_are_eaten_and_miss_as_often_as_foxes_do() {
        let (a, b) = (fox(0.0), fox(30.0));
        let share = |mg: i64| (0..20_000u32).filter(|&n| mousing(&a, &b, n, mg, 10.0, 0.5).is_some()).count() as f32 / 20_000.0;
        let (none, full) = (share(0), share(1_000));
        assert!((none - 0.06).abs() < 0.006, "{none}");
        assert!((full - none - 1.0 / 7.5).abs() < 0.012, "{full}");
    }

    #[test]
    fn a_pounce_creeps_crouches_leaps_and_lands_where_the_sim_has_it() {
        for (way, shown) in [(30.0, 10.0), (30.0, 1.0), (4.0, 3.9), (0.0, 6.0), (400.0, 2.0)] {
            let (a, b) = (fox(0.0), fox(way));
            let tick = (0..).find(|&n| mousing(&a, &b, n, 1_000, shown, 0.5).is_some()).unwrap();
            let walked = |t: f32| mousing(&a, &b, tick, 1_000, shown, t).map(|f| (f.hint, f.phase, f.at[0]));
            let all: Vec<(f32, Hint, u8, f32)> = (0..=1000).filter_map(|n| walked(n as f32 / 1000.0).map(|w| (n as f32 / 1000.0, w.0, w.1, w.2))).collect();
            let mut order: Vec<Hint> = all.iter().map(|w| w.1).collect();
            order.dedup();
            assert_eq!(order, [Hint::Stalk, Hint::Threat, Hint::Strike], "{way} cells in {shown} s");
            // Never back, never a jump: from its evenly walked place, and to it.
            for w in all.windows(2) { assert!(w[1].3 >= w[0].3 - 1e-3 && w[1].3 - w[0].3 <= 0.02 * way + 0.3, "{way} cells in {shown} s: {:?} {:?}", w[0], w[1]) }
            for w in [all[0], *all.last().unwrap()] { assert!((w.3 - way * w.0).abs() < 0.02 * way + 0.01, "{way} in {shown}: {w:?}") }
            // In the air in the first half of its phase, and down at the end.
            let strikes: Vec<u8> = all.iter().filter(|w| w.1 == Hint::Strike).map(|w| w.2).collect();
            assert!(strikes[0] < 10 && *strikes.last().unwrap() > 240 && strikes.windows(2).all(|p| p[1] >= p[0]));
        }
    }
}
