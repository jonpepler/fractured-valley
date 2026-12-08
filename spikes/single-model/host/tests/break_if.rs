//! A loop's `break if` must test values fixed before its `continuing`
//! block. naga 30's MSL writer wrote the condition out again after the
//! continuing block's updates, so on Metal loops ended a pass early (a pass
//! here hoisted each condition into a variable until naga 31 fixed it,
//! gfx-rs/wgpu PR 10459). This keeps checking the WGSL naga writes.
use host::*;

#[test]
fn every_break_if_reads_values_fixed_before_continuing() {
    for (name, path) in [("kernels.spv", spv_path()), ("ops.spv", ops_spv_path())] {
        let wgsl = spirv_to_wgsl(&std::fs::read(path).unwrap()).unwrap();
        let (n, bad) = late_break_ifs(&wgsl);
        assert!(n > 0, "{name}: no loops with `break if` (the check would pass on nothing)");
        assert!(bad.is_empty(), "{name}: {} of {n} `break if`s read values the continuing block changes, e.g. {:?}", bad.len(), &bad[..bad.len().min(3)]);
    }
}

#[test]
fn the_check_catches_a_condition_worked_out_in_continuing() {
    let good = "loop {\n let _e5 = phi_1 < 3u;\n continue;\n continuing {\n phi_1 = _e7;\n break if !(_e5);\n }\n}";
    assert_eq!(late_break_ifs(good), (1, vec![]));
    // Worked out after the update (what naga 30 sent Metal), or reading the variable itself.
    let late = "loop {\n continue;\n continuing {\n phi_1 = _e7;\n let _e9 = phi_1 < 3u;\n break if !(_e9);\n }\n}";
    let var = "loop {\n continue;\n continuing {\n phi_1 = _e7;\n break if !(phi_1 < 3u);\n }\n}";
    for w in [late, var] { assert_eq!(late_break_ifs(w).1.len(), 1, "{w}") }
}
