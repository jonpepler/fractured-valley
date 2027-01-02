//! What falls gets its motion from its fall, and from nothing else (bug 89); and it does fall, and
//! comes to rest. At any cell size.

use fv_core::{bodies::Vector, cell::Cell, rad::Sky, scene::{bond_all, natural_bonds}, sim::Sim, substance::*, units::*, world::World};
use std::sync::OnceLock;

/// How a fall went. J, ticks and m.
#[derive(Clone, Debug)]
struct Fall { gave: f64, from_heat: f64, by: u64, raised: f64, raised_late: f64, awake: Option<u64>, ticks: u64, top: f64 }

/// What falling things gain in motion, gravity must have given them: the heat their fall leaves
/// in them may only grow. (The energy books can't see this: they balance too when the solver
/// takes its motion from a piece's heat.) Watched every tick on the booked figures, all pieces
/// together, as one may hand its motion to another. Raising a piece out of what it landed too
/// deep in takes back what the extra depth gave: that is counted apart (`raised`).
fn fall(name: &str, sim: &mut Sim, ticks: u64) -> Fall {
    let mut of = std::collections::BTreeMap::<u64, (i64, i64)>::new();
    let (mut high, mut fell, mut gave, mut awake, mut by, mut raised) = (i64::MIN, 0i64, 0i64, None, 0, Vec::new());
    for tick in 0..ticks {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{name}: books at tick {tick}");
        for p in &sim.bodies.pieces { of.insert(p.id, (p.gravity_work, p.gravity_work - p.kinetic)); }
        let heat = of.values().map(|v| v.1).sum::<i64>() + sim.bodies.raised;
        gave = gave.max(of.values().map(|v| v.0).sum());
        high = high.max(heat);
        if high - heat > fell { (fell, by) = (high - heat, tick) }
        if sim.bodies.in_flight() { awake = Some(tick) }
        raised.push(sim.bodies.raised);
    }
    let j = |v: i64| v as f64 / 1e6;
    let late = raised[raised.len() - 1] - raised[raised.len() - 11];
    let f = Fall { gave: j(gave), from_heat: j(fell), by, raised: j(*raised.last().unwrap()), raised_late: j(late), awake, ticks, top: top(sim) };
    eprintln!("{name}: {f:.4?}; speeds cut {} times", sim.bodies.unpaid);
    f
}

/// The highest matter there is, in the grid or loose, m above the floor.
fn top(sim: &Sim) -> f64 {
    let w = &sim.world;
    let grid = (0..w.nz).rev().find(|&z| (0..w.ny).any(|y| (0..w.nx).any(|x| w.get(x, y, z).substance != NONE))).map_or(0, |z| z + 1);
    let loose = sim.bodies.cells().map(|(p, _, _)| p[2] as f64).fold(0.0, f64::max);
    (grid as f64 * CELL_MM as f64 / 1_000.0).max(loose) - 0.4
}

impl Fall {
    /// A thousandth of what gravity gave is allowed for rounding.
    fn paid_for(&self, name: &str) { assert!(self.from_heat <= self.gave / 1_000.0, "{name}: {:.3} J of its motion came from its heat, by tick {}; gravity gave {:.1} J", self.from_heat, self.by, self.gave) }
    /// It came down: nothing is left more than `top` m above the floor, and gravity gave at
    /// least `gave` J.
    fn came_down(&self, name: &str, top: f64, gave: f64) { assert!(self.top <= top && self.gave >= gave, "{name}: its top is {:.2} m up, and gravity gave {:.0} J: not down", self.top, self.gave) }
    /// And it lies still: nothing awake in the last ten ticks, nor raised any more. In all it was
    /// raised by no more than `raised` J, with 10 cm cells and with 5 cm ones (about one and a half
    /// times what was measured; big things sink deeper with 5 cm ones: bug 90).
    fn rests(&self, name: &str, raised: [f64; 2]) {
        let raised = raised[(CELL_MM < 100) as usize];
        assert!(self.awake.is_none_or(|t| t + 10 < self.ticks), "{name}: awake till tick {:?} of {}", self.awake, self.ticks);
        assert!(self.raised_late.abs() < 1e-9 && self.raised <= raised, "{name}: raised by {:.2} J, {:.2} in the last ten ticks", self.raised, self.raised_late);
    }
}

