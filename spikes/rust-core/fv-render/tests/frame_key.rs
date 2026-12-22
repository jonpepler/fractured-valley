//! A frame key (`Renderer::set_frame_key`, the browser sandbox redrawing one
//! tick many times) draws exactly what making the sprites every frame
//! draws: on the repeated frames, after the view changes, and after the
//! covers change under the same key. Needs a GPU adapter
//! (VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json without one).

use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::joules;
use fv_core::view::{View, Viewer};
use fv_draw::{Cover, Face, Growth, Living};
use fv_render::{Camera, Renderer};

/// A campfire burning, and a view of it every `every` ticks.
fn views(n: usize, every: usize) -> Vec<View> {
    let f = fv_core::scene::campfire(24, 16);
    let mut sim = Sim::new(f.world, Sky::afternoon());
    for t in 0..40 { for (i, p) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: joules(250) } }) } }
    for _ in 0..30 { sim.step() }
    let mut viewer = Viewer::new();
    (0..n).map(|_| { for _ in 0..every { sim.step() } viewer.view_sim(&sim) }).collect()
}

#[test]
fn a_kept_frame_draws_what_a_fresh_one_draws() {
    let vs = views(2, 3);
    let cam = Camera { centre: [12, 12, 4], scale: 2 };
    let (mut fresh, mut kept) = (Renderer::new_headless(200, 140).expect("a GPU adapter"), Renderer::new_headless(200, 140).expect("a GPU adapter"));
    let mut frames = 0;
    let mut check = |fresh: &mut Renderer, kept: &mut Renderer, v: &View, key: u64, again: bool, what: &str| {
        kept.set_frame_key(Some(key));
        let (a, b) = (fresh.render(v, &cam), kept.render(v, &cam));
        assert_eq!((fresh.stats.blocks, fresh.stats.smoke, fresh.stats.flames), (kept.stats.blocks, kept.stats.smoke, kept.stats.flames), "{what}");
        assert!(a == b, "{what}: pixels differ");
        assert_eq!(kept.stats.kept_sprites, again, "{what}: sprites kept");
        assert!(!fresh.stats.kept_sprites);
        frames += 1;
    };
    // One tick drawn four times (the exposure eases meanwhile), then the next.
    for k in 0..4 { check(&mut fresh, &mut kept, &vs[0], 1, k > 0, &format!("tick 1, frame {k}")) }
    for k in 0..3 { check(&mut fresh, &mut kept, &vs[1], 2, k > 0, &format!("tick 2, frame {k}")) }
    // Moss on the ground under the same key: the sprites are made again.
    let moss: Vec<Cover> = (4..20).flat_map(|x| (4..20).map(move |y| Cover { at: [x, y, 3], face: Face::Top, growth: Growth::Moss, amount: 200, depth: 80, wet: 100 })).collect();
    for r in [&mut fresh, &mut kept] { r.set_living(Living { covers: moss.clone(), ..Default::default() }) }
    for k in 0..2 { check(&mut fresh, &mut kept, &vs[1], 2, k > 0, &format!("moss, frame {k}")) }
    assert_eq!(frames, 9);
}

/// The sky's colours aren't baked into the kept sprites: under the same
/// key, a new sky (`Renderer::set_sky`) changes the picture at once, and
/// the old sky again draws the old picture exactly.
#[test]
fn a_new_sky_under_the_same_key_changes_the_picture() {
    let vs = views(1, 1);
    let cam = Camera { centre: [12, 12, 4], scale: 2 };
    let mut r = Renderer::new_headless(200, 140).expect("a GPU adapter");
    r.exposure.fixed = Some(60.0);
    r.set_frame_key(Some(1));
    let afternoon = r.render(&vs[0], &cam);
    // A low evening sun from the west.
    let dusk = Sky { sun_w_m2: 250, sun_dir: [62_000, -18_000, -5_700], sky_w_m2: 25, ..Sky::NIGHT };
    r.set_sky(&dusk);
    let evening = r.render(&vs[0], &cam);
    assert!(r.stats.kept_sprites, "the sprites are kept");
    let changed = (0..evening.len() / 4).filter(|&i| evening[4 * i..4 * i + 3] != afternoon[4 * i..4 * i + 3]).count();
    assert!(changed > evening.len() / 4 / 2, "the picture follows the sky: only {changed} pixels changed");
    r.set_sky(&Sky::afternoon());
    assert!(r.render(&vs[0], &cam) == afternoon, "the afternoon again draws the afternoon's picture");
    assert!(r.stats.kept_sprites);
}
