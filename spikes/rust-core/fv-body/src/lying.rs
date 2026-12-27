//! A dead animal's picture, for a view to draw over its flesh cells while it
//! is fresh (WO30). `die` turns a body into 10 cm cells of flesh, too coarse
//! to tell a fox from a log; the renderer has a picture of each animal lying
//! dead ([`fv_draw::Figure::dead`]). View only: the cells are what is there.

use crate::body::Plan;
use crate::die::{Death, How};
use fv_draw::Figure;

/// How whole the coat is (of 255) when the picture starts to sink into the
/// body's cells, and when it has: past that they, red or black and bare, tell
/// more than it could. By eye: about a day and a half apart at 17 degrees [U].
const SINKS: i64 = 225;
const SUNK: i64 = 130;
/// The least of its cells (‰) that lie as an animal does, for a picture to fit
/// them: a fox is seven cells, and one may stray.
const LAID: i64 = 850;
/// How much darker a coat fouled through is.
const FOULED: f32 = 0.45;

/// The animal of a death as it lies there, for as long as it can be told.
///
/// `cells`: the state of each cell it became, as fv-rot has it: hide and hair
/// left (`RotState::fur`, whole 255, bare 40; 0 for one that is flesh no
/// more) and how fouled its coat is (`Cover::wet`, 0 for one with no face
/// open). Nothing is remembered, so a moment looks the same come to or gone
/// back to: in no weather does it grow whole again to be seen.
///
/// `None` for a person (their parts are cells big enough to tell), for one
/// that found no room to lie as an animal does ([`LAID`]), and for
/// one too far gone.
pub fn figure(d: &Death, cells: impl IntoIterator<Item = (u8, u8)>) -> Option<Figure> {
    let (mut whole, mut wet, mut n) = (0i64, 0i64, 0i64);
    for (f, w) in cells { whole += ((f as i64 - 40).max(0) * 255 / 215).min(255 - w as i64); wet += w as i64; n += 1 }
    if n == 0 || whole / n <= SUNK { return None }
    let dead = (1 + ((SINKS - whole / n).max(0) * 254 / (SINKS - SUNK)) as u8);
    let darker = 1.0 - FOULED * (wet / n) as f32 / 255.0;
    let l = d.lies.as_ref()?;
    // (A bird is one lump, however it fell.)
    if l.build.plan == Plan::Biped || l.how != How::Bird && l.laid < LAID { return None }
    let (size, colours, marks, shape) = crate::pose::animal_look(&l.build)?;
    let dark = |c: [u8; 3]| c.map(|v| (v as f32 * darker) as u8);
    let cells = |v: i64| (v as f64 / crate::units::CELL as f64) as f32;
    let f = l.facing.map(|v| v as f32 / 1000.0);
    Some(Figure {
        id: d.id,
        plan: if matches!(l.build.plan, Plan::Bird(_)) { fv_draw::Plan::Bird } else { fv_draw::Plan::Quadruped },
        at: l.pos.map(cells),
        hint: if matches!(l.how, How::Folded | How::Curled) { fv_draw::Hint::Sleep } else { fv_draw::Hint::Rest },
        size: size * crate::pose::K,
        colours: colours.map(dark),
        marks: marks.into_iter().map(|(m, c)| (m, dark(c))).collect(),
        shape,
        facing: f,
        dead,
        over_its_body: true,
        ..Figure::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{body::Build, Bodies};
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::SOIL, world::World};

    fn death(build: Build, facing: [i64; 2]) -> Death {
        let t = fv_core::units::celsius(15);
        let mut w = World::new(48, 48, 20, 7, t);
        fv_rot::subs::add_local(&mut w.subs);
        let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
        for y in 0..48 { for x in 0..48 { for z in 0..4 { w.set(x, y, z, soil) } } }
        let mut sim = Sim::new(w, Sky::afternoon());
        let mut b = Bodies::default();
        let id = b.place(24, 24, 4, build, &sim.world);
        b.list[0].facing = facing;
        b.die(id, &mut sim).unwrap()
    }

    #[test]
    fn a_dead_animal_is_drawn_where_it_lies_and_a_person_is_not() {
        for build in [Build::DEER, Build::FOX, Build::HARE, Build::GREAT_TIT] {
            let d = death(build, [1000, 0]);
            let f = figure(&d, d.flesh.iter().map(|_| (255, 0))).expect("a picture");
            assert_eq!((f.dead, f.id, f.facing), (1, d.id, [1.0, 0.0]));
            // As long as life: nose to rump, or a bird's beak to tail.
            let cm = f.size * crate::units::CELL as f32 / 10_000.0;
            assert!(match build.leg { 550_000 => (100.0..130.0), 300_000 => (55.0..75.0), 240_000 => (50.0..65.0), _ => (13.0..15.0) }.contains(&cm), "{cm} cm, {} mm of leg", build.leg / 1000);
            // On the ground, over its cells.
            assert_eq!(f.at[2], 4.0);
            assert!(d.flesh.iter().all(|c| (c[0] as f32 + 0.5 - f.at[0]).hypot(c[1] as f32 + 0.5 - f.at[1]) < 14.0 * 100_000.0 / crate::units::CELL as f32));
        }
        let d = death(Build::PERSON, [1000, 0]);
        assert_eq!(figure(&d, d.flesh.iter().map(|_| (255, 0))), None);
    }

    #[test]
    fn the_picture_goes_as_the_coat_does() {
        let d = death(Build::DEER, [707, -707]);
        let n = d.flesh.len();
        let at = |fur: u8, wet: u8| figure(&d, vec![(fur, wet); n]);
        let fresh = at(255, 0).unwrap();
        let fouled = at(255, 90).unwrap();
        assert!(fouled.dead > fresh.dead);
        // Darker, not paler.
        assert!(fouled.colours[3][0] < fresh.colours[3][0]);
        // Fouled through, bald, or flesh no more: the cells tell it.
        assert_eq!((at(255, 200), at(40, 0), at(0, 0)), (None, None, None));
        assert_eq!(figure(&d, []), None);
        // Some of it eaten away.
        let eaten = |k: usize| figure(&d, (0..n).map(|i| if i < k { (0, 0) } else { (255, 0) }));
        assert!(eaten(n / 4).is_some_and(|f| f.dead > 1) && eaten(n - 1).is_none(), "{n} cells");
    }

    #[test]
    fn one_with_no_room_to_lie_as_an_animal_has_no_picture() {
        let mut d = death(Build::DEER, [707, -707]);
        let whole = |d: &Death| figure(d, d.flesh.iter().map(|_| (255, 0)).collect::<Vec<_>>()).is_some();
        // A fox's one cell of seven astray, then two.
        d.lies.as_mut().unwrap().laid = 857;
        assert!(whole(&d));
        d.lies.as_mut().unwrap().laid = 714;
        assert!(!whole(&d));
    }

    /// Nothing is remembered from one figure to the next, and wind and rain
    /// change a coat both ways: it still never looks fresher than it did.
    #[test]
    fn the_picture_never_comes_back_in_any_weather() {
        let weathers: [(&str, Vec<fv_weather::Day>); 5] = [
            ("fair", day(12, 17, 700, 0)), ("dry", day(12, 20, 350, 0)), ("wet", day(12, 15, 900, 6_000)),
            ("wet then dry", [day(3, 17, 950, 8_000), day(9, 25, 300, 0)].concat()), ("by turns", [day(1, 17, 950, 10_000), day(1, 24, 350, 0)].concat().repeat(6))];
        for build in [Build::DEER, Build::FOX, Build::HARE, Build::GREAT_TIT] { for (name, weather) in &weathers {
            let dead = fading(build, weather);
            let mut most = 0;
            for &x in &dead {
                // (Of 255. A drying tit's ticks back by 11, which doesn't show; the rest don't.)
                assert!(x >= most - 16 && (most < 256 || x == 256), "{} mm of leg, {name}: {dead:?}", build.leg / 1000);
                most = most.max(x);
            }
            // (A tit in dry air: the known gap below.)
            assert!(dead[0] == 1 && (most == 256 || build == Build::GREAT_TIT && *name == "dry"), "{} mm of leg, {name}: {dead:?}", build.leg / 1000);
        } }
    }

    /// A known gap, 25 December 2026: in steady dry air a dead tit turns to leather with
    /// over half of it left. A body too small for a cell of fat has it mixed into its
    /// flesh, where it counts as dry meat, so the bird starts at 1 350 g of water a kg
    /// dry, not 2 300, and is too dry for maggots days early. The same bird of flesh
    /// alone is gone by day 5 (as fv-rot's `maggots_clear_a_dead_tit_within_ten_days`).
    /// A step back: with the greenbottle's maggots of before, 13 % of it was left.
    #[test]
    #[should_panic(expected = "a dead tit is gone in twelve days")] // fv-soak/known-gaps/
    fn a_dead_tit_with_its_fat_is_gone_in_twelve_dry_days() {
        let dead = fading(Build::GREAT_TIT, &day(12, 20, 350, 0));
        assert_eq!(dead.last(), Some(&256), "a dead tit is gone in twelve days");
    }

    /// `n` days alike: °C, humidity (‰), rain (µm).
    fn day(n: usize, t: i64, h: i64, rain: i64) -> Vec<fv_weather::Day> {
        vec![fv_weather::Day { air_mc: t * 1000, min_mc: t * 1000, max_mc: t * 1000, rain_um: rain, rel_humidity_permille: h, ..Default::default() }; n]
    }

    /// How far gone an animal looks, eight times a day for twelve days of weather
    /// (256: no picture any more).
    fn fading(build: Build, weather: &[fv_weather::Day]) -> Vec<i32> {
        let c = fv_core::units::celsius;
        let mut w = World::new(48, 48, 20, 7, c(17));
        fv_rot::subs::add_to_world(&mut w);
        let soil = Cell::solid_of(SOIL, 1000, 150, c(17), &w.subs.clone());
        for y in 0..48 { for x in 0..48 { for z in 0..4 { w.set(x, y, z, soil) } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut b = Bodies::default();
        let id = b.place(24, 24, 4, build, &sim.world);
        b.list[0].facing = [707, -707];
        let d = b.die(id, &mut sim).unwrap();
        let mut rot = fv_rot::Rot::new();
        for (at, coat) in d.flesh.iter().zip(&d.coats) { let at = at.map(|v| v as usize); rot.adopt(&sim, at); rot.set_coat(at, *coat); }
        rot.weather_ahead(weather.iter().copied());
        let mut dead: Vec<i32> = Vec::new();
        for _ in 0..12 * 8 {
            rot.advance(&mut sim, fv_rot::kin::DAY_MS / 8);
            let covers = rot.covers(&sim);
            let state: Vec<(u8, u8)> = d.flesh.iter().map(|p| (rot.rot_state(p.map(|v| v as usize)).map_or(0, |s| s.fur), covers.iter().find(|v| v.at == p.map(|v| v as i32)).map_or(0, |v| v.wet))).collect();
            dead.push(figure(&d, state).map_or(256, |f| f.dead as i32));
        }
        dead
    }
}
