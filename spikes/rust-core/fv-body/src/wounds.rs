//! Wounds on a body (WO24): what WO23's `fv-wounds` decides, done with matter.
//!
//! `fv-wounds` says how fast a wound bleeds, clots and heals, and when so much
//! blood is gone that a body goes down or dies. Here that blood leaves the body
//! and soaks into the ground ([`crate::Bodies::bleed`]), whoever is down falls
//! and lies there, and whoever dies of it is given to the caller as every
//! other death is.
//!
//! - **Who is hurt** is the caller's to say ([`crate::Bodies::wound`]). Only a hard
//!   landing hurts by itself, a person, an animal or a bird: its flesh ([`of_fall`]) and its
//!   bones (`bone`). Nothing is thrown for that: the same fall ends the same way.
//! - **Each second** ([`crate::HEAT_EVERY`]): the blood lost goes on the body's
//!   bill ([`Body::bleeds`]) and leaves in whole drops. What can't (rock all
//!   round, `bleed`) stays on it for good, and is written down
//!   ([`Body::unbled`]).
//! - **Down** ([`Faint::Down`]): a person collapses (`collapse`), an animal lies
//!   down, and one that has fallen stays where it is; it can do nothing it is
//!   asked ([`crate::Outcome::Refused`]). [`crate::Outcome::Down`] once it lies. With
//!   blood enough again it can, and gets up. Getting up
//!   is its mind's to choose ([`crate::Act::Stand`]) where that mind does
//!   ([`Rise::Chosen`]); others do by themselves, as from a fall.
//! - **Blood made good** comes from the water in its tissue, so the drier it is
//!   the slower ([`refill`]).
//! - **Dying** ([`Faint::Dying`]): it comes down if it hasn't, and
//!   [`crate::Outcome::Collapsed`] tells the caller to call [`crate::Bodies::die`].
//!   That is said once.
//!
//! Gaps: the weakness wounds leave ([`Body::weakness`]) slows nobody yet; the
//! blood `fv-wounds` counts as made good isn't grown back as tissue; a bird
//! that is down sits where it is; getting up from where it fell jumps to the
//! pose of one who has fallen; no figure was found for a hare's blood or a
//! bird's (a deer's is used); harm from falls ([`Body::harm`]) is kept beside this
//! and kills nobody by itself.

use crate::body::*;
use crate::{bleed::DROP, collapse, fresh_cells, walk, wild, Bodies, HEAT_EVERY};
use fv_core::sim::Sim;
pub use fv_wounds::{Cause, Depth, Site, Wound, Wounds};

/// Blood's mass, µg a µL \[U\]: 1.06 g a mL is the figure usually given.
pub const BLOOD: i64 = 1_060;

/// Whether its wounds have put a body down.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Faint { #[default] No, Down, Dying }

/// Whose blood figures a body goes by.
pub fn species(b: &Build) -> fv_wounds::Species {
    match b.plan {
        Plan::Biped => fv_wounds::HUMAN,
        // (A fox is short in the leg and no hare: `pose::coat` tells them so.)
        Plan::Quadruped(_) if *b == Build::FOX => fv_wounds::DOG,
        _ => fv_wounds::DEER,
    }
}

/// How fast it makes blood good, ‰ of the usual: all of it while it is short of
/// no water, none at [`DRY`] ‰ of its mass short \[U\].
pub fn refill(b: &Body) -> u32 {
    let dry = (b.build.mass as i128 * DRY as i128 / 1000).max(1);
    (1000 - (b.thirst as i128 * 1000 / dry).clamp(0, 1000)) as u32
}
/// Short of this much of its mass in water, ‰, it makes none. (Losing a third of
/// its blood itself leaves it short of about 7.)
pub const DRY: i64 = 20;

/// Its mass whole: its blood is a share of that, not of what is left of it.
fn grams(b: &Body) -> u32 { (b.build.mass / 1_000_000).clamp(1, u32::MAX as i64) as u32 }

