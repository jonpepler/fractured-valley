//! How small animals look (WO30, the owner's pick of 23 Dec 2026): their key
//! poses, their pictures and the numbers that go with them. Only data; what
//! is done with it is in [`crate::held`]. To change a look, change it here.
//!
//! Under a dozen art pixels long, a body moved smoothly shimmers: its outline
//! changes every frame. So a small animal is held in one pose at a time, on
//! the art pixels' grid, and the poses are drawn to read at that size.
//! Sizes and gaits: the store's `research/figure-looks-2026-12-22`.

use fv_draw::standin::QuadBuild;

/// Poses a second.
pub const BEAT: f32 = 12.0;
/// Only figures shorter than this are held (art pixels, nose to rump).
pub const SMALL: f32 = 12.0;
/// How many ways a body can face: turning, it turns in steps.
pub const TURNS: f32 = 32.0;
/// An end-on picture is used within this of straight toward or away (cosine):
/// two of those steps, 22 degrees.
pub const END_ON: f32 = 0.9;

/// The steepest a body is tilted to the ground under it (rise over run).
pub const TILT: f32 = 1.0;
/// How far up or down ground is looked for (cells); and what is still ground
/// and not a wall or a drop: a step this high, and this much more a cell away.
pub const REACH: i32 = 5;
pub const STEP: f32 = 1.2;
pub const STEEP: f32 = 0.4;
/// Water this deep (mm) is drawn as ground, not waded through.
pub const WADE_MM: f32 = 50.0;
/// How far ahead and behind the ground is felt for its slope (cells).
pub const FEEL: f32 = 4.0;
/// The ground is in steps of a cell: a foot or body this near it (cells, half
/// an art pixel) stays where it is, or a run uphill shimmers with every step.
pub const SLACK: f32 = 0.5;
/// How far off the ground a head is at least (cells).
pub const NOSE: f32 = 0.2;

/// Adult lengths, nose to rump (cells), that the key poses are drawn for, and
/// the lengths their end-on pictures fit.
pub const HARE: f32 = 5.8;
pub const FOX: f32 = 6.8;
pub const ROE: f32 = 11.5;
pub const HARE_END_ON: std::ops::RangeInclusive<f32> = 4.3..=7.0;
pub const FOX_END_ON: std::ops::RangeInclusive<f32> = 4.3..=7.5;
pub const FAWN_END_ON: std::ops::RangeInclusive<f32> = 4.6..=8.5;

/// Their measured bodies, for the gaits that aren't drawn as key poses: as
/// `fv_wildlife::draw::BUILD` has them (that crate isn't one of ours).
pub const HARE_BUILD: QuadBuild = QuadBuild { shoulder_z: 1.95, hip_z: 2.35, half: 1.35, fore: [0.6, 0.75, 0.45], hind: [0.95, 1.15, 1.2], top_drop: 0.3, top_side: 0.32, neck: 2.2, neck_fwd: 2.4, neck_up: 0.9, head: 1.0, tail: 0.55, lie_z: 0.65 };
pub const FOX_BUILD: QuadBuild = QuadBuild { shoulder_z: 2.8, hip_z: 2.8, half: 1.3, fore: [0.95, 1.0, 0.72], hind: [1.05, 1.1, 0.78], top_drop: 0.35, top_side: 0.34, neck: 5.5, neck_fwd: 2.8, neck_up: 0.85, head: 1.3, tail: 3.9, lie_z: 0.8 };
/// (A fawn's, scaled down: grown roe aren't small.)
pub const ROE_BUILD: QuadBuild = QuadBuild { shoulder_z: 5.55, hip_z: 5.75, half: 2.05, fore: [1.45, 1.85, 1.7], hind: [1.9, 2.2, 1.9], top_drop: 0.5, top_side: 0.5, neck: 11.0, neck_fwd: 2.3, neck_up: 0.95, head: 1.9, tail: 0.25, lie_z: 1.45 };

/// EXAGGERATED: a hare's ears, times life; how long a fox's are (`Shape::ears`,
/// 190 in life); how much longer than life a fox is in its leap.
pub const HARE_EARS: f32 = 1.4;
pub const FOX_EARS: u8 = 210;
pub const LEAP: f32 = 1.15;

/// The backs of a fox's ears, its bib, and its tail's tip (cream: shade cools
/// it, where it is white); black and white where an animal's marks don't say.
pub const FOX_EAR_BACKS: [u8; 3] = [0x18, 0x16, 0x16];
pub const FOX_BIB: [u8; 3] = [0xf2, 0xf0, 0xea];
pub const FOX_TAIL_TIP: [u8; 3] = [0xff, 0xf4, 0xdc];
pub const BLACK: [u8; 3] = [0x14, 0x13, 0x14];
pub const WHITE: [u8; 3] = [0xf0, 0xee, 0xe6];

