# fv-body (WO24 spike)

Bodies that walk, climb, hug, fall and eat, acting physically on the world.
Off by default: nothing in fv-core calls this crate.

Design: `fractured-valley-store/research/bodies-animation-2026-12-22/design.md`.

    cargo test --release -p fv-body

Films: `examples/record_body.rs` (walking, climbing, carrying, dying) and
`examples/record_landings.rs` (landings, limbs that break, bones, soles, twigs).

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
  The air a living body had pushed aside (if `Bodies::airs` is on) comes back as
  it dies, into the cells it stood in; the rest of the room's air keeps its density.
- **A living body takes up air along its middle only** (`air`), and only with
  `Bodies::airs` on. It is off until the engine's flow keeps the air of a closed
  room even (`fv-core/tests/sealed_room.rs`). The cells its middle line runs through have 1 to 15 sixteenths less room for gas; its
  breadth isn't there. So a man of 65 kg takes up some 15 L standing and 34 L
  lying, a roe of 25 kg all its 25 L, and a tit 62 mL (it is 18: a sixteenth
  of a cell is the least there is): with 10 cm cells, and less with 5 cm ones. Wind goes round what is filled by more
  than one sixteenth, as round a post.

## Known gaps

- **On the levels' 40 cm cells a living body takes up no air** (29 Dec
  2026), nor does it push water aside anywhere (floating), or squeeze itself
  into a wall it leans on.
