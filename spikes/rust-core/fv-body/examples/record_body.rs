//! Record people walking, stepping up, walking off a ledge, falling, lying,
//! getting up (and hugging, if they can) to an mp4, drawn on fv-render's
//! iso view (fv-render draws the figures from `fv_draw::Living`).
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-body --example record_body -- --out OUT.mp4
//!
//! Options (all optional but `--out`):
//!   --out PATH     the mp4 to write; stills go beside it as
//!                  <stem>-t<tick>-<what>.png
//!   --ticks N      ticks to run (50 ms each), default 230
//!   --sub N        frames drawn per tick (between ticks the pose uses the
//!                  tick fraction, so motion is smooth), default 2
//!   --fps N        video frame rate, default 20 × sub (real speed); lower
//!                  for slow motion
//!   --scale N      screen pixels per sprite pixel, default 4
//!   --no-stills    write no PNG stills
//!   --scene NAME   walk-fall (the default), climb, climb-wall, eat, hug, carry,
//!                  animals, bird, roe, drink or postures (below)
//!   --overlay      draw the figures with this example's interim overlay
//!                  (below) instead of fv-render's own figures, to compare
//!   --look b2      draw the figures in WO30's look B2 (no outline, lit
//!                  rim: `fv_render::FigureLook::PixelBare`), at any size
//!   --dry          run the scene without drawing it (no GPU, no video):
//!                  prints what each body did, to tune a scene quickly
//!
//! `--ticks` defaults to each scene's own length.
//!
//! **walk-fall**, the default (60 × 26 × 40 cells, 10 cm each; soil, wooden steps and
//! stone so the levels read): a terrace 0.8 m
//! high, two 30 cm steps up to a 1.4 m ledge, a 1.2 m drop to a floor at
//! 0.2 m, a back wall along the far side, and a 0.8 m wall at the far end.
//! Three people: two walk (1.4 and 1.1 m/s) and one runs (3.5 m/s) up the
//! steps and off the ledge; they fall, land, lie, get up, walk on to the
//! far wall (Blocked), and the two walkers then hug.
//!
//! **climb** (40 × 18 × 50): a rough stone wall 2.6 m high and 0.7 m
//! thick along the far side, its face toward the camera, with one-cell
//! ledges every 0.6 m. Its left half is dry, its right half soaked (every
//! pore full, as `tests/climb.rs` soaks one). Two people walk up to it and
//! climb (`Act::ClimbTo`, toward the camera's far side, so the face and the
//! climbers' backs are seen): the one on the dry stone tops out and walks
//! a step along the top; the one on the wet stone gets 1 m up, slips
//! and falls (world seed 12; on many seeds the soaked wall is refused from
//! the ground or climbed, as the test finds). The top has a coping 10 cm
//! proud along its front edge (see `climb_setup`).
//!
//! **eat** (28 × 28 × 30): a person walks to a stone block (a table, 0.8 m)
//! with a handful of fresh grass on it (the stand-in for food: fv-core has
//! none yet; 5 g dry and 10 g of water, two bites), turns to it, reaches
//! out and takes it (`Act::Take`: the hand out to the cell over ~0.6 s, a
//! grasp, back ~0.5 s), and eats it (`Act::Eat`: hand to mouth, chew with
//! the hand resting at the chest holding the rest, swallow, the second
//! bite), then walks off. What the hand holds is the figure's own
//! `Figure::held` (fv-render draws it), sized from its matter.
//!
//! **hug** (36 × 36 × 24): two people walk toward each other, stop, hug
//! for 3 s (`Act::Hug`) and walk away again.
//!
//! **carry** (44 × 44 × 30): one person walks up to another, lifts them
//! onto a shoulder (`Act::Carry`), carries them 3 m (`WalkTo`, 1 m/s at
//! most), sets them down (`Stand`), and the one carried walks off.
//!
//! **animals** (80 × 80 × 24, a soil meadow; WO26): a roe deer grazes
//! head down (`Act::Posture(Graze)`), looks up alert, and trots off; a
//! brown hare hops (1 m/s) and then half-bounds away (3.5 m/s); a red fox
//! stands alert, crouches and pounces on a spot 1.5 m ahead (`Act::Pounce`:
//! a ~1 m high arc, forefeet first), then curls up to sleep.
//!
//! **bird** (40 × 40 × 24, a soil meadow; WO26): a great tit hops along
//! the ground (0.2 m/s, both feet together), pecks (`Posture(Graze)`),
//! looks up (`Alert`), takes off (a crouch and a leg push), flap-bounds
//! 2.5 m to the top of a wooden post 1.2 m high and lands on it
//! (`Act::FlyTo`), sits alert there, and flies back down to the ground.
//! A tit is 1.4 cells long: run it with `--scale 8` or so.
//!
//! **postures** (36 × 36 × 24, a soil meadow; WO24's `rest`): a person
//! stoops (`Act::Posture(Stoop)`), takes a stone at its feet (`Act::Take`:
//! it kneels on both knees first, reaches out from the kneel, and stands
//! up with it), walks on 1.5 m, sits on the ground (`Sit`), lies back
//! (`Lie`) and gets up (`Stand`, through a one-knee kneel). Each posture
//! takes its time down and up; the caption gives the centre of mass's drop,
//! the resting rate and the cells the weight is on, from the sim.
//!
//! **death** (76 × 76 × 24, a soil meadow): a man, a woman, a roe, a fox
//! and a hare stand, then die one after another at set ticks (nothing in the
//! scene kills them), and lie as flesh in the shape of their bodies
//! (`Bodies::die`), with fv-rot's coats on it.
//!
//! **collapse** (60 × 60 × 32): three people die at set ticks, in the open,
//! facing a wall and at an edge: their muscles let go and they come down
//! (`Bodies::collapse`), then lie as flesh where they came to rest.
//!
//! People in the new scenes move across the screen (along x − y) so their
//! limbs are seen from the side.
//!
//! **Interim figure drawing** (`--overlay`). Before fv-render drew
//! `Living` (WO28), this example drew each `Figure` itself over the
//! rendered frame, and still can, to compare: the
//! plan's bones as shaded capsules (plus shoes and hair), projected with
//! the renderer's iso projection, depth-sorted among themselves and hidden
//! behind solid cells in front of them (a ray toward the camera through the
//! world's cells), with a dark outline and a blob shadow. A label in the
//! corner says so.

use fv_body::body::*;
use fv_body::pose::{self, Smoother};
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::view::Viewer;
use fv_core::world::World;
use fv_draw::{Figure, Living, Part};
use fv_render::{Camera, Renderer};
use std::io::Write;
use std::process::{Command as Process, Stdio};

const KG: i64 = 1_000_000_000;
const NX: usize = 60;
const NY: usize = 26;
const NZ: usize = 40;

struct Args { out: String, ticks: Option<u64>, sub: u32, fps: u32, scale: u32, stills: bool, scene: String, dry: bool, overlay: bool, b2: bool }

fn args() -> Args {
    let mut a = Args { out: String::new(), ticks: None, sub: 2, fps: 0, scale: 4, stills: true, scene: "walk-fall".into(), dry: false, overlay: false, b2: false };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < raw.len() {
        let key = raw[i].as_str();
        if key == "--no-stills" { a.stills = false; i += 1; continue }
        if key == "--dry" { a.dry = true; i += 1; continue }
        if key == "--overlay" { a.overlay = true; i += 1; continue }
        let value = raw.get(i + 1).map(String::as_str).unwrap_or("");
        let num = || value.parse::<u64>().unwrap_or_else(|_| panic!("{key} needs a number, got {value:?}"));
        match key {
            "--out" => a.out = value.into(),
            "--ticks" => a.ticks = Some(num()),
            "--scene" => a.scene = value.into(),
            "--sub" => a.sub = num().max(1) as u32,
            "--fps" => a.fps = num() as u32,
            "--scale" => a.scale = num().max(1) as u32,
            "--look" => { assert_eq!(value, "b2", "--look takes b2"); a.b2 = true }
            _ => panic!("unknown option {key}"),
        }
        i += 2;
    }
    assert!(!a.out.is_empty() || a.dry, "--out PATH.mp4 is needed");
    if a.fps == 0 { a.fps = 20 * a.sub }
    a
}

/// The ground's top (cells) at column x.
fn top_at(x: usize) -> usize {
    match x { 0..=13 => 8, 14..=19 => 11, 20..=33 => 14, _ => 2 }
}

