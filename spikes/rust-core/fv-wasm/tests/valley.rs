//! The generated valley in the sandbox: books exact through tools, an
//! edit on a coarse brick lands once the brick is refined, and the view
//! carries both the 10 cm cells and the 40 cm blocks.

use fv_core::substance::*;
use fv_wasm::sandbox::Sandbox;

fn stats(s: &Sandbox) -> serde_like::Stats { serde_like::parse(&s.stats()) }

mod serde_like {
    pub struct Stats { pub fine: usize, pub coarse: usize, pub absent: usize, pub pending: usize }
    fn num(s: &str, key: &str) -> usize { let i = s.find(&format!("\"{key}\":")).unwrap() + key.len() + 3; s[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap() }
    pub fn parse(s: &str) -> Stats { Stats { fine: num(s, "fine"), coarse: num(s, "coarse"), absent: num(s, "absent"), pending: num(s, "pending") } }
}

/// The ground's top cell in the middle of the box (a column of the box).
fn ground(s: &Sandbox, x: usize, y: usize) -> usize {
    let w = &s.sim().world;
    let g = w.gen.as_ref().unwrap();
    // Not resident yet: read the generator through the box's own lookup.
    (0..w.nz).rev().find(|&z| {
        let k = [(x / 8) as i32, (y / 8) as i32, (z / 8) as i32];
        let l = ((z % 8) * 8 + y % 8) * 8 + x % 8;
        let c = match w.try_idx(x, y, z) { Some(i) => w.cells[i], None => *g.cells(k).cell(l) };
        c.substance != NONE && c.solid_mass().0 > 0
    }).unwrap()
}

#[test]
fn valley_tools_book_and_refine() {
    let mut s = Sandbox::generated(24, 7).unwrap();
    let size = s.size();
    let st = stats(&s);
    eprintln!("box {size:?}, levels fine {} coarse {} absent {}", st.fine, st.coarse, st.absent);
    let (x, y) = (size[0] as usize / 2 + 20, size[1] as usize / 2);
    let z = ground(&s, x, y);
    // Place wood on the ground there: its brick is coarse or absent, so the
    // edit waits for the refinement it asks for.
    s.put_box(x as i32, y as i32, z as i32 + 1, x as i32, y as i32, z as i32 + 1, "solid", WOOD, false, 0, 15.0).unwrap();
    assert!(stats(&s).pending >= 1, "held");
    let first = s.view();
    assert_eq!(&first[..4], b"FVV8");
    let mut landed = None;
    for t in 0..120 {
        if t < 60 { s.heat(x as i32, y as i32, z as i32, 400); }
        s.step(1);
        assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "books at tick {t}");
        assert!(s.sim().first_impossible().is_none(), "impossible at tick {t}");
        if landed.is_none() && s.sim().world.try_idx(x, y, z + 1).is_some_and(|i| s.sim().world.cells[i].substance == WOOD) { landed = Some(t) }
    }
    let st = stats(&s);
    eprintln!("after 120 ticks: fine {} coarse {} absent {} pending {}, wood landed at tick {landed:?}", st.fine, st.coarse, st.absent, st.pending);
    assert!(landed.is_some(), "the held edit never landed");
    assert_eq!(st.pending, 0);
    assert!(st.fine > 0);
    let v = s.view();
    eprintln!("view bytes: first {} (with blocks), now {}", first.len(), v.len());
}


/// The view kept up to date change by change draws exactly what working
/// everything out from scratch draws: after the first frames, and through
/// a fire that refines bricks and lets them go coarse again.
#[test]
fn incremental_drawing_equals_a_full_redraw() {
    for detail in [fv_wasm::valley::DETAIL_10CM, fv_wasm::valley::DETAIL_40CM] { incremental_at(detail) }
}

