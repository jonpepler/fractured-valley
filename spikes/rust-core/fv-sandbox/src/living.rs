//! Living things from the worker (`fv_wasm::living`'s bytes) back into
//! fv-draw's [`Living`], blended between ticks and turned with the camera.
//! View only.
use fv_draw::{Code, Cover, Face, Figure, Growth, Hint, Leafy, Living, Mark, Plan, Shape, Twig, Wind};

/// What the worker sent: the figures and wind, and the covers if they
/// changed (`None`: keep the last ones).
#[derive(Clone, Debug, PartialEq)]
pub struct LivingFrame {
    pub tick: u64,
    pub wind: Wind,
    pub figures: Vec<Figure>,
    pub covers: Option<Vec<Cover>>,
    /// The foliage's looks if they changed (`None`: keep the last ones).
    pub foliage: Option<Vec<Leafy>>,
    /// The living trees' twigs, sent whenever the foliage is.
    pub twigs: Option<Vec<Twig>>,
    /// The sky the world is lit by, when the worker sent it.
    pub sky: Option<fv_core::rad::Sky>,
}

const JOINT_STEPS: f32 = 64.0;


struct R<'a> { b: &'a [u8], at: usize }
impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.b.get(self.at..self.at + n).ok_or("living things cut short")?;
        self.at += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> { Ok(self.take(1)?[0]) }
    fn u32(&mut self) -> Result<u32, String> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn i32(&mut self) -> Result<i32, String> { Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn u64(&mut self) -> Result<u64, String> { Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap())) }
    fn f32(&mut self) -> Result<f32, String> { Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn i16(&mut self) -> Result<i16, String> { Ok(i16::from_le_bytes(self.take(2)?.try_into().unwrap())) }
}

