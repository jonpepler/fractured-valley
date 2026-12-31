//! Known gap (lead note ay68): a child loses heat by its weight, not its surface. Every heat term in
//! `body_tick` is an adult's and a child's burn is scaled by its size (`World::size`, its weight
//! against an adult's), so per kilo a child loses what an adult does. A body loses heat through its
//! skin, and skin grows as weight to the power 2/3, so per kilo a small body loses more: an under-3
//! (a size of 100 to 300 per mille) loses (1000/size)^(1/3) times an adult's per kilo, 1.5 to 2.2
//! times what it loses here. The cure, together: loss by surface for every body not of adult size,
//! a sourced resting heat for small children, and the joules between child and carer still
//! balancing. Wildlife's bodies have no heat loss through the skin, so they don't share the rule.
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::world::{What, NOBODY};

#[test]
#[should_panic(expected = "a child loses heat by its weight")]
fn a_small_child_loses_more_heat_per_kilo_than_an_adult() {
    let mut s = Sim::build(&Spec::new(&expand_mode(GAME_ARM), 1, 2));
    let n = s.w.bodies.len();
    let a = (0..n).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.age(i) >= 20 * 365).expect("an adult");
    let c = (0..n).find(|&i| s.w.bodies[i].alive && s.w.size(i) <= 300).expect("an under-3");
    // (Both at one spot 1.5 km east of the hut, out of shelter and far from fires; the child put
    // down, so none of its carer's heat reaches it.)
    let (hx, hy) = s.w.places.iter().find_map(|q| if let What::Hut(_) = q.what { Some((q.x, q.y)) } else { None }).unwrap();
    for i in [a, c] { let b = &mut s.w.bodies[i]; b.x = hx + 1500; b.y = hy; b.wet = 0; }
    s.w.ext3.carer[c] = NOBODY;
    // (No mind is asked to choose this tick, so nobody walks off.)
    s.step(1, &[]);
    let (ba, bc) = (&s.w.bodies[a], &s.w.bodies[c]);
    assert_eq!((ba.x, ba.y, ba.asleep, ba.wet), (bc.x, bc.y, bc.asleep, bc.wet), "both where they were put, alike");
    let (la, lc) = (-ba.skin_w as i64, -bc.skin_w as i64);
    assert!(la > 20, "the adult loses heat ({la} W)");
    // (Both in an adult's watts: the child's loss per kilo against the adult's, at least the 1.5
    // that the surface rule gives a child of 300 per mille.)
    assert!(lc * 1000 >= la * 1500, "a child loses heat by its weight: the adult {la} W, a child of size {} {lc} W in an adult's watts", s.w.size(c));
}
