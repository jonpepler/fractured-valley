//! Litterbag-style calibration: one year at constant temperature and ideal
//! moisture, k = −ln(dry mass left / dry mass at start), against the field
//! regressions (decomposition note §3: Zhang et al. 2008 for leaf litter,
//! Harmon et al. 1986 for wood).
use fv_core::cell::Cell; use fv_core::rad::Sky; use fv_core::sim::Sim; use fv_core::substance::*; use fv_core::units::*; use fv_core::world::World;
use fv_rot::kin::DAY_MS; use fv_rot::*;

pub fn bag(sub: u8, moisture: i64, t_c: i64, years: i64) -> (f64, Rot) {
    let mut w = World::new(4, 4, 4, 1, celsius(t_c));
    let c = Cell::solid_of(sub, 1000, moisture, celsius(t_c), &w.subs);
    w.set(1, 1, 1, c);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt(&sim, [1, 1, 1]);
    let m0 = sim.world.get(1, 1, 1).solid_mass().0 as f64;
    rot.advance(&mut sim, years * 365 * DAY_MS + years * DAY_MS / 4);
    let m1 = sim.world.get(1, 1, 1).solid_mass().0 as f64;
    (-(m1 / m0).ln() / years as f64, rot)
}

fn main() {
    for t in [5, 15, 25] {
        let (k, _) = bag(LEAVES, 1500, t, 1);
        let zhang = 0.0376 * t as f64 + 0.0819;
        let (kw, _) = bag(WOOD, 600, t, 3);
        let (kg, _) = bag(GRASS, 1500, t, 1);
        let (_, r) = bag(LEAVES, 1500, t, 1); eprintln!("refused {} patches {:?}", r.refused, r.patches.values().next().map(|p| (p.kind, p.pool, p.respired)));
    println!("{t:>3} °C  leaves k {k:.3}/yr (Zhang {zhang:.3}, ratio {:.2})  grass k {kg:.3}  wood k {kw:.4}/yr", k / zhang);
    }
}
