//! **Measures for the population gates (design note §6, `population-dynamics.md` §6,
//! `allometry-and-life-history.md` §6.3).** Reporting code only: it reads a [`Sim`] once a day and
//! never writes to it, so floats are allowed here. Nothing in this module runs per tick.
//!
//! - [`Recorder`]: ticked once per day by the caller. Keeps daily counts by species and age class,
//!   a late-winter census per year, births and deaths by cause per year (from [`Sim::stats`]
//!   deltas), the fox–prey biomass at each census, and daily position fixes per living animal.
//!   Fixes are held for the current year only: at each year's end they are turned into home ranges
//!   ([`HomeRange`]) and dropped, so memory stays bounded on long runs.
//! - Geometry: [`mcp95_area`] (95 % minimum convex polygon) and [`kde95_area`] (95 % fixed kernel
//!   with the reference bandwidth).
//! - Statistics over a census series: [`cv`], [`trend_slope`], [`regression`],
//!   [`density_dependence`], [`PopStats`].
//! - [`GateReport`] (one seed) and [`SeedSweep`] (several seeds, the 7-of-8 rule) with markdown
//!   tables.

use crate::sim::{Sim, Stats};
use crate::species::{ALL, FOX_I, HARE_I, ROE_I, TIT_I};
use crate::units::*;
use crate::world::Habitat;
use std::collections::HashMap;
use std::fmt::Write as _;

/// cm² per km² and per hectare.
pub const CM2_PER_KM2: f64 = 1.0e10;
pub const CM2_PER_HA: f64 = 1.0e8;
/// Day of the year the census is taken: late winter, after the bottleneck, before births.
pub const CENSUS_DOY: u32 = 60;
/// Fewest fixes in a year for a home range to be estimated.
pub const MIN_FIXES: usize = 30;
/// Burn-in years (1-based years 1–5 are burn-in; statistics start at year index 5).
pub const BURN_IN_YEARS: usize = 5;

// ---------------------------------------------------------------------------------------------
// Habitat areas
// ---------------------------------------------------------------------------------------------

/// Is this habitat suitable for the species (for density per km² of suitable habitat)?
/// Roe: wood, scrub, meadow, open. Hare: open, meadow. Fox: all land. Tit: wood and scrub.
pub fn suitable(sp: u8, h: Habitat) -> bool {
    use Habitat::*;
    match sp {
        ROE_I => matches!(h, Wood | Scrub | Meadow | Open),
        HARE_I => matches!(h, Open | Meadow),
        FOX_I => h != Water,
        TIT_I => matches!(h, Wood | Scrub),
        _ => false,
    }
}

/// Areas (km²): the whole valley and the suitable habitat per species.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Areas { pub valley_km2: f64, pub habitat_km2: [f64; 4] }
impl Areas {
    pub fn of(sim: &Sim) -> Areas {
        let v = &sim.valley;
        let tile_km2 = TILE_M2 as f64 / 1.0e6;
        let mut hab = [0f64; 4];
        for t in &v.tiles { for sp in 0..4u8 { if suitable(sp, t.hab) { hab[sp as usize] += tile_km2; } } }
        Areas { valley_km2: (v.w as f64) * (v.h as f64) * tile_km2, habitat_km2: hab }
    }
}

// ---------------------------------------------------------------------------------------------
// Recorder
// ---------------------------------------------------------------------------------------------

/// Living animals by species: `[juveniles, adults]`.
pub type DayCount = [[u32; 2]; 4];

/// One year's record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YearRec {
    /// Year index (0-based, `Sim::year`).
    pub year: u32,
    /// Adults per species on [`CENSUS_DOY`] (None if recording did not cover that day).
    pub census: Option<[u32; 4]>,
    /// At the census: fox live biomass and prey live biomass (g), by [`biomass`].
    pub fox_g: f64,
    pub prey_g: f64,
    /// The same by [`biomass_before`], so that earlier reports still compare.
    pub fox_before_g: f64,
    pub prey_before_g: f64,
    /// Flux over the year, from `Sim::stats` deltas between recorded days.
    pub births: [u32; 4],
    /// Deaths by species and cause (Hunger, Age, Killed, Left-is-unused: see `left`).
    pub deaths: [[u32; 4]; 4],
    pub arrived: [u32; 4],
    pub left: [u32; 4],
}

/// One animal's home range in one year, for one age class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HomeRange {
    pub id: u32,
    pub sp: u8,
    pub year: u32,
    pub adult: bool,
    pub fixes: usize,
    /// 95 % MCP and 95 % kernel (km²).
    pub mcp95_km2: f64,
    pub kde95_km2: f64,
}

struct Track { sp: u8, year: u32, adult: bool, fixes: Vec<(i32, i32)> }

/// Records a run once a day. Call [`Recorder::record_day`] after each day's ticks (any time of
/// day, but the same time each day); call [`Recorder::finish`] at the end to close the last
/// year's home ranges.
pub struct Recorder {
    /// A fix is kept every `fix_every` days (1 = daily, 2 = every other day).
    pub fix_every: u32,
    pub census_doy: u32,
    /// Burn-in years left out of the statistics (default [`BURN_IN_YEARS`]).
    pub burn_in: usize,
    pub areas: Areas,
    /// Day index (`Sim::day`) of the first recorded day, and counts for each recorded day.
    pub first_day: Option<u32>,
    pub days: Vec<DayCount>,
    pub years: Vec<YearRec>,
    pub ranges: Vec<HomeRange>,
    /// The most days on end with none of each species in the valley, if known (from the daily rows of a long run).
    pub longest_absence: Option<[u32; 4]>,
    tracks: HashMap<(u32, bool), Track>,
    last_stats: Stats,
    last_day: Option<u32>,
}

