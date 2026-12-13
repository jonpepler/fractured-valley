//! What a piece at rest lies on, exactly: the part of its bottom that lies
//! on the tops of the solid cells and sleeping pieces under it, within
//! 1 cm, as polygons in plan, in fixed point (µm), and the balance rule on
//! them: held when its centre of mass is over their convex hull (gap B's
//! footprint support, decision of 9 Dec). Pieces are taken as their cells'
//! boxes, not their colliders: the colliders' 4 mm inset is clearance for
//! the solver (so a piece flush beside cells doesn't catch on their edges),
//! not the piece's extent, and with cell boxes a piece square on the grid
//! gets exactly the cell rule's answers. One off the grid or turned lies on
//! the slivers of cells, or of sleeping pieces' boxes, it really covers.
//! Floats come in only as the poses Rapier gives; every comparison after
//! that is on integers.

/// A point, µm.
pub type P2 = [i64; 2];
/// A point, µm.
pub type P3 = [i64; 3];

const GAP_UM: i64 = 10_000; // 1 cm
const MIN_AREA_UM2: i128 = 1_000_000; // 1 mm²: slivers of rounding dropped

#[inline]
fn cross(o: P2, a: P2, b: P2) -> i128 { (a[0] - o[0]) as i128 * (b[1] - o[1]) as i128 - (a[1] - o[1]) as i128 * (b[0] - o[0]) as i128 }

/// Twice the signed area.
fn area2(p: &[P2]) -> i128 {
    let n = p.len();
    (0..n).map(|i| { let (a, b) = (p[i], p[(i + 1) % n]); a[0] as i128 * b[1] as i128 - b[0] as i128 * a[1] as i128 }).sum()
}

/// Counter-clockwise.
fn ccw(mut p: Vec<P2>) -> Vec<P2> { if area2(&p) < 0 { p.reverse() } p }

/// The part of convex polygon `poly` where `f(p) >= 0`, `f` linear
/// (Sutherland–Hodgman, one plane; crossings rounded to the µm).
fn clip(poly: &[P2], f: &dyn Fn(P2) -> i128) -> Vec<P2> {
    let n = poly.len();
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (fa, fb) = (f(a), f(b));
        if fa >= 0 { out.push(a) }
        if (fa >= 0) != (fb >= 0) {
            let t = |u: i64, v: i64| -> i64 { let d = fa - fb; (u as i128 + ((v - u) as i128 * fa + d / 2 * d.signum()) / d) as i64 };
            out.push([t(a[0], b[0]), t(a[1], b[1])]);
        }
    }
    out.dedup();
    if out.len() > 1 && out[0] == out[out.len() - 1] { out.pop(); }
    out
}

/// The intersection of two convex polygons (counter-clockwise).
fn intersect(subject: &[P2], by: &[P2]) -> Vec<P2> {
    let mut out = subject.to_vec();
    let n = by.len();
    for i in 0..n {
        if out.len() < 3 { return Vec::new() }
        let (a, b) = (by[i], by[(i + 1) % n]);
        out = clip(&out, &|p| cross(a, b, p));
    }
    out
}

/// A planar face: its corners (µm, in order) and its height over the plan
/// at any point, from its plane.
#[derive(Clone, Debug)]
pub struct Face { pub corners: Vec<P3> }

impl Face {
    fn plan(&self) -> Vec<P2> { ccw(self.corners.iter().map(|c| [c[0], c[1]]).collect()) }
    /// Height (µm) at plan point `p`, on the face's plane (an upright face
    /// gives its lowest corner).
    fn z_at(&self, p: P2) -> i128 {
        let c = &self.corners;
        let (o, a, b) = (c[0], c[1], c[2]);
        let e1 = [(a[0] - o[0]) as i128, (a[1] - o[1]) as i128, (a[2] - o[2]) as i128];
        let e2 = [(b[0] - o[0]) as i128, (b[1] - o[1]) as i128, (b[2] - o[2]) as i128];
        let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        if n[2] == 0 { return c.iter().map(|q| q[2] as i128).min().unwrap() }
        o[2] as i128 - (n[0] * (p[0] - o[0]) as i128 + n[1] * (p[1] - o[1]) as i128) / n[2]
    }
}

/// The face of a box (its 8 corners, `c[k]` for k's bits x, y, z) whose
/// outward normal points most down (`down`) or most up.
pub fn box_face(c: &[P3; 8], down: bool) -> Face { box_face_side(c, down).0 }

