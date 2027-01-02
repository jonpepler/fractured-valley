//! What the timing table says when the card did only some of it, or nothing:
//! a part the CPU did is the CPU compared with itself, and must not read as
//! the two having agreed.
//!
//! `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p fv-gpu-time`

#[path = "../../../../ci/gpu/need.rs"] mod need_gpu;
use fv_gpu::levels::GpuLevels;
use fv_gpu_time::{last_words, scenes::{Scene, SCENES}, time_on, Timed};

/// The still valley for 3 ticks, on a card `limit` has taken something from.
fn timed(limit: impl FnOnce(&mut GpuLevels)) -> Option<Timed> {
    let scene = Scene { warm: 0, ticks: 2, ..SCENES[0] };
    let r = need_gpu::need(fv_gpu::wait::block(time_on(&scene, async |_| (), limit)))?;
    eprintln!("{}", r.text());
    assert!(r.same(), "the worlds are the same whoever did it");
    Some(r)
}

#[test]
fn a_card_that_did_it_all_says_so() {
    let Some(r) = timed(|_| ()) else { return };
    assert_eq!((r.on_cpu, r.some, r.whole, r.gpu.is_empty()), ([0; 4], 0, 0, false));
    assert!(r.all_on_card() && r.any_on_card());
    assert!(r.text().contains("SAME WORLD after each of 3 ticks: ") && !r.text().contains("NOT ALL"));
}

#[test]
fn a_flow_the_cpu_did_is_named() {
    let Some(r) = timed(|g| g.pool.most_blocks = 100) else { return };
    assert_eq!((r.on_cpu, r.some, r.whole), ([0, 3, 0, 0], 3, 0), "the windows' blocks had no room");
    assert!(!r.all_on_card() && r.any_on_card() && r.gpu.is_empty(), "its time is in no column of the card's");
    assert!(r.text().contains("Of 3 ticks the CPU did\n  flow in 3\nfor want of room"), "{}", r.text());
}

#[test]
fn light_the_cpu_did_is_named() {
    let Some(r) = timed(|g| g.max_window = 1) else { return };
    assert_eq!((r.on_cpu, r.some, r.whole), ([0, 0, 0, 3], 3, 0));
    assert!(r.text().contains("Of 3 ticks the CPU did\n  light in 3\nfor want of room"), "{}", r.text());
}

#[test]
fn a_card_that_did_nothing_compared_nothing() {
    // (Light has room of its own: with none for the bricks alone, the card still lights them.)
    let Some(mut r) = timed(|g| (g.pool.max_slots, g.max_window) = (1, 1)) else { return };
    assert_eq!((r.on_cpu, r.some, r.whole), ([3; 4], 3, 3));
    assert!(!r.all_on_card() && !r.any_on_card());
    assert!(r.text().contains("NOTHING COMPARED") && !r.text().contains("SAME WORLD"), "{}", r.text());
    // Had it a part in one of the three, in the others a phase given back for a gas:
    (r.whole, r.given_back) = (2, 2);
    assert!(r.text().contains("SAME WORLD after each tick it had a part in\n(1 of 3): ") && r.text().contains("or (2 times) as a cell held more gas or the wind"), "{}", r.text());
}

#[test]
fn the_last_words_claim_no_more_than_was_compared() {
    assert!(last_words(false, true, true).starts_with("NOT THE SAME"));
    assert!(last_words(true, true, true).starts_with("ALL THE SAME"));
    assert!(last_words(true, false, true).starts_with("The same wherever the card had a part"));
    assert!(last_words(true, false, false).starts_with("NOTHING COMPARED"));
}
