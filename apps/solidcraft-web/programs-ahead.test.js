'use strict';
// The page's part (index.html) and the worker (programs-ahead.js), with a made-up browser around them.
const test = require('node:test');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const vm = require('node:vm');

const read = (file) => fs.readFileSync(path.join(__dirname, file), 'utf8');
const WORKER = read('programs-ahead.js');
const pagePart = (html) => html.match(/<script id="solidcraft_programs_ahead">([\s\S]*?)<\/script>/)[1];
const PAGE = pagePart(read('index.html'));
const GLSL = 'WebGL GLSL ES 3.00';
const SHADOW = 'GL_EXT_texture_shadow_lod';

const variant = (more = {}) => ({
  glsl: GLSL, with: [], without: [SHADOW], shaders: ['v0', 'f0', 'f1'],
  programs: [{ vertex: 0, fragment: 1, attributes: [] }, { vertex: 0, fragment: 2, attributes: [[3, 'place']] }], ...more,
});
const whole = (...variants) => ({ version: 1, variants: variants.length ? variants : [variant()] });

/** Runs the worker to its end. `polls`: how often a program answers that it isn't done yet. */
async function work({ list = whole(), body = JSON.stringify(list), ok = true, webgl2 = true, parallel = true, renderer = 'ANGLE (Apple, M4)', polls = 2, lostAfter = Infinity, offscreen = true } = {}) {
  const calls = [], told = [], fetched = [];
  let left = polls, asked = 0, clock = 0;
  const gl = {
    VERTEX_SHADER: 'vertex', FRAGMENT_SHADER: 'fragment', LINK_STATUS: 'link', RENDERER: 'masked', SHADING_LANGUAGE_VERSION: 'glsl',
    getExtension: (name) => ({
      KHR_parallel_shader_compile: parallel ? { COMPLETION_STATUS_KHR: 'done' } : null,
      WEBGL_debug_renderer_info: { UNMASKED_RENDERER_WEBGL: 'renderer' },
      WEBGL_lose_context: { loseContext: () => calls.push('lose') },
    })[name] ?? null,
    getParameter: (name) => ({ renderer, glsl: `${GLSL} (OpenGL ES GLSL ES 3.0 Chromium)` })[name],
    getSupportedExtensions: () => ['EXT_float_blend'],
    getProgramParameter: (program, name) => {
      if (name === 'done') return ++asked > lostAfter || left-- <= 0;
      assert.ok(left < 0, 'a result is asked for only when it is there');
      calls.push(`result ${program}`);
      return true;
    },
    isContextLost: () => asked >= lostAfter,
    createProgram: () => `p${calls.filter((c) => c.startsWith('link')).length}`,
    createShader: (type) => ({ type }),
    shaderSource: (shader, text) => { shader.text = text; },
    compileShader: (shader) => calls.push(`compile ${shader.type} ${shader.text}`),
    attachShader: () => {}, deleteShader: () => {}, flush: () => {},
    bindAttribLocation: (program, index, name) => calls.push(`bind ${program} ${index} ${name}`),
    linkProgram: (program) => calls.push(`link ${program}`),
    deleteProgram: (program) => calls.push(`delete ${program}`),
  };
  let start;
  const closed = new Promise((close) => {
    const self = { addEventListener: (_, listener) => { start = listener; }, postMessage: (news) => told.push(news), close };
    vm.runInNewContext(WORKER, {
      self,
      setTimeout: (done, ms) => { clock += ms; setImmediate(done); },
      performance: { timeOrigin: 1000, now: () => clock },
      fetch: async (file, options) => { fetched.push([file, options.priority]); return { ok, json: async () => JSON.parse(body) }; },
      ...(offscreen && { OffscreenCanvas: class { getContext(kind) { return kind === 'webgl2' && webgl2 ? gl : null; } } }),
    });
  });
  start({ data: 400 });
  await closed;
  return { calls, told: told.map((t) => ({ ...t })), fetched, seen: Object.assign({}, ...told) };
}

