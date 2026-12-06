//! The u32-word version (what the GPU runs): an `I` is two words, a `W`
//! four, two's complement, lowest word first. Only u32 operations, so
//! rust-gpu emits no 64-bit types and naga's WGSL is valid WebGPU. Same
//! algorithms and fast paths as fv-gpu's hand-written common.wgsl.

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct I { lo: u32, hi: u32 }
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct W { x: u32, y: u32, z: u32, w: u32 }

const SIGN: u32 = 0x8000_0000;

impl I {
    pub const ZERO: I = I { lo: 0, hi: 0 };
    #[inline] pub fn from_words(lo: u32, hi: u32) -> I { I { lo, hi } }
    #[inline] pub fn lo(self) -> u32 { self.lo }
    #[inline] pub fn hi(self) -> u32 { self.hi }
}
#[cfg(not(target_arch = "spirv"))]
impl I {
    pub fn to_i64(self) -> i64 { ((self.hi as u64) << 32 | self.lo as u64) as i64 }
    pub fn from_i64(v: i64) -> I { I { lo: v as u32, hi: (v as u64 >> 32) as u32 } }
}
#[cfg(not(target_arch = "spirv"))]
impl W {
    pub fn to_i128(self) -> i128 { ((self.w as u128) << 96 | (self.z as u128) << 64 | (self.y as u128) << 32 | self.x as u128) as i128 }
    pub fn from_i128(v: i128) -> W { let u = v as u128; W { x: u as u32, y: (u >> 32) as u32, z: (u >> 64) as u32, w: (u >> 96) as u32 } }
}

/// a / d for u32 with no panic path (d is never 0 here; 0 gives 0).
#[inline] fn q32(a: u32, d: u32) -> u32 { match a.checked_div(d) { Some(q) => q, None => 0 } }
#[inline] fn b2u(b: bool) -> u32 { if b { 1 } else { 0 } }
#[inline] pub fn i(v: i32) -> I { I { lo: v as u32, hi: if v < 0 { 0xffff_ffff } else { 0 } } }
#[inline] pub fn neg(a: I) -> I { let lo = (!a.lo).wrapping_add(1); I { lo, hi: (!a.hi).wrapping_add(b2u(lo == 0)) } }
#[inline] pub fn add(a: I, b: I) -> I { let lo = a.lo.wrapping_add(b.lo); I { lo, hi: a.hi.wrapping_add(b.hi).wrapping_add(b2u(lo < a.lo)) } }
#[inline] pub fn sub(a: I, b: I) -> I { I { lo: a.lo.wrapping_sub(b.lo), hi: a.hi.wrapping_sub(b.hi).wrapping_sub(b2u(a.lo < b.lo)) } }
#[inline] pub fn isneg(a: I) -> bool { a.hi & SIGN != 0 }
#[inline] pub fn iszero(a: I) -> bool { a.lo | a.hi == 0 }
#[inline] pub fn lt(a: I, b: I) -> bool { if a.hi != b.hi { (a.hi as i32) < (b.hi as i32) } else { a.lo < b.lo } }
#[inline] pub fn le(a: I, b: I) -> bool { !lt(b, a) }
#[inline] pub fn gt0(a: I) -> bool { !isneg(a) && !iszero(a) }
#[inline] pub fn min(a: I, b: I) -> I { if lt(a, b) { a } else { b } }
#[inline] pub fn max(a: I, b: I) -> I { if lt(b, a) { a } else { b } }
#[inline] pub fn abs(a: I) -> I { if isneg(a) { neg(a) } else { a } }
#[inline] fn ult(a: I, b: I) -> bool { a.hi < b.hi || (a.hi == b.hi && a.lo < b.lo) }

/// 32 × 32 → 64, unsigned, through 16-bit halves.
#[inline]
pub fn mul32w(a: u32, b: u32) -> I {
    let (a0, a1, b0, b1) = (a & 0xffff, a >> 16, b & 0xffff, b >> 16);
    let (p00, p01, p10, p11) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
    let mid = (p00 >> 16) + (p01 & 0xffff) + (p10 & 0xffff);
    I { lo: (p00 & 0xffff) | (mid << 16), hi: p11.wrapping_add(p01 >> 16).wrapping_add(p10 >> 16).wrapping_add(mid >> 16) }
}
/// The low 64 bits of a × b.
#[inline]
pub fn mul(a: I, b: I) -> I {
    let p = mul32w(a.lo, b.lo);
    I { lo: p.lo, hi: p.hi.wrapping_add(a.lo.wrapping_mul(b.hi)).wrapping_add(a.hi.wrapping_mul(b.lo)) }
}
#[inline] pub fn muli(a: I, b: i32) -> I { mul(a, i(b)) }

