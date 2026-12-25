//! An animal is drawn as long as it is whatever a cell is. Run at both sizes:
//! `cargo test -p fv-render --test cell_size`, and with `--features cell-5cm`.

use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::{CELL_MM, SOIL}, units::celsius, view::{View, Viewer}, world::World};
use fv_draw::{standin, Figure, Hint, Living, Mark, Plan, Shape};
use fv_render::{Camera, FigureLook, Renderer};

/// Cells to 10 cm.
const K: f32 = 100.0 / CELL_MM as f32;
const N: u32 = 200 * K as u32;

fn scene() -> (Renderer, View) {
    let (n, t) = (40 * K as usize, celsius(15));
    let mut w = World::new(n, n, 16 * K as usize, 7, t);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
    for y in 0..n { for x in 0..n { for z in 0..4 * K as usize { w.set(x, y, z, soil) } } }
    let mut sim = Sim::new(w, Sky::afternoon());
    for _ in 0..3 { sim.step() }
    let mut r = Renderer::new_headless(N, N).expect("a GPU or software Vulkan");
    r.set_sky(&sim.sky);
    (r, Viewer::new().view_sim(&sim))
}

/// How long and how high a figure is drawn, cm: where the view is redder
/// for it (its shadow only darkens).
fn drawn(r: &mut Renderer, v: &View, f: Figure) -> [f32; 2] {
    let c = (20.0 * K) as i32;
    let mut look = |figures| { r.set_living(Living { figures, ..Living::default() }); r.render(v, &Camera { centre: [c, c, 4 * K as i32], scale: 1 }) };
    // (The first frame settles.)
    look(vec![]);
    let (bare, px) = (look(vec![]), look(vec![f]));
    let red = |p: &[u8]| p[0] as i32 - p[1] as i32;
    let on: Vec<(u32, u32)> = px.chunks(4).zip(bare.chunks(4)).enumerate().filter(|(_, (p, b))| red(p) > red(b) + 25).map(|(i, _)| (i as u32 % N, i as u32 / N)).collect();
    assert!(!on.is_empty(), "nothing drawn");
    let span = |k: fn(&(u32, u32)) -> u32| (on.iter().map(k).max().unwrap() - on.iter().map(k).min().unwrap() + 1) as f32;
    // Side-on, 2.83 pixels a cell along it and 2 up.
    [span(|p| p.0) / 2.83 * 10.0 / K, span(|p| p.1) / 2.0 * 10.0 / K]
}