fn scene() -> World {
    let t = celsius(15);
    let mut w = World::new(NX, NY, NZ, 7, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    // Each level's top in its own matter (soil, wooden steps, stone), so
    // the steps read; the near strip (y ≥ 24) stays low so the terraces'
    // side shows their profile.
    for x in 0..NX { for y in 0..NY {
        let top = if y >= 24 { 2 } else { top_at(x) };
        for z in 0..top { w.set(x, y, z, if z + 1 < top || top == 2 { stone } else if top == 8 { soil } else if top == 11 { wood } else { stone }) }
    } }
    // A back wall along the far side (y = 0, 1) over the low floor.
    for x in 34..NX { for y in 0..2 { for z in 2..12 { w.set(x, y, z, stone) } } }
    // A wall at the far end, higher than a step.
    for x in 55..57 { for y in 2..NY { for z in 2..10 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w
}

/// One thing a person does next, and when it counts as done.
#[derive(Clone, Debug)]
enum Step {
    Do(Act),
    Wait(u64),
    /// Dies (`Bodies::die`).
    Die,
    /// Until this body has been in a hug or a carry (another body started
    /// it) and is out of it again.
    AfterJoint,
}

struct Person { id: u64, plan: Vec<Step>, next: usize, busy: bool, wait_until: u64, down: bool, joined: bool }

fn person(id: u64, plan: Vec<Step>) -> Person { Person { id, plan, next: 0, busy: false, wait_until: 0, down: false, joined: false } }

fn um(x: f64) -> i64 { (x * CELL as f64) as i64 }

fn people() -> (Vec<Body>, Vec<Person>) {
    let mut bodies = Vec::new();
    let mut ps = Vec::new();
    let walk = |x: f64, y: f64, v: i64| Step::Do(Act::WalkTo { goal: [um(x), um(y)], speed: mm_s(v) });
    // Two walkers and a runner, side by side on the terrace.
    for (id, y, x0, speed, start) in [(1u64, 9.5, 3.5, 1_400, 10u64), (2, 15.5, 2.5, 1_100, 18), (3, 21.5, 2.5, 3_500, 40)] {
        bodies.push(Body::new(id, Build::PERSON, 70 * KG, [um(x0), um(y), um(top_at(x0 as usize) as f64)], 50_000_000_000));
        let mut plan = vec![Step::Wait(start), walk(58.0, y, speed), walk(58.0, y, 1_200)];
        if id == 2 { plan.extend([walk(52.0, 12.0, 1_000), Step::Do(Act::Hug { partner: 1 })]) }
        ps.push(person(id, plan));
    }
    (bodies, ps)
}

/// Drive each person through its plan.
fn drive(ps: &mut [Person], bodies: &mut Bodies, sim: &mut Sim, outcomes: &[(u64, Outcome)], tick: u64, log: &mut Vec<String>) {
    for (id, o) in outcomes {
        log.push(format!("tick {tick}: body {id} {o:?}"));
        let Some(p) = ps.iter_mut().find(|p| p.id == *id) else { continue };
        match o {
            Outcome::Fell { .. } => p.down = true,
            Outcome::Up => { p.down = false; p.busy = false }
            _ => if !p.down { p.busy = false },
        }
    }
    for p in ps.iter_mut() {
        // A fall (a walk that ends in one) keeps the person busy until up.
        if let Some(b) = bodies.list.iter().find(|b| b.id == p.id) { if matches!(b.mode, Mode::Fall { .. } | Mode::Lie { .. }) { p.down = true; continue } }
        if p.busy || p.down || tick < p.wait_until || p.next >= p.plan.len() { continue }
        let step = p.plan[p.next].clone();
        p.next += 1;
        match step {
            Step::Wait(n) => p.wait_until = tick + n,
            Step::Die => p.next += 1, // (the walk-fall scene has none)
            Step::AfterJoint => {}
            Step::Do(act) => {
                let r = bodies.act(p.id, act.clone(), sim);
                log.push(format!("tick {tick}: body {} {:?} → {:?}", p.id, act, r));
                match r {
                    // Hug: the partner may not be ready; try again shortly.
                    Some(Outcome::Refused) if matches!(act, Act::Hug { .. }) && p.next <= p.plan.len() => { p.next -= 1; p.wait_until = tick + 5 }
                    Some(_) => {}
                    None => p.busy = true,
                }
                // A hug completes for both partners: the other one too.
                if matches!(act, Act::Hug { .. }) && r.is_none() { p.busy = true }
            }
        }
    }
}

// ------------------------------------------------------------ the other scenes

/// A scene to record: its world, its people and their plans, how to frame
/// it and when to take stills.
struct Setup {
    world: World,
    bodies: Vec<Body>,
    people: Vec<Person>,
    ticks: u64,
    /// The camera's centre (cells) and the picture's size (sprite pixels).
    centre: [i32; 3],
    native: (usize, usize),
    stills: Vec<(&'static str, Box<dyn Fn(&Bodies) -> bool>)>,
    /// walk-fall drives its people as it always has (`drive`); the others
    /// by `drive_plans`.
    legacy: bool,
    sky: Sky,
}

/// The afternoon sky with the sun behind the camera: `Sky::afternoon`
/// lights the −x and −y faces, the ones the iso view never sees, so a
/// wall's face and people's fronts toward the camera were in shade.
fn sky_behind_camera() -> Sky {
    let d = [-0.47f64, -0.58, -0.66];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    Sky { sun_dir: d.map(|v| (v / n * 65_536.0) as i64), ..Sky::afternoon() }
}


/// WO30's light for its round-4 reels: the sun behind the camera and
/// high, so a climber's back (toward the camera) is lit: 750 W/m² from
/// (−0.5, −0.45, −0.74) (Q16), sky 100 W/m².
fn sky_back_lit() -> Sky {
    let d = [-0.5f64, -0.45, -0.74];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    Sky { sun_w_m2: 750, sun_dir: d.map(|v| (v / n * 65_536.0) as i64), sky_w_m2: 100, ..Sky::NIGHT }
}

fn walk_to(x: f64, y: f64, v: i64) -> Step { Step::Do(Act::WalkTo { goal: [um(x), um(y)], speed: mm_s(v) }) }

/// Stone ground `depth` cells deep under a soil top, over the whole box.
fn ground(w: &mut World, depth: usize) {
    let t = celsius(15);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    for x in 0..w.nx { for y in 0..w.ny { for z in 0..depth { w.set(x, y, z, if z + 1 == depth { soil } else { stone }) } } }
}

/// A rough stone wall along the far side (y < CLIMB_FACE), its face toward
/// the camera, with ledges; the right half soaked.
const CLIMB_FACE: usize = 7;
const CLIMB_TOP: usize = 30;
const CLIMB_WET_X: usize = 20;
/// The climb scene's world seed (the holds' draw); `CLIMB_SEED` overrides it.
const CLIMB_SEED: u64 = 12;

fn climb_world(seed: u64) -> World {
    let (nx, ny, nz) = (40, 18, 50);
    let t = celsius(15);
    let mut w = World::new(nx, ny, nz, seed, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    ground(&mut w, 4);
    // A coping along the top's front edge, 10 cm proud of the rest of the
    // top: a climber's hands take the lip, not the flat top behind it (see
    // the note at `climb_setup`).
    for x in 0..nx { for y in 0..CLIMB_FACE { for z in 4..CLIMB_TOP - if y + 1 < CLIMB_FACE { 1 } else { 0 } { w.set(x, y, z, stone) } } }
    // One-cell ledges every 0.6 m, out from the face.
    for z in (10..CLIMB_TOP - 4).step_by(6) { for x in 0..nx { w.set(x, CLIMB_FACE, z, stone) } }
    // Soak the right half: every pore full.
    for x in CLIMB_WET_X..nx { for y in 0..=CLIMB_FACE { for z in 4..CLIMB_TOP {
        let c = w.get_mut(x, y, z);
        if c.substance != NONE { c.water = c.water_capacity(&subs) }
    } } }
    bond_all(&mut w, natural_bonds);
    w
}

/// Note: on a wall with a flat top, fv-body's climber can put its hands on
/// the top up to half a metre back from the edge, and `pose::climb` then
/// draws the pelvis 25 cm out from those hands, inside the stone (it
/// measures the wall from the furthest contact). The coping keeps the
/// hands on the lip until that is fixed.
fn climb_setup(seed: u64) -> Setup {
    let world = climb_world(seed);
    let face = CLIMB_FACE as f64;
    let mut bodies = Vec::new();
    let mut people = Vec::new();
    // Each walks in from the front, stops 25 cm from the face and climbs
    // toward the far side, to stand 25 cm in from the top's edge.
    for (id, x, start) in [(1u64, 10.5, 10u64), (2, 30.5, 30)] {
        bodies.push(Body::new(id, Build::PERSON, 70 * KG, [um(x), um(16.0), um(4.0)], 50_000_000_000));
        let goal = [um(x), um(face - 2.0) - 50_000, um(CLIMB_TOP as f64)];
        let mut plan = vec![Step::Wait(start), walk_to(x, face + 2.5, 1_000), Step::Wait(6), Step::Do(Act::ClimbTo { goal })];
        // On top: a step or two along it.
        if id == 1 { plan.extend([Step::Wait(6), walk_to(x + 7.0, face - 2.5, 1_000)]) }
        people.push(person(id, plan));
    }
    // Both climbers and the top, cropped close (screen: x = 2(x − y),
    // y = x + y − 2z sprite pixels).
    let (centre, native) = ([20, 9, 23], (112, 128));
    let on_wall = |i: usize, z: f64| move |bs: &Bodies| matches!(bs.list[i].mode, Mode::Climb(_)) && bs.list[i].pos[2] > um(z);
    Setup {
        world, bodies, people, ticks: 270, centre, native, legacy: false, sky: sky_behind_camera(),
        stills: vec![
            ("climb", Box::new(on_wall(0, 16.0))),
            ("top-out", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Climb(c) if matches!(c.phase, fv_body::climb::Phase::Mantle { t: 12, .. })))),
            ("wet-slip", Box::new(|bs: &Bodies| matches!(bs.list[1].mode, Mode::Fall { .. }) && bs.list[1].vel[2] < -mm_s(1_500))),
        ],
    }
}

// -------------------------------------------------------------- climb-wall

/// One climber on the dry wall of tests/climb.rs (stone 3 m high, 10 cm
/// ledges every 0.6 m), turned to face the camera (`--scene climb-wall`;
/// `CLIMB_SEED` picks the wall). The holds it weighs up are marked.
fn wall_setup(seed: u64) -> Setup {
    let (nx, ny, nz) = (16, 14, 53);
    let (face, top) = (5, 34);
    let t = celsius(15);
    let mut w = World::new(nx, ny, nz, seed, t);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &w.subs);
    ground(&mut w, 4);
    for z in 4..top { for x in 0..nx { for y in 0..face { w.set(x, y, z, stone) } } }
    for z in (10..top - 4).step_by(6) { for x in 0..nx { w.set(x, face, z, stone) } }
    bond_all(&mut w, natural_bonds);
    let bodies = vec![Body::new(1, Build::PERSON, 70 * KG, [um(8.0), um(face as f64 + 2.5), um(4.0)], 50_000_000_000)];
    let goal = [um(8.0), um(face as f64 - 2.0) - 50_000, um(top as f64)];
    let people = vec![person(1, vec![Step::Wait(12), Step::Do(Act::ClimbTo { goal })])];
    Setup { world: w, bodies, people, ticks: 700, centre: [8, 5, 23], native: (84, 132), legacy: false, sky: sky_back_lit(), stills: Vec::new() }
}

/// The holds a climber weighs up now (from the sim, read-only), marked over
/// the picture: a dot each, the one it has picked larger and yellow.
fn mark_holds(px: &mut [u8], width: u32, height: u32, proj: &Proj, bodies: &Bodies, w: &World) {
    for b in &bodies.list {
        let Mode::Climb(c) = &b.mode else { continue };
        let fv_body::climb::Phase::Move { to, .. } = &c.phase else { continue };
        let mut list = fv_body::climb::considering(b, c, w);
        list.sort_by_key(|h| h == to);
        for h in list {
            let picked = h == *to;
            let s = proj.at([h.at[0] as f32 / CELL as f32, h.at[1] as f32 / CELL as f32, h.at[2] as f32 / CELL as f32]);
            let r = if picked { 1.3 } else { 0.7 } * proj.scale;
            for y in (s[1] - r - 1.5) as i32..=(s[1] + r + 1.5) as i32 { for x in (s[0] - r - 1.5) as i32..=(s[0] + r + 1.5) as i32 {
                if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 { continue }
                let d = ((x as f32 + 0.5 - s[0]).powi(2) + (y as f32 + 0.5 - s[1]).powi(2)).sqrt();
                if d > r + 1.5 { continue }
                let i = (y as u32 * width + x as u32) as usize * 4;
                let col = if d > r { [20, 20, 20] } else if picked { [255, 220, 40] } else { [90, 200, 255] };
                px[i..i + 3].copy_from_slice(&col);
            } }
        }
    }
}

// ------------------------------------------------------------ climb-search

/// The climb-search wall's face row, top (the coping's top) and size.
const SEARCH_FACE: usize = 8;
const SEARCH_TOP: usize = 34;
const SEARCH_NX: usize = 44;
/// The climb-search scene's world seed; `CLIMB_SEED` overrides it.
const SEARCH_SEED: u64 = 1;

/// An uneven wall to search on (`--scene climb-search`): stone 2.2 m high
/// and 0.8 m thick, its face toward the camera, with a coping 10 cm proud
/// along the top's front edge. Its face is uneven: a cell in three sticks
/// out 10 cm (a ledge to stand or pull on, its own faces holds too) and
/// one in eight is set back 10 cm, drawn from a hash of the cell. Patches
/// of other matter: a course of brick, two courses of old lime mortar at
/// foot height (its flakes break under a foot or a pull, or not, by their
/// drawn thickness), a wooden beam, a band of packed soil (weak: its
/// holds pull off), and damp patches (water above the
/// stone's typical moisture, the film from damp to soaked,
/// drawn per cell), so some holds look better than they grip.
fn search_world(seed: u64) -> World {
    use fv_core::rng::hash;
    let (nx, ny, nz) = (SEARCH_NX, 20, 52);
    let t = celsius(15);
    let mut w = World::new(nx, ny, nz, seed, t);
    let subs = w.subs.clone();
    let cell = |sub: u8| Cell::solid_of(sub, 1000, if sub == SOIL { 150 } else { 2 }, t, &subs);
    ground(&mut w, 4);
    let f = SEARCH_FACE;
    for x in 0..nx { for y in 0..f { for z in 4..SEARCH_TOP - if y + 1 < f { 1 } else { 0 } { w.set(x, y, z, cell(STONE)) } } }
    let h = |x: usize, z: usize, salt: u64| hash(seed, x as u64, z as u64, salt);
    // Damp patches (centre x, z, radius, cells): seeps, knobbly where the
    // water has worn the stone (a cell in four sticks out there).
    let damp = [(8i64, 11i64, 4i64), (21, 19, 5), (22, 11, 4), (35, 10, 4), (34, 22, 5), (9, 29, 3)];
    let in_damp = |x: usize, z: usize| damp.iter().any(|&(cx, cz, r)| (x as i64 - cx).pow(2) + (z as i64 - cz).pow(2) <= r * r);
    for x in 0..nx {
        for z in 6..SEARCH_TOP - 3 {
            let r = h(x, z, 1) % 24;
            // Matter of this part of the face.
            let sub = if (26..28).contains(&z) && (x / 6) % 2 == 0 { BRICK }
                else if (z == 9 || z == 16) && (x / 5) % 2 == 0 { MORTAR }
                else if z == 13 && (24..34).contains(&x) { WOOD }
                else if (21..27).contains(&z) && (4..15).contains(&x) { SOIL }
                else { STONE };
            if r < 3 { w.set(x, f - 1, z, Cell::default()) }
            else {
                w.set(x, f - 1, z, cell(sub));
                if r >= if in_damp(x, z) { 18 } else { 21 } && z + 1 < SEARCH_TOP - 3 { w.set(x, f, z, cell(sub)) }
            }
        }
    }
    // The damp patches' water: each cell its own film.
    for &(cx, cz, rad) in &damp {
        for x in 0..nx as i64 { for z in 4..SEARCH_TOP as i64 {
            if (x - cx).pow(2) + (z - cz).pow(2) > rad * rad { continue }
            for y in f as i64 - 3..=f as i64 {
                let c = w.get_mut(x as usize, y as usize, z as usize);
                if c.substance == NONE { continue }
                let typical = c.solid_mass().0 as i128 * subs[c.substance as usize].typical_moisture as i128 / 1000;
                let cap = c.water_capacity(&subs).0 as i128;
                let film = 140 + (h(x as usize, z as usize, 2) % 116) as i128;
                c.water.0 = (typical + (cap - typical).max(0) * film / 255) as i64;
            }
        } }
    }
    bond_all(&mut w, natural_bonds);
    w
}

/// Three people of different builds, side by side on different parts of
/// the uneven wall, each climbing to the top: their routes are their own
/// planners' search over the holds in their reach.
fn search_setup(seed: u64) -> Setup {
    let world = search_world(seed);
    let face = SEARCH_FACE as f64;
    let small = Build { height: 1_550_000, leg: 800_000, arm: 630_000, ..Build::PERSON };
    let tall = Build { height: 1_850_000, leg: 980_000, arm: 760_000, ..Build::PERSON };
    let mut bodies = Vec::new();
    let mut people = Vec::new();
    for (id, x, start, build, kg) in [(1u64, 9.5, 10u64, Build::PERSON, 70), (2, 21.5, 16, small, 55), (3, 33.5, 22, tall, 85)] {
        bodies.push(Body::new(id, build, kg * KG, [um(x), um(17.0), um(4.0)], 50_000_000_000));
        let goal = [um(x), um(face - 1.0) - 50_000, um(SEARCH_TOP as f64)];
        // A climber that comes off low tries again (on top, a climb is refused).
        let climb = Step::Do(Act::ClimbTo { goal });
        let plan = vec![Step::Wait(start), walk_to(x, face + 2.5, 1_000), Step::Wait(6), climb.clone(), Step::Wait(10), climb.clone(), Step::Wait(10), climb];
        people.push(person(id, plan));
    }
    let (centre, native) = ([22, 10, 20], (150, 150));
    Setup { world, bodies, people, ticks: 1400, centre, native, legacy: false, sky: sky_back_lit(), stills: Vec::new() }
}

/// Points of the figures (joints, and along each bone every 0.25 cell) at
/// `tick` and half way on that are inside solid cells by more than 0.1
/// cell, as `tests/pose_clear.rs` counts them; the first few described.
fn buried_points(bodies: &Bodies, w: &World, tick: u64, first: &mut Vec<String>) -> usize {
    let solid = |p: [f32; 3]| fv_body::ground::solid(w, [p[0].floor() as i64, p[1].floor() as i64, p[2].floor() as i64]);
    let e = 0.1;
    let buried = |p: [f32; 3]| solid(p) && [[e, 0.0, 0.0], [-e, 0.0, 0.0], [0.0, e, 0.0], [0.0, -e, 0.0], [0.0, 0.0, e], [0.0, 0.0, -e]].iter().all(|d| solid([p[0] + d[0], p[1] + d[1], p[2] + d[2]]));
    let mut n = 0;
    for frac in [0.0, 0.5] {
        for (f, b) in bodies.figures(Some(w), tick, frac).iter().zip(&bodies.list) {
            for &(a, c, _, _, _) in f.plan.bones() {
                let (pa, pc) = (f.joints[a], f.joints[c]);
                let len = ((pa[0] - pc[0]).powi(2) + (pa[1] - pc[1]).powi(2) + (pa[2] - pc[2]).powi(2)).sqrt();
                let k = (len / 0.25).ceil().max(1.0) as usize;
                for i in 0..=k {
                    let t = i as f32 / k as f32;
                    let p = [pa[0] + (pc[0] - pa[0]) * t, pa[1] + (pc[1] - pa[1]) * t, pa[2] + (pc[2] - pa[2]) * t];
                    if buried(p) { n += 1; if first.len() < 100000 { first.push(format!("tick {tick}+{frac}: body {} {} bone {a}-{c} at {p:.2?}", b.id, mode_name(&b.mode))) } }
                }
                // A bone drawn far longer than any limb's is a pose fault too.
                if len > 12.0 { n += 1; if first.len() < 8 { first.push(format!("tick {tick}+{frac}: body {} bone {a}-{c} {len:.1} cells long", b.id)) } }
            }
        }
    }
    n
}

/// What each climber did this tick that the search shows (for the log and
/// the stills): a reach starting, a test starting, a rejection (slick or
/// crumbled), a slip caught, a slipped foot back on a hold, a mantle.
fn search_events(prev: &[Option<fv_body::climb::Climbing>], bodies: &Bodies, outcomes: &[(u64, Outcome)]) -> Vec<(u64, String)> {
    use fv_body::climb::{self, Phase};
    let mut ev = Vec::new();
    for (b, p) in bodies.list.iter().zip(prev) {
        let name = |l: usize| ["left hand", "right hand", "left foot", "right foot"][l];
        for (id, o) in outcomes {
            let Outcome::Slipped { caught } = o else { continue };
            if *id != b.id { continue }
            let now = if let Mode::Climb(c) = &b.mode { c.limbs } else { [None; 4] };
            let lost: Vec<String> = match p {
                Some(p) => (0..4).filter(|&l| p.limbs[l].is_some() && now[l].is_none()).map(|l| format!("{} off {:?} face {}", name(l), p.limbs[l].unwrap().cell, p.limbs[l].unwrap().face)).collect(),
                None => Vec::new(),
            };
            let why = if lost.is_empty() { "the hold it was reaching for gave way".to_string() } else { lost.join(", ") };
            ev.push((b.id, format!("slip ({}): {why}", if *caught { "caught" } else { "fell" })))
        }
        let Mode::Climb(c) = &b.mode else { continue };
        if let Phase::Move { limb, t, dur, to, from, .. } = &c.phase {
            if dur[0] > 0 && *t == dur[0] + dur[1] + 1 { ev.push((b.id, format!("reach {} to {:?} face {}", name(*limb), to.cell, to.face))) }
            if let Some((l, 0, n)) = climb::testing(c) { ev.push((b.id, format!("test {} on {:?} face {} ({n} ticks)", name(l), to.cell, to.face))) }
            let _ = from;
        }
        if let Some(p) = p {
            // A test's last tick, and the hold not taken: rejected.
            if let (Some((l, k, n)), Phase::Move { to, .. }) = (climb::testing(p), &p.phase) {
                if k + 1 == n && c.limbs[l] != Some(*to) {
                    let crumbled = p.broken.len() < c.broken.len();
                    ev.push((b.id, format!("reject {} {:?} face {}: {}", name(l), to.cell, to.face, if crumbled { "crumbled" } else { "slick" })));
                }
            }
            for l in 2..4 { if p.limbs[l].is_none() && c.limbs[l].is_some() && matches!(p.phase, Phase::Move { from: None, .. }) { ev.push((b.id, format!("recover {} onto {:?}", name(l), c.limbs[l].unwrap().cell))) } }
            if matches!(c.phase, Phase::Mantle { t: 1, .. }) && !matches!(p.phase, Phase::Mantle { .. }) { ev.push((b.id, "mantle".to_string())) }
        }
    }
    ev
}

const FOOD: [usize; 3] = [17, 11, 11];
/// The food: a full cell of grass (5 g dry), as fresh as cut grass is
/// (twice its dry mass of water, ‰): 15 g, two bites.
const FOOD_SHARE: i64 = 1000;
const FOOD_WATER: i64 = 2000;

fn eat_world() -> World {
    let (nx, ny, nz) = (28, 28, 30);
    let t = celsius(15);
    let mut w = World::new(nx, ny, nz, 7, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    ground(&mut w, 4);
    // A stone table, 0.7 m high, 0.3 × 0.3 m; the piece of wood on it.
    for x in FOOD[0] - 1..=FOOD[0] + 1 { for y in FOOD[1] - 1..=FOOD[1] + 1 { for z in 4..FOOD[2] { w.set(x, y, z, stone) } } }
    w.set(FOOD[0], FOOD[1], FOOD[2], Cell::solid_of(GRASS, FOOD_SHARE, FOOD_WATER, t, &subs));
    bond_all(&mut w, natural_bonds);
    w
}

fn eat_setup() -> Setup {
    let world = eat_world();
    // Walks in along (1, −1) and stops with the table just ahead.
    let (fx, fy) = (FOOD[0] as f64 + 0.5, FOOD[1] as f64 + 0.5);
    let stop = (fx - 3.4, fy + 3.4);
    let bodies = vec![Body::new(1, Build::PERSON, 70 * KG, [um(stop.0 - 7.0), um(stop.1 + 7.0), um(4.0)], 50_000_000_000)];
    let take = |c: [usize; 3]| Step::Do(Act::Take { cell: c.map(|v| v as i64), hand: 0 });
    let people = vec![person(1, vec![Step::Wait(12), walk_to(stop.0, stop.1, 1_100), Step::Wait(8), take(FOOD), Step::Wait(6), Step::Do(Act::Eat { hand: 0 }),
                                     Step::Wait(14), walk_to(stop.0 - 6.0, stop.1 + 6.0, 1_100)])];
    let (centre, native) = ([13, 16, 13], (100, 66));
    let eating = |at: u32, bites: u32| move |bs: &Bodies| matches!(&bs.list[0].mode, Mode::Eat(e) if e.tick == at && e.bites == bites);
    let taking = |f: fn(&fv_body::eat::Taking) -> bool| move |bs: &Bodies| matches!(&bs.list[0].mode, Mode::Take(t) if f(t));
    Setup {
        world, bodies, people, ticks: 520, centre, native, legacy: false, sky: sky_behind_camera(),
        stills: vec![
            ("reach", Box::new(taking(|t| t.tick + 3 == t.reach))),
            ("grasp", Box::new(taking(|t| t.tick == t.reach + 1))),
            ("took", Box::new(taking(|t| t.tick + 3 == t.total()))),
            ("raise", Box::new(eating(fv_body::eat::BITE_AT - 5, 0))),
            ("bite", Box::new(eating(fv_body::eat::BITE_AT + 1, 1))),
            ("chew", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Eat(e) if e.bites == 1 && e.tick > fv_body::eat::BITE_AT + 40 && fv_body::eat::jaw(e) >= 900))),
            ("chew-open", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Eat(e) if e.bites == 1 && e.tick > fv_body::eat::BITE_AT + 60 && fv_body::eat::jaw(e) == 0))),
            ("bite2", Box::new(eating(fv_body::eat::BITE_AT + 1, 2))),
        ],
    }
}

