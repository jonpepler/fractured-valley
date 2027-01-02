//! Moving heat and gas between neighbouring cells.
//!
//! Everything here is a *flux across a face*: an amount that leaves one cell
//! and enters the other. Each flux is a pure function of the two cells'
//! previous state, evaluated by both cells with the lower cell first, so
//! both get exactly the same number with opposite signs. However the work is
//! split (threads, peers), what leaves one cell is exactly what the other
//! receives. Across the box's edge, the cell outside is the surroundings, and
//! what crosses is written into the edge brick's tally.
//!
//! Three kinds of transfer:
//! - **conduction**: heat flows down a temperature difference, through each
//!   cell's own conductivity; where solid meets air, through a surface film;
//! - **mixing**: gas spreads between cells (gently in still air, faster in
//!   moving, turbulent air), carrying its heat with it;
//! - **pressure**: a cell holding more gas than fits at its temperature
//!   (hot air, or gas just given off by burning wood) pushes the excess out;
//! - **flame contact**: flames lean and flicker sideways and touch the fuel
//!   beside them (Finney et al. 2015: fine fuel ignites by this contact, not
//!   by radiation, which convective cooling defeats). A cell can't
//!   hold the flame's shape, so its hot gas heats the neighbour's fuel
//!   across the face for the share of the time a flame leans that way.
//!   A dense face (a log's) is touched by any flame burning in the gas
//!   beside it, over the share of the face that flame fills (its heat
//!   release against a flame's ~1.2 MW/m³);
//! - **carrying** (in [`advect`]): moving air takes a share of its contents
//!   across each face it flows through.

use crate::cell::Cell;
use crate::substance::*;
use crate::units::*;
use crate::world::{Neighbour, Tally, World, B, BRICK_CELLS, TICK};
use core::mem::MaybeUninit;

/// Everything a face needs to know about one side, worked out once per cell.
#[derive(Copy, Clone, Debug, Default)]
pub struct Side {
    /// The gas's temperature: what gas leaving this cell carries.
    pub t: Temperature,
    /// The temperature heat is conducted from: the solid of an opaque cell,
    /// the gas of an airy one.
    pub t_cond: Temperature,
    /// An opaque cell's surface temperature (what the air film touches).
    pub t_skin: Temperature,
    pub gas_ml: i64,
    pub permeable: bool,
    /// A body stands in it ([`Cell::shut`]): nothing is carried through.
    pub shut: bool,
    /// Conductance of half the cell (centre to face).
    pub half: Conductance,
    /// Gas beyond what fits at this temperature (pushed out).
    pub excess: Mass,
    /// The surroundings' temperature (the same for every cell).
    pub ambient: Temperature,
    /// Temperature of this cell's flame gas if it is burning with a flame
    /// (its fuel is past ignition and its gas is hot), else zero.
    pub flame_t: Temperature,
    /// The most this cell's flame gas can give through one face this tick.
    pub flame_heat: Energy,
    /// Share of this cell's gas the flame burning in it fills, per mille:
    /// what it will release this tick against a flame's own heat release
    /// per volume (zero where no flame holds). A dense face bounding the
    /// cell is wetted by flame over that share of its area.
    pub flame_fill: i64,
    /// Conductance from gas to this cell's fuel surface (h·A), µW/K, if it
    /// has fuel that can catch; zero otherwise.
    pub fuel_g: i64,
    /// Share of this cell's fuel the flame front has reached, per mille
    /// (1 000 for a cell burning throughout): its flame leans over only
    /// that share of a face.
    pub reached: i64,
    /// Open water lies here: heat conducted across its faces is the water's.
    pub wet: bool,
    /// Conductance from the middle of open water down to what it lies on
    /// (half its depth of water), µW/K; zero without open water.
    pub water_g: i64,
    /// Heat capacity of the store conduction draws on and feeds (see
    /// `apply`): the gas of an airy cell, the solid's core otherwise, nJ/K.
    pub cap_cond: i64,
    /// Heat capacity of an opaque cell's surface layer (what the air film
    /// touches), nJ/K.
    pub cap_skin: i64,
}

/// Share of the time a flame leans over the fuel beside it (flame fingers
/// flicker at a few hertz and touch the fuel ahead intermittently: Finney
/// et al. 2015).
/// Experiments can set it at build time: `FV_FLAME_LEAN_PERMILLE=300`.
pub const FLAME_LEAN_PERMILLE: i64 = parse_permille(option_env!("FV_FLAME_LEAN_PERMILLE"), 500);

/// A build-time number, or the default when it's unset.
const fn parse_permille(v: Option<&str>, default: i64) -> i64 {
    let Some(v) = v else { return default };
    let b = v.as_bytes();
    let (mut i, mut n) = (0, 0i64);
    while i < b.len() {
        assert!(b[i] >= b'0' && b[i] <= b'9', "FV_FLAME_LEAN_PERMILLE must be a whole number");
        n = n * 10 + (b[i] - b'0') as i64;
        i += 1;
    }
    assert!(n <= 1_000, "FV_FLAME_LEAN_PERMILLE is out of 1000");
    n
}
/// Mean temperature of a flame's continuous region (McCaffrey 1979).
pub const FLAME_CONTACT: Temperature = Temperature(1_173_000);
/// A solid face inside a flame takes ~50–150 kW/m² (its convection plus the
/// thick flame's radiation; e.g. crib and wall-fire measurements, Babrauskas,
/// Ignition Handbook): about 80 W/(m²·K) at flame temperature, mW/(m²·K).
pub const FLAME_ON_FACE: i64 = 80_000;
/// That over one face, µW/K: the most a flame beside a cell can hand the
/// fuel across the face between them (its flux into a surface in flame
/// times the face's area, not into every blade of a 10 cm tuft at once).
pub const FLAME_FACE_G: i64 = FLAME_ON_FACE * FACE_MM2 / 1_000;
/// Heat a turbulent flame releases per volume of flame: about 1.2 MW/m³,
/// whatever the fuel or the fire's size (Orloff & De Ris, from pool fires,
/// as cited with a recalibration to 1.5 ± 0.2 MW/m³ in Fire Technology
/// 2022, doi 10.1007/s10694-022-01341-z), µJ per mL per tick:
/// 1 200 µW/mL × the tick.
pub const FLAME_UJ_PER_ML: i64 = 1_200 * TICK.0 / 1_000;

/// A buoyant plume's entrainment coefficient: air is drawn in sideways at
/// α times its rising speed (Morton, Taylor & Turner 1956: α ≈ 0.09–0.12
/// for round plumes), per mille.
pub const ENTRAINMENT_PERMILLE: i64 = 100;

