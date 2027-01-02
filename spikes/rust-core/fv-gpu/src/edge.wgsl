// The level edge's books during carrying (fv-core levels.rs: `carry_scale`,
// `carry_edges`, `book_edge`), so that a tick's sub-steps run without the
// CPU between them. What a 40 cm cell may still give the fine level through
// its ghosts depends on what the sub-steps before took: these two kernels
// work it out here, bit for bit, and keep every edge face's flux, from which
// the CPU does its own books once the phase is over.
//
// A sub-step runs: the pool's outflow totals, `edge_scale`, the pool's
// faces, `edge_show`, `edge_book`, the pool's apply.

struct EdgeParams {
    // This sub-step, edge faces, ghosts, 40 cm cells.
    step: u32, edges: u32, ghosts: u32, cells: u32,
    // Word offsets: the edge faces', the ghosts' and the cells' records in
    // `rec`, the cells' outflow totals in `faces`; whether the world is a
    // generated one. Then the tick's sub-steps, or where the pool's control
    // words (binding 7) have them, plus one, if it worked them out itself.
    edge_at: u32, ghost_at: u32, cell_at: u32, total_at: u32, generated: u32, steps: u32, steps_at: u32,
}
@group(0) @binding(0) var<uniform> E: EdgeParams;
// The pool's face scratch, in its two bindings (pool.wgsl, `face_gas`), the
// second with each cell's outflow total after the faces.
@group(0) @binding(1) var<storage, read_write> faces: array<u32>;
@group(0) @binding(5) var<storage, read_write> faces_b: array<u32>;
// The pool's face velocities, and its scratch with the control words.
@group(0) @binding(6) var<storage, read> vel: array<i32>;
@group(0) @binding(7) var<storage, read> acc: array<u32>;
// The records, fixed for the phase: see EDGE_WORDS, GHOST_WORDS, CELL_WORDS.
@group(0) @binding(2) var<storage, read> rec: array<u32>;
// What the sub-steps have booked: a 40 cm cell's change of gas and energy
// (8 numbers) and gas pulled from it (7), then each ghost's raised total.
@group(0) @binding(3) var<storage, read_write> booked: array<u32>;
// Every sub-step's edge fluxes: 16 words each, 7 gases, then the heat they
// hold; + from the lower cell to the upper.
@group(0) @binding(4) var<storage, read_write> fluxes: array<u32>;

// An edge face: its slot in `faces`, its velocity's in `vel`, its two
// cells' places in the totals (the lower, the upper), whether the fine cell
// is the lower, and the background donors when air flows up and down.
const EDGE_WORDS: u32 = 7u;
// A ghost: its place in the totals, its 40 cm cell; its gases (14) and their
// sensible heat (2); its edge faces, of six (NO_FACE for none).
const GHOST_WORDS: u32 = 24u;
const NO_FACE: u32 = 0xffffffffu;
// A 40 cm cell: its gas and energy now (16), its gas's budget (14), its
// ghosts, its first edge face and how many follow.
const CELL_WORDS: u32 = 33u;
// A donor of the background's: its gas (14) and temperature (2). First in `rec`.
const DONOR_WORDS: u32 = 16u;
const BOOKED: u32 = 30u;
const FULL_PPM: i32 = 1000000;

// (common.wgsl's diffuse_face reads the pool's gas: not used here.)
fn gas(c: u32, k: u32) -> I { return I(0u, 0u); }

fn r2(o: u32) -> I { return I(rec[o], rec[o + 1u]); }
fn b2(o: u32) -> I { return I(booked[o], booked[o + 1u]); }
fn halved(a: I) -> I { let u = abs_(a); return signed(I((u.x >> 1u) | (u.y << 31u), u.y >> 1u), isneg(a)); }

