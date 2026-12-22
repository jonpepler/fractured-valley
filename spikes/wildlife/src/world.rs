//! **The ecology valley (a labelled stand-in, design note §3).** A 2D valley on 8 m tiles with a
//! stream, meadow, open ground, scrub and broadleaf wood; plant tissue per tile with seasonal
//! regrowth from an uneatable reserve; vole and insect fields (ruling R1); dung, litter and
//! carcasses that decay to the air (the WO22 stand-in).
//!
//! Everything here is "world truth": minds never read it. Integers only; chance only from
//! `hash(seed, …)`. All plant and field updates run once a day at midnight.

use crate::units::*;
use fv_mind_lab::rng::hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Habitat { Water = 0, Meadow = 1, Open = 2, Scrub = 3, Wood = 4 }
pub const HABITATS: [Habitat; 5] = [Habitat::Water, Habitat::Meadow, Habitat::Open, Habitat::Scrub, Habitat::Wood];

/// Plant tissues an animal can eat, WO25's summary: grass and forbs, browse (leaves 0–2 m),
/// current-year shoots, bark on thin stems, seed and mast; and fleshy fruit (blackberry, haws,
/// sloes, hips, rowan: kept apart from seed and mast because other animals eat it: foxes, thrushes
/// and roe take fruit, voles and tits take seed, and it ripens and rots on its own calendar).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tissue { Grass = 0, Browse = 1, Shoot = 2, Bark = 3, Seed = 4, Fruit = 5 }
pub const TISSUES: [Tissue; 6] = [Tissue::Grass, Tissue::Browse, Tissue::Shoot, Tissue::Bark, Tissue::Seed, Tissue::Fruit];
pub const NT: usize = 6;

/// Peak standing edible dry mass per habitat and tissue (g/m²) [U: WO25's literature figures —
/// grassland ANPP 300–600 g/m²/yr, browse in reach 10–50 g/m², mast 0–100 g/m²].
///
/// **Fruit** (the last column) [U, no per-area crop read yet: bramble and hawthorn thickets carry
/// a few hundred g of fresh fruit per m² of bush in a good year, fleshy fruit is about 15–20 %
/// dry matter, and scrub is not all fruiting bush]: scrub 20 g dry/m² at the peak; hedges and
/// field-edge bushes in open ground 2; wood (rowan, bramble and hawthorn in gaps and at the edge)
/// 4; meadow none. Ripe fruit is on offer from late August into winter (Sorensen 1981, Wytham:
/// ripe fruit available to birds from late August to early May [V abstract]).
pub const PEAK_G_M2: [[i64; NT]; 5] = [
    [0, 0, 0, 0, 0, 0],          // water
    [250, 5, 2, 0, 10, 0],       // meadow
    [180, 2, 1, 0, 15, 2],       // open ground (rough grass, arable stand-in)
    [80, 60, 25, 15, 25, 20],    // scrub (bramble, hazel, berries)
    [25, 35, 15, 30, 60, 4],     // broadleaf wood (mast in good years)
];
/// Daily relative growth at full season (per mille of standing mass + reserve term).
pub const GROW_PM: [i64; NT] = [60, 35, 40, 3, 0, 0];
/// Cover (per mille): how hidden an animal is.
pub const COVER: [i32; 5] = [0, 150, 100, 700, 900];
/// Vole field capacity (mg dry per tile; `rulings-sources.md` R1): rough grass 200 voles/ha at
/// 7.5 g dry each = 9,600 mg [V Kielder-range]; meadow and scrub [U]; wood stands in for wood mice
/// [U]. Caterpillar peak per tile [U derivation, about 2 g dry/m² in broadleaf wood].
pub const VOLE_K: [i64; 5] = [0, 1_900, 9_600, 2_900, 1_500];
pub const INSECT_K: [i64; 5] = [0, 3_000, 2_000, 60_000, 120_000];