/// Thermal conductivity of liquid water, mW/(m·K) (0.59 W/(m·K) at 20 °C:
/// e.g. Incropera, Fundamentals of Heat and Mass Transfer, table A.6).
pub const WATER_CONDUCTIVITY: i64 = 590;
/// Ice's, mW/(m·K) (2.24 W/(m·K): Essery 2015, Geosci. Model Dev. 8, 3867,
/// table 1); a part-frozen puddle's layer mixes the two by mass.
pub const ICE_CONDUCTIVITY: i64 = 2_240;
/// Thermal conductivity of still air, mW/(m·K).
pub const AIR_CONDUCTIVITY: i64 = 26;
/// Film coefficient where a solid surface meets air: ~15 W/(m²·K) over one
/// face (W/(m²·K) × mm² = µW/K).
pub const FILM: Conductance = Conductance(15 * FACE_MM2);
/// Exchange of gas across a face per tick in still air, in µL: eddies of a
/// few mm/s, effective diffusivity D ~1×10⁻³ m²/s, so D·A/L·dt, which grows
/// with the cell's edge (5 mL at 10 cm).
pub const STILL_MIX_UL: i64 = 50 * CELL_MM;
/// Extra exchange per mm/s of air speed at the face, in nL: turbulent eddies
/// carry ≈ 10 % of the flow through the face's area (50 µL at 10 cm).
pub const TURBULENT_MIX_NL_PER_MM_S: i64 = 50_000 * FACE_MM2 / 10_000;
/// Mixed volumes are counted in thousandths of a cell (1 mL at 10 cm).
pub const MIX_QUANTUM_UL: i64 = CELL_VOLUME_ML;
/// Gas seeps through non-permeable porous solids this many times slower.
pub const SEEP_DIVISOR: i64 = 20;

pub fn side(c: &Cell, subs: &[Substance], ambient: Temperature) -> Side { side_lit(c, subs, ambient, 0) }

/// A cell's side, given whether a flame reaches its gas this tick
/// and the size of the eddies it stirs with, mm (zero: none;
/// [`crate::chem::flame_reach`]).
pub fn side_lit(c: &Cell, subs: &[Substance], ambient: Temperature, reach: u32) -> Side {
    side_ref(c, subs, ambient, FRESH_AIR.iter().map(|m| m.0).sum(), reach)
}

/// [`side_lit`] against reference air of temperature `ambient` holding
/// `fresh` µg in a cell's volume ([`World::reference`]).
pub fn side_ref(c: &Cell, subs: &[Substance], ambient: Temperature, fresh: i64, reach: u32) -> Side {
    let s = &subs[c.substance as usize];
    let share = c.solid_share(subs);
    let k = share.of(s.conductivity) + AIR_CONDUCTIVITY - share.of(AIR_CONDUCTIVITY);
    let t = c.gas_temperature();
    let wet = c.open_water();
    let t_cond = if wet { c.solid_temperature(subs) } else if c.permeable(subs) { t } else { c.solid_temperature(subs) };
    // k × face / (depth / 2): mW/(m·K) × mm² / µm is 10³ µW/K. Depth in µm
    // is the water's µg over the face's mm² (1 mm over 1 mm² is 1 mg).
    let water_g = if wet {
        let all = c.water.0 + c.ice.0;
        let half_um = (all / (2 * FACE_MM2)).max(500);
        let k = div_i128(WATER_CONDUCTIVITY as i128 * c.water.0 as i128 + ICE_CONDUCTIVITY as i128 * c.ice.0 as i128, all.max(1) as i128);
        div_i128(k * FACE_MM2 as i128 * 1_000, half_um as i128) as i64
    } else { 0 };
    let t_skin = c.surface_temperature(subs);
    let gas_ml = c.gas_volume_ml(subs);
    // What fits at this temperature (ideal gas at constant pressure).
    let fits = if t.0 > 0 { div_i128(fresh as i128 * gas_ml as i128 * ambient.0 as i128, CELL_VOLUME_ML as i128 * t.0 as i128) as i64 } else { i64::MAX };
    let volatile = c.solid[crate::cell::VOLATILE].0 > 0;
    // Burning with a flame: hot fuel in hot gas, or a front working through
    // fine fuel with a flame over it.
    let flaming = volatile && ((t_skin >= crate::chem::IGNITION && t >= crate::chem::IGNITION) || (c.front > 0 && c.lit && crate::chem::fine_fuel(c, subs)));
    // What touches the fuel is the flame itself, not the cell's average gas:
    // the continuous flame region averages ~900 °C (McCaffrey 1979).
    let flame_t = if flaming { FLAME_CONTACT } else { Temperature(0) };
    // A flame in the open gas between fuel (the shafts of a crib, the air
    // over a bed) fills part of its cell: the part its heat release needs
    // at a flame's heat per volume.
    let release = if reach > 0 && gas_ml > 0 { crate::chem::flame_release(c, subs, reach).0 } else { 0 };
    let flame_fill = (release as i128 * 1_000 / (FLAME_UJ_PER_ML as i128 * gas_ml.max(1) as i128)).min(1_000) as i64;
    // What a flame can give the faces around it: its gas's heat above the
    // surroundings, a sixth through each face. Not the heat it is forecast
    // to release this tick: that forecast is made before the gas mixes and
    // moves, and drawing on a release that then fell short drove a grass
    // cell's gas below absolute zero (valley scene, beside soil).
    let excess = ((c.energy - c.latent()).0 - (c.gas_capacity() * ambient).0).max(0);
    let flame_heat = if flaming || flame_fill > 0 { Energy(excess / 6) } else { Energy::ZERO };
    let sigma = s.surface_per_volume;
    let fuel_g = if volatile && sigma > 0 {
        let area = if c.permeable(subs) { c.inner_surface_mm2(subs) } else { FACE_MM2 };
        // h [mW/(m²·K)] × A [mm²] = 10⁻⁹ W/K = 10⁻³ µW/K
        let h = if c.permeable(subs) { crate::chem::surface_h(sigma, t, ambient) * sigma } else { FLAME_ON_FACE };
        mul_div(h, area, 1_000) as i64
    } else { 0 };
    Side {
        flame_t, flame_heat, flame_fill, fuel_g, wet, water_g,
        reached: if crate::chem::fine_fuel(c, subs) && t_skin < crate::chem::IGNITION { c.front as i64 * 1_000 / crate::cell::FRONT_FULL as i64 } else { 1_000 },
        t, t_cond, t_skin, gas_ml, permeable: c.permeable(subs), shut: c.shut(),
        // k × face / half an edge = k·L²/(L/2) = 2·k·L: k [mW/(m·K)] × L [mm]
        // is µW/K (200·k at 10 cm).
        half: Conductance(k * 2 * CELL_MM),
        // Signed: a cell short of what fits draws as one over it pushes. (Only
        // the excess pushing, never the shortfall drawing, was a valve: gas
        // churned in a warm closed room went out through its walls' pores
        // and never came back, 89 g to 4 g in 30 s: WO31 bug 30.)
        excess: Mass(if t.0 > 0 { c.gas_mass().0 - fits } else { 0 }),
        ambient,
        cap_cond: if !wet && c.permeable(subs) { c.gas_capacity().0 } else { c.core_capacity(subs).0 },
        cap_skin: c.skin_capacity(subs).0,
    }
}

/// The surroundings' temperature, which every side carries.
#[inline]
fn ambient_of(a: &Side, _b: &Side) -> Temperature { a.ambient }

/// Speed of the eddies hot gas makes, mm/s: √(g·l·ΔT/T) with l one cell's edge
/// (the largest eddy a cell holds).
#[inline]
pub fn buoyant_churn(t: Temperature, ambient: Temperature) -> i64 {
    let dt = (t.0 - ambient.0).max(0) as i128;
    if dt == 0 { return 0 }
    // g·l = 9 807 mm/s² × l [mm] (980 700 mm²/s² at 10 cm) ... ×ΔT/T
    let v2 = div_i128(9_807i128 * CELL_MM as i128 * dt, ambient.0.max(1) as i128);
    // Integer root, as on the GPU (`common.wgsl` isqrt): no float in a tick.
    crate::tables::isqrt(v2 as u64) as i64
}

