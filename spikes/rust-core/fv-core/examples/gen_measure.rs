//! Measures the procedural world (`fv_core::gen`): generation time per
//! brick, the share of uniform bricks over 1 km² × 64 m, what the
//! materialised surface costs, and the edit log after a few thousand edits.
//!
//!     cargo run --release -p fv-core --example gen_measure            # everything
//!     cargo run --release -p fv-core --example gen_measure -- quick   # 1/16 of the columns
//!     cargo run --release -p fv-core --example gen_measure -- step    # also step a region in fv-core
use std::time::Instant;

use fv_core::cell::Cell;
use fv_core::gen::*;
use fv_core::rad::Sky;
use fv_core::rng::hash;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use rayon::prelude::*;

const SEED: u64 = 0x5eed_0f_7a11e7;
const W: i32 = 1250; // bricks across: 1 km at 10 cm
const LAYERS: i32 = 80; // 64 m

fn mib(b: f64) -> String { format!("{:.1} MiB", b / (1u64 << 20) as f64) }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "quick");
    let step = args.iter().any(|a| a == "step");
    let g = Generator::new(SEED, Params::default());
    println!("Generator: seed {SEED:#x}, default params, terrain slack {} cells. Cell is {} B.\n", g.slack, core::mem::size_of::<Cell>());

    // 1. Generation time per brick, one thread (after fv-core's tables are
    // built: the first saturation lookup builds them, ~40 ms once).
    fv_core::tables::tables();
    let mut uni = Vec::new();
    let mut mixed = Vec::new();
    for i in 0..4_000u64 {
        let (bx, by) = ((hash(9, i, 0, 0) % W as u64) as i32, (hash(9, i, 1, 0) % W as u64) as i32);
        let (lo, hi) = g.column_span(bx, by);
        uni.push([bx, by, lo - 1 - (i % 4) as i32]);
        uni.push([bx, by, hi + 1 + (i % 4) as i32]);
        for bz in lo..=hi { mixed.push([bx, by, bz]) }
    }
    let time = |keys: &[[i32; 3]]| { let t = Instant::now(); let mut n = 0; for &k in keys { n += g.brick(k).is_uniform() as usize } (t.elapsed().as_nanos() as f64 / keys.len() as f64, n) };
    let (t_uni, n_uni) = time(&uni);
    let (t_span, n_span_uni) = time(&mixed);
    let really: Vec<_> = mixed.iter().copied().filter(|&k| !g.brick(k).is_uniform()).collect();
    let (t_mixed, _) = time(&really);
    let t = Instant::now();
    for &k in &uni[..2_000] { std::hint::black_box(g.brick_cells(k)); }
    let t_uni_full = t.elapsed().as_nanos() as f64 / 2_000.0;
    println!("## 1. Generation time per brick (one thread)\n");
    println!("| brick | bricks timed | time per brick |\n|---|---|---|");
    println!("| uniform, outside the column's span (found from the height bound) | {} ({} uniform) | **{:.2} µs** |", uni.len(), n_uni, t_uni / 1e3);
    println!("| the same, generated cell by cell (no shortcut) | 2000 | {:.1} µs |", t_uni_full / 1e3);
    println!("| inside the span (any) | {} ({} uniform) | {:.1} µs |", mixed.len(), n_span_uni, t_span / 1e3);
    println!("| mixed | {} | **{:.1} µs** ({:.0} ns per cell) |", really.len(), t_mixed / 1e3, t_mixed / 512.0);

    // 2. The share of uniform bricks, and the materialised surface's memory.
    let stride = if quick { 4 } else { 1 };
    let t = Instant::now();
    let rows: Vec<[u64; 6]> = (0..W).into_par_iter().filter(|by| by % stride == 0).map(|by| {
        // [bricks, uniform, uniform water, mixed, palette bytes of mixed, shared-table bytes of mixed]
        let mut r = [0u64; 6];
        for bx in (0..W).step_by(stride as usize) {
            let (lo, hi) = g.column_span(bx, by);
            r[0] += LAYERS as u64;
            let (a, b) = (lo.max(0), hi.min(LAYERS - 1));
            r[1] += (LAYERS - (b - a + 1).max(0)) as u64;
            for bz in a..=b {
                let br = g.brick([bx, by, bz]);
                match &br {
                    GenBrick::Uniform(c) => { r[1] += 1; if c.open_water() { r[2] += 1 } }
                    GenBrick::Cells(_) => {
                        r[3] += 1;
                        r[4] += br.palette_bytes() as u64;
                        // Ids into one world-wide table of distinct cells
                        // (the generator makes few), bit-packed.
                        let n = br.distinct();
                        let bits = (usize::BITS - (n - 1).leading_zeros()) as u64;
                        r[5] += 16 + 4 * n as u64 + 512 * bits / 8;
                    }
                }
            }
        }
        r
    }).collect();
    let secs = t.elapsed().as_secs_f64();
    let mut s = [0u64; 6];
    for r in rows { for k in 0..6 { s[k] += r[k] } }
    let scale = (stride * stride) as f64;
    let (bricks, uniform, water, mixedn, pal, shared) = (s[0] as f64 * scale, s[1] as f64 * scale, s[2] as f64 * scale, s[3] as f64 * scale, s[4] as f64 * scale, s[5] as f64 * scale);
    println!("\n## 2. Uniform bricks over 1 km × 1 km × 64 m\n");
    println!("{} ({:.1} s on {} threads, every brick generated except those outside a column's span, which are uniform by construction and checked by the tests).\n",
        if quick { "Every 4th column each way (1/16), scaled up" } else { "Every column" }, secs, rayon::current_num_threads());
    println!("| | bricks | share |\n|---|---|---|");
    println!("| all | {:.0} | |", bricks);
    println!("| uniform (one cell) | {:.0} | **{:.3} %** |", uniform, 100.0 * uniform / bricks);
    println!("| of which open water | {:.0} | {:.3} % |", water, 100.0 * water / bricks);
    println!("| mixed | {:.0} | {:.3} % |", mixedn, 100.0 * mixedn / bricks);
    let dense_brick = (512 * core::mem::size_of::<Cell>()) as f64;
    println!("\n**Materialised surface, per km² (64 m deep):**\n");
    println!("| storage | per mixed brick | per km² |\n|---|---|---|");
    println!("| dense fv-core cells, every brick | {:.0} B | {} |", dense_brick, mib(bricks * dense_brick));
    println!("| dense fv-core cells, mixed bricks only | {:.0} B | {} |", dense_brick, mib(mixedn * dense_brick));
    println!("| palette (distinct cells + 1 B per place), mixed bricks only | {:.0} B | **{}** |", pal / mixedn, mib(pal));
    println!("| ids into a world-wide table of distinct cells, bit-packed, mixed bricks only | {:.0} B | **{}** |", shared / mixedn, mib(shared));
    println!("| uniform bricks | | none: regenerated on demand ({:.2} µs each), or 1 cell id each if held |", t_uni / 1e3);
    println!("| generator + edits, unedited | | the seed and {} B of parameters |", g.params.octaves.len() * 16 + 200);

    // 3. The edit log after a few thousand edits.
    println!("\n## 3. The edit log\n");
    println!("| edits (cumulative) | cells | bricks | export | per cell | in memory |\n|---|---|---|---|---|---|");
    let mut e = Edits::new();
    let air = |z: i64| g.quiet(&Cell::default(), z);
    let row = |name: &str, e: &Edits| {
        let t = Instant::now();
        let bytes = e.export(&g);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let back = Edits::import(&g, &bytes);
        assert_eq!(back.hash(), e.hash());
        println!("| {name} | {} | {} | {} ({:.0} ms) | {:.1} B | {} |", e.cells(), e.bricks(), mib(bytes.len() as f64), ms, bytes.len() as f64 / e.cells() as f64, mib(e.memory_bytes() as f64));
    };
    // 2 000 digs, 1 m across (a ball of radius 5 cells).
    for i in 0..2_000u64 {
        let (x, y) = ((hash(11, i, 0, 0) % 10_000) as i64, (hash(11, i, 1, 0) % 10_000) as i64);
        let h = g.height(x, y);
        let mut cells = Vec::new();
        for dz in -5..=5i64 { for dy in -5..=5i64 { for dx in -5..=5i64 { if dx * dx + dy * dy + dz * dz <= 25 { cells.push((x + dx, y + dy, h + dz)) } } } }
        set_many(&g, &mut e, cells.into_iter().map(|(x, y, z)| (x, y, z, air(z))));
    }
    row("2 000 digs, 1 m balls", &e);
    // 1 000 placed blocks of dry wood, 50 cm cubes, bonded.
    for i in 0..1_000u64 {
        let (x, y) = ((hash(12, i, 0, 0) % 10_000) as i64, (hash(12, i, 1, 0) % 10_000) as i64);
        let h = g.height(x, y);
        let mut cells = Vec::new();
        for dz in 1..=5 { for dy in 0..5 { for dx in 0..5 {
            let mut c = g.quiet(&Cell::solid_of(WOOD, 1000, 120, celsius(15), &g.subs), h + dz);
            c.bonds = (if dx < 4 { 1 } else { 0 }) | (if dy < 4 { 2 } else { 0 }) | (if dz < 5 { 4 } else { 0 });
            cells.push((x + dx, y + dy, h + dz, c));
        }}}
        set_many(&g, &mut e, cells.into_iter());
    }
    row("+ 1 000 placed blocks, 50 cm wood", &e);
    // 1 000 warm spots folded back from quiet bricks: their matter is as
    // generated, so they cost the edit log nothing; the heat goes coarse.
    let mut coarse = Coarse::new(16);
    for i in 0..1_000u64 {
        let (x, y) = ((hash(13, i, 0, 0) % 10_000) as i64, (hash(13, i, 1, 0) % 10_000) as i64);
        let k = [(x / 8) as i32, (y / 8) as i32, (g.height(x, y) / 8) as i32];
        let mut cells = e.apply(&g, k).to_cells();
        for c in cells.iter_mut() { if c.substance == NONE && !c.open_water() { c.energy = Energy(c.energy.0 + 3_000_000) } }
        e.fold(&g, k, &cells[..], &mut coarse);
    }
    row("+ 1 000 warm bricks folded (heat to the coarse field)", &e);
    let cb = coarse.export();
    println!("\nCoarse field (1.6 m) after those folds: {} cells stored, {} exported, {} in memory.", coarse.len(), mib(cb.len() as f64), mib(coarse.memory_bytes() as f64));
    let mut cfine = Coarse::new(4);
    for i in 0..1_000u64 {
        let (x, y) = ((hash(13, i, 0, 0) % 10_000) as i64, (hash(13, i, 1, 0) % 10_000) as i64);
        let k = [(x / 8) as i32, (y / 8) as i32, (g.height(x, y) / 8) as i32];
        let mut cells = e.apply(&g, k).to_cells();
        for c in cells.iter_mut() { if c.substance == NONE && !c.open_water() { c.energy = Energy(c.energy.0 + 3_000_000) } }
        e.clone().fold(&g, k, &cells[..], &mut cfine);
    }
    println!("The same at 40 cm: {} cells stored, {} exported.", cfine.len(), mib(cfine.export().len() as f64));
    let save = Save { gen: g.clone(), edits: e, coarse };
    println!("The whole save (seed, parameters, edits, 1.6 m coarse field): {}.", mib(save.export().len() as f64));

    // 4. Optional: a generated region stepped in fv-core.
    if step {
        let rx = g.river_x(4_000);
        let deep = std::env::var("FV_DEEP").is_ok();
        let corner = [((rx - 32) / 8) as i32, 500, if deep { 0 } else { ((g.height(rx + 40, 4_032) - 20) / 8) as i32 }];
        let night = std::env::var("FV_SKY").map_or(false, |v| v == "night");
        let mut p = Params::default();
        if let Ok(v) = std::env::var("FV_LAPSE") { p.climate.lapse_mk_per_km = v.parse().unwrap() }
        let gg = Generator::new(SEED, p);
        let w = gg.world(&Edits::new(), corner, if deep { [6, 6, 6] } else { [8, 8, 8] });
        let mut sim = Sim::new(w, if night { Sky::NIGHT } else { Sky::afternoon() });
        let t = Instant::now();
        let n: u64 = std::env::var("FV_TICKS").map_or(100, |v| v.parse().unwrap());
        let mut asleep = Vec::new();
        for t in 0..n { sim.step(); if t < 10 || t % 20 == 19 { asleep.push(sim.world.sleep.asleep) } }
        println!("\n## 4. A 6.4 m region on the river stepped in fv-core\n\n{} ticks, {:.0} ms/tick, books {} / {}, bricks asleep after ticks 1..10 then every 20 {:?} of {} ({}, lapse {} mK/km).",
            n, t.elapsed().as_secs_f64() * 1e3 / n as f64, sim.energy_gap(), sim.mass_gap(), asleep, sim.world.bricks(), if night { "night" } else { "afternoon sun" }, gg.params.climate.lapse_mk_per_km);
    }
}

/// Records many cells, generating each brick once.
fn set_many(g: &Generator, e: &mut Edits, cells: impl Iterator<Item = (i64, i64, i64, Cell)>) {
    let mut by: std::collections::BTreeMap<[i32; 3], Vec<(usize, Cell)>> = Default::default();
    for (x, y, z, c) in cells {
        let k = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        by.entry(k).or_default().push((l, c));
    }
    for (k, v) in by {
        let b = g.brick(k);
        for (l, c) in v { e.set_against(&b, k, l, c) }
    }
}
