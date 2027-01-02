//! Changes inside a cell: the solid and gas trading heat, water drying and
//! condensing, and burning.
//!
//! Nothing here has a threshold set per material. Every rate is a smooth
//! function of temperature (Arrhenius tables) and of what's present, so
//! "ignition" is the point where heating, drying and gas release run away,
//! and it comes out of the physics (decision 4.2).
//!
//! Each change moves amounts between stores and keeps both books exact:
//! - **energy**: thermal energy lives in two stores, the solid's and the
//!   gas's, and chemical energy is counted from the burnable masses, so
//!   burning `m` adds exactly `m × (energy in it − energy in what it became)`
//!   to a store. When matter moves between solid and gas (water evaporating,
//!   wood giving off gas), its sensible heat moves with it;
//! - **mass**: every product's mass is what went in, to the microgram.

use crate::cell::*;
use crate::substance::*;
use crate::tables::{k_index, tables, Tables};
use crate::units::*;
use crate::world::{World, BRICK_CELLS, TICK};

/// Boiling point at sea level.
pub const BOIL: Temperature = Temperature(373_150);
// L at boiling is L₀ less (c_w − c_v) × 373.15 K (see `LATENT_HEAT_VAPOUR`), to the nearest kJ/kg.
const _: () = assert!(LATENT_HEAT_AT_BOILING.0 == LATENT_HEAT_VAPOUR.0 - ((WATER_SPECIFIC_HEAT.0 - GAS_SPECIFIC_HEAT[Gas::Vapour as usize].0) * BOIL.0 + 500_000) / 1_000_000);
/// Oxygen per wood gas burnt (CH₁.₆O₀.₇ + 1.05 O₂ → CO₂ + 0.8 H₂O), per mille.
pub const O2_PER_FUEL: i64 = 1_355;
/// Of the burnt products, the share that's CO₂ by mass (44 / 58.4), per mille.
pub const CO2_SHARE: i64 = 753;
/// Oxygen per carbon burnt (C + O₂ → CO₂): 32/12.
pub const O2_PER_CARBON_NUM: i64 = 8;
pub const O2_PER_CARBON_DEN: i64 = 3;
/// Surface area per volume at which water leaves a fuel as fast as it can
/// (thin blades); thicker fuel dries in proportion to its σ.
pub const FINE_SIGMA: i64 = 4_000;
/// The lowest flame temperature a fuel–air mix can sustain (FDS default
/// critical flame temperature, 1427 °C).
pub const CRITICAL_FLAME: Temperature = Temperature(1_700_000);
/// Below this, burnable gas can't catch: a pilot flame lights wood gas off
/// a surface at about 350 °C (Babrauskas, Ignition Handbook, 2003). The
/// gas or the surface it leaves must be this hot.
pub const IGNITION: Temperature = Temperature(623_000);
/// Soot a well-ventilated flame forms per mass of fuel it burns, per mille
/// (more when short of oxygen). Inside a flame, soot forms on the fuel side
/// and burns out as it crosses the flame sheet, glowing at flame temperature
/// in between: a flame's light is that soot's (de Ris, "The role of
/// smoke-point in material flammability testing"; Lautenberger et al. 2005).
/// Wood gives off 3.1 % of its carbon as particulates, ~1.5 % of its mass
/// (Tewarson, "Smoke emissions in fires", FSS 9): that is what escapes the
/// flame, not what it formed.
pub const SOOT_FORMED_PERMILLE: i64 = 20;
/// Temperature a flame's soot glows at, for the colour of its light: about
/// 1 400 K in wood and other sooty flames. Its light is split between bands
/// by soot's own spectrum (`Tables::soot_bands`), not a grey body's.
///
/// Source: Sunahara et al., "Relation between heat release rate and
/// radiative heat flux of wooden crib burning during water discharge",
/// Fire Science and Technology 30(1), 2011, §5.2: the time-averaged
/// spectrum of a burning wood crib, gas bands at 2.7 and 4.5 µm left out,
/// fits a 1 647 K grey body. A grey body is redder than soot at the same
/// temperature, so in soot's spectrum (κ ∝ λ^−0.83) that shape is soot at
/// 1 290–1 390 K, by the infrared window fitted. 1 400 K is at the top of
/// that. Visible-band (two-colour camera) readings on small burning wood
/// rods come out higher, a mean near 1 870 K (Lai, PhD thesis, Sheffield,
/// 2021, §6.3.2.2), but they are thresholded at 1 173 K and the method is
/// known to read high, so they are an upper bound, not a value.
///
/// Check against measurement: a flame's light per watt of heat is then
/// 0.35 × 0.12 lm/W ≈ 0.04 lm/W (683·V(λ) over soot's spectrum at 1 400 K),
/// against 0.1–0.2 lm/W for a candle (Wikipedia, "Luminous efficacy"),
/// whose small flame burns hotter: the right size, a little low. With a grey
/// body it was 0.012, ten times too dim.
pub const FLAME_GLOW: Temperature = Temperature(1_400_000);
/// The share of a flame's heat it radiates, its own gas and soot glowing by
/// temperature included: 0.3. Calorimetry of grass and excelsior flames
/// gives 0.28–0.40, falling with moisture (store research/outsourced R22,
/// [29]); field radiometry over litter fires, through their smoke and from
/// above, 0.17 ± 0.03 of the whole fire's heat [28], a check rather than
/// the flame's own. Only gas burning counts: char glows by its temperature.
pub const RADIANT_PERMILLE: i64 = 300;
/// Share of a flammable mix that burns per tick when the flame holds. Fuel
/// and air burn only as fast as they mix (FDS's eddy dissipation concept:
/// rate = min(Y_F, Y_O₂/s)/τ_mix). With no model of a cell's sub-grid
/// turbulence, τ_mix is FDS's slowest bound, the time buoyancy takes to
/// stir a cell: τ_g = √(2Δ/g) (McGrattan et al., FDS Technical Reference
/// Guide, §5.1), 0.143 s at 10 cm, so 1 − e^(−0.05/0.143) = 0.295 a tick;
/// 0.101 s at 5 cm (0.391).
#[cfg(not(feature = "cell-5cm"))]
pub const MIXING: Fraction = Fraction(1_268_733_232);
#[cfg(feature = "cell-5cm")]
pub const MIXING: Fraction = Fraction(1_677_276_774);
/// Anderson's flame residence time: τ [s] = this / σ [1/m].
pub const RESIDENCE_S_PER_SIGMA: i64 = 75_600;
/// Charring rate of a dense solid's exposed face, µm per minute.
pub const CHAR_UM_PER_MIN: i64 = 1_500;
/// Heat released at the surface when carbon burns to carbon monoxide:
/// 110.5 kJ/mol over 12 g.
pub const CHAR_TO_CO_HEAT: SpecificEnergy = kj_per_kg(9_200);
/// The outer surface oxygen reaches on a dense solid: one face.
const OUTER_FACE_MM2: i64 = FACE_MM2;
/// Most of a flame's heat that can go straight into the fuel it wraps, and
/// the fuel surface (mm² per cell) at which it's half that: a 10 cm grass
/// tuft (~14 000 mm²) gets ~30 %, open air none. The half-point is a surface
/// per volume (10 000 mm² per litre), so the same fuel gets the same share
/// whatever the cell's size.
pub const FEEDBACK_MAX: Fraction = Fraction(1_288_490_189); // 30 %
pub const FEEDBACK_HALF_MM2: i128 = 10 * CELL_VOLUME_ML as i128;
/// Heat transfer between a solid's surface and the gas around it, in
/// mW/(m²·K) per 1/m of σ: h = Nu·k/d with d = 4/σ, Nu ≈ 2, k ≈ 0.05 W/(m·K).
pub const SURFACE_H_PER_SIGMA: i64 = 25;

/// Heat transfer between open water's surface and the air over it, in
/// mW/(m²·K), at an air speed over it in mm/s: h = 5.7 + 3.8·v W/(m²·K)
/// with v in m/s (McAdams 1954, as used for open water by Watmuff et al.
/// 1977). Wind thins the layer of still, damp air on the water; 5.7 is what
/// still air alone gives. The fit is for up to ~5 m/s.
pub fn water_surface_h(wind_mm_s: i64) -> i64 { 5_700 + 38 * wind_mm_s.clamp(0, 5_000) / 10 }
/// Vapour carried off a water surface per tick, as the volume of air swept
/// over a cell's water, µL: by the Chilton–Colburn analogy the transfer
/// speed is h_m = h / (ρ·c_p·Le^⅔), with ρ·c_p ≈ 1 200 J/(m³·K) and
/// Le ≈ 0.85 for water vapour in air, so ≈ 9.3 mm/s at h = 10 W/(m²·K).
/// Times the water's surface and the tick: 4.6 mL on a 10 cm cell then.
fn water_swept_ul(wind_mm_s: i64) -> i64 {
    let h_m_um_s = water_surface_h(wind_mm_s) * 1_000 / 1_077; // mW → W ×1000, ÷ 1 077 J/(m³·K)
    h_m_um_s * FACE_MM2 * TICK.0 / 1_000_000
}
/// How fast mist drops fall through still air, µm/s: a drop 10 µm across at
/// its Stokes speed, v = 2ρ_w·g·r² / (9μ) = 2 × 1 000 × 9.81 × (5 µm)² /
/// (9 × 1.8×10⁻⁵ Pa·s) ≈ 3 mm/s. [Estimate: measured radiation fog shows a
/// secondary peak of true fog drops around 10 µm across, most particles
/// counted being smaller damp aerosol (Boutle et al. 2018, Atmos. Chem.
/// Phys., fig. 9b); drops twice as wide would settle four times as fast.]
pub const DROP_FALL_UM_S: i64 = 3_000;

/// A water surface fills a cell's floor, mm².
const WATER_SURFACE_MM2: i64 = FACE_MM2;

/// Daylight at which stomata are half as far open as in full sun, W/m²:
/// a leaf's conductance follows the light as f(K) = K·(1000 + K₀) /
/// (1000·(K + K₀)) with K the global irradiance in W/m² and K₀ = 104 W/m²,
/// 0 in the dark and 1 at 1 000 W/m² (Stewart 1988, Agric. For. Meteorol.
/// 43, 19, the Jarvis–Stewart light function used in many land-surface
/// models).
pub const STOMATA_K0_W_M2: i64 = 104;
/// A leaf holding less than this share of its tissue water (per mille of
/// `typical_moisture` × its dry mass) has lost its turgor: wilted past
/// recovery, dead or cured, its stomata no longer hold its water back and it
/// dries as any wet surface does. Grass leaves die at a relative water
/// content of roughly 30–50 %; cured grass (fv-plants keeps it at 150 ‰ of
/// its dry mass, an eighth of live grass's 1 200 ‰) is far below the line,
/// so it dries exactly as before.
pub const TURGID_PERMILLE: i64 = 500;

/// A living leaf's stomatal conductance in this much daylight, µm/s per
/// area of its whole surface ([`Stomata`]): from the dark value to the
/// full-light one along the light function (see [`STOMATA_K0_W_M2`]). Zero
/// for matter with no stomata. In integers: the CPU and fv-gpu's host work
/// it out the same way.
pub fn stomatal_um_s(st: Stomata, daylight_w_m2: i64) -> i64 {
    if !st.present() { return 0 }
    let k = daylight_w_m2.max(0);
    let open = (k * (1_000 + STOMATA_K0_W_M2) / (k + STOMATA_K0_W_M2)).min(1_000); // per mille
    (st.dark_um_s + (st.light_um_s - st.dark_um_s) * open / 1_000).max(0)
}

/// Water a living leaf's cell gives off below boiling this tick, µg, given
/// what a wet surface would give (`free`), when its stomata hold back its
/// tissue water. Water beyond the tissue's own (`typical_moisture` × dry
/// mass: rain or dew on the blades) leaves freely first, and a leaf that
/// is no longer turgid ([`TURGID_PERMILLE`]) gives off all its water freely.
/// The tissue's water leaves through the stomata as Fick's law gives it,
/// E = g_s·A·(ρ_sat(T_leaf) − ρ_air), with A the blades' surface and ρ_air
/// the vapour in the cell's own air: the leaf's resistance in series with
/// the canopy air's, which the transport supplies (Monteith's big-leaf
/// picture, as Penman–Monteith). The wet surface's rate stays an upper
/// bound: it stands for the blades' boundary layer, ~100 times as
/// conductive as open stomata.
/// `water` is the cell's liquid water, or its ice as that sublimates.
fn transpiration(c: &Cell, water: Mass, subs: &[Substance], t: &Tables, ts: Temperature, ml: i64, free: Mass, g_um_s: i64) -> Mass {
    let s = &subs[c.substance as usize];
    let tissue = (c.solid_mass().0 as i128 * s.typical_moisture as i128 / 1_000) as i64;
    if (water.0 as i128) * 1_000 < tissue as i128 * TURGID_PERMILLE as i128 { return free }
    let surface = free.0.min((water.0 - tissue).max(0));
    // Air swept through the open stomata in a tick, µL: µm/s × mm² × ms / 10⁶.
    let swept_ul = g_um_s as i128 * c.inner_surface_mm2(subs) as i128 * TICK.0 as i128 / 1_000_000;
    let air = c.gas[Gas::Vapour as usize].0 as i128 * 1_000 / ml.max(1) as i128; // µg/L
    let sat_l = t.saturated_at(ts) as i128;
    let through = (((sat_l - air).max(0) * swept_ul + 500_000) / 1_000_000) as i64;
    Mass(surface + through.min(free.0 - surface))
}

