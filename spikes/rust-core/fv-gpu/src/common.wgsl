// The diffusion phase of fv-core (transport.rs: diffuse_face, gas_limits,
// diffuse_brick) as integer compute shaders, bit for bit.
//
// WGSL has no 64-bit integers, so an i64 is a vec2<u32> (x: low word, y:
// high word, two's complement) and an i128 is a vec4<u32> (x lowest). Every
// operation below gives exactly the bits Rust's i64/i128 give, wherever the
// CPU code doesn't overflow (where it would, the CPU panics). u32 arithmetic
// in WGSL is exactly specified (wrapping), so these are the same on every
// GPU.
//
// The constants (C_*) are prepended by the host from fv-core's own values.

alias I = vec2<u32>;
alias W = vec4<u32>;

const SIGN: u32 = 0x80000000u;

fn i_(v: i32) -> I { return I(bitcast<u32>(v), select(0u, 0xffffffffu, v < 0)); }
fn neg_(a: I) -> I { let lo = ~a.x + 1u; return I(lo, ~a.y + select(0u, 1u, lo == 0u)); }
fn add(a: I, b: I) -> I { let lo = a.x + b.x; return I(lo, a.y + b.y + select(0u, 1u, lo < a.x)); }
fn sub(a: I, b: I) -> I { return I(a.x - b.x, a.y - b.y - select(0u, 1u, a.x < b.x)); }
fn isneg(a: I) -> bool { return (a.y & SIGN) != 0u; }
fn iszero(a: I) -> bool { return (a.x | a.y) == 0u; }
fn eq(a: I, b: I) -> bool { return a.x == b.x && a.y == b.y; }
fn lt(a: I, b: I) -> bool { return select(a.x < b.x, bitcast<i32>(a.y) < bitcast<i32>(b.y), a.y != b.y); }
fn le(a: I, b: I) -> bool { return !lt(b, a); }
fn gt0(a: I) -> bool { return !isneg(a) && !iszero(a); }
fn mn(a: I, b: I) -> I { return select(b, a, lt(a, b)); }
fn mx(a: I, b: I) -> I { return select(b, a, lt(b, a)); }
fn abs_(a: I) -> I { return select(a, neg_(a), isneg(a)); }
fn ult(a: I, b: I) -> bool { return a.y < b.y || (a.y == b.y && a.x < b.x); }

// 32 × 32 → 64, unsigned, through 16-bit halves.
fn mul32w(a: u32, b: u32) -> I {
    let a0 = a & 0xffffu; let a1 = a >> 16u; let b0 = b & 0xffffu; let b1 = b >> 16u;
    let p00 = a0 * b0; let p01 = a0 * b1; let p10 = a1 * b0; let p11 = a1 * b1;
    let mid = (p00 >> 16u) + (p01 & 0xffffu) + (p10 & 0xffffu);
    return I((p00 & 0xffffu) | (mid << 16u), p11 + (p01 >> 16u) + (p10 >> 16u) + (mid >> 16u));
}
// The low 64 bits of a product: i64 × i64 when it doesn't overflow.
fn mul(a: I, b: I) -> I { let p = mul32w(a.x, b.x); return I(p.x, p.y + a.x * b.y + a.y * b.x); }
fn muli(a: I, b: i32) -> I { return mul(a, i_(b)); }

