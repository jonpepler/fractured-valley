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
    substance: u32, bonds: u32, front: u32, lit: bool, living: bool, marks: u32, caught: u32,
    solid: array<I, 3>, water: I, ice: I, gas: array<I, 7>,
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
// Per slot, C_SOLID_WORDS (16) fields × 512 cells: mbits (substance | bonds
// << 8 | front << 16), lit, then solid[3], water, nuclear, flame, ice as i64.
fn sg(c: u32, f: u32) -> u32 { return RP.solid_base + (c / 512u * C_SOLID_WORDS + f) * 512u + c % 512u; }

fn load(c: u32) -> C {
    var x: C;
    let mbits = state[sg(c, 0u)];
    x.substance = mbits & 0xffu; x.bonds = (mbits >> 8u) & 0xffu; x.front = mbits >> 16u;
    // The marks byte (cell.rs LIT_BIT, LIVING_BIT, then the rest together: SLIPPED_BIT, STEAMED_BIT
    // and, from bit 4 up, how much of the cell a living body fills).
    let marks = state[sg(c, 1u)];
    x.lit = (marks & 1u) != 0u; x.living = (marks & 2u) != 0u; x.marks = marks & 252u;
    // cell.rs `caught`, in the marks word's top half (pool.rs).
    x.caught = marks >> 16u;
    for (var j = 0u; j < 3u; j++) { x.solid[j] = I(state[sg(c, 2u + 2u * j)], state[sg(c, 3u + 2u * j)]); }
    x.water = I(state[sg(c, 8u)], state[sg(c, 9u)]);
    x.nuclear = I(state[sg(c, 10u)], state[sg(c, 11u)]);
    x.flame = I(state[sg(c, 12u)], state[sg(c, 13u)]);
    x.ice = I(state[sg(c, 14u)], state[sg(c, 15u)]);
    for (var k = 0u; k < 7u; k++) { x.gas[k] = gas_at(P.in_copy, c, k); }
    x.energy = heat_at(P.in_copy, c, 0u); x.solid_energy = heat_at(P.in_copy, c, 1u); x.skin = heat_at(P.in_copy, c, 2u);
    return x;
}
fn store(c: u32, x: C) {
    state[sg(c, 0u)] = x.substance | (x.bonds << 8u) | (x.front << 16u);
    state[sg(c, 1u)] = select(0u, 1u, x.lit) | select(0u, 2u, x.living) | x.marks | (x.caught << 16u);
    for (var j = 0u; j < 3u; j++) { state[sg(c, 2u + 2u * j)] = x.solid[j].x; state[sg(c, 3u + 2u * j)] = x.solid[j].y; }
    state[sg(c, 8u)] = x.water.x; state[sg(c, 9u)] = x.water.y;
    state[sg(c, 10u)] = x.nuclear.x; state[sg(c, 11u)] = x.nuclear.y;
    state[sg(c, 12u)] = x.flame.x; state[sg(c, 13u)] = x.flame.y;
    state[sg(c, 14u)] = x.ice.x; state[sg(c, 15u)] = x.ice.y;
    for (var k = 0u; k < 7u; k++) { put_gas(P.out_copy, c, k, x.gas[k]); }
    let slot = c / 512u; let l = c % 512u;
    let ob = P.out_copy * P.copy_words + P.heat_base;
    var hs = array<I, 3>(x.energy, x.solid_energy, x.skin);
    for (var f = 0u; f < 3u; f++) { let o = ob + 2u * ((slot * 3u + f) * 512u + l); state[o] = hs[f].x; state[o + 1u] = hs[f].y; }
}

// ── units ─────────────────────────────────────────────────────────────────
// (`divs`, `wdivs`: divisors below 2¹⁶.)
const_assert C_O2_PER_FUEL > 0 && C_O2_PER_FUEL < 65536 && C_GAS_CHEM_FUEL > 0 && C_GAS_CHEM_FUEL < 65536 && C_LATENT > 0 && C_LATENT < 65536;
const_assert C_CELL_VOLUME_ML > 0 && C_CELL_VOLUME_ML < 65536 && C_FINE_SIGMA > 0 && C_FINE_SIGMA * 4 < 65536 && C_FACE_MM2 > 0 && 2 * C_FACE_MM2 < 65536;
const_assert C_CELL_MM > 0 && C_CELL_MM < 65536 && C_TICK > 0 && C_TICK < 65536 && C_O2_PER_C_NUM > 0 && C_O2_PER_C_NUM < 65536 && C_O2_PER_C_DEN > 0 && 2 * C_O2_PER_C_DEN < 65536;
fn cap_t(c: I, t: I) -> I { return mul_div_1e6(c, t); }           // HeatCapacity × Temperature (or ΔT)
fn e_over_c(e: I, c: I) -> I { if (!gt0(c)) { return I(0u, 0u); } return mul_div(e, i_(1000000), c); } // Energy / HeatCapacity
fn g_dt_tick(g: I, dt: I) -> I { return heat(g, dt); }           // (Conductance × ΔT) × TICK
fn of_f(f: I, m: I) -> I { let w = mulw(m, f); return I(w.y, w.z); } // Fraction::of_mass / of_energy

