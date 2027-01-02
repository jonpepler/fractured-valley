//! The level edge's books during carrying, on the GPU (`edge.wgsl`): what
//! each sub-step may draw from the coarse cells beside the fine level
//! follows from what the sub-steps before drew, so with this the sub-steps
//! run without the CPU between them. The CPU keeps the books itself: every
//! edge face's flux of every sub-step comes back with the phase's result,
//! and `Levels::carry_scale`, `carry_edges` and `book_edge` run on them then.

use crate::push64;
use fv_core::levels::{Edge, Levels};
use fv_core::substance::GASES;
use fv_core::transport::Air;
use fv_core::world::World;

const DONOR_WORDS: usize = 16;
const EDGE_WORDS: usize = 7;
const GHOST_WORDS: usize = 24;
const CELL_WORDS: usize = 33;
const BOOKED: usize = 30;
const PARAMS: u64 = 48;
const NO_FACE: u32 = u32::MAX;
/// The parameter blocks sit this far apart (the uniform offset alignment).
const APART: u64 = 256;
/// A face's flux, words.
pub(crate) const FLUX: usize = 16;

pub fn edge_shader_source() -> String { crate::constants() + include_str!("common.wgsl") + include_str!("edge.wgsl") }

/// One carrying phase's edge, as the shader reads it.
pub(crate) struct Records {
    /// The faces something is carried across, in the shader's order.
    pub faces: Vec<Edge>,
    donors: usize,
    ghosts: usize,
    cells: usize,
    generated: bool,
    words: Vec<u32>,
}

impl Records {
    /// The records for a phase from the world as it stands: how fast the air
    /// moves, and in how many sub-steps, the shader reads for itself. `slot`
    /// gives an edge face's place in the pool's faces, `place` a cell's in
    /// the pool, `speed` where the pool has the velocity across the + face of
    /// a cell (its place) along an axis.
    pub fn new(lv: &Levels, w: &World, air: &[Air], slot: impl Fn(&Edge) -> usize, place: impl Fn(usize) -> usize, speed: impl Fn(usize, usize) -> usize) -> Records {
        let mut faces: Vec<Edge> = lv.edge_faces().iter().copied().filter(|e| air[e.fine as usize].permeable && air[e.ghost as usize].permeable).collect();
        faces.sort_by_key(|e| e.c);
        // The background's donors, each once (most faces of a 40 cm cell share one).
        let mut words = Vec::new();
        let mut donors: std::collections::HashMap<[i64; GASES + 1], u32> = Default::default();
        let mut edges = Vec::with_capacity(faces.len() * EDGE_WORDS);
        // The faces, and the 40 cm cells in the same order; the ghosts and their faces.
        let mut cells: Vec<(u32, usize, usize)> = Vec::new();
        let mut ghosts: std::collections::BTreeMap<u32, (usize, [u32; 6])> = Default::default();
        for (i, e) in faces.iter().enumerate() {
            if cells.last().is_none_or(|c| c.0 != e.c) { cells.push((e.c, i, 0)) }
            cells.last_mut().unwrap().2 += 1;
            ghosts.entry(e.ghost).or_insert((cells.len() - 1, [NO_FACE; 6])).1[e.axis as usize * 2 + (e.dir > 0) as usize] = i as u32;
            let (lower, upper) = if e.dir > 0 { (e.fine, e.ghost) } else { (e.ghost, e.fine) };
            // (Where air flows up, and down.)
            let bg = [1, -1].map(|u| {
                let bg = lv.background_donor(w, e, u).unwrap_or_default();
                let mut d = [0; GASES + 1];
                for k in 0..GASES { d[k] = bg.gas[k].0 }
                d[GASES] = bg.gas_temperature().0;
                let next = donors.len() as u32;
                *donors.entry(d).or_insert_with(|| { for x in d { push64(&mut words, x) } next })
            });
            let (lower, upper) = (place(lower as usize), place(upper as usize));
            edges.extend([slot(e) as u32, speed(lower, e.axis as usize) as u32, lower as u32, upper as u32, (e.dir > 0) as u32, bg[0], bg[1]]);
        }
        words.extend(edges);
        for (&g, &(c, of)) in &ghosts {
            words.push(place(g as usize) as u32);
            words.push(c as u32);
            let ghost = &w.cells[g as usize];
            for m in ghost.gas { push64(&mut words, m.0) }
            push64(&mut words, (ghost.energy - ghost.latent()).0);
            words.extend(of);
        }
        for &(c, first, n) in &cells {
            let b = lv.edge_budget(c as usize);
            for x in b.now { push64(&mut words, x) }
            for x in b.gas { push64(&mut words, x) }
            words.extend([b.ghosts as u32, first as u32, n as u32]);
        }
        debug_assert_eq!(words.len(), donors.len() * DONOR_WORDS + faces.len() * EDGE_WORDS + ghosts.len() * GHOST_WORDS + cells.len() * CELL_WORDS);
        Records { faces, donors: donors.len(), ghosts: ghosts.len(), cells: cells.len(), generated: lv.generated(), words }
    }
}