/// Heat transfer from a twig or blade to the gas flowing past it, in the
/// same units as `SURFACE_H_PER_SIGMA`. Hot gas rises through a fuel bed at
/// about √(g·l·ΔT/T) (see `transport::buoyant_churn`), and flow across a
/// cylinder of diameter d = 4/σ carries heat as Nu = 0.3 + 0.62·Re^½·Pr^⅓
/// (Churchill & Bernstein 1977, low-Re form, Pr ≈ 0.7), never below still
/// air's Nu = 2. Kinematic viscosity of air ν ≈ 1.5×10⁻⁵·(T/293 K)^1.75.
pub fn surface_h(sigma: i64, t_gas: Temperature, ambient: Temperature) -> i64 {
    if sigma <= 0 { return SURFACE_H_PER_SIGMA }
    // In integers (the same bits on any CPU or GPU): Re^½ = √v · √(d/ν),
    // the second factor from a table by whole kelvin (ν at T, never below
    // 250 K), the first an exact integer square root (v in mm/s, ×2¹⁶).
    let v = crate::transport::buoyant_churn(t_gas, ambient).max(0) as u64;
    let g = tables().surface_g_for(sigma)[crate::tables::k_index(t_gas.0.max(250_000))] as u128;
    let sqrt_v = crate::tables::isqrt(v << 32) as u128;
    // Nu = 0.3 + 0.62·Re^½·0.888, never below still air's 2, in units of 2⁻³².
    let nusselt = (1_288_490_189 + (sqrt_v * g >> 8)).max(2 << 32);
    // h·d/k = Nu and SURFACE_H_PER_SIGMA is h at Nu = 2 per unit σ: scale it, rounding to nearest.
    ((SURFACE_H_PER_SIGMA as u128 * nusselt + (1 << 32)) >> 33) as i64
}

/// Heat between a fine fuel's surface layer and its core, per kelvin (see
/// `react_inner`, where it is worked out).
pub fn blade_core(c: &Cell, subs: &[Substance]) -> Conductance {
    let s = &subs[c.substance as usize];
    let e = tables().heating_permille[(s.surface_per_volume as usize).min(crate::tables::MAX_SIGMA)];
    let sigma = c.sigma_seen(subs) as i128;
    let area = c.inner_surface_mm2(subs) as i128 * sigma / s.surface_per_volume.max(1) as i128;
    // A thin slab (thickness 2/σ, area A over both faces): k·σ·A, not a twig's quarter of it,
    // and 3 times that warming evenly, as `react_inner`'s opaque slab (bug 74).
    let quarters = if sigma > s.surface_per_volume as i128 { 12 } else { 1 };
    Conductance((s.conductivity as i128 * sigma * area * quarters * (1_000 - e) as i128 / (4_000 * 1_000)) as i64)
}

/// The reaction step in still air. (Called by itself, not by the sim's tick:
/// fat burns only if `World::fat_bricks` was set first, [`bricks_with_fat`].)
pub fn react(world: &mut World) { react_in(world, &crate::transport::Still) }

/// The reaction step, with the air moving as `vel` says (the sim passes
/// its flow): wind over open water speeds its evaporation.
pub fn react_in(world: &mut World, vel: &dyn crate::transport::FaceVelocity) {
    let t = tables();
    let lit = flame_reach(world);
    let near = bricks_near_fat(world);
    let burning = bricks_burning_fat(world, &near, t);
    world.run_phase(|w, b, out, _tally| {
        let base = b * BRICK_CELLS;
        let (ox, oy, oz) = w.brick_origin(b);
        let burns = burning.get(b).copied().unwrap_or(false);
        for l in 0..BRICK_CELLS {
            let c = if burns { burn_faces(w, &near, b, l, t) } else { w.cells[base + l] };
            let wind = if c.open_water() {
                let (lx, ly, lz) = World::local_xyz(l);
                wind_over(w, vel, (ox + lx) as i64, (oy + ly) as i64, (oz + lz) as i64)
            } else { 0 };
            // Plain air with nothing to react comes through unchanged.
            // (A generated world: the cell's own background, as its faces see it.)
            let ambient = if w.gen.is_some() { w.reference_cell(&c, oz + l / (crate::world::B * crate::world::B)).0 } else { w.ambient };
            out[l] = if inert_air(&c, &w.subs, t) { c } else {
                let (lx, ly, lz) = World::local_xyz(l);
                let touched = front_may_start(&c, &w.subs) && touches_ignition(w, [(ox + lx) as i64, (oy + ly) as i64, (oz + lz) as i64]);
                react_cell_beside(c, &w.subs, t, ambient, lit[base + l], wind, w.daylight_w_m2, touched)
            };
        }
    });
}

/// Whether `react_cell` would leave this cell exactly as it is: air with no
/// solid, water, ice or leftover solid heat, nothing that burns (fuel gas,
/// soot), no drops, not lit, and no more vapour than it holds at its
/// temperature (so no mist forms). Every step of the reaction needs one of
/// those, so for such a cell they all do nothing, and skipping them gives
/// the same bits. Most of the box is air like this.
fn inert_air(c: &Cell, subs: &[Substance], t: &Tables) -> bool {
    if c.substance != NONE || c.lit || c.solid_mass().0 != 0 || c.water.0 != 0 || c.ice.0 != 0 || c.solid_energy.0 != 0 { return false }
    if c.gas[Gas::Fuel as usize].0 != 0 || c.gas[Gas::Soot as usize].0 != 0 || c.gas[Gas::Droplets as usize].0 != 0 { return false }
    let ml = c.gas_volume_ml(subs);
    if ml <= 0 { return false }
    c.gas[Gas::Vapour as usize].0 <= t.saturated_at(c.gas_temperature()).saturating_mul(ml) / 1_000
}

/// Horizontal air speed through a cell, mm/s: the mean of its two faces'
/// speeds along x and along y, combined.
fn wind_over(w: &World, vel: &dyn crate::transport::FaceVelocity, x: i64, y: i64, z: i64) -> i64 {
    // (A flow's faces as carrying sees them: balanced inside partly closed blocks.)
    let f = |x, y, z, a| match vel.as_flow() { Some(fl) => fl.face_in(w, x, y, z, a), None => vel.face(x, y, z, a) };
    let u = (f(x - 1, y, z, 0) + f(x, y, z, 0)) / 2;
    let v = (f(x, y - 1, z, 1) + f(x, y, z, 1)) / 2;
    // Exact integer root: the same as the float one for every value here (< 2⁵²).
    crate::tables::isqrt((u * u + v * v) as u64) as i64
}

/// The lower flammability limit of the engine's fuel gas, µg per litre of
/// mixture. Lean limits sit at a nearly constant heat of combustion per
/// volume of mixture, about 1.9 MJ/m³ (the Burgess–Wheeler rule; Zabetakis
/// 1965, USBM Bulletin 627), so at the fuel gas's 16 MJ/kg
/// ([`GAS_CHEMICAL`]) the limit is 1.9 / 16 kg/m³ ≈ 119 g/m³. Le Chatelier's
/// rule on a CO-rich pyrolysis gas (CO 12.5 %, H₂ 4.0 %, CH₄ 5.0 % by
/// volume; Coward and Jones 1952, USBM Bulletin 503) gives about 110 g/m³.
pub const LFL_UG_PER_L: i64 = 119_000;

/// The thinnest sheet of mixture that can carry a flame, mm: the quenching
/// distance, about 2 mm for hydrocarbons and CO (Lewis and von Elbe,
/// *Combustion, Flames and Explosions of Gases*, 3rd ed. 1987).
pub const QUENCH_MM: i64 = 2;

/// Whether a cell's fuel gas could hold a flame sheet: its mean fuel gas
/// (µg a litre of the cell's gas) is at least the lower flammability limit
/// times the share of the cell the thinnest flame sheet fills
/// (`QUENCH_MM` / `CELL_MM`: 2 % at 10 cm, about 2 400 µg/L), and it has
/// oxygen. Below it, a trace of fuel gas (a plume's, far downwind) carries
/// no flame: the flame's reach doesn't run through it, and the levels don't
/// count it as fire.
#[inline]
pub fn flammable(c: &Cell, subs: &[Substance]) -> bool {
    let ml = c.gas_volume_ml(subs);
    ml > 0 && c.gas[Gas::Oxygen as usize].0 > 0
        && c.gas[Gas::Fuel as usize].0 as i128 * 1_000 * CELL_MM as i128 >= (LFL_UG_PER_L * QUENCH_MM) as i128 * ml as i128
}

/// Which cells' gas a flame can reach this tick, and the size of the eddies
/// that stir its fuel and air there, mm (zero: no flame reaches it).
///
/// Reach: gas that could hold a flame ([`flammable`]: fuel enough, and
/// oxygen), joined through such gas to a cell with fuel gas that lights
/// ([`flame_seed`]: hot gas or a hot fuel surface, see [`lights`]).
/// A flame is anchored to burning fuel and runs through the flammable gas
/// around it: a 10 cm cell's average says nothing of the flame sheet inside
/// it, and FDS has no ignition temperature for gas by default (its only test
/// is the critical flame temperature, which `react_cell` applies to each
/// cell).
///
/// Eddies: fuel and air in a fire are brought together by the plume's own
/// largest eddies, about the fire's characteristic diameter
/// D* = (Q/(ρ∞c_pT∞√g))^(2/5) (0.3 m for 50 kW), not by eddies the size of
/// a cell, which a 10 cm grid leaves under-resolved (FDS wants D*/Δ ≥ 4–16;
/// a 50 kW fire here has 3). So each joined patch of reached gas takes the
/// D* of the heat its flames could release this tick, never less than a
/// cell, and never more than the flame is thick through the cell: along each
/// horizontal axis, the share of each reached cell the flame fills (its heat
/// release against a flame's heat per volume) added up, the narrower of the
/// two. A long fire line a cell or two deep stirs on its depth, not its
/// length, and unburnt fuel the reach runs through (a grass bed holds traces
/// of fuel gas) adds next to no thickness.
pub fn flame_reach(world: &World) -> Vec<u32> {
    let n = world.cells.len();
    let burnable = |c: &Cell| flammable(c, &world.subs);
    let mut lit = vec![false; n];
    let mut queue = Vec::new();
    for i in 0..n {
        let c = &world.cells[i];
        if flame_seed(c, &world.subs) { lit[i] = true; queue.push(i) }
    }
    let xyz = |i: usize| {
        let ((ox, oy, oz), (lx, ly, lz)) = (world.brick_origin(i / BRICK_CELLS), World::local_xyz(i % BRICK_CELLS));
        [(ox + lx) as i64, (oy + ly) as i64, (oz + lz) as i64]
    };
    let step = |p: [i64; 3], axis: usize, dir: i64| {
        let mut p = p;
        p[axis] += dir;
        // (Not into a sparse pool's brick that isn't resident.)
        if world.inside(p[0], p[1], p[2]) { world.try_idx(p[0] as usize, p[1] as usize, p[2] as usize) } else { None }
    };
    // Spread to face neighbours that hold burnable gas (deterministic: a
    // cell's final state doesn't depend on the order it's reached in).
    let mut head = 0;
    while head < queue.len() {
        let i = queue[head];
        head += 1;
        let p = xyz(i);
        for axis in 0..3 { for dir in [-1i64, 1] {
            if let Some(j) = step(p, axis, dir) {
                if !lit[j] && burnable(&world.cells[j]) && world.cells[j].permeable(&world.subs) { lit[j] = true; queue.push(j) }
            }
        }}
    }
    let mut scale = vec![0u32; n];
    if queue.is_empty() { return scale }
    // Each joined patch: its cells, and the heat its flames could release.
    // Patches are found from the lowest index up, so the result doesn't
    // depend on the order the reach spread in.
    let t = tables();
    let mut seen = vec![false; n];
    let mut fill = vec![0i64; n];
    let mut reached: Vec<usize> = queue;
    reached.sort_unstable();
    let mut patch = Vec::new();
    for &s0 in &reached {
        if seen[s0] { continue }
        seen[s0] = true;
        patch.clear();
        patch.push(s0);
        let mut h = 0;
        while h < patch.len() {
            let i = patch[h];
            h += 1;
            let p = xyz(i);
            for axis in 0..3 { for dir in [-1i64, 1] {
                if let Some(j) = step(p, axis, dir) { if lit[j] && !seen[j] { seen[j] = true; patch.push(j) } }
            }}
        }
        // The release forecast at a cell's mixing overstates a big fire's
        // (its fuel and air meet more slowly than that), so it is forecast
        // once more at the D* that gives. µJ a tick → µW, then D* in cm from
        // the table.
        let dstar = |mix: u32| {
            let release: i128 = patch.iter().map(|&i| flame_release(&world.cells[i], &world.subs, mix).0 as i128).sum();
            let q = (release * 1_000 / TICK.0 as i128).min(i64::MAX as i128) as i64;
            (t.dstar_q_uw.partition_point(|&e| e <= q).max(1) as i64 - 1) * 10
        };
        let first = dstar(CELL_MM as u32);
        let dstar_mm = if first > CELL_MM { dstar(first as u32) } else { first };
        if dstar_mm <= CELL_MM { for &i in &patch { scale[i] = CELL_MM as u32 } continue }
        // The share of each cell the flame fills, per mille.
        for &i in &patch {
            let c = &world.cells[i];
            let ml = c.gas_volume_ml(&world.subs).max(1) as i128;
            fill[i] = (flame_release(c, &world.subs, CELL_MM as u32).0 as i128 * 1_000 / (crate::transport::FLAME_UJ_PER_ML as i128 * ml)).min(1_000) as i64;
        }
        for &i in &patch {
            let p = xyz(i);
            // The flame's thickness through this cell, the narrower way, µm·1000 → mm.
            let mut width = i64::MAX;
            for axis in 0..2 {
                let mut thick = fill[i];
                for dir in [-1i64, 1] {
                    let mut q = p;
                    while let Some(j) = step(q, axis, dir) {
                        if !lit[j] || thick * CELL_MM / 1_000 >= dstar_mm { break }
                        thick += fill[j];
                        q[axis] += dir;
                    }
                }
                width = width.min(thick * CELL_MM / 1_000);
            }
            scale[i] = dstar_mm.min(width).max(CELL_MM) as u32;
        }
    }
    // The GPU keeps whether a solid at ignition touches a cell
    // ([`touches_ignition`]) in the top bit of this word: a reach never
    // gets that high (D* is at most the eddy table's last entry).
    debug_assert!(scale.iter().all(|&s| s & TOUCHES_IGNITION_BIT == 0), "a flame reach past {} mm", TOUCHES_IGNITION_BIT - 1);
    scale
}

