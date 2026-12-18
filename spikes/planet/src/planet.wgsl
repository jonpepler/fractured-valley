// The planet's tick (lib.rs: diag, u_pass, v_pass, cell) as integer compute
// shaders, bit for bit. Each function mirrors the Rust function of the same
// name; i64 is emulated with the helpers in int64.wgsl. The host prepends
// the constants (N, NN, buffer offsets and the model's constants).

struct Params { day: u32, pad0: u32, pad1: u32, pad2: u32 }
@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read> fx: array<u32>;
@group(0) @binding(2) var<storage, read> cs_in: array<u32>;
@group(0) @binding(3) var<storage, read> fs_in: array<u32>;
@group(0) @binding(4) var<storage, read_write> dg: array<u32>;
@group(0) @binding(5) var<storage, read_write> fs_out: array<u32>;
@group(0) @binding(6) var<storage, read_write> cs_out: array<u32>;
@group(0) @binding(7) var<storage, read_write> outb: array<u32>;

// cell fields
const M1 = 0u; const M2 = 1u; const H1 = 2u; const H2 = 3u; const QV = 4u; const HS = 5u;
const SOIL = 6u; const SEA = 7u; const RIVER = 8u;
// face fields
const U1 = 0u; const V1 = 1u; const U2 = 2u; const V2 = 3u;

fn cs(f: u32, c: u32) -> I { let k = (f * NN + c) * 2u; return I(cs_in[k], cs_in[k + 1u]); }
fn fsi(f: u32, c: u32) -> I { let k = (f * NN + c) * 2u; return I(fs_in[k], fs_in[k + 1u]); }
fn fso(f: u32, c: u32) -> I { let k = (f * NN + c) * 2u; return I(fs_out[k], fs_out[k + 1u]); }
fn dgv(f: u32, c: u32) -> I { let k = (f * NN + c) * 2u; return I(dg[k], dg[k + 1u]); }
fn put_dg(f: u32, c: u32, v: I) { let k = (f * NN + c) * 2u; dg[k] = v.x; dg[k + 1u] = v.y; }
fn put_fs(f: u32, c: u32, v: I) { let k = (f * NN + c) * 2u; fs_out[k] = v.x; fs_out[k + 1u] = v.y; }
fn put_cs(f: u32, c: u32, v: I) { let k = (f * NN + c) * 2u; cs_out[k] = v.x; cs_out[k + 1u] = v.y; }
fn put_out(f: u32, c: u32, v: I) { let k = (f * NN + c) * 2u; outb[k] = v.x; outb[k + 1u] = v.y; }
fn fxi(off: u32, k: u32) -> I { return I(fx[off + 2u * k], fx[off + 2u * k + 1u]); }
fn land(c: u32) -> bool { return fx[OFF_LAND + c] != 0u; }
fn next(c: u32) -> u32 { return fx[OFF_NEXT + c]; }
fn zs(c: u32) -> I { return fxi(OFF_ZS, c); }

fn idx(i: u32, j: u32) -> u32 { return (j % N) * N + (i % N); }
fn c_(v: i32) -> I { return i_(v); }
fn add3(a: I, b: I, c: I) -> I { return add(add(a, b), c); }
fn add4(a: I, b: I, c: I, d: I) -> I { return add(add(a, b), add(c, d)); }

