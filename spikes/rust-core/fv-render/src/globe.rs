//! The planet drawn as a globe (decision 20.9; R10 step 1, view only).
//!
//! - [`cube`]: the cube-sphere data type: 6 faces × N × N cells on the
//!   equiangular map, cell ↔ unit vector, latitude and longitude,
//!   neighbours across face edges, cell solid angles.
//! - [`standin`]: a stand-in planet (continents, biomes, ice, clouds) until
//!   the cube planet spike (WO18c) writes real fields.
//! - [`GlobeRenderer`]: a wgpu pipeline of its own. One fragment pass draws
//!   the ball into a small native image: each pixel's ray hits the unit
//!   sphere, the hit point picks the nearest cell of its cube face (so
//!   cells show as pixel-art squares close up), and the cell's colour,
//!   relief, cloud and town lights are lit by the sun at the pixel's own
//!   sphere normal (a smooth terminator) in steps of a third
//!   of a stop, as fv-render's world is. A second pass scales it up by a
//!   whole number and draws a dark outline round the ball.
//!
//! Why a fragment shader on a full-screen triangle rather than a mesh: the
//! ball is a quadric, so a ray–sphere hit per pixel is exact (no
//! tessellation, no seams where face meshes meet), the cube structure is
//! just which face's texture layer a direction reads, and it needs nothing
//! beyond WebGL2 (texture arrays, `textureLoad`, no compute, no storage
//! buffers), so the same code runs in a browser. Cell colours are baked on
//! the CPU from the fields (palette, snow, relief), so changing the palette
//! needs no shader change and the shader stays small.

pub mod cube;
pub mod noise;
pub mod standin;

use bytemuck::{Pod, Zeroable};
use cube::{CubePlanet, Grid, Surface, SIDES, Side};

/// How the globe is seen.
#[derive(Copy, Clone, Debug)]
pub struct GlobeView {
    /// The longitude and latitude (degrees) at the centre of the ball.
    pub lon: f64,
    pub lat: f64,
    /// Turn the picture (degrees, anticlockwise), e.g. 23.4 to show the
    /// axial tilt against the orbit.
    pub roll: f64,
    /// Ball radius in native pixels.
    pub radius: f32,
    /// Where the ball's centre sits, as a share of the native image (0.5, 0.5 = middle).
    pub centre: [f32; 2],
    /// The sun: the longitude below it (degrees), and its declination
    /// (degrees; ±23.4 at the solstices for Earth's tilt).
    pub sun_lon: f64,
    pub sun_lat: f64,
    /// Tint the six faces and mark their edges and the 8 corners.
    pub debug_faces: bool,
    /// Draw each cell's outline (for close-ups).
    pub grid_lines: bool,
}

impl Default for GlobeView {
    fn default() -> Self {
        GlobeView { lon: 0.0, lat: 15.0, roll: 0.0, radius: 100.0, centre: [0.5, 0.5], sun_lon: -55.0, sun_lat: 0.0, debug_faces: false, grid_lines: false }
    }
}

/// The sun's declination (degrees) on day `day` of a 365-day year with
/// axial tilt `tilt` (degrees); day 0 is the northern spring equinox.
pub fn declination(day: f64, tilt: f64) -> f64 { tilt * (2.0 * std::f64::consts::PI * day / 365.0).sin() }

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct Globals {
    rot_x: [f32; 4],
    rot_y: [f32; 4],
    rot_z: [f32; 4],
    sun: [f32; 4],
    ball: [f32; 4],
    size: [u32; 4],
    mode: [u32; 4],
    light: [f32; 4],
    outline: [f32; 4],
}