/// What flows from the lower cell to the upper across one face.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Flux {
    /// Conducted heat: leaves the lower cell's conducting store (solid if
    /// opaque, else gas) and enters the upper cell's.
    pub energy: Energy,
    /// Heat carried by the moving gas itself (gas store on both sides).
    pub carried: Energy,
    /// Whether this face is an opaque surface against air (its conducted
    /// heat goes to and from the surface layer).
    pub film: bool,
    pub gas: [Mass; GASES],
    /// Flame contact: heat from one side's flame gas into the other's fuel
    /// surface (positive: lower cell's gas to upper cell's fuel).
    pub flame: Energy,
}

/// Energy carried by an amount of gas leaving a cell at temperature `t`.
#[inline]
pub fn carried(k: usize, m: Mass, t: Temperature) -> Energy {
    let latent = if k == Gas::Vapour as usize { m * LATENT_HEAT_VAPOUR } else { Energy::ZERO };
    (m * GAS_SPECIFIC_HEAT[k]) * t + latent
}

/// Conduction, mixing and pressure across one face, lower cell first.
/// `speed` is the air speed at the face (mm/s, unsigned).
///
/// The work is `phys::diffuse_face`, the one copy the GPU also runs (through
/// rust-gpu, spikes/single-model); this only converts to and from its
/// integer types. Flame contact, conduction (with the film where a solid
/// meets air), mixing and pressure are explained there.
#[inline]
pub fn diffuse_face(lo: &Cell, a: &Side, hi: &Cell, b: &Side, speed: i64, axis: usize) -> Flux {
    use phys::fvm::I;
    let gas = |c: &Cell| core::array::from_fn(|k| I::from_i64(c.gas[k].0));
    let f = phys::diffuse_face(&gas(lo), &shared_side(a), &gas(hi), &shared_side(b), I::from_i64(ambient_of(a, b).0), I::from_i64(speed), axis as u32);
    Flux {
        energy: Energy(f.energy.to_i64()),
        carried: Energy(f.carried.to_i64()),
        film: f.film,
        gas: core::array::from_fn(|k| Mass(f.gas[k].to_i64())),
        flame: Energy(f.flame.to_i64()),
    }
}

/// A side as `phys` takes it (everything but the ambient, passed once).
#[inline]
fn shared_side(s: &Side) -> phys::Side {
    use phys::fvm::I;
    let n = I::from_i64;
    phys::Side {
        t: n(s.t.0), t_cond: n(s.t_cond.0), t_skin: n(s.t_skin.0), gas_ml: n(s.gas_ml), half: n(s.half.0),
        excess: n(s.excess.0), flame_t: n(s.flame_t.0), flame_heat: n(s.flame_heat.0), flame_fill: n(s.flame_fill),
        fuel_g: n(s.fuel_g), reached: n(s.reached), water_g: n(s.water_g), cap_cond: n(s.cap_cond), cap_skin: n(s.cap_skin),
        permeable: s.permeable, wet: s.wet,
    }
}

// `phys` has its own copy of the constants `diffuse_face` uses (the GPU
// build can't see fv-core); they must be these.
const _: () = {
    use phys::c;
    let mut k = 0;
    while k < GASES { assert!(c::GAS_SH[k] as i64 == GAS_SPECIFIC_HEAT[k].0); k += 1 }
    assert!(c::VAPOUR == Gas::Vapour as usize);
    assert!(c::LATENT as i64 == LATENT_HEAT_VAPOUR.0);
    assert!(c::TICK as i64 == TICK.0);
    assert!(c::CELL_MM as i64 == CELL_MM);
    assert!(c::FLAME_LEAN as i64 == FLAME_LEAN_PERMILLE);
    assert!(c::FLAME_CONTACT as i64 == FLAME_CONTACT.0);
    assert!(c::FLAME_FACE_G as i64 == FLAME_FACE_G);
    assert!(c::FILM as i64 == FILM.0);
    assert!(c::STILL_MIX as i64 == STILL_MIX_UL);
    assert!(c::TURB_MIX as i64 == TURBULENT_MIX_NL_PER_MM_S);
    assert!(c::MIX_QUANTUM as i64 == MIX_QUANTUM_UL);
    assert!(c::SEEP as i64 == SEEP_DIVISOR);
    assert!(c::ENTRAINMENT as i64 == ENTRAINMENT_PERMILLE);
    assert!(phys::GASES == GASES);
};

/// Applies a face's flux to the cell on one side: `sign` is −1 for the lower
/// cell (it gives) and +1 for the upper (it receives). Conducted heat goes
/// to the solid of an opaque cell, the gas of an airy one.
#[inline]
pub fn apply(out: &mut Cell, me: &Side, f: &Flux, sign: i64) {
    let e = Energy(f.energy.0 * sign);
    if me.wet { out.solid_energy += e } else if me.permeable { out.energy += e } else if f.film { out.skin += e } else { out.solid_energy += e }
    // Flame contact: the giver's flame gas loses it, the taker's fuel surface gains it.
    let flame = f.flame.0 * sign;
    // (Fuel that can catch always has a surface layer.)
    if flame < 0 { out.energy += Energy(flame) } else {
        out.skin += Energy(flame);
    }
    out.energy += Energy(f.carried.0 * sign);
    for k in 0..GASES { out.gas[k] += Mass(f.gas[k].0 * sign) }
}

/// Records a flux that crossed the box's edge, from the box's point of view.
#[inline]
pub fn tally_edge(t: &mut Tally, f: &Flux, sign: i64) {
    t.energy_in += (f.energy.0 + f.carried.0) * sign;
    for k in 0..GASES { t.gas_in[k] += f.gas[k].0 * sign }
}

/// Every cell's face-side summary, computed in parallel.
pub fn sides(world: &World) -> Vec<Side> {
    let (subs, amb) = (&world.subs, world.ambient);
    let lit = crate::chem::flame_reach(world);
    // A generated world: each cell against the background at its height.
    if world.gen.is_some() { return world.map_cells(|_, _, z, i| { let c = &world.cells[i]; let (t, fresh) = world.reference_cell(c, z); side_ref(c, subs, t, fresh, lit[i]) }) }
    world.map_cells(|_, _, _, i| side_lit(&world.cells[i], subs, amb, lit[i]))
}

/// [`sides`] into `out` (one for each cell).
fn sides_into(world: &World, out: &mut [MaybeUninit<Side>]) {
    let (subs, amb) = (&world.subs, world.ambient);
    let lit = crate::chem::flame_reach(world);
    if world.gen.is_some() { return world.map_cells_into(out, |_, _, z, i| { let c = &world.cells[i]; let (t, fresh) = world.reference_cell(c, z); side_ref(c, subs, t, fresh, lit[i]) }) }
    world.map_cells_into(out, |_, _, _, i| side_lit(&world.cells[i], subs, amb, lit[i]))
}

/// A phase's array, its own or in memory lent to it ([`carve`]).
pub enum Buf<'a, T> { Own(Vec<T>), Lent(&'a mut [T]) }
impl<T> core::ops::Deref for Buf<'_, T> {
    type Target = [T];
    fn deref(&self) -> &[T] { match self { Buf::Own(v) => v, Buf::Lent(s) => s } }
}
impl<T> core::ops::DerefMut for Buf<'_, T> {
    fn deref_mut(&mut self) -> &mut [T] { match self { Buf::Own(v) => v, Buf::Lent(s) => s } }
}

