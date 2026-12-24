'use strict';
// The service worker (sw.js): what a first visit downloads, and what is kept for offline visits and
// updated: the language file in use, and the plugin runtime and the cat's drawing once used. With a made-up browser around the real worker; `cargo xtask
// web-offline-test` runs it in Chrome.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { webcrypto, createHash } = require('node:crypto');

const SOURCE = fs.readFileSync(path.join(__dirname, 'sw.js'), 'utf8');
const SCOPE = 'https://app.example/cad/';
const sha256 = (text) => createHash('sha256').update(text).digest('hex');

const RUNTIME = ['plugin-runtime/glue.js', 'plugin-runtime/tool.wasm'];

/**
 * A deployed build: its site (path to text), and what `cargo xtask web-offline` lists of it. The plugin
 * runtime's text is `runtime`, so builds can have the same; the cat's drawing is named after `cat`.
 */
function build(version, languages = ['de', 'fr'], { runtime = 'jco 1', cat = '1' } = {}) {
  const site = { 'index.html': `page ${version}`, [`app-${version}.wasm`]: `wasm ${version}` };
  const entry = (file) => ({ file, sha256: sha256(site[file]), size: site[file].length });
  const files = Object.keys(site).map(entry);
  const listed = languages.map((id) => {
    const file = `languages/${id}-${version}.lang`;
    site[file] = `${id} ${version}`;
    return { id, ...entry(file) };
  });
  const drawing = [`cat/cat-atlas-${cat}.webp`, `cat/cat-mask-${cat}.webp`];
  for (const file of RUNTIME) site[file] = `${file} ${runtime}`;
  for (const file of drawing) site[file] = `drawing ${file}`;
  site['link-preview.png'] = 'preview';
  const optional = [...drawing.map((file) => ({ group: 'cat', ...entry(file) })), ...RUNTIME.map((file) => ({ group: 'plugins', ...entry(file) }))];
  site['build.json'] = JSON.stringify({ version, files, languages: listed, optional });
  return { version, files, languages: listed, optional, drawing, site, german: listed.find((l) => l.id === 'de'), french: listed.find((l) => l.id === 'fr') };
}

/** The browser's part that outlives a worker: its caches, open pages and network. */
function browser() {
  const stores = new Map();
  const href = (request) => (typeof request === 'string' ? request : request.url);
  const open = (name) => {
    if (!stores.has(name)) stores.set(name, new Map());
    const entries = stores.get(name);
    return {
      match: async (request) => entries.get(href(request))?.clone(),
      put: async (request, response) => void entries.set(href(request), response.clone()),
      delete: async (request) => entries.delete(href(request)),
      keys: async () => [...entries.keys()].map((url) => ({ url })),
    };
  };
  const world = { stores, pages: ['page'], deployed: null, online: true, asked: [] };
  world.caches = {
    open: async (name) => open(name),
    has: async (name) => stores.has(name),
    keys: async () => [...stores.keys()],
    delete: async (name) => stores.delete(name),
    match: async (request, { cacheName }) => stores.get(cacheName)?.get(href(request))?.clone(),
  };
  world.fetch = async (request) => {
    if (!world.online) throw new TypeError('offline');
    const file = href(request).slice(SCOPE.length);
    world.asked.push(file);
    const text = world.deployed.site[file];
    return text === undefined ? new Response('', { status: 404 }) : new Response(text);
  };
  /** All a build's cache holds of its site, and what was asked of the network since the last call. */
  world.files = (version) => [...(stores.get(`solidcraft-app /cad/ ${version}`)?.keys() ?? [])]
    .map((url) => url.slice(SCOPE.length)).filter((file) => !file.startsWith('build-')).sort();
  world.askedNow = () => [...new Set(world.asked.splice(0))].sort();
  /** The language files kept for a build. */
  world.kept = (version) => [...(stores.get(`solidcraft-app /cad/ ${version}`)?.keys() ?? [])]
    .filter((url) => url.includes('/languages/')).map((url) => url.slice(SCOPE.length));
  return world;
}

