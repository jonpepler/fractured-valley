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

/// Rabbits that die of disease, cold or age leave carcasses for foxes to find: about half of them (`world::RABBIT_SURFACE_PM`), each a whole
/// rabbit's mass and taken from the ones living there, so no more go than did before, and nothing is made twice. (All of it once went straight
/// into the ground: in a January under snow, about 300 g dry a day in 2.56 km², where the four foxes there needed about 600 g and starved.)
#[test]
fn rabbits_that_die_leave_carcasses() {
    use fv_wildlife::{units::{Sub, DAY, YEAR}, world::{RABBIT_BODY, RABBIT_MG}};
    let rabbits = |s: &Sim| s.valley.tiles.iter().map(|t| t.rabbits).sum::<i64>();
    // Four valleys together: about 17 bodies in one, so chance alone moves one's share by a fifth. (Over 40, 11.4 % died and half lay above ground.)
    let (mut before, mut left, mut lying, mut bodies) = (0, 0, 0, 0);
    let mut last = None;
    for seed in 5..=8 {
        let mut s = Sim::new(seed, 200, 200);
        s.close_books();
        let mut nobody = fv_wildlife::brain::MindBrain::new();
        // January, before they breed: with no hunter about, all that goes has died.
        before += rabbits(&s);
        let mut seen = std::collections::BTreeMap::new();
        for _ in 0..30 {
            for _ in 0..DAY { s.step(&mut nobody); }
            for c in s.valley.carcasses.iter().filter(|c| c.species == RABBIT_BODY) { seen.entry(c.id).or_insert(c.start); assert!(c.died >= s.tick - YEAR); assert_eq!(c.body.get(Sub::Fat), 0); }
        }
        left += rabbits(&s);
        lying += seen.values().sum::<i64>();
        bodies += seen.len();
        assert!(seen.values().all(|&m| m <= RABBIT_MG));
        assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
        last = Some((s, nobody));
    }
    let died = before - left;
    let share = died as f64 / before as f64;
    println!("{} kg of {} died in 30 days ({share:.3}); {bodies} carcasses, {} kg", died / 1_000_000, before / 1_000_000, lying / 1_000_000);
    // 4 per mille a day (`RABBIT_DEATH_PM`), whichever way they go: 11.3 % in 30 days.
    assert!((0.10..0.13).contains(&share), "as many die as before: {share:.3}");
    assert!((0.35..0.65).contains(&(lying as f64 / died as f64)), "about half lie above ground: {lying} of {died} mg");
    let (s, nobody) = last.unwrap();
    // One is drawn about 40 cm long, and it is still a rabbit after saving.
    let c = s.valley.carcasses.iter().find(|c| c.species == RABBIT_BODY && c.start == RABBIT_MG).expect("a whole one");
    let cm = fv_wildlife::draw::carcass_figure(&s, c).size * fv_wildlife::draw::CELL_CM;
    assert!((36.0..46.0).contains(&cm), "{cm} cm long");
    let (back, _) = fv_wildlife::save::load_run(&fv_wildlife::save::save_run(&s, &nobody)).unwrap();
    assert_eq!(back.valley.carcasses.iter().filter(|c| c.species == RABBIT_BODY).count(), s.valley.carcasses.iter().filter(|c| c.species == RABBIT_BODY).count());
}

/// Deep snow starves rabbits: with the grass covered they live on twigs and bark, and 24 in a thousand more die each day (`world::RABBIT_SNOW_DEATH_PM`).
/// (They once grazed through any depth, so the winter of 1962/63 killed none, and foxes found none.)
#[test]
fn deep_snow_starves_rabbits() {
    use fv_wildlife::{climate::Winter, units::DAY, world::RABBIT_BODY};
    let january = |winter: Winter| {
        let mut s = Sim::new(5, 200, 200);
        s.sw.winter = winter;
        // 1 January 1963, with 12 to 35 cm lying for the four weeks after it.
        s.tick += 365 * DAY;
        s.close_books();
        let mut nobody = fv_wildlife::brain::MindBrain::new();
        let mut dead = std::collections::BTreeSet::new();
        for _ in 0..28 {
            for _ in 0..DAY { s.step(&mut nobody); }
            dead.extend(s.valley.carcasses.iter().filter(|c| c.species == RABBIT_BODY).map(|c| c.id));
        }
        assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
        (s.valley.tiles.iter().map(|t| t.rabbits).sum::<i64>() as f64 / 1e6, dead.len())
    };
    let ((bare, few), (snow, many)) = (january(Winter::None), january(Winter::Lyneham));
    println!("rabbits after January: {bare:.0} kg and {few} carcasses on bare ground, {snow:.0} kg and {many} under snow");
    // Four weeks at 24 per mille leave 0.51 of what there would have been.
    assert!((0.47..0.56).contains(&(snow / bare)), "deep snow leaves {:.2} of the rabbits", snow / bare);
    assert!(many > 4 * few, "and their bodies lie about: {many}, against {few}");
}

