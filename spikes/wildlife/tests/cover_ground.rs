//! Foxes that get voles from the ground they walk over (`sim::Switches::cover`, the trial `coverground`; off in the game).
use fv_wildlife::{body::{Food, Intent}, brain::MindBrain, cover::Cover, sim::{Brain, Sim}, species::*, units::*, world::Habitat};

/// A valley of rough grass with `voles` mg a tile and one fox in the middle, midday past.
fn field(voles: i64, cover: Option<Cover>) -> Sim {
    let mut s = Sim::new(3, 60, 60);
    for t in &mut s.valley.tiles { t.hab = Habitat::Open; t.voles = voles; t.insects = 0; t.rabbits = 0; t.worms = 0; t.veg[5] = 0; }
    let c = s.valley.width_cm() / 2;
    s.place(FOX_I, true, 700, c, c);
    s.sw.cover = cover;
    s.close_books();
    s
}
/// A fox told where to go: `to` by tick.
struct Told<F: FnMut(u32) -> (i32, i32)>(F, u32);
impl<F: FnMut(u32) -> (i32, i32)> Brain for Told<F> {
    fn decide(&mut self, _: &Sim, _: usize) -> Intent { self.1 += 1; let (x, y) = (self.0)(self.1 - 1); Intent::Forage { x, y, food: Food::Voles } }
}
/// What it catches in `ticks`, mg.
fn catch(s: &mut Sim, ticks: u32, to: impl FnMut(u32) -> (i32, i32)) -> i64 {
    let (mut b, before) = (Told(to, 0), s.diag.eaten[FOX_I as usize][2]);
    for _ in 0..ticks { s.animals[0].gut = Mass::ZERO; s.step(&mut b); s.close_books(); }
    s.diag.eaten[FOX_I as usize][2] - before
}
const C: fn(u8) -> Option<Cover> = |pc| Cover::new(10, pc, false, false);

#[test]
fn standing_brings_no_voles_and_walking_does() {
    let mut s = field(9_600, C(23));
    let (x, y) = (s.animals[0].x, s.animals[0].y);
    assert_eq!(catch(&mut s, 40, |_| (x, y)), 0);
    let mut s = field(9_600, C(23));
    let got = catch(&mut s, 20, |_| (x + 20_000, y));
    // 100 m by 1 m of ground with 1.5 g a m², 23 % caught: 3.5 g, less for the time catches take and the ground a leg covers twice in a tile.
    println!("{got} mg in 100 m or so");
    assert!((2_400..=4_200).contains(&got), "{got}");
}

#[test]
fn ground_walked_again_soon_brings_less() {
    let mut s = field(9_600, C(23));
    let (x, y) = (s.animals[0].x, s.animals[0].y);
    let there = |t: u32| if t / 5 % 2 == 0 { (x + 3_000, y) } else { (x, y) };
    let (first, _, later) = (catch(&mut s, 20, there), catch(&mut s, 60, there), catch(&mut s, 20, there));
    println!("{first} mg, then {later}");
    assert!(later * 3 < first, "{first} then {later}");
}

/// Metres a day a fox walks over `voles` mg a tile, days 5 to 8 (it fills up first), a vixen and a dog fox; the books must close.
fn walks(voles: i64) -> i64 {
    let mut cm = 0i64;
    for female in [true, false] {
        let mut s = field(voles, C(60));
        s.animals[0].female = female;
        let mut b = MindBrain::new().trial("coverground");
        b.adopt(&s);
        for t in 0..8 * DAY {
            s.step(&mut b);
            // (The field is kept as it is, so what differs is only how many voles there are.)
            if t % DAY == 0 { for t in &mut s.valley.tiles { t.voles = voles; } s.close_books(); }
            if t >= 4 * DAY { cm += s.animals.first().map_or(0, |a| a.moved as i64); }
        }
        assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
    }
    cm / 100 / 8
}
#[test]
fn a_fox_walks_further_where_voles_are_fewer() {
    let (many, few) = (walks(9_600), walks(4_800));
    println!("{many} m a day over 200 voles a hectare, {few} m over 100");
    assert!(few * 2 > many * 3, "{many} m, {few} m");
}

