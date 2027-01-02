// The reaction phase (chem::react_in / react_cell) on the brick pool, one
// thread per cell, line for line with fv-core: the front in fine fuel, heat
// between gas, surface and core, water (boiling, evaporating, dew, mist),
// pyrolysis, char, flame and soot. Every quantity is the same integer as on
// the CPU. Each cell reads and writes only itself.
//
// Read from `table` after the outside cell: the substances (SUB_WORDS
// each), then the tables (offsets in RP). Each cell's pilot flag (a flame
// reaches its gas, chem::flame_reach) is a bit in `aux`.

// Atomic scratch: per cell, 6 words for the flame patches (labels
// ping-ponged, the patch's release sum at its root, its D* twice).
@group(0) @binding(8) var<storage, read_write> acc: array<atomic<u32>>;

// After the 6 words a cell: control words. CTL_FLAGS flags, one per round
// of a fixed-point fill (reach, labels): set when some tile changed in that
// round. Then the carrying sub-steps this tick (transport::advect_steps).
const CTL_FLAGS: u32 = 1024u;
fn ctl(k: u32) -> u32 { return P.slots * 512u * 6u + k; }
fn ctl_steps() -> u32 { return ctl(CTL_FLAGS); }
// Round kernels: RP.pad0 is the round within its fill (its parity picks the
// word read), P.steps the flag slot of this round. A round after one that
// changed nothing does nothing; fill_settle then moves the result into the
// word the fill's round count implies.
var<workgroup> wgate: u32;
fn round_gate(t: u32) -> bool {
    if (t == 0u) { wgate = 1u; if (RP.pad0 > 0u) { wgate = atomicLoad(&acc[ctl(P.steps - 1u)]); } }
    return workgroupUniformLoad(&wgate) != 0u;
}

// Where things are in `table` (set by the host).
struct ReactParams {
    subs: u32, heating: u32, pyro: u32, char_b: u32,
    gas_b: u32, soot_b: u32, sat: u32, surface_g: u32,
    n_sigma: u32, solid_base: u32, pad0: u32, pad1: u32,
    map: u32, mixing: u32, dstar: u32, label_final: u32,
}
@group(0) @binding(9) var<uniform> RP: ReactParams;

const SUB_WORDS: u32 = 18u;
const MAX_K: u32 = 6000u;
const VOLATILE: u32 = 0u;
const CHAR: u32 = 1u;
const MINERAL: u32 = 2u;
const O2: u32 = 0u;
const CO2: u32 = 2u;
const VAP: u32 = 3u;
const FUEL: u32 = 4u;
const SOOT: u32 = 5u;
const DROPS: u32 = 6u;
const ONE_F: I = I(0u, 1u); // Fraction::ONE

// A cell, as react_cell sees it.
struct C {
    substance: u32, bonds: u32, front: u32, lit: bool, living: bool, hide_marks: u32, caught: u32,
    solid: array<I, 3>, water: I, gas: array<I, 7>,
    energy: I, solid_energy: I, skin: I, nuclear: I, flame: I,
}
// A substance's fields that the reaction reads.
// stomata: a living leaf's stomatal conductance at the world's daylight now,
// µm/s (chem::stomatal_um_s, worked out by the host); tissue: the water its
// stomata hold back, ‰ of dry mass (typical_moisture; zero: no stomata).
struct S { full_mass: I, porosity: I, permeable: bool, sigma: I, comp_vol: I, sh: I, conductivity: I, volatile_chemical: I, burn_o2: i32, burn_co2: i32, stomata: I, tissue: I, hide: bool }

fn tw(o: u32) -> I { return I(table[o], table[o + 1u]); }
fn subst(id: u32) -> S {
    let o = RP.subs + id * SUB_WORDS;
    var s: S;
    s.full_mass = tw(o); s.porosity = tw(o + 2u); s.permeable = (table[o + 4u] & 1u) != 0u; s.hide = (table[o + 4u] & 2u) != 0u; s.sigma = tw(o + 5u);
    s.comp_vol = tw(o + 7u); s.sh = tw(o + 9u); s.conductivity = tw(o + 11u); s.volatile_chemical = tw(o + 13u); s.burn_o2 = i32(table[o + 15u] & 0xffffu); s.burn_co2 = i32(table[o + 15u] >> 16u);
    s.stomata = I(table[o + 16u], 0u); s.tissue = I(table[o + 17u], 0u);
    return s;
}
fn rate(base: u32, k: u32) -> I { return tw(base + 2u * k); }

// ── the solid group (single-buffered: only reaction changes it) ─────────
// Per slot, 14 fields × 512 cells: mbits (substance | bonds << 8 | front << 16),
// lit, then solid[3], water, nuclear, flame as i64.
fn sg(c: u32, f: u32) -> u32 { return RP.solid_base + (c / 512u * 14u + f) * 512u + c % 512u; }

fn load(c: u32) -> C {
    var x: C;
    let mbits = state[sg(c, 0u)];
    x.substance = mbits & 0xffu; x.bonds = (mbits >> 8u) & 0xffu; x.front = mbits >> 16u;
    // The marks byte (cell.rs LIT_BIT, LIVING_BIT, then SLIPPED_BIT and STEAMED_BIT together).
    let marks = state[sg(c, 1u)];
    x.lit = (marks & 1u) != 0u; x.living = (marks & 2u) != 0u; x.hide_marks = marks & 12u;
    // cell.rs `caught`, in the marks word's top half (pool.rs).
    x.caught = marks >> 16u;
    for (var j = 0u; j < 3u; j++) { x.solid[j] = I(state[sg(c, 2u + 2u * j)], state[sg(c, 3u + 2u * j)]); }
    x.water = I(state[sg(c, 8u)], state[sg(c, 9u)]);
    x.nuclear = I(state[sg(c, 10u)], state[sg(c, 11u)]);
    x.flame = I(state[sg(c, 12u)], state[sg(c, 13u)]);
    for (var k = 0u; k < 7u; k++) { x.gas[k] = gas_at(P.in_copy, c, k); }
    x.energy = heat_at(P.in_copy, c, 0u); x.solid_energy = heat_at(P.in_copy, c, 1u); x.skin = heat_at(P.in_copy, c, 2u);
    return x;
}
fn store(c: u32, x: C) {
    state[sg(c, 0u)] = x.substance | (x.bonds << 8u) | (x.front << 16u);
    state[sg(c, 1u)] = select(0u, 1u, x.lit) | select(0u, 2u, x.living) | x.hide_marks | (x.caught << 16u);
    for (var j = 0u; j < 3u; j++) { state[sg(c, 2u + 2u * j)] = x.solid[j].x; state[sg(c, 3u + 2u * j)] = x.solid[j].y; }
    state[sg(c, 8u)] = x.water.x; state[sg(c, 9u)] = x.water.y;
    state[sg(c, 10u)] = x.nuclear.x; state[sg(c, 11u)] = x.nuclear.y;
    state[sg(c, 12u)] = x.flame.x; state[sg(c, 13u)] = x.flame.y;
    for (var k = 0u; k < 7u; k++) { put_gas(P.out_copy, c, k, x.gas[k]); }
    let slot = c / 512u; let l = c % 512u;
    let ob = P.out_copy * P.copy_words + P.heat_base;
    var hs = array<I, 3>(x.energy, x.solid_energy, x.skin);
    for (var f = 0u; f < 3u; f++) { let o = ob + 2u * ((slot * 3u + f) * 512u + l); state[o] = hs[f].x; state[o + 1u] = hs[f].y; }
}

// ── units ─────────────────────────────────────────────────────────────────
fn cap_t(c: I, t: I) -> I { return mul_div_1e6(c, t); }           // HeatCapacity × Temperature (or ΔT)
fn e_over_c(e: I, c: I) -> I { if (!gt0(c)) { return I(0u, 0u); } return mul_div(e, i_(1000000), c); } // Energy / HeatCapacity
fn g_dt_tick(g: I, dt: I) -> I { return heat(g, dt); }           // (Conductance × ΔT) × TICK
fn of_f(f: I, m: I) -> I { let w = mulw(m, f); return I(w.y, w.z); } // Fraction::of_mass / of_energy

// ── a cell's derived quantities (cell.rs) ─────────────────────────────────
fn solid_mass(x: C) -> I { return add(add(x.solid[0], x.solid[1]), x.solid[2]); }
fn has_solid(x: C) -> bool { return gt0(solid_mass(x)) || gt0(x.water); }
fn open_water(x: C) -> bool { return x.substance == 0u && gt0(x.water); }
fn gas_capacity(x: C) -> I { var c = I(0u, 0u); for (var k = 0u; k < 7u; k++) { c = add(c, muli(x.gas[k], C_GAS_SH[k])); } return c; }
fn solid_capacity(x: C, s: S) -> I {
    return add(add(mul(add(x.solid[VOLATILE], x.solid[MINERAL]), s.sh), muli(x.solid[CHAR], C_CHAR_SH)), muli(x.water, C_WATER_SH));
}
fn latent(x: C) -> I { return muli(x.gas[VAP], C_LATENT); }
fn solid_share(x: C, s: S) -> I {
    if (iszero(s.full_mass)) { return I(0u, 0u); }
    let filled = sub(ONE_F, s.porosity);
    let share = wdiv(mulw(filled, mx(solid_mass(x), I(0u, 0u))), widen(s.full_mass));
    // clamp(0, ONE)
    if (wisneg(share)) { return I(0u, 0u); }
    if (share.z != 0u || share.w != 0u || ult(ONE_F, share.xy)) { return ONE_F; }
    return share.xy;
}
fn share_of(f: I, v: i32) -> I { return of_f(f, i_(v)); }
fn gas_volume_ml(x: C, s: S) -> I {
    var water_ml = I(0u, 0u);
    if (open_water(x)) { water_ml = mn(divi(x.water, 1000000), i_(C_CELL_VOLUME_ML)); }
    return sub(sub(i_(C_CELL_VOLUME_ML), share_of(solid_share(x, s), C_CELL_VOLUME_ML)), water_ml);
}
fn permeable(x: C, s: S) -> bool { return s.permeable || ult(solid_share(x, s), I(0x0cccccccu, 0u)); } // ONE / 20 = 214 748 364
fn opaque(x: C, s: S) -> bool { return !permeable(x, s); }
fn heating_permille(sigma: I) -> I { let k = min(sigma.x, 20000u); return I(table[RP.heating + k], 0u); }
fn skin_capacity(x: C, s: S) -> I {
    if (opaque(x, s) || !s.permeable) { return divi(muli(solid_capacity(x, s), C_SKIN_PERMILLE), 1000); } // a thin dense solid keeps its surface layer (bug 33)
    if (!gt0(s.sigma) || iszero(solid_mass(x))) { return I(0u, 0u); }
    return divi(mul(solid_capacity(x, s), heating_permille(s.sigma)), 1000);
}
fn core_capacity(x: C, s: S) -> I { return sub(solid_capacity(x, s), skin_capacity(x, s)); }
fn gas_temp(x: C) -> I { let c = gas_capacity(x); if (!gt0(c)) { return I(0u, 0u); } return e_over_c(sub(x.energy, latent(x)), c); }
fn solid_temperature(x: C, s: S) -> I { let c = core_capacity(x, s); if (!gt0(c)) { return gas_temp(x); } return e_over_c(x.solid_energy, c); }
fn surface_temperature(x: C, s: S) -> I { let c = skin_capacity(x, s); if (!gt0(c)) { return solid_temperature(x, s); } return e_over_c(x.skin, c); }
fn inner_surface_mm2(x: C, s: S) -> I { return divi(mul(s.sigma, share_of(solid_share(x, s), C_CELL_VOLUME_ML * 1000)), 1000); }
// surface_store: an opaque cell's surface layer, an airy cell's solid if it
// has one, else its gas. (0: skin, 1: solid, 2: gas.)
fn surface_store(x: C, s: S) -> u32 { if (gt0(skin_capacity(x, s))) { return 0u; } if (has_solid(x)) { return 1u; } return 2u; }
fn add_surface(x: ptr<function, C>, s: S, e: I) {
    let w = surface_store(*x, s);
    if (w == 0u) { (*x).skin = add((*x).skin, e); } else if (w == 1u) { (*x).solid_energy = add((*x).solid_energy, e); } else { (*x).energy = add((*x).energy, e); }
}
fn fine_fuel(x: C, s: S) -> bool { return s.permeable && x.substance != 0u; }

