//! Drawing living figures (WO28): people and animals from
//! [`fv_draw::Figure`] poses.
//!
//! Each bone is one instance: the fragment shader (`figures.wgsl`) ray-casts
//! a round cone (or a ball) in the orthographic iso projection at the native
//! resolution, so a body lands on the same pixel grid as the cells. It
//! writes depth on the cells' key (x + y + z), continuous over the body, so
//! cells and bodies hide each other. It is lit with the light on the
//! surfaces around the figure, through the same exposure, tone curve and
//! light steps as the cells, shaded in a few flat steps, and outlined in a
//! second pass from a mask of which figure covers each pixel.
//!
//! Figures sent without joints are posed here with
//! [`fv_draw::standin::pose`]. View only: nothing flows back.

use bytemuck::{Pod, Zeroable};
use fv_core::view::{Block, View, AIR, FACE_Z, POROUS, SOLID};
use fv_draw::{Figure, Mark, Part, Plan};

/// One bone as the GPU sees it (see `figures.wgsl`, `Bone`).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable, Debug)]
pub(crate) struct Bone {
    a: [f32; 4],
    b: [f32; 4],
    /// Linear colour; w = flags.
    albedo: [f32; 4],
    /// Second colour (hair, shoes); w = the figure's number + 1.
    alt: [f32; 4],
    light: [f32; 4],
    /// Facing xy, then the figure's left xy.
    facing: [f32; 4],
    /// A mark's patch (with PATCH): share along the bone from, to, and how
    /// much the surface must face `patch_dir`; w = with SPOTS, their size
    /// in cells (else unused).
    patch: [f32; 4],
    patch_dir: [f32; 4],
    /// Toward the fire lighting it (xyz, unit), and how much of its light
    /// is the fire's (w, 0 … 1).
    fire: [f32; 4],
}

const EYES: u32 = 1;
const HAIR: u32 = 2;
const SHOES: u32 = 4;
const SIDE_EYE: u32 = 8;
const LOWER: u32 = 16;
const PATCH: u32 = 32;
const LOOK_PIXEL: u32 = 64;
const LOOK_NOLINE: u32 = 128;
const LOOK_MIN: u32 = 256;
const LOOK_BIG: u32 = 512;
const SPOTS: u32 = 1024;

/// How figures are drawn (WO30). Proportions are the caller's (joints and
/// [`crate::Renderer::set_figure_radii`]); this is only the drawing.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum FigureLook {
    /// Ray-cast round cones shaded in flat steps, a 1 px dark outline (the
    /// look before WO30).
    Current,
    /// B, a chunky sprite: art pixels of 2 × 2 screen pixels, three
    /// hue-shifted tones a colour, a dark outline one art pixel wide.
    Pixel,
    /// B2, the owner's pick (22 Dec) and the default: as B with no outline,
    /// set off from the ground by value and a lit edge.
    #[default]
    PixelBare,
    /// B3: B2 with two tones a colour, featureless heads (no eyes) and
    /// limbs and heads 15 % slimmer: fewer pixels a figure.
    PixelMin,
    /// B3+: B3 in art pixels of 3 × 3.
    PixelMinBig,
}

impl FigureLook {
    fn flags(self) -> u32 {
        match self {
            FigureLook::Current => 0,
            FigureLook::Pixel => LOOK_PIXEL,
            FigureLook::PixelBare => LOOK_PIXEL | LOOK_NOLINE,
            FigureLook::PixelMin => LOOK_PIXEL | LOOK_NOLINE | LOOK_MIN,
            FigureLook::PixelMinBig => LOOK_PIXEL | LOOK_NOLINE | LOOK_MIN | LOOK_BIG,
        }
    }
    /// How many native pixels across an art pixel is: as many centimetres of
    /// animal whatever a cell is, so a picture is as long as what it is of.
    pub(crate) fn art(self) -> f32 { match self { FigureLook::Current => 1.0, FigureLook::PixelMinBig => 3.0 * K, _ => 2.0 * K } }
    fn minimal(self) -> bool { matches!(self, FigureLook::PixelMin | FigureLook::PixelMinBig) }
}

/// Cells to 10 cm: 1, or 2 at 5 cm cells. Lengths of figures here, in
/// [`crate::held`] and in [`crate::small_looks`] are in 10 cm, times this for cells.
pub(crate) const K: f32 = 100.0 / fv_core::substance::CELL_MM as f32;

const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// A shadow multiplies what's drawn there (colour) and leaves alpha.
const SHADOW_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::Src, operation: wgpu::BlendOperation::Add },
    alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
};

/// The figure pipelines and their per-frame buffers.
pub(crate) struct Figures {
    pipe: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    outline_pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    outline_layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    /// For this native image (`forget_targets` drops them when it's made
    /// again): which figure covers each native pixel and its depth there
    /// (the mask), and the bind groups of the figures and their outlines.
    targets: Option<Targets>,
    instances: Option<(wgpu::Buffer, u64)>,
}

struct Targets {
    size: [u32; 2],
    mask: wgpu::TextureView,
    group: wgpu::BindGroup,
    outline_group: wgpu::BindGroup,
}

impl Figures {
    pub(crate) fn new(device: &wgpu::Device, globals: &wgpu::Buffer) -> Figures {
        // (The shader's own K, for this cell size.)
        let (code, k) = (concat!(include_str!("light.wgsl"), include_str!("figures.wgsl")), "const K: f32 = 1.0;");
        assert_eq!(code.matches(k).count(), 1, "figures.wgsl no longer says `{k}`");
        let code = code.replace(k, &format!("const K: f32 = {K:?};"));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("figures"), source: wgpu::ShaderSource::Wgsl(code.into()) });
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        // Binding 2: the blocks' surface depth (lib.rs `Native::surface`).
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("figures"), entries: &[uniform_entry, texture_entry(2)] });
        let outline_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("figure outlines"),
            entries: &[uniform_entry, texture_entry(1), texture_entry(2)],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let opl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&outline_layout)], immediate_size: 0 });
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4];
        let depth = Some(wgpu::DepthStencilState {
            format: super::DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("figures"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_bone"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Bone>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: depth.clone(),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_bone"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState { format: super::NATIVE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: MASK_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        // Shadows: multiplied into the colour, depth tested, nothing else written.
        let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("figure shadows"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_bone"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Bone>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: super::DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_shadow"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState { format: super::NATIVE_FORMAT, blend: Some(SHADOW_BLEND), write_mask: wgpu::ColorWrites::ALL }),
                    // The same blend on the mask, which `fs_shadow` multiplies
                    // by 1 (unchanged): WebGL2 can't blend targets differently
                    // (no INDEPENDENT_BLEND), and the page would fail to start.
                    Some(wgpu::ColorTargetState { format: MASK_FORMAT, blend: Some(SHADOW_BLEND), write_mask: wgpu::ColorWrites::ALL }),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        let outline_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("figure outlines"),
            layout: Some(&opl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: depth,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_outline"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: super::NATIVE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Figures { pipe, shadow_pipe, outline_pipe, layout, outline_layout, globals: globals.clone(), targets: None, instances: None }
    }

    /// Draw `bones` into the native colour and depth (after the blocks and
    /// tufts, before smoke): the first `shadows` are ground shadows, drawn
    /// first; then the bones and their outlines. `surface`: the depth of
    /// the block surface each pixel shows (lib.rs `Native::surface`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn encode(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, enc: &mut wgpu::CommandEncoder, size: [u32; 2], colour: &wgpu::TextureView, depth: &wgpu::TextureView, surface: &wgpu::TextureView, bones: &[Bone], shadows: usize) {
        if bones.is_empty() { return }
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            let view = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("figure mask"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MASK_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }).create_view(&Default::default());
            let outline_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("figure outlines"),
                layout: &self.outline_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(surface) },
                ],
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("figures"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(surface) },
                ],
            });
            self.targets = Some(Targets { size, mask: view, group, outline_group });
        }
        let bytes: &[u8] = bytemuck::cast_slice(bones);
        let need = bytes.len() as u64;
        if self.instances.as_ref().is_none_or(|(_, cap)| *cap < need) {
            let cap = need.next_power_of_two().max(256);
            self.instances = Some((device.create_buffer(&wgpu::BufferDescriptor { label: Some("bones"), size: cap, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }), cap));
        }
        let (buf, _) = self.instances.as_ref().unwrap();
        queue.write_buffer(buf, 0, bytes);
        let Targets { mask, group, outline_group, .. } = self.targets.as_ref().unwrap();
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("figures"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment { view: colour, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } }),
                    Some(wgpu::RenderPassColorAttachment { view: mask, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            if shadows > 0 {
                pass.set_pipeline(&self.shadow_pipe);
                pass.draw(0..6, 0..shadows as u32);
            }
            pass.set_pipeline(&self.pipe);
            pass.draw(0..6, shadows as u32..bones.len() as u32);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("figure outlines"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: colour, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, outline_group, &[]);
            pass.set_pipeline(&self.outline_pipe);
            pass.draw(0..3, 0..1);
        }
    }
}

impl Figures {
    /// The native image was made again: make the bind groups that read it
    /// again too.
    pub(crate) fn forget_targets(&mut self) { self.targets = None }
}

/// Joints this far out (cells) aren't drawn: well inside i32 for the cell
/// arithmetic below.
/// The longest thing a figure holds, in its own heights.
const HELD_MAX: f32 = 3.0;

pub(crate) const FAR: f32 = 1.0e8;

/// Joints this close above the lowest (20 cm, in cells) count as low
/// for `light_near`: a standing figure's feet only, but every hand, knee
/// and foot of one lying in a heap.
const LOW_BAND: f32 = 2.0 * K;

/// The light around a figure (W/m² per band): the mean light of the
/// surfaces at the top of the columns within 20 cm or so of where it
/// stands (floats, for a swimmer), or however far below a bird in flight (in
/// every look, `Current` too), if there are any; else the scene's mean. Each surface's light is taken smoothed
/// (`surface`, by cell index, as the cells are drawn), else the cell's own.
/// Where it stands is every joint within [`LOW_BAND`] of the lowest, each
/// column round them counted once: so one lying down, whose lowest joint
/// swaps from frame to frame among near-equal ones, takes steady light.
/// (The tests' way in: the renderer calls [`light_near_or`].)
#[cfg(test)]
fn light_near(view: &View, surface: &[(usize, [f32; 3])], f: &Figure, joints: &[[f32; 3]], mean: [f32; 3]) -> [f32; 3] { light_near_or(view, surface, f, joints, mean, &|_| None) }

/// `light_near`, with `under` for when no dense cell is found under the
/// feet: the light of the ground they stand on from elsewhere (the coarse
/// blocks', [`Ground`]), given the lowest joint's place; else `mean`.
fn light_near_or(view: &View, surface: &[(usize, [f32; 3])], f: &Figure, joints: &[[f32; 3]], mean: [f32; 3], under: &dyn Fn([f32; 3]) -> Option<[f32; 3]>) -> [f32; 3] {
    let (nx, ny, nz) = (view.nx as i32, view.ny as i32, view.nz as i32);
    // The lowest joints: the feet, or the body of a bird. A swimmer's legs
    // hang down in the water: from where it floats instead (a fish's
    // middle, a swimmer's at the surface).
    let low = joints.iter().fold(f32::MAX, |m, p| m.min(p[2]));
    let swims = f.hint == fv_draw::Hint::Swim || f.plan == Plan::Fish;
    let flies = in_flight(f);
    let cell = |p: &[f32; 3]| [p[0].floor() as i32 - view.at[0], p[1].floor() as i32 - view.at[1], p[2].floor() as i32 - view.at[2]];
    // The cells the low joints are in, each once, weighted by how low:
    // fully within 10 cm of the lowest, fading to nothing at LOW_BAND, so
    // a joint rising out of the band (a stride's lifted foot) leaves the
    // mean gradually, not all at once.
    let mut feet: Vec<([i32; 3], f32)> = Vec::new();
    let mut weigh = |list: &mut Vec<([i32; 3], f32)>, c: [i32; 3], w: f32| match list.iter_mut().find(|e| e.0 == c) {
        Some(e) => e.1 = e.1.max(w),
        None => list.push((c, w)),
    };
    if low == f32::MAX || swims { weigh(&mut feet, cell(&f.at), 1.0) } else {
        for p in joints {
            let w = ((low + LOW_BAND - p[2]) / (LOW_BAND - K)).clamp(0.0, 1.0);
            if w > 0.0 { weigh(&mut feet, cell(p), w) }
        }
    }
    // The columns round them, each once at its highest weight, scanned
    // from a little above the highest of them to a little below the lowest.
    let (zlo, zhi) = feet.iter().fold((i32::MAX, i32::MIN), |(a, b), (c, _)| (a.min(c[2]), b.max(c[2])));
    let mut columns: Vec<([i32; 2], f32)> = Vec::new();
    let (round, k) = (2 * K as i32, K as i32);
    for &(c, w) in &feet { for dy in -round..=round { for dx in -round..=round {
        let col = [c[0] + dx, c[1] + dy];
        match columns.iter_mut().find(|e| e.0 == col) { Some(e) => e.1 = e.1.max(w), None => columns.push((col, w)) }
    }}}
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for &([x, y], w) in &columns {
        if x < 0 || y < 0 || x >= nx || y >= ny { continue }
        // Down from a little above the feet to the first thing that isn't air.
        let top = (zhi + k).min(nz - 1);
        let at = |z: i32| ((z * ny + y) * nx + x) as usize;
        for z in (if flies { 0 } else { zlo - 4 * k }..=top).rev() {
            if z < 0 || z >= nz { continue }
            let cell = &view.cells[at(z)];
            if cell.kind != AIR {
                // Begun inside something (a block a body hangs beside, its
                // feet below the block's top; a wall beside one standing):
                // this is its unlit inside, not a surface the body is on,
                // so the column says nothing. (Not grass the feet stand in:
                // its tufts are lit where they are, as the feet are.)
                if z == top && zhi + k < nz && cell.kind != POROUS { break }
                let i = at(z);
                let light = surface.binary_search_by_key(&i, |p| p.0).map_or(cell.light, |k| surface[k].1);
                for k in 0..3 { sum[k] += light[k] * w }
                n += w;
                break;
            }
        }
    }
    if n > 0.0 { return sum.map(|v| v / n) }
    // (A swimmer from where it floats, as above.)
    if low == f32::MAX || swims { return under([f.at[0], f.at[1], f.at[2]]).unwrap_or(mean) }
    // No dense cell under it (the ground drawn as coarse blocks): the
    // blocks' tops under every low joint and round each, 10 cm out, each
    // column once at its highest weight, as above. Taken under the body's
    // middle alone, a deer took the light of one dark speck between tufts,
    // and went black from one step to the next (WO35's film, 1 Jan).
    let mut columns: Vec<([i32; 2], f32)> = Vec::new();
    for &(c, w) in &feet { for dy in [-k, 0, k] { for dx in [-k, 0, k] {
        let col = [c[0] + dx + view.at[0], c[1] + dy + view.at[1]];
        match columns.iter_mut().find(|e| e.0 == col) { Some(e) => e.1 = e.1.max(w), None => columns.push((col, w)) }
    }}}
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for &([x, y], w) in &columns {
        if let Some(l) = under([x as f32 + 0.5, y as f32 + 0.5, low]) { for b in 0..3 { sum[b] += l[b] * w } n += w }
    }
    if n > 0.0 { sum.map(|v| v / n) } else { under([f.at[0], f.at[1], low]).unwrap_or(mean) }
}

/// The tops of coarse blocks, as ground a figure stands on (a world drawn
/// all as blocks, as the game's is, has no dense cells under the figures):
/// for each group, the columns it covers and its blocks' tops, each with its
/// own light or its light as shares of the sky (lit each frame).
#[derive(Clone, Debug, Default)]
pub(crate) struct Ground { lo: [i32; 2], hi: [i32; 2], tops: Vec<([i32; 3], u8, Lit)> }

#[derive(Clone, Copy, Debug)]
pub(crate) enum Lit { Own([f32; 3]), Shares(fv_draw::far_light::Shares) }

impl Ground {
    pub(crate) fn new(blocks: &[Block], far: &[fv_draw::far_light::Shares]) -> Ground {
        let mut g = Ground { lo: [i32::MAX; 2], hi: [i32::MIN; 2], tops: Vec::new() };
        // (Only blocks with an open top: one with another on it is no
        // ground to stand on.)
        for (i, b) in blocks.iter().enumerate() {
            if b.cell.kind == AIR || b.faces & FACE_Z == 0 { continue }
            for k in 0..2 { g.lo[k] = g.lo[k].min(b.at[k]); g.hi[k] = g.hi[k].max(b.at[k] + b.size as i32) }
            g.tops.push((b.at, b.size, far.get(i).map_or(Lit::Own(b.cell.light), |s| Lit::Shares(*s))));
        }
        g
    }