fn year_mut(years: &mut Vec<YearRec>, y: u32) -> &mut YearRec {
    if years.last().map(|r| r.year) != Some(y) { years.push(YearRec { year: y, ..Default::default() }); }
    years.last_mut().unwrap()
}

impl Recorder {
    pub fn new(sim: &Sim) -> Recorder {
        Recorder {
            fix_every: 1, census_doy: CENSUS_DOY, burn_in: BURN_IN_YEARS, areas: Areas::of(sim), first_day: None, longest_absence: None,
            days: vec![], years: vec![], ranges: vec![], tracks: HashMap::new(),
            last_stats: sim.stats.clone(), last_day: None,
        }
    }
    /// A recorder rebuilt from a run's saved records (years and closed home ranges), for
    /// [`Recorder::report`] without the sim (`examples/gate_report.rs`).
    pub fn from_records(areas: Areas, years: Vec<YearRec>, ranges: Vec<HomeRange>) -> Recorder {
        Recorder {
            fix_every: 1, census_doy: CENSUS_DOY, burn_in: BURN_IN_YEARS, areas, first_day: None, longest_absence: None,
            days: vec![], years, ranges, tracks: HashMap::new(), last_stats: Stats::default(), last_day: None,
        }
    }
    /// Keep a fix every `n` days (memory on long, crowded runs).
    pub fn with_fix_every(mut self, n: u32) -> Recorder { self.fix_every = n.max(1); self }

    /// Record the day the sim is in. A second call on the same day does nothing.
    pub fn record_day(&mut self, sim: &Sim) {
        let day = sim.day();
        if self.last_day == Some(day) { return; }
        let (year, doy, tick) = (sim.year(), sim.doy(), sim.tick);
        // A new year: close the previous year's tracks into home ranges.
        if let Some(ld) = self.last_day { if ld / YEAR_D != year { self.close_tracks(); } }
        self.last_day = Some(day);
        if self.first_day.is_none() { self.first_day = Some(day); }

        // Counts and fixes.
        let mut c: DayCount = [[0; 2]; 4];
        let take_fix = day % self.fix_every == 0;
        for a in &sim.animals {
            let adult = a.mature(tick);
            c[a.sp as usize][adult as usize] += 1;
            if take_fix {
                let t = self.tracks.entry((a.id, adult)).or_insert_with(|| Track { sp: a.sp, year, adult, fixes: Vec::new() });
                t.fixes.push((a.x, a.y));
            }
        }
        self.days.push(c);

        // Flux since the last record.
        let s = &sim.stats; let l = &self.last_stats;
        let yr = year_mut(&mut self.years, year);
        for sp in 0..4 {
            yr.births[sp] += s.births[sp] - l.births[sp];
            yr.arrived[sp] += s.arrived[sp] - l.arrived[sp];
            yr.left[sp] += s.left[sp] - l.left[sp];
            for k in 0..4 { yr.deaths[sp][k] += s.deaths[sp][k] - l.deaths[sp][k]; }
        }
        self.last_stats = s.clone();

        // The census.
        if doy == self.census_doy {
            let mut n = [0u32; 4];
            for sp in 0..4 { n[sp] = c[sp][1]; }
            let ((fox_g, prey_g), (fox_before_g, prey_before_g)) = (biomass(sim), biomass_before(sim));
            let yr = year_mut(&mut self.years, year);
            yr.census = Some(n); yr.fox_g = fox_g; yr.prey_g = prey_g; yr.fox_before_g = fox_before_g; yr.prey_before_g = prey_before_g;
        }
    }

    /// Close the current year's tracks into home ranges (call once at the end of a run).
    pub fn finish(&mut self) { self.close_tracks(); }

    fn close_tracks(&mut self) {
        let mut keys: Vec<_> = self.tracks.keys().copied().collect();
        keys.sort();
        for k in keys {
            let t = self.tracks.remove(&k).unwrap();
            if t.fixes.len() < MIN_FIXES { continue; }
            self.ranges.push(HomeRange {
                id: k.0, sp: t.sp, year: t.year, adult: t.adult, fixes: t.fixes.len(),
                mcp95_km2: mcp95_area(&t.fixes) / CM2_PER_KM2,
                kde95_km2: kde95_area(&t.fixes) / CM2_PER_KM2,
            });
        }
    }

    /// The census series (adults) for a species, one value per year that has a census, with the
    /// year indices.
    pub fn census(&self, sp: u8) -> Vec<(u32, f64)> {
        self.years.iter().filter_map(|y| y.census.map(|c| (y.year, c[sp as usize] as f64))).collect()
    }

    /// Fixes held for the current (open) year: (id, adult) → (species, fixes).
    pub fn open_fixes(&self) -> impl Iterator<Item = (u32, bool, u8, &[(i32, i32)])> {
        self.tracks.iter().map(|(k, t)| (k.0, k.1, t.sp, t.fixes.as_slice()))
    }