/// `n` items of `T` from the front of `room` (bytes nothing else holds),
/// aligned, uninitialised; `room` keeps what's left. `None` if they don't fit.
fn carve<'a, T>(room: &mut &'a mut [MaybeUninit<u8>], n: usize) -> Option<&'a mut [MaybeUninit<T>]> {
    let r = core::mem::take(room);
    let pad = r.as_ptr().align_offset(core::mem::align_of::<T>());
    let bytes = n.checked_mul(core::mem::size_of::<T>())?;
    if pad == usize::MAX || pad.checked_add(bytes).is_none_or(|e| e > r.len()) { *room = r; return None }
    let (_, rest) = r.split_at_mut(pad);
    let (mine, rest) = rest.split_at_mut(bytes);
    *room = rest;
    // SAFETY: `mine` is `bytes` = n × size_of::<T>() bytes aligned for T,
    // borrowed for 'a, and MaybeUninit<T> has no validity requirement.
    Some(unsafe { core::slice::from_raw_parts_mut(mine.as_mut_ptr() as *mut MaybeUninit<T>, n) })
}

/// A slice [`carve`]d and every item written: now initialised.
fn written<T>(s: &mut [MaybeUninit<T>]) -> &mut [T] {
    // SAFETY: the callers write every item first (`map_cells_into`).
    unsafe { &mut *(s as *mut [MaybeUninit<T>] as *mut [T]) }
}

/// One per million: a face's gas flows at full strength.
pub const FULL: i64 = 1_000_000;

/// Scales a face's whole flux by `ppm` per million: its gas, the heat its
/// gas carries (latent heat first: the scaled vapour's exactly, then the
/// sensible heat), its conduction and its flame contact. Every part rounds
/// toward 0, so no part grows or changes sign: a face never takes more of a
/// cell's sensible heat than `ppm` of what it would have.
pub fn scale_gas(f: &mut Flux, ppm: i64) {
    if ppm >= FULL { return }
    let vap = Gas::Vapour as usize;
    let sensible = f.carried.0 - (f.gas[vap] * LATENT_HEAT_VAPOUR).0;
    for k in 0..GASES { f.gas[k] = Mass(mul_div(f.gas[k].0, ppm, FULL) as i64) }
    f.carried = Energy(mul_div(sensible, ppm, FULL) as i64 + (f.gas[vap] * LATENT_HEAT_VAPOUR).0);
    f.energy = Energy(mul_div(f.energy.0, ppm, FULL) as i64);
    f.flame = Energy(mul_div(f.flame.0, ppm, FULL) as i64);
}

/// The sensible heat (gas energy less its vapour's latent heat) a face's
/// flux takes from the gas of the cell on its `sign` side (`sign` as in
/// [`apply`]): the heat its gas carries less that gas's latent heat, its
/// conduction where that goes to the cell's gas (a permeable, dry cell),
/// and its flame contact where the cell is the giver; each counted where
/// it leaves.
pub fn sensible_out(f: &Flux, me: &Side, sign: i64) -> i64 {
    let carry = -sign * (f.carried.0 - (f.gas[Gas::Vapour as usize] * LATENT_HEAT_VAPOUR).0);
    let conducted = if !me.wet && me.permeable { (-sign * f.energy.0).max(0) } else { 0 };
    carry.max(0) + conducted + (-sign * f.flame.0).max(0)
}

/// Every face's raw flux (before the limiter), each worked out once and read
/// by the cells on both sides. `diffuse_face` is a pure function of the two
/// cells' previous state, so this is exactly what each side would compute
/// for itself.
pub struct Faces {
    /// The + face of each cell along x, y and z (`None`: a mirrored edge,
    /// nothing crosses).
    plus: Vec<[Option<Flux>; 3]>,
    /// The − faces on the box's lower edges, per axis: x = 0 indexed by
    /// (y, z), y = 0 by (x, z), z = 0 by (x, y).
    lower: [Vec<Option<Flux>>; 3],
    /// A sparse pool's lower-edge faces instead, by (axis, cell index), for
    /// its resident cells only (so they cost what the pool does, not the box).
    lower_sparse: Option<[Vec<Option<Flux>>; 3]>,
}

impl Faces {
    pub fn new(w: &World, sides: &[Side], outside: &Side, vel: &dyn FaceVelocity) -> Faces {
        let flux = |i: usize, x: usize, y: usize, z: usize, axis: usize, dir: i64| -> Option<Flux> {
            let (me, my) = (&w.cells[i], &sides[i]);
            let speed = face_speed(w, vel, x, y, z, axis, dir);
            match w.neighbour(x, y, z, axis, dir) {
                Neighbour::Inside(n) => {
                    let ns = &sides[neighbour_index(w, x, y, z, axis, dir)];
                    Some(if dir > 0 { diffuse_face(me, my, n, ns, speed, axis) } else { diffuse_face(n, ns, me, my, speed, axis) })
                }
                Neighbour::Outside(o) => Some(if dir > 0 { diffuse_face(me, my, o, outside, speed, axis) } else { diffuse_face(o, outside, me, my, speed, axis) }),
                Neighbour::Mirror => None,
            }
        };
        let plus = w.map_cells(|x, y, z, i| [flux(i, x, y, z, 0, 1), flux(i, x, y, z, 1, 1), flux(i, x, y, z, 2, 1)]);
        if !w.index.full {
            // Per slot and face cell (64 a brick face), for slots on the box's lower edges.
            let mut m: [Vec<Option<Flux>>; 3] = core::array::from_fn(|a| if (0..w.bricks()).any(|b| w.index.keys[b][a] == 0) { vec![None; w.bricks() * B * B] } else { Vec::new() });
            for b in w.brick_ids() {
                if w.any_skip && !w.skip_needed[b] { continue }
                let k = w.index.keys[b];
                let (ox, oy, oz) = w.brick_origin(b);
                for axis in 0..3 {
                    if k[axis] != 0 { continue }
                    for j in 0..B * B {
                        let (u, v) = (j % B, j / B);
                        let l = match axis { 0 => [0, u, v], 1 => [u, 0, v], _ => [u, v, 0] };
                        let (x, y, z) = (ox + l[0], oy + l[1], oz + l[2]);
                        let i = w.idx(x, y, z);
                        m[axis][b * B * B + j] = flux(i, x, y, z, axis, -1);
                    }
                }
            }
            return Faces { plus, lower: [Vec::new(), Vec::new(), Vec::new()], lower_sparse: Some(m) };
        }
        let (nx, ny, nz) = (w.nx, w.ny, w.nz);
        let lower = [
            (0..ny * nz).map(|k| { let (y, z) = (k % ny, k / ny); flux(w.idx(0, y, z), 0, y, z, 0, -1) }).collect(),
            (0..nx * nz).map(|k| { let (x, z) = (k % nx, k / nx); flux(w.idx(x, 0, z), x, 0, z, 1, -1) }).collect(),
            (0..nx * ny).map(|k| { let (x, y) = (k % nx, k / nx); flux(w.idx(x, y, 0), x, y, 0, 2, -1) }).collect(),
        ];
        Faces { plus, lower, lower_sparse: None }
    }