// ── temperatures ─────────────────────────────────────────────────────────
fn layer_t(h: I, m: I, gz: i32) -> I { return div(mul(sub(mul_div(h, c_(G_MM), m), c_(gz)), c_(1000)), c_(CP)); }
fn surface_t(hs: I, l: bool) -> I {
    if (l) { return mul_div(hs, c_(1000), c_(C_LAND)); }
    if (!lt(hs, HS_FREEZE)) { return mul_div(hs, c_(1000), c_(C_SEA)); }
    let hs_ice = sub(HS_FREEZE, L_ICE);
    if (!lt(hs, hs_ice)) { return c_(T_FREEZE - 1); }
    return mx(sub(c_(T_FREEZE - 1), mul_div(sub(hs_ice, hs), c_(1000), c_(C_ICE))), c_(150000));
}
fn qs_at(t: I) -> I {
    let k = clamp(bitcast<i32>(div(t, c_(100)).x) - QS_T0_DK, 0, QS_LEN - 1);
    return fxi(OFF_QS, u32(k));
}
fn clamp_(a: I, lo: i32, hi: i32) -> I { return mn(mx(a, c_(lo)), c_(hi)); }
fn rh_pm(q: I, m1: I, t1: I) -> I { return mul_div(q, c_(1000), mx(mul_div(div(mul(qs_at(t1), c_(4)), c_(3)), m1, c_(19620)), c_(1))); }
fn ke(m: I, u: I, v: I) -> I { return mul_div(m, div(add(mul(u, u), mul(v, v)), K_1E6), K_KE); }

@compute @workgroup_size(64)
fn diag(@builtin(global_invocation_id) gid: vec3<u32>) {
    let c = gid.x;
    if (c >= NN) { return; }
    put_dg(0u, c, layer_t(cs(H1, c), cs(M1, c), GZ1));
    put_dg(1u, c, layer_t(cs(H2, c), cs(M2, c), GZ2));
    put_dg(2u, c, surface_t(cs(HS, c), land(c)));
}

// ── momentum ─────────────────────────────────────────────────────────────
struct Acc { a1: I, a2: I }
fn rt(t: I, lnp: I) -> I { return mul_div(mul_div(mul(t, lnp), c_(287 * DT), c_(DX_MM)), c_(1000000), c_(1 << 30u)); }
fn pgf(a: u32, b: u32) -> Acc {
    let psa = add(cs(M1, a), cs(M2, a)); let psb = add(cs(M1, b), cs(M2, b));
    let t1a = dgv(0u, a); let t1b = dgv(0u, b); let t2a = dgv(1u, a); let t2b = dgv(1u, b);
    let t1f = div(add(t1a, t1b), c_(2));
    let t2f = div(add(t2a, t2b), c_(2));
    let psf = div(add(psa, psb), c_(2));
    let dps = sub(psb, psa);
    let dz = sub(zs(b), zs(a));
    let zterm = mul_div(dz, K_GDT, c_(DX_MM));
    let lnp = mul_div(dps, c_(1 << 30u), psf);
    let a1 = add3(rt(t1f, lnp), mul_div(sub(t1b, t1a), K_LN43, c_(DX_MM)), zterm);
    let a2 = add3(rt(t2f, lnp), mul_div(add(sub(t1b, t1a), sub(t2b, t2a)), K_LN2, c_(DX_MM)), zterm);
    return Acc(neg_(a1), neg_(a2));
}

fn advect(w: I, w_back: I, w_fwd: I, w_side_back: I, w_side_fwd: I, ua: I, ub: I) -> I {
    let dx = select(sub(w_fwd, w), sub(w, w_back), gt0(ua));
    let dy = select(sub(w_side_fwd, w), sub(w, w_side_back), gt0(ub));
    return neg_(add(mul_div(ua, mul(dx, c_(DT)), K_DXUM), mul_div(ub, mul(dy, c_(DT)), K_DXUM)));
}

fn finish(w: I, accel: I, cor: I, adv: I, lap: I, tau: i32, w_up: I) -> I {
    let visc = mul_div(lap, c_(VISC), c_(10000));
    var drag = div(mul(w, c_(DT)), c_(tau));
    if (tau < 0) {
        // the drag's speed is the ground wind: w extrapolated down along the shear (lib.rs drag)
        let ground = sub(w, div(mul(sub(w_up, w), c_(SHEAR_PM)), c_(1000)));
        drag = mul_div(w, mul(c_(DT), add(abs_(ground), c_(U_GUST))), mul(c_(-tau), c_(1000000)));
    }
    return sub(add(add4(w, accel, cor, adv), visc), drag);
}

