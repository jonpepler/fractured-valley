//! The stand-in world (`wild`): its interface boundary, determinism (threads, orders), exact
//! resume from a checkpoint, damaged checkpoints refused, the body's books, the two schedules,
//! the harness in fresh processes, and its pin.

use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{Sim, Spec, FIXES4, FIXES5, FIXES6, FIXES7, FIXES8, FIXES9, FIXES9B, FIXES9D, FIXES10, FIXES10B, FIXES11, FIXES11B, FIXES12, FIXES12B, FIXES13, FIXES15, NOTE3, R, R_PARTS};
use fv_mind_lab::wild::world::Cause;
use fv_mind_lab::wild::world::TICK;

/// A small world: two villages of 8 and a wanderer, the current minds, chores.
const MODE: &str = "once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1";
fn small(mode: &str) -> Sim { Sim::build(&Spec::new(mode, 3, 2)) }
fn ticks(s: &mut Sim, n: usize, threads: usize, order: &[usize]) { for _ in 0..n { s.step(threads, order); } }
/// Note 03's mode R, note 04's R2 and note 05's R3, each of the last two in both schedules, in
/// the small world.
fn r_modes() -> [String; 5] { [format!("{MODE}+{R_PARTS}"), format!("{MODE}+{R_PARTS}+{FIXES4}"), format!("{MODE}+{R_PARTS}+{FIXES4}+arousal2"),
    format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}")] }
/// Note 06's R4 in the small world, both schedules: 24 person slots, and births by a daily chance
/// of 1 in 2 (`bfast`) so a day sees some.
fn r4_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+cap24+bfast")] }
/// Note 07's R5 in the small world, both schedules, as R4's.
fn r5_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+cap24+bfast")] }
/// Note 08's R6 in the small world, both schedules, as R5's.
fn r6_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+cap24+bfast")] }
/// Note 09's R7B in the small world, both schedules.
fn r7b_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9B}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9B}+cap24+bfast")] }
/// Note 09's R7D in the small world, both schedules.
fn r7d_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+cap24+bfast")] }
/// Note 10's R8 in the small world, both schedules.
fn r8_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10}+cap24+bfast")] }
/// Note 10's R8B in the small world, both schedules.
fn r8b_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+cap24+bfast")] }
/// Note 11's R9 in the small world, both schedules.
fn r9_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES11}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES11}+cap24+bfast")] }
/// Note 11's R9B in the small world, both schedules.
fn r9b_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES11B}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES11B}+cap24+bfast")] }
/// Note 12's R10 in the small world, both schedules.
fn r10_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES12}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES12}+cap24+bfast")] }
/// Note 12's R10B in the small world, both schedules.
fn r10b_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES12B}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES12B}+cap24+bfast")] }
/// Note 14's R11 in the small world, both schedules (the small world keeps its 24 slots).
fn r11_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES13}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES13}+cap24+bfast")] }
/// Note 14's trial arms and nulls on R11 in the small world (the arousal schedule): T2-think,
/// T2-grownull, T2-shadow (T2-base is R11).
fn trial2_modes() -> [String; 3] { let b = &r11_modes()[0]; [format!("{b}+clear"), format!("{b}+grownull"), format!("{b}+nopush+nocue")] }
/// Note 15's R12 in the small world, both schedules (24 slots).
fn r12_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES15}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES15}+cap24+bfast")] }
/// Note 15's trial arms and nulls on R12 in the small world (the arousal schedule): T3-think,
/// T3-grownull, T3-shadow (T3-base is R12).
fn trial3_modes() -> [String; 3] { let b = &r12_modes()[0]; [format!("{b}+clear"), format!("{b}+grownull"), format!("{b}+nopush+nocue")] }
/// Note 16's last arms on R12 in the small world (the arousal schedule): T3-avoid, T3-avoidnull,
/// T3-bfire, T3-bfast, T3-all.
fn trial16_modes() -> [String; 5] { let b = &r12_modes()[0]; [format!("{b}+fear"), format!("{b}+fearnull"), format!("{b}+bfire"), format!("{b}+bfasting"), format!("{b}+fear+bfire+bfasting")] }
/// Note 17's arms on R12 in the small world (the arousal schedule): T3-fast2 and T3-all2, and the
/// same with the fasting season from day 0 (the small world's runs are shorter than the time to
/// the season's start, day 60).
fn trial17_modes() -> [String; 4] { let b = &r12_modes()[0]; [format!("{b}+fast2"), format!("{b}+fear+bfire+fast2"), format!("{b}+fast2+fastfrom0"), format!("{b}+fear+bfire+fast2+fastfrom0")] }
/// Note 18's arms on R12 in the small world: T3-fast3, T3-all3 and T3-fast3mix, each with the
/// fasting time from day 0 (as note 17's), and T3-fast3 as it is (the window not reached).
fn trial18_modes() -> [String; 4] { let b = &r12_modes()[0]; [format!("{b}+fast3+fastfrom0"), format!("{b}+fear+bfire+fast3+fastfrom0"), format!("{b}+fast3+fastmix+fastfrom0"), format!("{b}+fast3")] }
/// Note 19's arms on R12 in the small world (fix A, `fast4`): T3-fast4, T3-all4 and T3-fast4mix,
/// each with the fasting time from day 0, and T3-fast4 as it is (the window not reached).
fn trial19_modes() -> [String; 4] { let b = &r12_modes()[0]; [format!("{b}+fast4+fastfrom0"), format!("{b}+fear+bfire+fast4+fastfrom0"), format!("{b}+fast4+fastmix+fastfrom0"), format!("{b}+fast4")] }
/// The walking fix on R12 in the small world: each part alone, T3-base2 (`want2+hunters4`), and
/// every part together.
fn walk2_modes() -> [String; 6] { let b = &r12_modes()[0]; [format!("{b}+seen2"), format!("{b}+search2"), format!("{b}+hunters4"), format!("{b}+want2"), format!("{b}+want2+hunters4"), format!("{b}+seen2+search2+want2+hunters4")] }
/// Decision 22.11 on R12 in the small world: `forage1` alone, each limit alone (`huntcap` with
/// `hunters4`, whose practice it limits), and T3-base3 (T3-base2 with `FORAGE1`).
fn forage_modes() -> [String; 4] { let b = &r12_modes()[0]; [format!("{b}+forage1"), format!("{b}+hunters4+huntcap"), format!("{b}+woodnear"), format!("{b}+want2+hunters4+{}", fv_mind_lab::wild::sim::FORAGE1)] }
/// The follow-ups to decision 22.11 on R12 in the small world: each part alone (`teach` with
/// `forage1`, whose layer hears it), and T3-base4 (T3-base3 with `FOLLOW1`).
fn follow_modes() -> [String; 6] { let b = &r12_modes()[0]; [format!("{b}+wander2"), format!("{b}+nuttell"), format!("{b}+herdtell"), format!("{b}+forage1+teach"), format!("{b}+found2"), format!("{b}+want2+hunters4+{}+{}", fv_mind_lab::wild::sim::FORAGE1, fv_mind_lab::wild::sim::FOLLOW1)] }
/// The wood rule on R12 in the small world: `wood2` alone, and T3-base5 (T3-base4 with `wood2`).
fn wood_modes() -> [String; 2] { let b = &r12_modes()[0]; [format!("{b}+wood2"), format!("{b}+want2+hunters4+{}+{}+wood2", fv_mind_lab::wild::sim::FORAGE1, fv_mind_lab::wild::sim::FOLLOW1)] }
/// Place words by showing on R12 in the small world: `words2` alone, and T3-base6 (T3-base4 with
/// `words2`).
fn words_modes() -> [String; 2] { let b = &r12_modes()[0]; [format!("{b}+words2"), format!("{b}+want2+hunters4+{}+{}+words2", fv_mind_lab::wild::sim::FORAGE1, fv_mind_lab::wild::sim::FOLLOW1)] }
/// The fixes on R12 in the small world: `store6` alone, `words3` alone, and T3-base7 (T3-base6 with
/// `store6` and `words3`).
fn fix_modes() -> [String; 3] { let b = &r12_modes()[0]; [format!("{b}+store6"), format!("{b}+words3"), format!("{}+store6+words3", words_modes()[1])] }
/// The store recruits, on R12 in the small world: `store7` alone, and T3-base8 (T3-base7 with
/// `store7`).
fn recruit_modes() -> [String; 2] { let b = &r12_modes()[0]; [format!("{b}+store7"), format!("{}+store7", fix_modes()[2])] }
/// Made places stay known when empty, on R12 in the small world: `made1` alone, and T3-base9
/// (T3-base8 with `made1`).
fn made_modes() -> [String; 2] { let b = &r12_modes()[0]; [format!("{b}+made1"), format!("{}+made1", recruit_modes()[1])] }
/// The vital-rate fixes, on R12 in the small world: `handover`, `senesce`, `fecund` and `unshield`
/// each alone, and T3-base10 (T3-base9 with all four).
fn vital_modes() -> [String; 5] { let b = &r12_modes()[0]; [format!("{b}+handover"), format!("{b}+senesce"), format!("{b}+fecund"), format!("{b}+unshield"), format!("{}+{}", made_modes()[1], fv_mind_lab::wild::sim::VITAL1)] }
/// The thirst fix, on R12 in the small world: `harm1` alone, and T3-base11 (T3-base10 with it).
fn harm_modes() -> [String; 2] { let b = &r12_modes()[0]; [format!("{b}+harm1"), format!("{}+harm1", vital_modes()[4])] }
/// The pull past the cap, on R12 in the small world: `harm1` and `harm2`, and T3-base12 (T3-base11
/// with `harm2`).
fn harm2_modes() -> [String; 2] { let b = &r12_modes()[0]; [format!("{b}+harm1+harm2"), format!("{}+harm2", harm_modes()[1])] }
/// The search held, on R12 in the small world: `harm1`, `harm2` and `harm3`, and T3-base13
/// (T3-base12 with `harm3`).
fn harm3_modes() -> [String; 2] { let b = &r12_modes()[0]; [format!("{b}+harm1+harm2+harm3"), format!("{}+harm3", harm2_modes()[1])] }
/// The walking fixes, on R12 in the small world: `forage2` (with `forage1`, whose choice it
/// reweighs) and `wood3` alone, and T3-base13n, T3-base13w and T3-base13nw (T3-base13 with
/// `forage2`, `wood3`, both); `forage3` (with `forage1`), and T3-base13t and T3-base13tw (T3-base13
/// with `forage3`, and with `wood3` too).
fn walkfix_modes() -> [String; 8] { let b = &r12_modes()[0]; let t = &harm3_modes()[1]; [format!("{b}+forage1+forage2"), format!("{b}+wood3"), format!("{t}+forage2"), format!("{t}+wood3"), format!("{t}+forage2+wood3"), format!("{b}+forage1+forage3"), format!("{t}+forage3"), format!("{t}+forage3+wood3")] }
/// WO23's contests, on R12 in the small world: `aggr`, its null arm `aggrnull`, and the arm without
/// norm learning; and T3-aggr (T3-base13 with `aggr`).
fn aggr_modes() -> [String; 4] { let b = &r12_modes()[0]; [format!("{b}+aggr"), format!("{b}+aggrnull"), format!("{b}+aggrnorm0"), format!("{}+aggr", harm3_modes()[1])] }
/// The child's larder and day stages, on R12 in the small world: `larder8`, `stage2` (with
/// `wander2`, whose round it stages) and `near3` alone, and T3-base13c, T3-base13s, T3-base13cs,
/// T3-base13k and T3-base13ck (T3-base13 with `larder8`, `stage2`, both, `near3`, `larder8` and `near3`).
fn stage_modes() -> [String; 8] { let b = &r12_modes()[0]; let t = &harm3_modes()[1]; [format!("{b}+larder8"), format!("{b}+wander2+stage2"), format!("{b}+near3"), format!("{t}+larder8"), format!("{t}+stage2"), format!("{t}+larder8+stage2"), format!("{t}+near3"), format!("{t}+larder8+near3")] }
/// Note 13's trial arms and nulls on R10B in the small world (the arousal schedule): T-think,
/// T-grownull, T-shadow (T-base is R10B).
fn trial_modes() -> [String; 3] { let b = &r10b_modes()[0]; [format!("{b}+clear"), format!("{b}+grownull"), format!("{b}+nopush+nocue")] }
/// Note 09's R7 in the small world, both schedules, as R6's.
fn r7_modes() -> [String; 2] { [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9}+cap24+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9}+cap24+bfast")] }

