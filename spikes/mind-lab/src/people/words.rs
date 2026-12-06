//! Habits stage D (decision 12.15): **places in a mind's words.** A habit's English and card
//! describe a place by what is there as the person knows it ("the bush by the stream", "the
//! camp"), never by an internal number ("place 8", "bush 3").
//!
//! The words come from the mind alone: the place's own name if it is a landmark the person knows
//! by name; otherwise what its map expects there (water, a bush, the hut); and the nearest
//! landmark it knows by name, to say which one.

use super::person::Person;
use super::world::Kind;
use crate::mind::{key, IGNORE_BELOW};
use crate::store::Store;

/// Place names that are words for landmarks (not numbered): said with "the".
const LANDMARKS: [&str; 10] = ["camp", "stream", "spring", "rock", "windmill", "oak", "old oak", "wallow", "den", "the deer's meadow"];
/// A landmark this close (cells) is "by"; further, "out towards".
pub const BY_R: i32 = 12;

fn landmark(name: &str) -> Option<String> {
    LANDMARKS.iter().find(|&&l| l == name).map(|l| if l.starts_with("the ") { l.to_string() } else { format!("the {l}") })
}

/// A compass word for the way from a landmark to a place (y grows southwards).
fn compass(dx: i32, dy: i32) -> &'static str {
    let ns = if dy < 0 { "north" } else { "south" };
    let ew = if dx > 0 { "east" } else { "west" };
    if dx.abs() > 2 * dy.abs() { ew } else if dy.abs() > 2 * dx.abs() { ns } else {
        match (dy < 0, dx > 0) { (true, true) => "north-east", (true, false) => "north-west", (false, true) => "south-east", (false, false) => "south-west" }
    }
}
const ORDINAL: [&str; 6] = ["", "second ", "third ", "fourth ", "fifth ", "another "];

impl Person {
    /// (Review D, L4) a place's words, told apart from this mind's other places: when two places
    /// would read the same ("the bush by the stream"), the way from the landmark is added ("the
    /// bush north of the stream"), and if still the same, an ordinal by distance ("the second bush
    /// north of the stream").
    pub fn place_words(&self, pi: usize) -> String {
        let m = &self.m;
        if pi >= m.place_nodes.len() { return "somewhere I've forgotten".into(); }
        let base = self.place_words_plain(pi);
        let same: Vec<usize> = (0..m.place_nodes.len()).filter(|&q| m.place_learnt(q) || q == pi).filter(|&q| self.place_words_plain(q) == base).collect();
        if same.len() <= 1 { return base; }
        let Some((lm, lx, ly, far)) = self.near_landmark(pi) else { return base };
        let noun = self.place_noun(pi);
        let dir = |q: usize| { let (x, y) = m.place_xy(q); compass(x - lx, y - ly) };
        let p1 = format!("{noun} {}{} of {lm}", if far { "far " } else { "" }, dir(pi));
        let mut same2: Vec<(i32, usize)> = same.into_iter().filter(|&q| dir(q) == dir(pi)).map(|q| { let (x, y) = m.place_xy(q); ((x - lx) * (x - lx) + (y - ly) * (y - ly), q) }).collect();
        if same2.len() <= 1 { return p1; }
        same2.sort();
        let k = same2.iter().position(|x| x.1 == pi).unwrap_or(0);
        if k == 0 { return p1; }
        let noun2 = noun.trim_start_matches("the ");
        format!("the {}{noun2} {}{} of {lm}", ORDINAL[k.min(5)], if far { "far " } else { "" }, dir(pi))
    }
    fn place_noun(&self, pi: usize) -> &'static str {
        let ex = &self.m.expect[pi];
        let held = |k: Kind| ex.get(key(k.k(), false)).copied().unwrap_or(0) as i32;
        [(Kind::Water, "the water"), (Kind::Berry, "the bush"), (Kind::Hut, "the hut")].iter().map(|&(k, w)| (held(k), w)).filter(|x| x.0 >= IGNORE_BELOW).max_by_key(|x| x.0).map_or("the spot", |x| x.1)
    }
    /// The nearest landmark this mind knows by name: (words, x, y, beyond `BY_R`).
    fn near_landmark(&self, pi: usize) -> Option<(String, i32, i32, bool)> {
        let m = &self.m;
        let (x, y) = m.place_xy(pi);
        (0..m.place_nodes.len()).filter(|&q| q != pi && m.place_learnt(q)).filter_map(|q| landmark(m.store.name(m.place_nodes[q])).map(|w| { let (qx, qy) = m.place_xy(q); ((qx - x) * (qx - x) + (qy - y) * (qy - y), w, qx, qy) }))
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1))).map(|(d2, w, qx, qy)| (w, qx, qy, d2 > BY_R * BY_R))
    }
    /// A place of this mind's, in words (12.15), before telling it apart from the others.
    fn place_words_plain(&self, pi: usize) -> String {
        let m = &self.m;
        let name = m.store.name(m.place_nodes[pi]).to_string();
        if let Some(l) = landmark(&name) { return l; }
        let noun = self.place_noun(pi);
        if !m.place_learnt(pi) { return format!("{noun} I can't place any more"); }
        match self.near_landmark(pi) {
            Some((w, _, _, false)) => format!("{noun} by {w}"),
            Some((w, _, _, true)) => format!("{noun} out towards {w}"),
            None => format!("{noun} I know"),
        }
    }

    /// A grown habit's belief in this person's words (12.10, 12.15): need `d`, part of day `k`, place `pi`.
    pub fn belief_words(&self, d: usize, k: usize, pi: usize) -> String {
        // (Review D, L4: "is where I drink", not "the water … has water for me".)
        const VERB: [&str; 6] = ["feeds me", "is where I drink", "is where I sleep", "warms me", "is where I find company", "gets me clean"];
        format!("I believe {} {} {}.", self.place_words(pi), VERB[d.min(5)], crate::habits::english::tod_phrase(k as i32))
    }
}
