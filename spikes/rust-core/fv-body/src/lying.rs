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
/// open). `before`: the last figure's `dead`, 0 at first; it never grows
/// whole again (a dry spell can make the average tick up).
///
/// `None` for a person (their parts are cells big enough to tell), for one
/// that found no room to lie as an animal does ([`LAID`]), and for
/// one too far gone.
pub fn figure(d: &Death, cells: impl IntoIterator<Item = (u8, u8)>, before: u8) -> Option<Figure> {
    let (mut whole, mut wet, mut n) = (0i64, 0i64, 0i64);
    for (f, w) in cells { whole += ((f as i64 - 40).max(0) * 255 / 215).min(255 - w as i64); wet += w as i64; n += 1 }
    if n == 0 || whole / n <= SUNK { return None }
    let dead = (1 + ((SINKS - whole / n).max(0) * 254 / (SINKS - SUNK)) as u8).max(before);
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
        size,
        colours: colours.map(dark),
        marks: marks.into_iter().map(|(m, c)| (m, dark(c))).collect(),
        shape,
        facing: f,
        dead,
        phase: fv_draw::OVER_ITS_BODY,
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
            let f = figure(&d, d.flesh.iter().map(|_| (255, 0)), 0).expect("a picture");
            assert_eq!((f.dead, f.id, f.facing), (1, d.id, [1.0, 0.0]));
            // On the ground, over its cells.
            assert_eq!(f.at[2], 4.0);
            assert!(d.flesh.iter().all(|c| (c[0] as f32 + 0.5 - f.at[0]).hypot(c[1] as f32 + 0.5 - f.at[1]) < 14.0));
        }
        let d = death(Build::PERSON, [1000, 0]);
        assert_eq!(figure(&d, d.flesh.iter().map(|_| (255, 0)), 0), None);
    }

    #[test]
    fn the_picture_goes_as_the_coat_does_and_never_comes_back() {
        let d = death(Build::DEER, [707, -707]);
        let n = d.flesh.len();
        let at = |fur: u8, wet: u8, before: u8| figure(&d, vec![(fur, wet); n], before);
        let fresh = at(255, 0, 0).unwrap();
        let fouled = at(255, 90, 0).unwrap();
        assert!(fouled.dead > fresh.dead);
        // Darker, not paler.
        assert!(fouled.colours[3][0] < fresh.colours[3][0]);
        assert_eq!(at(255, 0, fouled.dead).unwrap().dead, fouled.dead);
        // Fouled through, bald, or flesh no more: the cells tell it.
        assert_eq!((at(255, 200, 0), at(40, 0, 0), at(0, 0, 0)), (None, None, None));
        assert_eq!(figure(&d, [], 0), None);
        // Some of it eaten away.
        let eaten = |k: usize| figure(&d, (0..n).map(|i| if i < k { (0, 0) } else { (255, 0) }), 0);
        assert!(eaten(n / 4).is_some_and(|f| f.dead > 1) && eaten(n - 1).is_none(), "{n} cells");
    }

    #[test]
    fn one_with_no_room_to_lie_as_an_animal_has_no_picture() {
        let mut d = death(Build::DEER, [707, -707]);
        let whole = |d: &Death| figure(d, d.flesh.iter().map(|_| (255, 0)).collect::<Vec<_>>(), 0).is_some();
        // A fox's one cell of seven astray, then two.
        d.lies.as_mut().unwrap().laid = 857;
        assert!(whole(&d));
        d.lies.as_mut().unwrap().laid = 714;
        assert!(!whole(&d));
    }
}
