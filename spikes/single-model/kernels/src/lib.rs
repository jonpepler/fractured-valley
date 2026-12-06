//! The GPU entry point: one thread per face, calling the shared physics.
#![cfg_attr(target_arch = "spirv", no_std)]

use spirv_std::glam::UVec3;
use spirv_std::spirv;

/// params: [ambient lo, ambient hi, faces].
#[spirv(compute(threads(64)))]
pub fn faces_main(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 0)] params: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] sides: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] cells: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 3)] jobs: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 4)] out: &mut [u32],
) {
    let t = (id.x + id.y * 65535 * 64) as usize;
    if t >= params[2] as usize { return }
    phys::face_job(t, sides, cells, jobs, fvm::I::from_words(params[0], params[1]), out);
}
