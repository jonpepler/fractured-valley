// The radiation phase of fv-core (rad.rs: emit, send, push_split, the sky,
// the surroundings and the sunward sides, trace, trace_beam, settle) as
// integer compute shaders, bit for bit, with the Monte Carlo packets method.
//
//   1. rad_optics: each cell's optics byte (clear, opaque); rad_clear_bricks:
//      per brick, whether all its cells are clear (a walk crosses such a
//      brick in one step, as rad::step_box).
//   2. rad_count: each cell's emission (and the steady sources of the part
//      traced in this pass: their packets and beams), counted only.
//   3. rad_scan_local, rad_scan_bricks: an exclusive prefix sum of those
//      counts over cells in cell order, so each cell's packets have fixed
//      slots (never an atomic counter).
//   4. rad_emit: the same emission again, written into those slots. Every
//      packet carries its own random stream, seeded as on the CPU.
//   5. rad_trace, rad_trace_steady: packets, a thread each (fewer on a CPU
//      adapter, each taking the next packet when its own is spent:
//      `walk_list`); rad_trace_beams: one thread per beam, its scatters
//      into a pool that rad_trace_scatter traces the same way. A walk
//      crosses an all-clear brick in one step (rad::step_box). Deposits
//      are commutative 64-bit integer adds (u32 atomics, the carry by
//      hand), so the totals don't depend on the order.
//   6. rad_settle: the traced part's deposits replace that part in the
//      steady cache; each cell gives up what it emitted and keeps what it
//      absorbed, the sum of the cache's parts included.
//   7. rad_pack (a window's): what changed, packed for the host.
//
// A tick traces one part of the steady sources (U.part, rad::steady_part),
// in the same pass as the emission. With no cache yet it traces all four:
// first the other three, each in a pass of its own that only stores its
// part (U.emit == 0), then the tick's own pass.
//
// The world's bricks each lie in a slot, its cells in fv-core's order. A
// whole box's brick is in the slot of its own number. A window of the
// levels is a sparse box (U.sparse): it holds only the bricks light meets
// something in, in any slots, with holes. The rest of it is clear air
// (rad::held), which a walk crosses as a clear brick. Tables after the cells
// say which brick is where, and the streams are seeded by a cell's index in
// the full box, as on the CPU. The bricks at such a box's sides and top that
// it doesn't hold still let the sky and the surroundings in
// (rad::implicit_edge_bricks): they are numbered on after the slots, and
// only the counts, the emission and the tallies know of them.

struct RadParams {
    n: u32, nx: u32, ny: u32, nz: u32,
    // The part of the steady sources this pass traces (0..4).
    bx: u32, by: u32, part: u32,
    cap_p: u32, cap_s: u32, cap_b: u32,
    // 1: the cells come from (rad_gather) and the results go to the brick
    // pool's state (binding 8), its copy at word `pool_copy`; 2: so do those
    // of the bricks U.at_pool names, and the results come back as well.
    pool: u32, pool_copy: u32,
    // The beams' scatter pool's packet slots (see `scatter`).
    cap_sc: u32,
    // 1: the tick's pass (emission, tracing, settling the cells); 0: a pass
    // that only traces a part of the steady sources and stores it.
    emit: u32,
    // The most threads a packet-tracing kernel runs (`walk_list`).
    lanes: u32,
    // Nonzero: a sparse box. The slots in use, those and the edge bricks not
    // held, and the most of these there is room for (`n`: the slots' cells
    // there is room for).
    sparse: u32, live: u32, all: u32, nb: u32,
    // The tables after the cells: each brick number's place in the full box
    // (a hole: NOT_HELD), the slot of each place, each slot's in the pool
    // (NOT_HELD: sent by the host; with TAKE_ONLY: a brick whose results the
    // pool must not have).
    at_brick: u32, at_held: u32, at_pool: u32,
    // Slots in the list of what the host must place (`push_exit`), and
    // whether packets leaving by a side or the floor go into it.
    cap_x: u32, exits: u32,
    // The pool's layout: words in a copy, where its heat group starts,
    // whether its gases are 32 bits.
    pool_words: u32, pool_heat: u32, pool_compact: u32,
    // All the parts of the steady sources traced this tick, a bit each.
    parts: u32,
    // Where the land seen from each side cell starts (rad::Horizon).
    at_sides: u32,
}
@group(0) @binding(0) var<uniform> U: RadParams;
// Per slot, CW words a cell, field by field (512 cells' first words, then
// their second: see `load`), then the tables (U.at_brick).
@group(0) @binding(1) var<storage, read> cells: array<u32>;
// The per-tick world constants (first 256 words), then the substances and
// fv-core's tables (offsets R_* set by the host).
@group(0) @binding(2) var<storage, read> tab: array<u32>;
// Per cell 3 counts (then their offsets within the brick; the edge bricks
// not held too), the optics bytes, per brick 3 sums (then offsets), the 3
// totals, 12 indirect words,
// then the 3 totals' highest over this tick's passes and the beams'
// scatters' highest (for the host), then per brick whether it is all clear.
@group(0) @binding(3) var<storage, read_write> scr: array<u32>;
// The packets (PW words each): the emitted, then the steady ones, then the
// beams (BW words each), then the beams' scatter pool (U.cap_sc packets),
// then the host's list (`push_exit`).
@group(0) @binding(4) var<storage, read_write> pk: array<u32>;
// Per cell EW words from the emission, then per cell RW words of results.
@group(0) @binding(5) var<storage, read_write> outb: array<u32>;
// Deposits: per cell 12 words (gas, solid, light ×3, dose), then the steady
// sources' per cell 10 (gas, solid, light ×3), then per brick 6 (escaped,
// escaped from the steady sources, came in from the sky and surroundings),
// then the count of the beams' scatters (`scatter`) and three counters
// (`walk_ctr`); then, kept over the tick's passes, the count of the host's
// list, the infrared that left by a side or the floor (2 words) and the
// words rad_pack packed.
@group(0) @binding(6) var<storage, read_write> acc: array<atomic<u32>>;
// The steady sources' cache, part by part: per cell 10 words (to_solid,
// to_gas, light ×3), 10·n a part (the last of the four behind the deposits:
// `part_at`); then per part and brick 4 words (came in, went out), written
// by the pass that traced the part, for the host.
@group(0) @binding(7) var<storage, read_write> stc: array<u32>;
// The brick pool's state (pool.rs's layout: U.pool_*), when
// radiation runs on the state the other phases left on the GPU.
@group(0) @binding(8) var<storage, read_write> pst: array<u32>;

// common.wgsl's diffuse_face reads these; radiation doesn't use them.
fn gas(c: u32, k: u32) -> I { return I(0u, 0u); }
fn ambient() -> I { return I(0u, 0u); }

const ONEQ: i32 = 65536;
const ONE_F: I = I(0u, 1u); // Fraction::ONE
const ZERO: I = I(0u, 0u);
const GOLD: I = I(0x7f4a7c15u, 0x9e3779b9u);
const OPT_CLEAR: u32 = 1u;
const OPT_OPAQUE: u32 = 2u;
const CW: u32 = 35u;
const SW: u32 = 24u;
const PW: u32 = 12u;
const BW: u32 = 18u;
const EW: u32 = 14u;
const RW: u32 = 16u;
const MAX_K: u32 = 6000u;
const SOOT: u32 = 5u;
const DROPS: u32 = 6u;
const VAP: u32 = 3u;

// World constants (i64 each, at word 2k of `tab`).
const W_SEED: u32 = 0u;
const W_TICK: u32 = 1u;
const W_KAMB: u32 = 2u;
const W_KSKY: u32 = 3u;
const W_SUNW: u32 = 4u;
const W_SUNDIR: u32 = 5u;
const W_MOONUW: u32 = 8u;
const W_MOONDIR: u32 = 9u;
const W_SUNTOP: u32 = 12u;
const W_SKYMJ: u32 = 16u;
const W_SKYSPLIT: u32 = 17u;
const W_IR: u32 = 21u;
const W_IRSPLIT: u32 = 22u;
const W_MOONTOP_W: u32 = 26u;
const W_MOONTOP_F: u32 = 30u;
const W_SIDESUN: u32 = 34u;
const W_SIDEMOON_W: u32 = 42u;
const W_SIDEMOON_F: u32 = 50u;
const W_FACESPLIT: u32 = 58u;
const W_SKYESPLIT: u32 = 62u;
const W_EFACE: u32 = 66u;

fn t64(o: u32) -> I { return I(tab[o], tab[o + 1u]); }
fn wc(k: u32) -> I { return t64(2u * k); }
fn wci(k: u32) -> i32 { return bitcast<i32>(tab[2u * k]); }

// ── 64-bit helpers ────────────────────────────────────────────────────────
fn shr64(a: I, s: u32) -> I { return I((a.x >> s) | (a.y << (32u - s)), a.y >> s); }
fn xor64(a: I, b: I) -> I { return I(a.x ^ b.x, a.y ^ b.y); }
// Fraction::of: (v × f) >> 32, through 128 bits, as i64.
fn of_f(f: I, m: I) -> I { let w = mulw(m, f); return I(w.y, w.z); }
// A 128-bit value times a u32 (exact, wrapping at 2¹²⁸).
fn wmulu(a: W, b: u32) -> W {
    let p0 = mul32w(a.x, b); let p1 = mul32w(a.y, b); let p2 = mul32w(a.z, b);
    let s1 = add(I(p1.x, 0u), I(p0.y, 0u));
    let s2 = add(add(I(p2.x, 0u), I(p1.y, 0u)), I(s1.y, 0u));
    return W(p0.x, s1.x, s2.x, a.w * b + p2.y + s2.y);
}
// i64::saturating_add.
fn sat_add(a: I, b: I) -> I {
    let r = add(a, b);
    if (isneg(a) == isneg(b) && isneg(r) != isneg(a)) { return select(I(0xffffffffu, 0x7fffffffu), I(0u, 0x80000000u), isneg(a)); }
    return r;
}
// v / ONE (Q16), truncating toward zero, for results that fit in i32.
fn q16t(v: I) -> i32 {
    let q = shr64(abs_(v), 16u);
    return select(i32(q.x), -i32(q.x), isneg(v));
}
// q16t(mul(i_(d), t)) for t ≥ 0: one 32 × 32 → 64 multiply when t fits in
// 32 bits (it does, along a ray: t is under two cell lengths in Q16).
fn q16mul_t(d: i32, t: I) -> i32 {
    if (t.y == 0u && d != i32(SIGN)) {
        let p = mul32w(u32(abs(d)), t.x);
        let q = (p.x >> 16u) | (p.y << 16u);
        return select(i32(q), -i32(q), d < 0);
    }
    return q16t(mul(i_(d), t));
}

// ── rng: splitmix64, as fv-core's rng.rs ──────────────────────────────────
fn mix64(z0: I) -> I {
    var z = mul(xor64(z0, shr64(z0, 30u)), I(0x1ce4e5b9u, 0xbf58476du));
    z = mul(xor64(z, shr64(z, 27u)), I(0x133111ebu, 0x94d049bbu));
    return xor64(z, shr64(z, 31u));
}
fn hash4(a: I, b: I, c: I, d: I) -> I {
    return mix64(add(mix64(add(mix64(add(mix64(xor64(a, GOLD)), b)), c)), d));
}
fn nxt(s: ptr<function, I>) -> I { *s = add(*s, GOLD); return mix64(*s); }
// Stream::below: (next × n) >> 64.
fn below(s: ptr<function, I>, n: I) -> I { return umulw(nxt(s), n).zw; }
fn belowu(s: ptr<function, I>, n: u32) -> u32 { return below(s, I(n, 0u)).x; }
// Stream::chance: (next >> 32) < p.
fn chance(s: ptr<function, I>, p: I) -> bool { return ult(I(nxt(s).y, 0u), p); }

