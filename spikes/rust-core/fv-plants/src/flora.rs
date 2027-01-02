//! The flora: everything about plants that isn't matter, and the growth clock.

use crate::book::{clock_edit, Flows};
use crate::calendar;
use crate::grass::{self, Column};
use crate::ground::{self, Ground, Key};
use fv_core::rng::hash;
use fv_core::sim::Sim;
use fv_core::substance::*;

/// Seed set in a year between masts, per mille of the base 2 % of production.
pub const MAST_LEAN_PERMILLE: i64 = 200;
/// Degree-days above 5 °C a spring needs before seed germinates.
pub const GERM_DEGREE_DAYS: i64 = 100;
/// Chance a live seed cohort sends up a seedling in a spring, per mille.
pub const GERM_PERMILLE: u64 = 200;
/// Seasons seed stays viable in the soil.
pub const SEED_YEARS: u32 = 5;

/// Running totals for checks against the literature (µg, µJ).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub days: u64,
    /// Chemical energy plants stored (from light).
    pub stored: i128,
    pub co2_in: i128,
    pub vapour_out: i128,
    /// Steps undone (not enough light, or an impossible store).
    pub undone: u64,
}

/// What a flora holds: no matter (that is in the cells), only how plants
/// see their own state, and the calendar.
#[derive(Clone, Debug)]
pub struct Flora {
    pub seed: u64,
    /// Days since the flora began; day 0 is `start_doy`.
    pub day: u64,
    pub start_doy: u32,
    pub columns: Vec<Column>,
    /// Refresh plant light every this many days (0: never).
    pub light_every: u32,
    /// Engine ticks per beam when measuring light (plan A).
    pub light_ticks: u32,
    /// Days between measurements of the trees' leaf light (engine radiation,
    /// batched over all trees); between them it follows the calendar's PAR.
    pub tree_light_every: u32,
    pub tally: Tally,
    /// Trees and shrubs (their matter is in cells; see [`crate::tree`]).
    pub trees: Vec<crate::tree::Tree>,
    /// Index of the column at (x, y) (`y·nx + x`), u32::MAX where none.
    pub col_at: Vec<u32>,
    /// The soil seed bank (seed is organic mass in the top soil cells listed).
    pub seeds: Vec<crate::tree::Seed>,
    /// The next tree id, and `year + 1` of the last germination.
    pub next_id: u32,
    pub germ_year: u32,
    /// Seedlings recruited from the seed bank.
    pub recruits: u32,
    /// Germination tries by outcome: came up, ground blocked, soil too dry,
    /// too dark, couldn't plant (diagnostics only; not saved).
    pub germ_tally: [u32; 5],
    /// Where the weather comes from (the labelled stand-in by default).
    pub climate: calendar::Climate,
    /// This year's weather, read from `climate` once a year within a
    /// [`Flora::grow_days`] call (derived: not saved).
    pub(crate) season: Option<(u32, crate::season::Season)>,
    /// WO22's rot runs and owns all decay: the flora's labelled decay
    /// stand-ins are off.
    pub rot_on: bool,
    /// The grass is fertilised every week, as on the plots its growth was
    /// measured on: it never runs short of nitrogen, and none is counted. So
    /// it is unless [`Flora::count_nitrogen`] is called. **Known gap**: on what
    /// the soil gives off today a meadow counted so is far too thin
    /// (`tests/nitrogen.rs`), so nothing in the game calls it yet.
    pub fertilised: bool,
    /// Where the grass's nitrogen came from and went ([`crate::nitrogen`]).
    pub nitrogen: crate::nitrogen::Tally,
    /// How plant light is measured: plan A's answer by replay
    /// ([`crate::replay`]; its default thins the scattered packets within
    /// the R2 gate), or plan A itself.
    pub light_method: crate::replay::Method,
}

impl Flora {
    pub fn new(sim: &Sim, seed: u64, start_doy: u32) -> Flora {
        let columns = grass::columns(&sim.world);
        let mut col_at = vec![u32::MAX; sim.world.nx * sim.world.ny];
        for (i, c) in columns.iter().enumerate() { col_at[c.y as usize * sim.world.nx + c.x as usize] = i as u32 }
        Flora { seed, day: 0, start_doy, columns, light_every: 7, light_ticks: 8, tree_light_every: crate::tree::LIGHT_EVERY, tally: Tally::default(), season: None, trees: Vec::new(), col_at, seeds: Vec::new(), next_id: 0, germ_year: 0, recruits: 0, germ_tally: [0; 5], climate: calendar::Climate::Temperate, rot_on: false, fertilised: true, nitrogen: Default::default(), light_method: crate::replay::Method::DEFAULT }
    }

    /// From now on the grass isn't fertilised: it starts with all the nitrogen
    /// its shoots need, and grows by what it finds ([`crate::nitrogen`]).
    /// For a new world: ground rot has long tracked still counts as newly taken
    /// on, and would be handed the grass's empty pool for its own nitrogen.
    pub fn count_nitrogen(&mut self) {
        if !self.fertilised { return }
        self.fertilised = false;
        for c in &mut self.columns { c.n = crate::nitrogen::Nitrogen::well_fed(c.live) }
    }

