//! Round 2, stage 4: the main comparison on valleys not used anywhere else (seeds 1001-1300).
use fv_mind_lab::hunt::runs4::*;
fn main() {
    let (mut p, mut a, mut po, mut ao) = (0, 0, 0, 0);
    for seed in 1001..=1300 { let cp = hunt4(&Case4::new(seed, 1, Arm::Planned, true)).0.caught.is_some(); let ca = hunt4(&Case4::new(seed, 1, Arm::Alone, false)).0.caught.is_some(); p += cp as u32; a += ca as u32; if cp && !ca { po += 1 } if ca && !cp { ao += 1 } }
    println!("seeds 1001-1300: planned {p}, alone {a}; only planned {po}, only alone {ao}; p = {:.5}", sign_test(po, ao));
}