/// Things of 10 cm blocks on a stone floor four blocks thick, whatever the cells' size.
struct Blocks { w: World, k: usize }
impl Blocks {
    fn new(x: usize, y: usize, high: usize) -> Blocks {
        let k = 100 / CELL_MM as usize;
        let mut b = Blocks { w: World::new(x * k, y * k, high * k, 1, celsius(18)), k };
        for y in 0..y { for x in 0..x { for z in 0..4 { b.put([x, y, z], STONE, 2) } } }
        b
    }
    fn cells(&self, c: [usize; 3]) -> Vec<[usize; 3]> { let k = self.k; (0..k * k * k).map(|i| [c[0] * k + i % k, c[1] * k + i / k % k, c[2] * k + i / k / k]).collect() }
    fn put(&mut self, c: [usize; 3], sub: u8, wet: i64) {
        let subs = self.w.subs.clone();
        let cell = if sub == NONE { Cell::air(celsius(18), &subs) } else { Cell::solid_of(sub, 1000, wet, celsius(18), &subs) };
        for q in self.cells(c) { self.w.set(q[0], q[1], q[2], cell) }
    }
    fn bond(&mut self) { bond_all(&mut self.w, natural_bonds) }
    /// Lets go of these, each a piece of its own blocks.
    fn let_go(self, loose: &[Vec<[usize; 3]>]) -> Sim {
        let cells: Vec<Vec<[usize; 3]>> = loose.iter().map(|p| p.iter().flat_map(|c| self.cells(*c)).collect()).collect();
        let mut s = Sim::new(self.w, Sky::NIGHT);
        for c in cells { let mut t = Default::default(); s.bodies.detach(&mut s.world, &c, &mut t); s.books.record(&t); }
        s
    }
}

/// A tree 6 m tall, cut at its foot, topples off its stump: once for both tests of it.
fn felled_tree() -> &'static Fall {
    static TREE: OnceLock<Fall> = OnceLock::new();
    TREE.get_or_init(|| {
        // (Room for it to land inside the world: one that lies partly past its side is tipped by
        // our own rule for ever, bug 92.)
        let mut b = Blocks::new(100, 80, 80);
        for z in 48..70usize { for y in 28..52usize { for x in 19..32usize {
            let d = [x as i64 - 20, y as i64 - 40, z as i64 - 58];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 100 && (x + 2 * (y - 20) + 3 * z) % 5 != 0 { b.put([x, y, z], LEAVES, 1400) }
        }}}
        for z in 4..64 { for (x, y) in [(19, 39), (20, 39), (19, 40), (20, 40)] { b.put([x, y, z], WOOD, 900) } }
        for (z, along, out) in [(50, 0, 1i64), (52, 1, 1), (54, 0, 1), (56, 1, -1), (58, 0, 1)] { for k in 1..16i64 {
            let mut c = [19i64, 39];
            c[along] += k * out;
            b.put([c[0] as usize, c[1] as usize, z], WOOD, 900);
        }}
        b.bond();
        for (x, z) in [(20, 5), (20, 6), (19, 5), (20, 7)] { for y in 39..41 { b.put([x, y, z], NONE, 0) } }
        fall("tree", &mut b.let_go(&[]), 220)
    })
}

/// Bug 89. The solver's guard against passing through the ground cut the tree's move short at
/// each step, as its far end was fast and its foot touching, but not its gain in speed: 630 J of
/// its motion came from the wood's heat with 10 cm cells, 1,940 with 5 cm ones.
#[test]
fn a_felled_tree_gets_its_motion_from_its_fall() {
    felled_tree().paid_for("tree");
    felled_tree().came_down("tree", 3.5, 7_000.0);
}

/// And it lies still.
#[test]
fn a_felled_tree_comes_to_rest() { felled_tree().rests("tree", [200.0, 2_000.0]) }

