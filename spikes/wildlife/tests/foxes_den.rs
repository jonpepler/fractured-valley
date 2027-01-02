//! A dog fox feeds his mate and their cubs at the den, wherever he hunts: from late winter to the
//! end of the cubs' milk days neither parent starves, no cub is lost to hunger, and the cubs
//! stay where they were born while they live on milk.
use fv_wildlife::{brain::MindBrain, sim::{Cause, Sim}, species::*, units::*};
use std::collections::BTreeMap;

#[test]
fn a_dog_fox_feeds_his_family_at_the_den() {
    // A pair whose ranges lie 600 m apart, in March, she two weeks off giving birth. (With food
    // passing only within 200 m, just such a mate and her five cubs starved while he was fat.)
    let mut s = Sim::new(5, 125, 125);
    s.sw.open_edge = true;
    let mut b = MindBrain::new();
    while s.day() < 62 { s.step(&mut b); }
    let vixen = s.place(FOX_I, true, 800, 30_000, 50_000);
    let dog = s.place(FOX_I, false, 800, 80_000, 85_000);
    let i = s.index_of(vixen).unwrap();
    s.animals[i].preg_n = 5;
    s.animals[i].preg_due = s.tick + 14 * DAY;
    s.close_books();
    b.adopt(&s);
    let end = s.day() + 14 + FOX.family.nest_d - 1;
    let mut born: BTreeMap<u32, (i32, i32)> = BTreeMap::new();
    while s.day() < end {
        s.step(&mut b);
        for a in s.animals.iter().filter(|a| a.sp == FOX_I && a.mother == Some(vixen)) {
            let at = *born.entry(a.id).or_insert((a.x, a.y));
            assert_eq!((a.x, a.y), at, "cub {} left the den at {} days", a.id, a.age_d(s.tick));
        }
    }
    let fat = |id| s.index_of(id).map(|i| s.animals[i].condition());
    let brought = s.diag.carried[FOX_I as usize][1] / 1000;
    println!("vixen {:?} and dog {:?} per mille of their most fat; he brought her {brought} g", fat(vixen), fat(dog));
    assert!(fat(vixen).is_some() && fat(dog).is_some(), "pick a seed in which no accident takes a parent: this is about feeding");
    assert_eq!(born.len(), 5);
    // (Accidents and disease may still take one, `fv_kinds::Family::other_deaths_ppm`.)
    let lost: Vec<_> = s.diag.life.iter().filter(|e| e.sp == FOX_I && e.cause == Some(Cause::Hunger)).collect();
    assert!(lost.is_empty(), "{lost:?}");
    assert!(brought > 2_000, "he brought her {brought} g");
}