    /// Years since the flora began (the year of day `day`).
    pub fn year(&self) -> u32 { ((self.start_doy as u64 + self.day) / calendar::DAYS_PER_YEAR as u64) as u32 }

    pub fn doy(&self) -> u32 { ((self.start_doy as u64 + self.day) % calendar::DAYS_PER_YEAR as u64) as u32 }

    /// The weather of day `day` of the flora's life. The columns here take its
    /// rain as they grow; on ground something lies on (a carcass) none falls
    /// here, and whoever looks after that thing gives it its share from this
    /// (WO22's `Rot::weather_ahead`).
    pub fn weather_on_day(&self, day: u64) -> crate::planet::Day {
        let (d, y) = (self.start_doy as u64 + day, calendar::DAYS_PER_YEAR as u64);
        let (lat, lon) = match &self.climate { calendar::Climate::Planet(p) => (p.lat_udeg, p.lon_udeg), _ => (calendar::LAT_UDEG, calendar::LON_UDEG) };
        crate::planet::Climate::day(&self.climate, (d / y) as u32, (d % y) as u16, lat, lon)
    }

    /// Measures how much light each grass cell takes, for the days until the
    /// next time ([`calendar::Climate::beams_measured`]).
    pub fn refresh_light(&mut self, sim: &mut Sim) {
        sim.sync();
        let beams = self.climate.beams_measured(self.year(), self.doy(), self.light_every);
        // Plan A (ruling R2): the engine's own radiation, measured on a copy.
        // Only grass the clock can grow: in a generated valley, the 10 cm bricks.
        let at: Vec<usize> = (0..self.columns.len()).filter(|&i| self.columns[i].has_grass(&sim.world) && crate::book::editable(sim, self.columns[i].grass_at())).collect();
        let cells: Vec<[usize; 3]> = at.iter().map(|&i| self.columns[i].grass_at()).collect();
        let got = if cells.is_empty() { Vec::new() } else { crate::replay::measure(sim, &cells, &beams, self.light_ticks, self.light_method) };
        for c in self.columns.iter_mut() { c.par_j = 0 }
        for (k, &i) in at.iter().enumerate() { self.columns[i].par_j = got[k] }
    }

    /// Runs `days` plant-days on the growth clock (fine physics held):
    /// every exchange with the air is booked (see [`crate::book`]).
    /// Grass finds its nitrogen in ground rot doesn't track; where rot runs
    /// too, [`Flora::grow_days_with`].
    pub fn grow_days(&mut self, sim: &mut Sim, days: u32) { self.grow(sim, days, &[], None) }

    /// [`Flora::grow_days`], with the water that reaches the ground on each of the
    /// days, µm, in place of the climate's rain and snow, where it is known (what
    /// runs out of lying snow, `fv_core::snow`).
    pub fn grow_days_watered(&mut self, sim: &mut Sim, days: u32, water: &[Option<i64>]) { self.grow(sim, days, water, None) }

    /// [`Flora::grow_days`] beside a running rot layer: it owns all decay, and
    /// the grass takes its nitrogen from the soil cells rot tracks as well,
    /// handing over what it had found in those rot has newly taken on.
    pub fn grow_days_with(&mut self, sim: &mut Sim, days: u32, rot: &mut fv_rot::Rot) { self.grow_days_watered_with(sim, days, &[], rot) }

    /// [`Flora::grow_days_watered`] beside a running rot layer.
    pub fn grow_days_watered_with(&mut self, sim: &mut Sim, days: u32, water: &[Option<i64>], rot: &mut fv_rot::Rot) {
        self.rot_on = true;
        self.grow(sim, days, water, Some(rot))
    }

    fn grow(&mut self, sim: &mut Sim, days: u32, water: &[Option<i64>], mut rot: Option<&mut fv_rot::Rot>) {
        sim.sync();
        // The world may have been edited or burnt since the last call: re-find
        // the soil columns (plant state is kept where a column is unchanged),
        // so the growth clock never treats a placed block as soil.
        self.refresh_columns(sim);
        if let Some(rot) = rot.as_deref_mut() { self.hand_to_rot(sim, rot) }
        self.season = None;
        // Day by day, however many are asked for: rain spread evenly over a
        // longer step keeps grass from ever running dry, and in steps of five
        // days a July meadow stood 26 % too thick.
        for k in 0..days as usize {
            if self.light_every > 0 && self.day % self.light_every as u64 == 0 { self.refresh_light(sim) }
            self.step(sim, 1, water.get(k).copied().flatten(), rot.as_deref_mut());
            self.day += 1;
        }
        self.bond_trees(sim);
    }

    /// Records every tree (living or standing dead) as a bonded structure
    /// anchored on its roots ([`crate::tree::bond_structure`]), so the
    /// engine's structure pass leaves it standing; empty cells keep no bonds.
    /// Done after each [`Flora::grow_days`] and planting. Changes no matter.
    pub fn bond_trees(&self, sim: &mut Sim) {
        sim.sync();
        // Cells a tree gave up (shed, fallen, burnt away) keep no bonds.
        for c in sim.world.cells.iter_mut() { if c.bonds != 0 && c.substance == NONE && c.solid_mass().0 == 0 { c.bonds = 0 } }
        for t in &self.trees {
            // A tree whose ground lapsed to 40 cm didn't grow: its bonds stand.
            if sim.levels.is_some() && !ground::coarse(sim, &t.ground(&sim.world, &self.columns, &self.col_at)).is_empty() { continue }
            crate::tree::bond_structure(&mut sim.world, t, &self.columns, &self.col_at)
        }
        self.mark_living(sim);
    }

