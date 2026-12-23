//! **What the animals look like this tick, for the renderer (WO28's `fv-draw`).** View only:
//! everything here copies out of the sim and nothing flows back.
//!
//! Each animal becomes one [`fv_draw::Figure`] with no joints: the renderer poses it from where it
//! stands, which way it faces, its size, a [`Hint`] of what it is doing and its gait phase.
//! Carcasses become dead figures.
//!
//! Frames: the sim's positions are centimetres on a flat 2D valley with a height per 8 m tile
//! (`Tile::z`, cm above the valley floor). Figures are in world cells (10 cm), z up, with the
//! ground between tile centres interpolated by [`ground_cm`] (a renderer drawing the valley's
//! ground should use the same function, so feet meet it).

use crate::body::{Animal, Food, Intent};
use crate::sim::Sim;
use crate::species::{Plan, ALL, FOX_I, HARE_I, ROE_I, TIT_I};
use crate::units::*;
use crate::world::{Carcass, Valley};
use fv_draw::{Figure, Hint, Mark, Shape};

/// Centimetres per world cell.
pub const CELL_CM: f32 = 10.0;
/// Figure ids: animals keep their id; carcasses are offset so the two never meet.
pub const CARCASS_ID: u64 = 1 << 32;
/// A carcass fades from fresh (1) to long dead (255) over this many days.
pub const DECAY_DAYS: u32 = 30;
/// Above this ground speed (cm per tick) a bird is drawn flying, not hopping: 2 m/s.
pub const BIRD_FLY_CM: i32 = 3_000;
/// A bird in flight is drawn this high above the ground (cm), its own height picked from its id
/// so it holds a steady height from tick to tick: great tits fly low between bushes and trees.
pub const FLY_CM: std::ops::RangeInclusive<u32> = 150..=600;

/// Adult nose-to-rump length (cm), the figure's `size`: roe 1.1 m, hare 0.6 m, fox 0.7 m (its
/// tail, another 0.4 m, isn't counted: see the module notes), great tit 0.14 m beak to tail [U].
pub const LENGTH_CM: [f32; 4] = [110.0, 60.0, 70.0, 14.0];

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

/// Colours per [`fv_draw::Part`] (skin, cloth, hair, fur, feather, scale, horn), sRGB, for a
/// species on a day of the year: the body's main colour and its hooves, claws, beak and legs
/// (`horn`). Patches of other colours are [`marks`]. Slots a plan doesn't use keep
/// `Figure::default()`'s colours.
pub fn colours(sp: u8, doy: u32) -> [[u8; 3]; 7] {
    let mut c = Figure::default().colours;
    let (fur, feather, horn) = match sp {
        // Roe: red-brown summer coat from about mid-May to September, grey-brown winter coat [U];
        // dark hooves.
        ROE_I => (if summer(doy) { [0x80, 0x5e, 0x44] } else { [0x8a, 0x7c, 0x6a] }, c[4], [0x2a, 0x24, 0x20]),
        // Hare: tawny-grey and grizzled on the back (paler than a plain brown, so it reads
        // against dark ground at dusk); dark claws.
        HARE_I => ([0x9e, 0x84, 0x64], c[4], [0x3a, 0x30, 0x2a]),
        // Fox: orange-red; dark claws (the black "stockings" are a mark).
        FOX_I => ([0xc8, 0x62, 0x1e], c[4], [0x22, 0x1c, 0x1a]),
        // Great tit: olive-green body (most of it is marked over), blue-grey legs and beak.
        TIT_I => (c[3], [0x7a, 0x8c, 0x3c], [0x5c, 0x66, 0x74]),
        _ => (c[3], c[4], c[6]),
    };
    (c[3], c[4], c[6]) = (fur, feather, horn);
    c
}

/// The roe's summer coat: about mid-May to September [U].
fn summer(doy: u32) -> bool { (135..275).contains(&doy) }