    /// The highest top among `grounds` in the column of `p` (world cells)
    /// whose block starts at or below `p` (feet on it, or sunk into a
    /// coarse block whose top stands above the fine ground they're on),
    /// and its light (`far` lights the shares).
    pub(crate) fn under<'a>(grounds: impl Iterator<Item = &'a Ground>, p: [f32; 3], far: &fv_draw::far_light::FarLight) -> Option<[f32; 3]> {
        let (x, y, z) = (p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32);
        let mut best: Option<(i32, Lit)> = None;
        for g in grounds {
            if x < g.lo[0] || y < g.lo[1] || x >= g.hi[0] || y >= g.hi[1] { continue }
            for &(at, size, lit) in &g.tops {
                let s = size as i32;
                let top = at[2] + s;
                if x < at[0] || y < at[1] || x >= at[0] + s || y >= at[1] + s || at[2] > z { continue }
                if best.is_none_or(|b| top > b.0) { best = Some((top, lit)) }
            }
        }
        best.map(|(_, lit)| match lit { Lit::Own(l) => l, Lit::Shares(s) => far.lit_q(&s) })
    }
}

/// How much light a cell of leaves or grass overhead lets by, for
/// [`sky_open`].
const TUFT_PASS: f32 = 0.6;

/// Coarse blocks as cover overhead, for [`sky_open`]: where each is, how
/// wide, and whether light passes partly through it; and the box they fill.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cover { blocks: Vec<([i32; 3], u8, bool)>, lo: [i32; 3], hi: [i32; 3] }

impl Cover {
    pub(crate) fn new<'a>(blocks: impl Iterator<Item = &'a Block>) -> Cover {
        let mut c = Cover { blocks: Vec::new(), lo: [i32::MAX; 3], hi: [i32::MIN; 3] };
        for b in blocks.filter(|b| b.cell.kind != AIR) {
            for k in 0..3 { c.lo[k] = c.lo[k].min(b.at[k]); c.hi[k] = c.hi[k].max(b.at[k] + b.size as i32) }
            c.blocks.push((b.at, b.size, b.cell.kind == POROUS));
        }
        c
    }

    /// The box its blocks fill, lowest and highest corners (world cells),
    /// or none for no blocks.
    pub(crate) fn bounds(&self) -> Option<([i32; 3], [i32; 3])> { (!self.blocks.is_empty()).then_some((self.lo, self.hi)) }

    /// The blocks of `covers` that reach into the columns `lo` … `hi`
    /// (world cells, x and y): one list a frame for the figures in view,
    /// so each figure doesn't walk the whole valley's blocks.
    pub(crate) fn within<'a>(covers: impl Iterator<Item = &'a Cover>, lo: [i32; 2], hi: [i32; 2]) -> Cover {
        let mut c = Cover { blocks: Vec::new(), lo: [i32::MAX; 3], hi: [i32::MIN; 3] };
        for cv in covers {
            if (0..2).any(|k| cv.lo[k] > hi[k] || cv.hi[k] < lo[k]) { continue }
            for &(at, size, porous) in &cv.blocks {
                let s = size as i32;
                if (0..2).any(|k| at[k] > hi[k] || at[k] + s < lo[k]) { continue }
                for k in 0..3 { c.lo[k] = c.lo[k].min(at[k]); c.hi[k] = c.hi[k].max(at[k] + s) }
                c.blocks.push((at, size, porous));
            }
        }
        c
    }

    /// Darken `pass` (the 3 × 3 columns round `c`, world cells) by what
    /// lies over height `c[2]`: nothing passes a solid block wholly above
    /// it (one it reaches into is the ground beside it), and each cell of
    /// leaves above it passes [`TUFT_PASS`].
    fn shade(&self, c: [i32; 3], pass: &mut [f32; 9]) {
        if self.hi[2] <= c[2] || (0..2).any(|k| self.lo[k] > c[k] + 1 || self.hi[k] < c[k]) { return }
        for &(at, size, porous) in &self.blocks {
            let s = size as i32;
            let over = at[2] + s - c[2].max(at[2]);
            if over <= 0 || !porous && at[2] < c[2] || at[0] > c[0] + 1 || at[0] + s < c[0] || at[1] > c[1] + 1 || at[1] + s < c[1] { continue }
            for (i, p) in pass.iter_mut().enumerate() {
                let (x, y) = (c[0] - 1 + i as i32 % 3, c[1] - 1 + i as i32 / 3);
                if (at[0]..at[0] + s).contains(&x) && (at[1]..at[1] + s).contains(&y) { *p *= if porous { TUFT_PASS.powi(over) } else { 0.0 } }
            }
        }
    }
}

/// The most glowing columns that light one figure (`fire_toward`).
const FIRE_LIGHTS: usize = 16;

/// Firelight (WO28): by night, the glowing columns (`fires`, the nearest
/// `FIRE_LIGHTS`) within `super::FIRE_REACH` of a figure light the side
/// of it facing them. How much light reaches the
/// figure is the ground's round it (`light`, the sim's); the fire's share
/// of it is its warm part (as light.wgsl's `T_FIRE` counts it), taken in
/// the colour the fire itself glows (its packets are one band each, so the
/// few on the ground nearby give a noisy colour; the glow's split is the
/// same physics, averaged, as `glow_split` takes it). Gives the way to the
/// fire (xyz, weighted by glow over distance squared) and that share (w),
/// and the light with its fire part so coloured. By day, or far from a
/// fire, nothing changes. A fire the figure can't see (`fire_seen`: a
/// wall or a roof between them) lights no side of it, and the fire's share
/// shrinks by the part of its light so hidden.
fn fire_toward(view: &View, fires: &[([f32; 3], [f32; 3])], joints: &[[f32; 3]], light: [f32; 3]) -> ([f32; 4], [f32; 3]) {
    if fires.is_empty() || joints.is_empty() { return ([0.0; 4], light) }
    let sum: f32 = light.iter().sum();
    if sum <= 0.0 { return ([0.0; 4], light) }
    let share = (((light[0] - light[2]) / sum + 0.02) / 0.3).clamp(0.0, 1.0);
    if share <= 0.0 { return ([0.0; 4], light) }
    let n = joints.len() as f32;
    let mid: [f32; 3] = std::array::from_fn(|k| joints.iter().map(|p| p[k]).sum::<f32>() / n);
    let reach = super::FIRE_REACH as f32;
    // The nearest `FIRE_LIGHTS` glowing columns within reach (a forest fire
    // has thousands; the nearest light a figure's side), up and down as
    // well: a fire far below, down a cliff, would be past what `fire_seen`
    // walks, and so seen through the rock.
    let mut near: Vec<([f32; 3], f32, &[f32; 3])> = fires.iter().filter_map(|(p, glow)| {
        let v: [f32; 3] = std::array::from_fn(|k| p[k] - mid[k]);
        v.iter().all(|d| d.abs() <= reach).then(|| (v, (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).max(1.0), glow))
    }).collect();
    if near.len() > FIRE_LIGHTS { near.select_nth_unstable_by(FIRE_LIGHTS, |a, b| a.1.total_cmp(&b.1)); near.truncate(FIRE_LIGHTS) }
    // Seen from the chest: halfway from the joints' middle to the highest.
    let top = joints.iter().fold(mid[2], |m, p| m.max(p[2]));
    let chest = [mid[0], mid[1], 0.5 * (mid[2] + top)];
    let (mut d, mut colour, mut all, mut seen) = ([0.0f32; 3], [0.0f32; 3], 0.0f32, 0.0f32);
    for (v, r2, glow) in near {
        let w: f32 = glow.iter().sum::<f32>() / r2;
        all += w;
        let s = fire_seen(view, [mid[0] + v[0], mid[1] + v[1], mid[2] + v[2]], chest);
        if s <= 0.0 { continue }
        seen += w * s;
        for k in 0..3 { d[k] += s * w * v[k] / r2.sqrt(); colour[k] += s * glow[k] / r2 }
    }
    let (l, c) = ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(), colour.iter().sum::<f32>());
    if !(l > 0.0 && c > 0.0 && all > 0.0) { return ([0.0; 4], light) }
    let share = share * (seen / all).min(1.0);
    let light = std::array::from_fn(|k| light[k] * (1.0 - share) + sum * share * colour[k] / c);
    ([d[0] / l, d[1] / l, d[2] / l, share], light)
}

/// How much of a fire (its glowing column's light at `from`, world cells)
/// a figure's chest (`to`) sees, 0 … 1: rays from the glow and from 0.4
/// and 0.8 m above it (the flames), each walked cell by cell through the
/// view (a DDA) and stopped by a solid cell. What is within
/// `super::FIRE_NEAR_CLEAR` of the fire (its own logs and hearth stones,
/// lower than the flames 0.4 m up: a wall as close does hide it),
/// a glowing cell, the chest's own cell and anything outside the view
/// don't block, nor do leaves and grass. Each ray is walked on its own: an
/// eave can hide the flames' top while the glow below it is seen.
fn fire_seen(view: &View, from: [f32; 3], to: [f32; 3]) -> f32 {
    let at = view.at.map(|v| v as f32);
    let to = [to[0] - at[0], to[1] - at[1], to[2] - at[2]];
    let mut seen = 0.0;
    for up in [8.0, 4.0, 0.0] {
        let from = [from[0] - at[0], from[1] - at[1], from[2] - at[2] + up];
        if clear_line(view, from, to, super::FIRE_NEAR_CLEAR, from[2] - up + 4.0) { seen += 1.0 / 3.0 }
    }
    seen
}

/// Whether nothing solid lies on the straight line `from` → `to` (view
/// cells), the cells it crosses walked in order (Amanatides–Woo), the
/// first `skip` cells' length of it (but for a cell of something reaching
/// as high as `low`: solid there in its column) and the last cell not
/// counted. Bounded
/// by the cells crossed (at most the three spans' sum); a line longer than
/// 4 × `FIRE_REACH` (past any fire `fire_toward` uses, within that reach
/// on each axis) is taken as clear, unwalked.
fn clear_line(view: &View, from: [f32; 3], to: [f32; 3], skip: f32, low: f32) -> bool {
    let n = [view.nx as i32, view.ny as i32, view.nz as i32];
    let dir: [f32; 3] = std::array::from_fn(|k| to[k] - from[k]);
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if !(len.is_finite() && len > 0.0) || len > 4.0 * super::FIRE_REACH as f32 { return true }
    let mut c: [i32; 3] = std::array::from_fn(|k| from[k].floor() as i32);
    let end: [i32; 3] = std::array::from_fn(|k| to[k].floor() as i32);
    let step: [i32; 3] = std::array::from_fn(|k| if dir[k] > 0.0 { 1 } else { -1 });
    // Along the line (0 … 1): where it next crosses a cell wall on each
    // axis, and how far apart those crossings are.
    let delta: [f32; 3] = std::array::from_fn(|k| if dir[k] != 0.0 { (1.0 / dir[k]).abs() } else { f32::INFINITY });
    let mut next: [f32; 3] = std::array::from_fn(|k| {
        if dir[k] == 0.0 { return f32::INFINITY }
        let wall = if dir[k] > 0.0 { c[k] as f32 + 1.0 } else { c[k] as f32 };
        (wall - from[k]) / dir[k]
    });
    let near = skip / len;
    let cells = (0..3).map(|k| (end[k] - c[k]).abs()).sum::<i32>();
    for _ in 0..cells {
        // Into the next cell.
        let k = if next[0] <= next[1] && next[0] <= next[2] { 0 } else if next[1] <= next[2] { 1 } else { 2 };
        let t = next[k];
        c[k] += step[k];
        next[k] += delta[k];
        if c == end || t > 1.0 { break }
        if (0..3).any(|k| c[k] < 0 || c[k] >= n[k]) { continue }
        let blocks = |z: i32| { let cell = &view.cells[((z * n[1] + c[1]) * n[0] + c[0]) as usize]; cell.kind == SOLID && cell.glow.iter().sum::<f32>() <= super::SELF_LIT_W };
        if t < near && !(low >= 0.0 && (low as i32) < n[2] && blocks(low as i32)) { continue }
        if blocks(c[2]) { return false }
    }
    true
}

/// How much of the sky a figure sees, 0 … 1: the share of the 3 × 3
/// columns over it, from its highest joint up, with nothing solid in them
/// (each cell of leaves or grass passing 60 %), times its own column's:
/// the view's cells and the coarse blocks round them (`cover`). Where
/// neither holds anything is open sky.
fn sky_open(view: &View, cover: &[&Cover], joints: &[[f32; 3]], at: [f32; 3]) -> f32 {
    let (nx, ny, nz) = (view.nx as i32, view.ny as i32, view.nz as i32);
    let top = joints.iter().fold(at[2], |m, p| m.max(p[2]));
    let w = [at[0].floor() as i32, at[1].floor() as i32, top.floor() as i32 + 1];
    let c: [i32; 3] = std::array::from_fn(|k| w[k] - view.at[k]);
    let mut pass = [1.0f32; 9];
    for (i, p) in pass.iter_mut().enumerate() {
        let (x, y) = (c[0] - 1 + i as i32 % 3, c[1] - 1 + i as i32 / 3);
        if x < 0 || y < 0 || x >= nx || y >= ny { continue }
        for z in c[2].max(0)..nz {
            let kind = view.cells[((z * ny + y) * nx + x) as usize].kind;
            if kind == POROUS { *p *= TUFT_PASS } else if kind != AIR { *p = 0.0 }
            if *p < 0.01 { *p = 0.0; break }
        }
    }
    for b in cover { b.shade(w, &mut pass) }
    // The figure's own column counts in full: one under a doorway's lintel
    // or an eave sees none of the open sky its neighbours do. (Under porous
    // cover the centre counts twice, so the glow fades faster under trees.)
    pass[4] * pass.iter().sum::<f32>() / 9.0
}

