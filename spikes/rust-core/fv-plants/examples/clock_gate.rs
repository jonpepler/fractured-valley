//! Ruling R1's gate: the same grass patch grown per tick (the live clock) and
//! fast-forwarded (the growth clock) over the same span in the same fixed
//! weather, compared day by day.
//!
//!   cargo run --release -p fv-plants --example clock_gate -- [--days 30] [--every 200] [--size 8] [--path live|fast|both] [--out DIR]
//!
//! The live path saves a checkpoint (`fv_core::checkpoint::export`) every
//! 3 sim-hours in DIR and resumes from the newest one it finds: grass
//! state is all in the cells, so the world's checkpoint is the plants'.
//! Both paths: day and night, 12 h each: the engine sky `Sky::afternoon()`
//! from 06:00 to 18:00 and `Sky::NIGHT` otherwise (the engine has no day
//! cycle of its own, so the live path switches `sim.sky` every 3 h chunk); no rain.
//!
//! Tolerances, fixed before any result (lead's ruling, 22 Dec 09:00): the
//! daily rates of dry matter fixed (carbon) and of biomass change within
//! ±5 %, soil water use within ±10 % (transpiration is the engine's own
//! evaporation on the live path and a transpiration ratio on the fast path). The fast path takes its daily light and temperature from
//! the engine itself: 400 ticks on a throwaway copy, re-measured weekly.

use fv_core::cell::Cell;
use fv_core::checkpoint;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_plants::calendar::{Climate, Day};
use fv_plants::flora::Flora;
use fv_plants::grass::{self, Column};
use fv_plants::live::{self, LiveTally};

const TICKS_PER_DAY: u64 = 24 * 3600 * 20;

fn world(n: usize) -> World {
    let nz = 12;
    let mut w = World::new(n, n, nz, 11, celsius(18));
    let subs = w.subs.clone();
    let t = celsius(18);
    for y in 0..n { for x in 0..n {
        for z in 0..5 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, t, &subs)) }
        // Grass at 40 % of a full cell, alive.
        w.set(x, y, 5, Cell::solid_of(GRASS, 400, 1_200, t, &subs));
    }}
    w
}

#[derive(Debug, Default, Clone, Copy)]
struct Snap { shoot: i64, live: i64, roots: i64, soil_excess: i64, soil_water: i64 }

fn snap(sim: &Sim, cols: &[Column]) -> Snap {
    let w = &sim.world;
    let mut s = Snap::default();
    for c in cols {
        if c.has_grass(w) { let g = c.grass_at(); let cell = w.get(g[0], g[1], g[2]); s.shoot += cell.solid_mass().0; s.live += c.live }
        for k in 0..c.soil as usize { let p = c.soil_at(k); let cell = w.get(p[0], p[1], p[2]); s.soil_water += cell.water.0; if k == 0 { s.soil_excess += grass::root_mass(cell, &w.subs) } }
        s.roots += c.roots;
    }
    s
}

/// Mean absorbed PAR per grass cell per day (J) and mean grass air temperature, from `ticks` engine ticks on a copy.
fn measure(sim: &Sim, cols: &[Column], ticks: u64) -> (Vec<i64>, i64) {
    let mut copy = Sim::new(sim.world.clone(), sim.sky);
    let subs = copy.world.subs.clone();
    let ab = fv_plants::light::absorptance_permille(&subs[GRASS as usize]);
    let mut acc = vec![0i128; cols.len()];
    let (mut tsum, mut tn) = (0i128, 0i128);
    for k in 0..ticks {
        copy.step();
        if k < ticks / 4 { continue } // let light and heat settle
        for (i, c) in cols.iter().enumerate() {
            if !c.has_grass(&copy.world) { continue }
            let g = c.grass_at();
            let gi = copy.world.idx(g[0], g[1], g[2]);
            let cell = copy.world.cells[gi];
            let inc: i64 = copy.light.incident[gi].iter().sum();
            acc[i] += inc as i128 * live::intercept_permille(&cell, &subs) as i128 / 1_000 * ab as i128 / 1_000;
            tsum += (cell.gas_temperature().0 - 273_150) as i128;
            tn += 1;
        }
    }
    let n = (ticks - ticks / 4) as i128;
    (acc.iter().map(|a| (a / n * TICKS_PER_DAY as i128 / 1_000_000) as i64).collect(), (tsum / tn.max(1)) as i64)
}

