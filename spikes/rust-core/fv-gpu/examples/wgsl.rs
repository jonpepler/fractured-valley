//! Writes the engine's shaders as the graphics card gets them, constants and
//! all, for `ci/shaders/chrome.mjs`: `cargo run -p fv-gpu --example wgsl -- DIR`.
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder to write to"));
    for (name, code) in [("diffuse", fv_gpu::shader_source()), ("pool", fv_gpu::pool::pool_shader_source()), ("rad", fv_gpu::rad::rad_shader_source()), ("edge", fv_gpu::edge_shader_source())] {
        std::fs::write(dir.join(format!("{name}.wgsl")), code).unwrap();
    }
}