/// Patches of other colours on a species, on a day of the year.
pub fn marks(sp: u8, doy: u32) -> Vec<(Mark, [u8; 3])> {
    const WHITE: [u8; 3] = [0xf2, 0xf0, 0xea];
    const BLACK: [u8; 3] = [0x18, 0x16, 0x16];
    match sp {
        // Roe: the rump patch is buff and small in the summer coat and a large bright white
        // "target" in winter (it is flared when alarmed); a black nose and muzzle.
        ROE_I => vec![(Mark::Rump, if summer(doy) { [0xe0, 0xcc, 0xa4] } else { WHITE }), (Mark::Face, BLACK)],
        // Hare: black ear tips (drawn as Head; fv-draw has no ear mark), white belly.
        HARE_I => vec![(Mark::Belly, [0xee, 0xe8, 0xdc]), (Mark::TailTip, [0xf4, 0xf4, 0xf0])],
        // Fox: white tail tip, throat and belly; black "stockings" on the legs.
        FOX_I => vec![(Mark::TailTip, WHITE), (Mark::Throat, WHITE), (Mark::Belly, [0xec, 0xe6, 0xdc]), (Mark::Legs, [0x26, 0x1e, 0x1a])],
        // Great tit: black cap and a black stripe down the throat and breast, white cheeks,
        // yellow breast and belly, olive-green back, blue-grey wings.
        TIT_I => vec![
            (Mark::Head, [0x14, 0x14, 0x18]), (Mark::Throat, [0x14, 0x14, 0x18]), (Mark::Face, [0xf4, 0xf4, 0xf0]),
            (Mark::Breast, [0xe4, 0xd0, 0x3c]), (Mark::Belly, [0xe8, 0xd8, 0x50]), (Mark::Back, [0x7a, 0x8c, 0x3c]),
            (Mark::Wings, [0x6c, 0x7c, 0x92]),
        ],
        _ => Vec::new(),
    }
}

/// Proportions per species as shares of fv-draw's usual body of the plan (100). The usual
/// quadruped, as `examples/record.rs` poses it, stands 0.55 of its nose-to-rump length at the
/// shoulder, has a tail 0.3 of it, a neck 0.2 of it and ears 0.08 of it; antlers 100 span 0.2 of
/// it. Lengths [U, handbook values]:
/// - Roe: 0.7 m at the withers over 1.1 m → 0.64 → legs 116; tail 2–3 cm (all but hidden) → 8;
///   ears ~13 cm → 0.12 → 150; a long neck, a slender body.
/// - Hare: long hind legs but crouched, back about 0.3 m up over 0.6 m → 100 (the long hind feet
///   show when it sits); ears ~11 cm from the notch → 0.18 → 230; tail (the scut) 7–11 cm → 50;
///   a short neck.
/// - Fox: 0.35–0.4 m at the shoulder over 0.7 m → 90 (short-legged next to the roe); the brush
///   ~0.4 m → 0.57 → 190, bushy; pointed ears ~9 cm → 160; slim.
/// - Great tit: short legs, no neck to speak of, a round body, tail ~6 cm of 14 cm (usual).
pub fn shape(sp: u8) -> Shape {
    match sp {
        ROE_I => Shape { legs: 116, neck: 120, tail: 8, ears: 150, antlers: 0, girth: 90, bushy_tail: false },
        HARE_I => Shape { legs: 100, neck: 70, tail: 50, ears: 230, antlers: 0, girth: 95, bushy_tail: false },
        FOX_I => Shape { legs: 90, neck: 90, tail: 190, ears: 160, antlers: 0, girth: 85, bushy_tail: true },
        TIT_I => Shape { legs: 80, neck: 60, tail: 100, ears: 0, antlers: 0, girth: 115, bushy_tail: false },
        _ => Shape::default(),
    }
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
    match ALL[sp as usize].plan { Plan::Quadruped => fv_draw::Plan::Quadruped, Plan::Bird => fv_draw::Plan::Bird }
}

/// Body length in cells, scaled for a juvenile by the cube root of its lean share (length goes
/// as mass^⅓), never below a newborn's.
fn size_cells(sp: u8, lean: i64) -> f32 {
    let s = &ALL[sp as usize];
    let share = (lean.max(s.born_lean_mg) as f32 / s.lean_mg as f32).min(1.0);
    LENGTH_CM[sp as usize] / CELL_CM * share.cbrt()
}