// ── the world ─────────────────────────────────────────────────────────────
fn inside(p: vec3<i32>) -> bool {
    return p.x >= 0 && p.y >= 0 && p.z >= 0 && u32(p.x) < U.nx && u32(p.y) < U.ny && u32(p.z) < U.nz;
}
// A cell of a sparse box's that it doesn't hold: clear air.
const NOT_HELD: u32 = 0xffffffffu;
const TAKE_ONLY: u32 = 0x80000000u;
// rad::held: the cell's index, by slot.
fn idx(p: vec3<i32>) -> u32 {
    let x = u32(p.x); let y = u32(p.y); let z = u32(p.z);
    var b = ((z / 8u) * U.by + y / 8u) * U.bx + x / 8u;
    if (U.sparse != 0u) { b = cells[U.at_held + b]; }
    return select(b * 512u + ((z % 8u) * 8u + y % 8u) * 8u + x % 8u, NOT_HELD, b == NOT_HELD);
}
// Brick number b's place in the full box (NOT_HELD: a hole).
fn place(b: u32) -> u32 {
    var d = b;
    if (U.sparse != 0u) { d = cells[U.at_brick + b]; }
    return d;
}
// Where the cell at index i of the full box lies.
fn coords(i: u32) -> vec3<i32> {
    let b = i / 512u; let l = i % 512u;
    let o = vec3<u32>(b % U.bx * 8u, b / U.bx % U.by * 8u, b / (U.bx * U.by) * 8u);
    return vec3<i32>(o + vec3<u32>(l % 8u, l / 8u % 8u, l / 64u));
}
// Cells counted: the slots' and the edge bricks' not held.
fn nc() -> u32 { return 512u * U.nb; }
fn opt_at(i: u32) -> u32 { return select(scr[3u * nc() + select(i, 0u, i == NOT_HELD)], OPT_CLEAR, i == NOT_HELD); }
fn opaque_at(p: vec3<i32>) -> bool { return (opt_at(idx(p)) & OPT_OPAQUE) != 0u; }

struct C {
    sub: u32, solid: array<I, 3>, water: I, gas: array<I, 7>,
    energy: I, solid_energy: I, skin: I, nuclear: I, flame: I, ice: I,
}
// Where cell i's word f is.
fn at_cell(i: u32, f: u32) -> u32 { return (i / 512u * CW + f) * 512u + i % 512u; }
fn cw(o: u32) -> I { return I(cells[o], cells[o + 512u]); }
fn load(i: u32) -> C {
    let o = at_cell(i, 0u);
    var x: C;
    x.sub = cells[o];
    for (var j = 0u; j < 3u; j++) { x.solid[j] = cw(o + 512u * (1u + 2u * j)); }
    x.water = cw(o + 512u * 7u);
    for (var k = 0u; k < 7u; k++) { x.gas[k] = cw(o + 512u * (9u + 2u * k)); }
    x.energy = cw(o + 512u * 23u); x.solid_energy = cw(o + 512u * 25u); x.skin = cw(o + 512u * 27u); x.nuclear = cw(o + 512u * 29u); x.flame = cw(o + 512u * 31u); x.ice = cw(o + 512u * 33u);
    return x;
}
// A substance's fields that radiation reads; `alb` is band_albedo per band.
struct S { full_mass: I, porosity: I, permeable: bool, spv: I, sh: I, alb: array<I, 4>, ion: I, decay: I, pen: I }
fn subst(id: u32) -> S {
    let o = R_SUBS + id * SW;
    var s: S;
    s.full_mass = t64(o); s.porosity = t64(o + 2u); s.permeable = tab[o + 4u] != 0u; s.spv = t64(o + 5u); s.sh = t64(o + 7u);
    for (var b = 0u; b < 4u; b++) { s.alb[b] = t64(o + 9u + 2u * b); }
    s.ion = t64(o + 17u); s.decay = t64(o + 19u); s.pen = t64(o + 21u);
    return s;
}

// ── a cell's derived quantities (cell.rs), as in react.wgsl ──────────────
fn solid_mass(x: C) -> I { return add(add(x.solid[0], x.solid[1]), x.solid[2]); }
fn cgas_mass(x: C) -> I { var m = ZERO; for (var k = 0u; k < 7u; k++) { m = add(m, x.gas[k]); } return m; }
fn has_solid(x: C) -> bool { return gt0(solid_mass(x)) || gt0(x.water) || gt0(x.ice); }
fn open_water(x: C) -> bool { return x.sub == 0u && (gt0(x.water) || gt0(x.ice)); }
fn gas_capacity(x: C) -> I { var c = ZERO; for (var k = 0u; k < 7u; k++) { c = add(c, muli(x.gas[k], C_GAS_SH[k])); } return c; }
fn solid_capacity(x: C, s: S) -> I {
    return add(add(mul(add(x.solid[0], x.solid[2]), s.sh), muli(x.solid[1], R_CHAR_SH)), add(muli(x.water, R_WATER_SH), muli(x.ice, R_ICE_SH)));
}
fn latent(x: C) -> I { return muli(x.gas[VAP], C_LATENT); }
fn solid_share(x: C, s: S) -> I {
    if (iszero(s.full_mass)) { return ZERO; }
    let filled = sub(ONE_F, s.porosity);
    let share = wdiv(mulw(filled, mx(solid_mass(x), ZERO)), widen(s.full_mass));
    if (wisneg(share)) { return ZERO; }
    if (share.z != 0u || share.w != 0u || ult(ONE_F, share.xy)) { return ONE_F; }
    return share.xy;
}
fn opaque(x: C, s: S) -> bool { return !(s.permeable || ult(solid_share(x, s), I(0x0cccccccu, 0u))); }
fn skin_capacity(x: C, s: S) -> I {
    if (opaque(x, s) || !s.permeable) { return divi(muli(solid_capacity(x, s), R_SKIN_PERMILLE), 1000); } // a thin dense solid keeps its surface layer (bug 33)
    if (!gt0(s.spv) || iszero(solid_mass(x))) { return ZERO; }
    let k = min(s.spv.x, R_MAX_SIGMA);
    return divi(mul(solid_capacity(x, s), I(tab[R_HEAT + k], 0u)), 1000);
}
fn e_over_c(e: I, c: I) -> I { if (!gt0(c)) { return ZERO; } return mul_div(e, i_(1000000), c); }
fn gas_temp(x: C) -> I { let c = gas_capacity(x); if (!gt0(c)) { return ZERO; } return e_over_c(sub(x.energy, latent(x)), c); }
fn solid_temperature(x: C, s: S) -> I { let c = sub(solid_capacity(x, s), skin_capacity(x, s)); if (!gt0(c)) { return gas_temp(x); } return e_over_c(x.solid_energy, c); }
fn surface_temperature(x: C, s: S) -> I { let c = skin_capacity(x, s); if (!gt0(c)) { return solid_temperature(x, s); } return e_over_c(x.skin, c); }
fn water_depth_q16(x: C) -> i32 {
    if (!open_water(x)) { return 0; }
    return i32(mn(div(mul(add(x.water, x.ice), i_(65536)), i_(R_WATER_PER_CELL)), i_(65536)).x);
}
fn k_index(t: I) -> u32 {
    if (isneg(t)) { return 0u; }
    let k = div(t, i_(1000));
    if (k.y != 0u || k.x > MAX_K) { return MAX_K; }
    return k.x;
}

// rad::step_energy: what warms a store of heat capacity `cap` (nJ/K) by
// QUANTUM_STEP_MK, and at least the smallest packet.
fn step_energy(cap: I) -> I { return mx(divi(cap, i32(R_STEP_DIV)), i_(i32(R_VQUANTUM))); }
// rad::too_big: more than this cell's see-through solid may take whole.
fn too_big(x: C, s: S, energy: I) -> bool {
    if (!lt(i_(i32(R_VQUANTUM)), energy) || !has_solid(x)) { return false; }
    let k = skin_capacity(x, s);
    var cap = k;
    if (!gt0(k)) { cap = solid_capacity(x, s); }
    return lt(step_energy(cap), energy);
}

// ── optics ───────────────────────────────────────────────────────────────
fn water_albedo(band: u32) -> I { if (band == 0u) { return I(R_WATER_ALB_IR, 0u); } return ZERO; }
fn drop_albedo(band: u32) -> I { if (band == 0u) { return I(R_DROP_ALB_IR, 0u); } return I(R_DROP_ALB_VIS, 0u); }
fn soot_kappa(band: u32, kelvin: u32) -> I {
    if (band == 0u) { return t64(R_KIR + 2u * min(kelvin, MAX_K)); }
    return t64(R_KVIS + 2u * (band - 1u));
}
// Cell::sigma_seen: a dense solid too thin to be opaque has a thin slab's surface (bug 74).
fn sigma_seen(x: C, s: S) -> I {
    if (s.permeable || iszero(s.spv) || opaque(x, s)) { return s.spv; }
    return mx(s.spv, i_(40000 / C_CELL_MM));
}
fn k_solid_of(x: C, s: S) -> I { return divi(muli(div(mul(sigma_seen(x, s), solid_share(x, s)), ONE_F), ONEQ), 4); }
fn k_drop_of(x: C) -> I { return divi(muli(muli(x.gas[DROPS], ONEQ), 15), 100 * R_VOL); }
struct K3 { s: I, soot: I, drop: I }
fn band_kappa(x: C, s: S, band: u32, kelvin: u32) -> K3 {
    var k: K3;
    k.s = k_solid_of(x, s);
    k.soot = ZERO;
    if (!iszero(x.gas[SOOT])) { k.soot = divi(mul(x.gas[SOOT], soot_kappa(band, kelvin)), R_VOL); }
    k.drop = k_drop_of(x);
    return k;
}
// rad::water_tau.
fn water_tau(x: C, band: u32, z0: i32, dz: i32, len: I) -> I {
    let h = water_depth_q16(x);
    if (h == 0 || band >= 4u) { return ZERO; }
    let lo = min(z0, z0 + dz); let hi = max(z0, z0 + dz);
    if (lo >= h) { return ZERO; }
    var in_water = len;
    if (hi > h) { in_water = narrow(wdiv(mulw(len, i_(h - lo)), widen(i_(max(hi - lo, 1))))); }
    let v = wdiv(wmulu(wdiv(mulw(i_(R_WATER_KAPPA[band]), in_water), widen(i_(ONEQ))), u32(C_CELL_MM)), widen(i_(1000)));
    let cap = widen(I(0xffffffffu, 0x3fffffffu)); // i64::MAX / 2
    if (wult(cap, v) && !wisneg(v)) { return cap.xy; }
    return narrow(v);
}
fn absorb_p(tau: I) -> I {
    let q = shr64(tau, 8u);
    var k = 4095u;
    if (q.y == 0u && q.x < 4095u) { k = q.x; }
    return t64(R_ABS + 2u * k);
}
// κ (Q16 per metre) × length (Q16 cell lengths) → τ (Q16).
fn tau_of(k: I, t_exit: I) -> I {
    // Both in 32 bits (and ≥ 0): k·t < 2⁶⁴, so ⌊k·t / 2¹⁶⌋ is a shift and
    // that × CELL_MM < 2⁶³; the same as the 128-bit path below.
    if (k.y == 0u && t_exit.y == 0u) {
        let p = mul32w(k.x, t_exit.x);
        let q = mul(I((p.x >> 16u) | (p.y << 16u), p.y >> 16u), I(u32(C_CELL_MM), 0u));
        return udiv64_small(q, 1000u);
    }
    return narrow(wdiv(wmulu(wdiv(mulw(k, t_exit), widen(i_(ONEQ))), u32(C_CELL_MM)), widen(i_(1000))));
}