// ── a cell's derived quantities (cell.rs) ─────────────────────────────────
fn solid_mass(x: C) -> I { return add(add(x.solid[0], x.solid[1]), x.solid[2]); }
fn has_solid(x: C) -> bool { return gt0(solid_mass(x)) || gt0(x.water) || gt0(x.ice); }
// Water lying in the cell, liquid or frozen (a frozen pond is still a pond).
fn open_water(x: C) -> bool { return x.substance == 0u && (gt0(x.water) || gt0(x.ice)); }
fn gas_capacity(x: C) -> I { var c = I(0u, 0u); for (var k = 0u; k < 7u; k++) { c = add(c, muli(x.gas[k], C_GAS_SH[k])); } return c; }
fn solid_capacity(x: C, s: S) -> I {
    return add(add(mul(add(x.solid[VOLATILE], x.solid[MINERAL]), s.sh), muli(x.solid[CHAR], C_CHAR_SH)), add(muli(x.water, C_WATER_SH), muli(x.ice, C_ICE_SH)));
}
fn latent(x: C) -> I { return muli(x.gas[VAP], C_LATENT); }
fn solid_share(x: C, s: S) -> I {
    if (iszero(s.full_mass)) { return I(0u, 0u); }
    let filled = sub(ONE_F, s.porosity);
    return clamp_share(wdiv(mulw(filled, mx(solid_mass(x), I(0u, 0u))), widen(s.full_mass)));
}
fn clamp_share(share: W) -> I {
    if (wisneg(share)) { return I(0u, 0u); }
    if (share.z != 0u || share.w != 0u || ult(ONE_F, share.xy)) { return ONE_F; }
    return share.xy;
}
fn share_of(f: I, v: i32) -> I { return of_f(f, i_(v)); }
// (The `_at` functions take the cell's solid share, a long division, worked
// out once by whoever needs more than one of them.)
fn gas_volume_at(x: C, share: I) -> I {
    var water_ml = I(0u, 0u);
    if (open_water(x)) { water_ml = mn(div_million(add(x.water, x.ice)), i_(C_CELL_VOLUME_ML)); }
    let open = sub(sub(i_(C_CELL_VOLUME_ML), share_of(share, C_CELL_VOLUME_ML)), water_ml);
    let filled = i32(x.marks >> 4u);
    if (filled == 0) { return open; }
    return mx(sub(open, i_(C_CELL_VOLUME_ML * filled / 16)), mn(open, i_(C_CELL_VOLUME_ML / 16)));
}
fn shut(x: C) -> bool { return (x.marks >> 4u) > 1u; } // Cell::shut
fn gas_volume_ml(x: C, s: S) -> I { return gas_volume_at(x, solid_share(x, s)); }
fn permeable_at(s: S, share: I) -> bool { return s.permeable || ult(share, I(0x0cccccccu, 0u)); } // ONE / 20 = 214 748 364
fn permeable(x: C, s: S) -> bool { return permeable_at(s, solid_share(x, s)); }
fn opaque(x: C, s: S) -> bool { return !permeable(x, s); }
fn heating_permille(sigma: I) -> I { let k = min(sigma.x, 20000u); return I(table[RP.heating + k], 0u); }
fn skin_capacity(x: C, s: S) -> I {
    // (A thin dense solid keeps its surface layer, though air passes it: bug 33.)
    var permille = i_(C_SKIN_PERMILLE);
    if (s.permeable) { permille = select(I(0u, 0u), heating_permille(s.sigma), gt0(s.sigma) && !iszero(solid_mass(x))); }
    return divs(mul(solid_capacity(x, s), permille), 1000);
}
fn core_capacity(x: C, s: S) -> I { return sub(solid_capacity(x, s), skin_capacity(x, s)); }
// The store whose temperature is a cell's surface's (`from_` 0), its core's
// (1) or its gas's (2), or the next of these where it has none.
struct Store { heat: I, cap: I }
fn store_of(x: C, s: S, from_: u32) -> Store {
    let skin = skin_capacity(x, s); let core = sub(solid_capacity(x, s), skin);
    if (from_ < 1u && gt0(skin)) { return Store(x.skin, skin); }
    if (from_ < 2u && gt0(core)) { return Store(x.solid_energy, core); }
    return Store(sub(x.energy, latent(x)), gas_capacity(x));
}
// Its temperature: 0 with none at all.
fn temp_from(x: C, s: S, from_: u32) -> I { let h = store_of(x, s, from_); return e_over_c(h.heat, h.cap); }
fn gas_temp(x: C) -> I { return e_over_c(sub(x.energy, latent(x)), gas_capacity(x)); }
fn solid_temperature(x: C, s: S) -> I { return temp_from(x, s, 1u); }
fn surface_temperature(x: C, s: S) -> I { return temp_from(x, s, 0u); }
fn inner_surface_at(s: S, share: I) -> I { return divs(mul(s.sigma, share_of(share, C_CELL_VOLUME_ML * 1000)), 1000); }
fn inner_surface_mm2(x: C, s: S) -> I { return inner_surface_at(s, solid_share(x, s)); }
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
    let k = divs(t, 1000);
    if (k.y != 0u || k.x > MAX_K) { return MAX_K; }
    return k.x;
}
fn saturated_at(t: I) -> I { return saturated_over(t, false); }
// Tables::saturated_over_ice_at with `ice`: below 0 °C, the table over ice,
// which lies right after water's.
fn saturated_over(t: I, ice: bool) -> I {
    let k = k_index(t);
    let base = RP.sat + select(0u, 2u * (MAX_K + 1u), ice && lt(t, i_(C_MELT)));
    let lo = tw(base + 2u * k);
    let hi = tw(base + 2u * min(k + 1u, MAX_K));
    // i64::MAX / 8 = 0x0fff…: "unlimited" from boiling up.
    if (!lt(hi, I(0xffffffffu, 0x0fffffffu))) { return lo; }
    let frac = mn(mx(sub(t, muli(i_(i32(k)), 1000)), I(0u, 0u)), i_(1000));
    return add(lo, narrow(wdivs(mulw(sub(hi, lo), frac), 1000)));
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
    let sat = divs(sat_mul(saturated_at(gas_temp(d)), ml), 1000);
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
fn water_surface_h(wind: I) -> I { return add(i_(5700), divs(muli(mn(mx(wind, I(0u, 0u)), i_(5000)), 38), 10)); }
fn water_swept_ul(wind: I) -> I {
    let h_m = divs(muli(water_surface_h(wind), 1000), 1077);
    return div_million(muli(muli(h_m, C_FACE_MM2), C_TICK));
}

// ── chem.rs, line for line ───────────────────────────────────────────────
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
fn full_volatile(s: S) -> I { return divs(mul(s.full_mass, s.comp_vol), 1000); }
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
    if (x.front > 0u && x.caught > 0u) { return mx(narrow(wdivs(mulw(full_volatile(s), i_(i32(x.caught))), 65535)), x.solid[VOLATILE]); }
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
    let per = add(i_(C_LATENT), div_million(add(muli(mx(ts, I(0u, 0u)), C_GAS_SH[VAP]), i_(999999))));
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
fn fresh_o2(ml: I) -> I { return divs(muli(ml, C_FRESH_O2), C_CELL_VOLUME_ML); }
fn solid_to_gas(x: ptr<function, C>, s: S, m: I, sh: I, t: I) {
    let e = cap_t(mul(m, sh), t);
    add_surface(x, s, neg_(e));
    (*x).energy = add((*x).energy, e);
}
// chem.rs's water_moves: the other store's share of the water that leaves
// (dm > 0) or joins (dm < 0) the surface (skin) or the core comes with its heat.
// (At `sh` a µg: water's specific heat, ice's, or what freezing takes away.)
fn water_moves(x: ptr<function, C>, s: S, dm: I, skin: bool, sh: i32) {
    let cs = skin_capacity(*x, s);
    let ct = solid_capacity(*x, s);
    if (!gt0(cs) || !gt0(ct) || iszero(dm)) { return; }
    // The heat the water takes across, from the core to the skin (`skin`) or back.
    let q = mul_div(cap_t(muli(dm, sh), temp_from(*x, s, select(0u, 1u, skin))), select(cs, sub(ct, cs), skin), ct);
    let up = select(neg_(q), q, skin);
    (*x).solid_energy = sub((*x).solid_energy, up); (*x).skin = add((*x).skin, up);
}
// substance.rs's ice_chemical, µJ.
fn ice_chemical(m: I) -> I { return add(muli(m, C_ICE_CHEM), div_million(muli(m, C_ICE_CHEM_MILLIONTHS))); }
// `x` with `m` µg of its water moved, as `mode` says: 0 evaporating (or
// boiling) at the surface at `t` (chem.rs's evaporate); 1 dew (condense);
// 2 boiling in the core at `t` (boil_from_core); 3 ice going from the
// surface at `t` (sublimate); 4 and 5 freezing in the surface layer and the
// core, 6 and 7 melting there (freeze). One function for them all, with
// one call of each long division: it is what most of the kernel holds.
fn water_moved(x: C, s: S, m: I, t: I, mode: u32) -> C {
    var d = x;
    var dm = m;
    var all = false;
    let ice = mode == 3u;
    let phase = mode >= 4u;
    let w = surface_store(x, s);
    var store = x.energy;
    if (w == 0u) { store = x.skin; } else if (w == 1u) { store = x.solid_energy; }
    if (mode == 0u || ice) {
        // No more than the surface's store can pay for, c_v·ts (rounded up)
        // and L₀ a µg; each µg takes no less than its own share of the store,
        // c_w·ts, and the last of water owning its whole store takes all of
        // it (bug 35). Ice gets ICE_CHEMICAL_FLOOR a µg back.
        let vap_pay = add(i_(C_LATENT), div_million(add(muli(mx(t, I(0u, 0u)), C_GAS_SH[VAP]), i_(999999))));
        var pay = mx(vap_pay, div_million(add(muli(mx(t, I(0u, 0u)), C_WATER_SH), i_(999999))));
        if (ice) { pay = mx(sub(vap_pay, i_(C_ICE_CHEM)), i_(1)); }
        all = !ice && iszero(solid_mass(x)) && iszero(x.ice) && !lt(m, x.water) && !lt(mx(store, I(0u, 0u)), mul(x.water, vap_pay));
        dm = mn(m, div(mx(store, I(0u, 0u)), pay));
        if (ice) { dm = mn(dm, x.ice); } else if (all) { dm = x.water; }
    }
    if (gt0(dm)) {
        let dew = mode == 1u;
        // What leaves the water (comes to it, below 0): as gas, or as ice.
        let out = signed(dm, dew || mode >= 6u);
        let core = mode == 2u || mode == 5u || mode == 7u;
        water_moves(&d, s, out, !core, select(select(C_WATER_SH, C_ICE_SH, ice), C_WATER_SH - C_ICE_SH, phase));
        var e = I(0u, 0u);
        if (!phase) {
            var tv = t;
            if (dew) { tv = gas_temp(d); }
            e = add(cap_t(muli(dm, C_GAS_SH[VAP]), tv), muli(dm, C_LATENT));
            if (mode == 0u) { e = mx(e, cap_t(muli(dm, C_WATER_SH), t)); }
            if (all) { e = store; }
        }
        // What the store gives: that heat, and the chemical energy of the ice
        // that comes (back from the ice that goes).
        var paid = e;
        if (ice || phase) {
            let to = select(add(x.ice, out), sub(x.ice, dm), ice);
            paid = add(e, sub(ice_chemical(to), ice_chemical(x.ice)));
            d.ice = to;
        }
        // (Taken before the water leaves, from the store that was the
        // surface's then (bug 35, chem.rs), and given to after it has come.)
        if (core) { d.solid_energy = sub(d.solid_energy, paid); }
        else if (!dew) {
            if (w == 0u) { d.skin = sub(d.skin, paid); } else if (w == 1u) { d.solid_energy = sub(d.solid_energy, paid); } else { d.energy = sub(d.energy, paid); }
        }
        if (!ice) { d.water = sub(d.water, out); }
        if (!phase) {
            d.gas[VAP] = add(d.gas[VAP], out);
            d.energy = add(d.energy, signed(e, dew));
        }
        if (dew) { add_surface(&d, s, e); }
    }
    return d;
}
// Whether moved water leaves the vapour still on its own side of saturation
// at the surface (or, boiled there, the core) temperature the latent heat
// leaves it at (WO31 bug 14; frost and ice against what ice holds in the air
// on it); frozen (melted), the store no warmer (colder) than 0 °C and never
// colder (warmer) than it was, `t` (chem::freeze_and_melt).
fn water_rests(d: C, s: S, ml: I, mode: u32, t: I) -> bool {
    let after = temp_from(d, s, select(0u, 1u, mode == 2u || mode == 5u || mode == 7u));
    if (mode >= 6u) { return le(i_(C_MELT), after) && le(after, t); }
    if (mode >= 4u) { return le(after, i_(C_MELT)) && le(t, after); }
    let sat = divs(sat_mul(saturated_over(after, mode == 1u || mode == 3u), ml), 1000);
    if (mode == 1u) { return le(sat, d.gas[VAP]); }
    return le(d.gas[VAP], sat);
}
// chem.rs's `largest` over water_rests. The first try is `hi` itself, so a
// step short of equilibrium costs one test; one call site keeps the
// shader small. That try failing leaves the bracket as it was, as on the
// CPU: near saturation the test flickers with rounding, so another bracket
// can stop a few µg away. Freezing and melting (modes 4 to 7) try
// chem::freeze_and_melt's `guess` and the µg above it first, then bisect
// the whole range as it does.
// (Gives the cell with that much moved, rather than the amount.)
fn water_at_rest(x: C, s: S, ml: I, hi: I, t: I, mode: u32, guess: I) -> C {
    var best = x;
    var lo = I(0u, 0u);
    var h = mx(hi, I(0u, 0u));
    var mid = h;
    // 0: trying `hi`, 1: the guess, 2: the µg above it, 3: bisecting.
    var tries = 0u;
    if (mode >= 4u) { mid = mn(mx(guess, I(0u, 0u)), h); tries = 1u; }
    loop {
        if (tries != 1u && !lt(lo, h)) { break; }
        let d = water_moved(x, s, mid, t, mode);
        let ok = water_rests(d, s, ml, mode, t);
        if (tries == 2u) {
            // (The guess was right, and is in `best`.)
            if (!ok) { lo = sub(mid, i_(1)); break; }
            best = x;
        } else if (ok) {
            best = d;
            if (tries == 1u) {
                if (eq(mid, h)) { lo = mid; break; }
                tries = 2u;
                mid = add(mid, i_(1));
                continue;
            }
            lo = mid;
        } else if (tries == 3u) { h = sub(mid, i_(1)); }
        tries = 3u;
        mid = add(lo, half_up(sub(h, lo)));
    }
    // chem.rs: a hide that has lost water to steam.
    if (s.hide && (mode == 0u || mode == 2u) && gt0(lo) && !lt(t, i_(C_BOIL))) { best.marks |= 8u; }
    return best;
}
fn pyrolysis_rate(x: C, s: S) -> I {
    if (!gt0(x.solid[VOLATILE])) { return I(0u, 0u); }
    let full = divs(mul(s.full_mass, s.comp_vol), 1000);
    var cap = I(0u, 0u);
    if (permeable(x, s)) {
        // chem.rs: over the residence time from what it held when it caught.
        cap = narrow(wdivs(wdiv(mulw(had_volatile(x, s), mul(mx(s.sigma, i_(1)), i_(C_TICK))), widen(i_(C_RESIDENCE))), 1000));
    } else {
        cap = narrow(wdivs(wdivs(wdivs(mulw(full, i_(C_CHAR_UM_PER_MIN * C_TICK)), 60000), C_CELL_MM), 1000));
    }
    let kinetic = mn(of_f(rate(RP.pyro, k_index(surface_temperature(x, s))), x.solid[VOLATILE]), mx(cap, i_(1)));
    var reached = I(0u, 0u);
    if (fine_fuel(x, s) && x.front > 0u) {
        // chem.rs: the lit fuel burns over the residence time until it has burnt.
        let had = had_volatile(x, s);
        let lit = narrow(wdivs(mulw(had, i_(i32(x.front))), 65535));
        let unburnt = mx(sub(lit, mx(sub(had, x.solid[VOLATILE]), I(0u, 0u))), I(0u, 0u));
        reached = mn(narrow(wdivs(mulw(cap, i_(i32(x.front))), 65535)), unburnt);
    }
    return mn(mx(kinetic, reached), x.solid[VOLATILE]);
}
struct Holds { holds: bool, could: I, anchored: I }
fn flame_holds(x: C, s: S, pilot: bool) -> Holds {
    let tg = gas_temp(x);
    let could = mn(x.gas[FUEL], divs(muli(x.gas[O2], 1000), C_O2_PER_FUEL));
    let o2_needed = narrow(wdivs(mulw(could, i_(C_O2_PER_FUEL)), 1000));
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
        return narrow(wdivs(mulw(mixable, i_(i32(x.front))), 65535));
    }
    return mixable;
}

