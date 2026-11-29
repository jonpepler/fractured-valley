//! Spike B: moving gas and fire across a level edge (brief 10, D2; the
//! owner's Appendix C matrix). Prints the tables in `results/spikeb.md`.
//!
//!     cargo run --release --bin spikeb
use world_scale::levels::*;
use world_scale::spikeb::*;

fn yes(b: bool) -> &'static str { if b { "**pass**" } else { "**FAIL**" } }
fn ign(r: &Row) -> String {
    if r.ign.lit_ref == 0 { return "–".into() }
    format!("{}/{} lit (ref {}), first at {} (s), delay mean {:+.1} / {:+}…{:+} steps", r.ign.lit, r.ign.cells, r.ign.lit_ref,
        r.first_far.map(|t| format!("{:.1}", (t + 1) as f64 * 0.2)).unwrap_or("never".into()), r.ign.mean_delay, r.ign.min_delay, r.ign.max_delay)
}
fn table(rows: &[Row], fields: &[usize], what: &str) {
    let gap_h: Vec<String> = fields.iter().map(|&f| format!("{} gap", FIELD[f])).collect();
    println!("| run | {} | mass / energy gap | min cell | soot L1 vs fine (ppm) | temp err max / mean (mK) | {what} | cell-steps (× uniform 10 cm) | ms | bricks refined |", gap_h.join(" | "));
    println!("|---|{}---|---|---|---|---|---|---|---|", "---|".repeat(fields.len()));
    for r in rows {
        let g: Vec<String> = fields.iter().map(|&f| r.field_gap[f].to_string()).collect();
        let extra = if what == "ignition beyond the edge" { ign(r) } else { format!("{}", r.burnt_ppm) };
        println!("| {} | {} | {} / {} | {} | {} | {} / {} | {} | {} ({:.2}×) | {} | {}–{} |", r.name, g.join(" | "), r.mass_gap, r.energy_gap, r.min, r.soot.l1_ppm, r.temp.0, r.temp.1, extra, r.cell_steps, r.cell_steps as f64 / (NFINE as f64 * 4.0 * r.steps as f64), r.ms, r.refined.0.min(r.refined.1), r.refined.1);
    }
    println!();
}

fn main() {
    let (fc, cc) = courant_bound(AMP, PERIOD);
    println!("Domain 9.6 × 3.2 × 3.2 m: {NCX}×{NCY}×{NCZ} coarse cells of 40 cm, {NFX}×{NFY}×{NFZ} = {NFINE} fine cells of 10 cm in {NB} bricks of 8³.");
    println!("Coarse step 200 ms, 4 fine substeps of 50 ms. Level edge at x = 4.8 m. Flow: one roll in x–z, swinging every 8 s; worst Σ|q| per cell {:.3} fine, {:.3} coarse (of 1).\n", fc as f64 / (1 << 20) as f64, cc as f64 / (1 << 20) as f64);

    let c = cycles(100);
    println!("### 1. Refine → coarsen cycles, static field\n");
    println!("- cycles: {} (each: coarsen all, refine a shifted patch, coarsen all, refine the first patch)", c.cycles);
    println!("- worst total gap, any field: {}; coarse level changed in {} of {} regrids", c.worst_total_gap, c.coarse_changed, 4 * c.cycles);
    println!("- state hash after 1 cycle {:016x}, after {}: {:016x} ({})", c.hash_after_1, c.cycles, c.hash_after_n, if c.hash_after_1 == c.hash_after_n { "identical" } else { "differs" });
    println!("- 10 cm detail lost on the first coarsen–refine (the A4 loss; then fixed): max {} mK per fine cell", c.detail_lost_mk);
    println!("- remainder moment per parent (x, y, z; units × eighths of a coarse cell, 200 000 flat parents): fair {:.2} / {:.2} / {:.2}; index order {:.1} / {:.1} / {:.1}\n",
        c.moment_fair[0], c.moment_fair[1], c.moment_fair[2], c.moment_index[0], c.moment_index[1], c.moment_index[2]);

    let s = soot_rows();
    println!("### 2. Soot carried through the level edge ({SOOT_STEPS} coarse steps, 20 s)\n");
    table(&s, &[SOOT, O2, HEAT], "burnt");
    let h = heat_rows();
    println!("### 3. Heat diffusion across the level edge, still air ({HEAT_STEPS} coarse steps, 20 s)\n");
    table(&h, &[HEAT], "burnt");
    let f = fire_rows();
    println!("### 4. Fire front crossing the level edge ({FIRE_STEPS} coarse steps, 24 s)\n");
    table(&f, &[SOOT], "ignition beyond the edge");
    let (r1, r2) = reactivation();
    println!("### 5. Right half held at 40 cm from {:.0} s to {:.0} s, then refined again\n", REACT_OFF as f64 * 0.2, REACT_ON as f64 * 0.2);
    table(&[r1, r2], &[SOOT], "ignition beyond the edge");
    let (g, det) = regrid_rows();
    println!("### 6. Regrid while the plume moves ({SOOT_STEPS} coarse steps); same run twice identical: {}\n", det);
    table(&g, &[SOOT, O2, HEAT], "burnt");
    let o = order_hashes(60);
    println!("### 7. Brick traversal order and partition (adaptive fire, 60 coarse steps)\n");
    println!("| order | final hash | every step equal to canonical |\n|---|---|---|");
    for (n, hs) in &o { println!("| {} | {:016x} | {} |", n, hs.last().unwrap(), yes(*hs == o[0].1)) }
    println!();
    let a = a5_rows();
    println!("### A5. AMR against sparse uniform 10 cm bricks (fire scene, {FIRE_STEPS} coarse steps)\n");
    table(&a, &[SOOT], "ignition beyond the edge");
}
