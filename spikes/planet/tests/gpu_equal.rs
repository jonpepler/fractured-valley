//! The GPU tick equals the CPU tick bit for bit.
//! VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release --test gpu_equal
use planet::*;

#[test]
fn gpu_matches_cpu() {
    let mut p = Planet::new(Params::new(7));
    // start from a spun-up state so every branch (convection, ice, rivers) is live
    for _ in 0..20 * TPD { p.step() }
    let mut g = match gpu::Gpu::new(&p) {
        Ok(g) => g,
        Err(e) => panic!("no GPU: {e} (install mesa-vulkan-drivers and set VK_ICD_FILENAMES)"),
    };
    eprintln!("adapter: {}", g.adapter);
    for (k, ticks) in [1i64, 7, 300, TPD].into_iter().enumerate() {
        for _ in 0..ticks { p.step() }
        g.run(ticks);
        let (s, o) = g.read();
        assert_eq!(s, p.s, "state differs after round {k}");
        assert_eq!(o, p.out, "per-cell results differ after round {k}");
    }
}
