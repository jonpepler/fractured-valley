//! How much a tree's branches bear, and how thick they are.

use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::celsius, world::World};
use fv_plants::{flora::Flora, nursery, species::BIRCH};

/// A birch grown for nine years, stood in a flat box of its own.
fn birch() -> (Sim, Flora) {
    let g = nursery::grow(BIRCH, 9, 1);
    let reach = g.cells.iter().flat_map(|(p, _)| [p[0].abs(), p[1].abs()]).max().unwrap() as usize;
    let (n, nz) = ((2 * reach + 16).next_multiple_of(8), (g.stats.height_cells as usize + 32).next_multiple_of(8));
    let mut w = World::new(n, n, nz, 1, celsius(15));
    let subs = w.subs.clone();
    for y in 0..n { for x in 0..n { for z in 0..16 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 150, celsius(15), &subs)) } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut f = Flora::new(&sim, 1, 172);
    f.transplant_why(&mut sim, &g, n / 2, n / 2).expect("room for it");
    (sim, f)
}

#[test]
fn a_birch_bears_a_tit_on_its_twigs_and_a_child_only_near_the_trunk() {
    let (sim, f) = birch();
    let w = &sim.world;
    let all: Vec<[usize; 3]> = (0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).collect();
    let bears = f.bears(w, &all);
    for (c, b) in all.iter().zip(&bears) {
        let s = w.get(c[0], c[1], c[2]).substance;
        assert_eq!(b.is_some(), s == WOOD || s == KINDLING, "{c:?} is substance {s}: {b:?}");
    }
    let mut v: Vec<(i64, i64, i64)> = all.iter().zip(&bears).filter_map(|(c, b)| b.map(|b| {
        let (dx, dy) = (c[0] as i64 - w.nx as i64 / 2, c[1] as i64 - w.ny as i64 / 2);
        (b.load_mn, b.thick_um, ((dx * dx + dy * dy) as f64).sqrt() as i64 * CELL_MM)
    })).collect();
    v.sort();
    let share = |mn: i64| v.iter().filter(|x| x.0 >= mn).count() * 1_000 / v.len();
    let mid = v[v.len() / 2];
    eprintln!("{} cells of wood; a middling one bears {} mN and is {} µm thick; the least {:?}, the most {:?}", v.len(), mid.0, mid.1, v[0], v[v.len() - 1]);
    assert!(v[0].0 > 0, "every living twig bears something");
    // A tit of 18 g, a red squirrel of 300 g, a child of 25 kg.
    let (tit, squirrel, child) = (share(177), share(2_943), share(245_000));
    eprintln!("‰ of it that bears a tit {tit}, a squirrel {squirrel}, a child {child}");
    let far = |mn: i64| v.iter().filter(|x| x.0 >= mn).map(|x| x.2).max().unwrap_or(0);
    eprintln!("the furthest from the trunk, mm: a tit {}, a squirrel {}, a child {}", far(177), far(2_943), far(245_000));
    assert!(tit > squirrel && squirrel > child, "heavier, fewer places");
    assert!(far(245_000) < 500, "a child keeps to the trunk of a birch this young: {} mm", far(245_000));
}

#[test]
fn a_dead_tree_and_bare_ground_answer_nothing() {
    let (sim, mut f) = birch();
    let foot = [sim.world.nx / 2, sim.world.ny / 2, 16];
    assert!(f.bears(&sim.world, &[foot])[0].is_some());
    assert!(f.bears(&sim.world, &[[0, 0, 0], [0, 0, 20]]).iter().all(|b| b.is_none()));
    for t in &mut f.trees { t.alive = false }
    assert!(f.bears(&sim.world, &[foot])[0].is_none());
}

/// What a renderer draws: every wood cell of the tree once, and from every
/// twig on a stick's middle line a way back to the foot, no thinner stick
/// ever carrying a cell that isn't there.
#[test]
fn every_twig_leads_back_to_the_foot() {
    use fv_draw::Twig;
    for (i, o) in fv_plants::tree::DIRS.iter().enumerate() {
        assert_eq!(Twig::NEIGHBOURS[i].map(|v| v as i64), *o);
        assert_eq!(Twig::NEIGHBOURS[25 - i].map(|v| -v as i64), *o);
    }
    let (sim, f) = birch();
    let w = &sim.world;
    let list = fv_plants::foliage::twigs(&f, &sim);
    let at: std::collections::HashMap<[i32; 3], Twig> = list.iter().map(|t| (t.at, *t)).collect();
    assert_eq!(at.len(), list.len(), "each cell once");
    let of = |t: &Twig| w.get(t.at[0] as usize, t.at[1] as usize, t.at[2] as usize).substance;
    let (wood, leafy) = (w.cells.iter().filter(|c| c.substance == WOOD || c.substance == KINDLING).count(), w.cells.iter().filter(|c| c.substance == LEAVES).count());
    assert_eq!(list.iter().filter(|t| of(t) != LEAVES).count(), wood);
    assert_eq!(list.len(), wood + leafy, "a shoot through every leaf cell");
    // Shoots reach a twig's end in a step or two; a few cross air to do it.
    let mut gaps = 0;
    assert_eq!(list.iter().filter(|t| t.parent == Twig::FOOT).count(), 1);
    let (mut line, mut beside, mut longest) = (0, 0, 0);
    for t in &list {
        assert!(t.thick_um > 0, "{t:?}");
        let (mut c, mut steps) = (*t, 0);
        if c.parent == Twig::BESIDE { beside += 1; continue }
        line += 1;
        while c.parent < Twig::BESIDE {
            let o = Twig::NEIGHBOURS[c.parent as usize];
            let p = [0, 1, 2].map(|k| c.at[k] + o[k] as i32);
            let Some(&next) = at.get(&p) else { assert_eq!(of(&c), LEAVES, "{t:?} grows from {p:?}, where there is no wood"); gaps += 1; break };
            c = next;
            steps += 1;
            assert!(steps < 200, "{t:?} goes round in a ring");
        }
        longest = longest.max(steps);
    }
    let shoot = list.iter().find(|t| of(t) == LEAVES).unwrap().thick_um;
    eprintln!("{leafy} leaf cells, their shoots {shoot} µm thick, {gaps} cut off by air");
    assert!(gaps * 20 <= leafy, "{gaps} shoots of {leafy} don't reach their twig");
    eprintln!("{line} on the line, {beside} beside it; the longest way back is {longest} cells");
}
