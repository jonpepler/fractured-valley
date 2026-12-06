//! 32-bit audit: measures the range of every stored Cell field, the per-tick
//! increments, the per-face fluxes and the main intermediates, on the
//! campfire and valley scenes, plus the coarse level (40 cm).
use fv_core::cell::*;
use fv_core::flow::Flow;
use fv_core::levels::{Params, ENERGY, NF};
use fv_core::rad::Sky;
use fv_core::scene::{campfire, valley};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::transport::{self, Side};
use fv_core::units::*;
use fv_core::world::World;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

fn bits(v: u128) -> usize { 128 - v.leading_zeros() as usize }

#[derive(Clone)]
struct Hist { bins: [u64; 129], n: u64, nz: u64, min_nz: u128, max: u128, max_signed: i128, min_signed: i128, total: u128, lost: [u128; 41] }
impl Default for Hist { fn default() -> Hist { Hist { bins: [0; 129], n: 0, nz: 0, min_nz: u128::MAX, max: 0, max_signed: i128::MIN, min_signed: i128::MAX, total: 0, lost: [0; 41] } } }
impl Hist {
    fn add(&mut self, v: i128) {
        let a = v.unsigned_abs();
        self.n += 1;
        self.bins[bits(a)] += 1;
        self.max = self.max.max(a);
        self.max_signed = self.max_signed.max(v);
        self.min_signed = self.min_signed.min(v);
        if a > 0 { self.nz += 1; self.min_nz = self.min_nz.min(a) }
        self.total += a;
        for k in 0..41 { self.lost[k] += a & ((1u128 << k) - 1) }
    }
    /// Share of nonzero values below 2^k (zeroed by a unit of 2^k).
    fn below(&self, k: usize) -> f64 { if self.nz == 0 { return 0.0 } (1..=k).map(|b| self.bins[b]).sum::<u64>() as f64 / self.nz as f64 }
    fn lost_share(&self, k: usize) -> f64 { if self.total == 0 { 0.0 } else { self.lost[k] as f64 / self.total as f64 } }
    fn median_bits(&self) -> usize {
        let mut acc = 0; for b in 1..129 { acc += self.bins[b]; if acc * 2 >= self.nz { return b } } 0
    }
}

#[derive(Default)]
struct Stats { h: BTreeMap<String, Hist> }
impl Stats {
    fn add(&mut self, k: &str, v: i128) { self.h.entry(k.to_string()).or_default().add(v) }
    fn print(&self, title: &str) {
        println!("\n### {title}");
        println!("| quantity | n | nonzero | min |v|>0 | median bits | max |v| | bits | signed range | <2^10 | <2^20 | lost@2^6 | lost@2^10 | lost@2^12 |");
        println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        for (k, h) in &self.h {
            let mn = if h.min_nz == u128::MAX { "-".to_string() } else { h.min_nz.to_string() };
            let signed = if h.min_signed < 0 { format!("{} .. {}", h.min_signed, h.max_signed) } else { format!("≥0 ..{}", h.max_signed) };
            println!("| {k} | {} | {} | {mn} | {} | {} | {} | {signed} | {:.3} | {:.3} | {:.2e} | {:.2e} | {:.2e} |", h.n, h.nz, h.median_bits(), h.max, bits(h.max), h.below(10), h.below(20), h.lost_share(6), h.lost_share(10), h.lost_share(12));
        }
    }
}

