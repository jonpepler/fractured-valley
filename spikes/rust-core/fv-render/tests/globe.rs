//! The cube-sphere globe (decision 20.9): geometry and the stand-in planet.
//! Pure CPU; the last test draws a frame and needs a GPU adapter (lavapipe:
//! VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json).

use fv_render::globe::cube::*;
use fv_render::globe::cube::file;
use fv_render::globe::standin::StandIn;
use fv_render::globe::{GlobeRenderer, GlobeView};

#[test]
fn cell_vector_round_trip() {
    for n in [1, 2, 3, 16, 64, 128] {
        let g = Grid::new(n);
        for idx in 0..g.cells() {
            let c = g.cell(idx);
            assert_eq!(g.index(c), idx);
            let v = g.centre(c);
            assert!((dot(v, v) - 1.0).abs() < 1e-12);
            assert_eq!(g.cell_of(v), c, "n {n} cell {c:?}");
        }
    }
}

#[test]
fn lat_lon_and_corners() {
    for &(lat, lon) in &[(0.0f64, 0.0f64), (45.0, 90.0), (-60.0, -170.0), (89.0, 10.0)] {
        let v = from_lat_lon(lat.to_radians(), lon.to_radians());
        let (la, lo) = lat_lon(v);
        assert!((la.to_degrees() - lat).abs() < 1e-9 && (lo.to_degrees() - lon).abs() < 1e-9);
    }
    // Poles at face centres; corners at ±35.26°, longitudes 45° + 90°k.
    let g = Grid::new(4);
    assert_eq!(g.cell_of([0.0, 0.0, 1.0]).face, 4);
    assert_eq!(g.cell_of([0.0, 0.0, -1.0]).face, 5);
    for c in corners() {
        let (la, lo) = lat_lon(c);
        assert!((la.to_degrees().abs() - 35.264).abs() < 0.01);
        assert!(((lo.to_degrees() - 45.0).rem_euclid(90.0)).abs() < 1e-9);
    }
    // On the equatorial faces j runs north; i runs east on faces 0 and 3 and
    // west on 1 and 2 (the planet spike's axes: i along +x or +y).
    let g = Grid::new(32);
    for f in 0..4u8 {
        let east_sign = if f == 1 || f == 2 { -1.0 } else { 1.0 };
        let a = g.centre(Cell { face: f, i: 10, j: 10 });
        let north = g.centre(Cell { face: f, i: 10, j: 11 });
        let east = g.centre(Cell { face: f, i: 11, j: 10 });
        assert!(lat_lon(north).0 > lat_lon(a).0);
        let d = ((lat_lon(east).1 - lat_lon(a).1) * east_sign).rem_euclid(std::f64::consts::TAU);
        assert!(d > 0.0 && d < 0.5, "face {f}");
    }
    // Every face's i and j point along +axes, as the planet spike's do.
    for f in 0..6u8 {
        let a = g.centre(Cell { face: f, i: 10, j: 10 });
        let di = g.centre(Cell { face: f, i: 11, j: 10 });
        let dj = g.centre(Cell { face: f, i: 10, j: 11 });
        let (u, v) = match f { 0 | 2 => (1, 2), 1 | 3 => (0, 2), _ => (0, 1) };
        assert!(di[u] > a[u] && dj[v] > a[v], "face {f}");
    }
}

#[test]
fn neighbours_are_mutual_across_edges() {
    for n in [1, 2, 5, 32, 64] {
        let g = Grid::new(n);
        let delta = g.delta();
        for idx in 0..g.cells() {
            let c = g.cell(idx);
            let mut seen = Vec::new();
            for s in SIDES {
                let d = g.neighbour(c, s);
                assert_ne!(d, c);
                assert!(!seen.contains(&d), "n {n}: {c:?} has {d:?} twice");
                seen.push(d);
                // Mutual: d has c as one of its four neighbours.
                assert!(SIDES.iter().any(|t| g.neighbour(d, *t) == c), "n {n}: {c:?} → {d:?} not mutual");
                // And near: centres about one cell apart (at most ~1.5 cells
                // where cells shrink or meet at a corner).
                if n >= 5 {
                    let ang = dot(g.centre(c), g.centre(d)).clamp(-1.0, 1.0).acos();
                    assert!(ang < 1.5 * delta && ang > 0.5 * delta, "n {n}: {c:?} → {d:?} {ang}");
                }
            }
        }
    }
}

