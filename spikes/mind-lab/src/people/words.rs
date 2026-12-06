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

impl Person {
    /// A place of this mind's, in words (12.15).
    pub fn place_words(&self, pi: usize) -> String {
        let m = &self.m;
        if pi >= m.place_nodes.len() { return "somewhere I've forgotten".into(); }
        let name = m.store.name(m.place_nodes[pi]).to_string();
        if let Some(l) = landmark(&name) { return l; }
        let ex = &m.expect[pi];
        let held = |k: Kind| ex.get(key(k.k(), false)).copied().unwrap_or(0) as i32;
        let noun = [(Kind::Water, "the water"), (Kind::Berry, "the bush"), (Kind::Hut, "the hut")].iter().map(|&(k, w)| (held(k), w)).filter(|x| x.0 >= IGNORE_BELOW).max_by_key(|x| x.0).map_or("the spot", |x| x.1);
        if !m.place_learnt(pi) { return format!("{noun} I can't place any more"); }
        let (x, y) = m.place_xy(pi);
        // The nearest landmark this mind knows by name.
        let near = (0..m.place_nodes.len()).filter(|&q| q != pi && m.place_learnt(q)).filter_map(|q| landmark(m.store.name(m.place_nodes[q])).map(|w| { let (qx, qy) = m.place_xy(q); ((qx - x) * (qx - x) + (qy - y) * (qy - y), w) }))
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        match near {
            Some((d2, w)) if d2 <= BY_R * BY_R => format!("{noun} by {w}"),
            Some((_, w)) => format!("{noun} out towards {w}"),
            None => format!("{noun} I know"),
        }
    }

    /// A grown habit's belief in this person's words (12.10, 12.15): need `d`, part of day `k`, place `pi`.
    pub fn belief_words(&self, d: usize, k: usize, pi: usize) -> String {
        const VERB: [&str; 6] = ["feeds me", "has water for me", "is where I sleep", "warms me", "is where I find company", "gets me clean"];
        format!("I believe {} {} {}.", self.place_words(pi), VERB[d.min(5)], crate::habits::english::tod_phrase(k as i32))
    }
}