    /// The raw flux across one face of cell `i` at (x, y, z), and the cell
    /// on the other side (`usize::MAX` outside the box); `None` where
    /// nothing crosses.
    #[inline]
    pub fn get(&self, w: &World, i: usize, x: usize, y: usize, z: usize, axis: usize, dir: i64) -> Option<(Flux, usize)> {
        let p = [x, y, z];
        if dir > 0 {
            let f = self.plus[i][axis]?;
            let n = [w.nx, w.ny, w.nz];
            return Some((f, if p[axis] + 1 < n[axis] { neighbour_index(w, x, y, z, axis, dir) } else { usize::MAX }));
        }
        if p[axis] > 0 {
            let (a, b, c) = step_xyz(x, y, z, axis, dir);
            // (A sparse pool's brick that isn't resident: nothing crosses.)
            let ni = w.try_idx(a, b, c)?;
            return self.plus[ni][axis].map(|f| (f, ni));
        }
        if let Some(m) = &self.lower_sparse {
            let (b, l) = (i / BRICK_CELLS, i % BRICK_CELLS);
            let (lx, ly, lz) = World::local_xyz(l);
            let j = match axis { 0 => lz * B + ly, 1 => lz * B + lx, _ => ly * B + lx };
            return m[axis].get(b * B * B + j).copied().flatten().map(|f| (f, usize::MAX));
        }
        let k = match axis { 0 => z * w.ny + y, 1 => z * w.nx + x, _ => y * w.nx + x };
        self.lower[axis][k].map(|f| (f, usize::MAX))
    }

    /// The raw flux across a face between cell `i` at (x, y, z) and a
    /// resident cell inside the box, to change before the limiter (the
    /// levels' edge); `None` where nothing crosses.
    pub fn get_mut(&mut self, w: &World, i: usize, x: usize, y: usize, z: usize, axis: usize, dir: i64) -> Option<&mut Flux> {
        if dir > 0 { return self.plus[i][axis].as_mut() }
        if [x, y, z][axis] == 0 { return None }
        let (a, b, c) = step_xyz(x, y, z, axis, dir);
        let ni = w.try_idx(a, b, c)?;
        self.plus[ni][axis].as_mut()
    }
}

/// How far each cell's outgoing gas must be scaled so that, summed over all
/// its faces, it never sends more of any gas than it holds (a flux limiter,
/// as in Zalesak's flux-corrected transport). Each face's own limits (mixing,
/// pressure) can't see the other faces, so together they could overdraw a
/// cell, e.g. in a windy plume. Worked out from the previous state only, so
/// every thread and peer gets the same numbers; a face then flows at the
/// smaller of its two cells' factors, so both sides still agree exactly.
/// Almost every cell gets the full factor and is untouched.
pub fn gas_limits(w: &World, faces: &Faces, sides: &[Side]) -> Vec<i64> {
    w.map_cells(|x, y, z, i| gas_limit(w, faces, sides, i, x, y, z))
}

/// [`gas_limits`] of one cell, `i` at (x, y, z): the scale of its faces
/// that keeps each gas, and its gas's sensible heat, within what it may give.
pub fn gas_limit(w: &World, faces: &Faces, sides: &[Side], i: usize, x: usize, y: usize, z: usize) -> i64 {
    let mut leaving = [0i64; GASES];
    let mut heat = 0i64;
    for axis in 0..3 { for dir in [-1i64, 1] {
        if let Some((f, _)) = faces.get(w, i, x, y, z, axis, dir) {
            for k in 0..GASES { let change = f.gas[k].0 * -dir; if change < 0 { leaving[k] -= change } }
            heat += sensible_out(&f, &sides[i], -dir);
        }
    }}
    let c = &w.cells[i];
    let mut ppm = FULL;
    for k in 0..GASES {
        // Keep an eighth back: never empty a cell in one step.
        let can = c.gas[k].0.max(0) * 7 / 8;
        if leaving[k] > can { ppm = ppm.min(mul_div(can, FULL, leaving[k]) as i64) }
    }
    // Its sensible heat: five eighths of it (an eighth back, and a quarter
    // for its fuel's warming in the same phase, `diffuse_brick`).
    let can = (c.energy.0 - c.latent().0).max(0) * 5 / 8;
    if heat > can { ppm = ppm.min(mul_div(can, FULL, heat) as i64) }
    ppm
}

/// Air speed across faces, supplied by the flow (see `flow`): the velocity
/// across the + face of cell (x, y, z) along `axis`, in mm/s.
pub trait FaceVelocity: Sync {
    /// The + face of cell (x, y, z); x, y or z may be −1 for the face on the
    /// box's lower edge.
    fn face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64;
    /// The flow this is, if it is one: its faces inside blocks that aren't
    /// all open are balanced against the world's cells ([`CellVelocity`]).
    fn as_flow(&self) -> Option<&crate::flow::Flow> { None }
}

/// Still air everywhere.
pub struct Still;
impl FaceVelocity for Still { fn face(&self, _: i64, _: i64, _: i64, _: usize) -> i64 { 0 } }

/// The same velocity on every face (tests).
pub struct Uniform(pub [i64; 3]);
impl FaceVelocity for Uniform { fn face(&self, _: i64, _: i64, _: i64, axis: usize) -> i64 { self.0[axis] } }

/// Everything the diffusion phase works out from the previous state before
/// any brick is computed: each cell's side, each face's flux and each
/// cell's limiter.
pub struct Prepared<'a> { pub sides: Buf<'a, Side>, pub faces: Faces, pub limits: Buf<'a, i64> }

pub fn prepare(world: &World, vel: &dyn FaceVelocity) -> Prepared<'static> {
    let sides = sides(world);
    let outside = side(&world.outside_air, &world.subs, world.ambient);
    let vel = CellVelocity::new(world, vel);
    let faces = Faces::new(world, &sides, &outside, &vel);
    let limits = gas_limits(world, &faces, &sides);
    Prepared { sides: Buf::Own(sides), faces, limits: Buf::Own(limits) }
}

/// [`prepare`], its sides and limiters in `lent` (the spare room of a
/// block nothing else holds now: a window box's cells between ticks) where
/// they fit, so the phase allocates and first touches less. The same bits.
pub fn prepare_in<'a>(world: &World, vel: &dyn FaceVelocity, lent: &'a mut [MaybeUninit<u8>]) -> Prepared<'a> {
    let mut room = lent;
    let n = world.cells.len();
    let sides = match carve::<Side>(&mut room, n) { Some(s) => { sides_into(world, s); Buf::Lent(written(s)) } None => Buf::Own(sides(world)) };
    let outside = side(&world.outside_air, &world.subs, world.ambient);
    let vel = CellVelocity::new(world, vel);
    let faces = Faces::new(world, &sides, &outside, &vel);
    let limits = match carve::<i64>(&mut room, n) {
        Some(s) => { world.map_cells_into(s, |x, y, z, i| gas_limit(world, &faces, &sides, i, x, y, z)); Buf::Lent(written(s)) }
        None => Buf::Own(gas_limits(world, &faces, &sides)),
    };
    Prepared { sides, faces, limits }
}

/// The diffusion phase: conduction, mixing and pressure on every face.
pub fn diffuse(world: &mut World, vel: &dyn FaceVelocity) {
    let p = prepare(world, vel);
    world.run_phase(|w, b, out, tally| diffuse_brick(w, &p, b, out, tally));
}

