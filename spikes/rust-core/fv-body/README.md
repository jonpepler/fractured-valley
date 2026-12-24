# fv-body (WO24 spike)

Bodies that walk, climb, hug, fall and eat, acting physically on the world.
Off by default: nothing in fv-core calls this crate.

Design: `fractured-valley-store/research/bodies-animation-2026-12-22/design.md`.

    cargo test --release -p fv-body

## Known approximations

- **A little fat in a dead body is written as flesh.** Under 10 g (at 10 cm
  cells; 1.25 g at 5 cm: small birds, the starved) it becomes flesh's volatile
  matter with the same energy and so much less water. Mass and energy are
  exact, but burning it takes about 15 % more oxygen for the same heat than
  fat would. More fat than that lies as real fat cells (`die`).
  A species that usually has less than that (a tit) counts its fat as flesh
  while alive too: only 1 kJ of warmth a gram apart, but for an 18 g bird that
  would be 17 °C at its death.
- **The air a dead body's flesh takes the place of goes straight outside**, on
  the engine's account for that (`climate_gas`), as a breath over coarse air
  does: it isn't pushed into the cells beside it, not even in a sealed room.
  A living body takes up no air in this engine, so its volume of air (about
  20 L) goes at its death. The rest of the room's air keeps its density.

## Known gaps

- **A living body takes up no air** (WO24, named 24 Dec 2026). The cells it
  stands in keep all their air, about 20 L of it for a person, until it lies
  dead as flesh. It matters in small sealed spaces, and for floating in water.
  To do after wounds.