/// Bug 89 again: a stone slab on its edge, with weight hung out to one side, drops a block's
/// height onto its foot and topples.
#[test]
fn a_toppling_slab_gets_its_motion_from_its_fall() {
    let slab = |out: usize| {
        let mut b = Blocks::new(40, 16, 30);
        for z in 5..21 { for y in 4..12 { b.put([10, y, z], STONE, 2) } }
        for z in 17..21 { for y in 4..12 { for x in 11..=out { b.put([x, y, z], STONE, 2) } } }
        b.bond();
        b.let_go(&[])
    };
    let f = fall("slab", &mut slab(14), 160);
    f.paid_for("slab");
    f.came_down("slab", 1.2, 5_000.0);
    f.rests("slab", [460.0, 1_100.0]);
    // With only a little hung out its middle is over its foot, and it takes 2 J to send it over,
    // of the 400 its drop gives it: it may stand or topple. (Toppled, it lies on two edges with a
    // part of it hovering. It sank and was raised again each tick for a second before it slept,
    // 970 J in all with 10 cm cells: bug 90. Since it is held only at points that bear, 245 J.)
    let f = fall("a slab that may stand", &mut slab(11), 160);
    f.paid_for("a slab that may stand");
    f.came_down("a slab that may stand", 2.0, 350.0); // (Its drop alone gives 400.)
    f.rests("a slab that may stand", [370.0, 1_450.0]);
}

/// A stone dropped, and thrown down hard and spinning. (Thrown at 12 m/s it got 0.7 J from its
/// heat, before bug 89 was cured, of the 68 gravity gives it.)
#[test]
fn a_stone_gets_its_motion_from_its_fall() {
    for v in [0.0f32, 12.0, 25.0] {
        let mut b = Blocks::new(40, 10, 40);
        b.bond();
        b.put([5, 5, 30], STONE, 2);
        let mut s = b.let_go(&[vec![[5, 5, 30]]]);
        let h = s.bodies.pieces[0].handle;
        s.bodies.physics.bodies[h].set_linvel(Vector::new(v, 0.0, -v), true);
        s.bodies.physics.bodies[h].set_angvel(Vector::new(3.0, 5.0, 0.0), true);
        let name = format!("stone thrown at {v} m/s");
        let f = fall(&name, &mut s, 120);
        f.paid_for(&name);
        f.came_down(&name, 0.25, 60.0);
        f.rests(&name, [6.0; 2]);
    }
}

/// And a pile: sixteen blocks of stone and wood come down on each other. (With 5 cm cells one
/// that leans on two others takes its 60 turns before it sleeps.)
#[test]
fn a_falling_pile_gets_its_motion_from_its_fall() {
    let mut b = Blocks::new(20, 20, 30);
    b.bond();
    let at: Vec<[usize; 3]> = (0..16).map(|i| [8 + i % 3, 8 + (i / 3) % 2, 8 + i]).collect();
    for (i, c) in at.iter().enumerate() { b.put(*c, [STONE, WOOD][i % 2], 2) }
    let f = fall("pile", &mut b.let_go(&at.iter().map(|c| vec![*c]).collect::<Vec<_>>()), 720);
    f.paid_for("pile");
    f.came_down("pile", 0.8, 200.0);
    f.rests("pile", [3.0; 2]);
}

/// What it has honestly it keeps: a plank thrown spinning, touching nothing, keeps its speed
/// sideways, and nearly all its turning.
#[test]
fn a_spinning_plank_in_the_air_keeps_its_speed() {
    let mut b = Blocks::new(60, 30, 60);
    b.bond();
    let plank: Vec<[usize; 3]> = (0..8).map(|i| [8 + i, 15, 40]).collect();
    for c in &plank { b.put(*c, WOOD, 120) }
    let mut s = b.let_go(&[plank]);
    let h = s.bodies.pieces[0].handle;
    s.bodies.physics.bodies[h].set_linvel(Vector::new(5.0, 0.0, 3.0), true);
    s.bodies.physics.bodies[h].set_angvel(Vector::new(2.0, 15.0, 9.0), true);
    let spin = |s: &Sim| { let b = &s.bodies.physics.bodies[h]; b.kinetic_energy() - 0.5 * b.mass() * b.linvel().length_squared() };
    let was = spin(&s);
    for tick in 0..14 {
        s.step();
        let v = s.bodies.physics.bodies[h].linvel();
        eprintln!("plank at tick {tick}: {:.4} m/s sideways, turning {:.3} of {was:.3} J, cut {} times", v.x, spin(&s), s.bodies.unpaid);
        assert!((v.x - 5.0).abs() < 0.05 && v.y.abs() < 0.05, "tick {tick}: slowed in the air: {v:?}");
    }
    assert!((spin(&s) / was - 1.0).abs() < 0.1, "its turning: {:.3} J of {was:.3}", spin(&s));
}

