//! Grass that runs short of nitrogen.
//!
//! Each column of grass counts the nitrogen in its live shoots, what its
//! roots hold back, and what lies loose in the soil within their reach. The
//! counts are labels within matter that is already booked (a shoot's
//! nitrogen is part of the shoot), so they move no mass and no energy; they
//! are exact among themselves ([`Tally`]).
//!
//! - **In:** what the humus under it gives off as it rots
//!   (`fv_rot::Rot::quiet_release`, rot's own rates), and what falls from the
//!   air ([`FROM_AIR_UG_M2_DAY`]). Where rot tracks a soil cell itself, the
//!   roots take that cell's ammonium and nitrate instead.
//! - **Growth** slows as the shoots fall short of what they need to grow at
//!   full speed ([`critical`], [`SLOWS_PERMILLE`]).
//! - **Out:** a dying leaf sends most of it back to the roots
//!   ([`BACK_PERMILLE`]); the rest goes with it. New roots take theirs.
//!   Rotting straw and roots tie up more than they hold ([`TIED_BY_LEAVES`]).
//!   Rain that runs through washes the loose part out.
//!
//! Known gaps: trees neither feel the shortage nor take any; all loose
//! nitrogen washes out alike, though ammonium mostly stays; no clover.

use crate::grass::{Column, ROOT_CELLS, ROOT_PERMILLE};
use fv_core::substance::{Substance, CELL_MM};
use fv_core::units::Temperature;
use fv_core::world::World;
use fv_rot::Rot;

/// Growth per unit of light lost for each tenth the shoots' nitrogen is under
/// [`critical`], per mille of that tenth: a sward at 0.6 of it grew 30 % less
/// (Lemaire and others' review, from a search excerpt, not read).
pub const SLOWS_PERMILLE: i64 = 750;
/// The least a living shoot holds, parts per 100 000 of dry mass: no growth
/// thins it further. What grass leaves hold once dead (Vergutz et al. 2012,
/// *Ecol. Monogr.* 82:205–220, table 2). [U] that a living leaf goes as low.
pub const LEAST: i64 = 739;
/// Drawn back out of a dying leaf, per mille (the same table, graminoids).
pub const BACK_PERMILLE: i64 = 746;
/// In roots, parts per 100 000 of dry mass: grasses and sedges' median
/// (Freschet et al. 2017, *J. Ecol.*, doi:10.1111/1365-2745.12769, by eye off
/// figure 3). None of it is drawn back when a root dies (Gordon & Jackson
/// 2000, *Ecology* 81:275–280).
pub const IN_ROOTS: i64 = 700;
/// What fresh dead leaves and dead roots take out of the soil as they rot,
/// over and above their own, parts per 100 000 of their dry mass (WO22's
/// rule for poor food, after Manzoni et al. 2008).
pub const TIED_BY_LEAVES: i64 = 168;
pub const TIED_BY_ROOTS: i64 = 171;
/// From the air, µg/m² a day: 19 kg/ha a year, modelled for 1970 at
/// Tillingbourne in southern England (Skeffington & Hill 2012, *Sci. Total
/// Environ.* 434:28–38). That site is wooded, and woods catch more than
/// grass, so it is probably on the high side. No figure for short grass in
/// those years was found: at Rothamsted rain brought 8.6 in 1969/70 and bare
/// soil took in about 4 as ammonia in 1976–77 (Rodgers, an abstract), with
/// what came dry as nitrogen oxides not measured.
pub const FROM_AIR_UG_M2_DAY: i64 = 5_205;

/// A column's nitrogen, µg.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Nitrogen {
    /// In its live shoots.
    pub shoot: i64,
    /// Held back in its roots, for new growth (the roots' own isn't counted:
    /// it is [`IN_ROOTS`] of them).
    pub kept: i64,
    /// Loose in the soil in reach of its roots, where rot tracks no cell.
    pub loose: i64,
    /// What rotting straw and roots are still owed: there wasn't enough loose
    /// when they asked, so they take it first from what comes next.
    pub owed: i64,
}

/// Where the grass's nitrogen has come from and gone, µg.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Given off by humus rot doesn't track; taken from cells it does.
    pub humus: i128,
    pub from_rot: i128,
    pub air: i128,
    /// Up from the roots' own tissue with their reserves; into new roots.
    pub from_roots: i128,
    pub to_roots: i128,
    /// Gone with dead leaves, tied up by rot, washed out.
    pub shed: i128,
    pub tied: i128,
    pub washed: i128,
    /// Handed to rot with cells it took on.
    pub to_rot: i128,
    /// With grass that burnt (to the air), was eaten or was dug away, less
    /// what new columns started with.
    pub lost: i128,
}