/** A worker with `of` written into it (as web_offline.rs does), or the unbuilt one. */
function worker(world, of) {
  const line = of && `/* @build */ const VERSION = ${JSON.stringify(of.version)}, FILES = ${JSON.stringify(of.files)}, LANGUAGES = ${JSON.stringify(of.languages)}, OPTIONAL = ${JSON.stringify(of.optional)};`;
  const source = of ? SOURCE.replace(/^\/\* @build \*\/.*$/m, () => line) : SOURCE;
  const listeners = {};
  const self = {
    registration: { scope: SCOPE, unregister: async () => true }, location: new URL(SCOPE), skipWaiting: async () => {},
    clients: { claim: async () => {}, matchAll: async () => world.pages.map((id) => ({ id })), get: async () => null },
    addEventListener: (name, f) => { listeners[name] = f; },
  };
  const navigator = { locks: { request: async (_name, options, f) => (f ?? options)({}) } };
  class PlainRequest { constructor(url, init) { this.url = url; Object.assign(this, init); } }
  vm.runInNewContext(source, {
    self, navigator, caches: world.caches, fetch: world.fetch, Request: PlainRequest,
    Response, URL, AbortController, crypto: webcrypto, setTimeout: (f, ms, v) => setTimeout(f, Math.min(ms, 50), v), console,
  });
  /** Dispatch an event and wait for all it holds the worker alive for. */
  const send = async (name, event = {}) => {
    const held = [];
    let answer;
    listeners[name]({ waitUntil: (p) => held.push(p), respondWith: (p) => { answer = p; }, ...event });
    const response = await answer;
    for (let i = 0; i < held.length; i += 1) await held[i];
    return response;
  };
  return {
    start: async () => { await send('install'); await send('activate'); },
    say: (language, page = 'page') => send('message', { data: { language }, source: { id: page } }),
    used: (file, page = 'page') => send('message', { data: { keep: file }, source: { id: page } }),
    appStarted: (page = 'page') => send('message', { data: { started: true }, source: { id: page } }),
    launch: (page) => send('fetch', { request: { method: 'GET', url: SCOPE, mode: 'navigate' }, resultingClientId: page }),
    get: (file, page = 'page') => send('fetch', { request: { method: 'GET', url: SCOPE + file, mode: 'cors' }, clientId: page }),
  };
}

test('a first visit keeps the language in use, and it is there offline', async () => {
  const world = browser(), v1 = build('v1');
  world.deployed = v1;
  const w = worker(world, v1);
  await w.start();
  assert.deepEqual(world.kept('v1'), [], 'no language is downloaded unasked');
  await w.say(v1.german);
  assert.deepEqual(world.kept('v1'), ['languages/de-v1.lang']);
  world.online = false;
  assert.equal(await (await w.launch('next')).text(), 'page v1');
  assert.equal(await (await w.get('languages/de-v1.lang', 'next')).text(), 'de v1');
  await assert.rejects(w.get('languages/fr-v1.lang', 'next'), 'one never used needs the network');
});

test('the last language said is the one kept; English keeps none', async () => {
  const world = browser(), v1 = build('v1');
  world.deployed = v1;
  const w = worker(world, v1);
  await w.start();
  await Promise.all([w.say(v1.german), w.say(v1.french)]);
  assert.deepEqual(world.kept('v1'), ['languages/fr-v1.lang']);
  await w.say(null);
  assert.deepEqual(world.kept('v1'), []);
  assert.ok(![...world.stores.keys()].some((name) => name.startsWith('solidcraft-app-language')));
  for (const wrong of [undefined, 'de', {}, { id: 'de', file: 1, sha256: '' }]) await w.say(wrong);
  assert.deepEqual(world.kept('v1'), []);
});

test('an update found by a launch or by the worker brings its own file for the language', async () => {
  for (const found of ['launch', 'worker']) {
    const world = browser(), v1 = build('v1'), v2 = build('v2');
    world.deployed = v1;
    const w1 = worker(world, v1);
    await w1.start();
    await w1.say(v1.german);
    world.deployed = v2;
    if (found === 'launch') assert.equal(await (await w1.launch('next')).text(), 'page v2');
    const w2 = worker(world, v2);
    await w2.start();
    assert.deepEqual(world.kept('v2'), ['languages/de-v2.lang'], found);
    world.online = false;
    assert.equal(await (await w2.launch('last')).text(), 'page v2');
    assert.equal(await (await w2.get('languages/de-v2.lang', 'last')).text(), 'de v2', found);
  }
});