// ── tables ───────────────────────────────────────────────────────────────
fn k_index(t: I) -> u32 {
    if (isneg(t)) { return 0u; }
    let k = div(t, i_(1000));
    if (k.y != 0u || k.x > MAX_K) { return MAX_K; }
    return k.x;
}
fn saturated_at(t: I) -> I {
    let k = k_index(t);
    let lo = tw(RP.sat + 2u * k);
    let hi = tw(RP.sat + 2u * min(k + 1u, MAX_K));
    // i64::MAX / 8 = 0x0fff…: "unlimited" from boiling up.
    if (!lt(hi, I(0xffffffffu, 0x0fffffffu))) { return lo; }
    let frac = mn(mx(sub(t, muli(i_(i32(k)), 1000)), I(0u, 0u)), i_(1000));
    return add(lo, narrow(wdiv(mulw(sub(hi, lo), frac), widen(i_(1000)))));
}
// saturating_mul by a positive amount (an i64 product, or i64::MAX).
fn sat_mul(a: I, b: I) -> I {
    let w = mulw(a, b);
    let s = widen(w.xy);
    if (s.x == w.x && s.y == w.y && s.z == w.z && s.w == w.w) { return w.xy; }
    return select(I(0xffffffffu, 0x7fffffffu), I(0u, 0x80000000u), wisneg(w));
}
// ⌈n / 2⌉ for 0 ≤ n < i64::MAX, by a shift: a division here would put
// its own loops inside the search's, which cost the shader compiler
// gigabytes.
fn half_up(n: I) -> I { let m = add(n, i_(1)); return I((m.x >> 1u) | (m.y << 31u), m.y >> 1u); }
// chem.rs's `largest` for the mist: the most vapour (`to_drops`) or drops
// (else) that can change phase, up to `hi`, with the gas still on its own
// side of saturation at the temperature the latent heat leaves it at.
fn mist_ok(x: C, ml: I, m: I, to_drops: bool) -> bool {
    var d = x;
    if (to_drops) { d.gas[VAP] = sub(d.gas[VAP], m); d.gas[DROPS] = add(d.gas[DROPS], m); }
    else { d.gas[VAP] = add(d.gas[VAP], m); d.gas[DROPS] = sub(d.gas[DROPS], m); }
    let sat = divi(sat_mul(saturated_at(gas_temp(d)), ml), 1000);
    if (to_drops) { return le(sat, d.gas[VAP]); }
    return le(d.gas[VAP], sat);
}
fn mist_at_rest(x: C, ml: I, hi: I, to_drops: bool) -> I {
    var lo = I(0u, 0u);
    var h = mx(hi, I(0u, 0u));
    var mid = h;
    var first = true;
    loop {
        if (!lt(lo, h)) { break; }
        if (mist_ok(x, ml, mid, to_drops)) { lo = mid; } else if (!first) { h = sub(mid, i_(1)); }
        first = false;
        mid = add(lo, half_up(sub(h, lo)));
    }
    return lo;
}
fn surface_h(sigma: I, t_gas: I, ambient: I) -> I {
    if (!gt0(sigma)) { return i_(C_SURFACE_H_PER_SIGMA); }
    let v = mx(buoyant_churn(t_gas, ambient), I(0u, 0u));
    var row = 0u;
    for (var j = 0u; j < RP.n_sigma; j++) { if (eq(tw(RP.surface_g + j * (2u + MAX_K + 1u)), sigma)) { row = RP.surface_g + j * (2u + MAX_K + 1u) + 2u; } }
    let g = I(table[row + k_index(mx(t_gas, i_(250000)))], 0u);
    let sqrt_v = isqrt(I(0u, v.x)); // ⌊√(v·2³²)⌋, v < 2³²
    let term = umulw(sqrt_v, g);    // ×2⁻⁸ below
    let t8 = W((term.x >> 8u) | (term.y << 24u), (term.y >> 8u) | (term.z << 24u), (term.z >> 8u) | (term.w << 24u), term.w >> 8u);
    var nus = wadd(W(1288490189u, 0u, 0u, 0u), t8);
    if (wult(nus, W(0u, 2u, 0u, 0u))) { nus = W(0u, 2u, 0u, 0u); }
    let hw = wadd(umulw(I(u32(C_SURFACE_H_PER_SIGMA), 0u), nus.xy), W(0u, 1u, 0u, 0u));
    return I((hw.y >> 1u) | (hw.z << 31u), (hw.z >> 1u) | (hw.w << 31u));
}
fn water_surface_h(wind: I) -> I { return add(i_(5700), divi(muli(mn(mx(wind, I(0u, 0u)), i_(5000)), 38), 10)); }
fn water_swept_ul(wind: I) -> I {
    let h_m = divi(muli(water_surface_h(wind), 1000), 1077);
    return divi(muli(muli(h_m, C_FACE_MM2), C_TICK), 1000000);
}