/// How strongly a low sun's sky lights the figures' backs in the no-outline
/// looks, 0 … 1, from the sun's height (degrees): from the end of civil
/// twilight (−6°), full from −2° to 10°, gone by 25°. None by day or at
/// night (night readability is the night exposure's job).
pub(crate) fn dusk_glow(elev: f32) -> f32 {
    let s = |a: f32, b: f32, x: f32| { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    s(-6.0, -2.0, elev) * (1.0 - s(10.0, 25.0, elev))
}

/// How far down the ground below something in the air is looked for (20 m,
/// in cells).
pub(crate) const FAR_BELOW: i32 = 200 * K as i32;

/// How far above the ground (cells) a figure counts as in the air, its
/// shadow then on the ground below it.
pub(crate) const AIRBORNE_CELLS: f32 = 1.5 * K;
/// How high a small bird flies (cells) when its shadow is as faint as it gets.
const BIRD_SHADOW_GONE: f32 = 40.0 * K;

/// The top of the first thing below `p` that isn't air (z, world cells),
/// within `depth` cells, if the view holds it.
pub(crate) fn ground_below(view: &View, p: [f32; 3], depth: i32) -> Option<f32> {
    let (nx, ny, nz) = (view.nx as i32, view.ny as i32, view.nz as i32);
    let (x, y) = (p[0].floor() as i32 - view.at[0], p[1].floor() as i32 - view.at[1]);
    if x < 0 || y < 0 || x >= nx || y >= ny { return None }
    let top = (p[2].floor() as i32 - view.at[2]).min(nz - 1);
    (top - depth..=top).rev().filter(|&z| z >= 0).find(|&z| view.cells[((z * ny + y) * nx + x) as usize].kind != AIR).map(|z| (z + 1 + view.at[2]) as f32)
}

/// Whether anything but air, standing above `ground`, is close enough in
/// front of a small bird's part at `p` (toward the camera, over its width
/// and height) to hide some of it.
fn screened(view: &View, p: [f32; 3], ground: f32) -> bool {
    let solid = |q: [f32; 3]| {
        if q[2] < ground { return false }
        let c: [i32; 3] = std::array::from_fn(|k| q[k].floor() as i32 - view.at[k]);
        let n = [view.nx as i32, view.ny as i32, view.nz as i32];
        (0..3).all(|k| c[k] >= 0 && c[k] < n[k]) && view.cells[((c[2] * n[1] + c[1]) * n[0] + c[0]) as usize].kind != AIR
    };
    (0..9).map(|i| [1.5 * (i % 3 - 1) as f32, (i / 3 - 1) as f32]).any(|[across, up]| {
        // (Half a cell at a time, as far as a part of it is ever drawn
        // forward and a cell more: the view leaves out a cell behind others.)
        (1..=(2.0 * (OFF_THE_GROUND + CAP_FORWARD)).ceil() as i32 + 2).any(|n| {
            let t = 0.5 * n as f32;
            solid([p[0] + across * K + t, p[1] - across * K + t, p[2] + up * K + t])
        })
    })
}

/// A fawn's spots: how wide each is, cells for every pixel an art pixel is
/// wide (no finer than the art pixels can show).
const SPOT_CELLS: f32 = 0.45;

/// Whether a bird is on the wing.
fn in_flight(f: &Figure) -> bool {
    use fv_draw::Hint;
    f.plan == Plan::Bird && matches!(f.hint, Hint::Fly | Hint::Glide | Hint::Bound | Hint::Flee)
}

/// Which way a patch faces, as seen from the body.
#[derive(Copy, Clone)]
enum Toward { Any, Up, Down, Fwd, Back, FwdDown }

/// Where a [`Mark`] goes on a plan: (bone index into [`Plan::bones`],
/// share along the bone from, to, facing which way, at least how much).
fn mark_patches(plan: Plan, mark: Mark) -> &'static [(usize, f32, f32, Toward, f32)] {
    use Toward::*;
    match plan {
        Plan::Quadruped => match mark {
            Mark::Head => &[(3, 0.5, 1.0, Any, 0.0), (4, 0.0, 1.0, Any, 0.0)],
            Mark::Face => &[(4, 0.35, 1.0, Any, 0.0)],
            Mark::Throat => &[(2, 0.3, 1.0, Down, 0.15), (3, 0.0, 0.6, Down, 0.15)],
            Mark::Breast => &[(1, 0.6, 1.0, FwdDown, 0.1), (2, 0.0, 0.5, FwdDown, 0.1)],
            Mark::Belly => &[(0, 0.0, 1.0, Down, 0.35), (1, 0.0, 1.0, Down, 0.35)],
            Mark::Back => &[(0, 0.0, 1.0, Up, 0.4), (1, 0.0, 1.0, Up, 0.4)],
            Mark::Rump => &[(0, -1.0, 0.2, Back, 0.25), (5, 0.0, 1.0, Any, 0.0)],
            // (To past the end: the tail's round tip too.)
            Mark::TailTip => &[(6, 0.4, 9.0, Any, 0.0)],
            Mark::Legs => &[(7, 0.3, 1.0, Any, 0.0), (8, 0.0, 1.0, Any, 0.0), (10, 0.3, 1.0, Any, 0.0), (11, 0.0, 1.0, Any, 0.0), (13, 0.3, 1.0, Any, 0.0), (14, 0.0, 1.0, Any, 0.0), (16, 0.3, 1.0, Any, 0.0), (17, 0.0, 1.0, Any, 0.0)],
            Mark::Wings | Mark::EarTips => &[],
            // The trunk's two bones, each from the middle out (see SPOTS).
            Mark::Spots => &[(0, -1.0, 2.0, Up, -0.2), (1, -1.0, 2.0, Up, -0.2)],
        },
        Plan::Bird => match mark {
            Mark::Head => &[(2, 0.4, 1.0, Any, 0.0)],
            Mark::Face => &[(2, 0.5, 1.0, Fwd, 0.2)],
            Mark::Throat => &[(1, 0.0, 1.0, Down, 0.2), (2, 0.0, 0.6, Down, 0.3)],
            Mark::Breast => &[(0, 0.0, 1.0, FwdDown, 0.05), (1, 0.0, 0.6, FwdDown, 0.0)],
            Mark::Belly => &[(0, 0.0, 1.0, Down, 0.4)],
            Mark::Back => &[(0, 0.0, 1.0, Up, 0.35), (4, 0.0, 0.5, Up, 0.2)],
            Mark::Rump => &[(4, 0.0, 0.35, Up, 0.0)],
            Mark::TailTip => &[(4, 0.6, 1.0, Any, 0.0)],
            Mark::Legs => &[(9, 0.5, 1.0, Any, 0.0), (10, 0.0, 1.0, Any, 0.0), (11, 0.5, 1.0, Any, 0.0), (12, 0.0, 1.0, Any, 0.0)],
            Mark::Wings => &[(5, 0.0, 1.0, Any, 0.0), (6, 0.0, 1.0, Any, 0.0), (7, 0.0, 1.0, Any, 0.0), (8, 0.0, 1.0, Any, 0.0)],
            Mark::Spots | Mark::EarTips => &[],
        },
        Plan::Biped => match mark {
            Mark::Head => &[(2, 0.0, 1.0, Any, 0.0)],
            Mark::Face => &[(2, 0.0, 1.0, Fwd, 0.3)],
            Mark::Breast | Mark::Belly => &[(0, 0.0, 1.0, Fwd, 0.2)],
            Mark::Back => &[(0, 0.0, 1.0, Back, 0.2)],
            Mark::Legs => &[(7, 0.0, 1.0, Any, 0.0), (8, 0.0, 1.0, Any, 0.0), (9, 0.0, 1.0, Any, 0.0), (10, 0.0, 1.0, Any, 0.0)],
            _ => &[],
        },
        Plan::Fish => match mark {
            Mark::Head => &[(0, 0.0, 0.6, Any, 0.0)],
            Mark::Back => &[(0, 0.0, 1.0, Up, 0.3), (1, 0.0, 1.0, Up, 0.3), (2, 0.0, 1.0, Up, 0.3), (3, 0.0, 1.0, Up, 0.3)],
            Mark::Belly => &[(0, 0.0, 1.0, Down, 0.3), (1, 0.0, 1.0, Down, 0.3), (2, 0.0, 1.0, Down, 0.3), (3, 0.0, 1.0, Down, 0.3)],
            Mark::TailTip => &[(4, 0.3, 1.0, Any, 0.0)],
            _ => &[],
        },
    }
}

/// Bones that the girth widens (the body's own).
fn trunk(plan: Plan, i: usize) -> bool {
    match plan { Plan::Biped => i <= 1, Plan::Quadruped => i <= 2, Plan::Bird => i == 0 || i == 1 || i == 4, Plan::Fish => i <= 3 }
}

/// The thinnest an animal's trunk is drawn in the art-pixel looks (its
/// radius, cells): about one art pixel deep.
const MIN_TRUNK: f32 = 0.42 * K;

/// The same for a four-legged animal's legs.
const MIN_LEG: f32 = 0.41 * K;
/// The same for legs in dark stockings: no thicker than it takes, or they
/// run together ([`FAR_LEG`]).
const MIN_STOCKING: f32 = 0.36 * K;
/// The same for a four-legged animal's neck and head, and a brush.
const MIN_NECK: f32 = 0.41 * K;
/// How dark the fur is on the farther legs of an animal in dark stockings.
const FAR_LEG: f32 = 0.5;
/// The same for a hare's ears.
const MIN_EAR: f32 = 0.36 * K;
/// The same for a small bird's head: enough to always fill one art pixel.
const MIN_HEAD: f32 = 0.5 * K;
/// The same for a small bird's wings.
const MIN_WING: f32 = 0.34 * K;
/// A wing that never falls between two rows of art pixels, held out level.
const LEVEL_WING: f32 = 0.42 * K;
/// How far toward the camera (cells each way) a small bird low over the ground
/// is drawn, where it looks the same, so the ground doesn't cut a wing that
/// dips to it: all of it up to `LOW` cells up, none from `HIGH`.
/// (And as much more as the lowest screen row of an art pixel is nearer us on
/// the ground than at 10 cm cells, where it is two rows: the whole of it is
/// drawn at its middle's depth.)
const OFF_THE_GROUND: f32 = 2.0 * K + (K - 1.0) / 3.0;
const LOW: f32 = 2.0 * K;
const HIGH: f32 = 6.0 * K;
/// And its cap in front of the rest, or a raised wing hides it.
const CAP_FORWARD: f32 = 2.0 * K;
/// A bird shorter than this (cells, as drawn) has parts thinner than an art
/// pixel: every songbird. (A crow is 4.7 cells long.)
const SMALL_BIRD: f32 = 4.0 * K;

/// The radius of each dot of a [`perched`] bird, as a share of an art pixel's
/// width: covers its own art pixel's middle and no other's.
const PERCHED_DOT: f32 = 0.25;

/// One art pixel of a figure drawn as a picture (see [`crate::held`]): columns right of its `at` on the
/// screen, rows up from its feet (0 the lowest; below, nearer us), and its colour.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct FigureDot { pub col: i32, pub row: i32, pub rgb: [u8; 3] }

/// Where such a figure's dots stand (see [`perched`] for the grid).
pub(crate) fn dots_at(at: [f32; 3], art: f32, dots: &[FigureDot]) -> impl Iterator<Item = ([f32; 3], [u8; 3])> + '_ {
    let grid = move |v: f32| ((v + 2.0) / art - 0.5).round() * art + 0.5 * art - 2.0;
    let (sx, sy) = (grid(2.0 * (at[0] - at[1])), grid(at[0] + at[1] - 2.0 * at[2] - 0.5 * art));
    dots.iter().map(move |d| {
        let (wx, wy) = (sx + d.col as f32 * art, sy - d.row as f32 * art);
        let ex = (wx - 2.0 * (at[0] - at[1])) * 0.25;
        // Upright at the feet: its height from the row, then onto the pixel.
        let z = (at[0] + at[1] - wy) * 0.5;
        // (Below the feet, along the ground toward us: a leg of one lying dead.)
        let near = (at[2] + 0.5 * PERCHED_DOT * art - z).max(0.0) * if d.row < 0 { 1.0 } else { 0.0 };
        ([at[0] + ex + near, at[1] - ex + near, z + near], d.rgb)
    })
}

/// `p` moved across the view onto its art pixel's middle, and toward the
/// camera, on the same pixel, to stand just proud of a part so thick.
fn on_grid(p: [f32; 3], art: f32, thick: f32) -> [f32; 3] {
    let grid = |v: f32| ((v + 2.0) / art - 0.5).round() * art + 0.5 * art - 2.0;
    let (x, y) = (2.0 * (p[0] - p[1]), p[0] + p[1] - 2.0 * p[2]);
    let (dx, dy) = ((grid(x) - x) * 0.25, (grid(y) - y) * 0.5);
    let out = (thick + 0.1 - PERCHED_DOT * art).max(0.0) / 3f32.sqrt();
    [p[0] + dx + out, p[1] - dx + out, p[2] - dy + out]
}

/// How far a fawn's spots stand off its trunk (cells): the least that keeps
/// its own legs from hiding them.
const PROUD: f32 = 0.45 * K;

/// Where a small held fawn's spots are: an art pixel each, none touching
/// another, along its trunk (so thick) in two rows, on the grid and just
/// proud of its near side, so that what stands in front of it hides them.
fn spots(joints: &[[f32; 3]], thick: f32, art: f32) -> Vec<[f32; 3]> {
    use fv_draw::quadruped as Q;
    let on = |p: [f32; 3]| [2.0 * (p[0] - p[1]), p[0] + p[1] - 2.0 * p[2]];
    let (a, b) = (joints[Q::HIPS], joints[Q::SHOULDERS]);
    let grid = |v: f32| ((v + 2.0) / art - 0.5).round() * art + 0.5 * art - 2.0;
    let (from, to) = (grid(on(a)[0]), grid(on(b)[0]));
    let way = if to < from { -1.0 } else { 1.0 };
    let wide = ((to - from).abs() / art).round() as i32;
    // Along the camera's ray (1, 1, 1), out of the trunk: further the more
    // end-on it is, and as far again as its near thigh and shoulder stand
    // proud. (Each ball's own radius is part of that.)
    let d: [f32; 3] = std::array::from_fn(|n| b[n] - a[n]);
    let len = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
    let cos = (d[0] + d[1] + d[2]) / (len * 3f32.sqrt());
    let mut out = Vec::new();
    for (row, up) in crate::small_looks::SPOT_ROWS.into_iter().enumerate() {
        // The round trunk is less thick a row up from its middle line (a
        // native pixel up is 1/√6 of a cell across the view).
        let over = up * art / 6f32.sqrt();
        let here = (thick * thick - over * over).max(0.0).sqrt();
        let out_by = (here / (1.0 - cos * cos).sqrt().max(0.5) + PROUD - PERCHED_DOT * art).max(0.0) / 3f32.sqrt();
        // (One past the shoulder is its chest still: a newborn has no room for two else.)
        for col in 0..=wide + 1 {
        if (col + crate::small_looks::SPOT_SET_OVER * row as i32).rem_euclid(crate::small_looks::SPOT_EVERY) != 0 { continue }
        let k = if wide > 0 { (col as f32 / wide as f32).clamp(0.0, 1.0) } else { 0.5 };
        // (By way of its middle: the back arches as it bounds.)
        let (p, q, u) = if k < 0.5 { (a, joints[Q::MID], 2.0 * k) } else { (joints[Q::MID], b, 2.0 * k - 1.0) };
        let p: [f32; 3] = std::array::from_fn(|n| p[n] + (q[n] - p[n]) * u);
        let (x, y) = (from + way * col as f32 * art, grid(on(p)[1]) - up * art);
        // To that pixel across the view, then toward the camera, which
        // leaves it on the same one.
        let (dx, dy) = ((x - on(p)[0]) * 0.25, (y - on(p)[1]) * 0.5);
        out.push([p[0] + dx + out_by, p[1] - dx + out_by, p[2] - dy + out_by]);
        }
    }
    out
}

/// Whether a bird's wings are held out from its body (taking off, landing).
fn wings_open(joints: &[[f32; 3]], fl: [f32; 2], size: f32) -> bool {
    use fv_draw::bird::{BODY, L_WING, R_WING};
    [L_WING[2], R_WING[2]].iter().any(|&t| {
        let d: [f32; 3] = std::array::from_fn(|k| joints[t][k] - joints[BODY][k]);
        (d[1] * fl[0] - d[0] * fl[1]).abs() > 0.25 * size || d[2] > 0.3 * size
    })
}

/// A songbird in the air as a sprite, but for its wings: level, set on the
/// grid, a picture for every few degrees ([`ALOFT`]), each a few art pixels
/// from the next, so that it turns smoothly. Its wings are drawn from its
/// joints.
fn aloft(joints: &[[f32; 3]], fl: [f32; 2], art: f32, forward: f32, cap_forward: f32, mark: &dyn Fn(Mark) -> Option<[f32; 3]>, feather: [f32; 3]) -> Vec<([f32; 3], [f32; 3])> {
    let body = joints[fv_draw::bird::BODY];
    let cap = mark(Mark::Head).unwrap_or(feather);
    let cheek = mark(Mark::Face).unwrap_or(cap);
    let breast = mark(Mark::Breast).or(mark(Mark::Belly)).unwrap_or(feather);
    let back = mark(Mark::Back).unwrap_or(feather);
    let tail = mark(Mark::Wings).unwrap_or(back);
    let stripe = mark(Mark::Throat).unwrap_or(breast);
    let grid = |v: f32| ((v + 2.0) / art - 0.5).round() * art + 0.5 * art - 2.0;
    let on = [2.0 * (body[0] - body[1]), body[0] + body[1] - 2.0 * body[2]];
    let (sx, sy) = (grid(on[0]), grid(on[1] + 0.5 * art));
    let way = (fl[0] - fl[1]).atan2(fl[0] + fl[1]).to_degrees();
    let picture = ALOFT.iter().find(|p| way.abs() <= p.0).unwrap_or(&ALOFT[ALOFT.len() - 1]).1;
    picture.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().filter(|(_, l)| **l != b'.').map(move |(c, &letter)| {
        let col = (c as f32 - 2.0) * if way > 0.0 { -1.0 } else { 1.0 };
        let (ax, ay) = ((sx + col * art - on[0]) * 0.25, (sy + (r as f32 - 2.0) * art - on[1]) * 0.5);
        // Proud of the roots of its wings; its head in front of a raised one
        // too: it is what tells it.
        let near = 0.5 * K + forward + if matches!(letter, b'H' | b'W') { cap_forward } else { 0.0 };
        let c = match letter { b'H' => cap, b'W' => cheek, b'S' => stripe, b'Y' => breast, b'T' => tail, _ => back };
        ([body[0] + ax + near, body[1] - ax + near, body[2] - ay + near], c)
    })).collect()
}

