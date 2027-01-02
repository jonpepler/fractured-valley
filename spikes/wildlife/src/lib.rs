//! # Spike: wildlife (WO26)
//!
//! Wild animals as individuals with bodies (booked matter and energy, 22.2), minds (mind-lab's one
//! mind model, used as a library) and ecology, in a labelled stand-in valley on 8 m tiles.
//! Design: `research/wildlife-2026-12-22/design.md` in the store. Nothing here is used by the
//! engine or the mind lab; it is off unless a caller builds it.

pub mod body;
pub mod brain;
pub mod climate;
pub mod coat;
pub mod cover;
#[cfg(not(target_family = "wasm"))]
mod crew;
/// In a browser there are no more threads to start, and the thread code isn't built in: the caller does all of it.
#[cfg(target_family = "wasm")]
mod crew {
    pub struct Crew { pub asked: usize }
    impl Crew {
        pub fn new(n: usize) -> Crew { Crew { asked: n } }
        pub fn run(&mut self, job: &(dyn Fn() + Sync)) { job() }
    }
}
pub mod draw;
pub mod drivers;
pub mod measure;
pub mod save;
pub mod sim;
pub mod species;
pub mod units;
pub mod world;