    /// Tells the engine which grass and leaves are alive (`Cell::living`):
    /// only living leaves have stomata that hold their water back, so straw
    /// and litter dry as any wet thing does. A grass cell counts as living
    /// when at least half of it is; a leaf cell when a living tree holds it.
    /// Done with [`Flora::bond_trees`]; [`crate::live::pulse`] keeps the
    /// grass's up to date on the live clock. Changes no matter.
    pub fn mark_living(&self, sim: &mut Sim) {
        // (Grass put down by hand, or a dead tree, may stand on ground the
        // engine holds at 40 cm: `edit_kept` takes changes there too.)
        sim.edit_kept(|w, _| {
            for c in &self.columns { c.mark_living(w) }
            for c in w.cells.iter_mut() { if c.living && c.substance == NONE { c.living = false } }
            // The dead ones first: a living tree may hold a cell a dead one did.
            for alive in [false, true] { for t in self.trees.iter().filter(|t| t.alive == alive) { crate::tree::mark_living(w, t) } }
        })
    }

    /// Has the engine hold the ground of every living tree at 10 cm (a
    /// generated valley's levels hold quiet ground at 40 cm; see
    /// [`crate::ground`]). `Later`: it can only between two of its coarse
    /// steps; ask again after a tick, before [`Flora::grow_days`], or the
    /// trees there stand still through those days. The growth clock asks
    /// again each day, for what the trees grow into.
    pub fn hold_ground(&self, sim: &mut Sim) -> Ground {
        if sim.levels.is_none() { return Ground::Held }
        let mut keys = std::collections::BTreeSet::new();
        for t in self.trees.iter().filter(|t| t.alive) { keys.extend(t.ground(&sim.world, &self.columns, &self.col_at)) }
        ground::hold(sim, &keys)
    }

    /// Which trees stand still today: their ground is still held at 40 cm.
    fn waiting(&self, sim: &mut Sim) -> Vec<bool> {
        if self.hold_ground(sim) == Ground::Held { return vec![false; self.trees.len()] }
        self.trees.iter().map(|t| t.alive && !ground::coarse(sim, &t.ground(&sim.world, &self.columns, &self.col_at)).is_empty()).collect()
    }

    /// This year's weather as trees read it.
    pub fn season(&self) -> crate::season::Season { crate::season::Season::of(&self.climate, self.year()) }

    /// Soil cells rot has newly taken on hold what the grass had found loose
    /// there: each its even share of the column's, instead of rot's guess.
    fn hand_to_rot(&mut self, sim: &Sim, rot: &mut fv_rot::Rot) {
        if self.fertilised { return }
        let nx = sim.world.nx;
        let mut new: std::collections::BTreeSet<[usize; 3]> = rot.on_a_guess().collect();
        while let Some(at) = new.pop_first() {
            let Some(&i) = self.col_at.get(at[1] * nx + at[0]).filter(|&&i| i != u32::MAX) else { continue };
            let col = &mut self.columns[i as usize];
            let reach = (col.soil as usize).min(grass::ROOT_CELLS);
            if !(0..reach).any(|k| col.soil_at(k) == at) { continue }
            // Shared among this one, those yet to be handed over and those
            // still quiet.
            let left = (0..reach).filter(|&k| { let p = col.soil_at(k); p == at || new.contains(&p) || !rot.patches.contains_key(&p) }).count();
            let n = rot.give_n(at, col.n.loose / left as i64, sim);
            col.n.loose -= n;
            self.nitrogen.to_rot += n as i128;
        }
    }

