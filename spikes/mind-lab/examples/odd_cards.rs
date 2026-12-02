use fv_mind_lab::habits::{card, english, lang};
fn main() {
    let odd = [
// 1: E::If inside a put value, nested S::If, reversed event order
r#"(habit "odd1"
  (when any hunger thirst)
  (slot a (key place) last tick 8)
  (slot b (key) (votes 2) place 1)
  (observe (if (and (= act eat) (= kind did)) (put a (place) (if (< tick 100) tick 0) 1))
           (if (= kind seen) (if (= who 3) (put b () place 5))))
  (ask (if (< (- tick (get a (place) at)) 30) (top b () 1) (if (= tod 2) (top a (place) 1) (val none))))
  (push 500)
  (expect did eat 50))"#,
// 2: E::If in a key and in a get key
r#"(habit "odd2"
  (when all evening)
  (slot c (key place) (votes 2) place 8)
  (observe (if (= kind did) (put c ((if (= act 1) place 0)) place 1)))
  (ask (top c ((if (< tod 2) place 0)) 1))
  (push 300))"#,
];
    for (i, s) in odd.iter().enumerate() {
        let d = match lang::parse(s) { Ok(d) => d, Err(e) => { println!("odd{} parse error: {e}", i + 1); continue } };
        println!("== {}", d.name);
        for st in english::statements(&d) { println!("  {st}"); }
        let ds = card::decisions(&d);
        println!("  decisions found: {}", ds.len());
        for x in &ds { println!("   [{}] if {} -> {} | else {}", x.part, x.cond, x.then, x.otherwise); }
        let env = vec![&d];
        let c = card::card(&d, &env, None);
        println!("  card bytes {}", c.len());
    }
}