/// A body from the side: (along its heading, up), cells, from the ground
/// under it. Spine: hips, middle, shoulders, neck, head, nose; tail: root,
/// middle, tip; a foreleg and a hind leg, top to foot, each `gap` apart from
/// its pair at the foot (along) and `wide` out to its side.
#[derive(Copy, Clone)]
pub struct Key { pub spine: [[f32; 2]; 6], pub tail: [[f32; 2]; 3], pub fore: [[f32; 2]; 4], pub hind: [[f32; 2]; 4], pub gap: f32, pub wide: f32 }

/// A hare bolt upright on its haunches: hind feet flat, back near vertical,
/// forepaws off the ground, about 50 cm to the crown.
pub const HARE_SIT_UP: Key = Key {
    spine: [[-0.35, 0.9], [-0.2, 2.1], [0.1, 3.3], [0.2, 4.0], [0.3, 4.6], [1.15, 4.35]], tail: [[-0.8, 0.5], [-1.2, 0.3], [-1.5, 0.25]],
    fore: [[0.25, 3.0], [0.6, 2.4], [0.8, 2.1], [0.9, 1.9]], hind: [[-0.3, 1.0], [0.6, 1.0], [-0.4, 0.35], [0.9, 0.1]], gap: 0.0, wide: 0.25,
};

/// The tail is down, its black side up, from the hips.
const fn run(spine: [[f32; 2]; 6], fore: [[f32; 2]; 4], hind: [[f32; 2]; 4], gap: f32) -> Key {
    let h = spine[0];
    Key { spine, tail: [[h[0] - 0.35, h[1] - 0.1], [h[0] - 0.7, h[1] - 0.35], [h[0] - 0.95, h[1] - 0.6]], fore, hind, gap, wide: 0.25 }
}

/// A hare's run, a stride: a half-bound (hind feet together, forefeet one
/// after the other), folding until the hind feet land ahead of where the
/// forefeet left the ground, then reaching out long and low. The fold is
/// described for dogs' double-suspension gallop; for a hare it is taken to
/// be the same.
pub const HARE_RUN: [Key; 6] = [
    // Gathered in the air, back arched, hind feet passing the forefeet.
    run([[-1.0, 2.6], [-0.1, 3.5], [0.9, 2.7], [1.3, 2.9], [1.6, 3.1], [2.5, 2.7]], [[0.8, 2.3], [0.5, 1.6], [0.0, 1.2], [-0.5, 1.0]], [[-0.9, 2.2], [0.4, 2.2], [0.3, 1.2], [1.6, 0.6]], 0.6),
    // Hind feet down, driving; the front rising.
    run([[-1.0, 2.2], [0.1, 2.9], [1.2, 2.9], [1.7, 3.2], [2.0, 3.4], [2.9, 3.1]], [[1.1, 2.5], [1.3, 1.9], [1.9, 1.7], [2.3, 1.6]], [[-0.9, 1.9], [0.0, 1.4], [-0.6, 0.7], [0.3, 0.1]], 0.5),
    // Stretched out, long and low, all feet off the ground: about one and
    // a half times as long as crouched, the body as deep as ever.
    run([[-1.3, 2.3], [0.0, 2.6], [1.2, 2.5], [1.65, 2.75], [1.9, 2.9], [2.7, 2.6]], [[1.2, 2.0], [1.6, 1.5], [2.1, 1.3], [2.5, 1.2]], [[-1.3, 1.9], [-1.6, 1.4], [-2.1, 1.3], [-2.6, 1.2]], 0.4),
    run([[-1.3, 2.6], [0.0, 2.6], [1.2, 2.2], [1.65, 2.4], [1.9, 2.5], [2.7, 2.2]], [[1.2, 1.7], [1.6, 1.0], [2.0, 0.6], [2.3, 0.2]], [[-1.3, 2.2], [-1.6, 1.7], [-2.1, 1.6], [-2.5, 1.7]], 0.6),
    // Forefeet down, the body passing over them.
    run([[-1.4, 3.0], [-0.1, 2.9], [1.1, 2.3], [1.5, 2.7], [1.8, 2.95], [2.65, 2.6]], [[1.2, 1.7], [1.2, 1.0], [1.3, 0.5], [1.3, 0.0]], [[-1.4, 2.6], [-1.5, 1.9], [-2.4, 1.7], [-2.6, 1.2]], 0.9),
    run([[-1.1, 2.9], [-0.1, 3.2], [1.0, 2.3], [1.4, 2.4], [1.7, 2.6], [2.6, 2.2]], [[1.0, 1.9], [0.8, 1.2], [0.5, 0.6], [0.2, 0.1]], [[-1.0, 2.5], [-0.3, 2.0], [-0.9, 1.4], [0.2, 0.9]], 0.6),
];

