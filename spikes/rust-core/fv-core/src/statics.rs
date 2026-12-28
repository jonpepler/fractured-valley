//! Whether a piece's contacts can hold it, exactly (#42 (1)).
//!
//! A piece at rest is held when forces at its contacts, each inside its
//! friction cone, can balance its weight and any load on it, as forces and
//! as turning moments about its centre of mass. That is a linear
//! feasibility problem: non-negative amounts of each contact's force
//! directions summing to the wrench needed. It is solved here on integers
//! only (a phase-one simplex, pivoted fraction-free, Bland's rule), so every
//! machine gets the same answer for the same contacts.
//!
//! Each friction cone is taken as the eight-sided pyramid inside it (along
//! two tangents at right angles and the two diagonals between them: a push
//! in any direction gets at least cos 22.5° = 0.92 of the friction), its
//! slopes rounded down by at most about one part in a million: the check
//! never holds a piece friction couldn't.

use crate::support::{Contact, P3};
use num_bigint::BigInt;
use std::collections::BTreeMap;
use num_traits::{One, Signed, Zero};

/// A load on a piece other than its weight: a force (µN) and where it acts
/// (µm). Another piece leaning on it while moving, or a force applied to
/// it (see `Bodies::lean_loads`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load { pub at: P3, pub force: [i128; 3] }

/// The scale of the rounded square roots in the pyramids' slopes (2^20:
/// the slopes come out low by at most about one part in a million).
const ROOT_SCALE: i64 = 1 << 20;

fn big(v: i128) -> BigInt { BigInt::from(v) }

fn cross(a: &[BigInt; 3], b: &[BigInt; 3]) -> [BigInt; 3] {
    [&a[1] * &b[2] - &a[2] * &b[1], &a[2] * &b[0] - &a[0] * &b[2], &a[0] * &b[1] - &a[1] * &b[0]]
}

fn norm2(a: &[BigInt; 3]) -> BigInt { &a[0] * &a[0] + &a[1] * &a[1] + &a[2] * &a[2] }

/// ⌈√x⌉ for x ≥ 0.
fn ceil_sqrt(x: &BigInt) -> BigInt { let s = x.sqrt(); if &s * &s == *x { s } else { s + 1 } }

/// The force directions at a contact (`normal`, pushing on the piece; any
/// length): its friction pyramid's eight edges, or the normal alone with
/// no friction. `mu` is a fraction (numerator, denominator).
fn pyramid(normal: [i128; 3], mu: (i64, i64)) -> Vec<[BigInt; 3]> {
    let n: [BigInt; 3] = normal.map(big);
    if mu.0 == 0 { return vec![n] }
    // The tangents: across the axis the normal is least along, then
    // across both (|t2| = |n| |t1|).
    let k = (0..3).min_by_key(|&k| (normal[k].abs(), k)).unwrap();
    let mut e: [BigInt; 3] = [BigInt::zero(), BigInt::zero(), BigInt::zero()];
    e[k] = BigInt::one();
    let t1 = cross(&n, &e);
    let t2 = cross(&n, &t1);
    let s = BigInt::from(ROOT_SCALE);
    let n_len = (norm2(&n) * &s * &s).sqrt(); // ⌊|n| s⌋
    let t1_len = ceil_sqrt(&(norm2(&t1) * &s * &s)); // ⌈|t1| s⌉
    let (num, den) = (BigInt::from(mu.0), BigInt::from(mu.1));
    // n·den·⌈|t1|s⌉ ± t1·num·⌊|n|s⌋: a slope of μ (|t1|s/⌈|t1|s⌉)(⌊|n|s⌋/|n|s) ≤ μ;
    // n·den·⌈|t1|s⌉ ± t2·num·s: a slope of μ |t1|s/⌈|t1|s⌉ ≤ μ.
    let base: [BigInt; 3] = core::array::from_fn(|i| &n[i] * &den * &t1_len);
    let a: [BigInt; 3] = core::array::from_fn(|i| &t1[i] * &num * &n_len);
    let b: [BigInt; 3] = core::array::from_fn(|i| &t2[i] * &num * &s);
    // The diagonals: t1 ⌊|n|s⌋ ± t2 s, of length at most √2 |n||t1| s (t1, t2
    // at right angles, |t2| = |n||t1|); against n·den·⌈√2 |t1| s⌉, a slope
    // of at most μ.
    let diag_len = ceil_sqrt(&(norm2(&t1) * &s * &s * 2)); // ⌈√2 |t1| s⌉
    let base_d: [BigInt; 3] = core::array::from_fn(|i| &n[i] * &den * &diag_len);
    let d1: [BigInt; 3] = core::array::from_fn(|i| (&t1[i] * &n_len + &t2[i] * &s) * &num);
    let d2: [BigInt; 3] = core::array::from_fn(|i| (&t1[i] * &n_len - &t2[i] * &s) * &num);
    vec![
        core::array::from_fn(|i| &base[i] + &a[i]),
        core::array::from_fn(|i| &base[i] - &a[i]),
        core::array::from_fn(|i| &base[i] + &b[i]),
        core::array::from_fn(|i| &base[i] - &b[i]),
        core::array::from_fn(|i| &base_d[i] + &d1[i]),
        core::array::from_fn(|i| &base_d[i] - &d1[i]),
        core::array::from_fn(|i| &base_d[i] + &d2[i]),
        core::array::from_fn(|i| &base_d[i] - &d2[i]),
    ]
}

