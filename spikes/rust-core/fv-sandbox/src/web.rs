//! The page-facing screen (WebAssembly only).

use crate::living::{compose_living, decode_living};
use crate::{compose_world, decode_frame, pick, turn_xy, unturn_dir, unturn_xy, Blocks};
use fv_core::view::View;
use fv_render::{Camera, Renderer};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// A clock that never steps back (for the frame in flight).
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn perf_now() -> f64;
}

fn err(e: impl std::fmt::Display) -> JsError { JsError::new(&e.to_string()) }

#[wasm_bindgen]
pub struct Screen {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    backend: String,
    prev: Option<View>,
    next: Option<View>,
    /// The world's size in cells, and a valley's coarse blocks (patched as
    /// they change), and for which (blocks version, turns, tint) the last
    /// frame's turned blocks were made.
    world: [usize; 3],
    blocks: Blocks,
    /// The turns and tint the renderer's kept bricks were turned for.
    blocks_drawn: Option<(u8, bool)>,
    /// Tint everything by its level.
    tint: bool,
    /// What was last drawn (turned), and where, for picking.
    last: Option<(View, [u32; 2], [i32; 3], u32, u8)>,
    /// The living things of the last two ticks (figures blend between them).
    living_prev: Option<fv_draw::Living>,
    living_next: Option<fv_draw::Living>,
    /// Counts the views pushed: with the turns and tint, the key of the
    /// view drawn, which is made (and its sprites) only when that changes.
    view_seq: u64,
    drawn_key: Option<u64>,
    /// The sky the world is lit by, as the worker last sent it (for the
    /// renderer's light, WO28's lighting pass).
    sky: Option<fv_core::rad::Sky>,
    /// The last frame's GPU work is still running (and since when, ms):
    /// a new frame waits for it, so frames never queue up behind a slow
    /// GPU and hold up the page.
    in_flight: std::sync::Arc<std::sync::atomic::AtomicBool>,
    submitted_at: f64,
}

/// Open a screen on a canvas: WebGPU when the browser can, else WebGL2.
#[wasm_bindgen]
pub async fn open_screen(canvas: web_sys::HtmlCanvasElement, webgl_only: bool) -> Result<Screen, JsError> {
    // A panic here shows in the browser only as "unreachable": log its
    // message first, so a crash says what went wrong.
    std::panic::set_hook(Box::new(|p| web_sys::console::error_1(&format!("screen panicked: {p}").into())));
    let (w, h) = (canvas.width().max(1), canvas.height().max(1));
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = if webgl_only { wgpu::Backends::GL } else { wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL };
    let instance = wgpu::util::new_instance_with_webgpu_detection(desc).await;
    let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(err)?;
    let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: Some(&surface),
        ..Default::default()
    }).await.map_err(|e| err(format!("no GPU adapter: {e}")))?;
    let info = adapter.get_info();
    let backend = format!("{:?}", info.backend);
    let limits = if info.backend == wgpu::Backend::Gl { wgpu::Limits::downlevel_webgl2_defaults() } else { wgpu::Limits::downlevel_defaults() }.using_resolution(adapter.limits());
    let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { label: Some("fv-sandbox"), required_limits: limits, ..Default::default() }).await.map_err(|e| err(format!("no GPU device: {e}")))?;
    let mut config = surface.get_default_config(&adapter, w, h).ok_or_else(|| err("the canvas can't be drawn on"))?;
    // fv-render encodes sRGB itself when the target isn't an sRGB format;
    // either works. Keep the browser's preferred format.
    config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
    let caps = surface.get_capabilities(&adapter);
    if !caps.alpha_modes.contains(&config.alpha_mode) { config.alpha_mode = caps.alpha_modes[0] }
    surface.configure(&device, &config);
    let renderer = Renderer::new(device.clone(), queue.clone(), w, h, config.format);
    Ok(Screen { surface, config, device, queue, renderer, backend, prev: None, next: None, world: [1; 3], blocks: Blocks::default(), blocks_drawn: None, tint: false, last: None, living_prev: None, living_next: None, view_seq: 0, drawn_key: None, sky: None, in_flight: Default::default(), submitted_at: 0.0 })
}

#[wasm_bindgen]
impl Screen {
    /// Tint by level (10 cm, 40 cm, not resident) or not.
    pub fn set_tint(&mut self, on: bool) { self.tint = on }

    /// "BrowserWebGpu" or "Gl".
    pub fn backend(&self) -> String { self.backend.clone() }

