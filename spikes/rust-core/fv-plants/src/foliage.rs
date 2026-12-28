//! How plants look, for a renderer (WO28's `fv_draw::Living::foliage`).
//!
//! View only: read from the flora and the cells, nothing flows back. Every
//! value is quantised to steps of 8 (WO28's ask), so a caller can resend
//! only when [`changed`] says so.
//!
//! - Grass cells: hue from the live share (live: the season's green, from
//!   fresh spring green to summer; dead: bleached straw), drought stress from
//!   the cell's water against what its live blades hold when turgid
//!   ([`crate::grass::water_for`]), fill from its dry mass against a full cell.
//! - Leaf cells a living tree holds: hue from the season (deciduous: spring
//!   flush to summer green, then autumn colours from 10 °C mean air on short
//!   days to leaf fall at [`crate::tree::FALL_MC`]; evergreen: summer
//!   green), fill from
//!   the cell's mass against the species' crown fill (`clump_permille`).
//! - Any other leaf cell (litter on the ground, a dead tree's crown): dead
//!   brown, fill from its mass (a quarter of a full cell shows full).

use crate::flora::Flora;
use crate::grass;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::world::World;
use fv_draw::{Leafy, Twig};

/// Steps of 8.
pub fn q(v: i64) -> u8 { (v.clamp(0, 255) as u8) & !7 }

/// The season's green for fresh leaves and live grass: hue 0 (spring
/// flush) at day 90, 48 (summer) by mid-June.
pub fn season_green(doy: u32) -> i64 { if doy < 196 { ((doy as i64 - 90).max(0) * 48 / 75).min(48) } else { 48 } }

/// The same for a tree's leaves, from the day its species leafs out: fresh
/// green then, summer green eight weeks later.
pub fn leaf_green(s: &crate::season::Season, sp: &crate::species::Species, doy: u32) -> i64 { ((doy as i64 - crate::tree::leaf_out_doy(s, sp) as i64).max(0) * 48 / 56).min(48) }

/// Autumn colour starts once the days are short (from 1 September) and the
/// day's mean air is below 10 °C, and is full (hue 128) at leaf fall
/// ([`crate::tree::FALL_MC`], 7 °C). In the temperate stand-in that is
/// about 12 October to 1 November.
pub const AUTUMN_DOY: u32 = 243;
pub const AUTUMN_MC: i64 = 10_000;

/// Fallen grass that covers the ground whole, as drawn: 450 g/m² dry, µg a
/// cell. About what lies in a meadow in winter (WO28's choice, for looks).
pub const MATTED_UG: i64 = 4_500_000;

/// Dead leaves (litter) hue.
pub const LITTER_HUE: u8 = 232;

/// All a renderer needs of the plants now: [`leafy`] and [`twigs`].
pub fn looks(flora: &Flora, sim: &Sim) -> (Vec<Leafy>, Vec<Twig>) { (leafy(flora, sim), twigs(flora, sim)) }

/// The branches and twigs of living trees, now ([`crate::tree::Tree::twigs`]):
/// sorted by cell (z, y, x), each cell once.
pub fn twigs(flora: &Flora, sim: &Sim) -> Vec<Twig> {
    let mut out: Vec<Twig> = flora.trees.iter().flat_map(|t| t.twigs(&sim.world)).collect();
    out.sort_by_key(|t| (t.at[2], t.at[1], t.at[0]));
    out.dedup_by_key(|t| t.at);
    out
}

/// The grass and leaf cells as plants, now: sorted by cell (z, y, x),
/// quantised to steps of 8.
pub fn leafy(flora: &Flora, sim: &Sim) -> Vec<Leafy> {
    let w = &sim.world;
    let doy = flora.doy();
    let green = season_green(doy);
    let mut out = Vec::new();
    let full_g = w.subs[GRASS as usize].full_mass.0.max(1);
    let full_l = w.subs[LEAVES as usize].full_mass.0.max(1);
    let at = |p: [usize; 3]| [p[0] as i32, p[1] as i32, p[2] as i32];
    for col in &flora.columns {
        if !col.has_grass(w) { continue }
        let g = col.grass_at();
        let c = w.get(g[0], g[1], g[2]);
        let dry = c.solid_mass().0;
        if dry <= 0 { continue }
        // What lies is told apart (`litter`): the colour and fill are of what
        // stands. (Nothing but litter: as litter, thin.)
        let lying = col.litter.clamp(0, dry - col.live.clamp(0, dry));
        let standing = dry - lying;
        let live = if standing > 0 { col.live.clamp(0, standing) * 1_000 / standing } else { 0 };
        let hue = green + (250 - green) * (1_000 - live) / 1_000;
        let live_ug = col.live.clamp(0, dry);
        let (turgid, dead) = (grass::water_for(dry, live_ug), grass::water_for(dry, 0));
        let stress = if live_ug > 0 && turgid > dead { (turgid - c.water.0).max(0) * 255 / (turgid - dead) } else { 0 };
        out.push(Leafy { at: at(g), hue: q(hue), stress: q(stress), fill: q(standing * 255 / full_g).max(8), litter: q(lying * 255 / MATTED_UG) });
    }
    // Leaves held by living trees (world indices → the tree's look).
    let mut held: std::collections::HashMap<usize, (u8, i64)> = Default::default();
    let season = flora.season();
    let mc = season.trend_mc(doy);
    for t in flora.trees.iter().filter(|t| t.alive) {
        let sp = t.species();
        let hue = if !sp.deciduous { 40 } else if doy < 196 { leaf_green(&season, sp, doy) } else if doy >= AUTUMN_DOY && mc < AUTUMN_MC {
            48 + ((AUTUMN_MC - mc) * 80 / (AUTUMN_MC - crate::tree::FALL_MC)).min(80)
        } else { 48 };
        let cap = (full_l * sp.clump_permille / 1_000).max(1);
        for i in t.claimed_cells(w) { held.insert(i, (q(hue), cap)); }
    }
    // Leaves by brick held at 10 cm: a standing tree's always are (its cells
    // are bonded, and the engine keeps bonded bricks). Not every cell of the
    // box: a generated valley's is mostly air nobody holds.
    for b in 0..w.bricks() {
        let (ox, oy, oz) = w.brick_origin(b);
        for l in 0..fv_core::world::BRICK_CELLS {
            let i = b * fv_core::world::BRICK_CELLS + l;
            let c = &w.cells[i];
            if c.substance != LEAVES { continue }
            let m = c.solid_mass().0;
            if m <= 0 { continue }
            let (lx, ly, lz) = World::local_xyz(l);
            let at = at([ox + lx, oy + ly, oz + lz]);
            out.push(match held.get(&i) {
                Some(&(hue, cap)) => Leafy { at, hue, stress: 0, fill: q(m * 255 / cap).max(8), litter: 0 },
                None => Leafy { at, hue: LITTER_HUE, stress: 0, fill: q(m * 255 * 4 / full_l).max(8), litter: 0 },
            });
        }
    }
    out.sort_by_key(|l| (l.at[2], l.at[1], l.at[0]));
    out
}

/// Whether a renderer holding `sent` needs `now` (they differ).
pub fn changed(sent: Option<&[Leafy]>, now: &[Leafy]) -> bool { sent != Some(now) }