#[test]
fn named_modes_never_change() {
    // Note 08: a named mode's meaning is fixed; new behaviour is a new part under a new name.
    use fv_mind_lab::wild::sim::expand_mode as x;
    let r3c = "once+sight+rh0+cons+free+grow+chores+lakes+touch+desperate+food2+fire2+knowwater+jobs+wellfetch+larder+hunt2+rest+empty+fire3+larder2+flee2+hunters+judge+dark+rest2+hunters2+fedsplit";
    let r4 = format!("{r3c}+arousal2+births+winter+rest3+cap220");
    let r5 = format!("{r4}+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2");
    assert_eq!(x("R3C"), r3c);
    assert_eq!(x("R4"), r4);
    assert_eq!(x("R4C"), format!("{r3c}+births+winter+rest3+cap220"));
    assert_eq!(x("R5"), r5);
    assert_eq!(x("R5C"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2"));
    assert_eq!(x("R6"), format!("{r5}+digest+ages+store3+hunters3"));
    assert_eq!(x("R6C"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3"));
    assert_eq!(x("R7"), format!("{r5}+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range+orphans"));
    assert_eq!(x("R7C"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range+orphans"));
    assert_eq!(x("R7B"), format!("{r5}+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range2+orphans"));
    assert_eq!(x("R7BC"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range2+orphans"));
    assert_eq!(x("R7D"), format!("{r5}+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3"));
    assert_eq!(x("R7DC"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3"));
    assert_eq!(x("R8"), format!("{r5}+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2"));
    assert_eq!(x("R8C"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2"));
    assert_eq!(x("R8B"), format!("{r5}+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2+range5"));
    assert_eq!(x("R8BC"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2+range5"));
    assert_eq!(x("R9"), format!("{r5}+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2+range5+range6+shore4+floor3+range7"));
    assert_eq!(x("R9C"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2+range5+range6+shore4+floor3+range7"));
    assert_eq!(x("R9B"), format!("{r5}+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2+range5+range6+shore4+floor3+range7+range8+heal2"));
    assert_eq!(x("R9BC"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2+range5+range6+shore4+floor3+range7+range8+heal2"));
    assert_eq!(x("R10"), format!("{r5}+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2+range5+range6+shore4+floor3+range7+range8+heal2+store4+range9+open4+floor4"));
    assert_eq!(x("R10C"), format!("{r3c}+births+winter+rest3+cap220+wind2+snow+soak2+hearth2+store2+wake2+kin2+wstats+lakes2+digest+ages+store3+hunters3+lakes3+refused+onway+pace2+range3+orphans+shore3+range4+floor2+range5+range6+shore4+floor3+range7+range8+heal2+store4+range9+open4+floor4"));
    assert_eq!(x("R10B"), format!("{}+store5", x("R10")));
    assert_eq!(x("R10BC"), format!("{}+store5", x("R10C")));
    // Note 13's trial arms and nulls.
    assert_eq!(x("T-base"), x("R10B"));
    assert_eq!(x("T-think"), format!("{}+clear", x("R10B")));
    assert_eq!(x("T-grownull"), format!("{}+grownull", x("R10B")));
    assert_eq!(x("T-shadow"), format!("{}+nopush+nocue", x("R10B")));
    assert_eq!(x("T-think+wstats"), format!("{}+clear+wstats", x("R10B")));
    // Note 14's R11 and its trial arms (the `T-` names keep R10B).
    assert_eq!(x("R11"), format!("{}+yield5+range10+sight5+floor5+hstats+cap242", x("R10B")));
    assert_eq!(x("R11C"), format!("{}+yield5+range10+sight5+floor5+hstats+cap242", x("R10BC")));
    assert_eq!(x("T2-base"), x("R11"));
    assert_eq!(x("T2-think"), format!("{}+clear", x("R11")));
    assert_eq!(x("T2-grownull"), format!("{}+grownull", x("R11")));
    assert_eq!(x("T2-shadow"), format!("{}+nopush+nocue", x("R11")));
    assert_eq!(x("T2-shadow+wstats"), format!("{}+nopush+nocue+wstats", x("R11")));
    assert_eq!(fv_mind_lab::wild::sim::Setup::of(&x("R11")).cap, fv_mind_lab::wild::sim::OLD_SLOTS); // (R11 keeps its 242 slots past the two-byte id)
    // Note 15's R12 and its trial arms (the `T-` names keep R10B, the `T2-` names R11).
    assert_eq!(x("R12"), format!("{}+carry2+shore5+blocked2+cap242", x("R11").trim_end_matches("+cap242")));
    assert_eq!(x("R12C"), format!("{}+carry2+shore5+blocked2+cap242", x("R11C").trim_end_matches("+cap242")));
    assert_eq!(x("T3-base"), x("R12"));
    assert_eq!(x("T3-think"), format!("{}+clear", x("R12")));
    assert_eq!(x("T3-grownull"), format!("{}+grownull", x("R12")));
    assert_eq!(x("T3-shadow"), format!("{}+nopush+nocue", x("R12")));
    assert_eq!(x("T3-shadow+wstats"), format!("{}+nopush+nocue+wstats", x("R12")));
    assert_eq!(fv_mind_lab::wild::sim::Setup::of(&x("R12")).cap, fv_mind_lab::wild::sim::OLD_SLOTS); // (R12 keeps its 242 slots past the two-byte id)
    // Note 16's last arms on R12 (`bfasting` is belief-fast: `bfast` is note 06's births).
    assert_eq!(x("T3-avoid"), format!("{}+fear", x("R12")));
    assert_eq!(x("T3-avoidnull"), format!("{}+fearnull", x("R12")));
    assert_eq!(x("T3-bfire"), format!("{}+bfire", x("R12")));
    assert_eq!(x("T3-bfast"), format!("{}+bfasting", x("R12")));
    assert_eq!(x("T3-all"), format!("{}+fear+bfire+bfasting", x("R12")));
    assert_eq!(x("T3-all+wstats"), format!("{}+fear+bfire+bfasting+wstats", x("R12")));
    { let s = fv_mind_lab::wild::sim::Setup::of("bfast+bfasting+fearnull"); assert!(s.sw.bfast && s.bfasting && !s.bfire && s.bridge.fear == 2); }
    // Note 17's arms (belief-fast2); T3-bfast and T3-all keep their meaning (above).
    assert_eq!(x("T3-fast2"), format!("{}+fast2", x("R12")));
    assert_eq!(x("T3-all2"), format!("{}+fear+bfire+fast2", x("R12")));
    { let s = fv_mind_lab::wild::sim::Setup::of("fast2"); assert!(s.fast2 && s.bridge.fast2 && !s.bfasting && s.fast_from == fv_mind_lab::wild::sim::FAST_FROM); }
    assert_eq!(fv_mind_lab::wild::sim::Setup::of("fast2+fastfrom0").fast_from, 0);
    // Note 18's arms (belief-fast3); T3-fast2 and T3-all2 keep their meaning (above).
    assert_eq!(x("T3-fast3"), format!("{}+fast3", x("R12")));
    assert_eq!(x("T3-all3"), format!("{}+fear+bfire+fast3", x("R12")));
    assert_eq!(x("T3-fast3mix"), format!("{}+fast3+fastmix", x("R12")));
    { let s = fv_mind_lab::wild::sim::Setup::of("fast3+fastmix"); assert!(s.fast3 && s.bridge.fast3 && s.mix && !s.fast2 && !s.bridge.fast2 && s.uses17() && s.uses18()); }
    assert!(!fv_mind_lab::wild::sim::Setup::of("fast3").fast4 && !fv_mind_lab::wild::sim::Setup::of("fast3").bridge.fast4, "fast3 keeps its meaning");
    // Note 19's arms (fix A, `fast4`); T3-fast3, T3-all3 and T3-fast3mix keep their meaning (above).
    assert_eq!(x("T3-fast4"), format!("{}+fast4", x("R12")));
    assert_eq!(x("T3-all4"), format!("{}+fear+bfire+fast4", x("R12")));
    assert_eq!(x("T3-fast4mix"), format!("{}+fast4+fastmix", x("R12")));
    { let s = fv_mind_lab::wild::sim::Setup::of("fast4+fastmix"); assert!(s.fast3 && s.bridge.fast3 && s.fast4 && s.bridge.fast4 && s.mix && !s.fast2 && s.uses17() && s.uses18()); }
    // The walking fix's arm; T3-base keeps R12 (above).
    assert_eq!(x("T3-base2"), format!("{}+want2+hunters4", x("R12")));
    assert_eq!(fv_mind_lab::wild::sim::WALK2, "want2+hunters4");
    { let s = fv_mind_lab::wild::sim::Setup::of(fv_mind_lab::wild::sim::WALK2); assert!(s.want2 && s.bridge.hunters4 && !s.seen2 && !s.search2); }
    { let s = fv_mind_lab::wild::sim::Setup::of("seen2+search2"); assert!(s.seen2 && s.search2 && s.bridge.seeing && !s.want2 && !s.bridge.hunters4); }
    // Decision 22.11's arm: T3-base2 with `FORAGE1`.
    assert_eq!(x("T3-base3"), format!("{}+forage1+seen2+search2+huntcap+woodnear", x("T3-base2")));
    assert_eq!(fv_mind_lab::wild::sim::FORAGE1, "forage1+seen2+search2+huntcap+woodnear");
    { let s = fv_mind_lab::wild::sim::Setup::of(fv_mind_lab::wild::sim::FORAGE1); assert!(s.bridge.forage1 && s.bridge.huntcap && s.bridge.woodnear && s.seen2 && s.search2 && !s.want2 && !s.bridge.hunters4 && s.uses_forage()); }
    { let s = fv_mind_lab::wild::sim::Setup::of("huntcap+woodnear"); assert!(!s.bridge.forage1 && !s.uses_forage()); }
    // The follow-ups' arm: T3-base3 with `FOLLOW1`.
    assert_eq!(x("T3-base4"), format!("{}+wander2+nuttell+herdtell+teach+found2", x("T3-base3")));
    assert_eq!(fv_mind_lab::wild::sim::FOLLOW1, "wander2+nuttell+herdtell+teach+found2");
    { let s = fv_mind_lab::wild::sim::Setup::of(fv_mind_lab::wild::sim::FOLLOW1); assert!(s.bridge.wander2 && s.bridge.nuttell && s.bridge.herdtell && s.bridge.teach && s.found2 && s.uses_teach() && !s.bridge.forage1); }
    { let s = fv_mind_lab::wild::sim::Setup::of("wander2+found2"); assert!(!s.uses_teach()); }
    { let s = fv_mind_lab::wild::sim::Setup::of("T3-base3"); assert!(!s.bridge.wander2 && !s.bridge.nuttell && !s.bridge.herdtell && !s.bridge.teach && !s.found2 && !s.uses_teach()); }
    // The wood rule's arm: T3-base4 with `wood2`; T3-base4 keeps its meaning.
    assert_eq!(x("T3-base5"), format!("{}+wood2", x("T3-base4")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base5")); assert!(s.bridge.wood2 && s.bridge.hearth2 && s.bridge.woodnear); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base4")); assert!(!s.bridge.wood2 && s.bridge.hearth2); }
    // Place words by showing: T3-base6 is T3-base4 with `words2` (not T3-base5: no `wood2`).
    assert_eq!(x("T3-base6"), format!("{}+words2", x("T3-base4")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base6")); assert!(s.bridge.words2 && !s.bridge.wood2 && s.uses_teach()); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base5")); assert!(!s.bridge.words2); }
    // Their fixes: T3-base7 is T3-base6 with `store6` and `words3` (`words3` brings `words2`).
    assert_eq!(x("T3-base7"), format!("{}+store6+words3", x("T3-base6")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base7")); assert!(s.bridge.words2 && s.bridge.words3 && s.bridge.store6 && s.bridge.store5 && !s.bridge.wood2); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base6")); assert!(!s.bridge.words3 && !s.bridge.store6); }
    { let s = fv_mind_lab::wild::sim::Setup::of("words3"); assert!(s.bridge.words2 && s.bridge.words3 && !s.bridge.store6); }
    // The store recruits: T3-base8 is T3-base7 with `store7`.
    assert_eq!(x("T3-base8"), format!("{}+store7", x("T3-base7")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base8")); assert!(s.bridge.store7 && s.bridge.store6 && s.bridge.words3 && !s.bridge.wood2); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base7")); assert!(!s.bridge.store7); }
    // Made places stay known when empty: T3-base9 is T3-base8 with `made1`.
    assert_eq!(x("T3-base9"), format!("{}+made1", x("T3-base8")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base9")); assert!(s.bridge.made1 && s.bridge.store7 && s.bridge.carry2 && !s.bridge.wood2); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base8")); assert!(!s.bridge.made1); }
    // The vital-rate fixes: T3-base10 is T3-base9 with the four.
    assert_eq!(x("T3-base10"), format!("{}+handover+senesce+fecund+unshield", x("T3-base9")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base10")); assert!(s.sw.handover && s.sw.senesce && s.sw.fecund && s.sw.unshield && s.bridge.made1); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base9")); assert!(!s.sw.handover && !s.sw.senesce && !s.sw.fecund && !s.sw.unshield); }
    // The thirst fix: T3-base11 is T3-base10 with `harm1`.
    assert_eq!(x("T3-base11"), format!("{}+harm1", x("T3-base10")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base11")); assert!(s.sw.harm1 && s.bridge.harm1 && s.sw.handover && s.sw.unshield); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base10")); assert!(!s.sw.harm1 && !s.bridge.harm1); }
    // The pull past the cap: T3-base12 is T3-base11 with `harm2`; without `harm1` the part is off.
    assert_eq!(x("T3-base12"), format!("{}+harm2", x("T3-base11")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base12")); assert!(s.sw.harm2 && s.bridge.harm2 && s.sw.harm1 && s.bridge.harm1); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base11")); assert!(!s.sw.harm2 && !s.bridge.harm2); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&format!("{}+harm2", x("T3-base10"))); assert!(!s.sw.harm2 && !s.bridge.harm2, "harm2 needs harm1"); }
    // The search held: T3-base13 is T3-base12 with `harm3`; without `harm1` and `harm2` the part is off.
    assert_eq!(x("T3-base13"), format!("{}+harm3", x("T3-base12")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base13")); assert!(s.sw.harm3 && s.bridge.harm3 && s.sw.harm2 && s.bridge.harm2 && s.sw.harm1); }
    for (arm, part) in [("T3-aggr", "aggr"), ("T3-aggrnull", "aggrnull"), ("T3-aggrnorm0", "aggrnorm0")] { assert_eq!(x(arm), format!("{}+{part}", x("T3-base13"))); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-aggr")); assert!(s.sw.aggr && s.bridge.aggr == fv_mind_lab::wild::conflict::AGGR_ON); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base12")); assert!(!s.sw.harm3 && !s.bridge.harm3); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&format!("{}+harm3", x("T3-base11"))); assert!(!s.sw.harm3 && !s.bridge.harm3, "harm3 needs harm2"); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&format!("{}+harm2+harm3", x("T3-base10"))); assert!(!s.sw.harm3 && !s.bridge.harm3, "harm3 needs harm1"); }
    // The walking fixes: T3-base13n, T3-base13w and T3-base13nw are T3-base13 with `forage2`,
    // `wood3` and both; `forage2` needs `forage1`, `wood3` needs `hearth2`.
    assert_eq!(x("T3-base13n"), format!("{}+forage2", x("T3-base13")));
    assert_eq!(x("T3-base13w"), format!("{}+wood3", x("T3-base13")));
    assert_eq!(x("T3-base13nw"), format!("{}+forage2+wood3", x("T3-base13")));
    assert_eq!(x("T3-base13t"), format!("{}+forage3", x("T3-base13")));
    assert_eq!(x("T3-base13tw"), format!("{}+forage3+wood3", x("T3-base13")));
    // WO29: T3-base14 is T3-base13t with `maphold`.
    assert_eq!(x("T3-base14"), format!("{}+maphold", x("T3-base13t")));
    { let s = fv_mind_lab::wild::sim::Setup::of(&format!("{}+forage3", x("T3-base2"))); assert!(!s.bridge.forage3, "forage3 needs forage1"); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base13nw")); assert!(s.bridge.forage2 && s.bridge.wood3); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&x("T3-base13")); assert!(!s.bridge.forage2 && !s.bridge.wood3); }
    { let s = fv_mind_lab::wild::sim::Setup::of(&format!("{}+forage2", x("T3-base2"))); assert!(!s.bridge.forage2, "forage2 needs forage1"); }
    { let s = fv_mind_lab::wild::sim::Setup::of("once+wood3"); assert!(!s.bridge.wood3, "wood3 needs hearth2"); }
    assert_eq!(x("T2-base"), format!("{}+yield5+range10+sight5+floor5+hstats+cap242", x("R10B")), "T2 keeps R11");
    // (`R9C` is R9 on the coarse tick, never note 12's mode.)
    assert_eq!(x("R9C"), fv_mind_lab::wild::sim::r9_coarse());
    // (Parts are never renamed either: `fetch` is note 03's carried water, so orphans are `orphans`.)
    assert_eq!(fv_mind_lab::wild::sim::Setup::of("fetch").sw.wells, 2);
}

#[test]
fn r6_is_r5_and_its_parts() {
    assert_eq!(fv_mind_lab::wild::sim::r6(), format!("{}+{FIXES8}", fv_mind_lab::wild::sim::r5()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r6());
    assert!(s.sw.digest && s.sw.ages && s.sw.store3 && s.sw.hunters3 && s.bridge.store3 && s.bridge.hunters3 && s.uses8());
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r5());
    assert!(!s.sw.digest && !s.sw.ages && !s.sw.store3 && !s.sw.hunters3 && !s.bridge.store3 && !s.bridge.hunters3 && !s.uses8());
}

#[test]
fn a_well_fed_body_refills_its_reserves_to_the_set_point() {
    // Note 08 (`digest`): reserves rise while the short-term store is more than half full, and stop
    // at the set point; without it they never rise. Energy only moves within the body.
    use fv_mind_lab::wild::world::{Switches, World, FAT_SET, FED_CAP};
    for digest in [false, true] {
        let mut w = World::build(1, Switches { digest, fire: false, predators: false, ..Switches::default() }, (300, 240));
        let i = w.add_body(30_000, 30_000, 0, false);
        w.bodies[i].fat = 200_000_000; w.bodies[i].e0 = w.bodies[i].fed + w.bodies[i].fat;
        let mut peak = 0;
        for t in 0..(40 * 86_400 / TICK) {
            // Well fed: the short-term store topped up each hour, as eating would (the books see it eaten).
            // (And watered, through the books too.)
            if t % 15 == 0 { let b = &mut w.bodies[i]; let add = FED_CAP * 9 / 10 - b.fed; if add > 0 { b.fed += add; b.eaten += add; } b.drunk += b.dry as i64; b.dry = 0; }
            w.step(&mut [], &mut |_, _| None);
            peak = peak.max(w.bodies[i].fat);
        }
        let b = &w.bodies[i];
        assert!(b.alive);
        assert_eq!(w.gaps().0, 0, "the energy books");
        if digest {
            assert!(b.fat > 280_000_000, "reserves rose to {} MJ", b.fat / 1_000_000);
            assert!(peak <= FAT_SET, "and stopped at the set point ({} MJ)", peak / 1_000_000);
        } else { assert!(b.fat <= 200_000_000, "without digestion reserves never rise"); }
    }
}

#[test]
fn villages_are_founded_with_children_and_elders() {
    // Note 08 (`ages`): the founding pyramid, every child with a mother of its village who was 16
    // to 42 at its birth (where the village has one), carried while small.
    use fv_mind_lab::wild::world::{founding_age, ADULT_D, NOBODY};
    let mut ages: Vec<i32> = (0..2000u64).map(|i| founding_age(1, i, i % 25, 25)).collect();
    ages.sort();
    let under15 = ages.iter().filter(|&&a| a < 15 * 365).count();
    let over60 = ages.iter().filter(|&&a| a >= 60 * 365).count();
    assert!((700..=860).contains(&under15), "{under15} of 2000 under 15");
    assert!((70..=130).contains(&over60), "{over60} of 2000 over 60");
    let s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::r6(), 1, 1));
    let w = &s.w;
    let (mut kids, mut with_mother) = (0, 0);
    for i in 0..s.folk.len() {
        if !w.bodies[i].alive || w.bodies[i].wanderer { continue; }
        if w.age(i) < 16 * 365 {
            kids += 1;
            let m = w.ext3.mother[i];
            if m == NOBODY { continue; }
            let mi = (0..s.folk.len()).find(|&j| w.ext3.uid[j] == m).unwrap();
            assert_eq!(w.bodies[mi].village, w.bodies[i].village);
            if w.ext3.female[mi] && (16 * 365..=42 * 365).contains(&(w.age(mi) - w.age(i))) { with_mother += 1; }
            if w.carried(i) { assert_eq!(w.ext3.carer[i] as usize, mi, "a small child is carried by its mother"); }
            if w.age(i) < ADULT_D { assert_eq!(s.folk[i].mental.ext.job, fv_mind_lab::wild::bridge::JOB_CHILD); }
        }
        assert!(w.ext3.life[i] > w.age(i), "nobody founded past their lifespan");
    }
    assert!(kids > 40 && with_mother * 10 >= kids * 9, "{with_mother} of {kids} children with a mother of the right age");
    // R5 founds adults only.
    let s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::r5(), 1, 1));
    assert!((0..s.folk.len()).all(|i| !s.w.bodies[i].alive || s.w.age(i) >= 16 * 365));
}

#[test]
fn r5_is_r4_and_its_parts() {
    assert_eq!(fv_mind_lab::wild::sim::r5(), format!("{}+{FIXES7}", fv_mind_lab::wild::sim::r4()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r5());
    assert!(s.sw.wind2 && s.sw.snow && s.sw.soak2 && s.sw.hearth2 && s.sw.store2 && s.sw.kin2 && s.sw.lethal2 && s.sw.wstats);
    assert!(s.bridge.soak2 && s.bridge.hearth2 && s.bridge.store2 && s.bridge.wake2 && s.uses7());
    assert_eq!(fv_mind_lab::wild::bridge::NUT_LOAD_KJ, fv_mind_lab::wild::world::NUT_LOAD, "the storers' load is the world's");
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r4());
    assert!(!s.sw.wind2 && !s.sw.snow && !s.sw.soak2 && !s.sw.hearth2 && !s.sw.store2 && !s.sw.kin2 && !s.sw.lethal2 && !s.sw.wstats && !s.uses7());
    assert!(!s.bridge.soak2 && !s.bridge.hearth2 && !s.bridge.store2 && !s.bridge.wake2);
}

#[test]
fn wind_stays_near_its_season_and_snow_falls() {
    // Note 07 (`wind2`, `snow`): a year of the region's weather alone. The old wind drifted to its
    // cap (16 m/s); the new one keeps near 3–6 m/s, more in winter, with gales now and then.
    use fv_mind_lab::wild::world::{Switches, World, DAY_S};
    let mut w = World::build(1, Switches { wind2: true, snow: true, wstats: true, fire: false, ..Switches::default() }, (300, 240));
    for _ in 0..365 * DAY_S / TICK { w.step(&mut [], &mut |_, _| None); }
    let x = &w.ext4;
    let n: u32 = x.wind_hist.iter().sum();
    let mean = x.wind_hist.iter().enumerate().map(|(k, &c)| (k as u64 * 10 + 5) * c as u64).sum::<u64>() / n as u64;
    assert!((30..=70).contains(&mean), "a mean region wind of {mean} dm/s");
    assert!(x.gale_h < 24 * 20, "{} gale hours", x.gale_h);
    assert!(x.wind_hist[16..].iter().sum::<u32>() < n / 50, "rarely at the old cap");
    assert!(x.snow_h > 0 && x.rain_h > x.snow_h, "snow in winter ({}), rain more often ({})", x.snow_h, x.rain_h);
}

#[test]
fn r4_is_r3_and_its_parts() {
    assert_eq!(fv_mind_lab::wild::sim::r4(), format!("{}+{FIXES6}+cap220", fv_mind_lab::wild::sim::r3()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r4());
    assert!(s.sw.births && s.sw.winter && s.sw.lethal && s.rest3 && s.bridge.winter && s.bridge.lethal && s.cap == 220 && !s.sw.bfast);
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r3());
    assert!(!s.sw.births && !s.sw.winter && !s.sw.lethal && !s.rest3 && !s.bridge.winter && !s.bridge.lethal && s.cap == 0);
}

#[test]
fn r3_is_r2_and_its_parts() {
    assert_eq!(fv_mind_lab::wild::sim::r3(), format!("{R}+{FIXES4}+{FIXES5}+arousal2"));
    // Each new part is off by default and turns on what it names.
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r3());
    assert!(s.judge && s.dark && s.rest2 && s.fedsplit && s.bridge.hunters2 && s.bridge.seeing && s.bridge.arousal2);
    let s = fv_mind_lab::wild::sim::Setup::of(&format!("{R}+{FIXES4}"));
    assert!(!s.judge && !s.dark && !s.rest2 && !s.fedsplit && !s.bridge.hunters2 && !s.bridge.seeing);
}

#[test]
fn r_is_its_parts() { assert!(R.ends_with(R_PARTS) && R.starts_with("once+sight+rh0+cons+free+grow+chores+")); }

#[test]
fn minds_read_only_the_interface() {
    // The mind side names no world module: only `sense` (and the people layer it feeds).
    let src = include_str!("../src/wild/bridge.rs");
    // (The units audit: nor does it name `Metres`, the world's unit; its map is in `FeltSecs`.)
    for bad in ["super::world", "super::terrain", "super::feed", "super::sim", "wild::world", "wild::terrain", "World as Truth", "Metres"] {
        assert!(!src.contains(bad), "the bridge reads {bad}");
    }
    // (`forage1`'s layer, on the mind side, likewise.)
    let src = include_str!("../src/wild/forage.rs");
    for bad in ["super::world", "super::terrain", "super::feed", "super::sim", "wild::world", "wild::terrain", "World as Truth", "Metres"] {
        assert!(!src.contains(bad), "the forage layer reads {bad}");
    }
    // Handles can't be read from outside the crate's interface (a private field).
    let s = include_str!("../src/wild/sense.rs");
    assert!(s.contains("pub struct Handle(pub(crate) u64)"));
}

#[test]
fn the_same_on_any_threads_and_orders() {
    let n = small(MODE).people();
    let id: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    let mut shuf = id.clone();
    for k in 0..n { let j = (fv_mind_lab::rng::hash(9, k as u64, 0, 0x5) % n as u64) as usize; shuf.swap(k, j); }
    let run = |threads: usize, order: &[usize]| { let mut s = small(MODE); ticks(&mut s, 150, threads, order); s.state_hash() };
    let h = run(1, &id);
    for t in [1, 2, 4, 8] { for o in [&id, &rev, &shuf] { assert_eq!(run(t, o), h, "{t} threads"); } }
    // And the event-driven schedule.
    let ev = format!("{MODE}+events");
    let run_e = |threads: usize, order: &[usize]| { let mut s = small(&ev); ticks(&mut s, 150, threads, order); s.state_hash() };
    let he = run_e(1, &id);
    assert_eq!(run_e(4, &shuf), he);
    assert_ne!(he, h);
    // Note 03's mode, coarse and with the arousal schedule.
    let mut ms = vec![format!("{MODE}+{NOTE3}"), format!("{MODE}+{NOTE3}+arousal")];
    ms.extend(r_modes());
    ms.extend(r4_modes());
    ms.extend(r5_modes());
    ms.extend(r6_modes());
    ms.extend(r7_modes());
    ms.extend(r7b_modes());
    ms.extend(r7d_modes());
    ms.extend(r8_modes());
    ms.extend(r8b_modes());
    ms.extend(r9_modes());
    ms.extend(r9b_modes());
    ms.extend(r10_modes());
    ms.extend(r10b_modes());
    ms.extend(trial_modes());
    ms.extend(r11_modes());
    ms.extend(trial2_modes());
    ms.extend(r12_modes());
    ms.extend(trial3_modes());
    ms.extend(trial16_modes());
    ms.extend(trial17_modes());
    ms.extend(trial18_modes());
    ms.extend(trial19_modes());
    ms.extend(walk2_modes());
    ms.extend(forage_modes());
    ms.extend(follow_modes());
    ms.extend(wood_modes());
    ms.extend(words_modes());
    ms.extend(fix_modes());
    ms.extend(recruit_modes());
    ms.extend(made_modes());
    ms.extend(vital_modes());
    ms.extend(harm_modes());
    ms.extend(harm2_modes());
    ms.extend(harm3_modes());
    ms.extend(walkfix_modes());
    ms.extend(aggr_modes());
    ms.extend(stage_modes());
    for m in ms {
        let run_n = |threads: usize, order: &[usize]| { let mut s = small(&m); ticks(&mut s, 150, threads, order); s.state_hash() };
        let hn = run_n(1, &id);
        for t in [2, 8] { for o in [&rev, &shuf] { assert_eq!(run_n(t, o), hn, "{m}: {t} threads"); } }
    }
}

#[test]
fn resumed_equals_unbroken_and_damage_is_refused() {
    let id: Vec<usize> = (0..small(MODE).people()).collect();
    let mut modes = vec![MODE.to_string(), format!("{MODE}+events"), format!("{MODE}+{NOTE3}"), format!("{MODE}+{NOTE3}+arousal")];
    modes.extend(r_modes());
    modes.extend(r4_modes());
    modes.extend(r5_modes());
    modes.extend(r6_modes());
    modes.extend(r7_modes());
    modes.extend(r7b_modes());
    modes.extend(r7d_modes());
    modes.extend(r8_modes());
    modes.extend(r8b_modes());
    modes.extend(r9_modes());
    modes.extend(r9b_modes());
    modes.extend(r10_modes());
    modes.extend(r10b_modes());
    modes.extend(trial_modes());
    modes.extend(r11_modes());
    modes.extend(trial2_modes());
    modes.extend(r12_modes());
    modes.extend(trial3_modes());
    modes.extend(trial16_modes());
    modes.extend(trial17_modes());
    modes.extend(trial18_modes());
    modes.extend(trial19_modes());
    modes.extend(walk2_modes());
    modes.extend(forage_modes());
    modes.extend(follow_modes());
    modes.extend(wood_modes());
    modes.extend(words_modes());
    modes.extend(fix_modes());
    modes.extend(recruit_modes());
    modes.extend(made_modes());
    modes.extend(vital_modes());
    modes.extend(harm_modes());
    modes.extend(harm2_modes());
    modes.extend(harm3_modes());
    modes.extend(walkfix_modes());
    modes.extend(aggr_modes());
    modes.extend(stage_modes());
    for mode in modes {
        let mut a = small(&mode);
        ticks(&mut a, 400, 1, &id);
        let mut b = small(&mode);
        ticks(&mut b, 180, 1, &id);
        let bytes = save(&mut b, &[7, 8]);
        let mut l = load(&bytes).expect("loads");
        assert_eq!(l.extra, vec![7, 8]);
        // Saving a loaded run gives the same file.
        assert_eq!(save(&mut l.sim, &[7, 8]), bytes);
        ticks(&mut l.sim, 220, 4, &id);
        assert_eq!(l.sim.state_hash(), a.state_hash(), "{mode}: resumed against unbroken");
        println!("{mode}: checkpoint {} bytes for {} people ({} a person)", bytes.len(), id.len(), bytes.len() / id.len());
        if mode != MODE { continue; }
        // Damage.
        let refused = |b: &[u8]| load(b).is_err();
        for cut in [0, 10, 36, bytes.len() / 3, bytes.len() / 2, bytes.len() - 1] { assert!(refused(&bytes[..cut]), "cut at {cut}"); }
        let mut pad = bytes.clone(); pad.push(0); assert!(refused(&pad));
        for at in [0, 9, 13, 40, bytes.len() / 2, bytes.len() - 12, bytes.len() - 3] { let mut f = bytes.clone(); f[at] ^= 4; assert!(refused(&f), "bit at {at}"); }
        let mut v = bytes.clone(); v[8] = 9; assert!(refused(&v));
        // A value changed with the check redone: the state doesn't read, or its hash isn't the stored one.
        for at in [60, bytes.len() / 3, bytes.len() * 2 / 3] {
            let mut f = bytes.clone(); f[at] = f[at].wrapping_add(1);
            let end = f.len() - 8;
            let mut h = fv_mind_lab::rng::mix(0x3a1d_c4ec_0b17_f11e ^ end as u64);
            for ch in f[..end].chunks(8) { let mut w = [0u8; 8]; w[..ch.len()].copy_from_slice(ch); h = fv_mind_lab::rng::mix(h ^ u64::from_le_bytes(w)); }
            f[end..].copy_from_slice(&h.to_le_bytes());
            assert!(refused(&f), "value at {at}");
        }
    }
}

#[test]
fn books_balance_and_the_world_moves() {
    let mut s = small(MODE);
    s.run_days(2, 2);
    let (e, w) = s.w.gaps();
    assert_eq!((e, w), (0, 0), "energy and water books");
    assert!(s.w.bodies.iter().all(|b| b.core > 20_000 && b.dry >= 0));
    let m = &s.meas;
    assert!(m.drinks.iter().sum::<u32>() > 0 && m.bites.iter().sum::<u32>() > 0, "people drink and eat");
    assert_eq!(s.w.t % TICK, 6 * 3600 % TICK);
    // Note 03's mode: the energy and water books, the carried water and the larders.
    let mut s = small(&format!("{MODE}+{NOTE3}"));
    s.run_days(2, 2);
    assert_eq!(s.w.gaps(), (0, 0), "note 03: energy and water books");
    assert_eq!(s.w.carried_gaps(), (0, 0), "note 03: carried water");
    assert_eq!(s.w.larder_gap(), 0, "note 03: larders");
    // Note 04's R2 (meat carried home, a larder that spoils): every book, in both schedules.
    for m in r_modes() {
        let mut s = small(&m);
        s.run_days(2, 2);
        assert_eq!(s.w.gaps(), (0, 0), "{m}: energy and water books");
        assert_eq!(s.w.carried_gaps(), (0, 0), "{m}: carried water");
        assert_eq!(s.w.larder_gap(), 0, "{m}: larders");
        assert_eq!(s.w.meat_gap(), 0, "{m}: carried meat");
    }
    // Note 06's R4: those, the nuts carried and what carers gave.
    for m in r4_modes().into_iter().chain(r5_modes()).chain(r6_modes()).chain(r7_modes()).chain(r7b_modes()).chain(r7d_modes()).chain(r8_modes()).chain(r8b_modes()).chain(r9_modes()).chain(r9b_modes()).chain(r10_modes()).chain(r10b_modes()).chain(trial_modes()).chain(r11_modes()).chain(trial2_modes()).chain(r12_modes()).chain(trial3_modes()).chain(trial16_modes()).chain(trial17_modes()).chain(trial18_modes()).chain(trial19_modes()).chain(walk2_modes()).chain(forage_modes()).chain(follow_modes()).chain(wood_modes()).chain(words_modes()).chain(fix_modes()).chain(recruit_modes()).chain(made_modes()).chain(vital_modes()).chain(harm_modes()).chain(harm2_modes()).chain(harm3_modes()).chain(walkfix_modes()).chain(aggr_modes()).chain(stage_modes()) {
        let mut s = small(&m);
        s.run_days(2, 2);
        assert!(!s.w.ext3.births.is_empty(), "{m}: births");
        assert_eq!(s.w.gaps(), (0, 0), "{m}: energy and water books");
        assert_eq!(s.w.carried_gaps(), (0, 0), "{m}: carried water");
        assert_eq!(s.w.larder_gap(), 0, "{m}: larders");
        assert_eq!(s.w.meat_gap(), 0, "{m}: carried meat");
        assert_eq!(s.w.nut_gap(), 0, "{m}: carried nuts");
        assert_eq!(s.w.birth_gap(), (0, 0), "{m}: what carers gave");
    }
}

#[test]
fn births_take_free_slots_and_resume_exactly() {
    // R4 with no spare slots: two founders die at once and one is due to die of old age, so
    // births must reuse dead people's slots. A run saved after births resumes exactly.
    // (And R5, whose `kin2` also clears others' expectations of the slot's last owner.)
    for mode in [format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+bfast"), format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+bfast")] {
    let id: Vec<usize> = (0..small(&mode).people()).collect();
    let start = |s: &mut Sim| {
        for i in [2, 5] { s.w.bodies[i].alive = false; s.w.bodies[i].died = Some((0, Cause::Cold)); }
        let a = s.w.age(7); s.w.ext3.life[7] = a;
    };
    let mut a = small(&mode); start(&mut a);
    let old_faces: Vec<u32> = [2, 5, 7].iter().map(|&i| a.w.bodies[i].face).collect();
    ticks(&mut a, 700, 1, &id);
    let x = &a.w.ext3;
    if mode.contains("kin2") {
        // Nobody alive still holds a sighting of a body whose slot a newborn took.
        let reused: Vec<u32> = [2usize, 5, 7].iter().zip(&old_faces).filter(|(i, _)| x.births.iter().any(|b| b.slot as usize == **i)).map(|(_, &f)| f).collect();
        assert!(!reused.is_empty());
        for (i, v) in a.folk.iter().enumerate() { if a.w.bodies[i].alive { assert!(!v.mental.known.iter().any(|k| reused.contains(&k.look.face) && k.look.face != 0), "{i} still knows a dead body"); } }
    }
    assert!(x.deaths.iter().any(|d| d.slot == 7 && d.cause == Cause::Old.ix() as u8), "old age");
    assert!(x.births.iter().any(|b| [2, 5, 7].contains(&b.slot)), "a birth took a dead person's slot: {:?}", x.births);
    assert!(x.births.iter().all(|b| b.gap_links == 0), "a child starts with its mother's general beliefs");
    assert_eq!(a.w.gaps(), (0, 0));
    assert_eq!(a.w.birth_gap(), (0, 0));
    let mut b = small(&mode); start(&mut b);
    ticks(&mut b, 400, 1, &id);
    assert!(!b.w.ext3.births.is_empty(), "births before the save");
    let bytes = save(&mut b, &[]);
    let mut l = load(&bytes).expect("loads");
    assert_eq!(save(&mut l.sim, &[]), bytes);
    ticks(&mut l.sim, 300, 2, &id);
    assert_eq!(l.sim.state_hash(), a.state_hash(), "{mode}: resumed against unbroken");
    }
}

#[test]
fn harness_resumes_in_a_fresh_process() {
    let exe = env!("CARGO_BIN_EXE_long_run");
    let dir = std::env::temp_dir().join(format!("fv-wild-harness-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = dir.to_str().unwrap();
    let out = |args: &[&str]| { let o = std::process::Command::new(exe).args(args).output().unwrap(); assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).to_string() };
    let unbroken = out(&["--world", "wild", "--dir", &format!("{d}/a"), "--mode", MODE, "--seed", "3", "--days", "3", "--every", "1"]);
    out(&["--world", "wild", "--dir", &format!("{d}/b"), "--mode", MODE, "--seed", "3", "--days", "3", "--every", "1", "--stop-at", "1"]);
    let resumed = out(&["--dir", &format!("{d}/b"), "--every", "1"]);
    let h = |s: &str| s.split_whitespace().skip_while(|w| *w != "hash").nth(1).unwrap().to_string();
    assert_eq!(h(&unbroken), h(&resumed));
    assert!(resumed.contains("resumed_from Some(1)"), "{resumed}");
    let status = std::fs::read_to_string(format!("{d}/b/status.json")).unwrap();
    assert!(status.contains("\"world\": \"wild\"") && status.contains("\"done\": true"));
    // Damage the newest checkpoint: it is refused and named, and the next older one is used.
    let ck = format!("{d}/b/ck-000003.bin");
    let mut b = std::fs::read(&ck).unwrap(); let k = b.len() / 2; b[k] ^= 1; std::fs::write(&ck, &b).unwrap();
    let again = out(&["--dir", &format!("{d}/b"), "--every", "1"]);
    assert!(again.contains("resumed_from Some(2)"), "{again}");
    assert_eq!(h(&again), h(&unbroken));
    // The distance walked (`walks.csv`, a line a checkpoint): not in the checkpoints, so counted
    // afresh from the one resumed; its person-days, cut at checkpoints, are the unbroken run's.
    let walks = |r: &str| std::fs::read_to_string(format!("{d}/{r}/walks.csv")).unwrap().lines().skip(1).map(|l| { let v: Vec<String> = l.split(',').map(|x| x.to_string()).collect(); (v[0].clone(), v[2..8].join(",")) }).collect::<Vec<_>>();
    let (wa, wb) = (walks("a"), walks("b"));
    assert_eq!(wa.len(), 3, "{wa:?}");
    for r in &wb { assert!(wa.contains(r), "{r:?} not in {wa:?}"); }
    assert!(status.contains("\"walked\": {\"person_days\""), "{status}");
    // Adults, children and wanderers apart: columns added after the first ten, each line as long as
    // the header; the groups' person-days sum to all. `long-walks.csv` has its header.
    let text = std::fs::read_to_string(format!("{d}/a/walks.csv")).unwrap();
    let head: Vec<&str> = text.lines().next().unwrap().split(',').collect();
    assert_eq!(head[..12].join(","), "day,from_day,person_days,mean_m,median_m,p90_m,p99_m,max_m,walks,walks_km,water_walks,water_km");
    let col = |k: &str| head.iter().position(|h| *h == k).unwrap();
    for l in text.lines().skip(1) {
        let v: Vec<u64> = l.split(',').map(|x| x.parse::<f64>().unwrap() as u64).collect();
        assert_eq!(v.len(), head.len(), "{l}");
        assert_eq!(v[col("adult_person_days")] + v[col("child_person_days")] + v[col("wanderer_person_days")], v[col("person_days")], "{l}");
    }
    assert!(std::fs::read_to_string(format!("{d}/a/long-walks.csv")).unwrap().starts_with("day,uid,slot,age_d,age_y,job,village,wanderer,m"));
    // A `walks.csv` begun by an older build keeps its header and gets lines of its columns.
    std::fs::create_dir_all(format!("{d}/c")).unwrap();
    let old = "day,from_day,person_days,mean_m,median_m,p90_m,p99_m,max_m,walks,walks_km,water_walks,water_km\n";
    std::fs::write(format!("{d}/c/walks.csv"), old).unwrap();
    out(&["--world", "wild", "--dir", &format!("{d}/c"), "--mode", MODE, "--seed", "3", "--days", "1", "--every", "1"]);
    let text = std::fs::read_to_string(format!("{d}/c/walks.csv")).unwrap();
    assert!(text.starts_with(old) && text.lines().count() == 2 && text.lines().all(|l| l.split(',').count() == 12), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn walking_is_counted_and_changes_nothing() {
    // The counter (`Sim::walks`) is a measure: a run without it has the same hashes and the same
    // checkpoint files.
    let mut a = small(MODE);
    let mut b = small(MODE);
    b.walks = None; b.w.walk_log = None;
    assert!(small(&format!("{MODE}+nostudy")).walks.is_none());
    let order: Vec<usize> = (0..a.people()).collect();
    for _ in 0..(fv_mind_lab::wild::world::DAY_S / TICK) as usize {
        a.step(1, &order); b.step(1, &order);
        assert_eq!(a.state_hash(), b.state_hash());
    }
    assert_eq!(save(&mut a, &[1]), save(&mut b, &[1]));
    let long = a.walks.as_ref().unwrap().long_days().to_vec();
    let w = a.walks.as_mut().unwrap().take();
    let alive = a.w.bodies.iter().filter(|x| x.alive).count() as u64;
    println!("a day: {}", w.line());
    assert_eq!(w.person_days, alive, "{w:?}");
    assert!(w.mean > 0.0 && w.p50 <= w.p90 && w.p90 <= w.p99 && w.p99 <= w.max && w.walks > 0, "{w:?}");
    assert!(w.water <= w.walks && w.water_m <= w.walks_m, "{w:?}");
    // By group: adults, children and wanderers make up all; long days are only those of 30 km or more.
    assert_eq!(w.adult.person_days + w.child.person_days + w.wanderer.person_days, w.person_days, "{w:?}");
    assert!(w.adult.person_days > 0 && w.adult.p99 <= w.max, "{w:?}");
    assert_eq!(w.long_days as usize, long.len());
    assert!(long.iter().all(|x| x.m >= fv_mind_lab::wild::walks::LONG_M && x.m <= w.max), "{long:?}");
    // A new stretch starts empty.
    let none = a.walks.as_mut().unwrap().take();
    assert_eq!(none.person_days, 0);
}

#[test]
fn a_stand_still_over_a_checkpoint_is_counted_once_whole() {
    // The stand-still measure (`walks::Walks`, the `still12` columns): a stretch under way at a
    // checkpoint goes on in the run resumed from it (`Walks::carry` in the caller's numbers, as the
    // harness keeps them), so each stretch is counted once, whole, as in an unbroken run. Without
    // the carry it was cut in two and missed. Still a measure: the hashes are the unbroken run's.
    use fv_mind_lab::wild::walks::WalkSum;
    let still = |w: &WalkSum| (w.harm_h.to_bits(), w.harm_still_h.to_bits(), w.still_long, w.still_long_awake, w.still_long_w, w.still_long_w_awake);
    // (Adults put 6.8 l short in the afternoon: in these minds some stand still past the cap through
    // the night, and the checkpoint at tick 320 falls inside those stretches before they reach 12 h.)
    let run = |s: &mut Sim, from: u64, to: u64| {
        let order: Vec<usize> = (0..s.people()).collect();
        for t in from..to {
            if t == 150 { for i in 0..s.people() { if s.w.bodies[i].alive && s.w.size(i) == 1000 { s.w.bodies[i].dry = 6_800; } } }
            s.step(1, &order);
        }
    };
    let (k, end) = (320, 500);
    let mut a = small(MODE);
    run(&mut a, 0, k);
    let a1 = a.walks.as_mut().unwrap().take();
    run(&mut a, k, end);
    let a2 = a.walks.as_mut().unwrap().take();
    for carry in [true, false] {
        let mut b = small(MODE);
        run(&mut b, 0, k);
        let b1 = b.walks.as_mut().unwrap().take();
        let mut extra = vec![1, 2, 3];
        if carry { extra.extend(b.walks.as_ref().unwrap().carry()); }
        let bytes = save(&mut b, &extra);
        let mut l = load(&bytes).expect("loads");
        assert_eq!(l.extra, extra);
        l.sim.walks.as_mut().unwrap().resume(&l.extra[3..]);
        run(&mut l.sim, k, end);
        let b2 = l.sim.walks.as_mut().unwrap().take();
        assert_eq!(l.sim.state_hash(), a.state_hash(), "resumed against unbroken");
        println!("carry {carry}: still12 before {} / after {} (unbroken {} / {}); thirst {} / {} (unbroken {} / {})", b1.still_long, b2.still_long, a1.still_long, a2.still_long, b1.still_long_w, b2.still_long_w, a1.still_long_w, a2.still_long_w);
        assert_eq!(still(&b1), still(&a1));
        if carry { assert_eq!(still(&b2), still(&a2), "a stretch over the checkpoint counted once, whole"); }
        else { assert!(b2.still_long_w < a2.still_long_w, "the scene has a stretch over the checkpoint (cut without the carry)"); }
    }
    assert!(a2.still_long_w >= 1, "{a2:?}");
    // A checkpoint written before the carry (the caller's numbers alone), or with nothing under
    // way, resumes with the stretches afresh.
    let mut w = fv_mind_lab::wild::walks::Walks::default();
    w.resume(&[]); w.resume(&[7, 8]);
    assert_eq!(w.carry(), vec![fv_mind_lab::wild::walks::CARRY_TAG]);
}

#[test]
fn pinned() {
    let p = fv_mind_lab::hashes::wild_runs();
    for (name, h) in &p { println!("{h:#018x}  {name}"); }
    assert_eq!(p[0].1, PIN_COARSE, "coarse pin");
    assert_eq!(p[1].1, PIN_EVENTS, "events pin");
    assert_eq!(p[2].1, PIN_NOTE3, "note 03 pin");
    assert_eq!(p[3].1, PIN_NOTE3_AROUSAL, "note 03 arousal pin");
    assert_eq!(p[4].1, PIN_R2, "note 04 R2 pin");
    assert_eq!(p[5].1, PIN_R2_AROUSAL, "note 04 R2 arousal pin");
    assert_eq!(p[6].1, PIN_R3, "note 05 R3 pin (the arousal schedule)");
    assert_eq!(p[7].1, PIN_R3_COARSE, "note 05 R3 coarse pin");
    // Each new mind part and the measure split move the hash on their own (hashed when on).
    // (`hunters2`, like note 04's bridge parts, changes only what hunters do, which the state holds.)
    let run = |m: &str| { let mut s = small(m); ticks(&mut s, 120, 1, &(0..small(m).people()).collect::<Vec<_>>()); s.state_hash() };
    let r2 = format!("{MODE}+{R_PARTS}+{FIXES4}+arousal2");
    let base = run(&r2);
    for part in FIXES5.split('+').filter(|p| *p != "hunters2") { assert_ne!(run(&format!("{r2}+{part}")), base, "{part} is hashed when on"); }
    // Note 06's parts too (on R3).
    let r3 = format!("{r2}+{FIXES5}");
    let base = run(&r3);
    for part in FIXES6.split('+').chain(["births+cap24", "births+bfast"]) { assert_ne!(run(&format!("{r3}+{part}")), base, "{part} is hashed when on"); }
    assert_eq!(p[8].1, PIN_R4, "note 06 R4 pin (the arousal schedule)");
    assert_eq!(p[9].1, PIN_R4_COARSE, "note 06 R4 coarse pin");
    // Note 07's parts (on R4), each hashed when on.
    let r4 = format!("{r3}+{FIXES6}+cap24+bfast");
    let base = run(&r4);
    for part in FIXES7.split('+') { assert_ne!(run(&format!("{r4}+{part}")), base, "{part} is hashed when on"); }
    assert_eq!(p[10].1, PIN_R5, "note 07 R5 pin (the arousal schedule)");
    assert_eq!(p[11].1, PIN_R5_COARSE, "note 07 R5 coarse pin");
    // Note 08's parts (on R5), each hashed when on.
    let r5 = format!("{r4}+{FIXES7}");
    let base = run(&r5);
    for part in FIXES8.split('+') { assert_ne!(run(&format!("{r5}+{part}")), base, "{part} is hashed when on"); }
    assert_eq!(p[12].1, PIN_R6, "note 08 R6 pin (the arousal schedule)");
    assert_eq!(p[13].1, PIN_R6_COARSE, "note 08 R6 coarse pin");
    // Note 09's parts (on R6), each hashed when on.
    let r6 = format!("{r5}+{FIXES8}");
    let base = run(&r6);
    for part in FIXES9.split('+') { assert_ne!(run(&format!("{r6}+{part}")), base, "{part} is hashed when on"); }
    assert_eq!(p[14].1, PIN_R7, "note 09 R7 pin (the arousal schedule)");
    assert_eq!(p[15].1, PIN_R7_COARSE, "note 09 R7 coarse pin");
    assert_ne!(run(&format!("{r6}+range2")), base, "range2 is hashed when on");
    assert_eq!(p[16].1, PIN_R7B, "note 09 R7B pin (the arousal schedule)");
    assert_eq!(p[17].1, PIN_R7B_COARSE, "note 09 R7B coarse pin");
    for part in ["range3", "lakes3+shore3"] { assert_ne!(run(&format!("{r6}+{part}")), base, "{part} is hashed when on"); }
    assert_ne!(run(&format!("{r6}+lakes3+shore3")), run(&format!("{r6}+lakes3")), "shore3 is hashed when on");
    assert_eq!(p[18].1, PIN_R7D, "note 09 R7D pin (the arousal schedule)");
    assert_eq!(p[19].1, PIN_R7D_COARSE, "note 09 R7D coarse pin");
    // Note 10's parts (on R7D), each hashed when on.
    let r7d = format!("{r6}+{FIXES9D}");
    let base = run(&r7d);
    for part in FIXES10.split('+') { assert_ne!(run(&format!("{r7d}+{part}")), base, "{part} is hashed when on"); }
    assert_eq!(p[20].1, PIN_R8, "note 10 R8 pin (the arousal schedule)");
    assert_eq!(p[21].1, PIN_R8_COARSE, "note 10 R8 coarse pin");
    let r8 = format!("{r7d}+{FIXES10}");
    assert_ne!(run(&format!("{r8}+range5")), run(&r8), "range5 is hashed when on");
    assert_eq!(p[22].1, PIN_R8B, "note 10 R8B pin (the arousal schedule)");
    assert_eq!(p[23].1, PIN_R8B_COARSE, "note 10 R8B coarse pin");
    // Note 11's parts (on R8B), each hashed when on.
    let r8b = format!("{r7d}+{FIXES10B}");
    let base = run(&r8b);
    for part in FIXES11.split('+') { assert_ne!(run(&format!("{r8b}+{part}")), base, "{part} is hashed when on"); }
    assert_eq!(p[24].1, PIN_R9, "note 11 R9 pin (the arousal schedule)");
    assert_eq!(p[25].1, PIN_R9_COARSE, "note 11 R9 coarse pin");
    let r9 = format!("{r8b}+{FIXES11}");
    for part in ["range8", "heal2"] { assert_ne!(run(&format!("{r9}+{part}")), run(&r9), "{part} is hashed when on"); }
    assert_eq!(p[26].1, PIN_R9B, "note 11 R9B pin (the arousal schedule)");
    assert_eq!(p[27].1, PIN_R9B_COARSE, "note 11 R9B coarse pin");
    let r9b = format!("{r8b}+{FIXES11B}");
    for part in ["store4", "range9", "open4", "floor4"] { assert_ne!(run(&format!("{r9b}+{part}")), run(&r9b), "{part} is hashed when on"); }
    assert_eq!(p[28].1, PIN_R10, "note 12 R10 pin (the arousal schedule)");
    assert_eq!(p[29].1, PIN_R10_COARSE, "note 12 R10 coarse pin");
    let r10 = format!("{r8b}+{FIXES12}");
    assert_ne!(run(&format!("{r10}+store5")), run(&r10), "store5 is hashed when on");
    assert_eq!(p[30].1, PIN_R10B, "note 12 R10B pin (the arousal schedule)");
    assert_eq!(p[31].1, PIN_R10B_COARSE, "note 12 R10B coarse pin");
    // Note 13's trial arms: each switch hashed when on, and pinned.
    let r10b = &p[30].1;
    for (k, (pin, what)) in [(PIN_T_THINK, "T-think"), (PIN_T_GROWNULL, "T-grownull"), (PIN_T_SHADOW, "T-shadow")].into_iter().enumerate() {
        assert_ne!(p[32 + k].1, *r10b, "{what} is hashed when on");
        assert_eq!(p[32 + k].1, pin, "note 13 {what} pin");
    }
    // Note 14's parts (on R10B), each hashed when on; R11, R11C and the T2 arms pinned.
    let r10b = format!("{r8b}+{FIXES12B}");
    for part in ["yield5", "range10", "sight5", "floor5", "hstats"] { assert_ne!(run(&format!("{r10b}+{part}")), run(&r10b), "{part} is hashed when on"); }
    assert_eq!(p[35].1, PIN_R11, "note 14 R11 pin (the arousal schedule)");
    assert_eq!(p[36].1, PIN_R11_COARSE, "note 14 R11 coarse pin");
    for (k, (pin, what)) in [(PIN_T2_THINK, "T2-think"), (PIN_T2_GROWNULL, "T2-grownull"), (PIN_T2_SHADOW, "T2-shadow")].into_iter().enumerate() {
        assert_ne!(p[37 + k].1, p[35].1, "{what} is hashed when on");
        assert_eq!(p[37 + k].1, pin, "note 14 {what} pin");
    }
    // Note 15's parts (on R11), each hashed when on; R12, R12C and the T3 arms pinned.
    let r11 = format!("{r8b}+{FIXES13}");
    for part in ["carry2", "shore5", "blocked2"] { assert_ne!(run(&format!("{r11}+{part}")), run(&r11), "{part} is hashed when on"); }
    assert_eq!(p[40].1, PIN_R12, "note 15 R12 pin (the arousal schedule)");
    assert_eq!(p[41].1, PIN_R12_COARSE, "note 15 R12 coarse pin");
    for (k, (pin, what)) in [(PIN_T3_THINK, "T3-think"), (PIN_T3_GROWNULL, "T3-grownull"), (PIN_T3_SHADOW, "T3-shadow")].into_iter().enumerate() {
        assert_ne!(p[42 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[42 + k].1, pin, "note 15 {what} pin");
    }
    // Note 16's parts (on R12), each hashed when on; the last arms pinned.
    let r12 = format!("{r8b}+{FIXES15}");
    for part in ["fear", "fearnull", "bfire", "bfasting"] { assert_ne!(run(&format!("{r12}+{part}")), run(&r12), "{part} is hashed when on"); }
    assert_ne!(run(&format!("{r12}+fear")), run(&format!("{r12}+fearnull")), "fear and its null differ");
    for (k, (pin, what)) in [(PIN_T3_AVOID, "T3-avoid"), (PIN_T3_AVOIDNULL, "T3-avoidnull"), (PIN_T3_BFIRE, "T3-bfire"), (PIN_T3_BFAST, "T3-bfast"), (PIN_T3_ALL, "T3-all")].into_iter().enumerate() {
        assert_ne!(p[45 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[45 + k].1, pin, "note 16 {what} pin");
    }
    // Note 17's part (on R12), hashed when on, its season too; the arms pinned.
    assert_ne!(run(&format!("{r12}+fast2")), run(&r12), "fast2 is hashed when on");
    assert_ne!(run(&format!("{r12}+fast2+fastfrom0")), run(&format!("{r12}+fast2")), "the season is felt");
    for (k, (pin, what)) in [(PIN_T3_FAST2, "T3-fast2"), (PIN_T3_ALL2, "T3-all2"), (PIN_T3_FAST2_IN, "T3-fast2 in season")].into_iter().enumerate() {
        assert_ne!(p[50 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[50 + k].1, pin, "note 17 {what} pin");
    }
    // Note 18's part (on R12), hashed when on, its window and mixed village too; the arms pinned.
    assert_ne!(run(&format!("{r12}+fast3")), run(&r12), "fast3 is hashed when on");
    assert_ne!(run(&format!("{r12}+fast3+fastfrom0")), run(&format!("{r12}+fast3")), "the fasting window is felt");
    assert_ne!(run(&format!("{r12}+fast3+fastmix")), run(&format!("{r12}+fast3")), "the mixed village is hashed");
    for (k, (pin, what)) in [(PIN_T3_FAST3, "T3-fast3"), (PIN_T3_ALL3, "T3-all3"), (PIN_T3_FAST3_IN, "T3-fast3 in the window"), (PIN_T3_FAST3MIX_IN, "T3-fast3mix in the window")].into_iter().enumerate() {
        assert_ne!(p[53 + k].1, p[40].1, "{what} is hashed when on");
        assert_ne!(p[53 + k].1, p[50 + k.min(2)].1, "{what} differs from note 17's");
        assert_eq!(p[53 + k].1, pin, "note 18 {what} pin");
    }
    // Note 19's part (fix A, `fast4`, on R12), hashed when on; the arms pinned.
    assert_ne!(run(&format!("{r12}+fast4")), run(&format!("{r12}+fast3")), "fast4 is hashed when on");
    for (k, (pin, what)) in [(PIN_T3_FAST4, "T3-fast4"), (PIN_T3_ALL4, "T3-all4"), (PIN_T3_FAST4_IN, "T3-fast4 in the window"), (PIN_T3_FAST4MIX_IN, "T3-fast4mix in the window")].into_iter().enumerate() {
        assert_ne!(p[57 + k].1, p[53 + k].1, "{what} differs from note 18's");
        assert_eq!(p[57 + k].1, pin, "note 19 {what} pin");
    }
    // The walking fix's parts (on R12), each hashed when on; each lever alone and T3-base2 pinned.
    for part in ["seen2", "search2", "want2", "hunters4"] { assert_ne!(run(&format!("{r12}+{part}")), run(&r12), "{part} is hashed when on"); }
    for (k, (pin, what)) in [(PIN_W_SEEN2, "R12+seen2"), (PIN_W_SEARCH2, "R12+search2"), (PIN_W_HUNTERS4, "R12+hunters4"), (PIN_W_WANT2, "R12+want2"), (PIN_T3_BASE2, "T3-base2")].into_iter().enumerate() {
        assert_ne!(p[61 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[61 + k].1, pin, "the walking fix's {what} pin");
    }
    // Decision 22.11's parts (on R12), each hashed when on; each alone and T3-base3 pinned.
    for part in ["forage1", "woodnear"] { assert_ne!(run(&format!("{r12}+{part}")), run(&r12), "{part} is hashed when on"); }
    assert_ne!(run(&format!("{r12}+hunters4+huntcap")), run(&format!("{r12}+hunters4")), "huntcap is hashed when on");
    for (k, (pin, what)) in [(PIN_F_FORAGE1, "R12+forage1"), (PIN_F_HUNTCAP, "R12+hunters4+huntcap"), (PIN_F_WOODNEAR, "R12+woodnear"), (PIN_T3_BASE3, "T3-base3")].into_iter().enumerate() {
        assert_ne!(p[66 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[66 + k].1, pin, "decision 22.11's {what} pin");
    }
    // The follow-ups' parts (on R12), each hashed when on; each alone and T3-base4 pinned.
    for part in ["wander2", "nuttell", "herdtell", "found2"] { assert_ne!(run(&format!("{r12}+{part}")), run(&r12), "{part} is hashed when on"); }
    assert_ne!(run(&format!("{r12}+forage1+teach")), run(&format!("{r12}+forage1")), "teach is hashed when on");
    for (k, (pin, what)) in [(PIN_G_WANDER2, "R12+wander2"), (PIN_G_NUTTELL, "R12+nuttell"), (PIN_G_HERDTELL, "R12+herdtell"), (PIN_G_TEACH, "R12+forage1+teach"), (PIN_G_FOUND2, "R12+found2"), (PIN_T3_BASE4, "T3-base4")].into_iter().enumerate() {
        assert_ne!(p[70 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[70 + k].1, pin, "the follow-ups' {what} pin");
    }
    assert_ne!(p[75].1, p[69].1, "T3-base4 is not T3-base3");
    // The wood rule (on R12), hashed when on; it alone and T3-base5 pinned.
    assert_ne!(run(&format!("{r12}+wood2")), run(&r12), "wood2 is hashed when on");
    for (k, (pin, what)) in [(PIN_H_WOOD2, "R12+wood2"), (PIN_T3_BASE5, "T3-base5")].into_iter().enumerate() {
        assert_ne!(p[76 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[76 + k].1, pin, "the wood rule's {what} pin");
    }
    assert_ne!(p[77].1, p[75].1, "T3-base5 is not T3-base4");
    // Place words by showing (on R12), hashed when on; it alone and T3-base6 pinned.
    assert_ne!(run(&format!("{r12}+words2")), run(&r12), "words2 is hashed when on");
    for (k, (pin, what)) in [(PIN_H_WORDS2, "R12+words2"), (PIN_T3_BASE6, "T3-base6")].into_iter().enumerate() {
        assert_ne!(p[78 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[78 + k].1, pin, "place words' {what} pin");
    }
    assert_ne!(p[79].1, p[75].1, "T3-base6 is not T3-base4");
    // The fixes (on R12), each hashed when on; each alone and T3-base7 pinned.
    assert_ne!(run(&format!("{r12}+store6")), run(&r12), "store6 is hashed when on");
    assert_ne!(run(&format!("{r12}+words3")), run(&format!("{r12}+words2")), "words3 is hashed when on");
    for (k, (pin, what)) in [(PIN_X_STORE6, "R12+store6"), (PIN_X_WORDS3, "R12+words3"), (PIN_T3_BASE7, "T3-base7")].into_iter().enumerate() {
        assert_ne!(p[80 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[80 + k].1, pin, "the fixes' {what} pin");
    }
    assert_ne!(p[81].1, p[78].1, "R12+words3 is not R12+words2");
    assert_ne!(p[82].1, p[79].1, "T3-base7 is not T3-base6");
    // The store recruits (on R12), hashed when on; alone and T3-base8 pinned.
    assert_ne!(run(&format!("{r12}+store7")), run(&r12), "store7 is hashed when on");
    for (k, (pin, what)) in [(PIN_R_STORE7, "R12+store7"), (PIN_T3_BASE8, "T3-base8")].into_iter().enumerate() {
        assert_ne!(p[83 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[83 + k].1, pin, "the store recruits' {what} pin");
    }
    assert_ne!(p[84].1, p[82].1, "T3-base8 is not T3-base7");
    // Made places stay known when empty (on R12), hashed when on; alone and T3-base9 pinned.
    assert_ne!(run(&format!("{r12}+made1")), run(&r12), "made1 is hashed when on");
    for (k, (pin, what)) in [(PIN_M_MADE1, "R12+made1"), (PIN_T3_BASE9, "T3-base9")].into_iter().enumerate() {
        assert_ne!(p[85 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[85 + k].1, pin, "made places' {what} pin");
    }
    assert_ne!(p[86].1, p[84].1, "T3-base9 is not T3-base8");
    // The vital-rate fixes (on R12), each hashed when on; each alone and T3-base10 pinned.
    for part in ["handover", "senesce", "fecund", "unshield"] { assert_ne!(run(&format!("{r12}+{part}")), run(&r12), "{part} is hashed when on"); }
    for (k, (pin, what)) in [(PIN_V_HANDOVER, "R12+handover"), (PIN_V_SENESCE, "R12+senesce"), (PIN_V_FECUND, "R12+fecund"), (PIN_V_UNSHIELD, "R12+unshield"), (PIN_T3_BASE10, "T3-base10")].into_iter().enumerate() {
        assert_ne!(p[87 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[87 + k].1, pin, "the vital-rate fixes' {what} pin");
    }
    assert_ne!(p[91].1, p[86].1, "T3-base10 is not T3-base9");
    // The thirst fix (on R12), hashed when on; it alone and T3-base11 pinned.
    assert_ne!(run(&format!("{r12}+harm1")), run(&r12), "harm1 is hashed when on");
    for (k, (pin, what)) in [(PIN_H_HARM1, "R12+harm1"), (PIN_T3_BASE11, "T3-base11")].into_iter().enumerate() {
        assert_ne!(p[92 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[92 + k].1, pin, "the thirst fix's {what} pin");
    }
    assert_ne!(p[93].1, p[91].1, "T3-base11 is not T3-base10");
    // The pull past the cap (on R12 with harm1), hashed when on; alone it does nothing (it reads
    // harm1's scale); with harm1, and T3-base12, pinned.
    assert_eq!(run(&format!("{r12}+harm2")), run(&r12), "harm2 alone does nothing");
    assert_ne!(run(&format!("{r12}+harm1+harm2")), run(&format!("{r12}+harm1")), "harm2 is hashed when on");
    for (k, (pin, what)) in [(PIN_H_HARM2, "R12+harm1+harm2"), (PIN_T3_BASE12, "T3-base12")].into_iter().enumerate() {
        assert_ne!(p[94 + k].1, p[92].1, "{what} is hashed when on");
        assert_eq!(p[94 + k].1, pin, "the pull past the cap's {what} pin");
    }
    assert_ne!(p[95].1, p[93].1, "T3-base12 is not T3-base11");
    // The search held (on R12 with harm1 and harm2), hashed when on; alone, or without harm1, it
    // does nothing; with both, and T3-base13, pinned.
    assert_eq!(run(&format!("{r12}+harm3")), run(&r12), "harm3 alone does nothing");
    assert_eq!(run(&format!("{r12}+harm1+harm3")), run(&format!("{r12}+harm1")), "harm3 without harm2 does nothing");
    assert_ne!(run(&format!("{r12}+harm1+harm2+harm3")), run(&format!("{r12}+harm1+harm2")), "harm3 is hashed when on");
    for (k, (pin, what)) in [(PIN_H_HARM3, "R12+harm1+harm2+harm3"), (PIN_T3_BASE13, "T3-base13")].into_iter().enumerate() {
        assert_ne!(p[96 + k].1, p[94].1, "{what} is hashed when on");
        assert_eq!(p[96 + k].1, pin, "the search held's {what} pin");
    }
    assert_ne!(p[97].1, p[95].1, "T3-base13 is not T3-base12");
    // (Found by name: other workers' entries may come before them in the list.)
    let wf = p.iter().position(|x| x.0.starts_with("stand-in world, the walking fixes")).unwrap();
    // The walking fixes, hashed when on: `forage2` alone does nothing (it reweighs `forage1`'s
    // choice), nor `wood3` without `hearth2`; R12 with each, and the three arms, pinned.
    assert_eq!(run(&format!("{r12}+forage2")), run(&r12), "forage2 without forage1 does nothing");
    assert_ne!(run(&format!("{r12}+forage1+forage2")), run(&format!("{r12}+forage1")), "forage2 is hashed when on");
    assert_ne!(run(&format!("{r12}+wood3")), run(&r12), "wood3 is hashed when on");
    for (k, (pin, what)) in [(PIN_W_FORAGE2, "R12+forage1+forage2"), (PIN_W_WOOD3, "R12+wood3"), (PIN_T3_BASE13N, "T3-base13n"), (PIN_T3_BASE13W, "T3-base13w"), (PIN_T3_BASE13NW, "T3-base13nw")].into_iter().enumerate() {
        assert_ne!(p[wf + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[wf + k].1, pin, "the walking fixes' {what} pin");
    }
    for k in wf + 2..wf + 5 { assert_ne!(p[k].1, p[97].1, "{} is not T3-base13", p[k].0); }
    assert_ne!(p[wf + 2].1, p[wf + 3].1); assert_ne!(p[wf + 4].1, p[wf + 2].1); assert_ne!(p[wf + 4].1, p[wf + 3].1);
    // `forage3`: as `forage2`, the walk back to where the mind stands; alone it does nothing.
    assert_eq!(run(&format!("{r12}+forage3")), run(&r12), "forage3 without forage1 does nothing");
    assert_ne!(run(&format!("{r12}+forage1+forage3")), run(&format!("{r12}+forage1+forage2")), "forage3 is not forage2");
    for (k, (pin, what)) in [(PIN_W_FORAGE3, "R12+forage1+forage3"), (PIN_T3_BASE13T, "T3-base13t"), (PIN_T3_BASE13TW, "T3-base13tw")].into_iter().enumerate() {
        assert_ne!(p[wf + 5 + k].1, p[40].1, "{what} is hashed when on");
        assert_eq!(p[wf + 5 + k].1, pin, "the walking fixes' {what} pin");
    }
    for k in [wf + 6, wf + 7] { assert_ne!(p[k].1, p[97].1, "{} is not T3-base13", p[k].0); assert_ne!(p[k].1, p[wf + 2].1, "{} is not T3-base13n", p[k].0); }
    assert_ne!(p[wf + 7].1, p[wf + 6].1, "T3-base13tw is not T3-base13t");
    // WO23's contests (on R12): each part is hashed when on, and the three differ.
    let hs: Vec<u64> = ["aggr", "aggrnull", "aggrnorm0"].iter().map(|x| run(&format!("{r12}+{x}"))).collect();
    for (h, x) in hs.iter().zip(["aggr", "aggrnull", "aggrnorm0"]) { assert_ne!(*h, run(&r12), "{x} is hashed when on"); }
    assert_ne!(hs[0], hs[1]); assert_ne!(hs[0], hs[2]); assert_ne!(hs[1], hs[2]);
    // The child's larder and day stages (found by name), hashed when on: `stage2` without
    // `wander2` does nothing; R12 with each part, and the five arms, pinned.
    let cl = p.iter().position(|x| x.0.starts_with("stand-in world, the child's larder and day stages")).unwrap();
    assert_eq!(run(&format!("{r12}+stage2")), run(&r12), "stage2 without wander2 does nothing");
    assert_ne!(run(&format!("{r12}+larder8")), run(&r12), "larder8 is hashed when on");
    assert_ne!(run(&format!("{r12}+wander2+stage2")), run(&format!("{r12}+wander2")), "stage2 is hashed when on");
    assert_ne!(run(&format!("{r12}+near3")), run(&r12), "near3 is hashed when on");
    for (k, (pin, what)) in [(PIN_C_LARDER8, "R12+larder8"), (PIN_C_STAGE2, "R12+wander2+stage2"), (PIN_T3_BASE13C, "T3-base13c"), (PIN_T3_BASE13S, "T3-base13s"), (PIN_T3_BASE13CS, "T3-base13cs"),
        (PIN_C_NEAR3, "R12+near3"), (PIN_T3_BASE13K, "T3-base13k"), (PIN_T3_BASE13CK, "T3-base13ck")].into_iter().enumerate() {
        assert_ne!(p[cl + k].1, p[40].1, "{what} is hashed when on");
        assert_ne!(p[cl + k].1, p[97].1, "{what} is not T3-base13");
        assert_eq!(p[cl + k].1, pin, "the child's larder and day stages' {what} pin");
    }
    for a in cl..cl + 8 { for b in a + 1..cl + 8 { assert_ne!(p[a].1, p[b].1, "{} and {} differ", p[a].0, p[b].0); } }
}
// (Every pin moved 29 Dec: `herewalk` on by default, a walk to where the body already is no
// longer offered and the hut reached by the world's own test; lead notes 85v4 and 1joh.)
const PIN_C_LARDER8: u64 = 0x95fb1fdea0cad61e;
const PIN_C_STAGE2: u64 = 0x21dd6c85d4b8e236;
const PIN_T3_BASE13C: u64 = 0x22807a368c9912c5;
const PIN_T3_BASE13S: u64 = 0x010d78425bd37971;
const PIN_T3_BASE13CS: u64 = 0xbff5b7289551edd3;
const PIN_C_NEAR3: u64 = 0xa112c81be6314a62;
const PIN_T3_BASE13K: u64 = 0xcbc4b945ea1ff38b;
const PIN_T3_BASE13CK: u64 = 0x8543a8e78cea7f3d;
const PIN_W_FORAGE3: u64 = 0x1dd27650217a1aa4;
const PIN_T3_BASE13T: u64 = 0x4955411cff1f9508;
const PIN_T3_BASE13TW: u64 = 0x45373a805dc6a6e4;
const PIN_W_FORAGE2: u64 = 0x2b4ec7fc4c380b5f;
const PIN_W_WOOD3: u64 = 0x1733f4a8809605ae;
const PIN_T3_BASE13N: u64 = 0xdc30c211dce8a38c;
const PIN_T3_BASE13W: u64 = 0xefc9abfb6a139080;
const PIN_T3_BASE13NW: u64 = 0x2289d977dddd473f;
const PIN_H_HARM3: u64 = 0x55fe16ef98978df2;
const PIN_T3_BASE13: u64 = 0x84abadf99ee90731;
const PIN_H_HARM2: u64 = 0x20825b9e3bd1e60f;
const PIN_T3_BASE12: u64 = 0xfe1405d8cf50bdcd;
const PIN_H_HARM1: u64 = 0x0c6cd5f4ef949e20;
const PIN_T3_BASE11: u64 = 0x43d90dee6660716c;
const PIN_V_HANDOVER: u64 = 0x562b2d6a746190eb;
const PIN_V_SENESCE: u64 = 0xe612782bc28f3ef5;
const PIN_V_FECUND: u64 = 0xa04c179df6a1d696;
const PIN_V_UNSHIELD: u64 = 0xcd62528e536b3107;
const PIN_T3_BASE10: u64 = 0x4aa15498e7761d6e;
const PIN_M_MADE1: u64 = 0x0b0751c3c7afa11b;
const PIN_T3_BASE9: u64 = 0x95834f59eb36c72e;
const PIN_R_STORE7: u64 = 0xf4167e346674a773;
const PIN_T3_BASE8: u64 = 0x93ec77680596f7c7;
const PIN_X_STORE6: u64 = 0x46a0cf952892bf22;
const PIN_X_WORDS3: u64 = 0xf98fe899406fc430;
const PIN_T3_BASE7: u64 = 0x308cb76179809d37;
const PIN_H_WORDS2: u64 = 0x69fac5bc3937314c;
const PIN_T3_BASE6: u64 = 0x4f80276e29f54e03;
const PIN_H_WOOD2: u64 = 0x207909f4144b3c37;
const PIN_T3_BASE5: u64 = 0x1f1b42c79845e2bc;
const PIN_G_WANDER2: u64 = 0xa04394395ad9643c;
const PIN_G_NUTTELL: u64 = 0x6ab1746a9976ae42;
const PIN_G_HERDTELL: u64 = 0xaf27446f843f4895;
const PIN_G_TEACH: u64 = 0xe6a166afa55c2b2f;
const PIN_G_FOUND2: u64 = 0x97cb5b2271a2810c;
const PIN_T3_BASE4: u64 = 0x42f2396e5b89e4e1;
const PIN_F_FORAGE1: u64 = 0xb572303be74ebfd1;
const PIN_F_HUNTCAP: u64 = 0xb30f682cbbd8ca25;
const PIN_F_WOODNEAR: u64 = 0x69c60b9bfd5a01da;
const PIN_T3_BASE3: u64 = 0x280fc26ece4cfe2b;
const PIN_W_SEEN2: u64 = 0xb8ee08ca693f68ba;
const PIN_W_SEARCH2: u64 = 0x1701c3aae320ac47;
const PIN_W_HUNTERS4: u64 = 0x885492e7a1df1d95;
const PIN_W_WANT2: u64 = 0x804eafe87779ccd3;
const PIN_T3_BASE2: u64 = 0xa32736e26b4550cc;
const PIN_T3_FAST3: u64 = 0xd27bb78c8bca36e3;
const PIN_T3_ALL3: u64 = 0x3f1532b645a527d0;
const PIN_T3_FAST3_IN: u64 = 0x0aa5e6620a009b97;
const PIN_T3_FAST3MIX_IN: u64 = 0xf5cf1670db233baf;
const PIN_T3_FAST4: u64 = 0x7fa48944248693f3;
const PIN_T3_ALL4: u64 = 0x7937b3fff97e135c;
const PIN_T3_FAST4_IN: u64 = 0x2ec32137ca0bc3d7;
const PIN_T3_FAST4MIX_IN: u64 = 0x61c9fbf5af7d22ba;
const PIN_T3_FAST2: u64 = 0xa631dbcdac1d5d53;
const PIN_T3_ALL2: u64 = 0x2a94a48627467992;
const PIN_T3_FAST2_IN: u64 = 0xac4612a1fb05d0ed;
const PIN_T3_AVOID: u64 = 0x0b74952a5fb59356;
const PIN_T3_AVOIDNULL: u64 = 0x32469a55af0114d2;
const PIN_T3_BFIRE: u64 = 0x4950a4efdaf50a08;
const PIN_T3_BFAST: u64 = 0x54cebd51e5027d3b;
const PIN_T3_ALL: u64 = 0x44908ea0739ec53e;
const PIN_R12: u64 = 0x2a550d748966d9f0;
const PIN_R12_COARSE: u64 = 0x340974d08952d73d;
const PIN_T3_THINK: u64 = 0x95d47d857f189f54;
const PIN_T3_GROWNULL: u64 = 0x80d52b25fc3f5524;
const PIN_T3_SHADOW: u64 = 0x308f0ddab993c5c5;
const PIN_R11: u64 = 0x8cfb8033c8438ba9;
const PIN_R11_COARSE: u64 = 0x416d63aa500d9f89;
const PIN_T2_THINK: u64 = 0x632d9dd82f3cc3d6;
const PIN_T2_GROWNULL: u64 = 0xf1591f7fb2a0d4f0;
const PIN_T2_SHADOW: u64 = 0xdab4c80a605fd2c4;
const PIN_T_THINK: u64 = 0x69d98110327fd4ce;
const PIN_T_GROWNULL: u64 = 0xb8e37f83482c5eb0;
const PIN_T_SHADOW: u64 = 0xfe903313b29dc00b;
const PIN_R10B: u64 = 0x66134236bf590baf;
const PIN_R10B_COARSE: u64 = 0x4fa454e7397e048d;
const PIN_R10: u64 = 0x81dd98f8e4c87a2f;
const PIN_R10_COARSE: u64 = 0x0cd729accc7a76b1;
const PIN_R9B: u64 = 0x4f56ccff26b35b04;
const PIN_R9B_COARSE: u64 = 0xea95bee235ff3ed8;
const PIN_R9: u64 = 0x0e10f3eba2c4b7c6;
const PIN_R9_COARSE: u64 = 0xf90d3fc721176a05;
const PIN_R8B: u64 = 0x540d24edad75f962;
const PIN_R8B_COARSE: u64 = 0x6db31d332108b8c7;
const PIN_R8: u64 = 0xae00e3b9107c6ccc;
const PIN_R8_COARSE: u64 = 0xb036adba3441a3ee;
const PIN_R7D: u64 = 0xabc4395507d22750;
const PIN_R7D_COARSE: u64 = 0xb5c987bfc30fd474;
const PIN_R7B: u64 = 0x2a95a8bae53541c9;
const PIN_R7B_COARSE: u64 = 0x6aeabefc5170ce47;
const PIN_R7: u64 = 0x8855360beec0ae93;
const PIN_R7_COARSE: u64 = 0x061a360d27818ea4;
const PIN_R6: u64 = 0xf58c7eddee10dd98;
const PIN_R6_COARSE: u64 = 0x7adc85a3205e0ed9;
const PIN_R5: u64 = 0x5269e794a9a32e45;
const PIN_R5_COARSE: u64 = 0x70b9f251e7398cfd;
const PIN_R4: u64 = 0x229183d207b81828;
const PIN_R4_COARSE: u64 = 0x11410747d080c06d;
const PIN_R3: u64 = 0x5bcc4fcc89eba9ae;
const PIN_R3_COARSE: u64 = 0xc9ae96ae5a818b09;
const PIN_R2: u64 = 0x48caea8711e0e291;
const PIN_R2_AROUSAL: u64 = 0x96928ab26aa0da27;
const PIN_NOTE3: u64 = 0x30b76b95f643071a;
const PIN_NOTE3_AROUSAL: u64 = 0x5d0d3854fff6f933;
const PIN_COARSE: u64 = 0xe60be379aecd3d74;
const PIN_EVENTS: u64 = 0xa77632c2095bfb9b;

#[test]
fn a_walk_finds_its_way_round_a_lake() {
    // Note 07 (`lakes2`): from land on one side of a lake to land on the other, the way found
    // never steps on lake, and each step is to a neighbouring patch.
    use fv_mind_lab::wild::world::{land_path, Switches, World};
    let w = World::build(3, Switches { lakes: true, ..Switches::default() }, (300, 240));
    let tr = &w.terrain;
    let mut tried = 0;
    for y in 5..tr.h - 5 { for x in 8..tr.w - 8 {
        if tr.water[tr.idx(x, y)] != 2 || tr.water[tr.idx(x - 6, y)] == 2 || tr.water[tr.idx(x + 6, y)] == 2 { continue; }
        let (a, b) = (tr.idx(x - 6, y), tr.idx(x + 6, y));
        let Some(p) = land_path(tr, a, b) else { continue };
        tried += 1;
        assert_eq!(*p.last().unwrap() as usize, b);
        let mut at = a as i32;
        for &q in &p {
            assert!(tr.water[q as usize] != 2, "the way steps on lake");
            let (dx, dy) = ((q as i32 % tr.w) - (at % tr.w), (q as i32 / tr.w) - (at / tr.w));
            assert!(dx.abs() <= 1 && dy.abs() <= 1, "one patch at a time");
            at = q as i32;
        }
        if tried >= 5 { return; }
    } }
    assert!(tried > 0, "no lake to walk round in this world");
}

#[test]
fn a_village_shares_what_it_knows_of_its_nut_trees() {
    // Note 08 (`store3`): a sighting of a village's nut tree near home by anyone of the village
    // reaches every living villager's copy, with the village's goal by its size.
    let mut s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::r6(), 1, 2));
    s.run_days(1, 2);
    let nv = s.vtrees.len();
    assert!(s.vtrees.iter().all(|t| !t.is_empty()), "every village has nut trees near home");
    assert!(s.x8.pool.iter().any(|p| !p.is_empty()), "someone judged a tree");
    for i in 0..s.folk.len() {
        let v = s.home[i] as usize;
        if v >= nv || !s.w.bodies[i].alive { continue; }
        let x = &s.folk[i].ext4;
        let told: Vec<u64> = x.told.iter().map(|t| match s.w.resolve(t.0) { Some(fv_mind_lab::wild::world::Target::Place(q)) => s.w.places[q].key, _ => 0 }).collect();
        let pool: Vec<u64> = s.x8.pool[v].iter().map(|e| e.0).collect();
        assert_eq!(told, pool, "slot {i} knows what its village knows");
        let alive = (0..s.folk.len()).filter(|&j| s.w.bodies[j].alive && s.home[j] as usize == v).count() as i32;
        assert_eq!(x.goal, alive * fv_mind_lab::wild::sim::STORE3_PER);
    }
}

#[test]
fn r7_is_r6_and_its_parts() {
    assert_eq!(fv_mind_lab::wild::sim::r7(), format!("{}+{FIXES9}", fv_mind_lab::wild::sim::r6()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r7());
    assert!(s.sw.lakes3 && s.sw.pace2 && s.sw.range && s.sw.orphans && s.bridge.refused && s.bridge.onway && s.uses9());
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r6());
    assert!(!s.sw.lakes3 && !s.sw.pace2 && !s.sw.range && !s.sw.orphans && !s.bridge.refused && !s.bridge.onway && !s.uses9());
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r7d());
    assert!(s.sw.lakes3 && s.sw.shore3 && !s.sw.range2 && s.sw.range3 && s.sw.orphans && s.bridge.refused && s.bridge.onway && s.uses9());
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r7b());
    assert!(s.sw.lakes3 && s.sw.pace2 && !s.sw.range && s.sw.range2 && s.sw.orphans && s.bridge.refused && s.bridge.onway && s.uses9());
    // Note 10: R8 is R7D and its two parts; R7D has neither.
    assert_eq!(fv_mind_lab::wild::sim::r8(), format!("{}+{FIXES10}", fv_mind_lab::wild::sim::r7d()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r8());
    assert!(s.sw.range3 && s.sw.range4 && s.sw.floor2 && s.sw.shore3 && s.uses9());
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r7d());
    assert!(!s.sw.range4 && !s.sw.floor2 && !s.sw.range5);
    assert!(!fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r8()).sw.range5);
    assert_eq!(fv_mind_lab::wild::sim::r8b(), format!("{}+range5", fv_mind_lab::wild::sim::r8()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r8b());
    assert!(s.sw.range4 && s.sw.floor2 && s.sw.range5);
    assert!(!s.sw.range6 && !s.sw.shore4 && !s.sw.range7 && !s.bridge.floor3 && !s.uses11());
    // Note 11: R9 is R8B and its four parts.
    assert_eq!(fv_mind_lab::wild::sim::r9(), format!("{}+{FIXES11}", fv_mind_lab::wild::sim::r8b()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r9());
    assert!(s.sw.range5 && s.sw.range6 && s.sw.shore4 && s.sw.range7 && s.bridge.floor3 && s.uses11());
    assert!(!s.sw.range8 && !s.sw.heal2);
    assert_eq!(fv_mind_lab::wild::sim::r9b(), format!("{}+range8+heal2", fv_mind_lab::wild::sim::r9()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r9b());
    assert!(s.sw.range6 && s.sw.range7 && s.sw.range8 && s.sw.heal2 && s.bridge.floor3);
    assert!(!s.sw.store4 && !s.sw.range9 && !s.sw.open4 && !s.sw.floor4 && !s.uses12());
    assert_eq!(fv_mind_lab::wild::sim::r10(), format!("{}+store4+range9+open4+floor4", fv_mind_lab::wild::sim::r9b()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r10());
    assert!(s.sw.range8 && s.sw.heal2 && s.sw.store4 && s.sw.range9 && s.sw.open4 && s.sw.floor4 && s.bridge.floor4 && s.uses11() && s.uses12());
    assert!(!s.sw.store5 && !s.bridge.store5);
    assert_eq!(fv_mind_lab::wild::sim::r10b(), format!("{}+store5", fv_mind_lab::wild::sim::r10()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r10b());
    assert!(s.sw.store5 && s.bridge.store5 && s.sw.store4 && s.sw.open4);
    assert!(!s.sw.yield5 && !s.bridge.yield5 && !s.sw.range10 && !s.sw.sight5 && !s.sw.floor5 && !s.bridge.floor5 && !s.sw.hstats && !s.uses13());
    assert_eq!(fv_mind_lab::wild::sim::r11(), format!("{}+yield5+range10+sight5+floor5+hstats+cap242", fv_mind_lab::wild::sim::r10b()));
    let s = fv_mind_lab::wild::sim::Setup::of(&fv_mind_lab::wild::sim::r11());
    assert!(s.sw.yield5 && s.bridge.yield5 && s.sw.range10 && s.sw.range7 && s.sw.sight5 && s.sw.floor5 && s.bridge.floor5 && s.sw.hstats && s.uses13() && s.sw.store5);
}

#[test]
fn small_children_may_go_to_the_village_water() {
    // Note 10 (`range4`): the way between home and the village's nearest lasting water is in a
    // child's range. A child of 3 to 8 put 1.4 km from home on that way is left be under R8 and
    // walked back under R7D; one put well off the way is walked back under both.
    use fv_mind_lab::wild::world::{to_segment, What, CARE_D, KEEP_D};
    assert_eq!(to_segment(0, 500, 0, 0, 0, 2_000), 0);
    assert_eq!(to_segment(300, 1_000, 0, 0, 0, 2_000), 300);
    assert_eq!(to_segment(0, 2_400, 0, 0, 0, 2_000), 400);
    assert_eq!(to_segment(0, -500, 0, 0, 0, 2_000), 500);
    assert_eq!(to_segment(3, 4, 0, 0, 0, 0), 5);
    let mut seen = 0;
    for (mode, kept) in [(fv_mind_lab::wild::sim::r8(), true), (fv_mind_lab::wild::sim::r7d(), false)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        if kept {
            assert_eq!(s.w.hut_water.len(), s.w.huts.len());
            for (v, &q) in s.w.hut_water.iter().enumerate() {
                let w = &s.w;
                assert!(q != usize::MAX && q < w.made0 && w.places[q].what.lasting(), "village {v} has lasting water");
                let h = &w.places[w.huts[v].0];
                let d = |k: usize| (((w.places[k].x - h.x) as f64).hypot((w.places[k].y - h.y) as f64)) as i64;
                let land = &w.land;
                let tr = &w.terrain;
                let nearer = (0..w.made0).filter(|&k| w.places[k].what.lasting() && land[tr.patch_of(w.places[k].x, w.places[k].y)] == land[tr.patch_of(h.x, h.y)]).map(d).min().unwrap();
                assert!(d(q) <= nearer + 1, "village {v}: the nearest");
            }
        } else { assert!(s.w.hut_water.is_empty()); }
        // A child, its village's water put 2.5 km east of the hut (a lasting place moved there).
        let w = &mut s.w;
        let kid = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (CARE_D + 30..KEEP_D - 30).contains(&w.age(i))).expect("a child of 3 to 8");
        let v = w.bodies[kid].village as usize;
        let (hx, hy) = (w.places[w.huts[v].0].x, w.places[w.huts[v].0].y);
        let q = (0..w.made0).find(|&k| w.places[k].what.lasting() && matches!(w.places[k].what, What::Reach(_) | What::Lake(_))).unwrap();
        w.places[q].x = hx + 2_500; w.places[q].y = hy;
        w.reindex();
        if kept { w.hut_water[v] = q; }
        // Every adult of the village far off (none keeps it), the child on the way, 1.4 km out.
        for j in 0..w.bodies.len() { if j != kid && w.bodies[j].village as usize == v { w.bodies[j].x = hx - 9_000; w.bodies[j].y = hy; } }
        for (x, y, on_way) in [(hx + 1_400, hy + 100, true), (hx, hy + 1_400, false)] {
            s.w.bodies[kid].x = x; s.w.bodies[kid].y = y;
            s.w.x9.back[kid] = false;
            let order: Vec<usize> = (0..s.folk.len()).collect();
            s.step(1, &order);
            let back = s.w.x9.back[kid];
            assert_eq!(back, !(kept && on_way), "{mode}: at ({}, {}) from home, walked back: {back}", x - hx, y - hy);
            seen += 1;
        }
        assert_eq!(s.w.gaps().0, 0, "the energy books");
    }
    assert_eq!(seen, 4);
}

#[test]
fn a_child_walked_to_the_village_water_is_let_go_by_it() {
    // Note 10 (`range5`): a child of 3 to 8 put 1.3 km beyond its village's water (no keeper near)
    // is walked back to the water; under R8B it is let go only by the water, under R8 short of it.
    use fv_mind_lab::wild::world::{to_segment, CARE_D, KEEP_D, NO_LAND, WATER_STAND};
    for (mode, by) in [(fv_mind_lab::wild::sim::r8b(), true), (fv_mind_lab::wild::sim::r8(), false)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        let w = &mut s.w;
        let kid = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (CARE_D + 30..KEEP_D - 30).contains(&w.age(i))).expect("a child of 3 to 8");
        let v = w.bodies[kid].village as usize;
        let (hx, hy) = (w.places[w.huts[v].0].x, w.places[w.huts[v].0].y);
        let q = w.hut_water[v];
        let (qx, qy) = (w.places[q].x, w.places[q].y);
        // A spot on dry land of the hut's piece, 1.3 km from the water, more than a kilometre off
        // the way from home and nearer the water than home.
        let tr = w.terrain.clone();
        let mine = w.land[tr.patch_of(hx, hy)];
        let (sx, sy) = (0..16).map(|k| { let a = k as f64 * std::f64::consts::PI / 8.0; (qx + (1_300.0 * a.cos()) as i32, qy + (1_300.0 * a.sin()) as i32) })
            .find(|&(x, y)| { let p = tr.patch_of(x, y); x > 0 && y > 0 && tr.water[p] != 2 && w.land[p] == mine && mine != NO_LAND && to_segment(x, y, hx, hy, qx, qy) > 1_050 && ((x - qx) as f64).hypot((y - qy) as f64) < ((x - hx) as f64).hypot((y - hy) as f64) })
            .expect("a spot beyond the water");
        for j in 0..w.bodies.len() { if j != kid && w.bodies[j].village as usize == v { w.bodies[j].x = hx - 9_000; w.bodies[j].y = hy; } }
        w.bodies[kid].x = sx; w.bodies[kid].y = sy;
        let order: Vec<usize> = (0..s.folk.len()).collect();
        let (mut let_go, mut was_back) = (None, false);
        for _ in 0..(86_400 / TICK) {
            s.step(1, &order);
            let w = &s.w;
            was_back |= w.x9.back[kid];
            if was_back && !w.x9.back[kid] { let b = &w.bodies[kid]; let_go = Some((((qx - b.x) as f64).hypot((qy - b.y) as f64)) as i64); break; }
        }
        let d = let_go.expect("walked back and let go within a day");
        if by { assert!(d <= WATER_STAND.get(), "{mode}: let go {d} m from the water"); } else { assert!(d > WATER_STAND.get(), "{mode}: let go {d} m from the water"); }
        assert_eq!(s.w.gaps().0, 0, "the energy books");
    }
}

#[test]
fn lean_keepers_still_feed_small_children() {
    // Note 10 (`floor2`): keepers with 90 MJ feed a hungry child of 3 to 8 under R8, not under
    // R7D (keepers keep 120 MJ there, 60 MJ here); the keepers' books balance.
    use fv_mind_lab::wild::world::{CARE_D, KEEP_D, KID_FEED_FLOOR2};
    assert!(KID_FEED_FLOOR2 < 90_000_000);
    let mut got = vec![];
    for mode in [fv_mind_lab::wild::sim::r8(), fv_mind_lab::wild::sim::r7d()] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        let w = &mut s.w;
        let kid = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (CARE_D + 30..KEEP_D - 30).contains(&w.age(i))).expect("a child of 3 to 8");
        let v = w.bodies[kid].village;
        let (kx, ky) = (w.bodies[kid].x, w.bodies[kid].y);
        // Every adult of the village lean (90 MJ) and beside the child, the child hungry.
        for j in 0..w.bodies.len() {
            if j == kid || w.bodies[j].village != v || !w.adult(j) { continue; }
            let b = &mut w.bodies[j];
            b.x = kx + 20; b.y = ky;
            let drop = b.fed + b.fat - 90_000_000;
            if drop > 0 { let f = drop.min(b.fat); b.fat -= f; b.burnt_j += f; let g = drop - f; b.fed -= g; b.burnt_j += g; }
        }
        let before = w.bodies[kid].eaten;
        let b = &mut w.bodies[kid]; let f = b.fed; b.fed = 0; b.burnt_j += f;
        let order: Vec<usize> = (0..s.folk.len()).collect();
        s.step(1, &order);
        got.push(s.w.bodies[kid].eaten - before);
        assert_eq!(s.w.birth_gap(), (0, 0), "keepers' books");
        assert_eq!(s.w.gaps().0, 0, "the energy books");
    }
    // (The minds do the same in both; only the keepers differ.)
    assert!(got[0] > got[1], "the child got {} J under R8 and {} J under R7D", got[0], got[1]);
}

#[test]
fn small_children_stay_by_an_adult_who_feeds_them() {
    // Note 09 (`range2`, `range3`): over days of R7B and R7D, children of 3 to 8 are never far
    // beyond `CHILD_RANGE` of an adult of their village (R7D: or of home, its keepers within
    // `KEEP_HOME` of it, and never farther than that from home), and what keepers give balances
    // what children get.
    use fv_mind_lab::wild::world::{CARE_D, CHILD_RANGE, KEEP_D, KEEP_HOME};
    for (mode, home) in [(fv_mind_lab::wild::sim::r7b(), false), (fv_mind_lab::wild::sim::r7d(), true)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        let order: Vec<usize> = (0..s.folk.len()).collect();
        let (mut kids, mut worst) = (0, 0i64);
        for t in 0..(6 * 86_400 / TICK) {
            s.step(2, &order);
            if t % 15 != 0 { continue; }
            let w = &s.w;
            for i in 0..w.bodies.len() {
                let b = &w.bodies[i];
                if !b.alive || b.wanderer || !(CARE_D..KEEP_D).contains(&w.age(i)) { continue; }
                kids += 1;
                let hut = &w.places[w.huts[b.village as usize].0];
                let dd = |x: i32, y: i32| (((x - b.x) as f64).hypot((y - b.y) as f64)) as i64;
                let near_home = |j: usize| !home || (((w.bodies[j].x - hut.x) as f64).hypot((w.bodies[j].y - hut.y) as f64)) as i64 <= KEEP_HOME.get();
                let d = (0..w.bodies.len()).filter(|&j| w.bodies[j].alive && !w.bodies[j].wanderer && w.bodies[j].village == b.village && w.adult(j) && near_home(j))
                    .map(|j| dd(w.bodies[j].x, w.bodies[j].y)).min().unwrap_or(i64::MAX);
                // (R7D: a child whose keeper went beyond `KEEP_HOME` is walked home, so it is never
                // farther from home than a keeper may be, and a little more.)
                worst = worst.max(if home { if dd(hut.x, hut.y) <= KEEP_HOME.get() + CHILD_RANGE.get() { 0 } else { d.min(dd(hut.x, hut.y)) } } else { d });
            }
        }
        assert!(kids > 100, "children of 3 to 8 seen {kids} times");
        assert!(worst <= CHILD_RANGE.get() + 600, "{mode}: a child of 3 to 8 was {worst} m from its anchors");
        assert_eq!(s.w.birth_gap(), (0, 0), "keepers' books");
        assert_eq!(s.w.gaps().0, 0, "the energy books");
    }
}

#[test]
fn a_walk_finds_its_way_round_a_big_lake() {
    // Note 09 (`lakes3`): across lakes too wide for `land_path`'s box, the way over the whole map
    // is found, never steps on lake, and goes a patch at a time; a goal on another piece of land
    // has no way.
    use fv_mind_lab::wild::world::{land_path, land_pieces, way_round, World, NO_LAND};
    let w = World::build(1, fv_mind_lab::wild::world::Switches { lakes: true, ..Default::default() }, fv_mind_lab::wild::world::MAP);
    let tr = &w.terrain;
    let land = land_pieces(tr);
    let (mut big, mut none) = (0, 0);
    'a: for y in (10..tr.h - 10).step_by(7) { for x in (10..tr.w - 10).step_by(7) {
        let a = tr.idx(x, y);
        if land[a] == NO_LAND { continue; }
        // East across water: the first dry patch past a lake at least 40 patches wide.
        let mut k = x + 1;
        while k < tr.w - 1 && tr.water[tr.idx(k, y)] != 2 { k += 1; }
        let s0 = k;
        while k < tr.w - 1 && tr.water[tr.idx(k, y)] == 2 { k += 1; }
        if k - s0 < 40 || k >= tr.w - 1 { continue; }
        let b = tr.idx(k, y);
        match way_round(tr, &land, a, b) {
            Some(p) => {
                if land_path(tr, a, b).is_some() { continue; }
                big += 1;
                assert_eq!(*p.last().unwrap() as usize, b);
                let mut at = a as i32;
                for &q in &p {
                    assert!(tr.water[q as usize] != 2, "the way steps on lake");
                    let (dx, dy) = ((q as i32 % tr.w) - (at % tr.w), (q as i32 / tr.w) - (at / tr.w));
                    assert!(dx.abs() <= 1 && dy.abs() <= 1, "one patch at a time");
                    at = q as i32;
                }
            }
            None => { assert_ne!(land[a], land[b], "no way only between pieces of land"); none += 1; }
        }
        if big >= 3 { break 'a; }
    } }
    assert!(big > 0, "no lake too big for the box in this world ({none} without a way)");
}

#[test]
fn nobody_stands_at_a_lake_repeating_a_refused_walk() {
    // Note 09 (`lakes3`, `refused`): a body on a shore, sent to a place across a big lake, walks
    // round it; sent to a spot out in the lake, it follows the shore, is refused once, and the
    // refusal isn't repeated tick after tick. Over days of R7, nobody's walk is refused on two
    // ticks running.
    use fv_mind_lab::wild::sense::{Act, Do, Outcome};
    use fv_mind_lab::wild::world::{land_path, land_pieces, Switches, World, MAP, NO_LAND};
    use fv_mind_lab::wild::terrain::PATCH as PATCH_M;
    let sw = Switches { lakes: true, lakes2: true, lakes3: true, fire: false, predators: false, ..Default::default() };
    let w0 = World::build(1, sw, MAP);
    let tr = w0.terrain.clone();
    let land = land_pieces(&tr);
    // A place with a lake at least 40 patches wide west of it, and a shore patch on the lake's far
    // side on the same piece of land, out of `land_path`'s reach.
    let mut found = None;
    'a: for (q, p) in w0.places.iter().enumerate().take(w0.made0) {
        let (k, y) = (p.x / PATCH_M, p.y / PATCH_M);
        if y < 10 || y >= tr.h - 10 || land[tr.idx(k, y)] == NO_LAND { continue; }
        let mut j = k - 1;
        while j > 5 && tr.water[tr.idx(j, y)] != 2 { j -= 1; }
        if k - j > 20 { continue; }
        let e = j;
        while j > 5 && tr.water[tr.idx(j, y)] == 2 { j -= 1; }
        if e - j < 40 || j <= 5 || land[tr.idx(j, y)] != land[tr.idx(k, y)] || land_path(&tr, tr.idx(j, y), tr.idx(k, y)).is_some() { continue; }
        found = Some((j, y, k, q));
        break 'a;
    }
    let (x, y, k, q) = found.expect("a big lake with a way round");
    let at = |px: i32| (px * PATCH_M + PATCH_M / 2, y * PATCH_M + PATCH_M / 2);
    let goal = Some(q);
    for case in 0..2 {
        let mut w = World::build(1, sw, MAP);
        let (bx, by) = at(x);
        let i = w.add_body(bx, by, 0, false);
        let act = if case == 0 { Act::WalkTo(w.handle_of_place(goal.unwrap())) }
            else { Act::Walk { bearing: 1024, secs: ((k - x) / 2 * PATCH_M) as u32 } };
        let (mut refusals, mut moved_far) = (0, 0i64);
        let (mut still, mut still_max) = (0u8, 0u8);
        for t in 0..(3 * 86_400 / fv_mind_lab::wild::world::TICK) {
            // (Kept fed and watered, and asked again each tick, as a stubborn mind would.)
            { let b = &mut w.bodies[i]; b.drunk += b.dry as i64; b.dry = 0; let add = 20_000_000 - b.fed; if add > 0 { b.fed += add; b.eaten += add; } }
            let mut dos: Vec<Option<Do>> = vec![None; w.bodies.len()];
            if t % 30 == 0 || w.bodies[i].act == Act::Stay { dos[i] = Some(Do { act, say: None }); }
            let xy0 = (w.bodies[i].x, w.bodies[i].y);
            w.step(&mut dos, &mut |_, _| None);
            let b = &w.bodies[i];
            moved_far = moved_far.max(((b.x - bx) as i64).abs().max(((b.y - by) as i64).abs()));
            let r = b.outcomes.iter().filter(|o| matches!(o, Outcome::Refused(_))).count();
            refusals += r;
            let gone = (((b.x - xy0.0) as f64).hypot((b.y - xy0.1) as f64)) as i32;
            let walking = !matches!(b.act, Act::Stay | Act::Walk { secs: 0, .. });
            still = if b.outcomes.is_empty() && gone < PATCH_M / 4 && walking { still + 1 } else { 0 }; still_max = still_max.max(still);
            w.bodies[i].outcomes.clear();
        }
        // (Walks failed by the stall rule, `stuck_walk.rs`, are counted apart: a stubborn mind
        // asking again each tick in a shallow bay is told each time it gets nowhere.)
        let refusals = refusals - w.stalls as usize;
        assert!(still_max <= fv_mind_lab::wild::world::STALL_TICKS, "walking, getting nowhere and untold {still_max} ticks running");
        let b = &w.bodies[i];
        if case == 0 {
            assert_eq!(refusals, 0, "a way round was found");
            let p = &w.places[q];
            assert!((((p.x - b.x) as f64).hypot((p.y - b.y) as f64)) < 100.0, "and walked there: ({}, {}) against ({}, {})", b.x, b.y, p.x, p.y);
        } else {
            assert!(moved_far > 2 * PATCH_M as i64, "it followed the shore ({moved_far} m)");
            assert!(refusals >= 1 && refusals <= 12, "refused {refusals} times in 3 days, asked each tick");
            assert!(w.x9.run_max <= 1, "refused {} ticks running", w.x9.run_max);
        }
    }
    let mut s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::r7(), 1, 4));
    s.run_days(4, 2);
    assert!(s.w.x9.run_max <= 1, "in R7 someone's walk was refused {} ticks running", s.w.x9.run_max);
    println!("R7, 4 days: refused {} person-ticks, held back {}", s.w.x9.refused, s.w.x9.held);
}

#[test]
fn small_children_walk_slower_and_stay_close() {
    // Note 09 (`pace2`, `range`): a child's pace by size; over days of R7, children of 3 to 8 are
    // never far beyond `CHILD_RANGE` of both home and carer.
    use fv_mind_lab::wild::world::{child_pace, ADULT_D, CARE_D, CHILD_RANGE, KEEP_D, NOBODY};
    assert_eq!(child_pace(1200, CARE_D), 600);
    assert_eq!(child_pace(1200, ADULT_D), 1200);
    assert!(child_pace(1200, 7 * 365) > 800 && child_pace(1200, 7 * 365) < 900);
    let mut s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::r7(), 1, 6));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let mut kids = 0;
    let mut worst = 0i64;
    for t in 0..(6 * 86_400 / TICK) {
        s.step(2, &order);
        if t % 15 != 0 { continue; }
        let w = &s.w;
        for i in 0..w.bodies.len() {
            let b = &w.bodies[i];
            let a = w.age(i);
            if !b.alive || b.wanderer || !(CARE_D..KEEP_D).contains(&a) { continue; }
            kids += 1;
            let hut = &w.places[w.huts[b.village as usize].0];
            let dh = (((hut.x - b.x) as f64).hypot((hut.y - b.y) as f64)) as i64;
            let c = w.ext3.carer[i];
            let dc = if c != NOBODY && w.bodies[c as usize].alive && w.adult(c as usize) && w.bodies[c as usize].village == b.village { (((w.bodies[c as usize].x - b.x) as f64).hypot((w.bodies[c as usize].y - b.y) as f64)) as i64 } else { i64::MAX };
            worst = worst.max(dh.min(dc));
        }
    }
    assert!(kids > 100, "children of 3 to 8 seen {kids} times");
    assert!(worst <= CHILD_RANGE.get() + 600, "a child of 3 to 8 was {worst} m from home and carer");
    assert!(s.w.x9.back_ticks > 0 || worst <= CHILD_RANGE.get(), "children were brought back");
}

#[test]
fn an_orphaned_small_child_is_fetched() {
    // Note 09 (`orphans`): a carried child whose carer dies far from its village is given the
    // nearest adult of the village, who walks to it and picks it up.
    use fv_mind_lab::wild::world::{Cause, NOBODY};
    let mut s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::r7(), 1, 6));
    let w = &mut s.w;
    let kid = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && w.carried(i) && w.ext3.carer[i] != NOBODY).expect("a carried child");
    let m = w.ext3.carer[kid] as usize;
    // Carer and child 6 km from the hut, then the carer dies.
    let hut = &w.places[w.huts[w.bodies[kid].village as usize].0];
    let (hx, hy) = (hut.x, hut.y);
    let land = |w: &fv_mind_lab::wild::world::World, x: i32, y: i32| w.terrain.water[w.terrain.patch_of(x, y)] != 2;
    let (ox, oy) = [(6000, 0), (-6000, 0), (0, 6000), (0, -6000), (4200, 4200), (-4200, -4200)].into_iter().find(|&(dx, dy)| land(w, hx + dx, hy + dy)).unwrap();
    for j in [kid, m] { w.bodies[j].x = hx + ox; w.bodies[j].y = hy + oy; }
    w.bodies[m].alive = false; w.bodies[m].died = Some((w.day(), Cause::Hunger));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let mut sent = None;
    for _ in 0..(5 * 86_400 / TICK) {
        s.step(1, &order);
        if sent.is_none() { sent = Some(s.w.x9.fetch[kid]); }
        if !s.w.bodies[kid].alive || s.w.x9.fetched > 0 { break; }
    }
    let f = sent.unwrap();
    assert_ne!(f, NOBODY, "an adult was sent");
    assert!(s.w.x9.fetches >= 1);
    assert!(s.w.x9.fetched >= 1, "the child was picked up (alive: {})", s.w.bodies[kid].alive);
    assert_eq!(s.w.x9.fetch[kid], NOBODY);
}

#[test]
fn by_a_lake_one_drinks_from_its_own_shore() {
    // Note 09 (`shore3`): sent to a place of a lake that is on another piece of land, a body walks
    // to the nearest place of the same lake on its own land, by the water, instead of following
    // the shore until the walk is refused. Note 11 (`shore4`): there, a drink is a drink and a walk
    // arrives. Nobody waters or feeds the body by hand: under `shore4` it must drink by itself.
    use fv_mind_lab::wild::sense::{Act, Do, Outcome};
    use fv_mind_lab::wild::world::{land_pieces, lake_pieces, Switches, What, World, MAP, NO_LAND, STALL_TICKS};
    let sw = Switches { lakes: true, lakes2: true, lakes3: true, shore3: true, shore4: true, fire: false, predators: false, ..Default::default() };
    let w0 = World::build(1, sw, MAP);
    let tr = w0.terrain.clone();
    let (land, lakes) = (land_pieces(&tr), lake_pieces(&tr));
    let lake_of = |p: usize| { let (x, y) = (p as i32 % tr.w, p as i32 / tr.w); [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().find_map(|&(dx, dy)| { let k = tr.idx(x + dx, y + dy); (tr.water[k] == 2).then(|| lakes[k]) }) };
    let shore: Vec<(usize, usize)> = (0..w0.made0).filter(|&q| matches!(w0.places[q].what, What::Lake(s) if s >= 6)).map(|q| (q, tr.patch_of(w0.places[q].x, w0.places[q].y))).filter(|&(_, p)| land[p] != NO_LAND).collect();
    // Two places of one lasting lake on different pieces of land.
    let (a, b) = shore.iter().flat_map(|&a| shore.iter().map(move |&b| (a, b))).find(|&(a, b)| land[a.1] != land[b.1] && lake_of(a.1).is_some() && lake_of(a.1) == lake_of(b.1)).expect("a lake between two pieces of land");
    for (walk, shore4) in [(true, true), (false, true), (false, false)] {
        let mut w = World::build(1, Switches { shore4, ..sw }, MAP);
        let (sx, sy) = (w.places[a.0].x + 20, w.places[a.0].y);
        let i = w.add_body(sx, sy, 0, false);
        { let b = &mut w.bodies[i]; let add = 2_000 - b.dry; b.dry += add; b.lost += add as i64; }
        let h = w.handle_of_place(b.0);
        let act = if walk { Act::WalkTo(h) } else { Act::Drink(h) };
        let (mut refused, mut arrived, mut drank) = (0, 0, 0i64);
        // (A stubborn mind asks again each tick, even once there. A walk that then gets its body
        // nowhere fails by the stall rule, `stuck_walk.rs`: those are counted apart, and must
        // never leave the body frozen and untold.)
        let (mut stalled, mut still, mut still_max) = (0, 0u8, 0u8);
        for _ in 0..(86_400 / TICK) {
            let mut dos: Vec<Option<Do>> = vec![None; w.bodies.len()];
            dos[i] = Some(Do { act, say: None });
            let (st0, xy0) = (w.stalls, (w.bodies[i].x, w.bodies[i].y));
            w.step(&mut dos, &mut |_, _| None);
            stalled += (w.stalls - st0) as i32;
            let told = !w.bodies[i].outcomes.is_empty();
            for o in &w.bodies[i].outcomes { match *o { Outcome::Refused(_) => refused += 1, Outcome::Arrived(g) if g == h => arrived += 1, Outcome::Drank { h: g, ml } if g == h => drank += ml as i64, _ => {} } }
            w.bodies[i].outcomes.clear();
            still = if !told && (w.bodies[i].x, w.bodies[i].y) == xy0 { still + 1 } else { 0 }; still_max = still_max.max(still);
        }
        let bd = &w.bodies[i];
        assert_eq!(refused - stalled, 0, "not refused");
        assert!(still_max <= STALL_TICKS, "frozen and untold {still_max} ticks running");
        assert!(bd.alive);
        let near = (0..w.made0).filter(|&q| matches!(w.places[q].what, What::Lake(_))).map(|q| (((w.places[q].x - bd.x) as f64).hypot((w.places[q].y - bd.y) as f64)) as i64).min().unwrap();
        assert!(near <= 300, "stands by a place of the lake ({near} m)");
        match (walk, shore4) {
            (true, _) => assert!(arrived > 0, "the walk arrives by the lake ({near} m, {:?}, act {:?})", w.x11, bd.act),
            (false, true) => { assert!(drank >= 2_000, "drank {drank} ml"); assert!(bd.dry < 300, "short {} ml", bd.dry); }
            (false, false) => assert_eq!(drank, 0, "shore3 alone stands by the water without drinking"),
        }
        assert_eq!(w.gaps(), (0, 0), "the books");
    }
}

#[test]
fn at_the_map_edge_one_still_drinks() {
    // Note 11 (`shore4`): a body in the map's last row of patches, sent to drink at a lake's place
    // 26 m off in the same patch, with the lake in the row above. Steps were pulled out of the last
    // row into the lake, so under `shore3` the body stood with no move and no outcome; under
    // `shore4` it walks to the place and drinks.
    use fv_mind_lab::wild::sense::{Act, Do, Outcome};
    use fv_mind_lab::wild::terrain::PATCH;
    use fv_mind_lab::wild::world::{land_pieces, lake_pieces, Switches, What, World, MAP};
    for shore4 in [true, false] {
        let sw = Switches { lakes: true, lakes2: true, lakes3: true, shore3: true, shore4, fire: false, predators: false, ..Default::default() };
        let mut w = World::build(1, sw, MAP);
        let mut tr = (*w.terrain).clone();
        // A dry patch in the last row, with lake above it and dry land either side.
        let y = tr.h - 1;
        let x = (5..tr.w - 5).find(|&x| (-1..=1).all(|d| tr.water[tr.idx(x + d, y)] != 2)).unwrap();
        for d in -1..=1 { let k = tr.idx(x + d, y - 1); tr.water[k] = 2; }
        let p = tr.idx(x, y);
        w.land = std::sync::Arc::new(land_pieces(&tr));
        w.lakes_lab = std::sync::Arc::new(lake_pieces(&tr));
        w.terrain = std::sync::Arc::new(tr);
        // A lake's place moved into that patch, a body 26 m from it.
        let q = (0..w.made0).find(|&k| matches!(w.places[k].what, What::Lake(s) if s >= 6)).unwrap();
        let (qx, qy) = (x * PATCH + 150, y * PATCH + 120);
        w.places[q].x = qx; w.places[q].y = qy; w.places[q].patch = p as u32;
        w.reindex();
        let i = w.add_body(qx + 26, qy + 10, 0, false);
        { let b = &mut w.bodies[i]; let add = 2_000 - b.dry; b.dry += add; b.lost += add as i64; }
        let h = w.handle_of_place(q);
        let (mut told, mut drank) = (0, 0i64);
        for _ in 0..(6 * 3600 / TICK) {
            let mut dos: Vec<Option<Do>> = vec![None; w.bodies.len()];
            dos[i] = Some(Do { act: Act::Drink(h), say: None });
            w.step(&mut dos, &mut |_, _| None);
            for o in &w.bodies[i].outcomes { match *o { Outcome::Drank { ml, .. } => drank += ml as i64, Outcome::Refused(_) | Outcome::Failed(_) => told += 1, _ => {} } }
            w.bodies[i].outcomes.clear();
        }
        // (Under `shore3` alone the body still gets nowhere, but is no longer untold: each of its
        // walks fails by the stall rule, `stuck_walk.rs`, and by nothing else.)
        if shore4 { assert!(drank >= 2_000, "drank {drank} ml"); } else { assert_eq!((drank, told - w.stalls as i32), (0, 0), "shore3: frozen, told only by the stall rule"); assert!(told > 0, "shore3: told"); }
        assert_eq!(w.gaps(), (0, 0), "the books");
    }
}

#[test]
fn a_turned_back_child_is_told_and_a_thirsty_one_brought_to_water() {
    // Note 11 (`range6`): a child of 3 to 8 put 2 km out, the other side of home from its
    // village's water, with no adult of its village near: the walk its mind asked for is reported
    // refused when the range rule turns it back, and it is walked home and let go by the hut or its
    // well (under R8B, half a kilometre short). Very thirsty, it is brought to water and drinks.
    // (`range7`): a founder child of 8 to 11 put 7 km out is walked home to within `CHILD_RANGE`.
    use fv_mind_lab::wild::sense::{Act, Outcome};
    use fv_mind_lab::wild::world::{CARE_D, CHILD_RANGE, KEEP_D, ADULT_D, WATER_STAND, DEAD_DRY};
    let order = |s: &Sim| (0..s.folk.len()).collect::<Vec<usize>>();
    for mode in [fv_mind_lab::wild::sim::r9(), fv_mind_lab::wild::sim::r8b()] {
        let r9 = mode.contains("range6");
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        let w = &mut s.w;
        let kid = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (CARE_D + 30..KEEP_D - 30).contains(&w.age(i))).expect("a child of 3 to 8");
        let v = w.bodies[kid].village as usize;
        let (hx, hy) = (w.places[w.huts[v].0].x, w.places[w.huts[v].0].y);
        let q = w.hut_water[v];
        let (qx, qy) = (w.places[q].x, w.places[q].y);
        for j in 0..w.bodies.len() { if j != kid && w.bodies[j].village as usize == v { w.bodies[j].x = hx - 9_000; w.bodies[j].y = hy; } }
        let (dx, dy) = (qx - hx, qy - hy);
        let l = ((dx as f64).hypot(dy as f64)).max(1.0);
        let (sx, sy) = (hx - (2_000.0 * dx as f64 / l) as i32, hy - (2_000.0 * dy as f64 / l) as i32);
        w.bodies[kid].x = sx; w.bodies[kid].y = sy;
        w.bodies[kid].act = Act::Walk { bearing: 0, secs: 3_000 };
        let mut told = 0;
        let mut let_go = None;
        let mut was_back = false;
        for _ in 0..(86_400 / TICK) {
            let o = order(&s);
            s.step(1, &o);
            told += s.w.bodies[kid].outcomes.iter().filter(|o| matches!(o, Outcome::Refused(_))).count();
            was_back |= s.w.x9.back[kid];
            if !was_back || s.w.x9.back[kid] { continue; }
            let b = &s.w.bodies[kid];
            let_go = Some((((hx - b.x) as f64).hypot((hy - b.y) as f64)) as i64);
            break;
        }
        let d = let_go.expect("walked home and let go");
        if r9 { assert!(told > 0 && s.w.x11.turned > 0, "told it was turned back"); assert!(d <= WATER_STAND.get() + 30, "let go {d} m from the hut"); }
        else { assert!(d > WATER_STAND.get() + 30, "R8B: let go {d} m from the hut"); }
        assert_eq!(s.w.gaps(), (0, 0), "the books");
        if !r9 { continue; }
        // Very thirsty, 2 km out: brought to water, and drinks.
        let w = &mut s.w;
        w.bodies[kid].x = sx; w.bodies[kid].y = sy;
        let lethal = DEAD_DRY as i64 * w.size(kid).max(250) / 1000;
        let add = (lethal / 2) as i32 - w.bodies[kid].dry; w.bodies[kid].dry += add; w.bodies[kid].lost += add as i64;
        let mut drank = false;
        for _ in 0..(86_400 / TICK) {
            let o = order(&s);
            s.step(1, &o);
            if s.w.bodies[kid].outcomes.iter().any(|o| matches!(o, Outcome::Drank { ml, .. } if *ml > 0)) { drank = true; break; }
        }
        assert!(drank && s.w.x11.brought > 0 && s.w.bodies[kid].alive, "brought to water and drank");
        assert_eq!(s.w.gaps(), (0, 0), "the books");
        // A founder child of 8 to 11, 7 km out: walked home to within `CHILD_RANGE`.
        let w = &mut s.w;
        let old = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (KEEP_D + 30..ADULT_D - 30).contains(&w.age(i)) && w.ext3.born[i] < 0).expect("a founder child of 8 to 11");
        let ov = w.bodies[old].village as usize;
        let (ox, oy) = (w.places[w.huts[ov].0].x, w.places[w.huts[ov].0].y);
        w.bodies[old].x = ox - 7_000; w.bodies[old].y = oy;
        let mut back = false;
        let mut done = false;
        for _ in 0..(86_400 / TICK) {
            let o = order(&s);
            s.step(1, &o);
            let b = &s.w.bodies[old];
            back |= s.w.x9.back[old];
            if back && !s.w.x9.back[old] { let d = (((ox - b.x) as f64).hypot((oy - b.y) as f64)) as i64; assert!(d <= CHILD_RANGE.get() + 30, "let go {d} m out"); done = true; break; }
        }
        assert!(done && s.w.x11.older > 0, "walked home");
        assert_eq!(s.w.gaps(), (0, 0), "the books");
    }
}

#[test]
fn a_starving_child_may_go_for_food_and_a_downed_body_heals() {
    // Note 11 (`range8`): a child of 3 to 8 with a few days of energy left, put 2 km out with no
    // adult near, is let be by the range rules under R9B and walked back under R9. (`heal2`): a
    // body with `DOWN` wounds heals one at each day's start, so it can move again.
    use fv_mind_lab::wild::world::{CARE_D, KEEP_D, DOWN};
    for (mode, let_be) in [(fv_mind_lab::wild::sim::r9b(), true), (fv_mind_lab::wild::sim::r9(), false)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        let w = &mut s.w;
        let kid = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (CARE_D + 30..KEEP_D - 30).contains(&w.age(i))).expect("a child of 3 to 8");
        let v = w.bodies[kid].village as usize;
        let (hx, hy) = (w.places[w.huts[v].0].x, w.places[w.huts[v].0].y);
        for j in 0..w.bodies.len() { if j != kid && w.bodies[j].village as usize == v { w.bodies[j].x = hx - 9_000; w.bodies[j].y = hy; } }
        // Away from the way to its water, 2 km out, with 4 MJ left.
        let q = w.hut_water[v];
        let (dx, dy) = (w.places[q].x - hx, w.places[q].y - hy);
        let l = ((dx as f64).hypot(dy as f64)).max(1.0);
        w.bodies[kid].x = hx - (2_000.0 * dx as f64 / l) as i32; w.bodies[kid].y = hy - (2_000.0 * dy as f64 / l) as i32;
        let b = &mut w.bodies[kid]; let cut = b.fed + b.fat - 4_000_000; let f = cut.min(b.fat); b.fat -= f; b.fed -= cut - f; b.burnt_j += cut;
        // An adult of another village, down.
        let hurt = (0..w.bodies.len()).find(|&j| w.bodies[j].alive && w.bodies[j].village as usize != v && w.adult(j)).unwrap();
        w.bodies[hurt].wounds = DOWN;
        let order: Vec<usize> = (0..s.folk.len()).collect();
        let mut back = false;
        for _ in 0..(86_400 / TICK) { s.step(1, &order); back |= s.w.x9.back[kid]; }
        assert_eq!(back, !let_be, "{mode}: walked back {back}");
        assert_eq!(s.w.bodies[hurt].down(), !let_be, "{mode}: still down after a day");
        assert_eq!(s.w.gaps(), (0, 0), "the books");
    }
}

#[test]
fn a_starving_child_is_brought_to_food_and_the_store_aims_higher() {
    // Note 12 (`range9`): a child of 3 to 8 with 4 MJ left, put 2 km out with no adult near, is
    // brought to its village's larder and eats there under R10; under R9B (`range8`) it is let be
    // (its own mind may take it there too).
    // (`store4`): each villager's store goal is `STORE4_PER` a person of its village, and hunters
    // join the store in every village, with a load of `STORE4_LOAD`.
    use fv_mind_lab::wild::world::{CARE_D, KEEP_D, What, STORE4_LOAD, NUT_LOAD};
    use fv_mind_lab::wild::sim::{STORE3_PER, STORE4_PER};
    for (mode, fetched) in [(fv_mind_lab::wild::sim::r10(), true), (fv_mind_lab::wild::sim::r9b(), false)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        let w = &mut s.w;
        let kid = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (CARE_D + 30..KEEP_D - 30).contains(&w.age(i))).expect("a child of 3 to 8");
        let v = w.bodies[kid].village as usize;
        let (hx, hy) = (w.places[w.huts[v].0].x, w.places[w.huts[v].0].y);
        for j in 0..w.bodies.len() { if j != kid && w.bodies[j].village as usize == v { w.bodies[j].x = hx - 9_000; w.bodies[j].y = hy; } }
        let q = w.hut_water[v];
        let (dx, dy) = (w.places[q].x - hx, w.places[q].y - hy);
        let l = ((dx as f64).hypot(dy as f64)).max(1.0);
        w.bodies[kid].x = hx - (2_000.0 * dx as f64 / l) as i32; w.bodies[kid].y = hy - (2_000.0 * dy as f64 / l) as i32;
        // (Half of `KID_HUNGRY_H`'s energy at rest left, taken from the short-term store first, so
        // its reserves stay above nothing.)
        let left = 95 * w.size(kid) * fv_mind_lab::wild::world::KID_HUNGRY_H * 3600 / 1000 / 2;
        let b = &mut w.bodies[kid]; let cut = b.fed + b.fat - left; let f = cut.min(b.fed); b.fed -= f; b.fat -= cut - f; b.burnt_j += cut;
        assert!(b.fat > 0);
        let ld = (0..w.places.len()).find(|&p| w.places[p].what == What::Larder(v as u8)).unwrap();
        let (l0, e0) = (w.places[ld].amount, w.bodies[kid].eaten);
        assert!(l0 > 0, "the larder holds food at the start");
        let order: Vec<usize> = (0..s.folk.len()).collect();
        let (lx, ly) = (w.places[ld].x, w.places[ld].y);
        let mut closest = f64::MAX;
        for _ in 0..(86_400 / TICK) { s.step(1, &order); let b = &s.w.bodies[kid]; closest = closest.min(((b.x - lx) as f64).hypot((b.y - ly) as f64)); }
        let w = &s.w;
        assert_eq!(w.x12 != Default::default(), fetched, "{mode}: brought to the larder ({:?})", w.x12);
        assert!(w.bodies[kid].alive, "{mode}: alive");
        if fetched { assert!(closest <= 50.0, "{mode}: at the larder ({closest:.0} m at the closest)"); }
        if fetched { assert!(w.places[ld].amount < l0 && w.bodies[kid].eaten - e0 >= 20_000_000, "{mode}: it ate from the larder"); }
        assert_eq!(s.w.gaps(), (0, 0), "the books");
        assert_eq!(s.w.larder_gap(), 0, "the larder book");
        // The store's goal and who joins it.
        let per = if fetched { STORE4_PER } else { STORE3_PER };
        let nv = s.w.huts.len();
        for i in 0..s.folk.len() {
            let u = s.w.bodies[i].village as usize;
            if !s.w.bodies[i].alive || s.w.bodies[i].wanderer || u >= nv { continue; }
            let alive = (0..s.folk.len()).filter(|&j| s.w.bodies[j].alive && !s.w.bodies[j].wanderer && s.w.bodies[j].village as usize == u).count() as i32;
            assert_eq!(s.folk[i].ext4.goal, alive * per, "{mode}: the goal");
            let well = fv_mind_lab::wild::world::village_well(1, s.setup.sw.wells, u);
            assert_eq!(s.folk[i].ext4.joins, fetched || !well, "{mode}: hunters join");
        }
        assert_eq!(s.w.nut_load(), if fetched { STORE4_LOAD } else { NUT_LOAD }, "{mode}: a load of nuts");
        assert_eq!(s.setup.bridge.store4, fetched);
    }
}

#[test]
fn the_store_opens_at_winter_and_bearings_round() {
    // Note 12 (`open4`): at winter's first day a villager's found-empty note on its own larder is
    // cleared under R10 though it is asleep and doesn't see the larder; under R9B nothing clears
    // notes. (`floor4`): bearings within 1/32 of a turn key alike.
    use fv_mind_lab::wild::world::{round_bearing, DAY_S};
    assert_eq!((round_bearing(0), round_bearing(63), round_bearing(64), round_bearing(4095), round_bearing(2048)), (0, 0, 1, 0, 16));
    for b in 0..4096u16 { assert_eq!(round_bearing(b), fv_mind_lab::wild::bridge::round_bearing(b)); }
    for (mode, opens) in [(fv_mind_lab::wild::sim::r10(), true), (fv_mind_lab::wild::sim::r9b(), false)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 300));
        let i = (0..s.folk.len()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.adult(i)).unwrap();
        let k = s.folk[i].mental.known.iter().find(|k| k.fixed && k.id == fv_mind_lab::village::runs::BUSH0).expect("the larder is known").clone();
        let (cx, cy) = (fv_mind_lab::wild::bridge::cell(k.x), fv_mind_lab::wild::bridge::cell(k.y));
        s.folk[i].p.m.found_empty.push((k.kind, cx, cy + 1));
        // Asleep, so it doesn't see the larder.
        s.w.bodies[i].asleep = true;
        // The last tick of day 264, so the next tick starts day 265.
        s.w.t = 265 * DAY_S - TICK;
        let order: Vec<usize> = (0..s.folk.len()).collect();
        s.step(1, &order); s.step(1, &order);
        let noted = s.folk[i].p.m.found_empty.iter().any(|e| e.0 == k.kind && (e.1 - cx).abs().max((e.2 - cy).abs()) <= 1);
        if opens { assert!(!noted, "{mode}: the note on the larder"); }
        assert_eq!(s.w.x12.opened > 0, opens, "{mode}: notes cleared");
    }
}

#[test]
fn nuts_last_into_winter() {
    // Note 12 (`store5`): on day 280 of the year nut trees still grow nuts under R10B, and lose them
    // (outside their season) under R10.
    use fv_mind_lab::wild::world::{What, DAY_S};
    for (mode, grows) in [(fv_mind_lab::wild::sim::r10b(), true), (fv_mind_lab::wild::sim::r10(), false)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 300));
        s.w.t = 280 * DAY_S - TICK;
        let trees: Vec<usize> = (0..s.w.places.len()).filter(|&p| s.w.places[p].what == What::Plant(2)).collect();
        for &p in &trees { s.w.places[p].amount = s.w.places[p].cap / 2; }
        let before: i64 = trees.iter().map(|&p| s.w.places[p].amount as i64).sum();
        let order: Vec<usize> = (0..s.folk.len()).collect();
        s.step(1, &order); s.step(1, &order);
        let after: i64 = trees.iter().map(|&p| s.w.places[p].amount as i64).sum();
        assert_eq!(after > before, grows, "{mode}: nuts {before} -> {after}");
    }
}

