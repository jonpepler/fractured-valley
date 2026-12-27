// The flow (flow::Flow::step) on the GPU: buoyancy, wind, drag and a
// pressure solve on 2×2×2-cell blocks, one thread per block, every loop
// reading only the previous arrays (as on the CPU), the same integers.
// The blocks form a dense grid (cx × cy × cz); their cells are read from the
// pool through `aux`'s brick → slot map. The block arrays live in the face
// scratch (`faces`), which is free between diffusion and carrying.

struct FlowParams {
    cx: u32, cy: u32, cz: u32, nb: u32,
    wind_x: i32, wind_y: i32, bx: u32, by: u32,
    seed_lo: u32, seed_hi: u32, tick3_lo: u32, tick3_hi: u32,
    map: u32, p_in: u32, pad0: u32, pad1: u32,
}
@group(0) @binding(10) var<uniform> FP: FlowParams;

const FR: u32 = 2u;
const KEEP: i32 = 245;
const G_MM: i32 = 9807;
const MAX_SPEED: i32 = 7600;
// flow::BALANCE_SWEEPS.
const BALANCE_SWEEPS: u32 = 8u;
const Q: i32 = 1024;

// Block arrays in `faces` (words): velocities in (A) and out (B), 3 per
// block; temperature, over-volume, drag and divergence, i64; the open cells
// (bit x + 2y + 4z; open if any); give (3 × i64); the pressure (one i64,
// solved in place); the faces' open areas (3 bits each, −x … +z); the 12
// balanced inner faces and whether the block has them (flow::balance_block).
fn o_vel_a() -> u32 { return 0u; }
fn o_vel_b() -> u32 { return 3u * FP.nb; }
fn o_temp() -> u32 { return 6u * FP.nb; }
fn o_over() -> u32 { return 8u * FP.nb; }
fn o_drag() -> u32 { return 10u * FP.nb; }
fn o_div() -> u32 { return 12u * FP.nb; }
fn o_open() -> u32 { return 14u * FP.nb; }
fn o_give() -> u32 { return 15u * FP.nb; }
fn o_p() -> u32 { return 21u * FP.nb; }
fn o_area() -> u32 { return 25u * FP.nb; }
fn o_inner() -> u32 { return 26u * FP.nb; }
fn o_mixed() -> u32 { return 38u * FP.nb; }
// Each block's distance from air open to the wind (flow::exposure), ping-pong.
fn o_dist(k: u32) -> u32 { return (39u + k) * FP.nb; }
// The leaves in each block's two layers (flow::leaf_drag over each's four
// cells, 16 bits each); then those
// above it, as leaf_fade counts them.
fn o_leaf() -> u32 { return 41u * FP.nb; }
fn o_above() -> u32 { return 42u * FP.nb; }
const EXPOSE_REACH: u32 = 7u;
const EXPOSED: array<i32, 8> = array<i32, 8>(4096, 1024, 256, 64, 16, 4, 1, 0);
// flow::PRESSURE_UNIT (the pressure in 1/16 mm/s) and flow::OVER_TICKS.
const PRESSURE_UNIT: i32 = 16;
const OVER_TICKS: i32 = 6;
const OVER_RELAX: i32 = 7;
fn area_of(i: u32, side: u32) -> i32 { return i32((faces[o_area() + i] >> (3u * side)) & 7u); }
fn mask_of(i: u32) -> u32 { return faces[o_open() + i]; }

fn fget(o: u32) -> I { return I(faces[o], faces[o + 1u]); }
fn fput(o: u32, v: I) { faces[o] = v.x; faces[o + 1u] = v.y; }
fn vel_at(base: u32, i: u32, a: u32) -> i32 { return bitcast<i32>(faces[base + 3u * i + a]); }
fn ci(x: u32, y: u32, z: u32) -> u32 { return (z * FP.cy + y) * FP.cx + x; }
fn bxyz(i: u32) -> vec3<u32> { return vec3<u32>(i % FP.cx, i / FP.cx % FP.cy, i / (FP.cx * FP.cy)); }
fn dims_b() -> vec3<i32> { return vec3<i32>(i32(FP.cx), i32(FP.cy), i32(FP.cz)); }

// Flow::block_face (`pushed`) or Flow::face_of(.., false) on the velocities
// at `base`; the box's sides take the push of the pressure at o_p().
fn block_face(base: u32, p: vec3<i32>, axis: u32, pushed: bool) -> i32 {
    let n = dims_b();
    if (p[axis] < 0 || p[axis] >= n[axis] - 1) {
        if (axis == 2u) {
            if (p[axis] < 0) { return 0; }
            return vel_at(base, ci(u32(p.x), u32(p.y), u32(p.z)), 2u);
        }
        let given = select(FP.wind_y, FP.wind_x, axis == 0u);
        if (!pushed) { return given; }
        var q = p;
        q[axis] = clamp(q[axis], 0, n[axis] - 1);
        let pr = divi(fget(o_p() + 2u * ci(u32(q.x), u32(q.y), u32(q.z))), PRESSURE_UNIT);
        let m = i_(max(MAX_SPEED, abs(given)));
        var v = add(i_(given), pr);
        if (p[axis] < 0) { v = sub(i_(given), pr); }
        return i32(mn(mx(v, neg_(m)), m).x);
    }
    return vel_at(base, ci(u32(p.x), u32(p.y), u32(p.z)), axis);
}