/// A blow passes from one to the other: a stone thrown at 10 m/s strikes another in the air.
/// Together they keep their momentum. (At 25 m/s it passes through the other unseen: Rapier's
/// guard is for the ground.)
#[test]
fn a_stone_struck_in_the_air_keeps_the_blow() {
    let mut b = Blocks::new(60, 20, 60);
    b.bond();
    for c in [[8, 10, 40], [16, 10, 40]] { b.put(c, STONE, 2) }
    let mut s = b.let_go(&[vec![[8, 10, 40]], vec![[16, 10, 40]]]);
    let hs: Vec<_> = s.bodies.pieces.iter().map(|p| p.handle).collect();
    s.bodies.physics.bodies[hs[0]].set_linvel(Vector::new(10.0, 0.0, 0.0), true);
    let push = |s: &Sim| hs.iter().map(|h| { let b = &s.bodies.physics.bodies[*h]; b.mass() * b.linvel().x }).sum::<f32>();
    let was = push(&s);
    for tick in 0..10 {
        s.step();
        eprintln!("struck, tick {tick}: {:.3} and {:.3} m/s, cut {} times", s.bodies.physics.bodies[hs[0]].linvel().x, s.bodies.physics.bodies[hs[1]].linvel().x, s.bodies.unpaid);
        assert!((push(&s) / was - 1.0).abs() < 0.02, "tick {tick}: {:.2} of {was:.2} kg m/s left", push(&s));
    }
    assert!(s.bodies.physics.bodies[hs[1]].linvel().x > 4.0, "the second got the blow");
}

/// Bug 90: big flat things with something hung out near their top, nudged over, lie on two edges.
/// They come to rest as they fell, not sinking and raised out of the ground over and over. (The
/// solver holds a thing up at four points; one of them could hover, and bear nothing.)
#[test]
fn a_nudged_slab_is_not_raised_over_and_over() {
    // How high and wide, how much hangs out (blocks of its top, and how far), its spin, and how
    // far up it starts.
    for (sub, [high, wide, top, out], spin, up) in [(STONE, [18, 10, 5, 2], 2.16, 2), (STONE, [15, 5, 4, 2], 1.02, 0), (BRICK, [18, 8, 3, 1], 1.88, 2), (WOOD, [19, 10, 5, 1], 2.73, 0), (WOOD, [18, 10, 2, 3], 2.62, 2)] {
        let name = format!("{high} by {wide} of substance {sub}");
        let mut b = Blocks::new(48, 24, 32);
        let slab: Vec<[usize; 3]> = (0..high).flat_map(|z| (0..wide).flat_map(move |y| (0..=if z + top >= high { out } else { 0 }).map(move |x| [18 + x, 5 + y, 4 + up + z]))).collect();
        for c in &slab { b.put(*c, sub, 2) }
        b.bond();
        let mut s = b.let_go(&[slab]);
        let h = s.bodies.pieces[0].handle;
        s.bodies.physics.bodies[h].set_angvel(Vector::new(0.0, spin, 0.3), true);
        let f = fall(&name, &mut s, 160);
        f.paid_for(&name);
        f.rests(&name, [450.0; 2]);
        let n = s.bodies.pushed_out;
        eprintln!("{name}: raised out of the ground {n} times");
        assert!(n <= 10, "{name}: raised out of the ground {n} times before it lay still");
    }
}
