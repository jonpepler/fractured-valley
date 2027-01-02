//! People bleed and empty their bladders anywhere in a generated valley, most
//! of it far from anybody and not loaded (bug 55, WO24). Whatever they let go,
//! the world's books and their own stay exact every tick. `FAR=n` plays n
//! valleys instead of the usual few.

use fv_body::body::*;
use fv_body::Act;
use fv_core::rng::hash;
use fv_game::Game;

const TICKS: u32 = 120;

struct Dice { seed: u64, n: u64 }
impl Dice { fn below(&mut self, n: u64) -> u64 { self.n += 1; hash(self.seed, self.n, 0x6661_725f, 0) % n } }

#[derive(Default, Debug)]
struct Tally { bled: u32, relieved: u32 }

fn play(seed: u64, sum: &mut Tally) {
    let mut d = Dice { seed, n: 0 };
    let mut g = Game::valley([8, 12, 16][d.below(3) as usize], 1 + d.below(1 << 20), 1_000);
    let (nx, ny) = (g.sim().world.nx as u64, g.sim().world.ny as u64);
    for _ in 0..4 {
        let (x, y) = (2 + d.below(nx - 4) as i64, 2 + d.below(ny - 4) as i64);
        let Some(top) = (0..g.sim().world.nz as i64).rev().find(|&z| fv_body::ground::solid(&g.sim().world, [x, y, z])) else { continue };
        let id = g.place_build(x, y, top + 1, Build::MAN, None);
        let b = g.for_tests().bodies.as_mut().unwrap().get_mut(id).unwrap();
        // Thirsty and full at once, by hand: water moved from the tissue.
        (b.thirst, b.frame, b.bladder) = (b.thirst + 300_000_000, b.frame - 300_000_000, b.bladder + 300_000_000);
    }
    for t in 0..TICKS {
        let ids: Vec<u64> = g.bodies().map_or(Vec::new(), |b| b.list.iter().map(|b| b.id).collect());
        for id in ids {
            match d.below(30) {
                0 => { let p = g.for_tests(); sum.bled += (p.bodies.as_mut().unwrap().bleed(id, 1_000_000 * (1 + d.below(100)) as i64, p.sim).unwrap().mass > 0) as u32 },
                1 => sum.relieved += matches!(g.act(id, Act::Relieve), Some(Outcome::Relieved { .. })) as u32,
                _ => {}
            }
        }
        g.tick();
        let sim = g.sim();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "valley {seed}, tick {t}: the world's books (µJ, µg)");
        for b in g.bodies().iter().flat_map(|b| &b.list) { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "valley {seed}, tick {t}: body {}'s books", b.id) }
        assert_eq!(sim.first_impossible(), None, "valley {seed}, tick {t}");
    }
}

#[test]
fn what_people_let_go_far_off_is_kept() {
    let n = std::env::var("FAR").ok().and_then(|n| n.parse().ok()).unwrap_or(4);
    let mut sum = Tally::default();
    for seed in 1..=n { play(seed, &mut sum) }
    eprintln!("{n} valleys: {sum:?}");
    assert!(sum.bled > 0 && sum.relieved > 0, "{sum:?}");
}
