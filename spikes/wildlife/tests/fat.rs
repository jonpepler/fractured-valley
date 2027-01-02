//! What an animal does with more than it needs.
use fv_wildlife::{body::{digest, Flows}, sim::Sim, species::*, units::*};

/// A body burns off at once whatever fat it makes above the most its kind is given. So an animal whose appetite stops falling too early
/// eats on, and nobody sees it get too fat. What it eats is for its mind to choose.
///
/// Known gap, expected to fail: `fv-soak/known-gaps/wo34-animals.tsv`.
#[test]
#[should_panic(expected = "what it ate was burnt off")]
fn a_fat_animal_keeps_what_it_has_eaten() {
    let mut s = Sim::new(1, 40, 40);
    s.place(ROE_I, true, 900, 16_000, 16_000);
    let a = &mut s.animals[0];
    let most = ROE.body.fat_max_mg;
    a.fat = most;
    a.gut.0[Sub::Plant as usize] = ROE.food.gut_mg;
    let mut f = Flows::default();
    for t in 0..DAY { digest(a, t, &mut f); }
    assert!(a.gut.total() < ROE.food.gut_mg / 2, "it digested its meal");
    assert!(a.fat > most, "what it ate was burnt off: {} g of fat before the meal, {} g after", most / 1000, a.fat / 1000);
}
