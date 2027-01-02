//! Scenes for the offline renderer and the tests. Each builds a [`Sim`] and
//! schedules plain engine commands (the same ones a player's tools send), so
//! everything that sounds is something the simulation really did.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene;
use fv_core::sim::{Command, Fill, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// A small contained campfire: kindling and two log cells on bare stone
/// (nothing around it can catch, so it burns itself down), lit by a torch
/// (100 ticks of Heat commands, as the sandbox's ignite tool sends).
/// Listener 2 m away at head height.
pub fn campfire(n: usize, nz: usize) -> (Sim, [i32; 3]) {
    let mut w = World::new(n, n, nz, 9, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    for z in 0..5 { for y in 0..n { for x in 0..n { w.set(x, y, z, stone) } } }
    let kindling = Cell::solid_of(KINDLING, 1000, 80, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 100, t, &subs);
    let c = n / 2 - 1;
    for y in c..c + 2 { for x in c..c + 2 { w.set(x, y, 5, kindling) } }
    w.set(c, c, 6, wood);
    w.set(c + 1, c + 1, 6, wood);
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..100 {
        for (k, &(x, y)) in [(c, c), (c + 1, c + 1)].iter().enumerate() {
            sim.schedule(Scheduled { tick: t, peer: 0, seq: k as u32, command: Command::Heat { x: x as u16, y: y as u16, z: 5, energy: joules(400) } });
        }
    }
    (sim, [c as i32 + 14, c as i32 + 1, 5 + 12])
}

/// One fire on flat stone, by what burns: `kindling` (dry sticks just
/// lit), `damp` (a wet log, hot to the heart, over a kindling fire) or
/// `embers` (a burnt-down fire: glowing char and hardly any flame). Nothing
/// here says how any of them should sound.
pub fn fire(which: &str) -> (Sim, [i32; 3]) {
    let (n, nz) = (24, 24);
    let mut w = World::new(n, n, nz, 9, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    for z in 0..5 { for y in 0..n { for x in 0..n { w.set(x, y, z, stone) } } }
    let c = n / 2 - 1;
    let stick = |permille: i64| Cell::solid_of(KINDLING, 1000, permille, t, &subs);
    match which {
        "kindling" => for (x, y) in [(c, c), (c + 1, c), (c, c + 1), (c + 1, c + 1)] { w.set(x, y, 5, stick(80)) },
        "damp" => {
            for y in c - 1..c + 3 { for x in c..c + 2 { w.set(x, y, 5, stick(80)) } }
            // Green wood holds half its dry weight in water; an hour on the
            // fire has brought this log to the boil.
            for y in c - 1..c + 3 { w.set(c, y, 6, Cell::solid_of(WOOD, 1000, 500, celsius(99), &subs)) }
        }
        _ => {
            let mut e = Cell::solid_of(WOOD, 1000, 0, celsius(650), &subs);
            // What burning left: a quarter of the wood, all but 3 % of it char.
            let m = e.solid_mass().0;
            e.solid = [Mass(m * 3 / 400), Mass(m * 95 / 400), Mass(m * 2 / 400)];
            e.set_temperature(celsius(650), &subs);
            e.lit = true;
            for y in c - 1..c + 3 { for x in c..c + 2 { w.set(x, y, 5, e) } }
        }
    }
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    if which != "embers" {
        for t in 0..100 {
            for k in 0..2 { sim.schedule(Scheduled { tick: t, peer: 0, seq: k as u32, command: Command::Heat { x: (c + k) as u16, y: (c + k) as u16, z: 5, energy: joules(400) } }) }
        }
    }
    (sim, [c as i32 + 8, c as i32 - 8, 5 + 10])
}

/// Flat ground: stone under soil, with bare soil on top. Returns the world
/// and the first open z (5).
fn ground(n: usize, nz: usize) -> (World, usize) {
    let mut w = World::new(n, n, nz, 11, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    for y in 0..n { for x in 0..n { for z in 0..5 { w.set(x, y, z, if z < 2 { stone } else { soil }) } } }
    scene::bond_all(&mut w, scene::natural_bonds);
    (w, 5)
}

/// Grass over half the ground and a leafy tree: for wind. The caller ramps
/// `sim.flow.wind_mean` (the scene input the sandbox's wind control sets).
pub fn meadow(n: usize, nz: usize) -> (Sim, [i32; 3]) {
    let (mut w, z0) = ground(n, nz);
    let subs = w.subs.clone();
    let t = celsius(15);
    let grass = Cell::solid_of(GRASS, 1000, 600, t, &subs);
    for y in 0..n { for x in 0..n / 2 { w.set(x, y, z0, grass) } }
    // A tree-ish thing: a bonded wood trunk with a blob of leaves.
    let (tx, ty) = (3 * n / 4, n / 2);
    let wood = Cell::solid_of(WOOD, 1000, 300, t, &subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 500, t, &subs);
    for z in z0..z0 + 10 { w.set(tx, ty, z, wood) }
    for dz in 0..5i64 { for dy in -3i64..=3 { for dx in -3i64..=3 {
        if dx * dx + dy * dy + (dz - 2) * (dz - 2) * 2 <= 10 {
            let (x, y, z) = ((tx as i64 + dx) as usize, (ty as i64 + dy) as usize, z0 + 8 + dz as usize);
            if w.get(x, y, z).substance == NONE { w.set(x, y, z, leaves) }
        }
    } } }
    scene::bond_all(&mut w, scene::natural_bonds);
    let sim = Sim::new(w, Sky::afternoon());
    (sim, [n as i32 / 2, n as i32 / 2 - 6, z0 as i32 + 16])
}

/// Bare soil on the left, a stone slab on the right; a wood block and then a
/// stone block dropped on each (Put commands 1.4 m up; the structure pass
/// finds nothing holds them and they fall). Four knocks, 4 s apart.
pub fn drops(n: usize, nz: usize) -> (Sim, [i32; 3]) {
    let (mut w, z0) = ground(n, nz);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for y in 0..n { for x in n / 2..n { w.set(x, y, z0, stone) } }
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    // Each block gets its own landing spot: dropped on one column, the
    // stones landed on the wood debris already lying there and knocked
    // like wood (found in review).
    let n16 = n as u16;
    let (wood_soil, stone_soil, wood_stone, stone_stone, y) = (n16 / 4 - 2, n16 / 4 + 3, 3 * n16 / 4 - 3, 3 * n16 / 4 + 2, n16 / 2);
    let drop_z = z0 as u16 + 1 + 14; // 1.4 m of fall under the block
    let mut seq = 0;
    for (i, (sub, x)) in [(WOOD, wood_soil), (WOOD, wood_stone), (STONE, stone_soil), (STONE, stone_stone)].into_iter().enumerate() {
        let tick = 40 + i as u64 * 80; // every 4 s
        for dz in 0..2u16 { for dy in 0..2u16 { for dx in 0..2u16 {
            let fill = Fill::Solid { substance: sub, moisture: if sub == WOOD { 200 } else { 2 }, bonds: fv_core::cell::BOND_X | fv_core::cell::BOND_Y | fv_core::cell::BOND_Z };
            sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Put { x: x + dx, y: y + dy, z: drop_z + dz, fill, t: celsius(15) } });
            seq += 1;
        } } }
    }
    (sim, [n as i32 / 2, y as i32 + 10, z0 as i32 + 16])
}

/// Rain: water poured onto the open cells above the ground, a little each
/// tick at seeded places (the engine has no falling drops yet: this is the
/// sandbox's pouring, and the sound follows the water that arrives each
/// tick). `heaviest` µm of water a tick, reached by ramp; over soil on the
/// left and a stone slab on the right.
pub fn rain(n: usize, nz: usize, ticks: u64, heaviest: u32) -> (Sim, [i32; 3]) {
    let (mut w, z0) = ground(n, nz);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for y in 0..n { for x in n / 2..n { w.set(x, y, z0, stone) } }
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut seq = 0u32;
    for t in 0..ticks {
        // The rain's weight ramps up over the first two thirds.
        let um = (heaviest as u64 * (t * 3 / 2 + 1).min(ticks) / ticks) as u32;
        if um == 0 { continue }
        // A seeded scatter of drops each tick, heavier rain in more places.
        let places = 4 + (28 * t * 3 / 2 / ticks).min(28);
        for k in 0..places {
            let h = fv_core::rng::hash(99, t, k, 0x5241494e);
            let x = (h % (n as u64 - 2)) as u16 + 1;
            let y = ((h >> 20) % (n as u64 - 2)) as u16 + 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Put { x, y, z: z0 as u16, fill: Fill::Water { um }, t: celsius(12) } });
            seq += 1;
        }
    }
    (sim, [n as i32 / 2, n as i32 / 2, z0 as i32 + 16])
}

