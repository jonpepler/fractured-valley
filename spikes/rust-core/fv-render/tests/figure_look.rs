//! Figure looks (WO30): the pixel-art styles a figure can be drawn in. The
//! current look is unchanged pixel for pixel, each style draws something
//! different, and per-figure radii take effect. Needs a GPU adapter;
//! without one: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::{GRASS, SOIL};
use fv_core::view::Viewer;
use fv_draw::standin::{self, DEER};
use fv_draw::{Figure, Hint, Living, Mark, Plan};
use fv_render::{Camera, FigureLook, Renderer};

/// Cells to ten centimetres. The figures and places here are in tens of
/// centimetres, whatever a cell is: [`draw`] makes cells of them, and looks
/// from so much further off that the picture is the same.
const K: usize = 100 / fv_core::substance::CELL_MM as usize;

/// A figure in tens of centimetres, in cells.
fn in_cells(f: Figure) -> Figure { f.scaled(K as f32) }

/// Its bones' radii, in tens of centimetres.
fn set_radii(r: &mut Renderer, id: u64, radii: Option<Vec<(f32, f32)>>) { r.set_figure_radii(id, radii.map(|v| v.into_iter().map(|(a, b)| (a * K as f32, b * K as f32)).collect())) }

/// The camera on this place, in tens of centimetres, this many pixels to one at 10 cm cells.
fn camera(centre: [i32; 3], scale: u32) -> Camera { Camera { centre: centre.map(|c| c * K as i32), scale: scale / K as u32 } }

fn fnv(px: &[u8]) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for b in px { h = (h ^ *b as u64).wrapping_mul(1099511628211) }
    h
}

/// A person, a deer and a bird on a 24 × 24 patch of grass.
fn cast() -> Vec<Figure> {
    vec![
        standin::walker(1, [6.0, 14.0, 5.0], 0.0, 0.6, standin::person_colours(4)),
        standin::quadruped(2, [10.0, 6.0, 5.0], 0.3, 1.0, Hint::Walk, DEER),
        standin::bird_perched(3, [16.0, 16.0, 5.0], 1.0, 0.5, 3.0, Hint::Stand, standin::CROW),
    ]
}

fn renderer() -> (Renderer, fv_core::view::View, String) { renderer_on(true) }

/// The same on grass or on bare soil.
fn renderer_on(grassy: bool) -> (Renderer, fv_core::view::View, String) {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(24 * K, 24 * K, 20 * K, 3, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    for y in 0..24 * K { for x in 0..24 * K { for z in 0..5 * K { w.set(x, y, z, if z / K == 4 && grassy { grass } else { soil }) } } }
    let mut sim = Sim::new(w, Sky::afternoon());
    for _ in 0..5 { sim.step() }
    let v = Viewer::new().view_sim(&sim);
    let mut r = Renderer::new_headless(240, 160).expect("a GPU adapter (try lavapipe, see the file header)");
    r.set_sky(&sim.sky);
    let name = r.device().adapter_info().name;
    (r, v, name)
}

fn draw(r: &mut Renderer, v: &fv_core::view::View, figures: Vec<Figure>) -> Vec<u8> {
    r.set_living(Living { figures: figures.into_iter().map(in_cells).collect(), ..Living::default() });
    r.render(v, &camera([12, 12, 6], 2))
}

#[test]
fn the_current_look_draws_figures_as_before() {
    let (mut r, v, gpu) = renderer();
    // B2 is the default (the owner's pick); the look before it is kept.
    assert_eq!(r.figure_look(), FigureLook::PixelBare);
    assert_eq!(FigureLook::default(), FigureLook::PixelBare);
    r.set_figure_look(FigureLook::Current);
    let default = draw(&mut r, &v, cast());
    // Taken before the looks existed (fv-render at 4f3b52d + 3 commits,
    // cfb45ca), on Mesa's software rasteriser; other GPUs round differently.
    // The box's cut sides drawn as a section, not dark purple, moved it
    // from f0558d645112ef2b; the grass lit by the light arriving at it, not
    // the share its blades caught, from 5c8d30b4045c157b; side sunbeams
    // starting at a fresh point of their face each tick, from
    // c2b39d5cdb113523; blades with their real surface, which catch more of
    // the light, from bb5b8b0d1c73ecc3; the view drawn at its true light (a
    // first view took a tenth of it), from eff976babc061c33; the sky's light
    // coming into the box through its sides, from 60ae99dc9bc1b46b.
    if gpu.contains("llvmpipe") {
        assert_eq!(format!("{:016x}", fnv(&default)), "f5ea9067c4c71ffb");
    } else {
        eprintln!("skipping the pixel hash on {gpu}");
    }
}

#[test]
fn every_look_draws_differently_and_shows_the_figures() {
    let (mut r, v, _) = renderer();
    let bare = draw(&mut r, &v, Vec::new());
    let looks = [FigureLook::Current, FigureLook::Pixel, FigureLook::PixelBare, FigureLook::PixelMin, FigureLook::PixelMinBig];
    let mut frames = Vec::new();
    for look in looks {
        r.set_figure_look(look);
        assert_eq!(r.figure_look(), look);
        let px = draw(&mut r, &v, cast());
        let changed = px.chunks(4).zip(bare.chunks(4)).filter(|(a, b)| a != b).count();
        assert!(changed > 200, "{look:?} shows the figures: {changed} pixels");
        frames.push(px);
    }
    for i in 0..frames.len() { for j in i + 1..frames.len() { assert_ne!(frames[i], frames[j], "{:?} = {:?}", looks[i], looks[j]) } }
    // A look with no figures draws nothing different.
    r.set_figure_look(FigureLook::PixelMin);
    assert_eq!(draw(&mut r, &v, Vec::new()), bare);
}

#[test]
fn a_figures_own_radii_take_effect_and_can_be_cleared() {
    let (mut r, v, _) = renderer();
    let plain = draw(&mut r, &v, cast());
    // The deer (id 2) twice as thick in every bone.
    let thick: Vec<(f32, f32)> = Plan::Quadruped.bones().iter().map(|&(_, _, a, b, _)| (a * 30.0, b * 30.0)).collect();
    set_radii(&mut r, 2, Some(thick));
    let fat = draw(&mut r, &v, cast());
    assert_ne!(fat, plain);
    set_radii(&mut r, 2, None);
    assert_eq!(draw(&mut r, &v, cast()), plain);
    set_radii(&mut r, 2, Some(vec![(1.0, 1.0); 19]));
    r.clear_figure_radii();
    assert_eq!(draw(&mut r, &v, cast()), plain);
    // Unusable radii (NaN, infinite, zero, negative) are ignored: the deer
    // draws exactly as its plan has it, and nothing panics.
    for bad in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        set_radii(&mut r, 2, Some(vec![(bad, 1.0); 19]));
        assert_eq!(draw(&mut r, &v, cast()), plain, "radius {bad}");
    }
}