// The core's capacity without its water and ice (chem::burn_faces,
// chem::react_cell): both are booked between the surface and the core as
// they go.
fn dry_core(x: C, s: S) -> I { var d = x; d.water = I(0u, 0u); d.ice = I(0u, 0u); return core_capacity(d, s); }
// chem::front_may_start.
fn front_may_start(x: C, s: S) -> bool { return x.front == 0u && !x.lit && fine_fuel(x, s) && gt0(x.solid[VOLATILE]); }
// chem::react_inner, in two kernels: compilers put all of a kernel in one
// piece, and one of the whole reaction is more than Chromium's software card
// gets through. First the front, the heat between solid and gas and the
// water; gives the surface's temperature before its evaporation, which the
// drops still ask for. Only where there is room for gas is there more to do.
fn react_first(x: ptr<function, C>, s: S, ambient: I, pilot: bool, wind: I, touched: bool) -> I {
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
        if (open_water(*x)) { g = divs(muli(water_surface_h(wind), C_FACE_MM2), 1000); }
        else { g = narrow(wdivs(mulw(h, inner_surface_mm2(*x, s)), 1000)); }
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
    // (No room for gas, as in a pond's full cell: only freezing and melting,
    // steps 4 and 5 below.)
    let no_gas = !gt0(ml);

    // Water.
    // chem.rs's steps toward equilibrium, in its order: boiling at the
    // surface (0), boiling in the core (1), evaporation or dew at the surface
    // as it is after them (2), ice going as vapour (3), then freezing or
    // melting in the surface layer (4) and in the core (5;
    // freeze_and_melt). Each step works out what it would move and the
    // one call of water_at_rest caps it. One call site for that and for each
    // long division keeps the shader small (three inlined copies took
    // lavapipe's compiler ~2 GB more, and Chromium's never finished).
    let skin_cap0 = skin_capacity(*x, s);
    // (The surface as evaporation finds it: what the mist below asks for.)
    var ts_then = I(0u, 0u);
    for (var step = select(0u, 4u, no_gas); step < 6u; step++) {
        let boiling = step < 2u;
        let core = step == 1u || step == 5u;
        let subl = step == 3u;
        let phase = step >= 4u;
        // The water it is about: ice, where that goes as vapour.
        let here = select((*x).water, (*x).ice, subl);
        if (step != 2u && !gt0(here) && !(phase && gt0((*x).ice))) { continue; }
        if (subl && !iszero((*x).water)) { continue; }
        let scap = skin_capacity(*x, s);
        let tcap = solid_capacity(*x, s);
        let whole = mx(tcap, i_(1));
        if (step == 4u && !gt0(scap)) { continue; }
        let open = select(open_water(*x), iszero(solid_mass(*x)), subl);
        let wet = gt0(here);
        // The boiling store's share of the solid's capacity (all of it
        // without a surface layer).
        var store = whole;
        if (gt0(scap)) { store = select(scap, sub(whole, scap), core); }
        // This step's long divisions, a·b/d, each from those before it, by
        // one call in a loop: a call for each made the kernel too much for
        // Chromium's compiler.
        var share = I(0u, 0u); // the solid's share of the cell
        var tc = I(0u, 0u);    // the core's temperature
        var ts = I(0u, 0u);    // the surface's
        var t = I(0u, 0u);     // the boiling (or freezing) store's
        var all = here;        // what there is to move, and
        var held = I(0u, 0u);  // the surface layer's part of it
        // chem.rs's per_ng: nJ a µg boiled from a store at t to bring it to
        // 100 °C (the other store at its own temperature; see water_moves).
        var per = I(0u, 0u);
        var each = I(0u, 0u);  // what the excess heat boils (freezes, melts), or the vapour in a litre
        for (var k = 0u; k < 7u; k++) {
            if ((!boiling && (k == 4u || k == 5u)) || (phase && k == 0u)) { continue; }
            var a = I(0u, 0u); var b = i_(1000000); var d = whole;
            switch (k) {
                case 0u: { a = sub(ONE_F, s.porosity); b = mx(solid_mass(*x), I(0u, 0u)); d = s.full_mass; }
                case 1u, 2u: { let h = store_of(*x, s, 2u - k); a = h.heat; d = h.cap; if (!gt0(d)) { a = I(0u, 0u); } }
                case 3u: { a = all; b = select(scap, whole, phase && core); }
                case 4u: { a = cap_t(muli(i_(1000), C_WATER_SH), i_(C_BOIL)); b = store; }
                case 5u: { a = cap_t(muli(i_(1000), C_WATER_SH), select(tc, ts, core)); b = sub(whole, store); }
                default: {
                    a = (*x).gas[VAP]; b = i_(1000); d = ml;
                    if (boiling) {
                        var cap = tcap;
                        if (core) { cap = sub(tcap, scap); } else if (gt0(scap)) { cap = scap; }
                        a = cap_t(cap, sub(t, i_(C_BOIL)));
                        d = mx(add(per, add(muli(i_(C_LATENT), 1000), cap_t(muli(i_(1000), C_GAS_SH[VAP]), t))), i_(1));
                    }
                    // chem::freeze_and_melt's `guess`: the store's heat past 0 °C over L_f.
                    if (phase) { a = cap_t(select(scap, sub(tcap, scap), core), abs_(sub(i_(C_MELT), t))); b = i_(1); d = i_(max(C_LATENT_FUSION, 1)); }
                }
            }
            if (iszero(d)) { a = d; d = i_(1); }
            let w = wdiv(mulw(a, b), widen(d));
            let q = narrow(w);
            switch (k) {
                case 0u: { share = clamp_share(w); }
                case 1u: { tc = q; }
                case 2u: { ts = q; t = select(ts, tc, core); }
                case 3u: { held = q; }
                case 4u, 5u: { per = sub(per, q); }
                default: { each = q; }
            }
            if (k == 2u && boiling && !lt(i_(C_BOIL), t)) { break; }
            if (k == 2u && phase) {
                all = I(0u, 0u);
                if (lt(t, i_(C_MELT)) && lt(i_(C_FREEZES_ABOVE), t)) { all = (*x).water; }
                else if (lt(i_(C_MELT), t)) { all = (*x).ice; }
                if (!gt0(all)) { break; }
            }
        }
        if (step == 2u) { ts_then = ts; }
        let opaque_now = !permeable_at(s, share);
        var sat_l = I(0u, 0u);
        var sat = I(0u, 0u);
        var go = false;
        var dew = false;
        if (boiling) { go = wet && lt(i_(C_BOIL), t) && select(!opaque_now, gt0(skin_cap0), core); }
        else if (phase) { go = gt0(all); }
        else if (lt(ts, i_(select(C_BOIL, C_MELT, subl)))) {
            // Against what water holds in the air on it, then, below 0 °C, ice
            // (frost; ice itself only against ice).
            for (var over = select(0u, 1u, subl); over < 2u; over++) {
                if (over == 1u && !lt(ts, i_(C_MELT))) { break; }
                sat_l = saturated_over(ts, over == 1u);
                sat = divs(sat_mul(sat_l, ml), 1000);
                go = (over == 0u || subl) && wet && lt((*x).gas[VAP], sat) && !(s.hide && !open_water(*x));
                if (go) { break; }
            }
            dew = !subl && !go && lt(sat, (*x).gas[VAP]) && (open || gt0(solid_mass(*x)));
        }
        if (!go && !dew) { continue; }
        var mode = select(select(0u, 1u, dew), 2u, core);
        if (subl) { mode = 3u; }
        if (phase) { mode = select(4u, 6u, lt(i_(C_MELT), t)) + select(0u, 1u, core); }
        var want = each;
        if (!boiling && !phase) {
            let gap = abs_(sub(sat, (*x).gas[VAP]));
            // Fine fuel's faces, faster for more of them.
            var free = narrow(wdivs(mulw(gap, mx(mn(s.sigma, i_(C_FINE_SIGMA)), i_(1))), C_FINE_SIGMA * 4));
            // chem.rs: pore gas condenses to equilibrium in the tick (bug 36).
            if (dew && opaque_now) { free = gap; }
            // chem.rs's transpiration: a living leaf's tissue water goes only
            // through its stomata.
            let tissue = divs(mul(solid_mass(*x), s.tissue), 1000);
            let held_back = !dew && !open && (*x).living && gt0(s.tissue) && !wult(mulw(here, i_(1000)), mulw(tissue, i_(C_TURGID_PERMILLE)));
            want = free;
            if (open || held_back) {
                var swept_ul = I(0u, 0u);
                if (open) { swept_ul = water_swept_ul(wind); }
                else { swept_ul = narrow(wdiv_million(wmul_small(mulw(s.stomata, inner_surface_at(s, share)), i_(C_TICK)))); }
                // (Inside a leaf the air is damp as over water, frozen or not.)
                if (subl && !open) { sat_l = saturated_at(ts); }
                let through = narrow(wdiv_million(wadd(mulw(mx(signed(sub(sat_l, each), dew), I(0u, 0u)), swept_ul), widen(i_(500000)))));
                if (open) { want = through; }
                else {
                    let surface = mn(free, mx(sub(here, tissue), I(0u, 0u)));
                    want = add(surface, mn(through, sub(free, surface)));
                }
            }
            want = mn(want, gap);
        }
        if (dew) {
            // No more than the pores (or, for open water, the cell) have room
            // for (fv-core's Cell::water_capacity: 1 g a mL of what the solid
            // leaves free), less the water and ice there.
            want = mn(want, mx(sub(sub(muli(sub(i_(C_CELL_VOLUME_ML), share_of(share, C_CELL_VOLUME_ML)), 1000000), (*x).water), (*x).ice), I(0u, 0u)));
        } else {
            // Only the water the surface layer holds can leave (freeze, melt) from it.
            if (phase) { want = mx(held, i_(1)); }
            else if (!core && gt0(scap)) { want = mn(want, mx(held, i_(1))); }
            want = mn(want, all);
        }
        // Never past equilibrium (chem.rs, WO31 bugs 14 and the flash).
        if (gt0(want)) { *x = water_at_rest(*x, s, ml, want, t, mode, each); }
    }
    return ts_then;
}