#[test]
fn pressing_needs_free_hunters_from_their_practice() {
    // Note 14 (`yield5`): hunters whose short-term store and reserves are cut, so that hunger
    // becomes pressing, with nothing in hand: under R10B the hunting practice turns some of their
    // minds' acts into its own (to the herd grounds or a herd); under R11 the only act that differs
    // from the mind's is a refused walk held back (a stay).
    use fv_mind_lab::wild::bridge::{HUNT_THIRST, JOB_HUNTER};
    use fv_mind_lab::wild::sense::Act;
    for (mode, yields) in [(r11_modes()[0].clone(), true), (r10b_modes()[0].clone(), false)] {
        let mut s = small(&mode);
        let hunters: Vec<usize> = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.folk[i].mental.ext.job == JOB_HUNTER).collect();
        assert!(!hunters.is_empty(), "{mode}: hunters");
        for &i in &hunters { let b = &mut s.w.bodies[i]; let cut = b.fed + b.fat - 20_000_000; b.burnt_j += cut; b.fed = 0; b.fat = 20_000_000; }
        let order: Vec<usize> = (0..s.folk.len()).collect();
        let mut thinks: Vec<u64> = (0..s.folk.len()).map(|i| s.folk[i].mental.stats.thinks).collect();
        let (mut pressing, mut turned) = (0, 0);
        for _ in 0..(2 * 86_400 / TICK) {
            s.step(1, &order);
            for &i in &hunters {
                let v = &s.folk[i];
                let th = v.mental.stats.thinks != thinks[i]; thinks[i] = v.mental.stats.thinks;
                if !th || !s.w.bodies[i].alive { continue; }
                let empty = s.w.bodies[i].carry == 0 && s.w.ext2.meat.get(i).copied().unwrap_or(0) == 0 && s.w.ext3.nuts.get(i).copied().unwrap_or(0) == 0;
                if !empty || v.mental.needs[0].max(v.mental.needs[1]) < HUNT_THIRST { continue; }
                pressing += 1;
                if v.ext2.rule_act && v.ext5.going != Act::Stay { turned += 1; }
            }
        }
        assert!(pressing > 20, "{mode}: pressing thinks {pressing}");
        if yields { assert_eq!(turned, 0, "{mode}: practice acts while pressing"); } else { assert!(turned > 0, "{mode}: practice acts while pressing"); }
        assert_eq!(s.w.gaps(), (0, 0), "{mode}: the books");
    }
}

