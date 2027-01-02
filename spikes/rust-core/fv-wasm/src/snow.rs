//! Lying snow in the sandbox (`fv_core::snow`): the layer's clock, which gives it
//! the plants' weather in 3-hour blocks, and hands on what reaches the ground.
//!
//! **Off** until [`Sandbox::lie_snow`]: a world without it saves, hashes and grows
//! as before. **Which day it is** is the plants' calendar's: skipping days for rot or
//! for plants takes the layer through them, whichever comes first, once each; in
//! play it takes the next block every three hours of the world's own time
//! ([`TICKS_PER_BLOCK`]), on the same tick for every player. The water that ran out of
//! the snow, and rain on bare ground, is kept by day until the plants have had it,
//! and reaches them and rot in place of the day's rain and snow: so snow waters
//! nothing until it melts.
//!
//! **Labelled gaps:** the valley itself is at 15 °C all year, so its layer lies on
//! ground that is as warm as the air has been for a month instead ([`GROUND_DAYS`]),
//! and a meadow under snow neither cools nor stops growing. The wind is the plants'
//! 2 m/s every day. What melts in play waits for the next skip to reach the soil.
//! Playing for days takes the layer ahead of the calendar, which only skips move: the next
//! skip then moves plants and rot through days the snow has had already.
//! Ground dug or flooded in play is seen at the next block. Meltwater comes to
//! the soil at the air's temperature, not 0 °C, as rain does.

use crate::sandbox::Sandbox;
use fv_core::snow::{Block, Snow};
use fv_core::substance::FACE_MM2;
use fv_core::tables::tables;
use fv_core::units::Temperature;
use fv_plants::calendar::{Climate, DAYS_PER_YEAR, LAT_UDEG};
use fv_plants::flora::Flora;
use fv_plants::planet::blocks;
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

/// This clock's entry in a save (`Sim::ext`), beside the layer's own section.
pub(crate) const TAG: u32 = u32::from_le_bytes(*b"SNWC");
const VERSION: u8 = 1;
/// More water than can reach a face in a day, µm: ten times the deepest pack's.
const MOST_DAY_UM: i64 = 1_000_000_000;
/// Three hours of 50 ms ticks.
pub const TICKS_PER_BLOCK: u64 = 3 * 3_600_000 / fv_core::world::TICK.0 as u64;
const PER_DAY: u64 = blocks::PER_DAY as u64;
/// The ground half a metre down is the mean of this many days' air \[U\]: about the
/// fortnight's lag the year's swing has there. It gives its warmth up
/// through 0.5 m of soil at 1 W/(m·K) \[U\], mW/(m²·K).
pub const GROUND_DAYS: u64 = 30;
pub const GROUND_G: i64 = 2_000;
/// The wind at 10 m, mm/s, that is the plants' 2 m/s at 2 m by FAO-56's equation 47.
pub const WIND_MM_S: i64 = fv_plants::water::WIND_MM_S * 1_000 / 748;

/// Where the layer has got to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Clock {
    /// The next block it takes, counted from the calendar's first day.
    next: u64,
    /// What reached the ground since the day began, µg on a face, with what was left
    /// under a µm from the days before.
    ground: i64,
    /// What reached it on each whole day the plants haven't had yet, µm.
    days: BTreeMap<u64, i64>,
}

/// The eight blocks of day `day` of the plants' calendar, as the layer takes them.
pub fn weather(f: &Flora, day: u64) -> [Block; blocks::PER_DAY] {
    let d = f.weather_on_day(day);
    let lat = match &f.climate { Climate::Planet(p) => p.lat_udeg, _ => LAT_UDEG };
    let abs = f.start_doy as u64 + day;
    let doy = (abs % DAYS_PER_YEAR as u64) as u16;
    // Cloud from the day's share of the light above the air, which a clear sky makes
    // 0.75 and an overcast one 0.25 (FAO-56, equation 35, the other way round).
    let above = fv_plants::water::above_air_j(doy as u32, |h| fv_plants::planet::Climate::sun_dir(&f.climate, doy, h, lat)[2]).max(1);
    let cloud = (1_000 - (d.global_j * 1_000 / above - 250) * 2).clamp(0, 1_000);
    // (Before the calendar's first day: that day's.)
    let ground = (1..=GROUND_DAYS).map(|k| f.weather_on_day(day.saturating_sub(k)).air_mc).sum::<i64>() / GROUND_DAYS as i64;
    let at = |mc: i64| Temperature(273_150 + mc);
    blocks::of(&d, abs as u32, lat).map(|b| Block {
        ms: blocks::HOURS as i64 * 3_600_000,
        air: at(b.air_mc),
        vapour_ug_per_l: tables().saturated_at(at(b.air_mc)) * b.rel_humidity_permille / 1_000,
        sun_j: b.global_j,
        cloud_permille: cloud,
        wind_mm_s: WIND_MM_S,
        rain_um: b.rain_um, snow_um: b.snow_um,
        ground: at(ground), ground_g: GROUND_G,
    })
}

/// Whether [`Sandbox::snow_clock_bytes`]'s bytes read, or why not (tests).
pub fn clock_reads(b: &[u8]) -> Result<(), String> { Clock::read(b).map(|_| ()) }

