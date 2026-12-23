//! **What coat an animal wears: by species, day of the year and age (WO30).** Drawing only: a pure
//! function of the sim's state ([`coat`]), read by [`crate::draw`]; nothing flows back.
//!
//! What changes and when is from the sources named at each value; the full table, with every page
//! and the disagreements between them, is the store's
//! `research/figure-looks-2026-12-22/coats.md`. Marks: [S] sourced; [B] read off the length of a
//! bar in the British Deer Society's roe leaflet (±5 days, not printed dates); [M] measured; [U] no
//! source. **Only the hare's back, belly and winter rump are measured: every other sRGB value here,
//! the leveret's coat and the hare's summer rump among them, is an estimate [U] of the words quoted
//! beside it.** Days are days of the year, 0 = 1 January.
//!
//! Simplified: a moult is a blend from one coat's colour to the other's over the whole body, not
//! the patchy body it is in life (roe start at the neck and limbs, foxes at the legs), and coats
//! differ in colour only, not in thickness.

use crate::species::{FOX_I, HARE_I, ROE_I, TIT_I};
use crate::units::YEAR_D;
use fv_draw::{Figure, Mark, Part};

type Rgb = [u8; 3];

const WHITE: Rgb = [0xf2, 0xf0, 0xea];
const BLACK: Rgb = [0x18, 0x16, 0x16];

/// Individuals moult up to this many days before or after the mean [U].
pub const SPREAD_D: i32 = 7;

/// `a` to `b` by `t` (0 … 1).
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8)
}

/// 0 before `from`, 1 after `to`, straight between.
fn ramp(x: f32, from: f32, to: f32) -> f32 { ((x - from) / (to - from)).clamp(0.0, 1.0) }

/// A number fixed for the animal, 0 … 1; `salt` for a different one.
fn own(id: u32, salt: u32) -> f32 { ((id ^ salt).wrapping_mul(2_654_435_761) >> 16) as f32 / 65_536.0 }

/// What tells an animal's coat from another's: the tick it was born and its sex, which its carcass
/// keeps (a carcass has a number of its own, not the animal's), so the coat it dies in stays its
/// own. Littermates of one sex share it.
pub fn key(born: u32, female: bool) -> u32 { born.wrapping_mul(2).wrapping_add(female as u32) }

/// How much of the winter coat an animal wears (1 = all): gone over the `spring` moult's days,
/// back over the `autumn` one's, both shifted by its own few days.
fn winter(doy: u32, id: u32, spring: (f32, f32), autumn: (f32, f32)) -> f32 {
    let d = (doy % YEAR_D) as f32 - (own(id, 0) * 2.0 - 1.0) * SPREAD_D as f32;
    1.0 - ramp(d, spring.0, spring.1) + ramp(d, autumn.0, autumn.1)
}

/// The colours (per [`fv_draw::Part`]) and patches of species `sp`'s coat on day `doy` of the
/// year, for an animal `age_d` days old. `id` ([`key`]) makes individuals differ by a few days (and
/// one fox in six lack the white tail tip).
pub fn coat(sp: u8, doy: u32, age_d: u32, id: u32) -> ([Rgb; 7], Vec<(Mark, Rgb)>) {
    let mut c = Figure::default().colours;
    let (body, horn, marks) = match sp {
        ROE_I => roe(doy, age_d, id),
        HARE_I => hare(doy, age_d, id),
        FOX_I => fox(doy, age_d, id),
        TIT_I => tit(),
        _ => return (c, Vec::new()),
    };
    c[if sp == TIT_I { Part::Feather } else { Part::Fur } as usize] = body;
    c[Part::Horn as usize] = horn;
    (c, marks)
}

