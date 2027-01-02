//! Do sounds follow their causes? Three tables, as CSV: a voice's pitch and tube
//! against the body's size, a foot's loudness against the energy it brings, and
//! its brightness against how hard the ground is.
use fv_body::body::Build;
use fv_sound::ground::Ground;
use fv_sound::tread::{Limb, Sole};
use fv_sound::voice::{Airway, SPEAKING};
use fv_sound::material;
use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};

fn main() {
    println!("who,height_m,folds_mm,string_hz,talks_at_hz,shouts_at_hz,tube_mm,first_ring_hz,quarter_wave_hz");
    let show = |who: &str, b: Build, man: bool| {
        let a = Airway::of_person(b.height, man);
        let middle = |db| { let u = Utterance::new(1, None, 1, Meaning::of(Intent::Tell, Topic::Nothing), Manner::plain(db)); let mut v: Vec<i32> = fv_sound::mumble::say(&u, &a).iter().map(|f| f.dhz).collect(); v.sort_unstable(); v[v.len() / 2] as f64 / 10.0 };
        let fv_sound::voice::Source::Folds(um) = a.source;
        println!("{who},{:.2},{:.1},{:.0},{:.0},{:.0},{:.0},{},{:.0}", b.height as f64 / 1e6, um as f64 / 1e3, a.pitch(SPEAKING as f64, 0.0), middle(60), middle(82), a.tract_um as f64 / 1e3, a.rings(500, 1000)[0], 350.0 / (4.0 * a.tract_um as f64 * 1e-6));
    };
    for age in [2u8, 4, 6, 8, 10, 12, 14] { show(&format!("girl {age}"), Build::child(true, age), false); show(&format!("boy {age}"), Build::child(false, age), false) }
    show("woman", Build::WOMAN, false);
    show("man", Build::MAN, true);

    let subs = fv_core::world::World::new(8, 8, 8, 1, fv_core::units::celsius(15)).subs;
    let soil = Ground::soil(&subs, 150);
    println!("\nwho,kg,speed_m_s,brought_j,heard_nj");
    for (who, s) in [("man", Sole::person(65.0, 1.64)), ("girl of 6", Sole::person(18.0, 1.12)), ("deer", Sole::animal(25.0, 4.0, false)), ("hare", Sole::animal(3.5, 4.0, false)), ("vole", Sole::animal(0.025, 4.0, false))] {
        for v in [0.2, 0.4, 0.8, 1.6] {
            let l = s.heel.unwrap_or(s.ball);
            let b = l.land(&soil, v, true, None).and_then(|l| l.tell(0, 0)).expect("it lands");
            println!("{who},{:.4},{v},{:.6},{:.4}", l.kg, 0.5 * l.kg * v * v, (b.click.pj + b.thump.pj) as f64 / 1e3);
        }
    }

    println!("\nfoot,ground,gives_at_kpa,touch_ms,centre_hz");
    let rock = Ground::bare(fv_core::substance::STONE, material::of(fv_core::substance::STONE, &subs, 0));
    for (what, limb, speed) in [("bare heel", Sole::person(65.0, 1.64).heel.unwrap(), 0.6), ("deer's horn", Sole::animal(25.0, 4.0, true).hoof.unwrap(), 0.4)] {
        for (on, g) in [("soil 30 % water", Ground::soil(&subs, 300)), ("soil 25 % water", Ground::soil(&subs, 250)), ("soil 15 % water", Ground::soil(&subs, 150)), ("soil 6 % water", Ground::soil(&subs, 60)), ("rock", rock)] {
            let l: Limb = limb;
            let b = l.land(&g, speed, true, None).and_then(|l| l.tell(0, 0)).expect("it lands");
            println!("{what},{on},{:.0},{:.2},{:.0}", g.pack.map_or(130_000.0, |p| p.give / 1e3), b.click.us as f64 / 1e3, 1e6 / b.click.us as f64);
        }
    }
}
