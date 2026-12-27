//! Writes the planet's shader as the graphics card gets it, for
//! `ci/shaders/chrome.mjs`: `cargo run --example wgsl -- DIR`.
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder to write to"));
    std::fs::write(dir.join("planet.wgsl"), planet::gpu::shader_source(&planet::Planet::new(planet::Params::new(7)).f)).unwrap();
}
