//! `mind::Config::starving_no_fade` (WO26, store `wip/wildlife-pause-25dec/starving-hares-asleep.md`):
//! a weaned hare on thin grass, past the lethal limit's start, ate for hours without its hunger
//! falling; `faded` took its hunger to nothing and it napped through the day it had left.
use fv_mind_lab::mind::NOGAIN_TICKS;

#[test]
fn a_starving_mind_on_thin_grass_still_feels_its_hunger() {
    let mut s = fv_mind_lab::fox::sim::Sim::new(fv_mind_lab::fox::scenarios::SEED);
    s.m.cfg.sleep_debt = true;
    s.m.eat_nogain = NOGAIN_TICKS;
    s.m.napping = true;
    // Off: eating that gained nothing for NOGAIN_TICKS fades any need to nothing while rest is on offer.
    assert_eq!(s.m.faded(1200), 0, "the fault: a starving need fades away");
    assert_eq!(s.m.faded(800), 0);
    s.m.cfg.starving_no_fade = true;
    // On: past the lethal limit's start it stays in full; below it, the old lesson still holds.
    assert_eq!(s.m.faded(1200), 1200, "past 1000 the need stays");
    assert_eq!(s.m.faded(800), 0, "below 1000 it fades as before (no all-night eating)");
}
