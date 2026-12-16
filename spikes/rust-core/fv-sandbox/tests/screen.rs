//! The screen's view-only pieces: the compact view round-trips, quarter
//! turns undo exactly, and picking finds the cell drawn under a pixel.

use fv_core::view::{Viewer, AIR};
use fv_sandbox::*;
use fv_wasm::sandbox::{view_wire, Sandbox};

#[test]
fn compact_view_round_trips_the_seen_cells() {
    let mut s = Sandbox::new("campfire", 32, 32, 16, 1).unwrap();
    s.step(30);
    let bytes = s.view();
    let v = decode(&bytes).unwrap();
    // The full view, built the same way, for comparison.
    let mut s2 = Sandbox::new("campfire", 32, 32, 16, 1).unwrap();
    s2.step(30);
    let full = Viewer::new().view_sim(s2.sim());
    assert_eq!((v.nx, v.ny, v.nz, v.tick), (full.nx, full.ny, full.nz, full.tick));
    let mut seen = 0;
    for z in 0..v.nz { for y in 0..v.ny { for x in 0..v.nx {
        let i = (z * v.ny + y) * v.nx + x;
        assert_eq!((v.cells[i].kind, v.cells[i].substance), (full.cells[i].kind, full.cells[i].substance));
        if view_wire::seen(&full, x, y, z) { assert_eq!(v.cells[i], full.cells[i]); seen += 1 }
    }}}
    assert!(seen > 32 * 32, "{seen} seen cells");
}

#[test]
fn turns_undo() {
    let (nx, ny) = (24, 40);
    for r in 0..4u8 {
        for (x, y) in [(0, 0), (23, 0), (0, 39), (7, 11), (23, 39)] {
            let (tx, ty, tnx, tny) = turn_xy(x, y, nx, ny, r);
            assert!(tx < tnx && ty < tny);
            assert_eq!(unturn_xy(tx, ty, nx, ny, r), (x, y), "r {r} at {x},{y}");
        }
        // A step along +x in the turned view is a step along the unturned
        // direction in the world.
        let (dx, dy) = unturn_dir(1, 0, r);
        let (tx, ty, _, _) = turn_xy(10, 10, nx, ny, r);
        let (bx, by) = unturn_xy(tx + 1, ty, nx, ny, r);
        assert_eq!((bx as i32 - 10, by as i32 - 10), (dx, dy), "r {r}");
    }
}

#[test]
fn compose_turns_four_times_to_the_same_view() {
    let mut s = Sandbox::new("ground", 16, 24, 16, 1).unwrap();
    s.step(2);
    let v = decode(&s.view()).unwrap();
    let a = compose(None, &v, 1.0, 0);
    let mut b = compose(None, &v, 1.0, 1);
    for _ in 0..3 { b = compose(None, &b, 1.0, 1) }
    assert_eq!((a.nx, a.ny), (b.nx, b.ny));
    assert!(a.cells == b.cells);
}

#[test]
fn pick_finds_the_top_of_the_ground() {
    let mut s = Sandbox::new("ground", 16, 16, 16, 1).unwrap();
    s.step(1);
    let v = decode(&s.view()).unwrap();
    let native = [200, 150];
    let centre = [8, 8, 4];
    // The top face of cell (8, 8, 4) is drawn at its anchor + (1, 0).
    let o = origin(native, centre);
    let a = [2 * (8 - 8) + o[0], 8 + 8 - 2 * 4 + o[1]];
    let (c, face) = pick(&v, native, centre, [a[0] + 1, a[1]]).expect("something under the pixel");
    assert_eq!((c, face), ([8, 8, 4], 0));
    // The +x side, lower right of the sprite, of an edge cell.
    let a = [2 * (15 - 3) + o[0], 15 + 3 - 2 * 4 + o[1]];
    let (c, face) = pick(&v, native, centre, [a[0] + 3, a[1] + 3]).unwrap();
    assert_eq!((c, face), ([15, 3, 4], 2));
    // Sky.
    assert!(pick(&v, native, centre, [2, 2]).is_none());
    assert_eq!(v.cells[(5 * 16 + 8) * 16 + 8].kind, AIR);
}
