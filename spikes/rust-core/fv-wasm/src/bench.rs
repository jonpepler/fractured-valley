//! One fixed fire scene, timed the same way natively and in a browser: the
//! generated valley with a dry log-cabin crib by its lone tree (as the
//! page's stills put it), lit at its kindling bed by a held flame that moves
//! round the bed. `warm` ticks run first, then `ticks` are timed, by phase.
//!   natively: cargo run --release -p fv-wasm --features phase-timing,fv-core/parallel --example crib_bench -- 50 600 50
//!   in a page: `crib_bench(50, 600, 50)` from either wasm build.
use crate::sandbox::Sandbox;
use wasm_bindgen::prelude::*;

/// The crib's kindling bed (box cells) for a valley width, as the stills
/// script's `CRIB`.
pub fn crib_at(metres: u32) -> Option<[i32; 3]> {
    match metres { 50 => Some([187, 243, 79]), 100 => Some([435, 491, 79]), _ => None }
}

/// The scene up to tick `warm`: the valley, the crib put down, the flame
/// held for 200 ticks (50 at each of four spots round the bed), then left.
pub fn crib_scene(metres: u32, warm: u32) -> Result<Sandbox, JsError> {
    let [px, py, pz] = crib_at(metres).ok_or_else(|| JsError::new("crib_bench: 50 or 100 m"))?;
    let mut s = Sandbox::generated(metres, 7)?;
    let (kd, wd) = (fv_core::substance::KINDLING, fv_core::substance::WOOD);
    for j in -4..4 { for i in -4..4 { if (i + j) % 2 == 0 { s.put_box(px + i, py + j, pz, px + i, py + j, pz, "solid", kd, true, 0, 15.0)?; } } }
    for l in 1..=6 {
        for k in [-8, -4, 0, 4] {
            if l % 2 == 1 { s.put_box(px - 8, py + k, pz + l, px + 7, py + k + 1, pz + l, "solid", wd, true, 0, 15.0)?; }
            else { s.put_box(px + k, py - 8, pz + l, px + k + 1, py + 7, pz + l, "solid", wd, true, 0, 15.0)?; }
        }
    }
    for k in 0..warm { tick(&mut s, k, [px, py, pz]); }
    Ok(s)
}

/// One tick of the scene from tick `k` (the flame held for the first 200).
/// Returns the step's ms.
pub fn tick(s: &mut Sandbox, k: u32, [px, py, pz]: [i32; 3]) -> f64 {
    const SPOTS: [[i32; 2]; 4] = [[-2, -2], [2, 2], [-2, 2], [2, -2]];
    if k < 200 {
        let sp = SPOTS[(k as usize / 50) % 4];
        for d in 0..9 { s.heat(px + sp[0] + d % 3 - 1, py + sp[1] + d / 3 - 1, pz, 500); }
    }
    s.step(1)
}

/// Runs the scene to `warm`, then times `ticks` more. JSON: the mean ms per
/// tick in all and by phase (with `phase-timing`; else zeros), the cells,
/// and every timed tick's hash (to check against the native build).
#[wasm_bindgen]
pub fn crib_bench(metres: u32, warm: u32, ticks: u32) -> Result<String, JsError> {
    let mut s = crib_scene(metres, warm)?;
    let at = crib_at(metres).unwrap();
    let mut ms = 0.0;
    let mut phases = [0.0f64; crate::sandbox::PHASES];
    let mut hashes = Vec::new();
    for k in warm..warm + ticks {
        ms += tick(&mut s, k, at);
        for (a, b) in phases.iter_mut().zip(s.phase_ms()) { *a += b }
        hashes.push(format!("\"{}\"", s.hash()));
    }
    let n = ticks.max(1) as f64;
    let names = crate::sandbox::PHASE_NAMES;
    let parts: Vec<String> = names.iter().zip(phases).map(|(k, v)| format!("\"{k}\":{:.3}", v / n)).collect();
    Ok(format!("{{\"metres\":{metres},\"warm\":{warm},\"ticks\":{ticks},\"ms\":{:.3},\"phases\":{{{}}},\"cells\":{},\"hashes\":[{}]}}",
        ms / n, parts.join(","), s.sim().world.cells.len(), hashes.join(",")))
}