/// The palette (sRGB): one colour per surface, muted like fv-render's.
pub fn surface_colour(s: Surface) -> [u8; 3] {
    match s {
        Surface::Ocean => [0x1e, 0x3d, 0x63],
        Surface::Shallow => [0x2d, 0x66, 0x80],
        Surface::SeaIce => [0xc6, 0xd4, 0xdc],
        Surface::IceSheet => [0xe6, 0xec, 0xef],
        Surface::Tundra => [0x7c, 0x7a, 0x5c],
        Surface::Boreal => [0x33, 0x50, 0x36],
        Surface::Grass => [0x74, 0x8c, 0x40],
        Surface::Forest => [0x3e, 0x6a, 0x2e],
        Surface::Rainforest => [0x2b, 0x58, 0x24],
        Surface::Savanna => [0xa3, 0x93, 0x4f],
        Surface::Desert => [0xc8, 0xab, 0x76],
        Surface::Rock => [0x7c, 0x6f, 0x63],
        Surface::Snow => [0xe9, 0xed, 0xef],
    }
}

/// Bake the per-cell textures: colour + material, and relief + lights.
fn bake(p: &CubePlanet) -> (Vec<u8>, Vec<u8>) {
    let g = p.grid;
    let k = g.cells();
    let mut surf = vec![0u8; k * 4];
    let mut rel = vec![0u8; k * 4];
    for idx in 0..k {
        let c = g.cell(idx);
        let s = p.surface[idx];
        let h = p.height[idx];
        let mut col = surface_colour(s).map(|x| x as f32);
        // Deeper sea is darker; land brightens a little with height.
        if s == Surface::Ocean {
            let t = ((-h - 200.0) / 4800.0).clamp(0.0, 1.0);
            col = col.map(|x| x * (1.12 - 0.35 * t));
        } else if !s.is_water() && s != Surface::IceSheet && s != Surface::Snow {
            col = col.map(|x| x * (0.95 + 0.12 * (h / 3000.0).clamp(0.0, 1.0)));
        }
        // A little per-cell grain, as in the voxel sprites.
        let grain = noise::hash01(0xC0FFEE, c.face as i64, c.i as i64, c.j as i64) as f32;
        let gk = if s.is_water() { 0.025 } else { 0.06 };
        col = col.map(|x| x * (1.0 - gk + 2.0 * gk * grain));
        let mat = match s {
            Surface::Ocean | Surface::Shallow => 0u8,
            Surface::SeaIce | Surface::IceSheet | Surface::Snow => 1,
            _ => 2,
        };
        surf[idx * 4..idx * 4 + 4].copy_from_slice(&[col[0].clamp(0.0, 255.0) as u8, col[1].clamp(0.0, 255.0) as u8, col[2].clamp(0.0, 255.0) as u8, mat]);
        // Relief: the height gradient along the face's i and j, in metres
        // per cell, exaggerated (a cell is ~100 km; real slopes would vanish).
        let land = |x: f32| x.max(0.0);
        let hn = |sd: Side| land(p.height[g.index(g.neighbour(c, sd))]);
        let (gi, gj) = if s.is_water() { (0.0, 0.0) } else {
            ((hn(SIDES[0]) - hn(SIDES[1])) * 0.5, (hn(SIDES[2]) - hn(SIDES[3])) * 0.5)
        };
        let k_relief = 1.0 / 2500.0 * (g.n as f32 / 128.0);
        let enc = |x: f32| ((x * k_relief).clamp(-0.5, 0.5) * 0.5 + 0.5) * 255.0;
        rel[idx * 4..idx * 4 + 4].copy_from_slice(&[enc(gi) as u8, enc(gj) as u8, (p.lights[idx].clamp(0.0, 1.0) * 255.0) as u8, 0]);
    }
    (surf, rel)
}

struct Planet {
    n: u32,
    surf: wgpu::Texture,
    relief: wgpu::Texture,
    cloud: wgpu::Texture,
}

pub struct GlobeRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    scale: u32,
    out_format: wgpu::TextureFormat,
    globals: wgpu::Buffer,
    globe_layout: wgpu::BindGroupLayout,
    up_layout: wgpu::BindGroupLayout,
    globe_pipe: wgpu::RenderPipeline,
    up_pipe: wgpu::RenderPipeline,
    native: wgpu::Texture,
    planet: Option<Planet>,
    target: Option<wgpu::Texture>,
    /// Exposure (× linear light), ambient light on the night side, light
    /// steps per stop, cloud opacity.
    pub exposure: f32,
    pub ambient: f32,
    pub light_steps: f32,
    pub cloud_opacity: f32,
}