// ── 128 bits ─────────────────────────────────────────────────────────────
#[inline] pub fn widen(a: I) -> W { let s = if isneg(a) { 0xffff_ffff } else { 0 }; W { x: a.lo, y: a.hi, z: s, w: s } }
#[inline] pub fn narrow(a: W) -> I { I { lo: a.x, hi: a.y } }
#[inline] fn wnot(a: W) -> W { W { x: !a.x, y: !a.y, z: !a.z, w: !a.w } }
#[inline]
fn wneg(a: W) -> W {
    let mut r = wnot(a);
    r.x = r.x.wrapping_add(1);
    if r.x == 0 { r.y = r.y.wrapping_add(1); if r.y == 0 { r.z = r.z.wrapping_add(1); if r.z == 0 { r.w = r.w.wrapping_add(1) } } }
    r
}
#[inline] fn wisneg(a: W) -> bool { a.w & SIGN != 0 }
#[inline] fn wabs(a: W) -> W { if wisneg(a) { wneg(a) } else { a } }
#[inline]
pub fn wadd(a: W, b: W) -> W {
    let x = a.x.wrapping_add(b.x); let c = b2u(x < a.x);
    let y0 = a.y.wrapping_add(b.y); let y = y0.wrapping_add(c); let c = b2u(y0 < a.y || y < y0);
    let z0 = a.z.wrapping_add(b.z); let z = z0.wrapping_add(c); let c = b2u(z0 < a.z || z < z0);
    W { x, y, z, w: a.w.wrapping_add(b.w).wrapping_add(c) }
}
#[inline] pub fn wsub(a: W, b: W) -> W { wadd(a, wneg(b)) }
/// Unsigned 64 × 64 → 128.
#[inline(never)]
fn umulw(a: I, b: I) -> W {
    let p0 = mul32w(a.lo, b.lo); let p1 = mul32w(a.lo, b.hi); let p2 = mul32w(a.hi, b.lo); let p3 = mul32w(a.hi, b.hi);
    let s1 = add(add(I { lo: p0.hi, hi: 0 }, I { lo: p1.lo, hi: 0 }), I { lo: p2.lo, hi: 0 });
    let s2 = add(add(add(I { lo: p1.hi, hi: 0 }, I { lo: p2.hi, hi: 0 }), I { lo: p3.lo, hi: 0 }), I { lo: s1.hi, hi: 0 });
    W { x: p0.lo, y: s1.lo, z: s2.lo, w: p3.hi.wrapping_add(s2.hi) }
}
/// Signed i64 × i64 → i128.
#[inline(never)]
pub fn mulw(a: I, b: I) -> W {
    let (ua, ub) = (abs(a), abs(b));
    let r = if ua.hi == 0 && ub.hi == 0 { let p = mul32w(ua.lo, ub.lo); W { x: p.lo, y: p.hi, z: 0, w: 0 } } else { umulw(ua, ub) };
    if isneg(a) != isneg(b) { wneg(r) } else { r }
}