fn hug_setup() -> Setup {
    let mut world = World::new(36, 36, 24, 7, celsius(15));
    ground(&mut world, 4);
    bond_all(&mut world, natural_bonds);
    // Along (1, −1), across the screen: they stop 0.4 m apart.
    let bodies = vec![
        Body::new(1, Build::PERSON, 70 * KG, [um(5.0), um(31.0), um(4.0)], 50_000_000_000),
        Body::new(2, Build::PERSON, 60 * KG, [um(31.0), um(5.0), um(4.0)], 50_000_000_000),
    ];
    let people = vec![
        person(1, vec![Step::Wait(12), walk_to(16.6, 19.4, 1_200), Step::Do(Act::Hug { partner: 2 }), Step::Wait(10), walk_to(4.0, 32.0, 1_200)]),
        person(2, vec![Step::Wait(16), walk_to(19.4, 16.6, 1_100), Step::AfterJoint, Step::Wait(16), walk_to(30.0, 12.0, 1_100)]),
    ];
    let (centre, native) = ([18, 18, 11], (124, 80));
    Setup {
        world, bodies, people, ticks: 230, centre, native, legacy: false, sky: sky_behind_camera(),
        stills: vec![
            ("approach", Box::new(|bs: &Bodies| matches!(bs.list[1].mode, Mode::Walk { .. }) && bs.list[1].pos[0] < um(23.0))),
            ("hug", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Joint(j) if j.t == 30))),
            ("part", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Walk { .. }) && bs.list[0].vel[0] < 0 && bs.list[0].pos[0] < um(14.0))),
        ],
    }
}

