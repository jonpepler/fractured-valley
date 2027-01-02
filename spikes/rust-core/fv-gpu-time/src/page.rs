//! What the page (`web/page.html`) calls. It runs in a worker, so the CPU's
//! ticks don't hold the page up.

use crate::scenes::SCENES;
use fv_gpu::wait::Instant;
use js_sys::{Array, Function, Promise};
use std::sync::OnceLock;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    /// The page's own: shows why the run stopped (a panic ends the module).
    #[wasm_bindgen(js_name = fvStopped)]
    fn stopped(why: &str);
}

/// Nanoseconds since the first asked, for the phases' clock.
fn clock() -> u128 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos()
}

#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|p| stopped(&p.to_string())));
    let _ = fv_core::sim::CLOCK.set(clock);
}

/// How many valleys there are to time.
#[wasm_bindgen]
pub fn valleys() -> usize { SCENES.len() }

/// Times valley `i` for at most `ticks`, calling `say` with each step's words and awaiting what
/// it gives. Gives the card's lines, the table, whether the two worlds were
/// the same throughout, and whether the card did all of every tick, or any.
#[wasm_bindgen]
pub async fn time_valley(i: usize, ticks: u32, say: Function) -> Result<Array, JsValue> {
    let mut scene = SCENES[i];
    scene.ticks = scene.ticks.min(ticks as u64);
    let r = crate::time(&scene, async |s: String| {
        if let Ok(p) = say.call1(&JsValue::NULL, &s.into()) { let _ = JsFuture::from(Promise::resolve(&p)).await; }
    }).await.map_err(|e| JsValue::from_str(&e))?;
    Ok(Array::of5(&(&r.card).into(), &r.text().into(), &r.same().into(), &r.all_on_card().into(), &r.any_on_card().into()))
}

/// Times valley `i` on the processor alone, and gives its table.
#[wasm_bindgen]
pub async fn time_valley_cpu(i: usize, ticks: u32, say: Function) -> String {
    let mut scene = SCENES[i];
    scene.ticks = scene.ticks.min(ticks as u64);
    crate::time_cpu(&scene, async |s: String| {
        if let Ok(p) = say.call1(&JsValue::NULL, &s.into()) { let _ = JsFuture::from(Promise::resolve(&p)).await; }
    }).await
}

/// The page's last line ([`crate::last_words`]).
#[wasm_bindgen]
pub fn last_words(same: bool, all: bool, any: bool) -> String { crate::last_words(same, all, any).into() }