@compute @workgroup_size(64)
fn rad_optics(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let i = (wg.x + wg.y * nwg.x) * 64u + t;
    if (i >= 512u * U.live) { return; }
    let x = load(i); let s = subst(x.sub);
    var f = 0u;
    if (opaque(x, s)) { f = OPT_OPAQUE; }
    else if (iszero(k_solid_of(x, s)) && iszero(k_drop_of(x)) && iszero(x.gas[SOOT]) && !open_water(x)) { f = OPT_CLEAR; }
    scr[3u * nc() + i] = f;
}

// Per brick: 1 if every cell in it is clear (rad::optics), after the totals.
fn clear_at() -> u32 { return 4u * nc() + 3u * U.nb + 19u; }
fn clear_brick(i: u32) -> bool { return i == NOT_HELD || scr[clear_at() + select(i, 0u, i == NOT_HELD) / 512u] != 0u; }
var<workgroup> wdirty: atomic<u32>;
// One workgroup a brick (its cells are 512 in a row).
@compute @workgroup_size(64)
fn rad_clear_bricks(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let b = wg.x + wg.y * nwg.x;
    if (t == 0u) { atomicStore(&wdirty, 0u); }
    workgroupBarrier();
    if (b < U.live) {
        var dirty = 0u;
        for (var k = 0u; k < 8u; k++) { if (opt_at(b * 512u + t * 8u + k) != OPT_CLEAR) { dirty = 1u; } }
        if (dirty != 0u) { atomicOr(&wdirty, 1u); }
    }
    workgroupBarrier();
    if (t == 0u && b < U.live) { scr[clear_at() + b] = select(0u, 1u, atomicLoad(&wdirty) == 0u); }
}

// ── directions ───────────────────────────────────────────────────────────
fn q16mul(r: i32, c: i32) -> i32 { return q16t(mul(i_(r), i_(c))); }
fn isotropic(s: ptr<function, I>) -> vec3<i32> {
    let z = i32(belowu(s, 2u * 65536u + 1u)) - ONEQ;
    let r = i32(isqrt(mx(sub(I(0u, 1u), mul(i_(z), i_(z))), ZERO)).x);
    let a = belowu(s, 1024u);
    return vec3<i32>(q16mul(r, bitcast<i32>(tab[R_COS + a])), q16mul(r, bitcast<i32>(tab[R_SIN + a])), z);
}
fn lambert(s: ptr<function, I>, axis: u32, sign: i32) -> vec3<i32> {
    let u = belowu(s, 65536u);
    let r = i32(isqrt(I(u << 16u, u >> 16u)).x);
    let v = 65536u - u;
    let n = i32(isqrt(I(v << 16u, v >> 16u)).x);
    let a = belowu(s, 1024u);
    let p = q16mul(r, bitcast<i32>(tab[R_COS + a]));
    let q = q16mul(r, bitcast<i32>(tab[R_SIN + a]));
    var d = vec3<i32>(0);
    d[axis] = max(n, 1) * sign;
    d[(axis + 1u) % 3u] = p;
    d[(axis + 2u) % 3u] = q;
    return d;
}
fn centre(p: vec3<i32>, s: ptr<function, I>) -> vec3<i32> {
    let a = i32(belowu(s, 65536u)); let b = i32(belowu(s, 65536u)); let c = i32(belowu(s, 65536u));
    return p * ONEQ + vec3<i32>(a, b, c);
}

// ── emission ─────────────────────────────────────────────────────────────
// Where the packets of the cell being emitted go: a cursor per list (the
// emitted, the steady, the beams); written only by rad_emit.
var<private> wr_on: bool;
var<private> cur: array<u32, 3>;
var<private> cbrick: u32;

fn push_pk(list: u32, pos: vec3<i32>, dir: vec3<i32>, e: I, band: u32, kelvin: u32, st: I) {
    let k = cur[list];
    cur[list] = k + 1u;
    if (!wr_on) { return; }
    var cap = U.cap_p; var base = 0u;
    if (list == 1u) { cap = U.cap_s; base = U.cap_p * PW; }
    if (k >= cap) { return; }
    let o = base + k * PW;
    pk[o] = bitcast<u32>(pos.x); pk[o + 1u] = bitcast<u32>(pos.y); pk[o + 2u] = bitcast<u32>(pos.z);
    pk[o + 3u] = bitcast<u32>(dir.x); pk[o + 4u] = bitcast<u32>(dir.y); pk[o + 5u] = bitcast<u32>(dir.z);
    pk[o + 6u] = e.x; pk[o + 7u] = e.y; pk[o + 8u] = band | (kelvin << 16u);
    pk[o + 9u] = st.x; pk[o + 10u] = st.y; pk[o + 11u] = cbrick;
}
fn push_beam(pos: vec3<i32>, dir: vec3<i32>, e: array<I, 4>, kelvin: u32, seed: I) {
    let k = cur[2];
    cur[2] = k + 1u;
    if (!wr_on || k >= U.cap_b) { return; }
    let o = (U.cap_p + U.cap_s) * PW + k * BW;
    pk[o] = bitcast<u32>(pos.x); pk[o + 1u] = bitcast<u32>(pos.y); pk[o + 2u] = bitcast<u32>(pos.z);
    pk[o + 3u] = bitcast<u32>(dir.x); pk[o + 4u] = bitcast<u32>(dir.y); pk[o + 5u] = bitcast<u32>(dir.z);
    for (var b = 0u; b < 4u; b++) { pk[o + 6u + 2u * b] = e[b].x; pk[o + 7u + 2u * b] = e[b].y; }
    pk[o + 14u] = kelvin; pk[o + 15u] = seed.x; pk[o + 16u] = seed.y; pk[o + 17u] = cbrick;
}

// rad::exposed (and face_start's options): whether the face along `axis`
// in direction `dir` looks onto something light passes through.
fn face_open(p: vec3<i32>, axis: u32, dir: i32) -> bool {
    var q = p;
    q[axis] = q[axis] + dir;
    if (!inside(q)) { return !(axis == 2u && dir < 0); }
    return !opaque_at(q);
}
fn exposed(p: vec3<i32>) -> u32 {
    var n = 0u;
    for (var a = 0u; a < 3u; a++) {
        if (face_open(p, a, -1)) { n++; }
        if (face_open(p, a, 1)) { n++; }
    }
    return n;
}
struct Ray { pos: vec3<i32>, dir: vec3<i32> }
fn face_start(p: vec3<i32>, s: ptr<function, I>) -> Ray {
    var axes = array<u32, 6>(0u, 0u, 0u, 0u, 0u, 0u);
    var dirs = array<i32, 6>(0, 0, 0, 0, 0, 0);
    var n = 0u;
    for (var a = 0u; a < 3u; a++) {
        for (var k = 0; k < 2; k++) {
            let d = select(-1, 1, k == 1);
            if (face_open(p, a, d)) { axes[n] = a; dirs[n] = d; n++; }
        }
    }
    let pick = belowu(s, max(n, 1u));
    let axis = axes[pick]; let dir = dirs[pick];
    var r: Ray;
    r.pos = centre(p, s);
    if (dir > 0) { r.pos[axis] = (p[axis] + 1) * ONEQ + 1; } else { r.pos[axis] = p[axis] * ONEQ - 1; }
    r.dir = lambert(s, axis, dir);
    return r;
}

fn shares_of(t: I, soot: bool) -> array<I, 4> {
    let k = k_index(t);
    let base = select(R_BANDS, R_SOOTB, soot) + 8u * k;
    return array<I, 4>(t64(base), t64(base + 2u), t64(base + 4u), t64(base + 6u));
}

// The packet cap of all but open water and see-through solids: none (rad.rs's i64::MAX).
const NO_CAP = I(0xffffffffu, 0x7fffffffu);

// rad::send. start: 0 volume, 1 face, 2 the top of open water `h` deep, 3 its bottom.
fn send(p: vec3<i32>, start: u32, h: i32, energy: I, budget: I, cap: I, shares: array<I, 4>, albedo: array<I, 4>, kelvin: u32,
        s: ptr<function, I>, glow: ptr<function, array<I, 3>>) -> I {
    if (!gt0(energy)) { return ZERO; }
    // rad::send's ir_quantum: at most what cools open water or a see-through
    // solid (cap, nJ/K) by QUANTUM_STEP_MK (bugs 71, 85).
    let qir = mn(step_energy(cap), i_(i32(R_QUANTUM))).x;
    var sent_total = ZERO;
    for (var band = 0u; band < 4u; band++) {
        let e_band = of_f(sub(ONE_F, albedo[band]), of_f(shares[band], energy));
        if (!gt0(e_band)) { continue; }
        let q = select(R_VQUANTUM, qir, band == 0u);
        var count = 0u; var size = ZERO; var sent = ZERO;
        if (!lt(e_band, I(q * R_MAXPER, 0u))) {
            count = R_MAXPER; size = div(e_band, I(R_MAXPER, 0u)); sent = e_band;
        } else {
            let eb = e_band.x;
            let whole = eb / q;
            let roll = belowu(s, q) < eb % q;
            let affordable = le(add(sent_total, I((whole + 1u) * q, 0u)), budget);
            count = whole + select(0u, 1u, roll && affordable);
            size = I(q, 0u); sent = I(count * q, 0u);
        }
        var left = sent;
        for (var n = 0u; n < count; n++) {
            var e = size;
            if (n == count - 1u) { e = left; }
            left = sub(left, e);
            if (band >= 1u) { (*glow)[band - 1u] = add((*glow)[band - 1u], e); }
            var pos: vec3<i32>; var dir: vec3<i32>;
            if (start == 1u) { let r = face_start(p, s); pos = r.pos; dir = r.dir; }
            else if (start == 0u) { pos = centre(p, s); dir = isotropic(s); }
            else if (start == 2u) { pos = centre(p, s); pos.z = p.z * ONEQ + clamp(h + 1, 0, ONEQ - 1); dir = lambert(s, 2u, 1); }
            else { pos = centre(p, s); pos.z = p.z * ONEQ; dir = lambert(s, 2u, -1); }
            push_pk(0u, pos, dir, e, band, kelvin, nxt(s));
        }
        sent_total = add(sent_total, sent);
    }
    return sent_total;
}

// Emitter::energy: σT⁴ over its area for a tick (soot by its Planck-mean κ), at most `most`.
fn em_energy(t: I, area: I, soot: bool, most: I) -> I {
    let k = k_index(t);
    let full = t64(R_SIGMA + 2u * k);
    if (!gt0(full)) { return ZERO; }
    var power = narrow(wdiv(mulw(full, area), widen(i_(ONEQ))));
    power = narrow(wdiv(mulw(power, i_(R_FACE_MM2)), widen(i_(1000000))));
    if (soot) { power = of_f(t64(R_SOOTPM + 2u * k), power); }
    return mn(mul_div(power, i_(C_TICK), i_(1000)), most);
}
// One emitter: energy, then send. Returns what it sent.
// rad::unrolled: what send sends of `energy` on average, before rolling.
fn unrolled(energy: I, shares: array<I, 4>, albedo: array<I, 4>) -> I {
    if (!gt0(energy)) { return ZERO; }
    var t = ZERO;
    for (var band = 0u; band < 4u; band++) {
        let e_band = of_f(sub(ONE_F, albedo[band]), of_f(shares[band], energy));
        if (gt0(e_band)) { t = add(t, e_band); }
    }
    return t;
}

fn emitter(p: vec3<i32>, area: I, t: I, albedo: array<I, 4>, most: I, cap: I, soot: bool, start: u32, h: i32,
           s: ptr<function, I>, glow: ptr<function, array<I, 3>>) -> I {
    let energy = em_energy(t, area, soot, most);
    if (!gt0(energy)) { return ZERO; }
    return send(p, start, h, energy, most, cap, shares_of(t, soot), albedo, k_index(t), s, glow);
}