fn carry_setup() -> Setup {
    let mut world = World::new(44, 44, 30, 7, celsius(15));
    ground(&mut world, 4);
    bond_all(&mut world, natural_bonds);
    // Carried (3, so dressed in yellow against the carrier's red) stands
    // waiting, facing the carrier coming (along (−1, 1)): the carry goes
    // across the screen, seen side-on, the carried body on the far
    // shoulder so it hangs out either side of the carrier's outline.
    let mut carried = Body::new(3, Build::PERSON, 60 * KG, [um(30.0), um(14.0), um(4.0)], 50_000_000_000);
    carried.facing = [707, -707];
    let bodies = vec![Body::new(1, Build::PERSON, 70 * KG, [um(39.0), um(5.0), um(4.0)], 50_000_000_000), carried];
    let people = vec![
        person(1, vec![Step::Wait(12), walk_to(33.5, 10.5, 1_100), Step::Wait(10), Step::Do(Act::Carry { partner: 3 }), Step::Wait(6),
                       walk_to(12.3, 31.7, 1_000), Step::Wait(10), Step::Do(Act::Stand), Step::Wait(30), walk_to(18.0, 26.0, 900)]),
        person(3, vec![Step::AfterJoint, Step::Wait(14), walk_to(3.0, 18.0, 1_200)]),
    ];
    let (centre, native) = ([25, 20, 9], (160, 84));
    let stage = |s: fv_body::joint::Stage, t: u32| move |bs: &Bodies| matches!(&bs.list[0].mode, Mode::Joint(j) if j.stage == s && j.t == t);
    Setup {
        world, bodies, people, ticks: 280, centre, native, legacy: false, sky: sky_behind_camera(),
        stills: vec![
            ("lift", Box::new(stage(fv_body::joint::Stage::Lift, 12))),
            ("carry", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Joint(j) if j.goal.is_some()) && bs.list[0].pos[0] < um(23.0))),
            ("set-down", Box::new(stage(fv_body::joint::Stage::Lower, 14))),
        ],
    }
}

fn animals_setup() -> Setup {
    use fv_body::wild::{Posture, Stage};
    let mut world = World::new(80, 80, 24, 7, celsius(15));
    ground(&mut world, 4);
    bond_all(&mut world, natural_bonds);
    let z = um(4.0);
    let diag = [707, -707];
    let mut deer = Body::new(1, Build::DEER, 25 * KG, [um(22.0), um(34.0), z], 50_000_000_000);
    deer.facing = diag;
    let mut hare = Body::new(2, Build::HARE, 3_500_000_000, [um(12.0), um(62.0), z], 50_000_000_000);
    hare.facing = diag;
    let mut fox = Body::new(3, Build::FOX, 6 * KG, [um(36.0), um(55.0), z], 50_000_000_000);
    fox.facing = diag;
    let posture = |p: Posture| Step::Do(Act::Posture(p));
    let people = vec![
        person(1, vec![Step::Wait(12), posture(Posture::Graze), Step::Wait(70), posture(Posture::Alert), Step::Wait(30), walk_to(50.0, 6.0, 2_500)]),
        person(2, vec![Step::Wait(20), walk_to(26.0, 48.0, 1_000), walk_to(66.0, 8.0, 3_500)]),
        person(3, vec![Step::Wait(30), posture(Posture::Alert), Step::Wait(14),
                       Step::Do(Act::Pounce { target: [um(47.0), um(44.0), z] }), Step::Wait(24), posture(Posture::Curled)]),
    ];
    let pounce = |s: Stage, t: u32| move |bs: &Bodies| matches!(&bs.list[2].mode, Mode::Pounce(p) if p.stage == s && p.t == t);
    let posed = |k: usize, p: Posture| move |bs: &Bodies| matches!(&bs.list[k].mode, Mode::Posture(x) if x.posture == p && x.settled());
    Setup {
        world, bodies: vec![deer, hare, fox], people, ticks: 200, centre: [40, 40, 5], native: (220, 132), legacy: false, sky: sky_behind_camera(),
        stills: vec![
            ("graze", Box::new(posed(0, Posture::Graze))),
            ("hop", Box::new(|bs: &Bodies| bs.list[1].gait.kind == GaitKind::Hop && matches!(bs.list[1].mode, Mode::Walk { .. }) && bs.list[1].pos[0] > um(18.0))),
            ("alert", Box::new(posed(0, Posture::Alert))),
            ("crouch", Box::new(pounce(Stage::Crouch, 5))),
            ("leap", Box::new(pounce(Stage::Flight, 7))),
            ("land", Box::new(pounce(Stage::Land, 1))),
            ("half-bound", Box::new(|bs: &Bodies| bs.list[1].gait.kind == GaitKind::HalfBound && bs.list[1].gait.offsets == GaitKind::HalfBound.offsets().map(|o| o * 1000))),
            ("trot", Box::new(|bs: &Bodies| bs.list[0].gait.kind == GaitKind::Trot && bs.list[0].pos[0] > um(33.0))),
            ("curled", Box::new(posed(2, Posture::Curled))),
        ],
    }
}

fn bird_setup() -> Setup {
    use fv_body::wild::Posture;
    let mut world = World::new(40, 40, 24, 7, celsius(15));
    ground(&mut world, 4);
    // A wooden post, its top 1.6 m up (1.2 m over the ground).
    let subs = world.subs.clone();
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(15), &subs);
    for z in 4..16 { world.set(27, 13, z, wood) }
    bond_all(&mut world, natural_bonds);
    let z = um(4.0);
    let mut tit = Body::new(1, Build::GREAT_TIT, Build::GREAT_TIT.mass, [um(10.5), um(30.5), z], 39_000_000_000);
    tit.facing = [707, -707];
    let posture = |p: Posture| Step::Do(Act::Posture(p));
    let fly = |x: f64, y: f64, z: f64| Step::Do(Act::FlyTo { goal: [um(x), um(y), um(z)] });
    let people = vec![person(1, vec![
        Step::Wait(8), walk_to(13.5, 27.5, 200), posture(Posture::Graze), Step::Wait(30), posture(Posture::Alert), Step::Wait(12),
        fly(27.5, 13.5, 16.0), Step::Wait(4), posture(Posture::Alert), Step::Wait(30), fly(6.5, 34.5, 4.0),
    ])];
    let fly_at = |s: fv_body::fly::Stage, t: u32, bound: Option<bool>| move |bs: &Bodies| matches!(&bs.list[0].mode, Mode::Fly(f) if f.stage == s && f.t == t && bound.is_none_or(|b| f.bound == b));
    use fv_body::fly::Stage as S;
    Setup {
        world, bodies: vec![tit], people, ticks: 260, centre: [20, 20, 7], native: (100, 70), legacy: false, sky: sky_behind_camera(),
        stills: vec![
            ("hop", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Walk { .. }) && bs.list[0].pos[0] > um(12.0))),
            ("peck", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Posture(p) if p.posture == Posture::Graze && p.t == 9))),
            ("crouch", Box::new(fly_at(S::Crouch, 1, None))),
            ("push", Box::new(fly_at(S::Push, 0, None))),
            ("flap", Box::new(fly_at(S::Air, 3, Some(false)))),
            ("bound", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Fly(f) if f.stage == S::Air && f.bound))),
            ("land", Box::new(fly_at(S::Land, 1, None))),
            ("perched", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Posture(p) if p.posture == Posture::Alert && p.settled()) && bs.list[0].pos[2] > um(10.0))),
        ],
    }
}