/// **Earthworms (ruling R1 allows invertebrate fields; `rulings-sources.md` §1.6).** Stock (mg dry
/// per tile): Knight, Elliott, Anderson & Scholefield 1992 (*Soil Biol. Biochem.* 24: 1511–1517,
/// Devon permanent pasture) measured 71 g/m² on unfertilised and 100 g/m² on fertilised plots
/// [V abstract; fresh mass assumed, U]; at about 16 % dry matter [U] that is 11–16 g dry/m², so a
/// meadow tile holds about 900 g dry; rough grass 600 g, scrub and wood 300 g [U, R1's
/// recommendation].
pub const WORM_K: [i64; 5] = [0, 900_000, 600_000, 300_000, 300_000];
/// Net regrowth toward `WORM_K`, per mille a day at low stock (logistic; R1's 5 ‰ [U]: earthworms
/// are long-lived and slow to replace). They are paid for from dead plant matter (litter, then
/// dung), at ten times the mass made [U: detritivore production about a tenth of what they eat].
pub const WORM_R_PM: i64 = 5;
/// The share of the stock (per mille) out on the surface a damp night, within reach of a fox: R1's
/// 0.5 % [U]. Only on short swards (meadow, open ground), where foxes hunt them by ear
/// (Macdonald 1980, *Z. Tierpsychol.* 52: 171–200 [S: foxes locate surfacing *Lumbricus
/// terrestris* by sound, and surface availability follows rainfall]). Booked per tile per night as
/// `Tile::worms_taken` (reset at midnight, so a night's reach is the same each side of midnight).
pub const WORM_UP_PM: i64 = 5;
/// The chance (per mille) that a night is damp and mild enough for worms to come up, by month
/// [U, a stand-in for weather, which the valley doesn't have: worms surface when the ground has
/// been wet in the last day and is above about 3 °C (R1 [U]); lowland England has rain on about
/// 12–17 days a month (an almanac average [U]); frost shuts the winter months, summer drought the
/// high summer, so spring and autumn are the worming seasons]. In the Bristol fox study
/// (Soulsbury, Iossa, Baker & Harris 2008, *Proc. R. Soc. B* 275: 2411 [V]) earthworms made 12.5 %
/// of cub diet by mass in the driest Julys and 34.4 % in the wettest, and tracked rain in the 72 h
/// before death.
pub const DAMP_NIGHT_PM: [u64; 12] = [200, 250, 400, 450, 400, 300, 250, 300, 450, 550, 500, 250];
/// Worms are on the surface from the first hours after dark to before dawn [U]: hours 20–05.
pub fn worm_hour(hour: u32) -> bool { !(6..20).contains(&hour) }
/// Fruit crop varies from year to year (per mille of the peak, seeded per year) [U: 500–1500].
/// It sets from 1 August to 30 September (days 213–273) and is lost at 20 ‰ a day (half in about
/// 35 days: blackberries rot within weeks, haws and hips hang on into winter, and thrushes,
/// which are not modelled, take much of it; this loss stands in for theirs) [U].
pub const FRUIT_FROM_D: u32 = 213;
pub const FRUIT_TO_D: u32 = 274;

/// Growing-season factor by month (per mille), January first [U: a temperate lowland year].
pub const SEASON: [i64; 12] = [0, 0, 100, 500, 1000, 1000, 900, 700, 400, 100, 0, 0];
pub fn month_of(doy: u32) -> usize { ((doy as usize) * 12 / YEAR_D as usize).min(11) }

#[derive(Clone, Debug, Hash)]
pub struct Tile {
    pub hab: Habitat,
    /// Height (cm above the valley floor).
    pub z: i32,
    /// Edible tissue (mg, all `Sub::Plant`).
    pub veg: [i64; NT],
    /// Uneatable plant matter that regrowth starts from (roots, seed bank, stems; mg).
    pub reserve: i64,
    /// Small-prey fields (mg, `Sub::Lean`).
    pub voles: i64,
    pub insects: i64,
    /// Earthworms (mg, `Sub::Lean`; ruling R1, `WORM_K`), and what foragers have taken of tonight's
    /// surface share since midnight (mg): a tile's reach a night is `WORM_UP_PM` of the stock.
    pub worms: i64,
    pub worms_taken: i64,
    /// Voles taken by predators on this tile since the last day (mg): set against the field's own
    /// deaths that day (`Valley::day`), since the measured vole mortality already includes predation.
    pub vole_taken: i64,
    /// Dead matter: dung and plant litter (any substance).
    pub dung: Mass,
    pub litter: Mass,
}

