//! A short clip of a villager dying and rotting, in WO19's box scene
//! (`fv_wasm::Sandbox`, the "ground" scene: soil and grass on stone, a fixed
//! afternoon sky). The person (WO24's fv-body) stands in real time, dies when
//! the script says (`Sandbox::body_dies`, which calls `Bodies::die`; nothing
//! in the world causes it), lies in real time, then time skips: rot alone
//! (WO22's fv-rot, `advance_rot`) runs over hours, then days, with one engine
//! tick after each skip so the light is fresh. The caption says which part is
//! which on every frame. Books checked on every frame.

use fv_render::{Camera, FigureLook, Renderer};
use fv_wasm::sandbox::{scene, Sandbox};
use std::io::Write;

pub struct Spec {
    pub out: String,
    pub scale: u32,
    pub look: FigureLook,
    pub look_name: String,
    /// Box side and height in cells.
    pub side: usize,
    pub nz: usize,
    pub seed: u64,
}

/// What a frame does: tick in real time, or skip rot ahead by seconds.
#[derive(Clone, Copy)]
enum Part { Live, Skip(f64) }

fn check(s: &Sandbox, what: &str) {
    let sim = s.sim();
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}: books at tick {}", sim.world.tick);
    assert!(sim.first_impossible().is_none(), "{what}: impossible at tick {}: {:?}", sim.world.tick, sim.first_impossible());
}

