//! Living figures (WO28): they show, cells hide them, an empty list changes
//! nothing, and drawing never changes the simulation. Needs a GPU adapter;
//! without one: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::{SOIL, STONE};
use fv_core::view::Viewer;
use fv_draw::standin::{self, DEER};
use fv_draw::{Hint, Living};
use fv_render::{Camera, Renderer};

fn fnv(px: &[u8]) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for b in px { h = (h ^ *b as u64).wrapping_mul(1099511628211) }
    h
}

/// Cells to ten centimetres. The figures and places here are in tens of
/// centimetres, whatever a cell is, looked at from so much further off that
/// the picture is the same.
const K: usize = 100 / fv_core::substance::CELL_MM as usize;

/// Figures in tens of centimetres, in cells.
fn in_cells(living: Living) -> Living { Living { figures: living.figures.into_iter().map(|f| f.scaled(K as f32)).collect(), ..living } }

/// The camera on this place, in tens of centimetres, this many pixels to one at 10 cm cells.
fn camera(centre: [i32; 3], scale: u32) -> Camera { Camera { centre: centre.map(|c| c * K as i32), scale: scale / K as u32 } }

/// The campfire frame of `examples/frame_hash.rs`, with `living` set.
fn campfire_pixels(living: Living) -> (Vec<u8>, String) {
    let f = fv_core::scene::campfire(24, 16);
    let mut sim = Sim::new(f.world, Sky::afternoon());
    for t in 0..40 { for (i, p) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: fv_core::units::joules(1500) } }) } }
    for _ in 0..40 { sim.step() }
    let mut viewer = Viewer::new();
    let v = viewer.view_sim(&sim);
    let mut r = Renderer::new_headless(320, 200).expect("a GPU adapter (try lavapipe, see the file header)");
    r.set_sky(&sim.sky);
    r.set_living(living);
    let name = r.device().adapter_info().name;
    (r.render(&v, &camera([12, 12, 4], 2)), name)
}

#[test]
fn no_figures_draws_the_campfire_as_before() {
    let (px, gpu) = campfire_pixels(Living::default());
    // The grass texture (WO28 foliage) moved it from 9fb9ec0c120fc053; the
    // light pass (WO28), which changes every pixel, and the fire made to
    // burn (1500 J a tick: 250 J never lit it), from df489b9f97497f43; the
    // box's cut sides drawn as a section in the ground's own colours (not
    // dark purple), from b75d7cb18ddeb1f3; evaporation, dew and mist held
    // short of equilibrium (WO31 bugs 13, 14), from 251fe85074c54993; the
    // grass lit by the light arriving at it, not the share its blades
    // caught (it drew a sixth too dark), from e6d33a71f1d9a93b; wet wood
    // above 100 °C steaming its water off as fast as the vapour leaves (not
    // all at once), from bbf25dbbcac84c03; a flame reaching only fuel gas
    // that could hold a flame sheet (`chem::flammable`: no far-off lit
    // specks), from c06de8fab7b466b3; and, together, the inner surface
    // worked out to the cubic millimetre (WO31 bugs 18, 20), mist among
    // blades settling on them, the signed pressure excess (bug 30) and side
    // sunbeams from a fresh point each tick, from 3000fed5b2ee5a63; and the
    // smoke's dither set against the world, not the screen (it crawled
    // through the smoke as the camera panned), from 6db9ae78f45d10ab; and
    // blades with their real surface, from 8179258630f1b27b; and the view
    // drawn at its true light (a first view took a tenth of its light times
    // the flicker's ×4 cap; the moon's and sky's light no longer flicker
    // with the fire), from 042f6311868b00ab; and a flame radiating its
    // fixed share of the gas's heat, from 75faced472e8f95b; and steam in
    // the ground's pores condensing to equilibrium within the tick (WO31
    // bug 36), from 6d8d603ad50295ab; and fuel lit only by a flame that has
    // boiled off its skin's water, a hot solid touching it or its own heat
    // (bug 94), from 85355a75010cc73b; and fine fuel that burns what it
    // caught with over its residence time and goes out when it can't hold
    // its own front (the lit rule), from 18a548b9638bf61b;
    // and the sky's light coming into the box through its sides, from f48d1880be93ddd3;
    // and a part-full cell's solid being one slab, for light and for heat
    // (bug 74: 0.2 % of the pixels, by 3 levels at most), from de893c8d574b8eab;
    // and drops of mist settling on nothing hotter than boiling (so none on
    // what burns), from 49b1a7f48e6b4c1b.
    // The reference hash was taken on Mesa's software rasteriser; other
    // GPUs round differently.
    if gpu.contains("llvmpipe") {
        assert_eq!(format!("{:016x}", fnv(&px)), "de768d93911072db");
    } else {
        eprintln!("skipping the pixel hash on {gpu}");
    }
}