fn cell_fields(c: &Cell) -> [(&'static str, i64); 20] {
    [("solid.volatile", c.solid[0].0), ("solid.char", c.solid[1].0), ("solid.mineral", c.solid[2].0), ("water", c.water.0),
     ("gas.O2", c.gas[0].0), ("gas.N2", c.gas[1].0), ("gas.CO2", c.gas[2].0), ("gas.vapour", c.gas[3].0), ("gas.fuel", c.gas[4].0), ("gas.soot", c.gas[5].0), ("gas.droplets", c.gas[6].0),
     ("energy(gas)", c.energy.0), ("solid_energy", c.solid_energy.0), ("skin", c.skin.0), ("nuclear", c.nuclear.0), ("flame", c.flame.0),
     ("front", c.front as i64), ("substance", c.substance as i64), ("bonds", c.bonds as i64), ("lit", c.lit as i64)]
}

fn record_cells(st: &mut Stats, before: &[Cell], after: &[Cell], subs: &[Substance]) {
    for (i, c) in after.iter().enumerate() {
        let fs = cell_fields(c);
        let bs = cell_fields(&before[i]);
        for (j, (k, v)) in fs.iter().enumerate() {
            st.add(&format!("cell {k}"), *v as i128);
            let d = *v as i128 - bs[j].1 as i128;
            if j < 17 { st.add(&format!("Δ/tick {k}"), d) }
        }
        let gc = c.gas_capacity().0;
        let sc = c.solid_capacity(subs).0;
        let kc = c.skin_capacity(subs).0;
        st.add("derived gas_capacity nJ/K", gc as i128);
        st.add("derived solid_capacity nJ/K", sc as i128);
        st.add("derived skin_capacity nJ/K", kc as i128);
        let tg = c.gas_temperature().0;
        if gc > 0 { st.add("derived T gas mK", tg as i128); st.add("product gas_cap×T (nJ/K·mK)", gc as i128 * tg as i128) }
        if sc > 0 {
            let ts = c.solid_temperature(subs).0;
            st.add("derived T solid mK", ts as i128);
            st.add("product solid_cap×T (nJ/K·mK)", sc as i128 * ts as i128);
        }
        if kc > 0 { st.add("derived T skin mK", c.surface_temperature(subs).0 as i128) }
        st.add("derived gas_volume_ml", c.gas_volume_ml(subs) as i128);
        st.add("derived total gas mass µg", c.gas_mass().0 as i128);
        st.add("derived latent µJ", c.latent().0 as i128);
        st.add("derived chemical µJ", c.chemical(subs).0 as i128);
    }
}

fn record_side(st: &mut Stats, s: &Side) {
    st.add("side t", s.t.0 as i128); st.add("side t_cond", s.t_cond.0 as i128); st.add("side t_skin", s.t_skin.0 as i128);
    st.add("side gas_ml", s.gas_ml as i128); st.add("side half µW/K", s.half.0 as i128); st.add("side excess µg", s.excess.0 as i128);
    st.add("side flame_t", s.flame_t.0 as i128); st.add("side flame_heat µJ", s.flame_heat.0 as i128); st.add("side flame_fill", s.flame_fill as i128);
    st.add("side fuel_g µW/K", s.fuel_g as i128); st.add("side reached", s.reached as i128); st.add("side water_g µW/K", s.water_g as i128);
    st.add("side cap_cond nJ/K", s.cap_cond as i128); st.add("side cap_skin nJ/K", s.cap_skin as i128);
}

/// diffuse_face's conduction, step by step, recording each intermediate.
fn conduction_parts(st: &mut Stats, a: &Side, b: &Side, axis: usize, f: &transport::Flux) {
    let (ga, gb) = (a.half.0.max(1) as i128, b.half.0.max(1) as i128);
    st.add("int g_a×g_b (series numerator)", ga * gb);
    let mut g = ga * gb / (ga + gb);
    let (mut ta, mut tb) = (a.t_cond, b.t_cond);
    let film = a.permeable != b.permeable;
    if film {
        let solid = if a.permeable { gb } else { ga };
        let fl = if axis == 2 && b.wet && !a.permeable { b.water_g as i128 } else { transport::FILM.0 as i128 };
        st.add("int solid×film (series numerator)", solid * fl);
        g = solid * fl / (solid + fl);
        if !a.permeable { ta = a.t_skin }
        if !b.permeable { tb = b.t_skin }
    }
    let (ca, cb) = (if film && !a.permeable { a.cap_skin } else { a.cap_cond }, if film && !b.permeable { b.cap_skin } else { b.cap_cond });
    let dt = (ta - tb).0 as i128;
    st.add("int face g µW/K", g);
    st.add("int face ΔT mK", dt);
    st.add("int g×ΔT (µW/K·mK)", g * dt);
    let linear = (g * dt / 1000) * 50 / 1000;
    st.add("int linear g·ΔT·dt µJ", linear);
    if ca > 0 && cb > 0 {
        let gdt = 6 * g * 50 * (1i128 << 32);
        st.add("int 6g·dt·2^32", gdt);
        let x = gdt / ca as i128 + gdt / cb as i128;
        st.add("int x (implicit factor, 2^-32)", x);
        st.add("int linear·2^32", linear * (1i128 << 32));
        st.add("int conducted denominator 2^32+x", (1i128 << 32) + x);
        // cost proxy: shift-subtract span of the final division
        st.add("cost span bits linear·2^32 / (2^32+x)", (bits((linear * (1i128 << 32)).unsigned_abs()) as i128 - bits(((1i128 << 32) + x) as u128) as i128).max(0));
        st.add("cost span bits gdt·2^32 / ca", (bits(gdt as u128) as i128 - bits(ca as u128) as i128).max(0));
    }
    let tag = if film { "film" } else if a.permeable { "gas-gas" } else { "solid-solid" };
    st.add(&format!("flux energy [{tag}]"), f.energy.0 as i128);
    // ΔT that gives one unit of flux on this face (dead band), in µK, for 1 µJ.
    if g > 0 { st.add(&format!("deadband µK per µJ [{tag}]"), 1_000_000_000i128 * 1000 / (g * 50)) }
}

fn record_faces(st: &mut Stats, w: &World, flow: &Flow) {
    let p = transport::prepare(w, flow);
    for s in &p.sides { record_side(st, s) }
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let i = w.idx(x, y, z);
        for axis in 0..3 {
            let Some((f, ni)) = p.faces.get(w, i, x, y, z, axis, 1) else { continue };
            st.add("flux energy (conducted)", f.energy.0 as i128);
            st.add("flux carried (mix+push)", f.carried.0 as i128);
            st.add("flux flame contact", f.flame.0 as i128);
            for k in 0..GASES { st.add(&format!("flux gas[{k}]"), f.gas[k].0 as i128) }
            if ni != usize::MAX { conduction_parts(st, &p.sides[i], &p.sides[ni], axis, &f) }
        }
    }}}
    // carried energy intermediates: m×c (nJ/K) for an eighth of the gas, and ×T
    for c in &w.cells {
        for k in 0..GASES {
            let m = c.gas[k].0 / 8;
            let mc = m as i128 * GAS_SPECIFIC_HEAT[k].0 as i128;
            st.add("int carried m/8×c (nJ/K)", mc);
            st.add("int carried m/8×c×T", mc * c.gas_temperature().0 as i128);
        }
    }
}