// rad::push_split: ionising decay energy as packets.
fn push_split(energy: I, p: vec3<i32>, s: ptr<function, I>) {
    if (!gt0(energy)) { return; }
    let c = mx(mn(div(energy, i_(i32(R_QUANTUM))), i_(i32(R_MAXPER))), i_(1));
    let count = c.x;
    let each = div(energy, c);
    var left = energy;
    for (var n = 0u; n < count; n++) {
        var e = each;
        if (n == count - 1u) { e = left; }
        left = sub(left, e);
        let pos = centre(p, s);
        let dir = isotropic(s);
        push_pk(0u, pos, dir, e, 4u, 0u, nxt(s));
    }
}

// rad::emit for cell i, d in the full box: its packets, and (written) what
// it sent and kept.
fn emit_cell(i: u32, d: u32, p: vec3<i32>, x: C, s: S, opq: bool) {
    var faces = 6u;
    if (opq) { faces = exposed(p); }
    var st = hash4(wc(W_SEED), wc(W_TICK), I(d, 0u), I(0x5adu, 0u));
    var glow = array<I, 3>(ZERO, ZERO, ZERO);
    var local_decay = ZERO;
    if (gt0(x.nuclear)) {
        let decayed = umulw(x.nuclear, s.decay).zw;
        let pen = of_f(s.pen, decayed);
        local_decay = sub(decayed, pen);
        push_split(pen, p, &st);
    }
    var from_solid = ZERO; var from_gas = ZERO; var gas_expected = ZERO;
    if (faces != 0u) {
        let skin = gt0(skin_capacity(x, s));
        let surf_cap = select(solid_capacity(x, s), skin_capacity(x, s), skin);
        let solid_most = mx(div(select(x.solid_energy, x.skin, skin), i_(2)), ZERO);
        let gas_heat = sub(x.energy, latent(x));
        let gas_most = mx(div(gas_heat, i_(4)), ZERO);
        let nil4 = array<I, 4>(ZERO, ZERO, ZERO, ZERO);
        if (opq) {
            from_solid = emitter(p, i_(i32(faces) * ONEQ), surface_temperature(x, s), s.alb, solid_most, NO_CAP, false, 1u, 0, &st, &glow);
        } else {
            let cap = i_(6 * ONEQ);
            if (open_water(x)) {
                let walb = array<I, 4>(water_albedo(0u), ZERO, ZERO, ZERO);
                let t = surface_temperature(x, s);
                let halfm = div(solid_most, i_(2));
                // rad::emitters: only what its depth would absorb (bug 71).
                let d = water_depth_q16(x);
                let tau1 = water_tau(x, 0u, 0, d, i_(d));
                let tau2 = sat_add(tau1, tau1);
                let qq = shr64(tau2, 8u);
                var caught = i_(ONEQ);
                if (qq.y == 0u && qq.x < 4096u) { caught = of_f(t64(R_ABS + 2u * qq.x), i_(ONEQ)); }
                from_solid = add(from_solid, emitter(p, caught, t, walb, halfm, surf_cap, false, 2u, d, &st, &glow));
                from_solid = add(from_solid, emitter(p, caught, t, walb, halfm, surf_cap, false, 3u, 0, &st, &glow));
            } else if (has_solid(x)) {
                let area = divi(mul(div(mul(sigma_seen(x, s), solid_share(x, s)), ONE_F), i_(ONEQ * C_CELL_MM)), 1000); // not capped: rad.rs `emitters`
                from_solid = add(from_solid, emitter(p, area, surface_temperature(x, s), s.alb, solid_most, surf_cap, false, 0u, 0, &st, &glow));
            }
            let tg = gas_temp(x);
            let soot = div(muli(x.gas[SOOT], ONEQ), i_(R_SOOT_DIV));
            if (gt0(soot)) {
                from_gas = add(from_gas, emitter(p, mn(soot, cap), tg, nil4, gas_most, NO_CAP, true, 0u, 0, &st, &glow));
                gas_expected = add(gas_expected, unrolled(em_energy(tg, mn(soot, cap), true, gas_most), shares_of(tg, true), nil4));
            }
            let drops = div(muli(x.gas[DROPS], ONEQ), i_(R_DROP_DIV));
            if (gt0(drops)) {
                let dalb = array<I, 4>(drop_albedo(0u), drop_albedo(1u), drop_albedo(2u), drop_albedo(3u));
                from_gas = add(from_gas, emitter(p, mn(drops, cap), tg, dalb, gas_most, NO_CAP, false, 0u, 0, &st, &glow));
                gas_expected = add(gas_expected, unrolled(em_energy(tg, mn(drops, cap), false, gas_most), shares_of(tg, false), dalb));
            }
        }
        // A flame's own light.
        if (gt0(x.flame)) {
            let flame = mn(mx(sub(x.flame, gas_expected), ZERO), mx(sub(gas_heat, from_gas), ZERO));
            from_gas = add(from_gas, send(p, 0u, 0, flame, div(mx(gas_heat, ZERO), i_(2)), NO_CAP, shares_of(i_(R_FLAME_GLOW), true), nil4, R_FLAME_K, &st, &glow));
        }
    }
    if (wr_on) {
        let o = i * EW;
        outb[o] = from_solid.x; outb[o + 1u] = from_solid.y; outb[o + 2u] = from_gas.x; outb[o + 3u] = from_gas.y;
        outb[o + 4u] = local_decay.x; outb[o + 5u] = local_decay.y;
        for (var b = 0u; b < 3u; b++) { outb[o + 6u + 2u * b] = glow[b].x; outb[o + 7u + 2u * b] = glow[b].y; }
    }
}

// ── the steady sources ───────────────────────────────────────────────────
fn any4(e: array<I, 4>) -> bool { return gt0(e[0]) || gt0(e[1]) || gt0(e[2]) || gt0(e[3]); }
fn sum4(e: array<I, 4>) -> I { return add(add(e[0], e[1]), add(e[2], e[3])); }
fn wc4(k: u32) -> array<I, 4> { return array<I, 4>(wc(k), wc(k + 1u), wc(k + 2u), wc(k + 3u)); }
fn wdir(k: u32) -> vec3<i32> { return vec3<i32>(wci(k), wci(k + 1u), wci(k + 2u)); }
// Moonlight through a face: each band's whole µJ, plus one by chance.
fn moon_rolled(kw: u32, kf: u32, s: ptr<function, I>) -> array<I, 4> {
    var e: array<I, 4>;
    for (var b = 0u; b < 4u; b++) {
        let roll = belowu(s, 1000u);
        e[b] = add(wc(kw + b), i_(select(0, 1, ult(I(roll, 0u), wc(kf + b)))));
    }
    return e;
}

// rad::surroundings: returns (sent in as packets, absorbed at faces).
// Results in sur_sent and sur_abs.
var<private> sur_sent: I;
var<private> sur_abs: I;
fn surroundings(i: u32, p: vec3<i32>, opq: bool, s: S) {
    var st = hash4(wc(W_SEED), wc(W_TICK), I(i, 0u), I(0x5d6u, 0u));
    var sent = ZERO; var absorbed = ZERO;
    let nxy = vec2<i32>(i32(U.nx), i32(U.ny));
    for (var f = 0u; f < 4u; f++) {
        let axis = f / 2u;
        let dir = select(-1, 1, f % 2u == 1u);
        let q = p[axis] + dir;
        if (q >= 0 && q < nxy[axis]) { continue; }
        // rad::Horizon, side by side at U.at_sides: the land seen outward.
        var base = U.at_sides + f * U.ny * U.nz;
        if (f >= 2u) { base = U.at_sides + 2u * U.ny * U.nz + (f - 2u) * U.nx * U.nz; }
        let seen = bitcast<i32>(cells[base + u32(p[1u - axis]) * U.nz + u32(p.z)]);
        if (opq) {
            absorbed = add(absorbed, of_f(sub(ONE_F, s.alb[0]), wc(W_EFACE)));
        } else {
            for (var part = 0u; part < 4u; part++) {
                var pos = centre(p, &st);
                if (dir < 0) { pos[axis] = p[axis] * ONEQ; } else { pos[axis] = (p[axis] + 1) * ONEQ - 1; }
                let d = lambert(&st, axis, -dir);
                var e = wc(W_FACESPLIT + part); var k = u32(wci(W_KAMB));
                let from_sky = seen != R_HZ_CLOSED && -d.z > seen;
                if (from_sky) { e = wc(W_SKYESPLIT + part); k = u32(wci(W_KSKY)); }
                if (gt0(e)) { push_pk(1u, pos, d, e, 0u, k, nxt(&st)); }
                sent = add(sent, e);
                // The sky's light from above the land outside (rad::surroundings).
                if (from_sky && gt0(wc(W_SKYMJ))) {
                    let r = belowu(&st, 100u);
                    var band = 3u;
                    if (r < 45u) { band = 0u; } else if (r < 60u) { band = 1u; } else if (r < 77u) { band = 2u; }
                    let es = wc(W_SKYSPLIT + part);
                    if (gt0(es)) { push_pk(1u, pos, d, es, band, R_SUN_K, nxt(&st)); }
                    sent = add(sent, es);
                }
            }
        }
    }
    sur_sent = sent; sur_abs = absorbed;
}

// rad::sky_packets for column (x, y): returns what came in.
fn sky_packets(x: i32, y: i32) -> I {
    var st = hash4(wc(W_SEED), wc(W_TICK), I(u32(y) * U.nx + u32(x), 0u), I(0x5cau, 0u));
    let top = i32(U.nz) * ONEQ - 1;
    let px = x * ONEQ + i32(belowu(&st, 65536u));
    let py = y * ONEQ + i32(belowu(&st, 65536u));
    let pos = vec3<i32>(px, py, top);
    let centre_top = vec3<i32>(x * ONEQ + ONEQ / 2, y * ONEQ + ONEQ / 2, top);
    var total = ZERO;
    let sun = wc4(W_SUNTOP);
    if (any4(sun)) {
        push_beam(centre_top, wdir(W_SUNDIR), sun, R_SUN_K, nxt(&st));
        total = add(total, sum4(sun));
    }
    let sky_mj = wc(W_SKYMJ);
    if (gt0(sky_mj)) {
        for (var k = 0u; k < 4u; k++) {
            let e = wc(W_SKYSPLIT + k);
            var at = pos;
            if (k != 0u) { let ax = x * ONEQ + i32(belowu(&st, 65536u)); let ay = y * ONEQ + i32(belowu(&st, 65536u)); at = vec3<i32>(ax, ay, top); }
            let r = belowu(&st, 100u);
            var band = 3u;
            if (r < 45u) { band = 0u; } else if (r < 60u) { band = 1u; } else if (r < 77u) { band = 2u; }
            let d = lambert(&st, 2u, -1);
            if (gt0(e)) { push_pk(1u, at, d, e, band, R_SUN_K, nxt(&st)); }
        }
        total = add(total, sky_mj);
    }
    if (gt0(wc(W_MOONUW))) {
        let e = moon_rolled(W_MOONTOP_W, W_MOONTOP_F, &st);
        if (any4(e)) {
            push_beam(centre_top, wdir(W_MOONDIR), e, R_SUN_K, nxt(&st));
            total = add(total, sum4(e));
        }
    }
    let ir = wc(W_IR);
    if (gt0(ir)) {
        for (var k = 0u; k < 4u; k++) {
            let e = wc(W_IRSPLIT + k);
            var at = pos;
            if (k != 0u) { let ax = x * ONEQ + i32(belowu(&st, 65536u)); let ay = y * ONEQ + i32(belowu(&st, 65536u)); at = vec3<i32>(ax, ay, top); }
            let d = lambert(&st, 2u, -1);
            if (gt0(e)) { push_pk(1u, at, d, e, 0u, u32(wci(W_KSKY)), nxt(&st)); }
        }
        total = add(total, ir);
    }
    return total;
}