/// The wound a landing with `harm` ‰ leaves, by a throw of 1000: worst first on
/// the legs, which meet the ground \[U\]. (A landing always gives 0, the legs: it is on them, `bone`.)
pub fn of_fall(harm: u32, coin: u32) -> Option<(Site, Depth)> {
    let depth = match harm { 0 => return None, 1..=99 => Depth::Bruise, 100..=399 => Depth::Cut, _ => Depth::Deep };
    let site = match coin % 1000 { 0..=549 => Site::Leg, 550..=749 => Site::Arm, 750..=864 => Site::Chest, 865..=914 => Site::Abdomen, _ => Site::Head };
    Some((site, depth))
}

impl Body {
    /// How much weaker its wounds make it, ‰ (`fv-wounds`).
    pub fn weakness(&self) -> u32 { self.wounds.weakness(grams(self), species(&self.build)) }
}

/// Whatever a body was eating, taking or drinking as it goes down is over, and told of: what is in its mouth it
/// swallows, what its hand has it keeps.
pub(crate) fn leave_off(b: &mut Body, out: &mut Vec<(u64, Outcome)>) {
    let had = match &b.mode {
        Mode::Eat(_) => crate::eat::stop(b),
        Mode::Take(_) => crate::eat::stop_take(b),
        Mode::Drink(_) => crate::drink::stop(b),
        _ => return,
    };
    out.push((b.id, Outcome::Interrupted));
    out.extend(had.map(|o| (b.id, o)));
}

impl Bodies {
    /// Body `id` is wounded. Whether a deep wound opens a big vessel is a throw
    /// of the world's dice. Returns the wound (for infection, say), or `None` if
    /// there is no such body.
    pub fn wound(&mut self, id: u64, cause: Cause, site: Site, depth: Depth, sim: &Sim) -> Option<Wound> {
        let w = &sim.world;
        let b = self.list.iter_mut().find(|b| b.id == id)?;
        let coin = fv_core::rng::hash(w.seed ^ 0x776f_756e_64, id, w.tick, b.wounds.list.len() as u64) % 1000;
        let g = grams(b);
        // (Its clock is in seconds.)
        Some(b.wounds.add(cause, site, depth, (w.tick / HEAT_EVERY) as u32, coin as u32, g))
    }

    /// After every tick's acts: landings hurt, and once a second wounds bleed.
    pub(crate) fn bleeding(&mut self, sim: &mut Sim, out: &mut Vec<(u64, Outcome)>) {
        let (tick, since) = (sim.world.tick, (sim.world.tick / HEAT_EVERY) as u32);
        for b in self.list.iter_mut() {
            let Some(l) = b.landed.filter(|l| l.tick == tick) else { continue };
            // (Nothing is thrown for it: what differs between two who fall alike was drawn at birth, `bone`. It is the legs that
            // meet the ground, of a fall.)
            let harm = out.iter().find_map(|o| match o { (id, Outcome::Fell { harm, .. }) if *id == b.id => Some(*harm), _ => None });
            let g = grams(b);
            if let Some((site, depth)) = of_fall(harm.unwrap_or(0), 0) {
                let coin = crate::bone::coin(b, 0);
                b.wounds.add(Cause::Fall, site, depth, since, coin, g);
            }
            crate::bone::breaks(b, &l, since, g);
        }
        // Nobody stands on a broken leg, or holds somebody.
        let holding: Vec<u64> = self.list.iter().filter(|b| !b.wounds.bears_weight() && matches!(&b.mode, Mode::Joint(j) if j.role != crate::joint::Role::Carried)).map(|b| b.id).collect();
        for id in holding {
            self.let_go(id, &sim.world);
            if let Some(b) = self.get_mut(id) { b.mode = Mode::Stand }
        }
        for b in self.list.iter_mut().filter(|b| !b.wounds.list.is_empty() && !b.wounds.bears_weight()) {
            let up = match &b.mode {
                Mode::Fall { .. } | Mode::Lie { .. } | Mode::Collapse(_) | Mode::Climb(_) | Mode::Joint(_) => false,
                Mode::Posture(p) => !p.posture.lying(),
                Mode::Rest(r) => !(r.settled() && r.posture == wild::Posture::Lie),
                _ => !wild::flying(b),
            };
            if !up { continue }
            (b.next, b.toward) = (None, None);
            leave_off(b, out);
            if !collapse::start(b, &sim.world, tick) { walk::stop(b, &sim.world); b.lift_feet(); b.mode = Mode::Lie { ticks: collapse::GETS_UP } }
        }
        if tick % HEAT_EVERY != 0 { return }
        let hurt: Vec<u64> = self.list.iter().filter(|b| b.faint == Faint::Down || !b.wounds.list.is_empty() || b.wounds.lost_ul > 0).map(|b| b.id).collect();
        for id in hurt {
            let b = self.get_mut(id).unwrap();
            let s = b.wounds.step(grams(b), species(&b.build), (HEAT_EVERY / 20) as u32, refill(b));
            // Healed, and all its blood back: nothing left to count.
            if b.wounds.list.is_empty() && b.wounds.lost_ul == 0 { b.wounds = Wounds::default() }
            b.bleeds += s.lost_ul as i64 * BLOOD;
            let due = b.bleeds / DROP * DROP;
            if due > 0 {
                let gone = self.bleed(id, due, sim).map_or(0, |d| d.mass);
                let b = self.get_mut(id).unwrap();
                b.bleeds -= due;
                b.unbled += due - gone;
            }
            let was = self.get_mut(id).unwrap().faint;
            match (was, s.dead, s.down) {
                (Faint::Dying, ..) => {}
                (_, true, _) => { self.collapse(id, sim); }
                (Faint::No, _, true) => self.goes_down(id, sim, out),
                (Faint::Down, _, false) => self.comes_to(id, sim),
                // (Its leg bears it again, where it lay down for that: who gets up by themself does.)
                (Faint::No, ..) if { let b = self.get_mut(id).unwrap(); b.rise == Rise::ByItself && matches!(b.mode, Mode::Collapse(_)) && b.can_rise() } => { self.act(id, crate::Act::Stand, sim); }
                _ => {}
            }
        }
    }