/// One piece let go over flat ground, for hearing what its size, its fall
/// and the ground do to the knock.
#[derive(Clone, Copy, Debug)]
pub struct Drop {
    pub substance: u8,
    /// Cells along x, y and z.
    pub size: [usize; 3],
    /// How much of each cell is solid, ‰ (a stick is thinner than a cell).
    pub fill: i64,
    pub moisture: i64,
    /// Clear air under it, cells.
    pub height: usize,
    /// Bare rock instead of soil.
    pub on_stone: bool,
    /// Standing grass on it.
    pub on_grass: bool,
}

/// `d` hanging in the air at tick 0; nothing holds it, so it falls at once.
/// The listener stands 2.5 m away.
pub fn drop_one(d: Drop) -> (Sim, [i32; 3]) { drop_on(d, if d.on_stone { Lie::Rock } else if d.on_grass { Lie::Grass } else { Lie::Soil(150) }) }

/// What a thing falls on: rock, soil holding so much water (‰ of its dry
/// weight), or soil at 150 ‰ under grass, 20 cm of dry leaf litter (as the
/// generated valley has under a tree), or 5 cm of ash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lie { Rock, Soil(i64), Grass, Litter, Ash }

impl Lie {
    /// Lay it on a world whose ground's top layer of cells is `z` − 1.
    pub fn lay(self, w: &mut World, z: usize) {
        let (subs, t) = (w.subs.clone(), celsius(15));
        let top = match self {
            Lie::Rock => vec![],
            Lie::Soil(_) => vec![],
            Lie::Grass => vec![Cell::solid_of(GRASS, 1000, 1_200, t, &subs)],
            Lie::Litter => vec![Cell::solid_of(LEAVES, 1000, 80, t, &subs); 2],
            Lie::Ash => { let mut c = Cell::solid_of(KINDLING, 1000, 0, t, &subs); c.solid = [Mass(0), Mass(0), Mass(445_000_000)]; c.set_temperature(t, &subs); vec![c] }
        };
        let under = match self { Lie::Rock => Cell::solid_of(STONE, 1000, 2, t, &subs), Lie::Soil(water) => Cell::solid_of(SOIL, 1000, water, t, &subs), _ => Cell::solid_of(SOIL, 1000, 150, t, &subs) };
        for y in 0..w.ny { for x in 0..w.nx {
            for k in 2..z { w.set(x, y, k, under) }
            for (k, c) in top.iter().enumerate() { w.set(x, y, z + k, *c) }
        } }
    }
}

