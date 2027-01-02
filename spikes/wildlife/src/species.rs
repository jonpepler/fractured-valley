//! What the valley reads off the animals' sheets, which are in the crate `fv-kinds`: one file for each animal, every number with its source.
//! Here are only the sums over those numbers. To change one of an animal's numbers, change its sheet.

use crate::units::*;
pub use fv_kinds::{Kind, Plan, FOX, HARE, ROE, TIT};

/// The animals by index (`Animal::sp`), in the sheets' order.
pub static ALL: [&Kind; N] = fv_kinds::ALL;
/// How many there are. Loops go over this or `ALL`.
pub const N: usize = fv_kinds::ALL.len();
pub const ROE_I: u8 = 0;
pub const HARE_I: u8 = 1;
pub const FOX_I: u8 = 2;
pub const TIT_I: u8 = 3;
// (An animal's index is its number, as long as no kind is numbered past the things minds know that are no animals.)
const _: () = { let mut i = 0; while i < N { assert!(fv_kinds::ALL[i].id as usize == i); i += 1; } };

/// By index, a number for each kind that `list` gives one for (by the sheets' numbers), else 0.
const fn by_index(list: &[(u16, i32)]) -> [i32; N] {
    let (mut a, mut i) = ([0; N], 0);
    while i < N {
        let mut k = 0;
        while k < list.len() { if list[k].0 == fv_kinds::ALL[i].id { a[i] = list[k].1; } k += 1; }
        i += 1;
    }
    a
}
/// How much each kind wants each other kind as live prey (`Diet::prey`; per mille): by hunter, then prey.
pub static PREY: [[i32; N]; N] = { let (mut a, mut i) = ([[0; N]; N], 0); while i < N { a[i] = by_index(fv_kinds::ALL[i].food.diet.prey); i += 1; } a };
/// How much each kind fears each other from birth (`Mind::fears_pm`; per mille).
pub static FEARS: [[i32; N]; N] = { let (mut a, mut i) = ([[0; N]; N], 0); while i < N { a[i] = by_index(fv_kinds::ALL[i].mind.fears_pm); i += 1; } a };
/// Whether `hunter` takes live `prey`.
#[inline]
pub fn hunts(hunter: u8, prey: u8) -> bool { PREY[hunter as usize][prey as usize] > 0 }

pub fn season_pm(sp: u8, month: usize) -> i64 { ALL[sp as usize].body.burn_month_pm[month] }
/// The share of plant food `sp` digests in `month` (per mille).
#[inline]
pub fn plant_digest_pm(sp: u8, month: usize) -> i64 { ALL[sp as usize].food.keeps_plant_pm[month] }

/// Burn per tick (mJ) of a body with `lean` mg of lean, resting: FMR × (lean/adult)^0.75, with the power from a fixed table (no float in the
/// tick).
pub fn burn_mj_tick(k: &Kind, lean: i64) -> i64 { k.body.field_j_day * 1000 / DAY as i64 * burn_share(lean * 1000 / k.body.lean_mg.max(1)) / 1000 }
/// (x/1000)^0.75 × 1000 for x in per mille, by a 21-point table and linear interpolation.
pub fn burn_share(x: i64) -> i64 {
    const T: [i64; 21] = [0, 106, 178, 241, 299, 354, 405, 455, 503, 549, 595, 639, 682, 724, 765, 806, 846, 885, 924, 962, 1000];
    let x = x.clamp(0, 1000);
    let i = (x / 50) as usize;
    if i >= 20 { return 1000; }
    T[i] + (T[i + 1] - T[i]) * (x - i as i64 * 50) / 50
}

