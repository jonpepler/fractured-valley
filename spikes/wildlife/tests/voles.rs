//! With nothing hunting them, voles peak near the measured densities they are set from: rough grass
//! toward Kielder's lowest cycle peak of 165 a hectare (Lambin et al. 2025), meadow near 86 small
//! mammals a hectare in cut Swiss grassland (Aschwanden et al. 2007). Births once met deaths at
//! 41 % of capacity, and rough grass never held more than 71.
use fv_wildlife::drivers::Grazer;
use fv_wildlife::sim::Sim;

#[test]
fn voles_peak_near_measured_densities() {
    let mut s = Sim::new(2, 48, 48);
    s.close_books();
    let mut b = Grazer;
    let mut peak = [0i64; 5];
    while s.day() < 730 {
        s.step(&mut b);
        if s.day() < 365 { continue; }
        let (mut mg, mut n) = ([0i64; 5], [0i64; 5]);
        for t in &s.valley.tiles { mg[t.hab as usize] += t.voles; n[t.hab as usize] += 1; }
        // Voles a hectare: 7.5 g dry each, 64 m2 a tile.
        for h in 0..5 { if n[h] > 0 { peak[h] = peak[h].max(mg[h] * 10_000 / (7_500 * 64 * n[h])); } }
    }
    println!("peak voles a hectare: water, meadow, rough, scrub, wood {peak:?}");
    assert!((130..=200).contains(&peak[2]), "rough grass {}", peak[2]);
    assert!((70..=100).contains(&peak[1]), "meadow {}", peak[1]);
}

/// Hunting that takes less than would have died anyway doesn't thin the voles, wherever the hunter
/// takes them: half a day's natural deaths, all from a few tiles, every day for a summer.
#[test]
fn a_modest_take_stands_in_for_natural_deaths() {
    let run = |hunted: bool| {
        let mut s = Sim::new(2, 48, 48);
        s.close_books();
        let mut b = Grazer;
        let mut day = s.day();
        while s.day() < 270 {
            s.step(&mut b);
            if !hunted || s.day() == day || s.day() < 90 { continue; }
            day = s.day();
            let mut want = s.valley.tiles.iter().map(|t| t.voles).sum::<i64>() / 200;
            let n = s.valley.tiles.len();
            for k in 0..n {
                if want == 0 { break; }
                let t = &mut s.valley.tiles[(k + day as usize * 37) % n];
                let e = (t.voles / 2).min(want);
                t.voles -= e; t.vole_taken += e; want -= e;
                s.valley.air += e; s.valley.books.heat_out += e * fv_wildlife::units::Sub::Lean.energy();
            }
        }
        s.valley.tiles.iter().map(|t| t.voles).sum::<i64>()
    };
    let (free, hunted) = (run(false), run(true));
    println!("voles at the end of September: unhunted {} g, hunted {} g", free / 1000, hunted / 1000);
    assert!(hunted * 100 >= free * 90, "{hunted} of {free}");
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): voles have good and bad years. On 25 km2 of farmland in southern
/// England they ran a four-year cycle whose peaks were 14 times its lows (Tapper 1979 [S, abstract]). Ours come back to the same number
/// each spring, and hunters take only voles that would have died anyway, so no cycle can come from them. How far they should swing in a
/// valley like this isn't settled; twofold is the least that would count as good and bad years [U].
#[test]
#[should_panic(expected = "every year is the same for voles")]
fn voles_have_good_and_bad_years() {
    let mut s = Sim::new(2, 48, 48);
    s.close_books();
    let mut b = Grazer;
    // (The most there are in each of five years, the first left out.)
    let mut most = [0i64; 6];
    while s.day() < 6 * 365 {
        s.step(&mut b);
        let y = (s.day() / 365).min(5) as usize;
        most[y] = most[y].max(s.valley.tiles.iter().map(|t| t.voles).sum::<i64>() / 1_000);
    }
    let (lo, hi) = (*most[1..].iter().min().unwrap(), *most[1..].iter().max().unwrap());
    println!("the most voles each year (g): {:?}", &most[1..]);
    assert!(hi >= lo * 2, "every year is the same for voles: {lo} to {hi} g at the peak");
}

/// Rabbits that die of disease, cold or age leave carcasses for foxes to find. Now their matter goes straight into the ground: in a January under
/// snow, about 300 g dry a day in 2.56 km², where the four foxes there needed about 600 g and starved. Some die in their burrows, out of reach:
/// how many is to be found.
///
/// Known gap, expected to fail: `fv-soak/known-gaps/wo26-wildlife.tsv`.
#[test]
#[should_panic(expected = "no rabbit that died left a carcass")]
fn rabbits_that_die_leave_carcasses() {
    let mut s = fv_wildlife::sim::Sim::new(5, 100, 100);
    s.close_books();
    let rabbits = |s: &fv_wildlife::sim::Sim| s.valley.tiles.iter().map(|t| t.rabbits).sum::<i64>();
    // January, before they breed: with no hunter about, all that goes has died.
    let before = rabbits(&s);
    let mut found = 0;
    let mut nobody = fv_wildlife::brain::MindBrain::new();
    for _ in 0..20 { for _ in 0..fv_wildlife::units::DAY { s.step(&mut nobody); } found = found.max(s.valley.carcasses.len()); }
    let died = (before - rabbits(&s)) / fv_wildlife::world::RABBIT_MG;
    println!("{died} rabbits died in 20 days; carcasses seen {found}");
    assert!(died >= 5, "too few died to tell: {died}");
    assert!(found > 0, "no rabbit that died left a carcass");
}

/// Rabbits go hungry when deep snow covers the grass: they scrape through a little, turn to bark and twigs, and lose weight. Now they graze through
/// any depth, so the winter of 1962/63 kills none of them, and foxes find none.
///
/// Known gap, expected to fail: `fv-soak/known-gaps/wo26-wildlife.tsv`.
#[test]
#[should_panic(expected = "deep snow takes nothing from the rabbits")]
fn deep_snow_starves_rabbits() {
    use fv_wildlife::climate::Winter;
    let january = |winter: Winter| {
        let mut s = Sim::new(5, 100, 100);
        s.sw.winter = winter;
        // 1 January 1963, with 22 to 35 cm lying for the four weeks after it.
        s.tick += 365 * fv_wildlife::units::DAY;
        s.close_books();
        let mut nobody = fv_wildlife::brain::MindBrain::new();
        for _ in 0..28 * fv_wildlife::units::DAY { s.step(&mut nobody); }
        s.valley.tiles.iter().map(|t| t.rabbits).sum::<i64>() / 1_000_000
    };
    let (bare, snow) = (january(Winter::None), january(Winter::Lyneham));
    println!("rabbits after January: {bare} kg on bare ground, {snow} kg under snow");
    assert!(bare > 0, "no rabbits to tell by");
    assert!(snow < bare, "deep snow takes nothing from the rabbits");
}