// ── chem.rs, line for line ───────────────────────────────────────────────
// chem.rs's transpiration: a living leaf's tissue water through its stomata.
fn transpiration(x: C, s: S, ts: I, ml: I, free: I) -> I {
    let tissue = divi(mul(solid_mass(x), s.tissue), 1000);
    if (wult(mulw(x.water, i_(1000)), mulw(tissue, i_(C_TURGID_PERMILLE)))) { return free; }
    let surface = mn(free, mx(sub(x.water, tissue), I(0u, 0u)));
    let swept_ul = narrow(wdiv(wmul_small(mulw(s.stomata, inner_surface_mm2(x, s)), i_(C_TICK)), widen(i_(1000000))));
    let air = narrow(wdiv(mulw(x.gas[VAP], i_(1000)), widen(mx(ml, i_(1)))));
    let sat_l = saturated_at(ts);
    let through = narrow(wdiv(wadd(mulw(mx(sub(sat_l, air), I(0u, 0u)), swept_ul), widen(i_(500000))), widen(i_(1000000))));
    return add(surface, mn(through, sub(free, surface)));
}
fn ignite_energy(x: C, s: S, ambient: I) -> I {
    let skin = skin_capacity(x, s);
    let water = narrow(wdiv(mulw(x.water, skin), widen(mx(solid_capacity(x, s), i_(1)))));
    return mx(add(mx(cap_t(skin, sub(i_(C_IGNITION), ambient)), I(0u, 0u)), muli(water, C_LATENT_BOIL)), i_(1));
}
// chem::boil_off_energy: ignite_energy stopped at boiling.
fn boil_off_energy(x: C, s: S, ambient: I) -> I {
    let skin = skin_capacity(x, s);
    let water = narrow(wdiv(mulw(x.water, skin), widen(mx(solid_capacity(x, s), i_(1)))));
    return mx(add(mx(cap_t(skin, sub(i_(C_BOIL), ambient)), I(0u, 0u)), muli(water, C_LATENT_BOIL)), i_(1));
}
// chem::skin_dry: the surface's heat has boiled its water off.
fn skin_dry(x: C, s: S, ambient: I) -> bool {
    let held = mx(sub(x.skin, cap_t(skin_capacity(x, s), ambient)), I(0u, 0u));
    return !lt(held, boil_off_energy(x, s, ambient));
}
fn advance_front(x: ptr<function, C>, s: S, ambient: I) {
    // chem::catch_old_front: a front with no `caught` takes the fuel it holds now.
    if ((*x).front > 0u && (*x).caught == 0u && fine_fuel(*x, s) && gt0((*x).solid[VOLATILE])) { (*x).caught = caught_share(*x, s); }
    if ((*x).front >= 65535u || !fine_fuel(*x, s) || !gt0((*x).solid[VOLATILE])) { return; }
    let share = front_held(*x, s, ambient);
    if (share <= 0) { return; }
    if ((*x).front == 0u) { (*x).caught = caught_share(*x, s); }
    // chem::advance_front: lit, as a share of what it caught with, is what
    // has burnt and the share of what is left the heat held could light.
    let had = mx(had_volatile(*x, s), i_(1));
    let left = (*x).solid[VOLATILE];
    let lit = mn(narrow(wdiv(wadd(mulw(sub(had, left), i_(65535)), mulw(left, i_(share))), widen(had))), i_(65535));
    (*x).front = max((*x).front, lit.x);
}
// chem::full_volatile: a full cell's volatile matter, µg.
fn full_volatile(s: S) -> I { return divi(mul(s.full_mass, s.comp_vol), 1000); }
// chem::caught_share: the volatile matter held, as a share of a full
// cell's out of 65535, rounded up, 1 to 65535.
fn caught_share(x: C, s: S) -> u32 {
    let full = mx(full_volatile(s), i_(1));
    let v = narrow(wdiv(wadd(mulw(x.solid[VOLATILE], i_(65535)), widen(sub(full, i_(1)))), widen(full)));
    return mx(mn(v, i_(65535)), i_(1)).x;
}
// chem::had_volatile: what it held when its front caught (what it holds
// now, with no front), µg.
fn had_volatile(x: C, s: S) -> I {
    if (x.front > 0u && x.caught > 0u) { return mx(narrow(wdiv(mulw(full_volatile(s), i_(i32(x.caught))), widen(i_(65535)))), x.solid[VOLATILE]); }
    return x.solid[VOLATILE];
}
// chem::slab_share: the thinnest share of a fine-fuel cell that can catch.
fn slab_share(s: S) -> I {
    // β·σ: σ × (10⁹ − porosity·10⁹/2³²) / 10⁹, at least 1.
    let solid_part = sub(i_(1000000000), narrow(wdiv(mulw(s.porosity, i_(1000000000)), W(0u, 1u, 0u, 0u))));
    let beta_sigma = mx(narrow(wdiv(mulw(s.sigma, solid_part), widen(i_(1000000000)))), i_(1));
    return mn(narrow(wdiv(widen(i_(65535 * 1000)), mulw(beta_sigma, i_(C_CELL_MM)))), i_(65535));
}
// chem::dry_pay: in fine fuel, the heat a µg of volatile matter takes to
// boil off the water it held as it goes, rounded up.
fn dry_pay(x: C, s: S, ts: I) -> I {
    if (!fine_fuel(x, s) || !gt0(x.water) || !gt0(x.solid[VOLATILE])) { return I(0u, 0u); }
    let per = add(i_(C_LATENT), div(add(muli(mx(ts, I(0u, 0u)), C_GAS_SH[VAP]), i_(999999)), i_(1000000)));
    let v = x.solid[VOLATILE];
    return narrow(wdiv(wadd(mulw(x.water, per), widen(sub(v, i_(1)))), widen(v)));
}
// chem::front_held: the share the surface's heat could light, -1 below the slab.
fn front_held(x: C, s: S, ambient: I) -> i32 {
    let skin = skin_capacity(x, s);
    let held = mx(sub(x.skin, cap_t(skin, ambient)), I(0u, 0u));
    let need = ignite_energy(x, s, ambient);
    let slab = slab_share(s);
    let share = mn(narrow(wdiv(mulw(held, i_(65535)), widen(need))), i_(65535));
    if (lt(share, slab)) { return -1; }
    return i32(share.x);
}
fn fresh_o2(ml: I) -> I { return divi(muli(ml, C_FRESH_O2), C_CELL_VOLUME_ML); }
fn solid_to_gas(x: ptr<function, C>, s: S, m: I, sh: I, t: I) {
    let e = cap_t(mul(m, sh), t);
    add_surface(x, s, neg_(e));
    (*x).energy = add((*x).energy, e);
}
// chem.rs's water_moves: the other store's share of the water that leaves
// (dm > 0) or joins (dm < 0) the surface (skin) or the core comes with its heat.
fn water_moves(x: ptr<function, C>, s: S, dm: I, skin: bool) {
    let cs = skin_capacity(*x, s);
    let ct = solid_capacity(*x, s);
    if (!gt0(cs) || !gt0(ct) || iszero(dm)) { return; }
    let water = muli(dm, C_WATER_SH);
    var q: I;
    if (skin) { q = mul_div(cap_t(water, solid_temperature(*x, s)), sub(ct, cs), ct); }
    else { q = mul_div(cap_t(water, surface_temperature(*x, s)), cs, ct); }
    if (skin) { (*x).solid_energy = sub((*x).solid_energy, q); (*x).skin = add((*x).skin, q); }
    else { (*x).skin = sub((*x).skin, q); (*x).solid_energy = add((*x).solid_energy, q); }
}
fn boil_from_core(x: ptr<function, C>, s: S, dm: I, t: I) {
    if (!gt0(dm)) { return; }
    water_moves(x, s, dm, false);
    let e = add(cap_t(muli(dm, C_GAS_SH[VAP]), t), muli(dm, C_LATENT));
    (*x).water = sub((*x).water, dm);
    (*x).gas[VAP] = add((*x).gas[VAP], dm);
    (*x).solid_energy = sub((*x).solid_energy, e);
    (*x).energy = add((*x).energy, e);
}
fn evaporate(x: ptr<function, C>, s: S, dm_in: I, ts: I) {
    // chem.rs's evaporate: no more than the surface's store can pay for,
    // c_v·ts (rounded up) and L₀ a µg.
    let w = surface_store(*x, s);
    var store = (*x).energy;
    if (w == 0u) { store = (*x).skin; } else if (w == 1u) { store = (*x).solid_energy; }
    // chem.rs's evaporate: each µg takes no less than its own share of the
    // store, c_w·ts, and the last of water owning its whole store takes
    // all of it (bug 35).
    let vap_pay = add(i_(C_LATENT), div(add(muli(mx(ts, I(0u, 0u)), C_GAS_SH[VAP]), i_(999999)), i_(1000000)));
    let pay = mx(vap_pay, div(add(muli(mx(ts, I(0u, 0u)), C_WATER_SH), i_(999999)), i_(1000000)));
    let all = iszero(solid_mass(*x)) && !lt(dm_in, (*x).water) && !lt(mx(store, I(0u, 0u)), mul((*x).water, vap_pay));
    var dm = mn(dm_in, div(mx(store, I(0u, 0u)), pay));
    if (all) { dm = (*x).water; }
    if (!gt0(dm)) { return; }
    water_moves(x, s, dm, true);
    var e = mx(add(cap_t(muli(dm, C_GAS_SH[VAP]), ts), muli(dm, C_LATENT)), cap_t(muli(dm, C_WATER_SH), ts));
    if (all) { e = store; }
    // The store is taken before the water leaves (bug 35, chem.rs).
    add_surface(x, s, neg_(e));
    (*x).energy = add((*x).energy, e);
    (*x).water = sub((*x).water, dm);
    (*x).gas[VAP] = add((*x).gas[VAP], dm);
}
fn condense(x: ptr<function, C>, s: S, dm: I) {
    if (!gt0(dm)) { return; }
    water_moves(x, s, neg_(dm), true);
    let e = add(cap_t(muli(dm, C_GAS_SH[VAP]), gas_temp(*x)), muli(dm, C_LATENT));
    (*x).gas[VAP] = sub((*x).gas[VAP], dm);
    (*x).water = add((*x).water, dm);
    (*x).energy = sub((*x).energy, e);
    add_surface(x, s, e);
}
// chem.rs's evaporation and dew at rest: `m` µg leaves the surface's
// water (`evap`) or the gas's vapour (else) with the vapour still on its
// own side of saturation at the surface temperature the latent heat
// leaves it at (WO31 bug 14).
fn water_rests(x: C, s: S, ml: I, m: I, t: I, mode: u32) -> bool {
    // mode 0: evaporating (or boiling) at the surface, `t` its temperature;
    // 1: dew; 2: boiling in the core, `t` its temperature.
    var d = x;
    if (mode == 0u) { evaporate(&d, s, m, t); } else if (mode == 1u) { condense(&d, s, m); } else { boil_from_core(&d, s, m, t); }
    var after = surface_temperature(d, s);
    if (mode == 2u) { after = solid_temperature(d, s); }
    let sat = divi(sat_mul(saturated_at(after), ml), 1000);
    if (mode == 1u) { return le(sat, d.gas[VAP]); }
    return le(d.gas[VAP], sat);
}
// chem.rs's `largest` over water_rests. The first try is `hi` itself, so a
// step short of equilibrium costs one test; one call site keeps the
// shader small. That try failing leaves the bracket as it was, as on the
// CPU: near saturation the test flickers with rounding, so another bracket
// can stop a few µg away.
fn water_at_rest(x: C, s: S, ml: I, hi: I, t: I, mode: u32) -> I {
    var lo = I(0u, 0u);
    var h = mx(hi, I(0u, 0u));
    var mid = h;
    var first = true;
    loop {
        if (!lt(lo, h)) { break; }
        if (water_rests(x, s, ml, mid, t, mode)) { lo = mid; } else if (!first) { h = sub(mid, i_(1)); }
        first = false;
        mid = add(lo, half_up(sub(h, lo)));
    }
    return lo;
}
fn pyrolysis_rate(x: C, s: S) -> I {
    if (!gt0(x.solid[VOLATILE])) { return I(0u, 0u); }
    let full = divi(mul(s.full_mass, s.comp_vol), 1000);
    var cap = I(0u, 0u);
    if (permeable(x, s)) {
        // chem.rs: over the residence time from what it held when it caught.
        cap = narrow(wdiv(wdiv(mulw(had_volatile(x, s), mul(mx(s.sigma, i_(1)), i_(C_TICK))), widen(i_(C_RESIDENCE))), widen(i_(1000))));
    } else {
        cap = narrow(wdiv(wdiv(wdiv(mulw(full, i_(C_CHAR_UM_PER_MIN * C_TICK)), widen(i_(60000))), widen(i_(C_CELL_MM))), widen(i_(1000))));
    }
    let kinetic = mn(of_f(rate(RP.pyro, k_index(surface_temperature(x, s))), x.solid[VOLATILE]), mx(cap, i_(1)));
    var reached = I(0u, 0u);
    if (fine_fuel(x, s) && x.front > 0u) {
        // chem.rs: the lit fuel burns over the residence time until it has burnt.
        let had = had_volatile(x, s);
        let lit = narrow(wdiv(mulw(had, i_(i32(x.front))), widen(i_(65535))));
        let unburnt = mx(sub(lit, mx(sub(had, x.solid[VOLATILE]), I(0u, 0u))), I(0u, 0u));
        reached = mn(narrow(wdiv(mulw(cap, i_(i32(x.front))), widen(i_(65535)))), unburnt);
    }
    return mn(mx(kinetic, reached), x.solid[VOLATILE]);
}
struct Holds { holds: bool, could: I, anchored: I }
fn flame_holds(x: C, s: S, pilot: bool) -> Holds {
    let tg = gas_temp(x);
    let could = mn(x.gas[FUEL], divi(muli(x.gas[O2], 1000), C_O2_PER_FUEL));
    let o2_needed = narrow(wdiv(mulw(could, i_(C_O2_PER_FUEL)), widen(i_(1000))));
    let air_cap = sub(gas_capacity(x), muli(x.gas[FUEL], C_GAS_SH[FUEL]));
    let sheet_cap = add(muli(could, C_GAS_SH[FUEL]), narrow(wdiv(mulw(air_cap, o2_needed), widen(mx(x.gas[O2], i_(1))))));
    let rise = e_over_c(muli(could, C_GAS_CHEM_FUEL), mx(sheet_cap, i_(1)));
    var anchored = tg;
    if (has_solid(x)) { anchored = mx(tg, surface_temperature(x, s)); }
    var h: Holds;
    h.holds = (!lt(anchored, i_(C_IGNITION)) || pilot) && !lt(add(tg, rise), i_(C_CRITICAL_FLAME));
    h.could = could; h.anchored = anchored;
    return h;
}

