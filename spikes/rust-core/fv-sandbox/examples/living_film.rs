//! Films of a living valley with the sound the same run made (see `film`).
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!     cargo run --release -p fv-sandbox --example living_film -- OUT_DIR SCENE...

mod film;

use film::{db, Film, H, W};
use fv_render::Camera;
use fv_sandbox::{compose_world, decode_frame, Blocks};
use fv_sound::event::How;
use fv_sound::ground::Ground;
use fv_sound::scenes::{Drop, Lie};
use fv_sound::{hear_all, scenes, Ears, Event, Kind};
use fv_wasm::sandbox::Sandbox;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, scenes) = args.split_first().expect("OUT_DIR SCENE...");
    for s in scenes {
        match s.as_str() {
            "meadow" => meadow(out),
            "meadow-to-wood" => into_the_wood(out),
            "tree-falls" => tree_falls(out),
            "damp-log" => damp_log(out),
            "ground-stick" | "ground-log" | "ground-stone" => grounds(out, &s["ground-".len()..]),
            other => panic!("no scene {other}"),
        }
    }
}

/// How many leaves the ears count, how many touch a second, and the wind over
/// them, m/s.
fn stirred(ev: &[Event]) -> (i64, i64, f64) {
    ev.iter().filter_map(|e| if let How::Stir(s) = &e.how { Some(s) } else { None }).fold((0, 0, 0.0f64), |a, s| (a.0 + s.leaves, a.1 + s.touches, a.2.max(s.air_mm_s as f64 / 1000.0)))
}

/// A generated valley, drawn whole though the world holds none of it.
struct Land { s: Sandbox, ears: Ears, size: [i32; 3], blocks: Blocks }

impl Land {
    fn new(metres: u32, seed: u32, wind: [i32; 2]) -> Land {
        let mut s = Sandbox::generated(metres, seed).unwrap();
        s.set_wind(wind[0], wind[1]);
        s.set_film(true);
        s.set_detail(1);
        let v = s.size();
        Ears::listen(s.sim_mut());
        Land { s, ears: Ears::new(), size: [v[0] as i32, v[1] as i32, v[2] as i32], blocks: Blocks::default() }
    }
    fn picture(&mut self, f: &mut Film, at: [i32; 3], scale: u32) -> Vec<u8> {
        self.s.set_focus(at[0], at[1]);
        self.s.set_screen(at[0], at[1], at[2], 0, W / scale, H / scale);
        let (view, world) = loop {
            let f2 = decode_frame(&self.s.view()).expect("a frame");
            let more = f2.patch.is_some();
            if let Some(p) = f2.patch { self.blocks.apply(f2.bricks, p) }
            f.r.set_far_blend(f2.blend);
            let (reset, ids) = self.blocks.take_changed();
            if reset { f.r.clear_block_groups() }
            for id in ids { let (mut b, mut far) = (Vec::new(), Vec::new()); self.blocks.turned_brick(id, f2.world, false, 0, &mut b, &mut far); f.r.set_block_group_far(id, b, far) }
            if self.s.unsummarised() == 0 && self.s.shadows_left() == 0 && !more { break (f2.view, f2.world) }
            self.s.fill(1e9);
        };
        let v = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
        f.r.set_world_box(Some([world[0] as i32, world[1] as i32]));
        f.r.set_sky(&self.s.sim().sky);
        f.r.set_living(self.s.living_now());
        f.r.render(&v, &Camera { centre: at, scale })
    }
    /// One step of the world, listened to from `at`.
    fn step(&mut self, at: [i32; 3]) -> (Vec<Event>, Vec<fv_sound::Heard>) {
        self.s.step(1);
        self.ears.head = Some(at);
        let ev = self.ears.sense(self.s.sim());
        let heard = hear_all(&self.s.sim().world, at, &ev, 24);
        (ev, heard)
    }
    fn trees(&self) -> Vec<[i64; 3]> {
        let g = self.s.sim().world.gen.as_ref().expect("generated");
        let c = g.corner.map(|v| v as i64 * 8);
        g.gen.trees(c[0], c[1], c[0] + self.size[0] as i64, c[1] + self.size[1] as i64).into_iter().map(|t| [t[0] - c[0], t[1] - c[1], t[2] - c[2]]).collect()
    }
}

