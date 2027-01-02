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

/// The most green the renderer draws in straw, out of 1000: at hue 128 a
/// shoot on 0.35 of its upper blades, each 0.85 green (fv-render, `SHOOTS`).
pub const SHOOTS_MOST_PM: i64 = 300;
/// Live shares, out of 1000, between which a meadow turns from straw with
/// green shoots to green a tuft at a time (the lead's, 29 December).
pub const TURNS_PM: [i64; 2] = [200, 450];

/// How many of 1000 tufts with this live share are drawn as straw with shoots.
pub fn straw_tufts_pm(live: i64) -> i64 { ((TURNS_PM[1] - live) * 1_000 / (TURNS_PM[1] - TURNS_PM[0])).clamp(0, 1_000) }

/// A tuft's own number, 0 to 999, fixed by its place: it is drawn as straw
/// with shoots while [`straw_tufts_pm`] is above it.
pub fn tuft_pick(x: i64, y: i64) -> i64 {
    let mut s = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    s ^= s >> 15; s = s.wrapping_mul(0x2C1B_3C6D); s ^= s >> 12; s = s.wrapping_mul(0x297A_2D39); s ^= s >> 15;
    (s as u64 * 1_000 >> 32) as i64
}

/// Standing grass's hue from its live share, out of 1000, so that over many
/// tufts as much is drawn green as is alive. The renderer mixes evenly from
/// the season's green to straw as hue goes to 128. From there to 250 it
/// draws ever paler straw, with green shoots from [`SHOOTS_MOST_PM`] to none.
/// (One even run to 250 drew grass still 69 % alive 70 % of the way to straw.)
/// Straw can't show more green than its shoots, so above that share the
/// other tufts are drawn greener by what it lacks.
pub fn grass_hue(green: i64, live: i64, pick: i64) -> i64 {
    let (straw, shoots) = (straw_tufts_pm(live), live.min(SHOOTS_MOST_PM));
    if pick < straw { return 128 + (250 - 128) * (SHOOTS_MOST_PM - shoots) / SHOOTS_MOST_PM }
    let shown = (live * 1_000 - straw * shoots) / (1_000 - straw);
    green + (128 - green) * (1_000 - shown) / 1_000
}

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
        let pick = tuft_pick(col.x as i64, col.y as i64);
        // (Hues go in steps of 8, rounded down: up to 7 more, by tuft, so
        // that the meadow as a whole is neither greener nor browner for it.)
        let hue = grass_hue(green, live, pick) + pick % 8;
        let live_ug = col.live.clamp(0, dry);
        let (turgid, dead) = (grass::water_for(dry, live_ug), grass::water_for(dry, 0));
        let stress = if live_ug > 0 && turgid > dead { (turgid - c.water.0 - c.ice.0).max(0) * 255 / (turgid - dead) } else { 0 };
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

#[cfg(test)]
mod tests {
    use super::*;

    /// How green fv-render draws standing grass of this hue, 0 to 1: the
    /// season's green mixed out by hue 128 (`leafy_colour`), then shoots, as
    /// many as `shoots` says, on 0.35 of the upper blades and 0.85 green.
    fn drawn_green(hue: i64, green: i64) -> f64 {
        if hue < 128 { (128 - hue) as f64 / (128 - green) as f64 } else { 0.35 * 0.85 * (250 - hue).clamp(0, 122) as f64 / 122.0 }
    }

    /// A 100 × 100 meadow, as drawn (hues in steps of 8, [`q`]): how green,
    /// and how much of it is straw with shoots.
    fn meadow(green: i64, live: i64) -> (f64, f64) {
        let (mut seen, mut straw) = (0.0, 0.0);
        for y in 0..100 { for x in 0..100 {
            let pick = tuft_pick(x, y);
            let hue = q(grass_hue(green, live, pick) + pick % 8) as i64;
            seen += drawn_green(hue, green).min(1.0) / 1e4;
            if hue >= 128 { straw += 1.0 / 1e4 }
        } }
        (seen, straw)
    }

    #[test]
    fn a_meadow_is_drawn_as_green_as_it_is_alive_and_turns_a_tuft_at_a_time() {
        let (mut worst, mut step) = (0f64, 0f64);
        for green in [0, 20, 39, 48] {
            let mut before: Option<f64> = None;
            for pct in 0..=100 {
                let (seen, straw) = meadow(green, pct * 10);
                worst = worst.max((seen - pct as f64 / 100.0).abs());
                if let Some(b) = before { step = step.max((straw - b).abs()) }
                before = Some(straw);
            }
        }
        eprintln!("green drawn is at most {worst:.3} off the live share; the straw share moves at most {step:.3} for 1 % alive");
        assert!(worst < 0.03, "green drawn is {worst:.3} off the live share");
        assert!(step < 0.06, "the straw share jumps by {step:.3} for 1 % alive");
    }
}