/// The bit of the GPU's reach word that says a solid at ignition touches the
/// cell (react.wgsl's TOUCHES_IGNITION): above any reach, in mm.
pub const TOUCHES_IGNITION_BIT: u32 = 1 << 31;
const _: () = assert!(((crate::tables::MAX_EDDY_CM as u64 * 10) as u64) < TOUCHES_IGNITION_BIT as u64 && (CELL_MM as u64) < TOUCHES_IGNITION_BIT as u64);

/// Whether the flame's reach starts at this cell ([`flame_reach`]): its gas
/// holds fuel and oxygen, and something in it lights them.
pub fn flame_seed(c: &Cell, subs: &[Substance]) -> bool {
    c.gas[Gas::Fuel as usize].0 > 0 && c.gas[Gas::Oxygen as usize].0 > 0 && lights(c, subs)
}

/// Share of a flammable mix that burns per tick with eddies of `scale` mm
/// (see [`flame_reach`]): a cell's own mixing up to a cell.
pub fn mixing_at(scale: u32) -> Fraction {
    if scale as i64 <= CELL_MM { return MIXING }
    let t = tables();
    t.mixing_by_cm[((scale / 10) as usize).min(crate::tables::MAX_EDDY_CM)]
}

/// Fine fuel (grass, twigs, leaves): a fuel bed air blows through, whose
/// flame front works across a cell rather than lighting it whole. Not a
/// dense solid that has burnt porous.
pub fn fine_fuel(c: &Cell, subs: &[Substance]) -> bool { subs[c.substance as usize].permeable && c.substance != NONE }

/// The heat that brings a fine-fuel cell's heated share from the
/// surroundings' temperature to ignition, the water it holds boiled off:
/// Rothermel's heat of preignition ρ_b·ε·Q_ig over the cell, µJ.
pub fn ignite_energy(c: &Cell, subs: &[Substance], ambient: Temperature) -> i64 {
    let skin = c.skin_capacity(subs);
    let water = (c.water.0 as i128 * skin.0 as i128 / c.solid_capacity(subs).0.max(1) as i128) as i64;
    ((skin * (IGNITION - ambient)).0.max(0) + (Mass(water) * LATENT_HEAT_AT_BOILING).0).max(1)
}

/// The heat that brings a fine-fuel cell's heated share from the
/// surroundings' temperature to boiling and drives off the water it holds:
/// [`ignite_energy`] stopped at [`BOIL`], µJ. A pilot flame lights fuel only
/// once its surface holds this ([`skin_dry`]).
pub fn boil_off_energy(c: &Cell, subs: &[Substance], ambient: Temperature) -> i64 {
    let skin = c.skin_capacity(subs);
    let water = (c.water.0 as i128 * skin.0 as i128 / c.solid_capacity(subs).0.max(1) as i128) as i64;
    ((skin * (BOIL - ambient)).0.max(0) + (Mass(water) * LATENT_HEAT_AT_BOILING).0).max(1)
}

/// The heat a cell's surface holds above the surroundings, µJ (what
/// [`front_held`] shares out).
pub fn skin_held(c: &Cell, subs: &[Substance], ambient: Temperature) -> i64 { (c.skin - c.skin_capacity(subs) * ambient).0.max(0) }

/// Whether the heat in a fuel's surface has covered warming it to boiling
/// and driving off the water in it: until then it gives off no gas for a
/// pilot flame to light (bug 94, lead 29 Dec).
pub fn skin_dry(c: &Cell, subs: &[Substance], ambient: Temperature) -> bool { skin_held(c, subs, ambient) >= boil_off_energy(c, subs, ambient) }

/// A flame front works into fine fuel as the fuel takes in heat, whatever
/// brings it (a flame touching it, hot gas, radiation, its own flame).
/// Heated from one side, fuel reaches ignition a slab at a time, so the
/// share reached is the heat the fuel holds above the surroundings over the
/// heat that brings all of it to ignition (the water still in it boiled
/// off): Rothermel's spread, R = I_p/(ρ_b·ε·Q_ig), cell by cell, with the
/// sim's own fluxes as I_p. Net heat, so cooling counts against it; but a
/// front never goes back (what has caught keeps burning).
pub fn advance_front(c: &mut Cell, subs: &[Substance], ambient: Temperature) {
    // A front with no `caught` (from a version 9 save, which didn't keep
    // one, by whichever path its cell came) takes the fuel it holds now.
    catch_old_front(c, subs);
    if c.front >= FRONT_FULL || !fine_fuel(c, subs) || c.solid[VOLATILE].0 <= 0 { return }
    if let Some(share) = front_held(c, subs, ambient) {
        if share == 0 { return }
        if c.front == 0 { c.caught = caught_share(c, subs) }
        // The share of what it caught with that is lit: what has burnt, and
        // the share of what is left that the heat held could light.
        let had = had_volatile(c, &subs[c.substance as usize]).max(1);
        let left = c.solid[VOLATILE].0;
        let lit = (((had - left) as i128 * FRONT_FULL as i128 + left as i128 * share as i128) / had as i128).min(FRONT_FULL as i128) as u16;
        c.front = c.front.max(lit)
    }
}

/// The volatile matter a fine-fuel cell holds, as a share of a full cell's
/// out of `FRONT_FULL` (rounded up, at least one; a fuller cell counts as
/// full): what [`Cell::caught`] keeps when its front first appears.
fn caught_share(c: &Cell, subs: &[Substance]) -> u16 {
    let full = full_volatile(&subs[c.substance as usize]).max(1);
    ((c.solid[VOLATILE].0 as i128 * FRONT_FULL as i128 + full as i128 - 1) / full as i128).clamp(1, FRONT_FULL as i128) as u16
}

/// A cell from a version 9 checkpoint, burning in fine fuel with no
/// `caught` (it didn't keep one): given the fuel it holds now, so it burns
/// on to the end at the rate of what is left (at its next reaction:
/// [`advance_front`]).
fn catch_old_front(c: &mut Cell, subs: &[Substance]) {
    if c.front > 0 && c.caught == 0 && fine_fuel(c, subs) && c.solid[VOLATILE].0 > 0 { c.caught = caught_share(c, subs) }
}

/// The volatile matter a fine-fuel cell held when its front caught (what
/// it holds now, with no front), µg.
fn had_volatile(c: &Cell, s: &Substance) -> i64 {
    if c.front > 0 && c.caught > 0 { ((full_volatile(s) as i128 * c.caught as i128 / FRONT_FULL as i128) as i64).max(c.solid[VOLATILE].0) } else { c.solid[VOLATILE].0 }
}

/// A full cell's volatile matter, µg.
fn full_volatile(s: &Substance) -> i64 { s.full_mass.0 * s.composition[VOLATILE] / 1_000 }

/// The thinnest share of a fine-fuel cell that can catch (see [`front_held`]).
fn slab_share(s: &Substance) -> i128 {
    let beta_sigma = (s.surface_per_volume as i128 * (1_000_000_000 - s.porosity.0 as i128 * 1_000_000_000 / (1u128 << 32) as i128) / 1_000_000_000).max(1);
    (FRONT_FULL as i128 * 1_000 / (beta_sigma * CELL_MM as i128)).min(FRONT_FULL as i128)
}

/// The share of a fine-fuel cell the heat its surface holds could bring to
/// ignition, if that is at least the thinnest slab that can catch (see
/// [`advance_front`]); `None` below it.
fn front_held(c: &Cell, subs: &[Substance], ambient: Temperature) -> Option<u16> {
    let skin = c.skin_capacity(subs);
    let held = (c.skin - skin * ambient).0.max(0);
    let need = ignite_energy(c, subs, ambient);
    // Heat soaks into a fuel bed over about 1/(σβ), the depth at which its
    // particles' surface per volume has met the heat (σβ: surface per
    // volume of the bed): no thinner slab than that can be brought to
    // ignition, so no front until the heat held could light that much.
    let slab = slab_share(&subs[c.substance as usize]);
    let share = (held as i128 * FRONT_FULL as i128 / need as i128).min(FRONT_FULL as i128);
    (share >= slab).then_some(share as u16)
}

/// Whether a cell can light burnable gas: its gas is past ignition, or it
/// holds fuel whose surface is (a burning or glowing surface is a pilot).
pub fn lights(c: &Cell, subs: &[Substance]) -> bool {
    c.lit
        || (c.front > 0 && c.solid[VOLATILE].0 > 0 && fine_fuel(c, subs))
        || (c.gas_capacity().0 > 0 && c.gas_temperature() >= IGNITION)
        || (c.solid[VOLATILE].0 + c.solid[CHAR].0 > 0 && c.surface_temperature(subs) >= IGNITION)
}

/// Fresh-air oxygen for a gas volume, µg.
#[inline]
fn fresh_o2(ml: i64) -> i64 { FRESH_AIR[Gas::Oxygen as usize].0 * ml / CELL_VOLUME_ML }

/// Moves the sensible heat of `m` (specific heat `sh`, at `t`) from the
/// solid store to the gas store, as that matter leaves the solid.
#[inline]
fn solid_to_gas(c: &mut Cell, subs: &[Substance], m: Mass, sh: SpecificHeat, t: Temperature) {
    let e = (m * sh) * t;
    *c.surface_store(subs) -= e;
    c.energy += e;
}

/// Water moving between a solid's surface layer and its core as `dm`
/// leaves (or, negative, joins) the store `skin` names. The solid's water is
/// spread through it, so its heat capacity is shared by the surface layer
/// and the core in the solid's own proportion (the surface's share f of
/// `solid_capacity`): water leaving the surface takes away f of its own
/// capacity from the surface and 1 − f from the core. So the core's share
/// of that water comes out to the surface (replacing what leaves) with its
/// heat at the core's temperature, and the core's temperature doesn't move
/// (and the other way round for water leaving from the core, or joining
/// the surface as dew). Without this, the store that wasn't touched kept
/// the energy of water it no longer held and heated (a wet log's surface
/// at 635 °C while its core boiled), and the boiling store fell below
/// 100 °C. Call before `water` changes.
fn water_moves(c: &mut Cell, subs: &[Substance], dm: Mass, skin: bool) { moves(c, subs, dm, skin, WATER_SPECIFIC_HEAT) }