    fn step(&mut self, sim: &mut Sim, days: u32, water: Option<i64>, mut rot: Option<&mut fv_rot::Rot>) {
        let doy = self.doy();
        let year_now = self.year();
        let mut weather = self.climate.mean_of(year_now, doy, days);
        if let Some(um) = water { weather.rain_um = um }
        if self.season.as_ref().is_none_or(|s| s.0 != year_now) { self.season = Some((year_now, self.season())) }
        let season = self.season.take().unwrap().1;
        let stand_ins = !self.rot_on;
        // Trees' leaf light first: their water wants follow from it.
        let waits = self.waiting(sim);
        self.refresh_tree_light(sim, doy, &waits);
        // Soil water shared by demand (see `crate::water`): every grass
        // column and tree says what it wants from which cells, from the same
        // state, so what each gets doesn't depend on who steps first.
        // Columns on ground held at 40 cm wait with it: most of a generated
        // valley.
        let on: Vec<bool> = if sim.levels.is_none() { vec![true; self.columns.len()] } else {
            self.columns.iter().map(|c| c.soil == 0 || crate::book::editable(sim, c.soil_at(0)) && crate::book::editable(sim, c.grass_at())).collect()
        };
        // The step's rain first, on every column.
        if weather.rain_um > 0 {
            for i in (0..self.columns.len()).filter(|&i| on[i]) {
                let col = self.columns[i];
                let lands = grass::rain_lands(&sim.world, &col, weather.rain_um * days as i64);
                if !self.fertilised {
                    // What the soil can't hold runs through it, once it is full.
                    let stays = lands.iter().map(|c| c.1).sum::<i64>();
                    let runs = weather.rain_um * days as i64 * CELL_MM * CELL_MM - stays;
                    if runs > 0 { self.columns[i].n.wash(runs, grass::soil_water(&sim.world, &col) + stays, &mut self.nitrogen) }
                }
                let cells: Vec<[usize; 3]> = lands.into_iter().map(|c| c.0).collect();
                if cells.is_empty() { continue }
                match clock_edit(sim, &cells, 0, |w| grass::rain(w, &col, weather.rain_um * days as i64)) {
                    Ok(b) => self.tally.vapour_out += b.flows.vapour_out as i128,
                    Err(crate::book::Undone::Coarse) => {}
                    Err(_) => self.tally.undone += 1,
                }
            }
        }
        let mut shares = {
            let w = &sim.world;
            let mut wants: Vec<crate::water::Want> = self.columns.iter().zip(&on).map(|(c, &on)| crate::water::Want { cells: if on { grass::water_demand(w, c, weather, Some(doy as u32), days as i64) } else { Vec::new() }, wilt: grass::WILT_PERMILLE }).collect();
            let mut open = Vec::with_capacity(self.trees.len());
            for (t, &waits) in self.trees.iter().zip(&waits) {
                if waits { wants.push(Default::default()); open.push(1_000); continue }
                let (want, r) = crate::tree::water_wants(&season, w, t, &self.columns, &self.col_at, doy, days);
                wants.push(want);
                open.push(r);
            }
            let mut shares = crate::water::share(w, &wants);
            for (a, r) in shares[self.columns.len()..].iter_mut().zip(open) { a.open = r }
            shares
        };
        let n_cols = self.columns.len();
        for i in 0..self.columns.len() {
            if !on[i] { continue }
            let supply = if self.fertilised { None } else { Some(self.nitrogen_for(sim, i, weather, days, rot.as_deref_mut())) };
            let mut counted = crate::nitrogen::Tally::default();
            let mut col = self.columns[i];
            let share = &mut shares[i];
            let cells = col.cells(&sim.world);
            // Light cap: what the grass absorbed (J → µJ).
            let cap = col.par_on(&weather, days as i64) as i128 * 1_000_000;
            match clock_edit(sim, &cells, cap, |w| grass::step_column_shared(w, &mut col, weather, Some(doy as u32), days as i64, stand_ins, share, supply.as_ref().map(|s| (s, &mut counted)))) {
                Ok(b) => {
                    self.nitrogen += counted;
                    self.tally.stored += b.stored; self.tally.co2_in += b.flows.co2_in as i128; self.tally.vapour_out += b.flows.vapour_out as i128; self.columns[i] = col }
                // Its bricks have no 10 cm cells (a generated valley's coarse
                // ground): the plants there wait with them.
                Err(crate::book::Undone::Coarse) => {}
                Err(e) => {
                    self.tally.undone += 1;
                    // The step was undone, but the plant state must still
                    // follow what the cells hold (rot, fire, grazing).
                    let c = &mut self.columns[i];
                    let g = c.grass_at();
                    if g[2] < sim.world.nz {
                        let live = c.live.min(grass::tissue_room(sim.world.get(g[0], g[1], g[2]), &sim.world.subs, fv_core::substance::GRASS));
                        c.n.found(c.live, live, &mut self.nitrogen);
                        c.live = live;
                    }
                    if c.soil > 0 { let t = c.soil_at(0); c.roots = c.roots.min(grass::tissue_room(sim.world.get(t[0], t[1], t[2]), &sim.world.subs, fv_core::substance::GRASS)) }
                    if self.tally.undone <= 3 { eprintln!("fv-plants: grass step undone at {:?}: {e:?}", g) }
                }
            }
        }
        self.spread(sim, days);
        let year = ((self.start_doy as u64 + self.day) / calendar::DAYS_PER_YEAR as u64) as u32;
        let mut seeding = Vec::new();
        for k in 0..self.trees.len() {
            if waits[k] { continue }
            let held = if self.trees.len() > 1 && crate::tree::builds(&season, &self.trees[k], doy, days) { crate::tree::ground_held(&sim.world, &self.trees, k, &self.columns, &self.col_at) } else { Vec::new() };
            let t = &mut self.trees[k];
            let (r, after) = crate::tree::step(&season, sim, t, &self.columns, &self.col_at, doy, days, self.rot_on, Some(&mut shares[n_cols + k]), &held);
            match r {
                Some(Ok(b)) => { self.tally.stored += b.stored; self.tally.co2_in += b.flows.co2_in as i128; self.tally.vapour_out += b.flows.vapour_out as i128 }
                Some(Err(e)) => {
                    self.tally.undone += 1;
                    if self.tally.undone <= 3 { eprintln!("fv-plants: {} step undone at {:?}, day {doy} of its year {}: {e:?}", t.species().name, t.base, t.year) }
                }
                None => {}
            }
            if after.seed_mass > 0 { seeding.push((k, after.seed_mass)) }
        }
        for (k, m) in seeding {
            // Mast years (synchronous within a species, by hash of the year):
            // × mast_x seed, and little (a fifth) in between.
            let sp = self.trees[k].species();
            let mast = hash(self.seed, self.trees[k].species as u64, year as u64, 0x3a57) % sp.mast_every.max(1) as u64 == 0;
            let m = if mast { m * sp.mast_x } else { m * MAST_LEAN_PERMILLE / 1_000 };
            crate::tree::disperse(sim, &mut self.trees[k], &self.columns, &self.col_at, &mut self.seeds, m, self.seed ^ year as u64);
        }
        if self.germ_year != year + 1 && doy < 180 && season.degree_days(doy) >= GERM_DEGREE_DAYS {
            self.germ_year = year + 1;
            self.germinate(sim, doy, year);
        }
        self.tally.days += days as u64;
        self.season = Some((year_now, season));
    }

