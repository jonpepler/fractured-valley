//! The quiet ground around the listener: what grows there, and how much of
//! the wind gets to it.
//!
//! A generated world holds in memory only the bricks something has disturbed.
//! The rest is what the generator says, with the edits on top
//! ([`fv_core::world::GenSource`]), and a still meadow is all rest. So the
//! ears read it from there: whole columns of bricks, so many a tick, no farther
//! than [`REACH`], those with trees first (a crown is far louder than the grass
//! under it, and a walker leaves the reading behind) and then the nearest. A brick the world does hold is
//! heard from its own cells instead ([`crate::sense`] sees that each is
//! counted once), and the two agree, so waking a brick changes nothing.
//!
//! Integers only, and the same order everywhere: how much is read in a tick
//! goes by a count of bricks, never by a clock.

use crate::event::isqrt;
use fv_core::substance::{CELL_MM, NONE};
use fv_core::world::{World, B, BRICK_CELLS};

/// How far round the listener the quiet ground is read, bricks (25.6 m). A
/// meadow that went on for ever would sound about 1 dB louder.
pub const REACH: i32 = 32;
/// Places looked at in one tick for a column not read yet, and how many of them
/// may be asked whether trees stand there (about a microsecond each).
const LOOKS_A_TICK: usize = 512;
const PEEKS_A_TICK: usize = 64;

/// One column of bricks, as the wind meets it.
pub struct Column {
    /// Each cell column's highest solid that air doesn't pass, cells.
    pub ground: Box<[i16; B * B]>,
    /// The highest ground here, and the highest thing at all (a crown), cells.
    pub hill: i32,
    pub crown: i32,
}

/// Columns are kept in a square this wide, each where its place falls when the
/// square is laid over the land again and again (it is wider than the reach).
const SIDE: i32 = 128;

/// What is known of a column: that no tree stands in it, or all of it.
enum Kept { Bare, Read(Column) }

/// Everything read so far.
#[derive(Default)]
pub struct Country {
    kept: Vec<Option<([i32; 2], Kept)>>,
    /// Steps from the listener's column, nearest first.
    order: Vec<[i32; 2]>,
    /// How far along that the search for trees has got, and the reading.
    peeked: usize,
    next: usize,
    centre: Option<[i32; 2]>,
}

/// Whether something stands well above the ground there (2 m or more).
fn wooded(w: &World, c: [i32; 2]) -> bool {
    let g = w.gen.as_ref().expect("a generated world");
    let (k, b) = (g.gkey([c[0], c[1], 0]), B as i64);
    g.gen.column_span(k[0], k[1]).1 as i64 * b > g.gen.height(k[0] as i64 * b + b / 2, k[1] as i64 * b + b / 2) + 2_000 / CELL_MM
}

/// Cells of brick `k`: the world's, or the generator's with its edits.
pub fn brick<R>(w: &World, k: [i32; 3], see: impl FnOnce(&[fv_core::cell::Cell]) -> R) -> Option<R> {
    if let Some(s) = w.index.slot(k) { return Some(see(&w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS])) }
    match w.gen.as_ref()?.cells(k) {
        fv_core::gen::GenBrick::Uniform(c) => Some(see(&[c; BRICK_CELLS])),
        fv_core::gen::GenBrick::Cells(v) => Some(see(&v[..])),
    }
}

fn spot(c: [i32; 2]) -> usize { (c[1].rem_euclid(SIDE) * SIDE + c[0].rem_euclid(SIDE)) as usize }

impl Country {
    /// A column, if it has been read.
    #[inline]
    pub fn at(&self, c: [i32; 2]) -> Option<&Column> { match self.kept.get(spot(c))?.as_ref()? { (k, Kept::Read(v)) if *k == c => Some(v), _ => None } }

    /// Whether the ground under the reach has all been read.
    pub fn done(&self) -> bool { !self.order.is_empty() && self.next >= self.order.len() }

