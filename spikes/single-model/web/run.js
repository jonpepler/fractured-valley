// The shared phase in the browser's WebGPU: rust-gpu's WGSL (through naga)
// and fv-gpu's hand-written WGSL on the same faces, each output compared
// word for word with fv-core's. Sets window.result.
const get = async (f) => new Uint32Array(await (await fetch(f)).arrayBuffer());
const reps = Number(new URLSearchParams(location.search).get('reps') || 10);

async function main() {
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
  const info = adapter.info || {};
  const device = await adapter.requestDevice({ requiredLimits: {
    maxStorageBufferBindingSize: adapter.limits.maxStorageBufferBindingSize, maxBufferSize: adapter.limits.maxBufferSize } });
  const result = { adapter: `${info.vendor} ${info.architecture} ${info.description}`, runs: [], wordsDiffering: 0 };
  for (const kind of ['generated', 'handwritten']) {
    const code = await (await fetch(`data/${kind}.wgsl`)).text();
    const t0 = performance.now();
    const module = device.createShaderModule({ code });
    const errs = (await module.getCompilationInfo()).messages.filter((m) => m.type === 'error');
    if (errs.length) throw new Error(`${kind}: ` + errs.map((m) => `${m.lineNum}: ${m.message}`).join('\n'));
    const pipe = await device.createComputePipelineAsync({ layout: 'auto', compute: { module, entryPoint: 'faces_main' } });
    const compileMs = performance.now() - t0;
    for (const scene of ['campfire', 'valley']) {
      const [params, sides, cells, jobs, expected] = await Promise.all(['params', 'sides', 'cells', 'jobs', 'expected'].map((n) => get(`data/${scene}-${n}.bin`)));
      const U = GPUBufferUsage;
      const up = (a) => { const b = device.createBuffer({ size: a.byteLength, usage: U.STORAGE | U.COPY_DST }); device.queue.writeBuffer(b, 0, a); return b; };
      const bufs = [up(params), up(sides), up(cells), up(jobs)];
      const out = device.createBuffer({ size: expected.byteLength, usage: U.STORAGE | U.COPY_SRC });
      const read = device.createBuffer({ size: expected.byteLength, usage: U.MAP_READ | U.COPY_DST });
      bufs.push(out);
      const group = device.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: bufs.map((b, i) => ({ binding: i, resource: { buffer: b } })) });
      const g = Math.ceil(params[2] / 64);
      const times = [];
      for (let r = 0; r < reps; r++) {
        const enc = device.createCommandEncoder();
        const pass = enc.beginComputePass();
        pass.setPipeline(pipe); pass.setBindGroup(0, group);
        if (g <= 65535) pass.dispatchWorkgroups(g); else pass.dispatchWorkgroups(65535, Math.ceil(g / 65535));
        pass.end();
        const t = performance.now();
        device.queue.submit([enc.finish()]);
        await device.queue.onSubmittedWorkDone();
        times.push(performance.now() - t);
      }
      const enc = device.createCommandEncoder();
      enc.copyBufferToBuffer(out, 0, read, 0, expected.byteLength);
      device.queue.submit([enc.finish()]);
      await read.mapAsync(GPUMapMode.READ);
      const got = new Uint32Array(read.getMappedRange());
      let diff = 0;
      for (let k = 0; k < expected.length; k++) if (got[k] !== expected[k]) diff++;
      times.sort((a, b) => a - b);
      result.runs.push({ kind, scene, faces: params[2], compileMs: Math.round(compileMs), bestMs: +times[0].toFixed(2), medianMs: +times[times.length >> 1].toFixed(2), wordsDiffering: diff });
      result.wordsDiffering += diff;
    }
  }
  return result;
}
main().then((r) => { window.result = r; document.getElementById('out').textContent = JSON.stringify(r, null, 1); })
  .catch((e) => { window.result = { error: String(e && e.stack || e) }; document.getElementById('out').textContent = String(e); });