#[inline]
fn clz32(v: u32) -> u32 {
    if v == 0 { return 32 }
    let (mut n, mut x) = (0u32, v);
    if x & 0xffff_0000 == 0 { n += 16; x <<= 16 }
    if x & 0xff00_0000 == 0 { n += 8; x <<= 8 }
    if x & 0xf000_0000 == 0 { n += 4; x <<= 4 }
    if x & 0xc000_0000 == 0 { n += 2; x <<= 2 }
    if x & 0x8000_0000 == 0 { n += 1 }
    n
}
#[inline] fn clz64(a: I) -> u32 { if a.hi != 0 { clz32(a.hi) } else { 32 + clz32(a.lo) } }
#[inline]
fn shl64(a: I, s: u32) -> I {
    if s == 0 { return a }
    if s >= 32 { return I { lo: 0, hi: a.lo << (s - 32) } }
    I { lo: a.lo << s, hi: (a.hi << s) | (a.lo >> (32 - s)) }
}
/// Unsigned 64 / d, 0 < d < 2¹⁶: four 16-bit digits, each a native divide.
#[inline(never)]
fn udiv64_small(n: I, d: u32) -> I {
    if n.hi == 0 { return I { lo: q32(n.lo, d), hi: 0 } }
    let c3 = n.hi >> 16; let q3 = q32(c3, d); let r = c3 - q3 * d;
    let c2 = (r << 16) | (n.hi & 0xffff); let q2 = q32(c2, d); let r = c2 - q2 * d;
    let c1 = (r << 16) | (n.lo >> 16); let q1 = q32(c1, d); let r = c1 - q1 * d;
    let c0 = (r << 16) | (n.lo & 0xffff); let q0 = q32(c0, d);
    I { lo: (q1 << 16) | q0, hi: (q3 << 16) | q2 }
}
/// Unsigned 64 / 64, truncating (d ≠ 0).
#[inline(never)]
fn udiv64(n: I, d: I) -> I {
    if n.hi == 0 && d.hi == 0 { return I { lo: q32(n.lo, d.lo), hi: 0 } }
    if d.hi == 0 && d.lo < 65536 { return udiv64_small(n, d.lo) }
    if ult(n, d) { return I::ZERO }
    let span = clz64(d) - clz64(n);
    let mut r = n;
    let mut q = I::ZERO;
    let mut dd = shl64(d, span);
    let mut k = 0u32;
    while k <= span {
        let s = span - k;
        if !ult(r, dd) { r = sub(r, dd); if s >= 32 { q.hi |= 1 << (s - 32) } else { q.lo |= 1 << s } }
        dd = I { lo: (dd.lo >> 1) | (dd.hi << 31), hi: dd.hi >> 1 };
        k += 1;
    }
    q
}
#[inline]
fn wword(a: W, k: u32) -> u32 { if k == 0 { a.x } else if k == 1 { a.y } else if k == 2 { a.z } else { a.w } }
#[inline]
fn wset(a: &mut W, k: u32, v: u32) { if k == 0 { a.x |= v } else if k == 1 { a.y |= v } else if k == 2 { a.z |= v } else { a.w |= v } }
#[inline]
fn wclz(a: W) -> u32 {
    if a.w != 0 { clz32(a.w) } else if a.z != 0 { 32 + clz32(a.z) } else if a.y != 0 { 64 + clz32(a.y) } else { 96 + clz32(a.x) }
}
#[inline]
fn wult(a: W, b: W) -> bool {
    if a.w != b.w { return a.w < b.w }
    if a.z != b.z { return a.z < b.z }
    if a.y != b.y { return a.y < b.y }
    a.x < b.x
}
#[inline]
fn wshl(a: W, s: u32) -> W {
    let mut r = a;
    let mut k = s;
    while k >= 32 { r = W { x: 0, y: r.x, z: r.y, w: r.z }; k -= 32 }
    if k == 0 { return r }
    W { x: r.x << k, y: (r.y << k) | (r.x >> (32 - k)), z: (r.z << k) | (r.y >> (32 - k)), w: (r.w << k) | (r.z >> (32 - k)) }
}
#[inline]
fn wshr1(a: W) -> W { W { x: (a.x >> 1) | (a.y << 31), y: (a.y >> 1) | (a.z << 31), z: (a.z >> 1) | (a.w << 31), w: a.w >> 1 } }
/// Unsigned 128 / d, 0 < d < 2¹⁶: long division in 16-bit digits.
#[inline(never)]
fn udivw_small(n: W, d: u32) -> W {
    if n.y == 0 && n.z == 0 && n.w == 0 { return W { x: q32(n.x, d), y: 0, z: 0, w: 0 } }
    let mut q = W::default();
    let mut r = 0u32;
    let top = (127 - wclz(n)) / 16;
    let mut j = top as i32;
    while j >= 0 {
        let w = j as u32 / 2; let sh = 16 * (j as u32 % 2);
        let cur = (r << 16) | ((wword(n, w) >> sh) & 0xffff);
        let ql = q32(cur, d);
        r = cur - ql * d;
        wset(&mut q, w, ql << sh);
        j -= 1;
    }
    q
}
/// Unsigned 128 / 128, truncating (d ≠ 0).
#[inline(never)]
fn udivw(n: W, d: W) -> W {
    if d.y == 0 && d.z == 0 && d.w == 0 && d.x < 65536 { return udivw_small(n, d.x) }
    if n.z == 0 && n.w == 0 && d.z == 0 && d.w == 0 { let q = udiv64(I { lo: n.x, hi: n.y }, I { lo: d.x, hi: d.y }); return W { x: q.lo, y: q.hi, z: 0, w: 0 } }
    if wult(n, d) { return W::default() }
    let span = wclz(d) - wclz(n);
    let mut r = n;
    let mut q = W::default();
    let mut dd = wshl(d, span);
    let mut k = 0u32;
    while k <= span {
        let s = span - k;
        if !wult(r, dd) { r = wsub(r, dd); wset(&mut q, s / 32, 1 << (s % 32)) }
        dd = wshr1(dd);
        k += 1;
    }
    q
}
/// i128 / i128, truncating toward zero.
#[inline(never)]
pub fn wdiv(n: W, d: W) -> W { let q = udivw(wabs(n), wabs(d)); if wisneg(n) != wisneg(d) { wneg(q) } else { q } }
/// i64 / i64, truncating toward zero.
#[inline(never)]
pub fn div(n: I, d: I) -> I { let q = udiv64(abs(n), abs(d)); if isneg(n) != isneg(d) { neg(q) } else { q } }
#[inline] pub fn divi(n: I, d: i32) -> I { div(n, i(d)) }
#[inline]
fn udiv64_any(n: I, d: I) -> I { if d.hi == 0 && d.lo < 65536 { udiv64_small(n, d.lo) } else { udiv64(n, d) } }
#[inline] fn signed(q: I, neg_: bool) -> I { if neg_ { neg(q) } else { q } }
/// a × b / d through 128 bits, narrowed to 64; a 32 × 32 fast path.
#[inline(never)]
pub fn mul_div(a: I, b: I, d: I) -> I {
    let (ua, ub, ud) = (abs(a), abs(b), abs(d));
    if ua.hi == 0 && ub.hi == 0 {
        let n = (isneg(a) != isneg(b)) != isneg(d);
        return signed(udiv64_any(mul32w(ua.lo, ub.lo), ud), n);
    }
    narrow(wdiv(mulw(a, b), widen(d)))
}
/// a × b / d1 / d2 (d1, d2 > 0), each step truncating.
#[inline(never)]
pub fn mul_div2(a: I, b: I, d1: I, d2: I) -> I {
    let (ua, ub) = (abs(a), abs(b));
    if ua.hi == 0 && ub.hi == 0 {
        return signed(udiv64_any(udiv64_any(mul32w(ua.lo, ub.lo), d1), d2), isneg(a) != isneg(b));
    }
    narrow(wdiv(wdiv(mulw(a, b), widen(d1)), widen(d2)))
}
/// Exact ⌊√v⌋ for v ≥ 0 (0 for v ≤ 0), below 2⁶⁴.
#[inline(never)]
pub fn isqrt(v: I) -> I {
    if isneg(v) || iszero(v) { return I::ZERO }
    if v.hi == 0 {
        let mut x = v.lo;
        let mut r = 0u32;
        let mut bit = 1u32 << 30;
        while bit > x { bit >>= 2 }
        while bit != 0 {
            if x >= r + bit { x -= r + bit; r = (r >> 1) + bit } else { r >>= 1 }
            bit >>= 2;
        }
        return I { lo: r, hi: 0 };
    }
    let mut r = 0u32;
    let mut b = 31i32;
    while b >= 0 {
        let c = r | (1u32 << b as u32);
        if !ult(v, mul32w(c, c)) { r = c }
        b -= 1;
    }
    I { lo: r, hi: 0 }
}

/// a × 2³² / d, truncating: a shift and a 64-bit divide when |a| < 2³²
/// (the usual case), else the 128-bit path. Same bits as `mul_div(a, 2³², d)`.
#[inline(never)]
pub fn shl32_div(a: I, d: I) -> I {
    let (ua, ud) = (abs(a), abs(d));
    if ua.hi == 0 {
        return signed(udiv64(I { lo: 0, hi: ua.lo }, ud), isneg(a) != isneg(d));
    }
    narrow(wdiv(mulw(a, I { lo: 0, hi: 1 }), widen(d)))
}
