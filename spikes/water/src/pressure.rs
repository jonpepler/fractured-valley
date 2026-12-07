//! Pressure for the layered columns (`crate::layers`): siphons, U-tubes,
//! water pushed up a full pipe, and air trapped in caves.
//!
//! **Unknowns.** A span full to its ceiling (within `FULL_TOL`) has no free
//! surface: its head η (piezometric level, µm) is an unknown, above its
//! ceiling when the water pushes on it, below it under suction (a siphon's
//! crest). A pocket of air with no way out (`trapped`, below) is one unknown
//! too: its pressure head π, so each of its spans has η = level + π.
//! Everything else is a free surface with η = its level, as before.
//!
//! **Equations.** Each link's velocity is the same semi-implicit law as the
//! free surface, with gravity on the heads: u' = (u + adv + g·dt·(η_a −
//! η_b)/dx)·hh/(hh + kk), and its mass u'·h·dx·dt with h the full opening
//! (lid − sill) once either side is up to the lid. For each unknown the water
//! is incompressible: net inflow over the step = its remaining room (0 for
//! air, treated as incompressible too). That is a Poisson-like system for the
//! heads over each connected region of unknowns, with the free surfaces it
//! touches as fixed heads (the semi-implicit mixed free-surface/pressurised
//! scheme of Casulli 2009 and Casulli & Stelling 2013, with the free surface
//! kept explicit, so the step stays set by the free-surface wave speed:
//! pressure waves are instantaneous).
//!
//! **Solver.** Per region, successive over-relaxation in fixed node order,
//! on the residual itself: each unknown moves by ω·(net inflow − room)/K,
//! with the net inflow from each link's linearisation f0 + k·Δη (the link
//! law is linear in the heads; the exact integer law, which moves the water,
//! differs by rounding, a µg or two) and K its summed conductance. ω from
//! the region's depth (in links) from its fixed heads, the optimum for a
//! chain of that length. Warm-started from last step's heads extrapolated by
//! last step's change; a new unknown starts at the head of the neighbour
//! that reaches it first, so water at rest starts (and stays) exactly
//! hydrostatic: a region whose start heads already balance every unknown
//! exactly is not swept at all. Otherwise each full span aims `MARGIN` µg
//! per link below its room, so the residual lands there, not on the
//! limiter. Stops when a sweep moves no head by more than 1/16 µm, or at a
//! cap of 100 + 20·m sweeps (m: twice the region's depth).
//! Everything is integer and in index order: the sweeps and the result
//! follow from the integer state alone.
//!
//! **Sealed regions** (no free surface or opening) have an undetermined
//! absolute head: the lowest-numbered unknown is pinned at last step's head
//! (or, new, at its ceiling, or π = 0), and every room target is 0.
//!
//! **Air.** A full region stays full while air can't get in. Air can reach a
//! span's opening from inside it when the opening's top (lid) is above its
//! water; through a full span it reaches any of its openings (air bubbling
//! into water leaves through it: the model can't resolve the two-layer
//! exchange flow in a 10 cm cell). Air shared between spans is judged by
//! the group's mean level (a jet's local drawdown is no gap for air). Spans
//! whose air can't reach the sky this way hold trapped air; a full span its
//! air touches joins the pocket. So a cave reached by a submerged tunnel
//! stops filling at the tunnel's roof. Then, after each solve, an unknown with an opening
//! to air (the neighbour's level below the lid) must push water out through
//! it; if the solve says water would go in (air would be drawn in) or nothing
//! moves, it is vented, a free surface again, and the region is re-solved.
//! So an open outlet keeps a siphon primed while it runs and breaks it when
//! it stops; an opening to air is treated as a free jet whose head is the
//! opening's mid-height (or the water below it, if higher). Heads below
//! −`VAPOUR` from the ceiling (or π below −`VAPOUR`) vent too: water can't be
//! pulled up more than ~10 m.
//!
//! **Books** are kept by the layered step's limiter, unchanged in spirit:
//! each link one integer, scaled by its sender's outflow scale and its
//! receiver's room scale (now counting what the receiver passes on). What
//! the solve leaves unbalanced is cut there and counted (`PStats::cut_*`).

use crate::layers::{Layered, LinkPre, SKY};
use crate::G_MM;

/// A span within this much (µm) of its ceiling counts as full.
pub const FULL_TOL: i64 = 1_000;
/// About an atmosphere of water head, µm: more suction than this boils it.
pub const VAPOUR: i64 = 10_000_000;
/// Fixed-point bits of the conductances.
const KS: u32 = 16;
const NONE: usize = usize::MAX;

