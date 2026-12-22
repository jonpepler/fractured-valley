//! The drawn pose of a body (render side only: the sim never reads it).
//! Being built: analytic two-bone IK, gait swing, climbing and falling poses.

use crate::body::*;
use crate::units::CELL;

/// A figure for the renderer: all 16 biped joints, in world cells.
pub fn figure(b: &Body) -> fv_draw::Figure {
    let p = [b.pos[0] as f32 / CELL as f32, b.pos[1] as f32 / CELL as f32, b.pos[2] as f32 / CELL as f32];
    let h = b.build.height as f32;
    let mut j = vec![[0f32; 3]; fv_draw::biped::COUNT];
    use fv_draw::biped::*;
    let at = |dz: f32, side: f32| [p[0] - b.facing[1] as f32 / 1000.0 * side, p[1] + b.facing[0] as f32 / 1000.0 * side, p[2] + dz];
    j[PELVIS] = at(0.53 * h, 0.0);
    j[CHEST] = at(0.72 * h, 0.0);
    j[NECK] = at(0.82 * h, 0.0);
    j[HEAD] = at(0.92 * h, 0.0);
    j[L_SHOULDER] = at(0.8 * h, 1.2);
    j[L_ELBOW] = at(0.63 * h, 1.3);
    j[L_HAND] = at(0.47 * h, 1.3);
    j[R_SHOULDER] = at(0.8 * h, -1.2);
    j[R_ELBOW] = at(0.63 * h, -1.3);
    j[R_HAND] = at(0.47 * h, -1.3);
    j[L_HIP] = at(0.53 * h, 0.6);
    j[L_KNEE] = at(0.28 * h, 0.6);
    j[L_FOOT] = at(0.0, 0.6);
    j[R_HIP] = at(0.53 * h, -0.6);
    j[R_KNEE] = at(0.28 * h, -0.6);
    j[R_FOOT] = at(0.0, -0.6);
    fv_draw::Figure { id: b.id, plan: fv_draw::Plan::Biped, joints: j, size: h, facing: [b.facing[0] as f32 / 1000.0, b.facing[1] as f32 / 1000.0], ..figure_defaults() }
}

fn figure_defaults() -> fv_draw::Figure {
    fv_draw::Figure { id: 0, plan: fv_draw::Plan::Biped, joints: vec![], size: 17.0, colours: [[200, 160, 130], [90, 110, 150], [60, 40, 30], [0; 3], [0; 3], [0; 3], [0; 3]], facing: [1.0, 0.0], dead: 0, ..fv_draw::Figure::default() }
}