/// The functional response (`Food::half_mg`)'s share (per mille) of a full bite at `d` mg of patch food `fk`.
#[inline]
pub fn intake_pm(sp: u8, fk: usize, d: i64) -> i64 {
    // (Fruit and worms, food kinds past the five here, are taken as found: a bite gets what is on
    // the tile up to a full bite, worms one at a time (`sim::WORM_MG_TICK`), so a bare tile gives
    // nothing. As a flat 1000 whatever the amount, a fox's remembered average rose to the full
    // worth of fruit while it stood on picked-over fruit or on worms that were not up, every vole
    // patch fell below it, and both founding foxes starved within weeks.)
    if fk >= 5 {
        let full = ALL[sp as usize].food.bite_mg.max(1);
        // Rabbits come whole and seldom: what a tick of hunting them is worth on average, the chance
        // of a kill (`sim::RABBIT_CATCH_PPM`, by density) times a rabbit. As a full bite wherever a
        // gram of rabbit stood, they outranked voles everywhere and the fox hunted little else.
        if fk == 8 {
            return crate::sim::rabbit_ppm(d) * (crate::world::RABBIT_MG / 1000) / full;
        }
        let cap = if fk == 7 { full.min(crate::sim::WORM_MG_TICK) } else { full };
        return d.clamp(0, cap) * 1000 / full;
    }
    let h = ALL[sp as usize].food.half_mg.get(fk).copied().unwrap_or(0);
    if h <= 0 { return 1000; }
    let d = d.max(0);
    // (Insects: a bird's full bite; for anything on the ground, one beetle at a time.)
    if fk == 4 && ALL[sp as usize].body.plan != Plan::Bird {
        let full = ALL[sp as usize].food.bite_mg.max(1);
        return d * 1000 / (d + h) * full.min(crate::sim::BEETLE_MG_TICK) / full;
    }
    // (A bird's seed: one at a time, however much lies there.)
    let share = d * 1000 / (d + h);
    if fk == 2 && ALL[sp as usize].body.plan == Plan::Bird { share.min(crate::sim::SEED_MG_TICK * 1000 / ALL[sp as usize].food.bite_mg.max(1)) } else { share }
}
/// The diet weight of patch food `fk` on a tile of habitat `hab` for species `sp` (`diet` its general weight): in the herb layer of meadow and
/// open ground the share that is forbs (`Food::forbs_pm`) is worth browse. Wood and scrub herb layers are unchanged.
#[inline]
pub fn herb_weight(sp: u8, fk: usize, hab: crate::world::Habitat, diet: i64) -> i64 {
    use crate::world::Habitat;
    let f = &ALL[sp as usize].food;
    if f.forbs_pm > 0 && fk == 0 && matches!(hab, Habitat::Meadow | Habitat::Open) {
        (diet * (1000 - f.forbs_pm) + f.diet.browse as i64 * f.forbs_pm) / 1000
    } else { diet }
}
/// The searched-out share (`world::Searched`) that species `sp` reads and raises for patch food
/// `fk` (`usize::MAX` for foods past the five patch foods, fruit and worms, which are not
/// searched out): seed is searched apart by birds (slot 2) and by mammals (ground mast, `MAST_SLOT`).
#[inline]
pub fn search_slot(sp: u8, fk: usize) -> usize {
    if fk >= 5 { usize::MAX } else if fk == 2 && ALL[sp as usize].body.plan != Plan::Bird { crate::world::MAST_SLOT } else if fk == 0 && ALL[sp as usize].food.forbs_pm > 0 { crate::world::FORB_SLOT } else { fk }
}
/// The weight a species' mind sets on patch food `fk` on a tile of habitat `hab` in `month`: the herb layer's (`herb_weight`) times the
/// season's quality (`Food::quality_pm`).
#[inline]
pub fn food_weight(sp: u8, fk: usize, hab: crate::world::Habitat, diet: i64, month: usize) -> i64 {
    let w = herb_weight(sp, fk, hab, diet);
    if fk < 3 { w * ALL[sp as usize].food.quality_pm[fk][month.min(11)] / 1000 } else { w }
}
/// What a forager can find of `d` mg with `searched` per mille searched out.
#[inline]
pub fn findable(d: i64, searched: i64) -> i64 { d.max(0) * (1000 - searched.clamp(0, 1000)) / 1000 }
/// Digestible protein (per mille of dry mass) in each food kind (`brain::NFK`: grass, browse, seed,
/// voles, insects, carrion, fruit, worms, rabbits). Plants: 920 of each 1,000 of crude protein is
/// digested, less 22 per mille of all dry matter lost in the gut (3.5 g N/kg: grasscutter; porcupine
/// 2.8, cattle 4.7 [S]). Crude protein: grass 130, browse 110, seed and mast 100, fruit 60 (rose hips
/// 67-84, others lower [S]) [U but for fruit]. Animal food: 750 of lean is protein [U], 880 of it
/// digested (culpeo foxes on rats, Silva et al. 2005 [S, full text]).
pub const PROTEIN_PM: [i64; 9] = [98, 79, 70, 660, 660, 660, 33, 660, 660];
/// The same for species `sp` (`Food::fruit_protein_pm`).
pub fn protein_pm(sp: u8, fk: usize) -> i64 { if fk == 6 { ALL[sp as usize].food.fruit_protein_pm } else { PROTEIN_PM[fk] } }
/// The protein in a mg of lean tissue (µg) [U].
pub const LEAN_PROTEIN_UG: i64 = 750;

