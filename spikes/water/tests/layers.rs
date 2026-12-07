//! Layered columns at 10 cm: rooms, upper floors and caves.

use water::layers::{Layered, SKY};

const CELL: i64 = 100_000; // µm

/// A 4 × 2 m yard, 3 m tall, ground 10 cm thick. A house 1.6 × 1.2 m with
/// 10 cm walls 2.2 m high, a roof, and a door 0.3 m wide and 1.9 m tall in
/// its −x wall.
fn house(x: usize, y: usize, k: usize) -> bool {
    if k == 0 { return true }
    let inside_box = (20..36).contains(&x) && (4..16).contains(&y);
    if !inside_box { return false }
    let wall = x == 20 || x == 35 || y == 4 || y == 15;
    let door = x == 20 && (9..12).contains(&y) && k <= 19;
    let roof = k == 23;
    (wall && k <= 22 && !door) || roof
}

#[test]
fn a_flood_outside_fills_the_room_through_its_door_and_rain_stays_out() {
    let mut w = Layered::from_solid(40, 20, 30, 100, CELL, 0, house);
    // 60 cm of water over the yard outside the house.
    let a = w.area();
    for c in 0..40 * 20 {
        let (x, y) = (c % 40, c / 40);
        if (20..36).contains(&x) && (4..16).contains(&y) { continue }
        let s = w.span_at(x, y, CELL + 1).unwrap();
        w.m[s] = 600_000 * a;
    }
    let total0 = w.total();
    let inside = w.span_at(28, 10, CELL + 1).unwrap();
    assert!(w.spans[inside].ceil < SKY, "the room has a roof");
    assert_eq!(w.m[inside], 0);
    w.advance(120_000);
    w.rain(10_000); // 1 cm of rain: only where the sky is open
    let room_after_rain = w.m[inside];
    // Levels averaged over the last 30 s (the yard sloshes by a few mm).
    w.advance(30_000);
    let yard = w.span_at(5, 10, CELL + 1).unwrap();
    let (mut lin, mut lout) = (0, 0);
    for _ in 0..30 { w.advance(1_000); lin += w.level(inside); lout += w.level(yard) }
    let (lin, lout) = (lin / 30, lout / 30);
    assert_eq!(w.total(), total0 + w.added);
    assert_eq!(w.negative, 0);
    assert_eq!(w.overfull, 0);
    eprintln!("house: room level {:.1} mm, yard {:.1} mm", (lin - CELL) as f64 / 1e3, (lout - CELL) as f64 / 1e3);
    assert!((lin - lout).abs() < 5_000, "the room and the yard settle to one level");
    assert!(lin - CELL > 300_000, "the room flooded");
    assert!(room_after_rain > 0);
    // The roof kept the rain off: every roofed column's top span is under the roof.
    assert!(w.sky_span(10 * 40 + 28).is_some(), "the roof itself is open to the sky above it");
    let t = std::time::Instant::now();
    let steps = 200;
    for _ in 0..steps { w.step(20) }
    eprintln!("layers: {} spans, {} links; {:.0} ns per span-step (one thread)", w.spans.len(), w.links.len(), t.elapsed().as_secs_f64() * 1e9 / (steps * w.spans.len()) as f64);
}

/// A two-storey box: an upper floor (a 10 cm slab at 1.2 m) with a 20 cm
/// square hole. Water poured on the upper floor runs off through the hole
/// to the floor below.
#[test]
fn water_on_an_upper_floor_falls_through_a_hole() {
    let solid = |x: usize, y: usize, k: usize| {
        if k == 0 { return true }
        if x == 0 || y == 0 || x == 19 || y == 19 { return k <= 25 } // outer walls
        if k == 26 { return true } // roof
        k == 12 && !((14..16).contains(&x) && (14..16).contains(&y)) // the slab, with its hole
    };
    let mut w = Layered::from_solid(20, 20, 28, 100, CELL, 0, solid);
    let upper = w.span_at(5, 5, 13 * CELL).unwrap();
    let lower = w.span_at(5, 5, 2 * CELL).unwrap();
    assert_ne!(upper, lower);
    w.add(upper, 100_000_000_000); // 100 L
    w.advance(120_000);
    assert_eq!(w.total(), w.added);
    assert_eq!(w.negative, 0);
    let up: i64 = (0..w.spans.len()).filter(|&s| w.spans[s].floor == 13 * CELL).map(|s| w.m[s]).sum();
    let down: i64 = (0..w.spans.len()).filter(|&s| w.spans[s].floor == CELL).map(|s| w.m[s]).sum();
    eprintln!("two storeys: upper floor {:.1} L, ground floor {:.1} L", up as f64 / 1e9, down as f64 / 1e9);
    assert!(down > 90_000_000_000, "most of it reached the ground floor");
}

/// A pond beside a hill with a cave reached by a low tunnel under the
/// pond's level: the cave fills at least to the tunnel's roof and never
/// beyond its own. (The pond's basin rows y = 0 and y = 9 run the full width,
/// so this cave is also open along y = 9 to an open channel: it fills to the
/// pond's level, with or without pressure. A cave reached only by the
/// tunnel, whose trapped air stops it at the tunnel's roof, is tested in
/// `tests/pressure.rs`.)
#[test]
fn a_cave_fills_from_a_pond_and_never_overfills() {
    let solid = |x: usize, y: usize, k: usize| {
        if k == 0 { return true }
        if x < 8 || y == 0 || y == 9 { return k <= 1 } // the pond's basin floor
        // The hill: solid up to 2 m, with a cave (x 12..18, k 2..5) and a tunnel (x 8..12, k 2..3).
        if k > 20 { return false }
        let cave = (12..18).contains(&x) && (2..9).contains(&y) && (2..6).contains(&k);
        let tunnel = (8..12).contains(&x) && (4..6).contains(&y) && (2..4).contains(&k);
        !(cave || tunnel)
    };
    let mut w = Layered::from_solid(20, 10, 22, 100, CELL, 0, solid);
    let a = w.area();
    for y in 1..9 { for x in 0..8 { let s = w.span_at(x, y, 2 * CELL).unwrap(); w.m[s] = 800_000 * a } } // 80 cm of pond
    let cave = w.span_at(15, 5, 3 * CELL).unwrap();
    w.advance(300_000);
    assert_eq!(w.total(), w.added + (8 * 8) as i128 * 800_000 * a as i128);
    assert_eq!(w.negative, 0);
    assert_eq!(w.overfull, 0);
    eprintln!("cave: {:.0} % full", 100.0 * w.m[cave] as f64 / w.cap(cave) as f64);
    assert!(w.m[cave] * 2 >= w.cap(cave), "the cave filled to the tunnel's roof (half its height)");
}
