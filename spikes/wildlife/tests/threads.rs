//! The same valley however many threads ask the minds (`MindBrain::threads`).

use fv_wildlife::{brain::MindBrain, drivers::{gate_valley, nesting}, save::minds_hash, sim::Sim, units::DAY};

/// The world's hash and the minds' after each quarter of a day, and what was counted.
fn played((mut s, mut b): (Sim, MindBrain), threads: usize, days: u32) -> (Vec<(u64, u64)>, [u64; 3]) {
    b.threads = threads;
    let h = (0..days * 4).map(|_| { for _ in 0..DAY / 4 { s.step(&mut b); } (s.state_hash(), minds_hash(&b)) }).collect();
    assert_eq!((s.mass_gap(), s.energy_gap(), s.first_impossible()), (0, 0, None));
    (h, [b.thinks, b.idles, b.nights])
}

/// A wood in May, with chicks hatching (each gets a mind, which isn't asked until it leaves the nest), a wood whose animals have no minds yet, and
/// a gate valley: hunting, arrivals and all; and the same with fright weighed by the mind.
#[test]
fn any_number_of_threads_plays_the_same_valley() {
    let wood = || nesting(3);
    let mindless = || { let (mut s, mut b) = nesting(3); for _ in 0..2 * DAY { s.step(&mut b); } (s, MindBrain::new()) };
    let gate = || gate_valley(4, 125, Default::default(), MindBrain::new());
    // (Animals that take fright look at each other, and remember how each came on.)
    let wary = || gate_valley(4, 125, Default::default(), MindBrain::new().trial("fright"));
    let start: [(&str, &dyn Fn() -> (Sim, MindBrain), u32); 4] = [("a wood in May", &wood, 3), ("a wood without minds", &mindless, 1), ("a gate valley", &gate, 2), ("a wary gate valley", &wary, 2)];
    for (what, start, days) in start {
        let one = played(start(), 1, days);
        for threads in [2, 3, 7] { assert_eq!(played(start(), threads, days), one, "{what} on {threads} threads"); }
    }
}