/// Metres from a place to the nearest tree, and how many stand within 10 m.
fn near(trees: &[[i64; 3]], at: [i32; 3]) -> (f64, usize) {
    let d = |t: &[i64; 3]| (((t[0] - at[0] as i64).pow(2) + (t[1] - at[1] as i64).pow(2)) as f64).sqrt() / 10.0;
    (trees.iter().map(d).fold(f64::INFINITY, f64::min), trees.iter().filter(|t| d(t) < 10.0).count())
}

/// An open place and a closely treed one within a walk of it (45 m): of all,
/// the pair with the most trees round the second, and the first 18 m from any.
fn places(l: &Land) -> ([i32; 2], [i32; 2]) {
    let t = l.trees();
    let all: Vec<[i32; 2]> = (10..l.size[1] / 8 - 10).flat_map(|y| (10..l.size[0] / 8 - 10).map(move |x| [x * 8, y * 8])).collect();
    let far = |a: &[i32; 2], b: &[i32; 2]| (((a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2)) as f64).sqrt();
    let wood = *all.iter().max_by_key(|p| near(&t, [p[0], p[1], 0]).1).expect("land");
    let open = *all.iter().filter(|p| far(p, &wood) < 450.0).max_by(|a, b| near(&t, [a[0], a[1], 0]).0.total_cmp(&near(&t, [b[0], b[1], 0]).0)).expect("land");
    (open, wood)
}

fn meadow(out: &str) {
    let mut f = Film::new(out, "meadow");
    let mut l = Land::new(50, 7, [2_000, 600]);
    let (open, _) = places(&l);
    let t = l.trees();
    let g = l.s.ground(open[0], open[1]);
    let ear = [open[0], open[1], g + 16];
    f.title("Standing in a meadow in a light breeze");
    f.note("The dark hollows are pools of still water: puddles in the ground as it was made.");
    for _ in 0..900 { l.step(ear); }
    for k in 0..360 {
        let (ev, h) = l.step(ear);
        if k % 10 == 0 {
            let (leaves, touches, air) = stirred(&ev);
            f.say(0, format!("Wind over the valley {:.1} m/s; among what grows here at most {air:.1} m/s", 2.09));
            f.say(1, format!("{:.1} million blades and leaves within 26 m, {} thousand touches a second", leaves as f64 / 1e6, touches / 1000));
            f.say(2, format!("Rustle {:.0} dB here. Nearest tree {:.0} m away.", db(&h, |h| h.kind == Kind::WindVeg), near(&t, ear).0));
            f.say(3, format!("Bricks of ground the world has awake: {}. Nothing else is alive or moving.", l.s.sim().world.bricks()));
        }
        let px = if k % 20 == 0 || k == 0 { l.picture(&mut f, [open[0], open[1], g + 4], 3) } else { PIC.with(|p| p.borrow().clone()) };
        PIC.with(|p| *p.borrow_mut() = px.clone());
        f.tick(&ev, &h, &px);
    }
    f.end(true);
}

thread_local!(static PIC: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) });

/// Which valley has the thickest wood beside open grass.
fn woodiest() -> u32 {
    (1..40).max_by_key(|&seed| { let l = Land::new(100, seed, [0, 0]); let (o, w) = places(&l); let t = l.trees(); let many = near(&t, [w[0], w[1], 0]).1; if near(&t, [o[0], o[1], 0]).0 > 15.0 { many } else { 0 } }).expect("a valley")
}