    /// Evaluate the gates for this run. `n_star`: carrying capacity per species from the books, if
    /// known (the explosion gate is n/a without it).
    pub fn report(&self, seed: u64, n_star: Option<[f64; 4]>) -> GateReport {
        let mut species = Vec::with_capacity(4);
        for sp in 0..4u8 {
            let series = self.census(sp);
            let ns: Vec<f64> = series.iter().map(|p| p.1).collect();
            let st = PopStats::of_with(&ns, n_star.map(|a| a[sp as usize]), self.burn_in);
            let w = stat_window(ns.len(), self.burn_in);
            let hab = self.areas.habitat_km2[sp as usize];
            // Tit gate is in breeding pairs; the others in individuals.
            let per = if sp == TIT_I { 0.5 } else { 1.0 };
            let dens_hab = mean(&ns[w.clone()]).map(|m| m * per / hab.max(1e-12));
            let dens_valley = mean(&ns[w.clone()]).map(|m| m / self.areas.valley_km2.max(1e-12));
            let scale = if sp == TIT_I { CM2_PER_HA / CM2_PER_KM2 } else { 1.0 };
            let adult_hr: Vec<&HomeRange> = self.ranges.iter().filter(|r| r.sp == sp && r.adult).collect();
            let kde: Vec<f64> = adult_hr.iter().map(|r| r.kde95_km2 / scale).collect();
            let mcp: Vec<f64> = adult_hr.iter().map(|r| r.mcp95_km2 / scale).collect();
            let g = &GATES[sp as usize];
            let mut checks = vec![
                Check::range("density", dens_hab, g.density.0, g.density.1),
                Check::range("home range (kernel median)", quartiles(&kde).map(|q| q.1), g.home_range.0, g.home_range.1),
                Check::max("CV", st.cv, g.cv_max),
                Check::max("|trend|", st.trend.map(f64::abs), 0.07),
                // **Extinction (lead's ruling, 24 Dec 2026):** a species may be missing for up to a year. The open edge
                // (`sim::EDGE`) brings animals in at fixed rates that take no account of who is here, for foxes about 2.3
                // young a year, September to February, two males to a female: that is how land round a valley
                // refills it, and it is **purely modelled border inflow**, not a rescue. So a spell without a species is
                // reported each time (`examples/gate_report.rs`) and fails past a year. (Without daily rows, by the
                // yearly census as before.)
                Check::flag("no extinction", match self.longest_absence {
                    Some(l) => Some(l[sp as usize] <= YEAR_D),
                    None => if ns.is_empty() { None } else { Some(!st.extinct) },
                }),
                Check::max("max / N*", st.max_over_nstar, 3.0),
            ];
            if let Some(a) = g.amplitude_max { checks.push(Check::max("max / min", st.amplitude, a)); }
            if sp == FOX_I {
                let r = self.fox_prey_ratio();
                checks.push(Check::range("fox / prey biomass", r, FOX_PREY_RATIO / 3.0, FOX_PREY_RATIO * 3.0));
            }
            species.push(SpeciesReport {
                sp, name: ALL[sp as usize].name, census: ns, years: series.iter().map(|p| p.0).collect(),
                density_hab: dens_hab, density_valley: dens_valley, habitat_km2: hab,
                hr_kde: quartiles(&kde), hr_mcp: quartiles(&mcp), hr_n: kde.len(), hr_unit: if sp == TIT_I { "ha" } else { "km²" },
                stats: st, checks,
            });
        }
        GateReport { seed, years: self.years.len(), valley_km2: self.areas.valley_km2, species, fox_prey_before: self.fox_prey_before() }
    }

    /// Fox biomass / prey biomass, mean over census years in the window (None if no prey).
    pub fn fox_prey_ratio(&self) -> Option<f64> { self.census_ratio(|y| (y.fox_g, y.prey_g)) }

    /// The same as it was summed until 27 December 2026 ([`biomass_before`]). Shown beside the other, never gated.
    pub fn fox_prey_before(&self) -> Option<f64> { self.census_ratio(|y| (y.fox_before_g, y.prey_before_g)) }

    fn census_ratio(&self, of: impl Fn(&YearRec) -> (f64, f64)) -> Option<f64> {
        let ys: Vec<&YearRec> = self.years.iter().filter(|y| y.census.is_some()).collect();
        let w = stat_window(ys.len(), self.burn_in);
        let r: Vec<f64> = ys[w].iter().map(|y| of(y)).filter(|g| g.1 > 0.0).map(|g| g.0 / g.1).collect();
        mean(&r)
    }
}

/// Fox live biomass and prey live biomass (g) now, counted as the source of the limit counts it ([`FOX_PREY_RATIO`]): live weight times numbers of
/// the common prey. That is voles and rabbits, over half of what our foxes eat, with hares and young roe. Weights are `Animal::weight_g`,
/// which gives fat its own weight; fields are four grams alive for each of dry matter.
pub fn biomass(sim: &Sim) -> (f64, f64) {
    let (mut fox, mut prey) = (0f64, 0f64);
    for a in &sim.animals {
        let g = a.weight_g() as f64;
        match a.sp {
            FOX_I => fox += g,
            HARE_I => prey += g,
            ROE_I if !a.mature(sim.tick) => prey += g,
            _ => {}
        }
    }
    let fields_mg: i64 = sim.valley.tiles.iter().map(|t| t.voles + t.rabbits).sum();
    (fox, prey + fields_mg as f64 * 4.0 / MG as f64)
}

/// The same as it was summed until 27 December 2026: without rabbits, and with fat weighed as wet lean (`Animal::live_g`). Only for comparing
/// with earlier reports.
pub fn biomass_before(sim: &Sim) -> (f64, f64) {
    let (mut fox, mut prey) = (0f64, 0f64);
    for a in &sim.animals {
        let g = a.live_g() as f64;
        match a.sp {
            FOX_I => fox += g,
            HARE_I => prey += g,
            ROE_I if !a.mature(sim.tick) => prey += g,
            _ => {}
        }
    }
    let voles_mg: i64 = sim.valley.tiles.iter().map(|t| t.voles).sum();
    prey += voles_mg as f64 * 4.0 / MG as f64;
    (fox, prey)
}