/// Roe deer.
/// - Summer "sleek, bright rusty red" (British Deer Society leaflet [S]); winter "dull, grey-brown"
///   (same; "slate grey" on its web page [S]).
/// - Moults: winter to summer about 3 May–6 June, summer to winter about 3 September–4 October
///   (the leaflet's bars [B]); April–June and September–October (Handbook of the Mammals of the
///   World [S]). The young change before the old: in May and September, against June and October
///   (Frankonia's guide to roe [S], a trade guide). So: up to a year old, days 120–150 and 245–272;
///   from three years, 130–165 and 258–287, and between the two in between [U] (Forestry Commission leaflet 45: adults late September to
///   mid-October [S]).
/// - Rump "yellowish, or even orange, in summer and turns white in winter"; "one, or sometimes two,
///   white patches on the throat" in winter (leaflet 45 [S]; that they go in summer is [U]).
/// - Black round the muzzle all year (Handbook [S]).
/// - Kids are "reddish… spotted with white" (leaflet 45 [S]) on the sides and back; the spots start
///   to fade at six weeks and are gone by about five months (Handbook [S]), leaving "a dull brown
///   until it eventually changes to the winter coat" (leaflet 45 [S]).
fn roe(doy: u32, age_d: u32, id: u32) -> (Rgb, Rgb, Vec<(Mark, Rgb)>) {
    const SUMMER: Rgb = [0xa0, 0x5a, 0x34];
    const WINTER: Rgb = [0x7c, 0x70, 0x62];
    const KID: Rgb = [0x84, 0x50, 0x34];
    const KID_DULL: Rgb = [0x7a, 0x5c, 0x46];
    const SPOTS: Rgb = [0xdc, 0xcc, 0xb4];
    let age = age_d as f32;
    let old = ramp(age, YEAR_D as f32, 3.0 * YEAR_D as f32);
    let at = |young: f32, grown: f32| young + (grown - young) * old;
    let autumn = (at(245.0, 258.0), at(272.0, 287.0));
    // Before its first winter coat an animal wears the kid's: born from May on, it is under
    // eight months old then. It has no winter coat to lose in its first spring.
    let kid = age_d < 240 && doy % YEAR_D >= 100;
    let spring = if kid { (-20.0, -19.0) } else { (at(120.0, 130.0), at(150.0, 165.0)) };
    let w = winter(doy, id, spring, autumn);
    let faded = ramp(age, 42.0, 150.0);
    let warm = if kid { mix(KID, KID_DULL, faded) } else { SUMMER };
    let body = mix(warm, WINTER, w);
    let mut marks = vec![(Mark::Rump, mix(mix(warm, [0xe0, 0xb0, 0x70], 0.6), WHITE, w)), (Mark::Face, BLACK)];
    if w > 0.0 { marks.push((Mark::Throat, mix(body, WHITE, w * 0.7))) }
    // The spots go with the coat they are in, or before it.
    let spots = (1.0 - faded) * (1.0 - w);
    // (Drawn far bigger than life at this size, so a good deal fainter.)
    if kid && spots > 0.05 { marks.push((Mark::Spots, mix(body, SPOTS, spots * 0.65))) }
    (body, [0x2a, 0x24, 0x20], marks)
}