// Coarse cell c's store f now: 0 … 6 its gases, 7 its energy.
fn live(c: u32, f: u32) -> I { return add(r2(E.cell_at + c * CELL_WORDS + 2u * f), b2(c * BOOKED + 2u * f)); }
fn live_sensible(c: u32) -> I {
    return mx(sub(live(c, 7u), muli(mx(live(c, C_VAPOUR), I(0u, 0u)), C_LATENT)), I(0u, 0u));
}
fn ghosts_of(c: u32) -> I { return I(rec[E.cell_at + c * CELL_WORDS + 30u], 0u); }
// levels.rs `allowance`, for one gas.
fn allowance(c: u32, k: u32) -> I {
    let share = sub(r2(E.cell_at + c * CELL_WORDS + 16u + 2u * k), b2(c * BOOKED + 16u + 2u * k));
    return div(mx(mn(share, halved(live(c, k))), I(0u, 0u)), ghosts_of(c));
}

fn sub_steps() -> u32 { var n = E.steps; if (E.steps_at != 0u) { n = max(acc[E.steps_at - 1u], 1u); } return n; }
// transport::share_of_speed, as pool.wgsl has it.
fn share_of_speed(u: i32, steps: u32) -> I { return udiv64_small(udiv64_small(udiv64_small(I(0u, u32(abs(u)) * u32(C_TICK)), 400u), 250u), steps); }
// The speed at which the ghost of record `o` gives by the `j`th of its
// faces to the fine level: 0 if it doesn't.
fn gives_by(o: u32, j: u32) -> i32 {
    let f = rec[o + 18u + j];
    if (f == NO_FACE) { return 0; }
    let e = E.edge_at + f * EDGE_WORDS;
    let u = vel[rec[e + 1u]];
    return select(0, u, u != 0 && (u > 0) == (rec[e + 4u] == 0u));
}
// The share of it that leaves for the fine level.
fn leaving(o: u32, steps: u32) -> I {
    var s = I(0u, 0u);
    for (var j = 0u; j < 6u; j++) { let u = gives_by(o, j); if (u != 0) { s = add(s, share_of_speed(u, steps)); } }
    return s;
}

// `carry_scale`'s first part: each ghost's outflow total raised to what its
// 40 cm cell's air as a whole, and its sensible heat, allow. What it was
// raised to stays for the sub-steps that follow.
@compute @workgroup_size(64)
fn edge_scale(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) n: vec3<u32>) {
    let g = id.x + id.y * n.x * 64u;
    let steps = sub_steps();
    if (g >= E.ghosts || E.step >= steps) { return; }
    let o = E.ghost_at + g * GHOST_WORDS;
    let c = rec[o + 1u];
    let s = leaving(o, steps);
    var held = I(0u, 0u); var may = I(0u, 0u);
    for (var k = 0u; k < 7u; k++) {
        let real = r2(o + 2u + 2u * k);
        if (gt0(real)) { held = add(held, real); may = add(may, allowance(c, k)); }
    }
    var need = I(0u, 0u);
    // The air, then its heat.
    for (var j = 0u; j < 2u; j++) {
        var has = held; var allow = may;
        if (j == 1u) { has = mx(r2(o + 16u), I(0u, 0u)); allow = div(halved(live_sensible(c)), ghosts_of(c)); }
        let m = umulw(has, s);
        if (all(m == vec4<u32>(0u))) { continue; }
        var q = W(0xffffffffu, 0xffffffffu, 0u, 0u);
        // (Rounded up; no more than 64 bits' worth.)
        if (gt0(allow)) { q = udivw(wadd(m, widen(sub(allow, I(1u, 0u)))), widen(allow)); }
        if (any(q.zw != vec2<u32>(0u))) { q = W(0xffffffffu, 0xffffffffu, 0u, 0u); }
        need = select(need, q.xy, ult(need, q.xy));
    }
    let kept = E.cells * BOOKED + 2u * g;
    let at = E.total_at + 2u * rec[o];
    var total = I(faces_b[at], faces_b[at + 1u]);
    let was = b2(kept);
    if (ult(total, was)) { total = was; }
    if (ult(I(0u, 1u), need) && ult(total, need)) { total = need; }
    booked[kept] = total.x; booked[kept + 1u] = total.y;
    faces_b[at] = total.x; faces_b[at + 1u] = total.y;
}