/// The year indices statistics use: years after the burn-in (6.. 1-based with the default 5) when
/// at least 3 exist, else all; at most up to year 20.
pub fn stat_window(n: usize, burn_in: usize) -> std::ops::Range<usize> {
    if n >= burn_in + 3 { burn_in..n.min(20) } else { 0..n }
}

// ---------------------------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------------------------

/// Convex hull (monotone chain), counter-clockwise, no collinear points.
pub fn convex_hull(pts: &[(i32, i32)]) -> Vec<(i64, i64)> {
    let mut p: Vec<(i64, i64)> = pts.iter().map(|&(x, y)| (x as i64, y as i64)).collect();
    p.sort(); p.dedup();
    if p.len() < 3 { return p; }
    let cross = |o: (i64, i64), a: (i64, i64), b: (i64, i64)| (a.0 - o.0) as i128 * (b.1 - o.1) as i128 - (a.1 - o.1) as i128 * (b.0 - o.0) as i128;
    let mut h: Vec<(i64, i64)> = Vec::with_capacity(2 * p.len());
    for &q in &p { while h.len() >= 2 && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0 { h.pop(); } h.push(q); }
    let lo = h.len() + 1;
    for &q in p.iter().rev().skip(1) { while h.len() >= lo && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0 { h.pop(); } h.push(q); }
    h.pop();
    h
}

/// Area of a polygon (shoelace), in the points' units squared.
pub fn polygon_area(h: &[(i64, i64)]) -> f64 {
    if h.len() < 3 { return 0.0; }
    let mut s: i128 = 0;
    for i in 0..h.len() { let (a, b) = (h[i], h[(i + 1) % h.len()]); s += a.0 as i128 * b.1 as i128 - b.0 as i128 * a.1 as i128; }
    (s.abs() as f64) / 2.0
}

/// 95 % minimum convex polygon (cm²): drop the 5 % of fixes farthest from the centroid, then the
/// hull of the rest.
pub fn mcp95_area(pts: &[(i32, i32)]) -> f64 { mcp_area(pts, 0.95) }
pub fn mcp_area(pts: &[(i32, i32)], keep: f64) -> f64 {
    if pts.len() < 3 { return 0.0; }
    let n = pts.len() as f64;
    let cx = pts.iter().map(|p| p.0 as f64).sum::<f64>() / n;
    let cy = pts.iter().map(|p| p.1 as f64).sum::<f64>() / n;
    let mut d: Vec<(f64, (i32, i32))> = pts.iter().map(|&p| ((p.0 as f64 - cx).powi(2) + (p.1 as f64 - cy).powi(2), p)).collect();
    d.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let k = ((n * keep).ceil() as usize).clamp(3, pts.len());
    let kept: Vec<(i32, i32)> = d[..k].iter().map(|e| e.1).collect();
    polygon_area(&convex_hull(&kept))
}

/// Reference bandwidth h_ref = σ · n^(−1/6), σ = √((σx² + σy²)/2) (Worton 1989). cm.
pub fn h_ref(pts: &[(i32, i32)]) -> f64 {
    let n = pts.len() as f64;
    if n < 2.0 { return 0.0; }
    let mx = pts.iter().map(|p| p.0 as f64).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1 as f64).sum::<f64>() / n;
    let vx = pts.iter().map(|p| (p.0 as f64 - mx).powi(2)).sum::<f64>() / (n - 1.0);
    let vy = pts.iter().map(|p| (p.1 as f64 - my).powi(2)).sum::<f64>() / (n - 1.0);
    ((vx + vy) / 2.0).sqrt() * n.powf(-1.0 / 6.0)
}

/// 95 % fixed-kernel home range (cm²): a bivariate Gaussian kernel with bandwidth [`h_ref`]
/// evaluated on a grid; the area of the highest-density cells holding 95 % of the volume.
pub fn kde95_area(pts: &[(i32, i32)]) -> f64 { kde_area(pts, 0.95) }
pub fn kde_area(pts: &[(i32, i32)], level: f64) -> f64 {
    let h = h_ref(pts);
    if pts.len() < 3 || h <= 0.0 { return 0.0; }
    let reach = 4.0 * h;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in pts { let (x, y) = (x as f64, y as f64); x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); }
    x0 -= reach; y0 -= reach; x1 += reach; y1 += reach;
    // Cells: at most 200 across the larger side, and no finer than h/4.
    let cell = ((x1 - x0).max(y1 - y0) / 200.0).max(h / 4.0);
    let (nx, ny) = (((x1 - x0) / cell).ceil() as usize + 1, ((y1 - y0) / cell).ceil() as usize + 1);
    let mut g = vec![0f64; nx * ny];
    let r = (reach / cell).ceil() as i64;
    let inv = 1.0 / (2.0 * h * h);
    for &(px, py) in pts {
        let (fx, fy) = ((px as f64 - x0) / cell, (py as f64 - y0) / cell);
        let (cx, cy) = (fx.round() as i64, fy.round() as i64);
        for j in (cy - r).max(0)..=(cy + r).min(ny as i64 - 1) {
            let dy = (j as f64 - fy) * cell;
            for i in (cx - r).max(0)..=(cx + r).min(nx as i64 - 1) {
                let dx = (i as f64 - fx) * cell;
                let d2 = dx * dx + dy * dy;
                if d2 <= reach * reach { g[j as usize * nx + i as usize] += (-d2 * inv).exp(); }
            }
        }
    }
    let total: f64 = g.iter().sum();
    if total <= 0.0 { return 0.0; }
    g.sort_by(|a, b| b.partial_cmp(a).unwrap());
    let mut acc = 0.0; let mut k = 0usize;
    for v in &g { if acc >= level * total { break; } acc += v; k += 1; }
    k as f64 * cell * cell
}

