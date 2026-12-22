//! Diagnosis (WO26): what a long-run checkpoint holds: stats, foxes, obituaries, vole field.
//! `diag_ckpt FILE...`
use fv_wildlife::save::load_run;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    for p in std::env::args().skip(1) {
        let (s, b) = load_run(&std::fs::read(&p).unwrap()).unwrap();
        println!("== {p}: day {} doy {} hash {:016x}", s.day(), s.doy(), s.state_hash());
        println!(" births {:?} deaths[h,a,k,l] {:?} arrived {:?} left {:?} kills {:?}", s.stats.births, s.stats.deaths, s.stats.arrived, s.stats.left, s.stats.kills);
        for a in s.animals.iter().filter(|a| a.sp == FOX_I) {
            println!(" fox {} {} age {} d lean {}‰ fat {} mg cond {} at ({},{}) m preg {} mother {:?} intent {:?}", a.id, if a.female {"F"} else {"M"}, a.age_d(s.tick), a.lean*1000/FOX.lean_mg, a.fat, a.condition(), a.x/100, a.y/100, a.preg_n, a.mother, a.intent);
        }
        let foxes: Vec<_> = s.animals.iter().filter(|a| a.sp == FOX_I).collect();
        for i in 0..foxes.len() { for j in i+1..foxes.len() { println!("  dist {}-{} = {} m", foxes[i].id, foxes[j].id, dist(foxes[i].x, foxes[i].y, foxes[j].x, foxes[j].y)/100); } }
        for (id, c, why) in &b.obits { println!(" obit {id} {c:?} {why}"); }
        let mut per = [(0i64, 0i64); 5];
        for t in &s.valley.tiles { let h = t.hab as usize; per[h].0 += t.voles; per[h].1 += 1; }
        let tot: i64 = per.iter().map(|p| p.0).sum();
        let ins: i64 = s.valley.tiles.iter().map(|t| t.insects).sum();
        let above = s.valley.tiles.iter().filter(|t| t.voles > FOX.bite_mg / 4).count();
        println!(" voles {:.1} kg dry ({:.0} fox-days) per hab {:?} tiles>GUD {} insects {:.1} kg", tot as f64/1e6, tot as f64/200_000.0, per.iter().map(|p| (p.1, p.0/p.1.max(1))).collect::<Vec<_>>(), above, ins as f64/1e6);
        let car: Vec<String> = s.valley.carcasses.iter().map(|c| format!("{}:{}g", ALL[c.species as usize].name, c.body.total()/1000)).collect();
        println!(" carcasses {} {:?}", car.len(), car);
    }
}
