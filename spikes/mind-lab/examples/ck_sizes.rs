//! Where a checkpoint's bytes go: `cargo run --release --example ck_sizes -- run-dir/ck-000360.bin [...]`.
use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::long::checkpoint::load;
fn size<T: Ck>(x: &mut T) -> usize { let mut c = Cx::writer(); x.ck(&mut c); c.buf.len() }
fn main() {
    for f in std::env::args().skip(1) {
        let b = std::fs::read(&f).unwrap();
        let mut l = load(&b).unwrap_or_else(|e| panic!("{f}: {e}"));
        let v = &mut l.valley;
        let n = v.folk.len();
        let mut parts: Vec<(&str, usize)> = vec![("world", size(&mut v.w)), ("animals", size(&mut v.beasts) + size(&mut v.deer_minds) + size(&mut v.fox_minds))];
        let mut add = |k: &'static str, s: usize| match parts.iter_mut().find(|p| p.0 == k) { Some(p) => p.1 += s, None => parts.push((k, s)) };
        for p in v.folk.iter_mut() {
            let m = &mut p.m;
            add("mind: overlay (links, values)", size(&mut m.store));
            add("mind: last report", size(&mut m.last));
            add("mind: episodes", size(&mut m.episodes));
            add("mind: expectations", size(&mut m.expect));
            add("mind: dormant nodes", size(&mut m.cold));
            add("mind: buffered senses", size(&mut m.buffered));
            let whole = size(&mut p.m);
            add("mind: the rest", 0);
            let _ = whole;
            if let Some(s) = p.s5.as_mut() {
                add("stage 5: models of others", size(&mut s.models));
                add("habits (grown and written)", size(&mut s.big));
                add("chains (episodes, tallies, grower)", size(&mut s.chains));
                add("stage E (clear, distance, clock, mimic)", size(&mut s.clear) + size(&mut s.distance) + size(&mut s.clock) + size(&mut s.mimic));
            }
            add("hunting layer", size(&mut p.hunt));
            add("told, notes, relations, heard", size(&mut p.told) + size(&mut p.rel) + size(&mut p.heard_buf) + size(&mut p.notes));
        }
        let folk = size(&mut v.folk);
        let named: usize = parts.iter().skip(2).map(|p| p.1).sum();
        if let Some(p) = parts.iter_mut().find(|p| p.0 == "mind: the rest") { p.1 = 0; }
        println!("{f}: {} bytes, {n} people, {} a person (all of a person's state {} a person; the rest of person and mind {} a person)", b.len(), b.len() / n, folk / n, (folk - named) / n);
        for (k, s) in &parts { if *s > 0 { println!("  {k:<45} {:>8} bytes{}", s, if k.starts_with("world") || k.starts_with("animals") { String::new() } else { format!("  ({} a person)", s / n) }); } }
    }
}
