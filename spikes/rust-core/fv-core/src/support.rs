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

pub const GAP_UM: i64 = 10_000; // 1 cm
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

/// How many times `lies_on` has run, all threads together: work done, which
/// tests bound (a piece's support looked for only among faces near it).
pub static FACE_PAIRS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The parts of `bottom` (a piece's downward face) that lie on `top` (a
/// support's upward face): their plans' overlap, where the piece's face is
/// within 1 cm of the support's (above or below). Each part with its
/// support's height at its corners.
pub fn lies_on(bottom: &Face, top: &Face) -> Vec<P3> {
    FACE_PAIRS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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

/// A face's bounds, lowest corner and highest, for `may_lie_on`.
pub fn face_bounds(f: &Face) -> ([i64; 3], [i64; 3]) {
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    for q in &f.corners { for a in 0..3 { lo[a] = lo[a].min(q[a]); hi[a] = hi[a].max(q[a]) } }
    (lo, hi)
}

/// False only where `lies_on` would find nothing: plans apart (they don't
/// overlap, so no area in common), or heights more than the gap apart
/// everywhere (each face's height over its plan lies between its lowest
/// corner and its highest; 1 mm more for rounding). A test that skips
/// work, never one that changes what is found.
pub fn may_lie_on(b: &([i64; 3], [i64; 3]), t: &([i64; 3], [i64; 3])) -> bool {
    let slack = GAP_UM + 1_000;
    b.0[0] <= t.1[0] && t.0[0] <= b.1[0] && b.0[1] <= t.1[1] && t.0[1] <= b.1[1]
        && b.0[2] - t.1[2] <= slack && t.0[2] - b.1[2] <= slack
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

/// Whether plan point `m` is within `d` (µm) of the hull's boundary,
/// either side of it (#48's band): of one of its edges (at a foot of the
/// perpendicular on the edge) or of a corner. Exact.
pub fn near_edge(h: &[P3], m: P2, d: i64) -> bool {
    if h.is_empty() { return false }
    let d2 = (d as i128).pow(2);
    let n = h.len();
    (0..n).any(|i| {
        let (a, b) = (h[i], h[(i + 1) % n]);
        let (ex, ey) = ((b[0] - a[0]) as i128, (b[1] - a[1]) as i128);
        let (px, py) = ((m[0] - a[0]) as i128, (m[1] - a[1]) as i128);
        if px * px + py * py <= d2 { return true }
        let len2 = ex * ex + ey * ey;
        if len2 == 0 { return false }
        let t = px * ex + py * ey;
        let cr = ex * py - ey * px;
        t >= 0 && t <= len2 && cr * cr <= d2 * len2
    })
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

// ── Contacts, for the statics check (`crate::statics`) ─────────────────

/// A contact between two boxes: where it is (µm) and the direction a push
/// there acts on the first box (an integer vector, of any length: out of
/// the second box's face, or across two edges).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact { pub at: P3, pub normal: [i128; 3] }

type V3 = [i128; 3];
fn sub3(a: P3, b: P3) -> V3 { core::array::from_fn(|i| a[i] as i128 - b[i] as i128) }
fn dot3(a: V3, b: V3) -> i128 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross3(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn centre(c: &[P3; 8]) -> V3 { core::array::from_fn(|a| c.iter().map(|q| q[a] as i128).sum::<i128>()) } // × 8

/// A box's faces as corner bit patterns (a loop each), and its edges.
const FACES: [[usize; 4]; 6] = [[0, 2, 6, 4], [1, 3, 7, 5], [0, 1, 5, 4], [2, 3, 7, 6], [0, 1, 3, 2], [4, 5, 7, 6]];
const EDGES: [(usize, usize); 12] = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];

/// Face `f` of box `c`: a corner, its two edges from there, and its
/// outward normal (their cross product, turned away from the box's centre).
fn face_frame(c: &[P3; 8], f: usize) -> (P3, V3, V3, V3) {
    let k = FACES[f];
    let (u, w) = (sub3(c[k[1]], c[k[0]]), sub3(c[k[3]], c[k[0]]));
    let mut n = cross3(u, w);
    let fc: V3 = core::array::from_fn(|a| k.iter().map(|&j| c[j][a] as i128).sum::<i128>() * 2);
    if dot3(n, core::array::from_fn(|a| fc[a] - centre(c)[a])) < 0 { n = n.map(|v| -v) }
    (c[k[0]], u, w, n)
}

/// Whether point `v` of box `other` is within 1 cm of face `f` of box `c`
/// (either side of its plane) and over it, its foot on the face's plane
/// inside the face, with `other` on the face's outer side (its centre
/// beyond the face's plane: a corner of a box resting on a top lies on the
/// top's edges too, but not against the side faces under them).
fn near_face(c: &[P3; 8], f: usize, v: P3, other: &[P3; 8]) -> Option<V3> {
    let (p0, u, w, n) = face_frame(c, f);
    let oc = centre(other);
    if dot3(n, core::array::from_fn(|a| oc[a] - 8 * p0[a] as i128)) <= 0 { return None }
    let d = sub3(v, p0);
    let s = dot3(n, d);
    if s * s > (GAP_UM as i128).pow(2) * dot3(n, n) { return None }
    let (du, dw) = (dot3(d, u), dot3(d, w));
    (du >= 0 && du <= dot3(u, u) && dw >= 0 && dw <= dot3(w, w)).then_some(n)
}

/// Every contact between boxes `a` and `b` (each its 8 corners, `c[k]` for
/// k's bits x, y, z), exactly: where they come within 1 cm of each other.
/// A corner of either over a face of the other (a face-on-face contact
/// gives its polygon's corners so), and two edges crossing within 1 cm
/// (at their closest points). The push on `a` is out of `b`'s face, into
/// `a`'s, or across the two edges away from `b`. Edges side by side, or a
/// corner on an edge, show as corners over faces.
pub fn contacts(a: &[P3; 8], b: &[P3; 8]) -> Vec<Contact> { contacts_open(a, [true; 6], b, [true; 6]) }

/// The faces of a box an edge of it runs between (see `FACES`: face 2k + v
/// is the one across axis k on side v).
fn edge_faces(i0: usize, i1: usize) -> [usize; 2] {
    let along = (i0 ^ i1).trailing_zeros() as usize;
    let mut out = [0; 2];
    for (n, k) in (0..3).filter(|&k| k != along).enumerate() { out[n] = 2 * k + ((i0 >> k) & 1) }
    out
}

/// The cosine of the angle between `a` and `b` (f64: plain arithmetic,
/// the same on every machine).
fn cos3(a: V3, b: V3) -> f64 {
    let f = |v: V3| v.map(|x| x as f64);
    let (a, b) = (f(a), f(b));
    let d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    d / ((a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt() * (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt())
}

/// Whether corner `v` of box `c` (its faces open as `open`) meets a push
/// `n` on its box from outside: one of the open faces at that corner faces
/// against the push, within 60° (any direction is within 55° of one of a
/// box's three faces at a corner). A corner in a seam of a flat face, or
/// buried, or on a face lying along the push (grazing, within the 1 cm
/// reach), isn't.
fn corner_meets(c: &[P3; 8], open: [bool; 6], v: usize, n: V3) -> bool {
    (0..3).any(|k| { let f = 2 * k + ((v >> k) & 1); open[f] && cos3(face_frame(c, f).3, n) < -0.5 })
}

/// Whether the edge of box `c` between corners `i0` and `i1` meets a push
/// `n` on its box from outside, as an edge: the push's reverse (toward the
/// other box) strictly inside the wedge of the edge's two faces' outward
/// normals, at least 1° from each (else it is a face meeting the other
/// box, which its corners give, grazing).
fn edge_meets(c: &[P3; 8], i0: usize, i1: usize, n: V3) -> bool {
    let toward = n.map(|x| -x);
    edge_faces(i0, i1).iter().all(|&f| cos3(face_frame(c, f).3, toward) > 0.017_452_4) // sin 1°
}

/// [`contacts`], with only the open faces of each box (`open_a`,
/// `open_b`, indexed as `FACES`) touching: a face against another solid
/// box of the same piece or ground is inside it, and holds nothing. So a
/// corner counts only where an open face at it faces the other box
/// (`corner_meets`), and an edge only where both its faces are open (an
/// outer edge: one between an open face and a closed one is a seam in a
/// flat face).
pub fn contacts_open(a: &[P3; 8], open_a: [bool; 6], b: &[P3; 8], open_b: [bool; 6]) -> Vec<Contact> {
    let mut out = Vec::new();
    for f in 0..6 {
        if open_b[f] { for (k, &v) in a.iter().enumerate() { if let Some(n) = near_face(b, f, v, a) { if corner_meets(a, open_a, k, n) { out.push(Contact { at: v, normal: n }) } } } }
        if open_a[f] { for (k, &v) in b.iter().enumerate() { if let Some(n) = near_face(a, f, v, b) { if corner_meets(b, open_b, k, n) { out.push(Contact { at: v, normal: n.map(|x| -x) }) } } } }
    }
    let ab: V3 = core::array::from_fn(|i| centre(a)[i] - centre(b)[i]);
    for &(i0, i1) in &EDGES {
        if !edge_faces(i0, i1).iter().all(|&f| open_a[f]) { continue }
        for &(j0, j1) in &EDGES {
            if !edge_faces(j0, j1).iter().all(|&f| open_b[f]) { continue }
            let (e1, e2) = (sub3(a[i1], a[i0]), sub3(b[j1], b[j0]));
            let n = cross3(e1, e2);
            if n == [0; 3] { continue }
            let r = sub3(a[i0], b[j0]);
            if dot3(r, n).pow(2) > (GAP_UM as i128).pow(2) * dot3(n, n) { continue }
            // Their closest points, at s along `e1` and t along `e2` (over
            // `den`), strictly inside both edges (their ends are corners).
            let (aa, bb, cc, dd, ee) = (dot3(e1, e1), dot3(e1, e2), dot3(e2, e2), dot3(e1, r), dot3(e2, r));
            let den = aa * cc - bb * bb;
            let (sn, tn) = (bb * ee - cc * dd, aa * ee - bb * dd);
            if den <= 0 || sn <= 0 || sn >= den || tn <= 0 || tn >= den { continue }
            let at: P3 = core::array::from_fn(|k| (a[i0][k] as i128 + e1[k] * sn / den) as i64);
            let n = if dot3(n, ab) < 0 { n.map(|x| -x) } else { n };
            if !edge_meets(a, i0, i1, n) || !edge_meets(b, j0, j1, n.map(|x| -x)) { continue }
            out.push(Contact { at, normal: n });
        }
    }
    out.sort_unstable_by_key(|c| (c.at, c.normal));
    out.dedup();
    out
}

#[cfg(test)]
mod contact_tests {
    use super::*;

    fn cube(lo: P3, s: i64) -> [P3; 8] { core::array::from_fn(|k| [lo[0] + (k & 1) as i64 * s, lo[1] + ((k >> 1) & 1) as i64 * s, lo[2] + ((k >> 2) & 1) as i64 * s]) }

    #[test]
    fn a_cube_on_a_cube_touches_at_its_corners_pushed_up() {
        let (a, b) = (cube([0, 0, 100_000], 100_000), cube([0, 0, 0], 100_000));
        let c = contacts(&a, &b);
        assert!(!c.is_empty());
        assert!(c.iter().all(|c| c.normal[0] == 0 && c.normal[1] == 0 && c.normal[2] > 0), "{c:?}");
        let at: std::collections::BTreeSet<P3> = c.iter().map(|c| c.at).collect();
        assert_eq!(at.len(), 4, "the four corners of the shared face: {at:?}");
    }

    #[test]
    fn an_edge_runs_between_two_faces() {
        // Corners 0 and 1 differ along x: the edge at y-, z-.
        assert_eq!(edge_faces(0, 1), [2, 4]);
        // 5 and 7 differ along y, at x+ and z+.
        assert_eq!(edge_faces(5, 7), [1, 5]);
        // 3 and 7 along z, at x+ and y+.
        assert_eq!(edge_faces(3, 7), [1, 3]);
    }

    /// A block on two floor cells side by side: the side faces where the
    /// two cells meet are inside the floor and hold nothing.
    #[test]
    fn closed_faces_hold_nothing() {
        let a = cube([50_000, 0, 100_000], 100_000);
        let (l, r) = (cube([0, 0, 0], 100_000), cube([100_000, 0, 0], 100_000));
        let mut open_l = [false; 6]; open_l[5] = true; // only its top open
        let mut open_r = open_l;
        open_r[1] = true; // and its +x side
        let c: Vec<Contact> = contacts_open(&a, [true; 6], &l, open_l).into_iter().chain(contacts_open(&a, [true; 6], &r, open_r)).collect();
        assert!(c.iter().all(|c| c.normal[0] == 0 && c.normal[1] == 0 && c.normal[2] > 0), "{c:?}");
    }

    #[test]
    fn cubes_apart_dont_touch() {
        assert!(contacts(&cube([0, 0, 120_000], 100_000), &cube([0, 0, 0], 100_000)).is_empty());
        assert!(contacts(&cube([300_000, 0, 0], 100_000), &cube([0, 0, 0], 100_000)).is_empty());
    }

    #[test]
    fn a_cube_beside_a_wall_is_pushed_away_from_it() {
        let (a, b) = (cube([100_000, 0, 0], 100_000), cube([0, 0, 0], 100_000));
        let c = contacts(&a, &b);
        assert!(!c.is_empty() && c.iter().all(|c| c.normal[0] > 0 && c.normal[1] == 0 && c.normal[2] == 0), "{c:?}");
    }

    /// Two edges crossed, one over the other: a bar along x lying across a
    /// bar along y, turned 45° about their own axes so they meet edge to edge.
    #[test]
    fn crossed_edges_meet_at_their_closest_points() {
        let h = 70_711; // 0.1 m / √2, µm
        // Box `a`: a diamond in y-z section along x, its lowest edge at z 0.
        let a: [P3; 8] = core::array::from_fn(|k| {
            let x = -200_000 + (k & 1) as i64 * 400_000;
            let (y, z) = match k >> 1 { 0 => (0, 0), 1 => (h, h), 2 => (-h, h), _ => (0, 2 * h) };
            [x, y, z]
        });
        // Box `b`: a diamond in x-z section along y, its highest edge at z 0.
        let b: [P3; 8] = core::array::from_fn(|k| {
            let y = -200_000 + ((k >> 1) & 1) as i64 * 400_000;
            let (x, z) = match k & 1 | (k >> 2) << 1 { 0 => (0, -2 * h), 1 => (h, -h), 2 => (-h, -h), _ => (0, 0) };
            [x, y, z]
        });
        let c = contacts(&a, &b);
        let edge: Vec<&Contact> = c.iter().filter(|c| c.at == [0, 0, 0]).collect();
        assert!(!edge.is_empty() && edge.iter().all(|c| c.normal[2] != 0 && c.normal[0] == 0 && c.normal[1] == 0 && c.normal[2] > 0), "{c:?}");
    }
}
