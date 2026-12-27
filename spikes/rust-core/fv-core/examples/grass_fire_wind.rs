//! How fast a line of fire runs through dry grass in wind: a lawn 12.8 m
//! long and WIDE cells across, 200 g/m² by default, 10 cm tall and at
//! 8 % moisture, lit along its windward end.
//!
//! cargo run --release -p fv-core --example grass_fire_wind -- [WIND mm/s] [WIDE cells] [FILL ‰ of 500 g/m²]
//!
//! Prints how fast the front runs along the middle and at the quarters
//! across, m/min. To judge it by, at 1, 2 and 4 m/s here:
//!
//! - measured, 14–20, 28–40 and 56–78: Cheney, Gould & Catchpole 1993, Int. J.
//!   Wildland Fire 3:31–44, figure 8, cut grass, fires lit along 34–75 m. One
//!   treatment was nearly this bed (11 cm, 225 g/m², 7.6 %). Their wind is at
//!   2 m; this box blows one speed at every height, so it is what the flame
//!   feels: 1.2 to 1.7 times slower, over 10 cm grass, for flames 2 to 0.5 m
//!   tall [U]. They had 1.9 m/s and more, so the first is outside their data;
//! - Rothermel 1972, for this bed: 2.4, 8.3 and 33;
//! - ours on 27 December 2026, down the middle, 4.8 m wide: 28.5, 48.7 and 87.0
//!   (25.1, 44.5 and 71.2 before blades had their real surface; then, 1.6 m wide:
//!   18 and 30 at the first two).
#[path = "../tests/grass_fire_speed.rs"]
mod grass_fire_speed;
use grass_fire_speed::{fronts, speed};

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|v| v.parse().expect("a whole number")).collect();
    let arg = |k: usize, d: i64| a.get(k).copied().unwrap_or(d);
    let (wind, ny, fill) = (arg(0, 2_000), arg(1, 48) as usize, arg(2, 400));
    let (s, rows, at) = fronts(wind, ny, fill);
    println!("wind {wind} mm/s, {:.1} m wide, {} g/m²", ny as f64 / 10.0, fill / 2);
    for (r, &y) in rows.iter().enumerate() {
        let v = &at[r];
        let speed = |p, q| speed(v, p, q);
        println!("  {:.1} m across: {:.1} m/min from 2 to 11.5 m ({:.1} in the first half, {:.1} in the second)", y as f64 / 10.0, speed(20, 115), speed(20, 67), speed(67, 115));
    }
    println!("  books: energy gap {}, mass gap {}", s.energy_gap(), s.mass_gap());
}