// one layer's new u at the west face of cell c (fields: ku = u, kv = v)
fn u_face(ku: u32, kv: u32, c: u32, accel: I, tau: i32, w_up: I) -> I {
    let i = c % N; let j = c / N;
    let w = fsi(ku, c);
    let vbar = div(add4(fsi(kv, idx(i + N - 1u, j)), fsi(kv, c), fsi(kv, idx(i + N - 1u, j + 1u)), fsi(kv, idx(i, j + 1u))), c_(4));
    let ue = fsi(ku, idx(i + 1u, j)); let uw = fsi(ku, idx(i + N - 1u, j));
    let un = fsi(ku, idx(i, j + 1u)); let us = fsi(ku, idx(i, j + N - 1u));
    let cor = mul_div(vbar, fxi(OFF_FU, j), c_(1 << 24u));
    let adv = advect(w, uw, ue, us, un, w, vbar);
    return finish(w, accel, cor, adv, sub(add4(ue, uw, un, us), mul(w, c_(4))), tau, w_up);
}

fn v_face(ku: u32, kv: u32, c: u32, accel: I, tau: i32, w_up: I) -> I {
    let i = c % N; let j = c / N;
    let w = fsi(kv, c);
    let s = idx(i, j + N - 1u);
    let s_e = idx(i + 1u, j + N - 1u);
    let e = idx(i + 1u, j);
    let ubar_new = div(add4(fso(ku, s), fso(ku, s_e), fso(ku, c), fso(ku, e)), c_(4));
    let ubar = div(add4(fsi(ku, s), fsi(ku, s_e), fsi(ku, c), fsi(ku, e)), c_(4));
    let vn = fsi(kv, idx(i, j + 1u)); let vs = fsi(kv, s); let ve = fsi(kv, e); let vw = fsi(kv, idx(i + N - 1u, j));
    let cor = neg_(mul_div(ubar_new, fxi(OFF_FV, j), c_(1 << 24u)));
    let adv = advect(w, vs, vn, vw, ve, w, ubar);
    return finish(w, accel, cor, adv, sub(add4(vn, vs, ve, vw), mul(w, c_(4))), tau, w_up);
}

// divergence × dx of cell c from the old faces, and the damping between cells c and a
fn divg(ku: u32, kv: u32, c: u32) -> I {
    let i = c % N; let j = c / N;
    return add(sub(fsi(ku, idx(i + 1u, j)), fsi(ku, c)), sub(fsi(kv, idx(i, j + 1u)), fsi(kv, c)));
}
fn ddamp(ku: u32, kv: u32, c: u32, a: u32) -> I { return div(mul(sub(divg(ku, kv, c), divg(ku, kv, a)), c_(KDIV)), c_(1000)); }

@compute @workgroup_size(64)
fn upass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let c = gid.x;
    if (c >= NN) { return; }
    let i = c % N; let j = c / N;
    let a = idx(i + N - 1u, j);
    let acc = pgf(a, c);
    let tau = select(TAU_SEA, TAU_LAND, land(a) || land(c));
    let mix = div(mul(sub(fsi(U2, c), fsi(U1, c)), c_(DT)), fxi(OFF_TAUV, 2u * j + 1u));
    let dd1 = ddamp(U1, V1, c, a);
    let dd2 = ddamp(U2, V2, c, a);
    put_fs(U1, c, u_face(U1, V1, c, add(add(acc.a1, mix), dd1), tau, fsi(U2, c)));
    put_fs(U2, c, u_face(U2, V2, c, add(sub(acc.a2, mix), dd2), TAU_UP, c_(0)));
}