/// A fox about to pounce: crouched and gathered.
pub const FOX_CROUCH: Key = Key {
    spine: [[-1.25, 2.2], [-0.1, 1.9], [1.1, 1.7], [1.75, 1.9], [2.05, 2.05], [3.1, 1.75]], tail: [[-1.6, 2.0], [-3.0, 1.8], [-4.6, 2.3]],
    fore: [[1.1, 1.4], [0.7, 0.9], [1.4, 0.4], [1.5, 0.0]], hind: [[-1.2, 1.8], [-0.3, 1.2], [-1.5, 0.7], [-1.1, 0.0]], gap: 0.5, wide: 0.34,
};
/// Rising at about 40 degrees, head up and looking ahead.
pub const FOX_LEAP: Key = Key {
    spine: [[-1.0, 2.3], [0.05, 3.3], [1.05, 4.1], [1.55, 5.0], [1.85, 5.4], [2.85, 5.0]], tail: [[-1.3, 2.0], [-2.5, 1.2], [-3.7, 0.7]],
    fore: [[1.05, 3.8], [1.5, 3.2], [2.1, 3.1], [2.5, 3.3]], hind: [[-1.0, 2.0], [-1.0, 1.1], [-1.8, 0.6], [-2.1, 0.0]], gap: 0.5, wide: 0.34,
};
/// Over the top, still looking where it will land.
pub const FOX_ARCH: Key = Key {
    spine: [[-1.2, 4.6], [-0.1, 5.9], [1.0, 5.7], [1.5, 6.3], [1.85, 6.6], [2.85, 6.0]], tail: [[-1.5, 4.5], [-2.5, 3.7], [-3.3, 2.7]],
    fore: [[1.0, 5.2], [1.1, 4.3], [1.7, 3.9], [2.1, 3.6]], hind: [[-1.1, 4.2], [-0.4, 3.5], [-1.2, 3.0], [-0.9, 2.5]], gap: 0.4, wide: 0.34,
};
/// Diving, tail up.
pub const FOX_DIVE: Key = Key {
    spine: [[-0.9, 4.9], [0.0, 3.8], [0.8, 2.6], [1.2, 1.9], [1.35, 1.55], [1.75, 0.7]], tail: [[-1.1, 5.2], [-1.7, 6.4], [-2.1, 7.7]],
    fore: [[0.8, 2.4], [1.2, 1.8], [1.7, 1.2], [2.0, 0.6]], hind: [[-0.95, 4.6], [-1.6, 4.0], [-2.1, 3.5], [-2.3, 2.9]], gap: 0.4, wide: 0.34,
};
/// Its nose in the grass, rump and tail up, its head some way up or down.
const fn dig(up: f32) -> Key {
    Key {
        spine: [[-1.3, 3.0], [-0.2, 2.6], [0.8, 1.7], [1.4, 1.0 + up], [1.65, 0.75 + up], [2.3, 0.2 + up]], tail: [[-1.6, 3.2], [-2.3, 4.4], [-2.5, 5.7]],
        fore: [[0.8, 1.4], [0.6, 0.8], [1.2, 0.4], [1.5, 0.0]], hind: [[-1.3, 2.6], [-0.9, 1.7], [-1.7, 0.8], [-1.4, 0.0]], gap: 0.5, wide: 0.34,
    }
}
pub const FOX_DIG: [Key; 2] = [dig(0.0), dig(0.5)];
/// A pounce ([`fv_draw::Hint::Strike`]: phase 0 to 128 in the air, then
/// landed, nosing in the grass): each picture, until when, times life, and how much higher (cells).
pub const FOX_POUNCE: [(f32, &Key, f32, f32); 9] = [(0.07, &FOX_LEAP, LEAP, 0.0), (0.21, &FOX_LEAP, LEAP, 1.0), (0.37, &FOX_ARCH, LEAP, 0.0), (0.5, &FOX_DIVE, LEAP, 0.0), (0.64, &FOX_DIG[0], 1.0, 0.0), (0.69, &FOX_DIG[1], 1.0, 0.0), (0.83, &FOX_DIG[0], 1.0, 0.0), (0.88, &FOX_DIG[1], 1.0, 0.0), (1.0, &FOX_DIG[0], 1.0, 0.0)];