/// Stills of every look for review, when FV_FIGURE_LOOK_PNG names a
/// directory (otherwise nothing): `figure_look-<look>.png` at scale 4.
#[test]
fn stills_for_review() {
    let Ok(dir) = std::env::var("FV_FIGURE_LOOK_PNG") else { return };
    let (mut r, v, _) = renderer();
    for look in [FigureLook::Current, FigureLook::Pixel, FigureLook::PixelBare, FigureLook::PixelMin, FigureLook::PixelMinBig] {
        r.set_figure_look(look);
        r.set_living(Living { figures: cast().into_iter().map(in_cells).collect(), ..Living::default() });
        let mut big = Renderer::new_headless(480, 320).unwrap();
        big.set_figure_look(look);
        big.set_living(Living { figures: cast().into_iter().map(in_cells).collect(), ..Living::default() });
        let px = big.render(&v, &camera([12, 12, 6], 4));
        let f = std::fs::File::create(format!("{dir}/figure_look-{look:?}.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), 480, 320);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
}

/// At dusk a figure's back catches the low sky, but not under a roof drawn
/// as coarse blocks, whether they come in the view or as kept groups. (The
/// roof is far overhead, out of the picture.)
#[test]
fn a_roof_of_coarse_blocks_keeps_the_dusk_glow_off() {
    use fv_core::view::{Block, View, ViewCell, ALL_FACES, SOLID};
    let (mut r, v, _) = renderer();
    let mut sky = Sky::afternoon();
    let flat = (((sky.sun_dir[0] as f64).powi(2) + (sky.sun_dir[1] as f64).powi(2)).sqrt() * 0.1) as i64;
    sky.sun_dir[2] = -flat; // about 6° up
    r.set_sky(&sky);
    r.exposure.fixed = Some(300.0);
    let slab = |x: i32| Block { at: [x, 0, 90].map(|v| v * K as i32), size: 24 * K as u8, faces: ALL_FACES, cell: ViewCell { kind: SOLID, ..ViewCell::default() }, tint: [1.0; 3] };
    let with = |blocks: Vec<Block>| View { cells: v.cells.clone(), colours: v.colours.clone(), bodies: Vec::new(), haze: Vec::new(), blocks, ..v };
    // Brightness of the pixels the figures cover.
    let shine = |r: &mut Renderer, v: &View| {
        let (bare, px) = (draw(r, v, Vec::new()), draw(r, v, cast()));
        px.chunks(4).zip(bare.chunks(4)).filter(|(a, b)| a != b).map(|(a, _)| a[..3].iter().map(|c| *c as u64).sum::<u64>()).sum::<u64>()
    };
    // A slab off to one side and one overhead: both views are parts of a
    // larger world, and only the cover differs.
    // (One frame first: `shine` counts every pixel that changed as a
    // figure's, and a renderer's first frame can round a few differently.)
    draw(&mut r, &with(vec![slab(200)]), Vec::new());
    let open = shine(&mut r, &with(vec![slab(200)]));
    let roofed = shine(&mut r, &with(vec![slab(0)]));
    assert!(roofed * 100 < open * 98, "open {open}, roofed {roofed}");
    let bare = with(Vec::new());
    r.set_block_group(7, vec![slab(200)]);
    assert_eq!(shine(&mut r, &bare), open);
    r.set_block_group(9, vec![slab(0)]);
    assert_eq!(shine(&mut r, &bare), roofed);
    // The roof goes, and the glow is back.
    r.set_block_group(9, Vec::new());
    assert_eq!(shine(&mut r, &bare), open);
}

/// A fawn's spots lighten some of its body, not all of it, in every look.
#[test]
fn spots_show_as_spots() {
    let (mut r, v, _) = renderer();
    let deer = |marks: Vec<(Mark, [u8; 3])>| vec![Figure { marks, ..standin::quadruped(2, [12.0, 12.0, 5.0], -0.8, 0.0, Hint::Stand, DEER) }];
    for look in [FigureLook::Current, FigureLook::Pixel, FigureLook::PixelBare, FigureLook::PixelMin, FigureLook::PixelMinBig] {
        r.set_figure_look(look);
        let (none, bare, spotted) = (draw(&mut r, &v, Vec::new()), draw(&mut r, &v, deer(vec![])), draw(&mut r, &v, deer(vec![(Mark::Spots, [250, 240, 225])])));
        let count = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a != b).count();
        let (body, spots) = (count(&bare, &none), count(&spotted, &bare));
        assert!(spots * 30 > body && spots * 3 < body, "{look:?}: {spots} of {body} pixels");
    }
}

/// How many separate pieces of at least one art pixel (4 × 4 of the
/// picture's) `on` is in, on a picture `w` wide.
fn pieces(on: &[bool], w: usize) -> usize { patches(on, w).into_iter().filter(|&n| n >= 16).count() }

/// The size in pixels of each separate piece of `on`.
fn patches(on: &[bool], w: usize) -> Vec<usize> {
    let h = on.len() / w;
    let mut seen = vec![false; w * h];
    let mut pieces = Vec::new();
    for start in 0..w * h {
        if !on[start] || seen[start] { continue }
        let (mut todo, mut size) = (vec![start], 0);
        seen[start] = true;
        while let Some(i) = todo.pop() {
            size += 1;
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            for dy in -1..=1 { for dx in -1..=1 {
                let (p, q) = (x + dx, y + dy);
                if p < 0 || q < 0 || p >= w as i32 || q >= h as i32 { continue }
                let j = q as usize * w + p as usize;
                if on[j] && !seen[j] { seen[j] = true; todo.push(j) }
            } }
        }
        pieces.push(size);
    }
    pieces
}

/// A small animal's trunk (a leveret's) is one piece in the default look,
/// wherever it stands against the art pixels.
#[test]
fn a_small_animal_holds_together() {
    let (mut r, v, _) = renderer();
    for k in 0..40 {
        let at = [12.0 + k as f32 * 0.07, 12.0 - k as f32 * 0.043, 5.0];
        let f = Figure { shape: fv_draw::Shape { ears: 0, ..Default::default() }, ..standin::quadruped(2, at, -0.8, 0.0, Hint::Stand, DEER) };
        let small = Figure { size: 2.0, joints: Vec::new(), marks: Vec::new(), ..f };
        // The trunk alone: every other bone too thin to show.
        set_radii(&mut r, 2, Some((0..19).map(|i| if i < 2 { (0.2, 0.2) } else { (1e-3, 1e-3) }).collect()));
        let (bare, px) = (draw(&mut r, &v, Vec::new()), draw(&mut r, &v, vec![small]));
        // Lit pixels that changed for the brighter or redder: the body, not its shadow.
        let on: Vec<bool> = px.chunks(4).zip(bare.chunks(4)).map(|(a, b)| a[0] as i32 - a[1] as i32 > b[0] as i32 - b[1] as i32 + 12).collect();
        assert_eq!(pieces(&on, 240), 1, "at {at:?}");
    }
}

/// A songbird on the wing, black-headed: its head shows in all but the odd
/// frame of its flight (38 of these 60 lacked it before small birds were
/// drawn to fit the art pixels), and against the sky it takes no dark line.
#[test]
fn a_small_bird_in_flight_keeps_its_head_and_has_no_line() {
    let (mut r, v, _) = renderer();
    let bird = |at: [f32; 3], t: f32, marks: Vec<(Mark, [u8; 3])>| {
        let (hint, phase) = standin::flap_bound(5, t);
        let mut colours = Figure::default().colours;
        colours[fv_draw::Part::Feather as usize] = [230, 200, 40];
        vec![Figure { id: 5, plan: Plan::Bird, at, joints: Vec::new(), hint, phase, size: 1.4, colours, facing: [0.707, -0.707], marks, ..Figure::default() }]
    };
    let bare = draw(&mut r, &v, Vec::new());
    let (mut headless, mut lined) = (0, 0);
    for k in 0..60 {
        let t = k as f32 * 0.0137;
        // Over the grass.
        let px = draw(&mut r, &v, bird([10.0 + k as f32 * 0.071, 14.0 - k as f32 * 0.053, 9.0], t, vec![(Mark::Head, [16, 16, 20])]));
        let dark = px.chunks(4).zip(bare.chunks(4)).filter(|(a, b)| a != b && a[0] < 60 && a[1] < 60 && a[2] < 60).count();
        if dark < 16 { headless += 1 }
        // Against the sky: all yellow, so anything bluer than red is a line.
        let px = draw(&mut r, &v, bird([4.0 + k as f32 * 0.03, 4.0, 14.0], t, Vec::new()));
        let changed: Vec<_> = px.chunks(4).zip(bare.chunks(4)).filter(|(a, b)| a != b).map(|(a, _)| a).collect();
        assert!(changed.len() >= 48, "drawn against the sky: {} pixels", changed.len());
        lined += changed.iter().filter(|c| c[2] > c[0]).count();
    }
    assert!(headless <= 2, "no head in {headless} of 60 frames");
    assert_eq!(lined, 0);
}

/// A perched great tit is the same few art pixels wherever it stands: side
/// on, a cap two wide; facing us, a cap three wide, a dark throat between
/// white cheeks, and a yellow breast. (An art pixel is 16 of these.)
#[test]
fn a_perched_songbird_looks_the_same_wherever_it_stands() {
    let (mut r, v, _) = renderer();
    let black = [16u8, 16, 20];
    let bird = |at: [f32; 3], facing: [f32; 2]| {
        let mut colours = Figure::default().colours;
        colours[fv_draw::Part::Feather as usize] = [120, 140, 60];
        let marks = vec![(Mark::Head, black), (Mark::Throat, black), (Mark::Face, [244, 244, 240]), (Mark::Breast, [230, 208, 40]), (Mark::Wings, [108, 124, 146])];
        // (Phase 0: looking straight ahead.)
        vec![Figure { id: 5, plan: Plan::Bird, at, joints: Vec::new(), hint: Hint::Stand, phase: 0, size: 1.4, colours, facing, marks, ..Figure::default() }]
    };
    let bare = draw(&mut r, &v, Vec::new());
    for k in 0..40 {
        // Up in the open, its shadow well below it.
        let at = [10.0 + k as f32 * 0.071, 14.0 - k as f32 * 0.053, 10.0 + k as f32 * 0.037];
        for (facing, caps, cheeks, breast) in [([0.707, -0.707], 2, 1, 1), ([0.707, 0.707], 4, 2, 3)] {
            let px = draw(&mut r, &v, bird(at, facing));
            let count = |is: &dyn Fn(&[u8]) -> bool| px.chunks(4).zip(bare.chunks(4)).filter(|(a, b)| a != b && is(a)).count();
            let got = (count(&|c| c[..3].iter().all(|&v| v < 20)), count(&|c| c[2] > 150), count(&|c| c[0] > 140 && c[2] < 100));
            assert_eq!(got, (caps * 16, cheeks * 16, breast * 16), "at {at:?} facing {facing:?}");
            // Standing on the ground, none of it sinks in: its lowest row
            // shows whole, wherever the art pixels fall against its feet.
            let at = [at[0], at[1], 5.0];
            let px = draw(&mut r, &v, bird(at, facing));
            let lit = px.chunks(4).zip(bare.chunks(4)).filter(|(a, b)| a != b && a[0] > 140 && a[2] < 100 && a[0] > a[1]).count();
            assert_eq!(lit, breast * 16, "on the ground at {at:?} facing {facing:?}");
        }
    }
}

/// A deer's legs, thinner than an art pixel, don't come and go with where
/// it stands.
#[test]
fn thin_legs_show_wherever_it_stands() {
    let (mut r, v, _) = renderer();
    let bare = draw(&mut r, &v, Vec::new());
    // A roe's measured radii (spikes/wildlife `draw::radii`).
    let mut radii = vec![(1.2, 1.4), (1.4, 1.35), (0.75, 0.45), (0.42, 0.48), (0.5, 0.26), (0.18, 0.12), (0.12, 0.08)];
    for _ in 0..2 { radii.extend([(0.5, 0.28), (0.24, 0.15), (0.13, 0.12)]) }
    for _ in 0..2 { radii.extend([(0.72, 0.36), (0.3, 0.16), (0.14, 0.12)]) }
    set_radii(&mut r, 2, Some(radii));
    let loose: Vec<usize> = (0..40).map(|k| {
        let at = [10.0 + k as f32 * 0.071, 14.0 - k as f32 * 0.053, 7.0];
        let f = Figure { marks: Vec::new(), ..standin::quadruped(2, at, -0.785, 0.0, Hint::Stand, [[240; 3]; 7]) };
        let px = draw(&mut r, &v, vec![f]);
        // Lighter than the ground (its shadow is darker), from 4 cells above
        // its feet down. That top row joined up: every leg hangs from it.
        let top = (80.0 + 2.0 * (at[0] + at[1] - 2.0 * at[2] - 12.0) - 16.0) as usize;
        let on: Vec<bool> = px.chunks(4).zip(bare.chunks(4)).enumerate().map(|(i, (a, b))| i / 240 == top || i / 240 > top && a[0] > b[0].saturating_add(20)).collect();
        pieces(&on, 240) - 1
    }).collect();
    assert_eq!(loose, vec![0; 40], "a foot or a shin on its own");
}

/// A fox's black feet show as feet: through a stride and from every side
/// they never run together into one black block under it.
#[test]
fn a_foxs_black_legs_stay_apart() {
    let (mut r, v, _) = renderer();
    let bare = draw(&mut r, &v, Vec::new());
    // The fox's measured build and radii (spikes/wildlife `draw`).
    let build = standin::QuadBuild { shoulder_z: 2.8, hip_z: 2.8, half: 1.3, fore: [0.95, 1.0, 0.72], hind: [1.05, 1.1, 0.78], top_drop: 0.35, top_side: 0.34, neck: 5.5, neck_fwd: 2.8, neck_up: 0.85, head: 1.3, tail: 3.9, lie_z: 0.8 };
    let mut radii = vec![(0.8, 0.9), (0.9, 0.88), (0.55, 0.38), (0.36, 0.42), (0.42, 0.16), (0.38, 0.56), (0.56, 0.26)];
    for _ in 0..2 { radii.extend([(0.3, 0.17), (0.13, 0.1), (0.1, 0.09)]) }
    for _ in 0..2 { radii.extend([(0.45, 0.22), (0.16, 0.11), (0.1, 0.09)]) }
    set_radii(&mut r, 2, Some(radii));
    let shape = fv_draw::Shape { tail: 190, ears: 190, bushy_tail: true, ..Default::default() };
    let mut most = 0;
    for k in 0..16 { for p in 0..10 {
        let (a, phase, at) = (k as f32 * std::f32::consts::TAU / 16.0, p as f32 / 10.0, [12.0 + 0.07 * p as f32, 12.0, 8.0]);
        let mut colours = Figure::default().colours;
        colours[fv_draw::Part::Fur as usize] = [200, 98, 30];
        colours[fv_draw::Part::Horn as usize] = [34, 28, 26];
        let joints = standin::pose_built(Plan::Quadruped, at, a, 7.0, Hint::Walk, phase, &shape, &build, &|_, _| at[2]);
        let f = Figure { id: 2, plan: Plan::Quadruped, at, joints, hint: Hint::Walk, size: 7.0, colours, facing: [a.cos(), a.sin()], marks: vec![(Mark::Legs, [28, 24, 22])], shape, ..Figure::default() };
        let px = draw(&mut r, &v, vec![f]);
        let black: Vec<bool> = px.chunks(4).zip(bare.chunks(4)).map(|(a, b)| a != b && a[..3].iter().all(|&c| c < 40)).collect();
        most = most.max(patches(&black, 240).into_iter().max().unwrap_or(0) / 16);
    } }
    assert!(most <= 5, "a black block of {most} art pixels");
}

/// A grown roe's measured build and radii (spikes/wildlife `draw`).
fn roe() -> (standin::QuadBuild, Vec<(f32, f32)>) {
    let limbs = |mut v: Vec<(f32, f32)>, fore: [(f32, f32); 3], hind: [(f32, f32); 3]| { for _ in 0..2 { v.extend(fore) } for _ in 0..2 { v.extend(hind) } v };
    let build = standin::QuadBuild { shoulder_z: 5.55, hip_z: 5.75, half: 2.05, fore: [1.45, 1.85, 1.7], hind: [1.9, 2.2, 1.9], top_drop: 0.5, top_side: 0.5, neck: 11.0, neck_fwd: 2.3, neck_up: 0.95, head: 1.9, tail: 0.25, lie_z: 1.45 };
    let radii = limbs(vec![(1.2, 1.4), (1.4, 1.35), (0.75, 0.45), (0.42, 0.48), (0.5, 0.26), (0.18, 0.12), (0.12, 0.08)], [(0.5, 0.28), (0.24, 0.15), (0.13, 0.12)], [(0.72, 0.36), (0.3, 0.16), (0.14, 0.12)]);
    (build, radii)
}

/// A grown fox's measured build.
const FOX_BUILD: standin::QuadBuild = standin::QuadBuild { shoulder_z: 2.8, hip_z: 2.8, half: 1.3, fore: [0.95, 1.0, 0.72], hind: [1.05, 1.1, 0.78], top_drop: 0.35, top_side: 0.34, neck: 5.5, neck_fwd: 2.8, neck_up: 0.85, head: 1.3, tail: 3.9, lie_z: 0.8 };

/// A fox cub's and a roe kid's head and tail stay on: each is one piece
/// standing, walking and trotting, wherever it is.
#[test]
fn young_animals_hold_together() {
    let (mut r, v, _) = renderer();
    let bare = draw(&mut r, &v, Vec::new());
    let mut worst = Vec::new();
    // The species' measured builds and radii (spikes/wildlife `draw`), from
    // about newborn size up.
    let fox = FOX_BUILD;
    let limbs = |mut v: Vec<(f32, f32)>, fore: [(f32, f32); 3], hind: [(f32, f32); 3]| { for _ in 0..2 { v.extend(fore) } for _ in 0..2 { v.extend(hind) } v };
    let fox_r = limbs(vec![(0.8, 0.9), (0.9, 0.88), (0.55, 0.38), (0.36, 0.42), (0.42, 0.16), (0.38, 0.56), (0.56, 0.26)], [(0.3, 0.17), (0.13, 0.1), (0.1, 0.09)], [(0.45, 0.22), (0.16, 0.11), (0.1, 0.09)]);
    let (roe, roe_r) = roe();
    let fox_s = fv_draw::Shape { tail: 190, ears: 0, bushy_tail: true, ..Default::default() };
    let roe_s = fv_draw::Shape { tail: 8, ears: 0, ..Default::default() };
    for (name, build, radii, shape, grown, k) in [0.3, 0.45, 0.72, 1.0].into_iter().flat_map(|k| [("fox", fox, &fox_r, fox_s, 6.8, k), ("roe", roe, &roe_r, roe_s, 11.5, k)]) {
        set_radii(&mut r, 2, Some(radii.iter().map(|&(a, b)| (a * k, b * k)).collect()));
        let (mut apart, mut n) = (0, 0);
        for hint in [Hint::Stand, Hint::Walk, Hint::Run] { for turn in 0..8 { for p in 0..5 {
            let a = turn as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_4;
            // (Up clear of the grass; a colour nothing else has.)
            let at = [12.0 + 0.171 * p as f32, 12.0 - 0.093 * p as f32, 9.0];
            let joints = standin::pose_built(Plan::Quadruped, at, a, grown * k, hint, p as f32 / 5.0, &shape, &build.scaled(k), &|_, _| at[2]);
            let f = Figure { id: 2, plan: Plan::Quadruped, at, joints, hint, size: grown * k, colours: [[240, 30, 240]; 7], marks: vec![(Mark::Throat, [240, 30, 240])], facing: [a.cos(), a.sin()], shape, ..Figure::default() };
            let px = draw(&mut r, &v, vec![f]);
            // (Its black nose, coming toward us, is part of it.)
            let on: Vec<bool> = px.chunks(4).zip(bare.chunks(4)).map(|(c, b)| c[0] > c[1].saturating_add(25) && c[2] > c[1].saturating_add(25) || c != b && c[..3].iter().all(|&v| v < 32)).collect();
            if pieces(&on, 240) != 1 { apart += 1 }
            n += 1;
        } } }
        worst.push((name, k, apart, n));
    }
    assert!(worst.iter().all(|w| w.2 == 0), "came apart (of how many): {worst:?}");
}

/// A moment is drawn the same jumped to as played to, held poses, wingbeats
/// and all: the browser scrubs, and the showcase seeks.
#[test]
fn a_moment_looks_the_same_jumped_to_as_played_to() {
    let (mut r, mut v, _) = renderer();
    let start = v.tick;
    let hare_s = fv_draw::Shape { tail: 50, ears: 230, neck: 70, ..Default::default() };
    let fox_s = fv_draw::Shape { tail: 190, ears: 190, bushy_tail: true, ..Default::default() };
    let fox_m = vec![(Mark::Legs, [30, 26, 26]), (Mark::TailTip, [240, 238, 230])];
    let k = std::f32::consts::FRAC_1_SQRT_2;
    let mut draw_at = |r: &mut Renderer, n: u64| {
        let t = n as f32 * 0.05;
        let run = |id, y: f32, speed: f32, hint, size, shape: fv_draw::Shape, marks: &Vec<_>| {
            let at = [6.0 + speed * t * k, y - speed * t * k, 5.0];
            let (g, p) = standin::gait_shaped(Plan::Quadruped, size, hint, &shape);
            let phase = (speed * t / (g * p)).fract();
            let joints = standin::pose_shaped(Plan::Quadruped, at, -std::f32::consts::FRAC_PI_4, size, hint, phase, &shape, &|_, _| 5.0);
            Figure { id, plan: Plan::Quadruped, at, joints, hint, phase: (phase * 256.0) as u8, size, colours: [[150, 100, 60]; 7], facing: [k, -k], shape, marks: marks.clone(), ..Figure::default() }
        };
        let bird = Figure { id: 5, plan: Plan::Bird, at: [8.0 + 4.0 * t, 12.0, 11.0], hint: Hint::Fly, size: 1.4, colours: [[120, 140, 60]; 7], facing: [k, -k], ..Figure::default() };
        v.tick = start + n;
        draw(r, &v, vec![run(1, 16.0, 9.0, Hint::Flee, 5.8, hare_s, &vec![]), run(2, 20.0, 6.0, Hint::Run, 6.8, fox_s, &fox_m), bird])
    };
    let played: Vec<Vec<u8>> = (0..14).map(|n| draw_at(&mut r, n)).collect();
    assert!((1..14).any(|n| played[n] != played[0]));
    for n in [13, 4, 9, 0] {
        assert!(draw_at(&mut r, n) == played[n as usize], "tick {n}, jumped to");
    }
}

/// A small fox's food shows at its muzzle from every side but behind, at
/// least two art pixels of it, and more of it as more.
#[test]
fn food_in_a_foxs_mouth_shows() {
    let (mut r, v, _) = renderer();
    let shape = fv_draw::Shape { tail: 190, ears: 0, bushy_tail: true, ..Default::default() };
    for turn in 0..8 {
        let a = turn as f32 * std::f32::consts::FRAC_PI_4;
        let at = [12.0, 12.0, 5.0];
        let mut look = |size: f32| {
            let joints = standin::pose_shaped(Plan::Quadruped, at, a, 6.8, Hint::Walk, 0.3, &shape, &|_, _| at[2]);
            let food = (size > 0.0).then_some(fv_draw::Held { size, colour: [30, 60, 240], shape: fv_draw::HeldShape::Lump });
            let f = Figure { id: 1, plan: Plan::Quadruped, at, joints, hint: Hint::Walk, phase: 76, size: 6.8, colours: [[190, 100, 40]; 7], facing: [a.cos(), a.sin()], shape, marks: vec![(Mark::Legs, [30, 26, 26])], held: [food, None], ..Figure::default() };
            draw(&mut r, &v, vec![f])
        };
        let none = look(0.0);
        let mut shows = |size: f32| look(size).chunks(4).zip(none.chunks(4)).filter(|(a, b)| a != b).count() / 16;
        let (some, most) = (shows(0.6), shows(1.6));
        // (Facing 225 degrees it goes straight away from us, a picture.)
        if turn == 5 { assert_eq!((some, most), (0, 0)) } else { assert!(some >= 2 && most > some, "turn {turn}: {some} and {most} art pixels") }
    }
}

/// Coming toward us, an animal has a head to see: wider than, or of other
/// colours than, the trunk in line behind it, and it goes up and down with
/// its stride. A person has a face, hair over skin, at every step.
#[test]
fn heads_show_coming_toward_us() {
    let (mut r, v, _) = renderer();
    let bare = draw(&mut r, &v, vec![]);
    let magenta = |c: &[u8]| c[0] > c[1].saturating_add(25) && c[2] > c[1].saturating_add(25);
    let k = std::f32::consts::FRAC_1_SQRT_2;
    let hare = standin::QuadBuild { shoulder_z: 1.95, hip_z: 2.35, half: 1.35, fore: [0.6, 0.75, 0.45], hind: [0.95, 1.15, 1.2], top_drop: 0.3, top_side: 0.32, neck: 2.2, neck_fwd: 2.4, neck_up: 0.9, head: 1.0, tail: 0.55, lie_z: 0.65 };
    for (name, build, size, shape) in [("roe", roe().0, 11.5, fv_draw::Shape { tail: 8, ears: 130, ..Default::default() }), ("fox", FOX_BUILD, 6.8, fv_draw::Shape { tail: 190, ears: 190, bushy_tail: true, ..Default::default() }), ("hare", hare, 5.8, fv_draw::Shape { tail: 50, ears: 230, neck: 70, ..Default::default() })] {
        // Its head moves more than the body carries it: against the same body
        // drawn as if it stood. (At one place or another the pixels may round a
        // nod away: as it goes along, it nods.)
        let mut nods = 0;
        for place in 0..5 {
            let mut apart = Vec::new();
            for phase in (0..256).step_by(16) {
                let at = [12.0 + 0.2 * place as f32, 12.0 + 0.2 * place as f32, 9.0];
                let joints = standin::pose_built(Plan::Quadruped, at, std::f32::consts::FRAC_PI_4, size, Hint::Walk, phase as f32 / 256.0, &shape, &build, &|_, _| at[2]);
                let mut row = |hint| {
                    let f = Figure { id: 2, plan: Plan::Quadruped, at, joints: joints.clone(), hint, phase: phase as u8, size, colours: [[240, 30, 240]; 7], marks: vec![(Mark::Legs, [240, 30, 240])], facing: [k, k], shape, ..Figure::default() };
                    let px = draw(&mut r, &v, vec![f]);
                    // The one black thing on it with fur on both sides: its nose.
                    let is = |x: usize, y: usize| { let c = &px[(y * 240 + x) * 4..]; (magenta(c) || c[..3].iter().all(|&b| b > 120), c[..3].iter().all(|&b| b < 32) && c[..3] != bare[(y * 240 + x) * 4..][..3]) };
                    let nose = (0..160).rev().find(|&y| (8..232).any(|x| is(x, y).1 && (1..=8).any(|d| is(x - d, y).0) && (1..=8).any(|d| is(x + d, y).0)));
                    let nose = nose.unwrap_or_else(|| panic!("{name}, phase {phase}: no nose"));
                    // (A hare's ears are what moves: from their tips.)
                    if name == "hare" { (0..160).find(|&y| (8..232).any(|x| is(x, y).1)).unwrap() } else { nose }
                };
                apart.push(row(Hint::Walk) as i32 - row(Hint::Stand) as i32);
            }
            nods += (apart.iter().max() > apart.iter().min()) as u32;
        }
        assert!(nods >= 3, "{name}: its head goes up and down at {nods} places of 5");
    }
    let mut colours = [[60, 70, 200]; 7];
    (colours[fv_draw::Part::Skin as usize], colours[fv_draw::Part::Hair as usize]) = ([240, 30, 240], [20, 200, 20]);
    for (size, deg) in [(17.0, 0.0), (17.0, 40.0), (17.0, -40.0), (11.0, 0.0), (11.0, 40.0)] { for phase in (0..256).step_by(32) {
        let a = std::f32::consts::FRAC_PI_4 + f32::to_radians(deg);
        let f = Figure { id: 1, at: [12.0, 12.0, 5.0], hint: Hint::Walk, phase: phase as u8, size, colours, facing: [a.cos(), a.sin()], ..Figure::default() };
        let px = draw(&mut r, &v, vec![f]);
        // (In its topmost rows, clear of its hands.)
        let top = (0..160).find(|&y| (0..240).any(|x| px[(y * 240 + x) * 4..][..3] != bare[(y * 240 + x) * 4..][..3])).unwrap();
        let face = px[top * 960..(top + 12) * 960].chunks(4).filter(|c| magenta(c)).count() / 16;
        assert!(face >= 2, "size {size}, {deg} degrees, phase {phase}: {face} art pixels of face");
    } }
}

/// Turning on the spot through a full circle, a degree at a time, an animal's
/// head never changes by more than a few art pixels at once: no part of it
/// is swapped for another drawing. (The limit is our own choice.)
#[test]
fn a_head_turns_smoothly_all_the_way_round() {
    let (mut r, v, _) = renderer();
    let hare = standin::QuadBuild { shoulder_z: 1.95, hip_z: 2.35, half: 1.35, fore: [0.6, 0.75, 0.45], hind: [0.95, 1.15, 1.2], top_drop: 0.3, top_side: 0.32, neck: 2.2, neck_fwd: 2.4, neck_up: 0.9, head: 1.0, tail: 0.55, lie_z: 0.65 };
    for (name, build, size, shape) in [("roe", roe().0, 11.5, fv_draw::Shape { tail: 8, ears: 130, ..Default::default() }), ("fox", FOX_BUILD, 6.8, fv_draw::Shape { tail: 190, ears: 190, bushy_tail: true, ..Default::default() }), ("hare", hare, 5.8, fv_draw::Shape { tail: 50, ears: 230, neck: 70, ..Default::default() })] {
        // Its head in a colour of its own, light parts and dark.
        let pink = [240, 30, 240];
        let marks: Vec<_> = [Mark::Head, Mark::EarTips, Mark::Throat].map(|m| (m, pink)).into();
        let mut last: Option<Vec<i32>> = None;
        let mut steps: Vec<(usize, i32)> = Vec::new();
        for deg in 0..=360 {
            let a = std::f32::consts::FRAC_PI_4 + f32::to_radians(deg as f32);
            let at = [12.0, 12.0, 9.0];
            let joints = standin::pose_built(Plan::Quadruped, at, a, size, Hint::Stand, 0.0, &shape, &build, &|_, _| at[2]);
            let f = Figure { id: 2, plan: Plan::Quadruped, at, joints, hint: Hint::Stand, size, colours: [[30, 60, 30]; 7], marks: marks.clone(), facing: [a.cos(), a.sin()], shape, ..Figure::default() };
            let px = draw(&mut r, &v, vec![f]);
            // Each art pixel: how light a part of its head is there, or 0.
            let head: Vec<i32> = (0..40).flat_map(|y| (0..60).map(move |x| ((y * 4 + 2) * 240 + x * 4 + 2) * 4)).map(|i| if px[i] > px[i + 1].saturating_add(25) && px[i + 2] > px[i + 1].saturating_add(25) { px[i] as i32 } else { 0 }).collect();
            if let Some(old) = &last {
                let is = |p: &[i32], x: i32, y: i32| if (0..60).contains(&x) && (0..40).contains(&y) { p[(y * 60 + x) as usize] } else { 0 };
                // (The whole of it an art pixel over, as it goes round, is no change.)
                let apart = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))).map(|(dx, dy)| (0..2_400).filter(|i| { let (x, y) = (i % 60, i / 60); (is(&head, x, y) - is(old, x + dx, y + dy)).abs() > 60 }).count()).min().unwrap();
                steps.push((apart, deg));
            }
            last = Some(head);
        }
        steps.sort_by(|a, b| b.cmp(a));
        // (With one drawing of it swapped for another at a certain angle: a
        // roe's 15, a hare's 7. A roe's head is some 20 of them.)
        assert!(steps[0].0 <= 5, "{name}: art pixels of its head that change, and at which degree: {:?}", &steps[..4]);
    }
}