/// One brick of the diffusion phase, from the previous state only. Any peer
/// or thread computing brick `b` gets exactly these cells and this tally.
pub fn diffuse_brick(w: &World, p: &Prepared, b: usize, out: &mut [Cell], tally: &mut Tally) {
    let (sides, limits) = (&p.sides, &p.limits);
    let (ox, oy, oz) = w.brick_origin(b);
    let base = b * BRICK_CELLS;
    for l in 0..BRICK_CELLS {
        let (lx, ly, lz) = World::local_xyz(l);
        let (x, y, z) = (ox + lx, oy + ly, oz + lz);
        let me = &w.cells[base + l];
        let my = &sides[base + l];
        let mut next = *me;
        for axis in 0..3 {
            for dir in [-1i64, 1] {
                let Some((mut flux, ni)) = p.faces.get(w, base + l, x, y, z, axis, dir) else { continue };
                if ni != usize::MAX {
                    scale_gas(&mut flux, limits[base + l].min(limits[ni]));
                    apply(&mut next, my, &flux, -dir);
                } else {
                    scale_gas(&mut flux, limits[base + l]);
                    apply(&mut next, my, &flux, -dir);
                    tally_edge(tally, &flux, -dir);
                }
            }
        }
        // While a neighbour's flame leans over this cell's fuel, the fuel
        // sits in flame gas, not its own cooler air: for that share of the
        // time, take back the cooling its own air would have given it (the
        // reaction step cools it fully against its own air). Fuel that air blows through only: a
        // log's surface isn't cooled by the air in its pores, which goes with its core. (Taken from
        // that all the same, a burning log's core paid 20 J a tick to its hotter surface, and after
        // an hour lay at −200 °C under it.)
        if my.permeable && my.fuel_g > 0 && my.t_skin > my.t {
            let mut lean = 0;
            for axis in 0..2 { for dir in [-1i64, 1] {
                if let Neighbour::Inside(_) = w.neighbour(x, y, z, axis, dir) {
                    if sides[neighbour_index(w, x, y, z, axis, dir)].flame_t.0 > 0 { lean += FLAME_LEAN_PERMILLE }
                }
            }}
            let lean = lean.min(1_000);
            if lean > 0 {
                let g = Conductance(my.fuel_g * lean / 1_000);
                debug_assert!(me.energy >= me.latent(), "gas below 0 K: energy {} µJ, latent {} µJ", me.energy.0, me.latent().0);
                let q = ((g * (my.t_skin - my.t)) * TICK).0.min(((me.energy - me.latent()).0 / 4).max(0));
                next.energy -= Energy(q);
                next.skin += Energy(q);
            }
        }
        out[l] = next;
    }
}

/// A brick's result for one phase, as a peer would send it.
#[derive(Clone, Debug, PartialEq)]
pub struct BrickResult { pub brick: usize, pub cells: Vec<Cell>, pub tally: Tally }

/// Computes only the given bricks of the diffusion phase (one peer's share).
pub fn diffuse_part(w: &World, vel: &dyn FaceVelocity, bricks: &[usize]) -> Vec<BrickResult> {
    let p = prepare(w, vel);
    bricks.iter().map(|&b| {
        let range = b * BRICK_CELLS..(b + 1) * BRICK_CELLS;
        // A sleeping brick's diffusion leaves it as it is (see `sleep`).
        if !w.sleep.is_awake(b) { return BrickResult { brick: b, cells: w.cells[range].to_vec(), tally: Tally::default() } }
        let mut cells = vec![Cell::default(); BRICK_CELLS];
        let mut tally = Tally::default();
        diffuse_brick(w, &p, b, &mut cells, &mut tally);
        BrickResult { brick: b, cells, tally }
    }).collect()
}

/// Finishes a phase from every brick's result (ours and the other peers'):
/// the results become the state, and their tallies are added.
pub fn apply_parts(w: &mut World, parts: &[BrickResult]) {
    let mut next = core::mem::take(&mut w.next);
    for p in parts {
        let range = p.brick * BRICK_CELLS..(p.brick + 1) * BRICK_CELLS;
        if w.sleep.any_watched && w.sleep.watched[p.brick] { crate::sleep::note_changes(&w.cells[range.clone()], &p.cells, &mut w.sleep.changed[p.brick]) }
        next[range].copy_from_slice(&p.cells);
        w.tallies[p.brick].add(&p.tally);
    }
    core::mem::swap(&mut w.cells, &mut next);
    w.next = next;
}

/// The flow's velocity on every cell face, looked up once (a [`Flow`]
/// interpolates between its blocks on every call). Gives exactly what the
/// flow it was made from gives.
///
/// [`Flow`]: crate::flow::Flow
pub struct CellVelocity<'a> {
    src: &'a dyn FaceVelocity,
    n: [usize; 3],
    /// The world's brick slots, by brick coordinates (its index's lookup;
    /// empty for a full box, whose slots are its brick order).
    slots: Vec<u32>,
    /// A sparse pool's index (instead of `slots`).
    pool: Option<crate::world::BrickIndex>,
    bricks: [usize; 2],
    /// The + face of each cell (in cell index order).
    plus: Vec<[i64; 3]>,
    /// The faces on the box's lower edges (cell −1 along the axis), indexed
    /// as in [`Faces`].
    lower: [Vec<i64>; 3],
    /// Each cell's outflow share for one and for two sub-steps, kept by
    /// [`advect_steps_cv`] for [`advect_totals_cv`] (most ticks take one or two).
    totals12: std::sync::OnceLock<[Vec<u64>; 2]>,
}

impl<'a> CellVelocity<'a> {
    pub fn new(w: &World, src: &'a dyn FaceVelocity) -> CellVelocity<'a> {
        // (A whole box's flow: its block faces worked out once.)
        let mut plus = match src.as_flow().and_then(|f| f.cell_faces(w)) {
            Some(p) => p,
            None => w.map_cells(|x, y, z, _| { let (x, y, z) = (x as i64, y as i64, z as i64); [src.face(x, y, z, 0), src.face(x, y, z, 1), src.face(x, y, z, 2)] }),
        };
        // A flow's faces inside blocks that aren't all open: balanced, so
        // each cell's air in is its air out (`flow::balance_block`).
        if let Some(f) = src.as_flow() {
            for (c0, g) in f.inner_faces(w) {
                for (s, &v) in g.iter().enumerate() {
                    let (axis, d) = crate::flow::inner_slot(s);
                    if let Some(i) = w.try_idx(c0[0] + (d & 1), c0[1] + (d >> 1 & 1), c0[2] + (d >> 2)) { plus[i][axis] = v as i64 }
                }
            }
        }
        let (nx, ny, nz) = (w.nx, w.ny, w.nz);
        // A sparse pool asks its source for the box's lower edges (the
        // same values, without arrays the size of the box's sides).
        if !w.kept.is_empty() || !w.index.full {
            return CellVelocity { src, n: [nx, ny, nz], slots: Vec::new(), pool: Some(w.index.clone()), bricks: [w.bx, w.by], plus, lower: [Vec::new(), Vec::new(), Vec::new()], totals12: Default::default() };
        }
        let lower = [
            (0..ny * nz).map(|k| src.face(-1, (k % ny) as i64, (k / ny) as i64, 0)).collect(),
            (0..nx * nz).map(|k| src.face((k % nx) as i64, -1, (k / nx) as i64, 1)).collect(),
            (0..nx * ny).map(|k| src.face((k % nx) as i64, (k / nx) as i64, -1, 2)).collect(),
        ];
        let slots = if w.index.full { Vec::new() } else { (0..w.bz).flat_map(|z| (0..w.by).flat_map(move |y| (0..w.bx).map(move |x| (x, y, z)))).map(|(x, y, z)| w.index.slot_from_corner(x, y, z)).collect() };
        CellVelocity { src, n: [nx, ny, nz], slots, pool: None, bricks: [w.bx, w.by], plus, lower, totals12: Default::default() }
    }
}

impl FaceVelocity for CellVelocity<'_> {
    #[inline]
    fn face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let p = [x, y, z];
        let inside = |k: usize| p[k] >= 0 && (p[k] as usize) < self.n[k];
        if inside(0) && inside(1) && inside(2) {
            let (x, y, z) = (x as usize, y as usize, z as usize);
            let b = ((z / B) * self.bricks[1] + y / B) * self.bricks[0] + x / B;
            let b = if let Some(ix) = &self.pool {
                match ix.slot([(x / B) as i32, (y / B) as i32, (z / B) as i32]) { Some(s) => s, None => return self.src.face(x as i64, y as i64, z as i64, axis) }
            } else if self.slots.is_empty() { b } else {
                let s = self.slots[b];
                // A sparse pool's brick that isn't resident: the source's own.
                if s == crate::world::NO_SLOT { return self.src.face(x as i64, y as i64, z as i64, axis) }
                s as usize
            };
            return self.plus[b * BRICK_CELLS + ((z % B) * B + y % B) * B + x % B][axis];
        }
        if p[axis] == -1 && !self.lower[axis].is_empty() && (0..3).all(|k| k == axis || inside(k)) {
            let (x, y, z) = (x as usize, y as usize, z as usize);
            let k = match axis { 0 => z * self.n[1] + y, 1 => z * self.n[0] + x, _ => y * self.n[0] + x };
            return self.lower[axis][k];
        }
        self.src.face(x, y, z, axis)
    }
}