/// A picture, an art pixel a letter, top row first. The letters: `.` nothing.
/// Animals: `L` fur, `B` darker, `D` darkest, `e` the legs' colour, `K` a
/// fox's legs' or a hare's ear tips', `W` the breast's or belly's,
/// `R` the rump's. Songbirds, by their marks: `K` cap, `W` cheek, `Y` breast,
/// `G` back, `b` wings and tail.
pub type Pic = &'static [&'static str];

/// Songbirds of some four art pixels, side-on facing right.
pub const BIRD_STAND: Pic = &[".KK", ".GW", "bbY"];
pub const BIRD_CROUCH: Pic = &[".KK", "bGW", ".bY"];
/// In flight, wings up, down and folded: side-on, toward us, away.
pub const BIRD_FLIGHT: [[Pic; 3]; 3] = [
    [&["b.b..", ".bGKK", "..YWK"], &["..GKK", "bbYWK", ".b..."], &["bGGKK", ".YYWK"]],
    [&["b...b", ".bKb.", ".WKW.", "..Y.."], &["..K..", "bWKWb", "bYKYb"], &[".K.", "WKW", "YKY"]],
    [&["b...b", ".bKb.", "..G..", "..b.."], &["..K..", "bbGbb", "b.G.b", "..b.."], &[".K.", "GGG", ".b."]],
];
/// A burst of wingbeats, then folded: which picture each beat, and how many
/// art pixels up, as in bounding flight.
pub const BIRD_BURST: [(usize, i32); 9] = [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (1, 2), (2, 1), (2, 1), (2, 0)];
/// A hop: until when in its cycle, crouched or not, and how many art pixels up.
pub const BIRD_HOP: [(f32, bool, i32); 4] = [(0.2, true, 0), (0.5, false, 2), (0.7, true, 0), (1.0, false, 0)];

/// The hare, the fox and the fawn toward us and away, two pictures a stride: too narrow,
/// foreshortened, to read as bodies.
pub const HARE_TOWARD: [Pic; 2] = [&[".K.K.", ".e.e.", ".BBB.", ".DeD.", "BBWBB", ".e.e."], &[".K.K.", ".e.e.", ".LBL.", ".DeD.", ".BWB.", ".e.e."]];
pub const HARE_AWAY: [Pic; 2] = [&[".K.K.", ".e.e.", ".BBB.", "LLLLL", "BBKBB", "e.W.e"], &[".K.K.", ".e.e.", ".BBB.", ".LLL.", ".BKB.", ".eWe."]];
pub const FOX_TOWARD: [Pic; 2] = [&[".L.L.", ".BLB.", ".WKW.", ".BWB.", ".B.B.", ".K..."], &[".L.L.", ".BLB.", ".WKW.", ".BWB.", ".B.B.", "...K."]];
pub const FOX_AWAY: [Pic; 2] = [&[".K.K.", ".BBB.", ".LLL.", ".DLD.", ".DWD.", ".K..."], &[".K.K.", ".BBB.", ".LLL.", ".DLD.", ".DWD.", "...K."]];
pub const FAWN_TOWARD: [Pic; 2] = [&["L...L", ".LLL.", ".BLB.", "..K..", ".BBB.", ".LBL.", ".LBL.", ".B.B.", ".K.B.", "...K."], &["L...L", ".LLL.", ".BLB.", "..K..", ".BBB.", ".LBL.", ".LBL.", ".B.B.", ".B.K.", ".K..."]];
pub const FAWN_AWAY: [Pic; 2] = [&["L...L", ".BBB.", ".BBB.", "..B..", ".LLL.", ".LRL.", ".RRR.", ".B.B.", ".K.B.", "...K."], &["L...L", ".BBB.", ".BBB.", "..B..", ".LLL.", ".LRL.", ".RRR.", ".B.B.", ".B.K.", ".K..."]];
/// A small fawn's spots, one art pixel each: how far each row is above the
/// trunk's middle line (art pixels), one in how many along a row, and how far
/// each row is set over from the last.
pub const SPOT_ROWS: [f32; 2] = [1.0, 0.0];
pub const SPOT_EVERY: i32 = 4;
pub const SPOT_SET_OVER: i32 = 2;
/// How many art pixels up a hare is in each of its two.
pub const HARE_BOB: [i32; 2] = [0, 1];