fn into_the_wood(out: &str) {
    let seed = woodiest();
    let mut f = Film::new(out, "meadow-to-wood");
    let mut l = Land::new(100, seed, [3_000, 900]);
    let (open, wood) = places(&l);
    let t = l.trees();
    println!("valley {seed}: {} trees within 10 m of where the walk ends", near(&t, [wood[0], wood[1], 0]).1);
    let far = (((wood[0] - open[0]).pow(2) + (wood[1] - open[1]).pow(2)) as f64).sqrt();
    let at = |l: &Land, k: f64| { let p = [0, 1].map(|a| open[a] + ((wood[a] - open[a]) as f64 * k) as i32); [p[0], p[1], l.s.ground(p[0], p[1]) + 16] };
    f.title("Walking from open grass in among trees");
    f.note("The dark hollows are pools of still water: puddles in the ground as it was made.");
    f.note("Only the listener moves: no feet are heard, as nobody is there.");
    let here = at(&l, 0.0);
    for _ in 0..900 { l.step(here); }
    let ticks = 520;
    for k in 0..ticks {
        let part = ((k as f64 - 60.0) / (ticks as f64 - 120.0)).clamp(0.0, 1.0);
        let ear = at(&l, part);
        let (ev, h) = l.step(ear);
        if k % 10 == 0 {
            let (leaves, touches, air) = stirred(&ev);
            let (near, many) = near(&t, ear);
            f.say(0, format!("{:.0} of {:.0} m walked. Nearest tree {near:.0} m; {many} trees within 10 m", part * far / 10.0, far / 10.0));
            f.say(1, format!("Wind over the valley 3.1 m/s; among what grows within 26 m at most {air:.1} m/s"));
            f.say(2, format!("{:.1} million blades and leaves, {} thousand touches a second", leaves as f64 / 1e6, touches / 1000));
            let of = |m: u8| db(&h, |h| h.kind == Kind::WindVeg && h.material == m);
            f.say(3, format!("Rustle: grass {:.0} dB, leaves {:.0} dB here", of(fv_core::substance::GRASS), of(fv_core::substance::LEAVES)));
        }
        let px = l.picture(&mut f, [ear[0], ear[1], ear[2] + 14], 2);
        f.tick(&ev, &h, &px);
    }
    f.end(true);
}

fn tree_falls(out: &str) {
    let mut f = Film::new(out, "tree-falls");
    let (mut sim, ear) = scenes::felled();
    let mut ears = Ears::new();
    ears.head = Some(ear);
    Ears::listen(&mut sim);
    ears.sense(&sim);
    let mut viewer = fv_core::view::Viewer::new();
    f.r.set_sky(&sim.sky);
    f.r.exposure.fixed = Some(200.0);
    f.title("A 6 m tree, its foot cut through, comes down on grass");
    f.note("Its foot was cut by hand to film it. What the sound costs is this machine's.");
    let (mut worst, mut landings) = (0.0f64, 0);
    let cam = Camera { centre: [44, 40, 24], scale: 4 };
    for k in 0..200 {
        sim.step();
        let t0 = std::time::Instant::now();
        let ev = ears.sense(&sim);
        let h = hear_all(&sim.world, ear, &ev, 24);
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        if k > 0 { worst = worst.max(ms) }
        for e in &ev { if let Some(s) = e.strike.as_ref().filter(|s| s.speed_mm_s >= 500) {
            landings += 1;
            let top = ev.iter().map(|e| e.strength).max() == Some(e.strength);
            if top { f.say(0, format!("{} kg of tree strikes at {:.1} m/s: {} blow{}, loudest near {} Hz", s.mass_g / 1000, s.speed_mm_s as f64 / 1000.0, 1 + s.later.len(), if s.later.is_empty() { "" } else { "s" }, loudest(s))) }
        } }
        f.say(1, format!("Pieces falling: {}. Blows told of so far: {landings}", sim.bodies.pieces.len()));
        if k % 4 == 0 { f.say(2, format!("Working out this tick's sound: {ms:.2} ms. The dearest tick so far: {worst:.2} ms")) }
        let px = f.r.render(&viewer.view_sim(&sim), &cam);
        f.tick(&ev, &h, &px);
    }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    f.end(false);
}