/// [`water_moves`] for matter of specific heat `sh` (ice: [`ICE_SPECIFIC_HEAT`]).
fn moves(c: &mut Cell, subs: &[Substance], dm: Mass, skin: bool, sh: SpecificHeat) {
    let (cs, ct) = (c.skin_capacity(subs).0, c.solid_capacity(subs).0);
    if cs <= 0 || ct <= 0 || dm.0 == 0 { return }
    let water = dm * sh;
    // The other store's share of this water's capacity, at its temperature.
    let q = if skin {
        let e = water * c.solid_temperature(subs);
        Energy(mul_div(e.0, ct - cs, ct) as i64)
    } else {
        let e = water * c.surface_temperature(subs);
        Energy(mul_div(e.0, cs, ct) as i64)
    };
    // Leaving the surface: the core's share comes out to it; leaving the core: the surface's goes in.
    if skin { c.solid_energy -= q; c.skin += q } else { c.skin -= q; c.solid_energy += q }
}

/// Water inside a solid boils off with the core's heat.
fn boil_from_core(c: &mut Cell, subs: &[Substance], dm: Mass, t: Temperature) {
    if dm.0 <= 0 { return }
    water_moves(c, subs, dm, false);
    let e = (dm * GAS_SPECIFIC_HEAT[Gas::Vapour as usize]) * t + dm * LATENT_HEAT_VAPOUR;
    c.water -= dm;
    c.gas[Gas::Vapour as usize] += dm;
    c.solid_energy -= e;
    c.energy += e;
}

/// Ice melts at 0 °C.
pub const MELT: Temperature = Temperature(273_150);
/// Nothing freezes in a store colder than this: below 113.04 K water's heat
/// (c_w·T) is less than its ice's with what freezing books as chemical energy,
/// so it would take heat, down past 0 K. (No store gets so cold but by some
/// other fault.)
pub const FREEZES_ABOVE: Temperature = Temperature(114_000);

/// `dm` of a cell's water freezes (negative: `−dm` of its ice melts) in the
/// store `skin` names. Water and ice are spread through the solid as
/// `water_moves` has it, so the capacity freezing takes away (c_w − c_ice
/// a µg) comes off the surface layer and the core in the solid's own
/// proportion: the other store's share of it moves to this store with its
/// heat at its own temperature, and that store's temperature doesn't move.
/// This store pays the ice's chemical energy ([`ice_chemical`]), which
/// leaves it L_f a µg warmer at 0 °C than the water's sensible heat alone:
/// the latent heat of freezing. The books are exact by construction.
pub fn freeze(c: &mut Cell, subs: &[Substance], dm: Mass, skin: bool) {
    if dm.0 == 0 { return }
    let (cs, ct) = (c.skin_capacity(subs).0, c.solid_capacity(subs).0);
    let lost = dm * SpecificHeat(WATER_SPECIFIC_HEAT.0 - ICE_SPECIFIC_HEAT.0);
    let k = ice_chemical(c.ice + dm) - ice_chemical(c.ice);
    if cs > 0 && ct > 0 {
        if skin {
            let q = Energy(mul_div((lost * c.solid_temperature(subs)).0, ct - cs, ct) as i64);
            c.solid_energy -= q;
            c.skin += q - k;
        } else {
            let q = Energy(mul_div((lost * c.surface_temperature(subs)).0, cs, ct) as i64);
            c.skin -= q;
            c.solid_energy += q - k;
        }
    } else {
        c.solid_energy -= k;
    }
    c.water -= dm;
    c.ice += dm;
}

/// Water freezes in a store below 0 °C and ice melts in one above it, each
/// toward 0 °C and never past it: the store holds at 0 °C while the latent
/// heat is paid (the enthalpy method, as Voller & Cross 1981, within a
/// cell; no supercooling). The surface layer first, then the core (all of
/// the solid without a surface layer); the surface's own share of the
/// water or ice is what it can freeze or melt.
pub fn freeze_and_melt(c: &mut Cell, subs: &[Substance]) {
    if c.water.0 == 0 && c.ice.0 == 0 { return }
    // Nearly every wet cell, nearly always: no ice, and both stores at 0 °C
    // or above (E ≥ C·T_melt, without the division a temperature takes).
    if c.ice.0 == 0 {
        let ct = c.solid_capacity(subs).0;
        let cs = c.skin_capacity(subs).0;
        let warm = |e: Energy, cap: i64| e.0 as i128 * 1_000_000 >= cap as i128 * MELT.0 as i128;
        if cs >= 0 && ct > cs && warm(c.skin, cs) && warm(c.solid_energy, ct - cs) { return }
    }
    for skin in [true, false] {
        let (cs, ct) = (c.skin_capacity(subs).0, c.solid_capacity(subs).0);
        if skin && cs <= 0 { continue }
        let t_of = |d: &Cell| if skin { d.surface_temperature(subs) } else { d.solid_temperature(subs) };
        let t0 = t_of(c);
        let cap = if skin { cs } else { ct - cs.max(0) };
        // L_f a µg: the store's heat beyond 0 °C over it is about what freezes or melts.
        let guess = (HeatCapacity(cap) * Temperature((MELT.0 - t0.0).abs())).0 / LATENT_HEAT_FUSION.0.max(1);
        let share = |m: i64| if skin { mul_div(m, cs, ct.max(1)) as i64 } else { m };
        if t0 < MELT && t0 > FREEZES_ABOVE && c.water.0 > 0 {
            let most = share(c.water.0).max(1).min(c.water.0);
            // (Freezing gives up latent heat, so it never cools a store.)
            let ok = |m: i64| { let mut d = *c; freeze(&mut d, subs, Mass(m), skin); let t = t_of(&d); t <= MELT && t >= t0 };
            let g = guess.clamp(0, most);
            let dm = if ok(g) && (g == most || !ok(g + 1)) { g } else { largest(most, ok) };
            freeze(c, subs, Mass(dm), skin);
        } else if t0 > MELT && c.ice.0 > 0 {
            let most = share(c.ice.0).max(1).min(c.ice.0);
            // (Melting takes latent heat: it never warms a store.)
            let ok = |m: i64| { let mut d = *c; freeze(&mut d, subs, Mass(-m), skin); let t = t_of(&d); t >= MELT && t <= t0 };
            let g = guess.clamp(0, most);
            let dm = if ok(g) && (g == most || !ok(g + 1)) { g } else { largest(most, ok) };
            freeze(c, subs, Mass(-dm), skin);
        }
    }
}

/// The largest `m` in `0..=hi` for which `ok(m)` holds, given that it holds
/// for every value below one where it holds (and for 0): by bisection.
fn largest(hi: i64, ok: impl Fn(i64) -> bool) -> i64 {
    let (mut lo, mut hi) = (0, hi.max(0));
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if ok(mid) { lo = mid } else { hi = mid - 1 }
    }
    lo
}

/// What the surface store ([`Cell::surface_store`]) holds now, µJ.
fn surface_now(c: &Cell, subs: &[Substance]) -> i64 {
    if c.skin_capacity(subs).0 > 0 { c.skin.0 } else if c.has_solid() { c.solid_energy.0 } else { c.energy.0 }
}

/// Water leaves the solid as vapour at the surface's temperature: the
/// vapour's sensible heat (as steam) and its latent heat come out of the
/// solid's store and go into the gas's. The water's own extra heat capacity
/// stays with the solid.
fn evaporate(c: &mut Cell, subs: &[Substance], dm: Mass, ts: Temperature) {
    // No more than the surface's store can pay for: each µg takes its
    // vapour's heat c_v·ts and the latent L₀ from it (here rounded up, so
    // the store never goes below zero), and `water_moves` only adds to it.
    // Without this, one explicit step could take off all the water a tiny
    // wet tuft's surface holds (its rate is set by the room in the cell's
    // air, not by the tuft's size), and that costs about twice the heat the
    // surface holds above 0 K: ~3.7 J a gram of water against ~1.8 J.
    let store = surface_now(c, subs);
    // Each µg takes no less than its own share of the store it leaves
    // (c_w·ts): past ~985 K the vapour's heat and latent together are the
    // smaller, and every µg that left concentrated what it left behind, so
    // the last microgram of a boiling puddle kept the heat of all that had
    // boiled (bug 35). The spare heat leaves with the vapour (hotter steam).
    let vap_pay = LATENT_HEAT_VAPOUR.0 + (GAS_SPECIFIC_HEAT[Gas::Vapour as usize].0 * ts.0.max(0) + 999_999) / 1_000_000;
    let pay = vap_pay.max((WATER_SPECIFIC_HEAT.0 * ts.0.max(0) + 999_999) / 1_000_000);
    // When the last of water that owns its whole store (no solid, no ice) leaves,
    // all of the store goes with it: the per-µg floor of the cap below left
    // one microgram holding the rest of a boiled puddle's heat (bug 35).
    let all = c.solid_mass().0 == 0 && c.ice.0 == 0 && dm >= c.water && store.max(0) >= c.water.0.saturating_mul(vap_pay);
    let dm = if all { c.water } else { dm.min(Mass(store.max(0) / pay)) };
    if dm.0 <= 0 { return }
    water_moves(c, subs, dm, true);
    let vapour = (dm * GAS_SPECIFIC_HEAT[Gas::Vapour as usize]) * ts + dm * LATENT_HEAT_VAPOUR;
    let e = if all { Energy(store) } else { Energy(vapour.0.max(((dm * WATER_SPECIFIC_HEAT) * ts).0)) };
    // The store is taken before the water leaves: with the water already
    // gone, the last evaporation's store was the gas's own, so the heat it
    // should have taken stayed stranded in the empty solid store (bug 35).
    *c.surface_store(subs) -= e;
    c.energy += e;
    c.water -= dm;
    c.gas[Gas::Vapour as usize] += dm;
}

/// Ice leaves the solid as vapour at the surface's temperature
/// (sublimation), as [`evaporate`]: the store pays the vapour's heat and
/// L₀, and the ice's chemical energy ([`ice_chemical`]) comes back to it,
/// so sublimating takes L_v + L_f a µg, by construction.
fn sublimate(c: &mut Cell, subs: &[Substance], dm: Mass, ts: Temperature) {
    let store = surface_now(c, subs);
    let pay = LATENT_HEAT_VAPOUR.0 - ICE_CHEMICAL_FLOOR + (GAS_SPECIFIC_HEAT[Gas::Vapour as usize].0 * ts.0.max(0) + 999_999) / 1_000_000;
    let dm = dm.min(Mass(store.max(0) / pay.max(1))).min(c.ice);
    if dm.0 <= 0 { return }
    moves(c, subs, dm, true, ICE_SPECIFIC_HEAT);
    let e = (dm * GAS_SPECIFIC_HEAT[Gas::Vapour as usize]) * ts + dm * LATENT_HEAT_VAPOUR;
    let back = ice_chemical(c.ice) - ice_chemical(c.ice - dm);
    *c.surface_store(subs) -= e - back;
    c.energy += e;
    c.ice -= dm;
    c.gas[Gas::Vapour as usize] += dm;
}

/// Vapour condenses onto the surface (dew): it leaves the gas with its heat
/// as steam at the gas's temperature and its latent heat, both of which go
/// into the surface's store, so the gas keeps its temperature.
fn condense(c: &mut Cell, subs: &[Substance], dm: Mass) {
    if dm.0 <= 0 { return }
    water_moves(c, subs, Mass(-dm.0), true);
    let e = (dm * GAS_SPECIFIC_HEAT[Gas::Vapour as usize]) * c.gas_temperature() + dm * LATENT_HEAT_VAPOUR;
    c.gas[Gas::Vapour as usize] -= dm;
    c.water += dm;
    c.energy -= e;
    *c.surface_store(subs) += e;
}

/// The heat (µJ) each µg of a cell's volatile matter takes from its
/// surface as it leaves as gas at the surface's temperature: its own heat
/// c·ts (rounded up) and the chemical energy the gas holds beyond the solid's.
pub fn gasify_pay(c: &Cell, subs: &[Substance]) -> i64 {
    let s = &subs[c.substance as usize];
    let ts = leaving_at(c, subs, c.surface_temperature(subs));
    (GAS_CHEMICAL[Gas::Fuel as usize].0 - s.volatile_chemical.0).max(0) + (s.specific_heat.0 * ts.0.max(0) + 999_999) / 1_000_000 + dry_pay(c, subs, ts)
}

/// The temperature gas leaves a cell's solid at, its surface at `ts`: in
/// fine fuel with a front, the front's share's, at ignition at least (that
/// share was brought to ignition to burn, and its heat goes with it, so the
/// heat held that lit it is spent and the next share needs heat anew).
fn leaving_at(c: &Cell, subs: &[Substance], ts: Temperature) -> Temperature {
    let _ = (c, subs); ts
}