// The rest: drops, pyrolysis, char, flame and soot. `ts`: what `react_first`
// gave, `ml` the cell's room for gas before it.
fn react_second(x: ptr<function, C>, s: S, ambient: I, reach: u32, pilot: bool, ts_before: I, ml: I) {
    var ts = ts_before;
    if ((*x).substance == 0u && iszero((*x).water) && iszero((*x).ice) && iszero(solid_mass(*x)) && !iszero((*x).solid_energy)) {
        (*x).energy = add((*x).energy, (*x).solid_energy);
        (*x).solid_energy = I(0u, 0u);
    }
    let sat = divs(sat_mul(saturated_at(gas_temp(*x)), ml), 1000);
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
        mist_half = divs(mist_hi, 2);
        to_drops = true;
    } else if (gt0((*x).gas[DROPS]) && lt((*x).gas[VAP], sat)) {
        // No more than the gas's sensible heat pays for.
        let pays = divs(mx(sub((*x).energy, latent(*x)), I(0u, 0u)), C_LATENT);
        mist_hi = mn((*x).gas[DROPS], pays);
        mist_half = mn(divs(sub(sat, (*x).gas[VAP]), 2), mist_hi);
    }
    if (gt0(mist_half)) {
        var dm = mist_at_rest(*x, ml, mist_half, to_drops);
        if (!to_drops) { dm = neg_(dm); }
        (*x).gas[VAP] = sub((*x).gas[VAP], dm);
        (*x).gas[DROPS] = add((*x).gas[DROPS], dm);
    }
    // chem.rs: drops among blades settle on them (DROP_FALL_UM_S).
    // (Not on any above boiling.)
    if (gt0((*x).gas[DROPS]) && gt0(solid_mass(*x)) && permeable(*x, s) && !lt(i_(C_BOIL), surface_temperature(*x, s))) {
        let up = divs(inner_surface_mm2(*x, s), 4);
        let num = wmul_small(mulw(muli((*x).gas[DROPS], C_DROP_FALL_UM_S), up), i_(C_TICK));
        var dm = narrow(wdiv(num, mulw(mx(ml, i_(1)), i_(1000000000))));
        let room = mx(sub(sub(muli(sub(i_(C_CELL_VOLUME_ML), share_of(solid_share(*x, s), C_CELL_VOLUME_ML)), 1000000), (*x).water), (*x).ice), I(0u, 0u));
        dm = mn(mn(dm, (*x).gas[DROPS]), room);
        if (gt0(dm)) {
            water_moves(x, s, neg_(dm), true, C_WATER_SH);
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
        let pay = add(add(mx(sub(i_(C_GAS_CHEM_FUEL), s.volatile_chemical), I(0u, 0u)), div_million(add(mul(mx(ts, I(0u, 0u)), s.sh), i_(999999)))), dry_pay(*x, s, ts));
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
                *x = water_moved(*x, s, wet, ts, 0u);
            }
        }
    }
    let fresh = mx(fresh_o2(ml), i_(1));

    // Char.
    if (gt0((*x).solid[CHAR]) && gt0((*x).gas[O2])) {
        let kinetic = div(mul(of_f(rate(RP.char_b, ks), (*x).solid[CHAR]), mn((*x).gas[O2], fresh)), fresh);
        var area = i_(C_FACE_MM2);
        if (permeable(*x, s)) { area = inner_surface_mm2(*x, s); }
        let o2_reach = narrow(wdivs(wdiv(mulw(area, (*x).gas[O2]), widen(mx(ml, i_(1)))), 400));
        let diffusion = divs(muli(o2_reach, 2 * C_O2_PER_C_DEN), C_O2_PER_C_NUM);
        let want = mn(kinetic, diffusion);
        let dm = mn(want, divs(muli((*x).gas[O2], 2 * C_O2_PER_C_DEN), C_O2_PER_C_NUM));
        if (gt0(dm)) {
            let ox = divs(muli(dm, C_O2_PER_C_NUM), 2 * C_O2_PER_C_DEN);
            solid_to_gas(x, s, dm, i_(C_CHAR_SH), ts);
            (*x).solid[CHAR] = sub((*x).solid[CHAR], dm);
            (*x).gas[O2] = sub((*x).gas[O2], ox);
            let co_energy = sub(muli(dm, C_CHAR_CHEM), muli(dm, C_CHAR_TO_CO));
            let as_fuel = mn(divs(co_energy, C_GAS_CHEM_FUEL), add(dm, ox));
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
        let by_o2 = div(muli(divs(muli((*x).gas[O2], 1000), C_O2_PER_FUEL), 1000), mx(sub(i_(1000), soot_pm), i_(1)));
        let dm = mn(want, by_o2);
        if (gt0(dm)) {
            let soot = divs(mul(dm, soot_pm), 1000);
            let burnt = sub(dm, soot);
            let ox = mn(divs(muli(burnt, C_O2_PER_FUEL), 1000), (*x).gas[O2]);
            let products = add(burnt, ox);
            let co2 = divs(muli(products, C_CO2_SHARE), 1000);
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
                let light = divs(muli(heat_r, C_RADIANT_PERMILLE), 1000);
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
        let rate_s = narrow(wdivs(wadd(mulw(hot, fill), mulw(cool, sub(i_(1000), fill))), 1000));
        let want = narrow(wdiv(mulw(rate_s, mn((*x).gas[O2], fresh)), widen(fresh)));
        let dm = mn(want, divs(muli((*x).gas[O2], C_O2_PER_C_DEN), C_O2_PER_C_NUM));
        if (gt0(dm)) {
            let ox = divs(muli(dm, C_O2_PER_C_NUM), C_O2_PER_C_DEN);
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
    if (x.substance != 0u || x.lit || !iszero(solid_mass(x)) || !iszero(x.water) || !iszero(x.ice) || !iszero(x.solid_energy)) { return false; }
    if (!iszero(x.gas[FUEL]) || !iszero(x.gas[SOOT]) || !iszero(x.gas[DROPS])) { return false; }
    let ml = gas_volume_ml(x, s);
    if (!gt0(ml)) { return false; }
    return le(x.gas[VAP], divs(sat_mul(saturated_at(gas_temp(x)), ml), 1000));
}

fn wind_over(c: u32) -> I {
    var uv = array<i32, 2>(0, 0);
    for (var a = 0u; a < 2u; a++) {
        let dn = step(c, a, false, true);
        uv[a] = (vminus(c, a, dn) + vplus(c, a)) / 2;
    }
    // (In 64 bits: 32 end at 46 m/s.)
    return isqrt(add(muli(i_(uv[0]), uv[0]), muli(i_(uv[1]), uv[1])));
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
// is closed. (Its second bit: a coarse brick's, which the reaction leaves.)
const BESIDE_AIR: u32 = 0xffffffffu;
@compute @workgroup_size(64)
fn beside_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    if ((atomicLoad(&acc[ctl(CTL_FLAGS + 4u + c / 512u)]) & 1u) == 0u) {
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
        let pay = mx(div_million(add(mul(s.sh, ts), i_(999999))), i_(1));
        let offer = mn(mn(pyrolysis_rate(x, s), divs(div(mx(held, I(0u, 0u)), pay), 6)), divs(x.solid[VOLATILE], 6));
        if (gt0(offer)) { a = offer.x; kind = ts.x | (x.substance << 24u); atomicStore(&acc[ctl(CTL_FLAGS + 3u)], 1u); }
    } else {
        // (No solid, water or ice: open, so air can blow through it.)
        var held = state[sg(c, 14u)] | state[sg(c, 15u)];
        for (var f = 2u; f < 10u; f++) { held |= state[sg(c, f)]; }
        if (held == 0u) {
            let o = gas_at(P.in_copy, c, O2);
            if (!lt(o, i_(12))) { a = divs(o, 12).x; kind = BESIDE_AIR; }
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
            let used = divs(muli(m, s.burn_o2), 1000);
            let made = divs(muli(m, s.burn_co2), 1000);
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

// RP.pad0: 1 if fat may burn anywhere, 2 if some slots are coarse bricks'.
// P.steps: with more than one, the rounds each fill of the flames' reach had
// just before: if either had not come to a standstill in them, nothing is
// written (the solids are written in place), and the host sees the flags.
@compute @workgroup_size(64)
fn react_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    if (P.steps > 1u && (atomicLoad(&acc[ctl(P.steps - 1u)]) | atomicLoad(&acc[ctl(2u * P.steps - 1u)])) != 0u) { return; }
    // cell.rs HELD_FLAME_BIT: this tick's held flame. `load` keeps only the
    // saved marks, so `store` below clears it, as chem::react_inner does.
    let held = (state[sg(c, 1u)] & 256u) != 0u;
    var x = load(c);
    if ((RP.pad0 & 2u) != 0u && (atomicLoad(&acc[ctl(CTL_FLAGS + 4u + c / 512u)]) & 2u) != 0u) {
        // (With the mark `load` drops: the reaction doesn't clear it there.)
        let marks = state[sg(c, 1u)];
        store(c, x);
        state[sg(c, 1u)] = marks;
        atomicStore(&acc[6u * c], 0u);
        return;
    }
    let s = subst(x.substance);
    if ((RP.pad0 & 1u) != 0u && atomicLoad(&acc[ctl(CTL_FLAGS + 3u)]) != 0u) { burn_faces(c, &x, s); }
    var more = 0u;
    if (!inert_air(x, s)) {
        var wind = I(0u, 0u);
        if (open_water(x)) { wind = wind_over(c); }
        let word = limits[2u * c + RP.pad1];
        let touched = (word & TOUCHES_IGNITION) != 0u && front_may_start(x, s);
        // chem::react_inner: a flame's reach or this tick's held flame is a pilot.
        let pilot = (word & REACH_MASK) > 0u || held;
        let ambient = air_ref(c, x, permeable(x, s)).t;
        // (Its room for gas as the reaction meets it, at most 1000 mL.)
        let ml = mx(gas_volume_ml(x, s), I(0u, 0u));
        more = 1u | select(0u, 2u, pilot) | (ml.x << 8u);
        atomicStore(&acc[6u * c + 1u], ambient.x);
        let ts = react_first(&x, s, ambient, pilot, wind, touched);
        atomicStore(&acc[6u * c + 4u], ts.x);
        atomicStore(&acc[6u * c + 5u], ts.y);
    }
    // Vapour past a compact cell's 32 bits may still turn into drops in the
    // second half: what is over goes there (the whole of it is at most 100 kg,
    // so 5 bits of it).
    if (more != 0u && P.compact != 0u && x.gas[VAP].y < 16384u) {
        more |= x.gas[VAP].y << 18u;
        x.gas[VAP].y = 0u;
    }
    atomicStore(&acc[6u * c], more);
    store(c, x);
}

// The reaction's second half, from what the first left (`P.in_copy`, the
// solids in place) and into it. Each cell's word 0 in `acc` says whether
// there is more to do (1), under a pilot (2), from
// bit 8 on its room for gas then, mL, and from bit 18 on the vapour a compact
// cell has no bits for; word 1 the air's temperature it is measured against
// (that and the room from before its water moved); words 4 and 5 hold
// `react_first`'s temperature. (Words 2 and 3, `beside_main`'s, the first
// half still reads.)
const_assert C_CELL_VOLUME_ML < 1024;
@compute @workgroup_size(64)
fn react_second_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cell_of(id);
    if (c >= P.slots * 512u) { return; }
    if (P.steps > 1u && (atomicLoad(&acc[ctl(P.steps - 1u)]) | atomicLoad(&acc[ctl(2u * P.steps - 1u)])) != 0u) { return; }
    let more = atomicLoad(&acc[6u * c]);
    if (more == 0u) { return; }
    var x = load(c);
    x.gas[VAP].y |= more >> 18u;
    let s = subst(x.substance);
    // (Only fire takes from the dry core: it is as the first half met it.)
    let core_before = dry_core(x, s);
    let ml = I((more >> 8u) & 1023u, 0u);
    if (gt0(ml)) {
        let ts = I(atomicLoad(&acc[6u * c + 4u]), atomicLoad(&acc[6u * c + 5u]));
        react_second(&x, s, I(atomicLoad(&acc[6u * c + 1u]), 0u), limits[2u * c + RP.pad1] & REACH_MASK, (more & 2u) != 0u, ts, ml);
    }
    let core_after = dry_core(x, s);
    if (lt(core_after, core_before) && gt0(core_capacity(x, s))) {
        // chem::react_cell: at the core's temperature before it shrank.
        let lost = sub(core_before, core_after);
        let moved = cap_t(lost, e_over_c(x.solid_energy, add(core_capacity(x, s), lost)));
        x.solid_energy = sub(x.solid_energy, moved);
        add_surface(&x, s, moved);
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
        let m = select(o + 4u, o + 6u, !water && (gt0(x.water) || gt0(x.ice)));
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
        // Its depth with its ice; a frozen layer conducts as the two mixed by mass.
        let all = add(x.water, x.ice);
        let half_um = mx(divs(all, 2 * C_FACE_MM2), i_(500));
        let k = div(add(muli(x.water, C_WATER_COND), muli(x.ice, C_ICE_COND)), mx(all, i_(1)));
        water_g = div(mul(muli(k, C_FACE_MM2), i_(1000)), half_um);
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
    let flame_heat = select(I(0u, 0u), divs(excess_e, 6), flaming || gt0(flame_fill));
    var fuel_g = I(0u, 0u);
    if (has_vol && gt0(s.sigma)) {
        var area = i_(C_FACE_MM2);
        var h = i_(C_FLAME_ON_FACE);
        if (perm) { area = inner_surface_mm2(x, s); h = mul(surface_h(s.sigma, t, amb), s.sigma); }
        fuel_g = mul_div(h, area, i_(1000));
    }
    var reached = i_(1000);
    if (fine_fuel(x, s) && lt(t_skin, i_(C_IGNITION))) { reached = divs(muli(i_(i32(x.front)), 1000), 65535); }
    var gm = I(0u, 0u);
    for (var j = 0u; j < 7u; j++) { gm = add(gm, x.gas[j]); }
    // gas mass − fits, signed (short of it draws: transport::side_ref), or
    // 0 at 0 K (fits is i64::MAX there).
    var over = I(0u, 0u);
    if (gt0(t)) { over = sub(gm, fits); }
    let half = muli(k, 2 * C_CELL_MM);
    let cap_cond = select(core_capacity(x, s), gas_capacity(x), !wet && perm);
    put_side(c, array<I, 14>(t, t_cond, t_skin, gas_ml, half, over, flame_t, flame_heat, flame_fill, fuel_g, reached, water_g, cap_cond, skin_capacity(x, s)),
        select(0u, 1u, perm) | select(0u, 2u, wet) | select(0u, 4u, shut(x)) | (amb.x << 3u));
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
        h = hstep(h, I(x.substance | (x.bonds << 8u) | ((select(0u, 1u, x.lit) | select(0u, 2u, x.living) | x.marks) << 16u) | (x.front << 24u), (x.front >> 8u) | (x.caught << 8u)));
        for (var j = 0u; j < 3u; j++) { h = hstep(h, x.solid[j]); }
        h = hstep(h, x.water);
        // (rng.rs's Hasher::cell: ice only where there is some.)
        if (!iszero(x.ice)) { h = hstep(h, I(x.ice.x, x.ice.y ^ 0x1ce00000u)); }
        for (var k = 0u; k < 7u; k++) { h = hstep(h, x.gas[k]); }
        h = hstep(h, x.energy);
        h = hstep(h, x.solid_energy);
        h = hstep(h, x.skin);
        h = hstep(h, x.nuclear);
    }
    h = mix64(h);
    limits[tally(2u * b)] = h.x;
    limits[tally(2u * b + 1u)] = h.y;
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
    let q = narrow(wdivs(mulw(release, i_(1000)), C_TICK));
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
