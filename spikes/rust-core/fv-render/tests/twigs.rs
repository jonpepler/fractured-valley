//! Living trees' twigs and branches (WO28): drawn as a dark line of pixels
//! between the cells' middles, joining leaf clumps that would otherwise
//! stand in the air. Needs a GPU adapter; on a machine without one, point
//! Vulkan at Mesa's software driver:
//! VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::{LEAVES, STONE, WOOD};
use fv_core::units::celsius;
use fv_core::view::{View, Viewer};
use fv_core::world::World;
use fv_draw::{Living, Twig};
use fv_render::{Camera, Renderer};

/// Two posts of wood, each with a leaf cell on top, 9 cells apart along x
/// at z = 12, against the sky.
fn posts() -> View {
    let t = celsius(15);
    let mut w = World::new(16, 16, 16, 1, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, t, &subs);
    let wood = Cell::solid_of(WOOD, 1_000, 2, t, &subs);
    let leaves = Cell::solid_of(LEAVES, 1_000, 2, t, &subs);
    for y in 0..16 { for x in 0..16 { for z in 0..2 { w.set(x, y, z, stone) } } }
    for x in [3, 12] { for z in 2..12 { w.set(x, 8, z, wood) } w.set(x, 8, 12, leaves) }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..4 { sim.step(); viewer.view_sim(&sim); }
    let view = viewer.view_sim(&sim);
    assert!(view.cells.iter().filter(|c| c.substance == LEAVES).count() == 2, "the leaves stay put");
    view
}

/// A stick from the leaf cell at x = 3 to the one at x = 12, `thick_um` thick.
fn stick(thick_um: u32) -> Vec<Twig> {
    let back = Twig::NEIGHBOURS.iter().position(|d| *d == [-1, 0, 0]).unwrap() as u8;
    (4..=12).map(|x| Twig { at: [x, 8, 12], parent: back, thick_um }).collect()
}

const CAMERA: Camera = Camera { centre: [8, 8, 12], scale: 1 };

/// A cell's middle on screen (the renderer's origin, `lib.rs` `draw`).
fn middle(c: [i32; 3], size: [u32; 2]) -> [i32; 2] {
    let [cx, cy, cz] = CAMERA.centre;
    let o = [size[0] as i32 / 2 - 2 * (cx - cy) - 2, size[1] as i32 / 2 - (cx + cy - 2 * cz) - 2];
    [o[0] + 2 * (c[0] - c[1]) + 1, o[1] + c[0] + c[1] - 2 * c[2] + 1]
}

/// Lighter than the outline drawn where the world meets the sky (about 55).
const OUTLINE: f32 = 70.0;

fn render(r: &mut Renderer, view: &View, twigs: Vec<Twig>) -> Vec<u8> {
    r.set_living(Living { twigs, ..Living::default() });
    r.render(view, &CAMERA)
}

fn luma(px: &[u8], w: u32, p: [i32; 2]) -> f32 {
    let i = (p[1] as usize * w as usize + p[0] as usize) * 4;
    0.2126 * px[i] as f32 + 0.7152 * px[i + 1] as f32 + 0.0722 * px[i + 2] as f32
}

/// The pixels on the stick's line between the two leaf cells (clear of
/// their sprites), each with its column: (x, y).
fn between(size: [u32; 2]) -> Vec<[i32; 2]> {
    let (a, b) = (middle([3, 8, 12], size), middle([12, 8, 12], size));
    // (A 2:1 line: one row down for every two columns, the upper of two
    // pixels equally near it.)
    (a[0] + 4..=b[0] - 5).map(|x| [x, a[1] + ((x - a[0]) as f32 / 2.0 - 0.5).ceil() as i32]).collect()
}

fn renderer(size: [u32; 2]) -> Renderer {
    let mut r = Renderer::new_headless(size[0], size[1]).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(300.0);
    r
}

#[test]
fn no_twigs_draw_exactly_what_was_drawn() {
    let view = posts();
    let mut r = renderer([64, 48]);
    let plain = r.render(&view, &CAMERA);
    assert!(render(&mut r, &view, vec![]) == plain, "an empty twig list changed the picture");
    assert_eq!(r.stats.twigs, 0);
    // A twig in a cell drawn as solid wood (the post) draws nothing: the
    // wood shows as itself.
    let up = Twig::NEIGHBOURS.iter().position(|d| *d == [0, 0, -1]).unwrap() as u8;
    assert!(render(&mut r, &view, vec![Twig { at: [3, 8, 5], parent: up, thick_um: 60_000 }]) == plain, "a twig drew over solid wood");
}