impl Tally {
    /// All that came in less all that went: what the columns hold now, less
    /// what they held when counting began.
    pub fn net(&self) -> i128 { self.humus + self.from_rot + self.air + self.from_roots - self.to_roots - self.shed - self.tied - self.washed - self.to_rot - self.lost }
}
impl std::ops::AddAssign for Tally {
    fn add_assign(&mut self, o: Tally) {
        let Tally { humus, from_rot, air, from_roots, to_roots, shed, tied, washed, to_rot, lost } = o;
        for (a, b) in [(&mut self.humus, humus), (&mut self.from_rot, from_rot), (&mut self.air, air), (&mut self.from_roots, from_roots), (&mut self.to_roots, to_roots), (&mut self.shed, shed), (&mut self.tied, tied), (&mut self.washed, washed), (&mut self.to_rot, to_rot), (&mut self.lost, lost)] { *a += b }
    }
}

/// What reaches a column in a step (worked out before it, from the world as
/// it stands).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Supply {
    pub humus: i64,
    pub air: i64,
    /// Rot tracks the top soil cell: what rots there finds its own nitrogen.
    pub top_tracked: bool,
}

/// Nitrogen that `live` µg of live shoots in a cell need to grow at full
/// speed, parts per 100 000 of dry mass: 3.93 % × W^−0.42 with W in t/ha, and
/// level below 1 t/ha (Fernández et al. 2021, cool-season grasses).
pub fn critical(live: i64) -> i64 {
    // At 0 to 10 t/ha.
    const AT: [i64; 11] = [3_930, 3_930, 2_937, 2_477, 2_195, 1_999, 1_852, 1_736, 1_641, 1_562, 1_494];
    // 1 t/ha is 100 µg on a square millimetre.
    let tonne = 100 * CELL_MM * CELL_MM;
    let live = live.clamp(0, 10 * tonne - 1);
    let k = (live / tonne) as usize;
    AT[k] + (AT[k + 1] - AT[k]) * (live % tonne) / tonne
}

fn part(m: i64, per_100k: i64) -> i64 { (m as i128 * per_100k as i128 / 100_000) as i64 }

impl Nitrogen {
    /// Live shoots of `live` µg with all they need, and nothing put by.
    pub fn well_fed(live: i64) -> Nitrogen { Nitrogen { shoot: part(live, critical(live)), kept: 0, loose: 0, owed: 0 } }
    pub fn all(&self) -> i64 { self.shoot + self.kept + self.loose }