// tables::eddy_us_by_cm at `scale` mm (stored right after the D* table).
fn eddy_us(scale: u32) -> I {
    return tw(RP.dstar + 2u * (C_MAX_EDDY_CM + 1u) + 2u * min(scale / 10u, C_MAX_EDDY_CM));
}

// chem::mixing_at: the share of a flammable mix that burns per tick with
// eddies of `scale` mm (a cell's own mixing up to a cell).
fn mixing_at(scale: u32) -> I {
    if (i32(scale) <= C_CELL_MM) { return I(C_MIXING, 0u); }
    return tw(RP.mixing + 2u * min(scale / 10u, C_MAX_EDDY_CM));
}

// chem::at_front: in fine fuel the flame burns at its front; in a tuft the
// front hasn't reached, gas burns only in the share it has.
fn at_front(x: C, s: S, mixable: I) -> I {
    if (fine_fuel(x, s) && gt0(x.solid[VOLATILE]) && x.front < 65535u && lt(surface_temperature(x, s), i_(C_IGNITION))) {
        return narrow(wdiv(mulw(mixable, i_(i32(x.front))), widen(i_(65535))));
    }
    return mixable;
}

// chem.rs's per_ng: nJ a µg boiled from a store at t to bring it to 100 °C
// (the other store at t_o; see water_moves).
fn per_ng(x: C, s: S, t: I, t_o: I, skin: bool) -> I {
    let scap = skin_capacity(x, s);
    let tcap = mx(solid_capacity(x, s), i_(1));
    var s_num = tcap;
    if (gt0(scap)) { if (skin) { s_num = scap; } else { s_num = sub(tcap, scap); } }
    let cw_boil = cap_t(muli(i_(1000), C_WATER_SH), i_(C_BOIL));
    let cw_o = cap_t(muli(i_(1000), C_WATER_SH), t_o);
    return sub(sub(add(muli(i_(C_LATENT), 1000), cap_t(muli(i_(1000), C_GAS_SH[VAP]), t)), mul_div(cw_boil, s_num, tcap)), mul_div(cw_o, sub(tcap, s_num), tcap));
}
fn dry_core(x: C, s: S) -> I { var d = x; d.water = I(0u, 0u); return core_capacity(d, s); }
// chem::front_may_start.
fn front_may_start(x: C, s: S) -> bool { return x.front == 0u && !x.lit && fine_fuel(x, s) && gt0(x.solid[VOLATILE]); }
fn react_inner(x: ptr<function, C>, s: S, ambient: I, reach: u32, wind: I, touched: bool, held: bool) {
    // chem::react_inner: a flame's reach or this tick's held flame is a pilot.
    let pilot = reach > 0u || held;
    let was_lit = (*x).lit;
    (*x).lit = false;
    // chem::react_inner: a front only where fire is (bug 94).
    // chem::react_inner: a pilot starts a front only once the surface's water is boiled off.
    let surface = surface_temperature(*x, s);
    if ((pilot && skin_dry(*x, s, ambient)) || touched || was_lit || (*x).front > 0u || !lt(surface, i_(C_IGNITION)) || (gt0(gas_capacity(*x)) && !lt(gas_temp(*x), i_(C_IGNITION)))) { advance_front(x, s, ambient); }
    let ml = gas_volume_ml(*x, s);

    // Solid and gas trade heat across the solid's surface.
    if (has_solid(*x) && gt0(gas_capacity(*x))) {
        let porous_skin = !opaque(*x, s) && gt0(skin_capacity(*x, s));
        let cs = select(core_capacity(*x, s), skin_capacity(*x, s), porous_skin);
        let cg = gas_capacity(*x);
        let ts = select(solid_temperature(*x, s), surface_temperature(*x, s), porous_skin);
        let tg = gas_temp(*x);
        let h = mul(surface_h(s.sigma, tg, ambient), s.sigma);
        var g = I(0u, 0u);
        if (open_water(*x)) { g = divi(muli(water_surface_h(wind), C_FACE_MM2), 1000); }
        else { g = narrow(wdiv(mulw(h, inner_surface_mm2(*x, s)), widen(i_(1000)))); }
        var q = g_dt_tick(g, sub(tg, ts));
        let held = select((*x).solid_energy, (*x).skin, porous_skin);
        let shared_t = e_over_c(add(sub((*x).energy, latent(*x)), held), add(cs, cg));
        let limit = sub(sub((*x).energy, latent(*x)), cap_t(cg, shared_t));
        if (lt(abs_(limit), abs_(q)) || !permeable(*x, s)) { q = limit; }
        if (porous_skin) { (*x).skin = add((*x).skin, q); } else { (*x).solid_energy = add((*x).solid_energy, q); }
        (*x).energy = sub((*x).energy, q);
    }
    // An opaque cell's surface layer and core trade heat.
    if (gt0(skin_capacity(*x, s)) && gt0(core_capacity(*x, s))) {
        var g = I(0u, 0u);
        if (opaque(*x, s)) {
            // Half its thickness to its core; 6 times that in a slab up to 5 mm (bug 74).
            let share = mx(solid_share(*x, s), i_(1));
            let six = muli(ONE_F, 6);
            let times = mn(mx(sub(six, divi(muli(sub(share, I(0x0cccccccu, 0u)), 100), 3)), ONE_F), six);
            let w = wdiv(mulw(muli(s.conductivity, 2 * C_CELL_MM), times), widen(share));
            g = i_(2147483647);
            if (w.y == 0u && w.z == 0u && w.w == 0u && w.x < 0x7fffffffu) { g = I(w.x, 0u); }
        }
        else {
            let e = heating_permille(s.sigma);
            // k × σ × A × (1000 − e) / 4·10⁶, through 128 bits.
            // A thin dense solid (chem::blade_core, Cell::sigma_seen): a slab's.
            var sigma = s.sigma; var area = inner_surface_mm2(*x, s); var quarters = 1;
            if (!s.permeable && gt0(s.sigma) && lt(s.sigma, i_(40000 / C_CELL_MM))) {
                sigma = i_(40000 / C_CELL_MM); area = div(mul(area, sigma), s.sigma); quarters = 12;
            }
            let ka = mulw(mul(s.conductivity, sigma), area);
            g = narrow(wdiv(wdiv(wmul_small(ka, muli(sub(i_(1000), e), quarters)), widen(i_(4000))), widen(i_(1000))));
        }
        let tk = surface_temperature(*x, s); let tc = solid_temperature(*x, s);
        var q = g_dt_tick(g, sub(tk, tc));
        let ck = skin_capacity(*x, s); let cc = core_capacity(*x, s);
        let shared_t = e_over_c(add((*x).skin, (*x).solid_energy), add(ck, cc));
        let limit = sub((*x).skin, cap_t(ck, shared_t));
        if (lt(abs_(limit), abs_(q))) { q = limit; }
        (*x).solid_energy = add((*x).solid_energy, q);
        (*x).skin = sub((*x).skin, q);
    }
    if (!gt0(ml)) { return; }

    // Water.
    // chem.rs's three steps toward equilibrium, in its order: boiling at the
    // surface, boiling in the core, then evaporation or dew at the surface
    // as it is after them. Each step works out what it would move and the
    // one call of water_at_rest caps it: one call site keeps the shader
    // small (three inlined copies took lavapipe's compiler ~2 GB more).
    var ts = surface_temperature(*x, s);
    let skin_cap0 = skin_capacity(*x, s);
    var sat = I(0u, 0u);
    for (var step = 0u; step < 3u; step++) {
        var want = I(0u, 0u);
        var mode = 0u;
        var t = ts;
        if (step == 0u) {
        if (gt0((*x).water) && lt(i_(C_BOIL), ts) && !opaque(*x, s)) {
            var scap = skin_capacity(*x, s); if (!gt0(scap)) { scap = solid_capacity(*x, s); }
            let excess = cap_t(scap, sub(ts, i_(C_BOIL)));
            var held = (*x).water;
            if (gt0(skin_cap0)) { held = narrow(wdiv(mulw((*x).water, skin_cap0), widen(mx(solid_capacity(*x, s), i_(1))))); }
            let per = per_ng(*x, s, ts, solid_temperature(*x, s), true);
            let dm = mn(mn(narrow(wdiv(mulw(excess, i_(1000)), widen(mx(per, i_(1))))), mx(held, i_(1))), (*x).water);
            want = dm; mode = 0u; t = ts;
        }
        } else if (step == 1u) {
        let tc = solid_temperature(*x, s);
        if (gt0((*x).water) && gt0(skin_cap0) && lt(i_(C_BOIL), tc)) {
            let excess = cap_t(core_capacity(*x, s), sub(tc, i_(C_BOIL)));
            let per = per_ng(*x, s, tc, surface_temperature(*x, s), false);
            let dm = mn(narrow(wdiv(mulw(excess, i_(1000)), widen(mx(per, i_(1))))), (*x).water);
            want = dm; mode = 2u; t = tc;
        }
        } else {
            ts = surface_temperature(*x, s);
            t = ts;
            sat = divi(sat_mul(saturated_at(ts), ml), 1000);
        if (gt0((*x).water) && lt(ts, i_(C_BOIL)) && lt((*x).gas[VAP], sat) && !(s.hide && !open_water(*x))) {
            let room = sub(sat, (*x).gas[VAP]);
            let speed = mx(mn(s.sigma, i_(C_FINE_SIGMA)), i_(1));
            let skin_cap = skin_capacity(*x, s);
            var held = (*x).water;
            if (gt0(skin_cap)) { held = mx(narrow(wdiv(mulw((*x).water, skin_cap), widen(mx(solid_capacity(*x, s), i_(1))))), i_(1)); }
            var dm = I(0u, 0u);
            if (open_water(*x)) {
                let air = narrow(wdiv(mulw((*x).gas[VAP], i_(1000)), widen(ml)));
                let sat_l = saturated_at(ts);
                dm = mn(narrow(wdiv(wadd(mulw(mx(sub(sat_l, air), I(0u, 0u)), water_swept_ul(wind)), widen(i_(500000))), widen(i_(1000000)))), room);
            } else {
                dm = narrow(wdiv(mulw(room, speed), widen(i_(C_FINE_SIGMA * 4))));
                if ((*x).living && gt0(s.tissue)) { dm = transpiration(*x, s, ts, ml, dm); }
            }
            want = mn(mn(dm, held), (*x).water); mode = 0u;
        } else if (lt(ts, i_(C_BOIL)) && lt(sat, (*x).gas[VAP]) && (open_water(*x) || gt0(solid_mass(*x)))) {
            let excess = sub((*x).gas[VAP], sat);
            let speed = mx(mn(s.sigma, i_(C_FINE_SIGMA)), i_(1));
            var dm = I(0u, 0u);
            if (open_water(*x)) {
                let air = narrow(wdiv(mulw((*x).gas[VAP], i_(1000)), widen(ml)));
                let sat_l = saturated_at(ts);
                dm = narrow(wdiv(wadd(mulw(mx(sub(air, sat_l), I(0u, 0u)), water_swept_ul(wind)), widen(i_(500000))), widen(i_(1000000))));
            } else if (opaque(*x, s)) {
                // chem.rs: pore gas condenses to equilibrium in the tick (bug 36).
                dm = excess;
            } else {
                dm = narrow(wdiv(mulw(excess, speed), widen(i_(C_FINE_SIGMA * 4))));
            }
            // No more than the pores (or, for open water, the cell) have room
            // for (fv-core's Cell::water_capacity: 1 g a mL of what the solid
            // leaves free).
            let room = mx(sub(muli(sub(i_(C_CELL_VOLUME_ML), share_of(solid_share(*x, s), C_CELL_VOLUME_ML)), 1000000), (*x).water), I(0u, 0u));
            want = mn(mn(dm, excess), room); mode = 1u;
        }
        }
        // Never past equilibrium (chem.rs, WO31 bugs 14 and the flash).
        if (gt0(want)) {
            let m = water_at_rest(*x, s, ml, want, t, mode);
            if (s.hide && step < 2u && gt0(m)) { (*x).hide_marks |= 8u; }
            if (mode == 0u) { evaporate(x, s, m, t); } else if (mode == 1u) { condense(x, s, m); } else { boil_from_core(x, s, m, t); }
        }
    }
    if ((*x).substance == 0u && iszero((*x).water) && iszero(solid_mass(*x)) && !iszero((*x).solid_energy)) {
        (*x).energy = add((*x).energy, (*x).solid_energy);
        (*x).solid_energy = I(0u, 0u);
    }
    sat = divi(sat_mul(saturated_at(gas_temp(*x)), ml), 1000);
    let surface_takes = (open_water(*x) || gt0(solid_mass(*x))) && le(ts, gas_temp(*x));
    // chem::react_cell: half way to the excess, never past equilibrium.
    // The CPU's two steps can't both run in one tick: forming mist moves
    // at most half the excess, so the vapour stays above the starting
    // saturation the drops' step compares with. One call site keeps the
    // shader small.
    var mist_hi = I(0u, 0u);
    var mist_half = I(0u, 0u);
    var to_drops = false;
    if (lt(sat, (*x).gas[VAP]) && !surface_takes) {
        mist_hi = sub((*x).gas[VAP], sat);
        mist_half = divi(mist_hi, 2);
        to_drops = true;
    } else if (gt0((*x).gas[DROPS]) && lt((*x).gas[VAP], sat)) {
        // No more than the gas's sensible heat pays for.
        let pays = divi(mx(sub((*x).energy, latent(*x)), I(0u, 0u)), C_LATENT);
        mist_hi = mn((*x).gas[DROPS], pays);
        mist_half = mn(divi(sub(sat, (*x).gas[VAP]), 2), mist_hi);
    }
    if (gt0(mist_half)) {
        var dm = mist_at_rest(*x, ml, mist_half, to_drops);
        if (!to_drops) { dm = neg_(dm); }
        (*x).gas[VAP] = sub((*x).gas[VAP], dm);
        (*x).gas[DROPS] = add((*x).gas[DROPS], dm);
    }
    // chem.rs: drops among blades settle on them (DROP_FALL_UM_S).
    if (gt0((*x).gas[DROPS]) && gt0(solid_mass(*x)) && permeable(*x, s)) {
        let up = divi(inner_surface_mm2(*x, s), 4);
        let num = wmul_small(mulw(muli((*x).gas[DROPS], C_DROP_FALL_UM_S), up), i_(C_TICK));
        var dm = narrow(wdiv(num, mulw(mx(ml, i_(1)), i_(1000000000))));
        let room = mx(sub(muli(sub(i_(C_CELL_VOLUME_ML), share_of(solid_share(*x, s), C_CELL_VOLUME_ML)), 1000000), (*x).water), I(0u, 0u));
        dm = mn(mn(dm, (*x).gas[DROPS]), room);
        if (gt0(dm)) {
            water_moves(x, s, neg_(dm), true);
            let e = cap_t(muli(dm, C_GAS_SH[DROPS]), gas_temp(*x));
            (*x).gas[DROPS] = sub((*x).gas[DROPS], dm);
            (*x).water = add((*x).water, dm);
            (*x).energy = sub((*x).energy, e);
            add_surface(x, s, e);
        }
    }
    ts = surface_temperature(*x, s);
    let ks = k_index(ts);

    // Pyrolysis.
    // (Fat burns beside its cell: burn_faces.)
    if (gt0((*x).solid[VOLATILE]) && s.burn_o2 == 0) {
        // chem.rs: no more than the surface's store can pay for, c·ts
        // (rounded up) and the gas's chemical energy beyond the solid's a µg.
        let w = surface_store(*x, s);
        var store = (*x).energy;
        if (w == 0u) { store = (*x).skin; } else if (w == 1u) { store = (*x).solid_energy; }
        // Nor below the surroundings' temperature; in fine fuel the water
        // goes with it (chem::dry_pay, chem::surface_above).
        let pay = add(add(mx(sub(i_(C_GAS_CHEM_FUEL), s.volatile_chemical), I(0u, 0u)), div(add(mul(mx(ts, I(0u, 0u)), s.sh), i_(999999)), i_(1000000))), dry_pay(*x, s, ts));
        var dm = pyrolysis_rate(*x, s);
        var cap = skin_capacity(*x, s);
        if (!gt0(cap)) { if (has_solid(*x)) { cap = solid_capacity(*x, s); } else { cap = gas_capacity(*x); } }
        // While fine fuel holds water, not below boiling.
        var floor = ambient;
        if (fine_fuel(*x, s) && gt0((*x).water) && lt(floor, i_(C_BOIL))) { floor = i_(C_BOIL); }
        let above = sub(store, cap_t(cap, floor));
        if (gt0(pay)) { dm = mn(dm, div(mn(mx(store, I(0u, 0u)), mx(above, I(0u, 0u))), pay)); }
        if (gt0(dm)) {
            solid_to_gas(x, s, dm, s.sh, ts);
            (*x).solid[VOLATILE] = sub((*x).solid[VOLATILE], dm);
            (*x).gas[FUEL] = add((*x).gas[FUEL], dm);
            add_surface(x, s, neg_(sub(muli(dm, C_GAS_CHEM_FUEL), mul(dm, s.volatile_chemical))));
            if (fine_fuel(*x, s) && gt0((*x).water)) {
                let wet = narrow(wdiv(mulw(dm, (*x).water), widen(mx(add((*x).solid[VOLATILE], dm), i_(1)))));
                evaporate(x, s, wet, ts);
            }
        }
    }
    let fresh = mx(fresh_o2(ml), i_(1));

    // Char.
    if (gt0((*x).solid[CHAR]) && gt0((*x).gas[O2])) {
        let kinetic = div(mul(of_f(rate(RP.char_b, ks), (*x).solid[CHAR]), mn((*x).gas[O2], fresh)), fresh);
        var area = i_(C_FACE_MM2);
        if (permeable(*x, s)) { area = inner_surface_mm2(*x, s); }
        let o2_reach = narrow(wdiv(wdiv(mulw(area, (*x).gas[O2]), widen(mx(ml, i_(1)))), widen(i_(400))));
        let diffusion = divi(muli(o2_reach, 2 * C_O2_PER_C_DEN), C_O2_PER_C_NUM);
        let want = mn(kinetic, diffusion);
        let dm = mn(want, divi(muli((*x).gas[O2], 2 * C_O2_PER_C_DEN), C_O2_PER_C_NUM));
        if (gt0(dm)) {
            let ox = divi(muli(dm, C_O2_PER_C_NUM), 2 * C_O2_PER_C_DEN);
            solid_to_gas(x, s, dm, i_(C_CHAR_SH), ts);
            (*x).solid[CHAR] = sub((*x).solid[CHAR], dm);
            (*x).gas[O2] = sub((*x).gas[O2], ox);
            let co_energy = sub(muli(dm, C_CHAR_CHEM), muli(dm, C_CHAR_TO_CO));
            let as_fuel = mn(div(co_energy, i_(C_GAS_CHEM_FUEL)), add(dm, ox));
            (*x).gas[FUEL] = add((*x).gas[FUEL], as_fuel);
            (*x).gas[CO2] = add((*x).gas[CO2], sub(add(dm, ox), as_fuel));
            add_surface(x, s, sub(muli(dm, C_CHAR_CHEM), muli(as_fuel, C_GAS_CHEM_FUEL)));
        }
    }

    // Flame.
    var flame_heat = I(0u, 0u);
    if (gt0((*x).gas[FUEL]) && gt0((*x).gas[O2]) && permeable(*x, s)) {
        let fh = flame_holds(*x, s, pilot);
        let kinetic = of_f(rate(RP.gas_b, k_index(fh.anchored)), (*x).gas[FUEL]);
        let mixable = at_front(*x, s, of_f(mixing_at(reach), fh.could));
        let mixed = select(I(0u, 0u), mixable, fh.holds);
        let want = select(mn(kinetic, mixable), mixed, fh.holds);
        let soot_pm = i_(C_SOOT_FORMED_PERMILLE);
        let by_o2 = div(muli(divi(muli((*x).gas[O2], 1000), C_O2_PER_FUEL), 1000), mx(sub(i_(1000), soot_pm), i_(1)));
        let dm = mn(want, by_o2);
        if (gt0(dm)) {
            let soot = divi(mul(dm, soot_pm), 1000);
            let burnt = sub(dm, soot);
            let ox = mn(divi(muli(burnt, C_O2_PER_FUEL), 1000), (*x).gas[O2]);
            let products = add(burnt, ox);
            let co2 = divi(muli(products, C_CO2_SHARE), 1000);
            (*x).gas[FUEL] = sub((*x).gas[FUEL], dm);
            (*x).gas[O2] = sub((*x).gas[O2], ox);
            (*x).gas[SOOT] = add((*x).gas[SOOT], soot);
            (*x).gas[CO2] = add((*x).gas[CO2], co2);
            (*x).gas[VAP] = add((*x).gas[VAP], sub(products, co2));
            let heat_r = sub(muli(dm, C_GAS_CHEM_FUEL), muli(soot, C_GAS_CHEM_SOOT));
            let area = inner_surface_mm2(*x, s);
            let share = narrow(wdiv(mulw(I(C_FEEDBACK_MAX, 0u), area), wadd(widen(area), widen(i_(C_FEEDBACK_HALF)))));
            var to_solid = I(0u, 0u);
            if (has_solid(*x)) { to_solid = of_f(share, heat_r); }
            add_surface(x, s, to_solid);
            (*x).energy = add((*x).energy, sub(heat_r, to_solid));
            // A flame glows by its radiant share of the heat (chem's
            // RADIANT_PERMILLE); rad sends what its gas doesn't already.
            if (gt0(mixed)) {
                let light = divi(muli(heat_r, C_RADIANT_PERMILLE), 1000);
                (*x).flame = add((*x).flame, mn(light, sub(heat_r, to_solid)));
                (*x).lit = true;
                flame_heat = heat_r;
            }
        }
    }

    // Soot.
    if (gt0((*x).gas[SOOT]) && gt0((*x).gas[O2])) {
        let k = k_index(gas_temp(*x));
        // The share of the cell a flame fills burns soot at flame
        // temperature, no faster than the eddies mix; the rest at the gas's.
        let gml = mx(gas_volume_ml(*x, s), i_(1));
        let fill = mx(mn(narrow(wdiv(mulw(flame_heat, i_(1000)), mulw(i_(C_FLAME_UJ_PER_ML), gml))), i_(1000)), I(0u, 0u));
        let cool = of_f(rate(RP.soot_b, k), (*x).gas[SOOT]);
        let hot = mx(mn(of_f(rate(RP.soot_b, k_index(i_(C_FLAME_GLOW))), (*x).gas[SOOT]), of_f(mixing_at(reach), (*x).gas[SOOT])), cool);
        let rate_s = narrow(wdiv(wadd(mulw(hot, fill), mulw(cool, sub(i_(1000), fill))), widen(i_(1000))));
        let want = narrow(wdiv(mulw(rate_s, mn((*x).gas[O2], fresh)), widen(fresh)));
        let dm = mn(want, divi(muli((*x).gas[O2], C_O2_PER_C_DEN), C_O2_PER_C_NUM));
        if (gt0(dm)) {
            let ox = divi(muli(dm, C_O2_PER_C_NUM), C_O2_PER_C_DEN);
            (*x).gas[SOOT] = sub((*x).gas[SOOT], dm);
            (*x).gas[O2] = sub((*x).gas[O2], ox);
            (*x).gas[CO2] = add((*x).gas[CO2], add(dm, ox));
            (*x).energy = add((*x).energy, muli(dm, C_GAS_CHEM_SOOT));
        }
    }
    // chem::react_inner: a fine-fuel front no longer holding the heat that
    // could light it is out, reached or not, a trace of flame or not; so
    // with no fuel left. With it goes what it caught with.)
    if ((*x).front > 0u && fine_fuel(*x, s) && (!gt0((*x).solid[VOLATILE]) || front_held(*x, s, ambient) < 0)) { (*x).front = 0u; (*x).caught = 0u; }
}
// A 128-bit value times a small non-negative i64 (< 2³¹), exactly.
fn wmul_small(a: W, b: I) -> W {
    let ua = wabs(a);
    let lo = umulw(ua.xy, b);
    let hi = umulw(ua.zw, b);
    var r = wadd(lo, W(0u, 0u, hi.x, hi.y));
    return select(r, wneg(r), wisneg(a));
}