test('programs are linked in order, each text once, and cleaned up when all are done', async () => {
  const { calls, seen, fetched } = await work();
  assert.deepEqual(calls, [
    'compile vertex v0', 'compile fragment f0', 'link p0', 'compile fragment f1', 'bind p1 3 place', 'link p1',
    'result p0', 'result p1', 'delete p0', 'delete p1', 'lose',
  ]);
  assert.deepEqual(fetched, [['programs-ahead.json', 'low']]);
  assert.deepEqual(seen, { asked: 2, ready: 2, ms: 800 });
});

test('nothing is linked or downloaded where it would not help', async () => {
  for (const [browser, skipped] of [
    [{ offscreen: false }, 'no WebGL2'],
    [{ webgl2: false }, 'no WebGL2'],
    [{ parallel: false }, 'no parallel linking'],
    [{ renderer: 'ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero)))' }, 'software renderer'],
    [{ renderer: 'llvmpipe (LLVM 19, 256 bits)' }, 'software renderer'],
    [{ renderer: 'ANGLE (Microsoft, Microsoft Basic Render Driver Direct3D11)' }, 'software renderer'],
  ]) {
    const { calls, seen, fetched } = await work(browser);
    assert.equal(seen.skipped, skipped);
    assert.deepEqual([calls.filter((c) => c !== 'lose'), fetched], [[], []]);
  }
});

test('a missing or damaged list links nothing', async () => {
  const damaged = [
    { ok: false }, { body: JSON.stringify(whole()).slice(0, -9) }, { body: 'null' }, { body: '<html>' }, { list: { version: 2, variants: [variant()] } },
    { list: { version: 1 } }, { list: whole(null) }, { list: whole(variant({ shaders: ['v0', 7, 'f1'] })) },
    { list: whole(variant({ shaders: ['v0', 'f0'] })) }, { list: whole(variant({ programs: [null] })) },
    { list: whole(variant({ programs: [{ vertex: 0, fragment: 1 }] })) }, { list: whole(variant({ programs: [{ vertex: 0, fragment: 1, attributes: [['3', 'x']] }] })) },
  ];
  for (const broken of damaged) {
    const { calls, seen } = await work(broken);
    assert.deepEqual([calls, seen.skipped], [['lose'], 'no list for this browser'], JSON.stringify(broken));
  }
});

test('the variant fits the GLSL version and extensions', async () => {
  const other = { shaders: ['v9', 'f9'], programs: [{ vertex: 0, fragment: 1, attributes: [] }] };
  const list = whole(variant({ ...other, glsl: 'WebGL GLSL ES 3.10' }), variant({ ...other, with: [SHADOW], without: [] }), variant({ ...other, without: ['EXT_float_blend'] }), variant({ with: ['EXT_float_blend'] }));
  assert.equal((await work({ list })).calls[0], 'compile vertex v0');
  assert.equal((await work({ list: whole(variant({ with: [SHADOW], without: [] })) })).seen.skipped, 'no list for this browser');
});

test('a lost context and a program that never ends stop the work', async () => {
  const lost = await work({ polls: 1e9, lostAfter: 5 });
  assert.equal(lost.seen.ready, undefined);
  assert.equal(lost.calls.at(-1), 'lose');
  const endless = await work({ polls: 1e9 });
  assert.equal(endless.seen.ready, undefined);
  assert.deepEqual(endless.calls.slice(-3), ['delete p0', 'delete p1', 'lose']);
});

/** Runs the page's part; `adapter`: what WebGPU offers, undefined for a browser without WebGPU. */
async function open(url, { adapter, stored = {}, tab = {}, Worker, localStorage, page = PAGE, GPUDevice, userAgent = 'Chrome/158.0', timers = {} } = {}) {
  const started = [], window = { GPUDevice }, asks = [];
  class Counted { constructor(file) { this.file = file; started.push(this); } postMessage(data) { this.sent = data; } }
  vm.runInNewContext(page, {
    window, URLSearchParams, location: new URL(url), performance: { timeOrigin: 400 },
    navigator: adapter === undefined ? { userAgent } : { userAgent, gpu: { requestAdapter: async () => { asks.push(url); if (adapter instanceof Error) throw adapter; return adapter; } } },
    localStorage: localStorage ?? { getItem: (key) => stored[key] ?? null }, Worker: Worker ?? Counted,
    sessionStorage: { getItem: (key) => tab[key] ?? null },
    setTimeout: (late, ms) => { timers.late = late; timers.ms = ms; return 1; }, clearTimeout: () => { timers.late = null; },
  });
  await new Promise(setImmediate);
  return { started, ahead: window.solidcraftProgramsAhead, webgpu: window.solidcraftWebgpu, background: window.solidcraftInBackground, pipelines: window.solidcraftPipelinesAhead, asks };
}

