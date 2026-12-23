//! Decision 24 (`wild::vital`): what its parts did in a run, from each directory's latest
//! checkpoint: births' own risks, milk, illness by route (exposures, cases, deaths, who has noticed
//! each route, who is sick now, wound cases by source), accidents (exposure, and carried infants'
//! deaths against those expected), leavers. `cargo run --release --example wild_d24 -- DIR [DIR...]`
use fv_mind_lab::long::harness::checkpoints;
use fv_mind_lab::wild::save::load_owned;
use fv_mind_lab::wild::vital::{ACCID24, ACC_INFANT_PPB_D, BIRTH24, EMIG24, ILL24, WS_OTHER};
use fv_mind_lab::wild::world::Cause;

fn main() {
    const ROUTES: [&str; 4] = ["water", "food", "wound", "contact"];
    for dir in std::env::args().skip(1) {
        let cks = checkpoints(std::path::Path::new(&dir));
        let Some((_, last)) = cks.first() else { eprintln!("{dir}: no checkpoints"); continue };
        let s = load_owned(std::fs::read(last).expect("reads")).expect("loads").sim;
        let (w, d) = (&s.w, &s.w.d24);
        let deaths = |c: Cause| w.ext3.deaths.iter().filter(|r| r.cause as usize == c.ix()).count();
        println!("{dir} (day {}, mode parts d24 = {:#04x})", w.day(), w.sw.d24);
        if w.sw.d24 & BIRTH24 != 0 {
            println!("  birth24: births {}, mothers doomed {} (died of birth {}), newborns doomed {} (died {}), child-ticks without milk {}, birth gaps cut by an infant's death {}",
                w.ext3.births.len(), d.mothers_doomed, deaths(Cause::Birth), d.newborns_doomed, deaths(Cause::Newborn), d.unmilked, d.gaps_cut);
        }
        if w.sw.d24 & ILL24 != 0 {
            let x = &d.ill;
            let alive: Vec<usize> = (0..w.bodies.len()).filter(|&i| w.bodies[i].alive).collect();
            let cause = [Cause::IllWater, Cause::IllFood, Cause::IllWound, Cause::IllContact];
            for r in 0..4 {
                let noticed = alive.iter().filter(|&&i| x.noticed[i] & (1 << r) != 0).count();
                let sick = alive.iter().filter(|&&i| x.sick[i] as usize == r + 1).count();
                println!("  ill24 {:7}: exposures {:9}, cases {:5}, deaths {:4} (expected from who fell sick {:.2}), sick now {:3}, alive who have noticed it {noticed}/{}",
                    ROUTES[r], x.exposures[r], x.cases[r], deaths(cause[r]), x.expect_ppm[r] as f64 / 1e6, sick, alive.len());
            }
            let foul = alive.iter().filter(|&&i| x.foul[i] != u32::MAX).count();
            println!("  ill24 background (ill_other, labelled): deaths {}; alive holding a water believed foul {foul}", deaths(Cause::IllOther));
            println!("  ill24 wounds gone bad by source (predator, violence, accident, other): cases {:?}, deaths {:?}", &x.wound_cases[..=WS_OTHER as usize], &x.wound_deaths[..=WS_OTHER as usize]);
        }
        if w.sw.d24 & ACCID24 != 0 {
            let a = &d.accid;
            let expect = a.infant_days as f64 * ACC_INFANT_PPB_D as f64 / 1e9;
            let mean = if a.infant_deaths > 0 { a.infant_r_sum / a.infant_deaths as i64 } else { 0 };
            println!("  accid24: exposure ticks (near, far, strike, fire, water, child by hearth) {:?}", a.ticks);
            println!("  accid24: deaths {} ({} carried infants, {} others); infants expected {expect:.2} from {} infant-days; infants' mean risk at death {mean} ppb (flat {})",
                deaths(Cause::Accident), a.infant_deaths, a.other_deaths, a.infant_days, ACC_INFANT_PPB_D);
        }
        if w.sw.d24 & EMIG24 != 0 {
            println!("  emig24: left {} (not deaths)", d.left.len());
        }
    }
}
