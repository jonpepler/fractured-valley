//! What sounded, where, how loud and in which bands. Integers only, so the
//! events don't depend on thread count or machine. They do depend on when the
//! ears were made (`Ears` looks at some things every few ticks and isn't
//! saved), so two peers' events can differ: nothing in the world may act on
//! them yet.

/// Octave bands, by centre frequency. Eight bands cover what the sources
/// here produce; finer resolution would cost more than it adds.
pub const BANDS: usize = 8;
pub const BAND_HZ: [u32; BANDS] = [63, 125, 250, 500, 1000, 2000, 4000, 8000];

/// A source with no place: heard the same everywhere (the wind's rumble at
/// the listener's own ears).
pub const AMBIENT: [i32; 3] = [i32::MIN, i32::MIN, i32::MIN];

/// What kind of thing sounded. The spectrum each kind radiates is a fixed
/// shape per kind (and material); the *amount* always comes from the
/// simulation's own numbers.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Kind {
    /// Combustion roar: the flame's turbulent heat release, low and broad.
    FireRoar = 0,
    /// A crackle pop: one discrete snap from burning cells.
    FireCrackle = 1,
    /// Wind with no obstacle: the pseudo-noise of turbulence at the
    /// listener's ears. Always [`AMBIENT`].
    WindOpen = 2,
    /// Leaves and blades brushing one another in the wind.
    WindVeg = 3,
    /// A falling piece hitting something: loudness from the kinetic energy
    /// it lost this tick (the engine's own books), bands by material.
    Impact = 4,
    /// Matter coming loose (a bond giving way, a collapse starting).
    Break = 5,
    /// Water arriving on a surface (rain, pouring): patter whose loudness
    /// follows the mass that arrived this tick.
    Water = 6,
    /// Water at the boil: the simmer of the whole patch.
    Boil = 7,
    /// One bubble collapsing in boiling water: a short chirp.
    Bubble = 8,
    /// Stems shedding eddies in the wind.
    WindHum = 9,
}

pub const KINDS: usize = 10;

impl Kind {
    pub fn from_u8(v: u8) -> Option<Kind> {
        use Kind::*;
        Some(match v { 0 => FireRoar, 1 => FireCrackle, 2 => WindOpen, 3 => WindVeg, 4 => Impact, 5 => Break, 6 => Water, 7 => Boil, 8 => Bubble, 9 => WindHum, _ => return None })
    }

    /// A transient is a one-shot (its strength is an energy, pJ); the rest
    /// hold while their cause does (strength a power, pW).
    pub fn transient(self) -> bool { matches!(self, Kind::FireCrackle | Kind::Impact | Kind::Break | Kind::Bubble) }

    /// How the kind's acoustic output is shared between the octave bands,
    /// in parts of 4096. Shapes, not measurements: each is a plausible
    /// reading of published spectra (from memory, not checked) — fire roar peaks in
    /// the low hundreds of Hz [Strahle 1978]; crackle pops are short and
    /// bright; wind at the ear is low-frequency pseudo-noise [Strasberg
    /// 1988]; foliage hiss sits at 1–4 kHz [Fégeant 1999]; rain patter
    /// peaks in the kHz; impact bands follow the material's ring
    /// [Akay 1978]. Every number is a guess within those shapes.
    pub fn bands(self, material: u8) -> [u16; BANDS] {
        use Kind::*;
        match self {
            FireRoar => [1100, 1100, 800, 500, 300, 180, 80, 36],
            FireCrackle => [0, 40, 200, 400, 800, 1200, 1000, 456],
            WindOpen => [1800, 1200, 600, 300, 120, 50, 20, 6],
            WindVeg | WindHum => crate::wind::FLAP,
            Impact | Break => material_bands(material),
            Water => [100, 150, 300, 600, 900, 1000, 700, 346],
            Boil => [150, 250, 500, 900, 1000, 800, 350, 146],
            Bubble => [0, 0, 100, 400, 1400, 1400, 600, 196],
        }
    }
}

/// Impact bands by what was struck (or what broke): soil takes a dull thud,
/// wood a mid knock, stone and brick a bright clack, iron a ring. Shapes
/// after the damping ranking in Akay's review of impact noise [Akay 1978];
/// the numbers are guesses.
pub fn material_bands(material: u8) -> [u16; BANDS] {
    use fv_core::substance as s;
    match material {
        s::STONE | s::ORE => [100, 200, 400, 700, 1000, 1000, 500, 196],
        s::BRICK | s::MORTAR => [150, 250, 500, 800, 950, 850, 400, 146],
        s::IRON => [50, 100, 200, 500, 900, 1200, 800, 346],
        s::WOOD | s::KINDLING => [400, 900, 1100, 800, 500, 250, 100, 46],
        s::SOIL => [1500, 1200, 800, 400, 150, 40, 6, 0],
        _ => [500, 800, 900, 800, 600, 350, 120, 26], // grass, leaves, moss: soft rustle-thud
    }
}