fn side_pos(p: vec3<i32>, axis: u32, toward: i32) -> vec3<i32> {
    var pos = p * ONEQ + vec3<i32>(ONEQ / 2);
    let nxy = vec2<i32>(i32(U.nx), i32(U.ny));
    if (toward > 0) { pos[axis] = 1; } else { pos[axis] = nxy[axis] * ONEQ - 2; }
    return pos;
}
// rad::side_sun.
fn side_sun(i: u32, p: vec3<i32>, axis: u32) -> I {
    if (iszero(wc(W_SUNW))) { return ZERO; }
    var st = hash4(wc(W_SEED), wc(W_TICK), I(i, 0u), I(0x5ceu + axis, 0u));
    let e = wc4(W_SIDESUN + 4u * axis);
    let sd = wdir(W_SUNDIR);
    if (iszero(e[0]) && iszero(e[1]) && iszero(e[2]) && iszero(e[3])) { return ZERO; }
    // From a point on the face picked afresh each tick (rad::side_sun).
    var pos = side_pos(p, axis, sd[axis]);
    for (var k = 0u; k < 3u; k++) { if (k != axis) { pos[k] = p[k] * ONEQ + i32(belowu(&st, u32(ONEQ))); } }
    push_beam(pos, sd, e, R_SUN_K, st);
    return sum4(e);
}
// rad::side_moon.
fn side_moon(i: u32, p: vec3<i32>, axis: u32) -> I {
    var st = hash4(wc(W_SEED), wc(W_TICK), I(i, 0u), I(0x5cfu + axis, 0u));
    let e = moon_rolled(W_SIDEMOON_W + 4u * axis, W_SIDEMOON_F + 4u * axis, &st);
    let md = wdir(W_MOONDIR);
    if (iszero(e[0]) && iszero(e[1]) && iszero(e[2]) && iszero(e[3])) { return ZERO; }
    // From a point on the face picked afresh each tick (rad::side_moon).
    var pos = side_pos(p, axis, md[axis]);
    for (var k = 0u; k < 3u; k++) { if (k != axis) { pos[k] = p[k] * ONEQ + i32(belowu(&st, u32(ONEQ))); } }
    push_beam(pos, md, e, R_SUN_K, nxt(&st));
    return sum4(e);
}

// rad::steady_part: 2×2 tiles of the four parts on every face of the box.
fn steady_part(p: vec3<i32>) -> u32 { let q = vec3<u32>(p) & vec3<u32>(1u); return (q.x | (q.y << 1u)) ^ (3u * q.z); }

// rad::radiate's per-cell work: emission, then the steady sources of this
// pass's part. An edge brick not held is clear air: steady sources only.
fn emit_all(i: u32) {
    cbrick = i / 512u;
    let b = place(cbrick);
    if (b == NOT_HELD) { return; }
    let d = 512u * b + i % 512u;
    let p = coords(d);
    let here = cbrick < U.live;
    var x: C;
    if (here) { x = load(i); }
    let s = subst(x.sub);
    let opq = here && (opt_at(i) & OPT_OPAQUE) != 0u;
    if (here && U.emit != 0u) { emit_cell(i, d, p, x, s, opq); }
    if (steady_part(p) != U.part) {
        if (here && wr_on) { outb[i * EW + 12u] = 0u; outb[i * EW + 13u] = 0u; }
        return;
    }
    var sky_in = ZERO; var sabs = ZERO;
    if (p.x == 0 || p.y == 0 || p.x == i32(U.nx) - 1 || p.y == i32(U.ny) - 1) {
        surroundings(d, p, opq, s);
        sky_in = add(sur_sent, sur_abs);
        sabs = sur_abs;
    }
    if (p.z == i32(U.nz) - 1) { sky_in = add(sky_in, sky_packets(p.x, p.y)); }
    if (!opq) {
        let sd = wdir(W_SUNDIR); let md = wdir(W_MOONDIR);
        let nxy = vec2<i32>(i32(U.nx), i32(U.ny));
        for (var axis = 0u; axis < 2u; axis++) {
            var toward = sd[axis];
            var edge = select(nxy[axis] - 1, 0, toward > 0);
            if (toward != 0 && p[axis] == edge) { sky_in = add(sky_in, side_sun(d, p, axis)); }
            toward = md[axis];
            edge = select(nxy[axis] - 1, 0, toward > 0);
            if (gt0(wc(W_MOONUW)) && toward != 0 && p[axis] == edge) { sky_in = add(sky_in, side_moon(d, p, axis)); }
        }
    }
    if (wr_on) {
        if (here) { outb[i * EW + 12u] = sabs.x; outb[i * EW + 13u] = sabs.y; }
        add64_at(22u * U.n + 6u * cbrick + 4u, sky_in);
    }
}

fn lin(wg: vec3<u32>, nwg: vec3<u32>, t: u32) -> u32 { return (wg.x + wg.y * nwg.x) * 64u + t; }

@compute @workgroup_size(64)
fn rad_count(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let i = lin(wg, nwg, t);
    if (i >= 512u * U.all) { return; }
    wr_on = false;
    cur = array<u32, 3>(0u, 0u, 0u);
    emit_all(i);
    for (var k = 0u; k < 3u; k++) { scr[3u * i + k] = cur[k]; }
}

@compute @workgroup_size(64)
fn rad_emit(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let i = lin(wg, nwg, t);
    if (i >= 512u * U.all) { return; }
    wr_on = true;
    let bs = 4u * nc() + 3u * (i / 512u);
    for (var k = 0u; k < 3u; k++) { cur[k] = scr[bs + k] + scr[3u * i + k]; }
    emit_all(i);
}

// ── the prefix sum (in cell order) ───────────────────────────────────────
var<workgroup> wsum: array<vec3<u32>, 64>;

// One workgroup per brick: each cell's counts become its offsets within the brick.
@compute @workgroup_size(64)
fn rad_scan_local(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let b = wg.x + wg.y * nwg.x;
    let live = b < U.all;
    var run = vec3<u32>(0u);
    if (live) {
        for (var j = 0u; j < 8u; j++) {
            let c = b * 512u + 8u * t + j;
            for (var k = 0u; k < 3u; k++) { let v = scr[3u * c + k]; scr[3u * c + k] = run[k]; run[k] += v; }
        }
    }
    wsum[t] = run;
    workgroupBarrier();
    if (t == 0u) {
        var a = vec3<u32>(0u);
        for (var q = 0u; q < 64u; q++) { let v = wsum[q]; wsum[q] = a; a += v; }
        if (live) { for (var k = 0u; k < 3u; k++) { scr[4u * nc() + 3u * b + k] = a[k]; } }
    }
    workgroupBarrier();
    if (live) {
        let base = wsum[t];
        for (var j = 0u; j < 8u; j++) {
            let c = b * 512u + 8u * t + j;
            for (var k = 0u; k < 3u; k++) { scr[3u * c + k] += base[k]; }
        }
    }
}

// One workgroup: the bricks' sums become their offsets; the totals and the
// tracing kernels' indirect dispatch sizes.
@compute @workgroup_size(64)
fn rad_scan_bricks(@builtin(local_invocation_index) t: u32) {
    let nb = U.all;
    let chunk = (nb + 63u) / 64u;
    let base = 4u * nc();
    var run = vec3<u32>(0u);
    for (var j = 0u; j < chunk; j++) {
        let b = t * chunk + j;
        if (b < nb) { for (var k = 0u; k < 3u; k++) { let v = scr[base + 3u * b + k]; scr[base + 3u * b + k] = run[k]; run[k] += v; } }
    }
    wsum[t] = run;
    workgroupBarrier();
    if (t == 0u) {
        var a = vec3<u32>(0u);
        for (var q = 0u; q < 64u; q++) { let v = wsum[q]; wsum[q] = a; a += v; }
        let tot = base + 3u * U.nb;
        let caps = vec3<u32>(U.cap_p, U.cap_s, U.cap_b);
        for (var k = 0u; k < 4u; k++) {
            // The fourth: the beams' scatter slots.
            let kk = min(k, 2u);
            if (k < 3u) { scr[tot + k] = a[k]; scr[tot + 15u + k] = max(scr[tot + 15u + k], a[k]); }
            var groups = (min(a[kk], caps[kk]) + 63u) / 64u;
            if (k < 2u) { groups = (min(min(a[kk], caps[kk]), U.lanes) + 63u) / 64u; }
            // (The pool's size: how many scatters there are is known only
            // once the beams are traced; the threads past it return at once.)
            if (k == 3u) { groups = select(0u, (min(U.cap_sc, U.lanes) + 63u) / 64u, a[2] > 0u); }
            let gx = min(groups, 65535u);
            scr[tot + 3u + 3u * k] = gx;
            scr[tot + 4u + 3u * k] = select((groups + gx - 1u) / max(gx, 1u), 1u, groups == 0u);
            scr[tot + 5u + 3u * k] = 1u;
        }
    }
    workgroupBarrier();
    let off = wsum[t];
    for (var j = 0u; j < chunk; j++) {
        let b = t * chunk + j;
        if (b < nb) { for (var k = 0u; k < 3u; k++) { scr[base + 3u * b + k] += off[k]; } }
    }
}

// ── tracing ──────────────────────────────────────────────────────────────
fn add64_at(i: u32, v: I) {
    let old = atomicAdd(&acc[i], v.x);
    let carry = select(0u, 1u, old + v.x < old);
    atomicAdd(&acc[i + 1u], v.y + carry);
}
// Deposit set 0 (this tick's packets) or 1 (the steady sources), field f.
fn dep_add(dset: u32, i: u32, f: u32, v: I) {
    if (dset == 0u) { add64_at(12u * i + f, v); } else { add64_at(12u * U.n + 10u * i + f, v); }
}
fn absorb(dset: u32, i: u32, e: I, band: u32, solid: bool) {
    dep_add(dset, i, select(0u, 2u, solid), e);
    if (band == 4u) { dep_add(dset, i, 10u, e); }
}
fn escaped(dset: u32, brick: u32, e: I) { add64_at(22u * U.n + 6u * brick + 2u * dset, e); }

// What the host must place, in a list after the scatter pool (longer than it
// has room for: more room and the tick again, as with the packets). `kind` 0:
// a packet of this tick's own that left a window by a side or the floor
// (rad::HandBack); 1: one of them that stopped at the step cap in the cell
// `at` of a brick not held (rad::Deposits::to_implicit); 2 + the part: a
// steady source's that did. In no order: the host sorts them.
fn x_count() -> u32 { return 22u * U.n + 6u * U.nb + 4u; }
fn push_exit(kind: u32, at: vec3<i32>, dir: vec3<i32>, e: I, what: u32, st: I) {
    let slot = atomicAdd(&acc[x_count()], 1u);
    if (slot < U.cap_x) {
        let o = scat_base() + (U.cap_sc + slot) * PW;
        pk[o] = bitcast<u32>(at.x); pk[o + 1u] = bitcast<u32>(at.y); pk[o + 2u] = bitcast<u32>(at.z);
        pk[o + 3u] = bitcast<u32>(dir.x); pk[o + 4u] = bitcast<u32>(dir.y); pk[o + 5u] = bitcast<u32>(dir.z);
        pk[o + 6u] = e.x; pk[o + 7u] = e.y; pk[o + 8u] = what;
        pk[o + 9u] = st.x; pk[o + 10u] = st.y; pk[o + 11u] = kind;
    }
}
fn stopped(dset: u32) -> u32 { return select(1u, 2u + U.part, dset == 1u); }