/// Rabbits grow thin under snow: Dutch dune adults lost 225 g of about 1,700 from December to February, 36 days of it under snow (Drees 1988). Now
/// the field keeps mass and not numbers, so those that live are as heavy as ever, and their bodies feed a fox as much.
///
/// Known gap, expected to fail: `fv-soak/known-gaps/wo26-wildlife.tsv`.
#[test]
#[should_panic(expected = "rabbits keep their weight through the snow")]
fn rabbits_grow_thin_under_snow() {
    use fv_wildlife::{climate::Winter, units::DAY, world::RABBIT_BODY};
    let mut s = Sim::new(5, 200, 200);
    s.sw.winter = Winter::Lyneham;
    s.tick += 365 * DAY;
    s.close_books();
    let mut nobody = fv_wildlife::brain::MindBrain::new();
    // The heaviest that died in the last three days, by when: 1 to 28 January 1963.
    let mut heaviest = |days: u32| {
        for _ in 0..days * DAY { s.step(&mut nobody); }
        s.valley.carcasses.iter().filter(|c| c.species == RABBIT_BODY && s.tick - c.died <= 3 * DAY).map(|c| c.start).max().expect("some died")
    };
    let (first, last) = (heaviest(3), heaviest(25));
    println!("the heaviest dead rabbit: {} g in the first days, {} g after four weeks", first / 1000, last / 1000);
    assert!(last * 100 <= first * 95, "rabbits keep their weight through the snow: {first} mg, then {last} mg");
}

/// Dead rabbits are gone within days, foxes or none: other scavengers take 34 g dry a day in winter and 47 in summer (`world::SCAVENGED_MG_D`).
/// (Only foxes ate them once, and 77 to 131 lay in each of four valleys of 2.56 km² in late April 1963, months after the snow.)
#[test]
fn dead_rabbits_are_gone_within_days() {
    use fv_wildlife::{units::{Mass, Sub, DAY}, world::{RABBIT_BODY, RABBIT_MG}};
    // Days until a body laid out at the start of month `m` is gone.
    let lasts = |m: u32, grams: i64| {
        let mut s = Sim::new(5, 60, 60);
        for t in &mut s.valley.tiles { t.rabbits = 0; }
        s.tick += m * 30 * DAY;
        let id = s.valley.add_carcass(10_000, 10_000, RABBIT_BODY, 0, s.tick, true, s.tick, Mass::of(Sub::Lean, grams * 1000));
        s.close_books();
        let mut nobody = fv_wildlife::brain::MindBrain::new();
        let mut d = 0;
        while s.valley.carcasses.iter().any(|c| c.id == id) && d < 400 { for _ in 0..DAY { s.step(&mut nobody); } d += 1; }
        assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
        d
    };
    let got = [lasts(1, 210), lasts(5, 210), lasts(1, RABBIT_MG / 1000), lasts(1, 950), lasts(1, 30), lasts(1, 5)];
    println!("days a body lasts: 210 g dry in February {}, in June {}; a rabbit in February {}, a hare {}, a leveret of 30 g {}, a great tit {}", got[0], got[1], got[2], got[3], got[4], got[5]);
    assert!((6..=8).contains(&got[0]), "Daza et al. 2025: 6.3 days in winter, not {}", got[0]);
    assert!((4..=6).contains(&got[1]), "and 4.5 in summer, not {}", got[1]);
    assert!((9..=12).contains(&got[2]) && got[3] > 2 * got[2], "{got:?}");
    assert!((5..=8).contains(&got[4]) && (4..=8).contains(&got[5]), "a small body goes by the same share a day, not at one meal: {got:?}");
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): a body frozen hard lasts longer than a soft one. January 1963 froze
/// bodies through and laid 12-35 cm of snow on them, and here crows and the rest take as much of one as in a mild month.
#[test]
#[should_panic(expected = "a frozen body goes as fast as a soft one")]
fn frozen_bodies_last_longer_than_soft_ones() {
    use fv_wildlife::{climate::Winter, units::{Mass, Sub, DAY}, world::RABBIT_BODY};
    // Days until a dead hare laid out on 5 January 1963 is gone.
    let lasts = |winter: Winter| {
        let mut s = Sim::new(5, 60, 60);
        s.sw.winter = winter;
        for t in &mut s.valley.tiles { t.rabbits = 0; }
        s.tick += 369 * DAY;
        s.set_snow();
        let id = s.valley.add_carcass(10_000, 10_000, RABBIT_BODY, 0, s.tick, true, s.tick, Mass::of(Sub::Lean, 950_000));
        s.close_books();
        let mut nobody = fv_wildlife::brain::MindBrain::new();
        let mut d = 0;
        while s.valley.carcasses.iter().any(|c| c.id == id) && d < 400 { for _ in 0..DAY { s.step(&mut nobody); } d += 1; }
        d
    };
    let (hard, mild) = (lasts(Winter::Lyneham), lasts(Winter::None));
    println!("a dead hare from 5 January: gone in {hard} days in 1963's frost, {mild} in a mild winter");
    assert!((10..400).contains(&mild), "the body is fed on at all");
    assert!(hard > mild, "a frozen body goes as fast as a soft one: {hard} days and {mild}");
}

