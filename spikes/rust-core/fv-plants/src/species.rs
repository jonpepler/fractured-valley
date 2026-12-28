//! Tree and shrub species as integer parameters.
//!
//! Sources: tree-architecture.md §3 (Pałubicki 2009 / Stava 2014 groups:
//! apical control, branch angle, tropisms, orders) and ecophysiology.md
//! "Implications" (LUE, transpiration ratio, allocation out of 256, leaf
//! life, maximum age, shade tolerance).
//!
//! Wood density: every species builds the engine's `WOOD` substance
//! (500 g per full 10 cm cell, i.e. 0.5 g/cm³, between spruce 0.38 and oak
//! 0.56): timber and tree are the same matter (design note, owner 26 Nov).
//! The `density_permille` field records the real species' value against
//! WOOD for when the engine has wood kinds; it does not change any mass.

/// µg per gram.
pub const UG: i64 = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Species {
    pub name: &'static str,
    /// Apical control λ out of 256 (extended Borchert–Honda): above 128 the
    /// main axis wins, below it laterals do.
    pub lambda: i64,
    /// Lateral branch angle: 0 = ~45° off the parent, 1 = ~90°.
    pub angle: u8,
    /// Lateral buds a node can break (phyllotaxis: 1 spiral, 2 decussate or whorl).
    pub buds: u8,
    /// Gravitropism on the main stem and on laterals, /16 (negative droops).
    pub grav_trunk: i64,
    pub grav_lateral: i64,
    /// Phototropism (towards the brightest free neighbour), /16.
    pub photo: i64,
    /// Highest branch order (0 = trunk).
    pub max_order: u8,
    /// Cells per segment (one graph node) in a young tree; segments grow
    /// to 5 cells as the graph grows (coarsening, see `tree::seg_len`).
    pub seg_len: u8,
    /// Most cells a bud extends in one season.
    pub shoot_max: u8,
    pub deciduous: bool,
    /// Shoots carry leaves while younger than this many seasons (needle
    /// lifespan for evergreens).
    pub leafy_years: u16,
    /// Leaves come out when this much warmth has built up since 1 January,
    /// degree-days above 5 °C (`season::Season::degree_days`).
    pub leaf_out_dd: i64,
    /// Light use efficiency, g dry matter per MJ absorbed PAR, ×10.
    pub lue_x10: i64,
    /// Grams of water transpired per gram of dry matter.
    pub transpiration: i64,
    /// The pull at which its stem xylem has lost half its flow, kPa. The two
    /// below follow from it (`tests/water.rs` checks them).
    pub xylem_half_kpa: i64,
    /// Water it can't get out of soil, per mille of pore room: what soil
    /// still holds at `xylem_half_kpa`.
    pub wilt_permille: i64,
    /// Soil water below which its stomata start to close, same units. For
    /// oak, 0.4 of the way from wilting to field capacity (Granier et al.
    /// 1999, *Ecol. Model.* 116:269–283; Bréda et al. 2006, *Ann. For. Sci.*
    /// 63:625–644: 0.4 across temperate species). Others start at the same
    /// share of their own `xylem_half_kpa` as oak. [U]: that rule is ours; it
    /// takes a tree that can stand less pull to spend less.
    pub dry_permille: i64,
    /// Allocation to leaf, wood and root, out of 256.
    pub alloc: [i64; 3],
    /// Leaf dry mass carried per cell of young shoot, µg (it stands for the
    /// twigs and leaves a 10 cm segment of crown carries).
    pub leaf_per_cell: i64,
    /// Fill of a leaf cell, per mille of a full LEAVES cell (3 g): real
    /// crowns hold 0.1–1 kg/m³ = 33–333 ‰.
    pub clump_permille: i64,
    /// Wood a new shoot cell starts with, µg.
    pub twig_per_cell: i64,
    /// Years a branch may run a carbon deficit before it is shed (Takenaka):
    /// shade-intolerant species shed fast.
    pub shade_years: u8,
    /// Years of carbon starvation before starvation mortality applies.
    pub starve_years: u8,
    /// The most its stem's diameter grows in a year, µm: under a tenth of it
    /// is a stress year (see `tree::SLOW_GROWTH_UM`).
    pub ring_max_um: u32,
    /// Maximum age, years (background mortality 4.6 / max_age a year).
    pub max_age: i64,
    /// Seedling start mass, µg: one dispersal unit (for small-seeded species
    /// it stands for the many seeds that make one 10 cm seedling).
    pub seed: i64,
    /// Real wood basic density against WOOD's 0.5 g/cm³, per mille (record only).
    pub density_permille: i64,
    /// Years before a tree sets seed.
    pub repro_age: u16,
    /// Clark 2Dt dispersal scale u, in cells² (10 cm cells: 25 m² = 2 500).
    pub dispersal_u: i64,
    /// Animals cache some seed far away (5 % jump anywhere in the world).
    pub animal: bool,
    /// Ground light a seed needs to germinate, per mille of open sky
    /// (pioneers ~200, shade-tolerant ~20).
    pub germ_light: i64,
    /// Seed in the soil bank dying a year, per mille.
    pub seed_death: i64,
    /// Height (cells) below which the stem keeps strong apical control
    /// (an excurrent leader): oak ~3–5 m before it spreads.
    pub excurrent_cells: i64,
    /// Mast years: one in `mast_every` (2–5) sets `mast_x` × the base seed
    /// (Koenig & Knops 2000; oak masts every 2–4 years).
    pub mast_every: i64,
    pub mast_x: i64,
}

