//! Prints the pinned determinism hashes. Built natively and for wasm32 (run under node), the
//! output must be identical: `tools/wasm-hashes.sh`.
fn main() {
    let threads = if cfg!(target_arch = "wasm32") { 1 } else { 4 };
    for (name, h) in fv_mind_lab::hashes::runs(threads).into_iter().chain(fv_mind_lab::hashes::people_runs(threads)).chain(fv_mind_lab::hashes::danger_runs(threads)).chain(fv_mind_lab::hashes::hunt_runs(threads)).chain(fv_mind_lab::hashes::stage4_runs(threads)).chain(fv_mind_lab::hashes::village_runs()).chain(fv_mind_lab::hashes::stage5_runs()).chain(fv_mind_lab::hashes::year_runs()).chain(fv_mind_lab::hashes::round3_runs()).chain(fv_mind_lab::hashes::habits_s1_runs()).chain(fv_mind_lab::hashes::habits_s3_runs()).chain(fv_mind_lab::hashes::checkpoint_runs()).chain(fv_mind_lab::hashes::wild_runs()).chain(fv_mind_lab::hashes::sleep_pace_runs()).chain(fv_mind_lab::hashes::place_cap_runs()).chain(fv_mind_lab::hashes::save_runs()).chain(fv_mind_lab::hashes::sleep_debt_runs()).chain(fv_mind_lab::hashes::stand_runs()).chain(fv_mind_lab::hashes::forage_runs()).chain(fv_mind_lab::hashes::night_fade_runs()) { println!("{h:#018x}  {name}"); }
}
