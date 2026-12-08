//! The per-operation fuzz (`host -- ops`): N operand sets from a fixed seed,
//! every fvm word routine on each (ops/'s `ops_main` on the GPU,
//! `fvm::soft::probe::ops` on the CPU), checked against each other and
//! against native i64/i128. Finds which routine a GPU miscompiles.
use fvm::soft::probe::{IN_WORDS, NAMES, OPS, OUT_WORDS};

fn next(s: &mut u64) -> u64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; *s }

/// An i64 of every size that matters to the word routines: small, near 2¹⁶,
/// 2³¹, 2³², 2⁴⁸, 2⁶³, random of every width; either sign.
fn operand(s: &mut u64) -> i64 {
    let r = next(s);
    let k = (next(s) % 64) as i64;
    let v = match r % 10 {
        0 => (r >> 8) as i64 % 1000,
        1 => 65536 + ((r >> 8) % 5) as i64 - 2,
        2 => (1i64 << 31) + k - 32,
        3 => (1i64 << 32) + k - 32,
        4 => (r >> 8) as u32 as i64,
        5 => (r >> 16) as i64 & 0xffff_ffff_ffff,
        6 => i64::MAX - k,
        7 => i64::MIN + k,
        8 => [0, 1, -1, 2, 65535, 65536, u32::MAX as i64, 1 << 32, i64::MAX / 3, 1 << 62][(r >> 8) as usize % 10],
        _ => r as i64 >> (next(s) % 64),
    };
    if next(s) % 2 == 0 { v } else { v.wrapping_neg() }
}

/// An i128: products and widened i64s (what face_job divides), edges near
/// 2⁶⁴/2⁹⁶/2¹²⁷, and random of every width.
fn wide(s: &mut u64) -> i128 {
    let r = next(s);
    let k = (next(s) % 64) as i128;
    let v = match r % 7 {
        0 => operand(s) as i128 * operand(s) as i128,
        1 => operand(s) as i128,
        2 => (1i128 << 64) + k - 32,
        3 => (1i128 << 96) + k - 32,
        4 => [i128::MIN, i128::MAX, 0, 1, -1, u64::MAX as i128, 1 << 127 >> 1][(r >> 8) as usize % 7],
        5 => ((next(s) as u128) << 64 | next(s) as u128) as i128,
        _ => (((next(s) as u128) << 64 | next(s) as u128) as i128) >> (next(s) % 128),
    };
    if next(s) % 2 == 0 { v } else { v.wrapping_neg() }
}

fn nz(v: i64) -> i64 { if v == 0 { 1 } else { v } }

/// N operand sets (IN_WORDS each) from a fixed seed. Divisors are never 0;
/// shift amounts sweep every value.
pub fn operands(n: usize, seed: u64) -> Vec<u32> {
    let mut s = seed | 1;
    let mut v = Vec::with_capacity(n * IN_WORDS);
    for t in 0..n {
        let (a, b, d, e) = (operand(&mut s), operand(&mut s), nz(operand(&mut s)), nz(operand(&mut s)));
        let r = next(&mut s);
        let ds = match r % 4 { 0 => [1u32, 2, 3, 7, 10, 255, 256, 1000, 65535, 65534][(r >> 8) as usize % 10], _ => 1 + (r >> 8) as u32 % 65535 };
        let (nn, mut m) = (wide(&mut s), wide(&mut s));
        if m == 0 { m = 1 }
        for x in [a, b, d, e] { v.push(x as u32); v.push((x as u64 >> 32) as u32) }
        v.extend([ds, (t % 64) as u32, (t % 128) as u32, 0]);
        for x in [nn, m] { let u = x as u128; v.extend([u as u32, (u >> 32) as u32, (u >> 64) as u32, (u >> 96) as u32]) }
    }
    v
}

fn w4(v: i128) -> [u32; 4] { let u = v as u128; [u as u32, (u >> 32) as u32, (u >> 64) as u32, (u >> 96) as u32] }
fn i4(v: i64) -> [u32; 4] { [v as u32, (v as u64 >> 32) as u32, 0, 0] }
fn n4(v: fvm::native::I) -> [u32; 4] { i4(v.to_i64()) }
fn nw4(v: fvm::native::W) -> [u32; 4] { w4(v.to_i128()) }

