//! A hungry fox and a hidden fawn: it finds and kills some, not all, and
//! does drive foxes off (`Sim::doe_drives_off`). That a doe close by saves more than one 140 m off is printed,
//! not checked: 24 trials are too few to tell 6 from 9.
use fv_wildlife::{brain::MindBrain, sim::Sim, species::*, units::*};

/// Fawns killed in a day, of `n`, each with a hungry fox set down 15 m off and its doe `doe_cm` away; and how
/// often a doe drove a fox off.
fn killed(n: u64, doe_cm: i32) -> (u32, u32) {
    let (mut dead, mut driven) = (0, 0);
    for seed in 0..n {
        let mut s = Sim::new(seed, 40, 40);
        let (x, y) = (16_000, 16_000);
        let doe = s.place(ROE_I, true, 800, x + doe_cm, y);
        let fawn = s.place(ROE_I, false, 5, x, y);
        let fox = s.place(FOX_I, false, 500, x + 1_500, y);
        let i = s.index_of(fawn).unwrap();
        s.animals[i].mother = Some(doe);
        // Hungry: at two fifths of the fat it was placed with.
        let i = s.index_of(fox).unwrap();
        let gone = s.animals[i].fat * 6 / 10;
        s.animals[i].fat -= gone; s.valley.air += gone; s.valley.books.heat_out += gone * Sub::Fat.energy();
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        for _ in 0..DAY { s.step(&mut b); }
        dead += s.diag.life.iter().any(|e| e.id == fawn && e.cause == Some(fv_wildlife::sim::Cause::Killed)) as u32;
        driven += s.diag.driven_off;
    }
    (dead, driven)
}

#[test]
fn foxes_take_some_hidden_fawns_and_does_save_some() {
    let n = 24;
    // 140 m is inside the 50-150 m a doe usually keeps from her fawn's bed (Jarnemo's thesis).
    let ((near, by_near), (far, _)) = (killed(n, 300), killed(n, 14_000));
    println!("of {n}: {near} killed with the doe 3 m off, {far} with her 140 m off; driven off {by_near} times with her near");
    for k in [near, far] { assert!(k > 0 && (k as u64) < n * 3 / 4, "{k} of {n} killed"); }
    assert!(by_near > 0, "no doe drove a fox off");
}
