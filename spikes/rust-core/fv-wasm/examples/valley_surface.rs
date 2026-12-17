//! How many 10 cm cells of a whole generated valley show (solid or porous,
//! with +x, +y or +z not opaque), and how many of them are porous.
//!   cargo run --release -p fv-wasm --example valley_surface -- 50 100
use fv_core::substance::NONE;
use fv_core::view::{AIR, SOLID};

fn main() {
    for m in std::env::args().skip(1).map(|a| a.parse::<u32>().unwrap()) {
        let (sim, v) = fv_wasm::valley::build(m, 7);
        let w = &sim.world;
        let g = w.gen.as_ref().unwrap();
        let nb = v.nb;
        let t = std::time::Instant::now();
        // kind per cell, column by column of bricks (generator's cells).
        let (nx, ny, nz) = (w.nx, w.ny, w.nz);
        let mut kind = vec![AIR; nx * ny * nz];
        for bz in 0..nb[2] { for by in 0..nb[1] { for bx in 0..nb[0] {
            let c = g.cells([bx as i32, by as i32, bz as i32]);
            for l in 0..512 {
                let cell = c.cell(l);
                let k = if cell.substance == NONE || cell.solid_mass().0 == 0 { AIR } else if cell.opaque(&w.subs) { SOLID } else { 2 };
                let (x, y, z) = (bx * 8 + l % 8, by * 8 + l / 8 % 8, bz * 8 + l / 64);
                kind[(z * ny + y) * nx + x] = k;
            }
        }}}
        let gen_ms = t.elapsed().as_secs_f64() * 1e3;
        let at = |x: usize, y: usize, z: usize| if x >= nx || y >= ny || z >= nz { AIR } else { kind[(z * ny + y) * nx + x] };
        let (mut solid, mut porous, mut top_only, mut hidden) = (0usize, 0usize, 0usize, 0usize);
        for z in 0..nz { for y in 0..ny { for x in 0..nx {
            let k = at(x, y, z);
            if k == AIR { continue }
            let o = [at(x + 1, y, z) != SOLID, at(x, y + 1, z) != SOLID, at(x, y, z + 1) != SOLID];
            if !(o[0] || o[1] || o[2]) { continue }
            if at(x + 1, y + 1, z + 1) == SOLID { hidden += 1 }
            if k == SOLID { solid += 1 } else { porous += 1 }
            if o == [false, false, true] { top_only += 1 }
        }}}
        println!("{m} m: {} cells; showing: {solid} solid + {porous} porous = {} ({top_only} top only, {hidden} hidden behind a solid); generating all {gen_ms:.0} ms", nx * ny * nz, solid + porous);
    }
}