fn inert_air(x: C, s: S) -> bool {
    if (x.substance != 0u || x.lit || !iszero(solid_mass(x)) || !iszero(x.water) || !iszero(x.solid_energy)) { return false; }
    if (!iszero(x.gas[FUEL]) || !iszero(x.gas[SOOT]) || !iszero(x.gas[DROPS])) { return false; }
    let ml = gas_volume_ml(x, s);
    if (!gt0(ml)) { return false; }
    return le(x.gas[VAP], divi(sat_mul(saturated_at(gas_temp(x)), ml), 1000));
}

fn wind_over(c: u32) -> I {
    var uv = array<i32, 2>(0, 0);
    for (var a = 0u; a < 2u; a++) {
        let dn = step(c, a, false, true);
        uv[a] = (vminus(c, a, dn) + vplus(c, a)) / 2;
    }
    let sq = u32(uv[0] * uv[0] + uv[1] * uv[1]);
    return isqrt(I(sq, 0u));
}

// ── fat burning in the air beside it (chem::beside, face_burn, burn_faces) ──
// Before the reaction, each cell's side of it, from the state the reaction
// reads (it writes the solids in place, so neighbours can't read those then):
// acc word 2: fat's offer per face, or a twelfth of open air's oxygen, µg;
// word 3: 0 closed, 0xffffffff open air, else fat: its surface temperature
// (mK, 24 bits) and its substance (the top 8). The control word after the
// flow's is set if any fat is hot: cold corpses cost the reaction one look
// at it a cell. Only run while fat may be
// anywhere; the reaction is told by RP.pad0. After that word, one per slot:
// whether fat may burn there (chem::bricks_near_fat); elsewhere every cell
// is closed.
const BESIDE_AIR: u32 = 0xffffffffu;
@compute @workgroup_size(64)
fn beside_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    if (atomicLoad(&acc[ctl(CTL_FLAGS + 4u + c / 512u)]) == 0u) {
        atomicStore(&acc[6u * c + 3u], 0u);
        return;
    }
    var a = 0u; var kind = 0u;
    // Most cells are neither, and open air needs only its solids, its water
    // and its oxygen: the whole cell is read only for fat.
    let id_sub = state[sg(c, 0u)] & 0xffu;
    let s = subst(id_sub);
    if (s.burn_o2 > 0 && gt0(I(state[sg(c, 2u)], state[sg(c, 3u)]))) {
        let x = load(c);
        let ts = mn(mx(surface_temperature(x, s), I(0u, 0u)), i_(16000000));
        let w = surface_store(x, s);
        var held = x.energy;
        if (w == 0u) { held = x.skin; } else if (w == 1u) { held = x.solid_energy; }
        let pay = mx(div(add(mul(s.sh, ts), i_(999999)), i_(1000000)), i_(1));
        let offer = mn(mn(pyrolysis_rate(x, s), divi(div(mx(held, I(0u, 0u)), pay), 6)), divi(x.solid[VOLATILE], 6));
        if (gt0(offer)) { a = offer.x; kind = ts.x | (x.substance << 24u); atomicStore(&acc[ctl(CTL_FLAGS + 3u)], 1u); }
    } else {
        // (No solid and no water: open, so air can blow through it.)
        var held = 0u;
        for (var f = 2u; f < 10u; f++) { held |= state[sg(c, f)]; }
        if (held == 0u) {
            let o = gas_at(P.in_copy, c, O2);
            if (!lt(o, i_(12))) { a = divi(o, 12).x; kind = BESIDE_AIR; }
        }
    }
    atomicStore(&acc[6u * c + 2u], a);
    atomicStore(&acc[6u * c + 3u], kind);
}

