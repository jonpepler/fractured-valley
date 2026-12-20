//! A region almost emptied of its gas, its core's gas a few thousandths of
//! a kelvin above 0 K (the gate fire's refined coarse cell at 28 s, there
//! below 0 K, before the levels' limiter kept a cell's sensible heat). The
//! flow measures such a cell as able to hold ~10⁵ × the air it should, and asked the pressure solve for more inflow than any face can
//! carry: the faces were cut at the clamp, what they cut piled up in the
//! next blocks, those asked for more in turn, and within a few ticks the
//! whole window ran at the clamp. A block may ask for no more than its open
//! faces carry at `MAX_SPEED`.

use fv_core::cell::Cell;
use fv_core::flow::{Flow, MAX_SPEED};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

#[test]
fn an_emptied_region_asks_for_no_more_air_than_its_faces_carry() {
    let mut w = World::new(32, 32, 32, 5, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..32 { for x in 0..32 { w.set(x, y, z, stone) } } }
    // Round it, gas nearly gone (a thousandth of it), at 15 °C.
    let mut drained = Cell::air(celsius(15), &subs);
    drained.gas = drained.gas.map(|m| Mass(m.0 / 1_000));
    drained.energy = Energy(drained.gas_capacity().0 * celsius(15).0 / 1_000_000 + drained.latent().0);
    for z in 12..20 { for y in 12..20 { for x in 12..20 { w.set(x, y, z, drained) } } }
    // Its core: the gas the gate fire's refined coarse cell gave each child,
    // at 2 mK (so `measure`'s room for it is as large as it was below 0 K).
    let mut thin = Cell::air(celsius(15), &subs);
    thin.gas = [56, 155, 12, 14, 4, 4, 0].map(Mass);
    thin.energy = Energy(thin.latent().0 + (thin.gas_capacity() * Temperature(2)).0.max(1));
    assert!((1..=3).contains(&thin.gas_temperature().0), "the core's gas is a few mK above 0 K: {:?}", thin.gas_temperature());
    for z in 15..17 { for y in 15..17 { for x in 15..17 { w.set(x, y, z, thin) } } }
    let mut flow = Flow::new(&w);
    flow.step(&w);
    let clamped = flow.vel.iter().filter(|v| v.iter().any(|x| x.abs() as i64 >= MAX_SPEED)).count();
    let pmax = flow.pressure.iter().map(|p| p.abs()).max().unwrap_or(0);
    println!("flow over an emptied region: {clamped} blocks with a face at the clamp, |pressure| at most {pmax}");
    // At most the core block and the blocks round it run at the clamp, and
    // the pressure stays within what drives faces at MAX_SPEED (16 × the
    // speed in its unit, a few times over across the region). Before the
    // cap: 3,572 blocks at the clamp, |pressure| 2.6 × 10⁸.
    assert!(clamped <= 27, "{clamped} blocks have a face at the clamp");
    assert!(pmax < 1_000_000, "the pressure runs away: {pmax}");
}
