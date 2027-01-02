//! Save and load a flora exactly, as bytes, in the engine's shared checkpoint
//! slot (`Sim::ext`, tag `PLANTS`).
//!
//! A checkpoint holds every gram of the plants, as cells. What they know of
//! themselves (which grass is alive, the trees' shapes and ages, the light
//! they last had, the seed bank, the calendar) is only here.
//!
//! - **To save:** [`put`], then `fv_core::checkpoint::export`.
//! - **To load:** `fv_core::checkpoint::import`, then [`take`].
//!
//! Loaded, a run goes on to the bit as the saved one would have.
//!
//! ## Layout (version 9, the byte 'I': 'A' had no sunlight in a constant climate, 'B' the light of one day for a week, 'C' steps of several days, 'D' no ten-day mean, 'E' no litter, 'F' no evaporation, 'G' grass roots 40 cm deep, 'H' no nitrogen)
//!
//! ```text
//! "FVPI"                     magic: "FVP" + the version byte
//! the numbers of `Flora`     in declaration order
//! the climate                u8 kind, then its numbers or its name
//! u32 n, then n × column     u16 x, y, top; u8 soil; par_j, live, roots, litter and the nitrogen (shoot, kept, loose, owed) packed
//! u32 n, then n × tree       u32 length, `Tree::encode`; apar_j and the totals packed
//! the seed bank              `tree::encode_seeds`
//! ```
//!
//! Integers, little-endian. "Packed" ones are 7 bits to a byte, lowest first,
//! the sign folded into the lowest bit (most are small or zero, and a valley
//! has a quarter of a million columns). Everything written is taken apart
//! exhaustively, so a new field anywhere fails to compile here until it is
//! saved (then raise the version). Those from 'B' on still load, with
//! what they lack worked out as [`decode`] says. Loading refuses, and never panics
//! on, a version it doesn't know, a bad tag, a place outside the world, short input
//! or bytes left over.

use crate::calendar::{Climate, Day, PlanetSite};
use crate::flora::{Flora, Tally};
use crate::grass::Column;
use crate::nitrogen::Nitrogen;
use crate::replay::{Method, Scatter};
use crate::tree::{self, Tree, TreeStats};
use fv_core::ext_tags::PLANTS;
use fv_core::rng::Hasher;
use fv_core::sim::Sim;

/// The format's magic: "FVP" and the version.
pub const MAGIC: &[u8; 4] = b"FVPI";

/// More days than any flora has lived (27,000 years).
const MOST_DAYS: u64 = 10_000_000;

/// Puts the flora's state in the world's extension slot, for its next
/// checkpoint. (It is part of `Sim::hash` while it lies there: [`take`]
/// clears it.) Refuses, changing nothing, a climate a save has no name for.
pub fn put(sim: &mut Sim, flora: &Flora) -> Result<(), String> {
    let b = encode(flora)?;
    sim.ext.insert(PLANTS, b);
    Ok(())
}

/// The flora a loaded world's extension slot holds, taken out of there; None
/// if it was saved without any.
pub fn take(sim: &mut Sim) -> Result<Option<Flora>, String> {
    let Some(b) = sim.ext.get(&PLANTS) else { return Ok(None) };
    let flora = decode(b, sim)?;
    sim.ext.remove(&PLANTS);
    Ok(Some(flora))
}

/// Why the flora a world from another player holds can't be taken, if it is of
/// an older version (a player's own older save is still read, by [`take`]).
pub fn from_a_peer(sim: &Sim) -> Result<(), String> {
    match sim.ext.get(&PLANTS) {
        Some(b) if b.len() >= 4 && b[..3] == MAGIC[..3] && b[3] != MAGIC[3] => Err(format!("fv-plants save: version {:?} from another player (this build takes {:?})", b[3] as char, MAGIC[3] as char)),
        _ => Ok(()),
    }
}

/// The flora as bytes.
pub fn encode(flora: &Flora) -> Result<Vec<u8>, String> { encode_as(flora, MAGIC[3]) }

