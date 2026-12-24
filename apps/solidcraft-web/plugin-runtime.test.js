'use strict';
// Fetching the plugin runtime when a plugin first needs it (crates/craft-plugin-wasm's runtime.js),
// where it can't be reached. Running a component with it is that crate's browser tests' part.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const SOURCE = fs.readFileSync(path.join(__dirname, '../../crates/craft-plugin-wasm/src/browser/runtime.js'));

test('a plugin that can’t fetch the runtime says it needs the internet, and the next try fetches again', async (t) => {
  const { prepare } = await import(`data:text/javascript;base64,${SOURCE.toString('base64')}`);
  globalThis.document = { baseURI: 'https://app.example/cad/' };
  const browserFetch = globalThis.fetch;
  t.after(() => { globalThis.fetch = browserFetch; delete globalThis.document; delete globalThis.solidcraftKeep; });
  const kept = [];
  globalThis.solidcraftKeep = (file) => kept.push(file);
  let asked = [];
  const answers = {
    'offline': [async () => { throw new TypeError('Failed to fetch'); }, /unreachable: Plugins need the internet/],
    'the service worker has none': [async () => new Response('', { status: 503 }), /unreachable: Plugins need the internet/],
    'the connection drops halfway': [async () => new Response(new ReadableStream({ start: (c) => c.error(new TypeError('network error')) })), /unreachable: Plugins need the internet/],
    'not on the site': [async () => new Response('', { status: 404 }), /missing pinned plugin runtime assets/],
  };
  for (const [what, [answer, message]] of Object.entries(answers)) {
    asked = [];
    globalThis.fetch = (url) => { asked.push(url.href); return answer(); };
    await assert.rejects(prepare(new Uint8Array(8), 16, 16, (bytes) => bytes), message, what);
    assert.equal(asked.length, 5, `${what}: the script and four modules`);
    assert.ok(asked.every((url) => url.startsWith('https://app.example/cad/plugin-runtime/')));
  }
  assert.deepEqual(kept, [], 'nothing to keep yet');
});