    /// It can't stay up.
    fn goes_down(&mut self, id: u64, sim: &mut Sim, out: &mut Vec<(u64, Outcome)>) {
        self.let_go(id, &sim.world);
        fresh_cells(sim);
        // (Getting up when it fainted, it is down again: its mind chooses anew.)
        if let Some(b) = self.get_mut(id) { if b.rise == Rise::Asked { b.rise = Rise::Chosen } }
        let w = &sim.world;
        let b = self.get_mut(id).unwrap();
        // One in the air comes to the ground first; a bird there falls.
        if wild::flying(b) { b.lift_feet(); b.mode = Mode::Fall { from_z: b.pos[2] } }
        if matches!(b.mode, Mode::Fall { .. } | Mode::Pounce(_)) && b.build.plan != Plan::Biped { return }
        b.faint = Faint::Down;
        // (`Down` is the end of what it was braking or turning for.)
        (b.next, b.toward) = (None, None);
        // (One who has fallen lies already: `Mode::Lie` waits.)
        if matches!(b.mode, Mode::Lie { .. }) { out.push((id, Outcome::Down)); return }
        leave_off(b, out);
        if collapse::start(b, w, w.tick) { return }
        if b.build.quad().is_some() {
            if !matches!(&b.mode, Mode::Posture(p) if p.posture.lying()) {
                wild::leave(b, w);
                walk::stop(b, w);
                wild::start(b, w, wild::Posture::Bedded);
                return;
            }
        } else if b.build.plan != Plan::Biped { walk::stop(b, w) }
        out.push((id, Outcome::Down));
    }

    /// It has blood enough again, and gets up, or can (module docs).
    fn comes_to(&mut self, id: u64, sim: &mut Sim) {
        let b = self.get_mut(id).unwrap();
        // (Not before it has finished falling.)
        if matches!(b.mode, Mode::Collapse(_)) && !collapse::down(b) { return }
        b.faint = Faint::No;
        // (An animal with a broken leg besides waits for that as one who fell does.)
        if !b.wounds.bears_weight() && b.build.plan != Plan::Biped && matches!(b.mode, Mode::Posture(_)) { b.mode = Mode::Lie { ticks: 0 }; return }
        // (One who had fallen gets up by `Mode::Lie`'s own timer.)
        if b.rise == Rise::ByItself && matches!(b.mode, Mode::Collapse(_) | Mode::Posture(_)) { self.act(id, crate::Act::Stand, sim); }
    }
}
