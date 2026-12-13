//! The 26.2 km level nested under the 105 km level (WO18).
use planet::*;

/// A small world (16 partitions) at 26.2 km, started from 105 km.
fn nested() -> (Planet, Planet) {
    let mut c = Planet::new(Params::sized(7, 16));
    for _ in 0..10 * c.tpd() { c.step() }
    let f = c.refine(4, 40);
    (c, f)
}

/// Refinement is the ratio split: every child holds its parent's air per m²,
/// so the coarse aggregate of a fresh fine level is 16 × the parent's air,
/// and child faces on a parent face carry the parent's velocity.
#[test]
fn refine_splits_the_parent() {
    let (c, f) = nested();
    let a = f.coarse();
    assert_eq!(a.n, 16);
    for k in 0..16 * 16 {
        assert_eq!(a.s.m1[k], 16 * c.s.m1[k]);
        assert_eq!(a.s.h2[k], 16 * c.s.h2[k]);
        assert_eq!(a.s.q[k], 16 * c.s.q[k]);
        assert_eq!(a.s.u1[k], c.s.u1[k]);
        assert_eq!(a.s.v2[k], c.s.v2[k]);
    }
    assert_eq!(f.s.tick * 40, c.s.tick * DT);
    assert_eq!(f.first_impossible(), None);
    // inside a parent, faces are interpolated between its west and east
    // (south and north) faces; surface temperature carries over
    let (nf, n) = (f.f.n, c.f.n);
    for pc in [0usize, 37, 200] {
        let (pi, pj) = (pc % n, pc / n);
        let (pe, pn) = (pj * n + (pi + 1) % n, ((pj + 1) % n) * n + pi);
        let child = |fi: usize, fj: usize| (pj * 4 + fj) * nf + pi * 4 + fi;
        assert_eq!(f.s.u1[child(2, 1)], (c.s.u1[pc] * 2 + c.s.u1[pe] * 2) / 4);
        assert_eq!(f.s.v2[child(1, 3)], (c.s.v2[pc] + c.s.v2[pn] * 3) / 4);
        let tp = surface_t(c.s.hs[pc], c.f.land[pc]);
        let k = child(3, 2);
        assert!((surface_t(f.s.hs[k], f.f.land[k]) - tp).abs() <= 1, "surface temperature");
    }
}

/// The 105 km aggregate's books are the 26.2 km books: same totals, and the
/// fine level's books are exact every tick from the refinement on, with only
/// sunlight in and infrared out open.
#[test]
fn coarse_books_are_the_fine_books() {
    let (_, mut f) = nested();
    let (e0, w0, a0) = (f.energy(), f.water(), f.air());
    for _ in 0..f.tpd() {
        f.step();
        assert_eq!(f.energy() - e0, f.sun_total - f.olr_total, "energy gap at tick {}", f.s.tick);
        assert_eq!(f.water(), w0);
        assert_eq!(f.air(), a0);
        assert_eq!(f.first_impossible(), None);
    }
    let a = f.coarse();
    let sum = |v: &Vec<i64>| v.iter().map(|&x| x as i128).sum::<i128>();
    assert_eq!(sum(&a.s.m1) + sum(&a.s.m2), f.air());
    assert_eq!(sum(&a.s.q) + sum(&a.s.soil) + sum(&a.s.sea) + sum(&a.s.river), f.water());
    let heat = |s: &State| sum(&s.hs) + sum(&s.h1) + sum(&s.h2) + LAT as i128 * sum(&s.q);
    assert_eq!(heat(&a.s), heat(&f.s));
}