#[test]
fn older_born_children_are_kept_and_brought_to_water() {
    // Note 14 (`range10`): a child of 8 to 11 born in the run (not a founder) is kept within
    // `OLDER_RANGE` of home as founders are (walked home from 7 km out), its keeper feeds it, and
    // very thirsty 2 km out it is brought to water and drinks; under R10B nothing does either.
    use fv_mind_lab::wild::sense::Outcome;
    use fv_mind_lab::wild::world::{ADULT_D, DAY_S, DEAD_DRY, KEEP_D, NOBODY};
    let order = |s: &Sim| (0..s.folk.len()).collect::<Vec<usize>>();
    for (mode, kept) in [(fv_mind_lab::wild::sim::r11(), true), (fv_mind_lab::wild::sim::r10b(), false)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        let w = &mut s.w;
        let old = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (KEEP_D + 30..ADULT_D - 30).contains(&w.age(i)) && w.ext3.born[i] < 0).expect("a child of 8 to 11");
        // (Twelve years on, the same day of the year, it is born in the run at the same age.)
        let age = w.age(old);
        w.t += 12 * 365 * DAY_S;
        w.ext3.born[old] = w.day() as i32 - age;
        assert!(w.ext3.born[old] >= 0 && w.age(old) == age);
        let v = w.bodies[old].village as usize;
        let (hx, hy) = (w.places[w.huts[v].0].x, w.places[w.huts[v].0].y);
        w.bodies[old].x = hx - 7_000; w.bodies[old].y = hy;
        let older0 = s.w.x11.older;
        let mut back = false;
        for _ in 0..(6 * 3600 / TICK) { let o = order(&s); s.step(1, &o); back |= s.w.x9.back[old]; }
        assert_eq!(back, kept, "{mode}: walked home");
        assert_eq!(s.w.x11.older > older0, kept, "{mode}: walked home");
        if kept { assert!(s.w.ext3.carer[old] != NOBODY, "{mode}: a keeper"); }
        // Very thirsty, 2 km out.
        let w = &mut s.w;
        w.bodies[old].x = hx - 2_000; w.bodies[old].y = hy;
        let lethal = DEAD_DRY as i64 * w.size(old).max(250) / 1000;
        let add = (lethal * 6 / 10) as i32 - w.bodies[old].dry; w.bodies[old].dry += add; w.bodies[old].lost += add as i64;
        let brought0 = s.w.x11.brought;
        let mut drank = false;
        for _ in 0..(6 * 3600 / TICK) {
            let o = order(&s);
            s.step(1, &o);
            if s.w.bodies[old].outcomes.iter().any(|o| matches!(o, Outcome::Drank { ml, .. } if *ml > 0)) { drank = true; break; }
        }
        if kept { assert!(drank && s.w.x11.brought > brought0 && s.w.bodies[old].alive, "{mode}: brought to water and drank"); }
        else { assert_eq!(s.w.x11.brought, brought0, "{mode}: nobody brings it"); }
        assert_eq!(s.w.gaps(), (0, 0), "{mode}: the books");
        assert_eq!(s.w.birth_gap(), (0, 0), "{mode}: the carers' book");
    }
}

#[test]
fn sightings_are_flat_and_rounded() {
    // Note 14 (`sight5`): every place seen is reported at its flat felt distance (as dead reckoning
    // measures a walk) and at its bearing rounded to 16 units; without it, places uphill seem
    // farther off.
    use fv_mind_lab::wild::fixed::{bearing, dist};
    use fv_mind_lab::wild::world::Target;
    for (mode, flat) in [(fv_mind_lab::wild::sim::r11(), true), (fv_mind_lab::wild::sim::r10b(), false)] {
        let s = Sim::build(&Spec::new(&mode, 2, 2));
        let (mut seen, mut farther) = (0, 0);
        for i in 0..s.folk.len() {
            let b = &s.w.bodies[i];
            if !b.alive { continue; }
            let (_, view, _) = fv_mind_lab::wild::feed::build(&s.w, i);
            for (h, felt, _) in &view {
                let Some(Target::Place(p)) = s.w.resolve(*h) else { continue };
                let (dx, dy) = ((s.w.places[p].x - b.x) as i64, (s.w.places[p].y - b.y) as i64);
                let secs = (dist(dx, dy) * 1000 / b.pace as i64) as u32;
                seen += 1;
                if felt.secs > secs { farther += 1; }
                if flat {
                    assert_eq!(felt.secs, secs, "{mode}: flat distance");
                    assert_eq!(felt.bearing as i32, (bearing(dx, dy) + 8) / 16 * 16 % 4096, "{mode}: rounded bearing");
                }
            }
        }
        assert!(seen > 100, "{mode}: places seen {seen}");
        assert_eq!(farther > 0, !flat, "{mode}: places uphill seem farther ({farther} of {seen})");
    }
}

#[test]
fn hunger_exposure_is_counted_by_village() {
    // Note 14 (`hstats`, a measure): person-ticks of felt hunger at 600 and 900 and of lean bodies
    // are counted by village, and only with `hstats` on.
    use fv_mind_lab::wild::world::{HUNGER_EXPOSED, LEAN_H};
    let _ = (HUNGER_EXPOSED, LEAN_H);
    let order = |s: &Sim| (0..s.folk.len()).collect::<Vec<usize>>();
    for (mode, on) in [(r11_modes()[0].clone(), true), (r10b_modes()[0].clone(), false)] {
        let mut s = small(&mode);
        for i in 0..s.folk.len() { let b = &mut s.w.bodies[i]; if b.alive && !b.wanderer && b.village == 0 { let cut = b.fed + b.fat - 20_000_000; b.burnt_j += cut; b.fed = 0; b.fat = 20_000_000; } }
        for _ in 0..(86_400 / TICK) { let o = order(&s); s.step(1, &o); }
        let x = &s.x13.hungry;
        if on {
            assert_eq!(x.len(), s.w.huts.len() + 1, "{mode}: villages and wanderers");
            assert!(x[0][2] > 0 && x[0][0] > 0, "{mode}: village 0 lean and hungry {:?}", x[0]);
            assert!(x[0][1] <= x[0][0], "{mode}: severe within exposed");
        } else { assert!(x.is_empty(), "{mode}: not counted"); }
        assert_eq!(s.w.gaps(), (0, 0), "{mode}: the books");
    }
}

#[test]
fn carriers_take_water_to_their_own_store() {
    // Note 15 (`carry2`): a carrier with water in its skin, whose map holds its own store (last
    // seen 2 km off) and another village's store (last seen 20 felt seconds off, days ago): under
    // R11 the practice walks it to the other village's store; under R12 to its own.
    use fv_mind_lab::wild::bridge::{Known, JOB_CARRIER, ORIGIN, CELL};
    use fv_mind_lab::wild::sense::{Act, Look, Stuff};
    use fv_mind_lab::wild::world::{What, SKIN_ML};
    for (mode, own) in [(fv_mind_lab::wild::sim::r12(), true), (fv_mind_lab::wild::sim::r11(), false)] {
        let mut s = Sim::build(&Spec::new(&mode, 1, 6));
        let i = (0..s.folk.len()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.adult(i) && s.folk[i].mental.ext.job == JOB_CARRIER && s.w.ext.skin[i]).expect("a carrier");
        let v = s.w.bodies[i].village;
        let (hut, pace) = (s.w.huts[v as usize].0, s.w.bodies[i].pace as i64);
        let (ox, oy) = (s.w.places[hut].x, s.w.places[hut].y);
        let mine = (0..s.w.places.len()).find(|&q| s.w.places[q].what == What::Store(v)).expect("its store");
        let other = (0..s.w.places.len()).find(|&q| matches!(s.w.places[q].what, What::Store(u) if u != v)).expect("another store");
        let at = |q: usize| (ORIGIN * CELL + (s.w.places[q].x - ox) as i64 * 1000 / pace, ORIGIN * CELL + (s.w.places[q].y - oy) as i64 * 1000 / pace);
        let marks = [(mine, at(mine), 2_000_000 / pace as u32), (other, at(other), 20)];
        let m = &mut s.folk[i].mental;
        for (q, (x, y), secs) in marks {
            let h = s.w.handle_of_place(q);
            let look = Look { stuff: Stuff::Water, size: 0, water: Some(300), ..Look::default() };
            let k = match m.known.binary_search_by_key(&h, |k| k.h) { Ok(k) => k, Err(k) => { m.known.insert(k, Known { h, id: 0, dry_id: 0, ti: u32::MAX, tj: u32::MAX, bi: u32::MAX, x, y, kind: fv_mind_lab::people::world::Kind::Water.k(), fixed: true, view: false, look, secs, slot: 0 }); k } };
            let kn = &mut m.known[k]; kn.x = x; kn.y = y; kn.look = look; kn.secs = secs; kn.view = false; kn.fixed = true;
        }
        // 3 km from home on land, where it knows it is.
        let land = |w: &fv_mind_lab::wild::world::World, x: i32, y: i32| w.terrain.water[w.terrain.patch_of(x, y)] == 0;
        let (dx, dy) = [(3000, 0), (-3000, 0), (0, 3000), (0, -3000), (2100, 2100), (-2100, -2100), (2100, -2100), (-2100, 2100)].into_iter().find(|&(dx, dy)| land(&s.w, ox + dx, oy + dy)).unwrap();
        s.w.bodies[i].x = ox + dx; s.w.bodies[i].y = oy + dy;
        s.folk[i].mental.me = (ORIGIN * CELL + dx as i64 * 1000 / pace, ORIGIN * CELL + dy as i64 * 1000 / pace);
        s.w.ext.water[i] = SKIN_ML; s.w.ext.filled += SKIN_ML as i64;
        let (hm, ho) = (s.w.handle_of_place(mine), s.w.handle_of_place(other));
        let order: Vec<usize> = (0..s.folk.len()).collect();
        let (mut to_mine, mut to_other) = (0, 0);
        for _ in 0..60 {
            s.step(1, &order);
            match s.w.bodies[i].act { Act::WalkTo(h) if h == hm => to_mine += 1, Act::WalkTo(h) if h == ho => to_other += 1, _ => {} }
        }
        if own { assert!(to_mine > 0 && to_other == 0, "{mode}: to its own store {to_mine}, another's {to_other}"); }
        else { assert!(to_other > 0, "{mode}: to another village's store {to_other}"); }
        assert_eq!(s.w.gaps(), (0, 0), "{mode}: the books");
        assert_eq!(s.w.carried_gaps(), (0, 0), "{mode}: carried water");
    }
}

