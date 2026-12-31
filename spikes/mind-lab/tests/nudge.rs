//! Lead notes ghm0, 92fv (`nudge<K>x<M>`): a meaningless nudge, one body's start moved M metres
//! east, to measure how far a seed drifts by itself. Off by default.
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};

#[test]
fn off_by_default_and_moves_one_start_only() {
    let a = Sim::build(&Spec::new(&expand_mode(GAME_ARM), 1, 1));
    let b = Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}+nudge0x25")), 1, 1));
    assert_eq!(a.setup.nudge, None);
    assert_eq!(b.setup.nudge, Some((0, 25)));
    assert_eq!(a.w.bodies.len(), b.w.bodies.len());
    for (i, (x, y)) in a.w.bodies.iter().zip(&b.w.bodies).enumerate() {
        if i == 0 { assert_eq!((x.x + 25, x.y), (y.x, y.y)); } else { assert_eq!((x.x, x.y), (y.x, y.y)); }
    }
    assert_ne!(a.state_hash(), b.state_hash());
}
