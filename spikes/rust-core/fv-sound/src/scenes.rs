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
