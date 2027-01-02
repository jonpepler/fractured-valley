use fv_wildlife::drivers::Grazer;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let mut s = Sim::new(7, 120, 120);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let mut k = 0u32;
    for (sp, n) in [(ROE_I, 12u32), (HARE_I, 20), (FOX_I, 4), (TIT_I, 20)] {
        for j in 0..n { k += 1; let x = (k as i64 * 7919 % w as i64) as i32; let y = (k as i64 * 104_729 % h as i64) as i32; s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y); }
    }
    s.close_books();
    let mut b = Grazer;
    for d in 0..(3 * 365) {
        for _ in 0..DAY { s.step(&mut b); }
        if d % 30 == 0 {
            let mut line = format!("day {d}:");
            for sp in 0..fv_wildlife::species::N as u8 {
                let v: Vec<_> = s.animals.iter().filter(|a| a.sp == sp).collect();
                let c = if v.is_empty() { 0 } else { v.iter().map(|a| a.condition()).sum::<i64>() / v.len() as i64 };
                let p = v.iter().filter(|a| a.preg_n > 0).count();
                line += &format!(" {}:{} c{} p{}", ALL[sp as usize].name, v.len(), c, p);
            }
            println!("{line}; births {:?} deaths {:?}", s.stats.births, s.stats.deaths);
        }
    }
}