#[test]
fn equiangular_cell_areas_vary_at_most_1_42() {
    for n in [8, 64, 128] {
        let g = Grid::new(n);
        let areas: Vec<f64> = (0..g.cells()).map(|i| g.solid_angle(g.cell(i))).collect();
        let total: f64 = areas.iter().sum();
        assert!((total - 4.0 * std::f64::consts::PI).abs() < 1e-9);
        let (lo, hi) = areas.iter().fold((f64::MAX, 0.0f64), |(a, b), &x| (a.min(x), b.max(x)));
        let r = hi / lo;
        assert!(r <= 1.42, "n {n}: ratio {r}");
        if n >= 64 { assert!(r > 1.38, "n {n}: ratio {r}") }
    }
}

#[test]
fn stand_in_corners_are_open_ocean() {
    for seed in [1, 7, 42, 2026] {
        let gen = StandIn { seed, ..Default::default() };
        let p = gen.build(64);
        let g = p.grid;
        let mut land = 0.0;
        let mut all = 0.0;
        for idx in 0..g.cells() {
            let c = g.cell(idx);
            let v = g.centre(c);
            if g.is_corner_cell(c) { assert!(p.height[idx] < -1000.0 && p.surface[idx].is_water(), "seed {seed}: corner cell {c:?}") }
            for k in corners() {
                if dot(v, k).acos() < gen.corner_ocean_deg.to_radians() { assert!(p.height[idx] < 0.0, "seed {seed}: land by a corner") }
            }
            let a = g.solid_angle(c);
            all += a;
            if p.height[idx] > 0.0 { land += a }
        }
        assert!((land / all - gen.land_fraction).abs() < 0.03, "seed {seed}: land {}", land / all);
    }
}

#[test]
fn draws_a_ball() {
    let p = StandIn::default().build(32);
    let mut r = GlobeRenderer::new_headless(64, 64, 2).expect("a GPU adapter (lavapipe: see the file header)");
    r.set_planet(&p);
    let px = r.render(&GlobeView { radius: 24.0, ..Default::default() });
    assert_eq!(px.len(), 128 * 128 * 4);
    // The centre is the planet (bright), a corner is space (dark).
    let at = |x: usize, y: usize| { let i = (y * 128 + x) * 4; px[i] as u32 + px[i + 1] as u32 + px[i + 2] as u32 };
    assert!(at(64, 64) > 60, "centre {}", at(64, 64));
    assert!(at(1, 1) < 60 || at(1, 1) > 600, "corner {}", at(1, 1));
}

#[test]
fn fvcube_file_round_trip() {
    let p = StandIn::default().build(16);
    let bytes = file::write(&p, 12.5);
    assert_eq!(bytes.len(), 16 + 6 * 256 * 8);
    let (q, day) = file::read(&bytes).unwrap();
    assert_eq!(day, 12.5);
    assert_eq!(q.grid, p.grid);
    assert_eq!(q.surface, p.surface);
    for i in 0..p.grid.cells() {
        assert!((q.height[i] - p.height[i]).abs() <= 0.5);
        assert!((q.cloud[i] - p.cloud[i]).abs() <= 0.5 / 255.0 + 1e-6);
        assert!((q.temperature[i] - p.temperature[i]).abs() <= 0.5 + 1e-4);
    }
    assert!(file::read(&bytes[..100]).is_err());
    // WO18c's downscaling columns (flag bit 2: lapse rate and the lower
    // layer's wind, 3 bytes a cell after the lights) are read past.
    let mut more = bytes.clone();
    more[12] |= 4;
    more.extend(std::iter::repeat(7u8).take(3 * p.grid.cells()));
    let (r, day) = file::read(&more).unwrap();
    assert_eq!((day, &r.surface, &r.lights), (12.5, &q.surface, &q.lights));
    assert!(file::read(&more[..more.len() - 1]).is_err());
}