// ---------------------------------------------------------------------------------------------
// Statistics
// ---------------------------------------------------------------------------------------------

pub fn mean(v: &[f64]) -> Option<f64> { if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) } }

/// Coefficient of variation: sample SD (n − 1) over the mean. None with < 2 values or mean 0.
pub fn cv(v: &[f64]) -> Option<f64> {
    if v.len() < 2 { return None; }
    let m = mean(v)?;
    if m == 0.0 { return None; }
    let var = v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64;
    Some(var.sqrt() / m)
}

/// Median and quartiles (25 %, 50 %, 75 %) by linear interpolation.
pub fn quartiles(v: &[f64]) -> Option<(f64, f64, f64)> {
    if v.is_empty() { return None; }
    let mut s = v.to_vec(); s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| { let r = p * (s.len() - 1) as f64; let (i, f) = (r.floor() as usize, r.fract()); if i + 1 < s.len() { s[i] + (s[i + 1] - s[i]) * f } else { s[i] } };
    Some((q(0.25), q(0.5), q(0.75)))
}

/// Ordinary least squares y = a + b·x.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Regression { pub slope: f64, pub intercept: f64, pub se: f64, pub n: usize, pub ci95: (f64, f64) }
impl Regression {
    /// Negative, with a 95 % CI that excludes 0.
    pub fn significantly_negative(&self) -> bool { self.ci95.1 < 0.0 }
}

/// Two-sided 97.5 % quantile of Student's t.
fn t975(df: usize) -> f64 {
    const T: [f64; 30] = [12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160, 2.145, 2.131,
        2.120, 2.110, 2.101, 2.093, 2.086, 2.080, 2.074, 2.069, 2.064, 2.060, 2.056, 2.052, 2.048, 2.045, 2.042];
    if df == 0 { f64::INFINITY } else if df <= 30 { T[df - 1] } else if df <= 60 { 2.00 } else { 1.96 }
}

pub fn regression(x: &[f64], y: &[f64]) -> Option<Regression> {
    let n = x.len().min(y.len());
    if n < 3 { return None; }
    let (mx, my) = (mean(&x[..n])?, mean(&y[..n])?);
    let sxx: f64 = x[..n].iter().map(|v| (v - mx).powi(2)).sum();
    if sxx == 0.0 { return None; }
    let sxy: f64 = (0..n).map(|i| (x[i] - mx) * (y[i] - my)).sum();
    let b = sxy / sxx; let a = my - b * mx;
    let rss: f64 = (0..n).map(|i| (y[i] - a - b * x[i]).powi(2)).sum();
    let se = (rss / (n - 2) as f64 / sxx).sqrt();
    let t = t975(n - 2);
    Some(Regression { slope: b, intercept: a, se, n, ci95: (b - t * se, b + t * se) })
}

/// ln N with zeros taken as 0.5 (so a series that touches 0 still has a slope; extinction is
/// flagged separately).
fn ln_n(n: f64) -> f64 { n.max(0.5).ln() }

/// Log-linear trend: slope of ln N on year over the last `last` values (per year).
pub fn trend_slope(series: &[f64], last: usize) -> Option<f64> {
    let s = &series[series.len().saturating_sub(last)..];
    let x: Vec<f64> = (0..s.len()).map(|i| i as f64).collect();
    let y: Vec<f64> = s.iter().map(|&n| ln_n(n)).collect();
    regression(&x, &y).map(|r| r.slope)
}

/// Density dependence pooled over series (seeds): r_t = ln(N_{t+1}/N_t) against N_t, over pairs
/// where both counts are above 0.
pub fn density_dependence(series: &[&[f64]]) -> Option<Regression> {
    let (mut x, mut y) = (vec![], vec![]);
    for s in series {
        for t in 0..s.len().saturating_sub(1) {
            if s[t] > 0.0 && s[t + 1] > 0.0 { x.push(s[t]); y.push((s[t + 1] / s[t]).ln()); }
        }
    }
    regression(&x, &y)
}