test('a page of an updated build keeps that build’s file, before its worker takes over', async () => {
  const world = browser(), v1 = build('v1'), v2 = build('v2');
  world.deployed = v1;
  const w = worker(world, v1);
  await w.start();
  world.deployed = v2;
  await w.launch('next');
  await w.say(v2.german, 'next');
  assert.deepEqual(world.kept('v2'), ['languages/de-v2.lang']);
  assert.deepEqual(world.kept('v1'), []);
});

test('a language file that is not the build’s is never kept', async () => {
  const world = browser(), v1 = build('v1');
  world.deployed = v1;
  const w = worker(world, v1);
  await w.start();
  v1.site['languages/de-v1.lang'] = 'something else';
  await w.say(v1.german);
  assert.deepEqual(world.kept('v1'), []);
});

test('an update without the language in use, or from a build that lists none, still completes', async () => {
  const world = browser(), v1 = build('v1'), v2 = build('v2', ['fr']), v3 = build('v3', []);
  world.deployed = v1;
  const w = worker(world, v1);
  await w.start();
  await w.say(v1.german);
  world.deployed = v2;
  assert.equal(await (await w.launch('a')).text(), 'page v2');
  const old = JSON.parse(v3.site['build.json']);
  delete old.languages;
  v3.site['build.json'] = JSON.stringify(old);
  world.deployed = v3;
  assert.equal(await (await w.launch('b')).text(), 'page v3');
});

test('the unbuilt worker drops what was remembered of the language', async () => {
  const world = browser(), v1 = build('v1');
  world.deployed = v1;
  const w = worker(world, v1);
  await w.start();
  await w.say(v1.german);
  await w.used(RUNTIME[0]);
  await worker(world, null).start();
  assert.deepEqual([...world.stores.keys()], []);
});

/** What every visit downloads of a build. */
const program = ({ version }) => [`app-${version}.wasm`, 'index.html'];
const text = async (response) => (await response).text();

/** A first visit of `v1`, whose page came from the network; then `use`, and the app is up. */
async function firstVisit(v1, use = []) {
  const world = browser();
  world.deployed = v1;
  const w = worker(world, v1);
  await w.start();
  await w.appStarted();
  const first = world.askedNow();
  for (const file of use) {
    assert.equal(await text(w.get(file)), v1.site[file]);
    await w.used(file);
  }
  return { world, w, first };
}

/** `v2` is deployed, and found by a launch (page "next") or by the worker of a page left open. */
async function update(world, w1, v2, found) {
  world.deployed = v2;
  world.askedNow();
  if (found === 'launch') assert.equal(await text(w1.launch('next')), `page ${v2.version}`);
  const w2 = worker(world, v2);
  await w2.start();
  return w2;
}

test('a first visit without a plugin downloads the program alone, and works offline', async () => {
  const v1 = build('v1'), { world, w, first } = await firstVisit(v1);
  assert.deepEqual(first, program(v1), 'no plugin runtime, no cat, no link preview');
  assert.deepEqual(world.files('v1'), program(v1));
  world.online = false;
  assert.equal(await text(w.launch('next')), 'page v1');
  for (const file of [...RUNTIME, ...v1.drawing]) assert.equal((await w.get(file, 'next')).status, 503, file);
  await assert.rejects(w.get(RUNTIME[0]), 'the first page, whose files come from the network');
  world.online = true;
  assert.equal(await text(w.get(RUNTIME[0], 'next')), v1.site[RUNTIME[0]], 'the next try, online again');
});

test('a visit that uses a plugin keeps the whole runtime, and nothing else with it', async () => {
  const v1 = build('v1'), { world, w, first } = await firstVisit(v1, [RUNTIME[0]]);
  assert.deepEqual(first, program(v1));
  assert.deepEqual(world.files('v1'), [...program(v1), ...RUNTIME]);
  world.online = false;
  await w.launch('next');
  for (const file of RUNTIME) assert.equal(await text(w.get(file, 'next')), v1.site[file]);
  assert.equal((await w.get(v1.drawing[0], 'next')).status, 503);
});

test('the cat’s drawing is kept once a page has shown it', async () => {
  const v1 = build('v1'), { world, w } = await firstVisit(v1, [v1.drawing[0]]);
  assert.deepEqual(world.files('v1'), [...program(v1), ...v1.drawing].sort());
  world.online = false;
  await w.launch('next');
  for (const file of v1.drawing) assert.equal(await text(w.get(file, 'next')), v1.site[file]);
});