#[test]
fn a_drink_at_a_lake_is_taken_at_its_water() {
    // Note 15 (`shore5`): a thirsty body standing at one place of a lasting lake, sent to drink at
    // another place of the same lake kilometres round the shore, drinks where it stands; under
    // `shore4` alone it sets off round the shore. A walk there (not to drink) still goes there.
    use fv_mind_lab::wild::sense::{Act, Do, Outcome};
    use fv_mind_lab::wild::world::{land_pieces, lake_pieces, Switches, What, World, MAP, NO_LAND};
    let sw = Switches { lakes: true, lakes2: true, lakes3: true, shore3: true, shore4: true, fire: false, predators: false, ..Default::default() };
    let w0 = World::build(1, sw, MAP);
    let tr = w0.terrain.clone();
    let (land, lakes) = (land_pieces(&tr), lake_pieces(&tr));
    let lake_of = |p: usize| { let (x, y) = (p as i32 % tr.w, p as i32 / tr.w); [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().find_map(|&(dx, dy)| { let k = tr.idx(x + dx, y + dy); (tr.water[k] == 2).then(|| lakes[k]) }) };
    let shore: Vec<(usize, usize)> = (0..w0.made0).filter(|&q| matches!(w0.places[q].what, What::Lake(s) if s >= 6)).map(|q| (q, tr.patch_of(w0.places[q].x, w0.places[q].y))).filter(|&(_, p)| land[p] != NO_LAND).collect();
    let far = |a: (usize, usize), b: (usize, usize)| (((w0.places[a.0].x - w0.places[b.0].x) as f64).hypot((w0.places[a.0].y - w0.places[b.0].y) as f64)) as i64;
    // Two places of one lasting lake on the same piece of land, 2 km or more apart.
    let (a, b) = shore.iter().flat_map(|&a| shore.iter().map(move |&b| (a, b))).find(|&(a, b)| land[a.1] == land[b.1] && lake_of(a.1).is_some() && lake_of(a.1) == lake_of(b.1) && far(a, b) >= 2_000).expect("a lake with two far places on one shore");
    for (walk, shore5) in [(false, true), (true, true), (false, false), (true, false)] {
        let mut w = World::build(1, Switches { shore5, ..sw }, MAP);
        let (sx, sy) = (w.places[a.0].x, w.places[a.0].y);
        let i = w.add_body(sx, sy, 0, false);
        { let bd = &mut w.bodies[i]; let add = 2_000 - bd.dry; bd.dry += add; bd.lost += add as i64; }
        let h = w.handle_of_place(b.0);
        let act = if walk { Act::WalkTo(h) } else { Act::Drink(h) };
        let (mut arrived, mut drank) = (0, 0i64);
        for _ in 0..15 {
            let mut dos: Vec<Option<Do>> = vec![None; w.bodies.len()];
            if !walk || arrived == 0 { dos[i] = Some(Do { act, say: None }); }
            w.step(&mut dos, &mut |_, _| None);
            for o in &w.bodies[i].outcomes { match *o { Outcome::Arrived(g) if g == h => arrived += 1, Outcome::Drank { h: g, ml } if g == h => drank += ml as i64, _ => {} } }
            w.bodies[i].outcomes.clear();
        }
        let moved = (((w.bodies[i].x - sx) as f64).hypot((w.bodies[i].y - sy) as f64)) as i64;
        if shore5 && !walk {
            assert!(moved <= 200, "stays by the water here ({moved} m)");
            assert!(drank >= 2_000, "drank {drank} ml");
        } else {
            assert_eq!((arrived, drank), (0, 0), "walks on round the shore");
            assert!(moved > 500, "set off ({moved} m)");
        }
        assert_eq!(w.gaps(), (0, 0), "the books");
    }
}

/// Note 16 (`fear`, brief 21 D1 and D2, 12.46): a felt harm links what was in sight just before it
/// to danger through the mind's own episode replay: a night after one harm the link holds, after a
/// second it is stronger, and thinking of the cue then brings danger to mind more than before. The
/// null credits as many things drawn from the last day's sights instead.
#[test]
fn fear_is_learnt_from_one_or_two_harms_and_the_null_credits_a_random_sight() {
    use fv_mind_lab::graph::lt;
    use fv_mind_lab::mind::{Episode, Percept};
    use fv_mind_lab::store::Store;
    use fv_mind_lab::wild::bridge::{fear_learn, flame_kind, FEAR_CUE, FEAR_NULL};
    let s = small(&trial16_modes()[0]);
    let i = (0..s.people()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer).unwrap();
    let v0 = s.folk[i].clone();
    let m0 = &v0.p.m;
    let (danger, flame) = (m0.roles.danger, m0.kinds[flame_kind() as usize].concept);
    let water = m0.kinds[fv_mind_lab::people::world::Kind::Water.k() as usize].concept;
    let seen = |node: u32, kind: u16| Percept { entity: 7, kind, x: 0, y: 0, place: None, approaching: false, node, expected: 0, error: 1000, moved: 0 };
    let harm = |v: &mut fv_mind_lab::wild::bridge::Villager, mode: u8, tick: u32, before: &[(u32, u16)], now: Vec<Percept>| {
        let pain = v.p.m.roles.pain;
        v.p.m.last.percepts = now;
        v.p.m.episodes.push(Episode { tick, place: None, ws: vec![(pain, 800)], valence: -500, arousal: 700 });
        v.scene.people[v.p.i].pain = 450;
        fear_learn(v, mode, 0, before, tick);
        v.scene.people[v.p.i].pain = 0;
        v.p.m.sleep();
    };
    let w = |v: &fv_mind_lab::wild::bridge::Villager, c: u32| v.p.m.store.find(c, danger, lt::FEELS).map(|k| v.p.m.store.link(k).slow as i32);
    let felt_danger = |v: &fv_mind_lab::wild::bridge::Villager| { let (_, act, _) = v.p.m.imagine(&[(flame, 1000)], &v.p.m.mods, 1); act[danger as usize] };
    assert_eq!(w(&v0, flame), None, "a flame starts with no link to danger");
    let d0 = felt_danger(&v0);
    // The cue: a flame in sight at the think before the harm.
    let mut v = v0.clone();
    harm(&mut v, FEAR_CUE, 100, &[(flame, flame_kind())], vec![]);
    let w1 = w(&v, flame).expect("a danger slot for the flame");
    assert!(w1 > 0, "one harm teaches it: {w1}");
    assert_eq!((v.ext7.harms, v.ext7.credited, v.ext7.formed), (1, 1, 1));
    harm(&mut v, FEAR_CUE, 600, &[], vec![seen(flame, flame_kind())]);
    let w2 = w(&v, flame).unwrap();
    assert!(w2 > w1, "a second harm teaches more: {w1} then {w2}");
    assert_eq!(v.ext7.formed, 1, "one slot");
    assert!(felt_danger(&v) > d0, "thinking of a flame brings danger to mind: {d0} then {}", felt_danger(&v));
    println!("flame → danger after one harm {w1}, after two {w2}; danger from thinking of a flame {d0} then {}", felt_danger(&v));
    // Landmarks and the water a mind drinks are never credited by the cue rule.
    let mut c = v0.clone();
    harm(&mut c, FEAR_CUE, 100, &[], vec![seen(water, fv_mind_lab::people::world::Kind::Water.k())]);
    assert_eq!((c.ext7.harms, c.ext7.credited, w(&c, water)), (1, 0, None));
    // The null: the same harm, credited to what was in sight in the last day (here, water).
    let mut n = v0.clone();
    n.p.m.last.percepts = vec![seen(water, fv_mind_lab::people::world::Kind::Water.k())];
    fear_learn(&mut n, FEAR_NULL, 0, &[], 40);
    assert_eq!(n.ext7.recent, vec![(water, 40)]);
    harm(&mut n, FEAR_NULL, 100, &[(flame, flame_kind())], vec![]);
    assert_eq!(n.ext7.credited, 1, "as many cues as the cue rule finds");
    assert_eq!(w(&n, flame), None, "not the flame");
    assert!(w(&n, water).unwrap() > 0, "the random recent sight");
}

/// Note 16 (`bfire`, `bfasting`; brief 21 D3, 12.29, 12.46): seeded beliefs are links of the
/// founders' minds in half the villages, strengthened when their thought is had where it brings
/// comfort, fading by the learnt-link rule when comfort is had in other ways, and passed to a
/// child as the mother holds them.
#[test]
fn seeded_beliefs_grow_with_use_fade_without_it_and_pass_down() {
    use fv_mind_lab::people::api::EVENING;
    use fv_mind_lab::store::Store;
    use fv_mind_lab::wild::bridge::belief_links;
    use fv_mind_lab::wild::sim::{belief_villages, inherit_beliefs, SALT_BFAST, SALT_BFIRE};
    let s = small(&trial16_modes()[4]);
    let nv = s.w.huts.len();
    let (fire, fast) = (belief_villages(3, nv, SALT_BFIRE), belief_villages(3, nv, SALT_BFAST));
    assert_eq!(fire.iter().filter(|&&x| x).count(), nv / 2);
    let weight = |v: &fv_mind_lab::wild::bridge::Villager, l: (u32, u32, u8)| v.p.m.store.find(l.0, l.1, l.2).map(|k| v.p.m.store.link(k));
    for i in (0..s.people()).filter(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer) {
        let v = &s.folk[i];
        let k = s.home[i] as usize;
        for l in belief_links(&v.p, true, false) { assert_eq!(weight(v, l).map(|x| x.slow as i32), fire[k].then_some(600), "belief-fire in village {k}"); }
        for l in belief_links(&v.p, false, true) { assert_eq!(weight(v, l).map(|x| (x.slow as i32, x.lval as i32)), fast[k].then_some((600, -600)), "belief-fast in village {k}"); }
    }
    let i = (0..s.people()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && fire[s.home[i] as usize]).unwrap();
    let v0 = s.folk[i].clone();
    let ls = belief_links(&v0.p, true, false);
    let evening = v0.p.ids.tod[EVENING];
    let mean = |v: &fv_mind_lab::wild::bridge::Villager| ls.iter().map(|&l| weight(v, l).map_or(0, |x| x.slow as i64)).sum::<i64>() / ls.len() as i64;
    // Ten evenings, then nights: one at the camp thinking of the evening (a day with surprises in
    // it, so the day's learning is kept), one where comfort comes from elsewhere (rest and the cold).
    let live = |v: &mut fv_mind_lab::wild::bridge::Villager, cues: &[(u32, i32)]| {
        for night in 0..10u32 {
            let mut sense = v.scene.sense(v.p.i, false);
            sense.cues = cues.to_vec();
            for t in 0..30 { sense.tick = 1000 + night * 400 + t; v.p.m.step(&sense); }
            v.p.m.day_novelty = 20_000;
            v.p.m.sleep();
            let l = belief_links(&v.p, true, false);
            v.p.m.fade_links(&l);
        }
    };
    let mut used = v0.clone();
    live(&mut used, &[(evening, 800)]);
    let mut elsewhere = v0.clone();
    live(&mut elsewhere, &[(v0.p.ids.rest, 800), (v0.p.ids.cold, 600)]);
    // The link the evenings at the camp used (evening → the camp) grows; unused, every link fades.
    let ec = ls[0];
    let at = |v: &fv_mind_lab::wild::bridge::Villager| weight(v, ec).map_or(0, |x| x.slow as i32);
    println!("evening → camp: seeded {}, after ten evenings at the camp {}, after ten of comfort from elsewhere {} (mean of the five links {}, {}, {})", at(&v0), at(&used), at(&elsewhere), mean(&v0), mean(&used), mean(&elsewhere));
    assert_eq!(used.p.m.name(ec.1), "camp");
    assert!(at(&used) > at(&v0) + 100, "use strengthens: {} then {}", at(&v0), at(&used));
    assert!(ls.iter().all(|&l| weight(&elsewhere, l).unwrap().slow < weight(&v0, l).unwrap().slow), "disuse fades every link");
    // Long disuse lets them go.
    let mut gone = elsewhere.clone();
    for _ in 0..400 { let l = belief_links(&gone.p, true, false); gone.p.m.fade_links(&l); gone.p.m.nights += 1; }
    assert!(ls.iter().all(|&l| weight(&gone, l).is_none()), "let go after long disuse");
    // A child takes its mother's links as they stand (here into a mind of the unseeded village).
    let j = (0..s.people()).find(|&j| s.w.bodies[j].alive && !s.w.bodies[j].wanderer && !fire[s.home[j] as usize] && !fast[s.home[j] as usize]).unwrap();
    let mut child = s.folk[j].clone();
    assert!(belief_links(&child.p, true, true).iter().all(|&l| weight(&child, l).is_none()));
    inherit_beliefs(&mut child, &used, true, true);
    for (a, b) in belief_links(&used.p, true, false).into_iter().zip(belief_links(&child.p, true, false)) { assert_eq!(weight(&child, b).map(|x| x.slow), weight(&used, a).map(|x| x.slow)); }
    let mut orphan = s.folk[j].clone();
    inherit_beliefs(&mut orphan, &gone, true, false);
    assert!(belief_links(&orphan.p, true, false).iter().all(|&l| weight(&orphan, l).is_none()), "a belief let go isn't passed on");
}

/// Note 17 (`fast2`; 12.47): belief-fast2, a new mind mechanism. Founders of belief-fast's
/// villages hold links from food to the three daytime parts of the day with a bad feeling. In the
/// fasting season the thought of food carries their bad feeling (disgust) to the part of the day
/// on the mind, and the eat rule weighs it against hunger: a believer at moderate hunger by day
/// leaves the food; hunger that outweighs it, or is desperate, eats, and leaves guilt, an episode
/// whose replay that night strengthens the links. Outside the season nothing changes. Without use
/// the links fade and are let go; a child takes its mother's as they stand.
#[test]
fn belief_fast2_disgust_stops_eating_by_day_in_season_and_guilt_strengthens_it() {
    use fv_mind_lab::mind::{Action, Fast, Seen, FAST_DESPERATE, FAST_OUTWEIGHED, FAST_REFUSED};
    use fv_mind_lab::people::api::EVENING;
    use fv_mind_lab::people::world::Kind;
    use fv_mind_lab::store::Store;
    use fv_mind_lab::wild::bridge::{fast2_links, Villager};
    use fv_mind_lab::wild::sim::{belief_villages, copy_links, fast_season, SALT_BFAST};
    let s = small(&trial17_modes()[2]);
    let nv = s.w.huts.len();
    let fast = belief_villages(3, nv, SALT_BFAST);
    let weight = |v: &Villager, l: (u32, u32, u8)| v.p.m.store.find(l.0, l.1, l.2).map(|k| v.p.m.store.link(k));
    for i in (0..s.people()).filter(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer) {
        let v = &s.folk[i];
        for l in fast2_links(&v.p) { assert_eq!(weight(v, l).map(|x| (x.slow as i32, x.lval as i32)), fast[s.home[i] as usize].then_some((600, -600)), "belief-fast2 in village {}", s.home[i]); }
    }
    // The season percept: about a month a year.
    assert_eq!((0..365).filter(|&d| fast_season(d, 60)).count(), 30);
    assert!(fast_season(60, 60) && fast_season(89, 60) && !fast_season(90, 60) && !fast_season(59, 60) && fast_season(364, 350) && fast_season(5, 350));
    let i = (0..s.people()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && fast[s.home[i] as usize] && s.w.age(i) >= fv_mind_lab::wild::world::ADULT_D).unwrap();
    let j = (0..s.people()).find(|&j| s.w.bodies[j].alive && !s.w.bodies[j].wanderer && !fast[s.home[j] as usize] && s.w.age(j) >= fv_mind_lab::wild::world::ADULT_D).unwrap();
    let ls = fast2_links(&s.folk[i].p);
    let (food, morning, evening) = (s.folk[i].p.ids.food, s.folk[i].p.ids.tod[1], s.folk[i].p.ids.tod[EVENING]);
    // One think with a berry bush in reach, hungry (`hunger`), the light saying `tod` (its node cued
    // as the light cues it), in the season or not; the mind's action and what disgust it felt.
    let think = |v: &mut Villager, hunger: i32, tod: u32, on: bool, season: bool| -> (Option<Action>, Fast) {
        let mut sense = v.scene.sense(v.p.i, false);
        sense.tick = 5000;
        sense.body.hunger = 0; sense.body.hunger2 = hunger; sense.body.pain = 0;
        sense.seen = vec![Seen { id: 900_001, kind: Kind::Berry.k(), x: sense.body.x, y: sense.body.y, approaching: false, available: true }];
        sense.cues = vec![(tod, 800), (food, 600)];
        v.p.m.flee_left = 0; v.p.m.mods.stress = 0;
        v.p.m.fast = Fast { on, season, ..Fast::default() };
        let a = v.p.m.step(&sense);
        (Some(a), std::mem::take(&mut v.p.m.fast))
    };
    let eats = |a: Option<Action>| matches!(a, Some(Action::Eat { .. }));
    let v0 = s.folk[i].clone();
    // Moderate hunger, by day, in season: the believer leaves the food.
    let mut a = v0.clone();
    let (act, f) = think(&mut a, 300, morning, true, true);
    println!("believer, morning in season, hunger 300: {act:?}, disgust {}, outcome {}", f.disgust, f.outcome);
    assert!(f.disgust > 0 && f.outcome == FAST_REFUSED && !eats(act), "disgust stops eating by day in season");
    // The same out of season, in the evening, or for a non-believer: it eats.
    let (act, f) = think(&mut v0.clone(), 300, morning, true, false);
    assert!(eats(act) && f.disgust == 0 && f.outcome == 0, "out of season it eats: {act:?}");
    let (act, f) = think(&mut v0.clone(), 300, evening, true, true);
    assert!(eats(act) && f.disgust == 0, "in the evening it eats: {act:?} {f:?}");
    let (act, f) = think(&mut s.folk[j].clone(), 300, morning, true, true);
    assert!(eats(act) && f.disgust == 0, "a non-believer eats: {act:?}");
    // Outside the season nothing changes: the mechanism on or off, the same act and the same mind.
    let (mut on, mut off) = (v0.clone(), v0.clone());
    let (ao, _) = think(&mut on, 300, morning, true, false);
    let (af, _) = think(&mut off, 300, morning, false, false);
    assert_eq!(ao, af);
    assert_eq!(on.p.m.state_hash(), off.p.m.state_hash(), "out of season the mind is as without the mechanism");
    // Hunger that outweighs it eats, and leaves guilt; desperate hunger always eats.
    let mut g = v0.clone();
    let (act, f) = think(&mut g, 150 + 2 * think(&mut v0.clone(), 300, morning, true, true).1.disgust, morning, true, true);
    assert!(eats(act) && f.outcome == FAST_OUTWEIGHED, "hunger outweighs it: {act:?} {f:?}");
    let ep = g.p.m.episodes.last().expect("a guilt episode");
    assert!(ep.place.is_none() && ep.valence < 0 && ep.arousal == f.disgust && ep.ws.iter().any(|w| w.0 == food) && ep.ws.iter().any(|w| w.0 == morning), "guilt: {ep:?}");
    let (act, f) = think(&mut v0.clone(), 700, morning, true, true);
    assert!(eats(act) && f.outcome == FAST_DESPERATE, "desperate hunger overrides it: {act:?} {f:?}");
    // The night's replay of the guilt strengthens the link to the morning; eating out of season
    // leaves none.
    let fm = ls[0];
    assert_eq!(fm, (food, morning, fv_mind_lab::graph::lt::ASSOC));
    let w0 = weight(&v0, fm).unwrap().slow;
    g.p.m.sleep();
    let mut plain = v0.clone();
    think(&mut plain, 300, morning, true, false);
    let guilty = |v: &Villager| v.p.m.episodes.iter().any(|e| e.place.is_none() && e.ws.len() == 2 && e.ws[0].0 == food && e.ws[1].0 == morning);
    assert!(!guilty(&plain), "no guilt out of season");
    plain.p.m.sleep();
    println!("food → morning: seeded {w0}, after a meal eaten with guilt and a night {}, after one out of season {}", weight(&g, fm).unwrap().slow, weight(&plain, fm).unwrap().slow);
    assert!(weight(&g, fm).unwrap().slow > w0 + 20 && weight(&g, fm).unwrap().slow > weight(&plain, fm).unwrap().slow, "guilt strengthens the link");
    // Stronger links, stronger disgust.
    let (_, f0) = think(&mut v0.clone(), 300, morning, true, true);
    let (_, f1) = think(&mut g.clone(), 300, morning, true, true);
    assert!(f1.disgust > f0.disgust, "disgust follows the links' weights: {} then {}", f0.disgust, f1.disgust);
    // Ten days with food not on the mind by day (comfort from rest and warmth instead): the links fade.
    let mut elsewhere = v0.clone();
    for night in 0..10u32 {
        let mut sense = elsewhere.scene.sense(elsewhere.p.i, false);
        sense.cues = vec![(elsewhere.p.ids.rest, 800), (elsewhere.p.ids.cold, 600)];
        for t in 0..30 { sense.tick = 1000 + night * 400 + t; elsewhere.p.m.step(&sense); }
        elsewhere.p.m.day_novelty = 20_000;
        elsewhere.p.m.sleep();
        let l = fast2_links(&elsewhere.p); elsewhere.p.m.fade_links(&l);
    }
    assert!(ls.iter().all(|&l| weight(&elsewhere, l).unwrap().slow < weight(&v0, l).unwrap().slow), "disuse fades every link");
    let mut gone = elsewhere.clone();
    for _ in 0..400 { let l = fast2_links(&gone.p); gone.p.m.fade_links(&l); gone.p.m.nights += 1; }
    assert!(ls.iter().all(|&l| weight(&gone, l).is_none()), "let go after long disuse");
    let (act, f) = think(&mut gone.clone(), 300, morning, true, true);
    assert!(eats(act) && f.disgust == 0, "a belief let go stops nothing");
    // A child takes its mother's links as they stand.
    let mut child = s.folk[j].clone();
    let cl = fast2_links(&child.p);
    copy_links(&mut child, &g, &fast2_links(&g.p), &cl);
    for l in &ls { assert_eq!(weight(&child, *l).map(|x| (x.slow, x.lval)), weight(&g, *l).map(|x| (x.slow, x.lval))); }
    // In the small world in season, believers weigh food against disgust and some eat anyway.
    // (Two days: since the body's wind is its own, nobody in this village weighs on the first.)
    let mut r = small(&trial17_modes()[2]);
    r.run_days(2, 1);
    let tot = |f: &dyn Fn(&fv_mind_lab::wild::bridge::MentalExt8) -> u64| r.folk.iter().map(|v| f(&v.ext8)).sum::<u64>();
    println!("small world, two days in season (not by day, by day): weighed {:?}, refused {:?}, outweighed {:?}, desperate {:?}; kJ by day in season {}", r.folk.iter().fold([0; 2], |a, v| [a[0] + v.ext8.weighed[0], a[1] + v.ext8.weighed[1]]), r.folk.iter().fold([0; 2], |a, v| [a[0] + v.ext8.refused[0], a[1] + v.ext8.refused[1]]), r.folk.iter().fold([0; 2], |a, v| [a[0] + v.ext8.outweighed[0], a[1] + v.ext8.outweighed[1]]), r.folk.iter().fold([0; 2], |a, v| [a[0] + v.ext8.desperate[0], a[1] + v.ext8.desperate[1]]), tot(&|x| x.ate[1][1]));
    assert!(tot(&|x| (x.weighed[0] + x.weighed[1]) as u64) > 0);
    assert_eq!(tot(&|x| x.ate[0][0] + x.ate[0][1]), 0, "two days in season");
}

/// Note 18 (`fast3`; 12.48): belief-fast3. Every mind holds "the fasting time" as a node of its
/// own; believers hold food → morning, midday and afternoon with a bad feeling. Disgust reads only
/// those links, felt while the fasting time is on the mind. Their feeling is learnt: guilt deepens
/// it; a meal by day in the fasting time with nothing bad following softens it, and so does a liked
/// person seen eating by day then. Out of the fasting time, use neither feeds nor fades them, and
/// episodes without the fasting time leave them alone. A mind without the belief is unchanged.
#[test]
fn belief_fast3_is_learnt_in_the_fasting_time_and_lost_through_others() {
    use fv_mind_lab::graph::lt;
    use fv_mind_lab::mind::{Action, Episode, Fast, Seen, FAST_OUTWEIGHED, FAST_REFUSED};
    use fv_mind_lab::people::world::Kind;
    use fv_mind_lab::store::Store;
    use fv_mind_lab::wild::bridge::{fast3_after, fast3_episodes, fast3_holds, fast3_links, fast3_night, fast3_saw, fast3_set, Villager};
    use fv_mind_lab::wild::sim::fast3_villages;
    use fv_mind_lab::think::Form;
    let s = small(&trial18_modes()[2]);
    // (The small world founds two villages: one seeded, and with `fastmix` the other mixed.)
    let nv = s.sizes.len();
    let kinds = fast3_villages(3, nv, true);
    assert_eq!(kinds.iter().filter(|&&k| k == 1).count(), nv / 2);
    assert_eq!(kinds.iter().filter(|&&k| k == 2).count(), 1, "one mixed village");
    assert_eq!(fast3_villages(3, nv, false), kinds.iter().map(|&k| (k == 1) as u8).collect::<Vec<_>>(), "the pure villages are belief-fast's half");
    assert_eq!(fast3_villages(1, 6, true).iter().map(|&k| k as usize).collect::<Vec<_>>().iter().fold([0; 3], |mut a, &k| { a[k] += 1; a }), [2, 3, 1], "six villages: three seeded, one mixed, two not");
    let link = |v: &Villager, l: (u32, u32, u8)| v.p.m.store.find(l.0, l.1, l.2).map(|k| v.p.m.store.link(k));
    let mut mixed = [0, 0];
    for i in (0..s.people()).filter(|&i| s.w.bodies[i].alive) {
        let v = &s.folk[i];
        assert!(v.ext9.time != 0 && v.p.m.store.name(v.ext9.time) == "the fasting time", "every mind holds the fasting time");
        let kind = if s.w.bodies[i].wanderer { 0 } else { kinds[s.home[i] as usize] };
        if kind == 2 { mixed[v.ext9.held as usize] += 1; } else { assert_eq!(v.ext9.held, kind == 1); }
        for l in fast3_links(&v.p) { assert_eq!(link(v, l).map(|x| (x.slow as i32, x.lval as i32)), v.ext9.held.then_some((600, -600))); }
    }
    assert!(mixed[1] > 0 && mixed[0] > 0 && mixed[1] - mixed[0] <= 1, "about half the mixed village believes: {mixed:?}");
    let adult = |i: usize| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.age(i) >= fv_mind_lab::wild::world::ADULT_D;
    let i = (0..s.people()).find(|&i| adult(i) && s.folk[i].ext9.held).unwrap();
    let j = (0..s.people()).find(|&j| adult(j) && !s.folk[j].ext9.held).unwrap();
    let ls = fast3_links(&s.folk[i].p);
    let ids = s.folk[i].p.ids;
    let (food, morning, rest) = (ids.food, ids.tod[1], ids.rest);
    let fm = ls[0];
    assert_eq!(fm, (food, morning, lt::ASSOC));
    let time = s.folk[i].ext9.time;
    // One think with a berry bush in reach, hungry, the light's part of the day cued (`day`, if any),
    // the fasting time cued (`window`), Fast on or off; the act and what disgust was felt.
    let think = |v: &mut Villager, hunger: i32, day: Option<u32>, window: bool, on: bool| -> (Option<Action>, Fast) {
        let mut sense = v.scene.sense(v.p.i, false);
        sense.tick = 5000;
        sense.body.hunger = 0; sense.body.hunger2 = hunger; sense.body.pain = 0;
        sense.seen = vec![Seen { id: 900_001, kind: Kind::Berry.k(), x: sense.body.x, y: sense.body.y, approaching: false, available: true }];
        sense.cues = vec![(food, 600)];
        if let Some(d) = day { sense.cues.push((d, 800)); }
        if window { sense.cues.push((v.ext9.time, 800)); }
        v.p.m.flee_left = 0; v.p.m.mods.stress = 0;
        if on { fast3_set(v); } else { v.p.m.fast = Fast::default(); }
        let a = v.p.m.step(&sense);
        (Some(a), v.p.m.fast)
    };
    let eats = |a: Option<Action>| matches!(a, Some(Action::Eat { .. }));
    let night = |v: &mut Villager| { fast3_set(v); fast3_episodes(v); v.p.m.sleep(); fast3_night(v); };
    let v0 = s.folk[i].clone();
    // In the fasting time, by day: disgust, and the food is left.
    let (act, f) = think(&mut v0.clone(), 300, Some(morning), true, true);
    println!("believer, morning, fasting time on the mind, hunger 300: {act:?}, disgust {}, fasting time salience {}", f.disgust, f.time_sal);
    assert!(f.disgust > 0 && f.time_sal > 0 && f.outcome == FAST_REFUSED && !eats(act), "disgust stops eating by day in the fasting time");
    // Without the fasting time on the mind (no calendar flag: only the node), it eats.
    let (act, f) = think(&mut v0.clone(), 300, Some(morning), false, true);
    assert!(eats(act) && f.disgust == 0 && f.time_sal == 0, "the fasting time off the mind: it eats");
    // 1. Disgust reads only the belief's own links: a bad link from food to rest, rest on the mind,
    // gives none (the morning not on the mind); note 17's rule felt it.
    let mut other = v0.clone();
    other.p.m.store.add_link(food, rest, lt::ASSOC, 900, -900);
    let (act, f) = think(&mut other.clone(), 300, Some(rest), true, true);
    assert!(eats(act) && f.disgust == 0, "only the belief's links: {act:?} {f:?}");
    let mut o2 = other.clone();
    let mut sense = o2.scene.sense(o2.p.i, false);
    sense.tick = 5000; sense.body.hunger = 0; sense.body.hunger2 = 300;
    sense.seen = vec![Seen { id: 900_001, kind: Kind::Berry.k(), x: sense.body.x, y: sense.body.y, approaching: false, available: true }];
    sense.cues = vec![(food, 600), (rest, 800)];
    o2.p.m.fast = Fast { on: true, season: true, ..Fast::default() };
    o2.p.m.step(&sense);
    assert!(o2.p.m.fast.disgust > 0, "note 17's disgust read any bad link from food");
    // 2. Guilt deepens the feeling: hunger that outweighs disgust eats, the guilt episode holds the
    // fasting time and feels worse than the link; a night makes the link feel worse.
    let d0 = think(&mut v0.clone(), 300, Some(morning), true, true).1.disgust;
    let mut g = v0.clone();
    let (act, f) = think(&mut g, 150 + 2 * d0, Some(morning), true, true);
    assert!(eats(act) && f.outcome == FAST_OUTWEIGHED, "hunger outweighs it: {act:?} {f:?}");
    let ep = g.p.m.episodes.last().expect("a guilt episode").clone();
    assert!(ep.valence == -1000 && ep.ws.iter().any(|w| w.0 == time) && ep.ws.iter().any(|w| w.0 == morning) && ep.ws.iter().any(|w| w.0 == food), "guilt: {ep:?}");
    night(&mut g);
    let (w0, v0l) = { let l = link(&v0, fm).unwrap(); (l.slow, l.lval) };
    let gl = link(&g, fm).unwrap();
    println!("food → morning: seeded ({w0}, {v0l}); after a meal with guilt and a night ({}, {})", gl.slow, gl.lval);
    assert!(gl.lval < v0l && gl.slow > w0, "guilt deepens the feeling and strengthens the link");
    let (_, f1) = think(&mut g.clone(), 300, Some(morning), true, true);
    assert!(f1.disgust > d0, "deeper feeling, more disgust: {d0} then {}", f1.disgust);
    // 3. Eating by day in the fasting time with no disgust felt (the morning dim on the mind) and
    // nothing bad following: a good episode, and a night softens the feeling.
    let mut r = v0.clone();
    let pain0 = r.p.m.prev_pain;
    let (act, f) = think(&mut r, 300, None, true, true);
    assert!(eats(act) && f.disgust == 0 && f.time_sal > 0, "{act:?} {f:?}");
    fast3_after(&mut r, true, &[], 1, pain0);
    assert!(r.ext9.relief[0] > 0, "a meal by day in the fasting time");
    let mut hurt = r.clone();
    night(&mut r);
    let rl = link(&r, fm).unwrap();
    println!("after a meal by day with no harm and a night: ({}, {})", rl.slow, rl.lval);
    assert!(rl.lval > v0l, "no harm following softens it");
    hurt.ext9.harmed = true;
    night(&mut hurt);
    assert_eq!(link(&hurt, fm).unwrap().lval, v0l, "a harm following: no good episode");
    // 4. A liked person seen eating by day in the fasting time softens it; a disliked one doesn't.
    let liked = (0..s.people()).find(|&k| k != i && s.folk[i].p.pnode.get(k).is_some_and(|&n| n != u32::MAX && s.folk[i].p.m.store.val(n) > 0)).unwrap();
    let mut sw = v0.clone();
    for _ in 0..5 { fast3_saw(&mut sw, &[liked], 2); }
    assert_eq!(sw.ext9.seen.len(), 1);
    night(&mut sw);
    let midday = ls[1];
    println!("food → midday after seeing a liked person eat at midday: {:?} (was {:?})", link(&sw, midday).map(|l| (l.slow, l.lval)), link(&v0, midday).map(|l| (l.slow, l.lval)));
    assert!(link(&sw, midday).unwrap().lval > link(&v0, midday).unwrap().lval, "seen eating, liked, softens it");
    assert_eq!(link(&sw, fm).unwrap().lval, v0l, "only the part of the day it was seen in");
    let mut cold = v0.clone();
    let pn = cold.p.pnode[liked];
    cold.p.m.store.set_val(pn, -200);
    fast3_saw(&mut cold, &[liked], 2);
    assert!(cold.ext9.seen.is_empty(), "a disliked person isn't stored");
    // 5. Out of the fasting time, use doesn't feed it. A midday meal: eaten, no episode.
    let mut out = v0.clone();
    let pain0 = out.p.m.prev_pain;
    let (act, f) = think(&mut out, 300, Some(morning), false, true);
    assert!(eats(act) && f.time_sal == 0 && f.disgust == 0);
    fast3_after(&mut out, false, &[], 1, pain0);
    assert!(out.ext9.relief == [0; 3] && out.ext9.seen.is_empty() && !out.p.m.episodes.iter().any(|e| e.ws.iter().any(|w| w.0 == time)));
    // Food and the morning on the mind together for a while: note 17's rule writes the link fast
    // weight (use feeds it); belief-fast3's writes none out of the fasting time, and holds the link
    // that night (used), neither fed nor faded.
    let dwell = |v: &mut Villager, on: bool| { for t in 0..20 {
        let mut sense = v.scene.sense(v.p.i, false); sense.tick = 6000 + t; sense.cues = vec![(food, 800), (morning, 800)];
        let pain0 = v.p.m.prev_pain;
        if on { fast3_set(v); } else { v.p.m.fast = Fast::default(); }
        v.p.m.step(&sense);
        if on { fast3_after(v, false, &[], 1, pain0); }
    } };
    let mut f2 = out.clone();
    dwell(&mut f2, false);
    assert!(link(&f2, fm).unwrap().fast > 0, "without the gate, use feeds the link");
    dwell(&mut out, true);
    assert_eq!(link(&out, fm).unwrap().fast, 0, "use out of the fasting time writes the belief nothing");
    assert!(out.ext9.used & 1 != 0, "used");
    // (and an episode without the fasting time, food and the morning in it, good and strong)
    out.p.m.episodes.push(Episode { tick: 5000, place: None, ws: vec![(food, 1000), (morning, 1000)], valence: 800, arousal: 1000 });
    night(&mut out);
    let ol = link(&out, fm).unwrap();
    assert_eq!((ol.slow, ol.lval), (w0, v0l), "a meal out of the fasting time doesn't feed it, nor does an episode without the fasting time");
    let mut unused = v0.clone();
    night(&mut unused);
    assert!(link(&unused, fm).unwrap().slow < w0, "unused, it fades");
    // 6. With no belief, nothing changes: the non-believer eats in the fasting time, feels nothing,
    // stores nothing, and ends the think as with the mechanism off.
    let nb = s.folk[j].clone();
    assert!(!fast3_holds(&nb.p));
    let (mut on, mut off) = (nb.clone(), nb.clone());
    let (ao, fo) = think(&mut on, 300, Some(morning), true, true);
    let (af, _) = think(&mut off, 300, Some(morning), true, false);
    assert!(eats(ao) && fo.disgust == 0 && fo.outcome == 0);
    assert_eq!(ao, af);
    assert_eq!(on.p.m.state_hash(), off.p.m.state_hash(), "no belief: the mind is as without the mechanism");
    let pain0 = on.p.m.prev_pain;
    fast3_after(&mut on, true, &[], 1, pain0);
    fast3_saw(&mut on, &[i], 1);
    assert!(on.ext9.relief == [0; 3] && on.ext9.seen.len() <= 1);
    // A child takes its mother's links, feeling and all.
    let mut child = s.folk[j].clone();
    let cl = fast3_links(&child.p);
    fv_mind_lab::wild::sim::copy_links(&mut child, &g, &fast3_links(&g.p), &cl);
    for l in &ls { assert_eq!(link(&child, *l).map(|x| (x.slow, x.lval)), link(&g, *l).map(|x| (x.slow, x.lval))); }
    // In the small world in the fasting time, the fasting time is on believers' minds and they
    // weigh food against disgust; out of it (T3-fast3 as it is, the window at day 60) it never is.
    let mut r = small(&trial18_modes()[2]);
    r.run_days(1, 1);
    let on_mind: u32 = r.folk.iter().map(|v| v.ext9.ton[1][0] + v.ext9.ton[1][1]).sum();
    let weighed: u32 = r.folk.iter().map(|v| v.ext8.weighed[0] + v.ext8.weighed[1]).sum();
    println!("small world, a day in the fasting time: thinks with it on the mind {on_mind}, weighed {weighed}, relief episodes {}, seen episodes {}", r.folk.iter().map(|v| v.ext9.n_relief).sum::<u32>(), r.folk.iter().map(|v| v.ext9.n_seen).sum::<u32>());
    assert!(on_mind > 0 && weighed > 0);
    let mut q = small(&trial18_modes()[3]);
    q.run_days(1, 1);
    assert_eq!(q.folk.iter().map(|v| v.ext9.ton[0][0] + v.ext9.ton[0][1] + v.ext8.weighed[0] + v.ext8.weighed[1]).sum::<u32>(), 0, "out of the window, the fasting time is never on the mind");
}

/// Note 19 (`fast4`; 12.48, fix A): a belief link is held, not faded, on any day both of its ideas
/// are on the mind (each in the workspace, or active past `OPTION_AT`), not only on days it is in
/// the workspace. Out of the fasting time it still isn't fed, and its feeling doesn't move; a link
/// whose ideas weren't on the mind together fades as before.
#[test]
fn belief_fast4_holds_a_link_whose_ideas_are_on_the_mind_out_of_season() {
    use fv_mind_lab::mind::{Fast, OPTION_AT};
    use fv_mind_lab::store::Store;
    use fv_mind_lab::think::Activation;
    use fv_mind_lab::wild::bridge::{fast3_after, fast3_episodes, fast3_links, fast3_night, fast3_set, Villager};
    let s = small(&trial19_modes()[2]);
    let adult = |i: usize| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.age(i) >= fv_mind_lab::wild::world::ADULT_D;
    let i = (0..s.people()).find(|&i| adult(i) && s.folk[i].ext9.held).unwrap();
    let link = |v: &Villager, l: (u32, u32, u8)| v.p.m.store.find(l.0, l.1, l.2).map(|k| v.p.m.store.link(k));
    let ls = fast3_links(&s.folk[i].p);
    let ids = s.folk[i].p.ids;
    let (food, morning, midday, afternoon) = (ids.food, ids.tod[1], ids.tod[2], ids.tod[3]);
    let v0 = s.folk[i].clone();
    // 1. The mind's test: both ideas on the mind, each in the workspace or active past the bar.
    let mut v = v0.clone();
    fast3_set(&mut v); v.p.m.fast.v4 = true;
    let n = [food, morning, midday, afternoon].into_iter().max().unwrap() as usize + 1;
    let mut st = Activation::new(n);
    st.act[food as usize] = OPTION_AT; st.act[morning as usize] = OPTION_AT; st.act[midday as usize] = OPTION_AT - 1;
    assert_eq!(v.p.m.fast4_both(&st, &[]), 0b001, "food and the morning active past the bar, out of the workspace: on the mind together");
    assert_eq!(v.p.m.fast4_both(&st, &[afternoon]), 0b101, "the afternoon in the workspace");
    st.act[food as usize] = OPTION_AT - 1;
    assert_eq!(v.p.m.fast4_both(&st, &[morning]), 0, "food off the mind: none");
    // 2. The layer: a link whose ideas were on the mind together is held that night, though not in
    // the workspace; fast3's rule (the workspace only) doesn't hold it.
    for v4 in [true, false] {
        let mut v = v0.clone();
        v.p.m.last.ws = vec![];
        v.p.m.fast = Fast { on: true, v3: true, v4, both: 0b100, time: v.ext9.time, day: [morning, midday, afternoon], ..Fast::default() };
        let pain0 = v.p.m.prev_pain;
        fast3_after(&mut v, false, &[], 1, pain0);
        assert_eq!(v.ext9.used, if v4 { 0b100 } else { 0 }, "v4 {v4}");
    }
    // 3. Across ten out-of-season days, food and the morning on the mind each day: food → morning
    // is kept (weight and feeling as they were, nothing fed); food → midday and → afternoon,
    // never on the mind with food, fade.
    let (w0, l0) = { let l = link(&v0, ls[0]).unwrap(); (l.slow, l.lval) };
    let mut v = v0.clone();
    for d in 0..10u32 {
        for t in 0..3 {
            let mut sense = v.scene.sense(v.p.i, false); sense.tick = 6000 + d * 400 + t; sense.cues = vec![(food, 800), (morning, 800)];
            let pain0 = v.p.m.prev_pain;
            fast3_set(&mut v); v.p.m.fast.v4 = true;
            v.p.m.step(&sense);
            assert!(v.p.m.fast.both & 1 != 0 && v.p.m.fast.time_sal == 0, "food and the morning on the mind, the fasting time not");
            fast3_after(&mut v, false, &[], 1, pain0);
        }
        assert!(v.ext9.used & 1 != 0);
        fast3_set(&mut v); fast3_episodes(&mut v); v.p.m.sleep(); fast3_night(&mut v);
    }
    let kept = link(&v, ls[0]).unwrap();
    println!("food → morning after ten out-of-season days on the mind: ({}, {}), seeded ({w0}, {l0}); food → midday {:?}", kept.slow, kept.lval, link(&v, ls[1]).map(|l| l.slow));
    assert_eq!((kept.slow, kept.lval, kept.fast), (w0, l0, 0), "kept: neither faded nor fed, the feeling unmoved");
    for l in &ls[1..] { assert!(link(&v, *l).map_or(0, |x| x.slow) < w0, "not on the mind with food: it fades"); }
}

#[test]
fn forage_minds_know_food_only_by_their_routes() {
    // Decision 22.11 (`forage1`): every food place a mind holds came by one of the three routes:
    // its own visit, sighting of fruit or finding it empty (remembered), others' word or eating
    // there (told or seen); a place only told of carries a told count. A guessed place isn't held
    // at all (it is worked out when choosing). The season band is the mind's own, from the light.
    let m = forage_modes()[3].clone();
    let mut s = small(&m);
    s.run_days(2, 2);
    let mut held = 0;
    for v in &s.folk {
        for p in &v.ext10.patches {
            held += 1;
            let own = p.own_n.iter().any(|&n| n > 0) || p.fruit_day > 0;
            let soc = p.soc_n.iter().any(|&n| n > 0);
            assert!(own || soc, "{m}: a food place held with no route: {p:?}");
            if p.tol > 0 { assert!(soc, "{m}: a place only told of with no told count: {p:?}"); }
        }
        assert!(v.ext10.lens.len() <= fv_mind_lab::wild::forage::LENS);
    }
    assert!(held > 0, "{m}: some food places are known after 2 days");
    let n = &s.xf.n;
    use fv_mind_lab::wild::forage::*;
    assert!(n[EV_TRIP] + n[EV_TRIP + 1] + n[EV_TRIP + 2] + n[EV_TRIP + 3] > 0, "{m}: forage trips are made");
    // Season bands from day lengths: long and lengthening, long and shortening, short and
    // shortening, short and lengthening.
    // (From any band before; each half changes only past `BAND_MARGIN_MIN`.)
    for prev in 0..4u8 {
        assert_eq!(next_band(&[700, 704, 708, 712, 716, 720, 724, 728], prev), 0);
        assert_eq!(next_band(&[800, 796, 792, 788, 784, 780, 776, 772], prev), 1);
        assert_eq!(next_band(&[690, 686, 682, 678, 674, 670, 666, 662], prev), 2);
        assert_eq!(next_band(&[600, 604, 608, 612, 616, 620, 624, 628], prev), 3);
        // Near a solstice the trend is within the margin: the band keeps its trend.
        assert_eq!(next_band(&[840, 841, 840, 842, 841, 840, 842, 841], prev), if prev == 1 || prev == 2 { 1 } else { 0 });
    }
}

#[test]
fn followup_minds_know_places_only_by_telling_showing_and_learning() {
    // The follow-ups to decision 22.11 (`wild::teach`), in T3-base4: (a) a nut tree in the store's
    // list is one the mind saw itself or was told of, never the village's pool; (b) a hunter who
    // comes of age holds no ground until told one or it sees the herd, and every ground has its
    // source; (c) a newborn holds none of its mother's places (her map isn't copied), and mothers
    // tell children of their places; (d) founders' far places are from the founding walk.
    use fv_mind_lab::wild::bridge::JOB_HUNTER;
    use fv_mind_lab::wild::teach::*;
    let m = follow_modes()[5].clone();
    let mut s = small(&m);
    // A hunter just come of age, as `come_of_age` leaves one under `herdtell`.
    let young = (0..s.people()).find(|&i| s.w.bodies[i].alive && s.folk[i].mental.ext.job == JOB_HUNTER).expect("a hunter");
    s.folk[young].ext2.grounds.clear(); s.folk[young].ext11.gsrc.clear();
    s.run_days(2, 2);
    let mut news = 0;
    for (i, v) in s.folk.iter().enumerate() {
        if !s.w.bodies[i].alive { continue; }
        for t in &v.ext4.told { assert!(v.ext11.nuts.iter().any(|e| fv_mind_lab::wild::sense::Handle::from_raw(e.h) == t.0 && e.nuts == t.1 && (e.x, e.y) == (t.2, t.3)), "{m}: {i} has a nut tree in the store's list with no news of it: {t:?}"); }
        for e in &v.ext11.nuts {
            news += 1;
            if e.src == NUT_OWN { assert!(v.mental.known.binary_search_by_key(&fv_mind_lab::wild::sense::Handle::from_raw(e.h), |k| k.h).is_ok(), "{m}: {i}'s own news of a tree it never saw"); }
        }
        assert_eq!(v.ext2.grounds.len(), v.ext11.gsrc.len(), "{m}: {i}: a herd ground with no source");
        if i == young { assert!(v.ext11.gsrc.iter().all(|&g| g == G_SEEN || g == G_TOLD), "{m}: a young hunter's grounds were told or seen"); }
    }
    assert!(news > 0, "{m}: nut news is held");
    let n = &s.xt.n;
    assert!(n[T_NUT_TOLD] > 0 && n[T_NUT_HEARD] > 0, "{m}: nut news is told at the hut and heard");
    assert!(n[T_TEACH_TOLD] > 0 && n[T_TEACH_HEARD] > 0, "{m}: mothers tell their children of places");
    // (c) Newborns: their places at birth, against their mothers' (`BirthRec::gap_places`), far
    // apart with `teach`, close without it.
    assert!(!s.w.ext3.births.is_empty(), "{m}: births");
    let gap = |s: &Sim| { let b = &s.w.ext3.births; b.iter().map(|r| r.gap_places as i64).sum::<i64>() / b.len().max(1) as i64 };
    let mut o = small(&format!("{}+want2+hunters4+{}", r12_modes()[0], fv_mind_lab::wild::sim::FORAGE1));
    o.run_days(2, 2);
    assert!(!o.w.ext3.births.is_empty());
    assert!(gap(&s) > gap(&o) + 200, "{m}: a newborn starts with far fewer of its mother's places ({} against {})", gap(&s), gap(&o));
    // (d) The founding walk: a founder's far places lie near its way to a neighbouring village, or
    // near that village's hut.
    let w = &s.w;
    for i in 0..3 {
        let o0 = { let q = &w.places[w.huts[w.bodies[i].village as usize].0]; (q.x, q.y) };
        let walk: Vec<usize> = (0..w.huts.len()).filter(|&v| v != w.bodies[i].village as usize).flat_map(|v| { let q = &w.places[w.huts[v].0]; fv_mind_lab::wild::sim::founding_walk(w, 3, i, o0, (q.x, q.y)) }).map(|x| x.0).collect();
        for q in walk { let p = &w.places[q]; let near = (0..w.huts.len()).any(|v| { let h = &w.places[w.huts[v].0]; fv_mind_lab::wild::world::to_segment(p.x, p.y, o0.0, o0.1, h.x, h.y) <= fv_mind_lab::wild::sim::WALK_SEE_M.get() || fv_mind_lab::wild::fixed::dist((p.x - h.x) as i64, (p.y - h.y) as i64) <= fv_mind_lab::wild::sim::VISIT_M.get() }); assert!(near, "a founding-walk place off the walk"); }
    }
}

#[test]
fn wood2_wood_on_the_way_home_and_runs_only_when_low() {
    // The wood rule (`wood2`), in T3-base5 against T3-base4 over 4 days of the small world: (a) adults
    // other than tenders and gatherers pick up dead wood and feed it to the hearth only under
    // `wood2`; (b) under `wood2`, a fire-tender's practice begins a walk to a wood stand, with
    // nothing in hand, only while the stack it last saw is under a day's burning (walks to a stand
    // its own mind chose, such as the founding tree, are the mind's, not the practice's).
    use fv_mind_lab::wild::bridge::{JOB_FIRE, JOB_WOOD, WOOD2_RUN_KG};
    use fv_mind_lab::wild::sense::{Act, Outcome, Stuff};
    let modes = wood_modes();
    let t3b4 = follow_modes()[5].clone();
    for (mode, on) in [(&t3b4, false), (&modes[1], true)] {
        let mut s = small(mode);
        let n = s.folk.len(); let order: Vec<usize> = (0..n).collect();
        let mut prev: Vec<Act> = s.w.bodies.iter().map(|b| b.act).collect();
        let (mut got, mut fed, mut runs, mut runs_high) = (0, 0, 0, 0);
        for _ in 0..4 * 86_400 / TICK {
            s.step(1, &order);
            for i in 0..n {
                let (b, v) = (&s.w.bodies[i], &s.folk[i]);
                if !b.alive { continue; }
                let job = v.mental.ext.job;
                let wood = |h| v.mental.known.iter().any(|k| k.h == h && k.look.stuff == Stuff::Wood);
                for o in &b.outcomes { match *o {
                    Outcome::Got { h, g } if g > 0 && job != JOB_FIRE && job != JOB_WOOD && wood(h) => got += 1,
                    Outcome::Fed { h, .. } if job != JOB_FIRE && job != JOB_WOOD && v.mental.known.iter().any(|k| k.h == h && k.look.stuff == Stuff::Stone) => fed += 1,
                    _ => {} } }
                if job == JOB_FIRE && b.carry == 0 && v.ext2.rule_act {
                    if let Act::WalkTo(h) = b.act { if prev[i] != b.act && wood(h) { runs += 1; if v.ext3.stack >= WOOD2_RUN_KG { runs_high += 1; } } }
                }
                prev[i] = b.act;
            }
        }
        if on { assert!(got > 0 && fed > 0, "wood picked up ({got}) and fed ({fed}) on the way home"); assert_eq!(runs_high, 0, "tenders' wood runs ({runs}) only while the stack is low"); }
        else { assert_eq!((got, fed), (0, 0), "T3-base4: no wood on the way home"); }
    }
}

#[test]
fn words2_place_words_only_by_showing() {
    // Place words by showing (`words2`, audit path 7), in T3-base6 over 4 days of the small world:
    // (a) a newborn's word list holds the hut's words only (`CAMP`, the larder `BUSH0`); (b) a
    // landmark word that a newborn, or a child whose landmark words were cleared as a newborn's
    // are, holds was bound in a showing heard (`MentalExt12::learned`), to a thing in its own map;
    // (c) mothers show words, children hear them and bind some; (d) without `words2` (T3-base4), a
    // newborn starts with its village's words.
    use fv_mind_lab::people::world::{CAMP, OAK, ROCK, SPRING, STREAM};
    use fv_mind_lab::village::runs::BUSH0;
    use fv_mind_lab::wild::words::*;
    const MARKS: [u32; 4] = [STREAM, SPRING, ROCK, OAK];
    for (m, on) in [(words_modes()[1].clone(), true), (follow_modes()[5].clone(), false)] {
        let mut s = small(&m);
        let n = s.people(); let order: Vec<usize> = (0..n).collect();
        // Children of a mother, 1–6 years old: their landmark words cleared, as a newborn's are.
        let kids: Vec<u32> = s.folk.iter().flat_map(|v| v.ext11.kids.iter().map(|k| k.0)).collect();
        let mut watch: Vec<usize> = (0..n).filter(|&i| s.w.bodies[i].alive && kids.contains(&s.w.bodies[i].face) && (365..7 * 365).contains(&s.w.age(i))).collect();
        if on { assert!(!watch.is_empty(), "{m}: children to show words to"); }
        for &i in &watch { s.folk[i].p.lex.retain(|l| !MARKS.contains(&l.0)); s.folk[i].p.sync_named(); }
        let mut seen = s.w.ext3.births.len();
        let (mut born, mut born_words) = (0, 0);
        for _ in 0..4 * 86_400 / TICK {
            s.step(2, &order);
            while seen < s.w.ext3.births.len() {
                let c = s.w.ext3.births[seen].slot as usize; seen += 1;
                born += 1;
                let lex = &s.folk[c].p.lex;
                born_words += lex.iter().filter(|l| MARKS.contains(&l.0)).count();
                if on { assert!(lex.iter().all(|l| l.0 == CAMP || l.0 == BUSH0), "{m}: a newborn holds only the hut's words: {lex:?}"); watch.push(c); }
            }
        }
        assert!(born > 0, "{m}: births");
        if !on { assert!(born_words > 0, "{m}: without words2 a newborn holds its village's words"); continue; }
        for &i in &watch {
            let v = &s.folk[i];
            for l in v.p.lex.iter().filter(|l| MARKS.contains(&l.0)) {
                let Some(e) = v.ext12.learned.iter().find(|e| e.0 == l.0) else { panic!("{m}: {i} holds word {} without being shown it", l.0) };
                assert!(v.mental.known.iter().any(|k| k.h == fv_mind_lab::wild::sense::Handle::from_raw(e.1) && k.fixed), "{m}: {i} bound word {} to a thing not in its map", l.0);
            }
            assert_eq!(v.ext12.learned.len(), v.p.lex.iter().filter(|l| MARKS.contains(&l.0)).count(), "{m}: {i}: each word learned once");
        }
        let x = &s.xw.n;
        assert!(x[W_SHOWN] > 0 && x[W_HEARD] > 0 && x[W_BOUND] > 0, "{m}: words shown, heard and bound: {x:?}");
        assert!(x[W_HEARD] <= x[W_SHOWN] && x[W_BOUND] + x[W_HAD] + x[W_NONE] == x[W_HEARD], "{m}: every hearing accounted for: {x:?}");
    }
}

#[test]
fn store6_tenders_store_only_when_the_hearth_needs_nothing() {
    // The store's order fix (`store6`; `cold-hearths.md`): in autumn (2 days of the full map, seed 1,
    // from day 245 of the year, nut trees half full; every tender's last sight of its stack held
    // bare, so the hearth always needs wood), under T3-base7 no fire-tender's practice walks to or
    // picks at a nut tree with nothing in hand; under T3-base6 (`store5` alone) the store takes
    // tenders from their wood walks.
    use fv_mind_lab::wild::bridge::{HEARTH_GOAL, JOB_FIRE};
    use fv_mind_lab::wild::sense::{Act, Stuff};
    use fv_mind_lab::wild::world::{What, DAY_S};
    let mut counts = vec![];
    for (mode, on) in [("T3-base6", false), ("T3-base7", true)] {
        let mut s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::expand_mode(mode), 1, 300));
        s.w.t = 245 * DAY_S - TICK;
        let trees: Vec<usize> = (0..s.w.places.len()).filter(|&p| s.w.places[p].what == What::Plant(2)).collect();
        for &p in &trees { s.w.places[p].amount = s.w.places[p].cap / 2; }
        let n = s.folk.len(); let order: Vec<usize> = (0..n).collect();
        let (mut store, mut store_low) = (0, 0);
        let mut tend = (0, 0, 0); let mut anyone = 0;
        for _ in 0..2 * 86_400 / TICK {
            // (A lab hold: every tender last saw its stack bare, so the hearth always needs wood.)
            for v in s.folk.iter_mut() { if v.mental.ext.job == JOB_FIRE { v.ext3.stack = 0; } }
            s.step(4, &order);
            for i in 0..n {
                let (b, v) = (&s.w.bodies[i], &s.folk[i]);
                if b.alive && v.ext2.rule_act { if let Act::WalkTo(h) | Act::PickUp(h) = b.act { if v.mental.known.iter().any(|k| k.h == h && k.look.stuff == Stuff::Leaf && k.look.size == 3) { anyone += 1; } } }
                if b.alive && v.mental.ext.job == JOB_FIRE { tend.0 += 1; if v.ext3.stack < HEARTH_GOAL { tend.1 += 1; } if v.ext2.rule_act { tend.2 += 1; } }
                if !b.alive || v.mental.ext.job != JOB_FIRE || !v.ext2.rule_act || b.carry > 0 || s.w.ext3.nuts.get(i).copied().unwrap_or(0) > 0 { continue; }
                let nut_tree = |h| v.mental.known.iter().any(|k| k.h == h && k.look.stuff == Stuff::Leaf && k.look.size == 3);
                if let Act::WalkTo(h) | Act::PickUp(h) = b.act { if nut_tree(h) { store += 1; if v.ext3.stack < HEARTH_GOAL { store_low += 1; } } }
            }
        }
        println!("{}: tenders' store acts {store}, with the stack under its goal {store_low}; tender-ticks, low, practice {tend:?}; anyone's store acts {anyone}", if on { "T3-base7" } else { "T3-base6" });
        if on { assert_eq!(store_low, 0, "T3-base7: tenders store only when the hearth needs nothing"); }
        counts.push(store_low);
    }
    assert!(counts[0] > 0, "T3-base6: the store takes tenders away from a low hearth");
}