pub const OAK: u8 = 0;
pub const BIRCH: u8 = 1;
pub const SPRUCE: u8 = 2;
pub const HAZEL: u8 = 3;

pub static SPECIES: [Species; 4] = [
    Species {
        // Oak / beech: sympodial-ish, broad crown, mid–high shade tolerance.
        name: "oak", lambda: 125, angle: 0, buds: 1, grav_trunk: 12, grav_lateral: 2, photo: 6,
        max_order: 4, seg_len: 2, shoot_max: 8, deciduous: true, leafy_years: 5,
        // 4 May in the temperate stand-in: beech, oak and ash, day 124 ± 5,
        // Europe 1951–2016 (PEP725; Geng et al. 2020, Glob. Change Biol.).
        leaf_out_dd: 137,
        // -2.8 MPa (Zhang et al. 2018, Tree Physiol. 38:1016-1025, table 1);
        // -2.83 (Urli et al. 2014, Plant Ecol.).
        xylem_half_kpa: 2_800, wilt_permille: 261, dry_permille: 460,
        lue_x10: 14, transpiration: 400, alloc: [77, 102, 77],
        leaf_per_cell: 1_500_000, clump_permille: 300, twig_per_cell: 1_000_000,
        shade_years: 3, starve_years: 4, max_age: 350, seed: 4 * UG, density_permille: 1_120,
        // FC Information Note 12 (White 1998): 7–10 mm a year open-grown.
        ring_max_um: 10_000,
        repro_age: 15, dispersal_u: 2_500, animal: true, germ_light: 50, seed_death: 500,
        excurrent_cells: 90,
        mast_every: 4, mast_x: 4,
    },
    Species {
        // Birch: pioneer, fast leader, light crown, sheds shaded branches quickly.
        name: "birch", lambda: 140, angle: 0, buds: 1, grav_trunk: 10, grav_lateral: 1, photo: 7,
        max_order: 4, seg_len: 2, shoot_max: 8, deciduous: true, leafy_years: 4,
        // 21 April: birch, alder and horse chestnut, day 111 ± 6 (same source).
        leaf_out_dd: 68,
        // -2.0 MPa (Zhang et al. 2018, the same table and place as oak's).
        xylem_half_kpa: 2_000, wilt_permille: 281, dry_permille: 496,
        lue_x10: 16, transpiration: 400, alloc: [90, 90, 76],
        leaf_per_cell: 1_200_000, clump_permille: 200, twig_per_cell: 800_000,
        shade_years: 1, starve_years: 2, max_age: 100, seed: 2 * UG, density_permille: 1_020,
        // 3–4 mm a year, up to 2.5 × that at 15–40 years (Kikal & Adamec 2020, J. For. Sci. 66:471–481).
        ring_max_um: 10_000,
        repro_age: 8, dispersal_u: 40_000, animal: false, germ_light: 200, seed_death: 400,
        excurrent_cells: 60,
        mast_every: 2, mast_x: 2,
    },
    Species {
        // Spruce: monopodial, strong leader, near-horizontal whorled laterals
        // that droop, needles kept 5 years.
        name: "spruce", lambda: 155, angle: 1, buds: 2, grav_trunk: 14, grav_lateral: -1, photo: 3,
        max_order: 3, seg_len: 2, shoot_max: 6, deciduous: false, leafy_years: 6,
        // 8 May: 4 days after oak, as at 107 German sites, 1980–2009 (PEP725;
        // [U]: seen in a search extract only, doi:10.1007/s00484-013-0650-2).
        leaf_out_dd: 163,
        // [U] taken as oak's.
        xylem_half_kpa: 2_800, wilt_permille: 261, dry_permille: 460,
        lue_x10: 11, transpiration: 450, alloc: [64, 115, 77],
        leaf_per_cell: 2_500_000, clump_permille: 400, twig_per_cell: 1_000_000,
        shade_years: 4, starve_years: 4, max_age: 400, seed: 2 * UG, density_permille: 760,
        // [U] unsourced: taken as oak's and birch's.
        ring_max_um: 10_000,
        repro_age: 20, dispersal_u: 40_000, animal: false, germ_light: 20, seed_death: 300,
        excurrent_cells: 10000,
        mast_every: 4, mast_x: 4,
    },
    Species {
        // Hazel: shrub, weak apical control, many short decussate shoots.
        name: "hazel", lambda: 110, angle: 0, buds: 2, grav_trunk: 4, grav_lateral: 1, photo: 7,
        max_order: 3, seg_len: 1, shoot_max: 4, deciduous: true, leafy_years: 3,
        // 15 April: 6 days before birch, as at Poznań, 1977–2007 (days 102.7
        // and 108.9; Sparks et al. 2010, Int. J. Biometeorol. 55:447–453).
        leaf_out_dd: 44,
        // -2.0 MPa (Zhang et al. 2018, table 1).
        xylem_half_kpa: 2_000, wilt_permille: 281, dry_permille: 496,
        lue_x10: 12, transpiration: 450, alloc: [90, 70, 96],
        leaf_per_cell: 1_200_000, clump_permille: 300, twig_per_cell: 600_000,
        shade_years: 2, starve_years: 3, max_age: 50, seed: 3 * UG, density_permille: 1_100,
        // [U] unsourced: half a tree's, for its many thin stems.
        ring_max_um: 5_000,
        repro_age: 7, dispersal_u: 2_500, animal: true, germ_light: 50, seed_death: 500,
        excurrent_cells: 0,
        mast_every: 2, mast_x: 3,
    },
];
