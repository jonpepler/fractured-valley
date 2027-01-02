# Spike: wildlife (WO26)

Wild animals as individuals with bodies (booked matter and energy), minds (the mind lab's one mind model, used as a library) and ecology, in a labelled stand-in valley on 8 m tiles. Design, research and gates: `research/wildlife-2026-12-22/` in the private store.

```bash
cargo test --release                          # books exact every tick, determinism
cargo run --release --example probe           # three years with the test driver (not behaviour)
cargo run --release --example perf -- 30 125 1 4   # cost per animal, state hash
cargo run --profile long --example long -- SEED SIZE YEARS OUTDIR      # long run with minds, monthly checkpoints, resumes; WILD_THREADS=N with cores to spare
cargo run --profile long --example day_hashes -- SEED SIZE - DAYS      # the hash of world and minds each day: is a faster build still the same valley?
cargo run --release --example record -- --minds ...                   # CPU clip; GPU clips: render/ (own workspace)
```

Status: bodies, books, minds (mind lab), predation, the open edge, saves, measures and drawing are in. Population gates (8 seeds × 20 years) are running.

**One recipe for the animals.** `MindBrain::new()` makes the game's animals, and the showcase, the soak tester and every valley use it (`tests/the_games_animals.rs`). A trial is named (`MindBrain::trial`, `WILD_TRIAL=unbounded` for `long`) and `long` prints which it ran. Off until asked for: `open_edge` (on in the gate valley) and `winter`, the recorded snow (`WILD_WINTER=lyneham`). A world with its own weather tells `Sim::lay_snow` each day what lies: fv-weather's snow is the same as the valleys' on every day of its 21 years (`tests/given_snow.rs`).

| Module | What |
|---|---|
| `units` | Ticks (15 s), tiles (8 m), substances and their energy per mg, `Mass` bags |
| `species` | Roe deer, brown hare, red fox, great tit by parameters, with sources |
| `world` | The valley: habitats, plant tissue (fleshy fruit among it) with seasonal regrowth from a reserve, vole, insect, earthworm and rabbit fields (worms up on damp nights; rabbits near cover, half of those that die lying there as carcasses; scavengers the valley lacks clear every carcass at a measured rate), dung, litter, carcasses and foxes' food caches, decay by the month's warmth (microbes, and blowfly larvae in summer) |
| `body` | Pools (gut, fat, lean, pregnancy), digestion, growth, burn, starvation |
| `sim` | Stepping, births, nursing, conception (stand-in), deaths, the open edge (switch), books and the state hash |
| `brain` | Minds per animal: founding graphs per species, senses (sight, smell, looming), instincts (R3), hunger and fear, mapping decisions to intents; bounded minds (ruling C) |
| `crew` | Threads that wait between ticks, for asking the minds on several at once (`MindBrain::threads`; off unless set): the same answers |
| `save` | Sectioned save format with brains (`BRN1`); exact resume |
| `measure` | Census, home ranges (MCP, kernel), CV, trends, density dependence, gate reports, seed sweeps |
| `draw` | Animals as `fv_draw` figures (shapes, coat marks, gait hints) for the CPU recorder and the GPU `render/` crate |
| `drivers` | A test driver that sees world truth. Not behaviour, never in a gate |

## Feeding, sleep and broods (24 December 2026)

- **One rule for when to move on.** Every animal leaves a patch when it pays less than the animal's own long-run rate of feeding, walking and hungry waiting counted at nothing (Charnov 1976). It judges other ground by what stands there, and ground it fed at in the last day by what it found itself.
- **Sleep is the mind's:** when to lie down and when to wake are weighed there against hunger and the hour. The body only counts how long it has been awake. A sleeping animal thinks every 8 minutes, unless something could wake it.
- **The mind does the weighing** (`mind::Config::forage`, since 25 December): what it expects of its ground, whether a food is worth eating, and leaving it for better in sight. This layer only tells it what each food in sight would pay, net of the walk, and what the last tick's eating paid (`Sense::worth`); the numbers for each species are in `brain::forage_of`.
- **Hungry animals settle for less, sooner** (`Mind::forage_wear`): what an animal expects of its ground wears off faster the hungrier it feels. With 26 cm of snow on the grass, hares used to hold out for three days beside bark and twigs, and half of them starved. The other half of it (`Mind::forage_better`): an animal leaves food for clearly better it can see, or hungry hares settle on ground already picked over.
- **No favourite direction:** things that look equally good are taken in an order of the animal's own.
- **Memory:** at most 24 places an animal, 60 for a fox.
- **Broods:** eggs hatch over two or three days; the chick begging hardest is fed first, not always; parents feed their young until 39 days, while the young still follow them.
- **Foxes changed too:** they rank food by what they can find, not by what stands there; voles safe in their burrows no longer count in how fast a hunting fox bites; a fox stops eating when full, and a meal keeps it from hunting again at once.
- **Growing up:** the young grow at the pace measured in the wild for their size (`fv_kinds::Family::grown_pm`): hares and foxes from published weights, roe deer pieced together [approx]. They pay for it from their own food, so a hungry one falls behind and goes on from there. In a valley, fawns kept within 6 % of a well-fed one, and leverets fell to about 87 % and caught up.
- **Hares' milk:** a leveret is offered as much as was measured, 273 to 382 kJ a day (Valencak & Ruf 2009). It was twice that, and leverets were half too heavy at weaning, all of it fat: 1,040 g. They now weigh about 720 g at 28 days, against 678 to 690 measured. (Weigh with `Animal::weight_g`: `live_g` counts fat as heavy as wet lean.)
- **Roe deer have seasons:** what they burn (Weiner 1977) and how much of their food they digest change by month (`fv_kinds::ROE`: `burn_month_pm`, `keeps_plant_pm`). In four valleys of 620 days no grown deer starved. They are active 31 % of their second February (measured: 30 to 40), but only 20 % of June (measured: 47 to 57) and 17 to 25 % of August (42 to 46) [known gap: they find food too fast and never look up, and bucks hold no territory].
- **A night's forgetting a day:** a mind consolidates its day after a long sleep, and forgets by the time since it last did (`mind::Config::night_fade`). Roe sleep in two bouts a day, and once forgot places twice as fast as meant.
- **Digestion, all species:** a small gut no longer empties many times too fast. Before, only milk in the young was spared this; great tits ate 3.6 times their need and burnt the rest.
- **Outside the mind still, to be replaced by the mind's own (owner's decision 25):** where it searches when nothing in sight is worth eating (and a fox on a search is kept to it when its mind would call it back), food too thin to pay is hidden even from a starving animal (`gud_for`), whether prey is worth a rush (`Sim::worth_a_rush`), parents keep within 150 m of the nest and search around it, a chick's hunger is read straight into its mother's, chicks full enough don't beg and which chick gapes first is worked out from their bodies (nestlings have no mind yet), a fox's meal at a kill stops where its body's hunger would, and young follow their parents. Each has an expected-failure test with a date (`brain::mind_inputs_tests`, `sim::meal_tests`; list in `rust-core/fv-soak/known-gaps/mind-lab.tsv`). Five older rules put something else in place of the mind's choice, and `brain::mind_only_tests` catches each at it: leverets and fawns lying up, their mothers' visits, a fox walking home with food, the walk to cover to roost, and flight at the last moment (called an instinct here before, but it runs beside the mind, not in it). A full gut also stops a meal: that part is the body's. One limit stays here on purpose: a mind is shown the food underfoot and the four best patches elsewhere in sight, ranked by this layer, as a limit on attention.
- **Without a source, all marked [U] in the code:** the span of the long-run rate (a quarter of the time an animal can fast), how fast a remembered ground fades (roe deer measured: the pull of a place halves every 5.6 days, Ranc et al. 2021), how many patches it remembers feeding at, how fast hunger lowers its standards (the cube of 1 - hunger, never under 7 h of foraging: the floor is there for great tits, some of which starved in July and January with 4 h or less, judging by the picked-over patch they were on), how long awake makes it as tired as can be, and the sleep pace.
- **Stability checks, not measurements:** the limits in `tests/winter_tits.rs`, `summer_tits.rs`, `better_ground.rs` and `grazers.rs`. The one measured limit there is an expected failure: winter tits feed 80-90 % of the day (Gibb, second-hand); ours about 7.5 h, which is too long if his day is sunrise to sunset (8.0 h) and too short if it is first to last light (9.6 h).