/// A tit with its wings open, in bright colours: which of 16 ways it heads,
/// which of 8 points of its wingbeat, and level or upright as it lands.
fn tit_on_the_wing(at: [f32; 3], turn: i32, wing: i32, upright: bool) -> Figure {
    use fv_draw::bird as B;
    let marks = vec![(Mark::Head, [240, 20, 20]), (Mark::Face, [20, 240, 20]), (Mark::Breast, [240, 230, 20]), (Mark::Back, [40, 40, 40]), (Mark::Throat, [240, 20, 20]), (Mark::Wings, [30, 40, 250])];
    let (a, flap) = (turn as f32 * std::f32::consts::FRAC_PI_8, wing as f32 * std::f32::consts::FRAC_PI_4);
    let fl = [a.cos(), a.sin()];
    let put = |f: f32, l: f32, u: f32| [at[0] + fl[0] * f - fl[1] * l, at[1] + fl[1] * f + fl[0] * l, at[2] + u];
    let mut j = vec![at; B::COUNT];
    let head = if upright { 0.5 } else { 0.08 };
    for (k, p) in [(B::BODY, put(0.0, 0.0, 0.0)), (B::NECK, put(0.33, 0.0, 0.05)), (B::HEAD, put(0.5, 0.0, head)), (B::BEAK, put(0.75, 0.0, head)), (B::TAIL, put(-0.7, 0.0, 0.0))] { j[k] = p }
    let up = (0.9 * flap.sin()).sin();
    for (w, side) in [(B::L_WING, 1.0), (B::R_WING, -1.0)] { for (n, out) in [0.15f32, 0.6, 1.15].into_iter().enumerate() { j[w[n]] = put(-0.05 * n as f32, side * out * (1.0 - up * up).sqrt(), 0.07 + out * up) } }
    for (l, side) in [(B::L_LEG, 0.1), (B::R_LEG, -0.1)] { j[l[0]] = put(-0.1, side, -0.2); j[l[1]] = put(-0.3, side, -0.3) }
    Figure { id: 1, plan: Plan::Bird, at, joints: j, hint: if upright { Hint::Stand } else { Hint::Fly }, size: 1.4, facing: fl, marks, ..Figure::default() }
}

