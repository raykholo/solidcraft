// Original browser adapter. The tool has private, empty WASI; guests receive only Craft imports.
let toolPromise;
let testTool;
// Tests use the same checksum-verified build assets without requiring a custom HTTP server.
export function configure_test_tool(tools, source) { if (!testTool) testTool = { tools, source }; }
const cache = [];
class ClosedResource {
  constructor() { throw new Error('the transpiler has no filesystem or terminal authority'); }
}
class OutputStream {
  blockingWriteAndFlush() {}
  write() {}
  flush() {}
  checkWrite() { return 65536n; }
}
class InputStream { blockingRead() { throw { tag: 'closed' }; } }
function toolImports() {
  return {
    'wasi:cli/environment': { getEnvironment: () => [] },
    'wasi:cli/exit': { exit: () => { throw new Error('transpiler exit'); } },
    'wasi:cli/stderr': { getStderr: () => new OutputStream() },
    'wasi:cli/stdout': { getStdout: () => new OutputStream() },
    'wasi:cli/stdin': { getStdin: () => new InputStream() },
    'wasi:cli/terminal-input': { TerminalInput: ClosedResource },
    'wasi:cli/terminal-output': { TerminalOutput: ClosedResource },
    'wasi:cli/terminal-stderr': { getTerminalStderr: () => undefined },
    'wasi:cli/terminal-stdin': { getTerminalStdin: () => undefined },
    'wasi:cli/terminal-stdout': { getTerminalStdout: () => undefined },
    'wasi:filesystem/preopens': { getDirectories: () => [] },
    'wasi:filesystem/types': { Descriptor: ClosedResource, DirectoryEntryStream: ClosedResource, filesystemErrorCode: () => undefined },
    'wasi:io/error': { Error: ClosedResource },
    'wasi:io/streams': { InputStream, OutputStream },
    'wasi:random/random': { getRandomBytes: len => { const bytes = new Uint8Array(Number(len)); for (let i = 0; i < bytes.length; i += 65536) crypto.getRandomValues(bytes.subarray(i, i + 65536)); return bytes; } },
  };
}
// Every run asks this about a component of a megabyte or more: a plain loop, not a call per byte.
function same(a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}
function hit(bytes, memory) { return cache.find(e => e.memory === memory && same(bytes, e.bytes)); }
// The transpiler is fetched when a plugin first needs it, and kept for offline use from then on.
const NEEDS_INTERNET = 'plugin runtime unreachable: Plugins need the internet the first time one is used in this browser. Connect to the internet, then try again or reload the page.';
async function runtimeFile(name) {
  const offline = () => { throw new Error(NEEDS_INTERNET); };
  const response = await fetch(new URL(`plugin-runtime/${name}`, document.baseURI)).catch(offline);
  // 503 is the service worker's answer for a file it neither has nor can get.
  if (response.status === 503) offline();
  if (!response.ok) throw new Error('missing pinned plugin runtime assets');
  // A connection that drops halfway fails here.
  return response.arrayBuffer().catch(offline);
}
async function loadTool() {
  const glue = 'js-component-bindgen-component-instantiation.js';
  // The script is read, not imported from its address: a browser may remember an import that failed
  // until the page is reloaded.
  const [source, ...modules] = testTool
    ? [testTool.source, ...await Promise.all(testTool.tools.map(bytes => WebAssembly.compile(bytes)))]
    : await Promise.all([
      runtimeFile(glue),
      ...['', '2', '3', '4'].map(async suffix => WebAssembly.compile(await runtimeFile(`js-component-bindgen-component.core${suffix}.wasm`))),
    ]);
  const sourceUrl = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
  let instantiateTool;
  try { ({ instantiate: instantiateTool } = await import(/* @vite-ignore */ sourceUrl)); } finally { URL.revokeObjectURL(sourceUrl); }
  const tool = await instantiateTool(path => modules[Number(/core(\d*)\.wasm$/.exec(path)[1] || 1) - 1], toolImports());
  if (!testTool) globalThis.solidcraftKeep?.(`plugin-runtime/${glue}`);
  return tool;
}
// `background` is the smaller memory the app allows a run nobody pressed for; each size is compiled apart.
export async function prepare(bytes, memory, background, meter) {
  bytes = bytes.slice();
  if (hit(bytes, memory)) return true;
  // One that failed is tried again by the next plugin, or the next try.
  toolPromise ??= loadTool().catch(error => { toolPromise = undefined; throw error; });
  const tool = await toolPromise;
  let output;
  try { output = tool.generate(bytes, { name: 'plugin', instantiation: { tag: 'sync' }, noTypescript: true, noNodejsCompat: true, base64Cutoff: 0 }); }
  catch (error) { if (error instanceof WebAssembly.RuntimeError) toolPromise = undefined; throw error; }
  const files = new Map(output.files);
  for (const [name, range] of output.inputFiles || []) files.set(name, bytes.slice(range.offset, range.offset + range.length));
  const allowed = new Set(['types','commands','log','control','clock','files','ui','ui-v2','ui-v3','design-state','user-storage','timer']);
  for (const name of output.imports) {
    // jco lists an import by its interface name, with or without the package version.
    const match = /^craft:plugin\/([^@]+)(?:@0\.2\.0)?$/.exec(name);
    if (!/^craft:host\/(?:grants|guidance)(?:@0\.1\.0)?$/.test(name) && (!match || !allowed.has(match[1]))) throw new Error(`unsupported component import: ${name}`);
  }
  const compile = async maximum => {
    const modules = new Map();
    for (const [name, content] of files) if (name.endsWith('.wasm')) modules.set(name, await WebAssembly.compile(meter(limitMemory(content, maximum))));
    return modules;
  };
  const modules = await compile(memory);
  const source = files.get('plugin.js');
  if (!source) throw new Error('transpiler emitted no instantiation glue');
  const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
  let instantiate;
  try { ({ instantiate } = await import(/* @vite-ignore */ url)); } finally { URL.revokeObjectURL(url); }
  if (typeof instantiate !== 'function') throw new Error('transpiler emitted no synchronous instantiate export');
  cache.push({ bytes, memory, modules, instantiate, imports: output.imports });
  if (background < memory) {
    // A plugin that starts with more memory than that still runs when pressed.
    try { cache.push({ bytes, memory: background, modules: await compile(background), instantiate, imports: output.imports }); }
    catch (error) { console.warn('plugin background runs are unavailable:', error); }
  }
  while (cache.length > 16) cache.shift();
  return false;
}
// Bound each locally defined Wasm32 memory before the browser compiles it. Imported memories
// can only come from another generated core module; arbitrary imports are never provided.
function limitMemory(bytes, maximum) {
  let pos = 8;
  const read = () => { let value = 0, shift = 0, byte; do { if (pos >= bytes.length || shift > 28) throw new Error('invalid wasm integer'); byte = bytes[pos++]; value += (byte & 127) * 2 ** shift; shift += 7; } while (byte & 128); return value; };
  const leb = value => { const out = []; do { const part = value % 128; value = Math.floor(value / 128); out.push(part | (value ? 128 : 0)); } while (value); return out; };
  const output = [...bytes.subarray(0, 8)];
  while (pos < bytes.length) {
    const id = bytes[pos++], size = read(), start = pos, end = start + size;
    if (end > bytes.length) throw new Error('invalid wasm section');
    let content;
    if (id === 5) {
      const count = read();
      if (count > 1) throw new Error('multiple memories are unsupported');
      content = [...leb(count)];
      for (let i = 0; i < count; i++) {
        const flags = read(), min = read(), max = flags & 1 ? read() : maximum;
        if (flags & ~1 || min > maximum) throw new Error('memory exceeds the approved Wasm32 limit');
        content.push(1, ...leb(min), ...leb(Math.min(max, maximum)));
      }
      if (pos !== end) throw new Error('invalid memory section');
    } else content = bytes.subarray(start, end);
    output.push(id, ...leb(content.length));
    // Avoid spreading large modules onto the JavaScript call stack.
    for (const byte of content) output.push(byte);
    pos = end;
  }
  return new Uint8Array(output);
}
export function ready(bytes, memory) { return Boolean(hit(bytes, memory)); }
export function invoke(bytes, memory, fuel, callback, kind, entry, params, event) {
  const fuelGlobal = new WebAssembly.Global({ value: 'i64', mutable: true }, BigInt(fuel));
  try { return invokeWithFuel(bytes, memory, fuelGlobal, callback, kind, entry, params, event); }
  catch (error) {
    if (error instanceof WebAssembly.RuntimeError && fuelGlobal.value === 0n) throw { craftFuelExhausted: true };
    throw error;
  }
}
// jco hands a WIT list of numbers over as a typed array (Uint32Array for list<u32>), which JSON writes
// as an object; the host reads lists, so typed arrays go out as plain arrays and 64-bit integers as text.
const plain = (_, value) => typeof value === 'bigint' ? value.toString() : ArrayBuffer.isView(value) && !(value instanceof DataView) ? Array.from(value, v => typeof v === 'bigint' ? v.toString() : v) : value;
// Keep conversions schema-specific: JSON strings returned by commands/storage/grants are opaque.
export function encode_wit(value) { return JSON.stringify(value, plain); }
export function host_value(iface, method, encoded) {
  const result = JSON.parse(encoded);
  if (!result.ok) throw result.error;
  if (iface === 'clock') return BigInt(result.value);
  if (iface === 'control' && method === 'usage') return Object.fromEntries(Object.entries(result.value).map(([key, value]) => [key, BigInt(value)]));
  if (iface === 'files' && method === 'readFile') return Uint8Array.from(result.value);
  // WIT option and unit use undefined, whereas the Rust JSON envelope uses null.
  return result.value === null ? undefined : result.value;
}
export function decode_event(encoded) {
  const event = JSON.parse(encoded);
  if (event.row === null) event.row = undefined;
  if (event.value === null) event.value = undefined;
  else if (event.value?.tag === 'integer') event.value.val = BigInt(event.value.val);
  return event;
}
function invokeWithFuel(bytes, memory, fuelGlobal, callback, kind, entry, params, event) {
  const prepared = hit(bytes, memory);
  if (!prepared) throw new Error('component must be prepared asynchronously before execution');
  const imports = {};
  for (const name of prepared.imports) {
    const iface = name.split('/')[1].split('@')[0];
    imports[name] = new Proxy({}, { get: (_, method) => (...args) => {
      return host_value(iface, method, callback(`${iface === 'commands' ? 'command' : (iface === 'ui-v2' || iface === 'ui-v3') ? 'ui' : iface}.${String(method).replace(/[A-Z]/g, c => '-' + c.toLowerCase())}`, encode_wit(args)));
    } });
  }
  const instance = prepared.instantiate(path => { const module = prepared.modules.get(path); if (!module) throw new Error('unknown core module'); return module; }, imports, (module, imports) => new WebAssembly.Instance(module, { ...imports, 'craft:fuel': { remaining: fuelGlobal } }));
  const iface = name => instance[`craft:plugin/${name}@0.2.0`] || instance[name.replace(/-([a-z])/g, (_, c) => c.toUpperCase())];
  const provider = iface('ui-provider-v3') || iface('ui-provider-v2') || iface('ui-provider');
  if (kind === 'describe') return encode_wit(provider.describe());
  if (provider) { const validated = JSON.parse(callback('$describe', encode_wit(provider.describe()))); if (!validated.ok) throw validated.error; }
  if (event) (iface('ui-provider-v3') || iface('ui-provider-v2') || iface('ui-provider')).onEvent(decode_event(event));
  return iface('entry').execute(entry, params);
}

export function check_imports(bytes, memory, capabilities) {
  const prepared = hit(bytes, memory);
  if (!prepared) throw new Error('component must be prepared asynchronously before execution');
  const granted = JSON.parse(capabilities);
  for (const name of prepared.imports) {
    const base = name.replace(/@[0-9.]+$/, '');
    const required = base === 'craft:host/grants' ? 'host@0.1'
      : base === 'craft:host/guidance' ? 'point-at@0.1'
      : base === 'craft:plugin/ui-v3' ? 'ui-controls@0.1'
      : base === 'craft:plugin/timer' ? 'timer@0.1'
      : /^craft:plugin\/ui(?:-v2)?$/.test(base) ? 'ui@0.1' : undefined;
    if (required && !(required === 'ui@0.1' ? granted.some(cap => /^ui@0\.[1-4]$/.test(cap)) : granted.includes(required))) throw { payload: { tag: 'permission-denied', val: required } };
  }
}