/// A wet log on a fire of sticks, from half a minute after it was lit.
fn damp_log(out: &str) {
    let mut f = Film::new(out, "damp-log");
    let (mut sim, ear) = scenes::fire("damp");
    let mut ears = Ears::new();
    Ears::listen(&mut sim);
    ears.sense(&sim);
    for _ in 0..800 { sim.step(); ears.sense(&sim); }
    let mut viewer = fv_core::view::Viewer::new();
    f.r.set_sky(&sim.sky);
    f.r.exposure.fixed = Some(200.0);
    f.title("A wet log on burning sticks, 40 s after they were lit");
    f.note("A log 40 cm long, half its dry weight in water, laid there by hand at 99 degrees.");
    let water = |s: &fv_core::sim::Sim| s.world.cells.iter().filter(|c| c.substance == fv_core::substance::WOOD).map(|c| c.water.0).sum::<i64>();
    let (mut pops, mut steam, mut was) = (std::collections::VecDeque::new(), std::collections::VecDeque::new(), water(&sim));
    for k in 0..400 {
        sim.step();
        let ev = ears.sense(&sim);
        let h = hear_all(&sim.world, ear, &ev, 24);
        let now = water(&sim);
        pops.push_back(ev.iter().filter(|e| e.kind == Kind::FireCrackle).count());
        steam.push_back((was - now).max(0));
        was = now;
        if pops.len() > 40 { pops.pop_front(); steam.pop_front(); }
        if k % 10 == 0 {
            let kw = sim.flames.as_ref().map_or(0, |f| f.iter().sum::<i64>()) as f64 * 20.0 / 1e9;
            f.say(0, format!("The flames give {kw:.0} kW; the log loses {:.1} g of water a second", steam.iter().sum::<i64>() as f64 / 1e6 / (steam.len() as f64 / 20.0)));
            f.say(1, format!("Steam bubbling out of its ends: {:.0} dB at the listener, 1.5 m off", db(&h, |h| h.kind == Kind::Sizzle)));
            f.say(2, format!("Pops: {:.0} a second (over the last 2 s). Roar: {:.0} dB", pops.iter().sum::<usize>() as f64 / (pops.len() as f64 / 20.0), db(&h, |h| h.kind == Kind::FireRoar)));
        }
        let px = f.r.render(&viewer.view_sim(&sim), &Camera { centre: [12, 12, 8], scale: 12 });
        f.tick(&ev, &h, &px);
    }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    f.end(true);
}

/// About where the loudest part of a blow lies, Hz.
fn loudest(s: &fv_sound::strike::Strike) -> u32 {
    let mut all: Vec<(i64, u32)> = s.partials.iter().map(|p| (p.pj, p.dhz / 10)).collect();
    all.extend([(s.click.pj, 1_000_000 / s.click.us.max(1)), (s.thump.pj, 500_000 / s.thump.us.max(1)), (s.crunch.pj, s.crunch.hz)]);
    all.into_iter().filter(|a| a.1 >= 5).max().map_or(0, |a| a.1)
}

/// Leaves lying on the ground drawn as litter, not as a crown.
fn litter(sim: &fv_core::sim::Sim) -> fv_draw::Living {
    let w = &sim.world;
    let mut l = fv_draw::Living::default();
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).substance == fv_core::substance::LEAVES { l.foliage.push(fv_draw::Leafy { at: [x as i32, y as i32, z as i32], hue: 210, stress: 200, fill: 255, litter: 0 }) } } } }
    l
}