pub fn run(s: &Spec) {
    let t0 = std::time::Instant::now();
    std::fs::create_dir_all(&s.out).unwrap();
    let mut sb = Sandbox::from_sim(scene("ground", s.side, s.side, s.nz, s.seed).expect("scene"));
    sb.step(2);
    let (cx, cy) = (s.side as i32 / 2, s.side as i32 / 2);
    sb.place_body(cx, cy, s.nz as i32 - 1, "person");
    // Settle on the feet before filming.
    for _ in 0..20 { sb.step(1); check(&sb, "settling") }

    // The schedule at 20 frames a second, 20 s in all.
    const HOUR: f64 = 3_600.0;
    const DAY: f64 = 86_400.0;
    let mut plan: Vec<Part> = Vec::new();
    plan.extend(std::iter::repeat(Part::Live).take(80)); // 4 s standing
    let death_at = plan.len();
    plan.extend(std::iter::repeat(Part::Live).take(60)); // 3 s lying
    plan.extend(std::iter::repeat(Part::Skip(6.0 * HOUR)).take(100)); // 25 days
    plan.extend(std::iter::repeat(Part::Skip(2.5 * DAY)).take(140)); // 350 days
    plan.extend(std::iter::repeat(Part::Live).take(20)); // 1 s hold, real time

    let (k, k2) = (s.scale as i32, (s.scale as i32 * 2 / 3).max(1));
    let view_px = [240u32, 150u32];
    let (width, height) = ((view_px[0] * s.scale).next_multiple_of(2), (view_px[1] * s.scale).next_multiple_of(2));
    let rule_text = "sim: ground, light, air (fv-core), the body (fv-body), its death as flesh (fv-body die), rot and mould (fv-rot) | scripted: the moment of death (a button in WO19's sandbox; no cause is modelled) | skipped: in a skip only rot runs, then one engine tick; air, ground, plants and light are not stepped through the gap, and rot runs at the temperature the skip started | insects: feeding rates, not drawn | fixed afternoon sky";
    let rule = crate::wrap(rule_text, width as i32 - 8 * k, k2);
    let band = ((14 * k + rule.len() as i32 * 10 * k2) as u32).next_multiple_of(2);
    let mut r = Renderer::new_headless(width, height).expect("GPU");
    r.set_figure_look(s.look);
    r.min_figure_px = 0.0;
    r.exposure.adapt = true;
    r.set_sky(&sb.sim().sky);
    let gz = sb.ground(cx, cy).max(0);
    let cam = Camera { centre: [cx, cy, gz + 2], scale: s.scale * 2 };
    let name = format!("showcase_dies_box{}_look{}", s.side, s.look_name);
    let path = format!("{}/{name}.mp4", s.out);
    let mut video = crate::encoder(&path, width, height + band, 20);
    let mut viewer = fv_core::view::Viewer::new();

    let mut skipped = 0.0f64;
    let mut live_ticks = 0u32;
    let mut flesh0 = 0usize;
    let flesh_cells = |sb: &Sandbox| {
        let w = &sb.sim().world;
        // (However far gone: flesh, dark remains or bone.)
        w.cells.iter().filter(|c| fv_rot::subs::is_tissue(&w.subs, c.substance)).count()
    };
    let (mut t_sim, mut t_draw) = (0.0, 0.0);
    for (f, part) in plan.iter().enumerate() {
        let t = std::time::Instant::now();
        if f == death_at {
            assert!(sb.body_dies(), "the death was refused");
            check(&sb, "the death");
        }
        match *part {
            Part::Live => { sb.step(1); live_ticks += 1 }
            Part::Skip(sec) => { assert!(sb.advance_rot(sec), "rot skip refused"); skipped += sec; sb.step(1); live_ticks += 1 }
        }
        check(&sb, "frame");
        // (They come down first: a second or two.)
        if f >= death_at && flesh0 == 0 {
            flesh0 = flesh_cells(&sb);
            if flesh0 > 0 { println!("dies: frame {f}, {flesh0} flesh cells") }
        }
        let view = viewer.view_sim(sb.sim());
        t_sim += t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        r.set_living(sb.living_now());
        let px = r.render(&view, &cam);
        let mut img = vec![0u8; (width * (height + band) * 4) as usize];
        img[..px.len()].copy_from_slice(&px);
        for p in img[px.len()..].chunks_mut(4) { p.copy_from_slice(&[14, 14, 18, 255]) }
        let mut c = fv_render::layers::Canvas { w: width, h: height + band, px: img };
        let real = live_ticks as f64 * 0.05;
        let when = if f < death_at {
            format!("+{real:.2} s  real time, standing")
        } else if skipped == 0.0 {
            format!("+{real:.2} s  real time, dead")
        } else {
            let (d, h) = ((skipped / DAY).floor(), ((skipped % DAY) / HOUR).round());
            let step = if let Part::Skip(sec) = *part { if sec < DAY { format!("{} h/frame", (sec / HOUR) as i64) } else { format!("{:.1} d/frame", sec / DAY) } } else { "real time".into() };
            if matches!(part, Part::Live) { format!("day {d:.0} {h:02.0}h, real time") } else { if step.contains("h/") { format!("SKIP: day {d:.0} {h:02.0}h ({step})") } else { format!("SKIP: day {d:.0} ({step})") } }
        };
        c.text(4 * k, height as i32 + 3 * k, &when, [235, 235, 235], k);
        for (i, part) in rule.iter().enumerate() { c.text(4 * k, height as i32 + 13 * k + 10 * k2 * i as i32, part, [150, 150, 150], k2) }
        // What fv-rot has turned the flesh into by then: said on the picture.
        if skipped >= 20.0 * DAY { c.text(4 * k, 4 * k, "left: dried remains (dark), bone (pale), scraps of clothes", [235, 235, 235], k2) }
        video.stdin.as_mut().unwrap().write_all(&c.px).expect("ffmpeg");
        if [0, death_at + 30, 200, 300, plan.len() - 1].contains(&f) {
            crate::write_png(&format!("{}/{name}-t{f:04}.png", s.out), width, height + band, &c.px);
            println!("dies: frame {f}: {when}; flesh cells {} of {flesh0}; rot patches {}", flesh_cells(&sb), sb.rot().map_or(0, |r| r.patches.len()));
        }
        t_draw += t.elapsed().as_secs_f64();
    }
    drop(video.stdin.take());
    assert!(video.wait().expect("ffmpeg").success(), "ffmpeg failed");
    println!("{path}");
    println!("dies: {} frames, {:.0} days skipped, {} engine ticks; sim {:.2} s, draw {:.2} s a frame; books exact every frame; wall {:.0} s",
             plan.len(), skipped / DAY, live_ticks, t_sim / plan.len() as f64, t_draw / plan.len() as f64, t0.elapsed().as_secs_f64());
}
