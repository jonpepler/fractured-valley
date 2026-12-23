//! Getting up is drawn as a body moves (view only, `pose`): from lying on
//! the back, sitting and kneeling (`Act::Posture`, then `Act::Stand`), and
//! after a fall (lying face down, then up), every drawn frame at a quarter
//! of a tick keeps the limbs their lengths, no joint jumps (moves more than
//! 15 cm in a tick, 3 m/s, getting up from a posture; 35 cm after a fall,
//! whose whole get-up the sim gives one second, `pose::GET_UP`: the head
//! goes from the hands-and-feet tuck to standing in 0.4 s, and peaks at
//! about 32 cm a tick), and no point of the figure is inside the stone. Scenes are laid out in decimetres (`common`).

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::pose::K;
use fv_body::wild::Posture;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_draw::biped::*;

const KG: i64 = 1_000_000_000;
/// A joint's most travel in a tick, 10 cm units: from a posture (15 cm),
/// after a fall (35 cm).
const JUMP: f32 = 1.5;
const JUMP_FALL: f32 = 3.5;

fn field() -> World {
    let mut w = common::world(40, 12, 40, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..4 { for y in 0..12 { for x in 0..40 { common::set(&mut w, x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w
}

fn d(a: [f32; 3], b: [f32; 3]) -> f32 { ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() }

/// Whether `p` (cells) is inside solid matter by more than 1 cm.
fn buried(w: &World, p: [f32; 3]) -> bool {
    let e = 0.1 * K;
    let at = |o: [f32; 3]| ground::solid(w, [(p[0] + o[0]).floor() as i64, (p[1] + o[1]).floor() as i64, (p[2] + o[2]).floor() as i64]);
    at([0.0; 3]) && [[e, 0.0, 0.0], [-e, 0.0, 0.0], [0.0, e, 0.0], [0.0, -e, 0.0], [0.0, 0.0, e], [0.0, 0.0, -e]].iter().all(|o| at(*o))
}

/// The limbs: (root, middle, end) for each arm and leg.
const LIMBS: [[usize; 3]; 4] = [[L_SHOULDER, L_ELBOW, L_HAND], [R_SHOULDER, R_ELBOW, R_HAND], [L_HIP, L_KNEE, L_FOOT], [R_HIP, R_KNEE, R_FOOT]];

/// Checks frames of body 1 as they come: limb lengths against the first
/// frame's, travel per tick, buried points. Joints in units (10 cm).
#[derive(Default)]
struct Watch { jump: f32, lengths: Vec<f32>, last: Option<(f32, Vec<[f32; 3]>)>, frames: usize, worst_jump: f32, worst_len: f32 }

impl Watch {
    fn see(&mut self, bodies: &Bodies, w: &World, tick: u64, what: &str) {
        for q in 0..4 {
            let frac = q as f32 / 4.0;
            let f = &bodies.figures(Some(w), tick, frac)[0];
            for (a, c, _, _, _) in f.plan.bones() {
                let (pa, pc) = (f.joints[*a], f.joints[*c]);
                let n = (d(pa, pc) / (0.25 * K)).ceil().max(1.0) as usize;
                for i in 0..=n {
                    let t = i as f32 / n as f32;
                    let p = [0, 1, 2].map(|k| pa[k] + (pc[k] - pa[k]) * t);
                    assert!(!buried(w, p), "{what}: tick {tick}+{frac}: bone {a}-{c} buried at {p:?}");
                }
            }
            let j: Vec<[f32; 3]> = f.joints.iter().map(|p| p.map(|v| v / K)).collect();
            let lens: Vec<f32> = LIMBS.iter().flat_map(|l| [d(j[l[0]], j[l[1]]), d(j[l[1]], j[l[2]])]).collect();
            if self.lengths.is_empty() { self.lengths = lens.clone() }
            for (k, (a, b)) in lens.iter().zip(&self.lengths).enumerate() {
                self.worst_len = self.worst_len.max((a - b).abs());
                assert!((a - b).abs() < 1e-3, "{what}: tick {tick}+{frac}: limb bone {k} is {a}, was {b}");
            }
            let t = tick as f32 + frac;
            if let Some((t0, prev)) = &self.last {
                for (k, (a, b)) in j.iter().zip(prev).enumerate() {
                    let per_tick = d(*a, *b) / (t - t0);
                    self.worst_jump = self.worst_jump.max(per_tick);
                    assert!(per_tick <= self.jump, "{what}: tick {tick}+{frac}: joint {k} moved {per_tick} units a tick, {b:?} to {a:?}");
                }
            }
            self.last = Some((t, j));
            self.frames += 1;
        }
    }
}

fn step(sim: &mut Sim, bodies: &mut Bodies) -> Vec<(u64, Outcome)> {
    bodies.write_loads(&mut sim.world);
    sim.step();
    bodies.step(sim)
}

/// Down into each posture, held, then up: the rise is drawn whole.
#[test]
fn getting_up_from_a_posture_keeps_the_limbs_and_moves_smoothly() {
    for p in [Posture::Lie, Posture::Sit, Posture::Kneel] {
        let mut sim = Sim::new(field(), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, Build::PERSON, 70 * KG, [12 * DM + 50_000, 6 * DM + 50_000, 4 * DM], 50_000_000_000));
        let mut watch = Watch { jump: JUMP, ..Watch::default() };
        let what = format!("{p:?}");
        assert_eq!(bodies.act(1, Act::Posture(p), &mut sim), None, "{what}");
        let mut rose = 0;
        let mut asked = false;
        for _ in 0..400 {
            let out = step(&mut sim, &mut bodies);
            watch.see(&bodies, &sim.world, sim.world.tick, &what);
            if !asked && out.iter().any(|o| matches!(o.1, Outcome::Posed(_))) {
                assert_eq!(bodies.act(1, Act::Stand, &mut sim), None, "{what}");
                asked = true;
            }
            if asked { rose += 1 }
            if asked && matches!(bodies.list[0].mode, Mode::Stand) { break }
        }
        assert!(matches!(bodies.list[0].mode, Mode::Stand), "{what}: up");
        for _ in 0..5 { step(&mut sim, &mut bodies); watch.see(&bodies, &sim.world, sim.world.tick, &what) }
        eprintln!("{what}: rose in {rose} ticks; {} frames; fastest joint {:.2} units a tick; limbs within {:.1e}", watch.frames, watch.worst_jump, watch.worst_len);
    }
}

/// A fall onto the stone, lying face down, then up as `Mode::Lie` ends.
#[test]
fn getting_up_after_a_fall_keeps_the_limbs_and_moves_smoothly() {
    let mut sim = Sim::new(field(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [12 * DM + 50_000, 6 * DM + 50_000, 6 * DM], 50_000_000_000);
    b.mode = Mode::Fall { from_z: b.pos[2] };
    bodies.add(b);
    let mut watch = Watch { jump: JUMP_FALL, ..Watch::default() };
    let (mut lay, mut up) = (false, false);
    for _ in 0..300 {
        let out = step(&mut sim, &mut bodies);
        let lying = matches!(bodies.list[0].mode, Mode::Lie { .. });
        lay |= lying;
        // From the first lying frame (the fall's own landing blend is the
        // smoother's) to a few ticks standing.
        if lay { watch.see(&bodies, &sim.world, sim.world.tick, "after a fall") }
        if out.iter().any(|o| o.1 == Outcome::Up) { up = true }
        if up && watch.frames > 0 && matches!(bodies.list[0].mode, Mode::Stand) {
            for _ in 0..5 { step(&mut sim, &mut bodies); watch.see(&bodies, &sim.world, sim.world.tick, "after a fall") }
            break;
        }
    }
    assert!(lay && up, "it fell, lay and got up");
    eprintln!("after a fall: {} frames; fastest joint {:.2} units a tick; limbs within {:.1e}", watch.frames, watch.worst_jump, watch.worst_len);
}

/// Standing side-on beside a ledge at every height and distance, a person
/// keeps their limbs' length: clear of the rock, a hand is moved aside, not
/// flung away (it was once drawn 2.7 m off).
#[test]
fn a_person_standing_by_a_ledge_keeps_their_arms() {
    let mut longest = 0f32;
    for ledge in 6..20usize {
        let mut w = common::world(16, 14, 40, 8, celsius(15));
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
        for x in 0..16 { for y in 0..14 { for z in 0..4 { common::set(&mut w, x, y, z, stone) } } }
        for x in 0..16 { for z in 4..36 { for y in 0..5 { common::set(&mut w, x, y, z, stone) } } common::set(&mut w, x, 5, ledge, stone) }
        for away in 0..12i64 { for facing in [[1000, 0], [-1000, 0], [0, 1000], [0, -1000], [707, 707]] {
            let mut b = Body::new(1, Build::PERSON, 70_000_000_000, [8 * common::DM, 6 * common::DM + 20_000 + away * 15_000, 4 * common::DM], 50_000_000_000);
            b.facing = facing;
            let free = pose::figures(std::slice::from_ref(&b), None, 5, 0.0).remove(0);
            let f = pose::figures(std::slice::from_ref(&b), Some(&w), 5, 0.0).remove(0);
            for &(p, q, ..) in f.plan.bones() {
                if p == q { continue }
                let l = |j: &[[f32; 3]]| (0..3).map(|k| (j[p][k] - j[q][k]).powi(2)).sum::<f32>().sqrt();
                let k = l(&f.joints) / l(&free.joints);
                longest = longest.max(k);
                assert!(k < 1.2, "ledge {ledge}, {away}, {facing:?}: bone {p}-{q} drawn {k:.2} times its length");
            }
        } }
    }
    eprintln!("longest bone {longest:.2} times its length");
}