// The pool cell at world coordinates (x, y, z).
fn pool_cell(x: u32, y: u32, z: u32) -> u32 {
    let b = ((z / 8u) * FP.by + y / 8u) * FP.bx + x / 8u;
    return table[RP.map + b] * 512u + ((z % 8u) * 8u + y % 8u) * 8u + x % 8u;
}

// rng::mix and rng::hash (splitmix64), in emulated 64 bits.
fn shr64(a: I, s: u32) -> I { return I((a.x >> s) | (a.y << (32u - s)), a.y >> s); }
fn xor64(a: I, b: I) -> I { return I(a.x ^ b.x, a.y ^ b.y); }
fn mix64(z0: I) -> I {
    var z = mul(xor64(z0, shr64(z0, 30u)), I(0x1ce4e5b9u, 0xbf58476du));
    z = mul(xor64(z, shr64(z, 27u)), I(0x133111ebu, 0x94d049bbu));
    return xor64(z, shr64(z, 31u));
}
fn hash4(a: I, b: I, c: I, d: I) -> I {
    return mix64(add(mix64(add(mix64(add(mix64(xor64(a, I(0x7f4a7c15u, 0x9e3779b9u))), b)), c)), d));
}
// u64 % m for 0 < m < 2¹⁶.
fn umod_small(a: I, m: u32) -> u32 { let q = udiv64_small(a, m); return a.x - q.x * m; }

// Floor division by a positive d (div_euclid).
fn floor_div(v: I, d: I) -> I {
    let q = div(v, d);
    if (isneg(v) && !eq(mul(q, d), v)) { return sub(q, i_(1)); }
    return q;
}

// flow::bed_drag.
fn bed_drag(x: C, s: S) -> I {
    if (!permeable(x, s) || iszero(s.sigma)) { return I(0u, 0u); }
    let beta = solid_share(x, s);
    if (x.substance == C_GRASS || x.substance == C_LEAVES) { return i_(leaf_drag(x, s)); }
    return narrow(wdiv(mulw(mul(s.sigma, beta), i_(1000)), W(0u, 8u, 0u, 0u)));
}
// flow::leaf_drag.
fn leaf_drag(x: C, s: S) -> i32 {
    if (x.substance != C_GRASS && x.substance != C_LEAVES) { return 0; }
    let a = i32(narrow(wdiv(mulw(mul(s.sigma, solid_share(x, s)), i_(1000)), W(0u, 2u, 0u, 0u))).x);
    if (x.substance == C_GRASS) { return foliage_drag(a); }
    return a * C_TREE_LEAF_DRAG / 1000;
}
// flow::leaf_fade, of 32 768.
fn leaf_fade(s: i32) -> i32 {
    if (s <= 0) { return 32768; }
    if (s >= 163840) { return 0; }
    var t = C_FADE;
    var r = 32768;
    for (var k = 0u; k < 18u; k++) { if (((s >> k) & 1) == 1) { r = r * t[k] / 32768; } }
    return r;
}
// flow::foliage_drag and flow::FOLIAGE_DRAG (the constants from there).
fn foliage_drag(a: i32) -> i32 {
    var at = C_FOLIAGE_DRAG;
    var k = 10u;
    while (k > 0u && at[k].x > a) { k--; }
    let p = at[k];
    if (k == 10u) { return p.y + (a - p.x) * 65 / 1000; }
    let q = at[k + 1u];
    return p.y + (a - p.x) * (q.y - p.y) / (q.x - p.x);
}
// flow::isqrt: ⌊√n⌋ (n ≤ 10⁶ here).
fn isqrt_(n: i32) -> i32 {
    if (n <= 0) { return 0; }
    var x = n;
    var y = (x + 1) / 2;
    while (y < x) { x = y; y = (x + n / x) / 2; }
    return x;
}
// flow::orifice_drag: a narrow opening's loss, as a drag (1/m × 1000, both
// blocks), from the face's open area a and the narrower block's widest
// open section across the axis.
fn orifice_drag(mi: u32, mj: u32, a: i32, axis: u32) -> i32 {
    if (a <= 0) { return 0; }
    var big = 8;
    for (var side = 0u; side < 2u; side++) {
        let m = select(mi, mj, side == 1u);
        var best = 0;
        for (var s = 0u; s < FR; s++) {
            var n = 0;
            for (var d = 0u; d < 8u; d++) {
                let l = vec3<u32>(d & 1u, (d >> 1u) & 1u, d >> 2u);
                if (l[axis] == s && ((m >> d) & 1u) == 1u) { n += 1; }
            }
            best = max(best, n);
        }
        big = min(big, best);
    }
    if (a >= big) { return 0; }
    let rest = (big - a) * 1000 / big;
    let r = rest + 707 * isqrt_(rest * 1000) / 1000;
    let zeta = r * r / 1000;
    return zeta * 1000 / (i32(FR) * C_CELL_MM);
}
// flow::give: 1/(1 + c·|u|·dt) permille.
fn give(c: I, u: i32) -> I {
    if (!gt0(c)) { return i_(1000); }
    let x = wdiv(mulw(c, i_(abs(u) * C_TICK)), widen(i_(2)));
    return narrow(wdiv(W(0xd4a51000u, 0xe8u, 0u, 0u), wadd(widen(i_(1000000000)), x))); // 10¹² / (10⁹ + x)
}