/// Five bodies on a meadow that die one after another (module docs).
fn death_setup() -> Setup {
    let mut world = World::new(76, 76, 24, 7, celsius(15));
    fv_rot::subs::add_local(&mut world.subs);
    ground(&mut world, 4);
    bond_all(&mut world, natural_bonds);
    let z = um(4.0);
    let (mut list, mut people) = (Vec::new(), Vec::new());
    for (id, build, x, y, at) in [(5u64, Build::MAN, 18.5, 42.5, 40u64), (7, Build::WOMAN, 36.5, 58.5, 60), (1, Build::DEER, 45.5, 40.5, 80), (2, Build::FOX, 36.5, 28.5, 100), (3, Build::HARE, 52.5, 53.5, 120)] {
        let mut b = Body::new(id, build, build.mass, [um(x), um(y), z], build.store_uj());
        b.facing = if id == 7 { [1000, 0] } else { [707, -707] };
        list.push(b);
        people.push(person(id, vec![Step::Wait(at), Step::Die]));
    }
    Setup {
        world, bodies: list, people, ticks: 180, centre: [38, 43, 5], native: (220, 132), legacy: false, sky: sky_behind_camera(),
        stills: vec![("alive", Box::new(|bs: &Bodies| bs.list.len() == 5)), ("all-dead", Box::new(|bs: &Bodies| bs.list.is_empty()))],
    }
}

/// Three people whose muscles let go: in the open, facing a wall, and at the
/// edge of a metre-high block (module docs).
/// Two roe lie down and get up: one to stand, one to be off at once.
fn roe_setup() -> Setup {
    use fv_body::wild::Posture;
    let mut world = World::new(60, 60, 24, 7, celsius(15));
    ground(&mut world, 4);
    bond_all(&mut world, natural_bonds);
    let list: Vec<Body> = [(1u64, 22.0, 34.0), (2, 34.0, 26.0)].into_iter().map(|(id, x, y)| {
        let mut b = Body::new(id, Build::DEER, 25 * KG, [um(x), um(y), um(4.0)], 50_000_000_000);
        b.facing = [707, -707];
        b
    }).collect();
    let bed = || Step::Do(Act::Posture(Posture::Bedded));
    let people = vec![
        person(1, vec![Step::Wait(12), bed(), Step::Wait(30), Step::Do(Act::Stand), Step::Wait(40)]),
        person(2, vec![Step::Wait(24), bed(), Step::Wait(40), walk_to(48.0, 12.0, 1_500)]),
    ];
    let bedding = |k: usize, t: u32| move |bs: &Bodies| matches!(&bs.list[k].mode, Mode::Posture(p) if p.t == t);
    Setup {
        world, bodies: list, people, ticks: 140, centre: [30, 30, 5], native: (160, 96), legacy: false, sky: sky_behind_camera(),
        stills: vec![("knees", Box::new(bedding(0, 16))), ("down", Box::new(bedding(0, 29)))],
    }
}

/// A person and a roe drink from a pool (`Act::Drink`).
fn drink_setup() -> Setup {
    use fv_body::drink::Stage;
    let mut world = World::new(60, 60, 24, 7, celsius(15));
    ground(&mut world, 8);
    // Half a metre deep: in a shallow one the bed shows through, dithered.
    let subs = world.subs.clone();
    let (deep, top) = (Cell::puddle(CELL / 1000, celsius(12), &subs), Cell::puddle(CELL / 1000 * 9 / 10, celsius(12), &subs));
    for y in 0..60usize { for x in 0..60usize {
        let (u, v) = (x as i64 - y as i64, x as i64 + y as i64 - 60);
        if u * u * 5 + v * v < 200 { for z in 3..8 { world.set(x, y, z, if z == 7 { top } else { deep }) } }
    } }
    bond_all(&mut world, natural_bonds);
    let mut bodies = Vec::new();
    for (id, build, x, y, f) in [(1u64, Build::WOMAN, 21.5, 38.5, [707i64, -707i64]), (2, Build::DEER, 42.5, 17.5, [-707, 707])] {
        let mut b = Body::new(id, build, build.mass, [um(x), um(y), um(8.0)], build.store_uj());
        b.facing = f;
        bodies.push(b);
    }
    let people = vec![
        person(1, vec![Step::Wait(10), walk_to(26.2, 33.8, 1_100), Step::Wait(4), Step::Do(Act::Drink { cell: [27, 33, 7], mass: KG * 11 / 100 }), Step::Wait(60)]),
        person(2, vec![Step::Wait(20), walk_to(37.0, 23.0, 900), Step::Wait(6), Step::Do(Act::Drink { cell: [32, 28, 7], mass: KG * 5 / 100 }), Step::Wait(60)]),
    ];
    let at = |k: usize| move |bs: &Bodies| matches!(&bs.list[k].mode, Mode::Drink(d) if d.stage == Stage::Drink && d.t == 45);
    Setup {
        world, bodies, people, ticks: 330, centre: [30, 30, 11], native: (150, 90), legacy: false, sky: sky_behind_camera(),
        stills: vec![("person", Box::new(at(0))), ("roe", Box::new(at(1)))],
    }
}

fn collapse_setup() -> Setup {
    let mut world = World::new(60, 60, 32, std::env::var("CLIMB_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(7), celsius(15));
    fv_rot::subs::add_local(&mut world.subs);
    ground(&mut world, 4);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &world.subs.clone());
    for y in 0..60usize { for x in 0..60usize {
        // Across the picture is x − y: a wall ahead of the one, an edge ahead
        // of the other.
        let (u, v) = (x as i64 - y as i64, x as i64 + y as i64);
        if (7..=9).contains(&u) && (52..=68).contains(&v) { for z in 4..24 { world.set(x, y, z, stone) } }
        if (20..=30).contains(&u) && (46..=72).contains(&v) { for z in 4..14 { world.set(x, y, z, stone) } }
    } }
    bond_all(&mut world, natural_bonds);
    let (mut list, mut people) = (Vec::new(), Vec::new());
    for (id, build, x, y, z, at) in [(5u64, Build::MAN, 20.5, 39.5, 4.0, 30u64), (7, Build::WOMAN, 32.5, 29.5, 4.0, 60), (9, Build::MAN, 44.5, 15.5, 14.0, 90)] {
        let mut b = Body::new(id, build, build.mass, [um(x), um(y), um(z)], build.store_uj());
        b.facing = [707, -707];
        list.push(b);
        people.push(person(id, vec![Step::Wait(at), Step::Die]));
    }
    let on = |id: u64, t: u32| move |bs: &Bodies| bs.list.iter().any(|b| b.id == id && matches!(&b.mode, Mode::Collapse(c) if c.t == t));
    Setup {
        world, bodies: list, people, ticks: 190, centre: [33, 28, 9], native: (200, 130), legacy: false, sky: sky_behind_camera(),
        stills: vec![("knees", Box::new(on(5, 8))), ("folding", Box::new(on(5, 14))), ("wall", Box::new(on(7, 14))), ("edge", Box::new(on(9, 14))), ("all-dead", Box::new(|bs: &Bodies| bs.list.is_empty()))],
    }
}

/// The postures scene (module docs).
fn postures_setup() -> Setup {
    use fv_body::rest::Stage;
    use fv_body::wild::Posture;
    let mut world = World::new(36, 36, 24, 7, celsius(15));
    ground(&mut world, 4);
    // A stone at the feet, 0.28 m ahead: half a cell of stone (1.3 kg, so
    // the hand takes it all).
    let subs = world.subs.clone();
    world.set(12, 23, 4, Cell::solid_of(STONE, 500, 2, celsius(15), &subs));
    bond_all(&mut world, natural_bonds);
    let z = um(4.0);
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [um(10.5), um(25.5), z], 50_000_000_000);
    b.facing = [707, -707];
    let posture = |p: Posture| Step::Do(Act::Posture(p));
    let people = vec![person(1, vec![
        Step::Wait(10), posture(Posture::Stoop), Step::Wait(20), Step::Do(Act::Take { cell: [12, 23, 4], hand: 0 }), Step::Wait(10),
        walk_to(21.5, 14.5, 1_100), Step::Wait(6), posture(Posture::Sit), Step::Wait(30), posture(Posture::Lie), Step::Wait(40), Step::Do(Act::Stand),
    ])];
    let rest = |f: fn(&fv_body::rest::Resting) -> bool| move |bs: &Bodies| matches!(&bs.list[0].mode, Mode::Rest(r) if f(r));
    Setup {
        world, bodies: vec![b], people, ticks: 370, centre: [17, 19, 5], native: (130, 84), legacy: false, sky: sky_behind_camera(),
        stills: vec![
            ("stoop", Box::new(rest(|r| r.posture == Posture::Stoop && r.settled()))),
            ("kneel-down", Box::new(rest(|r| r.posture == Posture::Kneel && r.stage == Stage::Settle && r.t * 2 == r.n))),
            ("kneel-reach", Box::new(rest(|r| r.settled() && r.take.as_ref().is_some_and(|t| t.tick == t.reach)))),
            ("kneel-up", Box::new(rest(|r| r.posture == Posture::Kneel && r.stage == Stage::Rise && r.t * 2 == r.n))),
            ("carry-walk", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Walk { .. }) && bs.list[0].pos[0] > um(15.0))),
            ("sit-down", Box::new(rest(|r| r.posture == Posture::Sit && r.stage == Stage::Settle && r.t * 2 == r.n))),
            ("sit", Box::new(rest(|r| r.posture == Posture::Sit && r.settled()))),
            ("lie", Box::new(rest(|r| r.posture == Posture::Lie && r.settled()))),
            ("get-up", Box::new(rest(|r| r.posture == Posture::Lie && r.stage == Stage::Rise && r.t == r.n / 4))),
            ("get-up-kneel", Box::new(rest(|r| r.posture == Posture::Lie && r.stage == Stage::Rise && r.t * 2 == r.n))),
            ("get-up-stand", Box::new(rest(|r| r.posture == Posture::Lie && r.stage == Stage::Rise && r.t == r.n * 4 / 5))),
            ("arrived", Box::new(|bs: &Bodies| bs.list[0].mode == Mode::Stand && bs.list[0].pos[0] > um(20.0))),
        ],
    }
}