    /// The canvas changed size (in device pixels).
    pub fn resize(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(1), h.max(1));
        if w == self.config.width && h == self.config.height { return }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
        self.rebuild();
    }

    /// A new tick's view (bytes from the worker): it becomes the one drawn
    /// at t = 1, and the last one the one at t = 0.
    pub fn push_view(&mut self, bytes: &[u8]) -> Result<(), JsError> {
        let f = decode_frame(bytes).map_err(err)?;
        self.world = f.world;
        if let Some(p) = f.patch { self.blocks.apply(f.bricks, p) }
        // A second view of the same tick (the view filling in between
        // ticks) replaces the last one, so a blend between ticks goes on.
        if self.next.as_ref().is_some_and(|n| n.tick == f.view.tick) { self.next = Some(f.view) } else { self.prev = self.next.replace(f.view) }
        self.view_seq += 1;
        Ok(())
    }

    /// A tick's living things (bytes from the worker's `Sandbox::living`).
    /// Covers the worker didn't send again stay as they were.
    pub fn push_living(&mut self, bytes: &[u8]) -> Result<(), JsError> {
        let f = decode_living(bytes).map_err(err)?;
        if f.sky.is_some() { self.sky = f.sky }
        let covers = match f.covers { Some(c) => c, None => self.living_next.as_ref().map(|l| l.covers.clone()).unwrap_or_default() };
        let foliage = match f.foliage { Some(v) => v, None => self.living_next.as_ref().map(|l| l.foliage.clone()).unwrap_or_default() };
        let next = fv_draw::Living { tick: f.tick, figures: f.figures, covers, foliage, wind: f.wind };
        if self.living_next.as_ref().is_some_and(|n| n.tick == next.tick) { self.living_next = Some(next) } else { self.living_prev = self.living_next.replace(next) }
        Ok(())
    }

    /// Forget the views (a new world), and the eye's adaptation with them.
    pub fn clear(&mut self) {
        self.prev = None;
        self.next = None;
        self.living_prev = None;
        self.living_next = None;
        self.last = None;
        self.blocks.clear();
        self.blocks_drawn = None;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        // A new renderer keeps no bricks: send them all again next frame.
        self.blocks_drawn = None;
        let (exposure, grade, curve) = (self.renderer.exposure, self.renderer.grade, self.renderer.light_curve);
        self.renderer = Renderer::new(self.device.clone(), self.queue.clone(), self.config.width, self.config.height, self.config.format);
        self.renderer.exposure = exposure;
        self.renderer.grade = grade;
        self.renderer.light_curve = curve;
    }

    /// Draw `t` of the way from the last tick's view to this tick's,
    /// turned `turns` quarter turns, centred on world cell (cx, cy, cz),
    /// each sprite pixel `scale` screen pixels. Returns the ms it took.
    /// Draw a frame; false when none was drawn (nothing to draw yet, or the
    /// GPU still busy with the last frame: at most one frame is in flight,
    /// so a slow GPU never builds a queue that starves the page's input).
    pub fn draw(&mut self, t: f32, turns: u8, cx: i32, cy: i32, cz: i32, scale: u32) -> Result<bool, JsError> {
        use std::sync::atomic::Ordering::Relaxed;
        let _ = self.device.poll(wgpu::PollType::Poll);
        // A frame whose "done" never comes (a lost context) waits a second.
        if self.in_flight.load(Relaxed) && perf_now() - self.submitted_at < 1000.0 { return Ok(false) }
        let Some(next) = self.next.as_ref() else { return Ok(false) };
        // A world's first view comes before any tick: no light has been
        // worked out yet, and the eye (fv-render's exposure) would adapt
        // to that dark and take seconds to come back. Wait for a tick.
        if next.tick == 0 { return Ok(false) }
        // The cells are drawn as the last tick left them, and made into a
        // view (and sprites) once per tick, turn or tint: not again every
        // frame between ticks. Figures still move smoothly between ticks.
        let _ = t;
        let key = (self.view_seq << 3) | ((turns as u64 & 3) << 1) | self.tint as u64;
        let v = match self.last.take() {
            Some(last) if self.drawn_key == Some(key) => last.0,
            _ => compose_world(None, next, self.world, &[], &[], self.tint, 1.0, turns),
        };
        self.renderer.set_frame_key(Some(key));
        self.drawn_key = Some(key);
        // The coarse blocks, kept by the renderer brick by brick: only the
        // bricks a patch changed are turned and sent again; a turn or the
        // tint sends them all.
        if self.blocks_drawn != Some((turns, self.tint)) {
            self.renderer.clear_block_groups();
            let _ = self.blocks.take_changed();
            for id in self.blocks.ids() { let mut b = Vec::new(); self.blocks.turned_brick(id, self.world, self.tint, turns, &mut b); self.renderer.set_block_group(id, b) }
            self.blocks_drawn = Some((turns, self.tint));
        } else {
            let (reset, ids) = self.blocks.take_changed();
            if reset { self.renderer.clear_block_groups() }
            for id in ids { let mut b = Vec::new(); self.blocks.turned_brick(id, self.world, self.tint, turns, &mut b); self.renderer.set_block_group(id, b) }
        }
        let (nx, ny) = (self.world[0] as i32, self.world[1] as i32);
        let (tx, ty, tnx, tny) = turn_xy(cx.clamp(0, nx - 1) as usize, cy.clamp(0, ny - 1) as usize, nx as usize, ny as usize, turns);
        // The world's far edges as turned: its cut sides show as a section.
        self.renderer.set_world_box(Some([tnx as i32, tny as i32]));
        let centre = [tx as i32, ty as i32, cz];
        let scale = scale.max(1);
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(false),
            other => { self.surface.configure(&self.device, &self.config); return Err(err(format!("surface: {other:?}"))) }
        };
        let target = frame.texture.create_view(&Default::default());
        // Living things blend and turn as the cells do. None sent: nothing
        // new is drawn (fv-render draws an empty Living as before).
        if let Some(next) = self.living_next.as_ref() {
            self.renderer.set_living(compose_living(self.living_prev.as_ref(), next, self.world, t, turns));
        }
        // The sky the world is lit by (WO28's colours follow the sun).
        if let Some(sky) = self.sky.as_ref() { self.renderer.set_sky(sky) }
        self.renderer.draw(&v, &Camera { centre, scale }, &target);
        self.in_flight.store(true, Relaxed);
        self.submitted_at = perf_now();
        let done = self.in_flight.clone();
        self.queue.on_submitted_work_done(move || done.store(false, Relaxed));
        self.queue.present(frame);
        let native = [self.config.width.div_ceil(scale), self.config.height.div_ceil(scale)];
        self.last = Some((v, native, centre, scale, turns));
        Ok(true)
    }

    /// The cell under canvas pixel (px, py) (device pixels) in the last
    /// frame drawn, in world coordinates, and the outward normal of the
    /// face hit: [x, y, z, nx, ny, nz], or empty for none.
    pub fn pick(&self, px: f64, py: f64) -> Vec<i32> {
        let Some((v, native, centre, scale, turns)) = self.last.as_ref() else { return vec![] };
        let p = [(px / *scale as f64).floor() as i32, (py / *scale as f64).floor() as i32];
        // The coarse blocks are kept in the renderer, not in the view drawn:
        // put them in for picking (only on a click).
        let with_blocks;
        let v = if v.blocks.is_empty() && !self.blocks.is_empty() {
            with_blocks = View { nx: v.nx, ny: v.ny, nz: v.nz, cells: v.cells.clone(), colours: v.colours.clone(), tick: v.tick, bodies: v.bodies.clone(), at: v.at, blocks: self.blocks.turned(self.world, self.tint, *turns), blocks_version: 0, tint: v.tint, haze: Vec::new() };
            &with_blocks
        } else { v };
        let Some((c, face)) = pick(v, *native, *centre, p) else { return vec![] };
        // The view is turned: undo that in the world's frame.
        if c[0] < 0 || c[1] < 0 { return vec![] }
        let (x, y) = unturn_xy(c[0] as usize, c[1] as usize, self.world[0], self.world[1], *turns);
        let (n, nz) = match face { 0 => ((0, 0), 1), 1 => (unturn_dir(0, 1, *turns), 0), _ => (unturn_dir(1, 0, *turns), 0) };
        vec![x as i32, y as i32, c[2], n.0, n.1, nz]
    }

    /// The renderer's counts from the last frame, as JSON.
    pub fn stats(&self) -> String {
        let s = self.renderer.stats;
        format!("{{\"blocks\":{},\"tufts\":{},\"smoke\":{},\"flames\":{},\"exposure\":{}}}", s.blocks, s.tufts, s.smoke, s.flames, s.exposure)
    }
}