/// [`box_face`], with which face it is in the box's own frame: its axis
/// (0 x, 1 y, 2 z) and side (−1 or +1), for the neighbour across it.
pub fn box_face_side(c: &[P3; 8], down: bool) -> (Face, usize, i32) {
    // Faces as corner bit patterns: fixed axis and side.
    let faces: [[usize; 4]; 6] = [[0, 2, 6, 4], [1, 3, 7, 5], [0, 1, 5, 4], [2, 3, 7, 6], [0, 1, 3, 2], [4, 5, 7, 6]];
    let centre: [i128; 3] = core::array::from_fn(|a| c.iter().map(|q| q[a] as i128).sum::<i128>() / 8);
    let mut best = (i128::MAX, 0usize);
    for (i, f) in faces.iter().enumerate() {
        // Outward: the face's centre's height against the box's.
        let fz: i128 = f.iter().map(|&k| c[k][2] as i128).sum::<i128>() / 4 - centre[2];
        let key = if down { fz } else { -fz };
        if key < best.0 { best = (key, i) }
    }
    (Face { corners: faces[best.1].iter().map(|&k| c[k]).collect() }, best.1 / 2, if best.1 % 2 == 0 { -1 } else { 1 })
}

/// The parts of `bottom` (a piece's downward face) that lie on `top` (a
/// support's upward face): their plans' overlap, where the piece's face is
/// within 1 cm of the support's (above or below). Each part with its
/// support's height at its corners.
pub fn lies_on(bottom: &Face, top: &Face) -> Vec<P3> {
    let (pb, pt) = (bottom.plan(), top.plan());
    if pb.len() < 3 || pt.len() < 3 { return Vec::new() }
    let mut poly = intersect(&pb, &pt);
    if poly.len() < 3 { return Vec::new() }
    // Within the gap: |z_bottom − z_top| ≤ 1 cm, two linear conditions.
    let gap = |p: P2| bottom.z_at(p) - top.z_at(p);
    poly = clip(&poly, &|p| GAP_UM as i128 - gap(p));
    if poly.len() < 3 { return Vec::new() }
    poly = clip(&poly, &|p| GAP_UM as i128 + gap(p));
    if poly.len() < 3 || area2(&poly).abs() < 2 * MIN_AREA_UM2 { return Vec::new() }
    poly.iter().map(|p| [p[0], p[1], top.z_at(*p) as i64]).collect()
}

/// The convex hull (counter-clockwise) of points in plan, each with its height.
pub fn hull(pts: &[P3]) -> Vec<P3> {
    let mut p: Vec<P3> = pts.to_vec();
    p.sort_unstable();
    p.dedup_by(|a, b| a[0] == b[0] && a[1] == b[1]);
    if p.len() < 3 { return p }
    let c = |o: &P3, a: &P3, b: &P3| cross([o[0], o[1]], [a[0], a[1]], [b[0], b[1]]);
    let mut lower: Vec<P3> = Vec::new();
    for q in &p { while lower.len() >= 2 && c(&lower[lower.len() - 2], &lower[lower.len() - 1], q) <= 0 { lower.pop(); } lower.push(*q) }
    let mut upper: Vec<P3> = Vec::new();
    for q in p.iter().rev() { while upper.len() >= 2 && c(&upper[upper.len() - 2], &upper[upper.len() - 1], q) <= 0 { upper.pop(); } upper.push(*q) }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Whether plan point `m` is over the hull (its boundary included); if not,
/// the hull edge it is furthest past (its two ends).
pub fn past_edge(h: &[P3], m: P2) -> Option<(P3, P3)> {
    if h.is_empty() { return None }
    if h.len() < 3 {
        // A point or a segment: over it only if on it.
        return Some((h[0], *h.last().unwrap()));
    }
    let n = h.len();
    // The edge it is furthest past: the largest cross² / length², compared
    // as fractions (`frac_lt`), so nothing overflows however far.
    let mut worst: Option<(u128, u128, usize)> = None;
    for i in 0..n {
        let (a, b) = (h[i], h[(i + 1) % n]);
        let cr = cross([a[0], a[1]], [b[0], b[1]], m);
        if cr < 0 {
            let len2 = (((b[0] - a[0]) as i128).pow(2) + ((b[1] - a[1]) as i128).pow(2)).max(1) as u128;
            let d2 = cr.unsigned_abs().pow(2);
            if worst.is_none_or(|w| frac_lt(w.0, w.1, d2, len2)) { worst = Some((d2, len2, i)) }
        }
    }
    worst.map(|(_, _, i)| (h[i], h[(i + 1) % n]))
}

/// Whether a/b < c/d (b, d > 0), exactly, without multiplying: by their
/// whole parts, then their remainders' reciprocals (continued fractions).
pub fn frac_lt(mut a: u128, mut b: u128, mut c: u128, mut d: u128) -> bool {
    loop {
        let (qa, qc) = (a / b, c / d);
        if qa != qc { return qa < qc }
        let (ra, rc) = (a % b, c % d);
        if ra == 0 || rc == 0 { return ra == 0 && rc != 0 }
        // ra/b < rc/d ⇔ d/rc < b/ra.
        (a, b, c, d) = (d, rc, b, ra);
    }
}

/// How deep a box reaches into a cell (see [`depth_in_cell`]): the least
/// overlap of their projections, `over` along an axis of squared length
/// `len2`, as a fraction, so depths compare exactly (`<`).
#[derive(Clone, Copy, Debug)]
pub struct Depth { pub over: u128, pub len2: u128 }

impl Depth {
    pub const NONE: Depth = Depth { over: 0, len2: 1 };
    /// µm (for reports only; decisions compare [`Depth`]s).
    pub fn um(&self) -> f64 { self.over as f64 / (self.len2 as f64).sqrt() }
    /// Whole µm, rounded down (exactly: integer square root).
    pub fn floor_um(&self) -> u64 {
        let q = self.over.pow(2) / self.len2;
        let mut r = (q as f64).sqrt() as u128;
        while r * r > q { r -= 1 }
        while (r + 1) * (r + 1) <= q { r += 1 }
        r as u64
    }
    /// More than `um` µm deep, exactly.
    pub fn over_um(&self, um: u64) -> bool { frac_lt((um as u128).pow(2), 1, self.over.pow(2), self.len2) }
}
impl PartialEq for Depth { fn eq(&self, o: &Depth) -> bool { !(self < o) && !(o < self) } }
impl PartialOrd for Depth {
    fn partial_cmp(&self, o: &Depth) -> Option<core::cmp::Ordering> {
        let (a, b) = ((self.over.pow(2), self.len2), (o.over.pow(2), o.len2));
        Some(if frac_lt(a.0, a.1, b.0, b.1) { core::cmp::Ordering::Less } else if frac_lt(b.0, b.1, a.0, a.1) { core::cmp::Ordering::Greater } else { core::cmp::Ordering::Equal })
    }
}

/// How deep a box (its 8 corners, µm, any rotation) reaches into an
/// axis-aligned box (`lo`..`hi`, µm), by separating axes on integers: the
/// least overlap of their projections over the 15 axes (the 3 grid axes,
/// the box's 3 edge directions, their 9 crosses), each over its axis's
/// length; none if some axis separates them. Also whether that least
/// overlap is along a steep axis (more up than across: the box pressing
/// into the cell's top or bottom, not leaning on its side). Integers only:
/// overlaps compare as over² / len² fractions.
pub fn depth_in_cell(c: &[P3; 8], lo: P3, hi: P3) -> (Depth, bool) {
    let corners_cell: [P3; 8] = core::array::from_fn(|k| [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }]);
    sat(c, &corners_cell, [[1, 0, 0], [0, 1, 0], [0, 0, 1]])
}