/// Which way the animal looks: toward where it is going, away from what it flees, at what it
/// chases. `None` when it has nowhere to go (resting, alert, arrived): keep the last facing
/// ([`carry_facing`]), or use its `heading` if a caller sets one.
fn facing_of(sim: &Sim, a: &Animal) -> Option<[f32; 2]> {
    let (dx, dy) = match a.intent {
        Intent::Walk { x, y } | Intent::Forage { x, y, .. } => (x - a.x, y - a.y),
        Intent::Flee { from_x, from_y } => (a.x - from_x, a.y - from_y),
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
    let bird = a.species().plan == Plan::Bird;
    if bird && a.moved > BIRD_FLY_CM { return Hint::Fly; }
    match a.intent {
        Intent::Sleep => Hint::Sleep,
        Intent::Rest => Hint::Rest,
        Intent::Alert => Hint::Alert,
        Intent::Forage { food: Food::Carcass(_), .. } => if a.moved > 0 && !bird { Hint::Walk } else { Hint::Eat },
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

/// One figure for a living animal.
pub fn animal_figure(sim: &Sim, a: &Animal) -> Figure {
    let hint = hint(a);
    let mut at = at_cells(&sim.valley, a.x, a.y);
    if hint == Hint::Fly { at[2] += fly_cm(a.id) / CELL_CM; }
    Figure {
        id: a.id as u64,
        plan: plan(a.sp),
        at,
        joints: Vec::new(),
        hint,
        phase: (a.phase >> 8) as u8,
        size: size_cells(a.sp, a.lean),
        colours: colours(a.sp, sim.doy()),
        facing: facing_of(sim, a).unwrap_or_else(|| rest_facing(a)),
        dead: 0,
        shape: animal_shape(sim, a),
        marks: marks(a.sp, sim.doy()),
        held: [None, None],
    }
}

/// One dead figure for a carcass: lying down, its size from the lean left in it (shrinking as it
/// is eaten), `dead` rising from 1 when fresh to 255 after [`DECAY_DAYS`].
pub fn carcass_figure(sim: &Sim, c: &Carcass) -> Figure {
    let age = sim.tick.saturating_sub(c.died);
    let dead = 1 + (254 * age.min(DECAY_DAYS * DAY) as u64 / (DECAY_DAYS * DAY) as u64) as u8;
    let r = (c.id.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_536.0 * std::f32::consts::TAU;
    Figure {
        id: CARCASS_ID | c.id as u64,
        plan: plan(c.species),
        at: at_cells(&sim.valley, c.x, c.y),
        joints: Vec::new(),
        hint: Hint::Rest,
        phase: 0,
        size: size_cells(c.species, c.body.get(Sub::Lean)),
        colours: colours(c.species, sim.doy()),
        facing: [r.cos(), r.sin()],
        dead,
        // A carcass doesn't record its sex or age, so a dead buck is drawn without antlers.
        shape: shape(c.species),
        marks: marks(c.species, sim.doy()),
        held: [None, None],
    }
}

/// Every animal, then every carcass, as figures for this tick.
pub fn figures(sim: &Sim) -> Vec<Figure> {
    let mut v: Vec<Figure> = sim.animals.iter().map(|a| animal_figure(sim, a)).collect();
    v.extend(sim.valley.carcasses.iter().map(|c| carcass_figure(sim, c)));
    v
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
    use crate::drivers::Grazer;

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
        assert!(leveret.size < LENGTH_CM[1] as f32 / CELL_CM * 0.5, "a 10-day leveret is small: {}", leveret.size);
        let roe = &f[2];
        assert!(roe.dead > 0 && roe.id & CARCASS_ID != 0);
        assert!((roe.size - 11.0).abs() < 0.5, "{}", roe.size);
        for g in &f { assert!((g.facing[0].hypot(g.facing[1]) - 1.0).abs() < 1e-4); }
        // On the ground: z is the interpolated tile height.
        assert!((f[1].at[2] * CELL_CM - ground_cm(&s.valley, 4_400.0, 3_000.0)).abs() < 1e-3);
        // Markings and shape travel with the figure, the carcass's too.
        assert!(f[1].marks.iter().any(|m| m.0 == Mark::Breast) && f[1].shape.ears == 0);
        assert!(roe.marks.iter().any(|m| m.0 == Mark::Rump) && roe.shape.legs > 100);
        assert!(f[0].shape.ears > 200);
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
