# Other people's crates, changed

Each folder is a published crate as it was, but for the change listed here. A
workspace uses it by a `[patch.crates-io]` entry in its root `Cargo.toml`;
`node ci/determinism/vendored.mjs` (in the `checks` job) fails if one that
builds `fv-core` doesn't.

## glamx 0.3.1 (MIT or Apache-2.0, github.com/dimforge/glamx)

`src/eigen3.rs`, three calls: `r.acos()`, `phi.cos()` and `(…).cos()` are now
`<$Real as ComplexField>::acos(r)` and so on.

Rapier takes a falling piece's principal inertia from there. As published the
calls go to the standard library, which means the system's maths natively and
another in the browser, even with Rapier's `enhanced-determinism` on. The last
bit differed, and with it how a piece of an uneven shape turned as it fell
(soak seed 9, 24 December 2026). `ComplexField` goes to the `libm` crate, the same on
every machine.

**Keep Rapier's `enhanced-determinism` on.** `ComplexField` goes to `libm` only while
that feature is; without it our copy asks the system again. The test
`a_falling_pieces_inertia_is_the_same_to_the_bit` (fv-core) would catch it.

To drop it: a glamx release with the same change, then take the entries and
this folder out.