    pub(crate) fn feed(&mut self, s: &Supply, t: &mut Tally) {
        self.loose += s.humus + s.air;
        t.humus += s.humus as i128;
        t.air += s.air as i128;
        self.pay(t);
    }
    /// `dies` of `live` µg of shoots die. The roots draw nitrogen back out of
    /// them, but no further than what dead leaves were found to hold
    /// ([`LEAST`]), which is also what rot counts them as bringing.
    pub(crate) fn die(&mut self, live: i64, dies: i64, t: &mut Tally) {
        if live <= 0 { return }
        let n = (self.shoot as i128 * dies as i128 / live as i128) as i64;
        let back = (n * BACK_PERMILLE / 1_000).min(n - part(dies, LEAST)).max(0);
        self.shoot -= n;
        self.kept += back;
        t.shed += (n - back) as i128;
    }
    /// The shoots are found with `now` µg alive where there were `was`:
    /// burnt, eaten, or gone some other way.
    pub(crate) fn found(&mut self, was: i64, now: i64, t: &mut Tally) {
        if now >= was || was <= 0 { return }
        let n = self.shoot - (self.shoot as i128 * now.max(0) as i128 / was as i128) as i64;
        self.shoot -= n;
        t.lost += n as i128;
    }
    /// Roots send `up` µg of their own tissue up into shoots.
    pub(crate) fn sent_up(&mut self, up: i64, t: &mut Tally) {
        let n = part(up, IN_ROOTS);
        self.shoot += n;
        t.from_roots += n as i128;
    }
    /// Dead matter rotting takes its part, now or as soon as there is any.
    pub(crate) fn tie_up(&mut self, m: i64, per_100k: i64, t: &mut Tally) {
        self.owed += part(m, per_100k);
        self.pay(t);
    }
    fn pay(&mut self, t: &mut Tally) {
        let n = self.owed.min(self.loose);
        self.owed -= n;
        self.loose -= n;
        t.tied += n as i128;
    }
    /// `drains` µg of water run out through soil that holds `held`: what is
    /// loose goes as if stirred into all of it.
    pub(crate) fn wash(&mut self, drains: i64, held: i64, t: &mut Tally) {
        if drains <= 0 { return }
        let n = (self.loose as i128 * drains as i128 / (drains as i128 + held.max(0) as i128)) as i64;
        self.loose -= n;
        t.washed += n as i128;
    }
    /// Fills `live` µg of shoots up to what they need, from the roots' store
    /// first.
    pub(crate) fn fill(&mut self, live: i64) {
        let mut want = (part(live, critical(live)) - self.shoot).max(0);
        for from in [&mut self.kept, &mut self.loose] {
            let n = want.min(*from);
            *from -= n;
            self.shoot += n;
            want -= n;
        }
    }
    /// How much of its growth by light a shoot of `live` µg makes, per mille.
    pub(crate) fn speed(&self, live: i64) -> i64 {
        let need = part(live, critical(live));
        if need <= 0 { return 1_000 }
        let index = (self.shoot as i128 * 1_000 / need as i128).clamp(0, 1_000) as i64;
        1_000 - SLOWS_PERMILLE * (1_000 - index) / 1_000
    }
    /// The most of `npp` µg of growth there is nitrogen for: new roots need
    /// theirs, and no shoot thins below [`LEAST`].
    pub(crate) fn most(&self, live: i64, npp: i64) -> i64 {
        let have = self.all() - part(live, LEAST);
        let least = (npp as i128 * (IN_ROOTS * ROOT_PERMILLE + LEAST * (1_000 - ROOT_PERMILLE)) as i128 / 100_000_000) as i64;
        if least <= have { npp } else if have <= 0 { 0 } else { (npp as i128 * have as i128 / least as i128) as i64 }
    }
    /// It has grown `root` µg of roots, and its shoots to `live` µg.
    pub(crate) fn grown(&mut self, live: i64, root: i64, t: &mut Tally) {
        let mut want = part(root, IN_ROOTS);
        for from in [&mut self.kept, &mut self.loose, &mut self.shoot] {
            let n = want.min(*from);
            *from -= n;
            want -= n;
            t.to_roots += n as i128;
        }
        self.fill(live);
    }
}

/// Rot's rates for ground it doesn't track, where no rot runs beside the
/// plants.
pub fn quiet() -> &'static Rot {
    static QUIET: std::sync::OnceLock<Rot> = std::sync::OnceLock::new();
    QUIET.get_or_init(Rot::new)
}

/// What reaches a column's roots in `ms`: `soil_mc` is how warm its soil is
/// (m°C), or each cell's own warmth.
pub fn supply(w: &World, col: &Column, rot: &Rot, soil_mc: Option<i64>, covered: bool, subs: &[Substance], ms: i64) -> Supply {
    let mut s = Supply { humus: 0, air: (FROM_AIR_UG_M2_DAY as i128 * (CELL_MM * CELL_MM) as i128 * ms as i128 / (1_000_000 * 86_400_000)) as i64, top_tracked: false };
    for k in 0..(col.soil as usize).min(ROOT_CELLS) {
        let at = col.soil_at(k);
        if rot.patches.contains_key(&at) { s.top_tracked |= k == 0; continue }
        let c = w.get(at[0], at[1], at[2]);
        let t = soil_mc.map_or(c.temperature(subs), |mc| Temperature((273_150 + mc) as _));
        s.humus += rot.quiet_release(c, k, t, covered, subs, ms);
    }
    s
}

/// Takes up to `want` µg out of the soil cells rot tracks, from the top
/// down, into the column's loose nitrogen. (The matter it is part of stays
/// where it is; new tissue takes its minerals from the soil anyway.)
pub(crate) fn take_from_rot(col: &mut Column, rot: &mut Rot, want: i64, t: &mut Tally) {
    let mut left = want;
    for k in 0..(col.soil as usize).min(ROOT_CELLS) {
        if left <= 0 { return }
        let n = rot.soil_take_n(col.soil_at(k), left);
        col.n.loose += n;
        left -= n;
        t.from_rot += n as i128;
    }
}