/// A force `f` at `at` as a wrench about `com`: the force, then its moment.
fn wrench(at: P3, com: P3, f: [BigInt; 3]) -> [BigInt; 6] {
    let r: [BigInt; 3] = core::array::from_fn(|i| big(at[i] as i128 - com[i] as i128));
    let m = cross(&r, &f);
    let [f0, f1, f2] = f;
    let [m0, m1, m2] = m;
    [f0, f1, f2, m0, m1, m2]
}

/// Whether contacts `contacts` (each pushing on the piece, with its
/// friction coefficient as a fraction) can hold a piece of weight `weight` (µN) with its centre of mass at
/// `com` (µm), with `loads` on it too.
///
/// The same answer as [`held_counted`] from far fewer columns (bug 91: a
/// wall resting on a slab, 3,266 contacts, took 30 s a check). For one
/// friction direction `g`, a push at `r` gives the wrench [g, r × g]; any
/// mix of pushes along `g` at several points gives [g, r̄ × g] for a
/// point r̄ between them, so its moment lies inside the outline of the
/// points' moments. Only the outline's corners are kept. The moments all
/// lie in the plane across `g`, so the outline is found in two of their
/// three coordinates (dropping the one along which `g` is largest, which
/// keeps every shape and side). All on integers: the outline is exact.
pub fn held(contacts: &[(Contact, (i64, i64))], com: P3, weight: i128, loads: &[Load]) -> bool {
    let Some(need) = need_of(com, weight, loads) else { return true };
    feasible(&outline_columns(contacts, com), &need).0
}

/// The columns of [`held`]: of each friction direction, the outline's corners only.
fn outline_columns(contacts: &[(Contact, (i64, i64))], com: P3) -> Vec<[BigInt; 6]> {
    let mut groups: BTreeMap<([i128; 3], (i64, i64)), Vec<P3>> = BTreeMap::new();
    for (c, mu) in contacts { groups.entry((c.normal, *mu)).or_default().push(c.at) }
    let mut cols: Vec<[BigInt; 6]> = Vec::new();
    for ((normal, mu), mut ats) in groups {
        ats.sort_unstable();
        ats.dedup();
        for g in pyramid(normal, mu) {
            let a = (0..3).max_by_key(|&k| (g[k].abs(), k)).unwrap();
            let (u, v) = ((a + 1) % 3, (a + 2) % 3);
            let mut ms: Vec<[BigInt; 3]> = ats.iter().map(|&at| {
                let r: [BigInt; 3] = core::array::from_fn(|i| big(at[i] as i128 - com[i] as i128));
                cross(&r, &g)
            }).collect();
            ms.sort_by(|x, y| (&x[u], &x[v]).cmp(&(&y[u], &y[v])));
            ms.dedup_by(|x, y| x[u] == y[u] && x[v] == y[v]);
            for i in outline(&ms, u, v) {
                let m = &ms[i];
                cols.push(reduced([g[0].clone(), g[1].clone(), g[2].clone(), m[0].clone(), m[1].clone(), m[2].clone()]));
            }
        }
    }
    cols.retain(|w| w.iter().any(|v| !v.is_zero()));
    cols.sort();
    cols.dedup();
    cols
}