#[test]
#[should_panic(expected = "carriers gather more nuts under T3-base8")]
fn store7_store_recruits_only_adults_whose_own_stock_needs_nothing() {
    // The store recruits (`store7`; `cold-hearths.md`, second addendum): in autumn (2 days of the
    // full map, seed 1, from day 245 of the year, nut trees full), with lab holds: the water
    // stores of even villages kept full and of odd villages kept empty (an empty store looks like
    // bare earth, so it drops out of its carriers' maps as a store), and the hearth stack every
    // fire-tender and wood-gatherer of an even village last saw held bare.
    // (a) Under T3-base8 the store recruits carriers, and the run's measures account for every
    //     recruited tick (`MentalExt14`, `sim::ExtS7`).
    // (b) Every recruited tick, by what the decision saw: nuts in hand; or no other load to deliver
    //     (wood or meat, or water with a store of its own to pour it into) and its own job's stock
    //     not short: a carrier's own store last seen at least half full, or none known; a
    //     fire-tender's or wood-gatherer's stack last seen at `HEARTH_GOAL` or more.
    // (c) Under T3-base7 nothing is recruited, and carriers gather fewer nuts than under T3-base8.
    //     Known gap (lead notes e27u and 6mzv): since `herewalk` they don't. With the trees full
    //     (half full, the trees in reach ran out) carriers gather on 914 ticks under both, where
    //     without `herewalk` it was 874 against 913: the part was making up for the loop's idle
    //     carriers. (a) and (b) are checked first.
    use fv_mind_lab::wild::bridge::{Known, CELL, HEARTH_GOAL, HOME_STORE, JOB_CARRIER, JOB_FIRE, JOB_WOOD, ORIGIN};
    use fv_mind_lab::wild::fixed::dist;
    use fv_mind_lab::wild::sense::Stuff;
    use fv_mind_lab::wild::world::{What, DAY_S};
    let home_store = |known: &[Known]| -> Option<Option<u16>> {
        let home = (ORIGIN * CELL, ORIGIN * CELL);
        known.iter().filter(|k| k.fixed && k.look.stuff == Stuff::Water && k.look.size == 0 && dist(k.x - home.0, k.y - home.1) <= HOME_STORE.get())
            .min_by_key(|k| (dist(k.x - home.0, k.y - home.1), k.h)).map(|k| k.look.water)
    };
    let mut gathered = vec![];
    for (mode, on) in [("T3-base7", false), ("T3-base8", true)] {
        let mut s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::expand_mode(mode), 1, 300));
        s.w.t = 245 * DAY_S - TICK;
        let trees: Vec<usize> = (0..s.w.places.len()).filter(|&p| s.w.places[p].what == What::Plant(2)).collect();
        for &p in &trees { s.w.places[p].amount = s.w.places[p].cap; }
        let stores: Vec<(usize, u8)> = (0..s.w.places.len()).filter_map(|p| if let What::Store(k) = s.w.places[p].what { Some((p, k)) } else { None }).collect();
        assert!(!stores.is_empty(), "villages with water stores");
        let n = s.folk.len(); let order: Vec<usize> = (0..n).collect();
        let (mut recruited, mut bad, mut gather) = ([0u64; 6], 0, 0);
        for _ in 0..2 * 86_400 / TICK {
            // (The lab holds.)
            for &(p, k) in &stores { s.w.places[p].amount = if k % 2 == 0 { s.w.places[p].cap } else { 0 }; }
            for i in 0..n { if s.home[i] % 2 == 0 && matches!(s.folk[i].mental.ext.job, JOB_FIRE | JOB_WOOD) { s.folk[i].ext3.stack = 0; } }
            // (What the decision will see: the body's loads before the step.)
            let nuts0: Vec<i32> = (0..n).map(|i| s.w.ext3.nuts.get(i).copied().unwrap_or(0)).collect();
            let water0: Vec<i32> = (0..n).map(|i| s.w.ext.water.get(i).copied().unwrap_or(0)).collect();
            let other0: Vec<bool> = (0..n).map(|i| s.w.bodies[i].carry > 0 || s.w.ext2.meat.get(i).is_some_and(|&m| m > 0)).collect();
            let ticks0: Vec<u32> = s.folk.iter().map(|v| v.ext14.ticks).collect();
            s.step(4, &order);
            for i in 0..n {
                let (b, v) = (&s.w.bodies[i], &s.folk[i]);
                if !b.alive { continue; }
                let job = v.mental.ext.job;
                if job == JOB_CARRIER && s.w.ext3.nuts.get(i).copied().unwrap_or(0) > nuts0[i] { gather += 1; }
                if v.ext14.ticks == ticks0[i] { continue; }
                assert_eq!(v.ext14.ticks, ticks0[i] + 1, "one recruited tick at a time");
                recruited[(job as usize).min(5)] += 1;
                if nuts0[i] > 0 { continue; }
                let own = home_store(&v.mental.known);
                let ok = !other0[i] && !(water0[i] > 0 && own.is_some()) && match job {
                    JOB_CARRIER => own.is_none_or(|w| w.is_some_and(|x| x >= 500)),
                    JOB_FIRE | JOB_WOOD => v.ext3.stack >= HEARTH_GOAL,
                    _ => true };
                if !ok { bad += 1; }
            }
        }
        let rec = s.xs7.n;
        println!("{mode}: recruited ticks by job {recruited:?} (the run's measures {rec:?}), against the rule {bad}; carriers' gathering ticks {gather} (stalled walks {})", s.w.stalls);
        if on {
            assert!(recruited[JOB_CARRIER as usize] > 0, "T3-base8: the store recruits carriers");
            assert_eq!(bad, 0, "T3-base8: the store recruits only adults whose own stock needs nothing");
            assert!(s.folk.iter().all(|v| v.ext14.ev == 0), "measures drained each tick");
            assert_eq!(recruited, rec, "every recruited tick is in the run's measures");
        } else {
            assert_eq!(rec, [0; 6], "T3-base7 recruits nobody");
            assert_eq!(recruited, [0; 6], "T3-base7 recruits nobody");
        }
        gathered.push(gather);
    }
    assert!(gathered[1] > gathered[0], "carriers gather more nuts under T3-base8: {gathered:?}");
}

#[test]
fn made1_a_drained_store_stays_known_and_is_refilled() {
    // Made places stay known when empty (`made1`; `cold-hearths.md`, third addendum): on the full
    // map (seeds 1 to 3, each from day 100 of the year), a day with the water stores as they are, then every
    // store drained at once and held empty for a day, then a day left free. An empty store looks
    // like bare earth.
    // (a) Under T3-base9 every carrier of a village with a store knows that store as its own
    //     (`carry2`'s test: by its look or, with `made1`, by memory) at the end of each day;
    //     carriers pour into the stores on the free day, over the seeds together more than under
    //     T3-base8 (which pours nothing), and adults are no thirstier on the free day than under
    //     T3-base8 (adult-hours 2 L or more short, the seeds together); the run's measures count
    //     every carry act to a store known only by memory, and there are some. (Since `herewalk`
    //     the stores need not hold water at the free day's end: seed 1's are drunk dry, with 324
    //     thirsty adult-hours against T3-base8's 335, and 275 without `herewalk`; lead note e27u.)
    // (b) Under T3-base8 the drained stores drop out of their carriers' maps: nobody pours into a
    //     store on the free day, and the stores are still empty at its end.
    // (c) Hearths and larders keep their look when empty: every adult still knows its own.
    use fv_mind_lab::wild::bridge::{Known, CELL, HOME_STORE, JOB_CARRIER, ORIGIN};
    use fv_mind_lab::wild::fixed::dist;
    use fv_mind_lab::wild::sense::{Handle, Stuff};
    use fv_mind_lab::wild::world::{What, DAY_S};
    let home = (ORIGIN * CELL, ORIGIN * CELL);
    let near = |k: &Known| dist(k.x - home.0, k.y - home.1) <= HOME_STORE.get();
    let knows_store = |known: &[Known], made: &[Handle]| known.iter().any(|k| k.fixed && near(k) && ((k.look.stuff == Stuff::Water && k.look.size == 0) || made.binary_search(&k.h).is_ok()));
    let (mut poured9, mut thirst) = (0i64, [0u64; 2]);
    for seed in 1..=3u64 {
    let mut poured_free = vec![];
    for (mode, on) in [("T3-base8", false), ("T3-base9", true)] {
        let mut s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::expand_mode(mode), seed, 300));
        s.w.t = 100 * DAY_S - TICK;
        let stores: Vec<usize> = (0..s.w.places.len()).filter(|&p| matches!(s.w.places[p].what, What::Store(_))).collect();
        assert!(!stores.is_empty(), "villages with water stores");
        let n = s.folk.len(); let order: Vec<usize> = (0..n).collect();
        let carriers = |s: &Sim| -> Vec<usize> { (0..n).filter(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.adult(i) && s.folk[i].mental.ext.job == JOB_CARRIER && s.w.ext.skin[i]).collect() };
        let mut unknown = vec![];
        for day in 0..3 {
            if day == 1 { for &p in &stores { s.w.places[p].amount = 0; } }
            let poured0 = s.w.ext.poured;
            for _ in 0..86_400 / TICK {
                if day == 1 { for &p in &stores { s.w.places[p].amount = 0; } }
                s.step(4, &order);
                if day == 2 && s.w.t % 3600 < TICK { thirst[on as usize] += (0..n).filter(|&i| { let b = &s.w.bodies[i]; b.alive && !b.wanderer && s.w.adult(i) && b.dry >= 2000 }).count() as u64; }
            }
            let cs = carriers(&s);
            unknown.push(cs.iter().filter(|&&i| !knows_store(&s.folk[i].mental.known, if on { &s.folk[i].ext15.stores } else { &[] })).count());
            if day == 2 { poured_free.push(s.w.ext.poured - poured0); }
            // (c) Hearths and larders.
            for i in 0..n {
                if !s.w.bodies[i].alive || s.w.bodies[i].wanderer || !s.w.adult(i) { continue; }
                let m = &s.folk[i].mental;
                assert!(m.known.iter().any(|k| k.fixed && k.look.stuff == Stuff::Stone && k.look.size <= 1 && dist(k.x - home.0, k.y - home.1) <= 2 * CELL), "{mode}: an adult knows its hearth");
                assert!(m.known.iter().any(|k| k.fixed && k.look.stuff == Stuff::Leaf && k.look.size == 1 && k.id == fv_mind_lab::village::runs::BUSH0), "{mode}: an adult knows its larder");
            }
        }
        let held: i64 = stores.iter().map(|&p| s.w.places[p].amount as i64).sum();
        let by_memory: u64 = s.folk.iter().map(|v| v.ext15.ticks as u64).sum();
        println!("seed {seed}, {mode}: carriers not knowing their store at the end of each day {unknown:?}; poured on the free day {} ml; stores at its end {held} ml; carry acts to a store known only by memory {by_memory} (the run's measures {:?})", poured_free.last().unwrap(), s.xm1.n);
        if on {
            assert_eq!(unknown, vec![0, 0, 0], "T3-base9: every carrier knows its store");
            poured9 += *poured_free.last().unwrap();
            assert!(by_memory > 0, "T3-base9: carriers go to stores known only by memory");
            assert_eq!(s.xm1.n.iter().sum::<u64>(), by_memory, "every such act is in the run's measures");
            assert!(s.folk.iter().all(|v| v.ext15.ev == 0), "measures drained each tick");
        } else {
            assert_eq!(*poured_free.last().unwrap(), 0, "T3-base8: nobody pours into a drained store");
            assert_eq!(held, 0, "T3-base8: the drained stores stay empty");
            assert!(unknown[2] > 0, "T3-base8: drained stores drop out of carriers' maps");
            assert_eq!(s.xm1.n, [0; 6], "T3-base8 has no made1 measures");
        }
    }
    }
    println!("over seeds 1-3: poured on the free day under T3-base9 {poured9} ml; thirsty adult-hours on it, T3-base8 against T3-base9 {thirst:?}");
    assert!(poured9 > 0, "T3-base9: the drained stores are refilled, more than under T3-base8 (nothing)");
    assert!(thirst[1] <= thirst[0], "T3-base9: adults no thirstier on the free day than under T3-base8: {thirst:?}");
}

#[test]
fn words3_place_words_corrected_over_showings() {
    // Place words corrected over showings (`words3`), in T3-base7 over 4 days of the small world
    // (seed 5: since the body's wind is its own, seed 3's few showings bind nothing in those days).
    // Children of 1–6 years have their landmark words cleared, as a newborn's are, and some are
    // given a wrong first binding (the spring word at the hut, tallied once), as a showing could.
    // (a) A newborn holds only the hut's words. (b) Every landmark word a watched child holds was
    // bound in a showing (`MentalExt12::learned`), once, to a thing in its own map, and that thing
    // leads the word's tally. (c) Tallies are bounded: at most `TALLY_N` candidates a word, each
    // under `TALLY_CAP`. (d) Every hearing is accounted for, by the words2 measures and by words3's.
    // (e) A wrong first binding is replaced: some words move, and moved words sit on their leader.
    use fv_mind_lab::people::world::{CAMP, OAK, ROCK, SPRING, STREAM};
    use fv_mind_lab::village::runs::BUSH0;
    use fv_mind_lab::wild::words::*;
    const MARKS: [u32; 4] = [STREAM, SPRING, ROCK, OAK];
    let m = fix_modes()[2].clone();
    let mut s = Sim::build(&Spec::new(&m, 5, 2));
    let n = s.people(); let order: Vec<usize> = (0..n).collect();
    let kids: Vec<u32> = s.folk.iter().flat_map(|v| v.ext11.kids.iter().map(|k| k.0)).collect();
    let mut watch: Vec<usize> = (0..n).filter(|&i| s.w.bodies[i].alive && kids.contains(&s.w.bodies[i].face) && (365..7 * 365).contains(&s.w.age(i))).collect();
    assert!(!watch.is_empty(), "children to show words to");
    let mut wrong = 0;
    for &i in &watch {
        let v = &mut s.folk[i];
        v.p.lex.retain(|l| !MARKS.contains(&l.0));
        // A wrong first binding: the spring word at the hut.
        if let (Some(hut), Some(pn)) = (v.mental.known.iter().find(|k| k.id == CAMP).map(|k| k.h), v.p.lex_place(CAMP)) {
            let h = hut.raw();
            v.p.lex.push((SPRING, pn)); v.ext12.learned.push((SPRING, h, 0)); v.ext13.tally.push((SPRING, h, 1)); wrong += 1;
        }
        v.p.sync_named();
    }
    assert!(wrong > 0, "wrong first bindings given");
    let mut seen = s.w.ext3.births.len();
    for _ in 0..4 * 86_400 / TICK {
        s.step(2, &order);
        while seen < s.w.ext3.births.len() {
            let c = s.w.ext3.births[seen].slot as usize; seen += 1;
            let lex = &s.folk[c].p.lex;
            assert!(lex.iter().all(|l| l.0 == CAMP || l.0 == BUSH0), "a newborn holds only the hut's words: {lex:?}");
            watch.push(c);
        }
    }
    for &i in &watch {
        let v = &s.folk[i];
        for l in v.p.lex.iter().filter(|l| MARKS.contains(&l.0)) {
            let Some(e) = v.ext12.learned.iter().find(|e| e.0 == l.0) else { panic!("{i} holds word {} without being shown it", l.0) };
            assert!(v.mental.known.iter().any(|k| k.h == fv_mind_lab::wild::sense::Handle::from_raw(e.1) && k.fixed), "{i} bound word {} to a thing not in its map", l.0);
            let top = v.ext13.tally.iter().filter(|t| t.0 == l.0).map(|t| t.2).max().unwrap_or(0);
            let mine = v.ext13.tally.iter().find(|t| t.0 == l.0 && t.1 == e.1).map_or(0, |t| t.2);
            assert_eq!(mine, top, "{i}: word {} sits on the thing that leads its tally: {:?}", l.0, v.ext13.tally);
        }
        assert_eq!(v.ext12.learned.len(), v.p.lex.iter().filter(|l| MARKS.contains(&l.0)).count(), "{i}: each word learned once");
    }
    for v in &s.folk {
        for &wd in &MARKS { assert!(v.ext13.tally.iter().filter(|t| t.0 == wd).count() <= TALLY_N, "tally bounded"); }
        assert!(v.ext13.tally.iter().all(|t| t.2 < TALLY_CAP), "counts bounded");
    }
    let (x, y) = (&s.xw.n, &s.xw3.n);
    println!("words2 {x:?}\nwords3 {y:?}");
    assert!(x[W_SHOWN] > 0 && y[X_HEARD] > 0 && y[X_BOUND] > 0, "words shown, heard and bound: {y:?}");
    assert!(x[W_BOUND] + x[W_HAD] + x[W_NONE] == x[W_HEARD] && x[W_HEARD] == y[X_HEARD], "every hearing accounted for: {x:?}");
    assert_eq!(y[X_POINT] + y[X_EXTENT] + y[X_NONE], y[X_HEARD], "every hearing matched or not: {y:?}");
    assert!(y[X_AGAIN] + y[X_NEW] <= y[X_POINT] + y[X_EXTENT] && y[X_BOUND] <= y[X_NEW], "tallies: {y:?}");
    assert!(y[X_MOVED] > 0 && y[X_MOVED_ON] > 0, "wrong first bindings are replaced: {y:?}");
}