/// What carrying needs of a cell: its gas's temperature (what leaving gas
/// takes with it) and whether air passes through it.
#[derive(Copy, Clone, Default)]
pub struct Air { pub t: Temperature, pub permeable: bool }

/// Air carried by the flow, as `steps` sub-steps (each moves at most one
/// cell's worth). A cell sends `speed·dt/dx` of its gas out through each face
/// the air leaves by, scaled down if that would add up to more than all of it.
pub fn advect(world: &mut World, vel: &dyn FaceVelocity, steps: i64) {
    let vel = CellVelocity::new(world, vel);
    advect_with(world, &vel, steps)
}

/// How many sub-steps [`advect`] needs this tick, at most `max_steps` (see
/// [`advect_steps_for`]). The simulation passes this to `advect`, or to
/// whatever replaces it (the GPU's carrying), so both take the same steps.
/// [`advect`] with the cells' face velocities already gathered (the
/// simulation gathers them once for the sub-step count too).
pub fn advect_cv(world: &mut World, vel: &CellVelocity, steps: i64) { advect_with(world, vel, steps) }

/// [`advect_steps`] with the cells' face velocities already gathered. Keeps
/// each cell's outflow share for one and two sub-steps in `vel`, for
/// [`advect_totals_cv`] (worked out in the same pass).
pub fn advect_steps_cv(world: &World, vel: &CellVelocity, max_steps: i64) -> i64 {
    let both = world.map_cells(|x, y, z, _| outflow_share12(vel, x, y, z));
    let worst = (0..both.len()).filter(|&i| carries(&world.cells[i], &world.subs)).map(|i| both[i][0]).max().unwrap_or(0);
    let _ = vel.totals12.set([both.iter().map(|b| b[0]).collect(), both.iter().map(|b| b[1]).collect()]);
    (worst.div_ceil(Fraction::ONE.0) as i64).clamp(1, max_steps.max(1))
}

/// [`advect_totals`], from what [`advect_steps_cv`] kept when it can.
pub fn advect_totals_cv(world: &World, vel: &CellVelocity, steps: i64) -> Vec<u64> {
    match vel.totals12.get() {
        Some(t) if steps == 1 || steps == 2 => t[steps as usize - 1].clone(),
        _ => advect_totals(world, vel, steps),
    }
}

pub fn advect_steps(world: &World, vel: &dyn FaceVelocity, max_steps: i64) -> i64 {
    let vel = CellVelocity::new(world, vel);
    advect_steps_for(world, &vel, max_steps)
}

fn advect_with(world: &mut World, vel: &CellVelocity, steps: i64) {
    // Each cell's total outflow share: the flow is the same for every sub-step.
    let total = advect_totals_cv(world, vel, steps);
    for _ in 0..steps {
        let air = advect_air(world);
        advect_substep(world, vel, steps, &total, &air);
    }
}

/// Each cell's total outflow share for one carrying sub-step (see
/// [`advect`]); the flow is the same for every sub-step of a tick.
pub fn advect_totals(world: &World, vel: &dyn FaceVelocity, steps: i64) -> Vec<u64> {
    world.map_cells(|x, y, z, _| outflow_share(vel, steps, x, y, z))
}

/// What carrying needs of every cell this sub-step.
pub fn advect_air(world: &World) -> Vec<Air> {
    world.map_cells(|_, _, _, i| { let c = &world.cells[i]; Air { t: c.gas_temperature(), permeable: carries(c, &world.subs) } })
}

/// Whether air is carried into and out of a cell: it lets air through and
/// has room for some, and no body stands in its way. Open water filling its cell lets air over it but has
/// no room: air carried into it was stranded there (nothing carried it on).
#[inline]
pub fn carries(c: &Cell, subs: &[Substance]) -> bool { !c.shut() && airy(c, subs) }

/// [`carries`], whether or not a body stands in it.
#[inline]
pub fn airy(c: &Cell, subs: &[Substance]) -> bool { c.permeable(subs) && c.open_volume_ml(subs) > 0 }

/// One sub-step of carrying, given every cell's outflow share and air.
pub fn advect_substep(world: &mut World, vel: &dyn FaceVelocity, steps: i64, total: &[u64], air: &[Air]) {
    let outside_t = world.outside_air.gas_temperature();
    world.run_phase(|w, b, out, tally| {
        let (ox, oy, oz) = w.brick_origin(b);
        let base = b * BRICK_CELLS;
        // A face between two cells of the brick is worked out once, from its
        // lower cell, and kept for the upper (cells in index order, so the
        // lower comes first): `advect_face` gives both sides the same. Kept
        // until the upper cell: the last cell's + x face, the last row's + y
        // faces and the last layer's + z faces.
        let mut kx: Option<Flux> = None;
        let mut ky: [Option<Flux>; B] = [None; B];
        let mut kz: [Option<Flux>; B * B] = [None; B * B];
        for l in 0..BRICK_CELLS {
            let (lx, ly, lz) = World::local_xyz(l);
            let lp = [lx, ly, lz];
            let (x, y, z) = (ox + lx, oy + ly, oz + lz);
            let i = base + l;
            let mut next = w.cells[i];
            // The − faces inside the brick, as the cells below left them
            // (taken whatever this cell is, so none is left for another).
            let mut below = [kx.take(), ky[lx].take(), kz[lx + B * ly].take()];
            // Nothing is carried into or out of a cell air can't pass through.
            if air[i].permeable {
                for axis in 0..3 {
                    for dir in [-1i64, 1] {
                        let inner = if dir < 0 { lp[axis] > 0 } else { lp[axis] + 1 < B };
                        let got = if dir < 0 && inner { below[axis].take().map(|f| (f, false)) } else { advect_face(w, vel, total, air, steps, outside_t, i, x, y, z, axis, dir) };
                        let Some((flux, edge)) = got else { continue };
                        carry_apply(&mut next, &flux, -dir);
                        if edge { tally_edge(tally, &flux, -dir) }
                        if dir > 0 && inner { *[&mut kx, &mut ky[lx], &mut kz[lx + B * ly]][axis] = Some(flux) }
                    }
                }
            }
            out[l] = next;
        }
    });
}

