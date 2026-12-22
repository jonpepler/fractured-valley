//! Recording never changes the run: drawing the picture, every layer and
//! every overlay each tick, with absorbed light tallied for the light layer, leaves the
//! simulation's hash exactly as a plain run's.
//! Needs a GPU adapter (lavapipe: see `render.rs`).

use fv_core::rad::{Radiation, Sky};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::view::{probe, Viewer};
use fv_render::layers::{tile, Layer, LayerViewer};
use fv_render::overlay::{self, parse_gas_filter, parse_overlays};
use fv_render::{Camera, Renderer};

fn lit_campfire(radiation: Radiation) -> Sim {
    let f = fv_core::scene::campfire(24, 16);
    let mut sim = Sim::new(f.world, Sky::NIGHT);
    sim.radiation = radiation;
    let mut seq = 0;
    for tick in 0..40 { for &(x, y, z) in &f.torch {
        sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: fv_core::units::joules(500) } });
        seq += 1;
    }}
    sim
}

#[test]
fn recording_every_layer_does_not_change_the_hash() {
    let (w, h) = (240, 180);
    let mut r = Renderer::new_headless(w, h).expect("a GPU adapter (try lavapipe, see render.rs)");
    r.set_sky(&Sky::NIGHT);
    for radiation in [Radiation::Packets, Radiation::Field] {
        let (mut plain, mut recorded) = (lit_campfire(radiation), lit_campfire(radiation));
        recorded.light.record_bands = true;
        let (mut viewer, mut layers) = (Viewer::new(), LayerViewer::new());
        for tick in 0..60 {
            plain.step();
            recorded.step();
            let view = viewer.view_sim(&recorded);
            let p = probe(&recorded);
            layers.observe(&p);
            if tick % 10 == 9 {
                let mut frames = vec![r.render(&view, &Camera { centre: [12, 12, 5], scale: 1 })];
                for l in Layer::ALL { frames.push(layers.render(&p, l, [12, 12, 6], w, h)) }
                // And everything overlaid on the picture at once.
                let mut all = parse_gas_filter("o2=#3af,n2=#888,co2=#fff,vapour=#0f0,fuel=#f80,soot=#222,drops=#ccf,o2-deficit=#00f").unwrap();
                all.extend(parse_overlays("heat:#f00:0.5,wind:#0ff:0.7,fire:#ff0,light:#f0f:0.3,water:#08f").unwrap());
                let base = frames[0].clone();
                let over = overlay::draw(&p, &all, Some(&base), &Camera { centre: [12, 12, 5], scale: 1 }, w, h, layers.absorbed());
                assert_eq!(over.len(), base.len());
                assert_ne!(over, base, "the overlay drew nothing");
                for f in &frames { assert_eq!(f.len(), (w * h * 4) as usize) }
                let refs: Vec<(&[u8], &str)> = frames.iter().map(|f| (&f[..], "x")).collect();
                let (px, tw, th) = tile(&refs, w, h, 4);
                assert_eq!(px.len(), (tw * th * 4) as usize);
                // A layer isn't blank: count its colours.
                for (l, f) in Layer::ALL.iter().zip(&frames[1..]) {
                    let mut c: Vec<&[u8]> = f.chunks(4).collect();
                    c.sort();
                    c.dedup();
                    assert!(c.len() > 10, "{l:?} looks blank");
                }
            }
            assert_eq!(plain.hash(), recorded.hash(), "{radiation:?}: tick {tick}");
        }
        assert_eq!(recorded.energy_gap(), 0);
    }
}