fn run(name: &str, mut sim: Sim, ticks: usize, faces_every: usize) {
    let st = Arc::new(Mutex::new(Stats::default()));
    let fl = Arc::new(Mutex::new(Stats::default()));
    let counter = Arc::new(Mutex::new(0usize));
    {
        let (st, cnt) = (st.clone(), counter.clone());
        sim.diffuse_hook = Some(Box::new(move |w: &mut World, flow: &Flow| {
            let mut c = cnt.lock().unwrap();
            if *c % faces_every == 0 { record_faces(&mut st.lock().unwrap(), w, flow) }
            *c += 1;
            transport::diffuse(w, flow);
        }));
    }
    let t0 = std::time::Instant::now();
    for t in 0..ticks {
        let before = sim.world.cells.clone();
        sim.step();
        record_cells(&mut fl.lock().unwrap(), &before, &sim.world.cells, &sim.world.subs);
        let mut f = fl.lock().unwrap();
        for v in &sim.flow.vel { for a in 0..3 { f.add("flow vel mm/s", v[a] as i128) } }
        for p in &sim.flow.pressure { f.add("flow pressure", *p as i128) }
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
        if t % 100 == 99 { eprintln!("{name}: tick {} ({:.1} s)", t + 1, t0.elapsed().as_secs_f64()) }
    }
    let lit = sim.world.cells.iter().filter(|c| c.lit).count();
    println!("\n## {name}: {ticks} ticks, {} cells, lit now {lit}, {:.1} s", sim.world.cells.len(), t0.elapsed().as_secs_f64());
    fl.lock().unwrap().print(&format!("{name}: stored fields, derived, per-tick increments (every tick, every cell)"));
    st.lock().unwrap().print(&format!("{name}: sides, faces and intermediates (diffusion phase, every {faces_every} ticks)"));
}