@compute @workgroup_size(64)
fn vpass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let c = gid.x;
    if (c >= NN) { return; }
    let i = c % N; let j = c / N;
    let a = idx(i, j + N - 1u);
    let acc = pgf(a, c);
    let tau = select(TAU_SEA, TAU_LAND, land(a) || land(c));
    let mix = div(mul(sub(fsi(V2, c), fsi(V1, c)), c_(DT)), fxi(OFF_TAUV, 2u * j));
    let dd1 = ddamp(U1, V1, c, a);
    let dd2 = ddamp(U2, V2, c, a);
    put_fs(V1, c, v_face(U1, V1, c, add(add(acc.a1, mix), dd1), tau, fsi(V2, c)));
    put_fs(V2, c, v_face(U2, V2, c, add(sub(acc.a2, mix), dd2), TAU_UP, c_(0)));
}

// ── transport and column physics ─────────────────────────────────────────
fn mass_flux(ma: I, mb: I, w: I) -> I {
    let fm = mul_div(div(add(ma, mb), c_(2)), mul(w, c_(DT)), K_DXUM);
    if (gt0(fm)) { return mn(fm, div(ma, c_(8))); }
    return mx(fm, neg_(div(mb, c_(8))));
}
struct Flux { m: I, h: I, q: I }
fn face(ma: I, mb: I, ha: I, hb: I, qa: I, qb: I, w: I) -> Flux {
    let fm = mass_flux(ma, mb, w);
    if (!isneg(fm)) { return Flux(fm, mul_div(fm, ha, ma), mul_div(fm, qa, ma)); }
    return Flux(fm, mul_div(fm, hb, mb), mul_div(fm, qb, mb));
}
// log2(x) in 1/1024ths for 2^11 <= x < 2^42 (lib.rs log2_fx)
fn log2_fx(x: I) -> I {
    let k = 63u - clz64(x);
    let r = sub(x, shl64(c_(1), k));
    let s = k - 10u; // 1..31 here
    let lo = (r.x >> s) | (r.y << (32u - s));
    return add(c_(i32(k) * 1024), I(lo, r.y >> s));
}
// a layer's emissivity: dry + a per doubling of (vapour + Q0) above Q0 (lib.rs eps_vapour)
fn eps_vapour(dry: I, q: I, a: i32, cap: I) -> I {
    let d = sub(log2_fx(add(q, c_(Q0))), log2_fx(c_(Q0)));
    return mn(add(dry, div(mul(c_(a), d), c_(1024))), cap);
}

fn emit(t_mk: I, eps: I) -> I {
    let t = div(t_mk, c_(100));
    let t2 = mul(t, t);
    return mul_div(mul_div(t2, mul(t2, c_(567 * DT)), K_1E14), eps, c_(1000));
}