/// Which hunter that the valley does not have took an animal of species `sp` at `age_d` whose draw (under `bg_death_ppm`) was `r`
/// (`Family::hunters`); `None` for the unknown causes.
pub fn hunter_of(sp: u8, age_d: u32, r: u32) -> Option<&'static str> {
    let f = &ALL[sp as usize].family;
    if age_d >= f.other_deaths_d[0] { return None; }
    let mut upto = 0;
    f.hunters.iter().find(|h| { upto += h.ppm; r < upto }).map(|h| h.name)
}
/// The daily chance (per million) of dying of agents not modelled (`Family::other_deaths_ppm`: a labelled stand-in, ruling R1: raptors,
/// mustelids, cats, corvids, weather and disease), for species `sp` at `age_d`. Drawn once a day by a hash; the body is left as a carcass
/// for scavengers (`sim::Cause::Other`) but for what a hunter takes with it.
#[inline]
pub fn bg_death_ppm(sp: u8, age_d: u32) -> u32 {
    let f = &ALL[sp as usize].family;
    f.other_deaths_ppm[f.other_deaths_d.iter().position(|&d| age_d < d).unwrap_or(3)]
}

/// Whether the young of `sp` lie up, hidden by keeping still (`Family::lie_up_d`).
pub fn lies_up(sp: u8) -> bool { lies_up_d(sp) > 0 }
pub fn lies_up_d(sp: u8) -> u32 { ALL[sp as usize].family.lie_up_d }
pub fn hide_graze_d(sp: u8) -> u32 { ALL[sp as usize].family.graze_hidden_d }
pub fn dusk_fed(sp: u8) -> bool { ALL[sp as usize].family.dusk_fed }

/// The lean (mg) a well-fed animal of `age_d` days has.
pub fn grown_lean(sp: u8, age_d: i64) -> i64 {
    let (s, c) = (ALL[sp as usize], ALL[sp as usize].family.grown_pm);
    let pm = match c.windows(2).find(|w| age_d < w[1].0) { Some(w) => w[0].1 + (w[1].1 - w[0].1) * (age_d - w[0].0).max(0) / (w[1].0 - w[0].0), None => 1000 };
    s.family.born_lean_mg + (s.body.lean_mg - s.family.born_lean_mg) * pm / 1000
}
/// The lean (mg) a well-fed animal with `lean` puts on in tick `t` of its life: the pace of the curve where one of its size stands on it.
pub fn grow_mg(sp: u8, lean: i64, t: u32) -> i64 {
    let (s, c) = (ALL[sp as usize], ALL[sp as usize].family.grown_pm);
    let all = s.body.lean_mg - s.family.born_lean_mg;
    let Some(w) = c.windows(2).find(|w| (lean - s.family.born_lean_mg) * 1000 < w[1].1 * all) else { return 0 };
    let (gain, over) = (all * (w[1].1 - w[0].1), (w[1].0 - w[0].0) * crate::units::DAY as i64 * 1000);
    gain * (t as i64 + 1) / over - gain * t as i64 / over
}

#[cfg(test)]
mod hunter_tests {
    use super::*;
    /// The hunters' shares follow the kills they stand for, and with the unknown causes make up the whole chance.
    #[test]
    fn leveret_hunters_share_out_the_deaths() {
        for h in HARE.family.hunters { assert!((h.ppm as i64 - 35_600 * 79 / 100 * h.kills as i64 / 16).abs() <= 2, "{}: {}", h.name, h.ppm); }
        let all: u32 = HARE.family.hunters.iter().map(|h| h.ppm).sum();
        let unknown = bg_death_ppm(HARE_I, 5) - all;
        assert!((unknown as i64 - 3_560).abs() <= 10, "{unknown}");
        assert_eq!(hunter_of(HARE_I, 5, 0), Some("marten"));
        assert_eq!(hunter_of(HARE_I, 5, all - 1), Some("crow"));
        assert_eq!(hunter_of(HARE_I, 5, all), None);
        assert_eq!((hunter_of(HARE_I, 30, 0), hunter_of(ROE_I, 5, 0)), (None, None));
    }
}
