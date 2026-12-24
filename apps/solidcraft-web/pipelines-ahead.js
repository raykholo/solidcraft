// Compiles the app's WebGPU pipelines while the app is still downloading (index.html starts this
// worker in SolidCat's page, in Chrome with a graphics card).
//
// The app makes the pipelines of its first picture one after the other, and the browser then compiles
// them in that order in the process that draws every page. On a first visit that stops the picture
// for 12 s on an M4. Asked for in the background and all at once they take 3 s and stop nothing.
// The browser keeps what it compiled, by its text and description, for every device. So this worker
// asks for the same ones on a device of its own; the app's own then cost nothing. Not finding one
// costs what it cost before.
//
// The pipelines come from pipelines-ahead.json, which scripts/web-programs-ahead.py writes for each
// release build:
//   { "version": 1, "canvas": the canvas's format, "adapter": what requestAdapter was given,
//     "features": [name], "limits": { name: number }, "shaders": [text], "groups": [layout],
//     "layouts": [pipeline layout with its groups as indexes, null for an empty one],
//     "start": how many of the pipelines the first picture needs,
//     "pipelines": [{ "kind": "Render" or "Compute", "layout": index or "auto", "wanted": what the app
//       asked for, each stage's module as an index in shaders }] }
"use strict";

const LIST = "pipelines-ahead.json";
const STAGES = ["vertex", "fragment", "compute"];

/** The list as it is in the file, or null when it isn't whole. */
function whole(list) {
  const lists = ["features", "shaders", "groups", "layouts", "pipelines"];
  if (list?.version !== 1 || !lists.every((name) => Array.isArray(list[name])) || !Number.isInteger(list.start)) return null;
  const known = (p) => ["Render", "Compute"].includes(p?.kind) && (p.layout === "auto" || !!list.layouts[p.layout])
    && STAGES.every((stage) => !p.wanted?.[stage] || typeof list.shaders[p.wanted[stage].module] === "string");
  return list.pipelines.every(known) ? list : null;
}

/** `tell` gets the counts whenever they change, and `start: true` when the first picture's pipelines are there. */
async function compileAhead(tell) {
  const gpu = self.navigator.gpu;
  if (!gpu) return tell({ skipped: "no WebGPU here" });
  const response = await fetch(LIST);
  const list = response.ok ? whole(await response.json().catch(() => null)) : null;
  if (!list) return tell({ skipped: "no list" });
  const adapter = await gpu.requestAdapter(list.adapter ?? undefined);
  if (!adapter) return tell({ skipped: "no adapter" });
  // As the app's device, as far as this browser goes: what a device was made with can count for what
  // the browser finds again.
  const limits = Object.entries(list.limits ?? {}).filter(([name, value]) => adapter.limits[name] >= value);
  const device = await adapter.requestDevice({
    requiredFeatures: list.features.filter((name) => adapter.features.has(name)), requiredLimits: Object.fromEntries(limits),
  });
  try {
    // A pipeline this device can't have is the app's to report.
    device.addEventListener?.("uncapturederror", (e) => e.preventDefault());
    const canvas = gpu.getPreferredCanvasFormat(), once = (make) => { const made = new Map(); return (i) => made.get(i) ?? made.set(i, make(i)).get(i); };
    const shader = once((i) => device.createShaderModule({ code: list.shaders[i] }));
    const group = once((i) => device.createBindGroupLayout(list.groups[i]));
    const layout = once((i) => device.createPipelineLayout({ ...list.layouts[i], bindGroupLayouts: list.layouts[i].bindGroupLayouts.map((g) => (g === null ? null : group(g))) }));
    let asked = 0, ready = 0;
    const compile = async ({ kind, layout: at, wanted }) => {
      const stages = STAGES.filter((stage) => wanted[stage]).map((stage) => [stage, { ...wanted[stage], module: shader(wanted[stage].module) }]);
      const made = { ...wanted, ...Object.fromEntries(stages), layout: at === "auto" ? at : layout(at) };
      // Every browser's canvas has the one format or the other.
      if (made.fragment?.targets) made.fragment.targets = made.fragment.targets.map((t) => (t?.format === list.canvas ? { ...t, format: canvas } : t));
      const kept = await device[`create${kind}PipelineAsync`](made);
      tell({ ready: (ready += 1) });
      return kept;
    };
    const all = (some) => { tell({ asked: (asked += some.length) }); return Promise.allSettled(some.map(compile)); };
    // What opening a design and working on it needs comes after what the first picture needs.
    const kept = [await all(list.pipelines.slice(0, list.start))];
    tell({ start: true });
    kept.push(await all(list.pipelines.slice(list.start)));
  } finally {
    // What the browser keeps is its own: it is found after this device is gone.
    device.destroy();
  }
}

self.addEventListener(
  "message",
  async ({ data: opened }) => {
    // `ms`: how long after the page opened.
    const tell = (news) => self.postMessage({ ...news, ms: Math.round(performance.timeOrigin + performance.now() - opened) });
    await compileAhead(tell).catch(() => {});
    tell({ over: true });
    self.close();
  },
  { once: true },
);