    /// What nitrogen reaches column `i` in a step of `days` from ground rot
    /// doesn't track; what its grass will want of the rest is taken up first.
    fn nitrogen_for(&mut self, sim: &Sim, i: usize, weather: calendar::Day, days: u32, rot: Option<&mut fv_rot::Rot>) -> crate::nitrogen::Supply {
        let w = &sim.world;
        let quiet = rot.as_deref().unwrap_or_else(|| crate::nitrogen::quiet());
        // Under grass with any of it alive, as `covered_columns` has it.
        let col = &self.columns[i];
        let s = crate::nitrogen::supply(w, col, quiet, Some(weather.ten_day_mc), col.live > 0 && col.has_grass(w), &w.subs, days as i64 * 86_400_000);
        if let Some(rot) = rot {
            let want = grass::nitrogen_wanted(w, col, weather, days as i64) - s.humus - s.air;
            crate::nitrogen::take_from_rot(&mut self.columns[i], rot, want, &mut self.nitrogen);
        }
        s
    }

    /// Clonal spread: a column whose live grass fills its cell sends a
    /// little tissue into a bare neighbour now and then.
    fn spread(&mut self, sim: &mut Sim, days: u32) {
        let (nx, ny) = (sim.world.nx, sim.world.ny);
        let at = |x: usize, y: usize| y * nx + x;
        // Columns are x-fastest over every (x, y) that has ground; build a lookup.
        let mut idx = vec![usize::MAX; nx * ny];
        for (i, c) in self.columns.iter().enumerate() { idx[at(c.x as usize, c.y as usize)] = i }
        let full = sim.world.subs[GRASS as usize].full_mass.0;
        for i in 0..self.columns.len() {
            let c = self.columns[i];
            if c.live(&sim.world) < 600 { continue }
            let g = c.grass_at();
            if sim.world.get(g[0], g[1], g[2]).solid_mass().0 < full * 4 / 10 { continue }
            // About once in 8 days per full column: a runner to a neighbour,
            // or (one time in four) seed landing up to 3 cells away.
            let h = hash(self.seed, self.day, i as u64, 0x5eed);
            if h % 8 >= days as u64 { continue }
            let (dx, dy): (i64, i64) = if (h >> 8) % 4 == 0 {
                (((h >> 12) % 7) as i64 - 3, ((h >> 16) % 7) as i64 - 3)
            } else { [(1, 0), (-1, 0), (0, 1), (0, -1)][((h >> 20) % 4) as usize] };
            if dx == 0 && dy == 0 { continue }
            let (x2, y2) = (c.x as i64 + dx, c.y as i64 + dy);
            if x2 < 0 || y2 < 0 || x2 >= nx as i64 || y2 >= ny as i64 { continue }
            let j = idx[at(x2 as usize, y2 as usize)];
            if j == usize::MAX { continue }
            let t = self.columns[j];
            if t.soil == 0 || t.has_grass(&sim.world) { continue }
            let tg = t.grass_at();
            if tg[2] >= sim.world.nz || sim.world.get(tg[0], tg[1], tg[2]).substance != NONE { continue }
            // Only into the open: not into a dark, sealed pocket under
            // something (a dug hollow under a floating tuft, a cave).
            if tg[2] + 1 < sim.world.nz && sim.world.get(tg[0], tg[1], tg[2] + 1).substance != NONE { continue }
            // Only onto ground no more than one cell higher or lower.
            if (t.top as i64 - c.top as i64).abs() > 2 { continue }
            let m = full / 25;
            let shoot = sim.world.get(g[0], g[1], g[2]).solid_mass().0.max(1);
            if clock_edit(sim, &[g, tg], 0, |w| grass::spread(w, g, tg, m)).is_ok() {
                // The runner carries its share of live tissue.
                let live = self.columns[i].live;
                let moved = m * live / shoot;
                self.columns[i].live -= moved;
                self.columns[j].live += moved;
                // And its nitrogen.
                let n = (self.columns[i].n.shoot as i128 * moved as i128 / live.max(1) as i128) as i64;
                self.columns[i].n.shoot -= n;
                self.columns[j].n.shoot += n;
            }
        }
        let _: Flows = Flows::default();
    }