/// µg of room per link a full span keeps in hand for the solve's residual.
pub const MARGIN: i64 = 1_000;
/// A sweep that moves no head by more than this (1/256 µm) ends the solve.
const TOL: i128 = 16;
/// Fractional bits of the heads inside the solve (1/256 µm).
pub const HB: u32 = 8;

/// A link's new velocity (µm/s) and mass (µg, + from a to b) given the head
/// difference `d` = η_a − η_b in 1/256 µm, over its whole flow depth.
#[inline]
pub(crate) fn link_flux(p: &LinkPre, d: i64, dx: i64, dt: i64) -> (i64, i64) {
    let num = (((p.uadv as i128 * 1_000 * dx as i128) << HB) + G_MM as i128 * dt as i128 * d as i128) * p.hh;
    // v: µm/s × 1000·dx·2^HB.
    let v = num / (p.hh + p.kk);
    let u2 = (v / ((1_000 * dx as i128) << HB)) as i64;
    (u2, (v * p.h as i128 * dt as i128 / (1_000_000_000i128 << HB)) as i64)
}

/// d(mass)/d(head) of a link, µg per 1/256 µm, × 2^KS.
fn conductance(p: &LinkPre, dt: i64) -> i128 {
    let v = (G_MM as i128 * dt as i128 * dt as i128 * p.hh * p.h as i128) << KS;
    (v / ((p.hh + p.kk) * (1_000_000_000i128 << HB))).max(1)
}

struct PLink { l: usize, na: usize, nb: usize, ka: i64, kb: i64 }