/// The corners of the outline round points `ps` (sorted by their `u`, then
/// `v` coordinate, no two alike), by Andrew's monotone chain: indices in
/// order round it, none on a side between two others. All of them when
/// fewer than three; both ends when they lie on one line.
fn outline(ps: &[[BigInt; 3]], u: usize, v: usize) -> Vec<usize> {
    if ps.len() < 3 { return (0..ps.len()).collect() }
    let turn = |o: usize, p: usize, q: usize| (&ps[p][u] - &ps[o][u]) * (&ps[q][v] - &ps[o][v]) - (&ps[p][v] - &ps[o][v]) * (&ps[q][u] - &ps[o][u]);
    let mut h: Vec<usize> = Vec::new();
    for i in 0..ps.len() {
        while h.len() >= 2 && !turn(h[h.len() - 2], h[h.len() - 1], i).is_positive() { h.pop(); }
        h.push(i);
    }
    let lower = h.len() + 1;
    for i in (0..ps.len() - 1).rev() {
        while h.len() >= lower && !turn(h[h.len() - 2], h[h.len() - 1], i).is_positive() { h.pop(); }
        h.push(i);
    }
    h.pop();
    h
}

/// What the contacts must supply: the weight, up, at the centre of mass,
/// less the loads. None when that is nothing.
fn need_of(com: P3, weight: i128, loads: &[Load]) -> Option<[BigInt; 6]> {
    let mut need: [BigInt; 6] = [BigInt::zero(), BigInt::zero(), big(weight), BigInt::zero(), BigInt::zero(), BigInt::zero()];
    for l in loads {
        let w = wrench(l.at, com, l.force.map(big));
        for i in 0..6 { need[i] -= &w[i] }
    }
    if need.iter().all(|v| v.is_zero()) { None } else { Some(need) }
}

/// A wrench scaled down by the common factor of its entries: the same direction.
fn reduced(mut w: [BigInt; 6]) -> [BigInt; 6] {
    let mut d = BigInt::zero();
    for v in &w { d = num_integer_gcd(&d, v) }
    if !d.is_zero() && !d.is_one() { for v in w.iter_mut() { *v = &*v / &d } }
    w
}

/// [`held`], and how much work it was: the numbers worked out, pivots ×
/// tableau size. The same on every machine, so a caller that asks many
/// times in a tick can stop at a set amount.
pub fn held_counted(contacts: &[(Contact, (i64, i64))], com: P3, weight: i128, loads: &[Load]) -> (bool, u32) {
    // What the contacts must supply: the weight, up, at the centre of mass;
    // less the loads.
    let Some(need) = need_of(com, weight, loads) else { return (true, 0) };
    let mut cols: Vec<[BigInt; 6]> = Vec::new();
    for (c, mu) in contacts {
        for g in pyramid(c.normal, *mu) {
            let w = reduced(wrench(c.at, com, g));
            if w.iter().all(|v| v.is_zero()) { continue }
            cols.push(w);
        }
    }
    cols.sort();
    cols.dedup();
    feasible(&cols, &need)
}

fn num_integer_gcd(a: &BigInt, b: &BigInt) -> BigInt {
    let (mut a, mut b) = (a.abs(), b.abs());
    while !b.is_zero() { let r = &a % &b; a = b; b = r }
    a
}