/// The same drop on any ground.
pub fn drop_on(d: Drop, lie: Lie) -> (Sim, [i32; 3]) {
    let n = 32;
    let (mut w, z0) = ground(n, 32);
    let subs = w.subs.clone();
    let t = celsius(15);
    lie.lay(&mut w, z0);
    let c = Cell::solid_of(d.substance, d.fill, d.moisture, t, &subs);
    let at = [0, 1].map(|a| (n - d.size[a]) / 2);
    for z in 0..d.size[2] { for y in 0..d.size[1] { for x in 0..d.size[0] { w.set(at[0] + x, at[1] + y, z0 + d.height + z, c) } } }
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [0, 0]; // still air, to hear the knock alone
    (sim, [n as i32 / 2, n as i32 / 2 - 20, z0 as i32 + 15])
}

/// A level path 9.6 m long and 3.2 m wide of one kind of ground, in still air,
/// for someone to go along.
pub fn path(lie: Lie) -> (Sim, [i32; 3]) { field(lie, 96, 32) }

/// The same, `nx` by `ny` cells.
pub fn field(lie: Lie, nx: usize, ny: usize) -> (Sim, [i32; 3]) {
    let mut w = World::new(nx, ny, 32, 11, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..ny { for x in 0..nx { w.set(x, y, z, stone) } } }
    lie.lay(&mut w, 4);
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [0, 0];
    (sim, [nx as i32 / 2, -5, 19])
}

/// Steady rain, `mm_h`, on 3.2 m of level ground: a `pond` 20 cm deep, bare
/// `soil`, or `leaves` (a hedge's top). Laid down the way the rain tool does,
/// spread over the cells tick by tick.
pub fn shower(on: &str, mm_h: u32, ticks: u64) -> (Sim, [i32; 3]) {
    let (n, nz) = (32usize, 24);
    let (mut w, z0) = ground(n, nz);
    let subs = w.subs.clone();
    let t = celsius(12);
    let mut top = z0;
    match on {
        "pond" => {
            let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
            for z in z0..z0 + 3 { for y in 0..n { for x in 0..n {
                if x == 0 || y == 0 || x == n - 1 || y == n - 1 { w.set(x, y, z, stone) } else if z < z0 + 2 { w.set(x, y, z, Cell::puddle(100, t, &subs)) }
            } } }
            top = z0 + 2;
        }
        "leaves" => {
            let leaves = Cell::solid_of(LEAVES, 1000, 1_400, t, &subs);
            for z in z0..z0 + 3 { for y in 0..n { for x in 0..n { w.set(x, y, z, leaves) } } }
            top = z0 + 3; // in the air over them
        }
        _ => {}
    }
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [0, 0];
    // 64 of the 1024 cells a tick, each getting sixteen ticks' worth, µm:
    // mm/h ÷ 72 is µm a tick.
    let um = (mm_h * 16).div_ceil(72);
    let mut seq = 0;
    for t in 0..ticks { for k in 0..64u64 {
        let cell = ((t % 16) * 64 + k) * 421 % 1024; // a scatter that visits each once
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Put { x: (cell % 32) as u16, y: (cell / 32) as u16, z: top as u16, fill: Fill::Water { um }, t: celsius(12) } });
        seq += 1;
    } }
    (sim, [n as i32 / 2 + 4, n as i32 / 2 - 10, z0 as i32 + 16])
}