/// A 24×24 field of soil with a stone wall 2 m tall across it at y 12–13.
fn field() -> fv_core::world::World { field_with_wall(12..14) }

/// The field with its wall on rows `ys`.
fn field_with_wall(ys: std::ops::Range<usize>) -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(24 * K, 24 * K, 28 * K, 3, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    for y in 0..24 * K { for x in 0..24 * K { for z in 0..4 * K { w.set(x, y, z, soil) } } }
    for y in ys.start * K..ys.end * K { for x in 0..24 * K { for z in 4 * K..24 * K { w.set(x, y, z, stone) } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

#[test]
fn figures_show_in_front_and_hide_behind_a_wall() {
    let mut sim = Sim::new(field(), Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..3 { sim.step(); viewer.view_sim(&sim); }
    let view = viewer.view_sim(&sim);
    // A fresh renderer per picture: the camera's eye adapts from frame to
    // frame, which would change the pictures on its own.
    let draw = |living: Living| {
        let mut r = Renderer::new_headless(240, 200).expect("a GPU adapter (try lavapipe, see the file header)");
        r.exposure.fixed = Some(300.0);
        r.set_living(in_cells(living));
        r.render(&view, &camera([12, 12, 10], 2))
    };
    let bare = draw(Living::default());
    let c = standin::person_colours(4);
    // In front of the wall (larger y, toward the camera).
    let front = draw(Living { figures: vec![standin::walker(1, [8.0, 18.0, 4.0], 0.0, 0.6, c)], ..Living::default() });
    let changed = bare.chunks(4).zip(front.chunks(4)).filter(|(a, b)| a != b).count();
    assert!(changed > 200, "a person in front shows ({changed} pixels changed)");
    // Just behind it: the wall is 2 m tall, so the 1.7 m person (and its
    // shadow) is hidden; well behind, a head would show over it (the camera
    // looks down). Clear of the wall's end, where a foot would show past it.
    let behind = draw(Living { figures: vec![standin::walker(1, [6.0, 9.5, 4.0], 0.0, 0.6, c), standin::quadruped(2, [-4.0, 9.8, 4.0], 0.0, 1.0, Hint::Walk, DEER)], ..Living::default() });
    if let Ok(dir) = std::env::var("FV_TEST_PNG") {
        for (name, px) in [("bare", &bare), ("front", &front), ("behind", &behind)] {
            let file = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/{name}.png")).unwrap());
            let mut enc = png::Encoder::new(file, 240, 200);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().and_then(|mut w| w.write_image_data(px)).unwrap();
        }
    }
    let diff: Vec<(usize, usize)> = bare.chunks(4).zip(behind.chunks(4)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| (i % 240, i / 240)).collect();
    assert!(diff.is_empty(), "figures behind the wall show through it at {:?}", &diff[..diff.len().min(40)]);
}

/// A person walking along the back of a wall one cell (10 cm) thick, close
/// by, the near hand swinging into it: all of them is hidden (the line of
/// sight from every point of the body toward the camera, along (1, 1, 1),
/// meets the wall below its top). The hand is within 2 cells of depth key
/// behind the face in front of it, but in front of the key of the face's
/// cell, which is all the depth buffer holds: tested against that alone,
/// it shows through.
#[test]
fn a_person_just_behind_a_wall_does_not_show_through_it() {
    let mut sim = Sim::new(field_with_wall(12..13), Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..3 { sim.step(); viewer.view_sim(&sim); }
    let view = viewer.view_sim(&sim);
    let draw = |living: Living| {
        let mut r = Renderer::new_headless(240, 200).expect("a GPU adapter (try lavapipe, see the file header)");
        r.exposure.fixed = Some(300.0);
        r.set_living(in_cells(living));
        r.render(&view, &camera([12, 12, 10], 2))
    };
    let bare = draw(Living::default());
    // Walking along +x, clear of the wall's end (where it would show).
    let mut f = standin::walker(1, [0.0, 0.0, 4.0], 0.0, 0.6, standin::person_colours(4));
    assert!(!f.joints.is_empty());
    // The body's reach (balls and round cones: the hull of their end
    // balls) toward +y, the trunk's and all of it, and in z − y, which a
    // line of sight keeps.
    let (mut trunk, mut reach, mut over) = (f32::MIN, f32::MIN, f32::MIN);
    for (i, &(a, b, ra, rb, _)) in f.plan.bones().iter().enumerate() {
        let k = if i <= 1 { f.shape.girth as f32 / 100.0 } else { 1.0 };
        for (j, r) in [(a, ra * f.size * k), (b, rb * f.size * k)] {
            let p = f.joints[j];
            if i <= 1 { trunk = trunk.max(p[1] + r) }
            reach = reach.max(p[1] + r);
            over = over.max(p[2] - p[1] + r * std::f32::consts::SQRT_2);
        }
    }
    // The hand 0.7 cells into the wall (y 12 … 13), 0.3 from its front.
    let dy = 12.7 - reach;
    for p in f.joints.iter_mut().chain(std::iter::once(&mut f.at)) { p[1] += dy }
    assert!(trunk + dy < 12.0, "the trunk is behind the wall");
    assert!(over - dy + 12.0 < 24.0, "no part of the body can be seen over the wall");
    let px = draw(Living { figures: vec![f], ..Living::default() });
    let diff: Vec<(usize, usize)> = bare.chunks(4).zip(px.chunks(4)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| (i % 240, i / 240)).collect();
    assert!(diff.is_empty(), "{} pixels of a person just behind the wall show through it, at {:?}", diff.len(), &diff[..diff.len().min(40)]);
}

#[test]
fn a_figure_without_joints_is_posed_by_the_renderer() {
    let mut sim = Sim::new(field(), Sky::afternoon());
    let mut viewer = Viewer::new();
    sim.step();
    let view = viewer.view_sim(&sim);
    let draw = |living: Living| {
        let mut r = Renderer::new_headless(200, 160).expect("a GPU adapter (try lavapipe, see the file header)");
        r.exposure.fixed = Some(300.0);
        r.set_living(in_cells(living));
        r.render(&view, &camera([12, 18, 6], 2))
    };
    let posed = standin::quadruped(1, [8.0, 18.0, 4.0], 0.0, 0.7, Hint::Run, DEER);
    let bare = fv_draw::Figure { joints: vec![], ..posed.clone() };
    let explicit = fv_draw::Figure { joints: standin::pose(&bare), ..bare.clone() };
    let a = draw(Living { figures: vec![bare], ..Living::default() });
    let b = draw(Living { figures: vec![explicit], ..Living::default() });
    assert!(a == b);
    assert!(draw(Living::default()) != a, "the posed deer shows");
}

#[test]
fn drawing_figures_never_changes_the_simulation() {
    let run = |draw: bool| {
        let mut sim = Sim::new(field(), Sky::afternoon());
        let mut viewer = Viewer::new();
        let mut r = Renderer::new_headless(160, 120).expect("a GPU adapter (try lavapipe, see the file header)");
        let cam = Camera { centre: [12, 12, 8], scale: 1 };
        for tick in 0..12 {
            sim.step();
            if draw {
                let t = tick as f32 * 0.05;
                r.set_living(Living { tick, figures: vec![
                    standin::walker(1, [2.0, 18.0, 4.0], 0.0, t, standin::person_colours(1)),
                    standin::quadruped(2, [4.0, 20.0, 4.0], 0.2, t, Hint::Run, DEER),
                    standin::bird_flying(3, [12.0, 12.0, 30.0], 6.0, 40.0, t, 4.0, standin::CROW),
                ], ..Living::default() });
                let view = viewer.view_sim(&sim);
                r.render(&view, &cam);
            }
        }
        sim.hash()
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn odd_figures_are_skipped_not_fatal() {
    use fv_draw::{Figure, Plan};
    let mut sim = Sim::new(field(), Sky::afternoon());
    let mut viewer = Viewer::new();
    sim.step();
    let view = viewer.view_sim(&sim);
    let mut r = Renderer::new_headless(120, 100).expect("a GPU adapter (try lavapipe, see the file header)");
    let mut figures = Vec::new();
    for plan in [Plan::Biped, Plan::Quadruped, Plan::Bird, Plan::Fish] {
        for &hint in <Hint as fv_draw::Code>::ALL {
            for (size, at) in [(f32::INFINITY, [8.0, 8.0, 4.0]), (f32::NAN, [8.0, 8.0, 4.0]), (1e-10, [8.0, 8.0, 4.0]), (0.05, [8.0, 8.0, 4.0]), (1.0, [f32::NAN, 8.0, 4.0]), (1.0, [1e30, 8.0, 4.0])] {
                let mut shape = fv_draw::Shape::default();
                shape.girth = 0;
                let odd = fv_draw::Held { size, colour: [200, 0, 0], shape: fv_draw::HeldShape::Stick };
                figures.push(Figure { plan, hint, size, at, shape, held: [Some(odd), Some(fv_draw::Held { shape: fv_draw::HeldShape::Body, ..odd })], ..Figure::default() });
            }
        }
    }
    // Odd things held by an ordinary person.
    for size in [f32::INFINITY, f32::NAN, -1.0, 1e30, 1e-10] {
        for shape in [fv_draw::HeldShape::Lump, fv_draw::HeldShape::Stick, fv_draw::HeldShape::Body] {
            let held = fv_draw::Held { size, colour: [200, 0, 0], shape };
            figures.push(Figure { plan: Plan::Biped, size: 17.0, at: [8.0, 8.0, 4.0], held: [Some(held), Some(held)], ..Figure::default() });
        }
    }
    r.set_living(Living { figures, ..Living::default() });
    r.render(&view, &Camera { centre: [12, 12, 4], scale: 1 });
}

#[test]
fn held_things_are_drawn_in_a_persons_hands_and_an_animals_mouth() {
    use fv_draw::{Figure, Held, HeldShape};
    let mut sim = Sim::new(field(), Sky::afternoon());
    let mut viewer = Viewer::new();
    sim.step();
    let view = viewer.view_sim(&sim);
    let mut r = Renderer::new_headless(200, 160).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(300.0);
    let cam = camera([12, 18, 6], 2);
    let mut draw = |f: Figure| { r.set_living(in_cells(Living { figures: vec![f], ..Living::default() })); let px = r.render(&view, &cam); (px, r.stats.bones) };
    let person = standin::stand(1, [8.0, 18.0, 4.0], 0.3, 0.5, standin::person_colours(2));
    let (bare, n) = draw(person.clone());
    for shape in [HeldShape::Lump, HeldShape::Stick, HeldShape::Body] {
        let thing = Held { size: if shape == HeldShape::Lump { 2.5 } else { 8.0 }, colour: [230, 40, 40], shape };
        let (px, m) = draw(Figure { held: [Some(thing), Some(thing)], ..person.clone() });
        assert_eq!(m, n + 2, "{shape:?}: one more bone a hand");
        assert!(px != bare, "{shape:?} shows");
    }
    // An animal has a mouth, for a lump, and no hands; and nothing is drawn
    // when there's nothing to draw.
    let deer = standin::quadruped(2, [8.0, 18.0, 4.0], 0.0, 0.7, Hint::Stand, DEER);
    let lump = Held { size: 3.0, colour: [230, 40, 40], shape: HeldShape::Lump };
    let (bare, bones) = draw(deer.clone());
    let (px, with) = draw(Figure { held: [Some(lump), None], ..deer.clone() });
    assert!(with == bones + 1 && px != bare);
    for held in [[None, Some(lump)], [Some(Held { shape: HeldShape::Stick, ..lump }), None], [Some(Held { shape: HeldShape::Body, ..lump }), None], [Some(Held { size: 0.0, ..lump }), None]] {
        let (px, n) = draw(Figure { held, ..deer.clone() });
        // (To two levels of 255: the renderer is still easing in.)
        assert!(n == bones && px.iter().zip(&bare).all(|(a, b)| a.abs_diff(*b) <= 2), "{held:?} shows");
    }
    let nothing = Held { size: 0.0, ..lump };
    assert_eq!(draw(Figure { held: [Some(nothing), None], ..person.clone() }).1, n);
}

/// Someone in the air (falling off a ledge, leaping) casts their shadow on
/// the ground below, apart from them, so they read as in the air in front
/// of what's behind, not stuck to it.
#[test]
fn a_person_in_the_air_casts_a_shadow_on_the_ground_below() {
    let mut sim = Sim::new(field(), Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..3 { sim.step(); viewer.view_sim(&sim); }
    let view = viewer.view_sim(&sim);
    let draw = |living: Living| {
        let mut r = Renderer::new_headless(240, 200).expect("a GPU adapter (try lavapipe, see the file header)");
        r.exposure.fixed = Some(300.0);
        r.set_living(in_cells(living));
        r.render(&view, &camera([12, 12, 10], 2))
    };
    let bare = draw(Living::default());
    let c = standin::person_colours(4);
    // The ground's top is z 4: standing, then 8 cells up (in front of the wall).
    let rows = |z: f32| {
        let px = draw(Living { figures: vec![standin::stand(1, [6.0, 18.0, z], 0.0, 0.0, c)], ..Living::default() });
        let mut rows: Vec<usize> = bare.chunks(4).zip(px.chunks(4)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i / 240).collect();
        rows.dedup();
        rows
    };
    let gaps = |rows: &[usize]| rows.windows(2).map(|w| w[1] - w[0]).max().unwrap_or(0);
    let (standing, aloft) = (rows(4.0), rows(12.0));
    assert!(!standing.is_empty() && !aloft.is_empty());
    assert!(gaps(&standing) <= 1, "a standing person's shadow is at their feet");
    assert!(gaps(&aloft) >= 8, "a person 80 cm up has their shadow on the ground below, apart (largest gap {} rows)", gaps(&aloft));
}

/// A hare resting (or frozen in its form) lays its long ears flat along its
/// back, so they add little to its height; standing, they stand up. A
/// deer's shorter ears stay up when it rests.
#[test]
#[should_panic(expected = "a resting hare's ears lie flat")]
fn a_resting_hare_lays_its_ears_flat() {
    let mut sim = Sim::new(field(), Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..3 { sim.step(); viewer.view_sim(&sim); }
    let view = viewer.view_sim(&sim);
    let mut r = Renderer::new_headless(240, 200).expect("a GPU adapter (try lavapipe, see the file header)");
    // At the exposure the scene's own light asks for, then held (it was a
    // fixed 300 W/m², tuned while views were drawn at a third of their
    // light).
    for _ in 0..40 { r.render(&view, &camera([12, 12, 10], 2)); }
    r.exposure.fixed = Some(r.stats.exposure);
    let mut draw = |figures| { r.set_living(in_cells(Living { figures, ..Living::default() })); r.render(&view, &camera([12, 12, 10], 2)) };
    // (Its eye settles over the first few pictures.)
    for _ in 0..40 { draw(vec![]); }
    let bare = draw(vec![]);
    // The topmost pixel row the animal changes, over eight places (how the
    // art pixels fall on its ears moves it by several). It faces away from
    // the camera, so ears laid back point toward it, not up the screen.
    let mut top = |hint: Hint, ears: u8| (0..8).map(|place| {
        let mut f = standin::quadruped(1, [10.0 + 0.17 * place as f32, 18.0 - 0.11 * place as f32, 4.0], -2.36, 0.0, hint, DEER);
        f.shape.ears = ears;
        f.shape.legs = 60;
        let px = draw(vec![f]);
        bare.chunks(4).zip(px.chunks(4)).position(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 3)).map(|i| i / 240).expect("the animal shows")
    }).sum::<usize>();
    let standing = top(Hint::Stand, 0) - top(Hint::Stand, 250);
    let resting = top(Hint::Rest, 0) - top(Hint::Rest, 250);
    assert!(standing >= 32, "a standing hare's ears stand up ({standing} rows in 8 places)");
    assert!(resting * 2 <= standing, "a resting hare's ears lie flat ({resting} rows, standing {standing})");
    let deer = top(Hint::Rest, 0) - top(Hint::Rest, 110);
    assert!(deer >= 8, "a resting deer's ears stay up ({deer} rows)");
}

/// An animal with its nose to a wall between it and us shows none of its face
/// through it: a face is drawn a little toward us, over the body behind it.
#[test]
fn a_face_does_not_show_through_a_wall() {
    let mut sim = Sim::new(field(), Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..3 { sim.step(); viewer.view_sim(&sim); }
    let view = viewer.view_sim(&sim);
    let mut r = Renderer::new_headless(240, 200).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(300.0);
    let mut draw = |figures| { r.set_living(in_cells(Living { figures, ..Living::default() })); r.render(&view, &camera([12, 12, 10], 2)) };
    // (Its eye settles over the first few pictures.)
    for _ in 0..40 { draw(vec![]); }
    let bare = draw(vec![]);
    let mut through = Vec::new();
    for (name, size, shape) in [("roe", 11.5, fv_draw::Shape { tail: 8, ears: 130, ..Default::default() }), ("fox", 6.8, fv_draw::Shape { tail: 190, ears: 190, bushy_tail: true, ..Default::default() }), ("hare", 5.8, fv_draw::Shape { tail: 50, ears: 230, neck: 70, ..Default::default() })] {
        // (Along the wall one way, round by us, to along it the other. Facing
        // away a tall head shows over it.)
        for turn in 0..=4 {
            let a = turn as f32 * std::f32::consts::FRAC_PI_4;
            let mut f = standin::moving_shaped_on(1, fv_draw::Plan::Quadruped, [0.0, 0.0, 4.0], a, 0.0, size, Hint::Stand, shape, DEER, &|_, _| 4.0);
            // Its nearest joint this far behind the wall.
            let front = f.joints.iter().map(|j| j[1]).fold(f32::MIN, f32::max);
            let by = [8.0, 10.0 - 0.6 - front];
            for j in &mut f.joints { j[0] += by[0]; j[1] += by[1] }
            f.at = [f.at[0] + by[0], f.at[1] + by[1], 4.0];
            let px = draw(vec![f]);
            // (More than the eye still settling.)
            let n = bare.chunks(4).zip(px.chunks(4)).filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 8)).count();
            // (Less than one art pixel, 16, is its shadow at the wall's edge.)
            if n >= 16 { through.push((name, turn * 45, n)) }
        }
    }
    assert!(through.is_empty(), "pixels that show, by animal and heading: {through:?}");
}
