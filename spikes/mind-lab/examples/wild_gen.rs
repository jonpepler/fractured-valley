//! A long stand-in run with births (note 06), month by month from its checkpoints (`long_run
//! --keep` large enough to keep them all) and its `months.csv`. Person slots are reused by
//! newborns, so people are matched between checkpoints by their number, not their slot.
//! Per month: alive (children, infants), births, deaths by cause (and of infants and children),
//! places in play per person-month, habits grown, places in a mind's map, trips, new stranger
//! pairs, the larders' stores, cost per person-year, checkpoint size and memory; then beliefs:
//! how far children's beliefs are from their mothers' at birth and now. Note 08: per month, women
//! of 16 to 42 and those with reserves for a child, adults' reserves, each village's larder, and
//! deaths by cause with how far from home. Note 09: per month, person-hours of refused walks
//! (the world's and those held back), children walked back and orphans fetched, and children and
//! child deaths split into founders (founded as children, `ages`) and children born in the run;
//! deaths by age split the same way.
//! Note 13 (the 20-year trials): per month, grown habits held a person, and their pushes to
//! elsewhere and how many the body followed (against the shadow null, `T-shadow`); and beliefs
//! against the mother by generation (founders 0, their children 1, ...).
//! Note 14: per month, births blocked for want of a slot, and (`hstats`) hunger exposure:
//! person-hours of felt hunger at 600 and over and at 900 and over, and of lean bodies (under 20
//! days of energy at rest), with the hours a person; then the same summed by year and season
//! (by each month's middle day: spring from day 10 of the year, summer from 95, autumn from 185,
//! winter from 265), and births blocked by year.
//! Note 15: with `--baseline`, the first checkpoint is a baseline only: it makes no row and adds
//! nothing to the season and year sums, so a month file made from two checkpoints (the trial
//! watcher's) has one true row and true season and year sums. Without it, every checkpoint makes a
//! row, the first counting from day 0 (a whole run's directory).
//! Note 16 (the last arms; modes with `fear`, `fearnull`, `bfire` or `bfasting`): per month, the
//! seeded beliefs' links by belief, village (seeded or not) and generation: people, the share
//! holding every link, and the mean weight of the links (0 for one let go); the share of a
//! village's evening at its hut, seeded villages against unseeded (belief-fire's villages); and
//! for fear, felt harms and cues credited this month, links to danger formed, people holding a
//! learnt fear, flights with a feared cue in sight, predator attacks, and the cues by name.
//! Note 17 (belief-fast2, modes with `fast2`): per month and village (* seeded), the share of
//! what was eaten (kJ) by day (morning, midday, afternoon by the light) out of the fasting season
//! and in it, and hunger deaths; and by village (seeded or not) and generation: people, people who
//! felt disgust (food in reach weighed against it) and guilt (eaten despite it), the thinks that
//! weighed food against disgust, refused it, ate with hunger outweighing it and ate with hunger
//! desperate (overrides), the day share of eating in and out of season, and belief-fast2's links
//! (the share holding every link, the mean weight).
//! Note 18 (belief-fast3, modes with `fast3`): per month and village (* seeded, ~ mixed), the
//! share eaten by day in and out of the fasting window, and hunger deaths; and by village kind
//! (seeded, mixed, not), believer or not (by origin: seeded at founding, or born of a mother who
//! held it) and generation: people, people who felt disgust and guilt, the thinks food was weighed
//! against disgust, refused, eaten with hunger outweighing it, eaten with hunger desperate
//! (overrides), the day share of eating in and out of the window, good episodes stored (a meal by
//! day with no harm, liked people seen eating by day), belief-fast3's links (the share holding any
//! with a bad feeling, the mean weight, feeling and strength: weight × bad feeling, 0 if none),
//! and the fasting time's node (mean activation at thinks by day, in and out of the window, and the
//! share of thinks in the window it was on the mind).
//! Per month (from the run's `walks.csv`, when it has one): metres walked a person-day (mean,
//! median, 90th and 99th percentiles) and walks to water (how many, km, and metres a walk); and,
//! from a file the newer counter began, adults' person-days apart and the days of 30 km or more.
//! `cargo run --release --example wild_gen -- RUN_DIR [--baseline]`
use fv_mind_lab::wild::save::load;
use fv_mind_lab::wild::sim::{belief_gap, belief_villages, Sim, SALT_BFAST, SALT_BFIRE};
use fv_mind_lab::wild::bridge::{belief_links, fast2_links, fast3_links};
use fv_mind_lab::store::Store;
use fv_mind_lab::wild::world::{What, ADULT_D, BIRTH_FAT};
use std::collections::HashMap;

fn med(v: &mut [f64]) -> f64 { if v.is_empty() { return 0.0; } v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[v.len() / 2] }
fn mean(v: &[f64]) -> f64 { if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 } }

/// Per person (by number): uses (need, place) → count, habits grown, trips.
struct Snap { uses: HashMap<u32, HashMap<(u8, u64), u32>>, grown: HashMap<u32, usize>, trips: HashMap<u32, u32>, met: u64, nuts_put: i64, cpu: f64,
    /// Note 13: per person, grown habits held, and their pushes elsewhere and those followed (ever).
    held: HashMap<u32, (usize, u64, u64)> }
fn snap(s: &Sim, cpu: f64) -> Snap {
    let mut uses = HashMap::new(); let mut grown = HashMap::new(); let mut trips = HashMap::new(); let mut held = HashMap::new();
    for i in 0..s.folk.len() {
        if !s.w.bodies[i].alive { continue; }
        let u = s.w.ext3.uid[i];
        uses.insert(u, s.meas.uses[i].iter().map(|x| ((x.0, x.1), x.2)).collect());
        grown.insert(u, s.folk[i].p.s5.as_ref().and_then(|x| x.big.as_ref()).map_or(0, |b| b.origin.iter().filter(|o| o.grown).count()));
        trips.insert(u, s.meas.trips[i]);
        held.insert(u, s.folk[i].p.s5.as_ref().and_then(|x| x.big.as_ref()).map_or((0, 0, 0), |b| {
            let g: Vec<usize> = (0..b.origin.len()).filter(|&h| b.origin[h].grown).collect();
            (g.len(), g.iter().map(|&h| b.stats.get(h).map_or(0, |x| x.pushed_away)).sum(), g.iter().map(|&h| b.stats.get(h).map_or(0, |x| x.followed_away)).sum())
        }));
    }
    Snap { uses, grown, trips, met: s.meas.met.len() as u64 + s.gen.retired[5], nuts_put: s.w.ext3.nuts_put, cpu, held }
}