    /// Read on round the listener at `head`, about so many `bricks` (a column
    /// is read whole). Each brick of a column just read
    /// goes to `found`; the columns now out of reach are forgotten, and given
    /// back.
    pub fn read(&mut self, w: &World, head: [i32; 3], bricks: usize, mut found: impl FnMut([i32; 3], &[fv_core::cell::Cell])) -> Vec<[i32; 2]> {
        let mut gone = Vec::new();
        if w.gen.is_none() { return gone }
        let here = [head[0].div_euclid(B as i32), head[1].div_euclid(B as i32)];
        if self.order.is_empty() {
            for y in -REACH..=REACH { for x in -REACH..=REACH { if x * x + y * y <= REACH * REACH { self.order.push([x, y]) } } }
            self.kept.resize_with((SIDE * SIDE) as usize, || None);
            self.order.sort_unstable_by_key(|o| (o[0] * o[0] + o[1] * o[1], o[1], o[0]));
        }
        if self.centre != Some(here) {
            self.centre = Some(here);
            (self.next, self.peeked) = (0, 0);
            let far = |c: &[i32; 2]| { let d = [c[0] - here[0], c[1] - here[1]]; d[0] * d[0] + d[1] * d[1] > (REACH + 4) * (REACH + 4) };
            for k in self.kept.iter_mut() { if let Some((c, _)) = k { if far(c) { gone.push(*c); *k = None } } }
        }
        let (mut room, mut looks, mut peeks) = (bricks, LOOKS_A_TICK, PEEKS_A_TICK);
        while room > 0 && looks > 0 && self.next < self.order.len() {
            looks -= 1;
            // Trees first, all round; then the rest.
            let trees = self.peeked < self.order.len();
            let o = self.order[if trees { self.peeked } else { self.next }];
            let c = [here[0] + o[0], here[1] + o[1]];
            let known = c[0] < 0 || c[1] < 0 || c[0] as usize >= w.bx || c[1] as usize >= w.by || match &self.kept[spot(c)] { Some((k, Kept::Read(_))) => *k == c, Some((k, Kept::Bare)) => trees && *k == c, None => false };
            if !known && trees {
                if peeks == 0 { break }
                peeks -= 1;
                if !wooded(w, c) { self.kept[spot(c)] = Some((c, Kept::Bare)); self.peeked += 1; continue }
            }
            if trees { self.peeked += 1 } else { self.next += 1 }
            if !known { room = room.saturating_sub(self.column(w, c, &mut found)) }
        }
        gone
    }

    /// Read one column from the top down to where it is ground all over; how
    /// many bricks that took.
    fn column(&mut self, w: &World, c: [i32; 2], found: &mut impl FnMut([i32; 3], &[fv_core::cell::Cell])) -> usize {
        let g = w.gen.as_ref().expect("a generated world");
        let key = g.gkey([c[0], c[1], 0]);
        let last = (g.gen.column_span(key[0], key[1]).1 - g.corner[2]).min(w.bz as i32 - 1);
        let mut ground = Box::new([-1i16; B * B]);
        let (mut open, mut crown, mut n) = (B * B, -1, 0);
        for z in (0..w.bz as i32).rev() {
            let k = [c[0], c[1], z];
            if z > last && w.index.slot(k).is_none() && !g.edited(k) { continue }
            n += 1;
            brick(w, k, |cells| {
                for l in (0..BRICK_CELLS).rev() {
                    let q = &cells[l];
                    if q.substance == NONE || q.solid_mass().0 <= 0 { continue }
                    let at = z * B as i32 + (l / (B * B)) as i32;
                    crown = crown.max(at);
                    if ground[l % (B * B)] < 0 && is_ground(q, w) { ground[l % (B * B)] = at as i16; open -= 1 }
                }
                found(k, cells);
            });
            if open == 0 { break }
        }
        let hill = ground.iter().map(|&v| v as i32).max().unwrap_or(-1);
        self.kept[spot(c)] = Some((c, Kept::Read(Column { ground, hill, crown })));
        n
    }

