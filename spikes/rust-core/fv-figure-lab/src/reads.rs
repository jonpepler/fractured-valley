//! `reads`: whether an animal's head can be made out, as the game draws it:
//! the test of the store's R20 report (section Q9). At every heading it
//! counts the art pixels the head adds beyond the outline of the same body
//! without one, and how far the head stands out in brightness (the web's
//! contrast ratio; 3 is the report's borrowed pass mark, a first guess) and
//! in colour (CIE76, 5) from the art pixels round it.

use crate::sky_of;
use fv_core::cell::Cell;
use fv_core::sim::Sim;
use fv_core::substance::SOIL;
use fv_core::view::Viewer;
use fv_draw::{quadruped as Q, Figure, Hint, Living, Mark, Shape};
use fv_render::{Camera, Renderer};
use fv_wildlife::draw;
use fv_wildlife::{sim::{Sim as Wild, EPOCH}, units::DAY};
use fv_wildlife::species::{FOX_I, HARE_I, ROE_I};

/// Art pixels each way, and picture pixels to each.
const N: usize = 48;
const P: usize = 2;
const GROUND: f32 = 4.0;

fn linear(c: [u8; 3]) -> [f32; 3] { c.map(|v| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }) }
fn light(c: [f32; 3]) -> f32 { 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] }
fn lab(c: [f32; 3]) -> [f32; 3] {
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (x, y, z) = (f((0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2]) / 0.9505), f(light(c)), f((0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2]) / 1.089));
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