test('the worker starts only where the app will draw with WebGL', async () => {
  const app = 'https://example.org/app/', key = 'solidcraft.webgl', gpu = { adapter: {} };
  for (const [url, browser, starts] of [
    [app, {}, 1], [app, gpu, 0], [app, { adapter: null }, 1],
    [`${app}?webgl`, gpu, 1], [`${app}?webgpu`, { ...gpu, stored: { [key]: '1' } }, 0],
    [app, { ...gpu, stored: { [key]: '1' } }, 1], [app, { ...gpu, stored: { [`rc:${key}`]: '1' } }, 0],
    ['https://example.org/app-rc/', { ...gpu, stored: { [`rc:${key}`]: '1' } }, 1],
    ['https://example.org/app-edge/index.html', { ...gpu, stored: { [`edge:${key}`]: '1' } }, 1],
    ['https://example.org/app-rc/app/', { ...gpu, stored: { [`rc:${key}`]: '1' } }, 0],
    // An embedded app doesn't read the browser's storage.
    [`${app}?embed=editor`, { ...gpu, stored: { [key]: '1' } }, 0], [`${app}?embed&open=x`, { ...gpu, stored: { [key]: '1' } }, 0],
    [`${app}?embed`, { ...gpu, stored: { [key]: '1' } }, 1],
  ]) {
    const { started, ahead } = await open(url, browser);
    assert.equal(started.length, starts, `${url} ${JSON.stringify(browser)}`);
    assert.equal(ahead.skipped, starts ? undefined : 'WebGPU');
  }
});

test("SolidCat's page has WebGPU's pipelines compiled in the background, and only while asked to", async () => {
  const page = PAGE.replace('const edition = ""', 'const edition = "solidcat:"'), url = 'https://example.org/app/';
  const device = () => {
    const asked = [], settle = [];
    class GPUDevice {
      createRenderPipeline(wanted) { asked.push(`plain ${wanted}`); return `made ${wanted}`; }
      createComputePipeline(wanted) { return this.createRenderPipeline(wanted); }
      createRenderPipelineAsync(wanted) { asked.push(`behind ${wanted}`); return new Promise((ok, no) => settle.push([ok, no])); }
      createComputePipelineAsync(wanted) { return this.createRenderPipelineAsync(wanted); }
    }
    return { GPUDevice, asked, settle };
  };
  const { GPUDevice, asked, settle } = device();
  const { background } = await open(url, { page, adapter: {}, GPUDevice });
  const app = new GPUDevice();
  assert.equal(app.createRenderPipeline('a'), 'made a', 'until it is asked, nothing changes');
  background.only(true);
  assert.notEqual(app.createRenderPipeline('b'), 'made b');
  app.createComputePipeline('c');
  background.only(false);
  assert.equal(background.busy, 2);
  assert.equal(app.createComputePipeline('d'), 'made d');
  assert.deepEqual(asked, ['plain a', 'behind b', 'behind c', 'plain d']);
  settle[0][0]('b');
  settle[1][1](new Error('refused'));
  await new Promise(setImmediate);
  assert.equal(background.busy, 0, 'a refused one counts as done');
  // Not in stock, not with WebGL, not where the browser wouldn't find them again.
  for (const [name, browser] of Object.entries({
    stock: { adapter: {} }, WebGL: { page, adapter: null }, Safari: { page, adapter: {}, userAgent: 'Version/26.0 Safari/605.1.15' },
    old: { page, adapter: {}, GPUDevice: class {} },
  })) assert.equal((await open(url, { GPUDevice: device().GPUDevice, ...browser })).background, undefined, name);
});

