//! People and animals whose minds choose when they get up (`fv_body::Rise`,
//! WO24, 24 Dec): asked at any moment, dazed, falling, fainted or already
//! getting up; the ground dug from under them; saved and loaded in between.
//! `RISING=n` plays n worlds instead of the usual few.

use fv_body::body::*;
use fv_body::wounds::{Cause, Depth, Faint, Site, Wounds};
use fv_body::{collapse::GETS_UP, save, Act, Bodies};
use fv_core::cell::Cell;
use fv_core::rng::hash;
use fv_core::sim::Sim;

const DM: i64 = fv_core::substance::CELL_MM * 1_000;
const SIDE: i64 = 24;
const TICKS: u32 = 1_500;
/// The longest a fall leaves one dazed (`fall`: 20 + 2 × 1,000 ‰ of harm), ticks,
/// and a little over.
const DAZED: u32 = 2_100;

struct Dice { seed: u64, n: u64 }
impl Dice {
    fn below(&mut self, n: u64) -> u64 { self.n += 1; hash(self.seed, self.n, 0x7269_7365, 0) % n }
    fn one_in(&mut self, n: u64) -> bool { self.below(n) == 0 }
}

/// What we know of one of them.
#[derive(Clone, Default)]
struct Seen { asked: Option<u32>, helpless: u32 }

#[derive(Default, Debug)]
struct Tally { asked: u32, up: u32, refused: u32, dug: u32, loads: u32, faints: u32, falls: u32, fainted_rising: u32 }

fn lies(b: &Body) -> bool { matches!(b.mode, Mode::Lie { .. } | Mode::Collapse(_)) }

fn books(sim: &Sim, bodies: &Bodies, at: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{at}: the world's books");
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "{at}: {}'s books", b.id) }
}

/// The ground under it is dug away, and booked as taken.
fn dig(sim: &mut Sim, b: &Body) {
    let (cx, cy, z) = (b.pos[0].div_euclid(DM), b.pos[1].div_euclid(DM), b.pos[2].div_euclid(DM));
    for x in (cx - 8).max(0)..=(cx + 8).min(SIDE - 1) { for y in (cy - 8).max(0)..=(cy + 8).min(SIDE - 1) { for z in (z - 2).max(1)..z.min(sim.world.nz as i64) {
        let (x, y, z) = (x as usize, y as usize, z as usize);
        if sim.world.get(x, y, z).solid_mass().0 > 0 { let air = *sim.world.get(1, 1, sim.world.nz - 2); sim.world.set(x, y, z, Cell { ..air }) }
    } } }
    let (e, m) = (sim.energy_gap(), sim.mass_gap());
    sim.books.commands += e;
    sim.books.commands_mass += m;
}