// ── 128 bits ──────────────────────────────────────────────────────────────
fn widen(a: I) -> W { let s = select(0u, 0xffffffffu, isneg(a)); return W(a.x, a.y, s, s); }
fn narrow(w: W) -> I { return w.xy; }
fn wneg(a: W) -> W {
    var r = ~a; r.x += 1u;
    if (r.x == 0u) { r.y += 1u; if (r.y == 0u) { r.z += 1u; if (r.z == 0u) { r.w += 1u; } } }
    return r;
}
fn wisneg(a: W) -> bool { return (a.w & SIGN) != 0u; }
fn wabs(a: W) -> W { return select(a, wneg(a), wisneg(a)); }
fn wadd(a: W, b: W) -> W {
    var r: W; var c = 0u;
    r.x = a.x + b.x; c = select(0u, 1u, r.x < a.x);
    let y = a.y + b.y; r.y = y + c; c = select(0u, 1u, y < a.y || r.y < y);
    let z = a.z + b.z; r.z = z + c; c = select(0u, 1u, z < a.z || r.z < z);
    r.w = a.w + b.w + c;
    return r;
}
fn wsub(a: W, b: W) -> W { return wadd(a, wneg(b)); }
// Unsigned 64 × 64 → 128.
fn umulw(a: I, b: I) -> W {
    let p0 = mul32w(a.x, b.x); let p1 = mul32w(a.x, b.y); let p2 = mul32w(a.y, b.x); let p3 = mul32w(a.y, b.y);
    let s1 = add(add(I(p0.y, 0u), I(p1.x, 0u)), I(p2.x, 0u));
    let s2 = add(add(add(I(p1.y, 0u), I(p2.y, 0u)), I(p3.x, 0u)), I(s1.y, 0u));
    return W(p0.x, s1.x, s2.x, p3.y + s2.y);
}
// Signed i64 × i64 → i128.
fn mulw(a: I, b: I) -> W {
    let ua = abs_(a); let ub = abs_(b);
    var r: W;
    if (ua.y == 0u && ub.y == 0u) { let p = mul32w(ua.x, ub.x); r = W(p.x, p.y, 0u, 0u); } else { r = umulw(ua, ub); }
    return select(r, wneg(r), isneg(a) != isneg(b));
}
fn clz64(a: I) -> u32 { return select(32u + countLeadingZeros(a.x), countLeadingZeros(a.y), a.y != 0u); }
// (The divisions have one way out each: compilers that put a copy of a
// function at every call pay dearly for each early return in it.)
// Unsigned 64 / 64, truncating (d ≠ 0).
fn udiv64(n: I, d: I) -> I {
    var q = I(0u, 0u);
    if (n.y == 0u && d.y == 0u) { q.x = n.x / d.x; }
    else if (d.y == 0u && d.x < 65536u) { q = udiv64_small(n, d.x); }
    else if (!ult(n, d)) {
        // Shift-subtract from the numerator's top bit.
        let span = clz64(d) - clz64(n);
        var r = n;
        var dd = shl64(d, span);
        for (var i = 0u; i <= span; i++) {
            let take = !ult(r, dd);
            r = select(r, sub(r, dd), take);
            q = I((q.x << 1u) | select(0u, 1u, take), (q.y << 1u) | (q.x >> 31u));
            dd = I((dd.x >> 1u) | (dd.y << 31u), dd.y >> 1u);
        }
    }
    return q;
}
fn shl64(a: I, s: u32) -> I {
    let r = select(a, I(0u, a.x), s >= 32u);
    let k = s % 32u;
    // (A shift by 32 is no shift in WGSL: k = 0 goes round it.)
    return select(I(r.x << k, (r.y << k) | (r.x >> ((32u - k) % 32u))), r, k == 0u);
}
fn wult(a: W, b: W) -> bool { return select(ult(a.xy, b.xy), ult(a.zw, b.zw), any(a.zw != b.zw)); }
fn wshr1(a: W) -> W { return W((a.x >> 1u) | (a.y << 31u), (a.y >> 1u) | (a.z << 31u), (a.z >> 1u) | (a.w << 31u), a.w >> 1u); }
fn wclz(a: W) -> u32 { return select(64u + clz64(a.xy), clz64(a.zw), any(a.zw != vec2<u32>(0u))); }
fn wshl(a: W, s: u32) -> W {
    var r = select(a, W(0u, 0u, a.x, a.y), s >= 64u);
    r = select(r, W(0u, r.x, r.y, r.z), s % 64u >= 32u);
    let k = s % 32u; let b = (32u - k) % 32u;
    return select(W(r.x << k, (r.y << k) | (r.x >> b), (r.z << k) | (r.y >> b), (r.w << k) | (r.z >> b)), r, k == 0u);
}
// Unsigned 128 / d for 0 < d < 2¹⁶: long division, each 32 bits' two
// 16-bit digits a native 32-bit divide (exact).
fn udivw_small(n: W, d: u32) -> W {
    var q = n;
    var r = 0u;
    for (var j = 0u; j < 4u; j++) {
        // The top word's digits, and the quotient's in at the bottom.
        let hi = (r << 16u) | (q.w >> 16u); let qh = hi / d; r = hi - qh * d;
        let lo = (r << 16u) | (q.w & 0xffffu); let ql = lo / d; r = lo - ql * d;
        q = W((qh << 16u) | ql, q.x, q.y, q.z);
    }
    return q;
}
// Unsigned 128 / 128, truncating (d ≠ 0).
fn udivw(n: W, d: W) -> W {
    var q = W(0u, 0u, 0u, 0u);
    if (all(d.yzw == vec3<u32>(0u)) && d.x < 65536u) { q = udivw_small(n, d.x); }
    else if (!wult(n, d)) {
        let span = wclz(d) - wclz(n);
        var r = n;
        var dd = wshl(d, span);
        for (var i = 0u; i <= span; i++) {
            let take = !wult(r, dd);
            r = select(r, wsub(r, dd), take);
            q = W((q.x << 1u) | select(0u, 1u, take), (q.y << 1u) | (q.x >> 31u), (q.z << 1u) | (q.y >> 31u), (q.w << 1u) | (q.z >> 31u));
            dd = wshr1(dd);
        }
    }
    return q;
}
// i128 / i128, truncating toward zero (Rust's `/`).
fn wdiv(n: W, d: W) -> W {
    let q = udivw(wabs(n), wabs(d));
    return select(q, wneg(q), wisneg(n) != wisneg(d));
}
// The same for a divisor known to be in 1 … 65535, or 10⁶ (as 1000 twice:
// ⌊⌊x/1000⌋/1000⌋ = ⌊x/10⁶⌋). No long division's loop: a big kernel holds
// dozens of these.
fn wdivs(n: W, d: i32) -> W {
    let q = udivw_small(wabs(n), u32(d));
    return select(q, wneg(q), wisneg(n));
}
fn wdiv_million(n: W) -> W { return wdivs(wdivs(n, 1000), 1000); }
// i64 / i64, truncating toward zero.
fn div(n: I, d: I) -> I {
    let q = udiv64(abs_(n), abs_(d));
    return select(q, neg_(q), isneg(n) != isneg(d));
}
fn divi(n: I, d: i32) -> I { return div(n, i_(d)); }
// The same for a divisor known to be in 1 … 65535.
fn divs(n: I, d: i32) -> I { return signed(udiv64_small(abs_(n), u32(d)), isneg(n)); }
fn div_million(n: I) -> I { return divs(divs(n, 1000), 1000); }
// a × b / d through 128 bits (units::mul_div), narrowed to 64.
// ── exact 32-bit fast paths ───────────────────────────────────────────────
// Most products here (a mass × a specific heat × a temperature, a
// conductance × a difference) have both factors below 2³², so the product
// is one 32 × 32 → 64 multiply, and most divisors are below 2¹⁶, so the
// quotient is four native 32-bit divides, unrolled. Same results as the
// general 128-bit path, which takes the rest.