pub fn run() {
    let mut w = fv_core::world::World::new(64, 64, 24, 7, fv_core::units::celsius(15));
    let soil = Cell::solid_of(SOIL, 1000, 150, fv_core::units::celsius(15), &w.subs.clone());
    for y in 0..64 { for x in 0..64 { for z in 0..4 { w.set(x, y, z, soil) } } }
    let cam = Camera { centre: [32, 32, GROUND as i32 + 3], scale: 1 };
    let lit = |sky: &str| {
        let mut sim = Sim::new(w.clone(), sky_of(sky));
        for _ in 0..10 { sim.step() }
        let mut r = Renderer::new_headless((N * P) as u32, (N * P) as u32).expect("GPU");
        r.set_sky(&sim.sky);
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
        (Viewer::new().view_sim(&sim), r)
    };
    let (day_view, mut day) = lit("clear");
    day.render(&day_view, &cam);
    let exposure = day.stats.exposure;
    let (dusk_view, mut dusk) = lit("dusk");
    // (A third of the day's, as the lab's other dusks.)
    dusk.exposure.fixed = Some(exposure * 0.33);
    let art = |px: &[u8]| -> Vec<[u8; 3]> { (0..N * N).map(|i| { let k = ((i / N * P + 1) * N * P + i % N * P + 1) * 4; [px[k], px[k + 1], px[k + 2]] }).collect() };
    println!("{:<16} {:<5} {:>7} {:>8} {:>8} {:>7} {:>6} {:>6}  {:>6} {:>5}  headings that fail all three", "", "", "outside", "none out", "contrast", ">= 3:1", "colour", ">= 5", "facing", "least");
    for (name, sp, doy, age_d) in [("Roe, July", ROE_I, 195, 1_500), ("Roe, January", ROE_I, 14, 1_500), ("Kid, 1 day", ROE_I, 151, 1), ("Kid, 6 weeks", ROE_I, 192, 42), ("Kid, 5 months", ROE_I, 300, 150),
        ("Fox, July", FOX_I, 195, 1_500), ("Cub, 5 weeks", FOX_I, 108, 35), ("Cub, 3 months", FOX_I, 163, 90), ("Hare", HARE_I, 180, 1_500), ("Leveret, 5 weeks", HARE_I, 135, 35)] {
        let mut wild = Wild::new(3, 10, 8);
        wild.tick = EPOCH + (3 * 365 + doy) * DAY;
        let id = wild.place(sp, true, age_d, 4_000, 3_000);
        let base = draw::animal_figure(&wild, &wild.animals[wild.index_of(id).unwrap()]);
        for (when, view, r) in [("day", &day_view, &mut day), ("dusk", &dusk_view, &mut dusk)] {
            let mut look = |figures: Vec<Figure>| { r.set_living(Living { figures, ..Living::default() }); art(&r.render(view, &cam)) };
            let (mut out, mut none, mut ratio, mut clear, mut colour, mut apart, mut n) = (0, 0, 0.0, 0, 0.0, 0, 0);
            let mut fails: Vec<i32> = Vec::new();
            // The same within 20 degrees of straight at us, where it is hardest.
            let (mut front, mut front_n, mut least) = (0, 0, usize::MAX);
            for deg in (-180i32..180).step_by(10) { for phase in [0u8, 64, 128, 192] {
                let a = std::f32::consts::FRAC_PI_4 - (deg as f32).to_radians();
                let mut f = base.clone();
                (f.at, f.facing, f.hint, f.phase) = ([32.0, 32.0, GROUND], [a.cos(), a.sin()], Hint::Walk, phase);
                f.joints = draw::joints(sp, &f, &|_, _| GROUND);
                let real = look(vec![f.clone()]);
                // Its head in a colour of its own; and the body without one.
                let painted = look(vec![Figure { colours: [[20, 220, 20]; 7], marks: [Mark::Head, Mark::EarTips, Mark::Throat, Mark::Face].map(|m| (m, [240, 20, 240])).into(), ..f.clone() }]);
                let mut joints = f.joints.clone();
                let stump = joints[Q::SHOULDERS];
                for j in [Q::HEAD, Q::SNOUT] { joints[j] = stump }
                let headless = look(vec![Figure { colours: [[20, 220, 20]; 7], marks: vec![], joints, hint: Hint::Sleep, shape: Shape { ears: 0, antlers: 0, ..f.shape }, ..f.clone() }]);
                let head: Vec<bool> = painted.iter().map(|c| c[0] as f32 > 1.3 * c[1] as f32 && c[2] as f32 > 1.3 * c[1] as f32).collect();
                let body: Vec<bool> = headless.iter().map(|c| c[1] as f32 > 1.15 * c[0] as f32 && c[1] as f32 > 1.15 * c[2] as f32).collect();
                let beyond = (0..N * N).filter(|&i| head[i] && !body[i]).count();
                let round: Vec<usize> = (0..N * N).filter(|&i| !head[i] && (-1i32..=1).any(|y| (-1i32..=1).any(|x| { let (p, q) = ((i % N) as i32 + x, (i / N) as i32 + y); p >= 0 && q >= 0 && p < N as i32 && q < N as i32 && head[q as usize * N + p as usize] }))).collect();
                let mean = |on: &mut dyn Iterator<Item = usize>| { let v: Vec<[f32; 3]> = on.map(|i| linear(real[i])).collect(); std::array::from_fn::<f32, 3, _>(|k| v.iter().map(|c| c[k]).sum::<f32>() / v.len().max(1) as f32) };
                let (h, b) = (mean(&mut (0..N * N).filter(|&i| head[i])), mean(&mut round.iter().copied()));
                let (x, y) = (light(h) + 0.05, light(b) + 0.05);
                let c = x.max(y) / x.min(y);
                let (p, q) = (lab(h), lab(b));
                let e = (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>().sqrt();
                n += 1;
                if deg.abs() <= 20 { front += beyond; front_n += 1; least = least.min(beyond) }
                out += beyond; none += (beyond == 0) as u32; ratio += c; clear += (c >= 3.0) as u32; colour += e; apart += (e >= 5.0) as u32;
                if beyond == 0 && c < 3.0 && e < 5.0 && !fails.contains(&deg) { fails.push(deg) }
            } }
            let of = |v: u32| 100.0 * v as f32 / n as f32;
            println!("{name:<16} {when:<5} {:>7.1} {:>7.0}% {:>8.2} {:>6.0}% {:>6.1} {:>5.0}%  {:>6.1} {least:>5}  {fails:?}", out as f32 / n as f32, of(none), ratio / n as f32, of(clear), colour / n as f32, of(apart), front as f32 / front_n as f32);
        }
    }
}