@compute @workgroup_size(64)
fn flow_gather(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    let b = bxyz(i);
    var sum = I(0u, 0u); var cnt = 0; var over = I(0u, 0u); var dr = I(0u, 0u); var mask = 0u; var leaf = vec2<u32>(0u, 0u);
    let fresh = i_(C_FRESH_TOTAL);
    let amb = ambient();
    for (var d = 0u; d < 8u; d++) {
        let c = pool_cell(b.x * FR + (d & 1u), b.y * FR + ((d >> 1u) & 1u), b.z * FR + (d >> 2u));
        let x = load(c);
        let s = subst(x.substance);
        if (carries(x, s)) { mask |= 1u << d; }
        if (!permeable(x, s)) { continue; }
        dr = add(dr, bed_drag(x, s));
        leaf[d >> 2u] += u32(leaf_drag(x, s));
        let t = mx(gas_temp(x), i_(1));
        sum = add(sum, t);
        cnt += 1;
        let ml = gas_volume_ml(x, s);
        let fits = narrow(wdiv(wmul_small(mulw(fresh, ml), amb), mulw(i_(C_CELL_VOLUME_ML), t)));
        var gm = I(0u, 0u);
        for (var k = 0u; k < 7u; k++) { gm = add(gm, x.gas[k]); }
        over = add(over, div(muli(sub(gm, fits), C_CELL_VOLUME_ML), mx(fresh, i_(1))));
    }
    var temp = amb;
    if (cnt > 0) { temp = div(sum, i_(cnt)); }
    fput(o_temp() + 2u * i, temp);
    faces[o_open() + i] = mask;
    // (flow::layer: as if 10 cm deep; at most 16 bits a layer.)
    leaf = min(leaf, vec2<u32>(0xffffu)) * u32(C_CELL_MM) / 100u;
    faces[o_leaf() + i] = leaf.x | (leaf.y << 16u);
    fput(o_over() + 2u * i, over);
    fput(o_drag() + 2u * i, divi(dr, 8));
}

// Flow::carried: each face's velocity is what arrives there from upstream
// (semi-Lagrangian), from velocities A into B.
fn at_face(p: vec3<i32>, a: u32) -> i32 {
    let n = dims_b();
    var q = p;
    for (var k = 0u; k < 3u; k++) {
        if (k == a) { q[k] = clamp(q[k], -1, n[k] - 1); } else { q[k] = clamp(q[k], 0, n[k] - 1); }
    }
    return block_face(o_vel_a(), q, a, true);
}
@compute @workgroup_size(64)
fn flow_carried(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    let p = vec3<i32>(bxyz(i));
    let block_mm = i32(FR) * C_CELL_MM;
    for (var a = 0u; a < 3u; a++) {
        var u = vec3<i32>(0);
        for (var b = 0u; b < 3u; b++) {
            if (b == a) { u[b] = at_face(p, a); continue; }
            var s = 0;
            for (var k = 0u; k < 4u; k++) {
                var q = p;
                q[a] += i32(k >> 1u);
                q[b] -= i32(k & 1u);
                s += at_face(q, b);
            }
            u[b] = s / 4;
        }
        var f = vec3<i32>(0);
        for (var k = 0u; k < 3u; k++) { f[k] = p[k] * Q - u[k] * C_TICK * Q / (1000 * block_mm); }
        var base = vec3<i32>(0); var frac = vec3<i32>(0);
        for (var k = 0u; k < 3u; k++) {
            base[k] = f[k] >> 10u;          // floor division by 1024 (arithmetic shift)
            frac[k] = f[k] - base[k] * Q;   // rem_euclid
        }
        var v = I(0u, 0u);
        for (var corner = 0u; corner < 8u; corner++) {
            var q = base;
            var wgt = 1;
            for (var k = 0u; k < 3u; k++) {
                let hi = ((corner >> k) & 1u) == 1u;
                if (hi) { q[k] += 1; }
                wgt *= select(Q - frac[k], frac[k], hi);
            }
            v = add(v, mul(i_(wgt), i_(at_face(q, a))));
        }
        faces[o_vel_b() + 3u * i + a] = bitcast<u32>(i32(floor_div(v, i_(Q * Q * Q)).x));
    }
}

// Block i's exposure to the wind, less what the leaves above take
// (Flow::step_with's `pushed`; o_above: summed by flow_expose_init).
fn pushed(i: u32) -> i32 {
    var ex = EXPOSED;
    let e = ex[faces[o_dist(0u) + i]];
    let s = i32(faces[o_above() + i]);
    let l = faces[o_leaf() + i];
    if (s == 0 && l == 0u) { return e; }
    let hi = i32(l >> 16u); let lo = i32(l & 0xffffu);
    return e * ((leaf_fade(s + hi) + leaf_fade(s + 2 * hi + lo)) / 2) / 32768;
}

