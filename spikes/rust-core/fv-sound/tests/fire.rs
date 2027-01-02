//! A fire sounds like what it is doing, and nothing else tells it to.

use fv_core::cell::Cell;
use fv_core::substance::{KINDLING, WOOD};
use fv_core::units::celsius;
use fv_sound::event::How;
use fv_sound::fire::{flame, pops};
use fv_sound::{scenes, Ears, Kind};

fn subs() -> Vec<fv_core::substance::Substance> { fv_core::world::World::new(8, 8, 8, 1, celsius(15)).subs.to_vec() }

/// Pops from a gram of gas given off at `ug` a tick.
fn per_gram(c: &Cell, ug: i64, steam: i64) -> f64 {
    let s = subs();
    let mut n = 0;
    for t in 0..20_000 { pops(c, &s, ug, steam, 1, t, 7, |_| n += 1) }
    n as f64 * 1e6 / (20_000.0 * (ug + steam) as f64)
}

/// Gas that comes slowly seeps away; gas that comes fast bursts out.
#[test]
fn quick_heating_pops_and_slow_heating_seeps() {
    let stick = Cell::solid_of(KINDLING, 1000, 80, celsius(400), &subs());
    let (slow, quick) = (per_gram(&stick, 500, 0), per_gram(&stick, 20_000, 0));
    assert!(quick > 3.0 * slow, "slow {slow:.2} quick {quick:.2} pops a gram");
}

/// Water in the pores shuts gas in, and boils to more of it.
#[test]
fn damp_wood_pops_more_than_dry() {
    let of = |water| Cell::solid_of(WOOD, 1000, water, celsius(99), &subs());
    let (dry, damp) = (per_gram(&of(20), 500, 0), per_gram(&of(500), 400, 100));
    assert!(damp > 1.3 * dry, "dry {dry:.2} damp {damp:.2} pops a gram");
}

/// Charcoal is open: what gas is left in it gets out unheard.
#[test]
fn charcoal_hardly_pops() {
    let s = subs();
    let wood = Cell::solid_of(WOOD, 1000, 0, celsius(600), &s);
    let mut coal = wood;
    coal.solid[0].0 /= 40;
    assert!(per_gram(&coal, 1_000, 0) * 20.0 < per_gram(&wood, 1_000, 0));
}

/// A flame's sound is the unsteadiness of its heat: a small fire is nearly
/// silent, a big one roars low, and neither hisses.
#[test]
fn a_roar_is_low_and_grows_faster_than_its_heat() {
    let db = |v: i64| 10.0 * (v.max(1) as f64).log10();
    let sum = |f: &fv_sound::fire::Flame| f.bands.iter().sum::<i64>();
    let (small, big) = (flame(3_000, 0, 3_000, 120_000), flame(300_000, 0, 300_000, 3_000_000));
    assert!(small.puff_mhz > big.puff_mhz, "bigger fires puff slower");
    assert!(db(sum(&big)) - db(sum(&small)) > 20.0, "a hundred times the heat should be heard as more than ten times the power");
    for f in [small, big] {
        assert!(sum(&f) > 0);
        assert!(f.bands[4..].iter().sum::<i64>() * 100 < sum(&f), "{f:?} hisses");
    }
    // 3 kW at 2 m: about as loud as a whisper far off.
    let at_2m = db(sum(&small) * 7958 / 400_000);
    assert!((10.0..45.0).contains(&at_2m), "{at_2m:.0} dB");
    // Heat that jumps is heard over the same heat burning evenly.
    assert!(sum(&flame(3_000, 1_500, 3_000, 120_000)) > sum(&small));
}

/// Every pop comes from a cell that lost wood or water in that very tick;
/// kindling crackles, embers do not.
#[test]
fn pops_come_from_cells_giving_off_gas() {
    let count = |which: &str| {
        let (mut sim, _) = scenes::fire(which);
        Ears::listen(&mut sim);
        let mut ears = Ears::new();
        let mut n = 0;
        for _ in 0..300 {
            let was = sim.world.cells.clone();
            sim.step();
            for e in ears.sense(&sim) {
                let How::Pop(p) = &e.how else { continue };
                assert_eq!(e.kind, Kind::FireCrackle);
                let i = sim.world.idx(e.at[0] as usize, e.at[1] as usize, e.at[2] as usize);
                let now = &sim.world.cells[i];
                assert!(matches!(now.substance, WOOD | KINDLING));
                assert!(now.solid[0].0 < was[i].solid[0].0 || now.water.0 < was[i].water.0, "a pop from nothing at {:?}", e.at);
                assert!(p.us < 20_000 && p.um >= 300);
                n += 1;
            }
        }
        n
    };
    let (kindling, embers) = (count("kindling"), count("embers"));
    assert!(kindling >= 8, "{kindling} pops from kindling");
    assert!(embers * 5 < kindling, "{embers} pops from embers, {kindling} from kindling");
}

/// Along the grain gas gets out far more easily than across it: near a log's end
/// little bursts, and what steam a wet log makes comes out there as a hiss,
/// until only the water in its walls is left.
#[test]
fn a_wet_log_hisses_at_its_ends_and_pops_less() {
    let s = subs();
    let log = |water| Cell::solid_of(WOOD, 1000, water, celsius(99), &s);
    let count = |run| { let mut n = 0; for t in 0..20_000 { fv_sound::fire::pops_in(&log(500), &s, 400, 100, run, 1, t, 7, |_| n += 1) } n };
    let (shut, middle, end) = (count(0), count(8), count(1));
    eprintln!("pops: {shut} with no way along, {middle} in the middle of a long log, {end} at its end");
    assert!(end * 2 < shut && end <= middle && middle <= shut);
    let hiss = |water, steam| fv_sound::fire::sizzle(&log(water), &s, steam, 2);
    assert!(hiss(500, 2_000) > hiss(500, 200) && hiss(500, 200) > 0);
    assert_eq!((hiss(250, 2_000), hiss(500, 0)), (0, 0));
}