struct Exit { t: I, axis: u32 }
fn exit_of(cell: vec3<i32>, pos: vec3<i32>, dir: vec3<i32>) -> Exit {
    var r: Exit;
    r.t = I(0xffffffffu, 0x7fffffffu); r.axis = 0u;
    for (var a = 0u; a < 3u; a++) {
        if (dir[a] == 0) { continue; }
        var edge: i32;
        if (dir[a] > 0) { edge = (cell[a] + 1) * ONEQ - pos[a]; } else { edge = pos[a] - cell[a] * ONEQ + 1; }
        var t: I;
        // edge·2¹⁶ in 32 bits: one native divide (as div's own fast path).
        if (edge > 0 && edge < ONEQ) { t = I((u32(edge) << 16u) / u32(abs(dir[a])), 0u); }
        else if (edge == ONEQ) {
            // A whole cell (the axis it came in by, every step): ⌊2³²/d⌋
            // = ⌊(2³² − 1)/d⌋, plus one when d divides 2³² (|dir| ≤ 2¹⁶).
            let d = u32(abs(dir[a]));
            if (d == 1u) { t = I(0u, 1u); }
            else { let q = 0xffffffffu / d; t = I(q + select(0u, 1u, 0xffffffffu - q * d == d - 1u), 0u); }
        }
        else { t = div(mul(i_(edge), i_(ONEQ)), i_(abs(dir[a]))); }
        if (lt(t, r.t)) { r.t = t; r.axis = a; }
    }
    r.t = mx(r.t, i_(1));
    return r;
}

// rad::step_box: one step of a walk across the cell, or, when `may` and
// its brick is all clear, across the whole brick (8 cells a side).
const BRICK_STEP_MOST: u32 = 24u;
struct Box { t: I, axis: u32, lo: vec3<i32>, hi: vec3<i32> }
fn step_box(i: u32, cell: vec3<i32>, pos: vec3<i32>, dir: vec3<i32>, may: bool) -> Box {
    var b: Box;
    if (!(may && clear_brick(i))) {
        let ex = exit_of(cell, pos, dir);
        b.t = ex.t; b.axis = ex.axis; b.lo = cell; b.hi = cell;
        return b;
    }
    b.lo = (cell >> vec3<u32>(3u)) << vec3<u32>(3u);
    b.hi = b.lo + vec3<i32>(7);
    b.t = I(0xffffffffu, 0x7fffffffu); b.axis = 0u;
    for (var a = 0u; a < 3u; a++) {
        if (dir[a] == 0) { continue; }
        var edge: i32;
        if (dir[a] > 0) { edge = (b.hi[a] + 1) * ONEQ - pos[a]; } else { edge = pos[a] - b.lo[a] * ONEQ + 1; }
        let d = u32(abs(dir[a]));
        var t: I;
        // edge·2¹⁶ (under 2³⁶) over d ≤ 2¹⁶.
        if (edge > 0 && d < 65536u) { t = udiv64_small(I(u32(edge) << 16u, u32(edge) >> 16u), d); }
        else if (edge > 0) { t = I(u32(edge), 0u); }
        else { t = div(mul(i_(edge), i_(ONEQ)), i_(abs(dir[a]))); }
        if (lt(t, b.t)) { b.t = t; b.axis = a; }
    }
    b.t = mx(b.t, i_(1));
    return b;
}
// rad::step_on: the position after the step, the cell it enters and the
// cells crossed.
struct Mv { pos: vec3<i32>, next: vec3<i32>, crossed: u32 }
fn step_on(pos0: vec3<i32>, dir: vec3<i32>, cell: vec3<i32>, b: Box) -> Mv {
    var m: Mv;
    var pos = pos0;
    for (var a = 0u; a < 3u; a++) { pos[a] = pos[a] + q16mul_t(dir[a], b.t); }
    var next = cell;
    if (any(b.lo != b.hi)) { next = clamp(pos >> vec3<u32>(16u), b.lo, b.hi); }
    let ax = b.axis;
    let up = dir[ax] > 0;
    next[ax] = select(b.lo[ax] - 1, b.hi[ax] + 1, up);
    pos[ax] = select(next[ax] * ONEQ + ONEQ - 1, next[ax] * ONEQ, up);
    let dd = abs(next - cell);
    m.pos = pos; m.next = next; m.crossed = u32(dd.x + dd.y + dd.z);
    return m;
}

// rad::trace, one cell step at a time: a packet's walk is a `Pk`, and
// `pk_step` takes one turn of rad::trace's loop (so a thread can take up
// another packet the moment its own is spent; see `walk_list`).
struct Pk { pos: vec3<i32>, dir: vec3<i32>, cell: vec3<i32>, energy: I, st: I, band: u32, bounces: u32, kelvin: u32, opt: u32, n: u32, dset: u32, brick: u32 }
fn pk_new(dset: u32, brick: u32, pos: vec3<i32>, dir: vec3<i32>, energy: I, band: u32, bounces: u32, kelvin: u32, seed: I) -> Pk {
    var p: Pk;
    p.pos = pos; p.dir = dir; p.energy = energy; p.st = seed; p.band = band; p.bounces = bounces; p.kelvin = kelvin; p.dset = dset; p.brick = brick; p.n = 0u;
    p.cell = vec3<i32>(pos.x >> 16u, pos.y >> 16u, pos.z >> 16u);
    // The current cell's optics word (read once a cell: the next cell's,
    // read for its opaque test, becomes it).
    p.opt = 0u;
    if (inside(p.cell)) { p.opt = opt_at(idx(p.cell)); }
    return p;
}
// rad::packet_steps: the most cells a packet crosses.
fn packet_steps() -> u32 { return max(R_STEPS, 2u * (U.nx + U.ny + U.nz)); }

// One turn of rad::trace's loop (or, after R_STEPS, its end): false once
// the packet is spent.
fn pk_step(pp: ptr<function, Pk>) -> bool {
    let q = *pp;
    let dset = q.dset; let brick = q.brick; var energy = q.energy; let band = q.band; let kelvin = q.kelvin;
    var pos = q.pos; var dir = q.dir; var st = q.st; var bounces = q.bounces;
    if (q.n >= packet_steps()) {
        // Still travelling after its longest path: it stops where it is.
        if (inside(q.cell)) {
            let i = idx(q.cell);
            if (i == NOT_HELD) { push_exit(stopped(dset), q.cell, dir, energy, 0u, st); }
            else { absorb(dset, i, energy, band, (opt_at(i) & OPT_OPAQUE) != 0u); }
            return false;
        }
        escaped(dset, brick, energy);
        return false;
    }
    let cell = q.cell;
    if (!inside(cell)) {
        escaped(dset, brick, energy);
        // By a side or the floor, from a window: the valley walks its visible
        // light on; its infrared is counted on its own.
        if (U.exits != 0u && dset == 0u && cell.z < i32(U.nz)) {
            if (band >= 1u && band <= 3u) { push_exit(0u, pos, dir, energy, band | (bounces << 8u) | (kelvin << 16u), st); }
            else if (band == 0u) { add64_at(x_count() + 1u, energy); }
        }
        return false;
    }
    let i = idx(cell);
    // Ionising light interacts in clear cells too: it never skips a brick.
    let bx = step_box(i, cell, pos, dir, band != 4u && q.n + 1u + BRICK_STEP_MOST <= packet_steps());
    let t_exit = bx.t; let exit_axis = bx.axis;
    if ((q.opt & OPT_CLEAR) == 0u || band == 4u) {
        let c = load(i); let s = subst(c.sub);
        var k = ZERO; var solid = false; var albedo = ZERO;
        var ks_big: K3; ks_big.s = ZERO; ks_big.soot = ZERO; ks_big.drop = ZERO;
        if (band != 4u && too_big(c, s, energy)) { ks_big = band_kappa(c, s, band, kelvin); }
        if (gt0(ks_big.s)) {
            // rad::trace_capped: a solid too light to take the packet whole
            // takes its expected share, and the rest goes on by its own odds
            // (rad::share_met).
            let gas_k = add(ks_big.soot, ks_big.drop);
            let total = add(ks_big.s, gas_k);
            let prob = absorb_p(tau_of(total, t_exit));
            let met = mul_div(prob, ks_big.s, total);
            var scattered = ZERO;
            if (bounces < R_BOUNCES) { scattered = of_f(s.alb[band], met); }
            let taken = sub(met, scattered);
            let took = of_f(taken, energy);
            if (band >= 1u && band <= 3u) { dep_add(dset, i, 2u + 2u * band, took); }
            absorb(dset, i, took, band, true);
            energy = sub(energy, took);
            if (!gt0(energy)) { return false; }
            let u = below(&st, sub(ONE_F, taken));
            if (lt(u, add(scattered, sub(prob, met)))) {
                if (band >= 1u && band <= 3u) { dep_add(dset, i, 2u + 2u * band, energy); }
                var scatters = lt(u, scattered);
                if (!scatters) {
                    let soot = lt(below(&st, gas_k), ks_big.soot);
                    if (!soot && bounces < R_BOUNCES) { scatters = chance(&st, drop_albedo(band)); }
                }
                if (scatters) {
                    bounces++;
                    dir = isotropic(&st);
                    *pp = Pk(pos, dir, cell, energy, st, band, bounces, kelvin, q.opt, q.n + 1u, dset, brick);
                    return true;
                }
                absorb(dset, i, energy, band, false);
                return false;
            }
        } else if (band == 4u) {
            let mass = div(add(add(solid_mass(c), add(c.water, c.ice)), cgas_mass(c)), i_(R_VOL));
            var mu = s.ion;
            if (c.sub == 0u) { mu = i_(60); }
            k = div(muli(div(mul(mu, mass), i_(1000)), ONEQ), i_(10000));
            solid = has_solid(c);
        } else {
            let ks = band_kappa(c, s, band, kelvin);
            let total = add(add(ks.s, ks.soot), ks.drop);
            if (!iszero(total)) {
                k = total;
                let r = below(&st, total);
                if (lt(r, ks.s)) { solid = true; albedo = s.alb[band]; }
                else if (lt(r, add(ks.s, ks.soot))) { albedo = ZERO; }
                else { albedo = drop_albedo(band); }
            }
        }
        // rad::trace_capped: open water takes a share of every packet whose
        // path dips below its surface: visible light's by its own path,
        // infrared's the slab's diffuse share. None from a packet leaving
        // the water it was sent from (bug 71).
        if (open_water(c) && band < 4u) {
            // rad::from_bed and rad::leaves_water.
            var z0 = pos.z - cell.z * ONEQ;
            if (z0 == 1 && dir.z > 0) { z0 = 0; }
            let dz = q16mul_t(dir.z, t_exit);
            let d = water_depth_q16(c);
            var tau_water = ZERO;
            if (!select(z0 >= ONEQ - 1, z0 == 0, dir.z < 0)) { tau_water = water_tau(c, band, z0, dz, t_exit); }
            if (gt0(tau_water)) {
                var tau = tau_water;
                if (band == 0u) { let tau1 = water_tau(c, band, 0, d, i_(d)); tau = sat_add(tau1, tau1); }
                let met = of_f(absorb_p(tau), energy);
                let took = sub(met, of_f(water_albedo(band), met));
                if (gt0(took)) {
                    if (band >= 1u && band <= 3u) { dep_add(dset, i, 2u + 2u * band, took); }
                    absorb(dset, i, took, band, true);
                    energy = sub(energy, took);
                    if (!gt0(energy)) { return false; }
                }
            }
        }
        if (gt0(k)) {
            let prob = absorb_p(tau_of(k, t_exit));
            if (chance(&st, prob)) {
                if (band >= 1u && band <= 3u) { dep_add(dset, i, 2u + 2u * band, energy); }
                if (bounces < R_BOUNCES && chance(&st, albedo)) {
                    bounces++;
                    dir = isotropic(&st);
                    *pp = Pk(pos, dir, cell, energy, st, band, bounces, kelvin, q.opt, q.n + 1u, dset, brick);
                    return true;
                }
                absorb(dset, i, energy, band, solid);
                return false;
            }
        }
    }
    // Move to the next cell.
    let mv = step_on(pos, dir, cell, bx);
    pos = mv.pos;
    let next = mv.next;
    let n_now = q.n + mv.crossed;
    let stepd = select(-1, 1, dir[exit_axis] > 0);
    // An opaque cell ahead stops light at its surface (ionising passes into it).
    var opt_next = 0u;
    if (inside(next)) { opt_next = opt_at(idx(next)); }
    if (band != 4u && (opt_next & OPT_OPAQUE) != 0u) {
        let j = idx(next);
        let sj = subst(cells[at_cell(j, 0u)]);
        if (band >= 1u && band <= 3u) { dep_add(dset, j, 2u + 2u * band, energy); }
        if (bounces < R_BOUNCES && chance(&st, sj.alb[band])) {
            bounces++;
            dir = lambert(&st, exit_axis, -stepd);
            pos[exit_axis] = select(next[exit_axis] * ONEQ + ONEQ, next[exit_axis] * ONEQ - 1, stepd > 0);
            // Back in the last cell before the wall (after a brick-wide
            // step, not the cell the step began in; that one is clear).
            var back = next;
            back[exit_axis] = back[exit_axis] - stepd;
            let back_opt = select(q.opt, OPT_CLEAR, any(bx.lo != bx.hi));
            *pp = Pk(pos, dir, back, energy, st, band, bounces, kelvin, back_opt, n_now, dset, brick);
            return true;
        }
        absorb(dset, j, energy, band, true);
        return false;
    }
    *pp = Pk(pos, dir, next, energy, st, band, bounces, kelvin, opt_next, n_now, dset, brick);
    return true;
}