test("SolidCat's app gets its answer once the first picture's pipelines are there", async () => {
  const page = PAGE.replace('const edition = ""', 'const edition = "solidcat:"'), url = 'https://example.org/app/';
  class GPUDevice { createRenderPipelineAsync() {} createComputePipelineAsync() {} }
  const start = async (more = {}) => {
    const timers = {}, opened = await open(url, { page, adapter: {}, GPUDevice, timers, ...more }), said = [];
    opened.webgpu().then((kind) => said.push(kind));
    await new Promise(setImmediate);
    return { ...opened, timers, worker: opened.started[0], said, after: async () => { await new Promise(setImmediate); return said; } };
  };
  const usual = await start();
  assert.deepEqual([usual.worker.file, usual.worker.sent, usual.said], ['pipelines-ahead.js', 400, []]);
  usual.worker.onmessage({ data: { asked: 71, ready: 70, ms: 900 } });
  assert.deepEqual(await usual.after(), [], 'one is still missing');
  usual.worker.onmessage({ data: { ready: 71, start: true, ms: 950 } });
  assert.deepEqual([await usual.after(), usual.timers.late], [['card'], null]);
  usual.worker.onmessage({ data: { ready: 84, over: true, ms: 1500 } });
  assert.deepEqual({ ...usual.pipelines }, { asked: 71, ready: 84, ms: 1500, start: true, over: true });
  // Nothing keeps the app from starting: no list, a worker that fails, one that falls silent, none at all.
  for (const [name, go] of Object.entries({
    'no list': (s) => s.worker.onmessage({ data: { skipped: 'no list' } }), failed: (s) => s.worker.onerror({ preventDefault() {} }), silent: (s) => s.timers.late(),
  })) { const s = await start(); go(s); assert.deepEqual(await s.after(), ['card'], name); }
  const silent = await start();
  silent.timers.late = 'the first wait';
  silent.worker.onmessage({ data: { ready: 1 } });
  assert.equal(typeof silent.timers.late, 'function', 'the wait begins anew with each word');
  assert.deepEqual((await start({ Worker: class { constructor() { throw new Error('refused'); } } })).said, ['card']);
  // Not in stock, not in software, not in a browser that wouldn't find them again.
  for (const [name, more] of Object.entries({
    stock: { page: PAGE }, software: { page, adapter: { info: { architecture: 'swiftshader' } }, tab: {}, stored: { 'solidcat:solidcraft.webgpu': '1' } },
    Safari: { userAgent: 'Version/26.0 Safari/605.1.15' },
  })) { const s = await start(more); assert.deepEqual([s.started.length, s.pipelines, s.said.length], [0, undefined, 1], name); }
});

/** Runs pipelines-ahead.js to its end, with a made-up WebGPU. */
async function compile({ list, ok = true, canvas = 'bgra8unorm', features = ['x'], refuse = [], gpu = true } = {}) {
  const calls = [], told = [];
  let start;
  const made = (kind) => (wanted) => { calls.push([kind, JSON.parse(JSON.stringify(wanted))]); return `${kind} ${calls.length}`; };
  const pipeline = (kind) => async (wanted) => { made(kind)(wanted); if (refuse.includes(wanted.label)) throw new Error('refused'); return wanted.label; };
  const device = {
    createShaderModule: made('shader'), createBindGroupLayout: made('group'), createPipelineLayout: made('layout'),
    createRenderPipelineAsync: pipeline('Render'), createComputePipelineAsync: pipeline('Compute'), destroy: () => calls.push(['destroy']),
  };
  const adapter = { features: new Set(features), limits: { big: 10, small: 1 }, requestDevice: async (wanted) => { calls.push(['device', JSON.parse(JSON.stringify(wanted))]); return device; } };
  const closed = new Promise((close) => {
    const self = {
      addEventListener: (_, listener) => { start = listener; }, postMessage: (news) => told.push({ ...news }), close,
      navigator: gpu ? { gpu: { requestAdapter: async (o) => { calls.push(['adapter', o && { ...o }]); return adapter; }, getPreferredCanvasFormat: () => canvas } } : {},
    };
    vm.runInNewContext(read('pipelines-ahead.js'), { self, performance: { timeOrigin: 1000, now: () => 5 }, fetch: async () => ({ ok, json: async () => JSON.parse(JSON.stringify(list)) }) });
  });
  start({ data: 400 });
  await closed;
  return { calls, told, of: (kind) => calls.filter((c) => c[0] === kind).map((c) => c[1]), seen: Object.assign({}, ...told) };
}
const drawn = (label, more = {}) => ({ kind: 'Render', layout: 0, wanted: { label, vertex: { module: 0 }, fragment: { module: 1, targets: [{ format: 'bgra8unorm' }, null, { format: 'r32uint' }] }, ...more } });
const pipelines = (more = {}) => ({
  version: 1, canvas: 'bgra8unorm', adapter: { powerPreference: 'high-performance' }, features: ['x', 'y'], limits: { big: 9, small: 9 },
  shaders: ['v', 'f'], groups: [{ entries: [] }], layouts: [{ bindGroupLayouts: [0, null] }], start: 2,
  pipelines: [drawn('a'), { kind: 'Compute', layout: 'auto', wanted: { label: 'b', compute: { module: 1 } } }, drawn('c')], ...more,
});