/// Brown hare. The one coat here with measured colours [M] (`BACK`, `RUMP_WINTER` and the belly;
/// `FIRST` and `RUMP_SUMMER` are estimates [U]): Rugge et al. 2009 (*Ital. J. Anim.
/// Sci.* 8 suppl. 2: 802–804), CIE L*a*b* by colorimeter on six captive females, turned into sRGB
/// (D65). Only their readings of closed fur, as it is seen, are used for the back and flank; the
/// withers were read with the fur parted.
/// - Back: the nape, L* 46.7, a* 6.1, b* 8.6. (Grizzled fur, so a mean of tawny and black.) Knee
///   and shins, paler: 60.1, 3.9, 10.4 (the knee; the forelegs and feet the same [U]). Belly
///   88.8, −0.5, 2.1. Over the tail: the rump, 55.3, 3.1, 7.7, parted fur [M].
/// - Borowski 1964 (*Acta Theriol.* 9: 217–231, hares from Poland through the year [S]): over the
///   tail the hare is ash-grey all year, light grey in winter and "dirty-grey" in summer; the back
///   keeps its colours, varying more between hares than between seasons.
/// - Same study: spring moult February–June, most in April, traces only in June; autumn moult
///   September–November, most in October; young hares' first coat is "clayey-dun, without trace of
///   black". (Another account says leverets are born in the adult's colour, GBIF [S].)
/// - They moult first at 1.25–1.75 kg (GBIF [S]), about two months old ([U], from ~1 kg at 35
///   days [S]).
/// - Tail black above, white below (GBIF [S]): from above it is the black that shows. Black patches
///   on the backs of the ear tips (GBIF [S]).
/// - Not drawn: the white star on the forehead that about one hare in ten has (Borowski [S]).
/// - **Drawn about twice as tawny as measured,** by eye: as light, but with a* and b* some 1.8 to
///   2.5 times the readings above (the owner: looking right matters more than being right). At this
///   size, in shade and on brown earth, the measured fur read as a grey rabbit's.
fn hare(doy: u32, age_d: u32, id: u32) -> (Rgb, Rgb, Vec<(Mark, Rgb)>) {
    const BACK: Rgb = [0x8c, 0x67, 0x4a];
    const KNEE: Rgb = [0xae, 0x8a, 0x67];
    const FIRST: Rgb = [0x9c, 0x7b, 0x5f]; // [U]
    const RUMP_WINTER: Rgb = [0x96, 0x81, 0x6e];
    const RUMP_SUMMER: Rgb = [0x87, 0x6d, 0x57]; // [U]
    let w = winter(doy, id, (45.0, 165.0), (245.0, 330.0));
    let grown = ramp(age_d as f32, 45.0, 75.0);
    let back = mix(FIRST, BACK, grown);
    let leg = mix(back, KNEE, grown);
    // (The tail after the rump, which takes in its root.)
    let marks = vec![(Mark::Belly, [0xe0, 0xdf, 0xdb]), (Mark::Rump, mix(back, mix(RUMP_SUMMER, RUMP_WINTER, w), grown)), (Mark::Legs, leg), (Mark::TailTip, BLACK), (Mark::EarTips, BLACK)];
    // (Its feet are furred: no dark hoof or claw to see.)
    (back, leg, marks)
}

/// Red fox (wildlifeonline.me.uk's pages on cubs, moult, appearance and coat colour [S]).
/// - "Orangey-red coat, with a white bib and belly with black 'socks'".
/// - One long moult: shedding from early April, new hair on the back and tail by late August or
///   early September, underfur thickening October–November. In the summer coat the underside looks
///   darker and the back lighter.
/// - Cubs are dark grey-brown at birth (the sources say grey, chocolate and grey-black), chocolate
///   brown at about two weeks, have a white muzzle and red patches on the face by four weeks and
///   the adult's colours by six, still woolly; guard hairs give the gloss at eight weeks.
/// - Cubs don't moult in their first year: no summer coat before they are a year old.
/// - The white tail tip shows at birth; 83 % of 46 British skins had one.
fn fox(doy: u32, age_d: u32, id: u32) -> (Rgb, Rgb, Vec<(Mark, Rgb)>) {
    const PRIME: Rgb = [0xc8, 0x62, 0x1e];
    const SUMMER: Rgb = [0xc4, 0x74, 0x3c];
    const BIRTH: Rgb = [0x48, 0x40, 0x3c];
    const CHOCOLATE: Rgb = [0x4c, 0x32, 0x22];
    const WOOLLY: Rgb = [0xae, 0x66, 0x36];
    const SOCKS: Rgb = [0x26, 0x1e, 0x1a];
    let age = age_d as f32;
    let (body, belly) = if age_d < YEAR_D {
        let dark = mix(BIRTH, CHOCOLATE, ramp(age, 4.0, 14.0));
        let red = ramp(age, 28.0, 42.0);
        (mix(mix(dark, WOOLLY, red), PRIME, ramp(age, 42.0, 56.0)), mix(dark, WHITE, red))
    } else {
        let w = winter(doy, id, (90.0, 180.0), (242.0, 320.0));
        (mix(SUMMER, PRIME, w), mix([0xbc, 0xb0, 0xa0], WHITE, w))
    };
    let mut marks = Vec::new();
    // The face turns before the body.
    let face = ramp(age, 21.0, 28.0);
    if age_d < 42 && face > 0.0 { marks.push((Mark::Head, mix(body, PRIME, face * 0.8))) }
    if face > 0.0 { marks.push((Mark::Throat, mix(body, WHITE, if age_d < YEAR_D { face } else { 1.0 }))) }
    marks.push((Mark::Belly, belly));
    marks.push((Mark::Legs, SOCKS));
    if own(id, 0x5eed) < 0.83 { marks.push((Mark::TailTip, WHITE)) }
    (body, [0x22, 0x1c, 0x1a], marks)
}