// The forces: damping, buoyancy, flicker in hot air, drag. From B into A.
@compute @workgroup_size(64)
fn flow_forced(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    let b = bxyz(i);
    let amb = ambient();
    let n = vec3<u32>(FP.cx, FP.cy, FP.cz);
    for (var axis = 0u; axis < 3u; axis++) {
        var q = b; q[axis] += 1u;
        let up_ok = q[axis] < n[axis];
        let j = select(i, ci(q.x, q.y, q.z), up_ok);
        // Damping of the motion beyond the wind × how exposed both sides are.
        // (Sheltered air damps faster: flow::keep_at.)
        var ex = EXPOSED;
        let e = ex[faces[o_dist(0u) + i]] + ex[faces[o_dist(0u) + j]];
        var bg = I(0u, 0u);
        // (Less what leaves above take of the wind's push.)
        let pu = pushed(i) + pushed(j);
        if (axis < 2u) { bg = div(muli(i_(select(FP.wind_y, FP.wind_x, axis == 0u)), pu), i_(8192)); }
        let keep = C_KEEP_INDOORS + (KEEP - C_KEEP_INDOORS) * e / 8192;
        var v = add(bg, divi(muli(sub(i_(vel_at(o_vel_b(), i, axis)), bg), keep), 256));
        var k = i_(1000);
        var out = 0;
        if (faces[o_open() + i] != 0u && up_ok && faces[o_open() + j] != 0u && area_of(i, axis * 2u + 1u) > 0) {
            let t = divi(add(fget(o_temp() + 2u * i), fget(o_temp() + 2u * j)), 2);
            if (axis == 2u) { v = add(v, divi(muli(div(muli(sub(t, amb), G_MM), amb), C_TICK), 1000)); }
            let hot = divi(mx(sub(t, amb), I(0u, 0u)), 1000);
            if (lt(i_(20), hot)) {
                let h = hash4(I(FP.seed_lo, FP.seed_hi), I(FP.tick3_lo, FP.tick3_hi), I(i, 0u), I(axis, 0u));
                v = add(v, divi(muli(mn(hot, i_(600)), i32(umod_small(h, 201u)) - 100), 100));
            }
            v = mn(mx(v, i_(-MAX_SPEED)), i_(MAX_SPEED));
            k = give(add(add(fget(o_drag() + 2u * i), fget(o_drag() + 2u * j)), i_(orifice_drag(mask_of(i), mask_of(j), area_of(i, axis * 2u + 1u), axis))), i32(v.x));
            out = i32(divi(mul(v, k), 1000).x);
        }
        faces[o_vel_a() + 3u * i + axis] = bitcast<u32>(out);
        fput(o_give() + 6u * i + 2u * axis, k);
    }
}

@compute @workgroup_size(64)
fn flow_div(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    // (The pressure solve starts from last tick's pressure, uploaded into
    // o_p(); a closed block's is 0.)
    if (faces[o_open() + i] == 0u) { fput(o_div() + 2u * i, I(0u, 0u)); fput(o_p() + 2u * i, I(0u, 0u)); return; }
    let p = vec3<i32>(bxyz(i));
    let base = o_vel_a();
    // Each face as given, by its open area.
    let d = block_face(base, p, 0u, false) * area_of(i, 1u) - block_face(base, p - vec3<i32>(1, 0, 0), 0u, false) * area_of(i, 0u)
        + block_face(base, p, 1u, false) * area_of(i, 3u) - block_face(base, p - vec3<i32>(0, 1, 0), 1u, false) * area_of(i, 2u)
        + block_face(base, p, 2u, false) * area_of(i, 5u) - block_face(base, p - vec3<i32>(0, 0, 1), 2u, false) * area_of(i, 4u);
    // d − over × 10⁶ × FR² / (2 × dt × block face)
    let want = div(muli(muli(fget(o_over() + 2u * i), 1000000), 4), i_(OVER_TICKS * C_TICK * 4 * C_FACE_MM2));
    // At most what its open faces carry at MAX_SPEED (flow::Flow::step_with).
    let most = MAX_SPEED * (area_of(i, 0u) + area_of(i, 1u) + area_of(i, 2u) + area_of(i, 3u) + area_of(i, 4u) + area_of(i, 5u));
    let push = mn(mx(want, i_(-most)), i_(most));
    fput(o_div() + 2u * i, sub(i_(d), push));
}

// flow::red_black_sor, one half-round: the blocks of colour FP.p_in
// (x + y + z even: 0) each from its neighbours, over-relaxed by 7/4, in place.
@compute @workgroup_size(64)
fn flow_pressure(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    if (faces[o_open() + i] == 0u) { return; }
    let bu = bxyz(i);
    if (((bu.x + bu.y + bu.z) & 1u) != FP.p_in) { return; }
    let b = vec3<i32>(bu);
    let n = dims_b();
    let pp = o_p();
    var sum = I(0u, 0u); var cnt = I(0u, 0u);
    for (var f = 0u; f < 6u; f++) {
        let axis = f / 2u;
        let dir = select(-1, 1, (f & 1u) == 1u);
        let ar = area_of(i, f);
        var q = b; q[axis] += dir;
        let inside = all(q >= vec3<i32>(0)) && all(q < n);
        if (!inside) {
            if (q.z < 0) { continue; }
            cnt = add(cnt, i_(1000 * ar));
            continue;
        }
        let j = ci(u32(q.x), u32(q.y), u32(q.z));
        if (faces[o_open() + j] == 0u) { continue; }
        let k = muli(select(fget(o_give() + 6u * j + 2u * axis), fget(o_give() + 6u * i + 2u * axis), dir > 0), ar);
        sum = add(sum, mul(fget(pp + 2u * j), k));
        cnt = add(cnt, k);
    }
    let pi = fget(pp + 2u * i);
    var gs = pi;
    if (gt0(cnt)) { gs = div(sub(sum, muli(fget(o_div() + 2u * i), 1000 * PRESSURE_UNIT)), cnt); }
    fput(pp + 2u * i, add(pi, divi(muli(sub(gs, pi), OVER_RELAX), 4)));
}