/// Note 16: the evening measure, predator attacks, and per person (by number) the fear counts:
/// felt harms, cues credited, danger links formed, flights with a feared cue in sight.
fn fear_snap(s: &Sim) -> (fv_mind_lab::wild::sim::Ext16, u64, HashMap<u32, (u32, u32, u32, u32)>) {
    let mut m = HashMap::new();
    for i in 0..s.folk.len() { if s.w.bodies[i].alive { let x = &s.folk[i].ext7; m.insert(s.w.ext3.uid[i], (x.harms, x.credited, x.formed, x.flights)); } }
    (s.x16.clone(), s.w.stats.attacks as u64, m)
}

/// Note 17: per person (by number) the disgust counts (weighed, refused, outweighed, desperate) and
/// what was eaten by [out of season, in it] × [not by day, by day], and each village's eating.
type Snap17 = (Vec<[[u64; 2]; 2]>, HashMap<u32, ([u32; 4], [u32; 4], [[u64; 2]; 2])>);
fn fast_snap(s: &Sim) -> Snap17 {
    let mut m = HashMap::new();
    for i in 0..s.folk.len() { if s.w.bodies[i].alive { let x = &s.folk[i].ext8; m.insert(s.w.ext3.uid[i], ([x.weighed[0] + x.weighed[1], x.refused[0] + x.refused[1], x.outweighed[0] + x.outweighed[1], x.desperate[0] + x.desperate[1]], [x.weighed[1], x.refused[1], x.outweighed[1], x.desperate[1]], x.ate)); } }
    (s.x17.ate.clone(), m)
}
/// The day share (per cent) of kJ eaten [not by day, by day], or "–" if nothing was eaten.
fn day_share(a: [u64; 2]) -> String { if a[0] + a[1] == 0 { "–".into() } else { format!("{:.1}%", a[1] as f64 * 100.0 / (a[0] + a[1]) as f64) } }

/// Note 18: per person (by number), the disgust counts (as `Snap17`), what was eaten, the good
/// episodes stored (relief, seen) and the fasting time's activation sums and think counts.
#[derive(Clone, Copy, Default)]
struct P18 { c: [u32; 4], cd: [u32; 4], ate: [[u64; 2]; 2], ep: [u32; 2], tact: [[u64; 2]; 2], tn: [[u32; 2]; 2], ton: [[u32; 2]; 2] }
fn fast3_snap(s: &Sim) -> (Vec<[[u64; 2]; 2]>, HashMap<u32, P18>) {
    let mut m = HashMap::new();
    for i in 0..s.folk.len() { if s.w.bodies[i].alive {
        let (x, y) = (&s.folk[i].ext8, &s.folk[i].ext9);
        m.insert(s.w.ext3.uid[i], P18 { c: [x.weighed[0] + x.weighed[1], x.refused[0] + x.refused[1], x.outweighed[0] + x.outweighed[1], x.desperate[0] + x.desperate[1]], cd: [x.weighed[1], x.refused[1], x.outweighed[1], x.desperate[1]], ate: x.ate, ep: [y.n_relief, y.n_seen], tact: y.tact, tn: y.tn, ton: y.ton });
    } }
    (s.x17.ate.clone(), m)
}