    /// Trees' leaf light (ruling R2, plan A): when any tree is due, every
    /// tree with leaves out is measured in **one** call of the engine's own
    /// radiation ([`crate::light::engine_absorbed`], or its replay as
    /// [`Flora::light_method`] says) on their sampled leaf cells, from the
    /// world as it stands now. (Buds still steer by the cheap per-cell sky
    /// `reach`.)
    fn refresh_tree_light(&mut self, sim: &mut Sim, doy: u32, waits: &[bool]) {
        let every = self.tree_light_every;
        if !self.trees.iter().zip(waits).any(|(t, w)| !w && t.light_due(doy, every)) { return }
        let mut cells = Vec::new();
        let mut metas = Vec::new();
        for (k, t) in self.trees.iter().enumerate() {
            if !(t.alive && t.leaves_on) || waits[k] { continue }
            let (c, m) = t.light_samples(&sim.world);
            metas.push((k, cells.len(), c.len(), m));
            cells.extend(c);
        }
        let got = if cells.is_empty() { Vec::new() } else { crate::replay::measure(sim, &cells, &self.climate.beams_of(self.year(), doy), self.light_ticks, self.light_method) };
        for (k, at, n, m) in metas { self.trees[k].apply_light(&m, &got[at..at + n], doy) }
    }

    /// Live plant matter in each soil cell that holds any (µg), for the
    /// rotters (WO22, `Rot::set_live`): live tree roots and their reserves,
    /// live grass roots (the columns' explicit root figures) and seeds in the
    /// seed bank, each capped by the organic matter the cell holds. Tree
    /// roots and reserves are the trees' explicit figures, spread evenly
    /// over their root cells.
    pub fn live_soil_cells(&self, sim: &Sim) -> Vec<([usize; 3], i64)> {
        let w = &sim.world;
        let mut live: std::collections::BTreeMap<[usize; 3], i64> = Default::default();
        for t in self.trees.iter().filter(|t| t.alive) {
            for (c, m) in t.per_root_cell(w, &self.columns, &self.col_at) {
                *live.entry(c).or_insert(0) += m;
            }
        }
        for s in &self.seeds {
            let c = [s.cell[0] as usize, s.cell[1] as usize, s.cell[2] as usize];
            *live.entry(c).or_insert(0) += s.mass as i64;
        }
        for col in &self.columns {
            if !col.has_grass(w) || col.soil == 0 { continue }
            let g = col.grass_at();
            let _ = g;
            let shoot_live = col.roots.min(grass::tissue_room(w.get(col.soil_at(0)[0], col.soil_at(0)[1], col.soil_at(0)[2]), &w.subs, fv_core::substance::GRASS));
            let top = col.soil_at(0);
            *live.entry(top).or_insert(0) += shoot_live;
        }
        // Capped by all the organic matter the cell holds (not a surplus over
        // a base share, which rot can take the soil below).
        live.into_iter().map(|(c, m)| { let cell = w.get(c[0], c[1], c[2]); (c, m.min(cell.solid[fv_core::cell::VOLATILE].0 + cell.solid[fv_core::cell::CHAR].0).max(0)) }).filter(|&(_, m)| m > 0).collect()
    }

    /// As [`Flora::live_soil_cells`], but each cell's live matter as its
    /// VOLATILE part (µg): tree roots, reserves and seeds at WOOD's make-up,
    /// grass roots at GRASS's. Exact for cells that mix them (for rot's
    /// `set_live_volatile`, WO22). Capped by the cell's own volatile.
    pub fn live_soil_volatile(&self, sim: &Sim) -> Vec<([usize; 3], i64)> {
        use fv_core::substance::{GRASS, WOOD};
        let w = &sim.world;
        let mut live: std::collections::BTreeMap<[usize; 3], i64> = Default::default();
        for t in self.trees.iter().filter(|t| t.alive) {
            for (c, m) in t.per_root_cell(w, &self.columns, &self.col_at) {
                *live.entry(c).or_insert(0) += volatile_part(&w.subs, WOOD, m);
            }
        }
        for s in &self.seeds {
            let c = [s.cell[0] as usize, s.cell[1] as usize, s.cell[2] as usize];
            *live.entry(c).or_insert(0) += volatile_part(&w.subs, WOOD, s.mass as i64);
        }
        for col in &self.columns {
            if !col.has_grass(w) || col.soil == 0 { continue }
            let top = col.soil_at(0);
            let roots = col.roots.min(grass::tissue_room(w.get(top[0], top[1], top[2]), &w.subs, GRASS));
            *live.entry(top).or_insert(0) += volatile_part(&w.subs, GRASS, roots);
        }
        live.into_iter().map(|(c, m)| (c, m.min(w.get(c[0], c[1], c[2]).solid[fv_core::cell::VOLATILE].0).max(0))).filter(|&(_, m)| m > 0).collect()
    }

    /// As [`Flora::grass_live_at`], as the live shoot's VOLATILE part (µg).
    pub fn grass_volatile_at(&self, sim: &Sim, at: [usize; 3]) -> Option<i64> {
        self.grass_live_at(sim, at).map(|m| volatile_part(&sim.world.subs, fv_core::substance::GRASS, m).min(sim.world.get(at[0], at[1], at[2]).solid[fv_core::cell::VOLATILE].0))
    }

