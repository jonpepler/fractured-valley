//! The animals' sheets (`fv-kinds`) say of each body what this crate says, to the last number.

use fv_body::body::{Build, GaitKind, Ladder, Plan, Quad, Rung, Who, Wing};
use fv_body::{food, pose, units, wounds};
use fv_kinds::{Blood, Gait, Kind, Moves, ALL, FOX, HARE, ROE, TIT};

fn build(k: &Kind) -> Build {
    let g = k.body.game;
    let um = |mm: i64| mm * 1_000;
    let plan = match g.moves {
        Moves::Legs { spine_mm, half_width_mm, gaits, fore_share_pm, max_stride_mhz } => {
            let mut rungs = [Rung::NONE; 4];
            for (r, s) in rungs.iter_mut().zip(gaits) {
                let kind = match s.gait { Gait::Walk => GaitKind::Walk, Gait::Trot => GaitKind::Trot, Gait::Hop => GaitKind::Hop, Gait::HalfBound => GaitKind::HalfBound, Gait::Transverse => GaitKind::Transverse, Gait::Rotary => GaitKind::Rotary };
                *r = Rung { kind, fr: s.from_froude_pm, duty: s.down_pm };
            }
            Plan::Quadruped(Quad { body: um(spine_mm), half_width: um(half_width_mm), ladder: Ladder { n: gaits.len() as u8, rungs }, fore_share: fore_share_pm, max_hz: max_stride_mhz })
        }
        Moves::Wings { length_mm, span_mm, hop_mm, hop_down_pm, cruise_mm_s, flap_mhz, flap_ticks, bound_ticks, rest_mw, flight_x } => Plan::Bird(Wing {
            length: um(length_mm), span: um(span_mm), hop: um(hop_mm), hop_duty: hop_down_pm, cruise: units::mm_s(cruise_mm_s), flap_mhz, flap_ticks, bound_ticks, bmr_mw: rest_mw, flight_x,
        }),
    };
    Build { height: um(g.height_mm), leg: um(g.leg_mm), arm: 0, step_up: um(g.step_up_mm), step_down: um(g.step_down_mm), mass: g.mass_g * 1_000_000, fat: g.fat_g * 1_000_000, plan, who: Who::Reference }
}

#[test]
fn every_body_is_its_sheets() {
    for (k, b) in [(&ROE, Build::DEER), (&HARE, Build::HARE), (&FOX, Build::FOX), (&TIT, Build::GREAT_TIT)] { assert_eq!(build(k), b, "{}", k.name) }
    assert_eq!(ALL.len(), 4, "a new animal has no body here yet");
}

#[test]
fn blood_coat_and_digestion_are_the_sheets() {
    for k in ALL {
        let b = build(k);
        assert_eq!(wounds::species(&b), match k.body.game.blood { Blood::Dog => fv_wounds::DOG, Blood::Deer => fv_wounds::DEER }, "{}", k.name);
        let (_, colours, _, shape) = pose::animal_look(&b).unwrap();
        let g = k.look.game;
        assert_eq!(colours[if matches!(b.plan, Plan::Bird(_)) { 4 } else { 3 }], g.fur, "{}", k.name);
        let s = g.shape;
        assert_eq!(shape, fv_draw::Shape { legs: s.legs, neck: s.neck, tail: s.tail, ears: s.ears, antlers: 0, girth: s.girth, bushy_tail: s.bushy_tail }, "{}", k.name);
    }
    assert_eq!(food::LEAF_BY_MONTH, ROE.food.keeps_plant_pm);
}
