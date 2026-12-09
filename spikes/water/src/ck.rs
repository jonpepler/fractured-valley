//! Checkpoints: write a model's whole state to bytes and read it back in
//! place, so a long run can resume after its machine restarts and go on bit
//! for bit as if it had never stopped.
//!
//! [`Ck::put`] appends a value; [`Ck::take`] overwrites a value from the
//! front of a byte slice. A run resumes by building its model exactly as at
//! the start, then taking every field back. Reading in place lets a type
//! with private fields list them in its own module ([`ck_fields!`]), and
//! needs no constructor: [`Ck::fresh`] is only called when the stream holds
//! more elements than the value being overwritten (a `Vec` that grew, an
//! `Option` that became `Some`), and panics for types that can't be made
//! from nothing.
//!
//! Integers are little-endian; `f64` goes by its bits; lengths and `Option`
//! tags are `u64`. A checkpoint is a dump of memory, not an archive format:
//! it is read back by the same build that wrote it.

use std::cell::Cell;

pub trait Ck {
    fn put(&self, w: &mut Vec<u8>);
    fn take(&mut self, r: &mut &[u8]);
    fn fresh() -> Self where Self: Sized { panic!("checkpoint: {} can't be made from nothing", std::any::type_name::<Self>()) }
}

fn bytes<'a>(r: &mut &'a [u8], n: usize) -> &'a [u8] {
    assert!(r.len() >= n, "checkpoint: ran out of bytes");
    let (a, b) = r.split_at(n);
    *r = b;
    a
}

macro_rules! ck_int {
    ($($t:ty),*) => {$(
        impl Ck for $t {
            fn put(&self, w: &mut Vec<u8>) { w.extend_from_slice(&self.to_le_bytes()) }
            fn take(&mut self, r: &mut &[u8]) { *self = <$t>::from_le_bytes(bytes(r, std::mem::size_of::<$t>()).try_into().unwrap()) }
            fn fresh() -> Self { 0 }
        }
    )*};
}
ck_int!(u8, u32, u64, u128, i32, i64, i128);

impl Ck for usize {
    fn put(&self, w: &mut Vec<u8>) { (*self as u64).put(w) }
    fn take(&mut self, r: &mut &[u8]) { let mut v = 0u64; v.take(r); *self = v as usize }
    fn fresh() -> Self { 0 }
}

impl Ck for bool {
    fn put(&self, w: &mut Vec<u8>) { (*self as u8).put(w) }
    fn take(&mut self, r: &mut &[u8]) { let mut v = 0u8; v.take(r); assert!(v < 2, "checkpoint: bad bool"); *self = v == 1 }
    fn fresh() -> Self { false }
}

impl Ck for f64 {
    fn put(&self, w: &mut Vec<u8>) { self.to_bits().put(w) }
    fn take(&mut self, r: &mut &[u8]) { let mut v = 0u64; v.take(r); *self = f64::from_bits(v) }
    fn fresh() -> Self { 0.0 }
}

impl<T: Ck + Copy> Ck for Cell<T> {
    fn put(&self, w: &mut Vec<u8>) { self.get().put(w) }
    fn take(&mut self, r: &mut &[u8]) { let mut v = self.get(); v.take(r); self.set(v) }
}

impl<T: Ck> Ck for Vec<T> {
    fn put(&self, w: &mut Vec<u8>) {
        self.len().put(w);
        for x in self { x.put(w) }
    }
    fn take(&mut self, r: &mut &[u8]) {
        let mut n = 0usize;
        n.take(r);
        self.truncate(n);
        for x in self.iter_mut() { x.take(r) }
        while self.len() < n {
            let mut x = T::fresh();
            x.take(r);
            self.push(x);
        }
    }
    fn fresh() -> Self { Vec::new() }
}

impl<T: Ck> Ck for Option<T> {
    fn put(&self, w: &mut Vec<u8>) {
        match self {
            None => 0u64.put(w),
            Some(x) => { 1u64.put(w); x.put(w) }
        }
    }
    fn take(&mut self, r: &mut &[u8]) {
        let mut tag = 0u64;
        tag.take(r);
        match (tag, self.as_mut()) {
            (0, _) => *self = None,
            (1, Some(x)) => x.take(r),
            (1, None) => { let mut x = T::fresh(); x.take(r); *self = Some(x) }
            _ => panic!("checkpoint: bad Option tag"),
        }
    }
    fn fresh() -> Self { None }
}

impl<T: Ck> Ck for Box<T> {
    fn put(&self, w: &mut Vec<u8>) { (**self).put(w) }
    fn take(&mut self, r: &mut &[u8]) { (**self).take(r) }
    fn fresh() -> Self { Box::new(T::fresh()) }
}

impl<T: Ck, const N: usize> Ck for [T; N] {
    fn put(&self, w: &mut Vec<u8>) { for x in self { x.put(w) } }
    fn take(&mut self, r: &mut &[u8]) { for x in self.iter_mut() { x.take(r) } }
    fn fresh() -> Self { std::array::from_fn(|_| T::fresh()) }
}

