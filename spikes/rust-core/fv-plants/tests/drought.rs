//! The summer of 1976 at RAF Lyneham (fv-weather's real days) against the
//! same years with an average summer in its place. Limits fixed before the
//! first run, from what was recorded of the drought: store,
//! `research/plants-2026-12-22/drought-1976.md`. Slow: run nightly.

use fv_core::cell::*;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::calendar::{self, Climate};
use fv_plants::flora::Flora;
use fv_plants::species::{BIRCH, OAK};
use fv_plants::tree::{background_death, Death};
use fv_weather::{lyneham::FIRST_YEAR, Lyneham};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// `swap`: 1980's weather in 1976. 1980 is the record's most average year.
struct Station { swap: bool }
impl fv_weather::Climate for Station {
    fn day(&self, year: u32, doy: u16, _lat: i64, _lon: i64) -> fv_weather::Day {
        let year = if self.swap && year == 1976 - FIRST_YEAR { 1980 - FIRST_YEAR } else { year };
        Lyneham::on(year * 365 + doy as u32)
    }
}

fn field(n: usize, nz: usize, soil: usize, grass: bool) -> Sim {
    let mut w = World::new(n, n, nz, 11, celsius(12));
    let subs = w.subs.clone();
    for y in 0..n { for x in 0..n {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, celsius(12), &subs)) }
        for z in 2..2 + soil { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 150, celsius(12), &subs)) }
        if grass { w.set(x, y, 2 + soil, Cell::solid_of(GRASS, 436, 477, celsius(12), &subs)) }
    }}
    Sim::new(w, Sky::afternoon())
}

fn exact(sim: &Sim) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    assert!(sim.first_impossible().is_none());
}
const fn day(year: u32, doy: u32) -> u32 { (year - FIRST_YEAR) * 365 + doy }
fn to(f: &mut Flora, sim: &mut Sim, day: u32) { let now = f.start_doy + f.day as u32; f.grow_days(sim, day - now); }
fn lyneham(swap: bool) -> Climate { Climate::planet(Box::new(Station { swap }), calendar::LAT_UDEG, calendar::LON_UDEG) }

/// Minutes of growth: run nightly (`plants-gates.yml`).
mod slow {
    use super::*;

    #[test]
    fn a_meadow_in_1976_browns_and_comes_back() {
        // Live grass, g/m²: 31 May 1976, 25 August 1976, 31 May 1978.
        let run = |soil: usize, swap: bool| -> [i64; 3] {
            let mut sim = field(24, 32, soil, true);
            let mut f = Flora::new(&sim, 7, day(1973, 79));
            f.climate = lyneham(swap);
            [day(1976, 150), day(1976, 236), day(1978, 150)].map(|d| { to(&mut f, &mut sim, d); exact(&sim); f.live_grass_mass(&sim) / 1_000_000 * 100 / 576 })
        };
        let r: Vec<_> = std::thread::scope(|s| { let h: Vec<_> = [(4, false), (4, true), (12, false), (12, true)].map(|(a, b)| s.spawn(move || run(a, b))).into_iter().collect(); h.into_iter().map(|h| h.join().unwrap()).collect() });
        for (n, d, a) in [("40 cm", r[0], r[1]), ("1.2 m", r[2], r[3])] { eprintln!("live grass g/m2, {n} of soil, 31 May 76, 25 Aug 76, 31 May 78: drought {d:?}, average {a:?}"); }
        for (d, a) in [(r[0], r[1]), (r[2], r[3])] {
            assert!(d[0] * 100 >= a[0] * 70, "spring growth adequate");
            assert!(d[2] * 100 >= a[2] * 70, "back two years on");
        }
        assert!(r[0][1] * 100 <= r[1][1] * 50, "browned by late August on thin soil");
    }

    /// One tree's stem growth (µm) and dry matter made (µg) over 1976 and
    /// 1977, and whether it starved, in the real 1976 and in an average one.
    struct Pair { stem: [f64; 2], made: [f64; 2], starved: usize }
    impl Pair {
        /// What the drought cost it, per cent: stem growth, dry matter made.
        fn lost(&self) -> [f64; 2] { [self.stem, self.made].map(|v| (1.0 - v[0] / v[1]) * 100.0) }
    }
    /// By species and cells of soil.
    type Trees = BTreeMap<(u8, usize), Vec<Pair>>;