// A scattered or reflected share of a beam sets off as an ordinary packet,
// into the next free slot of the beams' scatter pool, traced by
// rad_trace_scatter: a beam's thread never traces packets itself, so the
// longest thread is one beam's own walk, not a beam and its scatters one
// after another. The slot comes from an atomic counter, so which slot a
// packet lands in depends on timing, but nothing else does: the packet
// (position, direction, energy, its own random stream) is fixed by the
// beam, and every deposit is a commutative integer add. If the pool is
// full, the packet is only counted: the host sees the count (rad_settle
// keeps the highest), makes the pool bigger and runs the tick again.
fn sc_count() -> u32 { return 22u * U.n + 6u * U.nb; }
fn scat_base() -> u32 { return (U.cap_p + U.cap_s) * PW + U.cap_b * BW; }
const SC_CHUNK: u32 = 8u;
var<private> sc_at: u32;
var<private> sc_end: u32;
fn scatter(brick: u32, s: ptr<function, I>, pos: vec3<i32>, dir: vec3<i32>, band: u32, energy: I, kelvin: u32) {
    if (!gt0(energy)) { return; }
    let seed = nxt(s);
    if (sc_at == sc_end) { sc_at = atomicAdd(&acc[sc_count()], SC_CHUNK); sc_end = sc_at + SC_CHUNK; }
    let slot = sc_at;
    sc_at++;
    if (slot >= U.cap_sc) { return; }
    let o = scat_base() + slot * PW;
    pk[o] = bitcast<u32>(pos.x); pk[o + 1u] = bitcast<u32>(pos.y); pk[o + 2u] = bitcast<u32>(pos.z);
    pk[o + 3u] = bitcast<u32>(dir.x); pk[o + 4u] = bitcast<u32>(dir.y); pk[o + 5u] = bitcast<u32>(dir.z);
    pk[o + 6u] = energy.x; pk[o + 7u] = energy.y; pk[o + 8u] = band | (1u << 8u) | (kelvin << 16u);
    pk[o + 9u] = seed.x; pk[o + 10u] = seed.y; pk[o + 11u] = brick;
}

// rad::trace_beam (the steady sources only). One loop with one way out, and
// one long division: with several of each, returns among them, Chromium's
// software card didn't compile it in a minute and a half.
fn trace_beam(brick: u32, pos0: vec3<i32>, dir: vec3<i32>, e0: array<I, 4>, kelvin: u32, seed: I) {
    var pos = pos0; var e = e0; var st = seed;
    var cell = vec3<i32>(pos.x >> 16u, pos.y >> 16u, pos.z >> 16u);
    var opt = 0u;
    if (inside(cell)) { opt = opt_at(idx(cell)); }
    // As rad.rs trace_beam: a straight beam crosses at most nx + ny + nz cells.
    let beam_steps = max(R_STEPS, U.nx + U.ny + U.nz);
    var n = 0u;
    while (n < beam_steps && any4(e) && inside(cell)) {
        n++;
        let i = idx(cell);
        let bx = step_box(i, cell, pos, dir, n + BRICK_STEP_MOST <= beam_steps);
        let t_exit = bx.t; let exit_axis = bx.axis;
        if ((opt & OPT_CLEAR) == 0u) {
            let c = load(i); let s = subst(c.sub);
            let ow = open_water(c);
            let dz = q16mul_t(dir.z, t_exit);
            for (var b = 0u; b < 4u; b++) {
                if (iszero(e[b])) { continue; }
                let ks = band_kappa(c, s, b, kelvin);
                let k = add(add(ks.s, ks.soot), ks.drop);
                var tau_water = ZERO;
                if (ow) { tau_water = water_tau(c, b, pos.z - cell.z * ONEQ, dz, t_exit); }
                let tau = sat_add(tau_of(k, t_exit), tau_water);
                let met = of_f(absorb_p(tau), e[b]);
                if (!gt0(met)) { continue; }
                e[b] = sub(e[b], met);
                if (b >= 1u) { dep_add(1u, i, 2u + 2u * b, met); }
                // What it met: the water by its share of τ, then of the rest
                // the solid and the soot by attenuation (none: over 1).
                var part = array<I, 3>(ZERO, ZERO, ZERO);
                for (var j = 0u; j < 3u; j++) {
                    let of_ = select(sub(met, part[0]), met, j == 0u);
                    let share = select(select(ks.soot, ks.s, j == 1u), tau_water, j == 0u);
                    part[j] = mul_div(of_, share, mx(select(k, tau, j == 0u), i_(1)));
                }
                let m_drop = sub(sub(sub(met, part[0]), part[1]), part[2]);
                let r_water = of_f(water_albedo(b), part[0]);
                let r_solid = of_f(s.alb[b], part[1]);
                let r_drop = of_f(drop_albedo(b), m_drop);
                dep_add(1u, i, 2u, add(sub(part[0], r_water), sub(part[1], r_solid)));
                dep_add(1u, i, 0u, sub(add(part[2], m_drop), r_drop));
                let at = centre(cell, &st);
                let d = isotropic(&st);
                scatter(brick, &st, at, d, b, add(add(r_water, r_solid), r_drop), kelvin);
            }
        }
        // Move to the next cell.
        let mv = step_on(pos, dir, cell, bx);
        pos = mv.pos;
        cell = mv.next;
        n += mv.crossed - 1u;
        opt = 0u;
        if (inside(cell)) { opt = opt_at(idx(cell)); }
        if ((opt & OPT_OPAQUE) != 0u) {
            // An opaque cell ahead takes what is left at its surface.
            let j = idx(cell);
            let stepd = select(-1, 1, dir[exit_axis] > 0);
            let sj = subst(cells[at_cell(j, 0u)]);
            var frm = pos;
            frm[exit_axis] = select(cell[exit_axis] * ONEQ + ONEQ, cell[exit_axis] * ONEQ - 1, stepd > 0);
            for (var b = 0u; b < 4u; b++) {
                if (iszero(e[b])) { continue; }
                if (b >= 1u) { dep_add(1u, j, 2u + 2u * b, e[b]); }
                let r = of_f(sj.alb[b], e[b]);
                dep_add(1u, j, 2u, sub(e[b], r));
                let d = lambert(&st, exit_axis, -stepd);
                scatter(brick, &st, frm, d, b, r, kelvin);
                e[b] = ZERO;
            }
        }
    }
    // What is left has left the box, or stops where it is after its longest path.
    if (any4(e)) {
        let left = sum4(e);
        if (!inside(cell)) { escaped(1u, brick, left); }
        else {
            let i = idx(cell);
            if (i == NOT_HELD) { push_exit(stopped(1u), cell, dir, left, 0u, st); }
            else { dep_add(1u, i, select(0u, 2u, (opt_at(i) & OPT_OPAQUE) != 0u), left); }
        }
    }
}

fn pki(o: u32) -> i32 { return bitcast<i32>(pk[o]); }
fn tot(k: u32) -> u32 { return scr[4u * nc() + 3u * U.nb + k]; }

fn pk_load(o: u32, dset: u32) -> Pk {
    let mt = pk[o + 8u];
    return pk_new(dset, pk[o + 11u], vec3<i32>(pki(o), pki(o + 1u), pki(o + 2u)), vec3<i32>(pki(o + 3u), pki(o + 4u), pki(o + 5u)),
                  I(pk[o + 6u], pk[o + 7u]), mt & 0xffu, (mt >> 8u) & 0xffu, mt >> 16u, I(pk[o + 9u], pk[o + 10u]));
}
// The counters `walk_list` hands out packets with (list 0, 1, 2: the
// emitted, the steady, the beams' scatters), after the scatter count.
fn walk_ctr(list: u32) -> u32 { return 22u * U.n + 6u * U.nb + 1u + list; }

// Packets `base` + PW·j, j < `count`, traced by the dispatch's threads:
// thread j takes packet j, then, if there are more packets than threads,
// the next not yet taken (a counter), as soon as its own is spent. A
// packet's walk doesn't depend on the thread or the order (its stream is
// its own, deposits are commutative integer adds), so neither do results.
// With fewer threads than packets (U.lanes, set for a CPU adapter) a SIMD
// group's lanes stay busy instead of idling till the group's longest
// packet ends. Empty slots (energy 0, in the scatter pool) are skipped.
fn walk_list(lid: u32, nwg: vec3<u32>, base: u32, count: u32, list: u32, dset: u32) {
    let threads = nwg.x * nwg.y * 64u;
    var j = lid;
    var live = false;
    var p: Pk;
    loop {
        if (!live) {
            if (j >= count) { break; }
            let o = base + j * PW;
            j = count;
            if (threads < count) { j = threads + atomicAdd(&acc[walk_ctr(list)], 1u); }
            if (pk[o + 6u] != 0u || pk[o + 7u] != 0u) { p = pk_load(o, dset); live = true; }
        } else {
            live = pk_step(&p);
        }
    }
}

@compute @workgroup_size(64)
fn rad_trace(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    walk_list(lin(wg, nwg, t), nwg, 0u, min(tot(0u), U.cap_p), 0u, 0u);
}

@compute @workgroup_size(64)
fn rad_trace_steady(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    walk_list(lin(wg, nwg, t), nwg, U.cap_p * PW, min(tot(1u), U.cap_s), 1u, 1u);
}

