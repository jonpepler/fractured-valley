//! Bodies on a world whose state is kept on the GPU between ticks
//! (`GpuTick::resident`): a person walks, picks up a piece of wood and
//! dies beside a fire, and the world and the bodies stay the same to the
//! bit as on the CPU, books exact. fv-body brings the CPU's cells up to
//! date before it reads or writes them; without that it would act on stale
//! cells and send them back over the GPU's.
//! Skipped with no GPU, unless FV_GPU_REQUIRED is set.

mod common;
use common::{DM, S};
use fv_body::body::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_gpu::pool::{shuffled, Mode as PoolMode, PoolDiffusion};
use fv_gpu::whole::GpuTick;

fn scene() -> Sim {
    let mut w = common::world(32, 16, 24, 7, celsius(15));
    fv_rot::subs::add_local(&mut w.subs);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs);
    let wood = Cell::solid_of(WOOD, 1000, 80, celsius(15), &w.subs);
    for z in 0..4 { for y in 0..16 { for x in 0..32 { common::set(&mut w, x, y, z, stone) } } }
    for x in 14..17 { common::set(&mut w, x, 12, 4, wood) }
    let c = common::cell_of_dm([21, 7, 4]);
    w.set(c[0] as usize, c[1] as usize, c[2] as usize, Cell::solid_of(WOOD, 100, 120, celsius(15), &w.subs));
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: 15 * S as u16, y: 12 * S as u16, z: 4 * S as u16, energy: joules(4_000) } }) }
    sim
}

/// What each does at tick `t`.
fn act(t: u64, sim: &mut Sim, b: &mut Bodies) {
    match t {
        2 => { assert_eq!(b.act(1, Act::WalkTo { goal: [18 * DM + DM / 2, 7 * DM + DM / 2], speed: fv_body::units::mm_s(1_400) }, sim), None) }
        45 => { b.act(1, Act::Take { cell: common::cell_of_dm([21, 7, 4]), hand: 0 }, sim); }
        93 => { let d = b.die(1, sim, die::ALL).expect("dies"); assert!(!d.flesh.is_empty()) }
        _ => {}
    }
}

#[test]
fn a_person_walks_and_dies_the_same_with_the_state_kept_on_the_gpu() {
    let (mut a, mut b) = (scene(), scene());
    let n = b.world.bricks();
    let pool = match PoolDiffusion::with_mode(&b.world, shuffled(n, 23), PoolMode::Scratch, true) {
        Ok(p) => p,
        Err(e) => { assert!(std::env::var("FV_GPU_REQUIRED").is_err(), "FV_GPU_REQUIRED is set but there is no GPU: {e}"); eprintln!("SKIPPED: no GPU ({e})"); return }
    };
    let mut g = GpuTick::new(&b.world, pool);
    g.resident = true;
    g.install(&mut b);
    let body = || { let mut l = Bodies::default(); l.add(Body::new(1, Build::PERSON, 70_000_000_000, [6 * DM + DM / 2, 7 * DM + DM / 2, 4 * DM], 50_000_000_000)); l };
    let (mut la, mut lb) = (body(), body());
    for t in 0..130u64 {
        for (sim, l) in [(&mut a, &mut la), (&mut b, &mut lb)] {
            l.write_loads(&mut sim.world);
            sim.step();
            l.step(sim);
            act(t, sim, l);
        }
        assert_eq!(save::encode(&la), save::encode(&lb), "tick {t}: bodies differ");
        assert_eq!(a.books, b.books, "tick {t}: books differ");
        if t % 13 == 12 || (92..96).contains(&t) || t == 129 {
            b.sync();
            if let Some(i) = (0..a.world.cells.len()).find(|&i| a.world.cells[i] != b.world.cells[i]) { panic!("tick {t}: cell {i} differs\n cpu {:?}\n gpu {:?}", a.world.cells[i], b.world.cells[i]) }
            assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash");
            assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0), "tick {t}: books");
            assert_eq!(b.first_impossible(), None, "tick {t}");
        }
    }
    assert!(la.list.is_empty() && la.died.deaths == 1);
    assert!(a.world.cells.iter().any(|c| c.lit), "the fire burnt");
}