fn burn_faces(c: u32, x: ptr<function, C>, own: S) {
    let kind = atomicLoad(&acc[6u * c + 3u]);
    if (kind == 0u) { return; }
    let mine = atomicLoad(&acc[6u * c + 2u]);
    let core_before = dry_core(*x, own);
    var lost = false;
    for (var f = 0u; f < 6u; f++) {
        let n = step(c, f / 2u, (f & 1u) == 1u, false);
        if (n == OUT || n == NONE) { continue; }
        let k = atomicLoad(&acc[6u * n + 3u]);
        if (k == 0u || (k == BESIDE_AIR) == (kind == BESIDE_AIR)) { continue; }
        let theirs = atomicLoad(&acc[6u * n + 2u]);
        if (kind != BESIDE_AIR) {
            let m = mn(I(mine, 0u), divi(muli(I(theirs, 0u), 1000), own.burn_o2));
            (*x).solid[VOLATILE] = sub((*x).solid[VOLATILE], m);
            add_surface(x, own, neg_(cap_t(mul(m, own.sh), I(kind & 0xffffffu, 0u))));
            lost = lost || gt0(m);
        } else {
            let s = subst(k >> 24u);
            let m = mn(I(theirs, 0u), divi(muli(I(mine, 0u), 1000), s.burn_o2));
            let used = divi(muli(m, s.burn_o2), 1000);
            let made = divi(muli(m, s.burn_co2), 1000);
            (*x).gas[O2] = sub((*x).gas[O2], used);
            (*x).gas[CO2] = add((*x).gas[CO2], made);
            (*x).gas[VAP] = add((*x).gas[VAP], sub(used, made));
            (*x).gas[FUEL] = add((*x).gas[FUEL], m);
            (*x).energy = add((*x).energy, add(cap_t(mul(m, s.sh), I(k & 0xffffffu, 0u)), sub(mul(m, s.volatile_chemical), muli(m, C_GAS_CHEM_FUEL))));
        }
    }
    if (lost) {
        let core_after = dry_core(*x, own);
        if (lt(core_after, core_before) && gt0(core_capacity(*x, own))) {
            let shed = sub(core_before, core_after);
            let moved = cap_t(shed, e_over_c((*x).solid_energy, add(core_capacity(*x, own), shed)));
            (*x).solid_energy = sub((*x).solid_energy, moved);
            add_surface(x, own, moved);
        }
    }
}

@compute @workgroup_size(64)
fn react_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    // cell.rs HELD_FLAME_BIT: this tick's held flame. `load` keeps only the
    // saved marks, so `store` below clears it, as chem::react_inner does.
    let held = (state[sg(c, 1u)] & 16u) != 0u;
    var x = load(c);
    let s = subst(x.substance);
    if (RP.pad0 != 0u && atomicLoad(&acc[ctl(CTL_FLAGS + 3u)]) != 0u) { burn_faces(c, &x, s); }
    if (!inert_air(x, s)) {
        var wind = I(0u, 0u);
        if (open_water(x)) { wind = wind_over(c); }
        let word = limits[2u * c + RP.pad1];
        let reach = word & REACH_MASK;
        let touched = (word & TOUCHES_IGNITION) != 0u && front_may_start(x, s);
        let core_before = dry_core(x, s);
        react_inner(&x, s, ambient(), reach, wind, touched, held);
        let core_after = dry_core(x, s);
        if (lt(core_after, core_before) && gt0(core_capacity(x, s))) {
            // chem::react_cell: at the core's temperature before it shrank.
            let lost = sub(core_before, core_after);
            let moved = cap_t(lost, e_over_c(x.solid_energy, add(core_capacity(x, s), lost)));
            x.solid_energy = sub(x.solid_energy, moved);
            add_surface(&x, s, moved);
        }
    }
    store(c, x);
}