/// 6.4 m of level ground in a steady wind from the west (with the engine's
/// own gusts), all grass; with a 3.6 m broadleaf tree in the middle if
/// `tree`. The listener stands in it.
pub fn breeze(mm_s: i64, tree: bool) -> (Sim, [i32; 3]) {
    let (n, nz) = (64, 48);
    let (mut w, z0) = ground(n, nz);
    let subs = w.subs.clone();
    let t = celsius(15);
    let grass = Cell::solid_of(GRASS, 1000, 1_200, t, &subs);
    for y in 0..n { for x in 0..n { w.set(x, y, z0, grass) } }
    let c = n as i64 / 2;
    if tree {
        let wood = Cell::solid_of(WOOD, 1000, 500, t, &subs);
        let leaves = Cell::solid_of(LEAVES, 1000, 1_400, t, &subs);
        for z in 2..z0 + 30 { w.set(c as usize, c as usize, z, wood) }
        // A crown 2.2 m across: four tiers of branches, and leaves on half of
        // the places next to one.
        let mut limbs = Vec::new();
        for (k, z) in (z0 as i64 + 14..=z0 as i64 + 29).step_by(5).enumerate() {
            let reach = [9i64, 11, 9, 5][k];
            for d in 1..=reach { for (dx, dy) in [(d, 0), (-d, 0), (0, d), (0, -d), (d * 7 / 10, d * 7 / 10), (-d * 7 / 10, d * 7 / 10), (d * 7 / 10, -d * 7 / 10), (-d * 7 / 10, -d * 7 / 10)] {
                limbs.push([c + dx, c + dy, z]);
                // (A step askew leaves only an edge to hold by: fill the corner.)
                if dx != 0 && dy != 0 { limbs.push([c + dx - dx.signum(), c + dy, z]) }
            } }
        }
        let limb = Cell::solid_of(WOOD, 250, 500, t, &subs);
        for l in &limbs { if w.get(l[0] as usize, l[1] as usize, l[2] as usize).substance == NONE { w.set(l[0] as usize, l[1] as usize, l[2] as usize, limb) } }
        for l in &limbs { for k in 0..3 { for d in [-1i64, 1] {
            let mut q = *l;
            q[k] += d;
            if fv_core::rng::hash(7, q[0] as u64, q[1] as u64, q[2] as u64) % 2 == 0 && w.get(q[0] as usize, q[1] as usize, q[2] as usize).substance == NONE { w.set(q[0] as usize, q[1] as usize, q[2] as usize, leaves) }
        } } }
    }
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [mm_s, 0];
    (sim, [c as i32 + 6, c as i32 - 10, z0 as i32 + 16])
}

/// A tree 6 m tall, its foot half cut through on one side, that topples on
/// soil under grass: many boughs, one long trunk, all coming down at once.
pub fn felled() -> (Sim, [i32; 3]) {
    let (nx, ny, nz) = (104, 80, 80);
    let mut w = World::new(nx, ny, nz, 5, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let of = |id, water| Cell::solid_of(id, 1000, water, t, &subs);
    for y in 0..ny { for x in 0..nx {
        for z in 0..4 { w.set(x, y, z, if z < 2 { of(STONE, 2) } else { of(SOIL, 150) }) }
        w.set(x, y, 4, of(GRASS, 2_000));
    } }
    for z in 48..70usize { for y in 28..52usize { for x in 19..32usize {
        let d = [x as i64 - 20, y as i64 - 40, z as i64 - 58];
        if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 100 && (x + 2 * (y - 20) + 3 * z) % 5 != 0 { w.set(x, y, z, of(LEAVES, 1_400)) }
    } } }
    for z in 4..64 { for (x, y) in [(19, 39), (20, 39), (19, 40), (20, 40)] { w.set(x, y, z, of(WOOD, 900)) } }
    for (z, along, out) in [(50, 0, 1i64), (52, 1, 1), (54, 0, 1), (56, 1, -1), (58, 0, 1)] { for k in 1..16i64 {
        let mut c = [19i64, 39];
        c[along] += k * out;
        w.set(c[0] as usize, c[1] as usize, z, of(WOOD, 900));
    } }
    scene::bond_all(&mut w, scene::natural_bonds);
    for (x, z) in [(20, 5), (20, 6), (19, 5), (20, 7)] { for y in 39..41 { w.set(x, y, z, Cell::air(t, &subs)) } }
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [0, 0];
    (sim, [60, 60, 20])
}