test('pipelines are asked for as the app does, the first picture first, on a device given back after', async () => {
  const { calls, of, told, seen } = await compile({ list: pipelines(), canvas: 'rgba8unorm' });
  assert.deepEqual(calls[0], ['adapter', { powerPreference: 'high-performance' }]);
  assert.deepEqual(of('device'), [{ requiredFeatures: ['x'], requiredLimits: { big: 9 } }], 'only what this browser has');
  assert.deepEqual([of('shader').length, of('group').length, of('layout')], [2, 1, [{ bindGroupLayouts: ['group 5', null] }]], 'each text and layout once');
  assert.deepEqual(of('Render').map((p) => p.label), ['a', 'c']);
  assert.deepEqual(of('Render')[0].fragment.targets, [{ format: 'rgba8unorm' }, null, { format: 'r32uint' }], "this browser's canvas");
  assert.equal(of('Compute')[0].layout, 'auto');
  const at = told.findIndex((t) => t.start);
  assert.equal(Object.assign({}, ...told.slice(0, at)).ready, 2, 'the first picture has all of its own by then');
  assert.deepEqual([calls.at(-1), seen], [['destroy'], { asked: 3, ready: 3, start: true, over: true, ms: 605 }]);
});

test('a refused pipeline and a damaged list stop nothing', async () => {
  const refused = await compile({ list: pipelines(), refuse: ['a'] });
  assert.deepEqual([refused.seen.start, refused.seen.over, refused.seen.ready, refused.calls.at(-1)], [true, true, 2, ['destroy']]);
  for (const broken of [
    { ok: false }, { list: null }, { list: pipelines({ version: 2 }) }, { list: pipelines({ shaders: ['v'] }) }, { list: pipelines({ layouts: [] }) },
    { list: pipelines({ start: undefined }) }, { list: pipelines({ pipelines: [null] }) }, { list: pipelines({ pipelines: [{ ...drawn('a'), kind: 'Other' }] }) },
  ]) {
    const { calls, seen } = await compile(broken);
    assert.deepEqual([calls, seen.skipped, seen.over], [[], 'no list', true], JSON.stringify(broken));
  }
  assert.equal((await compile({ list: pipelines(), gpu: false })).seen.skipped, 'no WebGPU here');
});

test('the page shows the counts, and no failure reaches it', async () => {
  const { started: [worker], ahead } = await open('https://example.org/');
  assert.deepEqual([worker.file, worker.sent, { ...ahead }], ['programs-ahead.js', 400, { asked: 0, ready: 0, ms: 0 }]);
  worker.onmessage({ data: { asked: 11, ms: 90 } });
  worker.onmessage({ data: { ready: 11, ms: 950 } });
  assert.deepEqual({ ...ahead }, { asked: 11, ready: 11, ms: 950 });
  let handled = false;
  worker.onerror({ preventDefault: () => { handled = true; } });
  assert.ok(handled);
  const refuses = class { constructor() { throw new Error('refused'); } };
  const blocked = { getItem: () => { throw new Error('blocked'); } };
  for (const browser of [{ Worker: refuses }, { localStorage: blocked, adapter: {} }, { adapter: new Error('no') }]) {
    assert.equal((await open('https://example.org/', browser)).ahead.asked, 0);
  }
});