fn main() {
    // A tiny world: the thread pool costs more than it saves (and the box is shared).
    if std::env::var("FV_THREADS").map_or(true, |v| v == "1") { fv_core::world::THREADS.store(1, core::sync::atomic::Ordering::Relaxed) }
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str, d: &str| -> String { args.iter().position(|a| a == k).map(|i| args[i + 1].clone()).unwrap_or(d.to_string()) };
    let days: u64 = get("--days", "30").parse().unwrap();
    let every: u64 = get("--every", "200").parse().unwrap();
    let n: usize = get("--size", "8").parse().unwrap();
    let path = get("--path", "both");
    let out = get("--out", "/tmp/claude-0/s/291648716190/scratchpad/clock_gate");
    std::fs::create_dir_all(&out).unwrap();

    if path == "fast" || path == "both" {
        let mut sim = Sim::new(world(n), Sky::afternoon());
        let mut flora = Flora::new(&sim, 11, 180);
        flora.light_every = 0;
        let t0 = std::time::Instant::now();
        for d in 0..days {
            if d % 7 == 0 {
                let (par, mc_day) = measure(&sim, &flora.columns, 400);
                let mut night = Sim::new(sim.world.clone(), Sky::NIGHT);
                night.world.tick = sim.world.tick;
                let (_, mc_night) = measure(&night, &flora.columns, 400);
                let mc = (mc_day + mc_night) / 2;
                // Light for 12 of the 24 hours, from the same sky.
                // The same sky, clear, for 12 hours; the air the wind brings.
                let global_j = fv_core::rad::daylight_w_m2(&Sky::afternoon()) * 12 * 3_600;
                for (c, p) in flora.columns.iter_mut().zip(par) { c.par_j = (p as i128 / 2 * fv_plants::calendar::MEASURED_FOR_J as i128 / global_j as i128) as i64 }
                let air = &sim.world.outside_air;
                // Vapour's pressure, mPa: its density (mg/m³) × 0.4615 J/(g K) × T.
                let mg_m3 = air.gas[Gas::Vapour as usize].0 * 1_000_000 / air.gas_volume_ml(&sim.world.subs) / 1_000;
                let ea = mg_m3 * 4_615 / 10_000 * air.gas_temperature().0 / 1_000;
                let day = fv_weather::Day { air_mc: mc, min_mc: mc_night.min(mc_day), max_mc: mc_day.max(mc_night), global_j, rel_humidity_permille: ea * 1_000 / fv_weather::lyneham::saturation_mpa(mc), ..Default::default() };
                let wind = fv_plants::calendar::isqrt(sim.flow.wind_mean.iter().map(|v| v * v).sum());
                let reference_um = fv_plants::water::reference_um(&day, global_j * 4 / 3, wind);
                eprintln!("fast: day {d}: humidity {} per mille, wind {wind} mm/s, reference evapotranspiration {reference_um} µm", day.rel_humidity_permille);
                flora.climate = Climate::Constant(Day { air_mc: mc, rain_um: 0, global_j, reference_um, ten_day_mc: mc });
                eprintln!("fast: day {d}: grass air {} m°C, PAR {} J/cell/day (mean of {})", mc, flora.columns.iter().map(|c| c.par_j).sum::<i64>() / flora.columns.len() as i64, flora.columns.len());
            }
            flora.grow_days(&mut sim, 1);
            let s = snap(&sim, &flora.columns);
            println!("fast day {:3} shoot {} live {} roots {} soil_excess {} soil_water {} stored_kJ {}", d + 1, s.shoot, s.live, s.roots, s.soil_excess, s.soil_water, flora.tally.stored / 1_000_000_000);
        }
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        eprintln!("fast path: {days} days in {:.1} s, books exact", t0.elapsed().as_secs_f64());
    }

    if path == "live" || path == "both" {
        // Resume from the newest checkpoint (one every 3 sim-hours).
        const CHUNK: u64 = TICKS_PER_DAY / 8;
        let mut best: Option<(u64, String)> = None;
        if let Ok(rd) = std::fs::read_dir(&out) { for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if let Some(t) = n.strip_prefix("live-t").and_then(|r| r.strip_suffix(".fvck")).and_then(|t| t.parse::<u64>().ok()) {
                if best.as_ref().map_or(true, |b| t > b.0) { best = Some((t, e.path().to_string_lossy().to_string())) }
            }
        }}
        let mut sim = match &best {
            Some((t, p)) => { eprintln!("live: resumed from {p} (tick {t})"); checkpoint::import(&std::fs::read(p).unwrap()) }
            None => Sim::new(world(n), Sky::afternoon()),
        };
        let mut cols = grass::columns(&sim.world);
        // The grass's plant state (live shoot, roots) isn't in the world's
        // checkpoint until the Sim::ext slot lands: keep it beside it.
        if let Some((t, _)) = &best {
            let txt = std::fs::read_to_string(format!("{out}/cols-t{t}.txt")).expect("columns saved with the checkpoint");
            for (c, line) in cols.iter_mut().zip(txt.lines()) {
                let v: Vec<i64> = line.split_whitespace().map(|x| x.parse().unwrap()).collect();
                assert_eq!((v[0], v[1]), (c.x as i64, c.y as i64));
                c.live = v[2];
                c.roots = v[3];
            }
        }
        let mut tally = LiveTally::default();
        let end = days * TICKS_PER_DAY;
        while sim.world.tick < end {
            let t0 = std::time::Instant::now();
            let stop = ((sim.world.tick / CHUNK) + 1) * CHUNK;
            let hour = (sim.world.tick / (TICKS_PER_DAY / 24)) % 24;
            sim.sky = if (6..18).contains(&hour) { Sky::afternoon() } else { Sky::NIGHT };
            while sim.world.tick < stop {
                live::pulse(&mut sim, &mut cols, every, &mut tally, None);
                sim.step();
            }
            let s = snap(&sim, &cols);
            let hours = sim.world.tick / (TICKS_PER_DAY / 24);
            println!("live hour {:4} shoot {} live {} roots {} soil_excess {} soil_water {} gaps {} {}", hours, s.shoot, s.live, s.roots, s.soil_excess, s.soil_water, sim.energy_gap(), sim.mass_gap());
            assert!(sim.first_impossible().is_none(), "impossible store at hour {hours}");
            let txt: String = cols.iter().map(|c| format!("{} {} {} {}\n", c.x, c.y, c.live, c.roots)).collect();
            std::fs::write(format!("{out}/cols-t{}.txt", sim.world.tick), txt).unwrap();
            std::fs::write(format!("{out}/live-t{}.fvck", sim.world.tick), checkpoint::export(&sim)).unwrap();
            eprintln!("live: hour {hours} done; {:.0} µs/tick", t0.elapsed().as_secs_f64() * 1e6 / CHUNK as f64);
        }
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
    }
}