/// In fine fuel, the heat (µJ, rounded up) per µg of volatile matter that
/// boils off the water it held as it goes, at surface temperature `ts`. A
/// share of a fuel bed burns only dry: Rothermel's heat of preignition, by
/// which its front's share is reached ([`front_held`]), counts the heat
/// that boils that share's water, so the water must go when it burns, or
/// the same heat boils it again every tick. Wet fuel pays for its water as
/// it burns: moss at eight times its weight in water can't keep its
/// surface hot enough to go on, grass at its own weight can.
fn dry_pay(c: &Cell, subs: &[Substance], ts: Temperature) -> i64 {
    if !fine_fuel(c, subs) || c.water.0 <= 0 || c.solid[VOLATILE].0 <= 0 { return 0 }
    let per = LATENT_HEAT_VAPOUR.0 as i128 + (GAS_SPECIFIC_HEAT[Gas::Vapour as usize].0 as i128 * ts.0.max(0) as i128 + 999_999) / 1_000_000;
    let v = c.solid[VOLATILE].0 as i128;
    ((c.water.0 as i128 * per + v - 1) / v) as i64
}

/// The heat a cell's surface store holds above the surroundings' temperature
/// (µJ, below zero when colder).
fn surface_above(c: &Cell, subs: &[Substance], ambient: Temperature) -> i64 {
    let cap = if c.skin_capacity(subs).0 > 0 { c.skin_capacity(subs) } else if c.has_solid() { c.solid_capacity(subs) } else { c.gas_capacity() };
    surface_now(c, subs) - (cap * ambient).0
}

/// Burnable gas a cell's solid gives off this tick, at its surface's
/// temperature, within the two measured caps (see `react_cell`).
pub fn pyrolysis_rate(c: &Cell, subs: &[Substance], t: &Tables) -> Mass {
    let s = &subs[c.substance as usize];
    if c.solid[VOLATILE].0 <= 0 { return Mass(0) }
    let full = full_volatile(s);
    let fine = fine_fuel(c, subs);
    let cap = if c.permeable(subs) {
        // A fuel bed burns away over the residence time from what it held
        // when it caught (what it holds now, if it hasn't): a tuft at a
        // tuft's rate, a scrap at a scrap's, a half-burnt tuft on at the
        // rate it caught at, each to the end on time (WO31 bug 65: at a
        // full cell's rate a scrap went in a tick or two).
        let had = had_volatile(c, s);
        (had as i128 * s.surface_per_volume.max(1) as i128 * TICK.0 as i128 / (RESIDENCE_S_PER_SIGMA as i128 * 1_000)) as i64
    } else {
        // ρ × face area × depth charred per tick: full mass × (β·dt / edge)
        (full as i128 * CHAR_UM_PER_MIN as i128 * TICK.0 as i128 / (60_000i128 * CELL_MM as i128 * 1_000)) as i64
    };
    let kinetic = t.pyrolysis[k_index(c.surface_temperature(subs).0)].of_mass(c.solid[VOLATILE]).min(Mass(cap.max(1)));
    // The fuel a fine-fuel cell's front has lit burns over the residence
    // time, whatever the cell's average surface temperature says, until it
    // has all burnt: the front marks fuel lit, as a share of what the cell
    // held when it caught, and what has gone since is the lit fuel burnt.
    // More burns only as heat lights more (`advance_front`). (At the
    // front's share of the rate for as long as any fuel was left, a front
    // a trace of flame had lit 3 % of went on burning cool grass and moss
    // to the end: WO31 bugs 48b and 66.)
    let reached = if fine && c.front > 0 {
        let had = had_volatile(c, s);
        let lit = (had as i128 * c.front as i128 / FRONT_FULL as i128) as i64;
        let unburnt = lit - (had - c.solid[VOLATILE].0).max(0);
        Mass((cap as i128 * c.front as i128 / FRONT_FULL as i128).min(unburnt.max(0) as i128) as i64)
    } else { Mass(0) };
    kinetic.max(reached).min(c.solid[VOLATILE])
}

/// Whether a flame holds in a cell's gas, how much fuel it could burn (as
/// much as its oxygen allows) and the temperature it burns at (see the flame
/// step in `react_inner`). Needs fuel, oxygen and open gas.
fn flame_holds(c: &Cell, subs: &[Substance], pilot: bool) -> (bool, i64, Temperature) {
    let (fuel, o2) = (Gas::Fuel as usize, Gas::Oxygen as usize);
    let tg = c.gas_temperature();
    let could = c.gas[fuel].0.min(c.gas[o2].0 * 1_000 / O2_PER_FUEL);
    // The flame sheet holds fuel and just the air it needs to burn, with
    // whatever that air carries along (nitrogen, and in a smoky cell,
    // smoke): FDS checks that mix, not the cell's average, which at 10 cm
    // is always too thin to burn.
    let o2_needed = could as i128 * O2_PER_FUEL as i128 / 1_000;
    let air_cap = (c.gas_capacity() - c.gas[fuel] * GAS_SPECIFIC_HEAT[fuel]).0 as i128;
    let sheet_cap = (Mass(could) * GAS_SPECIFIC_HEAT[fuel]).0 as i128 + air_cap * o2_needed / c.gas[o2].0.max(1) as i128;
    let rise = Mass(could) * GAS_CHEMICAL[fuel] / HeatCapacity(sheet_cap.max(1) as i64);
    // Gas coming off a hot surface ignites at that surface (a flame
    // anchored to the fuel), so the reaction runs at the hotter of the gas
    // and the solid it's leaving.
    let anchored = if c.has_solid() { tg.max(c.surface_temperature(subs)) } else { tg };
    let holds = (anchored >= IGNITION || pilot) && tg.0 + rise.0 >= CRITICAL_FLAME.0;
    (holds, could, anchored)
}

/// What a cell shows its neighbours for fat burning at a face
/// ([`face_burn`]), from its state as the reaction starts.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Beside {
    /// Neither.
    Closed,
    /// Hot fat: the vapour (µg) each open face can give off this tick, its
    /// surface temperature (mK, at most [`BESIDE_MAX_K`]) and its substance.
    Fat { offer: i64, ts: i64, substance: u8 },
    /// Open air: a twelfth of its oxygen (µg), half of it over six faces, so
    /// however many burn, it never runs out and the gas has some to burn with.
    Air { o2: i64 },
}
/// 16 000 K, in mK: the temperature is packed in 24 bits on the GPU.
pub const BESIDE_MAX_K: i64 = 16_000_000;

/// Matter richer than the burnable gas can carry (`Substance::vapour_burn`:
/// fat) burns in the air beside it. Its vapour comes off each open face as
/// fast as hot matter gives off gas anywhere ([`pyrolysis_rate`], whose
/// limit for a dense solid is one face charring), paid for by its surface,
/// and goes straight into the open air there. In that air the part of its
/// energy the gas can't hold is released, with the oxygen that takes; the
/// rest is burnable gas, which burns as any other does.
///
/// In the cell itself it couldn't burn: a litre of fat has room for a few
/// milligrams of oxygen, a hundredth of what its surface burns in a tick.
///
/// What crosses a face depends only on the two cells it joins, as they were
/// before the reaction, so each side works out the same amount by itself
/// ([`face_burn`]), in any order, on the CPU or the GPU.
///
/// Labelled gaps: the most a face gives off is wood's charring speed on
/// fat's density, not a measured rate for fat; where no open air touches
/// it, or that air has no oxygen, it gives off nothing (real fat boils off
/// regardless, and flares further away); it doesn't melt, run or drip; and
/// once lit it burns on by itself, as a log does here, where real body fat
/// goes out without a wick or heat from outside (DeHaan et al. 1999).
pub fn beside(c: &Cell, subs: &[Substance], t: &Tables) -> Beside {
    let s = &subs[c.substance as usize];
    if s.vapour_burn[0] > 0 && c.solid[VOLATILE].0 > 0 {
        let ts = c.surface_temperature(subs).0.clamp(0, BESIDE_MAX_K);
        // The surface pays the leaving matter's own heat (rounded up).
        let pay = (s.specific_heat.0 * ts + 999_999) / 1_000_000;
        let offer = pyrolysis_rate(c, subs, t).0.min(surface_now(c, subs).max(0) / pay.max(1) / 6).min(c.solid[VOLATILE].0 / 6);
        return if offer > 0 { Beside::Fat { offer, ts, substance: c.substance } } else { Beside::Closed };
    }
    if c.has_solid() || !c.permeable(subs) || c.gas[Gas::Oxygen as usize].0 < 12 { return Beside::Closed }
    Beside::Air { o2: c.gas[Gas::Oxygen as usize].0 / 12 }
}

/// The vapour (µg) that crosses the face between fat offering `offer` and
/// air with `o2` for it.
#[inline]
pub fn face_burn(offer: i64, o2: i64, s: &Substance) -> i64 { offer.min(o2 * 1_000 / s.vapour_burn[0]) }

/// Cell `l` of brick `b` once this tick's fat vapour has crossed its faces.
/// `near`: the bricks where fat may burn ([`bricks_near_fat`]). A face into
/// any other is left alone, here and on its other side, so the books close
/// and the GPU agrees whatever the list says, even one out of date.
pub fn burn_faces(w: &World, near: &[bool], b: usize, l: usize, t: &Tables) -> Cell {
    let mut c = w.cells[b * BRICK_CELLS + l];
    let subs = &w.subs;
    let me = beside(&c, subs, t);
    if me == Beside::Closed { return c }
    let (ox, oy, oz) = w.brick_origin(b);
    let (lx, ly, lz) = World::local_xyz(l);
    let core_before = { let mut d = c; d.water = Mass(0); d.ice = Mass(0); d.core_capacity(subs) };
    let mut lost = 0;
    for k in 0..6 {
        let mut q = [(ox + lx) as i64, (oy + ly) as i64, (oz + lz) as i64];
        q[k / 2] += if k % 2 == 0 { -1 } else { 1 };
        if !w.inside(q[0], q[1], q[2]) { continue }
        let Some(j) = w.try_idx(q[0] as usize, q[1] as usize, q[2] as usize) else { continue };
        // Both sides or neither: a brick this phase doesn't step, or doesn't
        // look for fat in, can't take its part.
        if !near[j / BRICK_CELLS] || !w.sleep.is_awake(j / BRICK_CELLS) || (w.any_skip && w.skip[j / BRICK_CELLS]) { continue }
        match (me, beside(&w.cells[j], subs, t)) {
            (Beside::Fat { offer, ts, substance }, Beside::Air { o2 }) => {
                let s = &subs[substance as usize];
                let m = face_burn(offer, o2, s);
                lost += m;
                c.solid[VOLATILE].0 -= m;
                *c.surface_store(subs) -= Mass(m) * s.specific_heat * Temperature(ts);
            }
            (Beside::Air { o2 }, Beside::Fat { offer, ts, substance }) => {
                let s = &subs[substance as usize];
                let m = face_burn(offer, o2, s);
                let (used, made) = (m * s.vapour_burn[0] / 1_000, m * s.vapour_burn[1] / 1_000);
                c.gas[Gas::Oxygen as usize].0 -= used;
                c.gas[Gas::CarbonDioxide as usize].0 += made;
                c.gas[Gas::Vapour as usize].0 += used - made;
                c.gas[Gas::Fuel as usize].0 += m;
                c.energy += Mass(m) * s.specific_heat * Temperature(ts) + (Mass(m) * s.volatile_chemical - Mass(m) * GAS_CHEMICAL[Gas::Fuel as usize]);
            }
            _ => {}
        }
    }
    if lost > 0 {
        // As `react_cell`: the core gives up the heat of what it no longer
        // holds to the surface, at the temperature it had before it shrank.
        let core_after = { let mut d = c; d.water = Mass(0); d.ice = Mass(0); d.core_capacity(subs) };
        if core_after < core_before && c.core_capacity(subs).0 > 0 {
            let shed = core_before - core_after;
            let moved = shed * (c.solid_energy / (c.core_capacity(subs) + shed));
            c.solid_energy -= moved;
            *c.surface_store(subs) += moved;
        }
    }
    c
}

/// The bricks (by slot) that hold fat, for [`World::fat_bricks`].
pub fn bricks_with_fat(w: &World) -> Vec<usize> { crate::hide::fat_and_hides(w).0 }

/// Per brick: whether [`World::fat_bricks`] lists it or one touching it, the
/// only bricks where fat burns, on the CPU and the GPU. Empty: nowhere.
pub fn bricks_near_fat(w: &World) -> Vec<bool> {
    if w.fat_bricks.is_empty() { return Vec::new() }
    let mut near = vec![false; w.bricks()];
    for &b in &w.fat_bricks { near[b] = true; beside_brick(w, b, |n| near[n] = true) }
    near
}

fn beside_brick(w: &World, b: usize, mut each: impl FnMut(usize)) {
    for k in crate::world::FACE_STEPS { let n = w.index.neighbours[b][k]; if n != crate::world::NO_SLOT { each(n as usize) } }
}

/// Of those, the ones [`burn_faces`] could change now: with fat hot enough
/// to give off vapour in it or in one touching it. Empty (the usual case:
/// cold corpses, or none): nothing to do. Only saves work.
fn bricks_burning_fat(w: &World, near: &[bool], t: &Tables) -> Vec<bool> {
    let mut burns = Vec::new();
    for b in (0..near.len()).filter(|&b| near[b]) {
        let hot = w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter().any(|c| w.subs[c.substance as usize].vapour_burn[0] > 0 && matches!(beside(c, &w.subs, t), Beside::Fat { .. }));
        if !hot { continue }
        if burns.is_empty() { burns = vec![false; near.len()] }
        burns[b] = true;
        beside_brick(w, b, |n| burns[n] |= near[n]);
    }
    burns
}

