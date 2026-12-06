//! Habits stage D (decision 12.19): **seeds that drift.** Some values were hand-picked, one for
//! everyone. With `S5Config::seeds` each person starts from their own, varied by hash, and some
//! drift with what happens to them or what the people near them do. Odd individuals (day
//! nappers, homebodies) are welcome.
//!
//! Per person (per mille of the old value unless said; started at `hash(seed, person, salt)`):
//! - `fire`: how much sitting at the evening fire together warms me to them (`rhythms::EV_FIRE`),
//!   750..1250. **Drifts with company there**: an evening at the fire with others moves it 1/16 of
//!   the way to `HI`; an evening at the fire alone, 1/16 of the way to `LO`.
//! - `smell`: how much someone's dirt puts me off them (`rhythms::EV_SMELL`), 750..1250. **Drifts
//!   by exposure to the people near me**: a day I smelt someone moves it 1/32 of the way to `LO`
//!   (used to it); a day I smelt no one, 1/64 of the way back to where it started.
//! - `nap`: 600..1100; at `NAP_AT` or above, sleep in the day is felt as sleep and counts where it
//!   happens (a tired habit may grow for the part of the day I nap in), as night's sleep always
//!   has. **Drifts with napping**: a day I napped moves it 1/32 of the way to 1250; a day I didn't,
//!   1/64 of the way to 600.
//! - `others_min`: the place-must-beat-alternatives test's least evidence (`grow::OTHERS_MIN`,
//!   5), 4..6. Fixed.
//! - `rates`: how fast my body cools, gets lonely and gets dirty (`rhythms::COLD_RATE`,
//!   `LONELY_RATE`, `DIRT_STEP`), 750..1250 each. A body's; fixed.
//! - `levels`: where my cold, loneliness and dirt start (everyone started at 0), 0..300 each.

use crate::rng::hash;

pub const LO: i32 = 250;
pub const HI: i32 = 1750;
pub const NAP_AT: i32 = 1000;
const SALT: u64 = 0x5eed;

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Seeds {
    pub fire: i32, pub smell: i32, pub nap: i32, pub others_min: u32, pub rates: [i32; 3], pub levels: [i32; 3],
    /// Where fire, smell and nap started (for drifting back, and measures).
    pub start: [i32; 3],
    /// Today: napped.
    pub napped: bool,
}

/// A value 750..1250 per mille for this person and salt.
fn spread(seed: u64, i: usize, salt: u64) -> i32 { 750 + (hash(seed, i as u64, SALT, salt) % 501) as i32 }

impl Seeds {
    pub fn new(seed: u64, i: usize) -> Seeds {
        let (fire, smell) = (spread(seed, i, 1), spread(seed, i, 2));
        let nap = 600 + (hash(seed, i as u64, SALT, 3) % 501) as i32;
        let others_min = ((super::grow::OTHERS_MIN as i32 * spread(seed, i, 4) + 500) / 1000) as u32;
        Seeds { fire, smell, nap, others_min, rates: [spread(seed, i, 5), spread(seed, i, 6), spread(seed, i, 7)], levels: [8, 9, 10].map(|k| (hash(seed, i as u64, SALT, k) % 301) as i32), start: [fire, smell, nap], napped: false }
    }
    pub fn naps(&self) -> bool { self.nap >= NAP_AT }
    /// A night: the drifts (see the module).
    pub fn night(&mut self, fire_with: Option<bool>, smelt: bool) {
        let to = |x: i32, t: i32, k: i32| x + (t - x) / k;
        match fire_with { Some(true) => self.fire = to(self.fire, HI, 16), Some(false) => self.fire = to(self.fire, LO, 16), None => {} }
        self.smell = if smelt { to(self.smell, LO, 32) } else { to(self.smell, self.start[1], 64) };
        self.nap = if self.napped { to(self.nap, 1250, 32) } else { to(self.nap, 600, 64) };
        self.napped = false;
    }
}