@compute @workgroup_size(64)
fn rad_trace_beams(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let k = lin(wg, nwg, t);
    if (k >= min(tot(2u), U.cap_b)) { return; }
    let o = (U.cap_p + U.cap_s) * PW + k * BW;
    let e = array<I, 4>(I(pk[o + 6u], pk[o + 7u]), I(pk[o + 8u], pk[o + 9u]), I(pk[o + 10u], pk[o + 11u]), I(pk[o + 12u], pk[o + 13u]));
    sc_at = 0u; sc_end = 0u;
    trace_beam(pk[o + 17u], vec3<i32>(pki(o), pki(o + 1u), pki(o + 2u)), vec3<i32>(pki(o + 3u), pki(o + 4u), pki(o + 5u)), e, pk[o + 14u], I(pk[o + 15u], pk[o + 16u]));
    // The rest of its last chunk: empty slots.
    for (; sc_at < min(sc_end, U.cap_sc); sc_at++) { let q = scat_base() + sc_at * PW; pk[q + 6u] = 0u; pk[q + 7u] = 0u; }
}

// The beams' scatters, traced as ordinary packets (see `walk_list`).
@compute @workgroup_size(64)
fn rad_trace_scatter(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    walk_list(lin(wg, nwg, t), nwg, scat_base(), min(atomicLoad(&acc[sc_count()]), U.cap_sc), 2u, 1u);
}

// ── settle ───────────────────────────────────────────────────────────────
fn accw(o: u32) -> I { return I(atomicLoad(&acc[o]), atomicLoad(&acc[o + 1u])); }
fn ow(o: u32) -> I { return I(outb[o], outb[o + 1u]); }
fn put_out(o: u32, v: I) { outb[o] = v.x; outb[o + 1u] = v.y; }
// Number `j` of cell `i` in part `p` of the steady sources' cache: the last
// part lies behind the deposits, so that no binding holds much more than
// another (in one, it was the light's largest by a fifth).
fn part_at(p: u32, i: u32, j: u32) -> u32 { return select(10u * U.n * p, 22u * U.n + 6u * U.nb + 8u, p == 3u) + 10u * i + 2u * j; }
fn part_of(p: u32, i: u32, j: u32) -> I {
    let o = part_at(p, i, j);
    if (p == 3u) { return accw(o); }
    return I(stc[o], stc[o + 1u]);
}
fn put_part(p: u32, i: u32, j: u32, v: I) {
    let o = part_at(p, i, j);
    if (p == 3u) { atomicStore(&acc[o], v.x); atomicStore(&acc[o + 1u], v.y); } else { stc[o] = v.x; stc[o + 1u] = v.y; }
}

@compute @workgroup_size(64)
fn rad_settle(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let i = lin(wg, nwg, t);
    // The beams' scatters this pass, for the host (more than the pool holds:
    // a bigger pool and the tick again).
    if (i == 0u) { let m = 4u * nc() + 3u * U.nb + 18u; scr[m] = max(scr[m], atomicLoad(&acc[sc_count()])); }
    if (i >= 512u * U.all || place(i / 512u) == NOT_HELD) { return; }
    if (i % 512u == 0u) {
        // Its brick's edge: came in, went out.
        let b = i / 512u;
        let eo = 30u * U.n + 4u * (U.nb * U.part + b);
        let came = accw(22u * U.n + 6u * b + 4u); let went = accw(22u * U.n + 6u * b + 2u);
        stc[eo] = came.x; stc[eo + 1u] = came.y; stc[eo + 2u] = went.x; stc[eo + 3u] = went.y;
    }
    // (An edge brick not held has no cells to settle.)
    if (i >= 512u * U.live) { return; }
    var x = load(i); let s = subst(x.sub);
    let d = 12u * i;
    // This pass's part of the steady sources, into the cache.
    let sd = 12u * U.n + 10u * i;
    var st_solid = add(accw(sd + 2u), ow(i * EW + 12u));
    var st_gas = accw(sd);
    var st_light: array<I, 3>;
    for (var b = 0u; b < 3u; b++) { st_light[b] = accw(sd + 4u + 2u * b); }
    put_part(U.part, i, 0u, st_solid); put_part(U.part, i, 1u, st_gas);
    for (var b = 0u; b < 3u; b++) { put_part(U.part, i, 2u + b, st_light[b]); }
    if (U.emit == 0u) { return; }
    // And the other parts, as last traced.
    for (var q = 0u; q < 4u; q++) {
        if (q == U.part) { continue; }
        st_solid = add(st_solid, part_of(q, i, 0u)); st_gas = add(st_gas, part_of(q, i, 1u));
        for (var b = 0u; b < 3u; b++) { st_light[b] = add(st_light[b], part_of(q, i, 2u + b)); }
    }
    let to_solid = add(accw(d + 2u), st_solid);
    let to_gas = add(accw(d), st_gas);
    if (gt0(x.nuclear)) { x.nuclear = sub(x.nuclear, umulw(x.nuclear, s.decay).zw); }
    let e = i * EW;
    let into_surface = sub(to_solid, ow(e));
    if (gt0(skin_capacity(x, s))) { x.skin = add(x.skin, into_surface); }
    else if (has_solid(x)) { x.solid_energy = add(x.solid_energy, into_surface); }
    else { x.energy = add(x.energy, into_surface); }
    if (has_solid(x)) { x.solid_energy = add(x.solid_energy, ow(e + 4u)); } else { x.energy = add(x.energy, ow(e + 4u)); }
    // The steady light's share is up to three ticks old: where something
    // solid has come to rest since, it is for air that has gone, and goes
    // to the surface instead (rad.rs, settle_cell).
    let into_gas = sub(to_gas, ow(e + 2u));
    if (has_solid(x) && iszero(cgas_mass(x))) {
        if (gt0(skin_capacity(x, s))) { x.skin = add(x.skin, into_gas); }
        else { x.solid_energy = add(x.solid_energy, into_gas); }
    } else { x.energy = add(x.energy, into_gas); }
    let r = U.n * EW + i * RW;
    let sl = cells[U.at_pool + i / 512u];
    if (U.pool != 0u && sl < TAKE_ONLY) {
        // Into the pool's state.
        let l = i % 512u;
        let hb = U.pool_copy + U.pool_heat;
        let hv = array<I, 3>(x.energy, x.solid_energy, x.skin);
        for (var f = 0u; f < 3u; f++) { let o = hb + 2u * ((sl * 3u + f) * 512u + l); pst[o] = hv[f].x; pst[o + 1u] = hv[f].y; }
        let so = 2u * U.pool_words + sl * P_SOLID_WORDS * 512u + l;
        pst[so + 10u * 512u] = x.nuclear.x; pst[so + 11u * 512u] = x.nuclear.y;
        pst[so + 12u * 512u] = 0u; pst[so + 13u * 512u] = 0u;
    }
    if (U.pool == 1u) {
        // Only the light comes back (glow where the energies were).
        for (var b = 0u; b < 3u; b++) { put_out(r + 2u * b, ow(e + 6u + 2u * b)); }
    } else {
        put_out(r, x.energy); put_out(r + 2u, x.solid_energy); put_out(r + 4u, x.skin); put_out(r + 6u, x.nuclear);
    }
    for (var b = 0u; b < 3u; b++) { put_out(r + 8u + 2u * b, add(accw(d + 4u + 2u * b), st_light[b])); }
    put_out(r + 14u, accw(d + 10u));
}

// ── what the host needs of a window ──────────────────────────────────────
// A record for each cell the light changed or reached, in the packets' room
// (they are spent by then), up to the host's other list. Its first word is
// the cell and, above REC_BITS, a mark for each thing that follows, 64 bits a
// number: its gas's, its solid's and its skin's energy and its nuclear store,
// each if it changed; its glow; the light that reached it from this tick's
// own packets, and its dose; then what each part of the steady sources
// traced this tick leaves in it. In no order.
const REC_BITS: u32 = 21u;
var<private> rec: array<u32, 64>;
var<private> rec_n: u32;
fn rec_count() -> u32 { return x_count() + 3u; }
// `k` numbers to follow, if any of them isn't 0: its mark.
fn rec_some(v: array<I, 5>, k: u32, mark: u32) -> u32 {
    var a = 0u;
    for (var j = 0u; j < k; j++) { let x = v[j]; a |= x.x | x.y; rec[rec_n + 2u * j] = x.x; rec[rec_n + 2u * j + 1u] = x.y; }
    rec_n += select(0u, 2u * k, a != 0u);
    return select(0u, mark, a != 0u);
}
@compute @workgroup_size(64)
fn rad_pack(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let i = lin(wg, nwg, t);
    if (i >= 512u * U.live || place(i / 512u) == NOT_HELD) { return; }
    rec_n = 1u;
    var marks = 0u;
    for (var f = 0u; f < 4u; f++) {
        let v = ow(U.n * EW + i * RW + 2u * f);
        if (!eq(v, cw(at_cell(i, 23u + 2u * f)))) { rec[rec_n] = v.x; rec[rec_n + 1u] = v.y; rec_n += 2u; marks |= 1u << f; }
    }
    // Glow, own light, own dose, the four parts.
    for (var g = 0u; g < 7u; g++) {
        if (g >= 3u && ((U.parts >> (g - 3u)) & 1u) == 0u) { continue; }
        let k = select(5u, select(3u, 1u, g == 2u), g < 3u);
        var v: array<I, 5>;
        for (var j = 0u; j < k; j++) {
            if (g == 0u) { v[j] = ow(i * EW + 6u + 2u * j); }
            else if (g < 3u) { v[j] = accw(12u * i + select(4u, 10u, g == 2u) + 2u * j); }
            else { v[j] = part_of(g - 3u, i, j); }
        }
        marks |= rec_some(v, k, 16u << g);
    }
    if (marks == 0u) { return; }
    rec[0] = i | (marks << REC_BITS);
    let at = atomicAdd(&acc[rec_count()], rec_n);
    // (Past its room: only counted, for the host to make more.)
    if (at + rec_n <= scat_base() + U.cap_sc * PW) { for (var j = 0u; j < rec_n; j++) { pk[at + j] = rec[j]; } }
}

// ── on the brick pool's state ────────────────────────────────────────────
// Each cell's stores from the pool's state (copy U.pool_copy and the solid
// group) into `cells`, in fv-core's cell order (writes binding 1, which the
// other kernels only read: this kernel has a layout of its own).
@group(0) @binding(9) var<storage, read_write> cells_w: array<u32>;
@compute @workgroup_size(64)
fn rad_gather(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let i = lin(wg, nwg, t);
    if (i >= 512u * U.live) { return; }
    let from_ = cells_w[U.at_pool + i / 512u];
    if (from_ == NOT_HELD) { return; }
    let l = i % 512u; let sl = from_ & ~TAKE_ONLY;
    let o = (i / 512u * CW) * 512u + l;
    let so = 2u * U.pool_words + sl * P_SOLID_WORDS * 512u + l;
    cells_w[o] = pst[so] & 0xffu;
    for (var j = 0u; j < 8u; j++) { cells_w[o + 512u * (1u + j)] = pst[so + 512u * (2u + j)]; }
    for (var k = 0u; k < 7u; k++) {
        let g = o + 512u * (9u + 2u * k);
        if (U.pool_compact != 0u) {
            cells_w[g] = pst[U.pool_copy + (sl * 7u + k) * 512u + l]; cells_w[g + 512u] = 0u;
        } else {
            let q = U.pool_copy + 2u * ((sl * 7u + k) * 512u + l);
            cells_w[g] = pst[q]; cells_w[g + 512u] = pst[q + 1u];
        }
    }
    let hb = U.pool_copy + U.pool_heat;
    for (var f = 0u; f < 3u; f++) { let h = hb + 2u * ((sl * 3u + f) * 512u + l); cells_w[o + 512u * (23u + 2u * f)] = pst[h]; cells_w[o + 512u * (24u + 2u * f)] = pst[h + 1u]; }
    // (Nuclear, flame, ice.)
    for (var j = 0u; j < 6u; j++) { cells_w[o + 512u * (29u + j)] = pst[so + 512u * (10u + j)]; }
}