/// Heat a cell's flame will release this tick, from its state now: the fuel
/// and air that mix in a tick, if a flame holds (zero otherwise). `reach`
/// is the size of the eddies a reaching flame stirs with, mm, or zero if
/// none reaches its gas ([`flame_reach`]).
pub fn flame_release(c: &Cell, subs: &[Substance], reach: u32) -> Energy {
    let (fuel, o2) = (Gas::Fuel as usize, Gas::Oxygen as usize);
    if c.gas[fuel].0 <= 0 || c.gas[o2].0 <= 0 || !c.permeable(subs) || c.gas_volume_ml(subs) <= 0 { return Energy::ZERO }
    let (holds, could, _) = flame_holds(c, subs, reach > 0);
    if !holds { return Energy::ZERO }
    Mass(at_front(c, subs, mixing_at(reach).of_mass(Mass(could)).0)) * GAS_CHEMICAL[fuel]
}

/// In fine fuel the flame burns at its front: in a tuft the front hasn't
/// reached, gas burns only in the share it has (fuel gas that drifts further
/// in waits, unburnt, for the front). `mixable`: what could burn otherwise.
fn at_front(c: &Cell, subs: &[Substance], mixable: i64) -> i64 {
    if fine_fuel(c, subs) && c.solid[VOLATILE].0 > 0 && c.front < FRONT_FULL && c.surface_temperature(subs) < IGNITION {
        (mixable as i128 * c.front as i128 / FRONT_FULL as i128) as i64
    } else { mixable }
}

/// `wind`: horizontal air speed through the cell, mm/s (only open water uses it).
/// `reach`: the eddy size of a flame reaching the cell's gas, mm, or zero
/// ([`flame_reach`]). `daylight`: the world's daylight, W/m²
/// ([`World::daylight_w_m2`]; only living leaves' stomata use it).
pub fn react_cell(c: Cell, subs: &[Substance], t: &Tables, ambient: Temperature, reach: u32, wind: i64, daylight: i64) -> Cell {
    react_cell_beside(c, subs, t, ambient, reach, wind, daylight, false)
}

/// Whether a flame front could start in this cell this tick, if something at
/// ignition touched it: fine fuel with something left to burn and no front
/// yet ([`react_inner`]'s rule; only then is [`touches_ignition`] asked).
pub fn front_may_start(c: &Cell, subs: &[Substance]) -> bool { c.front == 0 && !c.lit && fine_fuel(c, subs) && c.solid[VOLATILE].0 > 0 }

/// Whether a face neighbour of the cell at `p` is a solid whose surface is at
/// ignition: a glowing ember, a hot stone or iron lying against fuel lights
/// it with no flame (bug 94). (Not into a sparse pool's brick that isn't
/// resident, as [`flame_reach`].)
pub fn touches_ignition(world: &World, p: [i64; 3]) -> bool {
    (0..3).any(|axis| [-1i64, 1].into_iter().any(|dir| {
        let mut q = p;
        q[axis] += dir;
        world.inside(q[0], q[1], q[2]) && world.try_idx(q[0] as usize, q[1] as usize, q[2] as usize).is_some_and(|j| {
            let n = &world.cells[j];
            n.solid_mass().0 > 0 && n.surface_temperature(&world.subs) >= IGNITION
        })
    }))
}

/// [`react_cell`], with `touched`: a solid at ignition lies against the cell
/// ([`touches_ignition`]).
#[allow(clippy::too_many_arguments)]
pub fn react_cell_beside(c: Cell, subs: &[Substance], t: &Tables, ambient: Temperature, reach: u32, wind: i64, daylight: i64, touched: bool) -> Cell {
    // The core's capacity without its water (water is booked between the
    // surface and the core as it goes: `water_moves`).
    let dry_core = |c: &Cell| { let mut d = *c; d.water = Mass(0); d.ice = Mass(0); d.core_capacity(subs) };
    let core_before = dry_core(&c);
    let mut c = react_inner(c, subs, t, ambient, reach, wind, daylight, touched);
    // Matter leaves from the surface, but a burning solid shrinks as a
    // whole (the surface layer is a share of it): the core gives up the heat
    // of what it no longer holds to the surface, keeping its temperature:
    // the one it had before it shrank, its heat over its capacity then.
    // (At its temperature after, heat over the shrunk capacity, it gave up
    // too much each tick: a burning 83 mg leaf's core fell to −104 °C; WO31
    // bug 16.)
    let core_after = dry_core(&c);
    if core_after < core_before && c.core_capacity(subs).0 > 0 {
        let lost = core_before - core_after;
        let moved = lost * (c.solid_energy / (c.core_capacity(subs) + lost));
        c.solid_energy -= moved;
        *c.surface_store(subs) += moved;
    }
    c
}

