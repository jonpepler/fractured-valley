//! The per-operation fuzz entry point: one thread per operand set, every
//! fvm word routine on it (fvm::probe::ops), so the host can compare each
//! operation on its own against the CPU.
#![cfg_attr(target_arch = "spirv", no_std)]

use spirv_std::glam::UVec3;
use spirv_std::spirv;

/// params: [operand sets].
#[spirv(compute(threads(64)))]
pub fn ops_main(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 0)] params: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] inp: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] out: &mut [u32],
) {
    let t = (id.x + id.y * 65535 * 64) as usize;
    if t >= params[0] as usize { return }
    #[cfg(target_arch = "spirv")]
    fvm::probe::ops(t, inp, out);
    #[cfg(not(target_arch = "spirv"))]
    fvm::soft::probe::ops(t, inp, out);
}
