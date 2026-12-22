//! Ruling R1's gate: the same grass patch grown per tick (the live clock) and
//! fast-forwarded (the growth clock) over the same span in the same fixed
//! weather, compared day by day.
//!
//!   cargo run --release -p fv-plants --example clock_gate -- [--days 30] [--every 200] [--size 8] [--path live|fast|both] [--out DIR]
//!
//! The live path saves a checkpoint (`fv_core::checkpoint::export`) at the end
//! of every sim-day in DIR and resumes from the newest one it finds: grass
//! state is all in the cells, so the world's checkpoint is the plants'.
//! Both paths: engine sky `Sky::afternoon()` all day (the engine has no day
//! cycle), no rain. The fast path takes its daily light and temperature from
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
struct Snap { shoot: i64, live: i64, roots: i64, soil_water: i64 }

fn snap(sim: &Sim, cols: &[Column]) -> Snap {
    let w = &sim.world;
    let mut s = Snap::default();
    for c in cols {
        if c.has_grass(w) { let g = c.grass_at(); let cell = w.get(g[0], g[1], g[2]); s.shoot += cell.solid_mass().0; s.live += grass::live_mass(cell) }
        for k in 0..c.soil as usize { let p = c.soil_at(k); let cell = w.get(p[0], p[1], p[2]); s.soil_water += cell.water.0; if k == 0 { s.roots += grass::root_mass(cell, &w.subs) } }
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
                let (par, mc) = measure(&sim, &flora.columns, 400);
                for (c, p) in flora.columns.iter_mut().zip(par) { c.par_j = p }
                flora.climate = Climate::Constant(Day { air_mc: mc, rain_um: 0 });
                eprintln!("fast: day {d}: grass air {} m°C, PAR {} J/cell/day", mc, flora.columns[0].par_j);
            }
            flora.grow_days(&mut sim, 1);
            let s = snap(&sim, &flora.columns);
            println!("fast day {:3} shoot {} live {} roots {} soil_water {} stored_kJ {}", d + 1, s.shoot, s.live, s.roots, s.soil_water, flora.tally.stored / 1_000_000_000);
        }
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        eprintln!("fast path: {days} days in {:.1} s, books exact", t0.elapsed().as_secs_f64());
    }

    if path == "live" || path == "both" {
        // Resume from the newest daily checkpoint.
        let mut start = 0u64;
        let mut sim = None;
        for d in (1..=days).rev() {
            let p = format!("{out}/live-day{d}.fvck");
            if let Ok(b) = std::fs::read(&p) { sim = Some(checkpoint::import(&b)); start = d; eprintln!("live: resumed from {p}"); break }
        }
        let mut sim = sim.unwrap_or_else(|| Sim::new(world(n), Sky::afternoon()));
        let cols = grass::columns(&sim.world);
        let mut tally = LiveTally::default();
        let t0 = std::time::Instant::now();
        for d in start..days {
            for _ in 0..TICKS_PER_DAY {
                live::pulse(&mut sim, &cols, every, &mut tally);
                sim.step();
            }
            let s = snap(&sim, &cols);
            println!("live day {:3} shoot {} live {} roots {} soil_water {} fixed_ug {} sap_ug {} undone {} gaps {} {}", d + 1, s.shoot, s.live, s.roots, s.soil_water, tally.fixed, tally.sap, tally.undone, sim.energy_gap(), sim.mass_gap());
            assert!(sim.first_impossible().is_none(), "impossible store on day {}", d + 1);
            std::fs::write(format!("{out}/live-day{}.fvck", d + 1), checkpoint::export(&sim)).unwrap();
            eprintln!("live: day {} done, {:.0} s so far", d + 1, t0.elapsed().as_secs_f64());
        }
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
    }
}