/// Great tit, all year: black cap and a black stripe down the throat and breast, white cheeks,
/// yellow breast and belly, olive-green back, blue-grey wings; blue-grey legs and beak.
fn tit() -> (Rgb, Rgb, Vec<(Mark, Rgb)>) {
    ([0x7a, 0x8c, 0x3c], [0x5c, 0x66, 0x74], vec![
        (Mark::Head, [0x14, 0x14, 0x18]), (Mark::Throat, [0x14, 0x14, 0x18]), (Mark::Face, [0xf4, 0xf4, 0xf0]),
        (Mark::Breast, [0xe4, 0xd0, 0x3c]), (Mark::Belly, [0xe8, 0xd8, 0x50]), (Mark::Back, [0x7a, 0x8c, 0x3c]),
        (Mark::Wings, [0x6c, 0x7c, 0x92]),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fur(sp: u8, doy: u32, age: u32) -> Rgb { coat(sp, doy, age, 1).0[Part::Fur as usize] }
    fn mark(sp: u8, doy: u32, age: u32, m: Mark) -> Option<Rgb> { coat(sp, doy, age, 1).1.iter().find(|x| x.0 == m).map(|x| x.1) }
    /// How much redder than grey.
    fn red(c: Rgb) -> i32 { c[0] as i32 - c[2] as i32 }

    #[test]
    fn roe_are_red_in_summer_and_grey_in_winter() {
        const OLD: u32 = 1_500;
        assert!(red(fur(ROE_I, 200, OLD)) > 90 && red(fur(ROE_I, 10, OLD)) < 35 && red(fur(ROE_I, 350, OLD)) < 35);
        // White rump and throat patch in winter; neither white in summer.
        assert!(mark(ROE_I, 10, OLD, Mark::Rump).unwrap()[2] > 220 && mark(ROE_I, 200, OLD, Mark::Rump).unwrap()[2] < 120);
        assert!(mark(ROE_I, 10, OLD, Mark::Throat).is_some() && mark(ROE_I, 200, OLD, Mark::Throat).is_none());
        // A yearling changes before an old deer, spring and autumn.
        assert!(red(fur(ROE_I, 140, 400)) > red(fur(ROE_I, 140, OLD)));
        assert!(red(fur(ROE_I, 262, 480)) < red(fur(ROE_I, 262, OLD)));
    }

    #[test]
    fn kids_are_spotted_until_autumn() {
        let gap = |doy, age| mark(ROE_I, doy, age, Mark::Spots).map(|s| s[1] as i32 - fur(ROE_I, doy, age)[1] as i32).unwrap_or(0);
        // Born on day 150: bright to six weeks, fading, gone by five months.
        assert!(gap(151, 1) > 60 && gap(190, 40) > 60);
        assert!(gap(240, 90) > 10 && gap(240, 90) < 60, "{}", gap(240, 90));
        assert_eq!(gap(300, 150), 0);
        // Whenever it's born, a kid is red and spotted, with none of the grey its elders are losing.
        for born in 130..=175 { for id in 0..50 {
            let day = |a| coat(ROE_I, born + a, a, id);
            for a in 0..40 { assert_eq!((day(a).0, &day(a).1), (day(0).0, &day(0).1), "born {born}, {a} days old") }
            assert!(red(day(0).0[Part::Fur as usize]) > 70 && day(0).1.iter().all(|m| m.0 != Mark::Throat));
        } }
        // In its winter coat by November, like the rest; not a kid next summer.
        assert_eq!(fur(ROE_I, 310, 160), fur(ROE_I, 310, 1_500));
        assert_eq!(fur(ROE_I, 200, 415), fur(ROE_I, 200, 1_500));
        for doy in 0..365 { assert!(mark(ROE_I, doy, 800, Mark::Spots).is_none()) }
    }

    #[test]
    fn hares_keep_their_back_and_are_paler_over_the_tail_in_winter() {
        assert_eq!(fur(HARE_I, 10, 900), fur(HARE_I, 190, 900));
        let rump = |doy| mark(HARE_I, doy, 900, Mark::Rump).unwrap();
        assert!(rump(10)[1] > rump(200)[1] + 10 && red(rump(200)) < red(fur(HARE_I, 200, 900)));
        // A leveret is plainer and paler until its first moult.
        assert!(fur(HARE_I, 110, 10)[1] > fur(HARE_I, 110, 900)[1]);
        assert_eq!(fur(HARE_I, 175, 75), fur(HARE_I, 175, 900));
    }

    #[test]
    fn fox_cubs_turn_from_brown_to_red() {
        let lum = |c: Rgb| c.iter().map(|v| *v as i32).sum::<i32>();
        // Born on day 73. Dark for the first four weeks, the face first, red at six to eight.
        assert!(lum(fur(FOX_I, 87, 14)) < 180 && red(fur(FOX_I, 87, 14)) > red(fur(FOX_I, 73, 0)));
        assert!(mark(FOX_I, 87, 14, Mark::Throat).is_none());
        assert!(red(mark(FOX_I, 101, 28, Mark::Head).unwrap()) > red(fur(FOX_I, 101, 28)) + 40);
        assert!(red(fur(FOX_I, 115, 42)) > 100);
        assert_eq!(fur(FOX_I, 129, 56), fur(FOX_I, 10, 900));
        // No moult in the first year; a summer coat after it.
        assert_eq!(fur(FOX_I, 200, 127), fur(FOX_I, 10, 900));
        assert_ne!(fur(FOX_I, 200, 900), fur(FOX_I, 10, 900));
        let tipped = (0..1_000).filter(|&id| coat(FOX_I, 0, 900, id).1.iter().any(|m| m.0 == Mark::TailTip)).count();
        assert!((780..880).contains(&tipped), "{tipped}");
    }

    /// No coat jumps from one day to the next: as an animal lives through its years, no colour
    /// channel moves by more than a moult's daily step, and the year's end joins its start.
    #[test]
    fn coats_change_smoothly_through_a_life() {
        for (sp, born) in [(ROE_I, 150u32), (ROE_I, 130), (ROE_I, 175), (HARE_I, 45), (HARE_I, 273), (FOX_I, 73), (FOX_I, 110)] {
            for id in 1..20 {
                let day = |a: u32| coat(sp, (born + a) % YEAR_D, a, id);
                for a in 0..4 * YEAR_D {
                    let ((c, m), (d, n)) = (day(a), day(a + 1));
                    let step = (0..7).flat_map(|p| (0..3).map(move |k| (p, k))).map(|(p, k)| c[p][k].abs_diff(d[p][k])).max().unwrap();
                    assert!(step <= 12, "species {sp} id {id} age {a}: fur jumps by {step}");
                    for x in &m { if let Some(y) = n.iter().find(|y| y.0 == x.0) { for k in 0..3 { assert!(x.1[k].abs_diff(y.1[k]) <= 40, "species {sp} id {id} age {a}: {:?}", x.0) } } }
                }
            }
        }
    }
}