// Number `k` of a face's flux: its gases, then the heat they hold (7).
fn face_put(slot: u32, k: u32, v: I) {
    if (k == 7u || k < 3u) { let i = slot * 11u + select(4u + 2u * k, 2u, k == 7u); faces[i] = v.x; faces[i + 1u] = v.y; }
    else { let i = slot * 10u + 2u * k - 6u; faces_b[i] = v.x; faces_b[i + 1u] = v.y; }
}

// `carry_scale`'s second part: a ghost shows no more of each gas than its
// 40 cm cell may give of that one. On the CPU its cell holds just that while
// the faces are worked out; here the faces it gives by, once they are, are
// worked out again from it. (Nothing else reads a ghost's gas.)
@compute @workgroup_size(64)
fn edge_show(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) n: vec3<u32>) {
    let g = id.x + id.y * n.x * 64u;
    let steps = sub_steps();
    if (g >= E.ghosts || E.step >= steps) { return; }
    let o = E.ghost_at + g * GHOST_WORDS;
    let c = rec[o + 1u];
    let s = leaving(o, steps);
    if (iszero(s)) { return; }
    let one = I(0u, 1u);
    let at = E.total_at + 2u * rec[o];
    let total = I(faces_b[at], faces_b[at + 1u]);
    var sent = one;
    if (ult(one, total)) { sent = total; }
    var shown: array<I, 7>;
    var cap = I(0u, 0u); var cap_shown = I(0u, 0u);
    var less = false;
    for (var k = 0u; k < 7u; k++) {
        let real = r2(o + 2u + 2u * k);
        shown[k] = real;
        if (gt0(real)) {
            let q = udivw(umulw(allowance(c, k), sent), W(s.x, s.y, 0u, 0u));
            if (all(q.zw == vec2<u32>(0u)) && ult(q.xy, real)) { shown[k] = q.xy; less = true; }
        }
        cap = add(cap, muli(real, C_GAS_SH[k]));
        cap_shown = add(cap_shown, muli(shown[k], C_GAS_SH[k]));
    }
    if (!less) { return; }
    // At the ghost's own temperature, as the energy it then holds gives it.
    var t = I(0u, 0u);
    if (gt0(cap_shown)) {
        if (gt0(cap)) { t = mul_div(r2(o + 16u), i_(1000000), cap); }
        t = mul_div(mul_div_1e6(cap_shown, t), i_(1000000), cap_shown);
    }
    for (var j = 0u; j < 6u; j++) {
        let u = gives_by(o, j);
        if (u == 0) { continue; }
        let slot = rec[E.edge_at + rec[o + 18u + j] * EDGE_WORDS];
        let up = u > 0;
        var share = share_of_speed(u, steps);
        if (ult(one, total)) { share = udivw(W(0u, share.x, share.y, 0u), W(total.x, total.y, 0u, 0u)).xy; }
        var heat_f = I(0u, 0u);
        for (var k = 0u; k < 7u; k++) {
            let m = of_mass(shown[k], share);
            heat_f = add(heat_f, carried(k, m, t));
            face_put(slot, k, signed(m, !up));
        }
        face_put(slot, 7u, signed(heat_f, !up));
    }
}

// share × a mass, rounding down (Fraction::of_mass).
fn of_mass(m: I, share: I) -> I { let w = mulw(m, share); return I(w.y, w.z); }