fn incremental_at(detail: u8) {
    use fv_core::sim::{Command, Scheduled};
    let (mut sim, mut v) = fv_wasm::valley::build(16, 7);
    v.set_detail(detail);
    // A small budget: the first frames fill in bit by bit.
    v.budget_ms = 0.0;
    let mut frames = 0;
    while v.unsummarised() > 0 { v.view(&sim); frames += 1; assert!(frames < 5_000_000) }
    eprintln!("detail {detail}: filled in over {frames} frames, {} drawn", v.current().len());
    v.view(&sim);
    while v.unsummarised() > 0 { v.fill(&sim, 1e9) }
    assert!(v.current() == v.reference(&sim), "detail {detail}: after filling in");
    // A fire in the middle.
    let n = v.nb;
    let (x, y) = (n[0] * 4, n[1] * 4);
    let w = &sim.world;
    let g = w.gen.as_ref().unwrap();
    let z = (0..w.nz).rev().find(|&z| { let c = *g.cells([(x / 8) as i32, (y / 8) as i32, (z / 8) as i32]).cell(((z % 8) * 8 + y % 8) * 8 + x % 8); c.substance != NONE && c.solid_mass().0 > 0 }).unwrap();
    for t in 0..160u64 {
        if t < 60 { for d in 0..16u32 { sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: d, command: Command::Heat { x: (x + d as usize % 4) as u16, y: (y + d as usize / 4) as u16, z: z as u16, energy: fv_core::units::joules(400) } }) } }
        sim.step();
        v.view(&sim);
        if t % 40 == 39 {
            while v.unsummarised() > 0 { v.fill(&sim, 1e9) }
            assert!(v.current() == v.reference(&sim), "detail {detail}: at tick {t}")
        }
    }
}

/// Zoomed in, only what's on screen is drawn at 10 cm, the rest at 40 cm;
/// panning, turning and zooming out and in keep the drawing exactly what
/// working it out from scratch gives, and zooming in redraws only what's
/// on screen.
#[test]
fn only_the_screen_is_drawn_at_10cm() {
    use fv_wasm::valley::{Screen, DETAIL_10CM, DETAIL_40CM};
    let (sim, mut v) = fv_wasm::valley::build(16, 7);
    // (Drawn again at another detail, a brick keeps its sun's fade from
    // where it was: compared as drawn, the fade's history aside.)
    let latest = |c: Vec<(u32, u8, fv_wasm::valley::Drawn)>| c.into_iter().map(|(b, a, d)| (b, a, fv_wasm::valley::Drawn { was: d.sun, older: d.sun, ..d })).collect::<Vec<_>>();
    let fill = |v: &mut fv_wasm::valley::Valley| { v.view(&sim); while v.unsummarised() > 0 { v.fill(&sim, 1e9) } v.view(&sim); };
    let mix = |v: &fv_wasm::valley::Valley| { let c = v.current(); (c.iter().filter(|d| d.1 == DETAIL_10CM).count(), c.iter().filter(|d| d.1 == DETAIL_40CM).count()) };
    let n = [v.nb[0] as i32 * 8, v.nb[1] as i32 * 8];
    // Zoomed out first, all at 40 cm.
    v.set_detail(DETAIL_40CM);
    v.set_screen(Screen { centre: [n[0] / 4, n[1] / 4, 80], turns: 0, half: [30, 20] });
    fill(&mut v);
    assert_eq!(mix(&v).0, 0);
    assert!(latest(v.current()) == latest(v.reference(&sim)), "zoomed out");
    // Zoom in: only the screen's bricks are drawn again.
    let before = v.fill_counts().1;
    v.set_detail(DETAIL_10CM);
    fill(&mut v);
    let redrawn = v.fill_counts().1 - before;
    let (fine, coarse) = mix(&v);
    eprintln!("zoomed in: {redrawn} bricks drawn again of {}; drawn 10 cm {fine}, 40 cm {coarse}", v.fill_counts().0);
    assert!(fine > 0 && coarse > 0, "both details show: {fine} {coarse}");
    assert!(redrawn * 4 < v.fill_counts().0 as u64, "zooming in redrew {redrawn} bricks");
    assert!(latest(v.current()) == latest(v.reference(&sim)), "zoomed in");
    // Pan to the other corner, turn, zoom out and in again.
    for (centre, turns) in [([n[0] * 3 / 4, n[1] * 3 / 4, 80], 0), ([n[0] * 3 / 4, n[1] / 4, 80], 1), ([n[0] / 2, n[1] / 2, 80], 3)] {
        v.set_screen(Screen { centre, turns, half: [30, 20] });
        fill(&mut v);
        assert!(latest(v.current()) == latest(v.reference(&sim)), "at {centre:?}, {turns} turns");
    }
    v.set_detail(DETAIL_40CM);
    fill(&mut v);
    assert_eq!(mix(&v).0, 0);
    assert!(latest(v.current()) == latest(v.reference(&sim)), "zoomed out again");
    v.set_detail(DETAIL_10CM);
    fill(&mut v);
    assert!(latest(v.current()) == latest(v.reference(&sim)), "zoomed in again");
}

