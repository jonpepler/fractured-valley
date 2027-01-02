//! Waiting for the GPU, natively and on a page. A page's own thread must not
//! block: the browser finishes nothing for it until it lets go. So whatever
//! waits here is a future. Natively the device is polled until it is done
//! before the future is first asked, so it is ready at once, and [`block`]
//! runs code made of these futures straight through. On a page the browser's
//! callback wakes it.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;
#[cfg(target_arch = "wasm32")]
pub use web_time::Instant;

/// Runs a future to its end on this thread. On a page only one that never
/// waits: anything else there must be awaited.
#[cfg(not(target_arch = "wasm32"))]
pub fn block<F: Future>(f: F) -> F::Output { pollster::block_on(f) }
#[cfg(target_arch = "wasm32")]
pub fn block<F: Future>(f: F) -> F::Output {
    match std::pin::pin!(f).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("a page can't block on the GPU: await it"),
    }
}

/// What a callback of the GPU's will give.
struct Later<T>(Arc<Mutex<(Option<T>, Option<Waker>)>>);

impl<T> Later<T> {
    fn new() -> (Later<T>, impl FnOnce(T)) {
        let s = Arc::new(Mutex::new((None, None::<Waker>)));
        let s2 = s.clone();
        (Later(s), move |v| {
            let waker = { let mut g = s2.lock().unwrap(); g.0 = Some(v); g.1.take() };
            if let Some(w) = waker { w.wake() }
        })
    }
}

impl<T> Future for Later<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut g = self.0.lock().unwrap();
        match g.0.take() {
            Some(v) => Poll::Ready(v),
            None => { g.1 = Some(cx.waker().clone()); Poll::Pending }
        }
    }
}

/// (On a page the browser calls back by itself, and polling to the end is refused.)
#[cfg(target_arch = "wasm32")]
fn poll(_: &wgpu::Device) {}
#[cfg(not(target_arch = "wasm32"))]
fn poll(device: &wgpu::Device) { device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll"); }

/// The first `words` of a read-back buffer, once the work before is done.
pub(crate) async fn read(device: &wgpu::Device, buffer: &wgpu::Buffer, words: usize) -> Vec<u32> {
    read_all(device, &[Some((buffer, words))]).await.pop().expect("one asked for")
}

/// The first words of each read-back buffer given (none of one not given),
/// once the work before is done: one wait for all.
pub(crate) async fn read_all(device: &wgpu::Device, buffers: &[Option<(&wgpu::Buffer, usize)>]) -> Vec<Vec<u32>> {
    let asked: Vec<_> = buffers.iter().map(|b| b.map(|(buffer, words)| {
        let slice = buffer.slice(..(words * 4) as u64);
        let (later, tell) = Later::new();
        slice.map_async(wgpu::MapMode::Read, tell);
        (buffer, slice, later)
    })).collect();
    poll(device);
    let mut out = Vec::new();
    for a in asked {
        let Some((buffer, slice, later)) = a else { out.push(Vec::new()); continue };
        later.await.expect("map readback");
        out.push(bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec());
        buffer.unmap();
    }
    out
}

/// A device for compute (a real GPU if there is one, else a software one),
/// with as large buffers and bindings as it allows. Why not, if there is none.
pub(crate) async fn device(label: &str) -> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo), String> {
    let adapter = crate::instance().request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance, force_fallback_adapter: false, compatible_surface: None, ..Default::default()
    }).await.map_err(|e| format!("no GPU adapter: {e}"))?;
    let info = adapter.get_info();
    let mut limits = wgpu::Limits::default();
    let al = adapter.limits();
    limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
    limits.max_buffer_size = al.max_buffer_size;
    let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { label: Some(label), required_limits: limits, ..Default::default() })
        .await.map_err(|e| format!("no GPU device: {e}"))?;
    // (Too little memory, say. The browser would only note it and drop the
    // work, and what is read back next would be the state before it.)
    device.on_uncaptured_error(Arc::new(|e| panic!("the graphics card: {e}")));
    Ok((device, queue, info))
}