/// The postures caption (the standing rule: say what is simulated and
/// what is drawn).
const POSTURES_CAPTION: [&str; 2] = [
    "Simulated by fv-body: postures and their timing, centre-of-mass drop (gravity's work),",
    "resting rate, weight on ground cells, the take. Pose from that state, drawn by fv-render.",
];

/// What a resting body's sim state says, for the postures caption.
fn rest_state(bs: &Bodies) -> String {
    let b = &bs.list[0];
    let low = if let Mode::Rest(r) = &b.mode { r.low } else { 0 };
    let cells = bs.loads.len();
    let rate = fv_body::rest::rate_permille(b);
    format!("centre of mass down {} cm  resting rate {} per mille of standing  weight on {cells} cell{}", low / 10_000, rate, if cells == 1 { "" } else { "s" })
}

fn walk_fall_setup() -> Setup {
    let (bodies, people) = people();
    Setup {
        world: scene(), bodies, people, ticks: 230,
        // Framed to hold the whole box and a person standing on its highest
        // ground, with room for the label above.
        centre: [NX as i32 / 2, NY as i32 / 2, 5],
        native: (2 * (NX + NY) + 12, NX + NY + 58),
        legacy: true, sky: Sky::afternoon(),
        // Stills: body 1 mid-walk, in the air, flat on the ground, kneeling;
        // body 3 running; the hug.
        stills: vec![
            ("walk", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Walk { .. }) && bs.list[0].pos[0] > um(24.0))),
            ("run", Box::new(|bs: &Bodies| matches!(bs.list[2].mode, Mode::Walk { .. }) && bs.list[2].pos[0] > um(16.0))),
            ("fall", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Fall { .. }) && bs.list[0].pos[2] < um(9.0))),
            ("lie", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Lie { ticks } if ticks == 15))),
            ("get-up", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Lie { ticks } if ticks == 5))),
            ("hug", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Joint(j) if j.t == 20))),
        ],
    }
}

/// Whether a body is free for its next step: standing, or a carrier
/// holding its load still.
fn idle(b: &Body) -> bool {
    match &b.mode {
        Mode::Stand => true,
        Mode::Posture(p) => p.settled(),
        Mode::Rest(r) => r.settled() && r.take.is_none(),
        Mode::Joint(j) => j.role == fv_body::joint::Role::Carrier && j.stage == fv_body::joint::Stage::Hold && j.goal.is_none(),
        _ => false,
    }
}

/// Drive each person through its plan, a step whenever its body is idle
/// (the new scenes). A hug or carry the partner isn't ready for is tried
/// again shortly.
fn drive_plans(ps: &mut [Person], bodies: &mut Bodies, sim: &mut Sim, outcomes: &[(u64, Outcome)], tick: u64, log: &mut Vec<String>, rot: &mut fv_rot::Rot) {
    for (id, o) in outcomes { log.push(format!("tick {tick}: body {id} {o:?}")) }
    for p in ps.iter_mut() {
        let Some(b) = bodies.list.iter().find(|b| b.id == p.id) else { continue };
        if matches!(b.mode, Mode::Joint(_)) { p.joined = true }
        if tick < p.wait_until || p.next >= p.plan.len() || !(idle(b) || fv_body::collapse::down(b)) { continue }
        let falls = !fv_body::collapse::down(b);
        match p.plan[p.next].clone() {
            Step::Wait(n) => { p.wait_until = tick + n; p.next += 1 }
            Step::AfterJoint => if p.joined { p.next += 1 },
            // The muscles let go; once it lies still, flesh.
            Step::Die if falls => {
                assert!(bodies.collapse(p.id, sim));
                log.push(format!("tick {tick}: body {} dies: its muscles let go", p.id));
            }
            Step::Die => {
                let d = bodies.die(p.id, sim).expect("room to lie in, and flesh in the table");
                for (c, coat) in d.flesh.iter().zip(&d.coats) {
                    let at = c.map(|v| v as usize);
                    rot.adopt(sim, at);
                    rot.set_coat(at, *coat);
                }
                log.push(format!("tick {tick}: body {} lies still: {} cells of flesh, fat's line {:.1} MJ, unplaced {:.1} kJ", p.id, d.flesh.len(), joules(d.die_fat_q) / 1e6, joules(d.die_unplaced_q) / 1e3));
                p.next += 1;
            }
            Step::Do(act) => {
                let r = bodies.act(p.id, act.clone(), sim);
                log.push(format!("tick {tick}: body {} {:?} → {:?}", p.id, act, r));
                if r == Some(Outcome::Refused) && matches!(act, Act::Hug { .. } | Act::Carry { .. }) { p.wait_until = tick + 5 } else { p.next += 1 }
            }
        }
    }
}

/// What each hand holds, drawn as a lump at the hand, for the interim
/// overlay only (fv-render draws `Figure::held` itself): its size from its
/// mass.
fn held(bodies: &Bodies, figs: &[Figure]) -> Vec<Capsule> {
    use fv_draw::biped::{L_HAND, R_HAND};
    let mut v = Vec::new();
    for (b, f) in bodies.list.iter().zip(figs) {
        for (k, joint) in [(0, L_HAND), (1, R_HAND)] {
            let Some(h) = &b.hands[k] else { continue };
            // A 3.3 g handful of leaves drawn 10 cm across (loose leaves are
            // about that; drawn no smaller so it reads), scaling with mass.
            let r = 0.5 * (h.mass() as f32 / 3.3e6).cbrt().clamp(0.8, 4.0);
            let colour = match h.substance { LEAVES | GRASS => [80, 140, 60], WOOD | KINDLING => [168, 116, 62], _ => [150, 150, 150] };
            let p = f.joints[joint];
            let at = [p[0] + f.facing[0] * 0.35, p[1] + f.facing[1] * 0.35, p[2] + 0.2];
            v.push(Capsule { a: at, b: at, ra: r, rb: r, colour });
        }
    }
    v
}

// ------------------------------------------------------------ drawing

/// The renderer's iso projection (fv-render/src/shader.wgsl): a world point
/// in cells to screen pixels.
struct Proj { origin: [f32; 2], scale: f32 }

impl Proj {
    fn new(camera: &Camera, width: u32, height: u32) -> Proj {
        let (nw, nh) = (width.div_ceil(camera.scale) as i32, height.div_ceil(camera.scale) as i32);
        let [cx, cy, cz] = camera.centre;
        Proj { origin: [(nw / 2 - 2 * (cx - cy) - 2) as f32, (nh / 2 - (cx + cy - 2 * cz) - 2) as f32], scale: camera.scale as f32 }
    }
    fn at(&self, p: [f32; 3]) -> [f32; 2] {
        [(2.0 * (p[0] - p[1]) + 2.0 + self.origin[0]) * self.scale, (p[0] + p[1] - 2.0 * p[2] + 2.0 + self.origin[1]) * self.scale]
    }
    /// Screen pixels per cell of radius (an iso sphere's outline, about).
    fn px_per_cell(&self) -> f32 { 2.5 * self.scale }
}

/// A capsule to draw: ends, radii (cells), colour.
struct Capsule { a: [f32; 3], b: [f32; 3], ra: f32, rb: f32, colour: [u8; 3] }

fn shade(c: [u8; 3], k: f32) -> [u8; 3] { c.map(|v| (v as f32 * k).clamp(0.0, 255.0) as u8) }