// ── each cell's side (transport::side_lit), on the GPU ──────────────────────
// What diffusion's faces need of a cell, worked out from the state on the
// GPU instead of uploaded: the same integers as side_lit. The pilot flags
// (flame_reach) are bits in `aux`, as for the reaction.
// chem::flame_release with `reach` the eddy size, mm (zero: no flame reaches).
fn flame_release_gpu(x: C, s: S, reach: u32) -> I {
    if (!gt0(x.gas[FUEL]) || !gt0(x.gas[O2]) || !permeable(x, s) || !gt0(gas_volume_ml(x, s))) { return I(0u, 0u); }
    let fh = flame_holds(x, s, reach > 0u);
    if (!fh.holds) { return I(0u, 0u); }
    return muli(at_front(x, s, of_f(mixing_at(reach), fh.could)), C_GAS_CHEM_FUEL);
}

fn put_side(c: u32, v: array<I, 14>, flags: u32) {
    let o = c * SS;
    for (var j = 0u; j < 14u; j++) { sides_rw[o + 2u * j] = v[j].x; sides_rw[o + 2u * j + 1u] = v[j].y; }
    sides_rw[o + 28u] = flags;
}

// The air a cell is measured against (World::reference_cell): its
// temperature and the gas mass of a cell's volume of it, µg. A box: the
// ambient and fresh air. A generated world: the background at the cell's
// height; ground and open water at the ground's temperature, moist ground's
// air saturated at it. In `table` after the outside cell's side (pool.rs's
// `air_words`): whether the world is generated, the background's mass, the
// ground's temperature, dry and moist ground's masses, and where each slot's
// lowest cell height and each height's temperature are.
struct AirRef { t: I, mass: I }
fn air_ref(c: u32, x: C, perm: bool) -> AirRef {
    let o = P.outside + 49u;
    if (table[o] == 0u) { return AirRef(ambient(), i_(C_FRESH_TOTAL)); }
    let water = open_water(x);
    if (water || !perm) {
        let m = select(o + 4u, o + 6u, !water && gt0(x.water));
        return AirRef(I(table[o + 3u], 0u), tb(m));
    }
    let z = table[table[o + 8u] + c / 512u] + c % 512u / 64u;
    return AirRef(I(table[table[o + 9u] + z], 0u), tb(o + 1u));
}

@compute @workgroup_size(64)
fn sides_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    let x = load(c);
    let s = subst(x.substance);
    let perm = permeable(x, s);
    let air = air_ref(c, x, perm);
    let amb = air.t;
    let reach = limits[2u * c + RP.pad1] & REACH_MASK;
    let share = solid_share(x, s);
    let k = sub(add(of_f(share, s.conductivity), i_(C_AIR_COND)), of_f(share, i_(C_AIR_COND)));
    let t = gas_temp(x);
    let wet = open_water(x);
    var t_cond = solid_temperature(x, s);
    if (!wet && perm) { t_cond = t; }
    var water_g = I(0u, 0u);
    if (wet) {
        let half_um = mx(divi(x.water, 2 * C_FACE_MM2), i_(500));
        water_g = div(mul(i_(C_WATER_COND * C_FACE_MM2), i_(1000)), half_um);
    }
    let t_skin = surface_temperature(x, s);
    let gas_ml = gas_volume_ml(x, s);
    var fits = I(0xffffffffu, 0x7fffffffu);
    if (gt0(t)) { fits = narrow(wdiv(wmul_small(mulw(air.mass, gas_ml), amb), mulw(i_(C_CELL_VOLUME_ML), t))); }
    let has_vol = gt0(x.solid[VOLATILE]);
    let flaming = has_vol && ((!lt(t_skin, i_(C_IGNITION)) && !lt(t, i_(C_IGNITION))) || (x.front > 0u && x.lit && fine_fuel(x, s)));
    let flame_t = select(I(0u, 0u), i_(C_FLAME_CONTACT), flaming);
    var release = I(0u, 0u);
    if (reach > 0u && gt0(gas_ml)) { release = flame_release_gpu(x, s, reach); }
    let flame_fill = mn(narrow(wdiv(mulw(release, i_(1000)), mulw(i_(C_FLAME_UJ_PER_ML), mx(gas_ml, i_(1))))), i_(1000));
    let excess_e = mx(sub(sub(x.energy, latent(x)), cap_t(gas_capacity(x), amb)), I(0u, 0u));
    let flame_heat = select(I(0u, 0u), divi(excess_e, 6), flaming || gt0(flame_fill));
    var fuel_g = I(0u, 0u);
    if (has_vol && gt0(s.sigma)) {
        var area = i_(C_FACE_MM2);
        var h = i_(C_FLAME_ON_FACE);
        if (perm) { area = inner_surface_mm2(x, s); h = mul(surface_h(s.sigma, t, amb), s.sigma); }
        fuel_g = mul_div(h, area, i_(1000));
    }
    var reached = i_(1000);
    if (fine_fuel(x, s) && lt(t_skin, i_(C_IGNITION))) { reached = divi(muli(i_(i32(x.front)), 1000), 65535); }
    var gm = I(0u, 0u);
    for (var j = 0u; j < 7u; j++) { gm = add(gm, x.gas[j]); }
    // gas mass − fits, signed (short of it draws: transport::side_ref), or
    // 0 at 0 K (fits is i64::MAX there).
    var over = I(0u, 0u);
    if (gt0(t)) { over = sub(gm, fits); }
    let half = muli(k, 2 * C_CELL_MM);
    let cap_cond = select(core_capacity(x, s), gas_capacity(x), !wet && perm);
    put_side(c, array<I, 14>(t, t_cond, t_skin, gas_ml, half, over, flame_t, flame_heat, flame_fill, fuel_g, reached, water_g, cap_cond, skin_capacity(x, s)),
        select(0u, 1u, perm) | select(0u, 2u, wet) | (amb.x << 2u));
}

// ── flame_reach on the GPU ─────────────────────────────────────────────────
// chem::flame_reach is a flood fill: seeds hold burnable gas and can light
// it; the flame spreads to face neighbours (inside the box) holding burnable
// gas that air passes through. The set it reaches is the least fixed point
// of "lit = seed, or can and a neighbour is lit", whatever the order, so
// repeated propagation gives exactly the same set. Per cell, in `limits`
// (free before diffusion's limiters and during reaction): two words, ping-
// ponged between rounds, each bit 0 lit, bit 1 can. Each round, a 4³ tile
// propagates within itself to a standstill in workgroup memory, and flags
// (per workgroup, in `tallies`) whether anything in it changed.

// fv_core::chem::flammable: fuel gas at least the lower flammability limit
// times the thinnest flame sheet's share of the cell, and oxygen.
fn burnable(x: C, s: S) -> bool {
    let ml = gas_volume_ml(x, s);
    return gt0(ml) && gt0(x.gas[O2]) && !lt(muli(x.gas[FUEL], C_FLAMMABLE_PER_UG), muli(ml, C_FLAMMABLE_PER_ML));
}
fn lights(x: C, s: S) -> bool {
    return x.lit
        || (x.front > 0u && gt0(x.solid[VOLATILE]) && fine_fuel(x, s))
        || (gt0(gas_capacity(x)) && !lt(gas_temp(x), i_(C_IGNITION)))
        || (gt0(add(x.solid[VOLATILE], x.solid[CHAR])) && !lt(surface_temperature(x, s), i_(C_IGNITION)));
}

@compute @workgroup_size(64)
fn reach_init(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    let x = load(c);
    let s = subst(x.substance);
    // Seeds as fv_core::chem::flame_seed (any fuel gas, lit); the fill runs
    // only through gas that could hold a flame (`burnable`).
    let seed = gt0(x.gas[FUEL]) && gt0(x.gas[O2]) && lights(x, s);
    let v = select(0u, 1u, seed) | select(0u, 2u, burnable(x, s) && permeable(x, s));
    limits[2u * c] = v;
    limits[2u * c + 1u] = v;
}

var<workgroup> wlit: array<u32, 64>;
var<workgroup> wchanged: atomic<u32>;
var<workgroup> wany: atomic<u32>;

@compute @workgroup_size(64)
fn reach_round(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let w = wg.x + wg.y * P.tiles_x;
    let live = w < P.slots * 8u;
    let pin = RP.pad0 % 2u;      // the word read this round; the other is written
    var c = 0u;
    var v = 0u;
    if (live) { c = my_cell(wg, t); v = limits[2u * c + pin]; }
    if (!round_gate(t)) { return; }
    let start = v & 1u;
    wlit[t] = v & 1u;
    if (t == 0u) { atomicStore(&wany, 0u); }
    // Neighbours: inside the tile from workgroup memory, else from this
    // round's input (box edges have none).
    var nb = array<u32, 6>(NONE, NONE, NONE, NONE, NONE, NONE);
    var nt = array<i32, 6>(-1, -1, -1, -1, -1, -1);
    if (live) {
        for (var f = 0u; f < 6u; f++) {
            let axis = f / 2u; let up = (f & 1u) == 1u;
            let n = step(c, axis, up, false);
            if (n == OUT || n == NONE) { continue; }
            let tp = tile_pos(t, axis);
            if ((up && tp < 3u) || (!up && tp > 0u)) { nt[f] = select(i32(t) - i32(stride(axis)), i32(t + stride(axis)), up); }
            else { nb[f] = n; }
        }
    }
    loop {
        workgroupBarrier();
        if (t == 0u) { atomicStore(&wchanged, 0u); }
        workgroupBarrier();
        if (live && (v & 3u) == 2u) {
            var any = false;
            for (var f = 0u; f < 6u; f++) {
                if (nt[f] >= 0) { any = any || wlit[u32(nt[f])] != 0u; }
                else if (nb[f] != NONE) { any = any || (limits[2u * nb[f] + pin] & 1u) != 0u; }
            }
            if (any) { v = v | 1u; atomicStore(&wchanged, 1u); }
        }
        workgroupBarrier();
        wlit[t] = v & 1u;
        if (workgroupUniformLoad(&wchanged) == 0u) { break; }
    }
    if (live) {
        limits[2u * c + 1u - pin] = v;
        if ((v & 1u) != start) { atomicStore(&wany, 1u); }
    }
    workgroupBarrier();
    if (t == 0u && live && atomicLoad(&wany) != 0u) { atomicStore(&acc[ctl(P.steps)], 1u); }
}

