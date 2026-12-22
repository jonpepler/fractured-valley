//! Falling weather over a finished frame (`fv_render::weather`): no GPU
//! needed, it works on the bytes.

use fv_render::weather::{overlay, Kind, Weather};
use fv_render::Camera;

const W: u32 = 320;
const H: u32 = 200;

fn grey() -> Vec<u8> { [60u8, 64, 70, 255].repeat((W * H) as usize) }

fn cam(centre: [i32; 3], scale: u32) -> Camera { Camera { centre, scale } }

fn rain(rate: f32, wind: [f32; 2]) -> Weather { Weather { kind: Kind::Rain, rate_mm_h: rate, wind_mm_s: wind, cloud_permille: 0, flash: None } }

fn drawn(weather: &Weather, camera: &Camera, t: f64) -> Vec<u8> {
    let mut px = grey();
    overlay(&mut px, W, H, camera, weather, t);
    px
}

/// Which pixels a drop covers (anything brighter than the background).
fn mask(px: &[u8]) -> Vec<bool> { px.chunks_exact(4).map(|p| p[0] > 60 || p[1] > 64 || p[2] > 70).collect() }

fn covered(px: &[u8]) -> usize { mask(px).iter().filter(|&&m| m).count() }

#[test]
fn the_same_inputs_give_the_same_bytes() {
    let c = cam([30, 30, 8], 2);
    for kind in [Kind::Rain, Kind::Snow, Kind::Sleet] {
        let w = Weather { kind, rate_mm_h: 6.0, wind_mm_s: [2500.0, -800.0], cloud_permille: 700, flash: Some(0.3) };
        for t in [0.0, 1.37, 3600.25] {
            let a = drawn(&w, &c, t);
            assert_eq!(a, drawn(&w, &c, t), "{kind:?} at {t}");
            assert_ne!(a, grey(), "{kind:?} at {t} drew nothing");
        }
        // And time moves the drops.
        assert_ne!(drawn(&w, &c, 1.0), drawn(&w, &c, 1.05), "{kind:?}");
    }
}

#[test]
fn no_rain_and_no_cloud_changes_nothing() {
    let c = cam([30, 30, 8], 3);
    for rate in [0.0, -3.0, f32::NAN] {
        for kind in [Kind::Rain, Kind::Snow, Kind::Sleet] {
            let w = Weather { kind, rate_mm_h: rate, wind_mm_s: [4000.0, 0.0], cloud_permille: 0, flash: None };
            assert_eq!(drawn(&w, &c, 2.0), grey());
            assert_eq!(drawn(&Weather { flash: Some(0.0), ..w }, &c, 2.0), grey());
        }
    }
    assert_eq!(drawn(&Weather::CLEAR, &c, 0.0), grey());
}

#[test]
fn cloud_darkens_and_cools_and_a_flash_brightens() {
    let c = cam([30, 30, 8], 3);
    let mut w = Weather { cloud_permille: 1000, ..Weather::CLEAR };
    let px = drawn(&w, &c, 0.0);
    let p = &px[0..3];
    assert!(p[0] < 60 && p[1] < 64 && p[2] < 70, "darker: {p:?}");
    assert!(60 - p[0] > 70 - p[2], "red loses more than blue: {p:?}");
    // Gently: a full overcast keeps over half the brightness.
    assert!(p[0] > 40, "{p:?}");
    w.cloud_permille = 0;
    w.flash = Some(1.0);
    let px = drawn(&w, &c, 0.0);
    assert!(px[0] > 120, "a flash lights the frame: {:?}", &px[0..3]);
}

#[test]
fn more_rain_draws_more_drops() {
    let c = cam([30, 30, 8], 2);
    for kind in [Kind::Rain, Kind::Snow, Kind::Sleet] {
        let mut last = 0;
        for rate in [0.5, 2.0, 8.0, 30.0] {
            // Over several moments, so one lucky frame doesn't decide it.
            let n: usize = (0..6).map(|k| covered(&drawn(&Weather { kind, ..rain(rate, [1000.0, 0.0]) }, &c, k as f64 * 0.37))).sum();
            assert!(n > last, "{kind:?}: {rate} mm/h covers {n} px, no more than {last} at less");
            last = n;
        }
    }
}