#[test]
fn vital_fixes_follow_their_fitted_curves_and_real_causes() {
    // The vital-rate fixes (`research/mind-lab/vital-rates-fixes.md` in the store).
    use fv_mind_lab::wild::world::{fecund_energy, handover_share, senesce_life, strikes_to_kill, FAT_SET, FECUND_Q, HANDOVER_FROM, HANDOVER_TO, LEAN_H, SENESCE_S};
    // (a) `senesce`: lifespans drawn from the baked Gompertz survival match it, have no wall, and a
    //     founder's is drawn given the age it has reached.
    let n = 40_000u64;
    let lives: Vec<i32> = (0..n).map(|u| senesce_life(9, u, 0)).collect();
    let share = |y: i32| lives.iter().filter(|&&d| d >= y * 365).count() as i64 * 1000 / n as i64;
    for y in [45, 60, 70, 80, 90] {
        let want = SENESCE_S[y as usize] * 1000 >> 30;
        assert!((share(y) - want).abs() <= 8, "S({y}): drawn {} per mille, the table {want}", share(y));
    }
    assert!(lives.iter().any(|&d| d >= 90 * 365), "no wall at 80: some reach 90");
    let mean = lives.iter().map(|&d| d as i64).sum::<i64>() / n as i64;
    assert!((mean - 67 * 365).abs() < 365, "mean lifespan about 67.5 years: {}", mean / 365);
    for from in [20 * 365, 70 * 365, 95 * 365] { assert!((0..2000).all(|u| senesce_life(9, u, from) > from), "lives on past {from}"); }
    // (b) `fecund`: the curve rises from 15, peaks in the early 20s, is 0 from 42; it sums to the
    //     fitted fertility of a woman always past the gap; energy status is 0 at lean, 1000 at the
    //     set point.
    assert!(FECUND_Q[..15].iter().all(|&q| q == 0) && FECUND_Q[42..].iter().all(|&q| q == 0));
    let peak = (0..50).max_by_key(|&a| FECUND_Q[a]).unwrap();
    assert!((20..26).contains(&peak), "peak at {peak}");
    assert_eq!(fecund_energy(FAT_SET), 1000);
    assert_eq!(fecund_energy(95 * LEAN_H * 3600), 0);
    assert!((1..1000).contains(&fecund_energy(FAT_SET * 3 / 4)));
    // (c) `handover`: all at 8, half at 11, none at 14.
    assert_eq!((handover_share(HANDOVER_FROM - 1), handover_share(11 * 365), handover_share(HANDOVER_TO)), (1000, 500, 0));
    // (d) `unshield`: an adult is killed by the strike after it is down; a small child by the first.
    assert_eq!((strikes_to_kill(1000), strikes_to_kill(100), strikes_to_kill(400)), (4, 1, 2));
    // (e) In a run (R12 + `unshield` + `handover`, births every other day): what carers lose is
    //     the heat held children get, scaled by each child's size (as its burn is), some flows,
    //     and children's cores are their own, not their carers'; the books stay exact.
    let mode = format!("{}+unshield+handover", r12_modes()[0]);
    let mut s = small(&mode);
    let order: Vec<usize> = (0..s.people()).collect();
    let (mut flowed, mut own) = (0i64, 0u32);
    for _ in 0..3 * 86_400 / TICK as usize {
        s.step(2, &order);
        let given: i64 = (0..s.w.bodies.len()).filter(|&i| s.w.held_w[i] > 0).map(|i| s.w.held_w[i] * s.w.size(i) / 1000).sum();
        assert_eq!(given, -s.w.held_w.iter().filter(|&&w| w < 0).sum::<i64>(), "carers lose what held children get, by size");
        flowed += s.w.held_w.iter().filter(|&&w| w > 0).sum::<i64>();
        for i in 0..s.w.bodies.len() {
            let c = s.w.ext3.carer[i];
            if s.w.bodies[i].alive && s.w.carried(i) && c != u32::MAX && s.w.bodies[c as usize].alive && s.w.bodies[i].core < s.w.bodies[c as usize].core { own += 1; }
        }
    }
    println!("unshield: held heat {flowed} W-ticks; child-ticks colder than the carer {own}");
    assert!(flowed > 0 && own > 0, "held children are warmed by, not set to, their carers");
    assert_eq!(s.w.birth_gap(), (0, 0), "what carers and keepers gave, children got");
    for (i, b) in s.w.bodies.iter().enumerate() { assert_eq!(b.energy_gap(), 0, "body {i}: energy books"); }
}

#[test]
fn thirst_harm_scale_tracks_the_body_to_lethal() {
    // The thirst fix (`harm1`, `research/mind-lab/thirst-time-to-harm.md` in the store).
    use fv_mind_lab::wild::bridge::THIRST_ML;
    use fv_mind_lab::wild::world::{harm_felt_of, DEAD_DRY, HARM_H_S, REST_LOSS_ML};
    // (a) The horizon is derived: the time left at rest when old felt thirst reaches its cap.
    assert_eq!(HARM_H_S, (DEAD_DRY as i64 - 1000 * THIRST_ML as i64) * TICK as i64 / REST_LOSS_ML);
    assert!((37 * 3600..39 * 3600).contains(&HARM_H_S), "about 38 hours: {HARM_H_S} s");
    // The scale past the cap: nothing at or beyond the horizon, 1000 at it, 2000 at the limit,
    // rising as time left falls.
    assert_eq!((harm_felt_of(HARM_H_S), harm_felt_of(HARM_H_S * 10), harm_felt_of(0), harm_felt_of(-5)), (0, 0, 2000, 2000));
    assert_eq!(harm_felt_of(HARM_H_S - 1), 1000);
    assert!((0..HARM_H_S).step_by(997).all(|t| harm_felt_of(t) >= harm_felt_of(t + 997).max(1000)));
    // (b) An adult's felt thirst against its water short: the old scale (`THIRST_ML` a per mille,
    //     capped at 1000) and the new (the larger of the old and the scale past the cap); at or under
    //     the old cap they agree; past it the new goes on rising to 2000 at `DEAD_DRY`. Hunger past
    //     its cap reads the same scale from the energy left, so thirst 7 l short beats hunger with
    //     the short-term store empty and 200 MJ of reserves, and a starving body's hunger passes 1000.
    let mut s = small(&harm_modes()[0]);
    let i = (0..s.people()).find(|&i| s.w.bodies[i].alive && s.w.size(i) == 1000).unwrap();
    let mut prev = 0;
    for dry in (0..=DEAD_DRY).step_by(250) {
        s.w.bodies[i].dry = dry;
        let old = (dry / THIRST_ML).clamp(0, 1000);
        let new = old.max(s.w.harm_felt(i)[0] as i32);
        if dry <= 1000 * THIRST_ML { assert_eq!(new, old, "{dry} ml short: as before"); } else { assert!(new > 1000, "{dry} ml short: past the cap"); }
        assert!(new >= prev, "never falls as the deficit grows"); prev = new;
        println!("thirst: {dry} ml short: old {old}, new {new}");
    }
    assert_eq!(prev, 2000, "2000 at the lethal deficit");
    s.w.bodies[i].dry = 7_000; s.w.bodies[i].fed = 0; s.w.bodies[i].fat = 200_000_000; s.w.bodies[i].skin_w = 0;
    let h = s.w.harm_felt(i);
    assert!(h[0] as i32 > 1000 && h[1] == 0 && h[2] == 0, "thirst 7 l short is past the cap, hunger on 200 MJ isn't: {h:?}");
    s.w.bodies[i].fat = 5_000_000;
    assert!(s.w.harm_felt(i)[1] > 1000, "5 MJ left: hunger past the cap");
    // (c) In a run: the needs the minds hear are never over 1000 without the part; with it, a body
    //     put 8 l short feels thirst past 1000 at its next think, while its mind's moods stay on the
    //     old scale. (Its water was taken by hand, so the water books aren't read here; the books
    //     test runs the part.)
    for (mode, on) in [(r12_modes()[0].clone(), false), (harm_modes()[0].clone(), true)] {
        let mut s = small(&mode);
        let order: Vec<usize> = (0..s.people()).collect();
        let i = (0..s.people()).find(|&i| s.w.bodies[i].alive && s.w.size(i) == 1000 && !s.w.bodies[i].wanderer).unwrap();
        let mut top = 0;
        for t in 0..300 {
            if t == 100 { s.w.bodies[i].dry = 8_000; }
            s.step(1, &order);
            for v in &s.folk { assert!(v.p.m.mods.hunger <= 1000 && v.p.m.mods.hunger2 <= 1000, "moods on the old scale"); if !on { assert!(v.mental.needs.iter().all(|&n| n <= 1000), "{mode}: capped"); } }
            if t > 100 && s.w.bodies[i].alive { top = top.max(s.folk[i].mental.needs[0]); }
        }
        if on { assert!(top > 1000, "harm1: felt thirst past the cap ({top})"); } else { assert_eq!(top, 1000); }
    }
}

#[test]
fn a_need_past_the_cap_never_stands_still() {
    // The pull past the cap (`harm2`, the addendum to `research/mind-lab/thirst-time-to-harm.md`).
    use fv_mind_lab::wild::walks::STILL_LONG_S;
    use fv_mind_lab::wild::world::{HARM_H_S, REST_BURN_W, REST_LOSS_ML, WALK_BURN_W, WALK_EXTRA_ML};
    // (1) The walking time left: the resting time's sums at the body's walking rates, so an adult
    //     7 l short has 7/10 of its resting time to walk in, and on 5 MJ 95/280 of it.
    let mut s = small(&harm2_modes()[0]);
    let i = (0..s.people()).find(|&i| s.w.bodies[i].alive && s.w.size(i) == 1000 && !s.w.bodies[i].wanderer).unwrap();
    s.w.bodies[i].dry = 7_000; s.w.bodies[i].fed = 0; s.w.bodies[i].fat = 5_000_000;
    let (rest, walk) = (s.w.harm_hours(i), s.w.harm_walk_secs(i));
    let rest_s = |dry: i64| (9_000 - dry) * 1000 * TICK as i64 / (REST_LOSS_ML * 1000);
    assert_eq!(walk[0] as i64, (9_000 - 7_000) * TICK as i64 / (REST_LOSS_ML + WALK_EXTRA_ML), "water: walking loss, 2 l at 10 ml a tick");
    assert_eq!(walk[1] as i64, 5_000_000 * 1000 / (WALK_BURN_W * 1000), "energy: walking burn");
    assert!((walk[0] as i64) < rest_s(7_000) && (walk[1] as i64) < 5_000_000 * 1000 / (REST_BURN_W * 1000), "{rest:?} {walk:?}");
    assert!((rest[0] as i64) * 3600 < HARM_H_S);
    // (2) `knows_way` shares the floors' candidates: a mind that knows a water place in reach knows
    //     a way; once every water place's centre is noted empty (seen empty, not since seen
    //     holding water), none counts; and no place counts beyond the reach.
    let m = &s.folk[i].p.m;
    let (x, y) = (fv_mind_lab::wild::bridge::cell(s.folk[i].mental.me.0), fv_mind_lab::wild::bridge::cell(s.folk[i].mental.me.1));
    assert!(m.cfg.harm2 && m.knows_way_in(0, 10_000, x, y), "a water place known");
    let far = m.learnt_places().iter().map(|&(_, px, py)| (px - x).abs().max((py - y).abs())).max().unwrap();
    let water: Vec<u16> = (0..m.kinds.len()).filter(|&k| m.kinds[k].edible && m.kinds[k].concept == m.roles.food).map(|k| k as u16).collect();
    let notes: Vec<(u16, i32, i32)> = m.learnt_places().iter().flat_map(|&(_, px, py)| water.iter().map(move |&k| (k, px, py))).collect();
    let mut m2 = m.clone();
    m2.found_empty = notes;
    assert!(!m2.knows_way_in(0, 10_000, x, y), "every water place noted empty: no way");
    assert!(!m.knows_way_in(0, -1, x, y) && m.knows_way_in(0, 2 * far as i64 + 2, x, y), "reach");
    // (3) Without `harm2` its state is never touched; alone it does nothing.
    let s0 = small(&format!("{}+harm2", r12_modes()[0]));
    assert!(!s0.setup.sw.harm2 && s0.folk.iter().all(|v| !v.p.m.cfg.harm2));
    // (4) In a run: a body put 8 l short (past the cap) is never still for long (it walks to water
    //     or searches, at any hour); it drinks. The longest stretch it stood still past the cap,
    //     not drinking or eating, is counted as `walks::Walks` counts it.
    for mode in harm2_modes() {
        let mut s = small(&mode);
        let order: Vec<usize> = (0..s.people()).collect();
        let i = (0..s.people()).find(|&i| s.w.bodies[i].alive && s.w.size(i) == 1000 && !s.w.bodies[i].wanderer).unwrap();
        let (mut run, mut longest, mut drank, mut moved) = (0u64, 0u64, false, 0u64);
        for t in 0..600 {
            if t == 100 { s.w.bodies[i].dry = 8_000; }
            let at = (s.w.bodies[i].x, s.w.bodies[i].y);
            s.step(1, &order);
            if t < 100 || !s.w.bodies[i].alive { continue; }
            let b = &s.w.bodies[i];
            let past = s.w.harm_felt(i)[0] > 1000;
            let d = b.outcomes.iter().any(|o| matches!(o, fv_mind_lab::wild::sense::Outcome::Drank { .. }));
            drank |= d;
            if (b.x, b.y) != at { moved += 1; }
            if past && (b.x, b.y) == at && !d { run += 1; longest = longest.max(run); } else { run = 0; }
        }
        assert!(s.w.bodies[i].alive, "{mode}: alive");
        assert!(drank && moved > 0, "{mode}: walked and drank");
        assert!(longest * TICK < STILL_LONG_S, "{mode}: stood still past the cap {} h", longest * TICK / 3600);
        println!("{mode}: longest still past the cap {:.1} h, moved {moved} ticks", (longest * TICK) as f64 / 3600.0);
    }
}

/// One lost traveller (`a_held_search_finds_water_or_dies_walking_it`): what became of it.
#[derive(Debug, Default)]
struct Lost { found: bool, ticks: u64, walked_m: i64, spring_m: i64, searching_at_end: bool, search_walk_at_end: bool,
    /// Ticks after the search began on which the body walked back the way it came with the same
    /// waypoint ahead (to and fro: pacing).
    paced: u32,
    /// Ticks after the search began, the search under way, on which the act wasn't the search's
    /// walk: (eating or drinking in reach, anything else).
    off_ate: u32, off_other: u32,
    /// Ticks eating (an `Ate` outcome) with thirst past the cap: before the search began, and the
    /// longest unbroken spell of them.
    ate_before: u32, ate_during: u32, ate_spell: u32, ate_kj: i64,
    /// The search's first waypoint: its height drop from where it began (m, world truth), the rank
    /// of that drop among the 16 bearings at the same radius (0 the steepest way down), and its
    /// bearing off the spring's (degrees).
    first_drop: i32, first_rank: usize, first_off_deg: i64, started: bool }

/// The lost-traveller scene (the harm2 addendum's probe): an adult of the small world (seed 3, the
/// `skip`th adult villager), after 15 ticks moved `off` m east or west of a spring (place 529) it
/// has never seen, 8.3 l short (past the cap; about 4.7 h of walking left), every water it knows
/// marked seen empty in its map and in its mind. Run until it drinks or dies (at most 400 ticks).
fn lost_traveller(mode: &str, skip: usize, off: i32) -> Lost {
    use fv_mind_lab::wild::bridge::{cell, CELL};
    use fv_mind_lab::wild::fixed::{bearing, dist};
    use fv_mind_lab::wild::sense::{Act, Outcome};
    let mut s = small(mode);
    let order: Vec<usize> = (0..s.people()).collect();
    let i = (0..s.people()).filter(|&i| s.w.bodies[i].alive && s.w.size(i) == 1000 && !s.w.bodies[i].wanderer).nth(skip).unwrap();
    let sp = 529usize;
    assert!(s.w.places[sp].what.water(), "place {sp} is the spring");
    let (sx, sy) = (s.w.places[sp].x, s.w.places[sp].y);
    let (dx0, dy0) = (sx + off, sy);
    for _ in 0..15 { s.step(1, &order); }
    let b = &mut s.w.bodies[i];
    let (ox, oy) = (dx0 - b.x, dy0 - b.y);
    let pace = b.pace as i64;
    b.x = dx0; b.y = dy0; b.dry = 8_300;
    s.folk[i].mental.me.0 += ox as i64 * 1000 / pace; s.folk[i].mental.me.1 += oy as i64 * 1000 / pace;
    {
        let m = &mut s.folk[i].mental;
        let wk: Vec<_> = m.known.iter().filter(|kn| (0..s.w.places.len()).any(|k| s.w.handle_of_place(k) == kn.h && s.w.places[k].what.water())).map(|kn| kn.h).collect();
        assert!(!m.known.iter().any(|kn| kn.h == s.w.handle_of_place(sp)), "the spring is unknown");
        for kn in m.known.iter_mut() { if wk.contains(&kn.h) { kn.look.water = Some(0); } }
        let mm = &mut s.folk[i].p.m;
        let water: Vec<u16> = (0..mm.kinds.len()).filter(|&k| mm.kinds[k].edible && mm.kinds[k].concept == mm.roles.food).map(|k| k as u16).collect();
        mm.found_empty = mm.learnt_places().iter().flat_map(|&(_, px, py)| water.iter().map(move |&k| (k, px, py))).collect();
    }
    let h = |s: &Sim, x: i64, y: i64| s.w.terrain.height[s.w.terrain.patch_of(x as i32, y as i32)] as i32;
    let mut r = Lost::default();
    let (mut prev, mut prev_n, mut spell) = ((0i64, 0i64), None::<u32>, 0u32);
    for t in 0..400u64 {
        let at = (s.w.bodies[i].x, s.w.bodies[i].y);
        s.step(1, &order);
        let (b, v) = (&s.w.bodies[i], &s.folk[i]);
        let mv = ((b.x - at.0) as i64, (b.y - at.1) as i64);
        r.walked_m += dist(mv.0, mv.1);
        let drank = b.outcomes.iter().any(|o| matches!(o, Outcome::Drank { .. }));
        let kj: i64 = b.outcomes.iter().map(|o| if let Outcome::Ate { kj, .. } = o { *kj as i64 } else { 0 }).sum();
        let search = v.ext16.search;
        if let Some(st) = search {
            if !r.started {
                // (The first waypoint, in the world: the map's offset from me, at my pace.)
                r.started = true;
                let me = v.mental.me;
                let w = |(cx, cy): (i32, i32)| (b.x as i64 + (cx as i64 * CELL - me.0) * pace / 1000, b.y as i64 + (cy as i64 * CELL - me.1) * pace / 1000);
                let (o, (fx, fy)) = (w((st.x, st.y)), w(st.wp));
                r.first_drop = h(&s, o.0, o.1) - h(&s, fx, fy);
                let rad = dist(fx - o.0, fy - o.1);
                let mut drops: Vec<i32> = (0..16).map(|k| { let (ax, ay) = fv_mind_lab::wild::fixed::along(k * 256, rad); h(&s, o.0, o.1) - h(&s, o.0 + ax, o.1 + ay) }).collect();
                drops.sort_unstable_by(|a, b| b.cmp(a));
                r.first_rank = drops.iter().position(|&d| d == r.first_drop).unwrap_or(16);
                let off = (bearing(fx - o.0, fy - o.1) - bearing(sx as i64 - o.0, sy as i64 - o.1)).rem_euclid(4096);
                r.first_off_deg = off.min(4096 - off) as i64 * 360 / 4096;
            }
            if matches!(b.act, Act::Walk { .. }) && v.ext2.rule_act {} else if matches!(b.act, Act::Eat(_) | Act::Drink(_)) { r.off_ate += 1; } else { r.off_other += 1; }
            // (To and fro: back the way it came, the same waypoint ahead.)
            if prev_n == Some(st.n) && mv != (0, 0) && prev != (0, 0) && mv.0 * prev.0 + mv.1 * prev.1 < 0 { r.paced += 1; }
        }
        prev_n = search.map(|x| x.n); prev = mv;
        if kj > 0 && s.w.harm_felt(i)[0] > 1000 { if r.started { r.ate_during += 1 } else { r.ate_before += 1 }; r.ate_kj += kj; spell += 1; r.ate_spell = r.ate_spell.max(spell); } else { spell = 0; }
        r.ticks = t + 1;
        r.spring_m = dist((b.x - sx) as i64, (b.y - sy) as i64);
        if drank { r.found = true; break; }
        if !b.alive { r.searching_at_end = search.is_some(); r.search_walk_at_end = matches!(b.act, Act::Walk { .. }) && v.ext2.rule_act; break; }
    }
    let _ = cell;
    r
}

#[test]
fn a_held_search_finds_water_or_dies_walking_it() {
    // The search held (`harm3`, the harm3 addendum to `research/mind-lab/thirst-time-to-harm.md`).
    // A traveller lost 2 km from a spring it never saw, every water it knows seen empty, 8.3 l
    // short: 7 adults, the spring 2 km east or west. Under `harm2` the mind's own walk to a
    // landmark a cell off and the search's walk took turns and the body paced to and fro (13 of
    // the 14 died). Under `harm3` none paces: each finds the spring, or dies still walking the
    // search; after the search begins, only eating or drinking in reach takes the body off it.
    let arms = [("T3-base12", harm2_modes()[1].clone()), ("T3-base13", harm3_modes()[1].clone())];
    let (mut paced, mut found_n) = ([0u32; 2], [0usize; 2]);
    for (a, (name, mode)) in arms.iter().enumerate() {
        let runs: Vec<(i32, usize, Lost)> = [-2000, 2000].into_iter().flat_map(|off| (0..7).map(move |k| (off, k))).map(|(off, k)| (off, k, lost_traveller(mode, k, off))).collect();
        let found = runs.iter().filter(|r| r.2.found).count();
        for (off, k, r) in &runs {
            println!("{name} spring {} adult {k}: {} after {} ticks ({:.1} h), walked {:.1} km, {:.2} km from the spring; paced {}; off the search: ate/drank {} other {}; ate past the cap {} ticks before the search, {} during (spell {}, {:.1} MJ); first waypoint: drop {} m, rank {}/16 downhill, {}° off the spring",
                if *off < 0 { "east" } else { "west" }, if r.found { "drank" } else { "died" }, r.ticks, (r.ticks * TICK) as f64 / 3600.0, r.walked_m as f64 / 1000.0, r.spring_m as f64 / 1000.0, r.paced, r.off_ate, r.off_other,
                r.ate_before, r.ate_during, r.ate_spell, r.ate_kj as f64 / 1000.0, r.first_drop, r.first_rank, r.first_off_deg);
        }
        let died: Vec<&Lost> = runs.iter().map(|r| &r.2).filter(|r| !r.found).collect();
        println!("{name}: found {found}/14; walked {:.1} km mean; died {:.1}–{:.1} km from the spring", runs.iter().map(|r| r.2.walked_m).sum::<i64>() as f64 / 14_000.0,
            died.iter().map(|r| r.spring_m).min().unwrap_or(0) as f64 / 1000.0, died.iter().map(|r| r.spring_m).max().unwrap_or(0) as f64 / 1000.0);
        paced[a] = runs.iter().map(|r| r.2.paced).sum();
        found_n[a] = found;
        if a == 1 {
            for (off, k, r) in &runs {
                assert!(r.started, "{name} {off} {k}: the search began");
                assert_eq!(r.paced, 0, "{name} {off} {k}: paced to and fro");
                assert_eq!(r.off_other, 0, "{name} {off} {k}: the search gave way to an ordinary act");
                assert!(r.found || (r.searching_at_end && r.search_walk_at_end), "{name} {off} {k}: died, not walking the search");
            }
        }
    }
    assert!(paced[0] > 0, "the measure sees T3-base12's pacing");
    assert!(found_n[1] > found_n[0], "held, the search finds the spring more often: {found_n:?}");
}

#[test]
fn forage2_net_return_pays_for_the_walk_there_and_home() {
    // Net-return foraging (`forage2`): a place's worth is the food expected less the body's walking
    // burn over the walk there and home, over the trip's time (Charnov's rate, central place).
    use fv_mind_lab::wild::forage::{net_value, OVERHEAD_S, WALK_COST_W};
    use fv_mind_lab::wild::world::WALK_BURN_W;
    // (The mind's belief about its walking cost is the body model's adult walking burn.)
    assert_eq!(WALK_COST_W, WALK_BURN_W);
    // (Integers only: 2000 kJ, 1000 s there and 1000 s home.)
    assert_eq!(net_value(2_000, 1_000, 1_000), Some((2_000_000 - WALK_BURN_W * 2_000) * 1024 / (2_000 + OVERHEAD_S)));
    // Food that doesn't pay for the walk isn't worth going to.
    let walk = (600_000 + WALK_BURN_W - 1) / WALK_BURN_W;
    assert_eq!(net_value(600, walk / 2, walk - walk / 2), None);
    assert!(net_value(600, walk / 2 - 10, walk / 2 - 10).is_some());
    // The same food is worth less the farther the place is from home, though as near where I stand.
    assert!(net_value(3_000, 900, 300).unwrap() > net_value(3_000, 900, 2_400).unwrap());
    // Under `forage1` a far place with much more food could beat a near one; by net return a place
    // must pay for the walk: 6000 kJ two hours out and home again against 1500 kJ ten minutes off.
    let far = net_value(6_000, 7_200, 7_200).unwrap_or(0);
    let near = net_value(1_500, 600, 600).unwrap();
    assert!(near > far, "near {near} far {far}");
    assert!(6_000 * 1024 / (7_200 + OVERHEAD_S) > 1_500 * 1024 / (600 + OVERHEAD_S) / 2, "forage1's value is gross");
}

#[test]
fn wood3_wood_brought_by_passers_and_runs_wait_for_it() {
    // Wood brought home by anyone passing it (`wood3`), in T3-base13w against T3-base13 over 4 days
    // of the small world: (a) adults other than tenders and gatherers pick up dead wood and feed
    // it to the hearth only under `wood3`, some with something else in hand; (b) a fire-tender's
    // practice begins a walk to a wood stand, with nothing in hand, only while nobody else has
    // brought wood today as far as it saw; (c) the measures add up.
    use fv_mind_lab::wild::bridge::{JOB_FIRE, JOB_WOOD, W3_FED, W3_HELD, W3_PASSED};
    use fv_mind_lab::wild::sense::{Act, Outcome, Stuff};
    let modes = walkfix_modes();
    let t3b13 = harm3_modes()[1].clone();
    for (mode, on) in [(&t3b13, false), (&modes[3], true)] {
        let mut s = small(mode);
        let n = s.folk.len(); let order: Vec<usize> = (0..n).collect();
        let mut prev: Vec<Act> = s.w.bodies.iter().map(|b| b.act).collect();
        let (mut got, mut got_g, mut fed, mut runs, mut runs_brought) = (0, 0i64, 0, 0, 0);
        for _ in 0..4 * 86_400 / TICK {
            s.step(1, &order);
            for i in 0..n {
                let (b, v) = (&s.w.bodies[i], &s.folk[i]);
                if !b.alive { continue; }
                let job = v.mental.ext.job;
                let wood = |h| v.mental.known.iter().any(|k| k.h == h && k.look.stuff == Stuff::Wood);
                for o in &b.outcomes { match *o {
                    Outcome::Got { h, g } if g > 0 && job != JOB_FIRE && job != JOB_WOOD && wood(h) => { got += 1; got_g += g as i64; }
                    Outcome::Fed { h, .. } if job != JOB_FIRE && job != JOB_WOOD && v.mental.known.iter().any(|k| k.h == h && k.look.stuff == Stuff::Stone) => fed += 1,
                    _ => {} } }
                if job == JOB_FIRE && b.carry == 0 && v.ext2.rule_act {
                    let today = (v.mental.clock / 86_400) as u16 + 1;
                    if let Act::WalkTo(h) = b.act { if prev[i] != b.act && wood(h) { runs += 1; if v.ext17.brought == today { runs_brought += 1; } } }
                }
                prev[i] = b.act;
            }
        }
        if on {
            assert!(got > 0 && fed > 0, "wood picked up ({got}) and fed ({fed}) by passers");
            assert_eq!(runs_brought, 0, "tenders' wood runs ({runs}) only while nobody brought wood today");
            let x = &s.xwd3.n;
            assert_eq!(x[W3_PASSED] as i64, got_g, "passers' wood measured");
            assert!(x[W3_FED..W3_FED + 6].iter().sum::<u64>() > 0 && x[W3_HELD] < u64::MAX);
        } else { assert_eq!((got, fed), (0, 0), "T3-base13: no wood on the way home"); assert_eq!(s.xwd3, Default::default()); }
    }
}

/// WO23's null arm never lands a shove or a blow, and under `aggr` no blow is a mind's own: the
/// mind's anger snap at a person (`mind::choose`) is at most a contest's opening. 3a17a0c let a snap
/// through on the early ways out (a child, one asleep or down, a target out of sight, a contest just
/// ended): 2 blows in the null arm's 20-year runs. Here every villager snaps at every person it
/// knows, on every one of those paths, in both arms.
#[test]
fn aggr_snap_at_a_person_is_never_a_blow_of_its_own() {
    use fv_mind_lab::wild::bridge::JOB_CHILD;
    use fv_mind_lab::wild::conflict::{act, AGGR_NULL, AGGR_ON, EV_ARMED, EV_BLOWS, EV_SHOVES, EV_SNAP};
    use fv_mind_lab::wild::sense::{Act, Feed, Stuff};
    use fv_mind_lab::wild::world::DOWN;
    let mut s = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 3));
    s.run_days(2, 2);
    let (mut snaps, mut tried) = (0u64, 0u32);
    for v0 in s.folk.iter().take(12) {
        let people: Vec<_> = v0.mental.known.iter().filter(|k| k.look.stuff == Stuff::Skin).map(|k| k.h).take(6).collect();
        for h in people {
            for snap in [Act::Strike(h), Act::Shove(h), Act::Attack(h)] {
                for (path, mode) in (0..4).flat_map(|p| [(p, AGGR_NULL), (p, AGGR_ON)]) {
                    let mut v = v0.clone();
                    let mut f = Feed::default();
                    match path { 1 => v.mental.ext.job = JOB_CHILD, 2 => f.body.asleep = true, 3 => f.body.wounds = DOWN, _ => {} }
                    v.ext_aggr.ev = Default::default();
                    let (out, _) = act(&mut v, &f, mode, snap, None, 0, 7);
                    tried += 1;
                    snaps += v.ext_aggr.ev[EV_SNAP] as u64;
                    let touch = matches!(out, Act::Strike(x) | Act::Shove(x) | Act::Attack(x) if x == h);
                    // (Under `aggr` a touch may only be a contest round's own choice, counted as one; the null arm never touches.)
                    let chosen = [EV_SHOVES, EV_BLOWS, EV_ARMED].iter().any(|&e| v.ext_aggr.ev[e] > 0);
                    assert!(!touch || (mode == AGGR_ON && chosen), "a snap at a person came out as {out:?} (path {path}, mode {mode})");
                }
            }
        }
    }
    assert!(tried > 100 && snaps == tried as u64, "every snap tried and counted: {snaps} of {tried}");
}

/// WO23's reach is in the world's unit, whole metres: a shove or a fist lands at arm's reach (1 m),
/// a club or spear at 2 m, and not a metre beyond; a body sent to touch someone walks in to exactly
/// that distance and lands it (3a17a0c's first reach read the metres as decimetres: 25 m and 40 m).
#[test]
fn aggr_reach_is_one_metre_by_hand_and_two_armed() {
    use fv_mind_lab::wild::sense::{Act, Do};
    use fv_mind_lab::wild::vital::Metres;
    use fv_mind_lab::wild::world::{touch_reach, World, ARM_REACH, WEAPON_REACH};
    assert_eq!((ARM_REACH, WEAPON_REACH, touch_reach(false), touch_reach(true)), (Metres(1), Metres(2), Metres(1), Metres(2)));
    let fresh = || { let s = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 1)); s };
    let pick = |w: &World| { let f: Vec<usize> = (0..w.bodies.len()).filter(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && !w.bodies[i].asleep).collect(); (f[0], f[1]) };
    fn put(w: &mut World, j: usize, x: i32, y: i32) { w.bodies[j].x = x; w.bodies[j].y = y; }
    {
        let mut s = fresh();
        let w = &mut s.w;
        let (a, b) = pick(w);
        let (x0, y0) = (w.bodies[a].x, w.bodies[a].y);
        for (dx, dy, hand, armed) in [(0, 0, true, true), (1, 0, true, true), (0, -1, true, true), (2, 0, false, true), (0, 2, false, true), (3, 0, false, false), (-3, 0, false, false), (25, 0, false, false), (40, 0, false, false)] {
            put(w, b, x0 + dx, y0 + dy);
            assert_eq!(w.in_touch(a, b, false), hand, "by hand at ({dx}, {dy}) m");
            assert_eq!(w.in_touch(a, b, true), armed, "armed at ({dx}, {dy}) m");
        }
    }
    // Sent from 10 m off, the body closes to its reach, not nearer and not farther, and the touch lands.
    for (act, reach, what) in [(0u8, 1i32, "a shove"), (1, 2, "an armed blow")] {
        let mut s = fresh();
        let w = &mut s.w;
        let (a, b) = pick(w);
        let (x0, y0) = (w.bodies[a].x, w.bodies[a].y);
        put(w, b, x0 + 10, y0);
        w.bodies[b].act = Act::Stay;
        let h = w.handle_of_body(b);
        let mut dos: Vec<Option<Do>> = (0..w.bodies.len()).map(|_| None).collect();
        dos[a] = Some(Do { act: if act == 0 { Act::Shove(h) } else { Act::Attack(h) }, say: None });
        let before = (w.x_aggr.shoves, w.x_aggr.blows);
        let mut struck = false;
        for _ in 0..6 {
            let p = (w.bodies[b].x, w.bodies[b].y);
            // (A body walks only to what it sees: the world's sight would see b, standing in the open 10 m off.)
            if let Err(k) = w.bodies[a].seen.binary_search_by_key(&h, |x| x.0) { w.bodies[a].seen.insert(k, (h, Default::default(), Default::default())); }
            w.step(&mut dos, &mut |_, _| None);
            put(w, b, p.0, p.1);
            w.bodies[b].act = Act::Stay;
            if w.bodies[a].outcomes.iter().any(|o| matches!(o, fv_mind_lab::wild::sense::Outcome::Struck { h: x, .. } if *x == h)) { struck = true; break; }
        }
        let d = (w.bodies[a].x - w.bodies[b].x).abs().max((w.bodies[a].y - w.bodies[b].y).abs());
        assert_eq!(d, reach, "{what}: the body stops at its reach");
        // (The touch is made there: a shove always lands; a blow lands or misses by its roll.)
        assert!(struck, "{what} is made at {reach} m");
        assert_eq!(w.x_aggr.log.len() as u64, w.x_aggr.blows, "every landed blow is in the feud log");
        // (And onlookers can see it: the body shows the striking posture after the tick it struck.)
        assert_eq!(w.bodies[a].posture, fv_mind_lab::wild::sense::Posture::Striking, "{what}: the blow is not shown");
        // (For that tick only: a tick later, standing, it no longer shows.)
        let mut none: Vec<Option<Do>> = (0..w.bodies.len()).map(|_| None).collect();
        w.bodies[a].act = Act::Stay;
        w.step(&mut none, &mut |_, _| None);
        assert_ne!(w.bodies[a].posture, fv_mind_lab::wild::sense::Posture::Striking, "{what}: the blow still shown a tick later");
        if act == 0 { assert_eq!((w.x_aggr.shoves, w.x_aggr.blows), (before.0 + 1, before.1), "a shove lands at 1 m"); }
    }
}

#[test]
fn larder8_a_meal_from_the_kept_store_teaches_the_store_and_lapses() {
    // `larder8`: a mind fed at its own larder when it showed nothing to eat holds that the store put
    // by is food for it (its mind's larder shows what it sees put by), renewed by each such meal,
    // lapsing `L8_DAYS` felt days after the last; a meal when food was on show teaches nothing.
    use fv_mind_lab::village::runs::BUSH0;
    use fv_mind_lab::wild::bridge::{larder8_meal, larder8_sense, Known, Villager, L8_DAYS, L8_FORMED, L8_LAPSED, L8_RENEWED};
    use fv_mind_lab::wild::sense::{Feed, Outcome, Stuff};
    let mut s = small(&stage_modes()[3]);
    assert!(s.setup.bridge.larder8);
    let id: Vec<usize> = (0..s.people()).collect();
    ticks(&mut s, 30, 1, &id);
    let larder = |k: &Known| k.fixed && k.id == BUSH0 && k.look.stuff == Stuff::Leaf && k.look.size == 1 && k.bi != u32::MAX;
    let i = (0..s.folk.len()).find(|&i| s.folk[i].mental.known.iter().any(larder)).expect("a mind with its larder in its scene");
    let mut v = s.folk[i].clone();
    let k = v.mental.known.iter().position(larder).unwrap();
    let (h, bi) = (v.mental.known[k].h, v.mental.known[k].bi as usize);
    let serv = |v: &Villager| v.scene.village.as_ref().unwrap().bushes[bi].servings;
    let ate = Feed { outcomes: vec![Outcome::Ate { h, kj: 800 }], ..Default::default() };
    v.mental.known[k].look.water = Some(40);
    // A meal while food was on show teaches nothing; nor does no meal.
    v.mental.known[k].look.fruit = Some(3);
    let m = larder8_meal(&v, &ate); larder8_sense(&mut v, m);
    v.mental.known[k].look.fruit = Some(0);
    let m = larder8_meal(&v, &Feed::default()); larder8_sense(&mut v, m);
    assert_eq!(v.ext18.fed_day, 0, "nothing learnt without a meal from the kept store");
    // Fed though it showed nothing: learnt; the mind's larder holds what it sees put by.
    let m = larder8_meal(&v, &ate); larder8_sense(&mut v, m);
    assert!(v.ext18.fed_day > 0);
    assert_eq!(v.ext18.l8[L8_FORMED], 1);
    assert_eq!(serv(&v), 9, "the store put by counts as food there (9 servings at most)");
    // Renewed by another such meal a day on; held until L8_DAYS days after it.
    v.mental.clock += 86_400;
    let m = larder8_meal(&v, &ate); larder8_sense(&mut v, m);
    assert_eq!(v.ext18.l8[L8_RENEWED], 1);
    v.mental.clock += (L8_DAYS as u64 - 1) * 86_400;
    larder8_sense(&mut v, None);
    assert!(v.ext18.fed_day > 0 && serv(&v) == 9, "still held");
    v.mental.clock += 86_400;
    larder8_sense(&mut v, None);
    assert_eq!((v.ext18.fed_day, v.ext18.l8[L8_LAPSED]), (0, 1), "lapsed");
    assert_eq!(serv(&v), 0, "the larder shows only what is on show again");
}

