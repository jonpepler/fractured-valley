//! Locates the largest dry hollows of test 3 (diagnostic): drydbg SEED [WINDOW].
use drainage::{gate::*, ground::*, plan::*, probe::*};
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let size: i64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(16_384);
    let plan = Arc::new(Plan::new(Config::plane(seed)));
    let (sx, sy) = first_continent(&plan);
    let (ci, cj) = coastal_cell(&plan, sx, sy);
    let g = Ground::new(plan.clone());
    let (rx, ry) = inland_river(&g, ci, cj);
    std::env::set_var("DRYDBG", "1");
    let s = spill_bound(&g, rx, ry, size, 2_048);
    println!("diff {} over {} dry {:?}", s.diff, s.over, &s.dry[..s.dry.len().min(5)]);
}
