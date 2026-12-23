//! Grows trees in the nursery and caches them on disk, for workers who want
//! a grown tree in their world without growing the world for decades
//! (`Flora::transplant`, `fv_plants::nursery`).
//!
//!   cargo run --release -p fv-plants --example nursery -- [DIR] [--years 10,20] [--species oak,birch,hazel,spruce] [--seed 1] [--bare]
//!
//! Writes `DIR/<species>-<years>y-s<seed>.fvgrown` (default DIR `nursery-cache`);
//! a file already there is read instead of grown again. `--bare` lifts the
//! trees on 1 March, without leaves, for a world that starts before spring
//! (`…-bare.fvgrown`); without it they are lifted at midsummer, in leaf.

use fv_plants::nursery::{self, Grown};
use fv_plants::species::SPECIES;
use std::time::Instant;

fn main() {
    let mut dir = String::from("nursery-cache");
    let mut years: Vec<u32> = vec![10, 20];
    let mut names: Vec<String> = ["oak", "birch", "hazel", "spruce"].iter().map(|s| s.to_string()).collect();
    let mut seed = 1u64;
    let mut bare = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--years" => years = args.next().expect("--years N,M").split(',').map(|s| s.parse().expect("years")).collect(),
            "--species" => names = args.next().expect("--species a,b").split(',').map(|s| s.to_string()).collect(),
            "--seed" => seed = args.next().expect("--seed N").parse().expect("seed"),
            "--bare" => bare = true,
            _ => dir = a,
        }
    }
    std::fs::create_dir_all(&dir).expect("cache directory");
    for name in &names {
        let species = SPECIES.iter().position(|s| s.name == name).unwrap_or_else(|| panic!("no species {name}")) as u8;
        for &y in &years {
            let path = format!("{dir}/{name}-{y}y-s{seed}{}.fvgrown", if bare { "-bare" } else { "" });
            let s = Instant::now();
            let (g, how) = match std::fs::read(&path).ok().and_then(|b| Grown::decode(&b)) {
                Some(g) => (g, "cached"),
                None => {
                    let g = if bare { nursery::grow_bare(species, y, seed) } else { nursery::grow(species, y, seed) };
                    std::fs::write(&path, g.encode()).expect("write");
                    (g, "grown")
                }
            };
            let st = g.stats;
            println!("{name} {y}y ({how} in {:.1} s): height {:.1} m, dbh {} mm, wood {:.2} kg, leaves {:.2} kg, roots {:.2} kg, reserve {:.2} kg, {} tissue cells, {} root cells, alive {}, {} B → {path}",
                s.elapsed().as_secs_f64(), st.height_cells as f64 / 10.0, st.dbh_mm, st.wood as f64 / 1e9, st.leaves as f64 / 1e9,
                st.roots as f64 / 1e9, st.reserve as f64 / 1e9, g.cells.len(), g.roots.len(), g.tree.alive, g.encode().len());
        }
    }
}