fn capsules(f: &Figure) -> Vec<Capsule> {
    use fv_draw::biped::*;
    let mut v = Vec::new();
    let colour = |p: Part| f.colours[p as usize];
    for &(a, b, ra, rb, part) in f.plan.bones() {
        // Legs a touch darker than the shirt (trousers).
        let c = if [L_HIP, R_HIP, L_KNEE, R_KNEE].contains(&a) { shade(colour(part), 0.62) } else { colour(part) };
        v.push(Capsule { a: f.joints[a], b: f.joints[b], ra: ra * f.size, rb: rb * f.size, colour: c });
    }
    // Overlay extras, not in the plan: neck, hair, shoes, hands.
    let j = &f.joints;
    let fw = [f.facing[0], f.facing[1], 0.0];
    let add = |p: [f32; 3], d: [f32; 3], k: f32| [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k];
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let len = |a: [f32; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    v.push(Capsule { a: j[NECK], b: j[HEAD], ra: 0.04 * f.size, rb: 0.04 * f.size, colour: colour(Part::Skin) });
    // Hair: a cap on the back and top of the head (away from the face),
    // along the head's own up (neck → head).
    let up = { let d = sub(j[HEAD], j[NECK]); let l = len(d); [d[0] / l, d[1] / l, d[2] / l] };
    let hair = add(add(j[HEAD], fw, -0.28), up, 0.25);
    v.push(Capsule { a: hair, b: hair, ra: 0.06 * f.size, rb: 0.06 * f.size, colour: colour(Part::Hair) });
    for (knee, foot) in [(L_KNEE, L_FOOT), (R_KNEE, R_FOOT)] {
        // The shoe points where the shin's forward side does, roughly the facing.
        let shin = sub(j[foot], j[knee]);
        let along = [shin[0] / len(shin), shin[1] / len(shin), shin[2] / len(shin)];
        let toe_dir = { let d = add(fw, along, -(fw[0] * along[0] + fw[1] * along[1])); let l = len(d); [d[0] / l, d[1] / l, d[2] / l] };
        let heel = add(j[foot], toe_dir, -0.25);
        let toe = add(add(j[foot], toe_dir, 1.15), along, 0.15);
        v.push(Capsule { a: heel, b: toe, ra: 0.03 * f.size, rb: 0.025 * f.size, colour: [52, 40, 32] });
    }
    for h in [L_HAND, R_HAND] { v.push(Capsule { a: j[h], b: j[h], ra: 0.03 * f.size, rb: 0.03 * f.size, colour: colour(Part::Skin) }) }
    v
}

/// Whether a point (cells) is hidden from the camera by solid cells: march
/// toward the camera along (1, 1, 1), which keeps the screen position.
fn hidden(w: &World, p: [f32; 3]) -> bool {
    let mut s = 0.35;
    loop {
        let q = [p[0] + s, p[1] + s, p[2] + s];
        if q[0] >= w.nx as f32 || q[1] >= w.ny as f32 || q[2] >= w.nz as f32 { return false }
        if q.iter().all(|&c| c >= 0.0) && ground::solid(w, [q[0] as i64, q[1] as i64, q[2] as i64]) { return true }
        s += 0.4;
    }
}

/// The highest solid top under a point (cells), for shadows.
fn ground_under(w: &World, p: [f32; 3]) -> f32 {
    let (x, y) = (p[0].floor() as i64, p[1].floor() as i64);
    let mut z = (p[2].floor() as i64).min(w.nz as i64 - 1);
    while z >= 0 { if ground::solid(w, [x, y, z]) { return (z + 1) as f32 } z -= 1 }
    0.0
}

/// Draw figures over an RGBA frame (the interim overlay; module docs).
fn draw_figures(px: &mut [u8], width: u32, height: u32, proj: &Proj, figs: &[Figure], extra: Vec<Capsule>, w: &World) {
    let (wi, hi) = (width as i32, height as i32);
    let n = (width * height) as usize;
    let mut depth = vec![f32::NEG_INFINITY; n];
    let mut colour = vec![[0u8; 3]; n];
    let k = proj.px_per_cell();
    // Blob shadows on the ground under each body's middle.
    for f in figs {
        let c = f.joints.first().copied().unwrap_or(f.at);
        let g = ground_under(w, [c[0], c[1], c[2]]);
        let height = (c[2] - g).max(0.0);
        let r = (2.2 - height * 0.05).max(1.0);
        let gp = [c[0], c[1], g];
        if hidden(w, [gp[0], gp[1], gp[2] + 0.01]) { continue }
        let s = proj.at(gp);
        let (rx, ry) = (r * 2.8 * proj.scale, r * 1.4 * proj.scale);
        for y in (s[1] - ry) as i32..=(s[1] + ry) as i32 {
            for x in (s[0] - rx) as i32..=(s[0] + rx) as i32 {
                if x < 0 || y < 0 || x >= wi || y >= hi { continue }
                let d = ((x as f32 + 0.5 - s[0]) / rx).powi(2) + ((y as f32 + 0.5 - s[1]) / ry).powi(2);
                if d > 1.0 { continue }
                let i = (y * wi + x) as usize * 4;
                let a = 0.45 * (1.0 - d * d);
                for ch in 0..3 { px[i + ch] = (px[i + ch] as f32 * (1.0 - a)) as u8 }
            }
        }
    }
    let all = figs.iter().flat_map(capsules).chain(extra);
    {
        for c in all {
            let (sa, sb) = (proj.at(c.a), proj.at(c.b));
            let (da, db) = (c.a[0] + c.a[1] + c.a[2], c.b[0] + c.b[1] + c.b[2]);
            let rmax = c.ra.max(c.rb) * k;
            let (x0, x1) = ((sa[0].min(sb[0]) - rmax).floor() as i32, (sa[0].max(sb[0]) + rmax).ceil() as i32);
            let (y0, y1) = ((sa[1].min(sb[1]) - rmax).floor() as i32, (sa[1].max(sb[1]) + rmax).ceil() as i32);
            let seg = [sb[0] - sa[0], sb[1] - sa[1]];
            let l2 = (seg[0] * seg[0] + seg[1] * seg[1]).max(1e-6);
            for y in y0.max(0)..=y1.min(hi - 1) {
                for x in x0.max(0)..=x1.min(wi - 1) {
                    let q = [x as f32 + 0.5, y as f32 + 0.5];
                    let t = (((q[0] - sa[0]) * seg[0] + (q[1] - sa[1]) * seg[1]) / l2).clamp(0.0, 1.0);
                    let m = [sa[0] + seg[0] * t, sa[1] + seg[1] * t];
                    let d = ((q[0] - m[0]).powi(2) + (q[1] - m[1]).powi(2)).sqrt();
                    let r = c.ra + (c.rb - c.ra) * t;
                    let rp = r * k;
                    if d > rp { continue }
                    let h = (1.0 - (d / rp).powi(2)).max(0.0).sqrt();
                    // Depth key as the renderer's: x + y + z, the front of
                    // the capsule toward the camera.
                    let z = da + (db - da) * t + h * r * 1.732;
                    let i = (y * wi + x) as usize;
                    if z <= depth[i] { continue }
                    let p3 = {
                        let a = [c.a[0] + (c.b[0] - c.a[0]) * t, c.a[1] + (c.b[1] - c.a[1]) * t, c.a[2] + (c.b[2] - c.a[2]) * t];
                        let o = h * r * 0.577;
                        [a[0] + o, a[1] + o, a[2] + o]
                    };
                    if hidden(w, p3) { continue }
                    depth[i] = z;
                    // Light from up and to the left on screen.
                    let lx = (q[0] - m[0]) / rp;
                    let ly = (q[1] - m[1]) / rp;
                    let lit = 0.62 + 0.30 * h - 0.18 * (lx * 0.5 + ly * 0.8);
                    colour[i] = shade(c.colour, lit);
                }
            }
        }
    }
    // Write, with a dark outline round each figure and where one part lies
    // well in front of another.
    let o = (proj.scale as i32 / 2).max(1);
    let outline = [24u8, 20, 22];
    for y in 0..hi {
        for x in 0..wi {
            let i = (y * wi + x) as usize;
            let here = depth[i];
            let mut edge = false;
            let mut near = false;
            for (dx, dy) in [(o, 0), (-o, 0), (0, o), (0, -o)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= wi || ny >= hi { continue }
                let d = depth[(ny * wi + nx) as usize];
                if here == f32::NEG_INFINITY { if d > f32::NEG_INFINITY { near = true } } else if d < here - 2.5 { edge = true }
            }
            let p = i * 4;
            if here > f32::NEG_INFINITY {
                let c = if edge { shade(colour[i], 0.55) } else { colour[i] };
                px[p..p + 3].copy_from_slice(&c);
            } else if near {
                px[p..p + 3].copy_from_slice(&outline);
            }
        }
    }
}

fn label(px: &mut Vec<u8>, width: u32, height: u32, lines: &[&str]) { label_at(px, width, height, 6, lines) }

/// The climb-search caption (the standing rule for the owner's renders:
/// say what is simulated and what is drawn).
const SEARCH_CAPTION: [&str; 2] = [
    "Simulated by fv-body: holds found in the wall's cells, tested, rejected or used;",
    "wet holds felt and rejected; slips from breaking holds; nothing scripted. Drawn by fv-render; caption overlaid.",
];

/// What a climber is doing, for the climb-search caption: read from its
/// climb's phase (the sim's state), with the last event for colour.
fn search_doing(b: &Body, last: &str) -> String {
    use fv_body::climb::{self, Phase};
    let name = |l: usize| ["left hand", "right hand", "left foot", "right foot"][l];
    match &b.mode {
        Mode::Climb(c) => match &c.phase {
            Phase::Move { limb, t, dur, .. } if dur[0] > 0 && *t < dur[0] => format!("looking for a {} hold", name(*limb)),
            Phase::Move { limb, t, dur, .. } if dur[0] > 0 && *t < dur[0] + dur[1] => format!("weight off the {}", name(*limb)),
            Phase::Move { limb, dur, .. } if dur[0] == 0 => format!("{} back: hold rejected ({})", name(*limb), if last.contains("crumbled") { "it crumbled" } else { "too slick" }),
            Phase::Move { limb, .. } => match climb::testing(c) { Some(_) => format!("testing with the {}", name(*limb)), None => format!("reaching with the {}", name(*limb)) },
            Phase::Mantle { .. } => "mantling onto the top".into(),
            Phase::Idle { .. } if c.limbs[2..].iter().any(|h| h.is_none()) => "a foot off: hanging on".into(),
            Phase::Search(_) => "looking for a way up".into(),
            Phase::Idle { .. } => "still".into(),
        },
        m => mode_name(m),
    }
}

fn label_at(px: &mut Vec<u8>, width: u32, height: u32, top: i32, lines: &[&str]) {
    let mut c = fv_render::layers::Canvas { w: width, h: height, px: std::mem::take(px) };
    for (n, s) in lines.iter().enumerate() {
        let y = top + n as i32 * 12;
        let wpx = fv_render::layers::text_width(s, 1);
        c.rect(4, y - 2, wpx + 6, 12, [20, 20, 24]);
        c.text(7, y, s, [225, 225, 225], 1);
    }
    *px = c.px;
}

fn write_png(path: &str, width: u32, height: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(rgba)).expect("write png");
}

fn mode_name(m: &Mode) -> String {
    match m {
        Mode::Stand => "stand".into(), Mode::Walk { speed, .. } => if *speed >= walk::run_speed(Build::PERSON.leg) { "run".into() } else { "walk".into() },
        Mode::Fall { .. } => "fall".into(), Mode::Lie { ticks } => if (*ticks as f32) < pose::GET_UP { "get-up".into() } else { "lie".into() },
        Mode::Climb(_) => "climb".into(), Mode::Eat(_) => "eat".into(), Mode::Take(_) => "take".into(), Mode::Drink(_) => "drink".into(), Mode::Graze(_) => "graze".into(), Mode::Joint(j) => format!("{:?}", j.role).to_lowercase(),
        Mode::Posture(p) => format!("{:?}", p.posture).to_lowercase(),
        Mode::Rest(r) => match r.stage {
            fv_body::rest::Stage::Settle => format!("{:?}-down", r.posture).to_lowercase(),
            fv_body::rest::Stage::Hold => if r.take.is_some() { "kneel-take".into() } else { format!("{:?}", r.posture).to_lowercase() },
            fv_body::rest::Stage::Rise => "get-up".into(),
        },
        Mode::Collapse(c) => if fv_body::collapse::down(&Body { mode: Mode::Collapse(c.clone()), ..Body::new(0, Build::PERSON, 1, [0; 3], 0) }) { "still".into() } else { "collapsing".into() },
        Mode::Pounce(p) => format!("pounce-{:?}", p.stage).to_lowercase(),
        Mode::Fly(f) => if f.stage == fv_body::fly::Stage::Air && f.bound { "fly-bound".into() } else { format!("fly-{:?}", f.stage).to_lowercase() },
    }
}