// Unsigned 64 / d for 0 < d < 2¹⁶, four 16-bit digits, unrolled.
fn udiv64_small(n: I, d: u32) -> I {
    let c3 = n.y >> 16u; let q3 = c3 / d; var r = c3 - q3 * d;
    let c2 = (r << 16u) | (n.y & 0xffffu); let q2 = c2 / d; r = c2 - q2 * d;
    let c1 = (r << 16u) | (n.x >> 16u); let q1 = c1 / d; r = c1 - q1 * d;
    let c0 = (r << 16u) | (n.x & 0xffffu); let q0 = c0 / d;
    return I((q1 << 16u) | q0, (q3 << 16u) | q2);
}
fn signed(q: I, neg: bool) -> I { return select(q, neg_(q), neg); }

fn mul_div(a: I, b: I, d: I) -> I {
    let ua = abs_(a); let ub = abs_(b); let ud = abs_(d);
    return signed(udivw(umulw(ua, ub), W(ud, 0u, 0u)).xy, (isneg(a) != isneg(b)) != isneg(d));
}
// a × b / (d1 × d2), d1, d2 > 0: ⌊⌊x/d1⌋/d2⌋ = ⌊x/(d1·d2)⌋ (and the same
// for truncation toward zero, by symmetry), so a divisor too big for the
// 16-bit path can go as two that fit.
fn mul_div2(a: I, b: I, d1: I, d2: I) -> I {
    let ua = abs_(a); let ub = abs_(b);
    var q: I;
    if (ua.y == 0u && ub.y == 0u && all(vec4<u32>(d1.y, d1.x >> 16u, d2.y, d2.x >> 16u) == vec4<u32>(0u))) {
        q = udiv64_small(udiv64_small(mul32w(ua.x, ub.x), d1.x), d2.x);
    } else {
        // (Both divisions by the one copy of the long division.)
        var w = umulw(ua, ub);
        for (var i = 0u; i < 2u; i++) { w = udivw(w, widen(select(d1, d2, i == 1u))); }
        q = w.xy;
    }
    return signed(q, isneg(a) != isneg(b));
}
// The same for a divisor known to be in 1 … 65535.
fn mul_divs(a: I, b: I, d: i32) -> I { return narrow(wdivs(mulw(a, b), d)); }
fn mul_div_1e6(a: I, b: I) -> I {
    let ua = abs_(a); let ub = abs_(b);
    var q: I;
    if (ua.y == 0u && ub.y == 0u) { q = udiv64_small(udiv64_small(mul32w(ua.x, ub.x), 1000u), 1000u); }
    else { q = udivw_small(udivw_small(umulw(ua, ub), 1000u), 1000u).xy; }
    return signed(q, isneg(a) != isneg(b));
}

