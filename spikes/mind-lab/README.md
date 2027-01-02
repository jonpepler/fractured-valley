# Spike: the mind lab's shared mind (stages 1 to 4)

One mind library for every mind-lab scenario: teaching, danger, the hunt and the village build on it. It is the fox's mind from `spikes/thought-graph`, extracted and made general (any species, any number of minds), on the compact runtime form the compaction lab (`spikes/mind-compaction`) recommended. Headless, deterministic, integer maths only, no dependencies. The original fox is a dev-dependency, used only to prove the port faithful.

```bash
cargo test --release -- --nocapture --test-threads=1    # 45 tests, ~50 s; each prints its numbers
cargo test --release --test storage -- --nocapture       # bytes and µs at fox size, 10k and 100k nodes
cargo test --release --test sleep_keep -- --nocapture    # the brief-09 question: sleep keeps 1/8 or 1/3
cargo test --release --test sensitivity -- --nocapture   # each outcome over 4 seeds × 5 temperaments
./tools/wasm-hashes.sh                                    # native vs wasm32 (under node) hashes
cargo run --release --example viewers && NODE_PATH=$(npm root -g) node tools/frames.cjs *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
```

## What's in it

| Module | What |
|---|---|
| `graph` | Link types, node tags, anchors, the founding-graph builder. Every node has a **stable key** (a hash of its origin); a link is addressed by a `LinkKey` (source, position). |
| `think` | Bounded, modulated spreading. **Fixed-point gain and flow are the reference.** **Ties break by stable key**, never by index. **Swap-in state**: dense activation is per-thread scratch; a mind keeps only its parked active list. The old arithmetic and index ties remain as ablations (`Params::exact`, `Params::index_ties`). |
| `store` | Two forms of one mind behind the `Store` trait. **`Runtime`**: a shared species `Base` (gap-coded varint targets, one byte type + valence flag, one byte weight in steps of 4, link valence only where present), a per-mind `Overlay` (dense node valence, own anchors, sparse reweights and link valences, added nodes and links), and sparse fast weights. **`Expanded`**: plain CSR, every value spelled out, for the viewer, tests and debugging. Lossless conversion both ways. |
| `mind` | The mind: senses and prediction error, absence surprise, modulators (hunger, arousal, mood, fatigue, stress), workspace, Hebbian fast weights, extinction, episodes, the backlog as sleep pressure, idle consolidation, naps and sleep, learnt places, volatility, puzzles and search, novelty, temperament. Generic over the form and over a `Species` (its concepts, the kinds of thing it can tell apart, its founding graph). Reads a `Sense`, returns an `Action`. |
| `fox` | The first species: the valley (now able to hold many foxes), the founding, the scenarios, `Sim` (one fox, recorded) and `Pack` (many foxes sharing one valley and one base, stepped on any number of threads in any order), the home experiment, the viewer. |
| `scale` | Big minds: the fox's founding graph plus a generated body of knowledge (10k, 100k nodes), so the real scenarios run at scale. |
| `people` | Stage 2, teaching. People as a species (concepts in the shared base; places, landmarks, the others and trust on each person's own overlay), a valley with sound in the air and paper notes, hearing and grounding a described place in one's own landmarks, source links, checking a claim against the world, mistake-or-lie evidence, notes and maps, talk chosen from the mind's own state, the fox shown the spring (`fox_demo`), the scenario runs (`runs`) and a viewer. |
| `danger` | Stage 3, danger with company. The wild **boar** as a species (`danger::boar`, built the fox's way, hunted so people anger it), and the scenarios (`danger::runs`): a hunter who expects a boar against a forager who doesn't, alone or with allies, a cry for help, and a plan under stress. |
| `hunt` | Stage 4, the hunt and the betrayal. A **deer** with an animal mind (`hunt::deer`); a hunting layer round a person's mind (`hunt::hunter`): a plan spoken as words (roles, places by landmarks, a whistle), grounded by each hearer in its own map, joined or not from its own feelings, held as an intent whose **predictions** of where the others will be break as prediction errors; and a plan against a person that one member, chosen by its own relationships, whispers to the target. Scenarios in `hunt::runs`. |
| `hashes` | The pinned determinism runs, also built for wasm32 (`src/bin/hashes.rs`). |
| `long` | Groundwork for the long trials (brief 18). `ck` and `checkpoint`: a village run saved as integers (version, run spec, state, state hash, check) and resumed exactly; `harness`: runs that checkpoint every in-game month, resume from the latest good checkpoint and write `status.json` (`src/bin/long_run.rs`); `speed`: what minds at human speed would cost (12.34, a benchmark only; `src/bin/human_speed.rs`). Tests: `tests/long_checkpoint.rs`. |

**The open design question is a setting:** `Config::sleep_keep` (default 8): sleep keeps 1/`sleep_keep` of the day's plain strengthening. `tests/sleep_keep.rs` reports 1/8 against 1/3.

Ablation: `Config::overlay_steps_of_4` stores the mind's own learnt weights in steps of 4, as the base does.

## Tests

| File | What it shows |
|---|---|
| `faithful.rs` | With the three new choices off, the shared mind reproduces the original fox **tick for tick** (80 runs over 4 seeds × 5 temperaments, 120,400 ticks, plus 11 named scenarios). Then each choice is switched on alone, and decisions are compared. |
| `outcomes.rs` | Decision 08's outcomes 1–4 and 7, and temperament, on the shared mind. |
| `sleep_pressure.rs`, `home_moves.rs` | Stage 0's sleep-pressure and home-move tests, on the shared mind. |
| `damaged_minds.rs` | A villager's mind with one to three bytes changed is refused with a reason, or read and lived with for 40 ticks (2,000 in CI); the same through whole village files with their outer check made good again; no number in a file, made huge, asks for more memory than the good mind did; values in range but senseless (a memory from after the save, a node or place that isn't there, a place held twice) are refused by name. |
| `forms.rs` | Runtime and expanded forms agree on every tick (6,802 ticks); conversions (and recompiling) are lossless; out-of-range link keys are refused; learning operations, added nodes (a told fact) and consolidation agree; renumbering a mind changes nothing with key ties; 100 foxes share one base. |
| `determinism.rs` | Pinned hashes; 24 foxes in one valley on 1, 2, 4 and 8 threads, minds in order, reversed and shuffled: one hash; the hash reacts to a changed seed, temperament, setting or a single fast weight; native and wasm32 builds agree. |
| `storage.rs` | Bytes per mind (base, overlay, fast, state) and µs per tick, think, consolidation, sleep and told fact, at 27, 10k and 100k nodes, runtime against expanded. |
| `sleep_keep.rs`, `sensitivity.rs` | Reports, not pass marks: the brief-09 question, and how far each outcome generalises. |
| `teaching.rs` | Stage 2's nine scenarios over 6 seeds × 3 temperament sets, each printing its numbers. | *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
| `teaching_determinism.rs` | Pinned teaching hashes; 4 people on 1, 2, 4, 8 threads in 3 orders: one hash; the hash reacts to small changes. |
| `teaching_storage.rs` | What a told fact, source link, note and map cost; source links over a year; µs per person-tick. |

Findings, numbers and what changed: `research/mind-lab/01-shared-mind.md` in the private store.

Stage 4: `cargo test --release --test hunt -- --nocapture` (the scenarios), `hunt_determinism.rs`, `hunt_storage.rs`; pages: `cargo run --release --example hunt_viewers && NODE_PATH=$(npm root -g) node tools/frames.cjs out/hunt viewer/hunt-frames.json`; quick sweeps: `--example hunt_sweep`, `--example betray_sweep`; `--example world_fingerprint` prints world-only hashes of the stage-2 and stage-3 pinned runs (behaviour checks when a change moves only the minds' hashes). Findings: `research/mind-lab/04-hunt.md` in the store. *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*

Teaching viewer pages: `cargo run --release --example teaching_viewers && NODE_PATH=$(npm root -g) node tools/frames.cjs out/teaching viewer/teaching-frames.json`. Findings: `research/mind-lab/02-teaching.md` in the store. *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*

## Stage 2 changes to the shared library

- Day learning rounds stochastically (`Config::stochastic_learning`): calm, dim co-activation now learns. It moves the fox's pinned hashes and makes a sleepless fox's backlog level off on day 4.
- Forgetting of a mind's own learnt links (`Config::own_fade`, per link type, pruned below `PRUNE_BELOW`); a `source` link type; `Store::remove_link`.
- Places can grow (`Mind::add_place`, `link_near`; a species with no spare slots grows them), with a resize of the thread's activation scratch mid-step.
- `Sense::cues` (heard or read, already grounded), `KindInfo::tracked` (a moving thing seen near where it was last seen is predicted).

## Notes for later stages

- A mind is `Mind<Runtime>` built from a `Species` (`Mind::new`). New species supply a `Base`, `Roles`, a kinds table and geometry. People, utterances and notes aren't here yet. The hooks are `Store::add_node` / `add_link` (told facts, new places, objects as anchored nodes, all with the mind's own stable keys) and `Mind::imagine` (cued thought without changing the mind).
- **Home pulls too hard after a quiet day** (stage 2): with calm learning no longer truncated, home ↔ rest and home ↔ comfort saturate in a day at home, and comfort isn't gated by need, so a thirsty person can stay home. Open for brief 09.
- `Mind::backlog()` walks the held episodes' links, and a tick calls it about 5 times. At 10k–100k nodes that is most of a tick beyond the think. Cache it if it matters.
- Node keys are 32-bit: at 100k nodes 2 collide, and those ties fall back to the index.
- `Runtime::recompile` folds a mind's overlay into a base of its own, keeping every link in place (weights to steps of 4).
- Night still teleports the fox to its believed home; people sleep where they are and walk home at dusk if it pulls.

## Stage 3 changes to the shared library

- **Choosing** (fixes from stage 2): comfort is gated by need (`Config::comfort_gate`: fatigue, stress or low mood), a place's worth is discounted by distance (`Config::walk_cost`, half at 120 cells), and a goal under way is kept unless beaten by `SWITCH_MARGIN` (`Config::hold_goal`). `tests/home_pull.rs` shows each alone and together. People also get evening drowsiness (`Body::drowsy`, the circadian half of the two-process model), so they still walk home at dusk.
- **Intent** (`Mind::form_intent`, `Held`): a plan node of the mind's own, rehearsed (topped up to `INTENT_HOLD`) while it is in the workspace, the rehearsal cut by stress as this temperament's stress cuts thought; dropped after `INTENT_LAPSE` ticks out of mind. A held intent **predicts** what it links to (smaller prediction error) and **focuses** spreading (`Mods::focus`: flows into the intent and its targets are multiplied by up to 2). `Config::focus` is the ablation.
- **Danger responses** (`Roles::resp`, `Mind::respond`): flee, fight, call, freeze, hold, and aid for hearers. Every response is a node; flee is the reflex (one hop from danger, in play once danger passes the flee bar, boosted by stress); the rest need more hops. Company is sensed (companions draw `COMPANY` × arousal attention), read through the mind's own learnt links to "someone who stands with me", and emboldens (`COURAGE`) and buffers stress (`BUFFER`). The voice is its own channel: a mind cries out while its call node is active enough. New actions: `Hold`, `Freeze`, `Call`, `Charge`. The fox has no responses and is unchanged.
- **People**: pain, a boar they can see, `Say::Help` (a shout heard by anyone in earshot, located by ear), a learnt ally link per person (`Founding::ally`, then a rule: seen standing with me while I'm in danger strengthens it, seen leaving weakens it), reactivity sets danger → freeze, and a habit of crying out (`Founding::calls`).
- **Fixed on the way**: a `Vec<usize>` hashed as raw bytes made native and wasm32 hashes part (`Person::owe_thanks`); the focus code read the thread's edge buffer uncleared (caught by the new order test). The wasm32 test now fails when it can't run (skip only with `FV_SKIP_WASM=1`).

```bash
cargo test --release --test danger -- --nocapture --test-threads=2   # the scenarios, per seed
cargo test --release --test danger_determinism -- --nocapture         # pinned, threads × orders
cargo test --release --test danger_storage -- --nocapture             # bytes and µs
cargo test --release --test home_pull -- --nocapture                  # the stage-2 fixes *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --example danger_viewers && NODE_PATH=$(npm root -g) node tools/frames.cjs out/danger viewer/danger-frames.json *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
```

Findings: `research/mind-lab/03-danger.md` in the store.

## Stage 5: the village

Twenty to fifty people in one valley for a month: water, berry bushes, a deer, a foraging boar and a
few foxes, each with a mind of its own. Module `village` (`life`: the tier, gossip, the idea of a
hunt; `fox`; `runs`: the valley for a seed, the month, the measures).

```bash
cargo test --release --test village_determinism -- --nocapture   # pins; 1/2/4/8 threads × 3 orders; not blind
cargo run --release --example village_study -- 100 30 30 full,cheap,prune && python3 tools/village_report.py *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --example village_month -- 30 30 1          # one valley, storage per night *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --example village_threads -- 50 2           # the pool on 1, 2, 4, 8 threads: one hash *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --example village_profile -- 30 2           # where a tick's time goes *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --example village_surprise -- 30 1          # what surprises villagers, by kind *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --example early_stop                         # the early stop on every pinned run *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --bin village_bench -- 30 3                  # µs per mind-tick, native *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo build --release --bin village_bench --target wasm32-wasip1 && node tools/wasi.mjs target/wasm32-wasip1/release/village_bench.wasm 30 3 *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --example village_viewers && NODE_PATH=$(npm root -g) node tools/frames.cjs out/village-frames viewer/village-frames.json *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
```

Library changes (each off unless a village turns it on, and hashed only when on, so every earlier
pin holds): people as a vector of any size (`people::world::{name, person_id, person_kind}`,
`species::village_people`); a second appetite (`Roles::hunger2`, `Mods::hunger2`); the voice model
(`world::voice_level`, `heard_voice`); `Config::{expect_at_edge, food_contingent,
felt_without_sources, habituate, prune_places}`; spent intents (`Mind::spent`); the cheap tier's
`Mind::upkeep`; `sim::Pool` (brains on persistent threads); the early stop in `think`
(`think::EARLY_STOP`, exact, on by default). Bit-identical speed-ups: `learn_expectations`, place
lookups once per perceive, the backlog read once per step. Findings: `research/mind-lab/05-village.md`
in the private store.

## Round 2, stage 1: foundations

```bash
cargo test --release --test round2 -- --nocapture                    # dormancy, feelings, gossip memory, sleep share, thinking rate
cargo run --release --example village_long -- 4 30 180 1 long-180    # a long run; per-day CSV in out/village/ *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
python3 tools/round2_compare.py <round1 runs.csv> <round2 runs.csv>   # paired by seed, sign-tested
```

- **Needs only on spreading** (`Mind::felt_in`, `salience`): what answers a need counts by how strongly it (or its kind) is on the mind; a place lacking what an uppermost need wants is felt to lack it. `Config::needs_in_choice` is round 1's rule.
- **Courage on spreading** (`Mods::courage`, `Config::courage_spread`).
- **Thinking rate for every mind** (`Mind::every`, `phase`, `live`, `due`, `reflex`, `idle`; `Person::gate`): reflexes every tick, senses buffered, rates per tick (`dt`, `per_ticks`).
- **Feelings by evidence** (`people::person::Rel`, `feel_evidence`, `set_base`; beta reputation with forgetting), left alone by consolidation (`Config::protect_social`). Write trust and warmth only through these.
- **Gossip with memory** (`lt::TOLD`), sleep keeping more of a novel day (`Config::novelty_keep`), **dormancy** (`Mind::cold`, `go_dormant`, `revive`; `Config::dormancy`).
- The village's fixes are default; joining, warning and crying out are graded (`mind::graded`). `Config::round1()` restores round 1's rules for ablations.

Findings: `research/mind-lab/round-2/01-foundations.md` in the private store.

## Round 2, stage 2: the thinking step as a spec, and on the GPU

- **`SPEC-think.md`** defines one think exactly (gain from per-class knots, saturating 32-bit
  arithmetic, ties by stable key, the budget, cap and workspace), the storage it reads, and the
  tick around it, including the look-ahead `felt_in`. `src/think2.rs` is that spec on the CPU;
  it is the default (`Config::think_v2`; `Config::round1()` and `FV_THINK=v1` give the old step).
- **Storage:** each species base is sorted once, links heaviest first with weight sums
  (`think2::SortedBase`, shared); each mind's overlay and fast weights are compiled into per-node
  patches, recompiled only for nodes whose links changed (`think2::Compiled`, inside `Runtime`).
- **GPU** (`gpu/`, its own crate with wgpu): the same step in WGSL, one workgroup per think, all
  hops in one dispatch, thinks ordered by species base. On a machine without a GPU, Mesa's
  lavapipe works: prefix commands with `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`.

```bash
cargo test --release --test think_v2 -- --nocapture       # the spec's numbers, by hand
FV_THINK=v1 cargo run --release --example think_speed      # cost on real minds (and FV_THINK=v2) *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cd gpu && cargo test --release                             # GPU = CPU: random graphs, village thinks
cd gpu && cargo run --release --bin village-check -- 40    # every think of a 40-day village on the GPU
cd gpu && cargo run --release --bin gpu-bench -- 1000,10000 20   # GPU matches CPU, steps per second
```

## Round 2, stage 5: a world API, theory of mind, habits in the full mind, outsiders

Everything is switched on only by a stage-5 village (`Setup::stage5`, modes `s5`, `s5+habits`,
`s5+stranger`, `s5+local`, `s5+alone`, `s5+away<d>`, `s5+nomodel`, `s5+nofluency`), so every
earlier pin holds.

- **Habits** (round 2's "tools", renamed by the owner): `src/habits/` (`Habit`, `HabitConfig`,
  the language writes `(habit ...)` and still reads `(tool ...)`). The small brain is `src/small.rs`.
- **The world API** (`people::api`): places, entities (`Entities`: what this mind has seen of each
  creature and person) and sound (`people::sound`: the loudness model, moved out of `world.rs`).
  The audit of every remaining world read by a mind is at the top of `api.rs`.
- **The time of day** from the light (`World::light`, `api::tod_of`), as six species-level nodes.
- **Theory of mind** (`people::tom`): each person's model of each other (where when, where next,
  what they are after, what they know, what they say); broken predictions are surprises.
- **Habits in the full mind** (`people::stage5`): "where is X?" questions, thought through or
  answered by a habit the mind made in sleep from what it saw.
- **Outsiders**: a newcomer from another valley, or a local with no history (`village::runs::Newcomer`).
- **Hunting**: the waiting ambusher's prediction (`Stage4::principled`), lone hunts from need,
  and the frozen mechanisms (`hunt::rules::mind_fingerprint`).

```bash
cargo test --release --test stage5 -- --nocapture                    # pins, threads × orders, the freeze, the light
cargo run --release --example stage5_study -- 200 20 30 s5,s5+habits,s5+alone,s5+stranger,s5+local main *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
cargo run --release --example stage5_hunt -- 300                     # the hunt valley, stage 4 against stage 5 *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
python3 tools/stage5_report.py out/stage5/runsmain.csv out/stage5/daysmain.csv out/stage5/habitsmain.csv out/stage5/hunt.csv
```

Findings: `research/mind-lab/round-2/05-world-minds.md` in the private store.

## The stand-in world for the long trials (`wild`)

A 2D world several days' walk across (156 × 126 km of 300 m patches, from a seed), fed to today's
minds only through the mind-facing interface the engine will provide (`wild::sense`; the store's
`research/mind-lab/world-api.md`). Notes: `research/mind-lab/long-sims/02-stand-in-world.md` in the store.

| Module | What |
|---|---|
| `sense` | The interface: ordered sensed changes (appeared, moved, changed, gone, heard, smelt), a danger channel, the body, light and air; acts and their outcomes. No cells, ticks or kind tags. |
| `terrain`, `world`, `feed` | Hills, ridges, hollows, rivers, lakes, villages; sun and moon light over a day and a year; wind everywhere; weather by terrain; smells carried downwind; seasonal plants, migrating game, predators, gusty wildfire that jumps, hearths that must be fed; bodies with energy and water books; sound. What each body's senses deliver. |
| `bridge` | Today's minds behind the interface: each owns a scene in its own felt frame; scheduling is a setting (`Sched::Coarse`, `Sched::Events`). |
| `sim`, `save`, `harness` | Building and stepping a run, measures, checkpoints (`FVWILDCK`), `long_run --world wild`. |

```bash
cargo test --release --test wild -- --nocapture                      # interface, threads × orders, resume, damage, books, harness, pins
cargo run --release --bin long_run -- --world wild --dir runs/w1 --mode once+sight+rh0+cons+free+grow+chores --seed 1 --days 90
cargo run --release --example wild_report -- runs/w1/ck-000090.bin   # the measures
cargo run --release --example wild_look -- MODE SEED DAYS            # what was generated, day by day
cargo run --release --example wild_trace -- MODE SEED PERSON TICKS   # one person's senses and choices
```

**Note 03 (living in the wild).** Each part is a mode part, off by default (hashed only when on), so
every earlier pin holds; `wild::sim::NOTE3` is them together and is pinned.

| Part | Kind | What |
|---|---|---|
| `desperate` | mind (`Config::desperate`, 12.37) | a need of 600+ makes every place the mind expects its object at a candidate, with a floor under its score |
| `arousal` | schedule (12.38) | a background rate of thought that follows arousal; interrupts as 12.34 |
| `lakes`, `fire2`, `food2` | world corrections | drink along lake shores and walk round lakes; wildfire fitted to field rules; gathering at Simms 1985's return rates |
| `wells`, `fetch`, `wellfetch`, `larder` | village objects (12.36) | a well; a store at the hut filled by carrying; stored food |
| `knowwater`, `knowfood`, `jobs`, `seednight`, `know` | seeded mind content (12.36) | beliefs at founding; `jobs` also gates the chores rule |
| `touch` | bridge | arriving at a known place says where I am |
| `resthere`, `nightlinks`, `debtsleep` | nights away (lead note 6b8q) | villagers' minds weigh resting where they stand (`Config::rest_here`); `seednight`'s evening links with the night rule kept; a body awake far too long sleeps on its debt (below) |
| `herewalk`, `noherewalk` | one meaning of "here" (lead note 85v4) | on in every mode, a fault fix: a walk the world would count as done at once isn't offered to the mind, which is offered what being there allows instead (below); `noherewalk` turns it off |
| `plants4`, `noplants4` | food plant places hold what was set for them (lead notes qj9i, uxhv) | on in every mode, a fault fix: each food plant place holds and grows `PLANT_THIN` (4) times the set stock and growth, since the places were thinned to a quarter after those were set (below); `noplants4` turns it off |
| `nightmind` | the night is the mind's (lead note bld7) | off until judged: no rule lays bodies down at night; tiredness is the two-process model's, the body's sleep debt against a body clock set by the dusk it sees, sleep ends when the debt is slept down rather than at daylight, rest where one stands is weighed at known places too, and where a walk is going stays in thought (below) |
| `nogain` | a mind's half of a fault fix (lead notes dtk7, d5wt) | off until judged: something a villager goes for that brings nothing loses its pull, by degrees, and it comes back (`Config::no_gain`). Going for a thing an hour (`NOGAIN_PATIENCE`) without once getting nearer than at the look before, nor the need easing, its doubt grows by `NOGAIN_STEP` a tick to `NOGAIN_MAX`; a doubted thing pulls with its need, or its score in sight, less that much; not gone for, the doubt falls by `NOGAIN_BACK` a tick. So a way round a lake, getting farther for a while, is kept once it closes again, and a choice turning between two things neither of which comes nearer loses both (seed 1, body 143). A desperate walk to where the mind expects water or food is weighed the same way, by the cell it walks to (`no_gain_cell`), and a doubted source's floor is lowered by its doubt: seed 3's body 39, with the river fix, stood 36 h at a dry reach whose drink the world refused each tick, and died of thirst 597 m from water. Hashed `0x017b`, saved when on. Tests: `tests/no_gain.rs` |

```bash
cargo run --release --example wild_survive -- MODE SEED DAYS [THREADS]   # lives, deaths, drinks, meals, thinks, cost
cargo run --release --example wild_why -- MODE SEED DAYS [AT] [MAX]       # why needy people don't go (and deaths)
cargo run --release --example wild_attention -- MODE SEED DAYS            # what fills the workspace, by part of the day
cargo run --release --example wild_food -- MODE SEED [KM]                 # food against need, per village
cargo run --release --example wild_fire -- MODE [HOURS] [WIND] [DRY]      # a held fire: area and reach
cargo run --release --example wild_det -- MODE SEED TICKS                 # one hash on 1/2/4/8 threads (FIRE=1: with a fire)
```

**Note 04 (fixes after the review, 12.41).** More mode parts, each off by default and hashed only
when on; `wild::sim::R` is note 03's mode R, `FIXES4` the fixes, and R2 (`R+FIXES4`, with
`arousal2` for the arousal schedule) is pinned, and in the threads, resume and books tests.