/// The view's light for quiet land matches what the simulation gives the
/// same cells at 10 cm (a box round a tree, all refined, under the
/// afternoon sun): each well-lit kind of surface cell within a quarter,
/// all of them together within a tenth.
#[test]
fn quiet_light_matches_the_simulation() {
    let (_, rows) = fv_wasm::valley::light_check(10.0, 40);
    let (mut sim, mut view) = (0.0, 0.0);
    for r in &rows {
        eprintln!("{r}");
        let (s, v) = (r.sim.iter().sum::<f64>(), r.view.iter().sum::<f64>());
        sim += s * r.n as f64;
        view += v * r.n as f64;
        if r.n >= 300 && s >= 20.0 { assert!((0.75..=1.33).contains(&(v / s)), "{r}") }
    }
    eprintln!("all: view / simulation {:.3}", view / sim);
    assert!((0.9..=1.1).contains(&(view / sim)));
    // The rows too small or too dim for the limit above: not matched, but no
    // worse than they are (31 December 2026: 1.99 times at worst; 2.50 before
    // the sky's light came in at the box's sides).
    let off = |r: &fv_wasm::valley::LightRow| { let k = r.view.iter().sum::<f64>() / r.sim.iter().sum::<f64>(); k.max(1.0 / k) };
    let rest: Vec<_> = rows.iter().filter(|r| r.n >= 100 && (r.n < 300 || r.sim.iter().sum::<f64>() < 20.0)).collect();
    let worst = rest.iter().max_by(|a, b| off(a).total_cmp(&off(b))).expect("some rows aren't counted");
    eprintln!("not counted: {} rows, at worst {:.2} times out: {worst}", rest.len(), off(worst));
    assert!(off(worst) <= 2.1, "a row the limit doesn't count is {:.2} times out: {worst}", off(worst));
}

/// No seam: the refined ground away from a fire is drawn with about the
/// light the quiet land round it gets (the simulation's light, read from
/// its light windows, against the view's quiet light for the same cells),
/// kind by kind: grass tufts and the soil between them.
#[test]
fn refined_ground_is_lit_like_the_quiet_land() {
    let rows = fv_wasm::valley::seam_check(24, 60);
    let mut checked = 0;
    for (what, n, sim, quiet) in &rows {
        eprintln!("refined {what} tops: {n}, the simulation's light {sim:.1} W/m², the quiet light {quiet:.1} W/m²");
        if *n >= 300 {
            assert!((0.8..=1.25).contains(&(quiet / sim)), "{what}: ×{:.2}", quiet / sim);
            checked += 1;
        }
    }
    assert!(checked >= 2, "too few refined tops to check");
}