// Exact floor(√v) for v ≥ 0: what (v as f64).sqrt() as i64 gives for every
// v below 2⁵², which covers buoyant_churn's range by orders of magnitude.
fn isqrt(v: I) -> I {
    if (v.y == 0u) {
        var x = v.x;
        var r = 0u;
        var bit = 1u << 30u;
        while (bit > x) { bit >>= 2u; }
        while (bit != 0u) {
            if (x >= r + bit) { x -= r + bit; r = (r >> 1u) + bit; } else { r >>= 1u; }
            bit >>= 2u;
        }
        return I(r, 0u);
    }
    // 64-bit: bit by bit on the root (32 steps).
    var r = 0u;
    for (var b = 31; b >= 0; b--) {
        let c = r | (1u << u32(b));
        let sq = mul32w(c, c);
        if (!ult(v, sq)) { r = c; }
    }
    return I(r, 0u);
}

// ── what both layouts share: a side, a face's flux, and diffuse_face ──────
// Each layout defines gas(cell, k) -> I and side(cell) -> Side.

struct Side {
    t: I, t_cond: I, t_skin: I, gas_ml: I, half: I, excess: I, flame_t: I,
    flame_heat: I, flame_fill: I, fuel_g: I, reached: I, water_g: I,
    cap_cond: I, cap_skin: I,
    permeable: bool, wet: bool,
    // The surroundings' temperature the cell is measured against.
    amb: I,
}
fn gas_mass(c: u32) -> I { var m = I(0u, 0u); for (var k = 0u; k < 7u; k++) { m = add(m, gas(c, k)); } return m; }

struct Flux { energy: I, carried: I, gas: array<I, 7>, flame: I, film: bool }