/// A songbird in the air, going left, by how many degrees round from
/// straight at us it goes. Letters: `H` cap, `W` cheek, `S` the stripe down
/// its breast, `Y` breast, `G` back, `T` tail.
const ALOFT: &[Turn] = &[
    (8.0, &[b".HHH.", b".WSW.", b".YYY."]), (16.0, &[b".HHG.", b".WSW.", b".YYY."]), (24.0, &[b".HHG.", b".WWG.", b".YYY."]), (32.0, &[b".HHGT", b".WWG.", b".YYY."]),
    (40.0, &[b".HHGT", b".WWY.", b".YY.."]), (48.0, &[b".HHGT", b".WYY.", b".Y..."]), (56.0, &[b".HHGT", b".WYY.", b"....."]), (64.0, &[b".....", b".HHGT", b".WYY."]),
    (110.0, &[b".....", b"HHGGT", b".WYY."]), (121.0, &[b"H....", b".HGGT", b".WYY."]), (131.0, &[b".H...", b".HGGT", b".WYY."]), (140.0, &[b".H...", b".HGG.", b".WYYT"]),
    (148.0, &[b".H...", b".GGG.", b"..YYT"]), (155.0, &[b".H...", b".GGG.", b"..YT."]), (163.0, &[b"..H..", b".GGG.", b"..YT."]), (180.0, &[b"..H..", b".GGG.", b"..T.."])];

/// A songbird on its feet as a sprite of some three by three art pixels,
/// a ball to each: upright, cap over cheek over breast, the wing and a
/// short tail behind, a dark stripe down the front where there is a dark
/// throat. The dots stand round the bird as its parts do, so the nearest
/// shows from each side; which column each takes is rounded, and the whole
/// is set on the art pixels' grid, so it looks the same wherever it stands.
fn perched(joints: &[[f32; 3]], fl: [f32; 2], size: f32, art: f32, cap_forward: f32, mark: &dyn Fn(Mark) -> Option<[f32; 3]>, feather: [f32; 3]) -> Vec<([f32; 3], [f32; 3])> {
    use fv_draw::bird::{BEAK, BODY, HEAD, L_LEG, R_LEG};
    let (body, head) = (joints[BODY], joints[HEAD]);
    let foot = joints[L_LEG[1]][2].min(joints[R_LEG[1]][2]);
    let cap = mark(Mark::Head).unwrap_or(feather);
    let cheek = mark(Mark::Face).unwrap_or(cap);
    let breast = mark(Mark::Breast).or(mark(Mark::Belly)).unwrap_or(feather);
    let back = mark(Mark::Back).unwrap_or(feather);
    let wing = mark(Mark::Wings).unwrap_or(back);
    let stripe = mark(Mark::Throat);
    // Where the head looks (it turns by itself), by eighths of a turn: a
    // little of one would put half its face on the wrong art pixels.
    let d = [joints[BEAK][0] - head[0], joints[BEAK][1] - head[1]];
    let eighth = std::f32::consts::FRAC_PI_4;
    let turned = ((fl[0] * d[1] - fl[1] * d[0]).atan2(fl[0] * d[0] + fl[1] * d[1]) / eighth).round() * eighth;
    let look = [fl[0] * turned.cos() - fl[1] * turned.sin(), fl[1] * turned.cos() + fl[0] * turned.sin()];
    // Each part: which way it's measured, how far forward and left (halves
    // of an art pixel, cells), which row up from the feet, its colour.
    let mut parts: Vec<([f32; 2], f32, f32, f32, [f32; 3])> = Vec::new();
    if head[2] - body[2] < 0.05 * size {
        // Pecking: the back level, the head down in front.
        parts.extend([(fl, 0.0, 0.0, 1.0, back), (fl, 0.6, 0.0, 1.0, back), (fl, 1.4, 0.0, 0.0, cap), (fl, 0.6, 0.0, 0.0, breast)]);
    } else {
        parts.extend([(look, 0.6, 0.0, 2.0, cap), (look, 0.1, 0.0, 2.0, cap), (look, 0.45, 0.6, 1.0, cheek), (look, 0.45, -0.6, 1.0, cheek), (fl, 0.0, 0.0, 1.0, back), (fl, -0.3, 0.6, 1.0, back), (fl, -0.3, -0.6, 1.0, back)]);
        // Facing us, its cap right across and its breast unbroken, or it is
        // a black bar between two pale ones and no face.
        let to = |v: [f32; 2]| (v[0] + v[1]) * std::f32::consts::FRAC_1_SQRT_2 > crate::small_looks::END_ON;
        let facing_us = to(look) && to(fl);
        if facing_us { parts.extend([(look, 0.45, 0.6, 2.0, cap), (look, 0.45, -0.6, 2.0, cap)]) }
        parts.extend([(fl, 0.5, 0.6, 0.0, breast), (fl, 0.5, -0.6, 0.0, breast), (fl, 0.45, 0.0, 0.0, stripe.filter(|_| !facing_us).unwrap_or(breast))]);
        if let Some(c) = stripe { parts.push((look, 0.7, 0.0, 1.0, c)) }
    }
    parts.extend([(fl, -0.05, 0.6, 0.0, wing), (fl, -0.05, -0.6, 0.0, wing), (fl, -0.1, 0.0, 0.0, back), (fl, -0.7, 0.0, 0.0, wing)]);
    // On the screen: (2(x - y), x + y - 2z), the art pixels' middles half an
    // art pixel past the camera's origin, itself 2 px off (figures.wgsl).
    let grid = |v: f32| ((v + 2.0) / art - 0.5).round() * art + 0.5 * art - 2.0;
    let sx = grid(2.0 * (body[0] - body[1]));
    let sy = grid(body[0] + body[1] - 2.0 * foot - 0.5 * art);
    parts.into_iter().map(|(dir, f, l, row, c)| {
        let half = 0.5 * art;
        let (dx, dy) = ((dir[0] * f - dir[1] * l) * half, (dir[1] * f + dir[0] * l) * half);
        let (x, y, z) = (body[0] + dx, body[1] + dy, foot + (row + 0.5) * half);
        let (wx, wy) = (sx + (2.0 * (dx - dy) / art).round() * art, sy - row * art);
        // Moved across the view onto its art pixel; its cap in front of a
        // raised wing, as in the air.
        let ex = (wx - 2.0 * (x - y)) * 0.25;
        let near = if row == 2.0 { cap_forward } else { 0.0 };
        ([x + ex + near, y - ex + near, z - (wy - (x + y - 2.0 * z)) * 0.5 + near], c)
    }).collect()
}

/// A four-legged animal's head: a few art pixels that ride on the body's own
/// head from frame to frame, over its body when it comes toward us (in line
/// with its trunk and of one colour with it, it couldn't be seen; the owner:
/// "they just look headless"), where they nod further than it does as it
/// goes along ([`FOX_NOD`]). The same head all the way round, a picture for every few
/// degrees ([`turns`]), each a few art pixels from the next, so that it turns
/// smoothly. None when it is too small to have room for one,
/// or far larger than its kind.
fn head(joints: &[[f32; 3]], fl: [f32; 2], size: f32, kin: Head, ears: bool, going: bool, art: f32) -> Option<Vec<([f32; 3], u8)>> {
    use fv_draw::quadruped::{HEAD, SHOULDERS, SNOUT};
    // (Nor for a hare or a fox half as large again as life: these are pictures of theirs.)
    if size < 2.4 * K || size > 10.0 * K && !matches!(kin, Head::Deer) { return None }
    let (h, n) = (joints[HEAD], joints[SNOUT]);
    let d = [n[0] - h[0], n[1] - h[1]];
    let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let way = seen_from(joints, fl);
    let to = way.cos();
    let pictures = turns(kin, size);
    let face = pictures.iter().find(|p| way.abs().to_degrees() <= p.0).unwrap_or(&pictures[pictures.len() - 1]).1;
    let mut mid: [f32; 3] = std::array::from_fn(|k| 0.5 * (h[k] + n[k]));
    let over = (mid[2] - joints[SHOULDERS][2]) / size;
    let nod = |c: f32, all: f32| ((over - c) / all).clamp(-1.0, 1.0);
    let nod = match kin {
        Head::Fox => FOX_NOD.0 * nod(FOX_CARRIED, FOX_NOD.1),
        // By the nearer of its two carriages, one easing into the other between.
        Head::Deer => {
            let k = ((over - 0.5 * (DEER_CARRIED[0] + DEER_CARRIED[1])) / 0.03 + 0.5).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k);
            let [low, high] = DEER_CARRIED.map(|c| nod(c, DEER_NOD.1));
            DEER_NOD.0 * (low + (high - low) * k)
        }
        _ => 0.0,
    };
    // (Coming toward us, where it would hardly show; from the side it is the body's own.)
    if going { mid[2] += nod * (size / (6.5 * K)).min(1.0) * (to / 0.65).clamp(0.0, 1.0) }
    // Its head down to feed, there is no chest behind its chin to be in shade.
    let down = mid[2] < 0.8 * joints[SHOULDERS][2] + 0.2 * joints[fv_draw::quadruped::FL[3]][2];
    // Coming at us, a grown fox's or deer's an art pixel higher, clear of its chest.
    if face.len() > 3 && !matches!(kin, Head::Hare) { mid[2] += 0.5 * art * ((to - 0.75) / 0.2).clamp(0.0, 1.0) }
    // (An even number of columns has its middle between two.)
    let wide = face[0].len();
    let half = if wide == 6 { 0.125 * art } else { 0.0 };
    let at = on_grid([mid[0] + half, mid[1] - half, mid[2]], art, 0.0);
    let middle = if wide == 6 { 3.0 } else { 1.0 };
    let left = way < 0.0;
    // (Its ears are the first row; a grown hare's, pricked, two.)
    let first = if ears { 0 } else if matches!(kin, Head::Hare) && face.len() == 4 { 2 } else { 1 };
    let top = if wide == 6 || matches!(kin, Head::Hare) && face.len() == 4 { 2.0 } else { 1.0 };
    let near = 0.6 * l * to.max(0.0) + 0.5 * K;
    Some(face.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().filter(move |(_, l)| **l != b'.' && r >= first && !(down && r > 1 && **l == b'D')).map(move |(c, &letter)| {
        let c = if !left { c as f32 } else if wide == 6 { 5.0 - c as f32 } else { 2.0 - c as f32 };
        let x = 0.25 * art * (c - middle);
        let up = 0.5 * art * (top - r as f32);
        ([at[0] + x + near, at[1] - x + near, at[2] + up + near], letter)
    })).collect())
}

/// Which way we see a head from (radians): 0 straight at us, a quarter turn
/// looking right, half a turn away. By the way its body faces, and further
/// only as it looks further aside than [`SWING`]: its head swings with every
/// stride, and nothing here remembers the last frame.
fn seen_from(joints: &[[f32; 3]], fl: [f32; 2]) -> f32 {
    use fv_draw::quadruped::{HEAD, SNOUT};
    use std::f32::consts::{PI, TAU};
    let turned = |v: [f32; 2]| (v[0] - v[1]).atan2(v[0] + v[1]);
    let wrap = |a: f32| (a + PI).rem_euclid(TAU) - PI;
    let (h, n, body) = (joints[HEAD], joints[SNOUT], turned(fl));
    let d = [n[0] - h[0], n[1] - h[1]];
    if d[0].hypot(d[1]) < 1e-3 { return body }
    let aside = wrap(turned(d) - body);
    // (The body's own angle, untouched: `body + aside - aside` can differ from
    // it in the last bit, and at the edge of a picture that shows another.)
    if aside.abs() <= SWING { return body }
    wrap(body + aside - SWING.copysign(aside))
}

/// A picture of a head, from its ears down, and up to how many degrees round
/// from straight at us it shows.
type Turn = (f32, &'static [&'static [u8]]);

/// The head of each, looking right (a grown deer's six art pixels across,
/// centred between the middle two; the others' second is over the head).
/// Letters: `K` ear tips, `L` pale fur, `E` a deer's ears, `F` fur, `D` fur
/// in shade, `e` eyes, `N` nose, `W` white.
fn turns(kin: Head, size: f32) -> &'static [Turn] {
    let small = size < 4.3 * K;
    match kin {
        // The young: ears and a nose are all there is room for.
        Head::Hare | Head::HareEarsBack if small => &[
            (10.0, &[b"LDL", b"FNF"]), (55.0, &[b"LDL", b"FFN"]), (115.0, &[b"L..", b"FFN"]), (150.0, &[b"L..", b"FFF"]), (180.0, &[b"LDL", b"FFF"])],
        Head::Fox if small => &[
            (9.0, &[b"FDF", b"WNW"]), (22.0, &[b"FDF", b"WWN"]), (55.0, &[b"FDF", b"FWN"]), (110.0, &[b"F..", b"FWN"]), (125.0, &[b"F..", b"FWF"]), (150.0, &[b"K..", b"FFF"]), (180.0, &[b"K.K", b"FFF"])],
        Head::Hare => &[
            (8.0, &[b"KDK", b"LDL", b"FFF", b"LNL"]), (18.0, &[b"KDK", b"LDL", b"FFF", b"LFN"]), (50.0, &[b"K.K", b"L.L", b"FFF", b"LFN"]),
            (110.0, &[b"K..", b"L..", b"FFF", b"LFN"]), (125.0, &[b"K..", b"L..", b"FFF", b"LF."]), (150.0, &[b"K..", b"L..", b"FFF", b".F."]), (180.0, &[b"K.K", b"L.L", b"FFF", b".F."])],
        // (Laid back as it flees.)
        Head::HareEarsBack => &[
            (8.0, &[b"KDK", b"FFF", b"LNL"]), (22.0, &[b"KDK", b"FFF", b"LFN"]), (110.0, &[b"KK.", b"FFF", b"LFN"]),
            (125.0, &[b"KK.", b"FFF", b"LF."]), (150.0, &[b"KK.", b"FFF", b".F."]), (180.0, &[b"K.K", b"FFF", b".F."])],
        // (Between its ears shade, not what is behind: its own back there filled
        // the gap and its ears were gone. Black behind them.)
        Head::Fox => &[
            (8.0, &[b"FDF.", b"FFF.", b"WNW.", b".W.."]), (16.0, &[b"FDF.", b"FFF.", b"WWN.", b".W.."]), (24.0, &[b"FDF.", b"FFF.", b"WWN.", b"...."]), (33.0, &[b"FDF.", b"FFF.", b"FWN.", b"...."]),
            (42.0, &[b"FDF.", b"FFF.", b"FWWN", b"...."]), (55.0, &[b"FDF.", b"FFF.", b".WWN", b"...."]), (105.0, &[b"F...", b"FFF.", b".WWN", b"...."]), (115.0, &[b"F...", b"FFF.", b".WN.", b"...."]),
            (125.0, &[b"F...", b"FFF.", b".WW.", b"...."]), (135.0, &[b"K...", b"FFF.", b".WW.", b"...."]), (150.0, &[b"K...", b"FFF.", b".F..", b"...."]), (180.0, &[b"K.K.", b"FFF.", b".F..", b"...."])],
        Head::Deer if size > 8.5 * K => &[
            (7.0, &[b"E.DD.E", b".EFFE.", b".eFFe.", b".DFFD.", b".DNND.", b".DDDD."]), (12.0, &[b"E.DD.E", b".EFFE.", b".eFFe.", b".DFFD.", b".DFNN.", b".DDDD."]),
            (17.0, &[b"E.D.E.", b".EFFE.", b".eFFe.", b".DFFD.", b".DFNN.", b"..DDD."]), (22.0, &[b"E.D.E.", b".EFFE.", b".eFFF.", b".DFFF.", b"..FNN.", b"..DD.."]),
            (27.0, &[b".E..E.", b".EFFE.", b".eFFF.", b".DFFF.", b"..FNN.", b"...D.."]), (32.0, &[b".E..E.", b".EFFE.", b"..eFF.", b"..FFF.", b"..FNN.", b"......"]),
            (40.0, &[b".E..E.", b".EFFE.", b"..eFF.", b"..FFF.", b"...FN.", b"......"]), (49.0, &[b".E.E..", b".EFE..", b"..eFF.", b"..FFF.", b"...FN.", b"......"]),
            (58.0, &[b".E.E..", b".EFF..", b"..eFF.", b"..FFN.", b"...F..", b"......"]), (68.0, &[b".E....", b".EFF..", b"..eFF.", b"..FFN.", b"......", b"......"]),
            (105.0, &[b".E....", b".EFF..", b"..eFF.", b"..FFFN", b"......", b"......"]), (118.0, &[b".E....", b".EFF..", b"..eFF.", b"..FFN.", b"......", b"......"]),
            (132.0, &[b".E....", b".EFF..", b"..FFN.", b"..FF..", b"......", b"......"]), (148.0, &[b".E....", b".EFF..", b"..FN..", b"..FF..", b"......", b"......"]),
            (158.0, &[b".E....", b".EFF..", b"..FF..", b"..FF..", b"......", b"......"]),
            (180.0, &[b".E..E.", b"..FF..", b"..FF..", b"..FF..", b"......", b"......"])],
        Head::Deer => &[
            (10.0, &[b"EDE", b"FFF", b".N."]), (55.0, &[b"EDE", b"FFF", b".FN"]), (115.0, &[b"E..", b"FFF", b".FN"]), (140.0, &[b"E..", b"FFN", b".F."]), (155.0, &[b"E..", b"FFF", b".F."]), (180.0, &[b"EDE", b"FFF", b".F."])],
    }
}