/// A never-edited brick draws its sparse tufts as thin as the generator
/// made them, as a refined brick draws them: each drawn porous cell's
/// `sparse` is 255 less its solid against a full cell's, read from the
/// cell, not one value for every sparse code. (The generator's only
/// sparse tuft now is cured grass at half a cell, which the old fixed
/// value, 128, happened to match; a bare crown's twigs at a twentieth
/// would have drawn as a full tuft.)
#[test]
fn untouched_bricks_draw_sparse_tufts_as_thin_as_they_are() {
    use fv_wasm::valley::{DETAIL_10CM, IS_POROUS};
    let (sim, mut v) = fv_wasm::valley::build(16, 7);
    v.set_detail(DETAIL_10CM);
    v.view(&sim);
    while v.unsummarised() > 0 { v.fill(&sim, 1e9) }
    let w = &sim.world;
    let g = w.gen.as_ref().unwrap();
    let nb = v.nb;
    let (mut checked, mut thin) = (0, std::collections::BTreeSet::new());
    for (b, at, d) in v.current() {
        let b = b as usize;
        let k = [(b % nb[0]) as i32, (b / nb[0] % nb[1]) as i32, (b / (nb[0] * nb[1])) as i32];
        if at != DETAIL_10CM || d.faces & IS_POROUS == 0 || w.index.slot(k).is_some() { continue }
        let c = *g.cells(k).cell(d.l as usize);
        let s = &w.subs[c.substance as usize];
        if c.solid_mass().0 * 4 >= s.full_mass.0 * 3 { continue }
        let want = 255 - (c.solid_mass().0 * 255 / s.full_mass.0).clamp(0, 255) as u8;
        assert!((d.sparse as i32 - want as i32).abs() <= 1, "brick {k:?} cell {}: substance {} sparse {} (its cell says {want})", d.l, c.substance, d.sparse);
        checked += 1;
        thin.insert(d.sparse);
    }
    eprintln!("{checked} sparse tufts of untouched bricks checked, sparse values {thin:?}");
    assert!(checked > 0, "no sparse tufts drawn");
}

/// Far cliff faces (a solid's open side, top shut) take half the sky, a
/// stand-in for the sky the simulation doesn't yet send in through cells'
/// sides. When the engine's sky enters through the sides (the "sky light"
/// job, engine, 2026-12-25), this test fails on purpose once `SIDE_SKY` is
/// changed: drop the stand-in or fit it against refined walls then, so the
/// sky isn't counted twice.
#[test]
fn side_faces_take_half_the_sky_until_the_engine_sends_it() {
    assert_eq!(fv_wasm::valley::SIDE_SKY, 0.5);
}

/// Under the sky's light alone (an overcast noon, and twilight at 2 W/m²)
/// the quiet light on bare soil tops matches the simulation's on the
/// mean, within 2%: the sky's term fitted apart from the sun's, with the
/// sky share traced from five rays (a top under leaves or a cliff's lip
/// still sees the sky round it, as stone under a tree's crown at dusk).
#[test]
fn bare_tops_take_the_skys_light_alone_as_the_simulation_does() {
    use fv_core::rad::Sky;
    for (name, sky) in [("overcast", Sky { sky_w_m2: 150, clear: false, ..Sky::NIGHT }), ("twilight", Sky { sky_w_m2: 2, ..Sky::NIGHT })] {
        let (_, rows) = fv_wasm::valley::light_check_under(10.0, 40, sky);
        let (mut sim, mut view) = (0.0, 0.0);
        for r in rows.iter().filter(|r| r.what.starts_with("soil") && r.what.contains("top open")) {
            eprintln!("{name}: {r}");
            sim += r.sim.iter().sum::<f64>() * r.n as f64;
            view += r.view.iter().sum::<f64>() * r.n as f64;
        }
        eprintln!("{name}: soil tops, view / simulation {:.3}", view / sim);
        assert!(sim > 0.0 && (0.98..=1.02).contains(&(view / sim)), "{name}: ×{:.3}", view / sim);
    }
}

/// A fill straight after a step, before the next view, draws with the
/// bricks as they are now: as edits and fires refine bricks and let them
/// go, the pool's slots move under the drawing's last look at them, and
/// reading those old slots ran off the pool's end (the WO28 dusk clip,
/// which went step, fill, view, with a campfire burning).
#[test]
fn a_fill_after_a_step_reads_the_bricks_as_they_are() {
    let mut s = Sandbox::generated(24, 7).unwrap();
    let size = s.size();
    let (x, y) = (size[0] as usize / 2 + 20, size[1] as usize / 2);
    let z = ground(&s, x, y) as i32;
    let (x, y) = (x as i32, y as i32);
    s.put_box(x - 1, y - 1, z + 1, x + 1, y + 1, z + 2, "solid", KINDLING, false, 0, 15.0).unwrap();
    s.view();
    let mut checked = 0;
    for t in 0..120 {
        if t < 60 { s.heat(x, y, z + 1, 400); }
        s.step(1);
        // Every few ticks a view; between them, fills.
        if t % 7 == 0 { s.view(); continue }
        s.fill(0.5);
        let v = s.valley_state().unwrap();
        assert_eq!(v.stale_slots(s.sim()), 0, "tick {t}: bricks drawn from old slots");
        checked += 1;
    }
    assert!(checked > 90);
}