/// In a tree, 3 m up, it stays behind the leaves in front of it, cap and
/// all: where a clump of them is drawn, the bird changes nothing.
#[test]
fn a_flying_tit_stays_behind_leaves_in_front_of_it() {
    use fv_core::substance::LEAVES;
    let up = 35;
    let scene = |clump: Option<(usize, usize)>| {
        let t = fv_core::units::celsius(15);
        let mut w = fv_core::world::World::new(24 * K, 24 * K, 48 * K, 3, t);
        let subs = w.subs.clone();
        let (soil, leaf) = (Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(LEAVES, 1000, 400, t, &subs));
        for y in 0..24 * K { for x in 0..24 * K { for z in 0..5 * K { w.set(x, y, z, soil) } } }
        let mut put = |x: usize, y: usize, z: usize| for i in 0..K { for j in 0..K { for k in 0..K { w.set(x * K + i, y * K + j, z * K + k, leaf) } } };
        // (`d` cells toward the camera each way, `side` across the view, 2
        // its middle. With or without, one is
        // under the bird, which is not the ground.)
        if let Some((d, side)) = clump {
            for (x, y, z) in [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1), (1, 1, 1)] { put(10 + side + d + x, 14 - side + d + y, up + d + z) }
        }
        put(12, 12, up - 3);
        // (Before a tick: hanging on nothing, they would fall. So the light is
        // given.)
        let mut v = Viewer::new().view_sim(&Sim::new(w, Sky::afternoon()));
        for c in &mut v.cells { c.light = [15.0; 3] }
        v
    };
    let (mut r, _, _) = renderer();
    let cam = camera([12, 12, up as i32], 2);
    let mut shot = |v: &fv_core::view::View, f: Vec<Figure>| { r.set_living(Living { figures: f.into_iter().map(in_cells).collect(), ..Living::default() }); r.render(v, &cam) };
    let bare = scene(None);
    let empty = shot(&bare, vec![]);
    // (In front of its body, and of its head or a wing to either side.)
    for (d, side) in [(2, 2), (3, 2), (4, 2), (5, 2), (3, 0), (4, 1), (3, 4), (4, 3)] {
        let view = scene(Some((d, side)));
        let leaves = shot(&view, vec![]);
        // (Their green where there was sky, not the line round them, nor the
        // leaf under the bird, which has its shadow.)
        let leaf = |i: usize| empty[i + 2] > 100 && leaves[i + 1] > leaves[i] && leaves[i + 1] > leaves[i + 2];
        assert!((0..leaves.len()).step_by(4).filter(|&i| leaf(i)).count() >= 25, "too few leaves to tell by");
        for turn in 0..16 { for wing in 0..8 { for upright in [false, true] {
            let bird = tit_on_the_wing([12.5, 12.5, up as f32 + 0.5], turn, wing, upright);
            let with = shot(&view, vec![bird]);
            let through = (0..with.len()).step_by(4).filter(|&i| leaf(i) && with[i..i + 3] != leaves[i..i + 3]).count();
            assert_eq!(through, 0, "turn {turn}, wings {wing}, upright {upright}, leaves {d} in front, {side} across: it shows through");
        } } }
    }
}

