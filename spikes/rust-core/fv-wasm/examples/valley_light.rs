//! The light the simulation gives generated ground at 10 cm, next to the
//! view's quiet light for the same cells ([`fv_wasm::valley::QuietLight`]),
//! by how each surface cell is exposed: what it is, whether its top is
//! open, and how much sun and sky get to it. For fitting the quiet light.
//!
//! A box of the generated valley round a tree, all of it at 10 cm (no
//! levels), a few ticks of sun and sky:
//!   cargo run --release -p fv-wasm --example valley_light -- [metres] [ticks]
use fv_wasm::valley::{self, Valley};

fn main() {
    let a: Vec<f64> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (metres, ticks) = (a.first().copied().unwrap_or(10.0), a.get(1).copied().unwrap_or(40.0) as usize);
    let (sim, rows) = valley::light_check(metres, ticks);
    println!("box {}×{}×{} cells after {ticks} ticks", sim.world.nx, sim.world.ny, sim.world.nz);
    for r in rows { println!("{r}") }
    for (what, n, sim_mean, quiet) in valley::seam_check(24, 60) {
        println!("refined {what} tops away from a fire in a 24 m valley: {n} cells, the simulation's light {sim_mean:.1} W/m², the quiet light {quiet:.1} W/m² (×{:.2})", quiet / sim_mean);
    }
    let _ = Valley::for_dense;
}
