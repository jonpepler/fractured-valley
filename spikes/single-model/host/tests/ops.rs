//! The per-operation fuzz: fvm's word routines equal native i64/i128 on the
//! CPU, and ops.spv's `ops_main` gives the CPU's words on the GPU.
use host::*;
use fvm::soft::probe::{IN_WORDS, OUT_WORDS};

const N: usize = 1 << 17;

#[test]
fn every_op_matches_native_on_the_cpu() {
    let inp = ops::operands(N, 0x9E37_79B9_7F4A_7C15);
    let t = ops::soft_vs_native(&inp, &ops::soft(&inp, N), N);
    assert_eq!(t.total(), 0, "{}", t.report("CPU words vs native"));
}

#[test]
fn every_op_matches_the_cpu_on_the_gpu() {
    let g = match gpu() { Ok(g) => g, Err(e) => { if std::env::var_os("FV_GPU_REQUIRED").is_some() { panic!("{e}") } eprintln!("skipped: {e}"); return } };
    let wgsl = spirv_to_wgsl(&std::fs::read(ops_spv_path()).expect("ops.spv")).unwrap();
    let inp = ops::operands(N, 0x1234_5678_9abc_def1);
    let out = g.dispatch(&g.module(&wgsl), "ops_main", &[&[N as u32, 0, 0, 0], &inp], N, N * OUT_WORDS);
    let mut t = ops::Tally::new();
    ops::compare(&mut t, &inp, &out, &ops::soft(&inp, N), N);
    assert_eq!(t.total(), 0, "{}", t.report(&format!("GPU ({}) vs CPU words", g.name)));
    let _ = IN_WORDS;
}
