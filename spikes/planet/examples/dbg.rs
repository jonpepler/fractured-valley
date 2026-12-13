use planet::*;
fn main() {
    let mut p = Planet::new(Params::new(7));
    let c = 2187;
    for t in 0..8 {
        let d = p.temps();
        let s = &p.s;
        let umax = s.u1.iter().chain(&s.u2).chain(&s.v1).chain(&s.v2).map(|x| x.abs()).max().unwrap();
        println!("t{t} m1 {} m2 {} T1 {} T2 {} Ts {} u1 {} v1 {} u2 {} v2 {} umax {} land {} zs {}", s.m1[c], s.m2[c], d.t1[c], d.t2[c], d.ts[c], s.u1[c], s.v1[c], s.u2[c], s.v2[c], umax, p.f.land[c], p.f.zs[c]);
        p.step();
    }
}