/// Whether some non-negative mix of the columns `cols` sums to `need`:
/// phase one of the simplex, on an integer tableau pivoted fraction-free
/// (each entry its value times the last pivot), by Bland's rule.
/// Also the numbers worked out: pivots × the tableau's size.
fn feasible(cols: &[[BigInt; 6]], need: &[BigInt; 6]) -> (bool, u32) {
    let (m, n) = (6usize, cols.len());
    // Rows: each equation (signed so its right side isn't negative), then
    // the objective. Columns: the contacts' directions, one artificial per
    // row, the right side.
    let width = n + m + 1;
    let mut t: Vec<Vec<BigInt>> = (0..m).map(|i| {
        let flip = need[i].is_negative();
        let mut row: Vec<BigInt> = cols.iter().map(|c| if flip { -&c[i] } else { c[i].clone() }).collect();
        row.extend((0..m).map(|k| if k == i { BigInt::one() } else { BigInt::zero() }));
        row.push(need[i].abs());
        row
    }).collect();
    let obj: Vec<BigInt> = (0..width).map(|j| if (n..n + m).contains(&j) { BigInt::zero() } else { t.iter().map(|r| &r[j]).sum() }).collect();
    t.push(obj);
    let mut basis: Vec<usize> = (n..n + m).collect();
    let mut d = BigInt::one();
    let rhs = width - 1;
    let mut pivots = 0;
    for _ in 0..100_000 {
        let Some(s) = (0..rhs).find(|&j| t[m][j].is_positive()) else { break };
        // The leaving row: least ratio rhs / entry over positive entries;
        // ties to the lowest basic variable.
        let mut r: Option<usize> = None;
        for i in 0..m {
            if !t[i][s].is_positive() { continue }
            r = Some(match r {
                None => i,
                Some(b) => {
                    let (lhs, rhs_) = (&t[i][rhs] * &t[b][s], &t[b][rhs] * &t[i][s]);
                    if lhs < rhs_ || (lhs == rhs_ && basis[i] < basis[b]) { i } else { b }
                }
            });
        }
        let Some(r) = r else { break }; // unbounded: can't be in phase one
        let p = t[r][s].clone();
        let pivot_row = t[r].clone();
        for (i, row) in t.iter_mut().enumerate() {
            if i == r { continue }
            let f = row[s].clone();
            if f.is_zero() {
                if !d.is_one() || !p.is_one() { for v in row.iter_mut() { *v = (&*v * &p) / &d } }
                continue;
            }
            for (j, v) in row.iter_mut().enumerate() { *v = (&*v * &p - &f * &pivot_row[j]) / &d }
        }
        d = p;
        basis[r] = s;
        pivots += 1;
    }
    (t[m][rhs].is_zero(), pivots * (width * (m + 1)) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(cs: &[Contact], mu: (i64, i64), com: P3, weight: i128, loads: &[Load]) -> bool {
        let with: Vec<(Contact, (i64, i64))> = cs.iter().map(|c| (*c, mu)).collect();
        super::held(&with, com, weight, loads)
    }

    const MU: (i64, i64) = (3, 4);
    fn c(at: P3, normal: [i128; 3]) -> Contact { Contact { at, normal } }
    /// Four contacts at the corners of a 10 cm square around (x, y, z),
    /// in the plane across `normal`'s largest axis.
    fn square(at: P3, normal: [i128; 3]) -> Vec<Contact> {
        let k = (0..3).max_by_key(|&k| normal[k].abs()).unwrap();
        let (u, v) = ((k + 1) % 3, (k + 2) % 3);
        [(-1, -1), (1, -1), (1, 1), (-1, 1)].iter().map(|&(a, b)| { let mut p = at; p[u] += a * 50_000; p[v] += b * 50_000; c(p, normal) }).collect()
    }

    #[test]
    fn a_block_on_the_floor_is_held() {
        let floor = square([0, 0, 0], [0, 0, 1]);
        assert!(held(&floor, MU, [0, 0, 50_000], 1_000_000, &[]));
        assert!(held(&floor, (0, 1), [0, 0, 50_000], 1_000_000, &[]), "no friction needed");
    }

    #[test]
    fn a_block_with_its_centre_past_its_support_is_not_held() {
        let floor = square([0, 0, 0], [0, 0, 1]);
        assert!(!held(&floor, MU, [60_000, 0, 50_000], 1_000_000, &[]));
        assert!(held(&floor, MU, [49_000, 0, 50_000], 1_000_000, &[]));
    }

    #[test]
    fn nothing_under_it_holds_nothing() {
        assert!(!held(&[], MU, [0, 0, 0], 1_000_000, &[]));
    }

    /// On a slope of 3 in 4 (tan 0.75), at the edge of μ 0.75: held just
    /// steeper friction, not held just less.
    #[test]
    fn a_block_on_a_slope_holds_within_friction_only() {
        let slope = square([0, 0, 0], [-3, 0, 4]);
        let com = [-30_000, 0, 40_000]; // 5 cm out along the normal
        assert!(held(&slope, (76, 100), com, 1_000_000, &[]), "μ 0.76 > tan");
        assert!(!held(&slope, (74, 100), com, 1_000_000, &[]), "μ 0.74 < tan");
        // 45°: past μ 0.75.
        let steep = square([0, 0, 0], [-1, 0, 1]);
        assert!(!held(&steep, MU, [-35_355, 0, 35_355], 1_000_000, &[]));
        assert!(held(&steep, (101, 100), [-35_355, 0, 35_355], 1_000_000, &[]));
    }

    /// Pushed diagonally on the floor: held to cos 22.5° μ (0.69 for 0.75)
    /// of its weight at least, never past μ.
    #[test]
    fn a_diagonal_push_is_held_to_nearly_mu() {
        let floor = square([0, 0, 0], [0, 0, 1]);
        let push = |f: i128| [Load { at: [0, 0, 1_000], force: [f, f, 0] }]; // |push| = f √2
        assert!(held(&floor, MU, [0, 0, 50_000], 1_000_000, &push(487_000)), "0.689 W");
        assert!(!held(&floor, MU, [0, 0, 50_000], 1_000_000, &push(531_000)), "0.751 W");
    }

    /// Pushed sideways on the floor: held up to μ times its weight.
    #[test]
    fn a_push_is_held_by_friction_up_to_mu_times_the_weight() {
        let floor = square([0, 0, 0], [0, 0, 1]);
        let push = |f: i128| [Load { at: [0, 0, 1_000], force: [f, 0, 0] }];
        assert!(held(&floor, MU, [0, 0, 50_000], 1_000_000, &push(740_000)));
        assert!(!held(&floor, MU, [0, 0, 50_000], 1_000_000, &push(760_000)));
    }

    /// A ladder 2 m long, its foot on the floor and its top against a wall
    /// at x = 0 (pushed +x by it), at angle θ from the floor: with μ the
    /// same at both, held when tan θ ≥ (1 − μ²) / 2μ (0.2917 for 0.75,
    /// 16.3°).
    #[test]
    fn a_ladder_against_a_wall_holds_steep_and_slides_shallow() {
        let ladder = |deg: f64| {
            let (c, s) = (deg.to_radians().cos(), deg.to_radians().sin());
            let (foot_x, top_z) = ((2e6 * c).round() as i64, (2e6 * s).round() as i64);
            let mut cs = Vec::new();
            for y in [-100_000, 100_000] {
                cs.push(c_([foot_x, y, 0], [0, 0, 1]));
                cs.push(c_([0, y, top_z], [1, 0, 0]));
            }
            (cs, [foot_x / 2, 0, top_z / 2])
        };
        fn c_(at: P3, n: [i128; 3]) -> Contact { Contact { at, normal: n } }
        for (deg, want) in [(60.0, true), (20.0, true), (12.0, false), (5.0, false)] {
            let (cs, com) = ladder(deg);
            assert_eq!(held(&cs, MU, com, 1_000_000, &[]), want, "{deg}°");
        }
        // Without friction at all it slides at any angle.
        let (cs, com) = ladder(60.0);
        assert!(!held(&cs, (0, 1), com, 1_000_000, &[]));
    }

    /// Wedged between two walls with nothing under it: held by friction
    /// alone; not without it.
    #[test]
    fn a_block_wedged_between_walls_holds_by_friction_only() {
        let mut cs = square([-50_000, 0, 0], [1, 0, 0]);
        cs.extend(square([50_000, 0, 0], [-1, 0, 0]));
        assert!(held(&cs, MU, [0, 0, 0], 1_000_000, &[]));
        assert!(!held(&cs, (0, 1), [0, 0, 0], 1_000_000, &[]));
    }

    /// The same answer for the same contacts in any order.
    #[test]
    fn order_doesnt_matter() {
        let mut cs = square([0, 0, 0], [0, 0, 1]);
        cs.extend(square([-50_000, 0, 50_000], [1, 0, 0]));
        let com = [40_000, 0, 60_000];
        let a = held(&cs, MU, com, 1_000_000, &[]);
        cs.reverse();
        assert_eq!(held(&cs, MU, com, 1_000_000, &[]), a);
    }

    /// The outline cut gives the answer of every column, on many contacts
    /// sharing few normals (a piece's flat sides), held and not.
    #[test]
    fn the_outline_cut_gives_the_same_answer() {
        let mut x: u64 = 0x91;
        let mut rnd = |n: i64| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((x >> 33) as i64).rem_euclid(n) };
        let normals: [[i128; 3]; 5] = [[0, 0, 10_000_000_000], [-35_182_591, -1_391_794, 9_933_411_322], [7_574_728, 298_089, 9_933_511_033], [10_000_000_000, 0, 0], [0, -7_071_067_812, 7_071_067_812]];
        let (mut yes, mut no) = (0, 0);
        for case in 0..60 {
            let mut cs: Vec<(Contact, (i64, i64))> = Vec::new();
            let kinds = 1 + rnd(4) as usize;
            for _ in 0..(10 + rnd(50)) {
                let n = normals[rnd(kinds as i64) as usize];
                let mu = if rnd(5) == 0 { (0, 1) } else { (3, 4) };
                let at = [rnd(200_000) - 100_000, rnd(40_000) - 20_000, rnd(3) * 400 - rnd(900)];
                cs.push((c(at, n), mu));
                if rnd(3) == 0 { cs.push((c(at, n), mu)) }
            }
            let com = [rnd(260_000) - 130_000, rnd(60_000) - 30_000, 50_000 + rnd(400_000)];
            let loads: Vec<Load> = if case % 4 == 0 { vec![Load { at: [rnd(100_000), 0, 300_000], force: [(rnd(4_000_000) - 2_000_000) as i128, (rnd(2_000_000) - 1_000_000) as i128, -rnd(3_000_000) as i128] }] } else { vec![] };
            let weight = 1_000_000 + rnd(20_000_000) as i128;
            let fast = super::held(&cs, com, weight, &loads);
            assert_eq!(fast, held_counted(&cs, com, weight, &loads).0, "case {case}");
            if fast { yes += 1 } else { no += 1 }
        }
        assert!(yes >= 10 && no >= 10, "{yes} held, {no} not: too few of one to show much");
        // Without friction each contact gives one column, so nothing else
        // makes up for a corner the cut loses: a few contacts, the centre
        // of mass near one of them, on the edge of tipping.
        let (mut yes, mut no) = (0, 0);
        for case in 0..200 {
            let mut cs: Vec<(Contact, (i64, i64))> = Vec::new();
            for _ in 0..(3 + rnd(8)) {
                let n = normals[rnd(3) as usize];
                cs.push((c([rnd(200_000) - 100_000, rnd(200_000) - 100_000, rnd(2_000)], n), (0, 1)));
            }
            let p = cs[rnd(cs.len() as i64) as usize].0.at;
            let com = [p[0] + rnd(20_000) - 10_000, p[1] + rnd(20_000) - 10_000, 100_000];
            let fast = super::held(&cs, com, 5_000_000, &[]);
            assert_eq!(fast, held_counted(&cs, com, 5_000_000, &[]).0, "frictionless case {case}");
            if fast { yes += 1 } else { no += 1 }
        }
        assert!(yes >= 10 && no >= 10, "frictionless: {yes} held, {no} not: too few of one to show much");
    }

}