/// The worker's bytes back (see `fv_wasm::living`).
pub fn decode_living(b: &[u8]) -> Result<LivingFrame, String> {
    let mut r = R { b, at: 0 };
    if r.take(4)? != b"FVL1" { return Err("not living things".into()) }
    let tick = r.u64()?;
    let wind = Wind { xy: [r.f32()?, r.f32()?], gust: r.f32()? };
    let n = r.u32()? as usize;
    // A figure without joints or marks takes 60 bytes (id 8, 5 bytes, size 4, facing 2, colours 21, at 12, shape 7, marks 1).
    if n > b.len() / 60 { return Err("too many figures".into()) }
    let mut figures = Vec::with_capacity(n);
    for _ in 0..n {
        let id = r.u64()?;
        let plan = Plan::from_code(r.u8()?).ok_or("unknown body plan")?;
        let posed = match r.u8()? { 0 => false, 1 => true, _ => return Err("bad figure flags".into()) };
        let dead = r.u8()?;
        let hint = Hint::from_code(r.u8()?).ok_or("unknown hint")?;
        let phase = r.u8()?;
        let size = r.f32()?;
        let facing = [r.u8()? as i8 as f32 / 127.0, r.u8()? as i8 as f32 / 127.0];
        let mut colours = [[0u8; 3]; 7];
        for c in colours.iter_mut() { c.copy_from_slice(r.take(3)?) }
        let at = [r.f32()?, r.f32()?, r.f32()?];
        let h = r.take(7)?;
        let shape = Shape { legs: h[0], neck: h[1], tail: h[2], ears: h[3], antlers: h[4], girth: h[5], bushy_tail: h[6] != 0 };
        let nm = r.u8()? as usize;
        let mut marks = Vec::with_capacity(nm);
        for _ in 0..nm { let m = Mark::from_code(r.u8()?).ok_or("unknown mark")?; let c = r.take(3)?; marks.push((m, [c[0], c[1], c[2]])) }
        let mut joints = Vec::new();
        if posed {
            joints.reserve(plan.joints());
            for _ in 0..plan.joints() {
                let q = [r.i16()?, r.i16()?, r.i16()?];
                joints.push([0, 1, 2].map(|a| at[a] + q[a] as f32 / JOINT_STEPS));
            }
        }
        figures.push(Figure { id, plan, at, joints, hint, phase, size, colours, facing, dead, over_its_body: false, shape, marks, held: [None, None] });
    }
    let covers = match r.u8()? {
        0 => None,
        1 => {
            let n = r.u32()? as usize;
            if n > b.len() / 17 { return Err("too many covers".into()) }
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                let at = [r.i32()?, r.i32()?, r.i32()?];
                let face = Face::from_code(r.u8()?).ok_or("unknown face")?;
                let mut growth = Growth::from_code(r.u8()?).ok_or("unknown growth")?;
                let (amount, depth, wet) = (r.u8()?, r.u8()?, r.u8()?);
                // Fur: its coat follows (fv-wasm `living.rs`).
                if let Growth::Fur { coat } = &mut growth { let c = r.take(3)?; *coat = [c[0], c[1], c[2]] }
                v.push(Cover { at, face, growth, amount, depth, wet });
            }
            Some(v)
        }
        _ => return Err("bad covers flag".into()),
    };
    let (foliage, twigs) = match r.u8()? {
        0 => (None, None),
        1 => {
            let n = r.u32()? as usize;
            if n > b.len() / 16 { return Err("too much foliage".into()) }
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                let at = [r.i32()?, r.i32()?, r.i32()?];
                let h = r.take(4)?;
                v.push(Leafy { at, hue: h[0], stress: h[1], fill: h[2], litter: h[3] });
            }
            let n = r.u32()? as usize;
            if n > b.len() / 17 { return Err("too many twigs".into()) }
            let mut t = Vec::with_capacity(n);
            for _ in 0..n {
                let twig = Twig { at: [r.i32()?, r.i32()?, r.i32()?], parent: r.u8()?, thick_um: r.u32()? };
                if twig.parent as usize >= Twig::NEIGHBOURS.len() && twig.parent < Twig::BESIDE { return Err("a twig that grows from no neighbour".into()) }
                t.push(twig);
            }
            (Some(v), Some(t))
        }
        _ => return Err("bad foliage flag".into()),
    };
    let sky = match r.u8()? {
        0 => None,
        1 => {
            let mut v = [0i64; 9];
            for x in &mut v { *x = i64::from_le_bytes(r.take(8)?.try_into().unwrap()) }
            let clear = r.u8()? != 0;
            Some(fv_core::rad::Sky { sun_w_m2: v[0], sun_dir: [v[1], v[2], v[3]], sky_w_m2: v[4], moon_uw_m2: v[5], moon_dir: [v[6], v[7], v[8]], clear })
        }
        _ => return Err("bad sky flag".into()),
    };
    if r.at != b.len() { return Err("trailing bytes in living things".into()) }
    Ok(LivingFrame { tick, wind, figures, covers, foliage, twigs, sky })
}

/// A point of a `world`-sized world (continuous, in cells) after `r`
/// quarter turns, as cells turn (x' = ny − y, y' = x).
fn turn_point(p: [f32; 3], world: [usize; 3], r: u8) -> [f32; 3] {
    let (mut x, mut y, mut sx, mut sy) = (p[0], p[1], world[0] as f32, world[1] as f32);
    for _ in 0..r % 4 { (x, y, sx, sy) = (sy - y, x, sy, sx) }
    let _ = sx;
    [x, y, p[2]]
}

/// A direction after `r` quarter turns.
fn turn_vec(v: [f32; 2], r: u8) -> [f32; 2] {
    let (mut x, mut y) = (v[0], v[1]);
    for _ in 0..r % 4 { (x, y) = (-y, x) }
    [x, y]
}

/// A face after `r` quarter turns (+x becomes +y, +y becomes −x).
fn turn_face(f: Face, r: u8) -> Face {
    let mut f = f;
    for _ in 0..r % 4 {
        f = match f { Face::PlusX => Face::PlusY, Face::PlusY => Face::MinusX, Face::MinusX => Face::MinusY, Face::MinusY => Face::PlusX, o => o };
    }
    f
}