/// A tit is told by its black cap, pale cheek and yellow breast: they show
/// whichever way it flies and wherever its wings are, and as it leaves the
/// ground and lands; and its wings show too, held out level included.
#[test]
fn a_flying_tits_colours_and_wings_show_throughout() {
    let (mut r, v, _) = renderer();
    let (mut soil, bare, _) = renderer_on(false);
    for turn in 0..16 { for wing in 0..8 { for upright in [false, true] {
        let f = tit_on_the_wing([12.0 + 0.13 * wing as f32, 12.0, 8.0], turn, wing, upright);
        let fl = f.facing;
        let px = draw(&mut r, &v, vec![f.clone()]);
        let shows = |is: fn([i32; 3]) -> bool| px.chunks(4).filter(|p| is([p[0] as i32, p[1] as i32, p[2] as i32])).count();
        let who = format!("turn {turn}, wings {wing}, upright {upright}");
        // Coming in to land, no wing is half hidden by the ground it dips to,
        // nor its cap or cheek.
        for down in if upright { vec![] } else { vec![2.3, 2.7] } {
            let mut low = f.clone();
            low.at[2] -= down;
            for p in &mut low.joints { p[2] -= down }
            let px = draw(&mut soil, &bare, vec![low]);
            let wing = px.chunks(4).filter(|p| p[2] > 80 && p[2] as i32 > p[0] as i32 + 50 && p[2] as i32 > p[1] as i32 + 50).count();
            assert_eq!(wing % 16, 0, "{who}: a wing cut by the ground");
            let face = px.chunks(4).filter(|p| p[1] > 120 && p[0] < 90 && p[2] < 90 || p[0] > 90 && p[1] < 50 && p[2] < 50).count();
            assert_eq!(face % 16, 0, "{who}, {down} lower: its face cut by the ground");
        }
        assert!(shows(|c| c[0] > 90 && c[1] < 50 && c[2] < 50) >= 16, "{who}: no cap");
        assert!(shows(|c| c[2] > 80 && c[2] > c[0] + 50 && c[2] > c[1] + 50) >= 16, "{who}: no wings or tail");
        // Straight at us or away, neither wing shows more than the other.
        if !upright && turn % 8 == 2 {
            let (mut least, mut most, mut head) = (240, 0, (0, 0));
            for (i, p) in px.chunks(4).enumerate() {
                let (x, c) = (i % 240, [p[0] as i32, p[1] as i32, p[2] as i32]);
                if c[2] > 80 && c[2] > c[0] + 50 && c[2] > c[1] + 50 { least = least.min(x); most = most.max(x) }
                if c[0] > 90 && c[1] < 50 && c[2] < 50 { head = (head.0 + 2 * x, head.1 + 1) }
            }
            let middle = head.0 / head.1;
            assert!((least + most).abs_diff(middle) <= 4, "{who}: wings from {least} to {most} about {}", middle / 2);
        }
        // (From behind, its cheeks and breast are hidden.)
        if fl[0] + fl[1] > -0.8 { assert!(shows(|c| c[0] > 90 && c[1] > 80 && c[2] < 70) + shows(|c| c[1] > 120 && c[0] < 90 && c[2] < 90) >= 16, "{who}: no cheek or breast") }
    } } }
}

