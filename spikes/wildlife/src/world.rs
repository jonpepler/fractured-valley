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
/// current-year shoots, bark on thin stems, seed and mast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tissue { Grass = 0, Browse = 1, Shoot = 2, Bark = 3, Seed = 4 }
pub const TISSUES: [Tissue; 5] = [Tissue::Grass, Tissue::Browse, Tissue::Shoot, Tissue::Bark, Tissue::Seed];
pub const NT: usize = 5;

/// Peak standing edible dry mass per habitat and tissue (g/m²) [U: WO25's literature figures —
/// grassland ANPP 300–600 g/m²/yr, browse in reach 10–50 g/m², mast 0–100 g/m²].
pub const PEAK_G_M2: [[i64; NT]; 5] = [
    [0, 0, 0, 0, 0],          // water
    [250, 5, 2, 0, 10],       // meadow
    [180, 2, 1, 0, 15],       // open ground (rough grass, arable stand-in)
    [80, 60, 25, 15, 25],     // scrub (bramble, hazel, berries)
    [25, 35, 15, 30, 60],     // broadleaf wood (mast in good years)
];
/// Daily relative growth at full season (per mille of standing mass + reserve term).
pub const GROW_PM: [i64; NT] = [60, 35, 40, 3, 0];
/// Cover (per mille): how hidden an animal is.
pub const COVER: [i32; 5] = [0, 150, 100, 700, 900];
/// Vole field capacity (mg dry per tile; `rulings-sources.md` R1): rough grass 200 voles/ha at
/// 7.5 g dry each = 9,600 mg [V Kielder-range]; meadow and scrub [U]; wood stands in for wood mice
/// [U]. Caterpillar peak per tile [U derivation, about 2 g dry/m² in broadleaf wood].
pub const VOLE_K: [i64; 5] = [0, 1_900, 9_600, 2_900, 1_500];
pub const INSECT_K: [i64; 5] = [0, 3_000, 2_000, 60_000, 120_000];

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
                let mut t = Tile { hab, z, veg: [0; NT], reserve: 0, voles: 0, insects: 0, vole_taken: 0, dung: Mass::ZERO, litter: Mass::ZERO };
                let hi = hab as usize;
                // Start in early January: winter standing stock (a third of peak grass, half of
                // browse and bark, no shoots, some mast left), reserve equal to peak.
                for (k, frac) in [(0, 333), (1, 200), (2, 0), (3, 1000), (4, 300)] {
                    t.veg[k] = PEAK_G_M2[hi][k] * TILE_M2 * MG * frac / 1000;
                }
                t.reserve = PEAK_G_M2[hi].iter().sum::<i64>() * TILE_M2 * MG;
                t.voles = VOLE_K[hi] / 2;
                t.insects = INSECT_K[hi] / 200;
                tiles.push(t);
            }
        }
        let mut v = Valley { seed, w, h, tiles, carcasses: vec![], next_carcass: 0, air: 1_000_000_000_000_000, books: Books::default() };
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
            m.0[Sub::Lean as usize] += t.voles + t.insects;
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
        let autumn = (270..330).contains(&doy);
        let mut sun = 0i64; let mut heat = 0i64; let mut air = self.air;
        let (seed, day_n) = (self.seed, (year * YEAR_D + doy) as u64);
        // Fractions of a mg kept by a seeded dither: rounding them down froze a grazed-down vole
        // field (below about 100 mg a tile, births and deaths both rounded to 0).
        let dither = |num: i128, den: i128, ti: usize, salt: u64| -> i64 {
            let r = (hash(seed, day_n, ti as u64, salt) % den as u64) as i128;
            ((num / den) + if num % den > r { 1 } else { 0 }) as i64
        };
        for (ti, t) in self.tiles.iter_mut().enumerate() {
            let hi = t.hab as usize;
            if hi == 0 { continue; }
            for k in 0..NT {
                let cap = PEAK_G_M2[hi][k] * TILE_M2 * MG;
                if cap == 0 { continue; }
                let b = t.veg[k];
                let g = if k == Tissue::Seed as usize {
                    // Seed and mast set in September and October, in proportion to the year.
                    if (244..305).contains(&doy) { cap * mast / 1000 / 61 } else { 0 }
                } else {
                    // Logistic regrowth from what stands plus a share of the reserve, so a grazed-out
                    // tile still regrows (no rounding to zero at low biomass).
                    let base = b + t.reserve / 8;
                    (GROW_PM[k] * s / 1000) * base / 1000 * (cap - b).max(0) / cap
                };
                let g = g.max(0).min(air);
                t.veg[k] += g; air -= g; sun += g * Sub::Plant.energy();
                // Senescence: leaves, grass and shoots fall in autumn; seed rots over winter.
                let fall_pm = match (k, autumn) { (0, true) | (1, true) => 25, (2, true) => 15, (0, false) if s == 0 => 4, (4, _) => 6, _ => 0 };
                if fall_pm > 0 {
                    let f = t.veg[k] * fall_pm / 1000;
                    t.veg[k] -= f; t.litter.0[Sub::Plant as usize] += f;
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

    /// Take up to `want` mg of tissue `k` at a point (a bite). Returns what was taken.
    pub fn take_tissue(&mut self, x: i32, y: i32, k: Tissue, want: i64) -> i64 {
        let t = self.tile_at_mut(x, y);
        let e = want.min(t.veg[k as usize]).max(0);
        t.veg[k as usize] -= e;
        e
    }

    pub fn add_carcass(&mut self, x: i32, y: i32, species: u8, died: u32, body: Mass) -> u32 {
        let id = self.next_carcass; self.next_carcass += 1;
        self.carcasses.push(Carcass { id, x, y, species, died, body });
        id
    }
}