// ── brick hashes (World::brick_hash), one thread per brick ──────────────────
// rng::Hasher over the brick's cells in order, from a seed of the brick's
// index in the world (not its pool slot: the map in `aux` turns one into
// the other). Written to `tallies` (two words a brick).
fn hstep(h: I, v: I) -> I { return add(mix64(xor64(h, v)), I(0x7f4a7c15u, 0x9e3779b9u)); }

@compute @workgroup_size(64)
fn brick_hash_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let b = id.x;
    if (b >= P.slots) { return; }
    let slot = table[RP.map + b];
    var h = mix64(I(b, 0u));
    for (var l = 0u; l < 512u; l++) {
        let x = load(slot * 512u + l);
        h = hstep(h, I(x.substance | (x.bonds << 8u) | ((select(0u, 1u, x.lit) | select(0u, 2u, x.living) | x.hide_marks) << 16u) | (x.front << 24u), (x.front >> 8u) | (x.caught << 8u)));
        for (var j = 0u; j < 3u; j++) { h = hstep(h, x.solid[j]); }
        h = hstep(h, x.water);
        for (var k = 0u; k < 7u; k++) { h = hstep(h, x.gas[k]); }
        h = hstep(h, x.energy);
        h = hstep(h, x.solid_energy);
        h = hstep(h, x.skin);
        h = hstep(h, x.nuclear);
    }
    h = mix64(h);
    tallies[2u * b] = h.x;
    tallies[2u * b + 1u] = h.y;
}

// ── each flame patch's eddy size (chem::flame_reach's second half) ──────────
// A joined patch of reached gas stirs with eddies of the D* of its heat
// release (forecast at a cell's mixing, then once more at that D*), never
// less than a cell, never more than the patch's narrower horizontal run
// through the cell. Patches are labelled by their lowest pool address
// (repeated min over lit neighbours, as for the reach). Each patch's release
// is an integer sum into its root by atomics (with the carry by hand), the
// same total in any order. The result, per cell, is the eddy size in mm (0:
// not reached), in the limits word the sides and the reaction read.

fn reached(c: u32) -> bool { return (limits[2u * c + RP.pad1] & 1u) != 0u; }
fn lab(c: u32, k: u32) -> u32 { return atomicLoad(&acc[6u * c + k]); }

@compute @workgroup_size(64)
fn label_init(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    let l = select(0xffffffffu, c, reached(c));
    atomicStore(&acc[6u * c], l);
    atomicStore(&acc[6u * c + 1u], l);
    atomicStore(&acc[6u * c + 2u], 0u);
    atomicStore(&acc[6u * c + 3u], 0u);
}

var<workgroup> wlab: array<u32, 64>;

@compute @workgroup_size(64)
fn label_round(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) t: u32) {
    let w = wg.x + wg.y * P.tiles_x;
    let live = w < P.slots * 8u;
    let pin = RP.pad0 % 2u;
    var c = 0u;
    var v = 0xffffffffu;
    var me_lit = false;
    if (live) { c = my_cell(wg, t); v = lab(c, pin); me_lit = reached(c); }
    if (!round_gate(t)) { return; }
    let start = v;
    wlab[t] = v;
    if (t == 0u) { atomicStore(&wany, 0u); }
    var nb = array<u32, 6>(NONE, NONE, NONE, NONE, NONE, NONE);
    var nt = array<i32, 6>(-1, -1, -1, -1, -1, -1);
    if (live) {
        for (var f = 0u; f < 6u; f++) {
            let axis = f / 2u; let up = (f & 1u) == 1u;
            let n = step(c, axis, up, false);
            if (n == OUT || n == NONE) { continue; }
            let tp = tile_pos(t, axis);
            if ((up && tp < 3u) || (!up && tp > 0u)) { nt[f] = select(i32(t) - i32(stride(axis)), i32(t + stride(axis)), up); }
            else { nb[f] = n; }
        }
    }
    loop {
        workgroupBarrier();
        if (t == 0u) { atomicStore(&wchanged, 0u); }
        workgroupBarrier();
        if (live && me_lit) {
            var m = v;
            for (var f = 0u; f < 6u; f++) {
                if (nt[f] >= 0) { m = min(m, wlab[u32(nt[f])]); }
                else if (nb[f] != NONE) { m = min(m, lab(nb[f], pin)); }
            }
            if (m < v) { v = m; atomicStore(&wchanged, 1u); }
        }
        workgroupBarrier();
        wlab[t] = v;
        if (workgroupUniformLoad(&wchanged) == 0u) { break; }
    }
    if (live) {
        atomicStore(&acc[6u * c + 1u - pin], v);
        if (v != start) { atomicStore(&wany, 1u); }
    }
    workgroupBarrier();
    if (t == 0u && live && atomicLoad(&wany) != 0u) { atomicStore(&acc[ctl(P.steps)], 1u); }
}

fn add64_at(i: u32, v: I) {
    let old = atomicAdd(&acc[i], v.x);
    let carry = select(0u, 1u, old + v.x < old);
    atomicAdd(&acc[i + 1u], v.y + carry);
}

// Pass 0: every reached cell's release at a cell's mixing into its root;
// pass 1: at the patch's first D*, where that is more than a cell.
@compute @workgroup_size(64)
fn release_sum(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u || !reached(c)) { return; }
    let root = lab(c, RP.label_final);
    var mix = u32(C_CELL_MM);
    if (P.accumulate != 0u) {
        mix = atomicLoad(&acc[6u * root + 4u]);
        if (i32(mix) <= C_CELL_MM) { return; }
    }
    let x = load(c);
    let s = subst(x.substance);
    let release = flame_release_gpu(x, s, mix);
    add64_at(6u * root + 2u, release);
    // At a cell's mixing, also the share of the cell the flame fills, per
    // mille, into the label word no longer read (for eddy_scale's thickness).
    if (P.accumulate == 0u) {
        let ml = mx(gas_volume_ml(x, s), i_(1));
        let fill = mn(narrow(wdiv(mulw(release, i_(1000)), mulw(i_(C_FLAME_UJ_PER_ML), ml))), i_(1000));
        atomicStore(&acc[6u * c + 1u - RP.label_final], fill.x);
    }
}

// D* in mm for a heat release of `release` µJ a tick (the table's partition point).
fn dstar_mm(release: I) -> u32 {
    let q = narrow(wdiv(mulw(release, i_(1000)), widen(i_(C_TICK))));
    // How many entries are ≤ q (the table rises with D*).
    var lo = 0u; var hi = C_MAX_EDDY_CM + 1u;
    while (lo < hi) {
        let mid = (lo + hi) / 2u;
        if (le(tw(RP.dstar + 2u * mid), q)) { lo = mid + 1u; } else { hi = mid; }
    }
    return (max(lo, 1u) - 1u) * 10u;
}

// At each patch's root: pass 0 sets its first D* (and clears the sum for
// pass 1), pass 1 its D*.
@compute @workgroup_size(64)
fn dstar_root(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u || !reached(c) || lab(c, RP.label_final) != c) { return; }
    let sum = I(atomicLoad(&acc[6u * c + 2u]), atomicLoad(&acc[6u * c + 3u]));
    if (P.accumulate == 0u) {
        atomicStore(&acc[6u * c + 4u], dstar_mm(sum));
        atomicStore(&acc[6u * c + 2u], 0u);
        atomicStore(&acc[6u * c + 3u], 0u);
    } else {
        let first = atomicLoad(&acc[6u * c + 4u]);
        atomicStore(&acc[6u * c + 5u], select(first, dstar_mm(sum), i32(first) > C_CELL_MM));
    }
}

// Each cell's eddy size, into the other limits word (the one the readers
// will read): the patch's D*, capped by the flame's thickness through the
// cell, the narrower horizontal way: the shares of the reached cells the
// flame fills (per mille, from release_sum), added up along the axis.
fn fill_of(c: u32) -> i32 { return i32(atomicLoad(&acc[6u * c + 1u - RP.label_final])); }

// The scale word's top bit: a solid at ignition lies against the cell.
const TOUCHES_IGNITION: u32 = 0x80000000u;
const REACH_MASK: u32 = 0x7fffffffu;
@compute @workgroup_size(64)
fn eddy_scale(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    var scale = 0u;
    if (reached(c)) {
        let d = i32(atomicLoad(&acc[6u * lab(c, RP.label_final) + 5u]));
        if (d <= C_CELL_MM) { scale = u32(C_CELL_MM); }
        else {
            var width = 0x7fffffff;
            for (var axis = 0u; axis < 2u; axis++) {
                var thick = fill_of(c);
                for (var dir = 0u; dir < 2u; dir++) {
                    var q = c;
                    loop {
                        let n = step(q, axis, dir == 1u, false);
                        if (n == OUT || n == NONE) { break; }
                        if (!reached(n) || thick * C_CELL_MM / 1000 >= d) { break; }
                        thick += fill_of(n);
                        q = n;
                    }
                }
                width = min(width, thick * C_CELL_MM / 1000);
            }
            scale = u32(max(min(d, width), C_CELL_MM));
        }
    }
    // chem::touches_ignition, beside the scale (read before the reaction
    // writes any cell; only fine fuel asks).
    let x = load(c);
    if (fine_fuel(x, subst(x.substance))) {
        for (var f = 0u; f < 6u; f++) {
            let n = step(c, f / 2u, (f & 1u) == 1u, false);
            if (n == OUT || n == NONE) { continue; }
            let y = load(n);
            if (gt0(add(add(y.solid[0], y.solid[1]), y.solid[2])) && !lt(surface_temperature(y, subst(y.substance)), i_(C_IGNITION))) { scale = scale | TOUCHES_IGNITION; break; }
        }
    }
    limits[2u * c + 1u - RP.pad1] = scale;
}

// After a fill of RP.pad0 rounds with flags from slot P.steps: the first
// round that changed nothing wrote the result into word 1 − its parity, and
// later rounds did nothing; the host reads word 1 − (rounds − 1) % 2. Copy
// across where those differ. P.accumulate: 0 the reach (limits), 1 the
// labels (acc). If no round stood still, nothing (the host sees the flag).
@compute @workgroup_size(64)
fn fill_settle(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    var r0 = RP.pad0;
    for (var i = 0u; i < RP.pad0; i++) { if (atomicLoad(&acc[ctl(P.steps + i)]) == 0u) { r0 = i; break; } }
    if (r0 == RP.pad0) { return; }
    let src = 1u - r0 % 2u;
    let dst = 1u - (RP.pad0 - 1u) % 2u;
    if (src == dst) { return; }
    if (P.accumulate == 0u) { limits[2u * c + dst] = limits[2u * c + src]; }
    else { atomicStore(&acc[6u * c + dst], atomicLoad(&acc[6u * c + src])); }
}