/// What tells a flying bird from a hopping one: its shadow on the ground
/// under it, apart from it, as wide as the bird and fainter the higher it is.
#[test]
fn a_small_bird_in_flight_has_a_shadow_that_shows() {
    let (mut r, v, _) = renderer();
    let none = draw(&mut r, &v, vec![]);
    let mut shadow = |up: f32| {
        let f = Figure { id: 1, plan: Plan::Bird, at: [12.0, 12.0, 5.0 + up], hint: Hint::Fly, size: 1.4, facing: [0.7071, -0.7071], ..Figure::default() };
        let px = draw(&mut r, &v, vec![f]);
        // Ground a good deal darker than bare, and no other colour (the
        // bird's own pixels change the balance of the three).
        let dark: Vec<f32> = px.chunks(4).zip(none.chunks(4)).filter_map(|(a, b)| {
            let k = [0, 1, 2].map(|i| a[i] as f32 / b[i].max(1) as f32);
            (k[0] < 0.93 && k.iter().all(|x| (x - k[0]).abs() < 0.06)).then_some(k[0])
        }).collect();
        (dark.len() / 4, dark.iter().sum::<f32>() / dark.len().max(1) as f32)
    };
    let (low, high) = (shadow(3.0), shadow(9.0));
    assert!(low.0 >= 3 && low.1 < 0.82, "{low:?}");
    assert!(high.1 > low.1 + 0.01, "{low:?} {high:?}");
}

