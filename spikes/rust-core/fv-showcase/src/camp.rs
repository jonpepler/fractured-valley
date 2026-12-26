//! The villagers: a mind-lab village (the brains worker's accepted arm,
//! T3-base13t with `emptyfade` and `harmwalk`, one village of six, no
//! wanderers), run on mind-lab's own
//! km-scale map and drawn through a window round its hut.
//!
//! The brains worker's advice (22 Dec 18:00): villagers forage over
//! kilometres, so draw a window round the hut and let people walk out of
//! frame and back, never squeeze their positions. Here 1 m of mind-lab is
//! 1 m (10 cells) of the engine world, with the village's hut put on the
//! engine hut's door. Reading `sim.w.bodies` doesn't change mind-lab's sim
//! or its hash.
//!
//! Mind-lab's day 0 is the spring equinox (day of year 79).
//!
//! The region's weather is read from the same sim (`w.weather`), so the
//! villagers and the film see one weather.

use fv_mind_lab::wild::sense::{Act, Posture};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::{DAY_S, TICK};

/// The people's recipe: the accepted arm with foraging from hunger's two parts, on by default for
/// people after the 5-seed year (store `runs/windbody/`).
pub const ARM: &str = "T3-base13t+emptyfade+harmwalk";
/// Day of the year of mind-lab's day 0.
pub const DAY0_DOY: u32 = 79;

pub struct Camp {
    pub s: Sim,
    pub mode: String,
    /// The village's hut in mind-lab metres.
    pub hut_m: (i32, i32),
    /// The village's hearth, metres from its hut (mind-lab puts it 6 m east).
    pub hearth_m: (i32, i32),
    /// Last position per person (for heading).
    last: Vec<(i32, i32)>,
    pub heading: Vec<f32>,
    pub threads: usize,
}

/// What a person is doing, for drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Person { pub idx: usize, pub x_m: f32, pub y_m: f32, pub heading: f32, pub doing: Doing,
    /// Sex and age in years, where mind-lab keeps them (its `births` part); else None.
    pub woman: Option<bool>, pub age_y: Option<u32> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing { Walk, Run, Gather, Stand, Sit, Sleep }

impl Camp {
    pub fn new(seed: u64, days: u32) -> Camp {
        let mode = expand_mode(&format!("{ARM}+small+v1+p6+w0"));
        let s = Sim::build(&Spec::new(&mode, seed, days));
        let h = s.w.huts[0].0;
        let hut_m = (s.w.places[h].x, s.w.places[h].y);
        let hh = s.w.huts[0].1;
        let hearth_m = (s.w.places[hh].x - hut_m.0, s.w.places[hh].y - hut_m.1);
        let n = s.w.bodies.len();
        let last = s.w.bodies.iter().map(|b| (b.x, b.y)).collect();
        Camp { s, mode, hut_m, hearth_m, last, heading: vec![0.0; n], threads: 1 }
    }

    /// Seconds since mind-lab's start.
    pub fn now_s(&self) -> u64 { self.s.w.t }

    /// Steps to `t` seconds since mind-lab's start.
    pub fn run_to(&mut self, t: u64) {
        while self.s.w.t + TICK <= t {
            let order: Vec<usize> = (0..self.s.folk.len()).collect();
            self.s.step(self.threads, &order);
            let b = &self.s.w.bodies;
            if self.last.len() < b.len() { self.last.resize(b.len(), (0, 0)); self.heading.resize(b.len(), 0.0); }
            for (i, body) in b.iter().enumerate() {
                let (px, py) = self.last[i];
                if (body.x, body.y) != (px, py) { self.heading[i] = ((body.y - py) as f32).atan2((body.x - px) as f32) }
                self.last[i] = (body.x, body.y);
            }
        }
    }

    /// The living members of the village.
    pub fn people(&self) -> Vec<Person> {
        self.s.w.bodies.iter().enumerate().filter(|(_, b)| b.alive && !b.wanderer && b.village == 0).map(|(i, b)| {
            let doing = if b.asleep || matches!(b.act, Act::Sleep) { Doing::Sleep } else {
                match (b.act, b.posture) {
                    (Act::Flee { run: true, .. }, _) | (_, Posture::Running) => Doing::Run,
                    (Act::Walk { .. } | Act::WalkTo(_) | Act::Flee { .. }, _) | (_, Posture::Walking) => Doing::Walk,
                    (Act::Eat(_) | Act::PickUp(_) | Act::Drink(_) | Act::Wash(_), _) => Doing::Gather,
                    (Act::Tend(_) | Act::LightFire(_), _) => Doing::Gather,
                    (_, Posture::Lying) => Doing::Sit,
                    _ => Doing::Stand,
                }
            };
            let w = &self.s.w;
            let woman = w.ext3.female.get(i).copied();
            let age_y = (woman.is_some()).then(|| (w.age(i).max(0) / 365) as u32);
            Person { idx: i, x_m: (b.x - self.hut_m.0) as f32, y_m: (b.y - self.hut_m.1) as f32, heading: self.heading.get(i).copied().unwrap_or(0.0), doing, woman, age_y }
        }).collect()
    }

    /// Each living villager's raw act, as mind-lab names it (for scans).
    pub fn acts(&self) -> Vec<(usize, String)> {
        self.s.w.bodies.iter().enumerate().filter(|(_, b)| b.alive && !b.wanderer && b.village == 0).map(|(i, b)| (i, format!("{:?}", b.act))).collect()
    }

    /// Mind-lab's day of the year (0 = 1 Jan) now.
    pub fn doy(&self) -> u32 { ((self.s.w.t / DAY_S) as u32 + DAY0_DOY) % 365 }
}