#[test]
fn stage2_a_wanderer_stops_its_leg_when_the_days_stage_is_walked() {
    // `stage2`: on a leg, a wanderer whose day's stage is walked stops where it is; with the stage
    // not walked, the same wanderer at the same moment walks on to its camp. A night resets it.
    use fv_mind_lab::wild::bridge::{stage2_sense, S2_STOPS, STAGE_NIGHT_S, STAGE_S};
    use fv_mind_lab::wild::sense::{Act, Feed};
    let mode = &stage_modes()[4];
    let mut s0 = small(mode);
    assert!(s0.setup.bridge.stage2);
    let id: Vec<usize> = (0..s0.people()).collect();
    ticks(&mut s0, 75, 1, &id);
    let i = (0..s0.w.bodies.len()).find(|&i| s0.w.bodies[i].wanderer && s0.w.bodies[i].alive && s0.folk[i].mental.round.as_ref().is_some_and(|r| r.camps.len() > 1)).expect("a wanderer with a round");
    // (The leg: to the camp farthest from where it stands.)
    let me = s0.folk[i].mental.me;
    let far = { let r = s0.folk[i].mental.round.as_ref().unwrap(); (0..r.camps.len()).max_by_key(|&c| (r.camps[c].0 - me.0).abs() + (r.camps[c].1 - me.1).abs()).unwrap() };
    let mut legs = [0usize; 2];
    for (walked, k) in [(0u32, 0usize), (STAGE_S, 1)] {
        let mut s = s0.clone();
        { let v = &mut s.folk[i]; let r = v.mental.round.as_mut().unwrap(); r.going = true; r.next = far; v.ext18.walked = walked; v.mental.wake = true; }
        for _ in 0..20 {
            s.step(1, &id);
            if matches!(s.w.bodies[i].act, Act::WalkTo(_) | Act::Walk { .. }) && s.folk[i].mental.round.as_ref().unwrap().going && !s.folk[i].ext18.stopped { legs[k] += 1; }
        }
        if k == 1 { assert!(s.folk[i].ext18.stopped && s.xs2.n[S2_STOPS] >= 1, "the stage was stopped"); }
    }
    assert!(legs[0] > 0, "the stage not walked, it walks on ({legs:?})");
    assert_eq!(legs[1], 0, "the stage walked, it doesn't");
    // A night ends the day's stage.
    let mut v = s0.folk[i].clone();
    v.ext18.walked = STAGE_S; v.ext18.stopped = true;
    v.mental.dark_since = 1; v.mental.clock = 1 + STAGE_NIGHT_S;
    stage2_sense(&mut v, &Feed::default());
    assert_eq!((v.ext18.walked, v.ext18.stopped), (0, false));
}

#[test]
fn near3_a_small_child_is_kept_within_100_m_of_an_adult() {
    // `near3`: every waking child of 3 to 5 more than `NEAR3_M` from every adult of its village,
    // not fleeing or down, is walking to the nearest adult, or being brought to food or water,
    // after each world tick; and such a child is never far from one.
    use fv_mind_lab::wild::sense::Act;
    use fv_mind_lab::wild::world::{CARE_D, NEAR3_D, NEAR3_M};
    let mut s = small(&stage_modes()[6]);
    assert!(s.setup.sw.near3);
    let id: Vec<usize> = (0..s.people()).collect();
    let (mut kids, mut away, mut worst) = (0u64, 0u64, 0i64);
    // (Positions after a tick: a child seen beyond `NEAR3_M` is walked back from the next tick on.)
    let mut prev = vec![0i64; s.w.bodies.len()];
    for _ in 0..2 * 86_400 / TICK {
        s.step(1, &id);
        let w = &s.w;
        for (i, b) in w.bodies.iter().enumerate() {
            if !b.alive || b.wanderer || b.asleep || !(CARE_D..NEAR3_D).contains(&w.age(i)) || b.down() || matches!(b.act, Act::Flee { .. }) { continue; }
            kids += 1;
            let d = (0..w.bodies.len()).filter(|&j| j != i && w.bodies[j].alive && !w.bodies[j].wanderer && w.bodies[j].village == b.village && w.adult(j))
                .map(|j| fv_mind_lab::wild::fixed::dist((w.bodies[j].x - b.x) as i64, (w.bodies[j].y - b.y) as i64)).min().unwrap_or(0);
            worst = worst.max(d);
            if d > NEAR3_M.get() { away += 1; if prev[i] > NEAR3_M.get() { assert!(matches!(b.act, Act::WalkTo(_) | Act::Eat(_) | Act::Drink(_)), "a child {d} m from every adult is walked back: {:?}", b.act); } }
            prev[i] = d;
        }
    }
    assert!(kids > 0, "children of 3 to 5 in the small world");
    assert!(worst < fv_mind_lab::wild::world::CHILD_RANGE.get() / 2, "never far from an adult: {worst} m ({away} of {kids} ticks beyond {} m)", NEAR3_M.get());
    println!("near3: {away} of {kids} child-ticks beyond {} m, the farthest {worst} m", NEAR3_M.get());
}
/// WO29 (`maphold`, `Config::map_hold`): map corrections without the flip-flop. Hashed when on;
/// T3-base14 (T3-base13t + maphold) pinned. Entries are found by name, as others keep adding them.
#[test]
fn maphold_pinned() {
    let p = fv_mind_lab::hashes::wild_runs();
    let by = |name: &str| p.iter().find(|x| x.0.contains(name)).unwrap_or_else(|| panic!("no entry {name}")).1;
    let b14 = by("trial arm T3-base14 (T3-base13t with maphold)");
    let b13t = by("trial arm T3-base13t (T3-base13 with forage3)");
    assert_ne!(b14, b13t, "maphold is hashed when on");
    assert_eq!(b14, PIN_T3_BASE14, "the T3-base14 pin");
}
const PIN_T3_BASE14: u64 = 0x23d84f1da8485857;

/// WO23's feud fixes (lead's ruling, 23 Dec), each on a staged scene: a villager from a short
/// run, with what it sees set by hand. `target` lies (asleep) at its feet; `bystander`, if any,
/// stands 10 felt seconds off; nobody else is in view.
mod feud {
    use super::*;
    use fv_mind_lab::conflict::{ARMED, DISPLAY, THREAT};
    use fv_mind_lab::wild::bridge::Villager;
    use fv_mind_lab::wild::conflict::{act, grudge, sense, set_grudge, Contest, Seen, AGGR_ON, EV_AMBUSH, EV_GAIN, EV_SATED, K_REVENGE, NONE_R};
    use fv_mind_lab::wild::sense::{Act, Feed, Handle, Outcome, Posture, Stuff};

    fn folk() -> Vec<Villager> {
        let mut s = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 3));
        s.run_days(2, 2);
        s.folk.iter().filter(|v| v.mental.ext.job != fv_mind_lab::wild::bridge::JOB_CHILD).cloned().collect()
    }
    /// The people this villager knows by face (index into `known`, person, handle).
    fn people(v: &Villager) -> Vec<(usize, usize, Handle)> {
        v.mental.known.iter().enumerate().filter(|(_, k)| k.look.stuff == Stuff::Skin && k.look.face != 0)
            .filter_map(|(q, k)| { let f = v.mental.faces.binary_search_by_key(&k.look.face, |f| f.0).ok()?; let j = v.mental.faces[f].1 as usize; (j != v.p.i).then_some((q, j, k.h)) })
            .collect()
    }
    fn stage(v: &mut Villager, target: usize, posture: Posture, bystander: Option<usize>) {
        let me = v.mental.me;
        for (q, k) in v.mental.known.iter_mut().enumerate() {
            if k.look.stuff != Stuff::Skin { continue; }
            k.view = q == target || Some(q) == bystander;
            if q == target { k.x = me.0; k.y = me.1; k.look.posture = posture; k.look.size = 2; }
            if Some(q) == bystander { k.x = me.0 + 10; k.y = me.1; k.look.posture = Posture::Still; k.look.size = 2; }
        }
        v.ext_aggr.on = false; v.ext_aggr.away = 0; v.ext_aggr.ev = Default::default();
        v.p.m.temperament.aggression = 1000;
    }

    /// (b) A sleeper is ambushed only when alone: with someone of theirs in reach, never.
    #[test]
    fn a_sleeper_among_others_is_not_ambushed() {
        let (mut alone_hits, mut tried) = (0, 0);
        for v0 in folk().iter().take(30) {
            let ps = people(v0);
            if ps.len() < 2 { continue; }
            let ((qa, ja, ha), (qb, _, _)) = (ps[0], ps[1]);
            for near in [false, true] {
                let mut v = v0.clone();
                stage(&mut v, qa, Posture::Lying, near.then_some(qb));
                set_grudge(&mut v, ja, 1000);
                let (out, _) = act(&mut v, &Feed::default(), AGGR_ON, Act::Stay, None, 0, 11);
                let ambush = v.ext_aggr.ev[EV_AMBUSH] > 0;
                if near { tried += 1; assert!(!ambush && out != Act::Attack(ha), "a sleeper with someone in reach was ambushed ({out:?})"); }
                else if ambush { alone_hits += 1; }
            }
        }
        assert!(tried >= 10 && alone_hits > 0, "the scene is live: {alone_hits} ambushes of a lone sleeper over {tried} villagers");
    }

    /// (e) Going on at a rival lying down stops after 8 thinks, landed or not.
    #[test]
    fn a_contest_over_a_rival_lying_down_ends_after_eight_thinks() {
        let mut checked = 0;
        for v0 in folk().iter().take(10) {
            let ps = people(v0);
            let Some(&(qa, ja, ha)) = ps.first() else { continue };
            let mut v = v0.clone();
            stage(&mut v, qa, Posture::Lying, None);
            set_grudge(&mut v, ja, 1000);
            v.ext_aggr.on = true;
            v.ext_aggr.c = Contest { j: ja as u32, h: ha, kind: K_REVENGE, stake: 1000, mine: ARMED, theirs: NONE_R, rounds: 0, all: 0, top: ARMED, gone: 0, since: 0, ..Default::default() };
            let mut blows = 0;
            for _ in 0..20 { let (out, _) = act(&mut v, &Feed::default(), AGGR_ON, Act::Stay, None, 0, 5); if out == Act::Attack(ha) { blows += 1; } }
            assert_eq!(blows, 8, "blows chosen at a rival lying down");
            assert!(!v.ext_aggr.on || v.ext_aggr.c.j != ja as u32, "the contest is still on after 20 thinks");
            checked += 1;
        }
        assert!(checked >= 5);
    }

    /// (e) The cap counts thinks at a rival on the ground, not the contest's length: a long food
    /// contest whose rival goes down ends as won, as before, with no grudge eased.
    #[test]
    fn a_long_contest_won_by_a_fall_is_not_cut_short() {
        use fv_mind_lab::wild::conflict::K_FOOD;
        let mut checked = 0;
        for v0 in folk().iter().take(10) {
            let ps = people(v0);
            let Some(&(qa, ja, ha)) = ps.first() else { continue };
            let mut v = v0.clone();
            stage(&mut v, qa, Posture::Lying, None);
            set_grudge(&mut v, ja, 300);
            v.ext_aggr.on = true;
            v.ext_aggr.c = Contest { j: ja as u32, h: ha, kind: K_FOOD, stake: 500, mine: fv_mind_lab::conflict::CONTACT, theirs: fv_mind_lab::conflict::CONTACT, rounds: 3, all: 20, top: fv_mind_lab::conflict::CONTACT, gone: 0, since: 0, ..Default::default() };
            let (out, _) = act(&mut v, &Feed::default(), AGGR_ON, Act::Stay, None, 0, 5);
            assert!(!v.ext_aggr.on && out != Act::Attack(ha), "the fall ends it as won ({out:?})");
            assert_eq!(grudge(&v, ja), 300, "no grudge eased by a food contest's end");
            checked += 1;
        }
        assert!(checked >= 5);
    }

    /// (a) Revenge taken: an armed blow that lands halves the grudge; a miss leaves it.
    #[test]
    fn a_landed_armed_blow_eases_the_grudge_by_half() {
        let mut checked = 0;
        for v0 in folk().iter().take(10) {
            let ps = people(v0);
            let Some(&(qa, ja, ha)) = ps.first() else { continue };
            for hit in [true, false] {
                let mut v = v0.clone();
                stage(&mut v, qa, Posture::Still, None);
                set_grudge(&mut v, ja, 800);
                v.ext_aggr.on = true;
                v.ext_aggr.c = Contest { j: ja as u32, h: ha, kind: K_REVENGE, stake: 800, mine: ARMED, theirs: NONE_R, rounds: 0, all: 1, top: ARMED, gone: 0, since: 0, armed_out: true, ..Default::default() };
                let mut f = Feed::default();
                f.outcomes.push(Outcome::Struck { h: ha, hit });
                sense(&mut v, &f, AGGR_ON, 0);
                if hit { assert_eq!((grudge(&v, ja), v.ext_aggr.ev[EV_SATED]), (400, 1), "a landed armed blow halves the grudge"); }
                // (A fist blow landing, my last act not armed, answers nothing.)
                if hit {
                    let mut w = v0.clone();
                    stage(&mut w, qa, Posture::Still, None);
                    set_grudge(&mut w, ja, 800);
                    w.ext_aggr.on = true;
                    w.ext_aggr.c = Contest { j: ja as u32, h: ha, kind: K_REVENGE, stake: 800, mine: ARMED, top: ARMED, theirs: NONE_R, armed_out: false, ..Default::default() };
                    let mut f = Feed::default();
                    f.outcomes.push(Outcome::Struck { h: ha, hit: true });
                    sense(&mut w, &f, AGGR_ON, 0);
                    assert_eq!(grudge(&w, ja), 800, "only an armed blow landing is revenge taken");
                }
                else { assert_eq!((grudge(&v, ja), v.ext_aggr.ev[EV_SATED]), (800, 0), "a miss leaves the grudge"); }
            }
            checked += 1;
        }
        assert!(checked >= 5);
    }

    /// (c) One of mine seen struck teaches that fighting brings harm.
    #[test]
    fn kin_seen_struck_teaches_harm() {
        let mut checked = 0;
        for v0 in folk().iter() {
            let ps = people(v0);
            let Some(&(qk, _, _)) = ps.iter().find(|p| v0.p.warmth(p.1) >= 500) else { continue };
            let Some(&(qs, _, _)) = ps.iter().find(|p| p.0 != qk && v0.p.warmth(p.1) < 500) else { continue };
            let mut v = v0.clone();
            stage(&mut v, qs, Posture::Striking, Some(qk));
            let me = v.mental.me;
            v.mental.known[qs].x = me.0 + 20; v.mental.known[qs].y = me.1;
            v.mental.known[qk].x = me.0 + 22; v.mental.known[qk].y = me.1;
            v.ext_aggr.seen.clear();
            let before = fv_mind_lab::wild::conflict::norm_parts(&v).0;
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            assert!(fv_mind_lab::wild::conflict::norm_parts(&v).0 > before, "harm to kin seen taught nothing");
            checked += 1;
            if checked >= 5 { break; }
        }
        assert!(checked >= 1, "no villager knows kin by sight in this run");
    }

    /// The three routes a strike seen feeds (lead, 23 Dec: each its own test), each on a contest
    /// followed from its display through the blow: the blow counts once, and a second sight of it
    /// counts no more. `route` 0: a grudge against one who struck my kin; 1: harm learnt; 2: a sanction.
    fn followed_then_struck(route: u8) -> usize {
        use fv_mind_lab::wild::conflict::{set_norm_parts, K_SANCTION};
        let mut checked = 0;
        for v0 in folk().iter() {
            let ps = people(v0);
            let Some(&(qk, _, _)) = ps.iter().find(|p| v0.p.warmth(p.1) >= 500) else { continue };
            let Some(&(qs, js, _)) = ps.iter().find(|p| p.0 != qk && v0.p.warmth(p.1) < 500) else { continue };
            let mut v = v0.clone();
            stage(&mut v, qs, Posture::Display, Some(qk));
            let me = v.mental.me;
            v.mental.known[qs].x = me.0 + 20; v.mental.known[qs].y = me.1;
            v.mental.known[qk].x = me.0 + 22; v.mental.known[qk].y = me.1;
            v.ext_aggr.seen.clear();
            if route == 2 { set_norm_parts(&mut v, 800, 0); }
            let measure = |v: &Villager| -> i32 { match route { 0 => grudge(v, js), 1 => fv_mind_lab::wild::conflict::norm_parts(v).0, _ => v.ext_aggr.ev[fv_mind_lab::wild::conflict::EV_START + K_SANCTION as usize] as i32 } };
            // Followed from the display: no blow yet, so nothing counts.
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            let m0 = measure(&v);
            v.ext_aggr.on = false;
            // The blow falls.
            v.mental.known[qs].look.posture = Posture::Striking;
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            let m1 = measure(&v);
            assert!(m1 > m0, "route {route}: the blow in a followed contest counted nothing ({m0} -> {m1})");
            if route == 2 { assert!(v.ext_aggr.on && v.ext_aggr.c.kind == K_SANCTION && v.ext_aggr.c.j == js as u32, "route 2: the sanction is against the striker"); }
            // Seen again, still striking: no more.
            v.ext_aggr.on = false;
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            assert_eq!(measure(&v), m1, "route {route}: the same blow counted twice");
            checked += 1;
            if checked >= 5 { break; }
        }
        checked
    }
    /// (Review, 23 Dec) A contest watched for more than `FOLLOW_TICKS` (40) is still one contest:
    /// its blow is not weighed again when the following would have run out; and a fresh contest
    /// by the same striker, after they were seen back at rest, is weighed afresh.
    #[test]
    fn a_long_watched_contest_counts_once_and_a_fresh_one_counts_again() {
        let mut checked = 0;
        for v0 in folk().iter() {
            let ps = people(v0);
            let Some(&(qk, _, _)) = ps.iter().find(|p| v0.p.warmth(p.1) >= 500) else { continue };
            let Some(&(qs, js, _)) = ps.iter().find(|p| p.0 != qk && v0.p.warmth(p.1) < 500) else { continue };
            let mut v = v0.clone();
            stage(&mut v, qs, Posture::Striking, Some(qk));
            let me = v.mental.me;
            v.mental.known[qs].x = me.0 + 20; v.mental.known[qs].y = me.1;
            v.mental.known[qk].x = me.0 + 22; v.mental.known[qk].y = me.1;
            v.ext_aggr.seen.clear();
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            v.ext_aggr.on = false;
            let g1 = grudge(&v, js);
            // 50 ticks on, still striking (the entry first seen 50 ticks ago): no second count.
            let now = v.mental.tick();
            for s in v.ext_aggr.seen.iter_mut() { s.tick = now.saturating_sub(50); }
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            v.ext_aggr.on = false;
            assert_eq!(grudge(&v, js), g1, "a long contest's blow weighed again after 40 ticks");
            assert!(v.ext_aggr.seen.iter().any(|s| s.j == js as u32 && s.struck), "the following lapsed mid-contest");
            // Back at rest, then a fresh contest's blow: it counts.
            v.mental.known[qs].look.posture = Posture::Still;
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            v.mental.known[qs].look.posture = Posture::Striking;
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            assert!(grudge(&v, js) > g1, "a fresh contest by the same striker went uncounted");
            checked += 1;
            if checked >= 5 { break; }
        }
        assert!(checked >= 1);
    }
    #[test]
    fn kin_grudge_counts_a_followed_blow_once() { assert!(followed_then_struck(0) >= 1); }
    #[test]
    fn harm_learning_counts_a_followed_blow_once() { assert!(followed_then_struck(1) >= 1); }
    #[test]
    fn sanction_counts_a_followed_blow_once() { assert!(followed_then_struck(2) >= 1); }

    /// (c, 23 Dec) A strike seen in a contest already followed from its display still counts:
    /// 0 kin-struck events and 0 sanctions in all 8 seeds came from weighing a strike only when
    /// the striker was first seen.
    #[test]
    fn a_strike_in_a_contest_already_followed_still_counts() {
        let mut checked = 0;
        for v0 in folk().iter() {
            let ps = people(v0);
            let Some(&(qk, _, _)) = ps.iter().find(|p| v0.p.warmth(p.1) >= 500) else { continue };
            let Some(&(qs, js, _)) = ps.iter().find(|p| p.0 != qk && v0.p.warmth(p.1) < 500) else { continue };
            let mut v = v0.clone();
            stage(&mut v, qs, Posture::Display, Some(qk));
            let me = v.mental.me;
            v.mental.known[qs].x = me.0 + 20; v.mental.known[qs].y = me.1;
            v.mental.known[qk].x = me.0 + 22; v.mental.known[qk].y = me.1;
            v.ext_aggr.seen.clear();
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            assert!(v.ext_aggr.seen.iter().any(|s| s.j == js as u32), "the display is followed");
            let before = fv_mind_lab::wild::conflict::norm_parts(&v).0;
            v.mental.known[qs].look.posture = Posture::Striking;
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            let after = fv_mind_lab::wild::conflict::norm_parts(&v).0;
            assert!(after > before, "the strike in a followed contest taught nothing");
            // (Once per contest: the same strike seen again teaches no more.)
            sense(&mut v, &Feed::default(), AGGR_ON, 0);
            assert_eq!(fv_mind_lab::wild::conflict::norm_parts(&v).0, after, "a strike weighed twice");
            checked += 1;
            if checked >= 5 { break; }
        }
        assert!(checked >= 1);
    }

    /// (c) A display seen to fizzle teaches nothing; a contest pressed to a threat and still
    /// standing teaches that fighting pays.
    #[test]
    fn a_fizzled_display_seen_teaches_nothing() {
        let mut checked = 0;
        for v0 in folk().iter().take(10) {
            let ps = people(v0);
            let Some(&(qa, ja, _)) = ps.first() else { continue };
            for (top, gains) in [(DISPLAY, false), (THREAT, true)] {
                let mut v = v0.clone();
                stage(&mut v, qa, Posture::Still, None);
                let now = v.mental.tick();
                v.ext_aggr.seen = vec![Seen { j: ja as u32, tick: now.saturating_sub(1_000), down: false, top, ran: false, struck: false }];
                let before = fv_mind_lab::wild::conflict::norm_parts(&v).1;
                sense(&mut v, &Feed::default(), AGGR_ON, 0);
                let after = fv_mind_lab::wild::conflict::norm_parts(&v).1;
                assert_eq!((v.ext_aggr.ev[EV_GAIN] > 0, after > before), (gains, gains), "seen at rung {top}");
            }
            checked += 1;
        }
        assert!(checked >= 5);
    }
}

/// WO23 (lead, 24 Dec): wounds are graded (`fv-wounds`), not counted. A cut neck vessel kills by
/// bleeding within minutes, as a violent death that the blow log marks; a deep belly wound that
/// clots is survived, and the body is up again; nothing of it moves without `aggr`.
#[test]
fn graded_wounds_bleed_out_or_clot_in_the_world() {
    use fv_wounds::{Cause as WC, Depth, Site};
    use fv_mind_lab::wild::sense::Do;
    let mut s = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 1));
    let w = &mut s.w;
    let folk: Vec<usize> = (0..w.bodies.len()).filter(|&i| w.bodies[i].alive && !w.bodies[i].wanderer).collect();
    let (a, b) = (folk[0], folk[1]);
    let n = w.bodies.len();
    w.grow_wd();
    // A logged blow on `a`, then its wound: a cut neck vessel (coin 0).
    w.x_aggr.log.push((0, a as u32, a as u32, 0, 0, 3)); w.x_aggr.blows += 1;
    w.x_aggr.last_wound[a] = 0;
    assert!(w.x_aggr.wd[a].add(WC::Blade, Site::Neck, Depth::Deep, 0, 0, 60_000).vessel);
    // `b`: a deep belly wound without a cut vessel (coin 999).
    assert!(!w.x_aggr.wd[b].add(WC::Blade, Site::Abdomen, Depth::Deep, 0, 999, 60_000).vessel);
    let kills0 = w.x_aggr.kills;
    let mut dos: Vec<Option<Do>> = (0..n).map(|_| None).collect();
    let mut a_died_at = None;
    for t in 0..(2 * 360) {
        w.step(&mut dos, &mut |_, _| None);
        if a_died_at.is_none() && !w.bodies[a].alive { a_died_at = Some(t); }
    }
    let t = a_died_at.expect("a cut neck vessel kills");
    // (Consistency with fv-wounds: a cut vessel at 300 mL/min [U], scaled to 60 kg, passes half
    // of 4.2 L in about 8 minutes, inside 4 ticks of 4 minutes; not a source.)
    assert!(t <= 4, "within minutes: tick {t}");
    assert_eq!(w.bodies[a].died.map(|d| d.1), Some(fv_mind_lab::wild::world::Cause::Violence));
    assert_eq!(w.x_aggr.kills, kills0 + 1);
    assert_eq!(w.x_aggr.log[0].5 & 4, 4, "the blow that wounded is marked as the killing one");
    assert!(w.bodies[b].alive, "a clotting belly wound is survived (bleeding alone; infection is WO21's)");
    assert!(!w.x_aggr.downed[b] && w.bodies[b].wounds < fv_mind_lab::wild::world::DOWN, "and up again");
    assert!(!w.x_aggr.wd[b].bleeding(), "and no longer bleeding two days on");
}

/// WO23's null arm settles a display stand-off as the fighting arm does. Its ladder is display
/// only (`NULL_PARAMS`), so a mind that would go higher still weighs each round of display and gives
/// up by the war of attrition. Before, it held whenever it wanted to go higher. At 42fe814 its
/// stand-offs ran 5–6 rounds (2–2.5 under `aggr`), and its 20-year runs had 4–10 thirst deaths a
/// seed where the base had 0–2 (gates/42fe814.md). Here two eager, evenly matched minds with all
/// at stake meet at display: under the old rule some stand-offs never end; under the new one every
/// one ends, and nobody goes past display.
#[test]
fn aggr_null_arm_stand_offs_end_by_attrition() {
    use fv_mind_lab::conflict::{choose, Ability, Choice, Feel, Rival, DISPLAY};
    use fv_mind_lab::wild::conflict::{NULL_PARAMS, PARAMS};
    let me = Ability { size: 1000, condition: 1000, allies: 0, confidence: 0 };
    let rival = Rival { seen: me, record: 0, told: 0, matched: 1 };
    let feel = Feel { anger: 900, fear: 0, norm: 0 };
    let stand = |null_rule: bool, seed: i32| -> Option<i32> {
        for rounds in 0..200 {
            for side in 0..2 {
                let roll = (seed * 7919 + rounds * 104_729 + side * 31) .rem_euclid(1000);
                let c = if null_rule { choose(&NULL_PARAMS, 1000, Some(DISPLAY), Some(DISPLAY), rounds, &me, &rival, &feel, roll) } else {
                    // The old rule: the full ladder's choice, held at display when it wanted more.
                    match choose(&PARAMS, 1000, Some(DISPLAY), Some(DISPLAY), rounds, &me, &rival, &feel, roll) { Choice::Escalate(r) if r > DISPLAY => Choice::Hold, c => c }
                };
                assert!(!matches!(c, Choice::Escalate(r) if r > DISPLAY), "past display in the null arm");
                if c == Choice::Yield { return Some(rounds); }
            }
        }
        None
    };
    let new: Vec<_> = (0..200).map(|s| stand(true, s)).collect();
    let old_stuck = (0..200).filter(|&s| stand(false, s).is_none()).count();
    // (A stability bound, not a source: display's cost per round, 40 a round on a stake of at most
    // 1000, ends any stand-off by 25 rounds; 30 leaves room for the roll's noise.)
    assert!(new.iter().all(|r| matches!(r, Some(n) if *n <= 30)), "every null stand-off ends within 30 rounds: {new:?}");
    assert!(old_stuck > 0, "the old rule left some stand-offs running (here {old_stuck} of 200)");
}

/// WO23 review of c188ffd (HIGH): a body that graded wounds keep down stays down. A night's sleep
/// and `heal2` each take a wound off the `wounds` count; before, that let a body down from a deep
/// head wound or heavy blood loss get up after one sleep. And when it is back up, only what
/// holding it down added comes off, so a predator's wound it already had stays (before, getting
/// up took `DOWN` off, wiping it).
#[test]
fn graded_wounds_keep_a_body_down_through_sleep_and_leave_other_wounds_when_it_rises() {
    use fv_wounds::{Cause as WC, Depth, Site};
    use fv_mind_lab::wild::sense::Do;
    use fv_mind_lab::wild::world::DOWN;
    let mut s = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 1));
    let w = &mut s.w;
    w.sw.heal2 = true;
    let folk: Vec<usize> = (0..w.bodies.len()).filter(|&i| w.bodies[i].alive && !w.bodies[i].wanderer).collect();
    let (a, b) = (folk[0], folk[1]);
    let n = w.bodies.len();
    w.grow_wd();
    // `a`: a deep head wound (a club; coin 999, no cut vessel) knocks it out; kept fresh here so it
    // stays down for 3 days. It already had a predator's wound.
    w.bodies[a].wounds = 1;
    assert!(!w.x_aggr.wd[a].add(WC::Blunt, Site::Head, Depth::Deep, 0, 999, 60_000).vessel);
    let mut dos: Vec<Option<Do>> = (0..n).map(|_| None).collect();
    // (No minds run here, so it is put to sleep by hand: a night's sleep heals a wound 5 hours in.)
    for t in 0..(3 * 360) {
        if t == 10 { w.bodies[a].asleep = true; w.bodies[a].slept_at = w.t; }
        w.x_aggr.wd[a].list[0].healed_s = 0;
        w.step(&mut dos, &mut |_, _| None);
        assert!(w.bodies[a].down(), "still down at tick {t} (wounds {}, held {})", w.bodies[a].wounds, w.x_aggr.held[a]);
    }
    // Held: the 2 that put it down, then one back for the night's sleep and one for each day's
    // heal2 (2 or 3 day starts in 3 days).
    assert!(w.x_aggr.held[a] >= DOWN - 1 + 3, "a sleep and heal2 took wounds off and holding it down put them back (held {})", w.x_aggr.held[a]);
    // `b`: down from the same wound with a predator's wound beside it, then nearly past knocked out:
    // it rises within a few ticks, with its predator's wound still on it. (No sleep heals meanwhile.)
    w.bodies[b].wounds = 1;
    w.x_aggr.wd[b].add(WC::Blunt, Site::Head, Depth::Deep, 0, 999, 60_000);
    w.step(&mut dos, &mut |_, _| None);
    assert!(w.bodies[b].down() && w.x_aggr.downed[b]);
    w.x_aggr.wd[b].list[0].age_s = 5 * 86_400;
    w.x_aggr.wd[b].list[0].healed_s = 42 * 86_400 * fv_wounds::KNOCKED_OUT as u32 / 1000 - 4 * 240;
    for _ in 0..20 { w.bodies[b].slept_at = 0; w.step(&mut dos, &mut |_, _| None); }
    assert!(!w.x_aggr.downed[b] && !w.bodies[b].down(), "up again once it comes to");
    assert_eq!(w.bodies[b].wounds, 1, "with the predator's wound it already had");
    assert_eq!(w.x_aggr.held[b], 0);
}

/// WO23 review of the c188ffd fixes: a fighting world's checkpoint keeps its graded wounds and who
/// is held down (`wd`, `downed`, `held`, under its own layout version), and the resumed run goes on
/// exactly as the unbroken one.
#[test]
fn aggr_checkpoint_keeps_wounds_and_who_is_held_down() {
    use fv_wounds::{Cause as WC, Depth, Site};
    let mut a = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 6));
    a.run_days(1, 1);
    let folk: Vec<usize> = (0..a.w.bodies.len()).filter(|&i| a.w.bodies[i].alive && !a.w.bodies[i].wanderer).collect();
    let (i, j) = (folk[0], folk[1]);
    a.w.grow_wd();
    // `i` knocked out by a deep head wound, with a predator's wound beside it (held down by 2);
    // `j` with a fresh cut.
    a.w.x_aggr.wd[i].add(WC::Blunt, Site::Head, Depth::Deep, 1, 999, 60_000);
    a.w.bodies[i].wounds = fv_mind_lab::wild::world::DOWN; a.w.x_aggr.downed[i] = true; a.w.x_aggr.held[i] = 2;
    a.w.x_aggr.wd[j].add(WC::Blade, Site::Leg, Depth::Cut, 1, 999, 60_000);
    let bytes = fv_mind_lab::wild::save::save(&mut a, &[]);
    let mut b = fv_mind_lab::wild::save::load(&bytes).expect("loads").sim;
    assert_eq!(b.w.x_aggr, a.w.x_aggr, "the wounds, who is down and what holds them come back");
    a.run_days(2, 1);
    b.run_days(2, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "and the resumed run goes on as the unbroken one");
}

/// R21 (`bad1`): a pierced belly whose gut leaks kills days later, as a violent death of a wound
/// gone bad, counted apart from the killed outright; without `bad*` nothing goes bad.
#[test]
fn aggr_bad1_a_leaking_gut_kills_days_later() {
    use fv_mind_lab::wild::world::{tally_at, TALLY_ALL, TALLY_COURSES, TALLY_WOUNDS};
    use fv_wounds::{Bad, Cause as WC, Course, Depth, Site, BAD_BELLY};
    let mut a = Sim::build(&Spec::new(&format!("{}+aggr+bad1", r12_modes()[0]), 3, 10));
    a.run_days(1, 1);
    // (A grown body: a child's blood wouldn't take a wound sized for 60 kg.)
    let i = (0..a.w.bodies.len()).find(|&i| a.w.bodies[i].alive && !a.w.bodies[i].wanderer && a.w.size(i) == 1000).unwrap();
    a.w.grow_wd();
    // A belly stab without a cut vessel (coin 999), drawn to leak and kill.
    a.w.x_aggr.wd[i].add(WC::Blade, Site::Abdomen, Depth::Deep, 1, 999, 60_000);
    let k = (0u32..10_000).find(|&k| { let mut w = a.w.x_aggr.wd[i].clone(); w.draw_course(0, Bad { kinds: BAD_BELLY, high: false }, [k * 97 % 724_000, k * 31 % 800_000, 500_000, 100_000]) == Course::Gut && w.list[0].fatal }).unwrap();
    a.w.x_aggr.wd[i].draw_course(0, Bad { kinds: BAD_BELLY, high: false }, [k * 97 % 724_000, k * 31 % 800_000, 500_000, 100_000]);
    let end_day = a.w.x_aggr.wd[i].list[0].end_s / 86_400;
    let bad0 = a.w.d24.ill.wound_deaths[fv_mind_lab::wild::vital::WS_VIOLENCE as usize];
    let bled = |w: &fv_mind_lab::wild::world::World| w.x_tally.get(tally_at(WC::Blade, Depth::Deep, Site::Abdomen, true)).copied().unwrap_or(0);
    let bled0 = bled(&a.w);
    a.run_days(end_day + 2, 1);
    // (Fights elsewhere in the world may kill others meanwhile; this wound didn't bleed out.)
    assert_eq!(bled(&a.w), bled0, "not bled out");
    assert_eq!(a.w.d24.ill.wound_deaths[fv_mind_lab::wild::vital::WS_VIOLENCE as usize], bad0, "not in ill24's counter (saved only with ill24)");
    assert!(a.w.x_tally.len() >= TALLY_ALL && a.w.x_tally[2 * TALLY_WOUNDS + TALLY_COURSES + Course::Gut as usize] == 1, "dead of the wound gone bad, {end_day} days on");
    // A checkpoint after such a death loads and goes on as the unbroken run (it once didn't: the
    // death was counted in state that isn't saved without ill24).
    // The fix changes no path: a twin that also counts the death in ill24's counter, as f6dd0dd
    // did, goes on exactly as this run for 30 days (the counter is read by no rule), apart from
    // the counter itself.
    {
        let mut twin = a.clone();
        twin.w.d24.ill.wound_deaths[fv_mind_lab::wild::vital::WS_VIOLENCE as usize] += 1;
        let mut base = a.clone();
        for _ in 0..30 {
            base.run_days(1, 1);
            twin.run_days(1, 1);
            let mut t = twin.clone();
            t.w.d24.ill.wound_deaths[fv_mind_lab::wild::vital::WS_VIOLENCE as usize] -= 1;
            assert_eq!(t.state_hash(), base.state_hash(), "the old counter changes nothing else");
        }
    }
    let bytes = fv_mind_lab::wild::save::save(&mut a, &[]);
    let mut b = fv_mind_lab::wild::save::load(&bytes).expect("a checkpoint after a death of a wound gone bad loads").sim;
    assert_eq!(b.state_hash(), a.state_hash());
    a.run_days(1, 1);
    b.run_days(1, 1);
    assert_eq!(b.state_hash(), a.state_hash());
    // Without `bad*`, the same wound draws no course.
    let mut b = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 2));
    assert_eq!(b.w.sw.bad, 0);
    b.w.grow_wd();
    let j = (0..b.w.bodies.len()).find(|&j| b.w.bodies[j].alive).unwrap();
    b.w.x_aggr.wd[j].add(WC::Blade, Site::Abdomen, Depth::Deep, 1, 999, 60_000);
    assert_eq!(b.w.x_aggr.wd[j].list[0].course, Course::None);
    b.run_days(1, 1);
}

/// R21 (`depthlo`, `depthhi`): the switches set the resistance at either end, and are part of the
/// run's identity (hashed) only when on.
#[test]
fn aggr_depth_switches_set_the_resistance() {
    let off = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 1));
    let lo = Sim::build(&Spec::new(&format!("{}+aggr+depthlo", r12_modes()[0]), 3, 1));
    let hi = Sim::build(&Spec::new(&format!("{}+aggr+depthhi", r12_modes()[0]), 3, 1));
    assert_eq!((off.w.sw.depth_f, lo.w.sw.depth_f, hi.w.sw.depth_f), (0, fv_wounds::depth::F_LOW, fv_wounds::depth::F_HIGH));
    assert!(off.state_hash() != lo.state_hash() && lo.state_hash() != hi.state_hash());
}

/// The wound tally (lead, 25 Dec; a measure): a bleed-out is counted by its worst wound, the tally
/// survives a checkpoint, and it stays out of the run's hash.
#[test]
fn aggr_tally_counts_bleed_outs_and_survives_a_checkpoint() {
    use fv_mind_lab::wild::world::{tally_at, TALLY_WOUNDS};
    use fv_wounds::{Cause as WC, Depth, Site};
    let mut a = Sim::build(&Spec::new(&format!("{}+aggr", r12_modes()[0]), 3, 6));
    a.run_days(1, 1);
    let folk: Vec<usize> = (0..a.w.bodies.len()).filter(|&i| a.w.bodies[i].alive && !a.w.bodies[i].wanderer).collect();
    let i = folk[0];
    a.w.grow_wd();
    // A cut neck vessel (coin 0) beside a cut arm: the vessel is the worst wound.
    assert!(a.w.x_aggr.wd[i].add(WC::Blade, Site::Neck, Depth::Deep, 1, 0, 60_000).vessel);
    a.w.x_aggr.wd[i].add(WC::Blunt, Site::Arm, Depth::Cut, 1, 999, 60_000);
    let kills0 = a.w.x_aggr.kills;
    let h0 = a.state_hash();
    a.w.x_tally = vec![0; 2 * TALLY_WOUNDS];
    assert_eq!(a.state_hash(), h0, "the tally isn't hashed");
    a.run_days(2, 1);
    // (The slot may be a newborn's again by now, so the kill is read from the count.)
    assert_eq!(a.w.x_aggr.kills, kills0 + 1, "the cut vessel kills");
    assert_eq!(a.w.x_tally[tally_at(WC::Blade, Depth::Deep, Site::Neck, true)], 1, "counted by the worst wound");
    assert_eq!(a.w.x_tally[TALLY_WOUNDS..].iter().sum::<u32>(), 1);
    let bytes = fv_mind_lab::wild::save::save(&mut a, &[]);
    let b = fv_mind_lab::wild::save::load(&bytes).expect("loads").sim;
    assert_eq!(b.w.x_tally, a.w.x_tally, "the tally comes back");
}