/// Whose head it is.
#[derive(Copy, Clone, Debug)]
enum Head { Hare, HareEarsBack, Fox, Deer }

/// How far from the way it faces its head may swing and be drawn as if it
/// hadn't: 20 degrees.
const SWING: f32 = 0.349;

/// EXAGGERATED: how much further its head goes up and down in its stride than
/// the body's own (cells either way), and by how much higher or lower than it
/// mostly is for all of that (lengths of the animal). With its own, a little
/// over an art pixel in all: under one, the pixels can round it away and the
/// face stays still; much over, it bounces. Up when the body carries its head higher over
/// its shoulders than it does on the whole (lengths of the animal: a deer's
/// by fv-body, and as the wildlife is posed).
const FOX_NOD: (f32, f32) = (0.45 * K, 0.01);
const DEER_NOD: (f32, f32) = (0.3 * K, 0.015);
const FOX_CARRIED: f32 = 0.192;
const DEER_CARRIED: [f32; 2] = [0.196, 0.262];

/// A person's head as they come toward us: hair, and under it a face of the
/// skin's own colour, three art pixels across, its hair to the back of the
/// head at a slant. Letters: `H` hair, `S` skin, `s` skin in the shade of
/// the brow and jaw. None when they look elsewhere or lean right over.
fn face(joints: &[[f32; 3]], fl: [f32; 2], size: f32, art: f32) -> Option<Vec<([f32; 3], u8)>> {
    use fv_draw::biped::{CHEST, HEAD};
    let (h, c) = (joints[HEAD], joints[CHEST]);
    let to = (fl[0] + fl[1]) * std::f32::consts::FRAC_1_SQRT_2;
    if to < 0.55 || h[2] - c[2] < 0.08 * size || size < 8.0 * K { return None }
    let side = (fl[0] - fl[1]) * std::f32::consts::FRAC_1_SQRT_2;
    let rows: &[&[u8]] = match (size > 13.0 * K, side.abs() > 0.4) {
        (true, false) => &[b"HHH", b"SSS", b"sSs"],
        (true, true) => &[b"HHH", b"HSS", b"HSs"],
        (false, false) => &[b"HHH", b"SSS"],
        (false, true) => &[b"HHH", b"HSS"],
    };
    let at = on_grid(h, art, 0.0);
    let near = 0.07 * size;
    let mut out = Vec::new();
    for (r, row) in rows.iter().enumerate() { for (c, &letter) in row.iter().enumerate() {
        let x = 0.25 * art * (c as f32 - 1.0) * if side < 0.0 { -1.0 } else { 1.0 };
        out.push(([at[0] + x + near, at[1] - x + near, at[2] + 0.5 * art * (1.0 - r as f32) + near], letter));
    } }
    Some(out)
}

/// How much of the low sky's glow a face takes at dusk.
const FACE_GLOW: f32 = 0.3;

/// How bright its trunk is behind its face, square on. (At a slant its head is
/// clear of it. Any darker, a hare's back would go red at dusk.)
const BEHIND_FACE: f32 = 0.75;

/// Whether every joint of a posed body is well clear of the ground it leapt from.
fn quad_clear(joints: &[[f32; 3]], ground: f32) -> bool { !joints.is_empty() && joints.iter().all(|j| j[2] > ground + K) }

/// Whether a head this thick (radius, cells) shows its eyes: in the
/// art-pixel looks an eye would darken the whole of a smaller one.
fn eyed(look: FigureLook, r: f32) -> bool { look == FigureLook::Current || r >= 0.25 * K }

fn luma(c: [f32; 3]) -> f32 { 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] }

/// Native pixels across a figure of this size (a cell spans 2√2 px).
pub(crate) const PX_PER_CELL: f32 = 2.83;