fn main() {
    let dir = std::env::args().nth(1).expect("a run directory");
    let mut cks: Vec<(u32, std::path::PathBuf)> = std::fs::read_dir(&dir).unwrap().flatten().filter_map(|e| {
        let n = e.file_name().into_string().ok()?;
        Some((n.strip_prefix("ck-")?.strip_suffix(".bin")?.parse().ok()?, e.path()))
    }).collect();
    cks.sort();
    let costs: HashMap<u32, Vec<String>> = std::fs::read_to_string(format!("{dir}/months.csv")).unwrap_or_default().lines().skip(1)
        .map(|l| l.split(',').map(|x| x.to_string()).collect::<Vec<_>>()).filter(|v| v.len() >= 9).map(|v| (v[0].parse().unwrap_or(0), v)).collect();
    // (A resumed run restarts its clocks: CPU is summed over the pieces.)
    let mut cpu_at: HashMap<u32, f64> = HashMap::new();
    { let mut ds: Vec<&u32> = costs.keys().collect(); ds.sort(); let (mut base, mut last, mut last_start) = (0.0, 0.0, u32::MAX);
      for d in ds { let v = &costs[d]; let c: f64 = v[3].parse().unwrap_or(0.0); let st: u32 = v[8].parse().unwrap_or(0); if st != last_start { if last_start != u32::MAX { base += last; } last_start = st; } last = c; cpu_at.insert(*d, base + c); } }
    println!("| month (days) | alive (children / infants) | births | deaths: cold/hunger/thirst/fire/predator/old (infants, children) | water places 3+ (median, mean) | food places 3+ | new places (water/food) | habits grown (a person) | places in a map | trips | new stranger pairs | nuts stored MJ / larders MJ (dried) | minds' world CPU s a person-year | checkpoint MB | RSS MB |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    let mut prev: Option<Snap> = None;
    let mut prev_day = 0u32;
    let mut prev_alive = 0usize;
    let mut last: Option<Sim> = None;
    let mut gaps_now: Vec<(u32, u32, i32, i32, i32)> = vec![];
    // Note 07 (`wstats`): the weather and fire table, printed after the first.
    let mut wx: Vec<String> = vec![];
    let mut prev4: Option<fv_mind_lab::wild::world::Ext4> = None;
    let mut deaths_seen = 0usize;
    // Note 08: the reserves, births and larders table.
    let mut rb: Vec<String> = vec![];
    let mut deaths_seen8 = 0usize;
    // Note 09: frozen walks, children kept close, orphans; founders against born.
    let mut n9: Vec<String> = vec![];
    // Note 13: grown habits held, pushes elsewhere and followed; generations.
    let mut n13: Vec<String> = vec![];
    let mut gen: HashMap<u32, u32> = HashMap::new();
    let mut prev9: Option<fv_mind_lab::wild::world::Ext9> = None;
    // Note 14: births blocked and hunger exposure, by month; and by (year, season).
    let mut n14: Vec<String> = vec![];
    let mut prev13: Option<fv_mind_lab::wild::world::Ext13> = None;
    let mut prev_blocked: Option<u32> = None;
    let mut by_season: std::collections::BTreeMap<(u32, usize), [f64; 4]> = Default::default();
    let mut blocked_year: std::collections::BTreeMap<u32, u64> = Default::default();
    // Note 16: seeded beliefs, evenings at the hut, fear.
    let (mut n16b, mut n16e, mut n16f) = (vec![], vec![], vec![]);
    let mut prev16: Option<(fv_mind_lab::wild::sim::Ext16, u64, HashMap<u32, (u32, u32, u32, u32)>)> = None;
    // Note 17: belief-fast2, by village; by village group and generation.
    let (mut n17v, mut n17g) = (vec![], vec![]);
    let mut prev17: Option<Snap17> = None;
    // Note 18: belief-fast3, by village; by village kind, believer and generation.
    let (mut n18v, mut n18g) = (vec![], vec![]);
    let mut prev18: Option<(Vec<[[u64; 2]; 2]>, HashMap<u32, P18>)> = None;
    // (Note 15: `--baseline`: the first checkpoint is a baseline only.)
    let base_first = std::env::args().skip(2).any(|a| a == "--baseline") && cks.len() >= 2;
    for (k, (day, path)) in cks.iter().enumerate() {
        // (Note 14: one loaded run at a time, for memory in long runs.)
        drop(last.take());
        let bytes = std::fs::read(path).unwrap();
        let s = load(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display())).sim;
        drop(bytes);
        let x = &s.w.ext3;
        if base_first && k == 0 {
            prev = Some(snap(&s, cpu_at.get(day).copied().unwrap_or(0.0)));
            prev_day = *day;
            prev_alive = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive).count();
            if s.w.sw.wstats { prev4 = Some(s.w.ext4.clone()); }
            deaths_seen = x.deaths.len().min(s.w.ext4.died_at.len()); deaths_seen8 = deaths_seen;
            prev9 = Some(s.w.x9.clone()); prev13 = Some(s.x13.clone()); prev_blocked = Some(x.blocked);
            if s.setup.uses16() { prev16 = Some(fear_snap(&s)); }
            if s.setup.uses17() { prev17 = Some(fast_snap(&s)); }
            if s.setup.uses18() { prev18 = Some(fast3_snap(&s)); }
            for b in &x.births { if !gen.contains_key(&b.uid) { let g = gen.get(&b.mother).copied().unwrap_or(0) + 1; gen.insert(b.uid, g); } }
            last = Some(s);
            continue;
        }
        let d0 = prev_day;
        let wd = |d: u32| d >= d0 + (s.w.day() - s.day()) && d < *day + (s.w.day() - s.day());
        let alive: Vec<usize> = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive).collect();
        let kids = alive.iter().filter(|&&i| s.w.age(i) < ADULT_D).count();
        let inf = alive.iter().filter(|&&i| s.w.age(i) < 365).count();
        let births = x.births.iter().filter(|b| wd(b.day)).count();
        let mut dc = [0u32; fv_mind_lab::wild::world::Cause::N]; let (mut di, mut dk) = (0, 0);
        for d in x.deaths.iter().filter(|d| wd(d.day)) { dc[d.cause as usize] += 1; if d.age < 365 { di += 1; } if d.age < ADULT_D { dk += 1; } }
        let cpu = cpu_at.get(day).copied().unwrap_or(0.0);
        let now = snap(&s, cpu);
        let (mut w3, mut f3, mut nw, mut nf, mut known) = (vec![], vec![], vec![], vec![], vec![]);
        let (mut grown, mut trips) = (0usize, 0u32);
        for &i in &alive {
            let u = x.uid[i];
            let old = prev.as_ref().and_then(|p| p.uses.get(&u));
            let mut c = [0usize; 2]; let mut n = [0usize; 2];
            for &(need, h, k) in &s.meas.uses[i] {
                if need > 1 { continue; }
                let was = old.and_then(|o| o.get(&(need, h))).copied().unwrap_or(0);
                if k - was >= 3 { c[need as usize] += 1; }
                if was == 0 { n[need as usize] += 1; }
            }
            w3.push(c[0] as f64); f3.push(c[1] as f64); nw.push(n[0] as f64); nf.push(n[1] as f64);
            let m = &s.folk[i].p.m;
            known.push((0..m.place_nodes.len()).filter(|&pi| m.place_learnt(pi)).count() as f64);
            grown += now.grown[&u] - prev.as_ref().and_then(|p| p.grown.get(&u)).copied().unwrap_or(0);
            trips += now.trips[&u] - prev.as_ref().and_then(|p| p.trips.get(&u)).copied().unwrap_or(0);
        }
        let met = now.met - prev.as_ref().map_or(0, |p| p.met);
        let nuts = (now.nuts_put - prev.as_ref().map_or(0, |p| p.nuts_put)) as f64 / 1e3;
        let larders: f64 = s.w.places[s.w.made0..].iter().filter(|q| matches!(q.what, What::Larder(_))).map(|q| q.amount as f64).sum::<f64>() / 1e3;
        let dried: f64 = x.dried.iter().sum::<i64>() as f64 / 1e3;
        let pyears = (prev_alive + alive.len()) as f64 / 2.0 * (*day - d0) as f64 / 365.0;
        let cps = if pyears > 0.0 { (cpu - prev.as_ref().map_or(0.0, |p| p.cpu)) / pyears } else { 0.0 };
        let c = costs.get(day);
        let mb = |k: usize, div: f64| c.and_then(|v| v.get(k)).and_then(|x| x.parse::<f64>().ok()).map_or("–".to_string(), |x| format!("{:.0}", x / div));
        println!("| {} ({}–{}) | {} ({} / {}) | {} | {}/{}/{}/{}/{}/{} ({}, {}) | {:.0} ({:.1}) | {:.0} ({:.1}) | {:.1} / {:.1} | {} ({:.2}) | {:.0} | {} | {} | {:.0} / {:.0} ({:.0}) | {:.1} | {} | {} |",
            day / 30, d0, day, alive.len(), kids, inf, births, dc[0], dc[1], dc[2], dc[3], dc[4], dc[5], di, dk, med(&mut w3.clone()), mean(&w3), med(&mut f3.clone()), mean(&f3), mean(&nw), mean(&nf),
            grown, grown as f64 / alive.len().max(1) as f64, mean(&known), trips, met, nuts, larders, dried, cps, mb(7, 1e6), mb(5, 1024.0));
        {
            // Note 13: habits held a person; pushes elsewhere this month and the share followed.
            let (mut h, mut pa, mut fa) = (0usize, 0u64, 0u64);
            for &i in &alive {
                let u = x.uid[i];
                let (n, p, f) = now.held[&u];
                let (_, p0, f0) = prev.as_ref().and_then(|q| q.held.get(&u)).copied().unwrap_or((0, 0, 0));
                h += n; pa += p.saturating_sub(p0); fa += f.saturating_sub(f0);
            }
            for b in &x.births { if !gen.contains_key(&b.uid) { let g = gen.get(&b.mother).copied().unwrap_or(0) + 1; gen.insert(b.uid, g); } }
            let top = alive.iter().map(|&i| gen.get(&x.uid[i]).copied().unwrap_or(0)).max().unwrap_or(0);
            n13.push(format!("| {} | {} | {:.2} | {} | {} | {:.1} | {} |", day / 30, alive.len(), h as f64 / alive.len().max(1) as f64, pa, fa, if pa > 0 { fa as f64 * 100.0 / pa as f64 } else { 0.0 }, top));
        }
        // Beliefs: each living child whose mother is alive, against her now.
        for &i in &alive {
            if s.w.age(i) >= ADULT_D { continue; }
            // (Only children born in the run: founders' children, `ages`, were founded, not born.)
            if s.w.ext3.born[i] < 0 { continue; }
            let mu = x.mother[i];
            if let Some(m) = (0..s.folk.len()).find(|&j| s.w.bodies[j].alive && x.uid[j] == mu) {
                let (gl, gp) = belief_gap(&s.folk[i], &s.folk[m]);
                gaps_now.push((*day, x.uid[i], s.w.age(i), gl, gp));
            }
        }
        if s.w.sw.wstats {
            let x4 = &s.w.ext4;
            let p4 = prev4.clone().unwrap_or(fv_mind_lab::wild::world::Ext4 { wind_hist: vec![0; x4.wind_hist.len()], lit_h: vec![0; x4.lit_h.len()], ..Default::default() });
            let h: Vec<u32> = x4.wind_hist.iter().zip(p4.wind_hist.iter()).map(|(a, b)| a - b).collect();
            let n: u32 = h.iter().sum();
            let mean = h.iter().enumerate().map(|(k, &c)| (k as f64 + 0.5) * c as f64).sum::<f64>() / n.max(1) as f64;
            let mut acc = 0; let mut wmed = 0; for (k, &c) in h.iter().enumerate() { acc += c; if acc * 2 >= n { wmed = k; break; } }
            let hn = (x4.hut_n - p4.hut_n).max(1) as f64;
            let nv = x4.lit_h.len() as f64;
            let days = (*day - d0).max(1) as f64;
            let lit: u32 = x4.lit_h.iter().sum::<u32>() - p4.lit_h.iter().sum::<u32>();
            // Deaths this month: by cause, how many more than 2 km from the hut, median km; cold deaths wet and asleep.
            let new: Vec<(&fv_mind_lab::wild::world::DeathRec, &fv_mind_lab::wild::world::DeathAt)> = x.deaths.iter().zip(x4.died_at.iter()).skip(deaths_seen).collect();
            deaths_seen = x.deaths.len().min(x4.died_at.len());
            let far = new.iter().filter(|d| d.1.dist_m > 2_000).count();
            let mut km: Vec<f64> = new.iter().map(|d| d.1.dist_m as f64 / 1000.0).collect();
            let cold: Vec<_> = new.iter().filter(|d| d.0.cause == 0).collect();
            let cold_wet = cold.iter().filter(|d| d.1.wet > 500).count();
            let cold_asleep = cold.iter().filter(|d| d.1.asleep).count();
            let cold_far = cold.iter().filter(|d| d.1.dist_m > 2_000).count();
            let mut ckm: Vec<f64> = cold.iter().map(|d| d.1.dist_m as f64 / 1000.0).collect();
            wx.push(format!("| {} | {:.1} | {} | {} | {:.1} | {:.1} | {:.0} / {:.0} | {:.0} | {:.1} | {} ({} far, {:.1} km) | {} ({} wet, {} asleep, {} far, {:.1} km) |",
                day / 30, mean, wmed, x4.gale_h - p4.gale_h, (x4.hut_wind - p4.hut_wind) as f64 / hn / 10.0, (x4.hut_temp - p4.hut_temp) as f64 / hn / 10.0,
                (x4.rain_h - p4.rain_h) as f64 / nv, (x4.snow_h - p4.snow_h) as f64 / nv, (x4.frost_h - p4.frost_h) as f64 / nv, lit as f64 / nv / days,
                new.len(), far, med(&mut km), cold.len(), cold_wet, cold_asleep, cold_far, med(&mut ckm)));
            prev4 = Some(x4.clone());
        }
        {
            let w = &s.w;
            let women: Vec<usize> = alive.iter().copied().filter(|&i| !w.bodies[i].wanderer && x.female[i] && (16 * 365..=42 * 365).contains(&w.age(i))).collect();
            let able = women.iter().filter(|&&i| w.bodies[i].fat >= BIRTH_FAT).count();
            let mut fat: Vec<f64> = alive.iter().filter(|&&i| w.adult(i) && !w.bodies[i].wanderer).map(|&i| w.bodies[i].fat as f64 / 1e6).collect();
            fat.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p10 = fat.get(fat.len() / 10).copied().unwrap_or(0.0);
            let lard: Vec<String> = w.places[w.made0..].iter().filter(|q| matches!(q.what, What::Larder(_))).map(|q| format!("{:.0}", q.amount as f64 / 1e3)).collect();
            let elders = alive.iter().filter(|&&i| w.age(i) >= 50 * 365).count();
            // Deaths this month by cause, with the median km from home (`wstats`).
            let mut cause = String::new();
            if w.sw.wstats {
                let new: Vec<_> = x.deaths.iter().zip(w.ext4.died_at.iter()).skip(deaths_seen8).collect();
                deaths_seen8 = x.deaths.len().min(w.ext4.died_at.len());
                // (`senesce`: its old-age deaths are labelled senescence.)
                let old = if w.sw.senesce { "senescence" } else { "old" };
                for (c, nm) in [(1u8, "hunger"), (2, "thirst"), (0, "cold"), (4, "predator"), (5, old)] {
                    let mut km: Vec<f64> = new.iter().filter(|d| d.0.cause == c).map(|d| d.1.dist_m as f64 / 1000.0).collect();
                    if !km.is_empty() { cause += &format!("{nm} {} ({:.1} km) ", km.len(), med(&mut km)); }
                }
            }
            rb.push(format!("| {} | {} | {} | {} of {} | {:.0} / {:.0} | {} | {} |", day / 30, alive.len(), elders, able, women.len(), med(&mut fat.clone()), p10, lard.join(" / "), cause.trim()));
        }
        {
            let w = &s.w;
            let slots = s.folk.len() as u32;
            let kid = |i: usize| !w.bodies[i].wanderer && w.age(i) < ADULT_D;
            let fk = alive.iter().filter(|&&i| kid(i) && x.uid[i] < slots).count();
            let bk = alive.iter().filter(|&&i| kid(i) && x.uid[i] >= slots).count();
            let dead: Vec<_> = x.deaths.iter().filter(|d| wd(d.day) && d.age < ADULT_D).collect();
            let (fd, bd) = (dead.iter().filter(|d| d.uid < slots).count(), dead.iter().filter(|d| d.uid >= slots).count());
            let x9 = &w.x9;
            let p9 = prev9.clone().unwrap_or_default();
            let tick_h = fv_mind_lab::wild::world::TICK as f64 / 3600.0;
            n9.push(format!("| {} | {:.0} | {:.0} | {:.0} | {} / {} | {} / {} | {} / {} |", day / 30, (x9.refused - p9.refused) as f64 * tick_h, (x9.held - p9.held) as f64 * tick_h, (x9.back_ticks - p9.back_ticks) as f64 * tick_h,
                x9.fetches - p9.fetches, x9.fetched - p9.fetched, fk, bk, fd, bd));
            prev9 = Some(x9.clone());
        }
        {
            // Note 14: births blocked this month; hunger exposure (person-hours) this month.
            let w = &s.w;
            let blocked = x.blocked - prev_blocked.unwrap_or(0);
            prev_blocked = Some(x.blocked);
            let doy = ((w.doy() - 15).rem_euclid(fv_mind_lab::wild::world::YEAR_D as i32)) as i32;
            let season = if (10..95).contains(&doy) { 0 } else if (95..185).contains(&doy) { 1 } else if (185..265).contains(&doy) { 2 } else { 3 };
            let year = (*day - 1) / 360 + 1;
            *blocked_year.entry(year).or_default() += blocked as u64;
            let tick_h = fv_mind_lab::wild::world::TICK as f64 / 3600.0;
            let h = &s.x13.hungry;
            let p13 = prev13.clone().unwrap_or_default();
            let sum = |k: usize, v: &[[u64; 3]]| v.iter().map(|e| e[k]).sum::<u64>();
            let ph: Vec<f64> = (0..3).map(|k| (sum(k, h) - sum(k, &p13.hungry)) as f64 * tick_h).collect();
            let pdays = (prev_alive + alive.len()) as f64 / 2.0 * (*day - d0) as f64;
            let per = |x: f64| if pdays > 0.0 { x / pdays * ((*day - d0) as f64) } else { 0.0 };
            let worst = if s.setup.uses13() {
                let nv = w.huts.len();
                let pv: Vec<(usize, f64)> = (0..nv).map(|v| { let a = h.get(v).map_or(0, |e| e[1]) - p13.hungry.get(v).map_or(0, |e| e[1]); let n = alive.iter().filter(|&&i| !w.bodies[i].wanderer && w.bodies[i].village as usize == v).count().max(1); (v, a as f64 * tick_h / n as f64) }).collect();
                pv.iter().copied().fold(None, |b: Option<(usize, f64)>, c| if b.is_none_or(|b| c.1 > b.1) { Some(c) } else { b }).map_or(String::new(), |(v, x)| format!("{v} ({x:.0})"))
            } else { "–".into() };
            const SEASONS: [&str; 4] = ["spring", "summer", "autumn", "winter"];
            n14.push(format!("| {} | {} | {} | {} | {:.0} ({:.1}) | {:.0} ({:.1}) | {:.0} ({:.1}) | {} |", day / 30, SEASONS[season], alive.len(), blocked, ph[0], per(ph[0]), ph[1], per(ph[1]), ph[2], per(ph[2]), worst));
            let e = by_season.entry((year, season)).or_default();
            e[0] += ph[0]; e[1] += ph[1]; e[2] += ph[2]; e[3] += pdays;
            prev13 = Some(s.x13.clone());
        }
        if s.setup.uses16() {
            let w = &s.w;
            let nv = w.huts.len();
            let seed = s.spec.seed;
            let gen_of = |i: usize| gen.get(&x.uid[i]).copied().unwrap_or(0);
            // Seeded beliefs by village (seeded or not) and generation.
            for (name, on, fire, salt) in [("belief-fire", s.setup.bfire, true, SALT_BFIRE), ("belief-fast", s.setup.bfasting, false, SALT_BFAST)] {
                if !on { continue; }
                let seeded = belief_villages(seed, nv, salt);
                let mut by: std::collections::BTreeMap<(bool, u32), (usize, usize, i64, usize)> = Default::default();
                for &i in &alive {
                    if w.bodies[i].wanderer || s.home[i] as usize >= nv { continue; }
                    let v = &s.folk[i];
                    let ls = belief_links(&v.p, fire, !fire);
                    let ws: Vec<i64> = ls.iter().map(|&(a, b, t)| v.p.m.store.find(a, b, t).map_or(0, |k| v.p.m.store.link(k).slow as i64)).collect();
                    let e = by.entry((seeded[s.home[i] as usize], gen_of(i))).or_default();
                    e.0 += 1; if ws.iter().all(|&x| x > 0) { e.1 += 1; } e.2 += ws.iter().sum::<i64>(); e.3 += ws.len();
                }
                for ((sd, g), (n, hold, sum, links)) in by.iter().rev() {
                    n16b.push(format!("| {} | {name} | {} | {g} | {n} | {:.0}% | {:.0} |", day / 30, if *sd { "seeded" } else { "unseeded" }, *hold as f64 * 100.0 / (*n).max(1) as f64, *sum as f64 / (*links).max(1) as f64));
                }
            }
            // Evenings at the hut this month, by village (belief-fire's seeded villages first).
            let (p16, p_att, pf) = prev16.clone().unwrap_or_default();
            let share = |v: usize| { let (a, b) = (s.x16.eve.get(v).map_or([0, 0], |e| *e), p16.eve.get(v).map_or([0, 0], |e| *e)); let n = a[0] - b[0]; (n, a[1] - b[1]) };
            let fire_v = belief_villages(seed, nv, SALT_BFIRE);
            let group = |sd: bool| { let (mut n, mut h) = (0u64, 0u64); for v in (0..nv).filter(|&v| fire_v[v] == sd) { let (a, b) = share(v); n += a; h += b; } h as f64 * 100.0 / n.max(1) as f64 };
            let each: Vec<String> = (0..nv).map(|v| { let (n, h) = share(v); format!("{}{v}: {:.0}%", if fire_v[v] { "*" } else { "" }, h as f64 * 100.0 / n.max(1) as f64) }).collect();
            n16e.push(format!("| {} | {:.1}% | {:.1}% | {} |", day / 30, group(true), group(false), each.join(", ")));
            // Fear: this month's harms, credits, links formed and flights (by person, against the
            // last checkpoint; a newborn in a reused slot starts afresh), people holding a learnt fear.
            let (_, att, nf) = fear_snap(&s);
            let (mut h, mut c, mut f, mut fl) = (0u32, 0u32, 0u32, 0u32);
            for (u, &(a, b, cc, d)) in &nf { let o = pf.get(u).copied().unwrap_or_default(); h += a - o.0.min(a); c += b - o.1.min(b); f += cc - o.2.min(cc); fl += d - o.3.min(d); }
            let mut holding = 0usize;
            let mut names: std::collections::BTreeMap<String, (usize, i64)> = Default::default();
            for &i in &alive {
                let v = &s.folk[i];
                let dz = v.p.m.roles.danger;
                let mut any = false;
                for &(cue, _) in &v.ext7.cues {
                    let wt = v.p.m.store.find(cue, dz, fv_mind_lab::graph::lt::FEELS).map_or(0, |k| v.p.m.store.link(k).slow as i64);
                    if wt > 0 { any = true; let e = names.entry(v.p.m.name(cue)).or_default(); e.0 += 1; e.1 += wt; }
                }
                if any { holding += 1; }
            }
            let top: Vec<String> = names.iter().map(|(k, (n, w))| format!("{k} ({n}, mean {:.0})", *w as f64 / (*n).max(1) as f64)).collect();
            if s.setup.bridge.fear > 0 { n16f.push(format!("| {} | {} | {h} | {c} | {f} | {holding} | {fl} | {} | {} |", day / 30, alive.len(), att - p_att.min(att), if top.is_empty() { "–".into() } else { top.join("; ") })); }
            prev16 = Some((s.x16.clone(), att, nf));
        }
        if s.setup.uses18() {
            let w = &s.w;
            let nv = s.sizes.len();
            let kinds = fv_mind_lab::wild::sim::fast3_villages(s.spec.seed, nv, s.setup.mix);
            let kname = |k: u8| ["not seeded", "seeded", "mixed"][k as usize];
            let (pv, pp) = prev18.clone().unwrap_or_default();
            let (nvx, np) = fast3_snap(&s);
            let sub = |a: [[u64; 2]; 2], b: [[u64; 2]; 2]| { let mut r = [[0u64; 2]; 2]; for i in 0..2 { for j in 0..2 { r[i][j] = a[i][j] - b[i][j].min(a[i][j]); } } r };
            let hunger = |v: usize| x.deaths.iter().filter(|d| wd(d.day) && d.village as usize == v && d.cause as usize == fv_mind_lab::wild::world::Cause::Hunger.ix()).count();
            for v in 0..nv {
                let e = sub(nvx.get(v).copied().unwrap_or_default(), pv.get(v).copied().unwrap_or_default());
                n18v.push(format!("| {} | {}{v} | {} | {} | {:.0} | {} |", day / 30, ["", "*", "~"][kinds[v] as usize], day_share(e[0]), day_share(e[1]), e[1][1] as f64 / 1000.0, hunger(v)));
            }
            let gen_of = |i: usize| gen.get(&x.uid[i]).copied().unwrap_or(0);
            #[derive(Default)] struct G { n: usize, disgust: usize, guilt: usize, c: [u64; 4], cd: [u64; 4], ate: [[u64; 2]; 2], ep: [u64; 2], hold: usize, w: i64, lv: i64, st: i64, links: usize, tact: [[u64; 2]; 2], tn: [[u64; 2]; 2], ton: [[u64; 2]; 2] }
            let mut by: std::collections::BTreeMap<(u8, bool, u32), G> = Default::default();
            for &i in &alive {
                if w.bodies[i].wanderer || s.home[i] as usize >= nv { continue; }
                let v = &s.folk[i];
                let (a, b) = (np.get(&x.uid[i]).copied().unwrap_or_default(), pp.get(&x.uid[i]).copied().unwrap_or_default());
                let e = by.entry((kinds[s.home[i] as usize], v.ext9.held, gen_of(i))).or_default();
                let d: Vec<u64> = (0..4).map(|k| (a.c[k] - b.c[k].min(a.c[k])) as u64).collect();
                e.n += 1; if d[0] > 0 { e.disgust += 1; } if d[2] + d[3] > 0 { e.guilt += 1; }
                for k in 0..4 { e.c[k] += d[k]; e.cd[k] += (a.cd[k] - b.cd[k].min(a.cd[k])) as u64; }
                let ea = sub(a.ate, b.ate); for p in 0..2 { for q in 0..2 { e.ate[p][q] += ea[p][q]; } }
                for k in 0..2 { e.ep[k] += (a.ep[k] - b.ep[k].min(a.ep[k])) as u64; }
                for p in 0..2 { for q in 0..2 { e.tact[p][q] += a.tact[p][q] - b.tact[p][q].min(a.tact[p][q]); e.tn[p][q] += (a.tn[p][q] - b.tn[p][q].min(a.tn[p][q])) as u64; e.ton[p][q] += (a.ton[p][q] - b.ton[p][q].min(a.ton[p][q])) as u64; } }
                let ls: Vec<(i64, i64)> = fast3_links(&v.p).iter().map(|&(a, b, t)| v.p.m.store.find(a, b, t).map_or((0, 0), |k| { let l = v.p.m.store.link(k); (l.slow as i64, l.lval as i64) })).collect();
                if ls.iter().any(|&(w, lv)| w > 0 && lv < 0) { e.hold += 1; }
                for &(w, lv) in &ls { e.w += w; e.lv += lv; e.st += w * (-lv).max(0) / 1000; }
                e.links += ls.len();
            }
            let mean = |a: u64, n: u64| if n == 0 { "–".to_string() } else { format!("{:.0}", a as f64 / n as f64) };
            for ((k, held, g), e) in by.iter().rev() {
                let l = e.links.max(1) as f64;
                n18g.push(format!("| {} | {} | {} | {g} | {} | {} | {} | {} ({} by day) | {} | {} | {} | {} | {} | {} {} | {:.0}% | {:.0} | {:.0} | {:.0} | {} | {} | {} |",
                    day / 30, kname(*k), if *held { "believer" } else { "not" }, e.n, e.disgust, e.guilt, e.c[0], e.cd[0], e.c[1], e.c[2], e.c[3], day_share(e.ate[1]), day_share(e.ate[0]), e.ep[0], e.ep[1],
                    e.hold as f64 * 100.0 / e.n.max(1) as f64, e.w as f64 / l, e.lv as f64 / l, e.st as f64 / l,
                    mean(e.tact[1][1], e.tn[1][1]), mean(e.tact[0][1], e.tn[0][1]), if e.tn[1][0] + e.tn[1][1] == 0 { "–".to_string() } else { format!("{:.0}%", (e.ton[1][0] + e.ton[1][1]) as f64 * 100.0 / (e.tn[1][0] + e.tn[1][1]) as f64) }));
            }
            prev18 = Some((nvx, np));
        }
        if s.setup.fast2 {
            let w = &s.w;
            let nv = w.huts.len();
            let seeded = belief_villages(s.spec.seed, nv, SALT_BFAST);
            let (pv, pp) = prev17.clone().unwrap_or_default();
            let (nvx, np) = fast_snap(&s);
            let sub = |a: [[u64; 2]; 2], b: [[u64; 2]; 2]| { let mut r = [[0u64; 2]; 2]; for i in 0..2 { for j in 0..2 { r[i][j] = a[i][j] - b[i][j].min(a[i][j]); } } r };
            let hunger = |v: usize| x.deaths.iter().filter(|d| wd(d.day) && d.village as usize == v && d.cause as usize == fv_mind_lab::wild::world::Cause::Hunger.ix()).count();
            // By village, then the seeded and unseeded villages together.
            let mut grp = [[[0u64; 2]; 2]; 2];
            let mut gh = [0usize; 2];
            for v in 0..nv {
                let e = sub(nvx.get(v).copied().unwrap_or_default(), pv.get(v).copied().unwrap_or_default());
                let g = seeded[v] as usize;
                for i in 0..2 { for j in 0..2 { grp[g][i][j] += e[i][j]; } }
                gh[g] += hunger(v);
                n17v.push(format!("| {} | {}{v} | {} | {} | {:.0} | {} |", day / 30, if seeded[v] { "*" } else { "" }, day_share(e[0]), day_share(e[1]), e[1][1] as f64 / 1000.0, hunger(v)));
            }
            for g in [1, 0] { n17v.push(format!("| {} | {} | {} | {} | {:.0} | {} |", day / 30, if g == 1 { "**seeded**" } else { "**unseeded**" }, day_share(grp[g][0]), day_share(grp[g][1]), grp[g][1][1] as f64 / 1000.0, gh[g])); }
            // By village group and generation: this month's counts per person (against the last
            // checkpoint; a newborn in a reused slot starts afresh), and belief-fast2's links now.
            let gen_of = |i: usize| gen.get(&x.uid[i]).copied().unwrap_or(0);
            #[derive(Default)] struct G { n: usize, disgust: usize, guilt: usize, c: [u64; 4], cd: [u64; 4], ate: [[u64; 2]; 2], hold: usize, sum: i64, links: usize }
            let mut by: std::collections::BTreeMap<(bool, u32), G> = Default::default();
            for &i in &alive {
                if w.bodies[i].wanderer || s.home[i] as usize >= nv { continue; }
                let u = x.uid[i];
                let (c, cd, a) = np.get(&u).copied().unwrap_or_default();
                let (c0, cd0, a0) = pp.get(&u).copied().unwrap_or_default();
                let d: Vec<u64> = (0..4).map(|k| (c[k] - c0[k].min(c[k])) as u64).collect();
                let e = by.entry((seeded[s.home[i] as usize], gen_of(i))).or_default();
                for k in 0..4 { e.cd[k] += (cd[k] - cd0[k].min(cd[k])) as u64; }
                e.n += 1; if d[0] > 0 { e.disgust += 1; } if d[2] + d[3] > 0 { e.guilt += 1; }
                for k in 0..4 { e.c[k] += d[k]; }
                let ea = sub(a, a0); for p in 0..2 { for q in 0..2 { e.ate[p][q] += ea[p][q]; } }
                let v = &s.folk[i];
                let ws: Vec<i64> = fast2_links(&v.p).iter().map(|&(a, b, t)| v.p.m.store.find(a, b, t).map_or(0, |k| v.p.m.store.link(k).slow as i64)).collect();
                if ws.iter().all(|&x| x > 0) { e.hold += 1; } e.sum += ws.iter().sum::<i64>(); e.links += ws.len();
            }
            for ((sd, g), e) in by.iter().rev() {
                n17g.push(format!("| {} | {} | {g} | {} | {} | {} | {} ({} by day) | {} ({}) | {} ({}) | {} ({}) | {} | {} | {:.0}% | {:.0} |", day / 30, if *sd { "seeded" } else { "unseeded" }, e.n, e.disgust, e.guilt, e.c[0], e.cd[0], e.c[1], e.cd[1], e.c[2], e.cd[2], e.c[3], e.cd[3], day_share(e.ate[1]), day_share(e.ate[0]), e.hold as f64 * 100.0 / e.n.max(1) as f64, e.sum as f64 / e.links.max(1) as f64));
            }
            prev17 = Some((nvx, np));
        }
        prev = Some(now); prev_day = *day; prev_alive = alive.len();
        last = Some(s);
    }
    if !n16b.is_empty() {
        println!("\n| month | belief | villages | generation | people | holding every link | mean link weight |\n|---|---|---|---|---|---|---|");
        for r in &n16b { println!("{r}"); }
    }
    if !n17v.is_empty() {
        println!("\n| month | village (* belief-fast2) | eaten by day, out of the fasting season | in it | kJ eaten by day in season (thousands) | hunger deaths |\n|---|---|---|---|---|---|");
        for r in &n17v { println!("{r}"); }
    }
    if !n17g.is_empty() {
        println!("\n| month | villages | generation | people | felt disgust (people) | felt guilt (people) | thinks food was weighed against disgust | refused | eaten, hunger outweighing it | eaten, hunger desperate | eaten by day in season | out of season | holding every belief-fast2 link | mean link weight |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        for r in &n17g { println!("{r}"); }
    }
    if !n18v.is_empty() {
        println!("\n| month | village (* seeded, ~ mixed) | eaten by day, out of the fasting window | in it | kJ eaten by day in the window (thousands) | hunger deaths |\n|---|---|---|---|---|---|");
        for r in &n18v { println!("{r}"); }
    }
    if !n18g.is_empty() {
        println!("\n| month | villages | belief-fast3 | generation | people | felt disgust (people) | felt guilt (people) | thinks food was weighed against disgust | refused | eaten, hunger outweighing it | eaten, hunger desperate | eaten by day in the window | out of it | good episodes: a meal, others seen | holding the belief | mean link weight | mean feeling | mean strength | fasting time's activation by day, in the window | out of it | thinks in the window it was on the mind |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        for r in &n18g { println!("{r}"); }
    }
    if !n16e.is_empty() {
        println!("\n| month | evening at the hut: belief-fire villages | the other villages | by village (* seeded) |\n|---|---|---|---|");
        for r in &n16e { println!("{r}"); }
    }
    if !n16f.is_empty() {
        println!("\n| month | alive | felt harms | cues credited | danger links formed | people holding a learnt fear | flights with a feared cue in sight | predator attacks | learnt fears now: cue (people, mean weight) |\n|---|---|---|---|---|---|---|---|---|");
        for r in &n16f { println!("{r}"); }
    }
    if !wx.is_empty() {
        println!("\n| month | region wind mean m/s | median | gale hours | wind at huts m/s | air at huts °C | rain h / snow h a hut | frost h a hut | hearth hours lit a day (mean of villages) | deaths (more than 2 km from the hut, median km) | cold deaths (wet over half, asleep, far, median km) |\n|---|---|---|---|---|---|---|---|---|---|---|");
        for r in &wx { println!("{r}"); }
    }
    println!("\n| month | alive | 50 and over | women 16–42 with reserves for a child | adults' reserves MJ (median / 10th pct) | larders by village MJ | deaths this month by cause (median km from home) |\n|---|---|---|---|---|---|---|");
    for r in &rb { println!("{r}"); }
    println!("\n| month | alive | grown habits held a person | pushes elsewhere | followed | followed % | latest generation alive |\n|---|---|---|---|---|---|---|");
    for r in &n13 { println!("{r}"); }
    println!("\n| month | season | alive | births blocked (no free slot) | felt hunger 600+, person-hours (a person) | felt hunger 900+ (a person) | lean, under 20 days' energy (a person) | village with most hunger 900+ (hours a person) |\n|---|---|---|---|---|---|---|---|");
    for r in &n14 { println!("{r}"); }
    println!("\n| run year | season | felt hunger 600+, hours a person (a 91-day season) | 900+ | lean |\n|---|---|---|---|---|");
    const SEASONS: [&str; 4] = ["spring", "summer", "autumn", "winter"];
    for ((y, se), e) in &by_season { let n = (e[3] / 91.0).max(1e-9); println!("| {y} | {} | {:.1} | {:.1} | {:.1} |", SEASONS[*se], e[0] / n, e[1] / n, e[2] / n); }
    println!("\nbirths blocked by run year (360-day years): {}", blocked_year.iter().map(|(y, b)| format!("year {y}: {b}")).collect::<Vec<_>>().join(", "));
    if last.as_ref().is_some_and(|s| s.setup.uses9()) {
        println!("\n| month | refused walks, person-hours (world) | held back (bridge) | children 3–8 walked back, hours | orphans: sent / picked up | children under 12 alive: founders / born | their deaths this month: founders / born |\n|---|---|---|---|---|---|---|");
        for r in &n9 { println!("{r}"); }
    }
    // (The distance walked a person-day and walks to water, from the run's `walks.csv`, a line a
    // checkpoint: not in the checkpoints. A month counted since a resume is whole; a run without
    // the counter, `nostudy` or older, has no table.)
    let walks: HashMap<u32, Vec<String>> = std::fs::read_to_string(format!("{dir}/walks.csv")).unwrap_or_default().lines().skip(1)
        .map(|l| l.split(',').map(|x| x.to_string()).collect::<Vec<_>>()).filter(|v| v.len() >= 12).map(|v| (v[0].parse().unwrap_or(0), v)).collect();
    let rows: Vec<&Vec<String>> = cks.iter().skip(base_first as usize).filter_map(|(d, _)| walks.get(d)).collect();
    if !rows.is_empty() {
        println!("\n| month (days) | person-days | walked m a person-day: mean | median | p90 | p99 | walks to water | km | m a walk to water | adults: person-days | median | p90 | p99 | days of 30 km or more |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        for v in rows {
            let (n, km): (f64, f64) = (v[10].parse().unwrap_or(0.0), v[11].parse().unwrap_or(0.0));
            // (Adults apart and long days: columns 12–17 and 26, from a file the newer counter began.)
            let a = |k: usize| v.get(k).cloned().unwrap_or_else(|| "–".to_string());
            println!("| {} ({}–{}) | {} | {} | {} | {} | {} | {} | {} | {:.0} | {} | {} | {} | {} | {} |", v[0].parse::<u32>().unwrap_or(0) / 30, v[1], v[0], v[2], v[3], v[4], v[5], v[6], v[10], v[11], if n > 0.0 { km * 1e3 / n } else { 0.0 },
                a(12), a(14), a(15), a(16), a(26));
        }
    }
    let Some(s) = last else { return };
    let x = &s.w.ext3;
    println!("\nbirths {} (blocked for want of a slot {}), deaths {}; slots {}", x.births.len(), x.blocked, x.deaths.len(), s.folk.len());
    let mut gl: Vec<f64> = x.births.iter().map(|b| b.gap_links as f64).collect();
    let mut gp: Vec<f64> = x.births.iter().map(|b| b.gap_places as f64).collect();
    println!("beliefs at birth (child against mother): general links {:.0}‰ mean diff (median), places not shared {:.0}‰ (median)", med(&mut gl), med(&mut gp));
    // Now, by the child's age (months), over checkpoints.
    let mut by: std::collections::BTreeMap<i32, (Vec<f64>, Vec<f64>)> = Default::default();
    for &(_, _, age, l, p) in &gaps_now { let e = by.entry(age / 30).or_default(); e.0.push(l as f64); e.1.push(p as f64); }
    println!("| child's age (months) | children × checkpoints | general links: mean diff ‰ (median, mean) | places not shared ‰ (median, mean) |\n|---|---|---|---|");
    for (a, (l, p)) in by.iter_mut() { println!("| {a} | {} | {:.0} ({:.1}) | {:.0} ({:.1}) |", l.len(), med(&mut l.clone()), mean(l), med(&mut p.clone()), mean(p)); }
    // Note 13: the same by the child's generation (founders 0).
    let mut byg: std::collections::BTreeMap<u32, (Vec<f64>, Vec<f64>)> = Default::default();
    for &(_, u, _, l, p) in &gaps_now { let e = byg.entry(gen.get(&u).copied().unwrap_or(0)).or_default(); e.0.push(l as f64); e.1.push(p as f64); }
    println!("\n| generation | children × checkpoints | general links: mean diff ‰ (median, mean) | places not shared ‰ (median, mean) |\n|---|---|---|---|");
    for (g, (l, p)) in byg.iter_mut() { println!("| {g} | {} | {:.0} ({:.1}) | {:.0} ({:.1}) |", l.len(), med(&mut l.clone()), mean(l), med(&mut p.clone()), mean(p)); }
    // Deaths by age at death.
    let bands = [(0, 365, "under 1"), (365, 3 * 365, "1–3"), (3 * 365, 12 * 365, "3–12"), (12 * 365, 40 * 365, "12–40"), (40 * 365, 60 * 365, "40–60"), (60 * 365, i32::MAX, "60+")];
    // (Note 09: founders, founded at any age, against people born in the run.)
    let slots = s.folk.len() as u32;
    println!("\n| age at death | cold | hunger | thirst | fire | predator | {} | of them founders |\n|---|---|---|---|---|---|---|---|", if s.w.sw.senesce { "senescence" } else { "old age" });
    for (lo, hi, nm) in bands {
        let mut c = [0; fv_mind_lab::wild::world::Cause::N];
        for d in x.deaths.iter().filter(|d| d.age >= lo && d.age < hi) { c[d.cause as usize] += 1; }
        let f = x.deaths.iter().filter(|d| d.age >= lo && d.age < hi && d.uid < slots).count();
        println!("| {nm} | {} | {} | {} | {} | {} | {} | {f} |", c[0], c[1], c[2], c[3], c[4], c[5]);
    }
    println!("\nalive by village at the end: {:?}", (0..s.w.huts.len()).map(|v| (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive && s.w.bodies[i].village as usize == v && !s.w.bodies[i].wanderer).count()).collect::<Vec<_>>());
    let (e, w) = s.w.gaps();
    println!("books at the end: energy {e} J, water {w} ml, larders {} kJ, meat {} kJ, nuts {} kJ, carers {:?}, carried water {:?}", s.w.larder_gap(), s.w.meat_gap(), s.w.nut_gap(), s.w.birth_gap(), s.w.carried_gaps());
}