/// The flora as version `v` had it, from 'C' on, for the test that those
/// still open: without what it had no place for.
#[doc(hidden)]
pub fn encode_as(flora: &Flora, v: u8) -> Result<Vec<u8>, String> {
    let Flora {
        seed, day, start_doy, columns, light_every, light_ticks, tree_light_every, tally, trees,
        col_at: _, // Worked out again from the columns.
        seeds, next_id, germ_year, recruits, germ_tally, climate,
        season: _, // Read again from the climate.
        rot_on, fertilised, nitrogen, light_method,
    } = flora;
    let mut w = W(Vec::with_capacity(256 + columns.len() * 16 + trees.len() * 24_000));
    w.0.extend_from_slice(b"FVP");
    w.u8(v);
    w.u64(*seed);
    w.u64(*day);
    w.u32(*start_doy);
    if v <= b'C' { w.u32(1) }
    for v in [light_every, light_ticks, tree_light_every] { w.u32(*v) }
    let Tally { days, stored, co2_in, vapour_out, undone } = tally;
    w.u64(*days);
    for v in [stored, co2_in, vapour_out] { w.0.extend_from_slice(&v.to_le_bytes()) }
    w.u64(*undone);
    for v in [next_id, germ_year, recruits] { w.u32(*v) }
    for v in germ_tally { w.u32(*v) }
    w.u8(*rot_on as u8);
    if v >= b'I' {
        w.u8(*fertilised as u8);
        let crate::nitrogen::Tally { humus, from_rot, air, from_roots, to_roots, shed, tied, washed, to_rot, lost } = nitrogen;
        for n in [humus, from_rot, air, from_roots, to_roots, shed, tied, washed, to_rot, lost] { w.0.extend_from_slice(&n.to_le_bytes()) }
    }
    w.u8(match light_method { Method::PlanA => 0, Method::Replay(Scatter::Exact) => 1, Method::Replay(Scatter::PerPart) => 2, Method::Replay(Scatter::OnePart) => 3 });
    match climate {
        Climate::Temperate => w.u8(0),
        Climate::Constant(Day { air_mc, rain_um, global_j, reference_um, ten_day_mc }) => { w.u8(1); for v in [air_mc, rain_um, global_j] { w.i64(*v) } if v >= b'E' { w.i64(*ten_day_mc) } if v >= b'G' { w.i64(*reference_um) } }
        Climate::Planet(PlanetSite { name, source: _, lat_udeg, lon_udeg }) => {
            let name = name.ok_or("fv-plants save: this climate has no name, so a load couldn't find it again")?;
            if named(name).is_none() { return Err(format!("fv-plants save: no climate is known as {name:?}")) }
            w.u8(2);
            w.u8(name.len() as u8);
            w.0.extend_from_slice(name.as_bytes());
            for v in [lat_udeg, lon_udeg] { w.i64(*v) }
        }
    }
    w.len(columns.len());
    for Column { x, y, top, soil, par_j, live, roots, litter, n: Nitrogen { shoot, kept, loose, owed } } in columns {
        for v in [x, y, top] { w.u16(*v) }
        w.u8(*soil);
        for v in [par_j, live, roots] { w.packed(*v) }
        if v >= b'F' { w.packed(*litter) }
        if v >= b'I' { for v in [shoot, kept, loose, owed] { w.packed(*v) } }
    }
    w.len(trees.len());
    for t in trees { put_tree(&mut w, t) }
    tree::encode_seeds(seeds, &mut w.0);
    Ok(w.0)
}