/// How the drawn pixels lean: + when a drawn pixel's neighbour below is
/// down and to the right, − down and to the left.
fn lean(px: &[u8]) -> i64 {
    let m = mask(px);
    let at = |x: i64, y: i64| x >= 0 && y >= 0 && x < W as i64 && y < H as i64 && m[(y * W as i64 + x) as usize];
    let mut s = 0;
    for y in 0..H as i64 - 1 { for x in 0..W as i64 {
        if !at(x, y) { continue }
        s += at(x + 1, y + 1) as i64 - at(x - 1, y + 1) as i64;
    }}
    s
}

#[test]
fn the_slant_follows_the_wind() {
    // Scale 1, so neighbours are neighbouring streak pixels.
    let c = cam([30, 30, 8], 1);
    // Wind along +x shows as moving right on screen (and −x left); along
    // +y, left.
    let mut least = i64::MAX;
    for (wind, sign) in [([6000.0, 0.0], 1), ([-6000.0, 0.0], -1), ([0.0, 6000.0], -1), ([0.0, -6000.0], 1)] {
        let l = lean(&drawn(&rain(20.0, wind), &c, 1.0));
        assert!(l * sign > 200, "wind {wind:?}: lean {l}");
        least = least.min(l.abs());
    }
    // Still air: straight down (only neighbouring drops touch diagonally).
    let l = lean(&drawn(&rain(20.0, [0.0, 0.0]), &c, 1.0));
    assert!(l.abs() * 5 < least, "still air leans {l}, against {least} in wind");
}

#[test]
fn panning_one_cell_moves_the_drops_with_the_world() {
    for scale in [1, 3] {
        for kind in [Kind::Rain, Kind::Snow, Kind::Sleet] {
            let w = Weather { kind, ..rain(10.0, [1500.0, 700.0]) };
            let a = drawn(&w, &cam([30, 30, 8], scale), 2.5);
            // One cell along +x: the world (and every drop) moves 2 native
            // pixels left and 1 up on screen. One cell up z: 2 down.
            for (centre, d) in [([31, 30, 8], [-2i64, -1]), ([30, 31, 8], [2, -1]), ([30, 30, 9], [0, 2])] {
                let b = drawn(&w, &cam(centre, scale), 2.5);
                let (dx, dy) = (d[0] * scale as i64, d[1] * scale as i64);
                let mut same = 0;
                for y in 8..H as i64 - 8 { for x in 8..W as i64 - 8 {
                    let i = ((y * W as i64 + x) * 4) as usize;
                    let j = (((y + dy) * W as i64 + x + dx) * 4) as usize;
                    assert_eq!(a[i..i + 4], b[j..j + 4], "{kind:?} scale {scale} pan to {centre:?} at ({x}, {y})");
                    same += (a[i] != 60) as usize;
                }}
                assert!(same > 100, "{kind:?}: drops to compare");
            }
        }
    }
}

#[test]
fn drops_are_whole_native_pixels() {
    // At scale 3 every drawn pixel sits in a 3×3 block of the same colour,
    // on the sprites' grid.
    let px = drawn(&Weather { kind: Kind::Sleet, ..rain(12.0, [2000.0, 0.0]) }, &cam([30, 30, 8], 3), 0.7);
    for y in 0..H as usize { for x in 0..W as usize {
        let (bx, by) = (x / 3 * 3, y / 3 * 3);
        let (i, j) = ((y * W as usize + x) * 4, (by * W as usize + bx) * 4);
        assert_eq!(px[i..i + 4], px[j..j + 4], "({x}, {y})");
    }}
}