// `carry_edges` and `book_edge` for one 40 cm cell: its edge faces' fluxes
// this sub-step, less the background's where the world is generated, those
// that take scaled to what it can give; and the fluxes kept.
@compute @workgroup_size(16)
fn edge_book(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) n: vec3<u32>) {
    let c = id.x + id.y * n.x * 16u;
    let steps = sub_steps();
    if (c >= E.cells || E.step >= steps) { return; }
    let first = rec[E.cell_at + c * CELL_WORDS + 31u];
    let count = rec[E.cell_at + c * CELL_WORDS + 32u];
    let full = i_(FULL_PPM);
    var ppm = full;
    var pull: array<I, 8>;   // what they would take: the gases, the energy
    var change: array<I, 8>;
    var pulled: array<I, 7>;
    for (var f = 0u; f < 8u; f++) { pull[f] = I(0u, 0u); change[f] = I(0u, 0u); }
    for (var k = 0u; k < 7u; k++) { pulled[k] = I(0u, 0u); }
    for (var j = 0u; j < 2u * count; j++) {
        let i = first + j % count;
        let booking = j >= count;
        let o = E.edge_at + i * EDGE_WORDS;
        let u = vel[rec[o + 1u]];
        let up = u > 0; // from the lower to the upper
        let bg = select(rec[o + 6u], rec[o + 5u], up) * DONOR_WORDS;
        let slot = rec[o];
        let kept = (E.step * E.edges + i) * 16u;
        // The ghost gains what flows up if the fine cell is the lower one.
        let gives = rec[o + 4u] == 0u;
        var share = I(0u, 0u);
        if (E.generated != 0u) {
            share = share_of_speed(u, steps);
            let t = E.total_at + 2u * select(rec[o + 3u], rec[o + 2u], up);
            let total = I(faces_b[t], faces_b[t + 1u]);
            if (ult(I(0u, 1u), total)) { share = udivw(W(0u, share.x, share.y, 0u), W(total.x, total.y, 0u, 0u)).xy; }
        }
        var d: array<I, 8>;
        var x = I(faces[slot * 11u + 2u], faces[slot * 11u + 3u]);
        if (!booking) { fluxes[kept + 14u] = x.x; fluxes[kept + 15u] = x.y; }
        d[7] = signed(x, gives);
        for (var k = 0u; k < 7u; k++) {
            if (k < 3u) { let i = slot * 11u + 4u + 2u * k; x = I(faces[i], faces[i + 1u]); }
            else { let i = slot * 10u + 2u * k - 6u; x = I(faces_b[i], faces_b[i + 1u]); }
            if (!booking) { fluxes[kept + 2u * k] = x.x; fluxes[kept + 2u * k + 1u] = x.y; }
            d[k] = signed(x, gives);
            // (Down, the background's flux is below nothing: both signs turn.)
            let m = of_mass(r2(bg + 2u * k), share);
            let e = carried(k, m, r2(bg + 14u));
            let minus = gives == up;
            d[k] = sub(d[k], signed(m, minus));
            d[7] = sub(d[7], signed(e, minus));
        }
        if (!booking) {
            for (var f = 0u; f < 8u; f++) { if (isneg(d[f])) { pull[f] = sub(pull[f], d[f]); } }
            // After the last of them: how much of what they take there is.
            if (j == count - 1u && E.generated != 0u) {
                for (var f = 0u; f < 8u; f++) {
                    var can = I(0u, 0u);
                    if (f < 7u) { can = mul(allowance(c, f), ghosts_of(c)); } else { can = halved(live_sensible(c)); }
                    if (lt(can, pull[f])) { ppm = mn(ppm, mul_div(can, full, pull[f])); }
                }
            }
            continue;
        }
        var takes = false;
        for (var f = 0u; f < 8u; f++) { takes = takes || isneg(d[f]); }
        for (var f = 0u; f < 8u; f++) {
            if (takes && lt(ppm, full)) { d[f] = mul_div(d[f], ppm, full); }
            change[f] = add(change[f], d[f]);
            if (f < 7u && isneg(d[f])) { pulled[f] = sub(pulled[f], d[f]); }
        }
    }
    for (var f = 0u; f < 8u; f++) { let o = c * BOOKED + 2u * f; let v = add(b2(o), change[f]); booked[o] = v.x; booked[o + 1u] = v.y; }
    for (var k = 0u; k < 7u; k++) { let o = c * BOOKED + 16u + 2u * k; let v = add(b2(o), pulled[k]); booked[o] = v.x; booked[o + 1u] = v.y; }
}
