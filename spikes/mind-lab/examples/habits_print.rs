//! Habits S1: print each S1 habit, its English, its sizes and bounds, and write a gallery of
//! cards from the descriptions alone (`out/habits/cards.html`).
use fv_mind_lab::habits::{card, cost, english, kit, lang};
fn main() {
    // (Habits S3) S1's habits in felt units first.
    for src in kit::S1F { let d = kit::load(src); let e: Vec<lang::Desc> = kit::S1F.iter().map(|s| kit::load(s)).collect(); let env: Vec<&lang::Desc> = e.iter().collect(); assert_eq!(&lang::parse(&d.to_string()).unwrap(), &d); assert_eq!(&lang::Desc::decode(&d.encode()).unwrap(), &d); println!("== {} (felt; {} bytes; ask bound {})", d.name, d.size(), cost::bound(&d, &env).ask); for s in english::statements(&d) { println!("  {s}"); } }
    let all: Vec<lang::Desc> = kit::S1.iter().chain(kit::FOUNDATION.iter()).chain(kit::SCHEDULES.iter()).chain(kit::PLAY.iter()).chain([kit::GO_FIND, kit::MAKER].iter()).map(|s| kit::load(s)).collect();
    let env: Vec<&lang::Desc> = all.iter().collect();
    for d in &all {
        let b = cost::bound(d, &env);
        assert_eq!(&lang::parse(&d.to_string()).unwrap(), d);
        assert_eq!(&lang::Desc::decode(&d.encode()).unwrap(), d);
        println!("== {} ({} bytes; bounds ask {} observe {} forget {})", d.name, d.size(), b.ask, b.observe, b.forget);
        for s in english::statements(d) { println!("  {s}"); }
    }
    std::fs::create_dir_all("out/habits").unwrap();
    let cards: Vec<String> = all.iter().map(|d| card::card(d, &env, None)).collect();
    std::fs::write("out/habits/cards.html", card::page("Habit cards", "<p>Every habit in the kit, drawn the same way.</p>", &cards)).unwrap();
}