test('a file that is not optional, or not the build’s, is not kept by asking', async () => {
  const v1 = build('v1'), { world, w } = await firstVisit(v1);
  for (const file of ['link-preview.png', 'cat/catbowl-1.png', '', 7, null]) await w.used(file);
  assert.deepEqual(world.files('v1'), program(v1));
  v1.site[RUNTIME[1]] = 'something else';
  await w.used(RUNTIME[0]);
  assert.ok(!world.files('v1').includes(RUNTIME[1]));
});

test('an update brings the runtime to those who have it, downloaded only when it changed', async () => {
  for (const found of ['launch', 'worker']) {
    for (const runtime of ['jco 1', 'jco 2']) {
      const v1 = build('v1'), v2 = build('v2', [], { runtime }), { world, w } = await firstVisit(v1, [RUNTIME[0]]);
      const w2 = await update(world, w, v2, found);
      const downloaded = world.askedNow().filter((file) => file !== 'build.json');
      assert.deepEqual(downloaded, [...program(v2), ...(runtime === 'jco 1' ? [] : RUNTIME)], `${found}, ${runtime}`);
      world.online = false;
      assert.equal(await text(w2.launch('last')), 'page v2');
      for (const file of RUNTIME) assert.equal(await text(w2.get(file, 'last')), v2.site[file], `${found}, ${runtime}`);
    }
  }
});

test('an update without a plugin ever used downloads no runtime, and offline says so', async () => {
  for (const found of ['launch', 'worker']) {
    const v1 = build('v1'), v2 = build('v2', [], { runtime: 'jco 2' }), { world, w } = await firstVisit(v1);
    const w2 = await update(world, w, v2, found);
    await w2.appStarted();
    assert.deepEqual(world.files('v2'), program(v2), found);
    assert.ok(!world.askedNow().some((file) => RUNTIME.includes(file) || v2.drawing.includes(file)), found);
    world.online = false;
    await w2.launch('last');
    assert.equal((await w2.get(RUNTIME[0], 'last')).status, 503, found);
  }
});

test('an update brings a changed drawing of the cat only once the app has started', async () => {
  for (const found of ['launch', 'worker']) {
    const v1 = build('v1'), v2 = build('v2', [], { cat: '2' }), { world, w } = await firstVisit(v1, v1.drawing);
    const w2 = await update(world, w, v2, found);
    assert.ok(!world.askedNow().some((file) => file.startsWith('cat/')), found);
    await w2.appStarted();
    assert.deepEqual(world.askedNow(), v2.drawing, found);
    world.online = false;
    await w2.launch('last');
    for (const file of v2.drawing) assert.equal(await text(w2.get(file, 'last')), v2.site[file], found);
  }
});

test('whoever has a build from before the runtime was optional goes on having it', async () => {
  for (const found of ['launch', 'worker']) {
    const v1 = build('v1'), v2 = build('v2', [], { cat: '2' }), { world, w } = await firstVisit(v1);
    // As an earlier worker left it: every file kept, and no list of optional ones.
    const kept = await world.caches.open('solidcraft-app /cad/ v1');
    for (const file of [...RUNTIME, ...v1.drawing]) await kept.put(SCOPE + file, new Response(v1.site[file]));
    await kept.delete(`${SCOPE}build-optional`);
    const w2 = await update(world, w, v2, found);
    assert.ok(!world.askedNow().some((file) => RUNTIME.includes(file)), `${found}: the same runtime isn't downloaded again`);
    await w2.appStarted();
    world.online = false;
    await w2.launch('last');
    for (const file of [...RUNTIME, ...v2.drawing]) assert.equal(await text(w2.get(file, 'last')), v2.site[file], found);
  }
});

test('a page never gets another build’s runtime', async () => {
  const v1 = build('v1'), v2 = build('v2', [], { runtime: 'jco 2' }), { world, w } = await firstVisit(v1);
  await w.launch('next');
  world.deployed = v2;
  assert.equal((await w.get(RUNTIME[0], 'next')).status, 503);
  assert.deepEqual(world.files('v1'), program(v1));
});
