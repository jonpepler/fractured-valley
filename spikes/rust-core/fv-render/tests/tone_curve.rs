//! The final pass's tone curve, sampled on the GPU (`Renderer::tone_probe`):
//! by night a highlight rolls off in its own hue, and along every
//! brightness ray every channel only rises; by day it is the curve per
//! channel. Needs a GPU adapter; without one:
//! VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json

use fv_core::rad::Sky;
use fv_render::Renderer;

const HUES: [(&str, [f32; 3]); 7] = [
    ("orange", [1.0, 0.5, 0.2]),
    ("yellow", [1.0, 0.9, 0.15]),
    ("pink", [1.0, 0.5, 0.99]),
    ("blue", [0.3, 0.5, 1.0]),
    ("grey", [1.0, 1.0, 1.0]),
    ("rose", [1.0, 0.3, 0.35]),
    ("mauve", [1.0, 0.5, 0.6]),
];
const N: usize = 240;

/// The brightest channel from 0.5 to 128 times the exposure, evenly in
/// stops (past where the easing toward white tops out).
fn ray(hue: [f32; 3]) -> Vec<[f32; 3]> {
    (0..N).map(|i| { let m = 0.5 * 256f32.powf(i as f32 / (N - 1) as f32); hue.map(|c| c * m) }).collect()
}

fn lum(p: &[u8; 4]) -> f64 { 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64 }

#[test]
fn by_night_every_channel_only_rises_with_the_light() {
    let mut r = Renderer::new_headless(N as u32, 1).unwrap();
    for sky in [Sky::moon(), Sky::NIGHT] {
        for (name, hue) in HUES {
            let px = r.tone_probe(&ray(hue), &sky);
            // Each channel keeps its order with the others (a tie may form).
            for p in &px {
                for (a, b) in [(0, 1), (1, 2), (0, 2)] {
                    if hue[a] > hue[b] { assert!(p[a] >= p[b], "{name}: channel {a} stays at least channel {b}: {p:?}") }
                    if hue[a] < hue[b] { assert!(p[a] <= p[b], "{name}: channel {a} stays at most channel {b}: {p:?}") }
                }
            }
            for (i, w) in px.windows(2).enumerate() {
                for c in 0..3 {
                    assert!(w[1][c] as i32 >= w[0][c] as i32 - 1, "{name}: channel {c} falls from {:?} to {:?} at sample {i}", w[0], w[1]);
                }
                assert!(lum(&w[1]) >= lum(&w[0]) - 1.0, "{name}: luminance falls from {:?} to {:?} at sample {i}", w[0], w[1]);
            }
            eprintln!("{name}: {:?} … {:?} … {:?} … {:?}", px[0], px[N / 3], px[2 * N / 3], px[N - 1]);
        }
    }
}

#[test]
fn by_night_a_warm_highlight_stays_warm_and_never_flat_white() {
    let mut r = Renderer::new_headless(N as u32, 1).unwrap();
    for (name, hue) in &HUES[..2] {
        let px = r.tone_probe(&ray(*hue), &Sky::moon());
        for p in &px {
            assert!(p[0] >= p[1] && p[1] >= p[2], "{name}: red ≥ green ≥ blue, not {p:?}");
            assert!(*p != [255, 255, 255, 255], "{name}: never flat white");
        }
    }
    // Pink stays pink (no flip to orange as blue nears red).
    let px = r.tone_probe(&ray(HUES[2].1), &Sky::moon());
    assert!(px.iter().all(|p| p[2] > p[1]), "pink keeps more blue than green");
}

#[test]
fn by_day_the_curve_is_per_channel_as_before() {
    let aces = |c: f32| { let x = c * 0.9; ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0) };
    let srgb = |c: f32| if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    let mut r = Renderer::new_headless(N as u32, 1).unwrap();
    for (name, hue) in HUES {
        let input = ray(hue);
        let px = r.tone_probe(&input, &Sky::afternoon());
        for (p, c) in px.iter().zip(&input) {
            for k in 0..3 {
                let want = (srgb(aces(c[k])) * 255.0).round() as i32;
                assert!((p[k] as i32 - want).abs() <= 1, "{name}: by day channel {k} of {c:?} shows {} (per channel: {want})", p[k]);
            }
        }
    }
}
