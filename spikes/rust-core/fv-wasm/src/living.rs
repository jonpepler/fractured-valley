//! Living things for the screen (fv-draw's [`Living`]), as bytes the worker
//! sends beside each view. View only: nothing here touches the simulation.
//!
//! `"FVL1"`, tick (u64), wind x, y (m/s) and gust (f32 each), the figures
//! (u32 count, then each: id u64, plan u8, flags u8 (1: joints follow),
//! dead u8, hint u8, phase u8, size f32, facing x and y as i8 (×127), 7
//! colours of 3 bytes, `at` as 3 f32 (world cells), the shape (legs, neck,
//! tail, ears, antlers, girth, bushy tail: 7 u8), the marks (u8 count, each
//! a mark u8 and 3 colour bytes), then with the flag the plan's count of
//! joints as 3 i16 each, in 1/64 cell from `at`), then the covers: u8 0
//! (unchanged since the last bytes sent) or 1 and a u32 count, each cover:
//! at 3 i32, face u8, growth u8, amount, depth and wet u8; then the
//! foliage the same way (u8 0, or 1, a u32 count, each: at 3 i32, hue,
//! stress, fill u8).
//!
//! Joints more than 512 cells from `at` are clamped (no body is). A figure
//! without joints is posed by the renderer from its hint and phase.
use fv_draw::{Cover, Face, Figure, Growth, Hint, Living, Mark, Plan};

pub const MAGIC: &[u8; 4] = b"FVL1";

/// Joint offsets are stored in this many steps a cell.
pub const JOINT_STEPS: f32 = 64.0;

pub fn plan_code(p: Plan) -> u8 { match p { Plan::Biped => 0, Plan::Quadruped => 1, Plan::Bird => 2, Plan::Fish => 3 } }
pub fn plan_of(c: u8) -> Option<Plan> { [Plan::Biped, Plan::Quadruped, Plan::Bird, Plan::Fish].get(c as usize).copied() }
pub const HINTS: [Hint; 13] = [Hint::Stand, Hint::Walk, Hint::Run, Hint::Graze, Hint::Alert, Hint::Rest, Hint::Flee, Hint::Fly, Hint::Glide, Hint::Hop, Hint::Eat, Hint::Sleep, Hint::Swim];
pub fn hint_code(h: Hint) -> u8 { match h { Hint::Stand => 0, Hint::Walk => 1, Hint::Run => 2, Hint::Graze => 3, Hint::Alert => 4, Hint::Rest => 5, Hint::Flee => 6, Hint::Fly => 7, Hint::Glide => 8, Hint::Hop => 9, Hint::Eat => 10, Hint::Sleep => 11, Hint::Swim => 12 } }
pub fn hint_of(c: u8) -> Option<Hint> { HINTS.get(c as usize).copied() }
pub fn mark_code(m: Mark) -> u8 { match m { Mark::Head => 0, Mark::Face => 1, Mark::Throat => 2, Mark::Breast => 3, Mark::Belly => 4, Mark::Back => 5, Mark::Rump => 6, Mark::TailTip => 7, Mark::Legs => 8, Mark::Wings => 9 } }
pub fn face_code(f: Face) -> u8 { match f { Face::Top => 0, Face::Bottom => 1, Face::PlusX => 2, Face::MinusX => 3, Face::PlusY => 4, Face::MinusY => 5 } }
pub fn face_of(c: u8) -> Option<Face> { [Face::Top, Face::Bottom, Face::PlusX, Face::MinusX, Face::PlusY, Face::MinusY].get(c as usize).copied() }
pub fn growth_code(g: Growth) -> u8 { match g { Growth::Moss => 0, Growth::Lichen => 1, Growth::Mould => 2, Growth::Algae => 3 } }
pub fn growth_of(c: u8) -> Option<Growth> { [Growth::Moss, Growth::Lichen, Growth::Mould, Growth::Algae].get(c as usize).copied() }

/// Bytes for `l`; its covers and foliage only when `covers` and `foliage`
/// (else marked unchanged).
pub fn encode(l: &Living, covers: bool, foliage: bool) -> Vec<u8> {
    let mut o = Vec::with_capacity(32 + l.figures.len() * 64 + if covers { l.covers.len() * 17 } else { 0 });
    o.extend_from_slice(MAGIC);
    o.extend_from_slice(&l.tick.to_le_bytes());
    for v in [l.wind.xy[0], l.wind.xy[1], l.wind.gust] { o.extend_from_slice(&v.to_le_bytes()) }
    o.extend_from_slice(&(l.figures.len() as u32).to_le_bytes());
    for f in &l.figures { figure(&mut o, f) }
    if covers {
        o.push(1);
        o.extend_from_slice(&(l.covers.len() as u32).to_le_bytes());
        for c in &l.covers { cover(&mut o, c) }
    } else {
        o.push(0);
    }
    if foliage {
        o.push(1);
        o.extend_from_slice(&(l.foliage.len() as u32).to_le_bytes());
        for f in &l.foliage {
            for v in f.at { o.extend_from_slice(&v.to_le_bytes()) }
            o.extend_from_slice(&[f.hue, f.stress, f.fill]);
        }
    } else {
        o.push(0);
    }
    o
}

fn figure(o: &mut Vec<u8>, f: &Figure) {
    let n = f.plan.joints();
    let posed = !f.joints.is_empty();
    o.extend_from_slice(&f.id.to_le_bytes());
    o.extend_from_slice(&[plan_code(f.plan), posed as u8, f.dead, hint_code(f.hint), f.phase]);
    o.extend_from_slice(&f.size.to_le_bytes());
    for v in f.facing { o.push(((v.clamp(-1.0, 1.0) * 127.0).round() as i8) as u8) }
    for c in f.colours { o.extend_from_slice(&c) }
    for v in f.at { o.extend_from_slice(&v.to_le_bytes()) }
    let sh = &f.shape;
    o.extend_from_slice(&[sh.legs, sh.neck, sh.tail, sh.ears, sh.antlers, sh.girth, sh.bushy_tail as u8]);
    let marks = &f.marks[..f.marks.len().min(255)];
    o.push(marks.len() as u8);
    for (m, c) in marks { o.push(mark_code(*m)); o.extend_from_slice(c) }
    if !posed { return }
    for k in 0..n {
        let j = f.joints.get(k).copied().unwrap_or(f.at);
        for a in 0..3 {
            let q = ((j[a] - f.at[a]) * JOINT_STEPS).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            o.extend_from_slice(&q.to_le_bytes());
        }
    }
}

fn cover(o: &mut Vec<u8>, c: &Cover) {
    for v in c.at { o.extend_from_slice(&v.to_le_bytes()) }
    o.extend_from_slice(&[face_code(c.face), growth_code(c.growth), c.amount, c.depth, c.wet]);
}