fn run_levels(name: &str, mut sim: Sim, ticks: usize) {
    let nb = sim.world.bx * sim.world.by * sim.world.bz;
    let w = &sim.world;
    let coarse: Vec<bool> = (0..nb).map(|b| w.cells[b * 512..(b + 1) * 512].iter().all(|c| c.bonds == 0 && !c.lit && c.solid_mass().0 == 0)).collect();
    eprintln!("{} of {nb} bricks start coarse", coarse.iter().filter(|&&c| c).count());
    sim.enable_levels(Params::default(), &coarse);
    let mut st = Stats::default();
    let names = ["O2", "N2", "CO2", "vapour", "fuel", "soot", "droplets", "energy"];
    let mut prev: Vec<[i64; NF]> = sim.levels.as_ref().unwrap().coarse.clone();
    let t0 = std::time::Instant::now();
    for t in 0..ticks {
        sim.step();
        let lv = sim.levels.as_ref().unwrap();
        // the register, mid coarse step (before refluxing on the 4th tick)
        for r in &lv.register { for f in 0..NF { st.add(&format!("register {}", names[f]), r[f] as i128) } }
        for d in &lv.dc { for f in 0..NF { st.add(&format!("dc (coarse flux sum) {}", names[f]), d[f] as i128) } }
        if lv.sub == 0 {
            for (c, f) in lv.coarse.iter().enumerate() {
                for k in 0..NF {
                    st.add(&format!("coarse {}", names[k]), f[k] as i128);
                    if prev.len() == lv.coarse.len() { st.add(&format!("Δ/coarse step {}", names[k]), f[k] as i128 - prev[c][k] as i128) }
                }
                let cap: i64 = (0..GASES).map(|k| f[k] * GAS_SPECIFIC_HEAT[k].0).sum();
                st.add("coarse gas capacity nJ/K", cap as i128);
                st.add("coarse energy-latent", (f[ENERGY] - f[3] * LATENT_HEAT_VAPOUR.0) as i128);
            }
            for v in &lv.flow.vel { for a in 0..3 { st.add("coarse flow vel", v[a] as i128) } }
            for p in &lv.flow.pressure { st.add("coarse flow pressure", *p as i128) }
            for p in &lv.pulled { for k in 0..GASES { st.add("pulled", p[k] as i128) } }
            prev = lv.coarse.clone();
        }
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
        if t % 100 == 99 { eprintln!("{name}: tick {} ({:.1} s)", t + 1, t0.elapsed().as_secs_f64()) }
    }
    let lv = sim.levels.as_ref().unwrap();
    let coarse_bricks = lv.is_coarse.iter().filter(|&&c| c).count();
    println!("\n## {name}: {ticks} ticks, levels on, {coarse_bricks}/{nb} bricks coarse at the end, {:.1} s", t0.elapsed().as_secs_f64());
    st.print(&format!("{name}: coarse level (40 cm) fields"));
}

fn campfire_sim(n: usize, nz: usize) -> Sim {
    let f = campfire(n, nz);
    let mut sim = Sim::new(f.world, Sky::afternoon());
    for t in 0..30 { for (i, &(x, y, z)) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) } }
    sim
}

fn valley_sim(n: usize, sky: Sky, lit: bool) -> Sim {
    let v = valley(7, n, 32, 60);
    let (cx, cy) = (v.crib.0.min(n - 4), v.crib.1.min(n - 4));
    let gz = v.ground_at(cx, cy) as u16 + 1;
    let mut sim = Sim::new(v.world, sky);
    if lit { for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) } }
    sim
}