/// A flora saved by [`encode`], for the world it was saved with. Refuses any
/// input it didn't write.
pub fn decode(bytes: &[u8], sim: &Sim) -> Result<Flora, String> {
    if bytes.len() < 4 || &bytes[..3] != b"FVP" { return Err("fv-plants save: not a flora (no FVP magic)".into()) }
    // Older ones still read: 'C' has the days a step took (every step is a
    // day now), and 'B' that and its light as of the day it was measured. A
    // constant climate's last ten days ('E') were as its every day; no
    // grass had fallen ('F'); it evaporated ('G') as under a clear sky;
    // grass roots went 40 cm down ('H'); and grass never ran short of
    // nitrogen, nor was any counted ('I').
    let version = bytes[3];
    if !(b'B'..=MAGIC[3]).contains(&version) { return Err(format!("fv-plants save: unknown version {:?} (this build reads 'B' to {:?})", bytes[3] as char, MAGIC[3] as char)) }
    let (nx, ny, nz) = (sim.world.nx, sim.world.ny, sim.world.nz);
    let mut r = R { b: bytes, at: 4 };
    let (seed, day) = (r.u64()?, r.u64()?);
    let start_doy = r.u32()?;
    if version <= b'C' && r.u32()? == 0 { return Err("fv-plants save: 0 days a step".into()) }
    let (light_every, light_ticks, tree_light_every) = (r.u32()?, r.u32()?, r.u32()?);
    if start_doy >= crate::calendar::DAYS_PER_YEAR { return Err(format!("fv-plants save: start day {start_doy}")) }
    // Within what the engine sets (WO25): light traced over 4 or 8 ticks
    // (1 to 1 000), every 1, 7 or 30 days (0, never; at most a year), the
    // trees' every 10 to 60 days (1 to 366), and some 27 000 years of days.
    if !(1..=1_000).contains(&light_ticks) || light_every > 366 || !(1..=366).contains(&tree_light_every) || day > MOST_DAYS { return Err(format!("fv-plants save: light over {light_ticks} ticks every {light_every} days, the trees' every {tree_light_every}, at day {day}")) }
    let tally = Tally { days: r.u64()?, stored: r.i128()?, co2_in: r.i128()?, vapour_out: r.i128()?, undone: r.u64()? };
    let (next_id, germ_year, recruits) = (r.u32()?, r.u32()?, r.u32()?);
    let mut germ_tally = [0u32; 5];
    for v in &mut germ_tally { *v = r.u32()? }
    let rot_on = r.tag("rot", 1)? == 1;
    let fertilised = version < b'I' || r.tag("fertilised", 1)? == 1;
    let nitrogen = if version < b'I' { Default::default() } else { crate::nitrogen::Tally { humus: r.i128()?, from_rot: r.i128()?, air: r.i128()?, from_roots: r.i128()?, to_roots: r.i128()?, shed: r.i128()?, tied: r.i128()?, washed: r.i128()?, to_rot: r.i128()?, lost: r.i128()? } };
    if [nitrogen.humus, nitrogen.from_rot, nitrogen.air, nitrogen.from_roots, nitrogen.to_roots, nitrogen.shed, nitrogen.tied, nitrogen.washed, nitrogen.to_rot, nitrogen.lost].iter().any(|v| !(-(1i128 << 100)..=1i128 << 100).contains(v)) { return Err("fv-plants save: more nitrogen counted than a world holds".into()) }
    let light_method = match r.tag("light method", 3)? { 0 => Method::PlanA, 1 => Method::Replay(Scatter::Exact), 2 => Method::Replay(Scatter::PerPart), _ => Method::Replay(Scatter::OnePart) };
    let climate = match r.tag("climate", 2)? {
        0 => Climate::Temperate,
        1 => {
            let (air_mc, rain_um, global_j) = (r.i64()?, r.i64()?, r.i64()?);
            let ten_day_mc = if version < b'E' { air_mc } else { r.i64()? };
            // (Within what weather can do: past it, sums made of it could overflow.)
            if !(-100_000..=100_000).contains(&air_mc) || !(-100_000..=100_000).contains(&ten_day_mc) || !(0..=2_000_000).contains(&rain_um) || !(0..=100_000_000).contains(&global_j) { return Err(format!("fv-plants save: a constant climate of {air_mc} and {ten_day_mc} m°C, {rain_um} µm of rain, {global_j} J/m² of sun a day")) }
            let reference_um = if version >= b'G' { r.i64()? } else {
                let day = crate::planet::Day { air_mc, min_mc: air_mc, max_mc: air_mc, global_j, rel_humidity_permille: crate::calendar::RH_PERMILLE, ..Default::default() };
                crate::water::reference_um(&day, global_j * 4 / 3, crate::water::WIND_MM_S)
            };
            if !(0..=1_000_000).contains(&reference_um) { return Err(format!("fv-plants save: a constant climate that dries {reference_um} µm a day")) }
            Climate::Constant(Day { air_mc, rain_um, global_j, reference_um, ten_day_mc })
        }
        _ => {
            let n = r.u8()? as usize;
            let name = String::from_utf8_lossy(r.bytes(n)?).into_owned();
            let Some(Climate::Planet(known)) = named(&name) else { return Err(format!("fv-plants save: no climate is known as {name:?}")) };
            Climate::Planet(PlanetSite { lat_udeg: r.i64()?, lon_udeg: r.i64()?, ..known })
        }
    };
    let n = r.len()?;
    let mut columns = Vec::with_capacity(n.min(nx * ny));
    let mut col_at = vec![u32::MAX; nx * ny];
    for i in 0..n {
        let (x, y, top, soil, par_j, live, roots) = (r.u16()?, r.u16()?, r.u16()?, r.u8()?, r.packed()?, r.packed()?, r.packed()?);
        let litter = if version < b'F' { 0 } else { r.packed()? };
        let n = if version < b'I' { Nitrogen::default() } else { Nitrogen { shoot: r.packed()?, kept: r.packed()?, loose: r.packed()?, owed: r.packed()? } };
        let c = Column { x, y, top, soil, par_j, live, roots, litter, n };
        let (x, y) = (c.x as usize, c.y as usize);
        if !(0..=1i64 << 40).contains(&c.litter) { return Err(format!("fv-plants save: column {i} with {} µg of fallen grass", c.litter)) }
        if [live, roots, par_j].iter().any(|v| !(0..=1i64 << 40).contains(v)) { return Err(format!("fv-plants save: column {i} with {live} µg of live grass, {roots} of roots and {par_j} J of light")) }
        if fertilised && n != Nitrogen::default() { return Err(format!("fv-plants save: column {i} counts nitrogen in a fertilised meadow")) }
        if [n.shoot, n.kept, n.loose, n.owed].iter().any(|v| !(0..=1i64 << 40).contains(v)) || n.shoot > live.max(0) { return Err(format!("fv-plants save: column {i} at ({x}, {y}) holds nitrogen {n:?} in {live} µg of live grass")) }
        // (Its grass cell, above its top, may be just out of the world.)
        if x >= nx || y >= ny || c.top as usize >= nz || c.soil as usize > c.top as usize + 1 { return Err(format!("fv-plants save: column {i} at ({x}, {y}), top {}, {} of soil, is outside the world", c.top, c.soil)) }
        if col_at[y * nx + x] != u32::MAX { return Err(format!("fv-plants save: two columns at ({x}, {y})")) }
        col_at[y * nx + x] = i as u32;
        columns.push(c);
    }
    if version < b'H' {
        // Roots reach as deep as the soil lets them now.
        for c in crate::grass::columns(&sim.world) {
            let i = col_at[c.y as usize * nx + c.x as usize];
            if i != u32::MAX && columns[i as usize].top == c.top { columns[i as usize].soil = c.soil }
        }
    }
    if version == b'B' {
        // The light on the day it was last measured, to that of a standard
        // day (WO25's conversion; exact for daily steps, with weekly ones
        // off until the next measurement). (`day` is bounded above.)
        let on = start_doy as u64 + day - if light_every > 0 { day % light_every as u64 } else { 0 };
        let year = crate::calendar::DAYS_PER_YEAR as u64;
        let sun = climate.air_and_light((on / year) as u32, (on % year) as u32).1.max(1);
        for c in &mut columns { c.par_j = (c.par_j as i128 * crate::calendar::MEASURED_FOR_J as i128 / sun as i128).clamp(i64::MIN as i128, i64::MAX as i128) as i64 }
    }
    let n = r.len()?;
    let mut trees = Vec::with_capacity(n.min(1 << 12));
    for i in 0..n {
        let t = get_tree(&mut r)?;
        if t.nodes.is_empty() || (0..3).any(|k| t.base[k] as usize >= [nx, ny, nz][k]) { return Err(format!("fv-plants save: tree {i} at {:?} is empty or outside the world", t.base)) }
        trees.push(t);
    }
    let (seeds, used) = tree::decode_seeds(&bytes[r.at..]).ok_or("fv-plants save: a damaged seed bank")?;
    r.at += used;
    if let Some(s) = seeds.iter().find(|s| (0..3).any(|k| s.cell[k] as usize >= [nx, ny, nz][k])) { return Err(format!("fv-plants save: seed at {:?} is outside the world", s.cell)) }
    if r.at != bytes.len() { return Err(format!("fv-plants save: {} bytes left over", bytes.len() - r.at)) }
    Ok(Flora {
        seed, day, start_doy, columns, light_every, light_ticks, tree_light_every, tally, trees, col_at, seeds,
        next_id, germ_year, recruits, germ_tally, climate, season: None, rot_on, fertilised, nitrogen, light_method,
    })
}