test('the app reads what the page found, and the browser is asked once', async () => {
  for (const [adapter, kind] of [
    [undefined, 'none'], [null, 'none'], [{}, 'card'], [{ info: { vendor: 'nvidia', architecture: 'lovelace' } }, 'card'],
    [{ info: { vendor: 'google', architecture: 'swiftshader' } }, 'software'], [{ info: { description: 'llvmpipe (LLVM 19)' } }, 'software'],
    [{ info: { vendor: 'microsoft', architecture: 'warp' } }, 'software'],
    [{ info: { isFallbackAdapter: true } }, 'software'], [{ isFallbackAdapter: true }, 'software'],
  ]) {
    const { webgpu, asks } = await open('https://example.org/', { adapter });
    assert.equal(await webgpu(), kind, JSON.stringify(adapter));
    assert.equal(asks.length, adapter === undefined ? 0 : 1);
  }
  // With WebGL chosen the page doesn't ask, and the app doesn't either.
  assert.equal((await open('https://example.org/?webgl', { adapter: {} })).asks.length, 0);
  // Stock draws with WebGPU in software, as it always has, and remembers no failed start.
  const software = { adapter: { info: { isFallbackAdapter: true } }, tab: { 'solidcraft.webgpu-failed': '1' } };
  assert.equal((await open('https://example.org/', software)).started.length, 0);
});

test("SolidCat's page looks for the choice of WebGL under SolidCat's name", async (t) => {
  const site = fs.mkdtempSync(path.join(os.tmpdir(), 'solidcat-skin-'));
  t.after(() => fs.rmSync(site, { recursive: true, force: true }));
  fs.copyFileSync(path.join(__dirname, 'manifest.webmanifest'), path.join(site, 'manifest.webmanifest'));
  // Trunk takes its own link lines off the page before the skin runs.
  const source = fs.readFileSync(path.join(__dirname, 'index.html'), 'utf8').split('\n');
  fs.writeFileSync(path.join(site, 'index.html'), source.filter((line) => !line.includes('<link data-trunk')).join('\n'));
  // The skin stops when a stock file it replaces is missing.
  for (const size of [32, 256, 512]) {
    fs.mkdirSync(path.join(site, 'icons', `${size}x${size}`), { recursive: true });
    fs.writeFileSync(path.join(site, 'icons', `${size}x${size}`, 'io.tangencylabs.solidcraft.png'), 'stock');
  }
  fs.writeFileSync(path.join(site, 'solidcraft-mark.svg'), 'stock');
  execFileSync('bash', [path.join(__dirname, '../../scripts/solidcat-web-skin.sh'), site]);
  const page = pagePart(fs.readFileSync(path.join(site, 'index.html'), 'utf8'));
  // src/channel.rs `name_in`
  for (const [url, key, starts] of [
    ['https://example.org/app/', 'solidcat:solidcraft.webgl', 1],
    ['https://example.org/app-rc/', 'solidcat:rc:solidcraft.webgl', 1],
    ['https://example.org/app/', 'solidcraft.webgl', 0],
  ]) {
    assert.equal((await open(url, { page, adapter: {}, stored: { [key]: '1' } })).started.length, starts, `${url} ${key}`);
  }
  // src/graphics.rs `choose`: WebGL where WebGPU has no graphics card or failed in this tab, unless WebGPU was chosen.
  const software = { info: { isFallbackAdapter: true } }, failed = { 'solidcat:solidcraft.webgpu-failed': '1' };
  const webgpu = { 'solidcat:solidcraft.webgpu': '1' };
  for (const [query, browser, starts] of [
    ['', { adapter: software }, 1], ['?webgpu', { adapter: software }, 0], ['', { adapter: software, stored: webgpu }, 0],
    ['', { adapter: {}, tab: failed }, 1], ['?webgpu', { adapter: {}, tab: failed }, 0], ['', { adapter: {}, stored: webgpu, tab: failed }, 1],
  ]) {
    assert.equal((await open(`https://example.org/app/${query}`, { page, ...browser })).started.length, starts, `${query} ${JSON.stringify(browser)}`);
  }
});