/// A valley asked for in metres is that many metres across, whatever the
/// cell's size: whole bricks, so at most one brick more (the 5 cm sweep,
/// 28 Dec 2026; before, ten cells to the metre made it half as wide at 5 cm).
#[test]
fn a_valley_is_as_many_metres_across_as_asked() {
    let brick_mm = CELL_MM * fv_core::world::B as i64;
    for metres in [8u32, 16, 24] {
        let (sim, v) = fv_wasm::valley::build(metres, 7);
        let w = &sim.world;
        let (x_mm, y_mm) = (w.nx as i64 * CELL_MM, w.ny as i64 * CELL_MM);
        let asked = metres as i64 * 1_000;
        assert_eq!(x_mm, y_mm, "{metres} m: square");
        assert!(x_mm >= asked && x_mm < asked + brick_mm, "{metres} m asked: {x_mm} mm across");
        assert_eq!(v.nb[0] * fv_core::world::B, w.nx, "{metres} m: the view's box is the world's");
        let s = Sandbox::generated(metres, 7).unwrap();
        assert_eq!(s.size()[0] as i64 * CELL_MM, x_mm, "{metres} m: the sandbox's valley is the same");
    }
    // The light check's box round its tree too.
    let (sim, _) = fv_wasm::valley::light_check(8.0, 0);
    let x_mm = sim.world.nx as i64 * CELL_MM;
    assert!((8_000..8_000 + brick_mm).contains(&x_mm), "light check, 8 m asked: {x_mm} mm across");
}

/// The river is drawn as deep as it stands: the drawn depth on each wet
/// top against the water over it in the world, in mm by its mass (1 mg a
/// mm³ over a cell's face), within the one cell the drawing rounds its top
/// cell up to (the 5 cm sweep, 28 Dec 2026: before, 100 mm a cell drew it
/// twice as deep at 5 cm).
#[test]
fn the_river_is_drawn_as_deep_as_it_stands() {
    use fv_wasm::valley::{Screen, DETAIL_10CM, IS_WET};
    let (sim, mut v) = fv_wasm::valley::build(16, 7);
    let n = [v.nb[0] as i32 * 8, v.nb[1] as i32 * 8];
    v.set_detail(DETAIL_10CM);
    v.set_screen(Screen { centre: [n[0] / 2, n[1] / 2, 80], turns: 0, half: [4 * n[0], 4 * n[1]] });
    v.view(&sim); while v.unsummarised() > 0 { v.fill(&sim, 1e9) } v.view(&sim);
    let w = &sim.world;
    let g = w.gen.as_ref().unwrap();
    let cell = |x: usize, y: usize, z: usize| {
        let k = [(x / 8) as i32, (y / 8) as i32, (z / 8) as i32];
        match w.try_idx(x, y, z) { Some(i) => w.cells[i], None => *g.cells(k).cell(((z % 8) * 8 + y % 8) * 8 + x % 8) }
    };
    let mut wet = 0;
    for (b, at, d) in v.current() {
        if at != DETAIL_10CM || d.faces & IS_WET == 0 { continue }
        let (b, nb) = (b as usize, v.nb);
        let k = [b % nb[0], b / nb[0] % nb[1], b / (nb[0] * nb[1])];
        let l = d.l as usize;
        let (x, y, z) = (k[0] * 8 + l % 8, k[1] * 8 + l / 8 % 8, k[2] * 8 + l / 64);
        let water_ug: i64 = (z + 1..w.nz).map(|zz| cell(x, y, zz)).take_while(|c| c.open_water()).map(|c| c.water.0).sum();
        let real_mm = water_ug as f64 / 1_000.0 / FACE_MM2 as f64;
        let drawn_mm = d.water as f64 / 10.0;
        assert!(drawn_mm >= real_mm && drawn_mm < real_mm + CELL_MM as f64, "at ({x}, {y}, {z}): {real_mm:.0} mm of water drawn {drawn_mm:.0} mm deep");
        wet += 1;
    }
    assert!(wet > 10, "the river is drawn: {wet} wet tops");
}
