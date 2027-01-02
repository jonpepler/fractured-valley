//! The same doings in the open, in a hut of boards and in a room of brick, for
//! listening to: `rooms DIR`. Someone walks over a stone floor, a block of wood is let go,
//! a small fire burns, and someone speaks; one WAV of each, the three places one after
//! another, and all as loud as they come. And the same block on floors that ring and floors
//! that don't (`floors.wav`): rock, boards over a hollow, boards on soil, a brick floor over a
//! hollow, and the boards again inside the hut.
use fv_body::{body::*, units::*, Act as Does, Bodies};
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::{celsius, joules};
use fv_core::world::World;
use fv_core::scene;
use fv_sound::creatures::Creatures;
use fv_sound::synth::Synth;
use fv_sound::{hear_in, Ears, Rooms};
use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};

const SR: u32 = 48_000;
/// The floor's top, and the room inside its walls, cells.
const FLOOR: usize = 4;
const IN: [[usize; 2]; 2] = [[8, 55], [8, 47]];
const ROOF: usize = 30;

/// What the floor is: its top layer, and what is under that.
#[derive(Clone, Copy)]
struct Floor { of: u8, under: u8 }
const ROCK: Floor = Floor { of: STONE, under: STONE };

fn place(walls: Option<(u8, usize)>, floor: Floor, name: &str) -> Sim {
    let mut w = World::new(64, 56, 40, 11, celsius(15));
    let subs = w.subs.clone();
    let of = |id| Cell::solid_of(id, 1000, 2, celsius(15), &subs);
    for z in 0..FLOOR { for y in 0..56 { for x in 0..64 { 
        // (A hollow floor lies on walls all round and a beam down the middle.)
        let edge = x < 8 || x > 55 || y < 8 || y > 47 || y == 28;
        let id = if z == 0 { STONE } else if z == FLOOR - 1 { floor.of } else if floor.under == NONE && edge { STONE } else { floor.under };
        if id != NONE { w.set(x, y, z, of(id)) }
    } } }
    if let Some((id, thick)) = walls {
        let (x, y) = (IN[0], IN[1]);
        for z in FLOOR..ROOF + thick { for j in y[0] - thick..=y[1] + thick { for i in x[0] - thick..=x[1] + thick {
            if z >= ROOF || i < x[0] || i > x[1] || j < y[0] || j > y[1] { w.set(i, j, z, of(id)) }
        } } }
    }
    if name == "fire" { for y in 24..27 { for x in 42..45 { w.set(x, y, FLOOR, of(KINDLING)) } } w.set(43, 25, FLOOR + 1, of(WOOD)) }
    // (Nothing holds it up, so it falls at once.)
    if name == "block" { for z in 15..17 { for x in 43..45 { w.set(x, 25, z, of(WOOD)) } } }
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [0, 0];
    if name == "fire" { for t in 0..100 { for x in 42..45 { sim.schedule(Scheduled { tick: t, peer: 0, seq: x as u32, command: Command::Heat { x, y: 25, z: FLOOR as u16, energy: joules(400) } }) } } }
    sim
}

fn main() {
    let dir = std::env::args().nth(1).expect("where to");
    std::fs::create_dir_all(&dir).unwrap();
    let (hut, brick) = (Some((WOOD, 1)), Some((BRICK, 2)));
    let (boards, laid, bricks) = (Floor { of: WOOD, under: NONE }, Floor { of: WOOD, under: SOIL }, Floor { of: BRICK, under: NONE });
    let rooms = vec![("open", None, ROCK), ("boards", hut, ROCK), ("brick", brick, ROCK)];
    let floors = vec![("rock", None, ROCK), ("boards over a hollow", None, boards), ("boards on soil", None, laid), ("brick over a hollow", None, bricks), ("boards in a hut", hut, boards)];
    for (file, name, before, ticks, places) in [("floors", "block", 0u64, 50u64, &floors), ("floor-steps", "steps", 30, 84, &floors), ("steps", "steps", 30, 84, &rooms), ("block", "block", 0, 60, &rooms), ("fire", "fire", 200, 80, &rooms), ("words", "words", 20, 64, &rooms)] {
        if std::env::args().nth(2).is_some_and(|only| only != file) { continue }
        let mut out = Vec::new();
        for &(place_is, walls, floor) in places {
            let mut sim = place(walls, floor, name);
            Ears::listen(&mut sim);
            let (mut ears, mut bodies, mut creatures, mut rooms, mut synth) = (Ears::new(), Bodies::default(), Creatures::default(), Rooms::default(), Synth::new(SR));
            synth.volume = 0.01; // (so that the loudest blow is far from clipping)
            let id = if name == "steps" || name == "words" { bodies.place(14, 28, FLOOR as i64, Build::MAN, &sim.world) } else { 0 };
            // (Who listens stands 1.6 m from where it happens, ears 1.6 m up.)
            let ear = match name { "steps" => [30, 14, 20], "words" => [30, 28, 20], _ => [43, 41, 20] };
            let from = out.len();
            for t in 0..before + ticks {
                if t == before { match name {
                    "steps" => { bodies.act(id, Does::WalkTo { goal: [48 * CELL, 28 * CELL + CELL / 2], speed: mm_s(1_300) }, &mut sim); }
                    "words" => { let b = bodies.list[0].clone(); creatures.say(&b, &Utterance::new(id, None, 103, Meaning::of(Intent::Ask, Topic::Food), Manner::plain(64)), t); }
                    _ => {}
                } }
                bodies.write_loads(&mut sim.world);
                sim.step();
                bodies.step(&mut sim);
                let mut ev = ears.sense(&sim);
                ev.extend(creatures.sense(&sim, &bodies.list));
                let heard = hear_in(&sim.world, &mut rooms, ear, &ev, 24);
                if t == before + 20 || t == before + 9 { for h in heard.iter().take(3) { println!("{file}, {place_is}: {:?} {:?}", h.kind, h.around) } }
                synth.tick(&heard);
                let mut now = Vec::new();
                synth.render(&mut now, SR as usize / 20);
                if t >= before { out.append(&mut now) }
            }
            let x = &out[from..];
            println!("{file}, {place_is}: {:.1} dB, peak {:.1}", 10.0 * (2.0 * x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64 * 1e14).log10(), 20.0 * (x.iter().fold(0f32, |a, v| a.max(v.abs())) as f64 * 1e7).log10());
            // (Each fades out over the last tenth of a second, and half a second of nothing follows.)
            let n = out.len();
            for k in 0..9_600 { out[n - 9_600 + k] *= 1.0 - k as f32 / 9_600.0 }
            out.resize(n + SR as usize, 0.0);
        }
        // The three keep their levels beside each other.
        let top = out.iter().fold(1e-9f32, |a, v| a.max(v.abs()));
        for v in out.iter_mut() { *v *= 0.8 / top }
        fv_sound::wav::write(&format!("{dir}/{file}.wav"), SR, 2, &out).unwrap();
    }
}
