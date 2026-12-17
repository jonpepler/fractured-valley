//! The generated valley in the sandbox: books exact through tools, an
//! edit on a coarse brick lands once the brick is refined, and the view
//! carries both the 10 cm cells and the 40 cm blocks.

use fv_core::substance::*;
use fv_wasm::sandbox::Sandbox;

fn stats(s: &Sandbox) -> serde_like::Stats { serde_like::parse(&s.stats()) }

mod serde_like {
    pub struct Stats { pub fine: usize, pub coarse: usize, pub absent: usize, pub pending: usize }
    fn num(s: &str, key: &str) -> usize { let i = s.find(&format!("\"{key}\":")).unwrap() + key.len() + 3; s[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap() }
    pub fn parse(s: &str) -> Stats { Stats { fine: num(s, "fine"), coarse: num(s, "coarse"), absent: num(s, "absent"), pending: num(s, "pending") } }
}

/// The ground's top cell in the middle of the box (a column of the box).
fn ground(s: &Sandbox, x: usize, y: usize) -> usize {
    let w = &s.sim().world;
    let g = w.gen.as_ref().unwrap();
    // Not resident yet: read the generator through the box's own lookup.
    (0..w.nz).rev().find(|&z| {
        let k = [(x / 8) as i32, (y / 8) as i32, (z / 8) as i32];
        let l = ((z % 8) * 8 + y % 8) * 8 + x % 8;
        let c = match w.try_idx(x, y, z) { Some(i) => w.cells[i], None => *g.cells(k).cell(l) };
        c.substance != NONE && c.solid_mass().0 > 0
    }).unwrap()
}

#[test]
fn valley_tools_book_and_refine() {
    let mut s = Sandbox::generated(24, 7).unwrap();
    let size = s.size();
    let st = stats(&s);
    eprintln!("box {size:?}, levels fine {} coarse {} absent {}", st.fine, st.coarse, st.absent);
    let (x, y) = (size[0] as usize / 2 + 20, size[1] as usize / 2);
    let z = ground(&s, x, y);
    // Place wood on the ground there: its brick is coarse or absent, so the
    // edit waits for the refinement it asks for.
    s.put_box(x as i32, y as i32, z as i32 + 1, x as i32, y as i32, z as i32 + 1, "solid", WOOD, false, 0, 15.0).unwrap();
    assert!(stats(&s).pending >= 1, "held");
    let first = s.view();
    assert_eq!(&first[..4], b"FVV2");
    let mut landed = None;
    for t in 0..120 {
        if t < 60 { s.heat(x as i32, y as i32, z as i32, 400); }
        s.step(1);
        assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "books at tick {t}");
        assert!(s.sim().first_impossible().is_none(), "impossible at tick {t}");
        if landed.is_none() && s.sim().world.try_idx(x, y, z + 1).is_some_and(|i| s.sim().world.cells[i].substance == WOOD) { landed = Some(t) }
    }
    let st = stats(&s);
    eprintln!("after 120 ticks: fine {} coarse {} absent {} pending {}, wood landed at tick {landed:?}", st.fine, st.coarse, st.absent, st.pending);
    assert!(landed.is_some(), "the held edit never landed");
    assert_eq!(st.pending, 0);
    assert!(st.fine > 0);
    let v = s.view();
    eprintln!("view bytes: first {} (with blocks), now {}", first.len(), v.len());
}