/// Two valleys without animals: in one, voles are taken thinly every day for two years, as much as two foxes living on nothing else would eat.
/// It ends with as many voles as the other: what hunters take stands in for deaths that were due anyway (`Valley::day`). In life some of it
/// must add to them; how much is not known here (Korpimäki & Krebs 1996, *BioScience* 46 [S, passages read]: only an experiment can tell).
///
/// Known gap, expected to fail: `fv-soak/known-gaps/wo26-wildlife.tsv`.
#[test]
#[should_panic(expected = "hunting costs the voles nothing")]
fn hunted_voles_are_fewer_than_unhunted_ones() {
    let after = |take: i64| {
        let mut s = fv_wildlife::sim::Sim::new(1, 100, 100);
        for d in 0..2 * 365u32 {
            let all: i64 = s.valley.tiles.iter().map(|t| t.voles).sum();
            for t in &mut s.valley.tiles { let e = (t.voles as i128 * take as i128 / all.max(1) as i128) as i64; t.voles -= e; t.vole_taken += e; }
            s.valley.day(d / 365, d % 365);
        }
        s.valley.tiles.iter().map(|t| t.voles).sum::<i64>()
    };
    // (296 g a day over 2.56 km2, in 0.64.)
    let (free, hunted) = (after(0), after(74_000));
    println!("voles after two years: {free} mg unhunted, {hunted} hunted");
    assert!(hunted * 100 < free * 98, "hunting costs the voles nothing: {hunted} mg against {free}");
}

/// Ground emptied of voles fills again from the ground beside it, soonest at its edge. Ours don't move: each tile breeds by itself, and nothing
/// comes in from over the valley's edge either, so a field hunted out fills no sooner beside a full one.
///
/// Known gap, expected to fail: `fv-soak/known-gaps/wo26-wildlife.tsv`.
#[test]
#[should_panic(expected = "no voles come in from next door")]
fn voles_come_back_from_the_ground_beside() {
    let mut s = fv_wildlife::sim::Sim::new(1, 60, 60);
    let w = s.valley.w as usize;
    let rough = s.valley.tiles.iter().map(|t| t.hab).max_by_key(|h| fv_wildlife::world::VOLE_K[*h as usize]).unwrap();
    for (i, t) in s.valley.tiles.iter_mut().enumerate() { t.hab = rough; t.voles = if i % w < 30 { 0 } else { fv_wildlife::world::VOLE_K[rough as usize] / 2 }; }
    for d in 90..150 { s.valley.day(0, d); }
    let col = |a: usize, b: usize| s.valley.tiles.iter().enumerate().filter(|(i, _)| (a..b).contains(&(i % w))).map(|(_, t)| t.voles).sum::<i64>();
    let (beside, far) = (col(25, 30), col(0, 5));
    println!("after 60 days: {beside} mg beside full ground, {far} far from it");
    assert!(beside * 10 > far * 12, "no voles come in from next door: {beside} mg beside full ground, {far} far from it");
}

/// A valley opens with the rabbits its ground settles at, in patches, not with a glut that takes years to go.
#[test]
fn rabbits_open_where_they_settle() {
    use fv_wildlife::{drivers::Grazer, sim::Sim, world::RABBIT_MG};
    let mut later = 0;
    let mut open = 0;
    for seed in 1..=3 {
        let mut s = Sim::new(seed, 120, 120);
        s.close_books();
        let sum = |s: &Sim| s.valley.tiles.iter().map(|t| t.rabbits).sum::<i64>();
        open += sum(&s);
        assert!(s.valley.tiles.iter().filter(|t| t.rabbits * 100 < s.valley.rabbit_k.iter().max().copied().unwrap()).count() * 10 > s.valley.tiles.len(), "no bare patches");
        while s.day() < 3 * 365 { s.step(&mut Grazer); }
        later += sum(&s);
    }
    println!("{} rabbits on the first January, {} on the fourth", open / RABBIT_MG, later / RABBIT_MG);
    assert!((open - later).abs() * 100 < later * 15);
}

/// And so do its plants, insects and voles: what stands on the opening day stands there three years later, give or take the year's crops.
#[test]
fn a_valley_opens_as_a_later_january_finds_it() {
    use fv_wildlife::{drivers::Grazer, sim::Sim};
    let sum = |s: &Sim| -> [i64; 6] { let t = |f: &dyn Fn(&fv_wildlife::world::Tile) -> i64| s.valley.tiles.iter().map(f).sum(); [t(&|t| t.veg[0]), t(&|t| t.veg[1]), t(&|t| t.veg[2]), t(&|t| t.veg[3]), t(&|t| t.insects), t(&|t| t.voles)] };
    let mut s = Sim::new(2, 120, 120);
    s.close_books();
    let open = sum(&s);
    while s.day() < 3 * 365 { s.step(&mut Grazer); }
    for ((name, a), b) in ["grass", "browse", "shoots", "bark", "insects", "voles"].iter().zip(open).zip(sum(&s)) {
        println!("{name}: {} kg on the first January, {} on the fourth", a / 1_000_000, b / 1_000_000);
        assert!(a > 0 && (a - b).abs() * 100 < b * 5, "{name}: {a} mg, {b} later");
    }
}