/// The three kernels, and the buffers made for the largest edge so far.
pub(crate) struct EdgeKernels {
    layout: wgpu::BindGroupLayout,
    pipelines: [wgpu::ComputePipeline; 3],
    params: wgpu::Buffer,
    /// The records, the books and the fluxes, and a copy of those to read.
    rec: wgpu::Buffer,
    /// The records as last sent: most stay the same for a coarse step.
    was: Vec<u32>,
    booked: wgpu::Buffer,
    fluxes: wgpu::Buffer,
    pub read: wgpu::Buffer,
    bind_group: Option<wgpu::BindGroup>,
    groups: [u32; 3],
    /// This phase's fluxes, words.
    pub words: usize,
}

/// Most sub-steps a phase has parameter blocks for.
pub(crate) const MOST_STEPS: usize = 64;

impl EdgeKernels {
    pub fn new(device: &wgpu::Device) -> EdgeKernels {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("edge"), source: wgpu::ShaderSource::Wgsl(edge_shader_source().into()) });
        let entries: Vec<wgpu::BindGroupLayoutEntry> = (0..8).map(|b| wgpu::BindGroupLayoutEntry {
            binding: b, visibility: wgpu::ShaderStages::COMPUTE, count: None,
            ty: wgpu::BindingType::Buffer {
                ty: if b == 0 { wgpu::BufferBindingType::Uniform } else { wgpu::BufferBindingType::Storage { read_only: [2, 6, 7].contains(&b) } },
                has_dynamic_offset: b == 0, min_binding_size: None,
            },
        }).collect();
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("edge"), entries: &entries });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("edge"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let pipelines = ["edge_scale", "edge_show", "edge_book"].map(|e| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(e), layout: Some(&layout), module: &module, entry_point: Some(e), compilation_options: Default::default(), cache: None }));
        use wgpu::BufferUsages as U;
        let params = device.create_buffer(&wgpu::BufferDescriptor { label: Some("edge params"), size: MOST_STEPS as u64 * APART, usage: U::UNIFORM | U::COPY_DST, mapped_at_creation: false });
        let [rec, booked, fluxes, read] = Self::buffers(device, [16; 3]);
        EdgeKernels { layout: bgl, pipelines, params, rec, was: Vec::new(), booked, fluxes, read, bind_group: None, groups: [0; 3], words: 0 }
    }

    /// The records', the books' and the fluxes' (twice) buffers, of so many words.
    fn buffers(device: &wgpu::Device, words: [usize; 3]) -> [wgpu::Buffer; 4] {
        use wgpu::BufferUsages as U;
        let make = |label, words: usize, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: words as u64 * 4, usage, mapped_at_creation: false });
        [make("edge records", words[0], U::STORAGE | U::COPY_DST), make("edge books", words[1], U::STORAGE | U::COPY_DST), make("edge fluxes", words[2], U::STORAGE | U::COPY_SRC), make("edge read", words[2], U::MAP_READ | U::COPY_DST)]
    }

    /// Sends a phase's records; gives the bytes sent. `total_at`: the pool's
    /// two bindings of face scratch, its velocities and its scratch, and
    /// the word offset of the cells' outflow totals in the second. `steps`
    /// sub-steps at most: as many as word `steps_at` of the scratch says, or
    /// (none given) just so many.
    pub fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, r: &Records, [fa, fb, vel, acc]: [&wgpu::Buffer; 4], total_at: usize, steps: usize, steps_at: Option<usize>) -> u64 {
        assert!(steps <= MOST_STEPS, "{steps} carrying sub-steps (at most {MOST_STEPS})");
        self.words = steps * r.faces.len() * FLUX;
        let need = [r.words.len(), r.cells * BOOKED + 2 * r.ghosts, self.words];
        let have = [&self.rec, &self.booked, &self.fluxes].map(|b| b.size() as usize / 4);
        if need.iter().zip(have).any(|(&n, h)| n > h) {
            // (With room to spare, so a growing fire doesn't make them each tick.)
            [self.rec, self.booked, self.fluxes, self.read] = Self::buffers(device, core::array::from_fn(|j| if need[j] > have[j] { need[j] + need[j] / 2 } else { have[j] }));
            self.was.clear();
        }
        let blocks: Vec<u32> = (0..steps).flat_map(|step| {
            let edge_at = r.donors * DONOR_WORDS;
            let ghost_at = edge_at + r.faces.len() * EDGE_WORDS;
            let mut b = [step, r.faces.len(), r.ghosts, r.cells, edge_at, ghost_at, ghost_at + r.ghosts * GHOST_WORDS, total_at, r.generated as usize, steps, steps_at.map_or(0, |a| a + 1)].map(|v| v as u32).to_vec();
            b.resize(APART as usize / 4, 0);
            b
        }).collect();
        queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&blocks));
        let mut up = blocks.len();
        // (A new buffer's words are 0; fewer records leave the old ones after them.)
        if self.was.len() < r.words.len() { self.was.resize(r.words.len(), 0) }
        crate::pool::changed_runs(&self.was, &r.words, |q| {
            queue.write_buffer(&self.rec, q.start as u64 * 4, bytemuck::cast_slice(&r.words[q.clone()]));
            up += q.len();
        });
        self.was[..r.words.len()].copy_from_slice(&r.words);
        self.groups = [(r.ghosts as u32).div_ceil(64), (r.ghosts as u32).div_ceil(64), (r.cells as u32).div_ceil(16)];
        let all = [&self.params, fa, &self.rec, &self.booked, &self.fluxes, fb, vel, acc];
        let entries: Vec<wgpu::BindGroupEntry> = (0..8).map(|b| wgpu::BindGroupEntry { binding: b as u32, resource: if b == 0 {
            wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: all[0], offset: 0, size: std::num::NonZeroU64::new(PARAMS) })
        } else { all[b].as_entire_binding() } }).collect();
        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("edge"), layout: &self.layout, entries: &entries }));
        up as u64 * 4
    }

    /// Clears the books, before a phase's first sub-step.
    pub fn clear(&self, enc: &mut wgpu::CommandEncoder) { enc.clear_buffer(&self.booked, 0, None) }

    /// Kernel `k` (0: `edge_scale`, 1: `edge_show`, 2: `edge_book`) of a sub-step.
    pub fn run(&self, enc: &mut wgpu::CommandEncoder, k: usize, step: usize) {
        if self.groups[k] == 0 { return }
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("edge"), timestamp_writes: None });
        pass.set_pipeline(&self.pipelines[k]);
        pass.set_bind_group(0, self.bind_group.as_ref().expect("sent"), &[(step as u64 * APART) as u32]);
        pass.dispatch_workgroups(self.groups[k], 1, 1);
    }

    /// The fluxes to the buffer they are read from.
    pub fn copy(&self, enc: &mut wgpu::CommandEncoder) {
        if self.words > 0 { enc.copy_buffer_to_buffer(&self.fluxes, 0, &self.read, 0, self.words as u64 * 4) }
    }
}