    /// Live shoot mass of the grass in cell `at` (µg), or None if `at`
    /// isn't a grass cell the flora tracks. Dead grass = the cell's dry mass
    /// less this (for rot, WO22).
    pub fn grass_live_at(&self, sim: &Sim, at: [usize; 3]) -> Option<i64> {
        let (x, y) = (at[0], at[1]);
        if x >= sim.world.nx || y >= sim.world.ny { return None }
        let i = self.col_at[y * sim.world.nx + x];
        if i == u32::MAX { return None }
        let c = &self.columns[i as usize];
        if c.grass_at() != at || !c.has_grass(&sim.world) { return None }
        // Never more than the cell holds: rot, fire or grazing may have taken
        // matter since the last growth step.
        Some(c.live.min(grass::tissue_room(sim.world.get(at[0], at[1], at[2]), &sim.world.subs, fv_core::substance::GRASS)))
    }

    /// Every grass cell the flora tracks, with its live shoot mass (µg),
    /// for rot to adopt (rot rots only dry mass less this).
    pub fn grass_cells(&self, sim: &Sim) -> Vec<([usize; 3], i64)> {
        self.columns.iter().filter(|c| c.has_grass(&sim.world)).map(|c| { let g = c.grass_at(); (g, c.live.min(grass::tissue_room(sim.world.get(g[0], g[1], g[2]), &sim.world.subs, fv_core::substance::GRASS))) }).collect()
    }

    /// The columns that living plants cover, `[x, y]`, for rot
    /// (`Rot::set_covered`): under grass with any of it alive, or under the crown
    /// of a living tree, in leaf or bare, as its roots are there all year. Bare
    /// earth, burnt grass and paths aren't among them.
    pub fn covered_columns(&self, sim: &Sim) -> std::collections::BTreeSet<[usize; 2]> {
        let (nx, ny) = (sim.world.nx as i64, sim.world.ny as i64);
        let grass = self.grass_cells(sim).into_iter().filter(|&(_, live)| live > 0).map(|(at, _)| [at[0], at[1]]);
        let crowns = self.trees.iter().filter(|t| t.alive).flat_map(|t| t.crown_columns());
        grass.chain(crowns.filter(|c| (0..nx).contains(&c[0]) && (0..ny).contains(&c[1])).map(|c| c.map(|v| v as usize))).collect()
    }

    /// Re-finds the soil columns after the world was edited (a mound
    /// raised, a hole dug). A column whose top and soil depth are unchanged
    /// keeps its live shoot, roots and light; any other column starts
    /// afresh (its grass, if any, is read once from its water).
    pub fn refresh_columns(&mut self, sim: &Sim) {
        let fresh = grass::columns(&sim.world);
        let nx = sim.world.nx;
        let mut col_at = vec![u32::MAX; nx * sim.world.ny];
        let mut out = Vec::with_capacity(fresh.len());
        // Nitrogen of the columns that are dug away whole, once the rest is out.
        let mut gone: i128 = self.columns.iter().map(|c| c.n.all() as i128).sum();
        for mut c in fresh {
            if !self.fertilised { c.n = crate::nitrogen::Nitrogen::well_fed(c.live) }
            let old = self.col_at.get(c.y as usize * nx + c.x as usize).copied().unwrap_or(u32::MAX);
            if old != u32::MAX {
                let o = self.columns[old as usize];
                if o.top == c.top && o.soil == c.soil { c.live = o.live; c.roots = o.roots; c.par_j = o.par_j; c.litter = o.litter; c.n = o.n } else { self.nitrogen.lost += o.n.all() as i128 - c.n.all() as i128 }
                gone -= o.n.all() as i128;
            } else { self.nitrogen.lost -= c.n.all() as i128 }
            if !c.has_grass(&sim.world) { c.n.found(c.live, 0, &mut self.nitrogen); c.live = 0; c.litter = 0 }
            col_at[c.y as usize * nx + c.x as usize] = out.len() as u32;
            out.push(c);
        }
        self.nitrogen.lost += gone;
        self.columns = out;
        self.col_at = col_at;
    }

    /// [`Flora::live_soil_cells`] for one cell.
    pub fn live_soil_organic(&self, sim: &Sim, at: [usize; 3]) -> i64 {
        self.live_soil_cells(sim).into_iter().find(|&(c, _)| c == at).map_or(0, |(_, m)| m)
    }

    /// WOOD (and thin KINDLING) cells nobody living owns, for the rotters (WO22) to adopt: the
    /// wood of trees that died, and shed branches lying in the ground layer.
    /// Derived from the cells and the graphs; nothing is stored.
    pub fn dead_wood_cells(&self, sim: &Sim) -> Vec<[usize; 3]> {
        let w = &sim.world;
        let mut live = std::collections::HashSet::new();
        for t in self.trees.iter().filter(|t| t.alive) { live.extend(t.wood_cells_now(w).iter().map(|c| w.key(c[0], c[1], c[2]))) }
        // A living tree may have grown into a place a dead one left.
        let mut out: Vec<[usize; 3]> = self.trees.iter().filter(|t| !t.alive).flat_map(|t| t.wood_cells_now(w)).filter(|c| !live.contains(&w.key(c[0], c[1], c[2]))).collect();
        for c in &self.columns {
            let g = c.grass_at();
            if g[2] < w.nz && matches!(w.get(g[0], g[1], g[2]).substance, WOOD | KINDLING) && !live.contains(&w.key(g[0], g[1], g[2])) { out.push(g) }
        }
        out.sort_unstable_by_key(|c| w.key(c[0], c[1], c[2]));
        out.dedup();
        out
    }

