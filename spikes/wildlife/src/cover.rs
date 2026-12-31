//! **Hunting by ground covered** (`sim::Switches::cover`, a trial; design: store `wip/wo34/hunting-is-walking-design.md`). A fox gets voles from
//! the ground it walks over, not from the time it stands: for a walk of so many metres, voles there × (metres × width searched) / area, of which
//! a share is caught. Standing brings nothing. The ground walked over is what is searched out (`world::Searched`).
//!
//! One walk finds both: a fox after rabbits takes the voles it passes, and the other way round.
//!
//! Rabbits: the chance of a kill (`sim::rabbit_ppm`) is by the metre walked, the same for a tick of hunting walk as it was for a tick of standing, so
//! no number is new. The ground isn't searched out of them: they come and go from their burrows. (They are only a density on each tile;
//! seeing, stalking and rushing one needs rabbits that are animals.)
//!
//! No source gives the width searched, so it is a setting, run low and high side by side. It must never be fitted to how far foxes walk.
use crate::units::*;

/// What a vole holds (mg dry): about 7.5 g, as `brain::gud_kind`.
pub const VOLE_MG: i64 = 7_500;
/// Ticks to kill and eat one, standing [U: two minutes].
pub const HANDLE_TICKS: i64 = 8;
const TILE_CM2: i64 = TILE_CM as i64 * TILE_CM as i64;

/// How a hunter covers ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cover {
    /// The width it searches for voles as it walks (dm), 1 to 31.
    pub width_dm: u8,
    /// Voles caught of those met (%), 1 to 100.
    pub catch_pc: u8,
    /// Every vole and rabbit caught is one more death; else those caught would have died that day anyway, as far as such deaths go.
    pub extra: bool,
    /// Rabbits are killed at half the rate: a trial of how much rests on `sim::RABBIT_CATCH_PPM`, which has no source.
    pub half_rabbits: bool,
}

impl Cover {
    pub fn new(width_dm: u8, catch_pc: u8, extra: bool, half_rabbits: bool) -> Option<Cover> { ((1..=31).contains(&width_dm) && (1..=100).contains(&catch_pc)).then_some(Cover { width_dm, catch_pc, extra, half_rabbits }) }
    /// As `WILD_COVER` gives it: width in cm (tens), voles caught in %, then `extra` or `halfrabbits` or both: `100,23,extra`.
    pub fn parse(s: &str) -> Option<Cover> {
        let p: Vec<&str> = s.split(',').collect();
        let (w, c): (u32, u8) = (p.first()?.parse().ok()?, p.get(1)?.parse().ok()?);
        let more = &p[2..];
        if w % 10 != 0 || !matches!(more, [] | ["extra"] | ["halfrabbits"] | ["extra", "halfrabbits"]) { return None; }
        Cover::new(u8::try_from(w / 10).ok()?, c, more.contains(&"extra"), more.contains(&"halfrabbits"))
    }
    /// In 14 bits, for the save: 0 is no such switch.
    pub fn bits(c: Option<Cover>) -> u32 { c.map_or(0, |c| c.width_dm as u32 | (c.catch_pc as u32) << 5 | (c.extra as u32) << 12 | (c.half_rabbits as u32) << 13) }
    pub fn from_bits(b: u32) -> Option<Option<Cover>> {
        if b == 0 { return Some(None); }
        if b >> 14 != 0 { return None; }
        Cover::new((b & 31) as u8, (b >> 5 & 127) as u8, b >> 12 & 1 == 1, b >> 13 == 1).map(Some)
    }
    /// The chance (per million) of a rabbit in a tick of hunting walk where a tile holds `d` mg of them.
    pub fn rabbit_ppm(self, d: i64) -> i64 { crate::sim::rabbit_ppm(d) / if self.half_rabbits { 2 } else { 1 } }
    /// The share of a tile (per million) that a walk of `cm` searches.
    pub fn share_ppm(self, cm: i64) -> i64 { (cm.max(0) * self.width_dm as i64 * 10 * 1_000_000 / TILE_CM2).min(1_000_000) }
    /// What a walk of `cm` catches where a tile holds `d` mg to be found.
    pub fn caught(self, d: i64, cm: i64) -> i64 { (d.max(0) as i128 * self.share_ppm(cm) as i128 * self.catch_pc as i128 / 100_000_000) as i64 }
    /// How far it gets in a tick at a hunting walk of `full` cm, less the time its catches take.
    pub fn step(self, d: i64, full: i64) -> i64 { full * VOLE_MG / (VOLE_MG + HANDLE_TICKS * self.caught(d, full)) }
    /// What a tick of that catches (mg).
    pub fn bite(self, d: i64, full: i64) -> i64 { self.caught(d, self.step(d, full)) }
    /// The least a tile must hold (mg) for a tick to catch `mg`; `None`: no density does.
    pub fn enough(self, mg: i64, full: i64) -> Option<i64> {
        let room = VOLE_MG - HANDLE_TICKS * mg;
        let share = self.share_ppm(full) as i128 * self.catch_pc as i128;
        if room <= 0 || share == 0 { return None; }
        Some((mg as i128 * VOLE_MG as i128 * 100_000_000 / (room as i128 * share)) as i64 + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_the_voles_is_about_half_the_catch_and_standing_catches_none() {
        let c = Cover::new(10, 23, false, false).unwrap();
        // 200 a hectare is 9.6 g a tile. 6 m by 1 m of its 64 m², 23 % caught: 207 mg.
        assert_eq!(c.caught(9_600, 600), 207);
        assert_eq!(c.caught(4_800, 600), 103);
        assert_eq!(c.caught(9_600, 0), 0);
        assert!(c.step(9_600, 600) < c.step(4_800, 600) && c.step(0, 600) == 600);
        for mg in [10, 41, 200] { let d = c.enough(mg, 600).unwrap(); assert!((mg - 2..=mg + 2).contains(&c.bite(d, 600)), "{mg}: {d} gives {}", c.bite(d, 600)); }
    }
    #[test]
    fn the_switch_goes_into_bits_and_back_and_nothing_else_does() {
        let mut good = 0;
        for b in 0..1u32 << 15 { if let Some(c) = Cover::from_bits(b) { assert_eq!(Cover::bits(c), b); good += 1; } }
        assert_eq!(good, 1 + 31 * 100 * 4);
        assert_eq!(Cover::parse("100,23,extra"), Cover::new(10, 23, true, false));
        assert_eq!(Cover::parse("200,60,extra,halfrabbits"), Cover::new(20, 60, true, true));
        for bad in ["", "100", "105,23", "100,0", "100,23,x", "320,23", "100,23,extra,1", "100,23,extra,extra"] { assert_eq!(Cover::parse(bad), None, "{bad}"); }
    }
}