#[test]
fn an_animal_is_drawn_as_long_as_it_is_at_any_cell_size() {
    let (mut r, v) = scene();
    let red = [230, 30, 20];
    let hare = Shape { ears: 250, tail: 30, legs: 140, ..Shape::default() };
    let fox = Shape { bushy_tail: true, ..Shape::default() };
    // (What, how long in life in cm, its shape, and what it is told from others by.)
    let animals: [(&str, Plan, f32, Shape, Vec<Mark>); 5] = [
        ("hare", Plan::Quadruped, 58.0, hare, vec![]), ("fox", Plan::Quadruped, 68.0, fox, vec![Mark::Legs]), ("fawn", Plan::Quadruped, 60.0, Shape::default(), vec![Mark::Rump]),
        ("roe", Plan::Quadruped, 115.0, Shape::default(), vec![Mark::Rump]), ("tit", Plan::Bird, 14.0, Shape::default(), vec![])];
    // As drawn at 10 cm cells: long, high (cm). A picture's length is by eye,
    // and the moving are fv-draw's stand-ins: what matters is that a cell's
    // size doesn't change them.
    let want = |who: &str, what: &str| -> [f32; 2] { match (who, what) {
        ("hare", "resting") => [49.0, 40.0],
        ("hare", "asleep") => [49.0, 30.0],
        ("hare", "dead") => [85.0, 50.0],
        ("hare", "walking") => [71.0, 83.0],
        ("hare", "running") => [64.0, 80.0],
        ("fox", "resting") => [64.0, 60.0],
        ("fox", "asleep") => [49.0, 50.0],
        ("fox", "dead") => [85.0, 40.0],
        ("fox", "walking") => [78.0, 80.0],
        ("fox", "running") => [78.0, 85.0],
        ("fawn", "resting") => [49.0, 50.0],
        ("fawn", "asleep") => [49.0, 40.0],
        ("fawn", "dead") => [64.0, 40.0],
        ("fawn", "walking") => [67.0, 72.0],
        ("fawn", "running") => [67.0, 72.0],
        ("roe", "resting") => [85.0, 90.0],
        ("roe", "asleep") => [85.0, 60.0],
        ("roe", "dead") => [113.0, 70.0],
        ("roe", "walking") => [124.0, 135.0],
        ("roe", "running") => [117.0, 135.0],
        ("tit", "resting") => [21.0, 30.0],
        ("tit", "asleep") => [35.0, 30.0],
        ("tit", "dead") => [42.0, 20.0],
        ("tit", "walking") => [21.0, 30.0],
        ("tit", "running") => [28.0, 40.0],
        _ => unreachable!(),
    } };
    let mut wrong = Vec::new();
    for (who, plan, cm, shape, marks) in &animals {
        for (what, hint, dead, up) in [("resting", Hint::Rest, 0, 0.0), ("asleep", Hint::Sleep, 0, 0.0), ("dead", Hint::Rest, 1, 0.0), ("walking", if *plan == Plan::Bird { Hint::Hop } else { Hint::Walk }, 0, 0.0), ("running", if *plan == Plan::Bird { Hint::Fly } else { Hint::Run }, 0, if *plan == Plan::Bird { 4.0 } else { 0.0 })] {
            let mut f = Figure { id: 1, plan: *plan, at: [20.0 * K, 20.0 * K, (4.0 + up) * K], hint, phase: 40, size: cm / 10.0 * K, colours: [red; 7], facing: [0.7071, -0.7071], dead, shape: *shape, marks: marks.iter().map(|&m| (m, if m == Mark::Legs { [60, 0, 0] } else { red })).collect(), ..Figure::default() };
            // (Still, its picture; on the move, the body it is given: a held pose has its own length.)
            let moves = matches!(what, "walking" | "running");
            if moves { f.joints = standin::pose(&f) }
            r.hold_poses = !moves;
            let got = drawn(&mut r, &v, f);
            let want = want(who, what);
            // Within an art pixel (7 cm along, 10 up) and the rounding above.
            if (got[0] - want[0]).abs() > 7.6 || (got[1] - want[1]).abs() > 10.6 { wrong.push(format!("{who} {what}: {got:?} cm, not {want:?}")) }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// So is a head coming toward us, that stands out to the sides of its body.
#[test]
fn a_head_coming_toward_us_is_as_large_at_any_cell_size() {
    let (mut r, v) = scene();
    let red = [230, 30, 20];
    let mut got = Vec::new();
    for (who, plan, cm, shape, want) in [("hare", Plan::Quadruped, 58.0, Shape { ears: 250, tail: 30, legs: 140, ..Shape::default() }, [21.2, 72.0]), ("fox", Plan::Quadruped, 68.0, Shape { bushy_tail: true, ..Shape::default() }, [21.2, 85.0]),
        ("roe", Plan::Quadruped, 115.0, Shape::default(), [42.4, 125.0]), ("person", Plan::Biped, 170.0, Shape::default(), [56.5, 180.0])] {
        let mut f = Figure { id: 1, plan, at: [20.0 * K, 20.0 * K, 4.0 * K], hint: Hint::Walk, phase: 40, size: cm / 10.0 * K, colours: [red; 7], facing: [0.7071, 0.7071], shape, marks: vec![(Mark::Legs, red), (Mark::Throat, red), (Mark::EarTips, red)], ..Figure::default() };
        f.joints = standin::pose(&f);
        let size = drawn(&mut r, &v, f);
        if (size[0] - want[0]).abs() > 7.6 || (size[1] - want[1]).abs() > 10.6 { got.push(format!("{who}: {size:?} cm, not {want:?}")) }
    }
    assert!(got.is_empty(), "{got:#?}");
}

/// The line round one in an outlined look is as wide, and its shadow as
/// long, whatever a cell is.
#[test]
fn an_outline_and_a_shadow_are_as_wide_at_any_cell_size() {
    let (mut r, v) = scene();
    let c = (20.0 * K) as i32;
    let mut look = |l, figures| { r.set_figure_look(l); r.set_living(Living { figures, ..Living::default() }); r.render(&v, &Camera { centre: [c, c, 4 * K as i32], scale: 1 }) };
    let mut fox = Figure { id: 1, plan: Plan::Quadruped, at: [20.0 * K, 20.0 * K, 4.0 * K], hint: Hint::Stand, size: 11.5 * K, colours: [[230, 30, 20]; 7], facing: [0.7071, -0.7071], ..Figure::default() };
    fox.joints = standin::pose(&fox);
    look(FigureLook::default(), vec![]);
    let bare = look(FigureLook::default(), vec![]);
    let (plain, lined) = (look(FigureLook::PixelBare, vec![fox.clone()]), look(FigureLook::Pixel, vec![fox]));
    // How far a row of pixels differs, cm, over the rows where the test says so.
    let widest = |px: &[u8], on: &dyn Fn(&[u8], &[u8]) -> bool| (0..N as usize).map(|y| {
        let row: Vec<usize> = (0..N as usize).filter(|x| { let i = 4 * (y * N as usize + x); on(&px[i..i + 4], &bare[i..i + 4]) }).collect();
        row.last().map_or(0, |l| l - row[0] + 1)
    }).collect::<Vec<_>>();
    // By its body, above its shadow: where it is red.
    let red = |a: &[u8], b: &[u8]| a[0] as i32 - a[1] as i32 > b[0] as i32 - b[1] as i32 + 25;
    let any = |a: &[u8], b: &[u8]| a != b;
    let body = widest(&plain, &red);
    let at = (0..body.len()).max_by_key(|&y| body[y]).unwrap();
    let cm = |px: usize| px as f32 / 2.83 * 10.0 / K;
    let line = cm(widest(&lined, &any)[at]) - cm(widest(&plain, &any)[at]);
    // An art pixel, 7 cm, at each end.
    assert!((line - 14.1).abs() < 3.6, "{line} cm of line");
    let dark = |a: &[u8], b: &[u8]| (0..3).all(|k| a[k] < b[k]) && !red(a, b);
    let shadow = cm(*widest(&plain, &dark)[at..].iter().max().unwrap());
    assert!((shadow - 102.0).abs() < 7.6, "{shadow} cm of shadow");
}
