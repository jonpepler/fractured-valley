//! The cell's size, for lengths written in the scene's code (the 5 cm sweep,
//! 25 Dec). Every factor here is exact at 10 cm (`S` = 1, `K` = 1.0,
//! `M2C` = 10.0, `CELL_M` and `FACE_M2` the same doubles as 0.1 and 0.01),
//! so a 10 cm run is bit-identical to one written in plain numbers.
use fv_core::substance::{CELL_MM, FACE_MM2};

/// Cells per 10 cm, integer: 1 at 10 cm, 2 at 5 cm.
pub const S: usize = (100 / CELL_MM) as usize;
/// Cells per 10 cm, as a float factor.
pub const K: f32 = 100.0 / CELL_MM as f32;
/// Cells per metre.
pub const M2C: f32 = 1000.0 / CELL_MM as f32;
/// Cells per metre, f64.
pub const M2C64: f64 = 1000.0 / CELL_MM as f64;
/// A cell's edge, metres.
pub const CELL_M: f64 = CELL_MM as f64 / 1000.0;
/// A cell's face, m².
pub const FACE_M2: f64 = FACE_MM2 as f64 / 1e6;
/// Centimetres per cell.
pub const C2CM: f32 = CELL_MM as f32 / 10.0;

/// A length in millimetres as whole cells (rounded down).
pub const fn mm(v: i64) -> usize { (v / CELL_MM) as usize }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn at_10_cm_every_factor_is_the_plain_number() {
        if CELL_MM != 100 { return }
        assert_eq!((S, K, M2C, M2C64, C2CM), (1, 1.0, 10.0, 10.0, 10.0));
        assert_eq!(CELL_M.to_bits(), 0.1f64.to_bits());
        assert_eq!(FACE_M2.to_bits(), 0.01f64.to_bits());
        assert_eq!(mm(2500), 25);
    }
}