@compute @workgroup_size(64)
fn cell(@builtin(global_invocation_id) gid: vec3<u32>) {
    let c = gid.x;
    if (c >= NN) { return; }
    let i = c % N; let j = c / N;
    let w = idx(i + N - 1u, j);
    let e = idx(i + 1u, j);
    let so = idx(i, j + N - 1u);
    let no = idx(i, j + 1u);
    let lnd = land(c);
    let zero = I(0u, 0u);

    var m1 = cs(M1, c); var m2 = cs(M2, c); var h1 = cs(H1, c); var h2 = cs(H2, c); var q = cs(QV, c);
    // inflow at W and S, outflow at E and N
    var fa = array<u32, 4>(w, c, so, c);
    var fb = array<u32, 4>(c, e, c, no);
    var ff = array<u32, 4>(c, e, c, no);
    for (var k = 0u; k < 4u; k++) {
        let a = fa[k]; let b = fb[k];
        let along = select(V1, U1, k < 2u);
        let fl = face(cs(M1, a), cs(M1, b), cs(H1, a), cs(H1, b), cs(QV, a), cs(QV, b), fso(along, ff[k]));
        if (k % 2u == 0u) { m1 = add(m1, fl.m); h1 = add(h1, fl.h); q = add(q, fl.q); }
        else { m1 = sub(m1, fl.m); h1 = sub(h1, fl.h); q = sub(q, fl.q); }
        let along2 = select(V2, U2, k < 2u);
        let f2 = face(cs(M2, a), cs(M2, b), cs(H2, a), cs(H2, b), zero, zero, fso(along2, ff[k]));
        if (k % 2u == 0u) { m2 = add(m2, f2.m); h2 = add(h2, f2.h); }
        else { m2 = sub(m2, f2.m); h2 = sub(h2, f2.h); }
    }

    // the interface flux that keeps the layers half and half
    var rain = zero;
    let x = sub(m1, div(add(m1, m2), c_(2)));
    if (gt0(x)) {
        let hx = mul_div(h1, x, m1);
        let qx = mul_div(q, x, m1);
        m1 = sub(m1, x); m2 = add(m2, x); h1 = sub(h1, hx); q = sub(q, qx);
        h2 = add(h2, add(hx, mul(c_(LAT), qx)));
        rain = add(rain, qx);
    } else if (isneg(x)) {
        let hx = mul_div(h2, neg_(x), m2);
        m2 = add(m2, x); m1 = sub(m1, x); h2 = sub(h2, hx); h1 = add(h1, hx);
    }

    // ocean heat transport
    var hs = cs(HS, c);
    var nbs = array<u32, 4>(w, e, so, no);
    if (!lnd) {
        for (var k = 0u; k < 4u; k++) {
            let nb = nbs[k];
            if (!land(nb)) { hs = add(hs, mul_div(sub(dgv(2u, nb), dgv(2u, c)), c_(OCEAN_K * DT), c_(1000))); }
        }
    }

    // rivers
    var soil = cs(SOIL, c); var sea = cs(SEA, c);
    var river = zero;
    if (lnd) { river = sub(cs(RIVER, c), div(cs(RIVER, c), c_(16))); }
    for (var k = 0u; k < 4u; k++) {
        let nb = nbs[k];
        if (land(nb) && next(nb) == c) {
            let moved = div(cs(RIVER, nb), c_(16));
            if (lnd) { river = add(river, moved); } else { sea = add(sea, moved); }
        }
    }

    let t1 = layer_t(h1, m1, GZ1);
    let t2 = layer_t(h2, m2, GZ2);
    let ts = surface_t(hs, lnd);

    // sunlight
    let rh = rh_pm(q, m1, t1);
    // cloud: the share above saturation for humidity spread ±CLOUD_SIGMA, times the level's brightness (lib.rs cloud_pm)
    let cloud = div(mul(c_(CLOUD_MAX), clamp_(sub(rh, c_(1000 - CLOUD_SIGMA)), 0, 2 * CLOUD_SIGMA)), c_(2 * CLOUD_SIGMA));
    let sun_top = div(mul(fxi(OFF_INSOL, P.day * N + j), c_(DT)), c_(1000));
    let a2 = div(mul(sun_top, c_(8)), c_(100));
    let a1 = div(mul(sun_top, c_(12)), c_(100));
    let at_ground = sub(sub(sub(sun_top, mul_div(sun_top, cloud, c_(1000))), a1), a2);
    var albedo = c_(select(ALB_SEA, ALB_ICE, lt(ts, c_(T_FREEZE))));
    if (lnd) { albedo = add(c_(ALB_LAND), div(mul(c_(ALB_SNOW - ALB_LAND), clamp_(sub(c_(273000), ts), 0, 5000)), c_(5000))); }
    let a_s = div(mul(at_ground, sub(c_(1000), albedo)), c_(1000));
    h1 = add(h1, a1);
    h2 = add(h2, a2);
    hs = add(hs, a_s);
    let sun = add3(a1, a2, a_s);

    // infrared
    let eps1 = eps_vapour(c_(EPS1), q, EPS_A1, c_(960));
    let eps2 = eps_vapour(c_(EPS2), q, EPS_A2, c_(900));
    let up0 = emit(ts, c_(1000));
    let e1 = emit(t1, eps1);
    let e2 = emit(t2, eps2);
    let ab1 = mul_div(up0, eps1, c_(1000));
    let up1 = add(sub(up0, ab1), e1);
    let ab2 = mul_div(up1, eps2, c_(1000));
    let olr = add(sub(up1, ab2), e2);
    let ab1d = mul_div(e2, eps1, c_(1000));
    let dn1 = add(sub(e2, ab1d), e1);
    hs = add(hs, sub(dn1, up0));
    h1 = add(h1, sub(add(ab1, ab1d), mul(c_(2), e1)));
    let rad2 = sub(ab2, mul(c_(2), e2));
    h2 = add(h2, rad2);

    // surface wind speed (mm/s)
    let spd_um = div(add4(abs_(fso(U1, c)), abs_(fso(U1, e)), abs_(fso(V1, c)), abs_(fso(V1, no))), c_(2));
    let speed = add(c_(EVAP_GUST), div(spd_um, c_(1000)));

    // sensible heat
    let ta = add(t1, div(mul(c_(6500), sub(c_(2800), zs(c))), c_(1000)));
    var k = add(c_(KSH), div(speed, c_(1000)));
    if (lt(ta, ts)) { k = mul(c_(3), k); }
    let sh = mul_div(sub(ts, ta), mul(k, c_(DT)), c_(1000));
    hs = sub(hs, sh);
    h1 = add(h1, sh);

    // evaporation
    let q1_ppm = mul_div(q, c_(19620), m1);
    let dq = mx(sub(qs_at(ts), div(mul(q1_ppm, c_(3)), c_(2))), zero);
    var ev = mul_div(mul(speed, dq), c_(78 * DT), c_(100000000));
    if (lnd) { ev = mn(mul_div(ev, soil, c_(SOIL_CAP)), soil); soil = sub(soil, ev); }
    else { ev = mn(ev, sea); sea = sub(sea, ev); }
    q = add(q, ev);
    hs = sub(hs, mul(c_(LAT), ev));

    // large-scale condensation
    let qsat1 = mul_div(div(mul(qs_at(t1), c_(4)), c_(3)), m1, c_(19620));
    if (lt(qsat1, q)) {
        let cond = div(sub(q, qsat1), c_(2));
        q = sub(q, cond);
        h1 = add(h1, mul(c_(LAT), cond));
        rain = add(rain, cond);
    }

    // convection
    let s1 = mul_div(h1, c_(G_MM), m1);
    let s2 = mul_div(h2, c_(G_MM), m2);
    let mse1 = add(s1, mul_div(q, c_(LAT * G_MM), m1));
    let inst = sub(mse1, s2);
    if (gt0(inst)) {
        let xc = mul_div(m1, mul(mn(inst, c_(D_SCALE)), c_(DT)), c_(D_SCALE * TAU_C));
        let qx = mul_div(q, xc, m1);
        let dry = mul_div(xc, sub(s2, s1), c_(G_MM));
        q = sub(q, qx);
        h1 = add(h1, dry);
        h2 = add(h2, sub(mul(c_(LAT), qx), dry));
        rain = add(rain, qx);
    }

    if (lnd) {
        soil = add(soil, rain);
        if (lt(c_(SOIL_CAP), soil)) { river = add(river, sub(soil, c_(SOIL_CAP))); soil = c_(SOIL_CAP); }
    } else {
        sea = add(sea, rain);
    }

    let dk1 = sub(ke(m1, fso(U1, c), fso(V1, c)), ke(cs(M1, c), fsi(U1, c), fsi(V1, c)));
    let dk2 = sub(ke(m2, fso(U2, c), fso(V2, c)), ke(cs(M2, c), fsi(U2, c), fsi(V2, c)));
    h1 = sub(h1, dk1);
    h2 = sub(h2, dk2);

    put_cs(M1, c, m1); put_cs(M2, c, m2); put_cs(H1, c, h1); put_cs(H2, c, h2); put_cs(QV, c, q);
    put_cs(HS, c, hs); put_cs(SOIL, c, soil); put_cs(SEA, c, sea); put_cs(RIVER, c, river);
    put_out(0u, c, sun); put_out(1u, c, olr); put_out(2u, c, rain); put_out(3u, c, add(dk1, dk2));
}