// transport::scale_gas: a face's whole flux by ppm per million, the heat its
// gas carries latent heat first, every part toward 0.
fn scale_flux(f: ptr<function, Flux>, ppm: I) {
    if (!lt(ppm, i_(1000000))) { return; }
    let sensible = sub((*f).carried, muli((*f).gas[C_VAPOUR], C_LATENT));
    for (var k = 0u; k < 7u; k++) { (*f).gas[k] = mul_div_1e6((*f).gas[k], ppm); }
    (*f).carried = add(mul_div_1e6(sensible, ppm), muli((*f).gas[C_VAPOUR], C_LATENT));
    (*f).energy = mul_div_1e6((*f).energy, ppm);
    (*f).flame = mul_div_1e6((*f).flame, ppm);
}
// transport::sensible_out: the sensible heat a face's flux takes from the
// gas of one of its cells; `lower`: the cell is the face's lower one (it
// gives what flows up, sign −1).
fn sensible_out(f: Flux, permeable: bool, wet: bool, lower: bool) -> I {
    return sensible_parts_out(sub(f.carried, muli(f.gas[C_VAPOUR], C_LATENT)), f.energy, f.flame, permeable, wet, lower);
}
// The same from the face's parts: its carried heat less its vapour's latent
// heat, its conduction, its flame contact.
fn sensible_parts_out(carry: I, energy: I, flame: I, permeable: bool, wet: bool, lower: bool) -> I {
    let z = I(0u, 0u);
    var out = mx(select(neg_(carry), carry, lower), z);
    if (!wet && permeable) { out = add(out, mx(select(neg_(energy), energy, lower), z)); }
    return add(out, mx(select(neg_(flame), flame, lower), z));
}
// The sensible heat a cell's faces may take: five eighths of its gas's.
fn heat_can(energy: I, vapour: I) -> I { return divs(muli(mx(sub(energy, muli(vapour, C_LATENT)), I(0u, 0u)), 5), 8); }

// Energy carried by gas k of mass m at temperature t.
fn carried(k: u32, m: I, t: I) -> I {
    var e = mul_div_1e6(muli(m, C_GAS_SH[k]), t);
    if (k == C_VAPOUR) { e = add(e, muli(m, C_LATENT)); }
    return e;
}
// transport::conducted: the linear g·ΔT·dt taken implicitly between two
// stores of heat capacity ca and cb (nJ/K), each face on a sixth of each.
fn conducted(linear: I, g: I, ca: I, cb: I) -> I {
    var r = I(0u, 0u);
    if (gt0(ca) && gt0(cb)) {
        let one = I(0u, 1u);
        let gdt = muli(g, 6 * C_TICK);
        // gdt/ca + gdt/cb, then linear/(1 + that), by one copy of the division.
        var x = one;
        for (var i = 0u; i < 3u; i++) {
            r = mul_div(select(gdt, linear, i == 2u), one, select(select(ca, cb, i == 1u), x, i == 2u));
            x = add(x, r);
        }
    }
    return r;
}
// conductance × ΔT × tick, µJ.
fn heat(g: I, dt: I) -> I {
    var q = g;
    for (var i = 0u; i < 2u; i++) { q = mul_divs(q, select(dt, i_(C_TICK), i == 1u), 1000); }
    return q;
}

fn buoyant_churn(t: I, ambient: I) -> I {
    let dt = mx(sub(t, ambient), I(0u, 0u));
    return isqrt(mul_div(i_(9807 * C_CELL_MM), dt, mx(ambient, i_(1))));
}

fn touch(from_: Side, to: Side, axis: u32) -> I {
    var share = I(0u, 0u);
    if (!to.permeable) { share = from_.flame_fill; }
    else if (!iszero(from_.flame_t) && axis != 2u) { share = divs(muli(from_.reached, C_FLAME_LEAN), 1000); }
    var q = I(0u, 0u);
    if (!iszero(to.fuel_g) && !iszero(share) && lt(to.t_skin, i_(C_FLAME_CONTACT))) {
        let g = divs(mul(mn(to.fuel_g, i_(C_FLAME_FACE_G)), share), 1000);
        q = mn(heat(g, sub(i_(C_FLAME_CONTACT), to.t_skin)), from_.flame_heat);
    }
    return q;
}
const_assert C_SEEP > 0 && 8 * C_SEEP < 65536 && C_MIX_QUANTUM > 0 && C_MIX_QUANTUM < 65536; // (divs)