const NATIVE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const OUTLINE: [u8; 3] = [0x1b, 0x15, 0x20];

impl GlobeRenderer {
    /// A globe renderer on a device the caller already has. Native image
    /// `width`×`height`, shown `scale` times larger in `out_format`.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, width: u32, height: u32, scale: u32, out_format: wgpu::TextureFormat) -> GlobeRenderer {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("globe"),
            source: wgpu::ShaderSource::Wgsl(include_str!("globe/globe.wgsl").into()),
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globe globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let tex = |binding: u32, dim: wgpu::TextureViewDimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: dim, multisampled: false },
            count: None,
        };
        let arr = wgpu::TextureViewDimension::D2Array;
        let globe_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globe"),
            entries: &[uniform, tex(1, arr), tex(2, arr), tex(3, arr)],
        });
        let up_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globe up"),
            entries: &[uniform, tex(4, wgpu::TextureViewDimension::D2)],
        });
        let pipe = |layout: &wgpu::BindGroupLayout, entry: &str, format: wgpu::TextureFormat| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(layout)], immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let globe_pipe = pipe(&globe_layout, "fs_globe", NATIVE_FORMAT);
        let up_pipe = pipe(&up_layout, "fs_up", out_format);
        let native = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("globe native"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: NATIVE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        GlobeRenderer {
            device, queue, width, height, scale, out_format, globals, globe_layout, up_layout, globe_pipe, up_pipe, native,
            planet: None, target: None, exposure: 1.6, ambient: 0.025, light_steps: 3.0, cloud_opacity: 1.0,
        }
    }

    /// A globe renderer with its own device and an offscreen image (native only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless(width: u32, height: u32, scale: u32) -> Result<GlobeRenderer, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        })).map_err(|e| format!("no GPU adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("globe"),
            required_limits: wgpu::Limits::downlevel_webgl2_defaults(),
            ..Default::default()
        })).map_err(|e| format!("no GPU device: {e}"))?;
        let mut r = GlobeRenderer::new(device, queue, width, height, scale, wgpu::TextureFormat::Rgba8Unorm);
        r.target = Some(r.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("globe output"),
            size: wgpu::Extent3d { width: width * scale, height: height * scale, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }));
        Ok(r)
    }

    pub fn device(&self) -> &wgpu::Device { &self.device }
    pub fn queue(&self) -> &wgpu::Queue { &self.queue }
    /// The output image's size in pixels.
    pub fn output_size(&self) -> (u32, u32) { (self.width * self.scale, self.height * self.scale) }

    fn layers(&self, n: u32, format: wgpu::TextureFormat, label: &str) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
        })
    }

    fn upload(&self, t: &wgpu::Texture, n: u32, bytes_per_texel: u32, data: &[u8]) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * bytes_per_texel), rows_per_image: Some(n) },
            wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 6 },
        );
    }

    /// Show this planet: bakes its colours and relief, uploads them and
    /// its clouds.
    pub fn set_planet(&mut self, p: &CubePlanet) {
        let n = p.grid.n;
        if self.planet.as_ref().map(|q| q.n) != Some(n) {
            self.planet = Some(Planet {
                n,
                surf: self.layers(n, wgpu::TextureFormat::Rgba8Unorm, "globe surface"),
                relief: self.layers(n, wgpu::TextureFormat::Rgba8Unorm, "globe relief"),
                cloud: self.layers(n, wgpu::TextureFormat::R8Unorm, "globe cloud"),
            });
        }
        let (surf, rel) = bake(p);
        let pl = self.planet.as_ref().unwrap();
        self.upload(&pl.surf, n, 4, &surf);
        self.upload(&pl.relief, n, 4, &rel);
        self.set_clouds(&p.cloud);
    }

    /// Replace the cloud field only (0–1 per cell, [`Grid::index`] order).
    pub fn set_clouds(&mut self, cloud: &[f32]) {
        let pl = self.planet.as_ref().expect("set_planet first");
        assert_eq!(cloud.len(), Grid::new(pl.n).cells());
        let bytes: Vec<u8> = cloud.iter().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
        self.upload(&pl.cloud, pl.n, 1, &bytes);
    }

    fn globals(&self, v: &GlobeView) -> Globals {
        // View → planet: start with the view looking at (lon, lat) with
        // north up, then roll the picture.
        let (lon, lat, roll) = (v.lon.to_radians(), v.lat.to_radians(), v.roll.to_radians());
        let z = cube::from_lat_lon(lat, lon);
        let east = [-lon.sin(), lon.cos(), 0.0];
        let north = cube::cross(z, east);
        let (c, s) = (roll.cos(), roll.sin());
        // Rolling the picture anticlockwise by `roll` turns the view's axes
        // clockwise against the planet.
        let x = [east[0] * c + north[0] * s, east[1] * c + north[1] * s, east[2] * c + north[2] * s];
        let y = [north[0] * c - east[0] * s, north[1] * c - east[1] * s, north[2] * c - east[2] * s];
        let sun = cube::from_lat_lon(v.sun_lat.to_radians(), v.sun_lon.to_radians());
        let f = |a: [f64; 3]| [a[0] as f32, a[1] as f32, a[2] as f32, 0.0];
        let n = self.planet.as_ref().map(|p| p.n).unwrap_or(1);
        let mut out = [0.0f32; 4];
        for (o, x) in out.iter_mut().zip(OUTLINE) { *o = x as f32 / 255.0 }
        out[3] = if self.out_format.remove_srgb_suffix() != self.out_format { 1.0 } else { 0.0 };
        Globals {
            rot_x: f(x), rot_y: f(y), rot_z: f(z), sun: f(sun),
            ball: [v.centre[0] * self.width as f32, v.centre[1] * self.height as f32, v.radius, (v.radius * 0.035).max(2.0)],
            size: [self.width, self.height, n, self.scale],
            mode: [(v.debug_faces as u32) | ((v.grid_lines as u32) << 1), 1, 0, 0],
            light: [self.exposure, self.ambient, self.light_steps, self.cloud_opacity],
            outline: out,
        }
    }

    /// Draw the globe into `target` (an image of [`Self::output_size`] in this renderer's format).
    pub fn draw(&mut self, v: &GlobeView, target: &wgpu::TextureView) {
        let pl = self.planet.as_ref().expect("set_planet first");
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&self.globals(v)));
        let av = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let globe_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globe"),
            layout: &self.globe_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&av(&pl.surf)) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&av(&pl.relief)) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&av(&pl.cloud)) },
            ],
        });
        let native_view = self.native.create_view(&Default::default());
        let up_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globe up"),
            layout: &self.up_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&native_view) },
            ],
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        for (view, pipe, group) in [(&native_view, &self.globe_pipe, &globe_group), (target, &self.up_pipe, &up_group)] {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
    }

    /// Draw and wait for the GPU, without reading back (for timing).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn draw_and_wait(&mut self, v: &GlobeView) {
        let target = self.target.clone().expect("a headless renderer");
        self.draw(v, &target.create_view(&Default::default()));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
    }

    /// Draw and read the image back: RGBA8, rows top to bottom (headless only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render(&mut self, v: &GlobeView) -> Vec<u8> {
        let target = self.target.clone().expect("render() needs a headless renderer");
        self.draw(v, &target.create_view(&Default::default()));
        let (w, h) = self.output_size();
        let row = w * 4;
        let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globe readback"),
            size: (padded * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback buffer"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
        let data = slice.get_mapped_range().expect("read mapped buffer");
        let mut px = Vec::with_capacity((row * h) as usize);
        for y in 0..h as usize { px.extend_from_slice(&data[y * padded as usize..y * padded as usize + row as usize]) }
        drop(data);
        buffer.unmap();
        px
    }
}