/// Over the body's own cells a dead animal's picture sinks away: little by
/// little, and at the last it is next to nothing, so where it ends doesn't show.
#[test]
fn a_dead_animals_picture_sinks_into_its_body() {
    let (mut r, v, _) = renderer();
    let fur = [138, 98, 62];
    let look = |r: &mut Renderer, dead: Option<u8>| {
        let f = |dead| Figure { id: 1, plan: Plan::Quadruped, at: [12.0, 12.0, 5.0], hint: Hint::Rest, size: 13.0, colours: [fur; 7], facing: [0.7071, -0.7071], dead, over_its_body: true, marks: vec![(Mark::Rump, [235, 230, 220])], ..Figure::default() };
        draw(r, &v, dead.map(f).into_iter().collect())
    };
    let none = look(&mut r, None);
    // The mean difference of colour over the picture's own box (of 255).
    let whole = look(&mut r, Some(1));
    let on: Vec<usize> = whole.chunks(4).zip(none.chunks(4)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
    let off = |a: &[u8], b: &[u8]| on.iter().map(|&i| (0..3).map(|k| a[4 * i + k].abs_diff(b[4 * i + k]) as f32).sum::<f32>() / 3.0).sum::<f32>() / on.len() as f32;
    let frames: Vec<Vec<u8>> = (1..=254).step_by(11).chain([254]).map(|d| look(&mut r, Some(d))).collect();
    let steps: Vec<f32> = frames.windows(2).map(|p| off(&p[1], &p[0])).collect();
    let (first, last) = (off(&whole, &none), off(frames.last().unwrap(), &none));
    assert!(first > 15.0 && last < 0.05 * first, "whole {first}, at the last {last}");
    assert!(steps.iter().all(|&s| s < 0.2 * first), "{first}: {steps:?}");
}

/// A small fawn's spots stay spots from every side, walking and running:
/// single art pixels, nearly always two of them or more, every one on its body.
#[test]
fn a_small_fawns_spots_stay_apart() {
    let (mut r, v, _) = renderer();
    let (mut few, mut all) = (0, 0);
    let shape = fv_draw::Shape { tail: 8, ears: 160, ..Default::default() };
    // The stand-in's plump body, then the roe's measured one (as in
    // `young_animals_hold_together`), at three ages.
    for (size, measured) in [(4.6, false), (6.0, false), (7.5, false), (4.6, true), (6.0, true), (7.5, true)] {
        let (build, radii) = roe();
        let k = size / 11.5;
        set_radii(&mut r, 1, measured.then(|| radii.iter().map(|&(a, b)| (a * k, b * k)).collect()));
        for hint in [Hint::Stand, Hint::Walk, Hint::Run, Hint::Flee] { for turn in 0..16 { for p in 0..4 {
        let a = turn as f32 * std::f32::consts::FRAC_PI_8;
        // (Toward and away it is a picture, with none.)
        if (a - std::f32::consts::FRAC_PI_4).sin().abs() < 0.5 { continue }
        let at = [12.0 + 0.3 * p as f32, 12.0, 9.0];
        let phase = p as f32 / 4.0;
        let fawn = |spots: [u8; 3]| {
            let joints = if measured { standin::pose_built(Plan::Quadruped, at, a, size, hint, phase, &shape, &build.scaled(k), &|_, _| at[2]) } else { standin::pose_shaped(Plan::Quadruped, at, a, size, hint, phase, &shape, &|_, _| at[2]) };
            Figure { id: 1, plan: Plan::Quadruped, at, joints, hint, phase: (phase * 256.0) as u8, size, colours: [[30, 60, 200]; 7], facing: [a.cos(), a.sin()], shape, marks: vec![(Mark::Rump, [30, 60, 200]), (Mark::Spots, spots)], ..Figure::default() }
        };
        let (plain, spotted) = (draw(&mut r, &v, vec![fawn([30, 60, 200])]), draw(&mut r, &v, vec![fawn([240, 30, 30])]));
        // What the spots changed: all of it must have been body.
        let on: Vec<bool> = spotted.chunks(4).zip(plain.chunks(4)).map(|(s, p)| s != p && s[0] > 90 && s[0] > s[2]).collect();
        let off = on.iter().zip(plain.chunks(4)).filter(|(o, c)| **o && c[2] <= c[0]).count();
        assert_eq!(off, 0, "size {size} (measured: {measured}) {hint:?} turn {turn} phase {p}: spots off its body");
        let n = on.iter().filter(|o| **o).count();
        // (A newborn bolting at a slant shows one for half its stride.)
        let least = if size < 5.0 && hint == Hint::Flee { 1 } else { 2 };
        all += 1;
        few += (pieces(&on, 240) < least) as usize;
        assert!(pieces(&on, 240) >= 1 && n == pieces(&on, 240) * 16, "size {size} (measured: {measured}) {hint:?} turn {turn} phase {p}: {n} pixels in {} spots", pieces(&on, 240));
    } } } }
    // (Moving smoothly, not on the grid, one of two is now and then lost.)
    assert!(few * 40 < all, "a lone spot in {few} of {all}");
}

/// Something standing a cell in front of a small fawn hides its spots with
/// the rest of it: a tree trunk, or its mother.
#[test]
fn a_small_fawns_spots_do_not_show_through_things() {
    let shape = fv_draw::Shape { tail: 8, ears: 160, ..Default::default() };
    // Standing, and at four moments of a bound.
    for (turn, hint, phase) in (0..5).flat_map(|t| [(t, Hint::Stand, 0.0), (t, Hint::Flee, 0.0), (t, Hint::Flee, 0.25), (t, Hint::Flee, 0.5), (t, Hint::Flee, 0.75)]) {
        let (mut r, mut v, _) = renderer();
        let a = -std::f32::consts::FRAC_PI_4 + (turn as f32 - 2.0) * 0.4;
        let at = [10.5, 10.5, 5.0];
        let joints = standin::pose_shaped(Plan::Quadruped, at, a, 6.0, hint, phase, &shape, &|_, _| at[2]);
        let fawn = Figure { id: 1, plan: Plan::Quadruped, at, joints, hint, phase: (phase * 256.0) as u8, size: 6.0, colours: [[30, 60, 200]; 7], facing: [a.cos(), a.sin()], shape, marks: vec![(Mark::Spots, [240, 30, 30]), (Mark::Rump, [30, 60, 200])], ..Figure::default() };
        let red = |px: Vec<u8>| px.chunks(4).filter(|c| c[0] > 100 && c[0] as u32 > 2 * c[1] as u32 && c[0] > c[2]).count();
        assert!(red(draw(&mut r, &v, vec![fawn.clone()])) >= 16, "turn {turn} {hint:?} {phase}: a spot to hide");
        // A wall a cell thick, a cell clear of its near side.
        let (nx, ny) = (v.nx, v.ny);
        let like = v.cells[(3 * K * ny + 20 * K) * nx + 20 * K];
        let c = |i: usize| (i / K) as f32 + 0.5;
        let side = [-(a.sin()), a.cos()];
        let side = if side[0] + side[1] < 0.0 { [-side[0], -side[1]] } else { side };
        for z in 5 * K..14 * K { for y in 0..ny { for x in 0..nx {
            let off = (c(x) - at[0]) * side[0] + (c(y) - at[1]) * side[1];
            if (2.2..3.3).contains(&off) { v.cells[(z * ny + y) * nx + x] = like }
        } } }
        assert_eq!(red(draw(&mut r, &v, vec![fawn])), 0, "turn {turn} {hint:?} {phase}: spots through a wall");
    }
}

/// A pixel back to the light the shaders gave it, before the tone curve:
/// sRGB decoded, then shader.wgsl's `tonemap` undone.
fn untoned(p: &[u8]) -> [f32; 3] {
    let tone = |c: f32| { let x = c * 0.9; ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0) };
    std::array::from_fn(|k| {
        let s = p[k] as f32 / 255.0;
        let y = if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) };
        let (mut lo, mut hi) = (0.0f32, 20.0f32);
        for _ in 0..40 { let m = 0.5 * (lo + hi); if tone(m) < y { lo = m } else { hi = m } }
        0.5 * (lo + hi)
    })
}