/// The climates a save knows by name.
fn named(name: &str) -> Option<Climate> {
    [Climate::lyneham()].into_iter().find(|c| matches!(c, Climate::Planet(p) if p.name == Some(name)))
}

fn put_tree(w: &mut W, t: &Tree) {
    // All of it, so a new field must be placed here: in `Tree::encode`...
    let Tree {
        species: _, id: _, seed: _, base: _, alive: _, death: _, age_days: _, year: _, nodes: _, roots: _, reserve: _, next_root: _, root_skip: _,
        pending: _, light_age: _, last_doy: _, leaves_on: _, flushed: _, checked: _, seeded: _, last_build: _, npp_year: _, stress_days: _,
        stress_years: _, stem_um: _, built_npp: _, leaf_aim: _, leaf_open: _, q_doy: _,
        // ... or among what that leaves out.
        apar_j, stats,
    } = t;
    let mut b = Vec::new();
    t.encode(&mut b);
    w.len(b.len());
    w.0.extend_from_slice(&b);
    w.packed(*apar_j);
    let TreeStats { gross, maint, growth_resp, transpired, litter, shed_branches, npp_last, seed_set, pruned } = stats;
    for v in [*gross, *maint, *growth_resp, *transpired, *litter, *shed_branches as i64, *npp_last, *seed_set, *pruned as i64] { w.packed(v) }
}

