# Fire speed test: CPU against GPU

One command that times a fire on this computer's CPU (1 thread, 4 threads,
every thread) and on its GPU, checks that every way gives exactly the same
world tick by tick, and prints a block to paste back.

It takes a few minutes and needs no internet once it's downloaded or built.

## Option A: the ready-made Mac build (no installs)

For Apple silicon Macs (M1–M4).

1. Download `fv-bench-macos-arm64` from the latest **bench-mac** run in the
   repository's Actions tab (it is a zip holding `fv-bench-macos-arm64.tar.gz`).
2. In Terminal, in the folder it went to:

   ```
   unzip fv-bench-macos-arm64.zip && tar -xzf fv-bench-macos-arm64.tar.gz
   xattr -c fv-bench
   ./fv-bench
   ```

   `xattr -c` clears the "downloaded from the internet" mark; without it macOS
   refuses to open a program that isn't from the App Store or a known developer.

## Option B: build it (needs Rust)

If `cargo --version` works (Rust from rustup), from the repository:

```
cd spikes/rust-core
cargo run --release -p fv-gpu --features phase-timing --example bench
```

The first build takes a few minutes.

## What it prints

A block between ``` lines. Paste all of it back. It has:

- **box 48×48×48** and **box 96×96×48**: a dry log crib burning under a dead
  tree, in a box of 10 cm cells. One row per way of running it, in ms per
  tick (the game's budget is 50 ms), split by phase, and how many ticks came
  out exactly the same as the 1-thread CPU. The GPU row runs the five main
  phases on the GPU in one go; structure and falling pieces stay on the CPU.
- **valley 50 m**: the same crib in the generated valley, as the browser runs
  it. This one is CPU only: the valley's two levels have no GPU path yet.
- **valley sweep**: the valley saved at one moment, then the same ticks run
  from there at 1, 4, 10 and 14 threads (those this computer has, and all
  of them). One window for every count, so the counts compare; each row
  says how many ticks came out the same as the first. Its flow column is
  what to look at: it shouldn't get slower with more threads.

## Settings (optional)

Put these before the command, e.g. `SIZES=48 ./fv-bench`:

| Setting | Default | What it does |
|---|---|---|
| `SIZES` | `48,96` | Box widths, in cells |
| `BOX_TICKS` | `20` | Ticks timed per box run |
| `VALLEY=0` | on | Skip the valley |
| `VALLEY_WARM` | `300` | Ticks before the valley's timed ones |
| `GPU=0` | on | Skip the GPU |
| `SWEEP` | `1,4,10,14` | Thread counts for the valley sweep (`SWEEP=0` skips it) |
| `SWEEP_TICKS` | `20` | Ticks timed per count in the sweep |