/// [`depth_in_cell`] between two boxes, each any rotation (8 corners, µm,
/// `c[k]` for k's bits x, y, z).
pub fn depth_between(c: &[P3; 8], d: &[P3; 8]) -> (Depth, bool) {
    let e = |c: &[P3; 8], i: usize| -> [i128; 3] { let k = 1usize << i; core::array::from_fn(|a| (c[k][a] - c[0][a]) as i128) };
    sat(c, d, [e(d, 0), e(d, 1), e(d, 2)])
}

/// Separating axes between box `c` and box `d` (`d`'s edge directions
/// given): the least overlap over the 15 axes, exactly.
fn sat(c: &[P3; 8], d: &[P3; 8], d_edges: [[i128; 3]; 3]) -> (Depth, bool) {
    let e = |i: usize| -> [i128; 3] { let k = 1usize << i; core::array::from_fn(|a| (c[k][a] - c[0][a]) as i128) };
    let edges = [e(0), e(1), e(2)];
    let mut axes: Vec<[i128; 3]> = Vec::with_capacity(15);
    axes.extend_from_slice(&d_edges);
    axes.extend_from_slice(&edges);
    for a in &edges { for g in &d_edges { axes.push([a[1] * g[2] - a[2] * g[1], a[2] * g[0] - a[0] * g[2], a[0] * g[1] - a[1] * g[0]]) } }
    let dot = |p: &P3, a: &[i128; 3]| p[0] as i128 * a[0] + p[1] as i128 * a[1] + p[2] as i128 * a[2];
    let mut least: Option<(Depth, bool)> = None;
    for a in &axes {
        if a.iter().all(|v| *v == 0) { continue }
        let (amin, amax) = c.iter().fold((i128::MAX, i128::MIN), |(l, h), p| { let v = dot(p, a); (l.min(v), h.max(v)) });
        let (bmin, bmax) = d.iter().fold((i128::MAX, i128::MIN), |(l, h), p| { let v = dot(p, a); (l.min(v), h.max(v)) });
        let over = amax.min(bmax) - amin.max(bmin);
        if over <= 0 { return (Depth::NONE, false) }
        let len2 = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
        let dp = Depth { over: over as u128, len2: len2 as u128 };
        if least.is_none_or(|l| dp < l.0) { least = Some((dp, 2 * a[2] * a[2] > len2)) }
    }
    least.unwrap_or((Depth::NONE, false))
}
