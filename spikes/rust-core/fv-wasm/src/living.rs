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
//! at 3 i32, face u8, growth u8, amount, depth and wet u8 (fur, growth 4:
//! then its coat, 3 sRGB bytes; no other growth has more); then the
//! foliage the same way (u8 0, or 1, a u32 count, each: at 3 i32, hue,
//! stress, fill, litter u8), and in the same part, after it, the living trees'
//! branches and twigs (u32 count, each: at 3 i32, parent u8, thickness in
//! µm u32).
//!
//! Joints more than 512 cells from `at` are clamped (no body is). A figure
//! without joints is posed by the renderer from its hint and phase.
use fv_draw::{Code, Cover, Figure, Living};

pub const MAGIC: &[u8; 4] = b"FVL1";

/// Joint offsets are stored in this many steps a cell.
pub const JOINT_STEPS: f32 = 64.0;


/// Bytes for `l`; its covers, and its foliage and twigs, only when `covers`
/// and `foliage` (else marked unchanged).
pub fn encode(l: &Living, covers: bool, foliage: bool) -> Vec<u8> { encode_with_sky(l, covers, foliage, None) }

/// [`encode`], with the sky the world is lit by (for the renderer's light
/// and colour): a 0/1 flag, then sun W/m², sun direction (3), sky W/m²,
/// moon µW/m², moon direction (3) as i64, and clear (u8).
pub fn encode_with_sky(l: &Living, covers: bool, foliage: bool, sky: Option<&fv_core::rad::Sky>) -> Vec<u8> {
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
            o.extend_from_slice(&[f.hue, f.stress, f.fill, f.litter]);
        }
        o.extend_from_slice(&(l.twigs.len() as u32).to_le_bytes());
        for t in &l.twigs {
            for v in t.at { o.extend_from_slice(&v.to_le_bytes()) }
            o.push(t.parent);
            o.extend_from_slice(&t.thick_um.to_le_bytes());
        }
    } else {
        o.push(0);
    }
    match sky {
        Some(k) => {
            o.push(1);
            for v in [k.sun_w_m2, k.sun_dir[0], k.sun_dir[1], k.sun_dir[2], k.sky_w_m2, k.moon_uw_m2, k.moon_dir[0], k.moon_dir[1], k.moon_dir[2]] { o.extend_from_slice(&v.to_le_bytes()) }
            o.push(k.clear as u8);
        }
        None => o.push(0),
    }
    o
}

fn figure(o: &mut Vec<u8>, f: &Figure) {
    let n = f.plan.joints();
    let posed = !f.joints.is_empty();
    o.extend_from_slice(&f.id.to_le_bytes());
    o.extend_from_slice(&[f.plan.code(), posed as u8, f.dead, f.hint.code(), f.phase]);
    o.extend_from_slice(&f.size.to_le_bytes());
    for v in f.facing { o.push(((v.clamp(-1.0, 1.0) * 127.0).round() as i8) as u8) }
    for c in f.colours { o.extend_from_slice(&c) }
    for v in f.at { o.extend_from_slice(&v.to_le_bytes()) }
    let sh = &f.shape;
    o.extend_from_slice(&[sh.legs, sh.neck, sh.tail, sh.ears, sh.antlers, sh.girth, sh.bushy_tail as u8]);
    let marks = &f.marks[..f.marks.len().min(255)];
    o.push(marks.len() as u8);
    for (m, c) in marks { o.push(m.code()); o.extend_from_slice(c) }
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
    o.extend_from_slice(&[c.face.code(), c.growth.code(), c.amount, c.depth, c.wet]);
    if let fv_draw::Growth::Fur { coat } = c.growth { o.extend_from_slice(&coat) }
}
