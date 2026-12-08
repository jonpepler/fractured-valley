//! Metal reads a loop's `break if` condition a pass late (`hoist_break_ifs`):
//! in the generated WGSL every `break if` must read a `break_if_*` variable
//! saved in the loop's body, nothing else.
use host::*;

fn spvs() -> [(&'static str, Vec<u8>); 2] {
    [("kernels.spv", std::fs::read(spv_path()).unwrap()), ("ops.spv", std::fs::read(ops_spv_path()).unwrap())]
}

#[test]
fn every_break_if_reads_a_saved_condition() {
    for (name, spv) in spvs() {
        let wgsl = spirv_to_wgsl_with(&spv, true).unwrap();
        let (n, bad) = unhoisted_break_ifs(&wgsl);
        assert!(n > 0, "{name}: no loops with `break if` (the check would pass on nothing)");
        assert!(bad.is_empty(), "{name}: {} of {n} `break if`s read something else, e.g. {:?}", bad.len(), &bad[..bad.len().min(3)]);
    }
}

#[test]
fn the_check_catches_naga_as_it_comes() {
    // Without the hoisting, naga's `break if`s read expressions (what Metal
    // gets wrong), and the check above must see them.
    for (name, spv) in spvs() {
        let wgsl = spirv_to_wgsl_with(&spv, false).unwrap();
        let (n, bad) = unhoisted_break_ifs(&wgsl);
        assert!(n > 0 && !bad.is_empty(), "{name}: {n} `break if`s, none unhoisted");
    }
}