| Part | Kind | What |
|---|---|---|
| `rest` | mind (`Config::desperate_rest`) | the desperate floor yields to tiredness (gone at fatigue 850) |
| `empty` | mind (`Config::empty_memory`) | a source found empty stays empty until seen with something; a place is judged by all its sources |
| `hunt2` | world (scaffolding) | herds notice walkers at 280 m, the still at 180 m; bolt 3 ticks then run at a walker's pace; turn along lakes; a miss scatters them; seasons from day 45 to 215; regrow faster |
| `hunters` | hand-written practice (world-side) | hunters go to their herd's grounds, stalk a herd within ~600 m, carry meat home to the larder |
| `fire3` | world | with `fire2`: a patch's front advances at the fastest burning neighbour's rate, not the sum |
| `larder2` | world (village object) | stored food spoils 1% a day and is eaten at a gathered rate |
| `flee2` | rule 17 | heat from upwind: flee across the wind, not down it |
| `night2` | rule 15 | the night rule spares a walk only in the first 4 hours of darkness (tried, not in R2: more cold deaths) |
| `arousal2` | schedule | the arousal schedule, with only an act's end interrupting, fur and flame only within a tick's walk, and rule-made trips not making a route familiar |

```bash
cargo run --release --example wild_survive -- R2 SEED DAYS 1    # R, R2, R2A (arousal2) expand; sleep, kills, windowed CPU cost
cargo run --release --example wild_walks -- R2 SEED FROM DAYS   # why people walk
cargo run --release --example wild_hunt -- R2 SEED DAYS         # what hunters do, and each kill
TURN=2,1024 cargo run --release --example wild_fire -- MODE 8 60 900   # a wind change after 2 hours
```