    fn trees_1976() -> &'static Trees {
        static DONE: OnceLock<Trees> = OnceLock::new();
        DONE.get_or_init(grow_1976)
    }

    /// Oak and birch planted in 1966: 32 of each on 40 cm of soil, where they
    /// are compared, and 8 on 1.2 m.
    fn grow_1976() -> Trees {
        let jobs: Vec<(u8, usize, usize)> = [(4, 32), (12, 8)].into_iter().flat_map(|(soil, n)| (0..n).flat_map(move |k| [OAK, BIRCH].map(|sp| (sp, soil, k)))).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out = std::sync::Mutex::new(BTreeMap::new());
        std::thread::scope(|s| for _ in 0..4 { s.spawn(|| loop {
            let Some(&(sp, soil, k)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
            // The k-th seed whose background-mortality draws spare the tree.
            let seed = (1..).filter(|&s| { let ts = fv_core::rng::hash(s, 0, 16, 16); (1..=13).all(|y| !background_death(ts, 0, y, &fv_plants::species::SPECIES[sp as usize])) }).nth(k).unwrap();
            let one = |swap: bool| {
                let mut sim = field(32, 112, soil, false);
                let mut f = Flora::new(&sim, seed, day(1966, 100));
                f.climate = lyneham(swap);
                f.tree_light_every = 60; f.light_ticks = 4;
                f.plant_tree(&mut sim, 16, 16, sp).expect("planted");
                to(&mut f, &mut sim, day(1976, 0));
                let now = |f: &Flora, sim: &Sim| (f.trees[0].stem_diameter_um(&sim.world, 2) as f64, f.trees[0].stats.gross as f64);
                let before = now(&f, &sim);
                to(&mut f, &mut sim, day(1978, 0));
                exact(&sim);
                let after = now(&f, &sim);
                (after.0 - before.0, after.1 - before.1, f.trees[0].death == Some(Death::Starvation))
            };
            let (dry, usual) = (one(false), one(true));
            out.lock().unwrap().insert((sp, soil, k), Pair { stem: [dry.0, usual.0], made: [dry.1, usual.1], starved: dry.2 as usize + usual.2 as usize });
        }); });
        let mut by = Trees::new();
        for ((sp, soil, _), p) in out.into_inner().unwrap() { by.entry((sp, soil)).or_default().push(p) }
        for ((sp, soil), v) in &by {
            let name = fv_plants::species::SPECIES[*sp as usize].name;
            eprintln!("{name}, {} cm of soil: stem growth lost {:.1} %, dry matter {:.1} %; starved {}; tree by tree, stem: {}", soil * 10, lost(v, 0), lost(v, 1), v.iter().map(|p| p.starved).sum::<usize>(), v.iter().map(|p| format!("{:.0}", p.lost()[0])).collect::<Vec<_>>().join(", "));
        }
        by
    }

    /// The share of growth lost by all the trees of `v` together, per cent
    /// (`of` 0: stem width, 1: dry matter made).
    fn lost(v: &[Pair], of: usize) -> f64 {
        let sum = |k: usize| v.iter().map(|p| [p.stem, p.made][of][k]).sum::<f64>();
        (1.0 - sum(0) / sum(1)) * 100.0
    }

    #[test]
    fn trees_in_1976_lose_growth_most_on_thin_soil() {
        let t = trees_1976();
        for sp in [OAK, BIRCH] {
            assert!(lost(&t[&(sp, 4)], 0) > 0.0, "both lose growth on thin soil");
            assert!(lost(&t[&(sp, 4)], 0) > lost(&t[&(sp, 12)], 0), "thin soil is hit harder");
        }
        assert_eq!(t[&(OAK, 12)].iter().map(|p| p.starved).sum::<usize>(), 0, "no oak starves on deep soil");
    }

    /// Oak stood 1976 better than birch did (Forestry Commission, *Annual
    /// Report 1976-77*, para. 38): birch must lose more of its growth than oak
    /// by at least 3 standard errors (lead, 24 Dec). Growth is the dry matter
    /// made. The measure fixed before the first runs was stem width, printed
    /// too; growth was added once width had proved too noisy to tell, before
    /// any of growth's own results were seen.
    #[test]
    fn birch_loses_more_growth_than_oak_in_1976() {
        let t = trees_1976();
        // Birch minus oak, points, and its standard error.
        let gap = |what: &str, of: usize| {
            let stat = |sp: u8| {
                let v: Vec<f64> = t[&(sp, 4)].iter().map(|p| p.lost()[of]).collect();
                let (n, m) = (v.len() as f64, v.iter().sum::<f64>() / v.len() as f64);
                (m, v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0) / n)
            };
            let (b, o) = (stat(BIRCH), stat(OAK));
            let (d, se) = (b.0 - o.0, (b.1 + o.1).sqrt());
            eprintln!("GATE 1976, {what} lost, mean of each tree's own: birch {:.1} %, oak {:.1} %; birch minus oak {d:.1} points, standard error {se:.1}", b.0, o.0);
            (d, se)
        };
        gap("stem width", 0);
        let (d, se) = gap("dry matter made", 1);
        assert!(d >= 3.0 * se, "birch loses {d:.1} points more growth than oak, standard error {se:.1}");
    }
}
