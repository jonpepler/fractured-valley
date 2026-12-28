//! What a young birch is made of, against 180 measured ones up to 15 years
//! old (silver birch, Western Carpathians: *Plants* 2023, 12:1607, tables 1
//! to 3, 4 for all above ground, and A1, read). Limits fixed on 24 December 2026, before any tree here
//! was grown for it or any growth rule changed for it.
//!
//! Their equations give each part's dry mass, g, from the stem's diameter at
//! the foot, D0 mm, as b0 · D0^b1, and D0 from the diameter at breast height:
//! DBH = 0.611 · D0 − 6.627. (Ours flares at the foot, so D0 is worked out
//! from DBH.) Only trees inside their range count: DBH up to 61 mm.
//!
//! The limit is two standard errors of a mean of eight trees, from the
//! equations' own spread (relative RMSE in cross-validation, table A1): leaves
//! 61.6 %, roots 54.3 %, all above ground 48.3 %.
//!
//! Known gap: their stands stood mostly "on the edges of forest complexes and
//! had rather sparse canopies", with birch on top. Ours stands alone. No
//! figure for how much more leaf that is worth was found, so none is allowed.

use fv_plants::nursery::grow;
use fv_plants::species::BIRCH;

const TREES: u64 = 8;
/// Part, b0, b1, relative RMSE.
const LEAVES: (f64, f64, f64) = (0.068, 1.982, 0.616);
const ROOTS: (f64, f64, f64) = (0.059, 2.210, 0.543);
const ABOVE: (f64, f64, f64) = (0.112, 2.397, 0.483);

/// One tree: its age, stem at breast height (mm), each part's mass against the
/// equation's, and its store against the published shares (7.0 % of wood, 10.6
/// % of roots, 14.4 % of leaves: Martínez-Vilalta et al. 2016).
struct Birch { years: u32, dbh: i64, times: [f64; 3], stored: f64 }

/// Minutes of growth: run nightly (`plants-gates.yml`).
mod slow {
    use super::*;

    fn birches() -> &'static Vec<Birch> {
        static DONE: std::sync::OnceLock<Vec<Birch>> = std::sync::OnceLock::new();
        DONE.get_or_init(|| {
            let jobs: Vec<(u32, u64)> = [5, 6, 7, 8].into_iter().flat_map(|y| (1..=TREES).map(move |s| (y, s))).collect();
            let next = std::sync::atomic::AtomicUsize::new(0);
            let out = std::sync::Mutex::new(Vec::new());
            std::thread::scope(|s| for _ in 0..4 { s.spawn(|| loop {
                let Some(&(years, seed)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
                let g = grow(BIRCH, years, seed).stats;
                let d0 = (g.dbh_mm as f64 + 6.627) / 0.611;
                let of = |c: (f64, f64, f64), ug: i64| ug as f64 / 1e6 / (c.0 * d0.powf(c.1));
                let stored = g.reserve as f64 / (g.wood as f64 * 0.070 + g.roots as f64 * 0.106 + g.leaves as f64 * 0.144);
                out.lock().unwrap().push(Birch { years, dbh: g.dbh_mm as i64, times: [of(LEAVES, g.leaves), of(ROOTS, g.roots), of(ABOVE, g.wood + g.leaves)], stored });
            }); });
            let out = out.into_inner().unwrap();
            for years in [5, 6, 7, 8] {
                let v: Vec<_> = out.iter().filter(|t| t.years == years).collect();
                let mean = |f: &dyn Fn(&Birch) -> f64| v.iter().map(|t| f(t)).sum::<f64>() / v.len() as f64;
                eprintln!("GATE birch, {years} years, dbh {:.0} mm: times the measured mass: leaves {:.2}, roots {:.2}, above ground {:.2}; stored, times published shares {:.1}", mean(&|t| t.dbh as f64), mean(&|t| t.times[0]), mean(&|t| t.times[1]), mean(&|t| t.times[2]), mean(&|t| t.stored));
            }
            out
        })
    }

    /// Panics with every age whose mean is over the limit for part `k`.
    fn judge(k: usize, name: &str, spread: f64) {
        let mut wrong = Vec::new();
        for years in [5, 6, 7, 8] {
            let v: Vec<_> = birches().iter().filter(|t| t.years == years).collect();
            assert!(v.iter().all(|t| t.dbh <= 61), "{years} years: past the largest birch they measured");
            let n = v.len() as f64;
            let (mean, off) = (v.iter().map(|t| t.times[k]).sum::<f64>() / n, 2.0 * spread / n.sqrt());
            if (mean - 1.0).abs() > off { wrong.push(format!("{name} at {years} years: {mean:.2} times, limit {:.2} to {:.2}", 1.0 - off, 1.0 + off)) }
        }
        assert!(wrong.is_empty(), "not as measured: {}", wrong.join("; "));
    }

    /// A calibration, not an independent test: `tree::leaf_room` is the same
    /// equation.
    #[test]
    fn a_young_birch_carries_the_leaves_its_stem_does_in_the_field() { judge(0, "leaves", LEAVES.2) }

    /// Known gap (WO25, filed 24 December 2026): a little too heavy at 5 years,
    /// right from 6 to 8.
    #[test]
    #[should_panic(expected = "not as measured: above ground at 5 years")]
    fn a_young_birch_is_as_heavy_above_ground_as_measured() { judge(2, "above ground", ABOVE.2) }

    /// Known gap (WO25, filed 24 December 2026): 1.5 to 2.1 times the roots.
    #[test]
    #[should_panic(expected = "not as measured: roots at 5 years")]
    fn a_young_birch_has_the_roots_measured() { judge(1, "roots", ROOTS.2) }
}
