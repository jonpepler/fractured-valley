//! Diagnosis (WO26): hours each species' full-fat adult has before starving (`brain::hours_left`)
//! against `HARM_H`, and the hunger `sense` reports for it with an empty and a full gut.
use fv_wildlife::brain::{hours_left, HARM_H};
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
fn main() {
    let mut s = Sim::new(1, 16, 16);
    for sp in 0..4u8 { s.place(sp, true, ALL[sp as usize].mature_d + 100, 100, 100); }
    for a in s.animals.iter_mut() {
        let sp = a.species();
        for (lbl, fat) in [("half fat", sp.fat_max_mg / 2), ("full fat", sp.fat_max_mg)] {
            a.fat = fat;
            let h = hours_left(a);
            let hunger = if h < HARM_H { 1000 + (HARM_H - h.max(0)) * 1000 / HARM_H } else { -1 };
            println!("{:10} {lbl}: hours_left {h:4} (HARM_H {HARM_H}) -> hunger forced to {hunger} (−1 = not forced); burn {} mJ/tick", sp.name, sp.burn_mj_tick(a.lean));
        }
        // Gut throughput at full gut and intake needed.
        let pass = sp.gut_mg * 693 / 1000 / sp.gut_half_ticks;
        let need = sp.burn_mj_tick(a.lean) * 1000 / (Sub::Plant.energy() * sp.assim_plant.max(sp.assim_meat));
        println!("    gut {} mg bite {} mg/tick: full-gut passage {} mg/tick, need at rest {:.2} mg/tick; gut at which passage = need {} mg", sp.gut_mg, sp.bite_mg, pass, need as f64, need * sp.gut_half_ticks * 1000 / 693);
    }
    let _ = TICK_S;
}