/// A colour's hue (degrees, 0 red, 30 orange, 60 yellow) and saturation (0 grey … 1).
fn hue_sat(c: [f32; 3]) -> (f32, f32) {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    if hi <= 0.0 || hi == lo { return (0.0, 0.0) }
    let d = hi - lo;
    let h = if hi == c[0] { 60.0 * ((c[1] - c[2]) / d) } else if hi == c[1] { 60.0 * ((c[2] - c[0]) / d + 2.0) } else { 60.0 * ((c[0] - c[1]) / d + 4.0) };
    ((h + 360.0) % 360.0, d / hi)
}

/// Dusk, the sun 8.5° up (fv-figure-lab's `dusk`), at a fixed exposure.
/// Each pixel the figures cover, drawn under open sky and under a roof far
/// overhead (which keeps the low sky's glow off), as 8-bit sRGB, open
/// first; and the low sky's colour (before the tone curve).
fn dusk_rim(figures: Vec<Figure>) -> (Vec<([u8; 3], [u8; 3])>, [f32; 3]) {
    use fv_core::view::{Block, View, ViewCell, ALL_FACES, SOLID};
    let (mut r, v, _) = renderer();
    let unit = |d: [f64; 3]| { let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(); d.map(|c| (c / n * 65536.0) as i64) };
    r.set_sky(&Sky { sun_w_m2: 220, sun_dir: unit([0.35, -0.95, -0.15]), sky_w_m2: 25, ..Sky::NIGHT });
    r.exposure.fixed = Some(300.0);
    let slab = |x: i32| Block { at: [x, 0, 90].map(|v| v * K as i32), size: 24 * K as u8, faces: ALL_FACES, cell: ViewCell { kind: SOLID, ..ViewCell::default() }, tint: [1.0; 3] };
    let v = View { bodies: Vec::new(), haze: Vec::new(), blocks: Vec::new(), ..v };
    r.set_block_group(7, vec![slab(200)]);
    let bare = draw(&mut r, &v, Vec::new());
    let lit = draw(&mut r, &v, figures.clone());
    let low_sky = r.stats.low_sky;
    r.set_block_group(9, vec![slab(0)]);
    let dark = draw(&mut r, &v, figures);
    let px = (0..bare.len() / 4).filter(|&i| bare[i * 4..i * 4 + 3] != lit[i * 4..i * 4 + 3])
        .map(|i| (std::array::from_fn(|k| lit[i * 4 + k]), std::array::from_fn(|k| dark[i * 4 + k]))).collect();
    (px, low_sky)
}

/// At dusk the outer edge of a figure's back takes the low sky's own warm
/// colour, like the sunset sky: the look the owner chose (patch 2c). A grey
/// deer, so the colour is the light's: the most strongly lit quarter of the
/// pixels the rim lights (its outer edge), what the rim adds there, before
/// the tone curve. Measured on lavapipe with 2c's shader line: hue 13.1°,
/// saturation 0.781 (the low sky itself 12.0°, 0.797); each must stay
/// within 10 % of that. (With 10 % of the sky's colour on top and 40 % at
/// the edge, as before, the edge was 19.5°, 0.245: nearly grey.)
#[test]
fn at_dusk_a_backs_outer_edge_is_warm_like_the_low_sky() {
    let deer = standin::quadruped(2, [10.0, 8.0, 5.0], 0.3, 1.0, Hint::Stand, [[150, 150, 150]; 7]);
    let (px, low_sky) = dusk_rim(vec![deer]);
    let mut added: Vec<[f32; 3]> = px.iter().map(|(a, b)| { let (a, b) = (untoned(a), untoned(b)); std::array::from_fn(|k| a[k] - b[k]) }).collect();
    let lum = |c: &[f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    added.retain(|c| lum(c) > 0.0);
    added.sort_by(|a, b| lum(b).total_cmp(&lum(a)));
    let edge = &added[..added.len().div_ceil(4)];
    let mean: [f32; 3] = std::array::from_fn(|k| edge.iter().map(|c| c[k]).sum::<f32>() / edge.len() as f32);
    let ((h, s), (sky_h, sky_s)) = (hue_sat(mean), hue_sat(low_sky));
    eprintln!("dusk rim, outer edge ({} of {} lit pixels): adds hue {h:.1}°, saturation {s:.3}; low sky hue {sky_h:.1}°, saturation {sky_s:.3}", edge.len(), added.len());
    assert!(added.len() >= 20, "the rim lights the deer's back: {} pixels", added.len());
    // Re-measured at true light (27 Dec 2026): the reel the owner chose 2c
    // from (fv-figure-lab round 5) was a first view drawn at a tenth of its
    // light, which also turned on the night's cool tint at an 8.5° sun; at
    // the light the game's settled views give, the same scene is warm olive
    // and the rim adds hue 14.7°, saturation 0.695 (it was 13.1°, 0.781).
    // Chosen by the owner on 27 December from the side-by-side in
    // `wip/wo28/flicker/` (store).
    const HUE_2C: f32 = 14.7;
    const SAT_2C: f32 = 0.695;
    // (Hue to 4°: a tenth of 13° would be under the quarter-step glow's
    // grain on another GPU. The grey glow before was 19.5°.)
    assert!((h - HUE_2C).abs() <= 4.0, "edge hue {h:.1}° against 2c's {HUE_2C}° (the low sky's {sky_h:.1}°)");
    assert!((s - SAT_2C).abs() <= 0.1 * SAT_2C, "edge saturation {s:.3} against 2c's {SAT_2C} (the low sky's {sky_s:.3})");
}

/// ...and a grey-brown hare's top fur gets no redder than in the look the
/// owner chose (patch 2c), whose warm hare is part of it. Red over green
/// where the rim lights it, measured on lavapipe: 1.960 with 2c's shader
/// line, so at most 1.960 + 0.05. (The coat, 7e6b61, is 1.18 and a red
/// fox's, c8621e, 2.04; with the rim kept off the low sun alone makes it
/// 1.708, and the nearly neutral glow before made it 1.603.)
#[test]
fn at_dusk_a_grey_brown_hares_back_is_no_redder_than_the_chosen_look() {
    let shape = fv_draw::Shape { tail: 50, ears: 230, neck: 70, ..Default::default() };
    let coat = [[0; 3], [0; 3], [0; 3], [0x7e, 0x6b, 0x61], [0; 3], [0; 3], [0x3a, 0x30, 0x2a]];
    let hare = standin::moving_shaped_on(1, Plan::Quadruped, [10.0, 10.0, 5.0], 0.3, 0.0, 5.8, Hint::Alert, shape, coat, &|_, _| 5.0);
    let (px, _) = dusk_rim(vec![hare]);
    let lit: Vec<_> = px.iter().filter(|(a, b)| a != b).collect();
    let rg = |c: &[u8; 3]| c[0] as f32 / (c[1] as f32).max(1.0);
    let mean = |f: &dyn Fn(&([u8; 3], [u8; 3])) -> f32| lit.iter().map(|p| f(p)).sum::<f32>() / lit.len().max(1) as f32;
    let (open, roofed) = (mean(&|p| rg(&p.0)), mean(&|p| rg(&p.1)));
    let worst = lit.iter().map(|p| rg(&p.0)).fold(0.0f32, f32::max);
    eprintln!("dusk hare back ({} rim-lit pixels): red/green {open:.3} lit by the low sky ({worst:.3} at most), {roofed:.3} without", lit.len());
    assert!(lit.len() >= 4, "the rim lights the hare's back: {} pixels", lit.len());
    // Re-measured at true light (27 Dec 2026; see the edge test above):
    // 1.599 (it was 1.960 at a tenth of the light). Chosen by the owner on
    // 27 December from the side-by-side in `wip/wo28/flicker/` (store).
    // No longer asked to be redder than under a roof: at true light the open
    // sky's cool light outweighs the rim's warmth on the back, and that is
    // the picture chosen. The rim's warmth is held by the edge test above.
    const RED_GREEN_2C: f32 = 1.599;
    assert!((open - RED_GREEN_2C).abs() <= RED_GREEN_2C * 0.1, "the hare's back not the chosen look's colour: red/green {open:.3} against {RED_GREEN_2C} ±10 % ({roofed:.3} without the rim)");
}
