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

## parry3d 0.31.1 (Apache-2.0, github.com/dimforge/parry)

Three files: `src/query/contact_manifolds/contact_manifolds_voxels_composite_shape.rs`,
the change below; `src/query/contact_manifolds/mod.rs`, which re-exports its
counter; and `src/utils/fx_hasher.rs` (last section). Each says it is modified. The published crate has no licence file:
`LICENSE-APACHE` here is the Apache 2.0 text it is published under.

The first file works out the contacts between the ground (one voxels shape) and
a falling piece (a compound of one box per cell). As published, every ground
voxel under a piece is widened to its "canonical shape", a slab that can run
under the whole piece, and every voxel of a slab tests every part of the piece
in it. That is ground voxels times piece cells: 3 to 27 million pairs a tick in
seed 6900559, seconds a tick (#72).

Here the first voxel of each slab still tests every part in it, as before. Each
later voxel of the same slab, with its box inside the first one's, tests only the
parts near it: the pairs were all worked out by the first, and a later voxel only
marks the contact points that lie in itself, which only parts near it can have.
The comment at the change gives the bound. Results are the same to the bit (the
soak scenes of #72, golden, the full suites). A counter, `VOXEL_PART_PAIRS`
(reached as `parry3d::query::details::VOXEL_PART_PAIRS`), counts the
pairs looked at, for `fv-core/tests/settle_work.rs`.

How near is near comes from the pieces' own parts: the widest part's box
diagonal, measured on each call (`part_reach`). So the bound holds whatever the
parts are; bigger parts only make it look at more of them. (A piece's cells
are all one size, so for us it is a cell's.)

`src/utils/fx_hasher.rs`, 27 December 2026: `FxHasher32::finish`, on 64-bit (native) builds, spreads the
32-bit hash over all 64 bits. With `enhanced-determinism` (as fv-core builds
Rapier), every map in parry and Rapier is an `IndexMap` or `IndexSet` with this
hasher, and its table tags each slot with the hash's top 7 bits. Zero-extended,
every tag was 0, so each lookup compared the key of every full slot it probed.
The maps keep insertion order and nothing reads a hash value, so no result
changes. In seed 377889's falling pieces, the voxel–part contacts take 14 %
less time.

To drop it: a parry release that does no more work than this, then take the
entries and this folder out.
