//! What a body meets the ground with: a sole, a hoof, a hip. How that then lands is
//! worked out where a stone's or a log's landing is ([`Landing`]): the same steps,
//! the same ground, the same air. All that is a body's own is here: how heavy the
//! part is that stops, and how soft it is.
//!
//! Then the weight comes on, over the whole step ([`Print::press`]). It squashes
//! whatever lies loose further, and what is dry cracks. This is most of a footstep on
//! litter; on hard ground there is hardly anything.
//!
//! With + − × ÷ √ only, rounded to integers, like the rest.

use crate::ground::Ground;
use crate::strike::{cube_root, Crunch, Landing, Pad, Strike, FLESH_LOSS};

const PI: f64 = core::f64::consts::PI;
const G: f64 = 9.806_65;

/// What comes down: so heavy, on such a pad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb { pub kg: f64, pub pad: Pad }

impl Limb {
    /// It strikes at `speed` m/s, the rest of the body carrying its weight if it is
    /// `borne`. `beside`: where the ground is pressed already.
    pub fn land(&self, on: &Ground, speed: f64, borne: bool, beside: Option<&Landing>) -> Option<Landing> {
        let mut l = Landing::soft(self.kg, speed, self.pad, borne, on)?;
        if let Some(b) = beside { l.beside(b) }
        l.go(&mut 2_000_000, f64::INFINITY, &mut |_, _, _, _| {});
        Some(l)
    }
}

/// What a landing sounds, `wait_us` into the tick.
pub fn told(l: &Landing, wait_us: u32) -> Option<Strike> { l.tell(0, 0).map(|s| Strike { wait_us, ..s }) }

/// Something cracking under a weight or between teeth, and nothing else.
pub fn cracking(crunch: Crunch) -> Strike { Strike { wait_us: 0, partials: Vec::new(), click: Default::default(), thump: Default::default(), crunch, later: Vec::new(), mass_g: 0, speed_mm_s: 0, contact_us: 0 } }

/// Where part of a sole has landed and stands.
#[derive(Clone, Default)]
pub struct Print { pub landing: Option<Landing>, /** Work of cracking not told yet, J. */ pub due: f64, /** What its pieces rubbed on each other as it was last pressed, pJ. */ pub rubbed: i64 }

impl Print {
    /// `load` N come on it: what cracks, heard over `us`.
    pub fn press(&mut self, load: f64, us: u32) -> Crunch {
        let Some(l) = self.landing.as_mut() else { return Crunch::default() };
        let spent = l.press(load);
        let mut loudest = None;
        for (p, j) in l.packs().into_iter().zip(spent) { if let Some(p) = p.filter(|_| j > 0.0) { if loudest.is_none_or(|(most, _, _)| j * p.heard > most) { loudest = Some((j * p.heard, j, p)) } } }
        let Some((_, j, p)) = loudest else { return Crunch::default() };
        self.rubbed += (j * p.rub * 1e3) as i64;
        // (Less than one crack's worth waits for the rest of it.)
        self.due += j;
        if self.due < p.crack { return Crunch::default() }
        let j = core::mem::take(&mut self.due);
        Crunch { us, pj: (j * (p.heard - p.rub) * 1e3) as i64, cracks: (j / p.crack) as u32, hz: p.crack_hz as u32 }
    }
}

/// The foot of one kind of animal, by its weight and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sole {
    /// The heel, with what of the leg stops with it. (What stands on hooves or
    /// toes has none.)
    pub heel: Option<Limb>,
    /// The ball and toes: what slaps down after the heel, or all there is.
    pub ball: Limb,
    /// How fast it comes down, as a share of how fast the body goes.
    pub fall: f64,
    /// Hooves: the horn that meets the ground first.
    pub hoof: Option<Limb>,
}

impl Limb {
    /// The same with only `part` of its sole meeting the ground.
    pub fn even(&self, part: f64) -> Limb { Limb { pad: Pad { area: self.pad.area * part, stiff: self.pad.stiff * part, ..self.pad }, ..*self } }
}

impl Sole {
    /// A bare human foot, of someone `kg` heavy and `m` tall.
    ///
    /// The heel stops with 6.3 % of the body behind it (Chi and Schmitt 2005,
    /// walking), coming down at 0.57 m/s, hardest after 17.5 ms (twelve barefoot
    /// walkers of 77 kg on average: the paper in DESIGN.md), taken at 1.3 m/s, a
    /// usual walk. That says how stiff the pad is, and that goes with how wide a
    /// sole is, so with height. Heel 35 cm², ball and toes 60 cm² for
    /// 1.70 m (round figures, from memory: they put 220 kPa under the heel, and
    /// 286 at its hardest spot was measured). A foot by itself is 1.45 % of the body.
    pub fn person(kg: f64, m: f64) -> Sole {
        let size = m / 1.7;
        let pad = Pad::stopping(35e-4, 0.063 * 77.0, 0.57, 0.0175);
        let pad = Pad { area: pad.area * size * size, stiff: pad.stiff * size, ..pad };
        Sole { heel: Some(Limb { kg: 0.063 * kg, pad }), ball: Limb { kg: 0.0145 * kg, pad: Pad { area: 60e-4 * size * size, stiff: pad.stiff * 60.0 / 35.0, ..pad } }, fall: 0.57 / 1.3, hoof: None }
    }

    /// One of `feet` feet of an animal `kg` heavy that stands on its toes or hooves.
    ///
    /// From hoofed animals of 18 to 3,157 kg (Warner and others 2013): 1.3 % of
    /// the body stops with the foot, within 24 ms in a walk, longer in larger
    /// ones by M^(1/6). They come down at 0.28·M^0.13 m/s walking and 0.69·M^0.09
    /// in a slow run, which is a third or so of how fast they go. Standing, a
    /// red deer presses 39 kPa (the paper in DESIGN.md), taken as one of 100 kg;
    /// others by M^(1/4), as larger animals press harder [guess for the power:
    /// foot area goes with M^0.7 to 0.9 in carnivores, whose feet these stand for].
    pub fn animal(kg: f64, feet: f64, hoofed: bool) -> Sole {
        let r = kg / 100.0;
        let press = 38_700.0 * r.sqrt().sqrt();
        let area = kg * G / press / feet;
        let stops = 0.013 * kg;
        // (0.28·M^0.13, near enough M^(1/8): three roots.)
        let walks = 0.51 * r.sqrt().sqrt().sqrt();
        // A hoof's edge meets the ground first: its horn (3 GPa, a thousandth
        // of the animal [guesses]) on a patch 5 mm across: a plain spring.
        let hoof = hoofed.then(|| { let a = 0.0025; Limb { kg: 0.001 * kg, pad: Pad { area: PI * a * a, stiff: 2.0 * a * 3e9, power: 1, loss: 0.0 } } });
        Sole { heel: None, ball: Limb { kg: stops, pad: Pad::stopping(area, stops, walks, 0.012 * cube_root(r.sqrt())) }, fall: 0.36, hoof }
    }
}

/// What a body `size` times a grown man's falls on: a person falling on their hip
/// stops with 28 of 70 kg on 47 kN/m (what a panel of those who test hip
/// protectors settled on: the paper in DESIGN.md), taken for a fall at 2.5 m/s, and
/// lands on 2 dm² of it [guess].
pub fn hip(size: f64) -> Pad {
    let deep = 2.5 * (28.0 / 47e3f64).sqrt();
    Pad { area: 0.02 * size * size, stiff: 1.5 * 28.0 * 2.5 * 2.5 / (deep * deep * deep) * size, power: 2, loss: FLESH_LOSS }
}