/// One thing dropped 0.8 m on dry soil, wet soil, dry leaf litter and ash.
fn grounds(out: &str, what: &str) {
    use fv_core::substance::{STONE, WOOD};
    let mut f = Film::new(out, &format!("ground-{what}"));
    let d = Drop { substance: WOOD, size: [1, 1, 1], fill: 150, moisture: 120, height: 8, on_stone: false, on_grass: false };
    let (name, d) = match what {
        "stick" => ("A 10 cm stick, 84 g,", d),
        "log" => ("A 1 m log, 5.6 kg,", Drop { size: [10, 1, 1], fill: 1000, ..d }),
        _ => ("A 21 kg stone", Drop { substance: STONE, size: [2, 2, 2], fill: 1000, moisture: 0, ..d }),
    };
    f.note("The picture shows it land once; its rattle is worked out for the ear only.");
    let all = [(Lie::Soil(60), "dry soil"), (Lie::Soil(300), "wet soil"), (Lie::Litter, "dry leaves"), (Lie::Ash, "ash")];
    for (lie, say, louder) in all.iter().map(|a| (a.0, a.1, false)).chain(all[if what == "stick" { 1 } else { 4 }..].iter().map(|a| (a.0, a.1, true))) {
        f.part(louder);
        let (mut sim, ear) = scenes::drop_on(d, lie);
        // A new world is dark until its light has been worked out: the thing is
        // kept back for two seconds, then hung where it falls from.
        let hung: Vec<_> = (0..sim.world.nz).flat_map(|z| (0..32).flat_map(move |y| (0..32).map(move |x| (x, y, z)))).filter(|&(x, y, z)| z >= 10 && sim.world.get(x, y, z).has_solid()).map(|(x, y, z)| (x, y, z, *sim.world.get(x, y, z))).collect();
        assert_eq!(hung.len(), d.size.iter().product::<usize>(), "only the thing hangs there");
        let air = fv_core::cell::Cell::air(fv_core::units::celsius(15), &sim.world.subs);
        let book = |sim: &mut fv_core::sim::Sim| { let (e, m) = (sim.energy_gap(), sim.mass_gap()); sim.books.commands += e; sim.books.commands_mass += m };
        for &(x, y, z, _) in &hung { assert!(sim.place(x, y, z, air).is_ok()) }
        book(&mut sim);
        for _ in 0..40 { sim.step() }
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
        for &(x, y, z, c) in &hung { assert!(sim.place(x, y, z, c).is_ok()) }
        book(&mut sim);
        let mut ears = Ears::new();
        ears.head = Some(ear);
        Ears::listen(&mut sim);
        ears.sense(&sim);
        f.synth = fv_sound::synth::Synth::new(film::SR);
        f.synth.volume = 0.01;
        let mut viewer = fv_core::view::Viewer::new();
        f.r.set_sky(&sim.sky);
        f.r.exposure.fixed = Some(200.0);
        let cam = Camera { centre: [16, 16, 9], scale: if what == "stick" { 18 } else { 8 } };
        f.r.set_living(litter(&sim));
        f.title(&format!("{name} falls 0.8 m on {say}"));
        let g = Ground::at(&sim, [16, 16, 4]);
        let kpa = |p: Option<fv_sound::ground::Pack>| p.map_or(0.0, |p| p.give / 1e3);
        f.say(0, match (lie, g.top) {
            (Lie::Soil(w), _) => format!("Soil with {} % water by weight gives at {:.0} kPa", w / 10, kpa(g.pack)),
            (Lie::Ash, Some(t)) => format!("{:.0} cm of ash gives at {:.0} kPa; soil at {:.0} kPa under it", t.deep * 100.0, t.give / 1e3, kpa(g.pack)),
            (_, Some(t)) => format!("{:.0} cm of leaves, {:.1} % of it solid, over soil that gives at {:.0} kPa", t.deep * 100.0, t.solid * 100.0, kpa(g.pack)),
            _ => String::new(),
        });
        for r in 1..4 { f.say(r, "") }
        let px = f.r.render(&viewer.view_sim(&sim), &cam);
        f.hold(&px, 12);
        let mut told = false;
        for _ in 0..52 {
            sim.step();
            let ev = ears.sense(&sim);
            let h = hear_all(&sim.world, ear, &ev, 24);
            if let Some(s) = ev.iter().find_map(|e| e.strike.as_ref()).filter(|_| !told) {
                told = true;
                let ring: i64 = s.partials.iter().map(|p| p.pj).sum();
                let part = |v: i64| 100.0 * v as f64 / s.first().max(1) as f64;
                f.say(1, format!("It hits at {:.1} m/s and is stopped in {:.1} ms. {} more blows follow", s.speed_mm_s as f64 / 1000.0, s.thump.us.max(s.click.us) as f64 / 1000.0, s.later.len()));
                f.say(2, format!("Its first blow: {:.0} % ground's thud ({} Hz), {:.0} % its own stop, {:.0} % ringing, {:.0} % cracking", part(s.thump.pj), 500_000 / s.thump.us.max(1), part(s.click.pj), part(ring), part(s.crunch.pj)));
                let i: i64 = h.iter().map(|h| h.total()).sum();
                f.say(3, format!("Heard from 2.5 m: {:.0} dB as an even tenth of a second", 10.0 * (i.max(1) as f64 / 0.1).log10()));
            }
            let px = f.r.render(&viewer.view_sim(&sim), &cam);
            f.tick(&ev, &h, &px);
        }
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    }
    f.end(false);
}
