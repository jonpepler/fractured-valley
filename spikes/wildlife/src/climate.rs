//! **Snow lying in the valley: a daily series from outside the simulation.** The wildlife reads the
//! day's snow only through [`snow_on`], so another source (a weather model, another station) can take
//! the station record's place by adding a [`Winter`]. The snow is the same over the whole valley: woods
//! keep no less of it here, though a closed canopy catches some [labelled gap]. Plants, voles, rabbits
//! and great tits do not feel it [labelled gap].
use std::sync::OnceLock;

/// The day's snow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Snow {
    /// Depth (cm).
    pub cm: i64,
    /// Whether it has thawed and frozen again since it fell (the rule, by the day's warmest and coldest,
    /// is in the data file's head; its thresholds are [U], no crust was recorded).
    pub crust: bool,
}

/// Where the winters come from (`sim::Switches::winter`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Winter {
    /// No snow, ever.
    #[default]
    None = 0,
    /// RAF Lyneham, Wiltshire, 1962-1982: lowland southern England, where the valley's temperatures
    /// are from (`world::TEMP_10`). Three hard winters: 1962/63 (46 days with 10 cm or more, up to
    /// 35 cm), 1978/79 and 1981/82. Day 0 of a run is 1 January 1962; after 21 years it starts again.
    Lyneham = 1,
    /// The snow that a world with a weather of its own has lying today, told each day (`Sim::lay_snow`).
    Given(Snow) = 2,
}

impl Winter {
    /// For a save: 0 none, 1 Lyneham, and from 2 on the given snow, crust in the lowest bit and the depth above it.
    pub fn bits(self) -> u32 { match self { Winter::None => 0, Winter::Lyneham => 1, Winter::Given(s) => 2 + (s.crust as u32 | (s.cm.clamp(0, 9_999) as u32) << 1) } }
    pub fn from_bits(b: u32) -> Option<Winter> {
        match b { 0 => Some(Winter::None), 1 => Some(Winter::Lyneham), _ => { let x = b - 2; (x >> 1 <= 9_999).then_some(Winter::Given(Snow { cm: (x >> 1) as i64, crust: x & 1 == 1 })) } }
    }
}

fn lyneham() -> &'static [Snow] {
    static D: OnceLock<Vec<Snow>> = OnceLock::new();
    D.get_or_init(|| include_str!("../data/snow-lyneham-1962-1982.txt").lines().filter(|l| !l.starts_with('#')).flat_map(|l| l.split_whitespace())
        .map(|w| Snow { cm: w.trim_end_matches('c').parse().expect("a depth in cm"), crust: w.ends_with('c') }).collect())
}

/// The snow lying on day `day` of a run.
pub fn snow_on(w: Winter, day: u32) -> Snow {
    match w {
        Winter::None => Snow::default(),
        Winter::Given(s) => s,
        Winter::Lyneham => { let d = lyneham(); d[day as usize % d.len()] }
    }
}

/// How high the chest is off the ground (cm), by species: snow this deep has to be ploughed through.
/// Roe 40 [S, second-hand: a Polish study]; hare 22 [U]; fox 34 [D: foxes start to wallow at 20 cm
/// (Halpin & Bissonette 1988 [S, second-hand]), the wrist joint in deer, 58 % of the chest height
/// (Parker et al. 1984 [S])]. Birds don't walk in it.
const CHEST_CM: [i64; 4] = [40, 22, 34, 0];
/// The deepest each sinks (cm): deer to the ground; a fox 4 (Pozzanghera et al. 2016, *Can. J. Zool.*
/// 94: 697-705 [S, read]: red fox prints in Alaska 4.1 ± 0.2 cm deep, in snow of 28-44 cm on average;
/// where they walked, which leans to firm snow); a hare 10 [U: broad furred feet;
/// labelled gap: a source is to be found, since it sets who starves in a hard winter: a hare pays twice as much to walk at this depth].
/// (It was 20 for a fox,
/// the deepest prints of Halpin & Bissonette 1988, not the usual ones: foxes then paid 2.9 times as
/// much to walk, and starved within a fortnight of the first deep snow.)
const SINK_CM: [i64; 4] = [i64::MAX, 10, 4, 0];
/// **What walking in snow costs** (tenths of a per cent more than on bare ground), by how far the leg
/// sinks as a share of the chest height, every 10 %: (0.71 + 2.6 (ρ − 0.2)) x e^((0.0191 + 0.016
/// (ρ − 0.2)) x) per cent at x per cent (Parker, Robbins & Hanley 1984, *J. Wildl. Manage.* 48:
/// 474-488, Fig. 7 [S]; mule deer and elk, taken for all), ρ = 0.3 g/cm³, between their powder and wet
/// snow [U]. Above the chest, as at it: they had to bound, which is dearer still.
const COST: [i64; 11] = [0, 119, 293, 541, 888, 1365, 2015, 2892, 4065, 5625, 7687];

