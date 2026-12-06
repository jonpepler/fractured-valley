//! The shared phase gives fv-core's bits on every face, on the CPU (both
//! arithmetics) and, through rust-gpu → naga → WGSL, on the GPU.
use host::*;

#[test]
fn constants_are_fv_cores() {
    use fv_core::{substance::*, transport::*, units::*, world::TICK};
    use phys::c;
    for k in 0..7 { assert_eq!(c::GAS_SH[k] as i64, GAS_SPECIFIC_HEAT[k].0) }
    assert_eq!(c::VAPOUR, Gas::Vapour as usize);
    assert_eq!(c::LATENT as i64, LATENT_HEAT_VAPOUR.0);
    assert_eq!(c::TICK as i64, TICK.0);
    assert_eq!(c::CELL_MM as i64, CELL_MM);
    assert_eq!(c::FLAME_LEAN as i64, FLAME_LEAN_PERMILLE);
    assert_eq!(c::FLAME_CONTACT as i64, FLAME_CONTACT.0);
    assert_eq!(c::FLAME_FACE_G as i64, FLAME_FACE_G);
    assert_eq!(c::FILM as i64, FILM.0);
    assert_eq!(c::STILL_MIX as i64, STILL_MIX_UL);
    assert_eq!(c::TURB_MIX as i64, TURBULENT_MIX_NL_PER_MM_S);
    assert_eq!(c::MIX_QUANTUM as i64, MIX_QUANTUM_UL);
    assert_eq!(c::SEEP as i64, SEEP_DIVISOR);
    assert_eq!(c::ENTRAINMENT as i64, ENTRAINMENT_PERMILLE);
    let _ = Energy::ZERO;
}

#[test]
fn every_face_matches_fv_core_on_the_cpu() {
    for d in [campfire_data(), valley_data()] {
        let out = run_cpu(&d);
        assert_eq!(differing(&d, &out), 0, "{}", d.name);
        // The scenes exercise every path.
        let flags = |w: usize| (0..d.faces).filter(|&t| d.expected[t * 21 + w] != 0 || d.expected[t * 21 + w + 1] != 0).count();
        assert!(flags(0) > 0 && flags(2) > 0 && flags(4) > 0, "{}: conduction, carried heat and gas all move", d.name);
        if d.name == "campfire" { assert!(flags(18) > 0, "flame contact happens") }
    }
}

#[test]
fn every_face_matches_fv_core_on_the_gpu() {
    let g = match gpu() { Ok(g) => g, Err(e) => { if std::env::var_os("FV_GPU_REQUIRED").is_some() { panic!("{e}") } eprintln!("skipped: {e}"); return } };
    let wgsl = spirv_to_wgsl(&std::fs::read(spv_path()).expect("kernels.spv")).unwrap();
    for d in [campfire_data(), valley_data()] {
        assert_eq!(differing(&d, &g.run(&wgsl, &d, 1).out), 0, "{}: rust-gpu's", d.name);
        assert_eq!(differing(&d, &g.run(&handwritten_wgsl(), &d, 1).out), 0, "{}: fv-gpu's", d.name);
    }
}