// Subtract the pressure gradient: the tick's velocities, into B.
@compute @workgroup_size(64)
fn flow_project(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    let b = bxyz(i);
    let n = vec3<u32>(FP.cx, FP.cy, FP.cz);
    let pp = o_p();
    let open_i = faces[o_open() + i] != 0u;
    for (var axis = 0u; axis < 3u; axis++) {
        var v = vel_at(o_vel_a(), i, axis);
        var r = b; r[axis] += 1u;
        if (r[axis] >= n[axis]) {
            if (axis == 2u && open_i) { v = i32(mn(mx(add(i_(v), divi(fget(pp + 2u * i), PRESSURE_UNIT)), i_(-MAX_SPEED)), i_(MAX_SPEED)).x); }
        } else {
            let j = ci(r.x, r.y, r.z);
            if (!(open_i && faces[o_open() + j] != 0u && area_of(i, axis * 2u + 1u) > 0)) { v = 0; }
            else {
                let dv = div(mul(sub(fget(pp + 2u * j), fget(pp + 2u * i)), fget(o_give() + 6u * i + 2u * axis)), i_(1000 * PRESSURE_UNIT));
                v = i32(mn(mx(sub(i_(v), dv), i_(-MAX_SPEED)), i_(MAX_SPEED)).x);
            }
        }
        faces[o_vel_b() + 3u * i + axis] = bitcast<u32>(v);
    }
}

// ── the face velocities carrying reads, from this tick's blocks ─────────────
// Flow::face for every cell's three + faces and each slot's lower boundary
// faces, into `vel` in pack_vel's layout, from the velocities flow_project
// left (B). One thread per world cell (brick b, cell l), as pool groups.
fn floor_fr(p: i32) -> i32 { return select((p - i32(FR) + 1) / i32(FR), p / i32(FR), p >= 0); }
fn flow_face(p: vec3<i32>, axis: u32) -> i32 {
    let b = vec3<i32>(floor_fr(p.x), floor_fr(p.y), floor_fr(p.z));
    let k = (p[axis] + 1) % i32(FR);
    if (k == 0) { return block_face(o_vel_b(), b, axis, true); }
    // A block with balanced inner faces (flow_balance): its own.
    let bi = ci(u32(b.x), u32(b.y), u32(b.z));
    if (faces[o_mixed() + bi] != 0u) {
        let d = u32(p.x - b.x * 2) | (u32(p.y - b.y * 2) << 1u) | (u32(p.z - b.z * 2) << 2u);
        return bitcast<i32>(faces[o_inner() + 12u * bi + inner_slot(axis, d)]);
    }
    var lo = b;
    lo[axis] -= 1;
    return (block_face(o_vel_b(), b, axis, true) * k + block_face(o_vel_b(), lo, axis, true) * (i32(FR) - k)) / i32(FR);
}

@compute @workgroup_size(64)
fn flow_vel(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = cell_of(id);
    if (i >= P.slots * 512u) { return; }
    let b = i / 512u; let l = i % 512u;
    let slot = table[RP.map + b];
    let bb = vec3<u32>(b % FP.bx, b / FP.bx % FP.by, b / (FP.bx * FP.by));
    let lp = lxyz(l);
    let p = vec3<i32>(bb * 8u + lp);
    for (var a = 0u; a < 3u; a++) {
        vel[(slot * 3u + a) * 512u + l] = flow_face(p, a);
        if (lp[a] != 0u) { continue; }
        var j = 0u;
        if (a == 0u) { j = lp.y + 8u * lp.z; } else if (a == 1u) { j = lp.x + 8u * lp.z; } else { j = lp.x + 8u * lp.y; }
        var q = p;
        q[a] -= 1;
        vel[P.vlow + (slot * 3u + a) * 64u + j] = flow_face(q, a);
    }
}

// ── the open cells and areas, and the balanced inner faces ─────────────────
// transport::carries.
fn carries(x: C, s: S) -> bool { return permeable(x, s) && gt0(gas_volume_ml(x, s)); }

// Each block's open cells (as flow_gather finds them), for the faces
// carrying reads at a tick's start (the cells as they are then).
@compute @workgroup_size(64)
fn flow_mask(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    let b = bxyz(i);
    var mask = 0u;
    for (var d = 0u; d < 8u; d++) {
        let x = load(pool_cell(b.x * FR + (d & 1u), b.y * FR + ((d >> 1u) & 1u), b.z * FR + (d >> 2u)));
        if (carries(x, subst(x.substance))) { mask |= 1u << d; }
    }
    faces[o_open() + i] = mask;
}