    /// The ground under a place, if its column has been read.
    pub fn ground(&self, at: [i64; 3]) -> Option<i64> {
        let c = self.at([at[0].div_euclid(B as i64) as i32, at[1].div_euclid(B as i64) as i32])?;
        Some(c.ground[(at[1].rem_euclid(B as i64) * B as i64 + at[0].rem_euclid(B as i64)) as usize] as i64)
    }

    /// How much of the wind blowing along `v` gets past the hills and trees
    /// upwind of `at`, ‰: the least that any of them lets through, taken along
    /// three lines (straight upwind and 1 in 4 to either side) and averaged, so
    /// a lone tree shelters less than a wood.
    pub fn shelter(&self, at: [i64; 3], v: [i64; 2]) -> i64 {
        let speed = isqrt(v[0] * v[0] + v[1] * v[1]);
        if speed == 0 || self.kept.is_empty() { return 1000 }
        let up = [-v[0] * 1024 / speed, -v[1] * 1024 / speed];
        let mut sum = 0;
        for side in [-1i64, 0, 1] {
            let way = [up[0] - side * up[1] / 4, up[1] + side * up[0] / 4];
            let (mut left, mut steep, mut was) = (1000, 0, i32::MAX);
            // A brick at a time, out to where nothing seen here still shelters.
            for step in 1..=REACH as i64 {
                let c = [0, 1].map(|a| (at[a] + way[a] * step * B as i64 / 1024).div_euclid(B as i64) as i32);
                let Some(col) = self.at(c) else { continue };
                // Wind follows a gentle slope down and only leaves the ground
                // where it falls away at more than about 17 degrees (from
                // memory): just that much of a hill shelters what is under it.
                let rise = col.hill.saturating_sub(was);
                if was != i32::MAX && rise * 10 >= 3 * B as i32 { steep += rise as i64 }
                was = col.hill;
                if step == 1 { continue }
                let away = step * B as i64;
                left = left.min(past(away, steep, &SOLID)).min(past(away, (col.crown - col.hill) as i64 * (col.crown as i64 > at[2]) as i64, &TREES));
            }
            sum += left;
        }
        sum / 3
    }
}

/// Solid that the wind blows over, and a crown stands above: not air, plants or
/// a tree's own trunk and boughs.
pub fn is_ground(c: &fv_core::cell::Cell, w: &World) -> bool { c.substance != NONE && c.substance != fv_core::substance::WOOD && c.solid_mass().0 > 0 && !c.permeable(&w.subs) }

/// The share of the open wind left behind a windbreak, ‰, at 5, 10, 15, 20 and
/// 30 times its height: a solid one, and a row of broadleaf trees (25 to 35 %
/// dense). From the table in "How windbreaks work" (University of Nebraska
/// Extension). Nearer than five heights it is taken as at five.
const SOLID: [i64; 5] = [250, 700, 900, 950, 1000];
const TREES: [i64; 5] = [500, 650, 800, 850, 1000];
const HEIGHTS: [i64; 5] = [5, 10, 15, 20, 30];

/// What gets past something `tall` cells taller than here, `away` cells upwind.
fn past(away: i64, tall: i64, by: &[i64; 5]) -> i64 {
    // (Half a metre is a bump in the ground: the wind profile has it already.)
    if tall * CELL_MM < 500 { return 1000 }
    let x = away * 100 / tall; // hundredths of its height
    if x <= 500 { return by[0] }
    for k in 1..5 {
        let (a, b) = (HEIGHTS[k - 1] * 100, HEIGHTS[k] * 100);
        if x <= b { return by[k - 1] + (by[k] - by[k - 1]) * (x - a) / (b - a) }
    }
    1000
}