impl Clock {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut o = vec![VERSION];
        o.extend_from_slice(&self.next.to_le_bytes());
        o.extend_from_slice(&self.ground.to_le_bytes());
        o.extend_from_slice(&(self.days.len() as u32).to_le_bytes());
        for (d, um) in &self.days { o.extend_from_slice(&d.to_le_bytes()); o.extend_from_slice(&um.to_le_bytes()) }
        o
    }

    /// [`Clock::bytes`], or why not: never panics, whatever the bytes.
    pub(crate) fn read(b: &[u8]) -> Result<Clock, String> {
        const HEAD: usize = 1 + 8 + 8 + 4;
        if b.len() < HEAD || b[0] != VERSION { return Err("a snow clock cut short, or of another version".into()) }
        let u64_ = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        let next = u64_(1);
        let ground = u64_(9) as i64;
        let n = u32::from_le_bytes(b[17..21].try_into().unwrap()) as usize;
        if (b.len() - HEAD) % 16 != 0 || n != (b.len() - HEAD) / 16 { return Err("a snow clock of the wrong length".into()) }
        // (A million years, and a kilometre of water a day.)
        if next > 1_000_000 * DAYS_PER_YEAR as u64 * PER_DAY || !(0..=MOST_DAY_UM * FACE_MM2).contains(&ground) { return Err("a snow clock out of bounds".into()) }
        let list: Vec<(u64, i64)> = (0..n).map(|k| (u64_(HEAD + 16 * k), u64_(HEAD + 16 * k + 8) as i64)).collect();
        if list.windows(2).any(|w| w[0].0 >= w[1].0) || list.iter().any(|&(d, um)| d >= next / PER_DAY || !(0..=MOST_DAY_UM).contains(&um)) { return Err("a snow clock's days out of order or out of bounds".into()) }
        Ok(Clock { next, ground, days: list.into_iter().collect() })
    }
}

#[wasm_bindgen]
impl Sandbox {
    /// Lets the snow lie, from the plants' day on, or (`on` false) takes what lies back
    /// into the climate's store and stops. Between ticks, from a button. False if
    /// nothing changed.
    pub fn lie_snow(&mut self, on: bool) -> bool {
        if on == self.snow.is_some() { return false }
        self.sim.sync();
        if on {
            self.ready_flora();
            let day = self.flora.as_ref().map_or(0, |f| f.day);
            // (Rot may have had some days' rain already: those stay as they were.)
            #[cfg(feature = "rot")]
            let day = if self.rot.is_some() { day.max(self.rain_day()) } else { day };
            self.snow = Some(Clock { next: day * PER_DAY, ..Clock::default() });
            self.sim.snow = Some(Box::new(Snow::over(&self.sim.world)));
        } else {
            self.snow = None;
            if let Some(mut l) = self.sim.snow.take() { l.clear(&mut self.sim.books) }
        }
        true
    }

    /// How deep snow lies, mm: the mean over the open ground (0 with the layer off).
    pub fn snow_lying_mm(&self) -> f64 {
        let Some(l) = self.lying_snow() else { return 0.0 };
        let um: i128 = l.packs().map(|(p, n)| p.depth as i128 * n as i128).sum();
        um as f64 / 1_000.0 / l.open_faces().max(1) as f64
    }
}

impl Sandbox {
    /// The lying snow (none: off, the default).
    pub fn lying_snow(&self) -> Option<&Snow> { self.sim.snow.as_deref() }

    /// Takes the layer to the end of day `day` of the plants' calendar, if it hasn't been.
    pub fn lie_through(&mut self, day: u64) { self.snow_to((day + 1) * PER_DAY) }

    /// The whole days whose water the plants haven't had yet, that water, µm, and the
    /// next block the layer takes (tests, probes).
    pub fn snow_water_waiting(&self) -> (usize, i64, u64) { self.snow.as_ref().map_or((0, 0, 0), |c| (c.days.len(), c.days.values().sum(), c.next)) }

    /// Whether the clock has come as far as day `day` (it always has, for the plants' and
    /// rot's days: a save that says otherwise would have it step for ever).
    pub(crate) fn snow_reached(&self, day: u64) -> bool { self.snow.as_ref().is_none_or(|c| c.next / PER_DAY >= day) }

    /// The clock's bytes in a save (tests).
    pub fn snow_clock_bytes(&self) -> Vec<u8> { self.snow.as_ref().map_or_else(Vec::new, |c| c.bytes()) }

    /// Takes the layer up to the calendar's block `end`.
    pub(crate) fn snow_to(&mut self, end: u64) {
        let (Some(c), Some(f)) = (self.snow.as_mut(), self.flora.as_ref()) else { return };
        if c.next >= end { return }
        self.sim.sync();
        let fv_core::sim::Sim { snow: Some(l), world, books, .. } = &mut self.sim else { return };
        l.look_again(world, books);
        let mut day = u64::MAX;
        let mut w = [Block::default(); blocks::PER_DAY];
        while c.next < end {
            if c.next / PER_DAY != day { day = c.next / PER_DAY; w = weather(f, day) }
            let b = &w[(c.next % PER_DAY) as usize];
            let (came, faces) = (l.step(b, books).to_ground, l.open_faces());
            // Shared over the faces open now; with none, what falls, as with the layer off.
            c.ground += if faces > 0 { (came / faces as i128) as i64 } else { (b.rain_um + b.snow_um) * FACE_MM2 };
            c.next += 1;
            if c.next % PER_DAY != 0 { continue }
            // The day is whole.
            c.days.insert(day, c.ground / FACE_MM2);
            c.ground %= FACE_MM2;
        }
        // The days the plants have had are done with.
        c.days = c.days.split_off(&f.day);
    }

    /// The layer taken through day `day`, and the water that reached the ground on
    /// it, µm, in place of its rain and snow: none with the layer off, or for a day
    /// from before it was on.
    pub(crate) fn snow_day(&mut self, day: u64) -> Option<i64> {
        self.lie_through(day);
        self.snow.as_ref()?.days.get(&day).copied()
    }

    /// In play: the next block, every three hours of ticks.
    pub(crate) fn snow_tick(&mut self) {
        if self.sim.world.tick % TICKS_PER_BLOCK != 0 { return }
        if let Some(c) = &self.snow { self.snow_to(c.next + 1) }
    }
}