// transport::diffuse_face: lower cell lo with side a, upper cell hi with side b.
fn diffuse_face(lo: u32, a: Side, hi: u32, b: Side, speed: I, axis: u32) -> Flux {
    var f: Flux;
    f.energy = I(0u, 0u); f.carried = I(0u, 0u); f.flame = I(0u, 0u); f.film = false;
    for (var k = 0u; k < 7u; k++) { f.gas[k] = I(0u, 0u); }
    // (What is done for each side is done in a loop, and each long division
    // on operands chosen first: one copy of the code, not several.)
    var from_ = a; var to = b;
    for (var i = 0u; i < 2u; i++) {
        let q = touch(from_, to, axis);
        f.flame = select(sub(f.flame, q), q, i == 0u);
        from_ = b; to = a;
    }

    let ga = widen(mx(a.half, i_(1)));
    let gb = widen(mx(b.half, i_(1)));
    var x = ga; var y = gb;
    var ta = a.t_cond; var tb = b.t_cond;
    if (a.permeable != b.permeable) {
        x = select(ga, gb, a.permeable);
        y = widen(i_(C_FILM));
        if (axis == 2u && b.wet && !a.permeable) { y = widen(b.water_g); }
        f.film = true;
        if (!a.permeable) { ta = a.t_skin; }
        if (!b.permeable) { tb = b.t_skin; }
    }
    let ca = select(a.cap_cond, a.cap_skin, f.film && !a.permeable);
    let cb = select(b.cap_cond, b.cap_skin, f.film && !b.permeable);
    let g = narrow(wdiv(mulw(x.xy, y.xy), wadd(x, y)));
    f.energy = conducted(heat(g, sub(ta, tb)), g, ca, cb);

    let both_gas = gt0(a.gas_ml) && gt0(b.gas_ml);
    if (both_gas) {
        var churn = buoyant_churn(mx(a.t, b.t), a.amb); // (transport::ambient_of)
        // Plumes trade gas sideways only at their entrainment velocity.
        if (axis != 2u) { churn = divs(muli(churn, C_ENTRAINMENT), 1000); }
        let q = C_MIX_QUANTUM;
        var ul = muli(divs(add(i_(C_STILL_MIX), divs(muli(add(speed, churn), C_TURB_MIX), 1000)), q), q);
        if (!(a.permeable && b.permeable)) { ul = muli(divs(divs(ul, C_SEEP), q), q); }
        ul = mn(ul, muli(divs(divs(muli(mn(a.gas_ml, b.gas_ml), 1000), 8), q), q));
        for (var j = 0u; j < 14u; j++) {
            let k = j / 2u; let from_b = j % 2u == 1u;
            let out = mul_div2(gas(select(lo, hi, from_b), k), ul, i_(1000), select(a.gas_ml, b.gas_ml, from_b));
            let c = carried(k, out, select(a.t, b.t, from_b));
            f.gas[k] = add(f.gas[k], signed(out, from_b));
            f.carried = add(f.carried, signed(c, from_b));
        }
    }

    if (both_gas && (!iszero(a.excess) || !iszero(b.excess))) {
        let both_solid = !a.permeable && !b.permeable;
        let vol = mn(a.gas_ml, b.gas_ml);
        // (a's excess in the shared room less b's, then an eighth of that, less through solids.)
        var over = W(0u, 0u, 0u, 0u);
        for (var i = 0u; i < 3u; i++) {
            var n = over; var d = i_(select(8, 8 * C_SEEP, both_solid));
            if (i == 0u) { n = mulw(a.excess, vol); d = a.gas_ml; } else if (i == 1u) { n = mulw(b.excess, vol); d = b.gas_ml; }
            let v = wdiv(n, widen(d));
            if (i == 1u) { over = wsub(over, v); } else { over = v; }
        }
        let push = narrow(over);
        let up = !isneg(push);
        let from_c = select(hi, lo, up);
        let t_from = select(b.t, a.t, up);
        let total = gas_mass(from_c);
        if (gt0(total) && !iszero(push)) {
            let p = mn(abs_(push), divs(total, 8));
            for (var k = 0u; k < 7u; k++) {
                let m = mul_div(p, gas(from_c, k), total);
                let c = carried(k, m, t_from);
                f.gas[k] = add(f.gas[k], signed(m, !up));
                f.carried = add(f.carried, signed(c, !up));
            }
        }
    }
    return f;
}