macro_rules! ck_tuple {
    ($($n:tt $t:ident),*) => {
        impl<$($t: Ck),*> Ck for ($($t,)*) {
            fn put(&self, w: &mut Vec<u8>) { $(self.$n.put(w);)* }
            fn take(&mut self, r: &mut &[u8]) { $(self.$n.take(r);)* }
            fn fresh() -> Self { ($($t::fresh(),)*) }
        }
    };
}
ck_tuple!(0 A, 1 B);
ck_tuple!(0 A, 1 B, 2 C);

/// `impl Ck` for a struct by listing its fields, in the struct's own module
/// so private fields can be named. Every field must be listed: the round
/// trip tests and the bit-for-bit resume check catch one left out.
#[macro_export]
macro_rules! ck_fields {
    ($t:ty { $($f:ident),* $(,)? }) => {
        impl $crate::ck::Ck for $t {
            fn put(&self, w: &mut Vec<u8>) {
                // Names every field: a field left out of the list won't compile.
                let Self { $($f: _),* } = self;
                $($crate::ck::Ck::put(&self.$f, w);)*
            }
            fn take(&mut self, r: &mut &[u8]) { $($crate::ck::Ck::take(&mut self.$f, r);)* }
        }
    };
}

// Types whose fields are all public.
ck_fields!(crate::Curve { z, p, w });
ck_fields!(crate::Open { x0, x1, y0, y1 });
ck_fields!(crate::Books { rain, inflow, outflow });
ck_fields!(crate::Stats { steps, cell_steps, limited, negative });
ck_fields!(crate::air3d::Books { m_in, m_out, e_in, e_out, q_in, q_out, work });
ck_fields!(crate::air3d::Bound { u, v, th, q });
ck_fields!(crate::press3d::SolveStats { iters, worst, converged });
ck_fields!(crate::soil::SoilType { depth, theta_s, theta_fc, theta_r, ks, psi });
ck_fields!(crate::soil::SoilBooks { infiltrated, percolated, seeped, evaporated });
ck_fields!(crate::soil::Soil { ty, w, g, base, aq_porosity, aq_k, ground, books });
ck_fields!(crate::ice::HeatBooks { from_air, precip_e, precip_m });
ck_fields!(crate::shower::SurfBooks { sensible, evap_open, evap_soil, evap_e_air, evap_e_ground, landed_m, landed_e, landed_snow_m, edge_e });
ck_fields!(crate::ground3d::GroundBooks { rad_in, sensible, evap_m, evap_e, dew_m, to_deep, sub_out, sub_in, melt_m });
ck_fields!(crate::ground3d::Ground { c_slab, tau_ms, t_deep, eg, ch_ppm, z0_mm, sun_mw, albedo, books, ts, rn, flux, ns });
ck_fields!(crate::moist3d::MoistBooks { to_ground_m, to_ground_e, from_surface_e, from_surface_m, condensed, cloud_evap, auto, accr, rain_evap });
ck_fields!(crate::trig3d::TrigBooks { heat, vapour });
ck_fields!(crate::conv3d::ConvBooks { lifted, rain, dry, moist });
ck_fields!(crate::conv3d::Plume { base, top, flux });

impl Ck for crate::press3d::Solver {
    fn put(&self, w: &mut Vec<u8>) {
        use crate::press3d::Solver::*;
        match self {
            Sor { omega_q16 } => { 0u8.put(w); omega_q16.put(w) }
            LineSor { omega_q16 } => { 1u8.put(w); omega_q16.put(w) }
            Mg { pre, post } => { 2u8.put(w); pre.put(w); post.put(w) }
            Pcg => 3u8.put(w),
        }
    }
    fn take(&mut self, r: &mut &[u8]) {
        use crate::press3d::Solver::*;
        let mut tag = 0u8;
        tag.take(r);
        *self = match tag {
            0 => { let mut o = 0i64; o.take(r); Sor { omega_q16: o } }
            1 => { let mut o = 0i64; o.take(r); LineSor { omega_q16: o } }
            2 => { let (mut a, mut b) = (0u32, 0u32); a.take(r); b.take(r); Mg { pre: a, post: b } }
            3 => Pcg,
            _ => panic!("checkpoint: bad Solver tag"),
        }
    }
}

impl Ck for crate::air3d::Limiter {
    fn put(&self, w: &mut Vec<u8>) { (matches!(self, crate::air3d::Limiter::Superbee) as u8).put(w) }
    fn take(&mut self, r: &mut &[u8]) {
        let mut tag = 0u8;
        tag.take(r);
        *self = match tag { 0 => crate::air3d::Limiter::Mc, 1 => crate::air3d::Limiter::Superbee, _ => panic!("checkpoint: bad Limiter tag") }
    }
}

impl Ck for crate::Grid {
    fn put(&self, w: &mut Vec<u8>) { self.save(w) }
    fn take(&mut self, r: &mut &[u8]) { self.load(r) }
}