fn statics() {
    println!("size_of::<Cell>() = {} B", core::mem::size_of::<Cell>());
    println!("size_of::<Side>() = {} B, size_of::<Flux>() = {} B", core::mem::size_of::<Side>(), core::mem::size_of::<transport::Flux>());
    let subs = table();
    println!("\n### A full cell of each substance at temperature T (typical moisture)");
    println!("| substance | T °C | solid µg | bits | water µg | heat capacity nJ/K | solid_energy µJ | bits | skin µJ | gas energy µJ | nuclear µJ | bits |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    for s in 1..subs.len() as u8 {
        for tc in [-40, 15, 100, 600, 1500] {
            let c = Cell::solid_of(s, 1000, subs[s as usize].typical_moisture, celsius(tc), &subs);
            println!("| {} | {tc} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |", subs[s as usize].name, c.solid_mass().0, bits(c.solid_mass().0 as u128), c.water.0, c.heat_capacity(&subs).0, c.solid_energy.0, bits(c.solid_energy.0 as u128), c.skin.0, c.energy.0, c.nuclear.0, bits(c.nuclear.0 as u128));
        }
    }
    for tc in [0, 15, 100] {
        let c = Cell::puddle(CELL_MM, celsius(tc), &subs);
        println!("| open water, full cell | {tc} | 0 | 0 | {} | {} | {} | {} | {} | {} | 0 | 0 |", c.water.0, c.heat_capacity(&subs).0, c.solid_energy.0, bits(c.solid_energy.0 as u128), c.skin.0, c.energy.0);
    }
    for tc in [-40, 15, 1500] {
        let c = Cell::air(celsius(tc), &subs);
        println!("| air (fresh, 1 L, at fixed mass) | {tc} | 0 | 0 | 0 | {} | 0 | 0 | 0 | {} | 0 | 0 |", c.heat_capacity(&subs).0, c.energy.0);
    }
    // Hot face pairs: one tick's flux across, and the intermediates.
    println!("\n### One face between two cells (diffuse_face), µJ per tick");
    println!("| pair | conducted | carried | film |");
    println!("|---|---|---|---|");
    let amb = celsius(15);
    let pairs: Vec<(&str, Cell, Cell)> = vec![
        ("iron 1500 | iron 15", Cell::solid_of(IRON, 1000, 0, celsius(1500), &subs), Cell::solid_of(IRON, 1000, 0, celsius(15), &subs)),
        ("stone 1500 | stone 15", Cell::solid_of(STONE, 1000, 2, celsius(1500), &subs), Cell::solid_of(STONE, 1000, 2, celsius(15), &subs)),
        ("stone 15.001 | stone 15 (1 mK)", Cell::solid_of(STONE, 1000, 2, Temperature(celsius(15).0 + 1), &subs), Cell::solid_of(STONE, 1000, 2, celsius(15), &subs)),
        ("iron 15.001 | iron 15 (1 mK)", Cell::solid_of(IRON, 1000, 0, Temperature(celsius(15).0 + 1), &subs), Cell::solid_of(IRON, 1000, 0, celsius(15), &subs)),
        ("air 15.001 | air 15 (1 mK)", Cell::air(Temperature(celsius(15).0 + 1), &subs), Cell::air(celsius(15), &subs)),
        ("air 15.1 | air 15 (100 mK)", Cell::air(Temperature(celsius(15).0 + 100), &subs), Cell::air(celsius(15), &subs)),
        ("air 1500 | air 15", Cell::air(celsius(1500), &subs), Cell::air(celsius(15), &subs)),
        ("iron 1500 | air 15 (film)", Cell::solid_of(IRON, 1000, 0, celsius(1500), &subs), Cell::air(celsius(15), &subs)),
        ("stone 15.1 | air 15 (film, 100 mK)", Cell::solid_of(STONE, 1000, 2, Temperature(celsius(15).0 + 100), &subs), Cell::air(celsius(15), &subs)),
        ("water 100 | stone 15", Cell::puddle(CELL_MM, celsius(100), &subs), Cell::solid_of(STONE, 1000, 2, celsius(15), &subs)),
    ];
    let mut st = Stats::default();
    for (name, a, b) in &pairs {
        let (sa, sb) = (transport::side(a, &subs, amb), transport::side(b, &subs, amb));
        let f = transport::diffuse_face(a, &sa, b, &sb, 0, 0);
        conduction_parts(&mut st, &sa, &sb, 0, &f);
        println!("| {name} | {} | {} | {} |", f.energy.0, f.carried.0, f.film);
    }
    st.print("intermediates of those faces");
}

fn main() {
    let which = std::env::args().nth(1).unwrap_or_default();
    if which.is_empty() || which == "static" { statics() }
    if which.is_empty() || which == "campfire" { run("campfire(24,16), afternoon, torches 30 ticks", campfire_sim(24, 16), 400, 1) }
    if which.is_empty() || which == "valley" { run("valley(7, 48×48×32), afternoon, crib lit", valley_sim(48, Sky::afternoon(), true), 300, 2) }
    if which.is_empty() || which == "night" { run("valley(7, 48×48×32), clear night, no fire", valley_sim(48, Sky::NIGHT, false), 200, 2) }
    if which.is_empty() || which == "levels" { run_levels("campfire(48,32) on two levels", campfire_sim(48, 32), 400) }
}