#[test]
fn odd_inputs_do_not_panic() {
    let w = Weather { kind: Kind::Snow, rate_mm_h: 5.0, wind_mm_s: [3000.0, 0.0], cloud_permille: 500, flash: Some(0.5) };
    let c = cam([30, 30, 8], 2);
    // Sizes that don't match the bytes, or are empty: nothing drawn.
    for (len, w_, h_) in [(0usize, 0u32, 0u32), (0, 10, 0), (0, 0, 10), (100, 10, 10), (400, 10, 11), (16, u32::MAX, u32::MAX)] {
        let mut px = vec![7u8; len];
        overlay(&mut px, w_, h_, &c, &w, 1.0);
        assert!(px.iter().all(|&b| b == 7), "{w_}×{h_} over {len} bytes");
    }
    let mut px = grey();
    let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0, 1e30, -1e30, f32::MIN_POSITIVE];
    for kind in [Kind::Rain, Kind::Snow, Kind::Sleet] {
        for &v in &odd {
            for scale in [0, 1, 7, 1000] {
                for centre in [[0, 0, 0], [i32::MAX, i32::MIN, i32::MAX], [-5000, 9000, -3]] {
                    let o = Weather { kind, rate_mm_h: v, wind_mm_s: [v, -v], cloud_permille: u16::MAX, flash: Some(v) };
                    overlay(&mut px, W, H, &cam(centre, scale), &o, v as f64);
                    overlay(&mut px, W, H, &cam(centre, scale), &Weather { rate_mm_h: 5.0, ..o }, 1.0);
                    overlay(&mut px, W, H, &cam(centre, scale), &Weather { wind_mm_s: [1e9, f32::NAN], ..w }, v as f64);
                }
            }
        }
    }
    // Tiny frames.
    for (w_, h_) in [(1, 1), (1, 7), (5, 1)] {
        let mut px = vec![50u8; (w_ * h_ * 4) as usize];
        overlay(&mut px, w_, h_, &c, &w, 3.0);
    }
}

/// How many pixels differ between two frames.
fn differ(a: &[u8], b: &[u8]) -> usize { a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| p != q).count() }

#[test]
fn a_small_change_of_wind_moves_drops_a_little_not_all_anew() {
    let c = cam([30, 30, 8], 2);
    // Winds strong enough that only part of each drop's life is drawn.
    for (kind, wind) in [(Kind::Rain, [6000.0, 0.0]), (Kind::Snow, [3000.0, 0.0]), (Kind::Sleet, [5000.0, 2000.0])] {
        for t in [1000.0, 1e5] {
            let w = Weather { kind, ..rain(8.0, wind) };
            let a = drawn(&w, &c, t);
            let step = differ(&a, &drawn(&w, &c, t + 1.0 / 30.0));
            let nudged = differ(&a, &drawn(&Weather { wind_mm_s: [wind[0] + 1.0, wind[1]], ..w }, &c, t));
            assert!(nudged * 10 < step, "{kind:?} at {t}: 1 mm/s more wind changed {nudged} px, a frame step {step}");
        }
    }
}

#[test]
fn long_films_move_smoothly() {
    let c = cam([30, 30, 8], 2);
    for kind in [Kind::Rain, Kind::Snow, Kind::Sleet] {
        let w = Weather { kind, ..rain(8.0, [1500.0, 0.0]) };
        let step = |t: f64| differ(&drawn(&w, &c, t), &drawn(&w, &c, t + 1.0 / 30.0));
        let early = step(10.0);
        for t in [1e6, 1e7] {
            let late = step(t);
            assert!(late * 2 > early && late < early * 2, "{kind:?}: a frame step at {t} s changed {late} px, at 10 s {early}");
        }
        // And a step at 10⁶ s is a step: no repeated frames.
        assert_ne!(drawn(&w, &c, 1e6), drawn(&w, &c, 1e6 + 1.0 / 30.0));
    }
}