// flow::open_area (the box's floor closed), packed 3 bits a face.
@compute @workgroup_size(64)
fn flow_area(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    let m = mask_of(i);
    var packed = 0u;
    if (m != 0u) {
        let p = vec3<i32>(bxyz(i));
        let n = dims_b();
        for (var side = 0u; side < 6u; side++) {
            let axis = side / 2u;
            let upper = (side & 1u) == 1u;
            var q = p; q[axis] += select(-1, 1, upper);
            let inside = q[axis] >= 0 && q[axis] < n[axis];
            if (!inside && axis == 2u && !upper) { continue; }
            var nm = 0xffu;
            if (inside) { nm = mask_of(ci(u32(q.x), u32(q.y), u32(q.z))); }
            var cnt = 0u;
            for (var d = 0u; d < 8u; d++) {
                if (((d >> axis) & 1u) != select(0u, 1u, upper)) { continue; }
                if (((m >> d) & 1u) == 0u) { continue; }
                if (((nm >> (d ^ (1u << axis))) & 1u) == 1u) { cnt += 1u; }
            }
            packed |= cnt << (3u * side);
        }
    }
    faces[o_area() + i] = packed;
}

// flow::balance_block's slot of the inner face along `axis` whose lower cell is `d`.
fn inner_slot(axis: u32, d: u32) -> u32 {
    if (axis == 0u) { return d >> 1u; }
    if (axis == 1u) { return 4u + ((d & 1u) | ((d >> 2u) << 1u)); }
    return 8u + (d & 3u);
}

// flow::balance_block for every block, from the velocities flow_project
// left (B), the pressure, and the open cells (flow_mask / flow_gather).
@compute @workgroup_size(64)
fn flow_balance(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    faces[o_mixed() + i] = 0u;
    let m = mask_of(i);
    if (m == 0u) { return; }
    let p = vec3<i32>(bxyz(i));
    let n = dims_b();
    var nbm: array<u32, 6>;
    var bf: array<i32, 6>;
    for (var side = 0u; side < 6u; side++) {
        let axis = side / 2u;
        let upper = (side & 1u) == 1u;
        var q = p; q[axis] += select(-1, 1, upper);
        let inside = q[axis] >= 0 && q[axis] < n[axis];
        if (inside) { nbm[side] = mask_of(ci(u32(q.x), u32(q.y), u32(q.z))); } else if (axis == 2u && !upper) { nbm[side] = 0u; } else { nbm[side] = 0xffu; }
        var lo = p;
        if (!upper) { lo[axis] -= 1; }
        bf[side] = block_face(o_vel_b(), lo, axis, true);
    }
    var out: array<i32, 8>;
    var whole = m == 0xffu;
    for (var d = 0u; d < 8u; d++) {
        out[d] = 0;
        if (((m >> d) & 1u) == 0u) { continue; }
        for (var axis = 0u; axis < 3u; axis++) {
            let bit = 1u << axis;
            let upper = (d & bit) != 0u;
            let side = axis * 2u + select(0u, 1u, upper);
            if (((nbm[side] >> (d ^ bit)) & 1u) == 0u) { whole = false; continue; }
            let v = bf[side];
            out[d] += select(-v, v, upper);
        }
    }
    if (whole) { return; }
    var g: array<i32, 12>;
    for (var s = 0u; s < 12u; s++) { g[s] = 0; }
    for (var d = 0u; d < 8u; d++) {
        for (var axis = 0u; axis < 3u; axis++) {
            let bit = 1u << axis;
            if ((d & bit) != 0u || ((m >> d) & 1u) == 0u || ((m >> (d | bit)) & 1u) == 0u) { continue; }
            let v = (bf[axis * 2u] + bf[axis * 2u + 1u]) / i32(FR);
            g[inner_slot(axis, d)] = v;
            out[d] += v;
            out[d | bit] -= v;
        }
    }
    var seen: array<bool, 8>;
    for (var d = 0u; d < 8u; d++) { seen[d] = false; }
    for (var root = 0u; root < 8u; root++) {
        if (seen[root] || ((m >> root) & 1u) == 0u) { continue; }
        var order: array<u32, 8>;
        var par: array<u32, 8>;
        var plo: array<u32, 8>;
        var pax: array<u32, 8>;
        order[0] = root;
        var len = 1u;
        seen[root] = true;
        var k = 0u;
        while (k < len) {
            let d = order[k];
            k += 1u;
            for (var axis = 0u; axis < 3u; axis++) {
                let e = d ^ (1u << axis);
                if (seen[e] || ((m >> e) & 1u) == 0u) { continue; }
                seen[e] = true;
                par[e] = d; plo[e] = d & e; pax[e] = axis;
                order[len] = e;
                len += 1u;
            }
        }
        var net = 0;
        for (var t = 0u; t < len; t++) { net += out[order[t]]; }
        let l = i32(len);
        var share = net / l;
        if (net % l != 0 && net < 0) { share -= 1; }
        var r: array<i32, 8>;
        for (var t = 0u; t < len; t++) { r[order[t]] = out[order[t]] - share; }
        r[root] -= net - share * l;
        // flow::balance_block's potential (#55): BALANCE_SWEEPS Gauss-Seidel
        // sweeps in breadth-first order, floor division as div_euclid.
        var phi: array<i32, 8>;
        for (var d = 0u; d < 8u; d++) { phi[d] = 0; }
        for (var sw = 0u; sw < BALANCE_SWEEPS; sw++) {
            for (var t = 0u; t < len; t++) {
                let d = order[t];
                var sum = r[d];
                var deg = 0;
                for (var axis = 0u; axis < 3u; axis++) {
                    let e = d ^ (1u << axis);
                    if (((m >> e) & 1u) == 1u) { sum += phi[e]; deg += 1; }
                }
                if (deg > 0) {
                    var q = sum / deg;
                    if (sum % deg != 0 && sum < 0) { q -= 1; }
                    phi[d] = q;
                }
            }
        }
        for (var t = 0u; t < len; t++) {
            let d = order[t];
            for (var axis = 0u; axis < 3u; axis++) {
                let bit = 1u << axis;
                if ((d & bit) != 0u || ((m >> (d | bit)) & 1u) == 0u) { continue; }
                let f = phi[d | bit] - phi[d];
                g[inner_slot(axis, d)] += f;
                r[d] += f;
                r[d | bit] -= f;
            }
        }
        for (var t = len - 1u; t >= 1u; t--) {
            let d = order[t];
            let s = inner_slot(pax[d], plo[d]);
            if (plo[d] == d) { g[s] -= r[d]; } else { g[s] += r[d]; }
            r[par[d]] += r[d];
            r[d] = 0;
        }
    }
    for (var s = 0u; s < 12u; s++) { faces[o_inner() + 12u * i + s] = bitcast<u32>(clamp(g[s], -MAX_SPEED, MAX_SPEED)); }
    faces[o_mixed() + i] = 1u;
}