/// One sound the world carries this tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    /// The material that gives the sound its colour (substance id): what was
    /// struck, what the wind blows through, what burns. 0 where it has none.
    pub material: u8,
    /// A second party, where there is one (the falling piece's own
    /// substance at an impact). 0 where there is none.
    pub material2: u8,
    /// Where, in cells ([`AMBIENT`]: everywhere). Area sources (a burning
    /// brick) give the mean place of what sounds in their 8-cell brick.
    pub at: [i32; 3],
    /// How strong: picowatts of acoustic power while it holds (continuous
    /// kinds), or picojoules of acoustic energy (transients). Always from
    /// the simulation's own integers.
    pub strength: i64,
    /// Seeded character for playback (a pop's pitch, a bubble's size):
    /// deterministic, from the world's seed, tick and place.
    pub seed: u64,
    /// What a landing piece rings with ([`Kind::Impact`] only).
    pub strike: Option<Box<crate::strike::Strike>>,
    /// What else its sound is worked out from, for the kinds that have it.
    pub how: How,
}

/// The cause of a sound in its own numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    #[default]
    Plain,
    /// [`Kind::FireRoar`]: the loudness is the flame's, not `strength`,
    /// which stays the bare measure of its heat.
    Flame(crate::fire::Flame),
    /// [`Kind::FireCrackle`].
    Pop(crate::fire::Pop),
    /// [`Kind::WindVeg`].
    Stir(crate::wind::Stir),
    /// [`Kind::Water`].
    Drops(crate::drops::Drops),
    /// [`Kind::WindHum`]: its pitch, Hz.
    Hum(i64),
    /// [`Kind::WindOpen`]: its power in each octave.
    Rumble([i64; BANDS]),
}

impl Event {
    pub fn new(kind: Kind, material: u8, at: [i32; 3], strength: i64, seed: u64) -> Event { Event { kind, material, material2: 0, at, strength, seed, strike: None, how: How::Plain } }

    /// How loud: sound power (pW) or energy (pJ).
    pub fn loud(&self) -> i64 { if let How::Flame(f) = &self.how { f.bands.iter().sum() } else { self.strength } }

    /// The event's bands: its kind's shape, in parts of 4096 of [`Event::loud`].
    /// A knock's are its own partials', sorted into octaves.
    pub fn bands(&self) -> [u16; BANDS] {
        match &self.how {
            How::Flame(f) => { let total = self.loud().max(1) as i128; return f.bands.map(|v| (v as i128 * 4096 / total) as u16) }
            How::Rumble(v) => { let total = self.loud().max(1) as i128; return v.map(|v| (v as i128 * 4096 / total) as u16) }
            How::Drops(d) => return crate::drops::bands(self.material, d),
            How::Stir(s) => return crate::wind::rustle_bands(s),
            How::Hum(hz) => return crate::wind::hum_bands(*hz),
            How::Pop(p) => return p.bands(),
            How::Plain => {}
        }
        let Some(s) = &self.strike else { return self.kind.bands(self.material) };
        let mut pj = [0i64; BANDS];
        for p in &s.partials { pj[band_of(p.dhz / 10)] += p.pj }
        // (A click is a whole cycle, a thump half a swing.)
        for (p, half) in [(s.click, 1), (s.thump, 2)] { if p.pj > 0 { pj[band_of(1_000_000 / (p.us * half).max(1))] += p.pj } }
        let total = pj.iter().sum::<i64>().max(1) as i128;
        pj.map(|v| (v as i128 * 4096 / total) as u16)
    }
}

/// The octave band a pitch falls in.
pub fn band_of(hz: u32) -> usize { (0..BANDS - 1).find(|&b| (hz as u64) * (hz as u64) < 2 * BAND_HZ[b] as u64 * BAND_HZ[b] as u64).unwrap_or(BANDS - 1) }

/// Integer square root (floor), for distances and wind speeds.
pub fn isqrt(v: i64) -> i64 {
    if v <= 0 { return 0 }
    let mut x = (v as u64).isqrt() as i64;
    // (u64::isqrt is exact; the clamp below only guards a future edit.)
    while x > 0 && x * x > v { x -= 1 }
    x
}