#[derive(Clone, Debug, Hash)]
pub struct Carcass { pub id: u32, pub x: i32, pub y: i32, pub species: u8, pub died: u32, pub body: Mass }

/// The world's books: everything that came in or left, so `mass_gap` and `energy_gap` close.
#[derive(Clone, Debug, Default, Hash)]
pub struct Books {
    /// Sunlight fixed by plants (mJ).
    pub sun_in: i64,
    /// Heat out: respiration, decay (mJ).
    pub heat_out: i64,
    /// Matter carried in and out across the valley edge (ruling R2).
    pub edge_in: Mass,
    pub edge_out: Mass,
    /// Totals at the start.
    pub mass0: i64,
    pub energy0: i64,
}

#[derive(Clone, Debug)]
pub struct Valley {
    pub seed: u64,
    pub w: i32,
    pub h: i32,
    pub tiles: Vec<Tile>,
    pub carcasses: Vec<Carcass>,
    pub next_carcass: u32,
    /// The air and the soil's minerals: where plants build from and respiration returns to (mg).
    pub air: i64,
    pub books: Books,
    /// Per tile, how much of each patch food has been searched out (`Searched`); empty unless
    /// `Switches::patch_foraging` (allocated at its first search).
    pub searched: Vec<Searched>,
}

/// **Search depletion (resource depression; Charnov, Orians & Hyatt 1976 [S]), with
/// `Switches::patch_foraging`.** What a forager can find on a tile is less than what stands there:
/// the easy items go first (the best bites of a sward or bush, the exposed seeds and caterpillars),
/// and prey that has been hunted hides (voles stay in their runs and burrows after a fox has
/// pounced). Per tile and patch food (GRASS, BROWSE, SEED, VOLES, INSECTS): the share searched out
/// (per mille), raised by every tick of foraging there (`species::SEARCH_TICKS`) and recovering by
/// half every `SEARCH_HALF_TICKS` (the easy items renewed: regrowth of a bitten sward, seeds and
/// insects shifted or moved in, voles out of hiding). A bite finds `D × (1 − searched)`
/// (`Sim::eat`). Stored lazily: the shares as of tick `at`, decayed when read.
///
/// Seed has two shares (`species::search_slot`): slot 2 as birds search it (small seeds and
/// beech mast in the canopy and litter, great tit) and slot `MAST_SLOT` as mammals search it
/// (fallen acorns, nuts and mast on the ground, roe deer and hare). The two look for different
/// items at different scales, so one's search does not hide the other's food; both draw on the
/// same tissue.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Searched { pub s: [u16; NS], pub at: u32 }
/// Searched-out shares per tile: the five patch foods, ground mast (`MAST_SLOT`) and the herb
/// layer as roe deer search it (forbs, `FORB_SLOT`; `species::search_slot`).
pub const NS: usize = 7;
pub const MAST_SLOT: usize = 5;
pub const FORB_SLOT: usize = 6;