// flow::windward and the start of flow::exposure: 0 for a block open to the
// wind (an open path straight up to the sky, or an open face on the box's
// sides), else EXPOSE_REACH.
@compute @workgroup_size(64)
fn flow_expose_init(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    var d = EXPOSE_REACH;
    if (mask_of(i) != 0u) {
        let b = bxyz(i);
        var sky = true;
        for (var z = b.z; z < FP.cz; z++) {
            let k = ci(b.x, b.y, z);
            if (mask_of(k) == 0u || area_of(k, 5u) == 0) { sky = false; break; }
        }
        let side = (b.x == 0u && area_of(i, 0u) > 0) || (b.x + 1u == FP.cx && area_of(i, 1u) > 0) || (b.y == 0u && area_of(i, 2u) > 0) || (b.y + 1u == FP.cy && area_of(i, 3u) > 0);
        if (sky || side) { d = 0u; }
    }
    faces[o_dist(0u) + i] = d;
    var above = 0u;
    let at = bxyz(i);
    for (var z = at.z + 1u; z < FP.cz; z++) { let l = faces[o_leaf() + ci(at.x, at.y, z)]; above += 2u * ((l & 0xffffu) + (l >> 16u)); }
    faces[o_above() + i] = above;
}

// One round of flow::exposure's search (from o_dist(FP.p_in) into the other):
// each open block one past its nearest open neighbour, through open faces.
@compute @workgroup_size(64)
fn flow_expose_round(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    let src = o_dist(FP.p_in);
    var d = faces[src + i];
    if (mask_of(i) != 0u) {
        let p = vec3<i32>(bxyz(i));
        let n = dims_b();
        for (var side = 0u; side < 6u; side++) {
            if (area_of(i, side) == 0) { continue; }
            let axis = side / 2u;
            var q = p; q[axis] += select(-1, 1, (side & 1u) == 1u);
            if (q[axis] < 0 || q[axis] >= n[axis]) { continue; }
            let j = ci(u32(q.x), u32(q.y), u32(q.z));
            if (mask_of(j) == 0u) { continue; }
            d = min(d, faces[src + j] + 1u);
        }
        d = min(d, EXPOSE_REACH);
    }
    faces[o_dist(1u - FP.p_in) + i] = d;
}

// ── the pressure solve's coarse correction (flow::Aggregates) ───────────────
// The hierarchy is the CPU's, uploaded into `table` when the open cells change
// (Aggregates::to_words); its scratch (x, b, r per level) and each block's
// residual (o_r0) are in `faces`. FP.pad0: the level; FP.p_in: the colour.
// (The hierarchy lies in `table` from word FP.pad1.)
fn ag(i: u32) -> u32 { return table[FP.pad1 + i]; }
fn o_r0() -> u32 { return 43u * FP.nb; }
fn lh(l: u32) -> u32 { return ag(1u + l); }
fn lvl_n(l: u32) -> u32 { return ag(lh(l)); }
fn lvl_np(l: u32) -> u32 { return ag(lh(l) + 1u); }
fn lparent(l: u32, i: u32) -> u32 { return ag(ag(lh(l) + 2u) + i); }
fn lcolour(l: u32, i: u32) -> u32 { return ag(ag(lh(l) + 3u) + i); }
fn ldiag(l: u32, i: u32) -> I { let o = ag(lh(l) + 4u) + 2u * i; return I(ag(o), ag(o + 1u)); }
fn lx(l: u32) -> u32 { return ag(lh(l) + 9u); }
fn lb(l: u32) -> u32 { return ag(lh(l) + 10u); }
fn lr(l: u32) -> u32 { return ag(lh(l) + 11u); }
// Σ k·x_j over node i's neighbours at level l.
fn lnb_sum(l: u32, i: u32) -> I {
    let h = lh(l);
    let s0 = ag(ag(h + 5u) + i); let s1 = ag(ag(h + 5u) + i + 1u);
    var s = I(0u, 0u);
    for (var e = s0; e < s1; e++) {
        let o = ag(h + 6u) + 3u * e;
        s = add(s, mul(I(ag(o + 1u), ag(o + 2u)), fget(lx(l) + 2u * ag(o))));
    }
    return s;
}

