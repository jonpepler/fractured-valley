# fv-plants

Grass, trees and their seedlings, grown from light, water and warmth as
ordinary engine matter. Every gram comes from somewhere and goes somewhere.
Owner: WO25. The full design, with its sources, is in the store:
`research/plants-2026-12-22/design.md`.

## How a day of growth runs

1. **Light.** The engine's own radiation measures what leaves and grass take
   in (`light.rs`; `replay.rs` is the same thing faster, `near.rs` lights small
   boxes round the plants in a valley).
2. **Rain falls** on every column of soil, before any plant takes water.
3. **Each plant asks for water**, and where a cell is short, every plant
   gets the same share of what it asked for (`water.rs`).
4. **Plants grow** by the light they took in, held back by cold and by water.
   Old leaves die.

## Rules that decide the numbers

| What | Rule | Basis |
|---|---|---|
| Leaf and grass surface | Real blade and leaf thickness and dry density, so a full cell of grass shows 138 m² of surface a m³ and leaves 67.5 | Sources beside the rows in fv-core's `substance.rs` |
| Most water a day can draw | One limit for grass and trees: FAO-56's reference grass, from the day's sunshine, highest and lowest temperature and humidity | Allen et al. 1998, eq. 6 |
| Grass grows by light | None under 3 °C, full from 8 °C, by the last ten days' warmth. 3.0 g per MJ of light taken in, less on bright days | LINGRA, northern grassland: Bouman et al. 1996 |
| Roots send up shoots | While there is under 40 g/m² of live grass | [U] Fitted to Beacon Hill, 1972 |
| Where grass finds water | Its roots go down 1 m where there is soil: 70, 17, 9, 3 and 1 % of them in each 20 cm. Each layer gives by its share of the roots and how full it is, so a dry top draws more from below | Jobbágy & Jackson 2000 |
| When grass runs short of water | Once 60 % of what its whole root zone can give is gone on a day that draws 5 mm, 4 points more for each mm less (72 % at 2 mm); then in proportion | FAO-56, equation 84, table 22 and its note |
| Drought kills grass | Up to 3 % of its leaves a day, in proportion to the water its roots can't get | [U] |
| Straw falls | 0.5 % a day in the cold, 3 % from 10 °C | CENTURY for the cold; [U] the warm rate is fitted |
| Grass leaves age | About 60 days at 15 °C, slower in the cold | Lemaire & Chapman 1996 |
| Autumn | Ageing speeds up by 70 % for each hour the day is under 13 hours | [U] Fitted to one meadow, Beacon Hill (ORNL DAAC 204) |
| How dry a tree can suck the soil | To the pull at which its stem xylem has lost half its flow: 2.8 MPa for oak, 2.0 for birch and hazel | Zhang et al. 2018. Spruce is [U], taken as oak's |
| Stomata close | In proportion, from a water level set by the same pull. For oak that is 40 % of the water between wilting and field capacity | Granier et al. 1999; Bréda et al. 2006. Scaling it to other species is ours [U] |
| Most leaf a stem can feed | 0.068 g × the square of its diameter at the foot, mm. Spruce has no limit | 180 silver birches up to 15 years old: *Plants* 2023, 12:1607. [U] for oak and hazel |
| Birch suffers more than oak in a drought like 1976 | It loses 18 % of its stem's growth in width on thin soil, oak 3 % (each tree against itself without the drought). Nothing is set to make this happen: it comes from growth rate, leaf share, leaf-out date and the measured pull each one's stem can stand | Forestry Commission, *Annual Report 1976–77* |
| Crowns lift in a crowd | In the middle of a stand they start at least 1.25 times as high as at its edge (a test's limit) | [U] Ours |

## Known gaps

- **Roots stop at 1.5 m** for every tree. On loam a mature oak's go down to 4 m
  and a birch's to 2 m (Crow 2005, Forestry Commission FCIN078).
- **A cell can still be claimed twice** (25 December 2026). If fire, browsing or
  cutting empties a cell of a living tree and a neighbour grows into it, both
  trees count what grows there. The cure is for a growing shoot to look at its
  neighbours' claims as well as at the cell: each tree would then need the
  list of cells of every living tree in reach each time it builds.
- **Oak and hazel take birch's leaf limit** (25 December 2026): no measured one
  was found. Hazel is many thin stems, and the limit reads only its thickest.
- **No killing frost** for grass. At Lyneham it would do nothing: snow lay on
  every night below -10 °C from 1962 to 1982. A colder climate needs it.
- **WATCH: too much grass in early June.** 1972 has about a third more than Beacon
  Hill had on 2 June. Ours lacks its deep litter (372 g/m² dead that day), which
  shades new shoots; flowering stems are missing too.
- **The most live and dead grass in 1972 is 994 g/m², against a limit of 880** (a
  known gap): it grows as if fertilised.
- **Nitrogen is counted, but only in a world that asks**
  (`Flora::count_nitrogen`, 31 December 2026; `src/nitrogen.rs`). On what humus
  gives off today the meadow is too thin (543 g/m² at most, Beacon Hill 773).
  With 1.6 times as much, some 72 kg/ha from April to September, it passes every
  limit it breaks now. Then make it the default. Trees feel no shortage yet.
- **On thin soil spring grass is a big share of the summer's peak** (about 39 %),
  because drought holds the peak down.
- **Stomata open by the world's daylight**, not each leaf's own.
- **The wind that dries plants is always 2 m/s**, FAO-56's stand-in where none
  is measured: Lyneham's record has no wind. A year there then dries 562 mm
  (mean of 21). At 1 m/s it would be 516, at 3 m/s 598.
- **How hard leaves hold on** (20 kPa for a full cell) is a guess.
- **Plants don't know ice**, and snow waters the ground the day it falls.

## Tests

`cargo test --release -p fv-plants -- --skip slow::` takes a few minutes. The
`slow` modules (trees grown for 12 to 30 years) run every night in
`plants-gates.yml`.