/// Half-recovery of a searched-out tile (ticks), per patch food:
/// - grass, 2 days [U: a bitten sward's preferred leaf regrows over days; grazers return to
///   grazed patches after days (Bailey et al. 1996 [S], grazing distribution)];
/// - browse, 7 days [U: a browsed shoot does not regrow outside the growing season (Danell,
///   Bergström & Edenius 1994, J. Mammal. 75: 833–844 [S]); in season, renewal also comes from
///   new growth (`Valley::day` dilutes the share by what grew). 28 days was tried: roe condition
///   fell to about 610 in late winter];
/// - seed as birds search it, 2 days [U: seed redistributed by wind, rain and litter-fall];
/// - voles, 12 hours [U: voles disturbed by a hunting predator reduce activity for hours (predator
///   avoidance in microtines, e.g. Jędrzejewska & Jędrzejewski 1990 [S]; the hours are a guess)];
/// - insects, 1 day [U: bark and foliage arthropods move in again; tits revisit trees over days];
/// - ground mast as mammals search it, 7 days [U: fallen acorns and nuts are not replaced once
///   picked over until the next seed fall (renewed then by `Valley::day`'s dilution); what is
///   left lies under litter. With 2 days a roe deer lived all winter on the mast of one or two
///   hectares; with 14 days roe condition fell to about 700 by March];
/// - forbs as roe deer search them, 7 days [U: as browse: a forb whose leaves and flower heads a
///   roe deer has bitten does not offer them again within days; new growth renews it].
pub const SEARCH_HALF_TICKS: [u32; NS] = [2 * DAY, 7 * DAY, 2 * DAY, DAY / 2, DAY, 7 * DAY, 7 * DAY];

impl Searched {
    /// The share of food `fk` searched out (per mille) at `tick`.
    #[inline]
    pub fn now(&self, fk: usize, tick: u32) -> i64 {
        let s = self.s[fk] as i64;
        if s == 0 { return 0; }
        let half = SEARCH_HALF_TICKS[fk] as i64;
        let dt = tick.saturating_sub(self.at) as i64;
        let k = dt / half;
        if k >= 16 { return 0; }
        // Halved per whole half-life, then a straight line to the next half within one.
        let s = s >> k;
        s - s * (dt % half) / (2 * half)
    }
}

/// Value noise in 0..1000 at `(x, y)` on a lattice of `cell` tiles.
fn noise(seed: u64, salt: u64, x: i32, y: i32, cell: i32) -> i64 {
    let (gx, gy) = (x.div_euclid(cell), y.div_euclid(cell));
    let (fx, fy) = ((x.rem_euclid(cell)) as i64 * 1000 / cell as i64, (y.rem_euclid(cell)) as i64 * 1000 / cell as i64);
    let v = |i: i32, j: i32| (hash(seed, salt, i as u64 as u64 ^ ((j as u64) << 32), 0x0a11) % 1001) as i64;
    let a = v(gx, gy) * (1000 - fx) + v(gx + 1, gy) * fx;
    let b = v(gx, gy + 1) * (1000 - fx) + v(gx + 1, gy + 1) * fx;
    (a * (1000 - fy) + b * fy) / 1_000_000
}