    /// Spring in the seed bank (ecophysiology.md §6): each cohort loses its
    /// species' yearly death share (the dead seed stays in the soil as plain
    /// organic matter); a live one may germinate one seedling where the
    /// ground is free, moist and light enough (see [`crate::tree::can_germinate`]);
    /// seed older than [`SEED_YEARS`] is spent.
    fn germinate(&mut self, sim: &mut Sim, doy: u32, year: u32) {
        let mut owned = std::collections::HashSet::new();
        for t in self.trees.iter().filter(|t| t.alive) { owned.extend(t.claimed_cells(&sim.world)) }
        let seeds = std::mem::take(&mut self.seeds);
        let mut keep = Vec::with_capacity(seeds.len());
        for (k, mut s) in seeds.into_iter().enumerate() {
            let sp = &crate::species::SPECIES[s.species as usize];
            let units = s.mass as i64 / sp.seed.max(1);
            let h = hash(self.seed, year as u64, k as u64, 0x9e4);
            let dying = units * sp.seed_death;
            let mut units = units - dying / 1_000 - ((h % 1_000) < (dying % 1_000) as u64) as i64;
            let cell = [s.cell[0] as usize, s.cell[1] as usize, s.cell[2] as usize];
            if units > 0 && (h >> 16) % 1_000 < GERM_PERMILLE {
                let g = crate::tree::can_germinate(&sim.world, cell, sp, &owned);
                self.germ_tally[g as usize] += 1;
                if g == crate::tree::Germ::Yes {
                    let id = self.next_id;
                    let tseed = hash(self.seed, id as u64, cell[0] as u64, cell[1] as u64);
                    match crate::tree::plant_through(sim, &self.columns, &self.col_at, cell[0], cell[1], s.species, id, tseed, doy, true) {
                        Some(t) => {
                            owned.extend(t.claimed_cells(&sim.world));
                            self.next_id += 1;
                            self.trees.push(t);
                            self.recruits += 1;
                            units -= 1;
                        }
                        None => self.germ_tally[4] += 1,
                    }
                }
            }
            s.age += 1;
            s.mass = (units * sp.seed).clamp(0, u32::MAX as i64) as u32;
            if units > 0 && (s.age as u32) < SEED_YEARS { keep.push(s) }
        }
        self.seeds = keep;
    }

    /// Starts a seedling of `species` on the soil column at (x, y) (see
    /// [`crate::tree::plant`]). Returns its index in `trees`; None if it
    /// can't start there, or not yet ([`Flora::plant_tree_why`]).
    pub fn plant_tree(&mut self, sim: &mut Sim, x: usize, y: usize, species: u8) -> Option<usize> {
        self.plant_tree_why(sim, x, y, species).ok()
    }

    /// [`Flora::plant_tree`], saying why not. On a generated valley's ground
    /// held at 40 cm it first has the engine hold the seedling's ground at
    /// 10 cm ([`crate::ground`]).
    pub fn plant_tree_why(&mut self, sim: &mut Sim, x: usize, y: usize, species: u8) -> Result<usize, NoPlant> {
        sim.sync();
        let base = crate::tree::seedbed(&sim.world, &self.columns, &self.col_at, x, y, species, false).ok_or(NoPlant::NoRoom)?;
        if sim.levels.is_some() && ground::hold(sim, &crate::tree::seedling_ground(&sim.world, &self.columns, &self.col_at, base)) == Ground::Later { return Err(NoPlant::Later) }
        let id = self.next_id;
        let seed = hash(self.seed, id as u64, x as u64, y as u64);
        let doy = self.doy();
        let t = crate::tree::plant(sim, &self.columns, &self.col_at, x, y, species, id, seed, doy).ok_or(NoPlant::NoRoom)?;
        crate::tree::bond_structure(&mut sim.world, &t, &self.columns, &self.col_at);
        sim.edit_kept(|w, _| crate::tree::mark_living(w, &t));
        self.next_id += 1;
        self.trees.push(t);
        Ok(self.trees.len() - 1)
    }

    /// Dry mass of grass shoots in the world, µg.
    pub fn grass_mass(&self, sim: &Sim) -> i64 {
        self.columns.iter().filter(|c| c.has_grass(&sim.world)).map(|c| { let g = c.grass_at(); sim.world.get(g[0], g[1], g[2]).solid_mass().0 }).sum()
    }
    /// Live grass mass, µg.
    pub fn live_grass_mass(&self, sim: &Sim) -> i64 {
        self.columns.iter().filter(|c| c.has_grass(&sim.world)).map(|c| c.live).sum()
    }
}

/// Why a seedling wasn't planted ([`Flora::plant_tree_why`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum NoPlant {
    /// It can't start there: too little soil, or something in its way.
    NoRoom,
    /// Its ground is held at 40 cm and the engine is inside a coarse step:
    /// ask again after the next tick. Nothing changed.
    Later,
}

/// The VOLATILE part (µg) of `m` µg of dry tissue made of `sub`.
pub fn volatile_part(subs: &[fv_core::substance::Substance], sub: u8, m: i64) -> i64 {
    let c = subs[sub as usize].composition;
    let total: i64 = c.iter().map(|&v| v as i64).sum();
    (m as i128 * c[fv_core::cell::VOLATILE] as i128 / total.max(1) as i128) as i64
}
