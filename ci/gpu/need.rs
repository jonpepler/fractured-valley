// What a test does when there is no graphics adapter: it fails. A GPU test
// that returns early without one says "ok" and has checked nothing (lead,
// 24 Dec 2026). Every GPU test takes its adapter through `need`:
//
//   #[path = "<up to the repo>/ci/gpu/need.rs"] mod need_gpu;
//   let Some(g) = need_gpu::need(Gpu::new()) else { return };
//
// No GPU? Mesa's software one will do (Debian: mesa-vulkan-drivers):
//   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test ...
// On a machine that can't run even that, FV_ALLOW_NO_GPU=1 lets these tests
// by unchecked. CI never sets it (ci/coverage/check.mjs fails if a workflow
// does, or if a test has its own way of skipping).
#![allow(dead_code)]

/// Whether this machine is allowed to have no GPU.
pub fn optional() -> bool { std::env::var_os("FV_ALLOW_NO_GPU").is_some_and(|v| v == "1") }

/// The adapter, or a failure; `None` only where FV_ALLOW_NO_GPU=1.
#[track_caller]
pub fn need<T, E: std::fmt::Display>(gpu: Result<T, E>) -> Option<T> {
    match gpu {
        Ok(g) => Some(g),
        Err(e) if optional() => { eprintln!("NOT CHECKED (FV_ALLOW_NO_GPU=1): {e}"); None }
        Err(e) => panic!("this test needs a GPU: {e}. Mesa's software one will do: install mesa-vulkan-drivers and set VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json. To let it by unchecked, set FV_ALLOW_NO_GPU=1"),
    }
}
