# Known gaps

Tests of what isn't there yet, expected to fail. (Soak failures are in
`../known-failures.tsv`.) One file per owner, so two owners' changes never
conflict; the soak's tests and CI read them all as one list.

- **To add one:** a line in your own file, `<owner>.tsv` (start one if you have
  none), four columns with tabs between: test, file (from `spikes/rust-core`),
  owner, what it waits for. Keep the lines sorted by test name.
- **To close one:** remove its line in the commit that closes it.

Best marked `#[should_panic(expected = "...")]`: then CI runs the test, and
notices if it starts passing or fails for another reason. `#[ignore]` is for
one too slow or too broken to run. A test that crashes the whole process can
be neither: list its file in `ci/coverage/gaps.tsv` as well. CI prints every line on each run, so none
is forgotten. `every_known_gap_names_a_test_expected_to_fail` in
`tests/harness.rs` checks the files.