/// The cost of moving through the snow, per mille of the cost on bare ground.
pub fn walk_pm(sp: u8, s: Snow) -> i64 {
    let (chest, sink) = (CHEST_CM[sp as usize], s.cm.min(SINK_CM[sp as usize]));
    if chest == 0 || sink <= 0 { return 1000; }
    let x = (sink * 100 / chest).min(100);
    let i = (x / 10) as usize;
    1000 + if i >= 10 { COST[10] } else { COST[i] + (COST[i + 1] - COST[i]) * (x % 10) / 10 }
}

/// Snow this deep (cm) hides all low plants and fallen seed: roe then live on trees and shrubs [S,
/// second-hand: above 30 cm the diet was almost all browse]. In between, in proportion [D]. (One
/// Norwegian study found no fall in low-plant feeding through the winter, Mysterud et al. 1997.)
const LOW_PLANTS_CM: i64 = 30;
/// The deepest snow (cm) foxes were seen to catch voles through [S, second-hand: Halpin & Bissonette
/// 1988; Willebrand et al. 2017 found success falls with depth, no curve read]. In between, in
/// proportion [D].
const POUNCE_CM: i64 = 25;
/// The same through crusted snow: on Wrangel Island's hard snow foxes jumped through at most about 15 cm
/// (Ovsyanikov 1993, in Bilodeau et al. 2013, *J. Mammal.* 94: 813-819 [S, read]: arctic foxes; they
/// jumped only where snow was shallow, and in their year of hardest snow not at all). Foxes also dig
/// for nests through 70-80 cm, whatever the depth, with success not measured [labelled gap].
const POUNCE_CRUST_CM: i64 = 15;

/// How much of what is there an animal gets at through the snow (per mille), by food kind
/// (`brain::NFK`). A bird feeds above it, off trees and bushes [labelled gap: tits do take fallen
/// beech mast].
#[inline]
pub fn reach_pm(sp: u8, fk: usize, s: Snow) -> i64 {
    if s.cm <= 0 || sp == crate::species::TIT_I { return 1000; }
    match fk {
        0 | 2 | 4 => (LOW_PLANTS_CM - s.cm).max(0) * 1000 / LOW_PLANTS_CM,
        3 => { let most = if s.crust { POUNCE_CRUST_CM } else { POUNCE_CM }; (most - s.cm).max(0) * 1000 / most }
        _ => 1000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::species::*;

    #[test]
    fn the_record_holds_three_hard_winters() {
        let d = lyneham();
        assert_eq!(d.len(), 21 * 365);
        // A winter from July: days with 10 cm or more, or the deepest.
        let w = |y: usize| { let a = (y - 1962) * 365; &d[a + 181..(a + 546).min(d.len())] };
        assert_eq!(w(1962).iter().filter(|s| s.cm >= 10).count(), 46);
        for y in [1962, 1978, 1981] { assert!(w(y).iter().filter(|s| s.cm >= 1).count() >= 18, "{y}"); }
        assert_eq!(snow_on(Winter::None, 380), Snow::default());
        assert_eq!(snow_on(Winter::Lyneham, 21 * 365 + 5), snow_on(Winter::Lyneham, 5));
    }

    #[test]
    fn deep_snow_is_dear_to_walk_in_and_hides_food() {
        let s = |cm| Snow { cm, crust: false };
        // Parker et al.: about five times as dear above bare ground at chest height in powder; between that and wet snow here.
        assert_eq!(walk_pm(ROE_I, s(40)), 8687);
        assert!((2300..2400).contains(&walk_pm(ROE_I, s(20))));
        assert_eq!((walk_pm(FOX_I, s(20)), walk_pm(TIT_I, s(30))), (walk_pm(FOX_I, s(60)), 1000));
        assert_eq!([0, 15, 30, 50].map(|c| reach_pm(ROE_I, 0, s(c))), [1000, 500, 0, 0]);
        assert_eq!(reach_pm(ROE_I, 1, s(50)), 1000);
        assert_eq!(reach_pm(FOX_I, 3, s(5)), 800);
        assert_eq!(reach_pm(FOX_I, 3, Snow { cm: 5, crust: true }), 666);
        assert_eq!(reach_pm(FOX_I, 3, Snow { cm: 15, crust: true }), 0);
    }
}