fn play(seed: u64, sum: &mut Tally) {
    let mut d = Dice { seed, n: 0 };
    let mut sim = fv_wasm::sandbox::scene("ground", SIDE as usize, SIDE as usize, 40, seed).unwrap();
    let mut bodies = Bodies::default();
    let top = (0..40).find(|&z| sim.world.get(1, 1, z).solid_mass().0 == 0).unwrap() as i64;
    for id in 1..=3u64 {
        let build = [Build::MAN, Build::WOMAN, Build::DEER, Build::FOX][d.below(4) as usize];
        let z = top + [0, 3, 10, 20][d.below(4) as usize];
        let at = [(4 + d.below(16) as i64) * DM + DM / 2, (id as i64 * 6) * DM + DM / 2, z * DM];
        bodies.add(Body::new(id, build, build.mass, at, build.store_uj()));
        let b = bodies.list.last_mut().unwrap();
        if z > top { b.mode = Mode::Fall { from_z: z * DM } }
        if !d.one_in(5) { b.rise = Rise::Chosen }
    }
    let mut seen = vec![Seen::default(); 3];
    for t in 0..TICKS {
        for i in 0..3 {
            let at = format!("world {seed}, tick {t}, body {}", i + 1);
            let id = bodies.list[i].id;
            if d.one_in(400) { let site = [Site::Leg, Site::Arm, Site::Chest][d.below(3) as usize]; bodies.wound(id, Cause::Blade, site, Depth::Cut, &sim); }
            let b = &mut bodies.list[i];
            let whole = Wounds::volume((b.build.mass / 1_000_000) as u32, fv_body::wounds::species(&b.build));
            if b.faint == Faint::No && d.one_in(500) { b.wounds.lost_ul = whole * 301; sum.faints += 1 }
            if b.faint == Faint::Down && d.one_in(100) { b.wounds.lost_ul = whole * 100 }
            if d.one_in(600) { let b = bodies.list[i].clone(); dig(&mut sim, &b); sum.dug += 1 }
            if d.one_in(40) {
                let b = &bodies.list[i];
                let (can, down) = (b.can_rise(), lies(b) || matches!(b.mode, Mode::Fall { .. }) || b.faint != Faint::No);
                let was = format!("{:?}, {:?}, {:?}", b.mode, b.faint, b.rise);
                let o = bodies.act(id, Act::Stand, &mut sim);
                if down {
                    assert_eq!(o != Some(Outcome::Refused), can, "{at}: can_rise says {can}, Stand gave {o:?} ({was})");
                    if can { sum.asked += 1; seen[i] = Seen { asked: Some(t), ..Default::default() } } else { sum.refused += 1 }
                }
            }
        }
        if d.one_in(50) {
            let back = save::decode(&save::encode(&bodies)).unwrap();
            assert_eq!(back.digest(), bodies.digest(), "world {seed}, tick {t}: a save loads as something else");
            assert_eq!(format!("{:?}", back.list), format!("{:?}", bodies.list), "world {seed}, tick {t}");
            bodies = back;
            sum.loads += 1;
        }
        let before = bodies.list.clone();
        sim.world.tick += 1;
        let out = bodies.step(&mut sim);
        for (i, was) in before.iter().enumerate() {
            let (b, s) = (&bodies.list[i], &mut seen[i]);
            let at = format!("world {seed}, tick {t}, body {} ({:?})", i + 1, b.build.plan);
            let up = out.iter().any(|o| o.0 == b.id && o.1 == Outcome::Up);
            if out.iter().any(|o| o.0 == b.id && matches!(o.1, Outcome::Fell { .. })) { sum.falls += 1; s.asked = None }
            if matches!(b.mode, Mode::Fall { .. }) { s.asked = None }
            if b.rise == Rise::ByItself { continue }
            // (He may be up and, his blood counted at the end of the tick, down again.)
            let faints = was.faint == Faint::No && b.faint == Faint::Down;
            if lies(was) && (!lies(b) && !matches!(b.mode, Mode::Fall { .. }) || up && faints) {
                let asked = s.asked.take().unwrap_or_else(|| panic!("{at}: got up unasked, {:?} to {:?}", was.mode, b.mode));
                assert!(up, "{at}: up, and nothing said so");
                assert_eq!(b.rise, Rise::Chosen, "{at}: once up");
                assert_eq!(t - asked, GETS_UP, "{at}: ticks to get up");
                sum.up += 1;
            } else { assert!(!up, "{at}: said to be up, but {:?}", b.mode) }
            // One who faints on the way up has to choose again (WO24, c10ba95).
            if b.faint != Faint::No && s.asked.take().is_some() { sum.fainted_rising += 1 }
            // Awake and down, it can rise before long, or it lies there for good.
            s.helpless = if lies(b) && b.faint == Faint::No && s.asked.is_none() && !b.can_rise() { s.helpless + 1 } else { 0 };
            assert!(s.helpless < DAZED, "{at}: awake but can never rise, {:?}", b.mode);
        }
        if t % 20 == 0 { books(&sim, &bodies, &format!("world {seed}, tick {t}")) }
    }
}

#[test]
fn nobody_gets_up_unasked() {
    let n = std::env::var("RISING").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
    let mut sum = Tally::default();
    for seed in 1..=n { play(seed, &mut sum) }
    eprintln!("{n} worlds: {sum:?}");
    assert!(sum.up > 0 && sum.refused > 0 && sum.loads > 0 && sum.dug > 0 && sum.faints > 0, "{sum:?}");
}