fn get_tree(r: &mut R) -> Result<Tree, String> {
    let n = r.len()?;
    let b = r.bytes(n)?;
    let (mut t, used) = Tree::decode(b).ok_or("fv-plants save: a damaged tree, or one of an unknown version")?;
    if used != n { return Err(format!("fv-plants save: {} bytes left over in a tree", n - used)) }
    t.apar_j = r.packed()?;
    let count = |v: i64| u32::try_from(v).map_err(|_| format!("fv-plants save: {v} branches"));
    t.stats = TreeStats {
        gross: r.packed()?, maint: r.packed()?, growth_resp: r.packed()?, transpired: r.packed()?, litter: r.packed()?,
        shed_branches: count(r.packed()?)?, npp_last: r.packed()?, seed_set: r.packed()?, pruned: count(r.packed()?)?,
    };
    Ok(t)
}

impl Flora {
    /// One number for all the flora's state, worked out from the state
    /// itself and not from a save, so that what a save forgets shows: a
    /// loaded flora's differs, at once or as it grows. The same on every
    /// machine.
    pub fn digest(&self) -> u64 {
        let Flora {
            seed, day, start_doy, columns, light_every, light_ticks, tree_light_every, tally, trees, col_at, seeds,
            next_id, germ_year, recruits, germ_tally, climate,
            season: _, // Emptied and read again at each `grow_days`.
            rot_on, fertilised, nitrogen, light_method,
        } = self;
        let mut h = Hasher::new(0);
        for c in columns {
            let Column { x, y, top, soil, par_j, live, roots, litter, n: Nitrogen { shoot, kept, loose, owed } } = *c;
            h.u64(x as u64 | (y as u64) << 16 | (top as u64) << 32 | (soil as u64) << 48);
            for v in [par_j, live, roots, litter, shoot, kept, loose, owed] { h.u64(v as u64) }
        }
        for v in col_at { h.u64(*v as u64) }
        // The rest as its printed form, which holds every field of the trees
        // and all they're made of, without naming them here.
        let rest = format!("{:?}", (seed, day, start_doy, light_every, (light_ticks, tree_light_every, tally, trees, seeds, next_id, germ_year, recruits, germ_tally, climate, (rot_on, fertilised, nitrogen), light_method)));
        for c in rest.as_bytes().chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            h.u64(u64::from_le_bytes(b));
        }
        h.u64(rest.len() as u64);
        h.finish()
    }
}

