//! Things grow familiar as a kind (`Config::habituate`): what moves does, what stands doesn't yet.

use fv_mind_lab::fox::world::Kind;
use fv_mind_lab::hashes::forager;
use fv_mind_lab::mind::Seen;

/// A kind of thing seen over and over, each time another one on new ground, stops startling. Now a landmark is as new the hundredth
/// time as the first: only things that move grow familiar as a kind (`Mind::habituate_grow`). A fox crossing ground it hardly knows is
/// startled by every thicket (measured: 6.6 hours a day in spring, all of it feeding or walking).
///
/// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
#[test]
#[should_panic(expected = "the hundredth bush startles like the first")]
fn a_kind_of_landmark_seen_often_stops_startling() {
    let mut m = forager::mind(24, true);
    m.cfg.habituate = true;
    let mut felt = vec![];
    for n in 0..100u32 {
        // (Out of sight of every bush before it, looked at for five ticks.)
        let (x, y) = (1_000 + 40 * (n as i32 % 10), 1_000 + 40 * (n as i32 / 10));
        for k in 0..5 {
            let mut s = forager::sense(forager::DAY_TICKS + n * 5 + k, 0);
            (s.body.x, s.body.y) = (x, y);
            s.seen = vec![Seen { id: 9_000 + n, kind: Kind::Berry.k(), x: x + 3, y, approaching: false, available: false }];
            m.live(&s);
            if k == 0 { felt.push(m.last.percepts.iter().map(|p| p.error).max().expect("it sees the bush")); }
        }
    }
    println!("surprise at each tenth bush: {:?}", felt.iter().step_by(10).collect::<Vec<_>>());
    assert!(felt[0] >= 500, "the first is new: {}", felt[0]);
    assert!(felt[99] * 2 <= felt[0], "the hundredth bush startles like the first: {} against {}", felt[99], felt[0]);
}