/// Statistics of one census series.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PopStats {
    /// Mean over the window (years 6–20, or all when the run is short).
    pub mean: Option<f64>,
    /// CV over the window.
    pub cv: Option<f64>,
    /// ln-N slope over the last 10 years.
    pub trend: Option<f64>,
    /// Any census at 0.
    pub extinct: bool,
    /// Largest census / N*.
    pub max_over_nstar: Option<f64>,
    /// max / min over the window (None if min is 0).
    pub amplitude: Option<f64>,
    /// r_t against N_t for this series alone.
    pub dd: Option<Regression>,
}
impl PopStats {
    pub fn of(series: &[f64], n_star: Option<f64>) -> PopStats { Self::of_with(series, n_star, BURN_IN_YEARS) }
    pub fn of_with(series: &[f64], n_star: Option<f64>, burn_in: usize) -> PopStats {
        let w = &series[stat_window(series.len(), burn_in)];
        let mx = series.iter().cloned().fold(f64::NAN, f64::max);
        let (wmax, wmin) = (w.iter().cloned().fold(f64::NAN, f64::max), w.iter().cloned().fold(f64::NAN, f64::min));
        PopStats {
            mean: mean(w),
            cv: cv(w),
            trend: trend_slope(series, 10),
            extinct: series.iter().any(|&n| n <= 0.0),
            max_over_nstar: match n_star { Some(k) if k > 0.0 && !series.is_empty() => Some(mx / k), _ => None },
            amplitude: if w.is_empty() || wmin <= 0.0 { None } else { Some(wmax / wmin) },
            dd: density_dependence(&[series]),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Gates
// ---------------------------------------------------------------------------------------------

/// The design note's gates per species.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    /// Per km² of suitable habitat (tit: breeding pairs per km² of wood and scrub).
    pub density: (f64, f64),
    /// 95 % kernel over a year: km² (tit: ha).
    pub home_range: (f64, f64),
    pub cv_max: f64,
    /// max/min over years 6–20 (large herbivores 5, small mammals 20).
    pub amplitude_max: Option<f64>,
}
pub const GATES: [Gate; 4] = [
    Gate { density: (4.5, 74.0), home_range: (0.3, 2.0), cv_max: 0.6, amplitude_max: Some(5.0) },
    Gate { density: (3.0, 70.0), home_range: (0.1, 0.5), cv_max: 1.0, amplitude_max: Some(20.0) },
    Gate { density: (0.5, 3.0), home_range: (0.5, 10.0), cv_max: 0.8, amplitude_max: None },
    Gate { density: (50.0, 300.0), home_range: (0.3, 2.3), cv_max: 1.0, amplitude_max: None },
];
/// Carbone & Gittleman 2002, *Science* 295: 2273-2276 [V, abstract; methods from a search's extract]: carnivore biomass ≈ 0.9 % of prey biomass
/// (gate: within ×3 [U]). Their prey biomass is body weight times density, of the common prey, mostly 70 % or more of the diet. No season was
/// found stated; ours is late winter, when prey is fewest. Red foxes are not among the 11 species of the later set (Carbone et al. 2011,
/// *Biol. Lett.* 7: 312-315 [S]); arctic foxes and coyotes are.
pub const FOX_PREY_RATIO: f64 = 0.009;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict { Pass, Fail, NA }

#[derive(Clone, Debug)]
pub struct Check { pub name: &'static str, pub value: Option<f64>, pub limit: String, pub verdict: Verdict }
impl Check {
    fn range(name: &'static str, v: Option<f64>, lo: f64, hi: f64) -> Check {
        Check { name, value: v, limit: format!("{} – {}", num(lo), num(hi)), verdict: v.map_or(Verdict::NA, |v| if v >= lo && v <= hi { Verdict::Pass } else { Verdict::Fail }) }
    }
    fn max(name: &'static str, v: Option<f64>, hi: f64) -> Check {
        Check { name, value: v, limit: format!("≤ {}", num(hi)), verdict: v.map_or(Verdict::NA, |v| if v <= hi { Verdict::Pass } else { Verdict::Fail }) }
    }
    fn flag(name: &'static str, ok: Option<bool>) -> Check {
        Check { name, value: ok.map(|b| if b { 1.0 } else { 0.0 }), limit: "yes".into(), verdict: ok.map_or(Verdict::NA, |b| if b { Verdict::Pass } else { Verdict::Fail }) }
    }
}

fn num(v: f64) -> String {
    let a = v.abs();
    if a == 0.0 { "0".into() } else if a >= 100.0 { format!("{v:.0}") } else if a >= 1.0 { format!("{v:.2}") } else if a >= 0.001 { format!("{v:.3}") } else { format!("{v:.2e}") }
}
fn opt(v: Option<f64>) -> String { v.map_or("–".into(), num) }
fn q3(q: Option<(f64, f64, f64)>) -> String { q.map_or("–".into(), |q| format!("{} ({}–{})", num(q.1), num(q.0), num(q.2))) }

#[derive(Clone, Debug)]
pub struct SpeciesReport {
    pub sp: u8,
    pub name: &'static str,
    /// Census adults per census year, and the year indices.
    pub census: Vec<f64>,
    pub years: Vec<u32>,
    /// Mean census density over the window: per km² suitable habitat (tit: pairs) and per km² of
    /// valley (individuals).
    pub density_hab: Option<f64>,
    pub density_valley: Option<f64>,
    pub habitat_km2: f64,
    /// Adult home ranges: quartiles (25, 50, 75 %) of 95 % kernel and 95 % MCP, count, unit.
    pub hr_kde: Option<(f64, f64, f64)>,
    pub hr_mcp: Option<(f64, f64, f64)>,
    pub hr_n: usize,
    pub hr_unit: &'static str,
    pub stats: PopStats,
    pub checks: Vec<Check>,
}
impl SpeciesReport {
    /// Every check passed (an n/a check is not a pass).
    pub fn passed(&self) -> bool { self.checks.iter().all(|c| c.verdict == Verdict::Pass) }
}

/// The gates for one seed.
#[derive(Clone, Debug)]
pub struct GateReport { pub seed: u64, pub years: usize, pub valley_km2: f64, pub species: Vec<SpeciesReport>, /** [`Recorder::fox_prey_before`]. */ pub fox_prey_before: Option<f64> }

impl GateReport {
    pub fn markdown(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "### Seed {} — {} years recorded, valley {} km²\n", self.seed, self.years, num(self.valley_km2));
        let _ = writeln!(s, "| Species | Census (adults, by year) | Density /km² habitat | /km² valley | HR kernel 95 % median (IQR) | HR MCP 95 % | n HR | CV | trend /yr | DD slope |");
        let _ = writeln!(s, "|---|---|---|---|---|---|---|---|---|---|");
        for r in &self.species {
            let census: Vec<String> = r.census.iter().map(|v| format!("{v:.0}")).collect();
            let unit = if r.sp == TIT_I { " pairs" } else { "" };
            let _ = writeln!(s, "| {} | {} | {}{} ({} km²) | {} | {} {} | {} {} | {} | {} | {} | {} |",
                r.name, census.join(" "), opt(r.density_hab), unit, num(r.habitat_km2), opt(r.density_valley),
                q3(r.hr_kde), r.hr_unit, q3(r.hr_mcp), r.hr_unit, r.hr_n, opt(r.stats.cv), opt(r.stats.trend), opt(r.stats.dd.map(|d| d.slope)));
        }
        let _ = writeln!(s, "\n| Species | Check | Value | Gate | Result |\n|---|---|---|---|---|");
        for r in &self.species {
            for c in &r.checks {
                let v = if c.name == "no extinction" { c.value.map_or("–".into(), |v| if v > 0.0 { "yes".into() } else { "no".into() }) } else { opt(c.value) };
                let _ = writeln!(s, "| {} | {} | {} | {} | {} |", r.name, c.name, v, c.limit, match c.verdict { Verdict::Pass => "pass", Verdict::Fail => "**FAIL**", Verdict::NA => "n/a" });
            }
            if r.sp == FOX_I {
                let _ = writeln!(s, "| {} | fox / prey biomass, as summed until 27 December 2026 (no rabbits, fat weighed as wet lean): only to compare with earlier reports | {} | – | – |", r.name, opt(self.fox_prey_before));
            }
            let _ = writeln!(s, "| {} | **all** | | | {} |", r.name, if r.passed() { "pass" } else { "**not passed**" });
        }
        s
    }
}

/// Several seeds: the gate-level rules.
#[derive(Clone, Debug)]
pub struct SweepSpecies {
    pub name: &'static str,
    /// Seeds passing every check, and seeds run.
    pub seeds_passed: usize,
    pub seeds: usize,
    /// Largest / smallest per-seed mean census (≤ 3).
    pub mean_ratio: Option<f64>,
    /// r_t on N_t pooled over seeds (must be negative with a CI excluding 0).
    pub dd: Option<Regression>,
    pub pass: bool,
}

pub struct SeedSweep { pub reports: Vec<GateReport>, pub species: Vec<SweepSpecies> }

impl SeedSweep {
    /// The required passing seeds: 7 of 8, scaled (n − ⌊n/8⌋, at least 1).
    pub fn required(n: usize) -> usize { (n - n / 8).max(1) }

    pub fn new(reports: Vec<GateReport>) -> SeedSweep {
        let n = reports.len();
        let mut species = vec![];
        for k in 0..4 {
            let rs: Vec<&SpeciesReport> = reports.iter().filter_map(|r| r.species.get(k)).collect();
            let passed = rs.iter().filter(|r| r.passed()).count();
            let means: Vec<f64> = rs.iter().filter_map(|r| r.stats.mean).collect();
            let (mx, mn) = (means.iter().cloned().fold(f64::NAN, f64::max), means.iter().cloned().fold(f64::NAN, f64::min));
            let mean_ratio = if means.len() == n && n > 0 && mn > 0.0 { Some(mx / mn) } else { None };
            let series: Vec<&[f64]> = rs.iter().map(|r| r.census.as_slice()).collect();
            let dd = density_dependence(&series);
            let pass = n > 0 && passed >= Self::required(n) && mean_ratio.map_or(false, |r| r <= 3.0) && dd.map_or(false, |d| d.significantly_negative());
            species.push(SweepSpecies { name: ALL[k].name, seeds_passed: passed, seeds: n, mean_ratio, dd, pass });
        }
        SeedSweep { reports, species }
    }

    pub fn markdown(&self) -> String {
        let mut s = String::new();
        let n = self.reports.len();
        let _ = writeln!(s, "### Across {} seeds (need {} passing)\n", n, Self::required(n.max(1)));
        let _ = writeln!(s, "| Species | Seeds passing | Seed means max/min (≤ 3) | Pooled DD slope (95 % CI) | Result |\n|---|---|---|---|---|");
        for sp in &self.species {
            let dd = sp.dd.map_or("–".into(), |d| format!("{} ({} – {}), n {}", num(d.slope), num(d.ci95.0), num(d.ci95.1), d.n));
            let _ = writeln!(s, "| {} | {} / {} | {} | {} | {} |", sp.name, sp.seeds_passed, sp.seeds, opt(sp.mean_ratio), dd, if sp.pass { "pass" } else { "**not passed**" });
        }
        s
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Foxes against their prey: rabbits count as prey and fat by its own weight, and the sum from before is kept beside it.
    #[test]
    fn foxes_are_weighed_against_all_their_common_prey() {
        let mut s = Sim::new(3, 60, 60);
        let c = s.valley.width_cm() / 2;
        s.place(FOX_I, false, 800, c, c);
        s.place(HARE_I, true, 800, c, c);
        let sum = |f: &dyn Fn(&crate::world::Tile) -> i64| s.valley.tiles.iter().map(|t| f(t)).sum::<i64>() as f64 * 4. / MG as f64;
        let (voles, rabbits) = (sum(&|t| t.voles), sum(&|t| t.rabbits));
        assert!(rabbits > 0.);
        let (f, h) = (&s.animals[0], &s.animals[1]);
        assert!(f.weight_g() < f.live_g(), "a fox with fat on it weighs less than if that were lean");
        assert_eq!(biomass(&s), (f.weight_g() as f64, h.weight_g() as f64 + (voles + rabbits)));
        assert_eq!(biomass_before(&s), (f.live_g() as f64, h.live_g() as f64 + voles));
    }

    /// A small deterministic RNG for synthetic clouds (splitmix64).
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 { self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9); z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb); z ^ (z >> 31) }
        fn unit(&mut self) -> f64 { ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64 }
        fn gauss(&mut self) -> f64 { let (u, v) = (self.unit(), self.unit()); (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos() }
    }

    #[test]
    fn hull_of_a_square() {
        // A 100 × 100 square with interior and edge points.
        let mut pts = vec![(0, 0), (100, 0), (100, 100), (0, 100), (50, 0), (50, 50), (10, 90), (100, 30)];
        let h = convex_hull(&pts);
        assert_eq!(h.len(), 4);
        assert_eq!(polygon_area(&h), 10_000.0);
        // MCP with every point kept is the hull.
        assert_eq!(mcp_area(&pts, 1.0), 10_000.0);
        // Large coordinates (cm across a big valley) do not overflow.
        pts = vec![(0, 0), (2_000_000, 0), (2_000_000, 2_000_000), (0, 2_000_000)];
        assert_eq!(polygon_area(&convex_hull(&pts)), 4.0e12);
        assert_eq!(polygon_area(&convex_hull(&[(0, 0), (1, 1)])), 0.0);
    }

    #[test]
    fn mcp95_drops_outliers() {
        let mut pts = vec![];
        for i in 0..=9 { for j in 0..=9 { pts.push((i * 10, j * 10)); } }
        // 100 grid points in 90 × 90 plus 3 far outliers (< 5 % of 103): MCP95 ignores them.
        pts.extend([(10_000, 10_000), (-10_000, 0), (0, 20_000)]);
        let a = mcp95_area(&pts);
        assert!(a <= 8_100.0 && a > 5_000.0, "{a}");
    }

    #[test]
    fn kernel_area_of_a_gaussian_cloud() {
        let sigma = 50_000.0; // 500 m in cm
        let mut r = Rng(7);
        let pts: Vec<(i32, i32)> = (0..2000).map(|_| ((r.gauss() * sigma) as i32 + 1_000_000, (r.gauss() * sigma) as i32 + 1_000_000)).collect();
        let analytic = 2.0 * std::f64::consts::PI * sigma * sigma * 20f64.ln();
        // The kernel adds h² to the variance: (σ² + h²)/σ² = 1 + n^(-1/3) ≈ 1.08 for n = 2000.
        let a = kde95_area(&pts);
        let ratio = a / analytic;
        assert!((0.9..1.25).contains(&ratio), "kernel {a} analytic {analytic} ratio {ratio}");
        // The MCP of the same cloud is the right order too (hull of the inner 95 % circle-ish).
        let m = mcp95_area(&pts) / analytic;
        assert!((0.6..1.3).contains(&m), "mcp ratio {m}");
    }

    #[test]
    fn cv_and_quartiles() {
        let v = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
        // mean 5, sample variance 32/7.
        let c = cv(&v).unwrap();
        assert!((c - (32.0f64 / 7.0).sqrt() / 5.0).abs() < 1e-12);
        assert_eq!(cv(&[3.0, 3.0, 3.0]), Some(0.0));
        assert_eq!(cv(&[1.0]), None);
        assert_eq!(quartiles(&[1.0, 2.0, 3.0, 4.0, 5.0]), Some((2.0, 3.0, 4.0)));
    }

    #[test]
    fn trend_and_density_dependence() {
        // Exponential growth at 0.1/yr: trend 0.1.
        let g: Vec<f64> = (0..15).map(|t| 100.0 * (0.1 * t as f64).exp()).collect();
        assert!((trend_slope(&g, 10).unwrap() - 0.1).abs() < 1e-9);
        // Logistic (Ricker) approach to K = 100 from below and above: negative density dependence.
        let mut a = vec![10.0f64]; let mut b = vec![250.0f64];
        for _ in 0..12 { let n = *a.last().unwrap(); a.push(n * (0.8 * (1.0 - n / 100.0)).exp()); let n = *b.last().unwrap(); b.push(n * (0.8 * (1.0 - n / 100.0)).exp()); }
        let dd = density_dependence(&[&a, &b]).unwrap();
        assert!(dd.slope < 0.0 && dd.significantly_negative(), "{dd:?}");
        assert!((dd.slope + 0.008).abs() < 1e-6, "Ricker slope is −r/K: {dd:?}");
        // Pure exponential growth: no density dependence (slope ~0, CI spans 0).
        let dd = density_dependence(&[&g]).unwrap();
        assert!(dd.slope.abs() < 1e-9);
        // PopStats on a series with a zero flags extinction.
        let st = PopStats::of(&[5.0, 3.0, 0.0, 2.0], Some(2.0));
        assert!(st.extinct);
        assert_eq!(st.max_over_nstar, Some(2.5));
    }

    #[test]
    fn sweep_rule() {
        assert_eq!(SeedSweep::required(8), 7);
        assert_eq!(SeedSweep::required(1), 1);
        assert_eq!(SeedSweep::required(16), 14);
    }
}
