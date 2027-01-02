//! The valleys that are timed: the generated ground round grass beside the
//! river, still, in a wind, and with grass fires of a few sizes.

use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::{GRASS, NONE};
use fv_core::units::joules;

/// One valley to time.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub name: &'static str,
    /// The valley's width, bricks (80 cm each).
    pub wide: i32,
    /// The mean wind, mm/s.
    pub wind: [i64; 2],
    /// The length of grass set alight, cells (10 cm); 0: no fire, and a
    /// patch of ground held finely throughout.
    pub alight: usize,
    /// Ticks before the timed ones (on the CPU alone): the fire catches.
    pub warm: u64,
    /// Ticks timed.
    pub ticks: u64,
}

/// The valleys, in the order they are timed: small ones first.
pub const SCENES: [Scene; 5] = [
    Scene { name: "still", wide: 24, wind: [0, 0], alight: 0, warm: 4, ticks: 40 },
    Scene { name: "windy", wide: 24, wind: [3_000, -1_800], alight: 0, warm: 4, ticks: 40 },
    Scene { name: "small fire", wide: 24, wind: [1_000, 0], alight: 4, warm: 30, ticks: 40 },
    Scene { name: "middling fire", wide: 30, wind: [1_000, 0], alight: 50, warm: 20, ticks: 30 },
    Scene { name: "big fire", wide: 40, wind: [1_000, 0], alight: 110, warm: 14, ticks: 20 },
];

/// The first cell of air above the ground at (x, y).
fn ground_at(s: &Sim, x: usize, y: usize) -> usize {
    (1..s.world.nz).rev().find(|&z| s.world.get(x, y, z - 1).substance != NONE).expect("ground")
}

fn brick_of(p: [usize; 3]) -> [i32; 3] { p.map(|v| (v / 8) as i32) }

/// The valley as the timed ticks find it.
pub fn build(sc: &Scene) -> Sim {
    let g = Generator::new(7, GenParams::default());
    let fy = 320.max(sc.wide as i64 * 4);
    let f = (0..2_000i64).map(|d| { let (x, y) = (g.params().valley_x + 30 + d, fy); [x, y, g.height(x, y) + 1] }).find(|&[x, y, z]| {
        let k = [x, y, z].map(|v| v.div_euclid(8) as i32);
        g.brick(k).cell(((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize).substance == GRASS
    }).expect("grass beside the river");
    let (n, x0, y0) = (sc.wide, (f[0] / 8) as i32 - sc.wide / 2, (f[1] / 8) as i32 - sc.wide / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let p = [f[0] - x0 as i64 * 8, f[1] - y0 as i64 * 8, f[2] - lo as i64 * 8].map(|v| v as usize);
    let mut s = Sim::new(w, Sky::afternoon());
    s.flow.wind_mean = sc.wind;
    if sc.alight == 0 {
        let k = brick_of(p);
        let fine: Vec<[i32; 3]> = (0..75).map(|j| [k[0] + j % 5 - 2, k[1] + j / 5 % 5 - 2, k[2] + j / 25 - 1]).collect();
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &fine);
    } else {
        let mut fine = Vec::new();
        let mut seq = 0;
        for y in p[1] - sc.alight / 2..p[1] + sc.alight.div_ceil(2) { for x in p[0]..p[0] + 2 {
            let z = ground_at(&s, x, y) - 1;
            if s.world.get(x, y, z).substance != GRASS { continue }
            let k = brick_of([x, y, z]);
            if !fine.contains(&k) { fine.push(k) }
            for tick in 0..10 { seq += 1; s.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) }
        }}
        s.enable_levels_gen(Params::default(), &fine);
    }
    for _ in 0..sc.warm { s.step() }
    s.clock.ticks = 0; // (Or it tells its means as it goes.)
    s
}