/// What native i64/i128 (fvm::native::wrapping, or plain Rust for the internal
/// routines) gives for each operation; None where it isn't defined.
pub fn native(inp: &[u32]) -> [Option<[u32; 4]>; OPS] {
    use fvm::native::wrapping as nv;
    let i64_ = |k: usize| ((inp[k + 1] as u64) << 32 | inp[k] as u64) as i64;
    let i128_ = |k: usize| ((inp[k + 3] as u128) << 96 | (inp[k + 2] as u128) << 64 | (inp[k + 1] as u128) << 32 | inp[k] as u128) as i128;
    let (a, b, d, e) = (i64_(0), i64_(2), i64_(4), i64_(6));
    let (ds, s, sw) = (inp[8], inp[9], inp[10]);
    let (n, m) = (i128_(12), i128_(16));
    let (na, nb, nd) = (nv::I::from_i64(a), nv::I::from_i64(b), nv::I::from_i64(d));
    let (ua, ud) = (a as u64, d as u64);
    let (un, um) = (n as u128, m as u128);
    let bit = |c: bool, k: u32| (c as u32) << k;
    let cmp = bit(a < b, 0) | bit(a <= b, 1) | bit(a > 0, 2) | bit(a < 0, 3) | bit(a == 0, 4) | bit(ua < b as u64, 5) | bit(un < um, 6) | bit(b < a, 7) | bit(true, 8);
    let clz = [(a as u32).leading_zeros(), ua.leading_zeros(), un.leading_zeros(), (a as u32).checked_div(b as u32).unwrap_or(0)];
    let div_ok = d != 0 && !(a == i64::MIN && d == -1);
    let dl = d as u32 as i32;
    let (ad, ae) = (d.wrapping_abs(), e.wrapping_abs());
    [
        Some(n4(nv::add(na, nb))), Some(n4(nv::sub(na, nb))), Some(n4(nv::neg(na))), Some(n4(nv::mul(na, nb))),
        Some(n4(nv::muli(na, b as u32 as i32))), Some(i4((a as u32 as u64 * b as u32 as u64) as i64)), Some(nw4(nv::mulw(na, nb))),
        Some(w4((ua as u128 * b as u64 as u128) as i128)),
        div_ok.then(|| n4(nv::div(na, nd))), (dl != 0).then(|| n4(nv::divi(na, dl))),
        Some(i4((ua / ds as u64) as i64)), (d != 0).then(|| i4((ua / ud) as i64)),
        Some(w4((un / ds as u128) as i128)), (m != 0).then(|| w4((un / um) as i128)),
        (m != 0 && !(n == i128::MIN && m == -1)).then(|| w4(n / m)),
        (d != 0).then(|| n4(nv::mul_div(na, nb, nd))),
        (ad > 0 && ae > 0).then(|| n4(nv::mul_div2(na, nb, nv::I::from_i64(ad), nv::I::from_i64(ae)))),
        (d != 0).then(|| n4(nv::shl32_div(na, nd))),
        Some(n4(nv::isqrt(na))), Some(i4((ua << s) as i64)), Some(w4((un << sw) as i128)), Some(w4((un >> 1) as i128)),
        Some(w4(n.wrapping_add(m))), Some(w4(n.wrapping_sub(m))), Some(w4(n.wrapping_neg())),
        Some(clz), Some([cmp, 0, 0, 0]),
        { let (x, y) = (nv::min(na, nb).to_i64(), nv::max(na, nb).to_i64()); Some([x as u32, (x as u64 >> 32) as u32, y as u32, (y as u64 >> 32) as u32]) },
        { let x = a.wrapping_abs(); Some([x as u32, (x as u64 >> 32) as u32, n as u32, (n as u128 >> 32) as u32]) },
        Some(nw4(nv::widen(na))),
        (d != 0).then(|| nw4(nv::wdiv(nv::mulw(na, nb), nv::widen(nd)))),
        { let (x, y) = (a as u32 as i32 as i64, nv::isqrt(nv::abs(na)).to_i64()); Some([x as u32, (x as u64 >> 32) as u32, y as u32, (y as u64 >> 32) as u32]) },
    ]
}

/// Mismatches of one source against another, per operation, with the first few.
pub struct Tally { pub count: [usize; OPS], pub shown: Vec<Vec<String>> }

impl Tally {
    pub fn new() -> Tally { Tally { count: [0; OPS], shown: vec![vec![]; OPS] } }
    pub fn note(&mut self, op: usize, inp: &[u32], got: &[u32], want: &[u32]) {
        self.count[op] += 1;
        if self.shown[op].len() < 3 {
            let h = |w: &[u32]| w.iter().rev().map(|x| format!("{x:08x}")).collect::<Vec<_>>().join("_");
            self.shown[op].push(format!("a={} b={} d={} e={} ds={} s={} sw={} n={} m={} | got {} want {}",
                h(&inp[0..2]), h(&inp[2..4]), h(&inp[4..6]), h(&inp[6..8]), inp[8], inp[9], inp[10], h(&inp[12..16]), h(&inp[16..20]), h(got), h(want)));
        }
    }
    pub fn total(&self) -> usize { self.count.iter().sum() }
    pub fn report(&self, title: &str) -> String {
        let mut r = format!("{title}: {} mismatches", self.total());
        for k in 0..OPS {
            if self.count[k] == 0 { continue }
            r += &format!("\n  {:<28} {}", NAMES[k], self.count[k]);
            for e in &self.shown[k] { r += &format!("\n      {e}") }
        }
        r
    }
}

/// Compares `got` (OUT_WORDS per set) against `want` set by set and op by op.
pub fn compare(t: &mut Tally, inp: &[u32], got: &[u32], want: &[u32], sets: usize) {
    for s in 0..sets {
        let i = &inp[s * IN_WORDS..(s + 1) * IN_WORDS];
        for k in 0..OPS {
            let o = s * OUT_WORDS + 4 * k;
            if got[o..o + 4] != want[o..o + 4] { t.note(k, i, &got[o..o + 4], &want[o..o + 4]) }
        }
    }
}

/// The CPU word routines on every set.
pub fn soft(inp: &[u32], sets: usize) -> Vec<u32> {
    let mut out = vec![0u32; sets * OUT_WORDS];
    for t in 0..sets { fvm::soft::probe::ops(t, inp, &mut out) }
    out
}

/// The CPU word routines against native, where native is defined.
pub fn soft_vs_native(inp: &[u32], soft: &[u32], sets: usize) -> Tally {
    let mut t = Tally::new();
    for s in 0..sets {
        let i = &inp[s * IN_WORDS..(s + 1) * IN_WORDS];
        for (k, w) in native(i).iter().enumerate() {
            let o = s * OUT_WORDS + 4 * k;
            if let Some(w) = w { if soft[o..o + 4] != w[..] { t.note(k, i, &soft[o..o + 4], w) } }
        }
    }
    t
}