/// This frame's bones: every figure's, posed if it came without joints,
/// coloured by part (graded like the substances) and marks, with the ears,
/// antlers and tail its shape asks for, lit from around it; and before
/// them a shadow on the ground under each figure (small and faint under a
/// bird in flight). Figures smaller than `min_px` native pixels are drawn
/// scaled up about their `at` to that size. Returns the bones and how many
/// shadows lead them.
pub(crate) fn bones(view: &View, figures: &[crate::held::Drawn], grade: &super::Grade, surface: &[(usize, [f32; 3])], surface_sky: &[(usize, [f32; 3])], mean_light: [f32; 3], fill: [f32; 3], fires: &[([f32; 3], [f32; 3])], dusk: f32, cover: &[&Cover], min_px: f32, look: FigureLook, radii_by_id: &std::collections::HashMap<u64, Vec<(f32, f32)>>, under: &dyn Fn([f32; 3]) -> Option<[f32; 3]>) -> (Vec<Bone>, usize) {
    let look_flags = look.flags();
    // In the art-pixel looks a body under 4 art pixels across is a speck (a
    // great tit is about 5 px at true size): such figures are drawn scaled
    // up to that, about where they stand. A caller who asked for true size
    // (`min_figure_px` 0) gets true size.
    let art = look.art();
    let min_px = if min_px > 0.0 && look != FigureLook::Current { min_px.max(4.0 * art) } else { min_px };
    use fv_draw::Hint;
    let mut out = Vec::new();
    let mut shadows = Vec::new();
    for (n, drawn) in figures.iter().enumerate() {
        let f: &Figure = &drawn.figure;
        // Skip what can't be drawn: a size or place that isn't a finite
        // number, or joints so far off that cell arithmetic would overflow.
        let sane = |p: &[f32; 3]| p.iter().all(|v| v.is_finite() && v.abs() < FAR);
        if !(f.size.is_finite() && f.size > 0.0) || !sane(&f.at) { continue }
        let posed;
        let joints: &[[f32; 3]] = if f.joints.len() == f.plan.joints() { &f.joints } else if f.joints.is_empty() { posed = fv_draw::standin::pose(f); &posed } else { continue };
        if !joints.iter().all(sane) { continue }
        // A posed stand-in is laid out at least 0.1 cells big; size its
        // bones to match.
        let base = if f.joints.is_empty() { f.size.max(0.1) } else { f.size };
        // Too small to read: blow it up about where it is.
        let k = (min_px / (base * PX_PER_CELL)).max(1.0);
        let scaled: Vec<[f32; 3]>;
        let joints: &[[f32; 3]] = if k > 1.0 { scaled = joints.iter().map(|p| std::array::from_fn(|i| f.at[i] + (p[i] - f.at[i]) * k)).collect(); &scaled } else { joints };
        if !joints.iter().all(sane) { continue }
        let size = base * k;
        let near = light_near_or(view, surface, f, joints, mean_light, under);
        // How much open sky it sees: for the night fill (as the ground under
        // open sky gets it, none under a roof) and the low sky's glow.
        let open = if fill != [0.0; 3] || dusk > 0.0 { sky_open(view, cover, joints, f.at) } else { 0.0 };
        let light: [f32; 3] = std::array::from_fn(|k| near[k].max(fill[k] * open));
        // How much of that is the night sky's: the ground round it's share
        // (the night fill's, where that is more), for an eye adapted to the
        // night by a fire (light.wgsl `sky_share`).
        let sky_share = if surface_sky.is_empty() || fires.is_empty() { 1.0 } else {
            let sky = light_near_or(view, surface_sky, f, joints, mean_light, under).iter().sum::<f32>().max(fill.iter().sum::<f32>() * open);
            let all: f32 = light.iter().sum();
            if all > 0.0 { (sky / all).clamp(0.0, 1.0) } else { 1.0 }
        };
        let (fire, light) = fire_toward(view, &fires, joints, light);
        // The low sky's glow on this figure (light.w), in the no-outline looks.
        let glow = if look_flags & LOOK_NOLINE != 0 && dusk > 0.0 { dusk * open } else { 0.0 };
        // Long dead: pallor, toward a grey-green.
        // (Not over its own body, whose coat fouls instead.)
        let pale = if drawn.dots.is_some() && f.over_its_body { 0.0 } else { f.dead as f32 / 255.0 * 0.7 };
        let tone = |rgb: [u8; 3]| {
            let c = super::srgb_to_linear(grade.apply(rgb));
            let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let grey = [l * 0.95 + 0.02, l * 1.02 + 0.025, l * 0.9 + 0.02];
            std::array::from_fn::<f32, 3, _>(|k| c[k] + (grey[k] - c[k]) * pale)
        };
        let colour = |part: Part| tone(f.colours[part as usize]);
        let fl = { let l = (f.facing[0] * f.facing[0] + f.facing[1] * f.facing[1]).sqrt(); if l > 1e-6 { [f.facing[0] / l, f.facing[1] / l] } else { [1.0, 0.0] } };
        let facing = [fl[0], fl[1], -fl[1], fl[0]];
        let id = (n % 2000) as f32 + 1.0;
        let flying = in_flight(f);
        // A shadow under what stands on the ground; a faint one under a
        // bird in flight; none for a fish or a swimmer.
        let foot = match f.plan {
            _ if f.hint == Hint::Swim => None,
            Plan::Biped if matches!(f.hint, Hint::Rest | Hint::Sleep) => Some((0.3 * size, 0.16 * size)),
            Plan::Biped => Some((0.15 * size, 0.13 * size)),
            Plan::Quadruped => Some((0.45 * size, 0.15 * size * f.shape.girth.max(20) as f32 / 100.0)),
            Plan::Bird => Some((0.3 * size, 0.22 * size)),
            Plan::Fish => None,
        };
        // (Of a dead animal, less the more of it is gone.)
        let foot = foot.map(|(a, b)| if drawn.dots.is_some() { let k = 1.0 - f.dead as f32 / 255.0; (a * k, b * k) } else { (a, b) });
        // On the ground below whatever is in the air: a bird in flight, or
        // anything falling or leaping more than a hand clear of the ground
        // (a person dropping off a ledge reads as in front of its face, not
        // in it). What stands on the ground has its shadow where it stands.
        let below = if foot.is_some() { ground_below(view, f.at, FAR_BELOW) } else { None };
        let airborne = flying || below.is_some_and(|g| f.at[2] - g > AIRBORNE_CELLS);
        let ground = if airborne { below } else { Some(f.at[2]) };
        if let (Some((along, across)), Some(gz)) = (foot, ground) {
            // (A small bird's is as large as it is drawn, twice life, and the
            // darker the lower it flies: it is what tells flying from hopping.)
            let bird = drawn.small && airborne && f.plan == Plan::Bird;
            let (along, across) = if bird { (2.0 * along, 2.0 * across) } else { (along, across) };
            let r = along.max(across);
            // (Under a small animal held in mid-leap, darker than life: it is
            // what tells how high it is.)
            let leaping = drawn.small && quad_clear(joints, f.at[2]);
            let (core, edge) = if leaping { (0.32, 0.55) } else if bird { let k = ((f.at[2] - gz) / BIRD_SHADOW_GONE).clamp(0.0, 1.0); (0.45 + 0.35 * k, 0.62 + 0.28 * k) } else if airborne { (0.72, 0.86) } else { (0.5, 0.72) };
            shadows.push(Bone { a: [f.at[0], f.at[1], gz, along], b: [f.at[0], f.at[1], gz, across.min(r)], albedo: [core, edge, 0.0, 0.0], alt: [0.0; 4], light: [0.0; 4], facing, patch: [0.0; 4], patch_dir: [0.0; 4], fire: [0.0; 4] });
        }
        let girth = f.shape.girth.max(20) as f32 / 100.0;
        let bushy = f.shape.bushy_tail && f.plan == Plan::Quadruped;
        // A four-legged body's build from its shape: longer legs and neck
        // are slimmer ones (a deer's), and the body and head of a leggy
        // animal narrower; a crouching body (a hare's) keeps its plump body,
        // round head and strong hind legs, and its short tail is a puffed
        // scut.
        let quad = f.plan == Plan::Quadruped;
        let crouch = if quad { fv_draw::standin::crouch(&f.shape) } else { 0.0 };
        let (kl, kn) = (f.shape.legs.max(20) as f32 / 100.0, f.shape.neck.max(20) as f32 / 100.0);
        let lean = |k: f32| k + (1.0 - k) * crouch;
        let slim_body = lean(0.88 / kl.sqrt());
        let slim_neck = lean(0.72 / kn.sqrt());
        let slim_leg = lean(0.8 / kl.powf(0.7)).max(0.85 * crouch);
        let scut = crouch > 0.0 && f.shape.tail <= 80 && !bushy;
        let fwd = [fl[0], fl[1], 0.0];
        // 3 × 3 art pixels: nothing thinner than about one of them, or thin
        // legs, tails, ears and shoes break into specks.
        let floor = if look == FigureLook::PixelMinBig { 0.45 * K } else { 0.0 };
        let own = if radii_by_id.is_empty() { None } else { radii_by_id.get(&f.id) };
        let push = |out: &mut Vec<Bone>, pa: [f32; 3], pb: [f32; 3], ra: f32, rb: f32, c: [f32; 3], alt: [f32; 3], flags: u32, patch: [f32; 4], dir: [f32; 3]| {
            let (ra, rb) = (ra.max(floor), rb.max(floor));
            out.push(Bone {
                a: [pa[0], pa[1], pa[2], ra],
                b: [pb[0], pb[1], pb[2], rb],
                albedo: [c[0], c[1], c[2], (flags | look_flags) as f32],
                alt: [alt[0], alt[1], alt[2], id],
                light: [light[0], light[1], light[2], glow],
                facing,
                patch,
                patch_dir: [dir[0], dir[1], dir[2], sky_share],
                fire,
            });
        };
        if let Some(dots) = &drawn.dots {
            for (at, rgb) in dots_at(f.at, art, dots) {
                // (One lying dead reaches along the ground, which may rise toward us.)
                let at = if f.dead > 0 { crate::held::clear_of_ground(view, f.at, at) } else { at };
                let c = if rgb == crate::small_looks::BONE { super::srgb_to_linear(grade.apply(rgb)) } else { tone(rgb) }; push(&mut out, at, at, PERCHED_DOT * art, PERCHED_DOT * art, c, c, 0, [0.0; 4], [0.0; 3])
            }
            continue;
        }
        // (The same threshold as fv-draw's pose: from crouch 0.5 a hare is posed so.)
        let gathered = quad && crouch >= 0.5 && matches!(f.hint, Hint::Walk | Hint::Hop | Hint::Run | Hint::Flee);
        let hunched = quad && crouch >= 0.5 && matches!(f.hint, Hint::Stand | Hint::Graze | Hint::Rest | Hint::Alert | Hint::Eat);
        let bones = f.plan.bones();
        let small_bird = look != FigureLook::Current && f.plan == Plan::Bird && size < SMALL_BIRD;
        // A songbird, drawn some four art pixels long: too few to
        // leave to where a round body happens to fall on them.
        let across = size * PX_PER_CELL / art;
        if small_bird && !matches!(f.hint, Hint::Sleep | Hint::Swim) && (3.5..=4.5).contains(&across) && joints.len() == fv_draw::bird::COUNT {
            use fv_draw::bird::{BODY, HEAD, L_WING, R_WING};
            let mark = |m: Mark| f.marks.iter().find(|x| x.0 == m).map(|x| tone(x.1));
            // In the air it is level; leaving and landing, upright still.
            let level = flying && joints[HEAD][2] - joints[BODY][2] < 0.15 * size;
            let feather = colour(Part::Feather);
            let open = wings_open(joints, fl, size);
            // Behind a leaf or a blade of grass no part of it is drawn
            // forward, or it would show through.
            let ground = joints[BODY][2] - HIGH;
            let ground = if level || open { ground_below(view, joints[BODY], HIGH.ceil() as i32).unwrap_or(ground) } else { ground };
            let hidden = (level || open) && {
                // (Its head where it is drawn, and its wings to their tips.)
                let (b, out) = (joints[BODY], 0.7 * art);
                [b, [b[0] + fl[0] * out, b[1] + fl[1] * out, b[2]], joints[L_WING[2]], joints[R_WING[2]]].into_iter().any(|p| screened(view, p, ground))
            };
            let up = joints[BODY][2] - ground;
            let low = ((HIGH - up) / (HIGH - LOW)).clamp(0.0, 1.0);
            let forward = if hidden { 0.0 } else { low * OFF_THE_GROUND };
            let cap_forward = if hidden || !level && !open { 0.0 } else { CAP_FORWARD };
            if open {
                let c = mark(Mark::Wings).or(mark(Mark::Back)).unwrap_or(feather);
                // (Moved onto the grid with its body, or one shows more than
                // the other coming at us.)
                let on = |v: f32| ((v + 2.0) / art - 0.5).round() * art + 0.5 * art - 2.0 - v;
                let b = joints[BODY];
                let (ex, ey) = if level { (on(2.0 * (b[0] - b[1])), on(b[0] + b[1] - 2.0 * b[2] + 0.5 * art)) } else { (0.0, 0.0) };
                let near = if level { forward } else { 0.0 };
                let at = |j: usize| [joints[j][0] + 0.25 * ex + near, joints[j][1] - 0.25 * ex + near, joints[j][2] - 0.5 * ey + near];
                for w in [L_WING, R_WING] { for (a, b) in [(w[0], w[1]), (w[1], w[2])] { push(&mut out, at(a), at(b), LEVEL_WING, LEVEL_WING, c, c, 0, [0.0; 4], [0.0; 3]) } }
            }
            for (at, c) in if level { aloft(joints, fl, art, forward, cap_forward, &mark, feather) } else { perched(joints, fl, size, art, cap_forward, &mark, feather) } { push(&mut out, at, at, PERCHED_DOT * art, PERCHED_DOT * art, c, c, 0, [0.0; 4], [0.0; 3]) }
            continue;
        }
        // A small bird's head held all but clear of its body, so an art pixel of
        // it always shows (tucked in asleep, it stays where it is).
        let raised: Vec<[f32; 3]>;
        let joints: &[[f32; 3]] = if small_bird && f.hint != Hint::Sleep && joints.len() > fv_draw::bird::HEAD {
            use fv_draw::bird::{BODY, HEAD, NECK};
            let d: [f32; 3] = std::array::from_fn(|k| joints[HEAD][k] - joints[BODY][k]);
            let l = d.iter().map(|v| v * v).sum::<f32>().sqrt();
            let clear = bones[0].2 * size * girth + 0.8 * MIN_HEAD;
            let mut v = joints.to_vec();
            if l > 1e-3 && l < clear { for k in 0..3 { v[HEAD][k] = joints[BODY][k] + d[k] * clear / l } }
            // One round ball: no length of neck in the head's colour.
            v[NECK] = v[HEAD];
            raised = v;
            &raised
        } else { joints };
        // Whether bone `i` is of the farther leg of a pair with dark stockings
        // (a fox's): in the art-pixel looks these fill the gaps between the
        // near ones, four black legs in a block, so they take dark fur
        // instead. Not seen from the front or back, where neither is farther.
        let stockings = look != FigureLook::Current && quad && f.marks.iter().any(|m| m.0 == Mark::Legs && luma(tone(m.1)) < 0.3 * luma(colour(Part::Fur)));
        let far_leg = |i: usize| {
            if !stockings || !(7..=18).contains(&i) { return false }
            let own = (i - 7) / 3;
            let hip = |leg: usize| joints[bones[7 + 3 * leg].0];
            let (p, q) = (hip(own), hip(own ^ 1));
            let d: [f32; 3] = std::array::from_fn(|k| q[k] - p[k]);
            let apart = d.iter().map(|v| v * v).sum::<f32>().sqrt();
            d[0] + d[1] + d[2] > 0.5 * apart
        };
        let face = if look == FigureLook::Current || matches!(f.hint, Hint::Sleep | Hint::Swim) || f.dead > 0 { None }
            else if f.plan == Plan::Biped { face(joints, fl, size, art) }
            else if quad && f.hint != Hint::Rest {
                // A hare's ears trail as it springs up toward us (EXAGGERATED;
                // to where its far ear goes behind the near one), and lie back
                // all the while it flees.
                let springing = matches!(f.hint, Hint::Walk | Hint::Hop | Hint::Run) && !(50..195).contains(&f.phase) && seen_from(joints, fl).abs().to_degrees() <= 50.0;
                let kin = if crouch >= 0.5 { if springing || f.hint == Hint::Flee { Head::HareEarsBack } else { Head::Hare } } else if bushy { Head::Fox } else { Head::Deer };
                head(joints, fl, size, kin, f.shape.ears > 0, matches!(f.hint, Hint::Walk | Hint::Run), art)
            } else { None };
        // How nearly straight at us it faces, 0 to 1.
        let toward = if quad && face.is_some() { seen_from(joints, fl).cos().max(0.0) } else { 0.0 };
        // How far what is behind its face is in shade.
        let behind = ((toward - 0.9) / 0.08).clamp(0.0, 1.0);
        let mut radii: Vec<(f32, f32)> = Vec::with_capacity(bones.len());
        for (i, &(a, b, ra, rb, part)) in bones.iter().enumerate() {
            let mut flags = 0;
            let mut alt = colour(part);
            let (mut ra, mut rb) = (ra * size, rb * size);
            if trunk(f.plan, i) { ra *= girth; rb *= girth }
            // A brush: the tail drawn thick and full.
            if bushy && (i == 5 || i == 6) { ra *= if i == 5 { 2.4 } else { 3.4 }; rb *= if i == 5 { 3.4 } else { 2.6 } }
            if quad {
                let (ka, kb) = match i {
                    0 | 1 => (slim_body, slim_body),
                    2 => (slim_neck, slim_neck),
                    3 => (lean(0.8), lean(0.62)),
                    4 => (lean(0.68), lean(0.55)),
                    5 | 6 if scut => (2.2, 2.2),
                    7..=18 => (slim_leg, slim_leg),
                    _ => (1.0, 1.0),
                };
                ra *= ka;
                rb *= kb;
            }
            // The caller's own radii for this figure (cells, as drawn).
            if let Some(&(a, b)) = own.and_then(|r| r.get(i)) {
                // (Measured stretched out: a hare sitting hunched bunches the
                // same body into some 60 % of the length, so its trunk and
                // haunches are about 1 / √0.6 as thick; on the move it gathers
                // to some 70 %.)
                let full = if !matches!(i, 0 | 1 | 13 | 16) { 1.0 } else if hunched { 1.3 } else if gathered { 1.2 } else { 1.0 };
                ra = a * k * full;
                rb = b * k * full;
            }
            // The minimal looks draw limbs and head a little slimmer (also
            // a caller's own radii: part of the look, not the proportions).
            if look.minimal() && !trunk(f.plan, i) { ra *= 0.85; rb *= 0.85 }
            // A small animal's trunk no thinner than an art pixel shows, or
            // it falls between them and the head and rump come apart.
            if look != FigureLook::Current && quad && i <= 1 { ra = ra.max(MIN_TRUNK); rb = rb.max(MIN_TRUNK) }
            // Its legs likewise, once it is big enough to have room for them:
            // thinner, they came and went with where it stood, and left the
            // trunk hanging in the air.
            if look != FigureLook::Current && quad && size > 3.0 * K && (7..=18).contains(&i) { let least = if stockings { MIN_STOCKING } else { MIN_LEG }; ra = ra.max(least); rb = rb.max(least) }
            // And its neck and head, and a brush: thinner, a cub's or a kid's
            // head and white tail tip came loose from its body.
            if look != FigureLook::Current && quad && (matches!(i, 2..=4) || bushy && matches!(i, 5 | 6)) { ra = ra.max(MIN_NECK); rb = rb.max(MIN_NECK) }
            // Likewise a small bird's head, wings and tail; its beak, and its
            // legs tucked up in flight, would only be specks.
            if small_bird {
                let least = match i { 0 => MIN_TRUNK, 2 => MIN_HEAD, 4 => 0.3 * K, 5..=8 => MIN_WING, _ => 0.0 };
                ra = ra.max(least);
                rb = rb.max(least);
            }
            radii.push((ra.max(floor), rb.max(floor)));
            if face.is_some() && i == if quad { 4 } else { 2 } { continue }
            if small_bird && (i == 3 || flying && i >= 9) { continue }
            match (f.plan, i) {
                // A person's head: a face toward `facing`, hair over the rest.
                (Plan::Biped, 2) => { flags |= if look.minimal() { HAIR } else { EYES | HAIR }; alt = colour(Part::Hair) }
                // Shins end in shoes.
                (Plan::Biped, 7 | 9) => flags |= LOWER,
                (Plan::Biped, 8 | 10) => { flags |= SHOES | LOWER; alt = colour(Part::Horn) }
                // A quadruped's eyes on the sides of its head.
                (Plan::Quadruped, 4) if !look.minimal() && eyed(look, ra) => flags |= SIDE_EYE,
                _ => {}
            }
            // A scut shows white: the belly's pale colour, unless the
            // figure marks its tail itself.
            let far = far_leg(i);
            let c = match f.marks.iter().find(|m| m.0 == Mark::Belly) {
                Some(&(_, pale)) if scut && (i == 5 || i == 6) && !f.marks.iter().any(|m| m.0 == Mark::TailTip) => tone(pale),
                _ if far => colour(Part::Fur).map(|v| v * FAR_LEG),
                // (Behind a face, darker, so that it stands out.)
                _ if quad && (i <= 3 || i == 5 || i == 6) && face.is_some() => colour(part).map(|v| v * (1.0 - (1.0 - BEHIND_FACE) * behind)),
                _ => colour(part),
            };
            push(&mut out, joints[a], joints[b], ra, rb, c, alt, flags, [0.0; 4], [0.0; 3]);
        }
        // A person's feet: the plan ends each leg at the ankle, so a shoe
        // runs from just behind it forward. Mostly level along the heading,
        // tipped with the shin (toes up at heel strike, down at push-off);
        // pointed back along the shin when swimming, toes up lying down.
        if f.plan == Plan::Biped {
            use fv_draw::biped::{L_FOOT, L_KNEE, R_FOOT, R_KNEE};
            let shoe = colour(Part::Horn);
            for (knee, ankle) in [(L_KNEE, L_FOOT), (R_KNEE, R_FOOT)] {
                let (k, a) = (joints[knee], joints[ankle]);
                let s = { let v = [a[0] - k[0], a[1] - k[1], a[2] - k[2]]; let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(); if l > 1e-6 { v.map(|x| x / l) } else { [0.0, 0.0, -1.0] } };
                let along = fwd[0] * s[0] + fwd[1] * s[1];
                let perp = [fwd[0] - along * s[0], fwd[1] - along * s[1], -along * s[2]];
                let d = if f.hint == Hint::Swim {
                    [s[0] * 0.8 + fwd[0] * 0.1, s[1] * 0.8 + fwd[1] * 0.1, s[2] * 0.8 - 0.3]
                } else if s[2] > -0.5 {
                    // The shin lies along the ground (sitting, lying): toes
                    // up from it.
                    let pl = (perp[0] * perp[0] + perp[1] * perp[1] + perp[2] * perp[2]).sqrt();
                    if pl > 0.3 { [perp[0] + 0.0, perp[1], perp[2] + 0.6] } else { [0.0, 0.0, 1.0] }
                } else {
                    [0.5 * perp[0] + 0.5 * fwd[0], 0.5 * perp[1] + 0.5 * fwd[1], 0.5 * perp[2]]
                };
                let d = { let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6); d.map(|x| x / l) };
                let heel = [a[0] - d[0] * 0.025 * size, a[1] - d[1] * 0.025 * size, a[2] - d[2] * 0.025 * size - 0.008 * size];
                let toe = [a[0] + d[0] * 0.105 * size, a[1] + d[1] * 0.105 * size, a[2] + d[2] * 0.105 * size - 0.012 * size];
                push(&mut out, heel, toe, 0.027 * size, 0.02 * size, shoe, shoe, 0, [0.0; 4], [0.0; 3]);
            }
        }
        // What a four-legged animal has in its mouth, hanging from the muzzle:
        // a small one's as art pixels of its own colour, two to five.
        if let (Plan::Quadruped, Some(held @ fv_draw::Held { shape: fv_draw::HeldShape::Lump, .. })) = (f.plan, &f.held[0]) {
            let snout = joints[fv_draw::quadruped::SNOUT];
            let tone = |rgb| super::srgb_to_linear(grade.apply(rgb));
            // (From straight behind, its body hides it.)
            if !(held.size.is_finite() && held.size > 0.0) || drawn.small && fl[0] + fl[1] < -1.3 {
            } else if drawn.small {
                // (A row down the screen, and a column back along the view; going
                // up the screen its head is nearer us than its mouth, and a
                // column on, or it would hide it.)
                let back = if fl[0] >= fl[1] { -1.0 } else { 1.0 };
                let back = if fl[0] + fl[1] < -0.3 { -back } else { back };
                // (Onto the grid once, then by whole pixels: each by itself,
                // two can round to one.)
                let at = on_grid(snout, art, 0.5);
                // (From its nose as that is drawn; where its head hides that,
                // the front of its muzzle.)
                let at = face.as_ref().and_then(|f| f.iter().find(|d| d.1 == b'N').or(f.last())).map_or(at, |d| d.0.map(|v| v + 0.3 * K));
                for &(col, row) in &crate::small_looks::IN_MOUTH[..crate::small_looks::in_mouth(held.size, art)] {
                    let s = 0.25 * art * back * col as f32;
                    let p = [at[0] + s, at[1] - s, at[2] - 0.5 * art * row as f32];
                    let c = tone(crate::small_looks::mouthful(held.colour, row));
                    push(&mut out, p, p, PERCHED_DOT * art, PERCHED_DOT * art, c, c, 0, [0.0; 4], [0.0; 3]);
                }
            } else {
                let r = 0.35 * held.size.min(HELD_MAX * size);
                let p = [snout[0], snout[1], snout[2] - r];
                let c = tone(held.colour);
                push(&mut out, p, p, r, r, c, c, 0, [0.0; 4], [0.0; 3]);
            }
        }
        // What the hands hold, lit and outlined like the body: a lump in
        // the fist, a stick along the forearm and on past the hand, a
        // bundle slung under the arm against the hip.
        if f.plan == Plan::Biped {
            use fv_draw::biped::{L_ELBOW, L_HAND, R_ELBOW, R_HAND};
            let unit = |v: [f32; 3]| { let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(); if l > 1e-6 { v.map(|x| x / l) } else { [0.0, 0.0, -1.0] } };
            let along = |p: [f32; 3], d: [f32; 3], k: f32| [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k];
            for (held, side, elbow, hand) in [(&f.held[0], 1.0f32, L_ELBOW, L_HAND), (&f.held[1], -1.0, R_ELBOW, R_HAND)] {
                let Some(held) = held else { continue };
                let len = held.size * k;
                if !(len.is_finite() && len > 0.0) { continue }
                // Nothing carried is longer than a few people are tall.
                let len = len.min(HELD_MAX * size);
                // What's held keeps its own colour (no pallor on a dead hand's
                // stick).
                let c = super::srgb_to_linear(grade.apply(held.colour));
                let (e, hp) = (joints[elbow], joints[hand]);
                let arm = unit([hp[0] - e[0], hp[1] - e[1], hp[2] - e[2]]);
                let outward = [facing[2] * side, facing[3] * side, 0.0];
                match held.shape {
                    fv_draw::HeldShape::Lump => {
                        let r = 0.5 * len;
                        let at = along(hp, arm, 0.6 * r);
                        push(&mut out, at, at, r, r, c, c, 0, [0.0; 4], [0.0; 3]);
                    }
                    fv_draw::HeldShape::Stick => {
                        // A hanging arm carries it tipped forward, not dragged.
                        let d = unit([arm[0] + fwd[0] * (-arm[2] - 0.5).max(0.0) * 1.5, arm[1] + fwd[1] * (-arm[2] - 0.5).max(0.0) * 1.5, arm[2]]);
                        let r = (0.05 * len).max(0.15).min(0.3);
                        push(&mut out, along(hp, d, -0.2 * len), along(hp, d, 0.8 * len), r, r * 0.85, c, c, 0, [0.0; 4], [0.0; 3]);
                    }
                    fv_draw::HeldShape::Body => {
                        // Along the facing, under the forearm, out from the hip.
                        let r = 0.3 * len;
                        // Never sunk into the ground under someone lying down.
                        let floor = ground.unwrap_or(f.at[2]) + 0.8 * r;
                        let mid = [hp[0] + outward[0] * 0.5 * r, hp[1] + outward[1] * 0.5 * r, (hp[2] - 0.4 * r).max(floor)];
                        push(&mut out, along(mid, fwd, -0.4 * len), along(mid, fwd, 0.3 * len), r, 0.8 * r, c, c, 0, [0.0; 4], [0.0; 3]);
                    }
                }
            }
        }
        // Ears, and antlers, from the head (four-legged animals).
        if f.plan == Plan::Quadruped {
            use fv_draw::quadruped::{HEAD, SNOUT};
            let (h, s) = (joints[HEAD], joints[SNOUT]);
            let d = { let v = [s[0] - h[0], s[1] - h[1], s[2] - h[2]]; let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6); v.map(|x| x / l) };
            let left = [facing[2], facing[3], 0.0];
            let rh = 0.075 * size;
            let at = |p: [f32; 3], u: f32, back: f32, side: f32| [p[0] + left[0] * side - d[0] * back, p[1] + left[1] * side - d[1] * back, p[2] + u - d[2] * back];
            let dir = |u: f32, back: f32, side: f32| { let v = [left[0] * side - d[0] * back, left[1] * side - d[1] * back, u - d[2] * back]; let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6); v.map(|x| x / l) };
            let fur = colour(Part::Fur);
            let ears = f.shape.ears as f32 / 100.0;
            if ears > 0.0 && face.is_none() {
                // Long ears (a hare's) stand up straighter and closer
                // together, and are broader to the tip, so they still show
                // on a body a few pixels long.
                let long = ((ears - 1.6) / 0.6).clamp(0.0, 1.0);
                // Laid back when fleeing or asleep, pricked when alert. A
                // hare resting or frozen in its form lays its long ears flat
                // along its back; shorter ears (a deer's) stay up at rest.
                let up = match f.hint {
                    Hint::Flee | Hint::Sleep | Hint::Swim => 0.35,
                    Hint::Rest => 1.0 - 1.45 * long,
                    Hint::Alert | Hint::Display | Hint::Threat | Hint::Strike | Hint::Stalk => 1.3,
                    _ => 1.0,
                };
                let len = 0.07 * size * ears * (1.0 + 0.2 * long);
                // (Not on ears shorter than an art pixel, a leveret's: the
                // tips would be most of what shows of it.)
                let ear_tips = f.marks.iter().find(|m| m.0 == Mark::EarTips && (look == FigureLook::Current || len >= 0.7 * K)).map(|m| tone(m.1));
                // Laid flat, they lie close together along the back.
                let lay = if f.hint == Hint::Rest { long } else { 0.0 };
                let (back, spread, wide) = (0.6 - 0.35 * long + 0.5 * lay, (0.4 - 0.22 * long) * (1.0 - 0.75 * lay), 0.024 + 0.008 * long);
                for side in [1.0f32, -1.0] {
                    let base = at(h, 0.6 * rh, 0.3 * rh, side * 0.55 * rh);
                    let e = dir(up, back, side * spread);
                    let tip = [base[0] + e[0] * len, base[1] + e[1] * len, base[2] + e[2] * len];
                    let (mut thick, mut thin) = (wide * size * ears.sqrt(), (0.01 + 0.008 * long) * size * ears.sqrt());
                    // A hare's long ears no thinner than an art pixel shows.
                    if look != FigureLook::Current && long > 0.5 && len >= 0.7 * K { thick = thick.max(MIN_EAR); thin = thin.max(MIN_EAR) }
                    match ear_tips {
                        // The last quarter in the tips' colour; of a small held
                        // hare's, nearly half, so one always shows.
                        Some(c) => {
                            let from = if crouch >= 0.5 && drawn.small { 0.55 } else { 0.75 };
                            let part: [f32; 3] = std::array::from_fn(|k| base[k] + (tip[k] - base[k]) * from);
                            let r = thick + (thin - thick) * from;
                            // A hare's ears are pale at the edge and inside, drawn, or they
                            // are lost against dark ground.
                            let edge = match f.marks.iter().find(|m| m.0 == Mark::Belly) { Some(&(_, pale)) if crouch >= 0.5 && drawn.small => { let p = tone(pale); std::array::from_fn(|k| fur[k] + (p[k] * [1.0, 0.78, 0.55][k] - fur[k]) * 0.6) } _ => fur };
                            push(&mut out, base, part, thick, r, edge, edge, 0, [0.0; 4], [0.0; 3]);
                            push(&mut out, part, tip, r, thin, c, c, 0, [0.0; 4], [0.0; 3]);
                        }
                        None => push(&mut out, base, tip, thick, thin, fur, fur, 0, [0.0; 4], [0.0; 3]),
                    }
                }
            }
            let ant = f.shape.antlers as f32 / 100.0;
            if ant > 0.0 {
                let horn = colour(Part::Horn);
                let len = 0.2 * size * ant;
                for side in [1.0f32, -1.0] {
                    let base = at(h, 0.8 * rh, 0.15 * rh, side * 0.3 * rh);
                    let e = dir(1.0, 0.35, side * 0.45);
                    let tip = [base[0] + e[0] * len, base[1] + e[1] * len, base[2] + e[2] * len];
                    push(&mut out, base, tip, 0.018 * size, 0.01 * size, horn, horn, 0, [0.0; 4], [0.0; 3]);
                    // One forward tine from partway up.
                    let mid = std::array::from_fn::<f32, 3, _>(|i| base[i] + (tip[i] - base[i]) * 0.5);
                    let t = dir(0.6, -0.7, side * 0.1);
                    let tine = [mid[0] + t[0] * len * 0.4, mid[1] + t[1] * len * 0.4, mid[2] + t[2] * len * 0.4];
                    push(&mut out, mid, tine, 0.011 * size, 0.007 * size, horn, horn, 0, [0.0; 4], [0.0; 3]);
                }
            }
        }
        for &(at, letter) in face.iter().flatten() {
            let own = |m: Mark| f.marks.iter().find(|x| x.0 == m).map(|x| tone(x.1));
            let fur = own(Mark::Head).unwrap_or(colour(Part::Fur));
            let c = match letter {
                b'H' => own(Mark::Head).unwrap_or(colour(Part::Hair)),
                b'S' | b's' => { let c = own(Mark::Face).unwrap_or(colour(Part::Skin)); c.map(|v| v * if letter == b's' { 0.75 } else { 1.0 }) }
                b'K' => own(Mark::EarTips).unwrap_or(tone(crate::small_looks::BLACK)),
                b'L' => own(Mark::Legs).unwrap_or(fur),
                b'E' => fur.map(|v| v * (1.1 + 0.5 * toward)),
                b'D' => fur.map(|v| v * 0.35),
                b'N' => tone(crate::small_looks::BLACK),
                b'e' => fur.map(|v| v * 0.12),
                b'W' => own(Mark::Throat).or(own(Mark::Belly)).unwrap_or(tone(crate::small_looks::WHITE)),
                _ => fur.map(|v| v * (1.0 + 0.2 * toward)),
            };
            push(&mut out, at, at, PERCHED_DOT * art, PERCHED_DOT * art, c, c, 0, [0.0; 4], [0.0; 3]);
            // (Only hair is an edge, to catch the low sky's glow; and, the more
            // it turns from us, the fur along the top of an animal's head.)
            let top = || !face.iter().flatten().any(|d| (d.0[0] - at[0]).abs() < 0.01 * art && (d.0[1] - at[1]).abs() < 0.01 * art && (d.0[2] - at[2] - 0.5 * art).abs() < 0.01 * art);
            let edge = match letter { b'H' => 1.0, b'F' | b'E' if quad && top() => 1.0 - (toward / 0.65).min(1.0), _ => 0.0 };
            if let Some(b) = out.last_mut() { b.light[3] *= FACE_GLOW + (1.0 - FACE_GLOW) * edge }
        }
        // Marks: each a copy of the bones it lies on, drawing only its
        // patch, over the bone (same depth, drawn later, so it wins).
        // A four-legged animal's belly shows from this height as a strip a
        // fraction of a pixel deep: an art pixel would land on it only by
        // chance, a pale block that comes and goes.
        let no_belly = look != FigureLook::Current && quad;
        for &(mark, rgb) in &f.marks {
            if no_belly && mark == Mark::Belly { continue }
            // A fox's head has its white; what shows of its throat and bib
            // under it is a stray art pixel, blue in the shade.
            if face.is_some() && bushy && matches!(mark, Mark::Throat | Mark::Breast) { continue }
            // A small bird's head is one art pixel: all the head's colour,
            // to its front, with no room for a face or throat of another.
            if small_bird && (matches!(mark, Mark::Face | Mark::Throat) || flying && mark == Mark::Legs) { continue }
            let whole = small_bird && mark == Mark::Head;
            let c = tone(rgb);
            // (Over the face of an animal coming at us a white tip is a hat.)
            let c = if mark == Mark::TailTip { let fur = colour(Part::Fur); std::array::from_fn(|k| c[k] + (BEHIND_FACE * fur[k] - c[k]) * behind) } else { c };
            for &(i, lo, hi, toward, thr) in mark_patches(f.plan, mark) {
                if face.is_some() && (i == if quad { 4 } else { 2 } || quad && mark == Mark::Head) { continue }
                if mark == Mark::Legs && stockings && (far_leg(i) || matches!(i, 7 | 10 | 13 | 16)) { continue }
                let lo = if mark == Mark::Legs && stockings && matches!(i, 14 | 17) { 0.5 } else { lo };
                let Some(&(a, b, _, _, _)) = bones.get(i) else { continue };
                let (ra, rb) = radii[i];
                let (lo, hi) = if whole { (0.0, 1.0) } else { (lo, hi) };
                let dir = match toward {
                    Toward::Any => [0.0; 3],
                    Toward::Up => [0.0, 0.0, 1.0],
                    Toward::Down => [0.0, 0.0, -1.0],
                    Toward::Fwd => fwd,
                    Toward::Back => [-fwd[0], -fwd[1], 0.0],
                    Toward::FwdDown => [fwd[0] * 0.6, fwd[1] * 0.6, -0.8],
                };
                if mark == Mark::TailTip && drawn.small && bushy {
                    // One art pixel of it always in the light, over the rest: at
                    // a slant the whole tip fell in its own shade.
                    let at = on_grid(joints[fv_draw::quadruped::TAIL_TIP], art, radii[i].1);
                    push(&mut out, at, at, PERCHED_DOT * art, PERCHED_DOT * art, c, c, 0, [0.0; 4], [0.0; 3]);
                }
                if mark == Mark::Spots && drawn.small {
                    if i == 0 { for at in spots(&joints, radii[0].0.max(radii[0].1).max(radii[1].0).max(radii[1].1), art) { push(&mut out, at, at, PERCHED_DOT * art, PERCHED_DOT * art, c, c, 0, [0.0; 4], [0.0; 3]) } }
                    continue;
                }
                if mark == Mark::Spots {
                    // Each half of the trunk from its middle joint, so the
                    // pattern runs on across it.
                    let (a, b, ra, rb) = if i == 0 { (b, a, rb, ra) } else { (a, b, ra, rb) };
                    push(&mut out, joints[a], joints[b], ra, rb, c, c, PATCH | SPOTS, [lo, hi, thr, SPOT_CELLS * art], dir);
                    continue;
                }
                // Along the bone from `a`; for a ball, everywhere.
                push(&mut out, joints[a], joints[b], ra, rb, c, c, PATCH | if i == 4 && f.plan == Plan::Quadruped && !look.minimal() && eyed(look, ra) { SIDE_EYE } else { 0 } | if f.plan == Plan::Biped && i == 2 && !look.minimal() { EYES } else { 0 }, [lo, hi, thr, 1.0], dir);
            }
        }
    }
    let n = shadows.len();
    shadows.extend(out);
    (shadows, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fv_core::view::{ViewCell, ALL_FACES, SOLID};

    /// A head turns a few art pixels at a time: no picture of it is more than
    /// [`STEP`] of them from the next, all the way round, and however the head
    /// swings in its stride it doesn't flicker between them. A person's face
    /// shows to just past 57 degrees off straight at us.
    #[test]
    fn a_head_turns_a_few_pixels_at_a_time() {
        use fv_draw::{quadruped as Q, standin, Hint, Shape};
        // (My own choice of limit: a head is 7 to 24 of them.)
        const STEP: usize = 5;
        let art = 2.0 * K;
        let facing = |deg: f32| { let a = std::f32::consts::FRAC_PI_4 + deg.to_radians(); (a, [a.cos(), a.sin()]) };
        for (kin, size) in [(Head::Fox, 6.8), (Head::Hare, 5.8), (Head::HareEarsBack, 5.8), (Head::Deer, 6.0), (Head::Deer, 11.5), (Head::Fox, 3.4), (Head::Hare, 3.0), (Head::HareEarsBack, 3.0)] {
            let all = turns(kin, size * K);
            assert!(all.windows(2).all(|w| w[0].0 < w[1].0) && all[all.len() - 1].0 == 180.0);
            for w in all.windows(2) {
                let (a, b) = (w[0].1.concat(), w[1].1.concat());
                assert!(w[0].1.iter().chain(w[1].1).all(|r| r.len() == w[0].1[0].len()) && a.len() == b.len(), "{kin:?} {size}: from {} degrees, the pictures differ in size", w[0].0);
                let n = a.iter().zip(&b).filter(|(a, b)| a != b).count();
                assert!(n <= STEP, "{kin:?} {size}: {n} art pixels change at {} degrees", w[0].0);
            }
            // Looking left it is the same the other way round, so that the
            // first and the last picture have no side.
            for p in [all[0], all[all.len() - 1]] { if p.1[0].len() != 4 { for r in p.1 { assert!(r.iter().eq(r.iter().rev()), "{kin:?} {size}: {} has a side", p.0) } } }
            // (By tenths: a tie between two pictures needn't fall on a whole degree.)
            for deg in (-1_800..1_800).map(|d| d as f32 * 0.1) {
                let (a, fl) = facing(deg);
                let joints = standin::pose_shaped(Plan::Quadruped, [0.0; 3], a, size * K, Hint::Walk, 0.3, &Shape::default(), &|_, _| 0.0);
                let swung = |by: f32| {
                    let mut j = joints.clone();
                    let (s, c) = by.to_radians().sin_cos();
                    let (h, n) = (j[Q::HEAD], j[Q::SNOUT]);
                    let d = [n[0] - h[0], n[1] - h[1]];
                    j[Q::SNOUT] = [h[0] + d[0] * c - d[1] * s, h[1] + d[0] * s + d[1] * c, n[2]];
                    // (To the last bit: at the edge of a picture that decides.)
                    assert_eq!(seen_from(&j, fl).to_bits(), seen_from(&joints, fl).to_bits(), "{size}: {deg} degrees, its head swung {by}");
                    head(&j, fl, size * K, kin, true, true, art).map(|f| f.iter().map(|d| d.1).collect::<Vec<u8>>())
                };
                let still = swung(0.0);
                assert!(still.is_some(), "{size}: {deg} degrees");
                for by in [-15.0, -5.0, 5.0, 15.0] { assert_eq!(swung(by), still, "{size}: {deg} degrees, its head swung {by}") }
            }
        }
        // A songbird in the air. (The whole of it an art pixel up or down is no change.)
        for w in ALOFT.windows(2) {
            let apart = (-1..=1).map(|up| (-1..4).flat_map(|r| (0..5).map(move |c| (r, c))).filter(|&(r, c)| {
                let at = |p: &Turn, r: i32| if (0..3).contains(&r) { p.1[r as usize][c] } else { b'.' };
                at(&w[0], r) != at(&w[1], r + up)
            }).count()).min().unwrap();
            assert!(apart <= STEP && w[0].0 < w[1].0, "a songbird: {apart} art pixels change at {} degrees", w[0].0);
        }
        for deg in -70i32..=70 {
            let (a, fl) = facing(deg as f32);
            let joints = standin::pose_shaped(Plan::Biped, [0.0; 3], a, 17.0 * K, Hint::Walk, 0.3, &Shape::default(), &|_, _| 0.0);
            let face = face(&joints, fl, 17.0 * K, art);
            assert_eq!(face.is_some(), deg.abs() <= 56, "a person, {deg} degrees");
            // Hair over skin.
            let Some(face) = face else { continue };
            let up = |hair: bool| face.iter().filter(move |d| (d.1 == b'H') == hair).map(|d| d.0[2]);
            assert!(up(true).fold(f32::MIN, f32::max) > up(false).fold(f32::MIN, f32::max));
        }
    }

    /// Cover drawn as coarse blocks hides the sky as cells do.
    #[test]
    fn coarse_blocks_overhead_hide_the_sky() {
        let cells = |n: usize| View { nx: n, ny: n, nz: n, cells: vec![ViewCell::default(); n * n * n], colours: vec![], tick: 0, bodies: vec![], at: [0; 3], blocks: vec![], blocks_version: 0, tint: None, haze: vec![] };
        let block = |at: [i32; 3], size: u8, kind: u8| Block { at, size, faces: ALL_FACES, cell: ViewCell { kind, ..ViewCell::default() }, tint: [1.0; 3] };
        // A figure 17 cells tall, past the dense cells: only blocks there.
        let (at, joints) = ([42.5, 42.5, 8.0], [[42.5, 42.5, 25.0]]);
        let open = |b: &[Block]| sky_open(&cells(8), &[&Cover::new(b.iter())], &joints, at);
        assert_eq!(sky_open(&cells(8), &[], &joints, at), 1.0);
        assert_eq!(open(&[]), 1.0);
        // The ground it stands on, and a wall it stands beside.
        assert_eq!(open(&[block([40, 40, 0], 8, SOLID)]), 1.0);
        assert!((open(&[block([44, 40, 32], 4, SOLID)]) - 1.0).abs() < 1e-6);
        // A roof over it, over one side of it, and a leafy crown.
        assert_eq!(open(&[block([40, 40, 32], 8, SOLID)]), 0.0);
        assert!((open(&[block([43, 40, 32], 4, SOLID)]) - 6.0 / 9.0).abs() < 1e-6);
        let leaves = open(&[block([40, 40, 32], 4, POROUS)]);
        assert!((leaves - 0.6f32.powi(8)).abs() < 0.01, "{leaves}");
        // Two groups: either's roof counts.
        let (far, roof) = (Cover::new([block([0, 0, 40], 8, SOLID)].iter()), Cover::new([block([40, 40, 40], 8, SOLID)].iter()));
        assert_eq!(sky_open(&cells(8), &[&far, &roof], &joints, at), 0.0);
        // The same roof as cells.
        let mut v = cells(48);
        for y in 40..48 { for x in 40..48 { v.cells[(32 * 48 + y) * 48 + x].kind = SOLID } }
        assert_eq!(sky_open(&v, &[], &joints, at), 0.0);
    }

    /// A figure the fire can't see takes no warm side from it: a fire, a
    /// wall one cell thick and a figure behind it (the ground round it
    /// warm all the same) gets no highlight; without the wall it does; a
    /// low wall hiding the glow but not the flames over it lets part
    /// through; the fire's own hearth stones hide nothing, but a wall as
    /// close does; and an eave hiding only the flames' top hides a third.
    #[test]
    fn a_wall_between_figure_and_fire_hides_its_warm_side() {
        let (n, nz, at) = (40usize, 24usize, [100, 200, 0]);
        let ground = || {
            let mut v = View { nx: n, ny: n, nz, cells: vec![ViewCell::default(); n * n * nz], colours: vec![], tick: 0, bodies: vec![], at, blocks: vec![], blocks_version: 0, tint: None, haze: vec![] };
            for z in 0..3 { for y in 0..n { for x in 0..n { v.cells[(z * n + y) * n + x].kind = SOLID } } }
            v
        };
        let wall = |v: &mut View, x: usize, top: usize| { for z in 3..top { for y in 0..n { v.cells[(z * n + y) * n + x].kind = SOLID } } };
        // The fire's glowing column (world cells) 1 m from a person standing
        // 1.7 m tall; the ground's light round them warm.
        let fires = [([at[0] as f32 + 5.5, at[1] as f32 + 20.5, 3.5], [1.0, 0.45, 0.1])];
        let joints = [[115.5, 220.5, 3.0], [115.5, 220.5, 11.0], [115.6, 220.4, 20.0]];
        let light = [1.0, 0.7, 0.4];
        let open = ground();
        let (lit, warm) = fire_toward(&open, &fires, &joints, light);
        assert!(lit[3] > 0.9 && lit[0] < -0.7, "in the open it faces the fire: {lit:?}");
        assert!(warm[2] < light[2]);
        let mut walled = ground();
        wall(&mut walled, 10, 21);
        assert_eq!(fire_toward(&walled, &fires, &joints, light), ([0.0; 4], light), "behind the wall: no warm side");
        let mut low = ground();
        wall(&mut low, 10, 10);
        let (part, _) = fire_toward(&low, &fires, &joints, light);
        assert!(part[3] > 0.2 && part[3] < lit[3] - 0.2, "a low wall hides part: {} of {}", part[3], lit[3]);
        // Hearth stones, the one toward the figure as tall as the glow's ray
        // passes (z 3..6: it crosses cell z 5 within 30 cm of the fire, and
        // a taller stone would hide it 32 cm out, past the hearth).
        let mut hearth = ground();
        for (x, top) in [(4, 5), (7, 6)] { for z in 3..top { hearth.cells[(z * n + 20) * n + x].kind = SOLID } }
        let (glow_at, chest) = ([5.5, 20.5, 3.5], [15.533, 20.467, 0.5 * (34.0 / 3.0 + 20.0)]);
        assert!(!clear_line(&hearth, glow_at, chest, 0.0, 7.5), "the stone stands in the glow's way");
        assert_eq!(fire_toward(&hearth, &fires, &joints, light), (lit, warm), "the hearth's own stones");
        // A wall where that stone stands hides the fire all the same.
        let mut close = ground();
        wall(&mut close, 7, 21);
        assert_eq!(fire_toward(&close, &fires, &joints, light), ([0.0; 4], light), "a wall by the fire");
        // An eave (a slab one cell thick, 1 m above the ground, 0.25 to 0.65 m out
        // from the fire) hides the flames' top but neither the glow nor the
        // flames 0.4 m up: a part share, not none.
        let mut eave = ground();
        for x in 8..12 { for y in 0..n { eave.cells[(13 * n + y) * n + x].kind = SOLID } }
        let near = super::super::FIRE_NEAR_CLEAR;
        assert!(!clear_line(&eave, [5.5, 20.5, 11.5], chest, near, 7.5) && clear_line(&eave, glow_at, chest, near, 7.5), "the eave hides only the top");
        assert_eq!(fire_seen(&eave, fires[0].0, [at[0] as f32 + chest[0], at[1] as f32 + chest[1], chest[2]]), 2.0 / 3.0);
        let (under, _) = fire_toward(&eave, &fires, &joints, light);
        assert!((under[3] - lit[3] * 2.0 / 3.0).abs() < 1e-4, "under the eave, two rays of three: {} of {}", under[3], lit[3]);
        // The other way round, and out past the view's edge: still lit.
        let back = [[at[0] as f32 + 5.5, at[1] as f32 + 20.5, 3.5], [at[0] as f32 + 15.5, at[1] as f32 + 20.5, 20.0]];
        assert_eq!(fire_seen(&open, back[1], back[0]), 1.0);
        assert_eq!(fire_seen(&walled, back[1], back[0]), 0.0);
        assert_eq!(fire_seen(&open, [at[0] as f32 - 20.5, at[1] as f32 + 20.5, 3.5], back[1]), 1.0);
    }

    /// A fire far below a figure, down a cliff, lights no side of it, nor
    /// is it seen through the rock: past `FIRE_REACH` up or down it isn't
    /// counted (the line to it, over 4 × that long, isn't walked). Within
    /// reach below, out past the cliff's edge in plain sight, it is.
    #[test]
    fn a_fire_far_down_a_cliff_lights_no_side() {
        let (n, nz) = (8usize, 260usize);
        let mut v = View { nx: n, ny: n, nz, cells: vec![ViewCell::default(); n * n * nz], colours: vec![], tick: 0, bodies: vec![], at: [0, 0, 0], blocks: vec![], blocks_version: 0, tint: None, haze: vec![] };
        // A cliff 24 m tall over x < 4; the figure on its top at x 2.5.
        for z in 0..240 { for y in 0..n { for x in 0..4 { v.cells[(z * n + y) * n + x].kind = SOLID } } }
        let joints = [[2.5, 4.5, 240.0], [2.5, 4.5, 248.0], [2.5, 4.5, 257.0]];
        let light = [1.0, 0.7, 0.4];
        // At the cliff's foot: the line to it runs through the rock.
        let deep = [([6.5, 4.5, 13.5], [1.0, 0.45, 0.1])];
        assert_eq!(fire_toward(&v, &deep, &joints, light), ([0.0; 4], light));
        // 2 m below the edge, out from it.
        let ledge = [([6.5, 4.5, 230.0], [1.0, 0.45, 0.1])];
        assert!(fire_toward(&v, &ledge, &joints, light).0[3] > 0.5);
    }

    /// On ground drawn as coarse blocks (no dense cell under it), an animal
    /// takes the light of the ground under all its feet, not of the one
    /// dark speck between tufts its lowest hoof is over: so it doesn't go
    /// black from one step to the next (WO35's film of a roe, 1 Jan).
    #[test]
    fn an_animal_on_coarse_ground_takes_the_light_under_all_its_feet() {
        let (n, nz) = (64usize, 24usize);
        let v = View { nx: n, ny: n, nz, cells: vec![ViewCell::default(); n * n * nz], colours: vec![], tick: 0, bodies: vec![], at: [0; 3], blocks: vec![], blocks_version: 0, tint: None, haze: vec![] };
        let f = Figure { plan: Plan::Quadruped, hint: fv_draw::Hint::Stand, at: [32.0, 32.0, 3.0], size: 12.0 * K, ..Figure::default() };
        let joints = fv_draw::standin::pose(&f);
        let low = joints.iter().fold(f32::MAX, |m, p| m.min(p[2]));
        let lowest = joints.iter().find(|p| p[2] == low).unwrap();
        let dark = [[lowest[0].floor() as i32, lowest[1].floor() as i32], [32, 32]];
        // (Ground lit 1 everywhere but two columns, lit nothing: under the
        // lowest hoof, and under her middle, where the light was taken.)
        let under = |p: [f32; 3]| Some(if dark.contains(&[p[0].floor() as i32, p[1].floor() as i32]) { [0.0; 3] } else { [1.0; 3] });
        let l = light_near_or(&v, &[], &f, &joints, [0.5; 3], &under);
        assert!(l[0] > 0.8, "a deer over one dark speck takes {l:?}, the ground round her lit 1");
    }

    /// One standing or lying in long grass takes the grass's light, not
    /// the scene's mean. (Standing, its feet among the tufts, every column
    /// round them began inside a tuft and was passed over as the unlit
    /// inside of a block.)
    #[test]
    fn one_in_long_grass_takes_the_grass_light() {
        let (n, nz) = (24usize, 12usize);
        let mut v = View { nx: n, ny: n, nz, cells: vec![ViewCell::default(); n * n * nz], colours: vec![], tick: 0, bodies: vec![], at: [0; 3], blocks: vec![], blocks_version: 0, tint: None, haze: vec![] };
        // Soil to z 3, grass three cells tall on it.
        for z in 0..nz { for y in 0..n { for x in 0..n {
            let c = &mut v.cells[(z * n + y) * n + x];
            if z < 3 { c.kind = SOLID; c.light = if z == 2 { [0.5; 3] } else { [0.0; 3] } }
            else if z < 6 { c.kind = POROUS; c.light = [1.0; 3] }
        }}}
        for hint in [fv_draw::Hint::Stand, fv_draw::Hint::Sleep] {
            let f = Figure { plan: Plan::Biped, hint, at: [12.0, 12.0, 3.0], size: 17.0 * K, ..Figure::default() };
            let l = light_near(&v, &[], &f, &fv_draw::standin::pose(&f), [0.01; 3]);
            assert_eq!(l, [1.0; 3], "{hint:?} in the grass: {l:?}");
        }
    }

    /// One lying in a heap by a wall takes steady light: its lowest joint
    /// swaps between a hand by the wall's foot and a foot a few cells
    /// out, a few millimetres apart, and the light it takes barely moves.
    /// (Taken round the lowest joint alone, it went from 0.6 by the wall
    /// to 1.0 away from it.)
    #[test]
    fn one_lying_by_a_wall_takes_steady_light() {
        let (n, nz) = (20usize, 10usize);
        let mut v = View { nx: n, ny: n, nz, cells: vec![ViewCell::default(); n * n * nz], colours: vec![], tick: 0, bodies: vec![], at: [0; 3], blocks: vec![], blocks_version: 0, tint: None, haze: vec![] };
        // Lit ground to z 3; a wall, dark inside, over x < 2 to z 9.
        for z in 0..nz { for y in 0..n { for x in 0..n {
            let c = &mut v.cells[(z * n + y) * n + x];
            if z < 3 { c.kind = SOLID; c.light = if z == 2 { [1.0; 3] } else { [0.0; 3] } }
            else if x < 2 { c.kind = SOLID }
        }}}
        let f = Figure { hint: fv_draw::Hint::Rest, ..Figure::default() };
        // A hand at the wall's foot, a foot out from it, and the rest of
        // the heap a little higher, between them.
        let heap = |hand: f32, foot: f32| [[2.5, 10.5, hand], [7.5, 10.5, foot], [4.5, 10.5, 3.6], [5.5, 10.6, 4.2], [3.5, 10.4, 4.6]];
        let by_wall = light_near(&v, &[], &f, &heap(3.000, 3.004), [0.5; 3]);
        let away = light_near(&v, &[], &f, &heap(3.004, 3.000), [0.5; 3]);
        assert!((by_wall[0] - away[0]).abs() < 0.02, "by the wall {by_wall:?}, away {away:?}");
        // Standing (one foot well below the rest): its foot's columns only.
        let standing = [[7.5, 10.5, 3.0], [7.5, 10.5, 8.0], [7.5, 10.5, 12.0]];
        assert_eq!(light_near(&v, &[], &f, &standing, [0.5; 3]), [1.0; 3]);
        // A hand by the wall rising out of the band, a little at a time
        // (the rest of the body away from it): the light changes smoothly,
        // with no step as it crosses LOW_BAND.
        let rising = |h: f32| light_near(&v, &[], &f, &[[2.5, 10.5, 3.0 + h], [9.5, 10.5, 3.0], [9.5, 12.5, 3.2]], [0.5; 3])[0];
        let mut last = rising(0.0);
        for k in 1..=60 {
            let now = rising(k as f32 * 0.05);
            assert!((now - last).abs() < 0.06, "the hand {:.2} cells up: {last:.3} to {now:.3}", k as f32 * 0.05);
            last = now;
        }
    }

    /// WO24: a body going over a block's edge, its lowest joints hanging in
    /// the air against the block's side, below its top: the columns round
    /// them begin inside the block, and its unlit inside isn't the light
    /// it is in (it drew nearly black, the ground round it lit).
    #[test]
    fn one_hanging_off_a_block_is_not_lit_by_its_inside() {
        let (n, nz) = (20usize, 16usize);
        let mut v = View { nx: n, ny: n, nz, cells: vec![ViewCell::default(); n * n * nz], colours: vec![], tick: 0, bodies: vec![], at: [0; 3], blocks: vec![], blocks_version: 0, tint: None, haze: vec![] };
        // Lit ground to z 3; a 1 m block over x < 10 to z 12, its top lit,
        // its inside dark.
        for z in 0..nz { for y in 0..n { for x in 0..n {
            let c = &mut v.cells[(z * n + y) * n + x];
            if z < 3 { c.kind = SOLID; c.light = if z == 2 { [1.0; 3] } else { [0.0; 3] } }
            else if x < 10 && z <= 12 { c.kind = SOLID; c.light = if z == 12 { [1.0; 3] } else { [0.0; 3] } }
        }}}
        let f = Figure { hint: fv_draw::Hint::Rest, ..Figure::default() };
        // Hips on the block's edge, legs hanging down its side.
        let hanging = [[9.6, 10.5, 13.0], [10.3, 10.5, 10.0], [10.4, 10.5, 9.6], [10.3, 11.0, 9.7]];
        let l = light_near(&v, &[], &f, &hanging, [0.8; 3]);
        assert!(l[0] > 0.5, "hanging off the block: {l:?}");
    }

    /// The low sky's glow on the figures: none by day or at night, full
    /// from just below the horizon to 10° up, and no dip in between.
    #[test]
    fn dusk_glow_is_for_a_low_sun_only() {
        for e in [-18.0, -6.0, 25.0, 41.3, 90.0] { assert_eq!(dusk_glow(e), 0.0, "{e}°") }
        for e in [-2.0, 0.0, 5.0, 8.5, 10.0] { assert_eq!(dusk_glow(e), 1.0, "{e}°") }
        assert!(dusk_glow(-3.0) > 0.5);
        let mut last = 0.0;
        for i in -60..=-20 { let g = dusk_glow(i as f32 / 10.0); assert!(g >= last); last = g }
        for i in 100..=250 { let g = dusk_glow(i as f32 / 10.0); assert!(g <= last); last = g }
    }
}