impl Valley {
    /// A valley `w × h` tiles from a seed: a stream running north–south with meanders, meadow on
    /// its banks, wood on the slopes and patches of open ground and scrub.
    pub fn new(seed: u64, w: i32, h: i32) -> Valley {
        let mut tiles = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            // Meander: the stream's x at this row.
            let sx = w / 2 + ((noise(seed, 1, 0, y, 60) - 500) * w as i64 / 2500) as i32;
            for x in 0..w {
                let d = (x - sx).abs();
                let n1 = noise(seed, 2, x, y, 40);
                let n2 = noise(seed, 3, x, y, 12);
                let z = d * 300 + (noise(seed, 4, x, y, 30) * 1500) as i32;
                let hab = if d <= 1 { Habitat::Water }
                    else if d < 12 + (n2 / 100) as i32 { Habitat::Meadow }
                    else {
                        let woodiness = n1 + (d as i64 * 400 / w as i64);
                        if woodiness > 640 { Habitat::Wood } else if woodiness > 560 { Habitat::Scrub } else { Habitat::Open }
                    };
                let mut t = Tile { hab, z, veg: [0; NT], reserve: 0, voles: 0, insects: 0, worms: 0, worms_taken: 0, vole_taken: 0, dung: Mass::ZERO, litter: Mass::ZERO };
                let hi = hab as usize;
                // Start in early January: winter standing stock (a third of peak grass, half of
                // browse and bark, no shoots, some mast and a twentieth of the fruit left), reserve equal
                // to peak.
                for (k, frac) in [(0, 333), (1, 200), (2, 0), (3, 1000), (4, 300), (5, 50)] {
                    t.veg[k] = PEAK_G_M2[hi][k] * TILE_M2 * MG * frac / 1000;
                }
                t.reserve = PEAK_G_M2[hi].iter().sum::<i64>() * TILE_M2 * MG;
                t.voles = VOLE_K[hi] / 2;
                t.insects = INSECT_K[hi] / 200;
                t.worms = WORM_K[hi];
                tiles.push(t);
            }
        }
        let mut v = Valley { seed, w, h, tiles, carcasses: vec![], next_carcass: 0, air: 1_000_000_000_000_000, books: Books::default(), searched: vec![] };
        v.books.mass0 = 0; v.books.energy0 = 0;
        v
    }

    #[inline]
    pub fn idx(&self, tx: i32, ty: i32) -> usize { (ty * self.w + tx) as usize }
    #[inline]
    pub fn tile_of(&self, x: i32, y: i32) -> (i32, i32) {
        ((x / TILE_CM).clamp(0, self.w - 1), (y / TILE_CM).clamp(0, self.h - 1))
    }
    #[inline]
    pub fn tile_at(&self, x: i32, y: i32) -> &Tile { let (tx, ty) = self.tile_of(x, y); &self.tiles[self.idx(tx, ty)] }
    pub fn tile_at_mut(&mut self, x: i32, y: i32) -> &mut Tile { let (tx, ty) = self.tile_of(x, y); let i = self.idx(tx, ty); &mut self.tiles[i] }
    pub fn width_cm(&self) -> i32 { self.w * TILE_CM }
    pub fn height_cm(&self) -> i32 { self.h * TILE_CM }

    /// Matter held in the valley outside animals (mg by substance).
    pub fn held(&self) -> Mass {
        let mut m = Mass::ZERO;
        for t in &self.tiles {
            m.0[Sub::Plant as usize] += t.veg.iter().sum::<i64>() + t.reserve;
            m.0[Sub::Lean as usize] += t.voles + t.insects + t.worms;
            m.add(t.dung); m.add(t.litter);
        }
        for c in &self.carcasses { m.add(c.body); }
        m.0[Sub::Inert as usize] += self.air;
        m
    }

    /// One day's plant, field and decay update, run at midnight of day-of-year `doy` in `year`.
    pub fn day(&mut self, year: u32, doy: u32) {
        let s = SEASON[month_of(doy)];
        // Mast years: a seeded factor per year (0..2000 per mille), the same over the valley.
        let mast = (hash(self.seed, year as u64, 0, 0x3a57) % 2001) as i64;
        let crop = 500 + (hash(self.seed, year as u64, 0, 0xf217) % 1001) as i64;
        let autumn = (270..330).contains(&doy);
        let mut sun = 0i64; let mut heat = 0i64; let mut air = self.air;
        let (seed, day_n) = (self.seed, (year * YEAR_D + doy) as u64);
        // Fractions of a mg kept by a seeded dither: rounding them down froze a grazed-down vole
        // field (below about 100 mg a tile, births and deaths both rounded to 0).
        let dither = |num: i128, den: i128, ti: usize, salt: u64| -> i64 {
            let r = (hash(seed, day_n, ti as u64, salt) % den as u64) as i128;
            ((num / den) + if num % den > r { 1 } else { 0 }) as i64
        };
        // Midnight's tick, for the searched-out shares (`Searched`, kept only with patch foraging).
        let tick = crate::sim::EPOCH + (year * YEAR_D + doy) * DAY;
        let searched = &mut self.searched;
        for (ti, t) in self.tiles.iter_mut().enumerate() {
            let hi = t.hab as usize;
            if hi == 0 { continue; }
            // Patch food (GRASS, BROWSE, SEED) before today's growth, and what grew.
            let mut before = [0i64; 3]; let mut grown = [0i64; 3];
            for k in 0..NT {
                let cap = PEAK_G_M2[hi][k] * TILE_M2 * MG;
                if cap == 0 { continue; }
                let b = t.veg[k];
                let g = if k == Tissue::Seed as usize {
                    // Seed and mast set in September and October, in proportion to the year.
                    if (244..305).contains(&doy) { cap * mast / 1000 / 61 } else { 0 }
                } else if k == Tissue::Fruit as usize {
                    // Fruit sets in August and September, in proportion to the year's crop.
                    if (FRUIT_FROM_D..FRUIT_TO_D).contains(&doy) { cap * crop / 1000 / (FRUIT_TO_D - FRUIT_FROM_D) as i64 } else { 0 }
                } else {
                    // Logistic regrowth from what stands plus a share of the reserve, so a grazed-out
                    // tile still regrows (no rounding to zero at low biomass).
                    let base = b + t.reserve / 8;
                    (GROW_PM[k] * s / 1000) * base / 1000 * (cap - b).max(0) / cap
                };
                let g = g.max(0).min(air);
                // (Fruit is not searched out, so it doesn't renew a searched share.)
                if let Some(&fk) = [0usize, 1, 1, 1, 2].get(k) { before[fk] += t.veg[k]; grown[fk] += g; }
                t.veg[k] += g; air -= g; sun += g * Sub::Plant.energy();
                // Senescence: leaves, grass and shoots fall in autumn; seed rots over winter.
                let fall_pm = match (k, autumn) { (0, true) | (1, true) => 25, (2, true) => 15, (0, false) if s == 0 => 4, (4, _) => 6, (5, _) => 20, _ => 0 };
                if fall_pm > 0 {
                    let f = t.veg[k] * fall_pm / 1000;
                    t.veg[k] -= f; t.litter.0[Sub::Plant as usize] += f;
                }
            }
            // New growth is unsearched (`Searched`): a tile's searched-out share of a food is
            // diluted by what grew today, share × before / (before + grown). Fresh shoots, leaves
            // and a new seed crop are found afresh, so a browsed patch renews with the season's
            // growth, and fastest at the spring flush (May–June, `SEASON`): browsed woody plants
            // put out new shoots only in the growing season (Danell, Bergström & Edenius 1994,
            // J. Mammal. 75: 833–844 [S]).
            if let Some(x) = searched.get_mut(ti) {
                if grown.iter().any(|&g| g > 0) {
                    let mut s = [0u16; NS];
                    for (k, v) in s.iter_mut().enumerate() {
                        let n = x.now(k, tick);
                        let f = match k { MAST_SLOT => 2, FORB_SLOT => 0, _ => k };
                        *v = if f < 3 && grown[f] > 0 { (n * before[f] / (before[f] + grown[f]).max(1)) as u16 } else { n as u16 };
                    }
                    *x = Searched { s, at: tick };
                }
            }
            // The reserve: rebuilt in a good season from the air, lost when overgrazed.
            let edible: i64 = t.veg.iter().sum();
            let cap_all: i64 = PEAK_G_M2[hi].iter().sum::<i64>() * TILE_M2 * MG;
            if s >= 500 {
                if edible * 4 < cap_all { let l = t.reserve * 5 / 1000; t.reserve -= l; t.litter.0[Sub::Plant as usize] += l; }
                else if t.reserve < cap_all { let g = ((cap_all - t.reserve) * 5 / 1000).min(air); t.reserve += g; air -= g; sun += g * Sub::Plant.energy(); }
            }
            // **Voles (ruling R1; `rulings-sources.md` R1).** Field voles: births 17 per mille a day
            // March to October and 3 in winter, scaled down as the field nears its capacity;
            // deaths 10 per mille a day in season, 8 in winter (Kielder, Lambin et al. 2025 [V]:
            // fastest monthly λ 1.24, winter survival 0.75–0.78 a month). Upkeep: they eat 600 per
            // mille of their own dry mass a day of grass and seed, respired (from field metabolic
            // rate [U]); new vole mass costs ten times its mass in food (production efficiency about
            // 2 % of all intake [S]). Short of food, the shortfall's share dies.
            let vk = VOLE_K[hi];
            if vk > 0 {
                let breeding = (59..305).contains(&doy);
                let b_pm = if breeding { 17 } else { 3 };
                // The refuge seeding is 1 % of K (R1 table).
                let born = dither((t.voles + vk / 100) as i128 * b_pm as i128 * (vk - t.voles).max(0) as i128, 1000 * vk as i128, ti, 0xb0e5);
                let upkeep = t.voles * 600 / 1000;
                let need = upkeep + born * 10;
                let have = t.veg[0] + t.veg[4];
                let got = need.min(have);
                let mut left = got;
                for k in [0usize, 4] { let e = left.min(t.veg[k]); t.veg[k] -= e; left -= e; }
                // What was eaten pays upkeep first, then births.
                let made = if got >= need { born } else { (got - upkeep.min(got)) / 10 };
                t.voles += made;
                air += got - made;
                heat += got * Sub::Plant.energy() - made * Sub::Lean.energy();
                let starve = if got < upkeep && upkeep > 0 { t.voles * (upkeep - got) / upkeep / 10 } else { 0 };
                // Natural deaths, less what predators took since yesterday: the measured rates
                // (Kielder, Lambin et al. 2025) are of all deaths, most of them predation by a
                // community that includes foxes, so a fox's take stands in for a death the field
                // would have had that day, up to the whole day's (compensatory); beyond that it is
                // additional [U: how far predation compensates in microtines is debated].
                let natural = dither(t.voles as i128 * if breeding { 10 } else { 8 }, 1000, ti, 0xdea7);
                let natural = (natural - t.vole_taken).max(0);
                t.vole_taken = 0;
                let d = (natural + starve).min(t.voles);
                t.voles -= d; t.litter.0[Sub::Lean as usize] += d;
            }
            // **Earthworms (R1).** Logistic net regrowth toward the habitat's stock, paid for from
            // dead plant matter at ten times the mass made, the rest respired; tonight's surface share
            // starts afresh.
            t.worms_taken = 0;
            let wk = WORM_K[hi];
            if wk > 0 && t.worms < wk {
                let grow = dither(t.worms.max(wk / 100) as i128 * WORM_R_PM as i128 * (wk - t.worms) as i128, 1000 * wk as i128, ti, 0x3f0a);
                let mut left = grow * 10;
                let mut eaten = 0i64;
                for bag in [&mut t.litter, &mut t.dung] { let e = left.min(bag.get(Sub::Plant)); bag.0[Sub::Plant as usize] -= e; left -= e; eaten += e; }
                let made = eaten / 10;
                t.worms += made; air += eaten - made;
                heat += eaten * Sub::Plant.energy() - made * Sub::Lean.energy();
            }
            // **Caterpillars (R1).** Leaf-eating larvae tied to leaf-out: they grow 150 per mille a
            // day from day 110 to the peak near day 148 (Burgess et al. 2018 [V]: peak 27.6 days
            // after oak first leaf; Macphie et al. [V]: peak about 25 days wide), eating ten times
            // their gain in browse, then pupate and fall to the soil at 60 per mille a day; a small
            // overwintering stock (eggs) is kept. Peak capacity per tile from a [U] derivation
            // (about 2 g dry/m² in wood).
            if INSECT_K[hi] > 0 {
                let ik = INSECT_K[hi];
                let floor = ik / 100;
                if (110..148).contains(&doy) {
                    let grow = 150 * (t.insects + floor) / 1000 * (ik - t.insects).max(0) / ik;
                    let e = (grow * 10).min(t.veg[1]);
                    t.veg[1] -= e;
                    let made = e / 10;
                    t.insects += made; air += e - made;
                    heat += e * Sub::Plant.energy() - made * Sub::Lean.energy();
                } else if t.insects > floor {
                    let d = ((t.insects - floor) * 60 / 1000).max(1).min(t.insects - floor);
                    t.insects -= d; t.litter.0[Sub::Lean as usize] += d;
                }
            }
            // Decay of dung and litter to the air (WO22 stand-in): 0.5 % a day of each substance.
            for bag in [&mut t.dung, &mut t.litter] {
                for sub in FOOD_SUBS {
                    let d = bag.get(sub) * 5 / 1000;
                    bag.0[sub as usize] -= d; air += d; heat += d * sub.energy();
                }
            }
        }
        // Carcasses rot: 2 % a day (WO22 stand-in); bones and scraps go to litter after 60 days.
        let mut keep = Vec::with_capacity(self.carcasses.len());
        for mut c in std::mem::take(&mut self.carcasses) {
            for sub in FOOD_SUBS {
                let d = c.body.get(sub) * 20 / 1000;
                c.body.0[sub as usize] -= d; air += d; heat += d * sub.energy();
            }
            let age_d = (year * YEAR_D + doy).saturating_sub(c.died.saturating_sub(crate::sim::EPOCH) / DAY);
            if age_d > 60 || c.body.total() < 1000 {
                let (tx, ty) = self.tile_of(c.x, c.y); let i = self.idx(tx, ty);
                self.tiles[i].litter.add(c.body);
            } else { keep.push(c); }
        }
        self.carcasses = keep;
        self.air = air;
        self.books.sun_in += sun;
        self.books.heat_out += heat;
    }

    /// The share (per mille) of patch food `fk` searched out on tile `ti` at `tick` (`Searched`).
    #[inline]
    pub fn searched_at(&self, ti: usize, fk: usize, tick: u32) -> i64 {
        // (Only the patch foods' slots are searched out; fruit and worms are not tracked:
        // `species::search_slot` gives them `usize::MAX`.)
        if fk >= NS { return 0; }
        self.searched.get(ti).map_or(0, |x| x.now(fk, tick))
    }
    /// A tick of searching tile `ti` for food `fk`: the share searched rises by `1/ticks` of what
    /// is left unsearched (so `ticks` ticks search out about two thirds).
    pub fn search(&mut self, ti: usize, fk: usize, tick: u32, ticks: i64) {
        if self.searched.is_empty() { self.searched = vec![Searched::default(); self.tiles.len()]; }
        let x = &mut self.searched[ti];
        let mut s = [0u16; NS];
        for (k, v) in s.iter_mut().enumerate() { *v = x.now(k, tick) as u16; }
        let left = 1000 - s[fk] as i64;
        s[fk] += ((left + ticks.max(1) - 1) / ticks.max(1)).min(left) as u16;
        *x = Searched { s, at: tick };
    }

    /// Take up to `want` mg of tissue `k` at a point (a bite). Returns what was taken.
    pub fn take_tissue(&mut self, x: i32, y: i32, k: Tissue, want: i64) -> i64 {
        let t = self.tile_at_mut(x, y);
        let e = want.min(t.veg[k as usize]).max(0);
        t.veg[k as usize] -= e;
        e
    }

    /// Whether worms are up on a meadow or open tile at `hour` of day `day` (days since the run's
    /// start): a damp night, by a seeded draw per night by month (`DAMP_NIGHT_PM`). The night that
    /// begins on the evening of day `d` runs to the morning of `d + 1`.
    pub fn worms_out(&self, day: u32, hour: u32) -> bool {
        if !worm_hour(hour) { return false; }
        let night = if hour < 6 { day.wrapping_sub(1) } else { day };
        let m = month_of(night % YEAR_D);
        hash(self.seed, night as u64, 0, 0xda3b) % 1000 < DAMP_NIGHT_PM[m]
    }

    /// Worms within a forager's reach on a tile tonight (if out): the surface share of its stock,
    /// less what was taken since midnight; none off a short sward.
    pub fn worms_up(t: &Tile) -> i64 {
        if !matches!(t.hab, Habitat::Meadow | Habitat::Open) { return 0; }
        (t.worms * WORM_UP_PM / 1000 - t.worms_taken).max(0)
    }

    pub fn add_carcass(&mut self, x: i32, y: i32, species: u8, died: u32, body: Mass) -> u32 {
        let id = self.next_carcass; self.next_carcass += 1;
        self.carcasses.push(Carcass { id, x, y, species, died, body });
        id
    }
}