**Note 05 (seeing decides what's known, 12.42).** More mode parts, each off by default and hashed
only when on; `wild::sim::FIXES5` is them together, and **R3** (`wild::sim::r3()`, R2 + `FIXES5` +
`arousal2`: the arousal schedule is the trials' default) and its coarse variant (`r3_coarse()`) are
pinned, and in the threads, resume and books tests. Mode labels `R3` and `R3C` expand in the
examples (`wild::sim::expand_mode`).

| Part | Kind | What |
|---|---|---|
| `judge` | mind (`Config::judge_by_sight`) | with `empty`: a source is noted empty, or cleared, only when it can be judged: a thing in sight whose contents can't be made out (a plant beyond fruit sight) counts for neither, and a spot with nothing in sight counts only within the sight I have now (`mind::Seeing`, set by the bridge before each think: daylight sight shrinking to nothing in the dark, halved in heavy rain) |
| `dark` | mind (`Config::dark_no_evidence`) | day learning lowers a nearby place's expectations only when the place is within the sight I have now |
| `rest2` | mind (`Config::exhausted_sleeps`) | exhausted (fatigue 850+) with an appetite of 900+, the mind sleeps (after danger and eating what's in reach) |
| `hunters2` | hand-written practice | the hunting practice yields to the mind's walks when hungry as well as thirsty, and takes meat only to its own village's larder |
| `fedsplit` | measure | wood fed counted apart from meat put into larders and water into stores |

```bash
cargo run --release --example wild_seeing -- R3 SEED DAYS [THREADS] [FROM]   # empty notings against the truth, the rest gap, hunters' meat, dawn expectations
cargo run --release --example wild_months -- RUN_DIR                          # a long run month by month, from its checkpoints (long_run --keep 99)
```

`long_run --world wild` also appends a line a checkpoint to `months.csv` in the run directory
(alive, wall and process CPU seconds, threads, memory, checkpoint size), and, unless `nostudy`,
one to `walks.csv`: metres walked a person-day since the last checkpoint (mean, median, 90th and
99th percentiles) and walks to water (`wild::walks`, a measure held by the run like `Sim::study`:
never hashed, never in the saved state, counted afresh from the one a run resumes from, except
the stand-stills under way, below). After the
first ten columns come the same figures for adults (villagers 12 and over, whom the ~30 km budget
is for), children and wanderers apart, and the count of person-days of 30 km or more; each such
day is also a line in `long-walks.csv` (run day, id, slot, age in days and years, job, village,
wanderer, metres). Columns are only added: a `walks.csv` begun by an older build keeps its header
and its lines keep its columns. `status.json` shows the same so far (`walked`, adults' median,
p90 and p99 included), and `wild_gen` prints it as a monthly table.

**The walking fix** (`research/mind-lab/walking-fix.md` in the store). Four more parts, each off by
default and hashed only when on; earlier modes, pins and checkpoints are unchanged:

| Part | Where | What |
|---|---|---|
| `want2` | mind (`Config::search_wanted`) | a missing thing still surprises, but its puzzle (which drives a search) grows only while I need what it is (an edible kind, its need at `EAT_AT` or more) |
| `hunters4` | hunting practice (`BridgeCfg::hunters4`) | an idle hunter with no herd in view goes out to one of the herd's grounds only in the morning, one ground a day in turn, and waits there; in the afternoon the mind's own act stands |
| `seen2` | mind (`Config::absence_by_sight`) | a landmark is missing only where I can see now (not in the dark), and not when one of its kind is seen within the place's radius |
| `search2` | mind (`Config::search_near`) | search waypoints at 3 + 2n cells up to 10 (not 4 + 3n up to 30), and the puzzle fades 4 times as fast |

**T3-base2** (`wild::sim::WALK2`) is T3-base + `want2` + `hunters4`. `seen2` and `search2` cut
walking further but starve people in their first spring (the searches they cut were how hungry
people found food), so no arm uses them. All four are pinned and in the threads, resume and books
tests.

**Hungry foraging** (decision 22.11; `research/mind-lab/forage1.md` in the store). Three more parts,
each off by default and hashed only when on; earlier modes, pins and checkpoints are unchanged:

| Part | Where | What |
|---|---|---|
| `forage1` | the forage layer (`wild::forage`, `BridgeCfg::forage1`) | by day, a mind at hunger `FORAGE_AT` or more, free of other acts, walks to the food place with the most expected food per felt second of walking, and holds to it. Places come only by three routes: **remembered** (its own visits: what it ate or gathered, finding a place bare, fruit it saw there lately; scored per season band), **told or seen** (it asks someone in talking distance, `Say::AskFood`; the answer, `Say::TellFood`, names the place and landmarks near it and is grounded in the listener's own map, so it can be misplaced or out of date; seeing someone eat at a plant counts too; own and observed counts are kept apart and weighed 2 : 1, R7 §2.2) and **guessed** (a plant seen but not tried: half what its own plants of that look and setting gave in this band, or a small prior). A search for a food plant found missing becomes a trip or a stay. The season band is the mind's own, from the length of its days |
| `huntcap` | hunting practice (with `hunters4`) | an idle hunter goes only to a herd ground whose round trip from home is within `HUNT_ROUND_S`, and walks towards a herd in view only within it |
| `woodnear` | fire-tenders' practice (with `hearth2`) | wood from the stand with the shortest way there and home, a full load there, and a wood run held to until the stand is reached (a tender went to and fro between a stand and the mind's place, a tick each way) |

**T3-base3** (`wild::sim::FORAGE1`) is T3-base2 + `forage1` + `seen2` + `search2` + `huntcap` +
`woodnear`. The forage layer's state (`bridge::MentalExt10`) and its measures (`sim::ExtF`) are saved
and hashed only in a mode with `forage1`. All three parts and T3-base3 are pinned and in the threads,
resume and books tests.

**The follow-ups to 22.11** ("never just know"; the addendum to `research/mind-lab/forage1.md` in
the store). Five more parts, each off by default and hashed only when on; earlier modes, pins and
checkpoints are unchanged:

| Part | Where | What |
|---|---|---|
| `wander2` | wanderers' travel (`bridge::wander`) | a wanderer walks to the camp's hut as it knows it, by name, not on a bearing, so the world's way round water is found to the camp itself; a leg the world refused ends (it waits a day, then goes on). On a bearing the walk's goal moved with every turn round a lake: the way found was dropped and the body followed the shore back, 30–70 km a day |
| `nuttell` | the store practice (with `store3`; `wild::teach`) | a villager knows a nut tree's nuts by its own sightings and by tellings at the hut (`Say::TellPlace`, `teach::W_NUTS`: the tree, landmarks near it, the nuts and how many days ago), grounded in the listener's map; the village's pool, which gave everyone every tree's true place daily, isn't read. A told tree not in the mind's map is walked to on a bearing |
| `herdtell` | hunting practice (with `hunters`; `wild::teach`) | a hunter who comes of age holds no herd grounds: it asks at the hut (`Say::AskPlace`) and a hunter answers with one of its grounds by landmarks, or it takes a place where it sees the herd |
| `teach` | births (with `forage1`; `wild::teach`) | nothing of a mother's map is copied at birth (her general beliefs still are); from its third year she tells her child of one of her food places a day, heard by its forage layer as a telling |
| `found2` | founding (`sim::founding_walk`) | founders' far places are what they saw on a walk to each of the two nearest villages (near the way, or near that village's hut), not places drawn at random near those villages; a newborn has none |

**T3-base4** (`wild::sim::FOLLOW1`) is T3-base3 + all five. Their state (`bridge::MentalExt11`) and
measures (`sim::ExtT`) are saved and hashed only in a mode with `nuttell`, `herdtell` or `teach`. All
five parts and T3-base4 are pinned and in the threads, resume and books tests;
`tests/wild.rs::followup_minds_know_places_only_by_telling_showing_and_learning` checks the routes.

**The wood rule** (the second addendum to `research/mind-lab/forage1.md` in the store). One more
part, off by default and hashed only when on; it adds no state:

| Part | Where | What |
|---|---|---|
| `wood2` | the tenders' practice (with `hearth2`; `bridge::tend_home`) and a new world-side rule for everyone else (`bridge::wood_home`) | a fire-tender makes a dedicated wood run only while the stack it last saw is under a day's burning (`WOOD2_RUN_KG`, 29 kg), to a stand within 1 km of home first (`WOOD2_NEAR`); any other adult walking home by day with hands free picks up dead wood at a stand it knows that adds at most 250 m to its way (`WOOD2_DETOUR`) and feeds it to the hearth; nobody adds to a stack last seen at three days' burning (`WOOD2_FULL_KG`) |

**T3-base5** is T3-base4 + `wood2`. `wood2` and T3-base5 are pinned and in the threads, resume and
books tests; `tests/wild.rs::wood2_wood_on_the_way_home_and_runs_only_when_low` checks the rule.

**Place words by showing** (`research/mind-lab/place-words.md` in the store; audit path 7). One more
part, off by default and hashed only when on. Its state (`bridge::MentalExt12`) and measures
(`sim::ExtW`) are saved and hashed only with it:

| Part | Where | What |
|---|---|---|
| `words2` | `wild::words`; newborns in `sim::found` | a newborn's word list holds the hut's words only (`CAMP`, and the larder `BUSH0`); a mother names a landmark she knows by word, in her view and within 60 s, to her child of 1–6 years awake in talking distance, pointing (`Say::Name`); the child binds the word to the thing in its own view nearest the spot pointed at (it can be the wrong thing), at its own place for it |

**T3-base6** is T3-base4 + `words2` (not T3-base5: `wood2` stays out of the confirmation run).
`words2` and T3-base6 are pinned and in the threads, resume and books tests;
`tests/wild.rs::words2_place_words_only_by_showing` checks the routes.

**Their fixes** (the addenda to `place-words.md` and `cold-hearths.md` in the store). Two more
parts, off by default and hashed only when on. `words3`'s state (`bridge::MentalExt13`) and measures
(`sim::ExtW3`) are saved and hashed only with it:

| Part | Where | What |
|---|---|---|
| `store6` | `bridge::step_with` (with `store5`) | a fire-tender joins the autumn store only when the hearth needs nothing: the tenders' practice left its act alone, and the stack it last saw is at its goal (`HEARTH_GOAL`, or `WOOD2_FULL_KG` with `wood2`); nuts in hand still go to the larder. Under `store5` the store overrode the tenders' wood walks |
| `words3` | `wild::words` (`see`, `sense3`, `act`); brings `words2` | the point is followed in the child's view, not on its map: the speaker is where her voice is, things are where they are seen now (`MentalExt13::view`), and the mother points where she sees the landmark; a lake's or river's water, a wood stand and a ridge's rock are matched on the stretch between a piece and the nearest like piece in view; each showing adds one to its thing's count in the word's tally (at most `TALLY_N` = 3 candidates, counts under `TALLY_CAP` = 15, halved there), and a word learned by showing moves to a thing whose count passes the bound thing's |

**T3-base7** is T3-base6 + `store6` + `words3`. Both parts and T3-base7 are pinned and in the
threads, resume and books tests; `tests/wild.rs::store6_tenders_store_only_when_the_hearth_needs_nothing`
and `words3_place_words_corrected_over_showings` check them.

**The store recruits** (the second addendum to `cold-hearths.md` in the store). One more part, off
by default and hashed only when on; its measures (`bridge::MentalExt14`, `sim::ExtS7`, recruited
ticks by job) are saved and hashed only with it:

| Part | Where | What |
|---|---|---|
| `store7` | `bridge::step_with` (`recruit`, `store_food7`) | the autumn store's shortfall (the larder last seen under the village's goal) is taken up by any adult whose own job's stock needs nothing, by `store6`'s rule for tenders: the hearth stack last seen at its goal (fire-tenders and wood-gatherers), the village's water store last seen at least half full, or none known (carriers: an empty store looks like bare earth, so a drained store drops out of its carriers' maps, and water they can't pour doesn't hold them); hunters and those with no job have no stock of their own. Recruited, the store runs before the job's practice; a load with somewhere to go is delivered first, and nuts in hand always go home. No new constants |

**T3-base8** is T3-base7 + `store7`. `store7` and T3-base8 are pinned and in the threads, resume
and books tests; `tests/wild.rs::store7_store_recruits_only_adults_whose_own_stock_needs_nothing`
checks the routes.

**Made places stay known when empty** (the third addendum to `cold-hearths.md` in the store). One
more part, off by default and hashed only when on; its state and measures (`bridge::MentalExt15`:
the stores a mind remembers, and carry acts to a store known only by memory; `sim::ExtM1`, those
acts by job) are saved and hashed only with it:

