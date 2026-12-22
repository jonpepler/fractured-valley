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

use crate::body::{Animal, Intent};
use crate::sim::Sim;
use crate::species::{Plan, ALL, FOX_I, HARE_I, ROE_I, TIT_I};
use crate::units::*;
use crate::world::{Carcass, Valley};
use fv_draw::{Figure, Hint};

/// Centimetres per world cell.
pub const CELL_CM: f32 = 10.0;
/// Figure ids: animals keep their id; carcasses are offset so the two never meet.
pub const CARCASS_ID: u64 = 1 << 32;
/// A carcass fades from fresh (1) to long dead (255) over this many days.
pub const DECAY_DAYS: u32 = 30;
/// Above this ground speed (cm per tick) a bird is drawn flying, not hopping: 2 m/s.
pub const BIRD_FLY_CM: i32 = 3_000;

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
/// species on a day of the year. `fv_draw` has one colour per part, so markings go where a
/// renderer could pick them up later: the fox's white tail tip and the tit's black head are in
/// the `hair` slot, the tit's green back in `skin` (none of the bird's bones use either yet).
pub fn colours(sp: u8, doy: u32) -> [[u8; 3]; 7] {
    const NONE: [u8; 3] = [0, 0, 0];
    match sp {
        // Roe: red-brown summer coat from about mid-May to September, grey-brown winter coat [U].
        ROE_I => {
            let summer = (135..275).contains(&doy);
            let fur = if summer { [0x9a, 0x4b, 0x24] } else { [0x6b, 0x5e, 0x50] };
            [NONE, NONE, [0xf0, 0xec, 0xe4], fur, NONE, NONE, [0x2a, 0x24, 0x20]]
        }
        // Hare: brown, grizzled; dark claws.
        HARE_I => [NONE, NONE, [0xf2, 0xee, 0xe6], [0x8c, 0x6a, 0x46], NONE, NONE, [0x3a, 0x30, 0x2a]],
        // Fox: orange; white tail tip (hair slot); black feet ("stockings").
        FOX_I => [NONE, NONE, [0xf4, 0xf2, 0xee], [0xc8, 0x62, 0x1e], NONE, NONE, [0x22, 0x1c, 0x1a]],
        // Great tit: yellow breast (feather), black head and bib (hair), green back (skin), blue-grey
        // legs and beak (horn).
        TIT_I => [[0x7a, 0x8c, 0x3c], NONE, [0x14, 0x14, 0x18], NONE, [0xe4, 0xd0, 0x3c], NONE, [0x5c, 0x66, 0x74]],
        _ => [[0x80; 3]; 7],
    }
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

/// What the body is doing, as a drawing hint.
pub fn hint(a: &Animal) -> Hint {
    let bird = a.species().plan == Plan::Bird;
    if bird && a.moved > BIRD_FLY_CM { return Hint::Fly; }
    match a.intent {
        Intent::Rest | Intent::Sleep => Hint::Rest,
        Intent::Alert => Hint::Alert,
        Intent::Forage { .. } => if bird && a.moved > 0 { Hint::Walk } else { Hint::Graze },
        Intent::Walk { .. } => if a.moved > 0 { Hint::Walk } else { Hint::Stand },
        Intent::Flee { .. } => if bird { Hint::Fly } else { Hint::Flee },
        Intent::Chase { .. } => if bird { Hint::Fly } else { Hint::Run },
    }
}

/// One figure for a living animal.
pub fn animal_figure(sim: &Sim, a: &Animal) -> Figure {
    Figure {
        id: a.id as u64,
        plan: plan(a.sp),
        at: at_cells(&sim.valley, a.x, a.y),
        joints: Vec::new(),
        hint: hint(a),
        phase: (a.phase >> 8) as u8,
        size: size_cells(a.sp, a.lean),
        colours: colours(a.sp, sim.doy()),
        facing: facing_of(sim, a).unwrap_or_else(|| rest_facing(a)),
        dead: 0,
        ..Figure::default()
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
        ..Figure::default()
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
    }
}