fn main() {
    let a = args();
    let setup = match a.scene.as_str() {
        "walk-fall" => walk_fall_setup(),
        "climb-search" => search_setup(std::env::var("CLIMB_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(SEARCH_SEED)),
        "climb-wall" => wall_setup(std::env::var("CLIMB_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1)),
        "climb" => climb_setup(std::env::var("CLIMB_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(CLIMB_SEED)),
        "eat" => eat_setup(),
        "hug" => hug_setup(),
        "carry" => carry_setup(),
        "animals" => animals_setup(),
        "bird" => bird_setup(),
        "postures" => postures_setup(),
        "death" => death_setup(),
        "collapse" => collapse_setup(),
        "roe" => roe_setup(),
        "drink" => drink_setup(),
        s => panic!("unknown scene {s:?} (walk-fall, climb, eat, hug, carry, animals)"),
    };
    let Setup { world, bodies: list, people: mut ps, ticks, centre, native, stills, legacy, sky } = setup;
    let ticks = a.ticks.unwrap_or(ticks);
    let mut sim = Sim::new(world, sky);
    let mut bodies = Bodies::default();
    let mut rot = fv_rot::Rot::new();
    for b in list { bodies.add(b) }
    let mut log = Vec::new();
    let wall = a.scene == "climb-wall";
    let search = wall || a.scene == "climb-search";
    let climbs = |bs: &Bodies| bs.list.iter().map(|b| if let Mode::Climb(c) = &b.mode { Some(c.clone()) } else { None }).collect::<Vec<_>>();
    let (mut buried, mut first_buried) = (0usize, Vec::new());
    if a.dry {
        for tick in 0..ticks {
            sim.step();
            let prev = climbs(&bodies);
            let o = bodies.step(&mut sim);
            if search { for (id, e) in search_events(&prev, &bodies, &o) { log.push(format!("tick {tick}: body {id} {e}")) } }
            if legacy { drive(&mut ps, &mut bodies, &mut sim, &o, tick, &mut log) } else { drive_plans(&mut ps, &mut bodies, &mut sim, &o, tick, &mut log, &mut rot) }
            for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
            if search { buried += buried_points(&bodies, &sim.world, sim.world.tick, &mut first_buried) }
            if std::env::var("DUMP").map_or(false, |v| v.split(',').any(|t| t == tick.to_string())) {
                let figs = pose::figures(&bodies.list, Some(&sim.world), sim.world.tick, 0.0);
                for (f, b) in figs.iter().zip(&bodies.list) {
                    println!("DUMP tick {tick} body {} pos {:?} mode {:?}", b.id, b.pos, b.mode);
                    for (i, j) in f.joints.iter().enumerate() { println!("  j{i} {:.2?} hidden {}", j, hidden(&sim.world, *j)) }
                }
            }
        }
        for l in &log { println!("{l}") }
        if search { println!("figure points inside solids (as tests/pose_clear.rs counts them): {buried}"); for f in &first_buried { println!("  {f}") } }
        for b in &bodies.list { println!("body {} at {:?} µm, {}", b.id, b.pos, mode_name(&b.mode)) }
        println!("world books: energy gap {}, mass gap {}", sim.energy_gap(), sim.mass_gap());
        return;
    }
    let camera = Camera { centre, scale: a.scale };
    let (width, height) = ((native.0 as u32 * a.scale).next_multiple_of(2), (native.1 as u32 * a.scale).next_multiple_of(2));
    let mut renderer = Renderer::new_headless(width, height).expect("GPU");
    renderer.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    renderer.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    renderer.set_sky(&sim.sky);
    // `--look b2`: WO30's chosen figure look (B2), drawn at any size.
    if a.b2 { renderer.set_figure_look(fv_render::FigureLook::PixelBare); renderer.min_figure_px = 0.0 }
    let info = renderer.device().adapter_info();
    println!("image {width}×{height}, GPU: {} ({:?}), {} frames a tick at {} fps", info.name, info.backend, a.sub, a.fps);
    let mut viewer = Viewer::new();
    viewer.blend = 0.1;
    let proj = Proj::new(&camera, width, height);
    let mut smoother = Smoother::default();
    if let Some(dir) = std::path::Path::new(&a.out).parent() { if !dir.as_os_str().is_empty() { std::fs::create_dir_all(dir).expect("output directory") } }
    let stem = a.out.trim_end_matches(".mp4").to_string();
    let mut ff = Process::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{width}x{height}"), "-r", &a.fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", &a.out])
        .stdin(Stdio::piped()).spawn().expect("start ffmpeg");
    let mut stills_left = stills;
    // climb-search: stills of the search's events (the first of each kind,
    // a few ticks after it starts), due at (tick, name).
    let mut due: Vec<(u64, String)> = Vec::new();
    let mut taken: Vec<&'static str> = Vec::new();
    let mut doing: Vec<String> = vec![String::new(); bodies.list.len()];
    let mut frames = 0;
    let t0 = std::time::Instant::now();
    for tick in 0..ticks {
        sim.step();
        let prev = climbs(&bodies);
        let o = bodies.step(&mut sim);
        if search {
            for (id, e) in search_events(&prev, &bodies, &o) {
                log.push(format!("tick {tick}: body {id} {e}"));
                if let Some(k) = bodies.list.iter().position(|b| b.id == id) { doing[k] = e.clone() }
                // Which event, and how many ticks on its still is taken.
                let kind = [("reach", "", "reach", 3), ("test", "", "test", 2), ("reject", "slick", "reject-slick", 2), ("reject", "crumbled", "reject-crumbled", 2),
                            ("slip (caught): left foot", "", "slip", 1), ("slip (caught): right foot", "", "slip", 1), ("recover", "", "recover", 1), ("mantle", "", "mantle", 24), ("mantle", "", "on-top", 41)];
                // A rejection's still: only one where the limb goes back to its old hold.
                let back = bodies.list.iter().find(|b| b.id == id).is_some_and(|b| matches!(&b.mode, Mode::Climb(c) if fv_body::climb::rejecting(c)));
                for (prefix, has, name, after) in kind {
                    if prefix == "reject" && !back { continue }
                    if e.starts_with(prefix) && e.contains(has) && !taken.contains(&name) { taken.push(name); due.push((tick + after, format!("{name}-body{id}"))) }
                }
            }
        }
        if legacy { drive(&mut ps, &mut bodies, &mut sim, &o, tick, &mut log) } else { drive_plans(&mut ps, &mut bodies, &mut sim, &o, tick, &mut log, &mut rot) }
        for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
        let view = viewer.view_sim(&sim);
        if tick < 10 { continue } // the light settles
        // With the overlay, the terrain changes only per tick: render it
        // once (no figures), draw the figures over it `sub` times.
        let base = if a.overlay { renderer.set_living(Living::default()); Some(renderer.render(&view, &camera)) } else { None };
        let mut still: Option<String> = if a.stills { stills_left.iter().position(|(_, f)| f(&bodies)).map(|k| stills_left[k].0.to_string()) } else { None };
        if a.stills { if let Some(k) = due.iter().position(|d| d.0 == tick) { still = Some(due.remove(k).1) } }
        for s in 0..a.sub {
            let frac = s as f32 / a.sub as f32;
            let figs: Vec<Figure> = smoother.figures(&bodies.list, Some(&sim.world), sim.world.tick, frac);
            let extra = if a.overlay { held(&bodies, &figs) } else { Vec::new() };
            let modes: Vec<String> = bodies.list.iter().map(|b| format!("{}:{}", b.id, mode_name(&b.mode))).collect();
            let line2 = format!("t {:.2} s  {}", (tick as f32 + frac) * 0.05, modes.join(" "));
            // climb-search: what each climber is doing, from the sim.
            let line3 = bodies.list.iter().zip(&doing).map(|(b, d)| format!("{}: {}", b.id, search_doing(b, d))).collect::<Vec<_>>().join("  |  ");
            let mut px = if let Some(base) = &base {
                let mut px = base.clone();
                draw_figures(&mut px, width, height, &proj, &figs, extra, &sim.world);
                label(&mut px, width, height, &["fv-body record_body - figures: interim overlay (fv-render doesn't draw Living yet)", &line2]);
                px
            } else {
                // fv-render draws the figures and what their hands hold.
                renderer.set_living(Living { tick: sim.world.tick, figures: figs, covers: rot.covers(&sim), ..Default::default() });
                let mut px = renderer.render(&view, &camera);
                if wall {
                    mark_holds(&mut px, width, height, &proj, &bodies, &sim.world);
                    let mut lines = vec![format!("SHOWN: simulated by fv-body{}", std::env::var("CLIP_NOTE").map(|n| format!(" ({n})")).unwrap_or_default())];
                    lines.push("Overlaid: text; dots = holds it weighs up, yellow = picked".into());
                    lines.push(format!("t {:.2} s", (tick as f32 + frac) * 0.05));
                    lines.push(line3.trim_start_matches("1: ").to_string());
                    label(&mut px, width, height, &lines.iter().map(String::as_str).collect::<Vec<_>>());
                } else if search && a.b2 {
                    // A narrow picture: each climber's line on its own.
                    let mut lines = vec!["SHOWN: simulated by fv-body; text overlaid", line2.as_str()];
                    lines.extend(line3.split("  |  "));
                    label(&mut px, width, height, &lines);
                } else if search {
                    label(&mut px, width, height, &[SEARCH_CAPTION[0], SEARCH_CAPTION[1], &line2, &line3]);
                } else if a.scene == "death" {
                    label(&mut px, width, height, &["SIMULATED: bodies, and their flesh and where it lies (fv-body); coats (fv-rot)", "SCRIPTED: when each dies (nothing kills it). OVERLAID: text", "NOT SHOWN: the animals' fall (one tick)", &line2]);
                } else if a.scene == "collapse" {
                    label(&mut px, width, height, &["SIMULATED: how they come down, where they stop, their flesh (fv-body)", "SCRIPTED: when each dies (nothing kills it). DRAWN ONLY: the arms. OVERLAID: text", &line2]);
                } else if a.scene == "roe" {
                    label(&mut px, width, height, &["SIMULATED: when each is down, its weight on the ground (fv-body)", "DRAWN ONLY: the order it goes down and gets up in. SCRIPTED: when", &line2]);
                } else if a.scene == "drink" {
                    let had = |id: u64| bodies.list.iter().find(|b| b.id == id).map_or(0, |b| b.gut_water / 1_000_000);
                    let line3 = format!("drunk (simulated): person {} g, roe {} g", had(1), had(2));
                    label(&mut px, width, height, &["SIMULATED: the walk, water leaving the pool", "SCRIPTED: when each drinks, and how much", "DRAWN ONLY: hands, heads. OVERLAID: text", &line2, &line3]);
                } else if a.scene == "postures" {
                    let line3 = rest_state(&bodies);
                    label(&mut px, width, height, &[POSTURES_CAPTION[0], POSTURES_CAPTION[1], &line2, &line3]);
                } else {
                    let line1 = format!("fv-body record_body --scene {}: figures drawn by fv-render", a.scene);
                    label(&mut px, width, height, &[&line1, &line2]);
                }
                px
            };
            let px = &mut px;
            ff.stdin.as_mut().unwrap().write_all(px).expect("write to ffmpeg");
            frames += 1;
            if s == 0 { if let Some(name) = &still {
                let path = format!("{stem}-t{tick:04}-{name}.png");
                write_png(&path, width, height, px);
                println!("still {path}");
            }}
        }
        if let Some(name) = still { stills_left.retain(|(n, _)| *n != name.as_str()); }
    }
    drop(ff.stdin.take());
    ff.wait().expect("ffmpeg");
    for l in &log { println!("{l}") }
    println!("{} ({frames} frames, {:.1} s of world time) in {:.0} s", a.out, ticks as f32 * 0.05, t0.elapsed().as_secs_f32());
    println!("world books: energy gap {}, mass gap {}", sim.energy_gap(), sim.mass_gap());
}