/// A twig's parent after `r` quarter turns.
fn turn_parent(p: u8, r: u8) -> u8 {
    let Some(&[mut x, mut y, z]) = Twig::NEIGHBOURS.get(p as usize) else { return p };
    for _ in 0..r % 4 { (x, y) = (-y, x) }
    Twig::NEIGHBOURS.iter().position(|n| *n == [x, y, z]).unwrap() as u8
}

/// What to draw at `t` of the way from `prev` to `next` (0 … 1), turned
/// `r` quarter turns in a `world` cells big: figures blend by id (a figure
/// in only one of them is drawn as `next` has it), covers and wind as
/// `next` has them. Positions stay world cells, in the turned frame.
pub fn compose_living(prev: Option<&Living>, next: &Living, world: [usize; 3], t: f32, r: u8) -> Living {
    let t = t.clamp(0.0, 1.0);
    let figures = next.figures.iter().map(|n| {
        // The pose blends; what the body is doing, its colours and death
        // are `next`'s. A change of plan or of posed/unposed: `next` as is.
        let f = match prev.and_then(|p| p.figures.iter().find(|p| p.id == n.id)) {
            Some(p) if p.plan == n.plan && p.joints.len() == n.joints.len() => Figure { hint: n.hint, phase: n.phase, dead: n.dead, colours: n.colours, ..p.lerp(n, t) },
            _ => n.clone(),
        };
        Figure { at: turn_point(f.at, world, r), joints: f.joints.iter().map(|&j| turn_point(j, world, r)).collect(), facing: turn_vec(f.facing, r), ..f }
    }).collect();
    let covers = next.covers.iter().map(|c| {
        let p = turn_point([c.at[0] as f32 + 0.5, c.at[1] as f32 + 0.5, 0.0], world, r);
        Cover { at: [(p[0] - 0.5).round() as i32, (p[1] - 0.5).round() as i32, c.at[2]], face: turn_face(c.face, r), ..*c }
    }).collect();
    let foliage = next.foliage.iter().map(|f| {
        let p = turn_point([f.at[0] as f32 + 0.5, f.at[1] as f32 + 0.5, 0.0], world, r);
        Leafy { at: [(p[0] - 0.5).round() as i32, (p[1] - 0.5).round() as i32, f.at[2]], ..*f }
    }).collect();
    let twigs = next.twigs.iter().map(|b| {
        let p = turn_point([b.at[0] as f32 + 0.5, b.at[1] as f32 + 0.5, 0.0], world, r);
        Twig { at: [(p[0] - 0.5).round() as i32, (p[1] - 0.5).round() as i32, b.at[2]], parent: turn_parent(b.parent, r), ..*b }
    }).collect();
    // Snow the same everywhere turns as it is; a depth per column would
    // need the turned view's columns (the sandbox lays none), so it's left
    // out rather than drawn in the wrong places.
    let snow = if next.snow.depth_mm.len() <= 1 { next.snow.clone() } else { Default::default() };
    Living { tick: next.tick, figures, covers, foliage, twigs, wind: Wind { xy: turn_vec(next.wind.xy, r), gust: next.wind.gust }, snow }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walker(id: u64, x: f32) -> Figure {
        let joints = (0..Plan::Biped.joints()).map(|k| [x + k as f32 * 0.25, 3.0 - k as f32 * 0.125, 10.0 + k as f32]).collect();
        Figure { id, plan: Plan::Biped, at: [x, 3.0, 10.0], joints, hint: Hint::Walk, phase: 40, size: 17.0, colours: [[200, 150, 120], [60, 80, 120], [40, 30, 20], [0; 3], [0; 3], [0; 3], [0; 3]], facing: [0.6, 0.8], dead: 0, over_its_body: false, shape: Shape { ears: 250, bushy_tail: true, ..Shape::default() }, marks: vec![(Mark::Throat, [250, 250, 240])], held: [None, None] }
    }

    #[test]
    fn a_quarter_turn_turns_points_faces_and_directions_as_cells_turn() {
        // Cell (x, y) of an nx × ny world goes to (ny − 1 − y, x): its middle too.
        let w = [10, 6, 4];
        assert_eq!(turn_point([2.5, 1.5, 3.0], w, 1), [6.0 - 1.5, 2.5, 3.0]);
        assert_eq!(turn_point([2.5, 1.5, 3.0], w, 4), [2.5, 1.5, 3.0]);
        assert_eq!(turn_vec([1.0, 0.0], 1), [0.0, 1.0]);
        assert_eq!(turn_face(Face::PlusX, 1), Face::PlusY);
        assert_eq!(turn_face(Face::Top, 3), Face::Top);
        let l = Living { tick: 1, covers: vec![Cover { at: [2, 1, 3], face: Face::PlusX, growth: Growth::Moss, amount: 9, depth: 1, wet: 2 }], ..Default::default() };
        let c = compose_living(None, &l, w, 1.0, 1).covers[0];
        assert_eq!((c.at, c.face), ([6 - 1 - 1, 2, 3], Face::PlusY));
        // A twig still grows from its parent, however the camera turns.
        let l = Living { twigs: (0..26).map(|k| Twig { at: [4, 3, 2], parent: k, thick_um: 6_000 }).chain([Twig { at: [4, 3, 2], parent: Twig::FOOT, thick_um: 9_000 }]).collect(), ..Default::default() };
        let cell = |at: [i32; 3], r| turn_point([at[0] as f32 + 0.5, at[1] as f32 + 0.5, at[2] as f32], w, r).map(|v| v.floor() as i32);
        for r in 0..4 { for (a, b) in l.twigs.iter().zip(&compose_living(None, &l, w, 1.0, r).twigs) {
            assert_eq!((b.at, b.thick_um), (cell(a.at, r), a.thick_um));
            let Some(o) = Twig::NEIGHBOURS.get(a.parent as usize) else { assert_eq!(b.parent, a.parent); continue };
            let from = |at: [i32; 3], o: [i8; 3]| [0, 1, 2].map(|k| at[k] + o[k] as i32);
            assert_eq!(from(b.at, Twig::NEIGHBOURS[b.parent as usize]), cell(from(a.at, *o), r));
        }}
    }

    #[test]
    fn the_workers_bytes_come_back_to_within_a_64th_of_a_cell() {
        let far = Figure { id: 11, plan: Plan::Quadruped, joints: Vec::new(), hint: Hint::Graze, marks: vec![(Mark::Rump, [1, 2, 3]), (Mark::Spots, [220, 204, 180]), (Mark::EarTips, [24, 22, 22])], ..walker(11, 40.0) };
        let l = Living { tick: 42, figures: vec![walker(7, 3.0), walker(9, 100.0), far], covers: vec![Cover { at: [5, -2, 9], face: Face::MinusY, growth: Growth::Mould, amount: 200, depth: 30, wet: 255 }, Cover { at: [6, -2, 9], face: Face::Top, growth: Growth::Fur { coat: [201, 7, 99] }, amount: 150, depth: 60, wet: 3 }], foliage: vec![Leafy { at: [1, 2, 3], hue: 128, stress: 9, fill: 200, litter: 40 }], twigs: vec![Twig { at: [1, -2, 4], parent: 21, thick_um: 5_982 }, Twig { at: [1, -2, 3], parent: Twig::FOOT, thick_um: 77_169 }], wind: Wind { xy: [0.5, -0.12], gust: 0.25 }, snow: Default::default() };
        let f = decode_living(&fv_wasm::living::encode(&l, true, true)).unwrap();
        assert_eq!((f.tick, f.wind, f.covers.as_ref(), f.foliage.as_ref(), f.twigs.as_ref()), (42, l.wind, Some(&l.covers), Some(&l.foliage), Some(&l.twigs)));
        for (a, b) in f.figures.iter().zip(&l.figures) {
            assert_eq!((a.id, a.plan, a.dead, a.size, a.colours, a.at, a.hint, a.phase, a.shape, &a.marks), (b.id, b.plan, b.dead, b.size, b.colours, b.at, b.hint, b.phase, b.shape, &b.marks));
            for (p, q) in a.joints.iter().zip(&b.joints) { for k in 0..3 { assert!((p[k] - q[k]).abs() <= 0.5 / JOINT_STEPS, "{p:?} {q:?}") } }
            for k in 0..2 { assert!((a.facing[k] - b.facing[k]).abs() < 0.01) }
        }
        // Joint-less figures pack to exactly 52 bytes each (the guard's size).
        let many = Living { figures: (0..100).map(|i| Figure { id: i, joints: Vec::new(), marks: Vec::new(), ..walker(i, 1.0) }).collect(), ..Default::default() };
        assert_eq!(decode_living(&fv_wasm::living::encode(&many, true, true)).unwrap().figures.len(), 100);
        assert_eq!(fv_wasm::living::encode(&many, false, false).len(), 4 + 8 + 12 + 4 + 100 * 60 + 1 + 1 + 1);
        // The sky round-trips.
        let sky = fv_core::rad::Sky::afternoon();
        assert_eq!(decode_living(&fv_wasm::living::encode_with_sky(&l, false, false, Some(&sky))).unwrap().sky, Some(sky));
        // Unchanged covers aren't sent again.
        let f2 = decode_living(&fv_wasm::living::encode(&l, false, false)).unwrap();
        assert_eq!((f2.covers, f2.foliage, f2.twigs), (None, None, None));
        // A fur cover's 3 coat bytes keep what follows in step: changed,
        // unchanged, then changed covers again, each with the sky after them
        // (`push_living` keeps the last covers across the unchanged frame).
        for (covers, foliage) in [(true, true), (false, false), (true, false), (true, true)] {
            let f = decode_living(&fv_wasm::living::encode_with_sky(&l, covers, foliage, Some(&sky))).unwrap();
            assert_eq!((f.covers.as_ref(), f.foliage.as_ref(), f.twigs.as_ref(), f.sky), (covers.then_some(&l.covers), foliage.then_some(&l.foliage), foliage.then_some(&l.twigs), Some(sky)));
            assert_eq!(f.figures.len(), l.figures.len());
        }
        assert!(decode_living(&fv_wasm::living::encode(&l, true, true)[..40]).is_err());
    }

    #[test]
    fn every_hint_survives_the_wire() {
        let figures: Vec<Figure> = Hint::ALL.iter().enumerate().map(|(k, &hint)| Figure { id: k as u64, hint, ..Default::default() }).collect();
        assert_eq!(figures.len(), Hint::ALL.len());
        let l = Living { tick: 3, figures, ..Default::default() };
        let back = decode_living(&fv_wasm::living::encode(&l, false, false)).unwrap();
        let hints: Vec<Hint> = back.figures.iter().map(|f| f.hint).collect();
        assert_eq!(hints, Hint::ALL);
    }

    #[test]
    fn figures_blend_by_id_and_new_ones_appear_whole() {
        let a = Living { tick: 1, figures: vec![walker(7, 0.0)], ..Default::default() };
        let b = Living { tick: 2, figures: vec![walker(7, 2.0), walker(8, 5.0)], ..Default::default() };
        let m = compose_living(Some(&a), &b, [64, 64, 32], 0.5, 0);
        assert_eq!(m.figures[0].joints[0][0], 1.0);
        assert_eq!(m.figures[1].joints[0][0], 5.0);
        // A figure that changes plan or loses its joints is drawn as `next` has it.
        let c = Living { tick: 3, figures: vec![Figure { joints: Vec::new(), hint: Hint::Rest, ..walker(7, 9.0) }], ..Default::default() };
        let m2 = compose_living(Some(&b), &c, [64, 64, 32], 0.0, 0);
        assert_eq!((m2.figures[0].at, m2.figures[0].hint, m2.figures[0].joints.len()), ([9.0, 3.0, 10.0], Hint::Rest, 0));
        // A quarter turn moves `at` as it moves the joints.
        let q = compose_living(None, &b, [64, 64, 32], 1.0, 1);
        assert_eq!(q.figures[0].at, [64.0 - 3.0, 2.0, 10.0]);
    }
}