/// A catch counts as one more death only when set so.
#[test]
fn extra_deaths_are_the_setting_s_to_say() {
    for extra in [false, true] {
        let mut s = field(9_600, Cover::new(10, 23, extra, false));
        let (x, y) = (s.animals[0].x, s.animals[0].y);
        let got = catch(&mut s, 20, |_| (x + 20_000, y));
        assert_eq!(s.valley.tiles.iter().map(|t| t.vole_taken).sum::<i64>(), if extra { 0 } else { got });
        // (Rabbits likewise.)
        for t in &mut s.valley.tiles { t.rabbits = 33_600; }
        s.close_books();
        catch(&mut s, 3_000, |t| if t / 30 % 2 == 0 { (x + 15_000, y) } else { (x, y) });
        assert!(s.diag.eaten[FOX_I as usize][9] > 0);
        assert_eq!(s.valley.tiles.iter().any(|t| t.rabbit_taken > 0), !extra);
    }
}

/// A fox after rabbits takes the voles it passes, and the other way round: the same walk brings the same, whichever it set out for.
#[test]
fn one_walk_finds_voles_and_rabbits_alike() {
    let run = |food: Food| {
        let mut s = field(9_600, C(23));
        for t in &mut s.valley.tiles { t.rabbits = 33_600; }
        s.close_books();
        let (x, y) = (s.animals[0].x, s.animals[0].y);
        struct B(Food, i32, i32, u32);
        impl Brain for B { fn decide(&mut self, _: &Sim, _: usize) -> Intent { self.3 += 1; Intent::Forage { x: if self.3 / 30 % 2 == 0 { self.1 + 15_000 } else { self.1 }, y: self.2, food: self.0 } } }
        let mut b = B(food, x, y, 0);
        for _ in 0..DAY { s.animals[0].gut = Mass::ZERO; s.step(&mut b); s.close_books(); }
        let e = s.diag.eaten[FOX_I as usize];
        (e[2], e[9])
    };
    let (v, r) = (run(Food::Voles), run(Food::Rabbits));
    println!("after voles {v:?}, after rabbits {r:?} (mg of voles, of rabbits)");
    assert_eq!(v, r);
    assert!(v.0 > 0 && v.1 > 0);
}

/// Rabbits, the same: none for standing, kills by the metre walked, at the pace of the hunt as many as standing brought before.
#[test]
fn rabbits_too_come_from_walking() {
    let kills = |cover: Option<Cover>, walks: bool| {
        let mut s = field(0, cover);
        let (x, y) = (s.animals[0].x, s.animals[0].y);
        struct B(bool, i32, i32, u32);
        impl Brain for B { fn decide(&mut self, _: &Sim, _: usize) -> Intent { self.3 += 1; Intent::Forage { x: if self.0 && self.3 / 20 % 2 == 0 { self.1 + 20_000 } else { self.1 }, y: self.2, food: Food::Rabbits } } }
        let mut b = B(walks, x, y, 0);
        let before = s.diag.eaten[FOX_I as usize][9] + s.diag.cached[FOX_I as usize][9];
        for _ in 0..5 * DAY {
            for t in &mut s.valley.tiles { t.rabbits = 2 * fv_wildlife::world::RABBIT_K_EDGE; }
            s.animals[0].gut = Mass::ZERO; s.valley.caches.clear(); s.close_books();
            s.step(&mut b);
        }
        (s.diag.eaten[FOX_I as usize][9] + s.diag.cached[FOX_I as usize][9] - before) / fv_wildlife::world::RABBIT_MG
    };
    let (old, walked, stood) = (kills(None, false), kills(C(23), true), kills(C(23), false));
    println!("rabbits in five days: {old} standing as the game has it, {walked} walking, {stood} standing");
    assert_eq!(stood, 0);
    assert!((old * 8 / 10..=old * 12 / 10).contains(&walked), "{old}, {walked}");
}
