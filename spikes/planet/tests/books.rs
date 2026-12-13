//! The gate's books: over a simulated year, every tick, the energy books are
//! exact with sunlight absorbed and infrared to space the only open terms;
//! water and air are exact with no open terms; nothing goes negative.
use planet::*;

#[test]
fn books_exact_every_tick_for_a_year() {
    let mut p = Planet::new(Params::new(7));
    let (e0, w0, a0) = (p.energy(), p.water(), p.air());
    let mut ke_heat = 0i128;
    for _ in 0..YEAR * p.tpd() {
        p.step();
        ke_heat += p.out.ke.iter().map(|&x| x as i128).sum::<i128>();
        assert_eq!(p.energy() - e0, p.sun_total - p.olr_total, "energy gap at tick {}", p.s.tick);
        assert_eq!(p.water(), w0, "water gap at tick {}", p.s.tick);
        assert_eq!(p.air(), a0, "air gap at tick {}", p.s.tick);
        assert_eq!(p.first_impossible(), None, "tick {}", p.s.tick);
    }
    assert_eq!(ke_heat, p.ke_total);
    eprintln!("year: sunlight in {} J, infrared out {} J (both per m² summed over cells); heat → kinetic {} J (internal)", p.sun_total, p.olr_total, p.ke_total);
}