/// Heads for every span (η, in 1/256 µm), and for each link solved here its
/// head difference η_a − η_b (1/256 µm; an opening to air counts the jet's head).
pub(crate) fn solve(w: &mut Layered, lv: &[i64], pre: &[LinkPre], dt: i64) -> (Vec<i64>, Vec<Option<i64>>) {
    let ns = w.spans.len();
    let nl = w.links.len();
    let dx = w.dx;
    let full: Vec<bool> = (0..ns).map(|s| w.full(s)).collect();
    let mut eta: Vec<i64> = lv.iter().map(|&v| v << HB).collect();
    let mut implicit: Vec<Option<i64>> = vec![None; nl];
    let other = |l: usize, x: usize| { let k = w.links[l]; if k.a == x { k.b } else { k.a } };
    // Air shared between spans (an opening above the water on both sides)
    // has one surface under it: judge whether that air reaches an opening by
    // the group's mean level, not a span's own, which a fast inflow draws
    // down by its velocity head (a depth-averaged artefact, not a gap for air).
    let mut glv = lv.to_vec();
    let mut group = vec![NONE; ns];
    for s0 in 0..ns {
        if full[s0] || group[s0] != NONE { continue }
        group[s0] = s0;
        let mut m = vec![s0];
        let mut i = 0;
        while i < m.len() {
            let x = m[i];
            i += 1;
            for side in 0..4 { for &l in &w.side[x][side] {
                let y = other(l, x);
                if !full[y] && group[y] == NONE && w.links[l].lid > lv[x].max(lv[y]) { group[y] = s0; m.push(y) }
            }}
        }
        if m.len() > 1 {
            let mean = m.iter().map(|&x| lv[x]).sum::<i64>() / m.len() as i64;
            for &x in &m { glv[x] = mean }
        }
    }
    // Air: which spans' air can reach the sky (reverse search from it).
    let mut aired = vec![false; ns];
    let mut queue: Vec<usize> = (0..ns).filter(|&s| w.spans[s].ceil >= SKY).collect();
    for &s in &queue { aired[s] = true }
    let mut qi = 0;
    while qi < queue.len() {
        let x = queue[qi];
        qi += 1;
        for side in 0..4 { for &l in &w.side[x][side] {
            let y = other(l, x);
            if !aired[y] && (full[y] || w.links[l].lid > glv[y]) { aired[y] = true; queue.push(y) }
        }}
    }
    let trapped: Vec<bool> = (0..ns).map(|s| !full[s] && !aired[s]).collect();
    let mut vent = vec![false; ns];
    let was_p = std::mem::take(&mut w.was_p);
    let mut now_p = vec![false; ns];
    loop {
        // Unknowns: each full span, and each pocket of trapped air.
        let mut node = vec![NONE; ns];
        let mut mem: Vec<Vec<usize>> = Vec::new();
        let mut pocket: Vec<bool> = Vec::new();
        // Pockets first: trapped air shared through openings above the water
        // on both sides, plus any full span whose opening its air touches
        // (air can get into that span, so it belongs to the pocket).
        for pass in 0..2 {
            for s in 0..ns {
                if vent[s] || node[s] != NONE { continue }
                if pass == 0 && !trapped[s] || pass == 1 && !full[s] { continue }
                let id = mem.len();
                node[s] = id;
                let mut m = vec![s];
                if pass == 0 {
                    let mut i = 0;
                    while i < m.len() {
                        let x = m[i];
                        i += 1;
                        if !trapped[x] { continue }
                        for side in 0..4 { for &l in &w.side[x][side] {
                            let y = other(l, x);
                            if vent[y] || node[y] != NONE { continue }
                            let lid = w.links[l].lid;
                            if trapped[y] && lid > lv[x].max(lv[y]) || full[y] && lid > glv[x] { node[y] = id; m.push(y) }
                        }}
                    }
                }
                mem.push(m);
                pocket.push(pass == 0);
            }
        }
        let nn = mem.len();
        if nn == 0 { break }
        // η = off + p: a pocket's unknown is its air's pressure head.
        let off = |s: usize| if pocket[node[s]] { lv[s] << HB } else { 0 };
        // Links into the solve: active, touching an unknown, not inside one pocket.
        let mut pls: Vec<PLink> = Vec::new();
        let mut nlinks: Vec<Vec<(usize, bool)>> = vec![Vec::new(); nn];
        for l in 0..nl {
            if pre[l].h == 0 { continue }
            let k = w.links[l];
            let (na, nb) = (node[k.a], node[k.b]);
            if na == nb { continue }
            // A free neighbour's head: its level, or for an opening to air
            // (level below the lid), a free jet at the opening's mid-height.
            let known = |t: usize| (if lv[t] < k.lid { lv[t].max((k.sill + k.lid) / 2) } else { lv[t] }) << HB;
            let i = pls.len();
            pls.push(PLink { l, na, nb, ka: known(k.a), kb: known(k.b) });
            if na != NONE { nlinks[na].push((i, true)) }
            if nb != NONE { nlinks[nb].push((i, false)) }
        }
        let kfx: Vec<i128> = pls.iter().map(|p| conductance(&pre[p.l], dt)).collect();
        let ksum: Vec<i128> = (0..nn).map(|n| nlinks[n].iter().map(|&(i, _)| kfx[i]).sum()).collect();
        // Target net inflow: a full span's room (air: 0).
        let mut room: Vec<i64> = (0..nn).map(|n| if pocket[n] { 0 } else { let s = mem[n][0]; w.cap(s) - w.m[s] }).collect();
        let mut p = vec![0i64; nn];
        // Regions, and per region: fixed heads or a pin; start values; ω.
        let mut region = vec![NONE; nn];
        let warm = |n: usize| -> Option<i64> {
            if !mem[n].iter().all(|&s| was_p[s]) { return None }
            let s = mem[n][0];
            Some(((w.head[s] + w.dhead[s]) << HB) - off(s))
        };
        let head_at = |p: &[i64], pl: &PLink, a_side: bool| -> i64 {
            let k = w.links[pl.l];
            if a_side { if pl.na != NONE { off(k.a) + p[pl.na] } else { pl.ka } } else if pl.nb != NONE { off(k.b) + p[pl.nb] } else { pl.kb }
        };
        // Within the sweeps each link is its linearisation, mass = f0 + k·Δη
        // (no divisions); the exact law (the same to a µg or two) moves the water.
        let f0: Vec<i64> = pls.iter().map(|pl| link_flux(&pre[pl.l], 0, dx, dt).1).collect();
        let net_in = |p: &[i64], n: usize| -> i64 {
            let mut s = 0i64;
            for &(i, is_a) in &nlinks[n] {
                let pl = &pls[i];
                let f = f0[i] + ((kfx[i] * (head_at(p, pl, true) - head_at(p, pl, false)) as i128) >> KS) as i64;
                s += if is_a { -f } else { f };
            }
            s
        };
        for r0 in 0..nn {
            if region[r0] != NONE { continue }
            // The region's nodes, ascending.
            let mut nodes = vec![r0];
            region[r0] = r0;
            let mut i = 0;
            while i < nodes.len() {
                let x = nodes[i];
                i += 1;
                for &(j, is_a) in &nlinks[x] {
                    let y = if is_a { pls[j].nb } else { pls[j].na };
                    if y != NONE && region[y] == NONE { region[y] = r0; nodes.push(y) }
                }
            }
            nodes.sort_unstable();
            let fixed = |n: usize| nlinks[n].iter().find(|&&(j, is_a)| if is_a { pls[j].nb == NONE } else { pls[j].na == NONE }).copied();
            let sealed = nodes.iter().all(|&n| fixed(n).is_none());
            let pin = if sealed { Some(nodes[0]) } else { None };
            if sealed { for &n in &nodes { room[n] = 0 } }
            // Start values, breadth first from the fixed heads (or the pin).
            let mut dist = vec![NONE; 0];
            dist.resize(nodes.len(), NONE);
            let pos = |n: usize| nodes.binary_search(&n).unwrap();
            let mut bfs: Vec<usize> = Vec::new();
            for &n in &nodes {
                let src = if sealed { Some(n) == pin } else { fixed(n).is_some() };
                if !src { continue }
                dist[pos(n)] = 0;
                let s = mem[n][0];
                p[n] = match (warm(n), fixed(n)) {
                    (Some(h), _) => h,
                    (None, Some((j, is_a))) => { let pl = &pls[j]; (if is_a { pl.kb } else { pl.ka }) - off(s) }
                    (None, None) => if pocket[n] { 0 } else { w.spans[s].ceil << HB },
                };
                bfs.push(n);
            }
            let mut i = 0;
            while i < bfs.len() {
                let x = bfs[i];
                i += 1;
                let d = dist[pos(x)];
                for &(j, is_a) in &nlinks[x] {
                    let pl = &pls[j];
                    let y = if is_a { pl.nb } else { pl.na };
                    if y == NONE || dist[pos(y)] != NONE { continue }
                    dist[pos(y)] = d + 1;
                    let k = w.links[pl.l];
                    let ys = if is_a { k.b } else { k.a };
                    p[y] = warm(y).unwrap_or_else(|| head_at(&p, pl, is_a) - off(ys));
                    bfs.push(y);
                }
            }
            let depth = dist.iter().copied().max().unwrap_or(0) as i128 + 1;
            let m = 2 * depth;
            let omega = (2_000 * (m + 1) * 1_000 / ((m + 1) * 1_000 + 3_142)).clamp(1_000, 1_950);
            let cap = 100 + 20 * m as u64;
            let mut sweeps = 0u64;
            // Water at rest that starts balanced is done (exactly). Otherwise a
            // full span aims a margin below its room, so the solve's residual
            // (a few µg) lands in the margin, not on the limiter.
            let balanced = nodes.iter().all(|&n| Some(n) == pin || net_in(&p, n) == room[n]);
            if !balanced && !sealed { for &n in &nodes { if !pocket[n] { room[n] -= MARGIN * nlinks[n].len() as i64 } } }
            let t0 = std::time::Instant::now();
            while !balanced {
                let mut moved = false;
                for &n in &nodes {
                    if Some(n) == pin || ksum[n] == 0 { continue }
                    let r = net_in(&p, n) - room[n];
                    let dp = ((omega * r as i128) << KS) / (1_000 * ksum[n]);
                    if dp != 0 { p[n] += dp as i64 }
                    if dp.abs() > TOL { moved = true }
                }
                sweeps += 1;
                if !moved { break }
                if sweeps >= cap { w.pstats.capped += 1; break }
            }
            w.pstats.sweep_ns += t0.elapsed().as_nanos() as u64;
            w.pstats.regions += 1;
            w.pstats.sweeps += sweeps;
            w.pstats.node_sweeps += sweeps * nodes.len() as u64;
            w.pstats.max_sweeps = w.pstats.max_sweeps.max(sweeps);
        }
        // Air in through an opening, or water boiling under suction: vent.
        let mut newly = false;
        for n in 0..nn {
            let mut bad = if pocket[n] { p[n] < -VAPOUR << HB } else { p[n] < (w.spans[mem[n][0]].ceil - VAPOUR) << HB };
            for &(j, is_a) in &nlinks[n] {
                let pl = &pls[j];
                if (if is_a { pl.nb } else { pl.na }) != NONE { continue }
                let k = w.links[pl.l];
                let t = if is_a { k.b } else { k.a };
                if lv[t] >= k.lid { continue }
                let f = link_flux(&pre[pl.l], head_at(&p, pl, true) - head_at(&p, pl, false), dx, dt).1;
                if (if is_a { f } else { -f }) <= 0 { bad = true }
            }
            if bad { for &s in &mem[n] { vent[s] = true } newly = true; w.pstats.vented += 1 }
        }
        if newly { w.pstats.passes += 1; continue }
        // Settled: the heads.
        for n in 0..nn { for &s in &mem[n] { eta[s] = off(s) + p[n]; now_p[s] = true } }
        for pl in &pls { implicit[pl.l] = Some(head_at(&p, pl, true) - head_at(&p, pl, false)) }
        w.pstats.nodes += nn as u64;
        w.pstats.p_spans += mem.iter().map(|m| m.len() as u64).sum::<u64>();
        w.pstats.trapped += pocket.iter().filter(|&&b| b).count() as u64;
        break;
    }
    w.was_p = now_p;
    (eta, implicit)
}
