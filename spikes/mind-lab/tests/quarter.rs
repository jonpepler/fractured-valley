//! The habit of walking the ground it hunts (`Config::quarter`): what a save may hold of it.
use fv_mind_lab::long::ck::{legs_ck, Cx};
use fv_mind_lab::mind::{Mind, Temperament};
use fv_mind_lab::quarter::{Leg, Legs, Quarter, LEGS_MAX};
use fv_mind_lab::rng::hash;
use fv_mind_lab::store::Runtime;

fn mind() -> Mind<Runtime> {
    use fv_mind_lab::fox::{found::species, scenarios::SEED, world::World};
    let mut m = Mind::new(&species(&World::valley(SEED)).species, Temperament::MEDIUM, 1);
    m.cfg.quarter = Some(Quarter { leg: (1_000, 2_400), turn: 3, keep: 2_880, near: 400 });
    m
}
fn bytes(m: &mut Mind<Runtime>) -> Vec<u8> { let mut c = Cx::writer(); legs_ck(m, &mut c); c.buf }
fn read(m: &mut Mind<Runtime>, b: &[u8]) -> Option<Legs> { m.legs = Legs::default(); let mut c = Cx::reader(b.to_vec()); legs_ck(m, &mut c); (!c.bad() && c.at_end()).then(|| m.legs.clone()) }

/// Its tracks go through a save unchanged; cut, changed or random bytes are refused or read as tracks a mind could hold, never a panic, and
/// the mind that read them can walk on.
#[test]
fn saved_tracks_come_back_and_damaged_ones_do_no_harm() {
    let mut m = mind();
    let area = ((6_400, 6_400), (9_599, 9_599));
    let mut at = (8_000, 8_000);
    for t in 0..200 { let to = m.next_leg(t, 7, at, area, 600, |_| 500).unwrap(); at = ((at.0 + to.0) / 2, (at.1 + to.1) / 2); }
    assert_eq!(m.legs.past.len(), LEGS_MAX);
    let (b, was) = (bytes(&mut m), m.legs.clone());
    assert_eq!(read(&mut m, &b), Some(was));
    for cut in 0..b.len() { assert!(read(&mut m, &b[..cut]).is_none(), "cut at {cut}"); }
    let mut opened = 0;
    for k in 0..200_000u64 {
        let r = |i: u64| hash(k, i, 5, 0xf0de);
        let mut x = b.clone();
        if k % 4 == 0 { x = (0..r(0) % 80).map(|i| r(i + 9) as u8 >> (r(1) % 8)).collect(); }
        else { for i in 0..1 + r(2) % 4 { let n = x.len() as u64; x[(r(i + 3) % n) as usize] = r(i + 7) as u8; } }
        let Some(l) = read(&mut m, &x) else { continue };
        opened += 1;
        assert!(l.past.len() <= LEGS_MAX);
        let to = m.next_leg(300, 7, at, area, 600, |_| 500).unwrap();
        assert!((6_400..9_600).contains(&to.0) && (6_400..9_600).contains(&to.1), "{to:?}");
    }
    println!("{opened} of 200,000 damaged records opened");
    assert!(opened > 1_000);
    m.legs.past = vec![Leg { from: (1, 1), to: (1, 1), at: 1 }; LEGS_MAX + 1];
    let b = bytes(&mut m);
    assert!(read(&mut m, &b).is_none(), "too many");
    m.legs.past = vec![Leg { from: (-1, 1), to: (1, 1), at: 1 }];
    let b = bytes(&mut m);
    assert!(read(&mut m, &b).is_none(), "off the ground");
}