| Part | Where | What |
|---|---|---|
| `made1` | `bridge::step_with` (`note_made`, `storelike`, `home_store`, `water_home`, `carry_water`) | a mind that has seen a thing holding water in a jar (a village's water store) remembers it as a store, and carrying water, the carriers' joining the store and `store7`'s recruiting find a store by that memory as well as by its look. An empty store looks like bare earth, so before, a drained store dropped out of its carriers' maps for good: they held full skins and nobody refilled it. How full it is still comes from its last sighting. Hearths and larders keep their look when empty, and a dry well has nothing to give, so only the store needed it. `store7`'s carriers' clause is kept: it now applies only to a carrier that has never seen its store hold water. No new constants |

**T3-base9** is T3-base8 + `made1`. `made1` and T3-base9 are pinned and in the threads, resume and
books tests; `tests/wild.rs::made1_a_drained_store_stays_known_and_is_refilled` checks the routes.

**The vital-rate fixes** (`research/mind-lab/vital-rates-fixes.md` in the store). Four world rules,
each a mode part, off by default and hashed only when on (`world::Switches`). They add no saved
state: what they keep within a tick (`World::spent_now`, `World::held_w`) is never saved or hashed,
so old checkpoints load and replay as before. Curves are fitted offline and baked as integer tables:

| Part | Where | What |
|---|---|---|
| `handover` | `World::keep_fed`, `handover_share` | no cliff at 12: from 8 to 14 a child's keeper gives it a falling share of the energy it burnt and the water it lost this tick (all at 8, none at 14), so it must find the rest, unless it is in need (starving or very thirsty: then it is given what it lacks, as a younger child is); under 8 as before; children of 12 and 13 (engine adults) keep a keeper for that share |
| `senesce` | `senesce_life`, `SENESCE_S` | old age is the senescent (Gompertz) term of Gurven and Kaplan's (2007) Siler fit for the average forager (a3 = 1.47e-4, b3 = 0.086 a year), drawn as a lifespan at birth from its survival baked at whole years (times 2^30); a founder's is drawn given its age; no wall |
| `fecund` | `World::births_due`, `FECUND_Q`, `fecund_energy` | a woman's daily chance of a birth past `BIRTH_GAP` is her age's (per million a day: Coale and Trussell's natural-fertility shape, fitted to forager age at first birth 19.1, total fertility 5.7 and a 3.5-year interval at 20–34), times her energy status (reserves from lean, `LEAN_H` at rest, to `FAT_SET`); the old 16–42 window, `BIRTH_FAT`, `VILLAGE_FED` and `BIRTH_CHANCE` are not used |
| `unshield` | `World::care`, `held_heat`, `predators`, `strikes_to_kill` | a carried child's core is its own, no longer set to its carer's: half its skin (`HOLD`) faces her skin instead of the air, the heat she loses (scaled by its size, as its burn is); a predator kills a body in strikes by its size (an adult the strike after it is down, as before; a small child at the first) |

**T3-base10** is T3-base9 + `VITAL1` (all four). The four parts and T3-base10 are pinned and in the
threads, resume and books tests; `tests/wild.rs::vital_fixes_follow_their_fitted_curves_and_real_causes`
checks the curves and the held heat.

**The thirst fix** (`research/mind-lab/thirst-time-to-harm.md` in the store). One mode part, `harm1`
(`wild::sim::HARM1`), off by default and hashed only when on (`world::Switches`, `bridge::BridgeCfg`,
`mind::Config`). Felt thirst used to stop at 1000 about 5 litres short, though the body dies 9 litres
short, and the needs were compared on that capped scale. Now:

| Where | What |
|---|---|
| `World::harm_felt`, `harm_felt_of`, `HARM_H_S`; `BodyState::harm` | the body says how near each lethal limit is (water, energy, the core's heat), counted at rest as `life_hours` counts it, on one scale past the old cap: 0 while the limit is more than `HARM_H_S` away (the time left at rest when old felt thirst reaches 1000, about 38 hours, derived from `DEAD_DRY`, `THIRST_ML` and the resting loss), else 1000 at that horizon rising to 2000 at the limit |
| `bridge::felt_harm` | the scene's thirst, hunger and cold are raised to it (never lowered: at or under 1000 every felt need means what it did), so the needs every reader sees track the body to lethal, and equal values past the cap mean equal time left; as `wake2` counts a need close to killing, only for a need the mind knows a way to meet in the hours left (`Mind::knows_way`, `BodyState::harm_h`), else it stays at the old cap |
| the readers that weigh needs | read the new scale: the mind's injection of each need, its desperate floors, and which thing in reach it eats or in sight it goes to (`mind::Config::harm1`), foraging (`forage::act`), `onway`, the course hold, `shore5`; thresholds (all at or under 1000) answer as before; the mind's moods read the old scale, capped |
| a need past the cap (`bridge::harmed`, `Mind::harmed`) | is close to killing: it wakes a sleeper (with `wake2`, if the mind knows a way to meet it) and beats exhaustion's sleep, the labelled practices leave the mind's act alone whatever is in hand, and the night rule spares a walk at any hour |

No new hand constants and no saved state. **T3-base11** is T3-base10 + `harm1`. `harm1` and
T3-base11 are pinned and in the threads, resume and books tests;
`tests/wild.rs::thirst_harm_scale_tracks_the_body_to_lethal` checks the scale against the deficit.

**The pull past the cap** (the addendum to `research/mind-lab/thirst-time-to-harm.md` in the store).
One mode part, `harm2` (`wild::sim::HARM2`), off by default, hashed only when on, and only with
`harm1` (without it the part is turned off, so `R12+harm2` is R12). A mind with a need past the cap
(by the body: `BodyState::harm` over 1000) never stands still unless it is drinking, eating or
truly can't move:

| Where | What |
|---|---|
| (a) `Mind::note_empties` | while a need is past the cap, the place the mind stands at (its own map) stops counting as a source of it when it sees none there: the place's centre is noted empty until it sees one there again; the floors and `knows_way_in` give such a place nothing (`Mind::floor_target`) |
| (b) `bridge::pull`, `pull_source` | the nearest thing in the mind side's map (`Mental::known`) of a kind that answers the need (the mind's own kinds: water, food, shelter) that it believes holds some (its last look: water in it and not cracked, or never seen into, as a far lake from the founding walk; food seen on it; a hut always), not tried in vain lately, within the walking time left (`BodyState::harm_w`, `World::harm_walk_secs`: the body's resting sums at its walking rates, `WALK_EXTRA_ML`, `WALK_BURN_W`): drink, eat or walk there; an act already going to such a source stands; a flight, strike or brace stands |
| (c) `bridge::pull`, `Mind::search_point` | knowing none, an act that moves, eats or drinks stands (practices, foraging, the mind's own walks); one that keeps the body still gives way to a search round where it began, by the mind's own waypoint rule for a missing landmark (`MentalExt16`, saved and hashed only with the part) |
| `Mind::knows_way_in` | `harm1`'s gate (a need weighs past the cap only with a way to meet it) uses the desperate floors' own candidates (`floor_target`), within the walking time left |
| the sleeper's wake, the night rule | a need past the cap by the body wakes a sleeper, and spares a walk at any hour |

`walks::Walks` also counts standing still past the cap (for any arm: person-hours past the cap, of
them still, and stretches of 12 hours or more; `walks.csv`'s last six columns). The stretches
under way are kept in the harness's checkpoints with its own numbers (`Walks::carry`, never in the
state or the hash), so a stretch over a checkpoint is counted once, whole, as in an unbroken run
(`tests/wild.rs::a_stand_still_over_a_checkpoint_is_counted_once_whole`). **T3-base12** is
T3-base11 + `harm2` (T3-base10 + `harm1` + `harm2`); R12+`harm1`+`harm2` and T3-base12 are pinned
and in the threads, resume and books tests; `tests/wild.rs::a_need_past_the_cap_never_stands_still`.

**The search held** (the harm3 addendum to `research/mind-lab/thirst-time-to-harm.md` in the store).
One mode part, `harm3` (`wild::sim::HARM3`), off by default, hashed only when on (`world::Switches`,
tag `0x56`; the world reads nothing of it), and only with `harm1` and `harm2` (without either the
part is turned off, so `R12+harm3` is R12 and `R12+harm1+harm3` is R12+`harm1`). It adds no state:
the search under way is `harm2`'s (`MentalExt16::search`).

| Where | What |
|---|---|
| `bridge::pull` (c), `sees_source` | once `harm2`'s search has begun, it holds until its need is back under the cap or the mind sees a source of it (in view, of a kind that answers it, its look showing some: then (b) takes it, or the mind's own walks stand as under `harm2`); waypoint after waypoint by the search's own rule (`Mind::search_point`, unchanged). Only a drink or meal in reach (in view, within `NEAR_S`, not tried in vain lately) and a flight, strike or brace go first; the mind's ordinary walks (a landmark, a forage trip, chores, the practices) don't. Under `harm2` an act that moved the body stood, so a walk to a landmark a cell off and the search's walk took turns and the body paced to and fro |
| `bridge::Villager::pm`, `walks::Walks` | a measure for any `harm2` arm (never saved or hashed; taken each tick): searches begun, thinks given a search walk, of them held against an act `harm2` would have let stand, and drinks or meals in reach let go first; `walks.csv`'s last four columns |

**T3-base13** is T3-base12 + `harm3`. R12+`harm1`+`harm2`+`harm3` and T3-base13 are pinned and in the
threads, resume and books tests; `tests/wild.rs::a_held_search_finds_water_or_dies_walking_it` is the
lost traveller (an adult 2 km from a spring it never saw, every water it knows seen empty, 8.3 l
short; 7 adults, the spring on either side): under T3-base13 none paces, each finds the spring or
dies walking the search.

**The walking fixes** (`research/mind-lab/walking-fixes.md` in the store). Two mode parts, each off
by default and hashed only when on (`bridge::BridgeCfg`; tags `0x0101`, `0x0102`):

| Part | Where | What |
|---|---|---|
| `forage2` | `forage::best`, `forage::net_value` (only with `forage1`, else turned off) | the forage layer weighs a place by its expected net return per second of the trip (Charnov 1976; a central place, Orians and Pearson 1979): the food it expects there (its own belief, by the same routes as `forage1`), less the body's walking burn as the mind takes it (`forage::WALK_COST_W`, a belief copied from `world::WALK_BURN_W`) over the walk there from where it stands and from there home, over that walk's time plus `OVERHEAD_S`; a place whose food doesn't pay for the walk isn't gone to. Under `forage1` a place's worth was its gross food per second of the walk there. No state |
| `wood3` | `bridge::wood_home`, `tend_home`, `judge_sightings` (with `hearth2`) | any adult villager (fire-tenders too, after their own practice) walking home by day with a hand free or room in its load (wood under `WOOD_LOAD_G`; water, meat or nuts in hand don't stop it) picks up dead wood at a stand it knows that adds at most `WOOD2_DETOUR` to its way and feeds the home hearth, while the stack it last saw is under `WOOD2_FULL_KG` (wood held with another load for home goes to the hearth first: the practices that take water, meat and nuts home wait for free hands); a fire-tender makes a dedicated wood run only while the stack it last saw is under `HEARTH_GOAL` (as before) and it hasn't seen today that others brought wood (the stack higher than its own feeding explains, by `W3_MARGIN_G`). Its view and measures (`MentalExt17`, `sim::ExtWd3`: wood fed by job, passers' wood, runs, runs held back) are saved and hashed only with it |

**T3-base13n**, **T3-base13w** and **T3-base13nw** are T3-base13 + `forage2`, + `wood3`, + both.
R12+`forage1`+`forage2`, R12+`wood3` and the three arms are pinned and in the threads, resume and
books tests; `tests/wild.rs::forage2_net_return_pays_for_the_walk_there_and_home` and
`wood3_wood_brought_by_passers_and_runs_wait_for_it` check the rules. The walking counter also
counts adults' metres on a forage trip (`walks.csv`'s last two columns, `adult_km` and
`adult_forage_km`), and `long_run --days-log` writes every closed person-day to `days.csv` (who,
group, job, metres, forage metres): measures only.

**The child's larder, day stages and small children kept near** (`research/mind-lab/child-larder-and-day-stages.md`
in the store). Three mode parts, each off by default and hashed only when on (tags `0x0104`,
`0x0105`; `world::Switches` `0x57`):

| Part | Where | What |
|---|---|---|
| `larder8` | `bridge::larder8_meal`, `larder8_sense` (with `winter`, `store2`, `range9`) | a mind that eats at its own larder (`BUSH0`) when the larder last showed it nothing to eat (a starving child fed from the store kept for winter, `range9`) holds, from that meal, that the store put by is food for it: while held, its mind's larder (the people layer's bush) holds what it sees there to eat and what it sees put by (`store2`'s look), at most 9 servings. Renewed by each such meal; lapses `L8_DAYS` (5) felt days after the last. Never "just known" (22.11). The R9 clear of refused walks on being fed is kept |
| `stage2` | `bridge::wander`, `stage2_sense` (with `wander2`) | a wanderer presses on along a leg only until it has walked `STAGE_S` (4 h of its own walking, about 17–19 km) since the last night (`STAGE_NIGHT_S`, 3 h of darkness, by the mind's own `dark_since`); then it stops where it is, its mind's own choices standing, and goes on after the night. Nothing shields it out there: the body model, shelter (only within `SHELTER_M` of a hut) and the packs treat it as anyone |
| `near3` | `world::keep_close2` (with `range2` or `range3`; a labelled world rule) | a child of 3 to 5 more than `NEAR3_M` (100 m) from every adult of its village is walked to the nearest until within half that, while that adult waits (half the child's pace); hunger and thirst escorts go first. Before, a child of 3 to 7 was walked back only beyond `CHILD_RANGE` (1 km) of every adult and of home |

`larder8`'s and `stage2`'s state is one slot, `MentalExt18`, saved and hashed only with either;
their measures are `sim::ExtL8` and `sim::ExtS2`. **T3-base13c**, **T3-base13s**, **T3-base13cs**,
**T3-base13k** and **T3-base13ck** are T3-base13 + `larder8`, + `stage2`, + both, + `near3`, +
`larder8` and `near3`. R12 with each part (`stage2` with `wander2`) and the five arms are pinned and
in the threads, resume and books tests (`stage_modes`); three tests check the rules. `walks.csv`
gains wanderers' legs ended at their camp and wanderer-nights (all, camped out beyond 1 km of every
hut, beyond a hut's shelter): measures only, in every mode.

**Note 06 (births, a lean winter, lethal needs before sleep, 12.43).** More mode parts, each off by
default and hashed only when on; `wild::sim::FIXES6` is them together, and **R4** (`wild::sim::r4()`:
R3 + `FIXES6` + `cap220`, the arousal schedule) and `r4_coarse()` expand from the labels `R4` and
`R4C`. Two small-world R4 runs (24 slots, `bfast`) are pinned and in the threads, resume and books
tests; `tests/wild.rs::births_take_free_slots_and_resume_exactly` covers slots reused and old age.

| Part | Kind | What |
|---|---|---|
| `births` | world rules (labelled) | sex and age for everyone (founders 16–50, lifespans 55–80 years); a woman of 16–42 with reserves of 200 MJ+, in a village whose adults average 150 MJ+, two years after her last child, has a child by a daily chance (one every 3.5 years or so); the newborn's stores come from her reserves; until 3 the child is carried by its carer (its mother, else the nearest woman of its village) and fed from her body (energy and water through both books); a child burns and loses water by its size (10% at birth, adult at 12); at 12 it takes a job its village is short of; old age kills at the drawn lifespan. A newborn takes a free person slot (a dead person's, or an unborn one); its mind is founded with its village's know-how and a copy of its mother's beliefs (`sim::inherit`); everyone else forgets the slot's last owner |
| `cap<N>` | setup | with `births`: N person slots in all (the founders plus unborn ones); at most `sim::MAX_SLOTS` (242), because a look's kind is a byte |
| `winter` | world (scaffolding) and a hand-written practice | nut trees look apart (size 3); wood-gatherers, fire-tenders and those with no job gather nuts in loads of 30 MJ and put them in the larder (`bridge::store_food`) while it looks less than 9 GJ full; nuts, and meat put in in autumn, keep as dried food (0.1% a day, not 1%) and are kept for winter (not eaten from the larder before day 265); nut trees within about 5 km of home; in winter roots regrow 1.5 times as fast, herds regrow every 3 days (not 5), and carcasses keep longer |
| `rest3` | mind (`Config::lethal_wakes`), world sense and bridge | the body senses its hours to its nearest lethal limit at rest (`BodyState::life_h`); under `LETHAL_HOURS` (24) sleep no longer wins (`rest2`) and the need wakes a sleeper |
| `bfast` | test knob | births by a daily chance of 1 in 2 |

```bash
cargo run --release --example wild_survive -- R4 SEED 90 1     # also births, old age, the store, every book
cargo run --release --example wild_gen -- RUN_DIR              # a run with births month by month (people matched by number)
```

**Note 07 (the fixes after note 06's review, 12.44).** More mode parts, each off by default and
hashed only when on; `wild::sim::FIXES7` is them together, and **R5** (`wild::sim::r5()`: R4 +
`FIXES7`, the arousal schedule) and `r5_coarse()` expand from the labels `R5` and `R5C`. Two
small-world R5 runs are pinned and in the threads, resume and books tests;
`tests/wild.rs::wind_stays_near_its_season_and_snow_falls` checks a year's weather, and `a_walk_finds_its_way_round_a_lake` the way round water.

| Part | Kind | What |
|---|---|---|
| `wind2` | world (scaffolding) | the region's wind is pulled back each 3 hours towards a seasonal mean (`WIND_MEAN`: about 3.3 m/s at midsummer, 5.7 at midwinter, more in rain), with storms now and then; inland 50° N means are 3–5 m/s, more on tops and in winter, gales a few days a year |
| `snow` | world | below 0 °C what falls is snow, wetting a fifth as much as rain (`SNOW_WET`); no snow cover |
| `soak2` | world and bridge | wading wets the legs only (`WADE_WET`); standing at water washes only when the air is 15 °C or more (`WASH_WARM`) |
| `hearth2` | world and a hand-written practice (12.39) | a hut shelters its hearth (lighting sees a quarter of the wind); dead wood falls at a woodland's rate (`DEADWOOD_G`); fire-tenders bring wood to the home hearth, keep it stocked to `HEARTH_GOAL` and light it when out (`bridge::tend_home`), by any daylight (`DAYLIGHT`); they leave the autumn store to others |
| `store2` | world and bridge | "nuts are about" goes by each tree's last sighting close enough to judge (`MentalExt3::nuts_seen`); the store's goal counts what is put by (the larder's look shows it to storers); a load is gathered whole before it is taken home, by any daylight; dried food is kept back only while it is being stored, so it stays edible after winter |
| `wake2` | world sense and bridge (12.44) | the body also senses which lethal limit is nearest (`BodyState::life_need`); a need within `LETHAL_HOURS` wakes a sleeper, or beats sleep, only if the mind knows a way to meet it within reach of the hours left (`Mind::knows_way`: a learnt place expecting the appetite's object, or a shelter for the cold) |
| `kin2` | world rules and slots | an orphan's new carer must be within `KIN_NEAR`; with none, the child stays put; carrying a child costs its carer what walking costs the child's weight; a carried child is fed into its reserves; a newborn in a dead person's slot: others forget their expectations of seeing the slot's last owner at places and their sightings of the body (learnt links to its node are still kept) |
| `wstats` | measures | the weather at the huts each hour, the region's wind, hearth hours lit, and where and how each person died |
| `lakes2` | world correction | a walk blocked by water goes round it by a way found on the ground (`world::land_path`, a search over patches that aren't lake) and follows it patch by patch; with no way round, or after 8 hours, the walk fails. `lakes` let go of the shore whenever the way ahead was clear, and in a bay paced to and fro for days |
| `fuelwet` | world (lead notes kln3, 2zd5, 3kk9, s5fv) | dead fuel has its own wetness (`ExtWet`, hundredths of a per mille, dry basis): tinder and kindling are the 1-hour class, sticks and wood lying in a stand the 10-hour class (NWCG timelags), drying toward the air's balance (`wet_emc`, after Simard 1968, cloud standing in for humidity) and wetted by rain by the WRF-SFIRE model (Mandel et al. 2014: toward 250 % with a 14 h lag, nothing under 0.05 mm/h). A hearth's pile has a skin (its first `PILE_SKIN_G` g, scaffolding) that rain wets and a core that follows the skin with the 10 h lag (a named gap, dated 13 Jan); wood put on lands on the skin, so the core burns first. A fire lights from tinder and kindling under `WET_OUT` (30 %, Rothermel's extinction moisture); a going fire burns core wood up to `WET_BURN` (150 %, Penn State Extension's practical most for burning), and goes out when the rain on its square metre and the water in what it burns take more heat to boil off than the wood gives (`drowns`). A full fire lives through 5 mm/h. The hut no longer cuts the hearth's wind (it stands 6 m out). Carried wood keeps its wetness |
| `woodland` | world (lead notes kln3, 2zd5, dpmm) | one patch in 8 (`WOOD3_EVERY`) of dense vegetation (`WOOD3_VEG` and over) is a wood stand, full at the start and gaining its patch's fine woody debris, about 1 t/ha/yr (`WOOD3_FALL_G`: FWD about 14 % of temperate litter; logs left out, so a floor). It is seen from `SEE_DEADWOOD` (300 m), as dead wood on the ground is. Huts' nearest stand: median 424 m, furthest 2.2 km (seeds 1-4; 1 in 80 gave 1.5 and 4.2 km). Each stand's own ground (dense patches belonging to the nearest stand) is a named gap, dated 13 Jan |
| `fvweather` | world (lead notes s5fv, f557, h16h) | one weather: the sky is fv-weather's Lyneham (1962-82) hour by hour (`sky`), not the lab's own 3-hour chain (which rained in a third of all hours, about 9 500 mm a year). Rain is the station's measured day (09-09 UTC) shared over its hours by ERA5's hourly precipitation (`data/rain_hours.bin`, packed by `examples/pack_rain.rs` from fv-weather-hourly's `era5_hourly.py`); ERA5 rains lightly too often, so an hour it gives under a gauge's 0.2 mm tip is dropped and its water given to the day's other hours (14 525 hours in 21 years); 339 of the 3 881 rain days ERA5 called dry are shared over their cloudiest hours. The year: 707 mm, rain (0.1 mm or more) in 10.7 % of hours, about 11 hours over 4 mm/h and the wettest 17.7 mm, uncapped. Cloud and wind are ERA5's; the air is the station's day, low to high, with the lab's daily swing, lapse from 145 m and frost hollows; the chain, cold snaps and "1.5 °C colder in rain" are off under it. Seed n starts at Lyneham's year n mod 21 on 20 March, so a seed's weather is part of the spread between seeds: compare arms on the same seeds. Upslope rain keeps the land's mean at the flat year's (huts about 5 % more, hilltops up to 1.5×). Belongs in fv-weather-hourly in the end (a gap, mine, dated 24 Jan) |
| `riverside` | world, a fault fix (lead notes dtk7, d5wt; with `shore4`) | water you stand in or beside can be drunk, a river as a lake: a drink or wash at a river's place is done where the body stands on a river patch of the same watercourse (one drains into the other), or on land beside one within `SHORE5_M` of its water, as `shore5` does for a lake; beside it and farther, the body walks straight to that water first. A dry reach gives none. Before it, a river was drunk only within reach of its places, one in about nine of its patches, and seed 1's body 143 stood in a river 500 m from the nearest, thirsty, for ten hours. The world knows no frozen water, so none is refused for ice. Hashed `0x0179`. Tests: `tests/riverside.rs` |

```bash
cargo run --release --example wild_weather -- SEED [DAYS] [old]   # a year's weather alone, by season
cargo run --release --example wild_hearth -- R5 SEED DAYS        # hearths, tenders, wood near huts, who knows a way
cargo run --release --example wild_gen -- RUN_DIR                 # with wstats: a weather, fire and deaths table too
cargo run --release --example wild_cost -- CHECKPOINT [DAYS]        # µs a think against places in a map
cargo run --release --example wild_tender -- CHECKPOINT [V] [HOURS] # one fire-tender, hour by hour
cargo run --release --example wild_storer -- CHECKPOINT [V] [HOURS] # a village's storers, hour by hour
cargo run --release --example wild_deaths -- CHECKPOINT [FROM_DAY]  # every death: cause, age, km from the hut, wet, asleep, reserves
```

A bit-identical speed-up came with it: `Runtime::find` no longer builds every link of a node, so
relinking a corrected place to every other place (most of a think in big maps) costs about half.

## Memory: R4's lossless stages 1 and 2

Decision 22.8 in the store. Every change keeps behaviour: the daily state hash, every pin and the
checkpoint bytes are as before (the hash is not redefined; sparse forms feed it the dense stream).

| Step | What changed |
|---|---|
| `Sim::measure` | Looks only at huts and hearths among the made places (an index kept as places are added), not every carcass for every body every tick. `measure_full` runs the old loop, for checking. |
| S1 | `wild::save::save_to` / `save_file` write a checkpoint as a stream (a sizing pass, then 64 kB at a time, the check computed as it goes); `load_owned` reads the body in place. The harness uses both. |
| S2 | The habit studies' counters (`chains::Study`: the exact table, the months, the uncapped tallies) are out of the mind's record: a stand-in run keeps them per slot (`Sim::study`), takes each night's choices after every tick, and puts them back where the file always held them for a save. Mode part `nostudy` keeps none. (24 Dec: that recorder is now off unless a tool asks for it; see "Saves that stop growing" below.) |
| S3 | Expectation rows (`mind::Row`), live and dormant, hold only their non-zero values. |
| S4 | Models of others (`tom::Models`) hold only the ones touched; an untouched model reads as `UNTOUCHED`. |
| S5 | `Mind::trim` gives back vector slack once a night; think-cache patches are allocated to size. |
| L1 | Own links (`store::OwnLinks`): a distance link whose weight is the near formula over its two anchors now, with no valence, keeps only its target (2 bytes) and type (1 byte). Before an anchor moves or goes, the computed links touching it are stored at their current values; relinking makes them computed again. |
| L2 | Dormant nodes (`mind::Dormant`) keep node, anchor, place and night plain and the rest as one varint blob (gap-coded link targets). |
| L3 | Think-cache edges are 8 bytes (target and the GPU's packed word); positions are worked out again for traces. The patch order (weight descending, then position) was already a total order. |

Checks: `tests/memory_fuzz.rs` (differential fuzzing of each structure against its plain form,
and of whole minds on both forms through dormancy, wakes, anchor moves and saves); a shadow build
(`--features shadow`) keeps the old flat list of own links beside the new one and asserts every
read agrees. Write-up: `research/mind-lab/memory-stages-1-2.md` in the store.

## Sleep pace (`Config::sleep_pace`, for WO26)

A mind that naps by its own rules (it chose `Sleep`, `Mind::napping`) used to think at its waking
pace: a great tit thinking every 8 ticks spent a quarter of its thinks asleep. `sleep_pace:
Option<u16>` (default `None`, the old rule: every mode, pin and hash unchanged) sets a slower pace
for naps only. With `Some(n)`, a napping mind thinks (`Mind::due`) only:

- on its heartbeat, every `n` ticks (clamped to 1..=`MAX_DT`, 64: a think's sleep consolidation
  counts the ticks since the last one, up to `MAX_DT`, so a night consolidates as much);
- on a reflex (`Mind::reflex`): pain rising, a creature (hunter or prey) in sight, anything
  coming at the body from within 2 cells;
- on a crossing (`Mind::nap_wake`), against what it felt at its last think (`Mind::nap_last`):
  drowsiness falling below `WAKE_AT` (dawn), hunger or thirst (`hunger2`) rising to
  `WAKE_HUNGER`, cold (`Body::rh[0]`) rising to `WAKE_HUNGER`, and, with the appetite at
  `WAKE_HUNGER`, lethal need or harm (`lethal_near`, `harmed`), which end an exhausted sleep;
- when a procedure or the caller reports back (`procs.wake`, as WO26's layer does on waking it).

The think itself is unchanged: the nap's own rules decide whether it wakes. A body the caller
reports asleep (`Body::asleep: true`) keeps the old rule (it thinks every tick and only sleeps), so
a caller turns the pace on by setting `cfg.sleep_pace = Some(n)` on each mind (not saved: set it
again after a load, as `own_cell`) and keeps passing `asleep: false`. Tests: `tests/sleep_pace.rs`;
the pace-on run is among the hashes built for wasm32 (`hashes::sleep_pace_runs`).

## Rest here (`Config::rest_here`, decision 25, for people and WO26)

A mind slept only at a place with a shelter in sight (`choose`'s "resting at ... sleeps": `rests_here`), so a tired
mind away from its den or hut stood awake all night. In the stand-in world that was hidden by the night rule (sleep
where you stand, a rule outside the mind); without it, 64 % of adult nights were sleepless (store
`research/mind-lab/seednight-sleepless-trace.md`). `rest_here: bool` (default `false`: every mode, pin and hash
unchanged) gives rest a place, "here":
- rest on the mind (fatigue WANTS rest) lends `act(rest) × fatigue / 1000` to the place underfoot's activation,
  and that place is a candidate, so "rest here" competes with every place, a far den included at its cost of
  distance, and weighs more the tireder the mind;
- resting there counts without a shelter in sight;
- at no known place, rest here is the body's own cell, felt as rest feels, and must beat the best place (and a
  held goal by `SWITCH_MARGIN`).

Sleep's other conditions are unchanged: calm, not searching here, `NAP_AT`, `WAKE_HUNGER`. Waking is unchanged: a
nap ends when fatigue falls under `WAKE_AT`. How the spot feels scales the score, so a place's bad feeling weighs
against resting there. No rule says "if nothing else, sleep".

It does not reach the eat branch: food in reach at `EAT_AT` is still eaten before any choice of place or sleep. Nor
does it reach the calm bar (`stress < 400`) or `WAKE_HUNGER`. Hashed in `Config` as `0xb0` when on. Not saved: a
caller sets `cfg.rest_here = true` on each mind, again after a load, as `own_cell`. Tests: `tests/rest_here.rs`, a
fox mind:
- tired far from the den, at a known place without shelter: it rests there (off: it walks to the den);
- tired in open ground: it rests on its own cell;
- two cells from the den: it goes to the den;
- under `NAP_AT`: it keeps going;
- once resting: no step-and-back.

**For villagers (mode part `resthere`, 28 Dec):** sets `rest_here` on every villager's mind, not
wanderers'. With the night rule off (`nonight`) it is how the minds still sleep: over 8 days of
seed 1 in the game's mode, adult nights with no sleep at all were 1.6 % with the night rule, 18 %
without it, and 1.0 % without it but with `resthere`.

**A body's sleep debt (mode part `debtsleep`, `BridgeCfg::debt_sleep`, lead note 6b8q):** each
villager's body keeps a sleep debt, `MentalExt20::s` (per million), the two-process model's S
(Borbély 1982; Daan, Beersma & Borbély 1984): it rises towards 1 awake with an 18.2 h time
constant and falls towards 0 asleep with a 4.2 h one (`debt_feel`, each feed over its felt
seconds). At `DEBT_FORCE` (0.85, about 33 h awake from a night's sleep, past one sleepless night:
Carskadon & Dement 1979) the body falls asleep where it is, whatever its mind wants, unless fleeing
or striking, and stays asleep until the debt is under `DEBT_WAKE` (0.3, about 4.5 h). Both
thresholds [U]. It is driven by the debt alone, never by the hour, and no mind reads it. Saved and
hashed (tags `0x014c`, `0x014d`) only in a mode that uses it. Tests: `tests/debt_sleep.rs`.

**One meaning of "here" (`herewalk`, on in every mode; `BridgeCfg::here_walk`, lead note 85v4):** the
mind takes as "here" only the first of its places within one cell of its map, so at camp, where
the larder, the well, the hut and the hearth share a cell, its best place was often another of
them: it walked there, and the world, which counts a walk within 12 m (`ARRIVE` and its margin) as
done, stopped it at once. At the next think it asked again, and the night rule, which spares a
walk, never laid it down: people stood at the hearth all night (`runs/nights-away/b-wake/` in the
store). With `herewalk` the world's one test, `World::arrived`, is read by the walk itself and by
the feed, which reports what the body already stands at (`Feed::here`); the layer gives the mind
those things' cells (`Mind::here_cells`, transient), where a place counts as the place it is at,
so the mind is offered staying, sleeping when tired or eating within reach instead. The "staying
in the hut's cell means going to the hut" step goes by the same test. The night rule is not
touched. A fault fix, so on in every mode (`noherewalk` turns it off); hashed (tag `0x014e`) when
on; it keeps no state. Save version 6: a version 5 or older file comes from a build without it and
loads with it off, and an older version is written only for a run with it off. Tests:
`tests/here_walk.rs`.

**Food plant places hold what was set for them (`plants4`, on in every mode; `Switches::plants4`,
lead notes qj9i, uxhv):** the places were made four times sparser (`terrain::PLANT_THIN`, about 6
Dec, a try against a full workspace in long-sims note 02) after their stock and growth were set,
and nothing gave each place more, so the valley grew about 0.1 GJ a km2 a year. With `plants4`
each holds and grows `PLANT_THIN` times as much, about 0.4. The figure it is set against is thin:
temperate Mesolithic foragers at about 0.11 people a km2 at the land's limit (Doerfler 2022, from
a search summary only), which needs about 0.34 GJ a km2 eaten. Over a year on seeds 1-3, adults
far from shelter at 21:00 fall from 59-64% to 44-51%, hungry noons from 0.4-1.2% to 0.07-0.31%,
at the same tick time; four times as many places instead cost 1.8 times the tick time and brought
nobody nearer home (store `research/mind-lab/runs/yield-check`). Hashed (tag `0x0173`) when on;
no state of its own. Save version 7: a version 6 or older file loads as its build made it
(`Sim::build_made`): its places keep the stock they were saved with and grow as before. Tests:
`tests/plants4.rs`; three tests of other parts stay on the world they were made on
(`kid_walks`, `seen_water`, `touch_felt`, with `noplants4`).

**The night is the mind's (`nightmind`, `BridgeCfg::night_mind`, lead note bld7; off until
judged):** before it, nobody walked the night by choice: a person's tiredness was the evening light's
drowsiness, from 400 at the sky's dimming up to a cap of 900, gone when the bright sky swung east
(about 00:30), and nothing told the mind how long it had been awake. The bridge's night rule laid
bodies down some hours into the dark but spared any walk to a place, and the place walked to faded
from thought on the way, so the margin a goal keeps had nothing to hold. People walked back and
forth between two places until dawn (seed 2, body 120, 18 Sep; body 173, 24 Aug). With it:
- the night rule is off;
- the body's sleep debt (`MentalExt20`, as under `debtsleep`) is the mind's `Body::debt`
  (`Config::sleep_debt`);
- the drowsiness is a body clock's (`MentalExt27`), the two-process model's thresholds on the debt
  (Daan, Beersma & Borbely 1984): sleep can begin once the debt reaches the upper one, about 0.67,
  and ends when it is down to the lower, about 0.17, both moving 0.12 with the hour. The clock is
  set by the dusk the body sees (`NIGHT_DARK`), placed so sleep comes about 3.3 h after dusk as
  in foragers (Yetish et al. 2015), and a founding mind starts as three days of it leave it;
- the mind's tiredness is that debt against the clock alone, not its memory backlog, and rest is a
  choice only once it reaches the upper threshold (`Config::clock_sleep`): before, people slept
  10.6 h a night by the light, and up to 15.7 h in winter, waking only at daylight;
- exhausted (`REST_YIELD_FULL`), calm, with no threat in sight and no life at stake, sleep wins over
  whatever else pulls, a walk held at its margin included (`Config::clock_sleep`): a walk's held
  goal had beaten rest without limit (seed 3, body 121, 28 nights walking to one place);
- waking is the body's alone: the debt down to the clock's lower threshold, with no rule of
  daylight, naps or hours slept;
- rest where one stands is weighed at a known place too (`Config::rest_at_place`, villagers): there,
  rest's pull had been multiplied by how the place felt, and at a place that felt bad at night more
  tiredness made staying worse;
- where a walk is going is put into thought each think, as the place underfoot is
  (`Config::goal_context`).

The dark costs the body nothing yet (no slower or less sure footing): left for danger step 2.
Hashed `0x0174` (the minds' settings `0x0175`, `0x0176`); its state is each villager's `ext20`,
saved when on. Tests: `tests/night_mind.rs`. Design and runs: the store's
`research/mind-lab/night-in-the-mind-design.md`.

**The hands (`Action::Gather`, `Action::PutDown`; lead note q5f8):** the mind's own acts of taking
some of a thing within a cell into its hands or load, and of putting what it holds down at a thing.
Until now only the bridge's practices (rows 8-15 of the store's `overrides.md`) picked up and put
down. No mind chooses them yet, so every run and every file is as before: a saved action is written
with a new tag (11, 12) only once a mind has chosen one. The bridge turns a gather into the body's
pick-up of that thing, and a put-down into putting the load down. A hearth has no name in a mind
(`Known::id` 0), so no mind can put wood on one yet. Both need the body standing. Tests:
`tests/hands.rs`.

**Fire as the mind's acts (`Action::Light`, `Action::Tend`; lead note mqw1, piece 2):** the mind's own
acts of setting a cold hearth within a cell alight and of feeding a burning one. Until now only the
bridge's practices lit and tended (`chores`, `tend_home`, `wood_home`). No mind chooses them yet, so
every run and every file is as before: they are saved with tags 13 and 14 once a mind has chosen one.
The bridge turns each into the body's own act at that hearth, named since `hearthname`. At anything
else, or a thing the mind doesn't know, they are a stay, and whether a fire catches is the world's
answer. Both need the body standing. Tests: `tests/fire_acts.rs`.

**The where list (`where<K>`; `mind::Config::where_k`; lead notes bz0y and yx8z):** a choice weighs,
besides the places in the 8-node workspace (`think::Params::ws_k`), the K most active places of that
think. Only places its own spreading brought up count (activation above 0), so the mind is offered
nothing it didn't think of. The workspace's slots go mostly to needs and feelings, and a hungry mind's food
places are linked (each place's learnt food link) but many. So each gets a thin share and, in a year of
the game arm's hungry thinks, never got a slot. With `where8`, a spot worth a trip is weighed in 23-53% of
hungry thinks, against 10-26% without (store `runs/forage-counts/`). For villagers only, not wanderers. Off
unless the mode names it (every mode and pin unchanged); not saved (set from the spec); hashed (tag
`0x014f`, then K) when on. It costs about 4% more time a think. Tests: `tests/where_list.rs`.

**Learning from relief (`relief2`, `rhwants`, `hearthname`; `bridge::relief_learn`; lead notes vpwn,
bbun, mqw1 and jm61):** a place comes to matter by what eased a need there, the same for every need,
learnt over a stay (arriving to leaving). Each feed, the bridge compares the felt needs with the last
feed's: thirst, hunger, cold, loneliness, dirt, pain and tiredness. Each fall adds to that need's relief
for the stay, up to 1000. It also notes who and what was there as it eased: the people in sight, awake
only (a sleeper doesn't notice who is there), and a lit hearth in sight. A need's object is read from
the mind itself, as whatever its node wants (a `WANTS` link) and is good (a positive value): water for
thirst, rest for tiredness, comfort for cold, a person for loneliness; pain's want (danger) is never
credited. On leaving, the place's links with that object (`FEELS`, both ways) move `RELIEF_RATE` (300)
per mille of the way towards the relief felt. This is the form of Rescorla and Wagner (1972), with the
relief as what the outcome was worth, and the rate is a declared guess. The need's links with each one
who was there, and theirs with the object, move the same way, so a friend comes to be wanted for
loneliness and a fire for cold. An expected relief teaches little: a hundred drinks at the usual lake
leave its pull where ten did. A need that was pressing on arriving (`RELIEF_PRESSING`, 500) and found
no relief moves the place's links towards nothing, so a place where relief stopped coming loses its
hold. A need that wasn't there teaches nothing. One need, one learner: links between a place and what
the needs want (`mind::Config::relief_objs`, set at founding) are left alone by co-activation
(`Mind::hebbian`), so food and water aren't taught twice. `rhwants` founds cold's and loneliness's
wants (cold wants comfort 600, loneliness a person 500). They were dropped with the other rhythm links
(`rh0`) for the habits S3 study, and dirt's link stays out. `hearthname` has a mind believe a hearth to
be a kind of its own (`hearth_kind`) so that it has a name; before, every hearth had `Known::id` 0. All
three are off unless the mode names them, so every mode and pin is unchanged. They are hashed when on
(`0x0154`, `0x0152`, `0x0153`; `relief_objs` `0x0156`). `relief2` keeps each villager's stay under way
(`MentalExt21`, hashed `0x0155`), saved only for a mode with it. The first form, `relief` (ecdd28c,
`0x0150`-`0x0151`), summed relief with no limit. It was replaced the same day, before any saved run or
pin used it, and its name is refused. `reliefcl` (lead note snpo, `BridgeCfg::relief_only`, hashed
`0x0157`) learns from relief for cold and loneliness only: eating and drinking keep their own learner,
and the needs that had none get relief's. The links relief owns, and each mind's where-list K, are set
when a mind is founded, by whether it is a wanderer. So a newborn in a wanderer's old slot has other
values than the slot's founding mind. Both are saved for a mode that has them, which the tests check
after a slot has changed hands. Tests: `tests/relief.rs`.

**Foreseeing the night (`foresee`; `bridge::foresee`; lead note snpo):** evening, as the eyes see it
(`api::tod_of`: the sun low in the west, never a clock), brings to mind the night a person has learnt
to expect at the place they're at. Each night is watched at the place where they first lie down: how
lonely they were as they fell asleep, and the most cold they felt before morning. A sleeper doesn't
notice who is there, so loneliness is read as they lie down. A night not slept is read from evening on,
at the place where evening found them. On the first morning light, that place's expectation moves
`RELIEF_RATE` per mille of the way towards it, the form of `relief_learn`, so it fades if nights there
stop being cold. While evening lasts, awake, a place expected to bring a cold or lonely night puts that
need on the mind as a cue, half its expected level over `FORESEE_FELT` (100), as a felt need is given.
It is an expectation, read by the mind as the thought of the need; the body is not made colder or
lonelier. Nights at home teach less dread than nights out: on seed 1 over 24 days, loneliness expected
at home is 110 against 217 out, and cold 189 against 204. The rise from evening was tried first and
taught the opposite: evening already finds people out alone lonely, so their rise is small. Children
and newcomers start with nothing to expect. A person keeps `FORESEE_CAP` (96) places, the least
expected going first (`MentalExt22`, hashed `0x0159`, saved only for a mode with it). Off unless the
mode names it (`0x0158`). Tests: `tests/foresee.rs`.

**The place underfoot by what it eases (`placefelt`, lead note ryx8; off by default).** Every think
puts the place the body stands at on the mind (`PLACE_CONTEXT`, 300 a tick). Far from home an hour
before dusk that was about 390 of the 645 the place held, whatever it offered, so home (60) was
hardly ever weighed. With `placefelt` the input is 300 × what the place eases of what is felt now
(`felt`, 0..1000, as the last think left the mind): a place that eases nothing gets none, and what
is seen there still comes in through the senses. Seeds 1-4, 150 days (store
`research/mind-lab/runs/place-felt/`): goal changes mid-walk fall from 0.171 to 0.140 a waking hour
and thirst a little, but nights out alone rise from 59.0% to 60.9%, so it is not the game's. Hashed
under `0x015a` (mind) and `0x015b` (setup). Tests: `tests/place_felt.rs`.

**True warmth (`warm2`, lead notes ryx8, 6s7s and 5kjr; off by default).** A lit hearth warms by
radiant flux from its own wood: `hearth_power` × fv-core's radiant share (`WARM_CHI`, 0.274) over
4πd², on a side of `warm_side` (0.4 m², a guess) absorbing `WARM_ABS` (0.95, a guess), and it
counts against the body's limits for pain and burns (at 0.5 m about 460 W/m², under the 1.7 kW/m²
pain line; there is no contact or ember heat). A hut warms the air `warm_hut` (4 °C, a guess);
each sleeper within 1 m of another loses `warm_huddle` (15%, a guess) less heat, for up to two. A
walk to a lit hearth ends at 1 m or where the skin's heat flow is at or above nothing, and a sleeper
within `WARM_SHIFT` (12 m) edges 1 m nearer when cold and away when sweating. It sets the bridge's
`no_hut`, so no rule walks sleepers to a roof. Seeds 1-4, 150 days, against the game arm and with
the relief stack (store `research/mind-lab/runs/warmth/`, and `warmth/edging/` after a fix: an
edging step on a slant had rounded to nothing, lead note u015): with relief, nights at home go from
14.3% to 16.3%, and sleepers by a lit fire lie within 2 m and feel warm (felt cold 6 within 2 m,
20 at 2-10 m). Those at home with no lit fire within 10 m feel colder than before (about 210
against 86), as the old hearth warmed out to 20 m. A cold sleeper wakes only when the core falls
under 35.5 °C; no measured skin cooling that wakes sleepers was found (Okamoto-Mizuno & Mizuno
2012 report none; with bedding, cold of 3-23 °C left sleep unchanged). In the game arm since 30 Dec
(`GAME_ARM`, with relief and `wanthere`; store `research/mind-lab/runs/game-warmth/`).
Parts `warmhut20`/`warmhut80`, `warmhud75`/`warmhud300`, `warmside2`/`warmside8` halve and
double the guesses. Hashed under `0x015c` with the guesses. Tests: `tests/warm2.rs`.

**The game's people in the truer world (`GAME_ARM`, since 2 Jan 2027, lead notes 26ju, 8e3t,
9pay, dtk7, d5wt, 888y).** The game arm now has the world's three corrections on: `fuelwet`,
`woodland` and `fvweather` (the table of world parts), with a river drunk where you stand
(`riverside`) and the mind's doubt of what brings nothing (`nogain`). The arm before them is kept
as `GAME_ARM_1JAN`, for tests of a part that is off in it. Seeds 1-3, a year from 20 March, with
twins (store `research/mind-lab/runs/stuck-drink/` and `runs/world-corrections/`): no village dies
out, nobody dies of thirst, no sleeper's core falls under 35.5 °C; the most anyone is short of
water falls from 6,959 ml to 5,968; hungry noons fall and thirsty noons rise a little. The busiest
hour costs 9 % more with the three, all of it people doing more; the two fixes' cost is not
measured. Known: a villager far short drinks once (a drink gives at most 2.5 l) and leaves still
about 2 l short, so some days never come back under 2 l, even sleeping by water; the mend, drinking
again while short, is the next change.

**A place learns what a need wants only where it is (`wanthere`, lead note 5kjr; off by
default).** Blocking by the act: a place's link to what a need wants (`mind::Config::want_here`,
the needs' `WANTS` targets of positive value: water, food, rest, and with `rhwants` comfort and a
person) is learnt by co-activation only while a thing that is it, or is of its kind, is in sight
there. An act that needs a thing (eating, drinking, warming at a fire) is learnt where the thing is,
as before; lying down can be done anywhere, so bare ground isn't learnt as giving rest, and a hut
(a kind of rest) still is. Nothing names rest: it follows from rest having no thing but a shelter.
Seed 1 at day 8: places holding rest 240 of 1 808 against 480 of 1 824, rest held 55%, water 96%.
Seeds 1-4, 150 days (store `research/mind-lab/runs/wanthere/`): nights at home 14.3% to 17.0%,
hungry noons 1.52% both, hours short of water 44.7% to 44.3%, out alone 59.0% to 59.4%, walking
+4%. With true warmth, relief and edging: nights at home 19.8%. For the needs that relief learns
(with `reliefcl`, cold and loneliness) the relief learner owns these links (`relief_objs`); `wanthere`
changes only the co-activation learner. Hashed
under `0x015d` (mind, with the list) and `0x015e` (setup). Tests: `tests/want_here.rs`.

**The game arm since 30 Dec** (`GAME_ARM`; the old one is `GAME_ARM_28DEC`, which tests of a part
that was off in it still use): the 28 Dec arm `+warm2+rhwants+reliefcl+hearthname+wanthere`, so
the bridge's rule walking sleepers under a roof is out. Seeds 5-8, 150 days: nights at home 13.8%
to 19.5%, hungry noons 1.34% to 1.49%, hours 2% short of water 44.6% to 46.2% (the bar was 1.5;
accepted as the relief stack's cost), lowest core asleep 36.58 °C in both, deaths 4 and 2, and 3.7%
slower (0.30 ms a game tick). Store `research/mind-lab/runs/game-warmth/`.

**A neighbour felt in sleep (`touchfelt`, lead note 6nrq; off by default).** Relief counted only
people seen while awake, so lying against someone was never learnt as warming. With `touchfelt` a
sleeper's feed carries the bodies lying within 1 m (`Feed::touch`; world switch, hashed `0x015f`),
and when cold eases in sleep relief credits them by the ordinary route, learnt on leaving the stay.
Seeds 1-4, 150 days, on the game arm (store `research/mind-lab/runs/touch-felt/`): links from cold to
a person +2% (seed 1, day 8), asleep adult ticks within 1 m of another 23.0% to 23.3%, and every bar
flat (nights at home 19.76% to 19.73%, hungry noons 1.69% to 1.58%). The mind chooses where to
sleep by place, not by whom to lie beside, so a person learnt as easing cold doesn't move where
anyone lies: a named gap. Not the game's; if nothing uses it by 24 January it comes out (lead
note lfih). Tests: `tests/touch_felt.rs`.

**Choosing to light a fire (`firechoice`, lead notes 7c0b and lfih; off by default).** Before this,
no mind ever weighed lighting a fire: the chores and tend_home rules did it all. With `firechoice`
an awake person who knows how, standing at a hearth that is out with wood on it, lights it when
the cold expected, times what that hearth is learnt to ease (relief's link from cold to it), is
more than the work. The cold expected is the cold felt now, or with `foresee` the cold this mind
has learnt nights at this place bring; a mind that has learnt nothing has only what it feels, and
nothing reads the clock. Only founders know how; nobody learns it yet, because no way of learning a
skill by watching exists (a named gap). Founding pattern: the first time a founder weighs a
hearth, its link from cold starts at no less than half (`FIRE_FOUND`), and relief moves it like
any other link. In the same change the rules stop lighting hearths; they still fetch wood and put
it on. It needs `hearthname`.

Seeds 1-4, 150 days (store `research/mind-lab/runs/fire-choice/`): home nights with the hearth out
at 23:00 were 19.1% on the game arm, 20.0% with `foresee` and 21.9% with `foresee+firechoice`.
Nights with wood on the hearth that nobody lit rose from 83 to 274: the people who are cold in the
evening are seldom standing at the hearth, and lighting fails in the world more often than it
catches. Without `foresee` it was worse still (seed 1, 30 days: 24 such nights against 15). So it stays off and the rule isn't put back beside
it; step 2 (wood, and whatever makes a cold person go to the hearth) is built on top and both are
judged together. Tests: `tests/fire_choice.rs`.

**Things felt here (`feltthings`, lead notes kln3 and pd3b; part 1 of hearths as something cold
wants; off by default).** Relief was learnt only toward the place a person was at. With
`feltthings` a mind also learns which things it felt it at: a lit hearth near, a person beside it.
A remembered thing counts through the place it was felt at, and nothing more (`Config::felt_things`,
`Mind::here_things`, `MentalExt24`). A walk can be to a thing felt as well as to a place. Old world,
seeds 1-4, 150 days, cold home nights: 18.8 / 16.6 / 15.9 / 42.1 % against 16.1 / 16.8 / 17.5 /
34.7 % with `firechoice` alone. No gain there; it is judged again on the new world (`fuelwet`,
`woodland`, `fvweather`). Tests: `tests/felt_things.rs`.

**Foreseeing every body need (`foresee2`, lead notes pd3b and kln3; off by default).** `foresee`
foresaw the night's cold only. `foresee2` (it turns `foresee` on) does the same in one loop over
every body need, in `needs()` order, with no need named (`bridge::foresee2`, `MentalExt25`).
Loneliness stops counting once asleep. At morning each need moves toward the most it reached that
night, at `RELIEF_RATE`. At evening each need expected past `FORESEE_FELT` is cued at half its
level. It is an expectation only, never fed back as a feeling. `fire_choice` reads its expected
cold when `foresee`'s own is absent. Tests: `tests/foresee2.rs`.

## The place cap that holds (`Config::place_cap_hard`, for WO26)

`Config::place_cap` (WO29) is soft: past the cap, `make_room_for_place` puts the least-used place
to sleep, but never one where something is expected (`IGNORE_BELOW` or more), and for an animal
that forages that is almost every place. WO26's animals held 200–250 places each (one 1,052)
against a cap of 24. `place_cap_hard: bool` (default `false`: the soft rule, every mode, pin and
hash unchanged) makes it hold: with `place_cap` set, the mind's own places (those learnt in its
life, `>= young_from`), awake and dormant, never number more than the cap.

To learn a new place with the cap full (`Mind::make_room_hard`, from `add_place`):

- a dormant place goes first, the longest dormant (it has no live link: it is worth nothing);
- else the awake place worth least, `Mind::place_worth`, all integers: its **expected gain** (the
  expectations at it, per mille: a thing that answers a need, edible or a shelter, in full, another
  landmark at a quarter, plus the place's own value above 0), **net of distance** from home as
  choice discounts a place, `walk_cost / (walk_cost + d)`, and **decayed** by the nights since it
  was last in sight (seen, visited or confirmed), `PRUNE_NIGHTS / (PRUNE_NIGHTS + nights)`; ties
  to the one longest out of sight, then the lower index;
- never forgotten: the place underfoot (`Mind::at`, where the body stood at the last think) or at
  the new cell, home (the learnt place of the highest own value: the den, the camp), the intent's
  and the walk's target, the puzzle's place, a place a plan expects something at, and a place with
  a word (`named`), a habit's (`stored_nodes`) or someone's node (references held outside the
  graph). With every place kept, a new one is added over the cap.

The place is **forgotten**, not frozen: its links of the mind's own (or its dormant record) go,
with any dormant record's links to it, and the new place takes its node and index. So the mind's
place list, its loops over it and its saved size stay flat, where cold storage would grow by a
record a place. A revived dormant place keeps the count (dormant to awake). Not saved in
checkpoints: set it again from the spec, as `place_cap`.

**Villagers:** the stand-in world's mode part `pcap<N>` sets `place_cap = N` and the hard cap for
every villager (founders after founding, newborns at birth): e.g. `T3-base17+pcap24`. Hashed in
each mind's `Config` (tag `0xb1`, after `place_cap`'s `0xa2`), only when on.

**WO26 sets** `cfg.place_cap = 24; cfg.place_cap_hard = true;` on each bounded mind
(`brain::place_cap`), and again after a load.

**The forager** (`hashes::forager`): a fox without spare slots walking a field of 900 berry
bushes, learning a place at each, food expected at all. `--example pcap_bench` (µs per think and
the saved mind, no cap, soft and hard cap of 24); tests `tests/place_cap.rs` (the cap holds over 12
days, the soft cap doesn't, the save stays flat, the places worth most are kept, underfoot and
home kept, villagers under `pcap8` never over 8); `hashes::place_cap_runs` (forager and small
village, cap off and on) are among the hashes built for wasm32.

**The loops over `place_nodes`** (`place_index_at`, `absences`, `learn_expectations`, `ended`,
`choose`'s `here`, `go_dormant`) already skip unlearnt places, or match none (a dormant place's
anchor is "unlearnt"). Measured on the uncapped forager at 889 places (callgrind, 4 days), they
are under 4 % of its instructions; its cost is spreading and `felt_in` over the places' links (the
`NEAR` links grow with the square of the places). With the hard cap the list holds the founding
places plus the cap (forgotten nodes are reused), so no loop was changed.

## Sleep debt (`Config::sleep_debt`, decision 25, for WO26)

`rest_here` gave rest a place, but three of WO26's soak cases stayed awake (store
`research/mind-lab/sleep-debt-design.md`): a roe with food always in reach grazed day and night; an animal under
steady stress 467 with a wary thing in sight never slept; a starving hare whose eating gained nothing never lay
down (6bab609). WO26 kept them going with body rules (tired overrides the senses, roosting's put-to-sleep, its own
nap end). `sleep_debt: bool` (default `false`: every mode, pin and hash unchanged) weighs tiredness in the mind
instead, each change a drive against a drive, with no fallback:
- **`Body::debt: i32`** (0..1000), new: the body's true tiredness, the homeostatic half of the two-process model
  (Borbély 1982), rising while awake and falling while asleep, as the layer counts it. `Body::drowsy` stays the
  circadian half. Hashed only when not 0; in checkpoints only with the switch on (the senses a mind buffers
  carry it). 0 for every other layer.
- **Fatigue** is `clamp(max(pressure, debt) + drowsy - DEBT_DROWSY_MID, 0, 1000)` (`Mind::fatigue_of`;
  `DEBT_DROWSY_MID` 500 [U]; off: `max(pressure, drowsy)`). The thresholds move with the hour (Daan, Beersma &
  Borbély 1984): sleep comes at `NAP_AT`, and the nap's own rule ends it under `WAKE_AT`, so waking follows the
  debt as it is slept off, sooner by day than at night. No body rule ends a nap. (Tried and not kept: ending a
  nap on the debt alone, the hour's drowsiness only delaying it. WO26's debt is paid two ticks for one, hours
  before dawn, so great tits woke in the dark: asleep 56 % of the dark against the 80 % its `tests/sleep.rs`
  asks. A rested deer in its drowsy hours sleeps on unless a need wakes it, below.)
- **Eating competes with rest:** while rest is on offer (`Mind::rest_offered`: napping, or fatigue at `NAP_AT`,
  calm and not kept from sleep; rest on the mind and no need pressing), food in reach is eaten, and food in sight
  walked to, only while its need beats `fatigue × REST_OVER_FOOD / 1000` (1000 [U]) or is desperate
  (`DESPERATE_AT`); otherwise rest competes in `choose`. With no rest to take, the need eats (no dead band
  between the need and `NAP_AT`).
- **Calm rises with tiredness** (`Mind::calm_for_sleep`): `arousal < 300 + fatigue/4 && stress < 400 + fatigue/2`
  [U]; fleeing still comes first.
- **Hunger's pull fades when eating gains nothing** (`Mind::faded`, `hunger_drive`): `Mind::eat_nogain` counts the
  ticks of eating since the appetite last fell; while rest is on offer, the drive the eat branch, sight,
  `can_eat`, the moods (`Mods::hunger`, so places that answer it pull less) and the `WAKE_HUNGER` gates read is
  scaled by `1000 - eat_nogain × 1000 / NOGAIN_TICKS` (480 ticks, 2 h at WO26's 15 s [U]). A mind with no rest
  to take feels its need in full. It resets when the appetite falls and at waking. `harm1` compares the needs
  unfaded (the fade weighs a need against rest, not against the other need). Saved with the switch on;
  hashed with it on.
- **Asleep, a need is weighed as awake** (`Mind::wakes_for_food`): with something edible in sight, a need at
  `EAT_AT` or more wakes the nap if it is desperate or beats `fatigue × REST_OVER_FOOD / 1000` by the margin a
  running choice keeps (`SWITCH_MARGIN`), the bite's own weighing; `WAKE_HUNGER` no longer wakes it on its own.
  A deer a fifth fat (hunger 550-650) wakes to feed instead of sleeping 6 h on end.
- **A need presses only towards food the senses offer** (`Mind::pressed`, `wakes_for_food`): with nothing
  edible in sight, no need wakes a nap or keeps the mind from one. In the dark a great tit sees no food, so
  hunger doesn't wake it at 04:00 to fly about; it wakes at dawn.

WO26's trial (store `wip/wildlife-ten`, 24 Dec) found these faults in the first version (51298a0): food too
tired to bite was walked to on the spot; a need under fatigue but below `NAP_AT` could neither eat nor sleep;
past the old cap `harm1` set the faded need against the raw one and stopped eating; and hunger faded whatever
the fatigue, so rested deer stopped eating for good (7 of 8 starved in 16 days, seed 2).

Hashed in `Config` as `0xb2` when on. The switch isn't saved: set `cfg.sleep_debt = true` on each mind before a
load reads into it, as for `rest_here`. With it on, a checkpoint holds `Body::debt` in each buffered sense and
`eat_nogain`, `nogain_last` after the mind's other fields (`long::ck`, `Cx::debt`); files of minds without it,
and the format version, are unchanged.

**WO26 sets** `cfg.rest_here = true; cfg.sleep_debt = true;` and each tick
`body.debt = (awake × 1000 / SLEEP_DEBT_FULL).min(1000)` from its `awake` count (a tick for each tick awake, two
back for each asleep), with `body.drowsy` the hour's curve as now. It can then drop `spent`/`worn` (drowsiness 1000,
hunger 0), roosting's put-to-sleep and the nap-end rule. With `sleep_pace`, a paced nap notices the debt's fall at
its next heartbeat (`nap_wake` reads the faded appetite, not the debt; with nothing edible in its cheap sense,
hunger is weighed at the paced think).

**WO26, before turning it on:** set `cfg.sleep_debt` before a saved mind is read (`save::read_brain` sets it
after `mind_ck`; with the switch on, the mind's own description now holds the debt and the count, so WO26's own
copies of them can go).

Tests: `tests/sleep_debt.rs`, a fox mind with `rest_here`, debt fed as WO26 counts it, on against off:
- food always in reach (hunger 400, fatigue 900): off eats every tick; on sleeps at once, wakes as hunger comes
  to beat tiredness (117 ticks), then eats;
- fed in the dark: on sleeps 398 of 400 ticks (bouts 200, 124, 74), not feeding bouts; off bites first; in open
  ground with no cover it sleeps on its own cell;
- steady stress 467, the dog in sight: off 0 ticks a day; on 150 a day (3 h is 50);
- starving with no gain (hunger 950, `life_h` 10): off eats 600 of 600 ticks; on eats 178, then sleeps;
- no step-and-back once resting;
- waking: the nap ends on the first think with debt + drowsiness under `WAKE_AT` (by day; at night only when
  drowsiness falls at dawn, 380; by day at 366);
- WO26's faults, each failing on 51298a0: food too tired to bite isn't walked to (`sight_options`); a need under
  fatigue below `NAP_AT` eats; past the old cap (`harm1`) it eats on until the fade lets rest win; rested, with
  eating gaining nothing for 700 ticks, it eats every tick, its felt hunger unfaded, and tired, its felt hunger
  fades; hungry (950) in the dark with no food in sight it sleeps, by food it eats; a
  rested, hungry deer (hunger 450, drowsiness 650) wakes to eat with debt left, and with no food in sight sleeps
  on; a mind thinking every 4 ticks, saved and loaded mid-fade, ends as the unbroken run.
`hashes::sleep_debt_runs` (off and on) are among the hashes built for wasm32.
## Saves that stop growing (stand-in world, `wild::save` version 3)

From `save-growth-trace.md` in the store (T3-base17 + `pcap24`, seed 1: the file grew 6.14 MB from
day 60 to day 480, 55 % of it the habit studies' counters). Two changes; neither changes what a mind
does, any hash or any pin, and the mode string is the same:

- **The study counters** (`chains::Study`, measures only: never hashed, never read by a mind) are
  kept by a lab-side recorder outside the minds (`Sim::study`), and it is **off unless a tool
  turns it on** with `Sim::record_studies()` after `build` (or loads with
  `wild::save::load_studies`). Off, a run holds none, its minds pass none on, and its saves carry
  none. On, a save carries them after each mind's chains and its load goes on recording. No tool
  reads the stand-in world's counters today; the village-year examples (`habits_s1`, `habits_year`, *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
  `habits_s3`, `habits_s3_year`) read theirs from their minds, as before (`people::sim` runs and *(Some programs named here were deleted on 2 Jan 2027; last at `2aa5c364`.)*
  `long::checkpoint` files are unchanged, so their pinned file bytes stand).
- **Expectation rows are saved sparse**: `long::ck::FORM` writes a row's width, its count of
  non-zero cells, then each one's key (as a gap) and value; `FORM_DENSE` is the old form. `Cx::writer`
  and `Cx::reader` stay in `FORM_DENSE` (the wildlife spike's saves and the village checkpoints are
  unchanged); `wild::save` version 3 uses `FORM`. **Version 2 files still load** (read dense, their
  counters dropped unless `load_studies`), and `save_version(.., 2)` still writes them byte for byte
  as earlier builds did. Other versions are refused ("format version N, this build reads 2 to 5").
- **Version 4 (27 Dec, bug 84) saves each mind's `fade_now`** under `emptyfade`: the tick it last
  checked its found-empty notes, which a loaded mind read as 0 and so took every old note as fresh.
  **What an old save does:** a version 2 or 3 file still loads, and each mind takes `fade_now` as its
  last think (`Mind::last_think`), the tick the field was last set at, or 0 without `empty`, where
  it is never set. So an old `emptyfade`+`empty` save plays on as the unbroken run did; without
  `emptyfade` nothing changes. Tests: `tests/save_fade.rs`, and life-soak's
  `a_loaded_village_doubts_old_empty_spots_as_much_as_before` (WO31). The file pin in
  `save_size.rs` moved only by the version field and the end check: the same run written as
  version 3 still gives version 3's pin.
  **Its brothers:** `tests/save_every_field.rs` saves and loads a village with 15 mode parts on and
  compares every field of every mind and of the world (as `Debug` prints them) with the unbroken
  run's, so a field added later and lost by a save fails it. Only named caches and fields set
  again before each think may differ (the test lists each with its reason). On 27 Dec it found
  no other lost field.
  Its second test, `every_saved_field_is_hashed_or_named`, reads the source: every field a save
  writes is in the state hash, or named with its reason (fixed at birth, a debugging switch, set
  each step; the world's `x_tally`, a measure). It found `fade_now` and the last think's report
  (`Mind::last`), which the next think reads.
- **Version 5 (28 Dec, uax2) hashes both** (`Mind::hash`): the body is version 4's byte for byte,
  but the stored hash, which a load must match, now covers each mind's `last` and `fade_now`, so
  every pin of a run with minds moved. Village checkpoints (`long::checkpoint`) move to version 2
  for the same reason. **What an old save does:** a version 4 or older file (version 1 for a
  checkpoint) loads, checked against the hash its builds made (`mind::hashed_as_before_report`),
  and `save_version` still writes it byte for byte as they did
  (`a_version_4_save_is_the_old_file_and_still_opens`,
  `a_version_1_checkpoint_is_the_old_file_and_still_opens`). The pins moved only by the hash:
  every pin of 28 Dec's main is what today's code gives with minds hashed the old way.

T3-base17 + `pcap24`, seed 1, the run's own checkpoints re-saved: day 240 25.66 MB to 19.03 MB, day
480 28.33 MB to 20.14 MB (growth from 240 to 480: 2.68 MB to 1.12 MB; with the counters kept,
version 3 is 22.33 and 24.97 MB). What still grows is the minds' known things and forage patches,
which have no cap yet. Tests: `tests/save_size.rs` (the recorder off and on gives the same hashes;
a resumed run follows the unbroken run's hash day by day; version 2 files load and run on; sparse
rows round-trip and bad ones are refused; the small `pcap8` village over 480 days stays under
0.9 MB, its expectation rows stay bounded, and it grows from day 240 to 480 less than half as much
as with the counters: 0.79 to 0.85 MB, against 1.02 to 1.17 MB); `hashes::save_runs` (a version 3 file's bytes and
its resumed run) are pinned and among the hashes built for wasm32.

## A mind from a damaged file (`long::sound`)

A save may come from anyone, or be damaged. The thinking code indexes by what a mind holds and does
not check it again each tick, so `long::sound` checks it once, as it is read: the anchors before
anything is sized by them, the added links before they are laid out, then the whole mind (every node,
link, place and kind exists; lists keep the order they are searched by; amounts are in range; nothing
is from after the save, by the mind's own clock). What doesn't fit is refused with
the reason, never mended, and nothing is checked per tick. A layer that saves the parts `Ck for Mind`
skips calls `sound::beside` after reading them; a person's own links into its mind are checked with the
person. **A new saved field that the thinking indexes or multiplies by needs its line there**, and
`tests/damaged_minds.rs` (people) and the animals' `a_damaged_mind_is_refused_or_lived_with` run long
by hand (`CASES=100000`).

## Standing up (`Config::stand_choice`, decision 25, for WO24 and WO26)

WO24's bodies stood up by themselves: after a fall (`fv_body::Mode::Lie { ticks }`, up at 0) and on
coming round from a faint. Under decision 25 the mind chooses to stand. `stand_choice: bool`
(default `false`: every mode, pin and hash unchanged; hashed in `Config` as `0xb3` when on; not
saved: set it from the spec or mode, again after a load, as `rest_here`) adds:

- **The percept: `Body::lying: bool`**, set by the layer that feeds the mind every tick: the body is
  on the ground. Hashed only when true; in `long::ck` files it rides as `asleep`'s second bit, so
  files without it are byte for byte as before.
- **The act: `Action::GetUp`.** While lying, the mind thinks as if standing, then weighs what it
  chose. An act that can be done lying (eating what is in reach, sleeping, calling out, freezing,
  staying) is done lying. One that needs the feet (`mind::needs_standing`: a walk, a flight, a
  charge, a braced hold, a snap) is weighed (`Mind::stand_worth`), all per mille:
  - **standing** is worth what it is for: `STAND_DANGER` (1000 [U]) for a flight or a fight, else the
    strongest need (appetite, cold, loneliness), at least `STAND_GOAL` (500 [U]); staying put
    `STAND_IDLE` (300 [U], an awake body's own pull to its feet); plus **fear** (arousal, the acute
    alarm). A frightened body rises at once.
  - **resting** is worth `(fatigue + pain) × REST_DOWN / 1000` (750 [U]: under 1000, so a strong need
    always comes to stand a healthy body; under `STAND_GOAL` up to fatigue 666, so a body no more than
    a day's tired gets up for any goal). An exhausted or badly hurt body stays down.
  - standing wins: `GetUp`; else it rests lying (`Stay`; it sleeps there only if `choose` itself
    chose sleep, as for a standing body). Staying lying is weighed too, as standing for `STAND_IDLE`.
    `GetUp` goes on between thinks while lying, and
    the mind thinks again once up (`Mind::ended`).
- **No new rule.** The body refuses `GetUp` only when it can't (a capacity it lacks).

**For WO24 (fv-body).** mind-lab doesn't depend on fv-body; the bridge is the layer that drives a body
from a mind (WO24's or the showcase's). It:
- sets the body's `rise = Rise::Chosen` (WO24's patch 12, on its wounds patch 10; default
  `Rise::ByItself`, today's timer) on each body whose mind has `stand_choice` on;
- sets `Body::lying = true` while the body lies on the ground, whichever way it got there: fallen
  (`Mode::Lie { .. }`), fainted or coming round (`Body::faint != Faint::No`, people's
  `Mode::Collapse` before death), and a lying posture it chose (`Mode::Rest` with `Posture::Lie`,
  animals' `Mode::Posture` with `posture.lying()`), and sets `cfg.stand_choice = true` on that mind;
- maps `Action::GetUp` to `fv_body::Act::Stand` (from a fall or a faint only `Act::Stand` works:
  a walk is refused there, as the mind never asks one while lying); the body answers
  `Some(Outcome::Refused)` while it can't (`Body::can_rise() == false`: still dazed, falling,
  fainted without blood enough, collapsing, or the store can't pay), else `None` and then
  `Outcome::Up` 2 s later, after which the bridge reports `lying: false`. A refusal needs no reply: the mind, still lying, weighs again at its next think;
- with patch 12, the fall's `ticks` count only the daze (`Mode::Lie` stays at 0), and nothing
  stands a `Rise::Chosen` body but `Act::Stand`. Per body: people first; animals keep their timer
  until WO26's minds set the switch.

**For WO26 (spikes/wildlife).** `brain.rs` drives its minds through `Mind::live`, so it gets the
choice
by setting `cfg.stand_choice = true` on each mind (again after a load), `body.lying` in the `Body` it
builds (line ~858; `false` today), and mapping `Action::GetUp` in `to_intent` to the body's own
rising (today the compile fix maps it to `Intent::Alert`, never reached while the switch is off).

**The bridges here.**
- People world (`people::world::World::stand`, hashed only when present; not in `long::ck`
  files): `World::fall(deer, i)` and `World::faint(deer, i, ticks)` lay a person or a deer down;
  `Body::lying` is sensed; lying, acts that need the feet are not done and `GetUp` stands the body
  once `Lying::weak_until` has passed (else it is counted in `Stand::refused`). `Stand::auto` is the
  old rule (up by itself after that many ticks), for comparison. Scenes: `village::stand`.
- Stand-in world (`wild`, mode part `stand`: `Switches::stand`, tag `0x58`, and each villager's
  `stand_choice`, set from the mode at founding and so restored by a load's rebuild):
  `World::fall(i)`, `World::faint(i, secs)`; the body's feed carries `BodyState::lying`; the bridge
  passes it to the scene; `Act::GetUp` (save code 18). Lying, a body doesn't walk and does only
  eating and drinking; its posture is `Lying`. `World::x_stand` (who lies, rises and refusals) and the
  scenes' `stand` are saved only with the part.

No source gives a time to stand after a fall, so there is no gate row; the stability check stands in.

Tests: `tests/stand_choice.rs` (a fallen villager hungry by a bush stands at once and eats, off it
lies there, the old rule rises at 40 ticks; a fainted one is down for its 60 ticks, its tries
refused, and up as soon as it can; a tired deer rests lying, then rises at once and runs when a
person comes in sight; at dusk a little hungry it rests lying, very hungry it stands; two days of
falls in villages of 12, three seeds: every fall ends standing within a day; the stand-in world's
fallers stand by their own choice, the fainted one is refused first, and a run saved while they lie
resumes as the unbroken one). `hashes::stand_runs` are among the hashes built for wasm32.

## Is this food worth it (`Config::forage`, decision 25, for WO26)

WO26's wildlife layer weighed food itself: it kept each animal's rate of feeding and hid food worth
less from the mind as not available. Under decision 25 the mind does the weighing.
`forage: Option<Forage>` (default `None`: every mode, pin and hash unchanged; hashed in `Config` as
`0xba` when on; not saved: set it from the spec, again after a load, as `rest_here`) adds:

- **The percept: `Sense::worth: Option<Worth>`**, from the layer: `of`, each food in sight with what
  eating it would pay, net of the walk (any unit, the same for all); `got`, what last tick's eating
  paid (`None`: it didn't eat). Hashed only when `Some`; not in `long::ck` files.
- **The expected rate, `Mind::forage_rate`**, a running mean of what eating pays over
  `Forage::span` ticks (the marginal value theorem's habitat average, Charnov 1976 [S]): a hungry
  awake tick after its first meal that got nothing counts at 0 (asleep, napping, drowsy, fleeing,
  charging or at a meal, it doesn't). A worse rate is learnt faster as hunger grows: over span x (1 - felt
  hunger)^3, never under `Forage::floor`. With `Forage::harm_settles`, past the old cap of hunger
  any food is worth it. Saved by `long::ck::forage_ck`, after the mind, by a layer that has it on.
- **The comparison, in `choose`.** Food in reach worth less than expected isn't eaten on sight, and
  a meal stops between thinks once it is worth less (`Mind::can_eat`). Food in reach worth what it
  expects isn't eaten outright either while food in sight looks worth more (`Mind::forage_better`):
  food in reach is held a quarter higher (`SWITCH_MARGIN`), ground elsewhere is judged halfway
  between what it shows and the expected rate (others may have been there), and the two compete as
  sight options on that scale. A priced food in sight scores in proportion to its worth against the
  expectation and loses to **looking elsewhere** (the hunger's own object, as felt) when that scores
  higher; nothing is hidden. `Mind::forage_pick` names the best food found worth it, for the layer.
  The log (`why`) gives the expected rate, the food's worth and how they compared.

Tests: `tests/forage.rs` (off, the worth changes nothing; the rate is learnt from what eating
yields and wears off faster when hungry; food worth less is weighed, not hidden; a hungry mind
settles for less; food in reach competes with better food in sight; resumed equals unbroken).
`hashes::forage_runs` are among the hashes built for wasm32.

## Where to look for food (`Config::new_ground`, WO34)

The wildlife layer chose where a hungry animal went when nothing in sight was good enough, and walked it there. With
`new_ground: Option<NewGround>` (default `None`: every mode, pin and hash unchanged; hashed as `0x0180` when on; not saved) the mind
chooses, in `ground.rs`:

- **It remembers** up to 16 grounds it fed on, with what they paid, and 16 it looked over, with the best it saw. Memory of a ground fades
  towards what it hopes of ground it doesn't know, not towards nothing.
- **Its hope** is born with it (`NewGround::hope`), learnt from what unknown ground turns out to hold, and fades back to the inborn one.
- **A walk is weighed** by what it should pay over a stay less what the walk burns, over the stay and the walk (`Worth::trip`, from the
  layer: what a cell's walk costs, how long it takes, where its young wait). One that doesn't pay is no option, and the animal stays.
- **It competes** with home, rest and the rest by hunger's own pull, as food in sight does; hunger pulls to whichever of the two pays more.
  The walk under way keeps a goal's margin (`SWITCH_MARGIN`).
- Past the old cap of hunger, food must pay what the best walk would, instead of nothing: a starving animal leaves poor food for better
  ground it can reach, and eats anything when there is none.

`Config::thin_food` (hashed as `0x0181`) is for a layer that hides no thin food: what food must pay rises with the stress felt. The state is
`Mind::ground`, hashed under `0x0182` and saved by `long::ck::ground_ck`, only when on. For minds with one appetite.
Tests: `tests/ground.rs`; the third of `hashes::forage_runs` is built for wasm32 too.

## Fright (`Config::fright`, WO34)

The wildlife layer decided when an animal bolts: at a fixed distance, whatever came and however it came. With `fright: Option<Fright>`
(default `None`: every mode, pin and hash unchanged; hashed as `0x0187` when on; not saved) the mind decides, in `fright.rs`. The layer
calls `Mind::live_near` in place of `Mind::live`, with the creatures the animal has noticed (`near`, over its `Looks`), and says nothing
of what they are.

- **One sum:** how bad the thing is, times how it comes, falling with distance (`half`, one figure for each species). It goes when that beats
  what staying is worth: a meal by its hunger, and more for a young one lying hidden. Standing, passing and straight on are
  not separate rules: what counts is how fast it comes and how near it will pass.
- **How bad** a stranger is starts the same for every kind and is learnt (`Config::memo`): worse after a harm, less after meetings where nothing
  happened, and it fades back to what it was born as (`MemoCfg::kind_fades_to_prior`, `alpha_unharmed`).
- **Where it runs, and how far** (`Mind::way`): of sixteen ways, the one that soonest brings it where nothing it sees is worth running from, by the same
  sum over every creature in view. The layer ends the run there, partway through a tick if need be.
- **Running grows dearer** with every second run, more so for a hungry one, and eases with rest.
- **Company that does nothing** grows familiar: a kind that is long in sight and does no harm counts for less when it only stands there. One harm undoes
  it, and how it counts when it *comes* is untouched. It holds as near as they stood when it learnt it, and less the nearer they are than that: a hare used to
  foxes lying 40 m off still goes when one strolls up. Without these three, hares shuttled between two grazing roe until they starved.
- **It runs on** by the same sum, then stands and looks (`Action::Freeze`) for as long as it is warier than it is hungry.
- **Between two thinks** (`Mind::comes`): a layer with long ticks asks second by second, so how near a thing may come doesn't hang on how often the
  world looks. Looks 50 ms and 15 s apart agree to within about a metre in the wildlife layer.
- With it on, the mind's older answers to danger (the danger role's response and `FLEE_AT`) step aside.

`half` is fitted to measured distances (roe 44 m, brown hare 70 m from a walker), and that all go from a stranger standing at 10 m is fitted too.
**A known miss:** a hare lets a passer come only about a quarter nearer than one walking straight at it; a third was wanted.
The state is `Mind::fear`, hashed under `0x0188` and saved by `fright::fright_ck` and `looks_ck`, only when on. Tests: `tests/fright.rs`, which also changes bytes in
a saved fear in 30,000 ways.

## A night's work by time slept (`Config::night_fade`, for WO26)

`Mind::sleep` did one night's work at every call: consolidation, the fading (`fade_own`,
`fade_spent`, `prune_places`, with `dormancy` `fade_expectations` and `go_dormant`) and
`nights += 1`. An animal sleeping in two bouts forgot twice as fast, so WO26 filed a night at most
once per 18 h. `night_fade: Option<u32>` (default `None`: every mode, pin and hash unchanged; hashed
in `Config` as `0xdf` with the value when on; not saved: set it from the spec, again after a load, as
`rest_here`) gives the ticks of a full night's worth (24 h in the layer's own sense ticks). With it,
`Mind::night` that sleeps calls `Mind::sleep_for(s.tick, day)`, which does the work owed for the time
since the last such call (`Mind::night_at`; the first call owes one night):

- **consolidation** spends `B(t) = t x NIGHT_TICKS x SLEEP_BUDGET / day` (floored, `i128`) for `t`
  ticks into the night; the time is cut at each whole day and each piece `[a, b)` spends
  `B(b) - B(a)`, so the budgets telescope: any split of the same time spends the same total, and a
  whole day exactly one night's budget;
- **at each whole day crossed**: the day's novelty resets, then one night's fading (the small
  table's forgetting first) and `nights += 1`. A part of a day fades nothing; it carries in
  `Mind::night_part` (under `day`);
- **every call** wakes the mind rested, as `sleep` does (activation cleared, arousal and stress 0,
  mood halved, fatigue from the backlog, no goal) and trims.

A gap of more than `NIGHT_FADE_MAX` (7) days is cut there. Lying awake (`skip_sleep`) does no
sleep, so its time is owed to the next sleep. `night_at` and `night_part` are saved (after the
mind's other fields, as 0e9b0fb saved `Body::debt`) and hashed only with the switch on.

**Residue.** Fading is per whole night, so it is exact. Consolidation's budget is exact, but it is
spent greedily (episodes while their cost fits, then fast weights by size, `t x share / 1000`
floored per transfer): when a link's transfer is cut by a call, the two floors can lose a unit of
slow weight, and a backlog over the first part's budget can be spent in another order. Measured on
a villager after a morning plus 40 strong episodes (backlog 23 000-27 000): 2, 8 or 24 equal
calls a night end exactly as one; 240 (one a sleep tick) leave 1-3 of ~130 links 1-2 off; 1200,
11 links up to 8 off. The mood halves at each call, and rightly: each bout of sleep ends in a waking (mood is not memory).

Tests: `tests/night_fade.rs` (two calls 12 h apart remember as one after 24 h; one call after 48 h
as two 24 h apart, and a part carries; off, `night` is the old `sleep` at every call; saved between
two half-nights ends as unbroken). `FV_NIGHTFADE_OFF=1` runs the first two with the switch off,
where they fail; its runs repeat). `hashes::night_fade_runs` (the forager over 4 days, a night a
day, with and without a noon nap, off and on) are among the hashes built for wasm32.