#[allow(clippy::too_many_arguments)]
fn react_inner(mut c: Cell, subs: &[Substance], t: &Tables, ambient: Temperature, reach: u32, wind: i64, daylight: i64, touched: bool) -> Cell {
    // A flame's reach is a pilot here, and so is a held flame (a torch, a
    // match: `sim::Command::Heat`) on this tick (bug 94). The mark is this
    // tick's only: it is spent here.
    let pilot = reach > 0 || c.held_flame;
    c.held_flame = false;
    // Whether a flame burns here this tick is decided below, afresh.
    let was_lit = c.lit;
    c.lit = false;
    // A front works in only where fire is: a flame reaching the cell, one
    // burning here last tick, a front already here, the cell itself at
    // ignition, or a solid at ignition against it. Heat held above the air is
    // taken for a front come in from one side (`advance_front`); fuel warm
    // right through holds no part near ignition (bug 94: moss at 30 °C, grass
    // at 90 °C, lit with no fire near). A pilot, a neighbour's flame or a held
    // one, starts a front only once the surface's heat has boiled its water
    // off ([`skin_dry`]): till then it gives off no gas for the flame to light.
    let surface = c.surface_temperature(subs);
    if (pilot && skin_dry(&c, subs, ambient)) || touched || was_lit || c.front > 0 || surface >= IGNITION || (c.gas_capacity().0 > 0 && c.gas_temperature() >= IGNITION) { advance_front(&mut c, subs, ambient) }
    let ml = c.gas_volume_ml(subs);
    let s = &subs[c.substance as usize];
    let vap = Gas::Vapour as usize;
    let drops = Gas::Droplets as usize;

    // ── solid and gas trade heat across the solid's surface ──────────────
    // Dense matter has its pores' walls, so its gas follows the solid at
    // once; a tuft of grass in a flame warms over a second or two.
    if c.has_solid() && c.gas_capacity().0 > 0 {
        // Pore gas trades with the core (an opaque cell's skin is its outer face).
        // A dense solid's pore gas touches its core; the air in a fuel bed
        // touches the twigs' surfaces.
        let porous_skin = !c.opaque(subs) && c.skin_capacity(subs).0 > 0;
        let (cs, cg) = (if porous_skin { c.skin_capacity(subs) } else { c.core_capacity(subs) }, c.gas_capacity());
        let (ts, tg) = (if porous_skin { c.surface_temperature(subs) } else { c.solid_temperature(subs) }, c.gas_temperature());
        // G = h·A with h in mW/(m²·K) and A in mm²: product is 10⁻⁹ W/K = 10⁻³ µW/K.
        let h = (surface_h(s.surface_per_volume, tg, ambient) * s.surface_per_volume) as i128;
        // Open water trades heat with the air over it across its surface.
        let g = if c.open_water() { water_surface_h(wind) as i128 * WATER_SURFACE_MM2 as i128 / 1_000 } else { h * c.inner_surface_mm2(subs) as i128 / 1_000 };
        let mut q = (Conductance(g as i64) * (tg - ts)) * TICK;
        // Never past the shared temperature: at most what equalises them.
        // Worked out from the gas side: the shared temperature is rounded to
        // a millikelvin, and that rounding must land in the big store.
        let held = if porous_skin { c.skin } else { c.solid_energy };
        let shared = (c.energy - c.latent() + held) / (cs + cg);
        let limit = (c.energy - c.latent()) - cg * shared;
        if q.0.abs() > limit.0.abs() || !c.permeable(subs) { q = limit }
        if porous_skin { c.skin += q } else { c.solid_energy += q }
        c.energy -= q;
    }
    // ── an opaque cell's surface layer and core trade heat ───────────────
    // Through the solid's own conductivity, across half a cell: in wood
    // (0.15 W/(m·K)) a hot surface warms the core over many minutes.
    if c.skin_capacity(subs).0 > 0 && c.core_capacity(subs).0 > 0 {
        let g = if c.opaque(subs) {
            // k × face / half its thickness (its share of the cell's edge),
            // and in a slab up to 5 mm thick 6 times that: heat goes in at
            // both faces, and warming evenly (from (t/2)²/α, 45 s in wood) a
            // plate's surface is q·(t/2)/(3·k) from its mean, a third of the
            // drop across its half. From 2 cm up, as a full cell (bug 74).
            let one = Fraction::ONE.0 as i128;
            let share = (c.solid_share(subs).0 as i128).clamp(1, one);
            let times = (6 * one - (share - one / 20) * 100 / 3).clamp(one, 6 * one);
            Conductance(((s.conductivity * 2 * CELL_MM) as i128 * times / share).min(i32::MAX as i128) as i64)
        } else {
            // Into a twig from its surface, set by how long heat takes to
            // soak through it (r²/α, r = 2/σ): g = C_core·α/r², which is
            // V_core·k·σ²/4 = (1 − ε)·k·σ·A/4. A 6 mm twig: ~100 s.
            // k[mW/(m·K)] × σ × A[mm²] → µW/K ÷ 1000.
            blade_core(&c, subs)
        };
        let (tk, tc) = (c.surface_temperature(subs), c.solid_temperature(subs));
        let mut q = (g * (tk - tc)) * TICK;
        let (ck, cc) = (c.skin_capacity(subs), c.core_capacity(subs));
        let shared = (c.skin + c.solid_energy) / (ck + cc);
        let limit = c.skin - ck * shared; // from the smaller (surface) side
        if q.0.abs() > limit.0.abs() { q = limit }
        c.solid_energy += q;
        c.skin -= q;
    }
    // (No room for gas, as in a pond's full cell: nothing evaporates, but
    // its water freezes and melts all the same.)
    if ml <= 0 { freeze_and_melt(&mut c, subs); return c }

    // ── water ──────────────────────────────────────────────────────────────
    // Water leaving the solid takes its latent heat from the solid: above
    // boiling, the excess heat boils water off until the solid is back at
    // 100 °C (the plateau that keeps wet things from burning).
    // Water leaves from the surface: an opaque cell's surface layer.
    let surface_cap = |c: &Cell| if c.skin_capacity(subs).0 > 0 { c.skin_capacity(subs) } else { c.solid_capacity(subs) };
    // Water sits through the whole solid; the surface layer holds its share
    // of it. A hot surface boils off what it holds and then heats on (a log
    // chars while its heart is still wet); water inside boils once the core
    // itself passes 100 °C, and its steam escapes through the surface.
    let ts = c.surface_temperature(subs);
    // Each µg boiled from a store at t leaves it as vapour at t (its heat
    // c_v·t and the latent L₀); the store loses its share s of the water's
    // capacity (s·c_w), and the other store's share of that water comes in
    // with its heat (`water_moves`, (1 − s)·c_w at the other's temperature
    // t_o). To bring the boiling store back to 100 °C, a µg takes
    // c_v·t + L₀ − s·c_w·100 °C − (1 − s)·c_w·t_o: at 100 throughout, L at
    // boiling (2 257 kJ/kg). Worked out in nJ, so the store lands within
    // a millikelvin of it.
    let per_ng = |c: &Cell, t: Temperature, t_o: Temperature, skin: bool| -> i64 {
        let (scap, tcap) = (c.skin_capacity(subs).0, c.solid_capacity(subs).0.max(1));
        // The boiling store's share of the solid's capacity (all of it without a surface layer).
        let s_num = if scap <= 0 { tcap } else if skin { scap } else { tcap - scap };
        let cw = |tt: Temperature| (Mass(1_000) * WATER_SPECIFIC_HEAT * tt).0; // nJ a µg
        LATENT_HEAT_VAPOUR.0 * 1_000 + ((Mass(1_000) * GAS_SPECIFIC_HEAT[vap]) * t).0
            - mul_div(cw(BOIL), s_num, tcap) as i64 - mul_div(cw(t_o), tcap - s_num, tcap) as i64
    };
    let skin_cap = c.skin_capacity(subs);
    // A dense solid's water boils at its drying front, inside, not from the
    // surface layer: a fire dries a log's outer millimetres within seconds
    // and its face passes 100 °C while its heart stays wet and at 100 °C
    // (the evaporation front runs ahead of the char front; e.g. Di Blasi,
    // Prog. Energy Combust. Sci. 34, 2008). Its water leaves as the core's
    // heat boils it, below. Fine fuel boils from its surface.
    if c.water.0 > 0 && ts > BOIL && !c.opaque(subs) {
        let excess = surface_cap(&c) * (ts - BOIL);
        let held = if skin_cap.0 > 0 { (c.water.0 as i128 * skin_cap.0 as i128 / c.solid_capacity(subs).0.max(1) as i128) as i64 } else { c.water.0 };
        let dm = Mass(((excess.0 as i128 * 1_000 / per_ng(&c, ts, c.solid_temperature(subs), true).max(1) as i128) as i64).min(held.max(1)).min(c.water.0));
        // No more than the gas has room for at the temperature boiling
        // leaves the surface at: above 100 °C the rest stays liquid under
        // its vapour's pressure until the vapour leaves (wet wood or stone
        // put in hot flashed it all into its pores at once; WO31).
        let rests = |m: i64| { let mut d = c; evaporate(&mut d, subs, Mass(m), ts); d.gas[vap].0 <= t.saturated_at(d.surface_temperature(subs)).saturating_mul(ml) / 1_000 };
        let dm = if rests(dm.0) { dm } else { Mass(largest(dm.0, rests)) };
        evaporate(&mut c, subs, dm, ts);
        c.steamed |= s.hide.present() && dm.0 > 0;
    }
    let tc = c.solid_temperature(subs);
    if c.water.0 > 0 && skin_cap.0 > 0 && tc > BOIL {
        let excess = c.core_capacity(subs) * (tc - BOIL);
        let dm = Mass(((excess.0 as i128 * 1_000 / per_ng(&c, tc, c.surface_temperature(subs), false).max(1) as i128) as i64).min(c.water.0));
        // The same in the core, at the core's temperature after.
        let rests = |m: i64| { let mut d = c; boil_from_core(&mut d, subs, Mass(m), tc); d.gas[vap].0 <= t.saturated_at(d.solid_temperature(subs)).saturating_mul(ml) / 1_000 };
        let dm = if rests(dm.0) { dm } else { Mass(largest(dm.0, rests)) };
        boil_from_core(&mut c, subs, dm, tc);
        c.steamed |= s.hide.present() && dm.0 > 0;
    }
    let ts = c.surface_temperature(subs);
    // Below boiling, water evaporates while the vapour the wet surface holds
    // (at the surface's own temperature) is more than the air around it
    // already has; faster for fine fuel (more surface). A living leaf's
    // stomata hold its tissue water back (`transpiration`).
    let sat = t.saturated_at(ts).saturating_mul(ml) / 1_000;
    let sat_ice = |ts: Temperature| t.saturated_over_ice_at(ts).saturating_mul(ml) / 1_000;
    // (At or above boiling, the boiling step above has already done this.)
    if c.water.0 > 0 && ts < BOIL && c.gas[vap].0 < sat && !(s.hide.present() && !c.open_water()) {
        let room = sat - c.gas[vap].0;
        let speed = s.surface_per_volume.min(FINE_SIGMA).max(1);
        // Only the water the surface layer holds can leave from it.
        let skin_cap = c.skin_capacity(subs);
        let held = if skin_cap.0 > 0 { Mass((c.water.0 as i128 * skin_cap.0 as i128 / c.solid_capacity(subs).0.max(1) as i128) as i64).max(Mass(1)) } else { c.water };
        let dm = if c.open_water() {
            // Open water: the air swept over its surface carries off what it
            // holds short of saturation at the water's temperature (Dalton's
            // law, E = h_m·(ρ_sat(T_water) − ρ_air)). Warm water holds more
            // vapour at its surface, so sunlight and heat speed it up.
            let air = c.gas[vap].0 as i128 * 1_000 / ml as i128; // µg/L
            let sat_l = t.saturated_at(ts) as i128;
            Mass((((sat_l - air).max(0) * water_swept_ul(wind) as i128 + 500_000) / 1_000_000) as i64).min(Mass(room))
        } else {
            let free = Mass((room as i128 * speed as i128 / (FINE_SIGMA as i128 * 4)) as i64);
            // A living leaf's stomata hold back its tissue water (dead or
            // unmarked tissue has none: soaked straw dries freely).
            if c.living && s.stomata.present() { transpiration(&c, c.water, subs, t, ts, ml, free, stomatal_um_s(s.stomata, daylight)) } else { free }
        }.min(held).min(c.water);
        // Never past equilibrium: evaporating cools the surface, and a
        // cooler surface holds less vapour. The room above is the surface's
        // at its starting temperature; a wet 66 mg tuft in hot dry air took
        // so much in one tick that its surface fell to −254 °C (WO31 bug 14).
        let rests = |m: i64| { let mut d = c; evaporate(&mut d, subs, Mass(m), ts); d.gas[vap].0 <= t.saturated_at(d.surface_temperature(subs)).saturating_mul(ml) / 1_000 };
        let dm = if rests(dm.0) { dm } else { Mass(largest(dm.0, rests)) };
        evaporate(&mut c, subs, dm, ts);
    } else if ts < BOIL && c.gas[vap].0 > (if ts < MELT { sat_ice(ts) } else { sat }) && (c.open_water() || c.solid_mass().0 > 0) {
        // Dew, the same law run backwards: a surface colder than the air's
        // dew point (on a clear night, grass blades chilled by radiating to
        // the cold sky) holds less vapour than the air brings, and the rest
        // condenses on it, giving up its latent heat there. On a surface
        // below 0 °C it settles as frost, from air short of saturation over
        // water but not over ice: `freeze_and_melt`, below, freezes it in the
        // same step, so the surface takes L_v and L_f, as ice from vapour gives.
        let excess = c.gas[vap].0 - sat_ice(ts);
        let speed = s.surface_per_volume.min(FINE_SIGMA).max(1);
        let dm = if c.open_water() {
            let air = c.gas[vap].0 as i128 * 1_000 / ml as i128;
            let sat_l = t.saturated_over_ice_at(ts) as i128;
            Mass((((air - sat_l).max(0) * water_swept_ul(wind) as i128 + 500_000) / 1_000_000) as i64)
        } else if c.opaque(subs) {
            // Pore gas touches its pore walls everywhere, not just the σ of
            // an outer face: steam pushed into a cool solid condenses to
            // equilibrium within the tick, as its own boiling keeps to
            // saturation (bug 36). Judged by the cell, not the substance: a
            // burnt-down stick is open to the air and dews at its faces. The
            // bisection below finds where the latent heat it gives up leaves
            // the pores exactly saturated.
            Mass(excess)
        } else {
            Mass((excess as i128 * speed as i128 / (FINE_SIGMA as i128 * 4)) as i64)
        }.min(Mass(excess));
        // No more than the pores (or, for open water, the cell) have room
        // for: a pore can't hold more water than its volume.
        let dm = dm.min(Mass((c.water_capacity(subs).0 - c.water.0 - c.ice.0).max(0)));
        // Never past equilibrium: dew gives its latent heat to the surface,
        // and a warmer surface holds more vapour.
        let rests = |m: i64| { let mut d = c; condense(&mut d, subs, Mass(m)); d.gas[vap].0 >= sat_ice(d.surface_temperature(subs)) };
        let dm = if rests(dm.0) { dm } else { Mass(largest(dm.0, rests)) };
        condense(&mut c, subs, dm);
    }
    // Ice with no liquid water beside it, in air short of vapour, sublimates
    // (the snow and frost of a dry, cold, sunny day), as water evaporates,
    // but toward what ice holds in the air on it (a hide's not, as its water;
    // a living leaf's tissue ice through its stomata, as its water).
    // (Its own `ti`: the mist step below reads `ts` from before evaporation.)
    let ti = if c.water.0 == 0 && c.ice.0 > 0 && !(s.hide.present() && !c.open_water()) { c.surface_temperature(subs) } else { MELT };
    let sat = if ti < MELT { sat_ice(ti) } else { 0 };
    if ti < MELT && c.gas[vap].0 < sat {
        let room = sat - c.gas[vap].0;
        let skin_cap = c.skin_capacity(subs);
        let held = if skin_cap.0 > 0 { Mass((c.ice.0 as i128 * skin_cap.0 as i128 / c.solid_capacity(subs).0.max(1) as i128) as i64).max(Mass(1)) } else { c.ice };
        let dm = if c.solid_mass().0 == 0 {
            let air = c.gas[vap].0 as i128 * 1_000 / ml as i128;
            Mass((((t.saturated_over_ice_at(ti) as i128 - air).max(0) * water_swept_ul(wind) as i128 + 500_000) / 1_000_000) as i64).min(Mass(room))
        } else {
            let speed = s.surface_per_volume.min(FINE_SIGMA).max(1);
            let free = Mass((room as i128 * speed as i128 / (FINE_SIGMA as i128 * 4)) as i64);
            if c.living && s.stomata.present() { transpiration(&c, c.ice, subs, t, ti, ml, free, stomatal_um_s(s.stomata, daylight)) } else { free }
        }.min(held).min(c.ice);
        let rests = |m: i64| { let mut d = c; sublimate(&mut d, subs, Mass(m), ti); d.gas[vap].0 <= sat_ice(d.surface_temperature(subs)) };
        let dm = if rests(dm.0) { dm } else { Mass(largest(dm.0, rests)) };
        sublimate(&mut c, subs, dm, ti);
    }
    freeze_and_melt(&mut c, subs);
    // Open water that has all gone leaves its last heat in the air (not
    // while ice is left: its heat is in the same store).
    if c.substance == NONE && c.water.0 == 0 && c.ice.0 == 0 && c.solid_mass().0 == 0 && c.solid_energy.0 != 0 {
        c.energy += c.solid_energy;
        c.solid_energy = Energy::ZERO;
    }
    // Vapour beyond what the air holds condenses into drops (mist, white
    // smoke); drops in unsaturated air evaporate. Both stay in the gas.
    // Among surfaces no warmer than the air (grass blades at night), the
    // vapour condenses on them first, as dew (above), and no mist forms.
    // Each step goes half way to the excess at the gas's temperature, but
    // never past equilibrium: the latent heat the drops give up warms the
    // gas (so it holds more vapour), and drops evaporating cool it (so it
    // holds less). Halves of the excess at the starting temperature alone
    // overshot it every tick, cold then warm, and took buried wet leaves'
    // gas to −102 °C (WO31 bug 13).
    let sat_of = |c: &Cell| t.saturated_at(c.gas_temperature()).saturating_mul(ml) / 1_000;
    // `m` µg of vapour into drops (negative: drops into vapour).
    let mist = |c: &Cell, m: i64| { let mut d = *c; d.gas[vap] -= Mass(m); d.gas[drops] += Mass(m); d };
    let sat = sat_of(&c);
    let surface_takes = (c.open_water() || c.solid_mass().0 > 0) && ts <= c.gas_temperature();
    if c.gas[vap].0 > sat && !surface_takes {
        let half = (c.gas[vap].0 - sat) / 2;
        let ok = |m: i64| { let d = mist(&c, m); d.gas[vap].0 >= sat_of(&d) };
        let dm = Mass(if ok(half) { half } else { largest(half, ok) });
        c.gas[vap] -= dm;
        c.gas[drops] += dm;
    }
    if c.gas[drops].0 > 0 && c.gas[vap].0 < sat {
        // Evaporating drops take their latent heat from the gas: no more
        // than its sensible heat pays for (the gas at most down to 0 K).
        let pays = (c.energy - c.latent()).0.max(0) / (Mass(1) * LATENT_HEAT_VAPOUR).0;
        let most = c.gas[drops].0.min(pays);
        let half = ((sat - c.gas[vap].0) / 2).min(most);
        let ok = |m: i64| { let d = mist(&c, -m); d.gas[vap].0 <= sat_of(&d) };
        let dm = Mass(if ok(half) { half } else { largest(half, ok) });
        c.gas[drops] -= dm;
        c.gas[vap] += dm;
    }
    // Drops among blades or twigs settle on them: at their fall speed onto
    // the quarter of the surface that faces up, as dew would have formed
    // there (WO25: in a full grass cell on a clear night the air cools to
    // the blades and its vapour turns to mist among them, not dew on them).
    // They join the solid's water with their heat, no latent: they are
    // liquid already. (Not on blades above boiling: a drop never wets those, its steam keeps it
    // off, and it dries in the air. Twigs that fell at 900 °C into misty air held liquid at 900 °C.)
    if c.gas[drops].0 > 0 && c.solid_mass().0 > 0 && c.permeable(subs) && c.surface_temperature(subs) <= BOIL {
        let up = c.inner_surface_mm2(subs) / 4;
        let dm = (c.gas[drops].0 as i128 * DROP_FALL_UM_S as i128 * up as i128 * TICK.0 as i128 / (ml.max(1) as i128 * 1_000_000_000)) as i64;
        let dm = dm.min(c.gas[drops].0).min((c.water_capacity(subs).0 - c.water.0 - c.ice.0).max(0));
        if dm > 0 {
            water_moves(&mut c, subs, Mass(-dm), true);
            let e = (Mass(dm) * GAS_SPECIFIC_HEAT[drops]) * c.gas_temperature();
            c.gas[drops] -= Mass(dm);
            c.water += Mass(dm);
            c.energy -= e;
            *c.surface_store(subs) += e;
        }
    }
    // Burning happens at the surface: an opaque cell's outer layer.
    let ts = c.surface_temperature(subs);
    let ks = k_index(ts.0);

    // ── pyrolysis: hot organic matter gives off burnable gas ─────────────
    // A 10 cm cell can't resolve a flame working through a tuft or charring
    // into a log, so two measured rates cap how fast the gas can come:
    // a fuel bed burns over Anderson's flame residence time τ = 75 600/σ s
    // (Anderson 1969: 384/σ min with σ in ft⁻¹), ~6.6 s for fine grass;
    // dense wood chars inward ~1.5 mm a minute from an exposed face
    // (fire-exposed charring rates, e.g. Eurocode 5: 0.65–1 mm/min standard,
    // faster in intense fires), so a 10 cm log burns for most of an hour.
    // (Fat burns beside its cell, not in it: `beside`.)
    if c.solid[VOLATILE].0 > 0 && s.vapour_burn[0] == 0 {
        let ts = leaving_at(&c, subs, ts);
        // No more than the surface's store can pay for, as `evaporate`: each
        // µg leaving takes its heat c·ts (rounded up here) and the chemical
        // energy the gas holds beyond the solid's, from the surface. Without
        // this a small dry cell (a twig, a stem of a few grams, whose surface
        // layer holds a few mJ) heated in sunlight went below 0 K in the tick
        // it lit: the rate is set by the fuel bed, not by what its surface holds.
        // Nor below the surroundings' temperature: gas leaving cools a
        // surface, but a scrap burning can't drive itself colder than the
        // air around it (WO31 bugs 57 and 65: paying down to 0 K, scraps
        // of grass froze). In fine fuel the water goes with it (`dry_pay`),
        // and while it holds water, not below boiling: boiling spends only
        // the heat above it, as below.
        // (`gasify_pay` is this pay.)
        let pay = (GAS_CHEMICAL[Gas::Fuel as usize].0 - s.volatile_chemical.0).max(0) + (s.specific_heat.0 * ts.0.max(0) + 999_999) / 1_000_000 + dry_pay(&c, subs, ts);
        let floor = if fine_fuel(&c, subs) && c.water.0 > 0 { ambient.max(BOIL) } else { ambient };
        let dm = if pay > 0 { pyrolysis_rate(&c, subs, t).min(Mass(surface_now(&c, subs).max(0).min(surface_above(&c, subs, floor).max(0)) / pay)) } else { pyrolysis_rate(&c, subs, t) };
        if dm.0 > 0 {
            solid_to_gas(&mut c, subs, dm, s.specific_heat, ts);
            c.solid[VOLATILE] -= dm;
            c.gas[Gas::Fuel as usize] += dm;
            // The gas holds more chemical energy than the solid it came
            // from: the difference is heat taken from the surface.
            *c.surface_store(subs) -= dm * GAS_CHEMICAL[Gas::Fuel as usize] - dm * s.volatile_chemical;
            // Fine fuel burns dry: the water the share that went held is
            // boiled off with it (see `dry_pay`).
            if fine_fuel(&c, subs) && c.water.0 > 0 {
                let wet = (dm.0 as i128 * c.water.0 as i128 / (c.solid[VOLATILE].0 + dm.0).max(1) as i128) as i64;
                evaporate(&mut c, subs, Mass(wet), ts);
            }
        }
    }

    let o2 = Gas::Oxygen as usize;
    let fresh = fresh_o2(ml).max(1);

    // ── char glows and burns where oxygen reaches it ─────────────────────
    // Hot char burns as fast as oxygen can diffuse to its surface. Above
    // ~700 °C it burns mostly to carbon monoxide (2C + O₂ → 2CO), which
    // releases only 9.2 of carbon's 32.8 kJ/g at the surface; the CO burns
    // in the gas beside it and carries the rest (e.g. Turns, An Introduction
    // to Combustion, ch. 14). So a glowing ember heats the air around it
    // more than itself, and sits at 600–900 °C rather than far hotter.
    if c.solid[CHAR].0 > 0 && c.gas[o2].0 > 0 {
        let kinetic = t.char_burn[ks].of_mass(c.solid[CHAR]).0 * c.gas[o2].0.min(fresh) / fresh;
        let area = if c.permeable(subs) { c.inner_surface_mm2(subs) } else { OUTER_FACE_MM2 };
        // h_m·A·ρ_O₂·dt with h_m = 0.05 m/s: A[mm²] × O₂[µg/mL] × 2.5×10⁻³ µg of O₂.
        let o2_reach = (area as i128 * c.gas[o2].0 as i128 / ml.max(1) as i128 / 400) as i64;
        // Burning to CO takes half the oxygen per carbon that CO₂ does.
        let diffusion = o2_reach * 2 * O2_PER_CARBON_DEN / O2_PER_CARBON_NUM;
        let want = kinetic.min(diffusion);
        let dm = want.min(c.gas[o2].0 * 2 * O2_PER_CARBON_DEN / O2_PER_CARBON_NUM);
        if dm > 0 {
            let ox = dm * O2_PER_CARBON_NUM / (2 * O2_PER_CARBON_DEN);
            solid_to_gas(&mut c, subs, Mass(dm), CHAR_SPECIFIC_HEAT, ts);
            c.solid[CHAR] -= Mass(dm);
            c.gas[o2] -= Mass(ox);
            // The CO is carried as burnable gas holding the same energy (wood
            // gas burns the same way); the rest of its mass is inert.
            let co_energy = Mass(dm) * CHAR_CHEMICAL - Mass(dm) * CHAR_TO_CO_HEAT;
            let as_fuel = Mass(co_energy.0 / GAS_CHEMICAL[Gas::Fuel as usize].0.max(1)).min(Mass(dm + ox));
            c.gas[Gas::Fuel as usize] += as_fuel;
            c.gas[Gas::CarbonDioxide as usize] += Mass(dm + ox) - as_fuel;
            *c.surface_store(subs) += Mass(dm) * CHAR_CHEMICAL - as_fuel * GAS_CHEMICAL[Gas::Fuel as usize];
        }
    }

    // ── burnable gas burns with oxygen: this is flame ────────────────────
    // A flame is a thin hot sheet where fuel meets air, far hotter than the
    // cell's average. Whether a mix can carry one is a crossing of lines:
    // the heat it would release against the heat the gas soaks up. If
    // burning what's here could lift the gas to the critical flame
    // temperature, it burns as fast as fuel and air mix; if not, the flame
    // can't hold and only slow oxidation goes on (the extinction model of
    // FDS; McGrattan et al., FDS Technical Reference Guide).
    let fuel = Gas::Fuel as usize;
    // Not inside a dense solid: gas given off in wood's pores escapes through
    // its char and burns outside it, as flame, in the open air around it
    // (the pore gas is pushed out by its own pressure).
    let mut flame_heat = Energy::ZERO;
    if c.gas[fuel].0 > 0 && c.gas[o2].0 > 0 && c.permeable(subs) {
        let (holds, could, anchored) = flame_holds(&c, subs, pilot);
        let kinetic = t.gas_burn[k_index(anchored.0)].of_mass(c.gas[fuel]).0;
        // Fuel and air must meet before they burn, however fast the
        // chemistry: no more than mixing brings together burns in a tick.
        let mixable = at_front(&c, subs, mixing_at(reach).of_mass(Mass(could)).0);
        let mixed = if holds { mixable } else { 0 };
        let want = if holds { mixed } else { kinetic.min(mixable) };
        // Part of the fuel a flame burns forms soot first.
        let soot_pm = SOOT_FORMED_PERMILLE;
        // Oxygen limits how much can burn this tick.
        let by_o2 = c.gas[o2].0 * 1_000 / O2_PER_FUEL * 1_000 / (1_000 - soot_pm).max(1);
        let dm = want.min(by_o2);
        if dm > 0 {
            let soot = dm * soot_pm / 1_000;
            let burnt = dm - soot;
            let ox = (burnt * O2_PER_FUEL / 1_000).min(c.gas[o2].0);
            let products = burnt + ox;
            let co2 = products * CO2_SHARE / 1_000;
            c.gas[fuel] -= Mass(dm);
            c.gas[o2] -= Mass(ox);
            c.gas[Gas::Soot as usize] += Mass(soot);
            c.gas[Gas::CarbonDioxide as usize] += Mass(co2);
            c.gas[vap] += Mass(products - co2);
            // Heat released: the chemical energy that went away. (Chemical
            // energies are higher heating values, water counted as liquid,
            // so the new vapour's latent heat is drawn from this automatically.)
            let heat = Mass(dm) * GAS_CHEMICAL[fuel] - Mass(soot) * GAS_CHEMICAL[Gas::Soot as usize];
            // Inside a fuel bed the flame wraps the fuel's surface, so part of
            // its heat goes straight into the solid (flame-to-fuel feedback,
            // 20–40 % in flame-spread models): more surface, more of it.
            let area = c.inner_surface_mm2(subs);
            let share = Fraction((FEEDBACK_MAX.0 as i128 * area as i128 / (area as i128 + FEEDBACK_HALF_MM2)) as u64);
            let to_solid = if c.has_solid() { share.of_energy(heat) } else { Energy::ZERO };
            *c.surface_store(subs) += to_solid;
            c.energy += heat - to_solid;
            // A flame (not slow oxidation) glows: its radiant share of the
            // heat it released ([`RADIANT_PERMILLE`]). That share is the
            // flame's whole radiation, so radiation sends only what the
            // cell's gas, soot and drops don't already send by their
            // temperature (`rad::emit`).
            if mixed > 0 {
                let light = Energy((heat.0 as i128 * RADIANT_PERMILLE as i128 / 1_000) as i64);
                c.flame += light.min(heat - to_solid);
                c.lit = true;
                flame_heat = heat;
            }
        }
    }

    // ── soot burns away in very hot air with oxygen ──────────────────────
    let soot = Gas::Soot as usize;
    if c.gas[soot].0 > 0 && c.gas[o2].0 > 0 {
        let k = k_index(c.gas_temperature().0);
        // Where a flame burns, the share of the cell it fills (its heat
        // release at a flame's heat per volume) burns soot at flame
        // temperature (~250 /s at 1 400 K); the rest at the gas's average.
        let ml = c.gas_volume_ml(subs).max(1) as i128;
        let fill = (flame_heat.0 as i128 * 1_000 / (crate::transport::FLAME_UJ_PER_ML as i128 * ml)).clamp(0, 1_000) as i64;
        let cool = t.soot_burn[k].of_mass(c.gas[soot]).0;
        // At flame temperature soot burns as fast as it meets oxygen: it forms
        // on the flame's fuel side and burns only once the eddies carry it
        // across the sheet, at the pace they mix fuel and air (FDS treats soot
        // so; McGrattan et al., Technical Reference Guide).
        let hot = t.soot_burn[k_index(FLAME_GLOW.0)].of_mass(c.gas[soot]).0.min(mixing_at(reach).of_mass(c.gas[soot]).0).max(cool);
        let rate = (hot as i128 * fill as i128 + cool as i128 * (1_000 - fill) as i128) / 1_000;
        let want = (rate * c.gas[o2].0.min(fresh) as i128 / fresh as i128) as i64;
        let dm = want.min(c.gas[o2].0 * O2_PER_CARBON_DEN / O2_PER_CARBON_NUM);
        if dm > 0 {
            let ox = dm * O2_PER_CARBON_NUM / O2_PER_CARBON_DEN;
            c.gas[soot] -= Mass(dm);
            c.gas[o2] -= Mass(ox);
            c.gas[Gas::CarbonDioxide as usize] += Mass(dm + ox);
            c.energy += Mass(dm) * GAS_CHEMICAL[soot];
        }
    }
    // A fine-fuel front is fuel held alight: no longer holding the heat that
    // could light it (`advance_front`'s rule), it is out, whether or not a
    // flame reaches it or a trace of gas still burns over it (a flame
    // here heats the surface, and that heat is what keeps the front). With
    // it goes what it caught with. (A front holding that heat stays: it is
    // a pilot for the gas around it, and a heated tuft whose gas hasn't lit
    // yet must keep lighting it.)
    // And with no fuel left it has nothing to burn.
    if c.front > 0 && fine_fuel(&c, subs) && (c.solid[VOLATILE].0 <= 0 || front_held(&c, subs, ambient).is_none()) { c.front = 0; c.caught = 0 }
    c
}