/// Writes integers, little-endian.
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) { self.0.push(v) }
    fn u16(&mut self, v: u16) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn u32(&mut self, v: u32) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn u64(&mut self, v: u64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn i64(&mut self, v: i64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn len(&mut self, n: usize) { self.u32(u32::try_from(n).expect("a flora's lists fit in 32 bits")) }
    fn packed(&mut self, v: i64) {
        let mut u = ((v << 1) ^ (v >> 63)) as u64;
        while u >= 0x80 { self.0.push(u as u8 | 0x80); u >>= 7 }
        self.0.push(u as u8);
    }
}

/// Reads what [`W`] writes; every read says if the input is short.
struct R<'a> { b: &'a [u8], at: usize }

impl<'a> R<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.at.checked_add(n).and_then(|end| self.b.get(self.at..end)).ok_or_else(|| format!("fv-plants save: cut short at byte {}", self.b.len()))?;
        self.at += n;
        Ok(s)
    }
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> { Ok(self.bytes(N)?.try_into().unwrap()) }
    fn u8(&mut self) -> Result<u8, String> { Ok(self.take::<1>()?[0]) }
    fn u16(&mut self) -> Result<u16, String> { Ok(u16::from_le_bytes(self.take()?)) }
    fn u32(&mut self) -> Result<u32, String> { Ok(u32::from_le_bytes(self.take()?)) }
    fn u64(&mut self) -> Result<u64, String> { Ok(u64::from_le_bytes(self.take()?)) }
    fn i64(&mut self) -> Result<i64, String> { Ok(i64::from_le_bytes(self.take()?)) }
    fn i128(&mut self) -> Result<i128, String> { Ok(i128::from_le_bytes(self.take()?)) }
    fn len(&mut self) -> Result<usize, String> { Ok(self.u32()? as usize) }
    fn tag(&mut self, what: &str, most: u8) -> Result<u8, String> {
        let v = self.u8()?;
        if v > most { return Err(format!("fv-plants save: {what} {v}")) }
        Ok(v)
    }
    /// Only the shortest form of a number is one: any other wasn't written here.
    fn packed(&mut self) -> Result<i64, String> {
        let mut u = 0u64;
        for k in 0..10 {
            let b = self.u8()?;
            if k == 9 && b > 1 || k > 0 && b == 0 { return Err("fv-plants save: a badly packed number".into()) }
            u |= ((b & 0x7f) as u64) << (7 * k);
            if b < 0x80 { return Ok((u >> 1) as i64 ^ -((u & 1) as i64)) }
        }
        Err("fv-plants save: a badly packed number".into())
    }
}