#[test]
fn a_twig_between_two_leaf_cells_joins_them_in_dark_pixels() {
    let view = posts();
    let size = [64, 48];
    let mut r = renderer(size);
    let plain = render(&mut r, &view, vec![]);
    let line = between(size);
    for thick_um in [20_000, 60_000] {
        let drawn = render(&mut r, &view, stick(thick_um));
        assert!(r.stats.twigs > 0, "no twig sprites");
        let dark: Vec<bool> = line.iter().map(|p| luma(&drawn, size[0], *p) < luma(&plain, size[0], *p) - 10.0).collect();
        // Every pixel changed is darker (but where the plain picture had
        // the outline between the leaves and the sky: the twig is drawn
        // there instead), and only near the line.
        let changed: Vec<[i32; 2]> = (0..size[1] as i32).flat_map(|y| (0..size[0] as i32).map(move |x| [x, y]))
            .filter(|p| { let i = (p[1] as usize * size[0] as usize + p[0] as usize) * 4; drawn[i..i + 4] != plain[i..i + 4] }).collect();
        assert!(!changed.is_empty());
        for p in &changed {
            assert!(luma(&plain, size[0], *p) < OUTLINE || luma(&drawn, size[0], *p) < luma(&plain, size[0], *p), "a twig pixel at {p:?} is lighter than the sky behind it");
            assert!(line.iter().chain(&[middle([3, 8, 12], size), middle([12, 8, 12], size)]).any(|q| (q[0] - p[0]).abs() <= 3 && (q[1] - p[1]).abs() <= 2), "a pixel at {p:?} changed far from the stick");
        }
        // Joined: no pixel along it missing.
        let gap = dark.split(|d| *d).map(|run| run.len()).max().unwrap_or(0);
        assert!(gap == 0, "{thick_um} µm: a gap of {gap} pixels in the line {dark:?}");
        assert!(dark.iter().filter(|d| **d).count() * 2 > dark.len(), "{thick_um} µm: most of the line is missing {dark:?}");
    }
}

#[test]
fn a_twig_line_stays_put_when_the_camera_pans_a_pixel() {
    // The image two pixels wider (or taller) puts the world one pixel
    // further right (or down): the twig's pixels, from the world's
    // origin, must be the same ones. (Not their colours: they are laid
    // over the sky, which is drawn by rows of the screen.)
    let view = posts();
    let twig_pixels = |size: [u32; 2]| {
        let mut r = renderer(size);
        let plain = render(&mut r, &view, vec![]);
        let drawn = render(&mut r, &view, stick(8_000));
        let o = middle([0, 0, 0], size);
        let mut out: Vec<[i32; 2]> = Vec::new();
        for y in 0..size[1] as i32 { for x in 0..size[0] as i32 {
            let i = (y as usize * size[0] as usize + x as usize) * 4;
            if drawn[i..i + 4] != plain[i..i + 4] { out.push([x - o[0], y - o[1]]) }
        } }
        out
    };
    let here = twig_pixels([64, 48]);
    assert!(here.len() >= 4, "too few twig pixels to tell: {}", here.len());
    assert_eq!(here, twig_pixels([66, 48]), "the twig moved against the world when the camera panned across");
    assert_eq!(here, twig_pixels([64, 50]), "the twig moved against the world when the camera panned down");
}

#[test]
fn a_twig_thinner_than_a_pixel_is_an_unbroken_line_fainter_than_a_branch() {
    let view = posts();
    let size = [64, 48];
    let mut r = renderer(size);
    let plain = render(&mut r, &view, vec![]);
    let line = between(size);
    // How much darker than the sky each pixel along it is.
    let dark = |thick_um: u32, r: &mut Renderer| -> Vec<f32> {
        let drawn = render(r, &view, stick(thick_um));
        line.iter().map(|p| luma(&plain, size[0], *p) - luma(&drawn, size[0], *p)).collect()
    };
    // 6 mm (a twig) and 2 cm (a branch), both under a pixel at 10 cm cells.
    let (twig, branch) = (dark(6_000, &mut r), dark(20_000, &mut r));
    // An unbroken faint line: no more than one pixel in a row missing.
    let gap = twig.split(|d| *d > 5.0).map(|run| run.len()).max().unwrap_or(0);
    assert!(gap <= 1, "the twig is broken: a gap of {gap} pixels, {twig:?}");
    // Fainter, pixel by pixel and in all.
    assert!(twig.iter().zip(&branch).all(|(t, b)| t <= b), "a twig pixel is darker than the branch's: {twig:?} {branch:?}");
    assert!(twig.iter().sum::<f32>() < branch.iter().sum::<f32>(), "the twig {twig:?} isn't fainter than the branch {branch:?}");
}


#[test]
fn a_figure_behind_a_faint_twig_shows_through_it() {
    // A faint twig, laid over what is behind it, must not cut a figure
    // behind it out of the picture: each of the figure's pixels the twig
    // crosses looks more like the figure than like the sky behind it.
    use fv_draw::standin;
    let view = posts();
    let size = [64, 48];
    let mut r = renderer(size);
    let person = standin::stand(1, [7.5, 5.5, 2.0], 0.0, 0.0, standin::person_colours(4));
    let sky = render(&mut r, &view, vec![]);
    r.set_living(Living { figures: vec![person.clone()], ..Living::default() });
    let figure = r.render(&view, &CAMERA);
    r.set_living(Living { figures: vec![person], twigs: stick(6_000), ..Living::default() });
    let both = r.render(&view, &CAMERA);
    let px = |img: &[u8], i: usize| [img[i] as f32, img[i + 1] as f32, img[i + 2] as f32];
    let far = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>();
    let mut crossed = 0;
    for i in (0..figure.len()).step_by(4) {
        if figure[i..i + 4] == sky[i..i + 4] || both[i..i + 4] == figure[i..i + 4] { continue }
        crossed += 1;
        let (f, s, b) = (px(&figure, i), px(&sky, i), px(&both, i));
        assert!(far(b, f) < far(b, s), "the figure is cut out under the twig at pixel {}: {b:?}, figure {f:?}, sky {s:?}", i / 4);
    }
    assert!(crossed > 0, "the twig crosses none of the figure");
}