// Each block's residual after the SOR rounds (as Flow::step's `resid`).
@compute @workgroup_size(64)
fn agg_r0(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    if (faces[o_open() + i] == 0u) { fput(o_r0() + 2u * i, I(0u, 0u)); return; }
    let b = vec3<i32>(bxyz(i));
    let n = dims_b();
    let pp = o_p();
    var sum = I(0u, 0u); var cnt = I(0u, 0u);
    for (var f = 0u; f < 6u; f++) {
        let axis = f / 2u;
        let dir = select(-1, 1, (f & 1u) == 1u);
        let ar = area_of(i, f);
        var q = b; q[axis] += dir;
        let inside = all(q >= vec3<i32>(0)) && all(q < n);
        if (!inside) { if (q.z < 0) { continue; } cnt = add(cnt, i_(1000 * ar)); continue; }
        let j = ci(u32(q.x), u32(q.y), u32(q.z));
        if (faces[o_open() + j] == 0u) { continue; }
        let k = muli(select(fget(o_give() + 6u * j + 2u * axis), fget(o_give() + 6u * i + 2u * axis), dir > 0), ar);
        sum = add(sum, mul(fget(pp + 2u * j), k));
        cnt = add(cnt, k);
    }
    fput(o_r0() + 2u * i, sub(sub(sum, muli(fget(o_div() + 2u * i), 1000 * PRESSURE_UNIT)), mul(cnt, fget(pp + 2u * i))));
}

// Level l's right-hand side: its children's residuals summed (level 0's
// children: the blocks); its correction starts at 0.
@compute @workgroup_size(64)
fn agg_restrict(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    let l = FP.pad0;
    if (i >= lvl_n(l)) { return; }
    let h = lh(l);
    var src = o_r0();
    if (l > 0u) { src = lr(l - 1u); }
    var s = I(0u, 0u);
    for (var c = ag(ag(h + 7u) + i); c < ag(ag(h + 7u) + i + 1u); c++) { s = add(s, fget(src + 2u * ag(ag(h + 8u) + c))); }
    fput(lb(l) + 2u * i, s);
    fput(lx(l) + 2u * i, I(0u, 0u));
}

// One half-round of red-black SOR at level l (colour FP.p_in).
@compute @workgroup_size(64)
fn agg_sor(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    let l = FP.pad0;
    if (i >= lvl_n(l)) { return; }
    let d = ldiag(l, i);
    if (lcolour(l, i) != FP.p_in || !gt0(d)) { return; }
    let x = fget(lx(l) + 2u * i);
    let gs = div(add(fget(lb(l) + 2u * i), lnb_sum(l, i)), d);
    fput(lx(l) + 2u * i, add(x, divi(muli(sub(gs, x), OVER_RELAX), 4)));
}

// Level l's residual: b − (diag·x − Σ k·x_j).
@compute @workgroup_size(64)
fn agg_resid(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    let l = FP.pad0;
    if (i >= lvl_n(l)) { return; }
    fput(lr(l) + 2u * i, sub(fget(lb(l) + 2u * i), sub(mul(ldiag(l, i), fget(lx(l) + 2u * i)), lnb_sum(l, i))));
}

// Level l's correction added to each node of level l − 1.
@compute @workgroup_size(64)
fn agg_prolong(@builtin(global_invocation_id) id: vec3<u32>) {
    let m = id.x + id.y * 65535u * 64u;
    let l = FP.pad0;
    if (m >= lvl_np(l)) { return; }
    let o = lx(l - 1u) + 2u * m;
    fput(o, add(fget(o), fget(lx(l) + 2u * lparent(l, m))));
}

// Level 0's correction added to each open block's pressure.
@compute @workgroup_size(64)
fn agg_apply(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb || faces[o_open() + i] == 0u) { return; }
    let p = lparent(0u, i);
    if (p == 0xffffffffu) { return; }
    let o = o_p() + 2u * i;
    fput(o, add(fget(o), fget(lx(0u) + 2u * p)));
}

// Whether the open cells (flow_mask's, at o_open()) differ from those the
// coarse correction's hierarchy was built from (the key, `FP.pad0` words
// into the table): each block that differs adds one to control word
// CTL_FLAGS + 1 + FP.p_in (0: the tick's start, 1: its end). The CPU reads
// the masks back only when one is set.
@compute @workgroup_size(64)
fn agg_changed(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x + id.y * 65535u * 64u;
    if (i >= FP.nb) { return; }
    if (faces[o_open() + i] != table[FP.pad0 + i]) { atomicAdd(&acc[ctl(CTL_FLAGS + 1u + FP.p_in)], 1u); }
}