/// What the air carries across one face of permeable cell `i` at (x, y, z)
/// in a sub-step (lower cell first, as every flux), and whether the face is
/// on the box's edge; `None` where nothing crosses. A pure function of the
/// sub-step's starting state, so both sides of a face get the same.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn advect_face(w: &World, vel: &dyn FaceVelocity, total: &[u64], air: &[Air], steps: i64, outside_t: Temperature, i: usize, x: usize, y: usize, z: usize, axis: usize, dir: i64) -> Option<(Flux, bool)> {
    let u = signed_face_velocity(w, vel, x, y, z, axis, dir);
    if u == 0 { return None }
    let me = &w.cells[i];
    match w.neighbour(x, y, z, axis, dir) {
        Neighbour::Inside(n) => {
            let ni = neighbour_index(w, x, y, z, axis, dir);
            if !air[ni].permeable { return None }
            // Lower and upper cell along the axis; u > 0 flows lower → upper.
            let ((lo, lo_i), (hi, hi_i)) = if dir > 0 { ((me, i), (n, ni)) } else { ((n, ni), (me, i)) };
            Some((if u > 0 { carry_from(lo, air[lo_i].t, face_share(total[lo_i], steps, u), 1) }
                else { carry_from(hi, air[hi_i].t, face_share(total[hi_i], steps, u), -1) }, false))
        }
        Neighbour::Outside(o) => {
            // Outside air coming in: the outside is a large reservoir, so its share is
            // simply speed·dt/dx of a fresh cell.
            let leaving = (u > 0) == (dir > 0);
            Some((if leaving { carry_from(me, air[i].t, face_share(total[i], steps, u), if dir > 0 { 1 } else { -1 }) }
                else { carry_from(o, outside_t, Fraction(share_of_speed(u.abs(), steps).min(Fraction::ONE.0)), if dir > 0 { -1 } else { 1 }) }, true))
        }
        Neighbour::Mirror => None,
    }
}

#[inline]
fn step_xyz(x: usize, y: usize, z: usize, axis: usize, dir: i64) -> (usize, usize, usize) {
    let mut p = [x as i64, y as i64, z as i64];
    p[axis] += dir;
    (p[0] as usize, p[1] as usize, p[2] as usize)
}

#[inline]
pub fn neighbour_index(w: &World, x: usize, y: usize, z: usize, axis: usize, dir: i64) -> usize {
    let (a, b, c) = step_xyz(x, y, z, axis, dir);
    w.idx(a, b, c)
}

/// Velocity across the face on `dir` side of the cell, positive in +axis.
#[inline]
pub fn signed_face_velocity(_w: &World, vel: &dyn FaceVelocity, x: usize, y: usize, z: usize, axis: usize, dir: i64) -> i64 {
    let mut p = [x as i64, y as i64, z as i64];
    if dir < 0 { p[axis] -= 1 }
    vel.face(p[0], p[1], p[2], axis)
}

#[inline]
fn face_speed(w: &World, vel: &dyn FaceVelocity, x: usize, y: usize, z: usize, axis: usize, dir: i64) -> i64 {
    signed_face_velocity(w, vel, x, y, z, axis, dir).abs()
}

/// How many sub-steps carrying needs this tick (at most `max_steps`): the
/// fewest that keep every cell's Courant number at or under one, so that in
/// one sub-step no cell sends more than all its gas (Σ |u|·dt/dx over the
/// faces air leaves by ≤ 1; the upwind scheme's stability limit). In still
/// or slow air (everywhere under ~2 m/s along one axis) that is a single
/// sub-step; a plume's fast core takes two. The largest Courant number is a
/// maximum of integers, the same on any thread or machine.
fn advect_steps_for(w: &World, vel: &dyn FaceVelocity, max_steps: i64) -> i64 {
    let courant = w.map_cells(|x, y, z, i| if carries(&w.cells[i], &w.subs) { outflow_share(vel, 1, x, y, z) } else { 0 });
    let worst = courant.into_iter().max().unwrap_or(0);
    (worst.div_ceil(Fraction::ONE.0) as i64).clamp(1, max_steps.max(1))
}

/// [`outflow_share`] for one and for two sub-steps, from one look at the faces.
fn outflow_share12(vel: &dyn FaceVelocity, x: usize, y: usize, z: usize) -> [u64; 2] {
    let mut total = [0u64; 2];
    for axis in 0..3 {
        let plus = vel.face(x as i64, y as i64, z as i64, axis);
        let mut p = [x as i64, y as i64, z as i64];
        p[axis] -= 1;
        let minus = vel.face(p[0], p[1], p[2], axis);
        for (k, t) in total.iter_mut().enumerate() {
            if plus > 0 { *t += share_of_speed(plus, k as i64 + 1) }
            if minus < 0 { *t += share_of_speed(-minus, k as i64 + 1) }
        }
    }
    total
}

/// Share (of 2³²) of a cell's gas that leaves through all its outflow faces
/// in one sub-step, before scaling: Σ |u|·dt/dx over faces the air leaves by.
fn outflow_share(vel: &dyn FaceVelocity, steps: i64, x: usize, y: usize, z: usize) -> u64 {
    let mut total: u64 = 0;
    for axis in 0..3 {
        let plus = vel.face(x as i64, y as i64, z as i64, axis);
        let mut p = [x as i64, y as i64, z as i64];
        p[axis] -= 1;
        let minus = vel.face(p[0], p[1], p[2], axis);
        if plus > 0 { total += share_of_speed(plus, steps) }
        if minus < 0 { total += share_of_speed(-minus, steps) }
    }
    total
}

/// |u|·dt/dx as a share of 2³²: dx = 100 mm, dt = 50 ms / steps.
#[inline]
pub fn share_of_speed(u: i64, steps: i64) -> u64 {
    div_u128(u as u128 * TICK.0 as u128 * (1u128 << 32), 100u128 * 1_000 * steps as u128) as u64
}

/// The share actually sent through one face, after scaling so the donor
/// (whose outflow shares add up to `total`) never sends more than it has.
#[inline]
pub fn face_share(total: u64, steps: i64, u: i64) -> Fraction {
    let s = share_of_speed(u.abs(), steps);
    if total <= Fraction::ONE.0 { return Fraction(s) }
    Fraction(div_u128(s as u128 * Fraction::ONE.0 as u128, total as u128) as u64)
}

/// What air carries across a face: `share` of the donor's gas at its
/// temperature `t`, with `sign` +1 from the lower cell to the upper.
pub fn carry_from(donor: &Cell, t: Temperature, share: Fraction, sign: i64) -> Flux {
    let mut f = Flux::default();
    for k in 0..GASES {
        let m = share.of_mass(donor.gas[k]);
        f.gas[k] = Mass(m.0 * sign);
        f.carried += Energy(carried(k, m, t).0 * sign);
    }
    f
}

/// [`apply`] for a carried flux (gas and the heat it holds, nothing conducted).
#[inline]
pub fn carry_apply(out: &mut Cell, f: &Flux, sign: i64) {
    out.energy += Energy(f.carried.0 * sign);
    for k in 0..GASES { out.gas[k] += Mass(f.gas[k].0 * sign) }
}
