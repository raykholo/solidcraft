// SolidCraft's service worker: the web app keeps working offline and updates itself.
//
// `cargo xtask web-offline` (Trunk's post_build hook) writes the build into the line below: the
// version (workspace version + a hash of every built file) and the files to keep, each with its
// SHA-256, and the same as `build.json` next to it. Files the app only fetches when it needs
// them (the CJK font) aren't kept: they come from the network. Of the language files
// (`languages/`) only the one in use is kept: the page says which that is (LANGUAGE), and an
// update keeps the new build's file for it with the rest.
//
// OPTIONAL files aren't kept with the build either, but once something in this browser has used them:
// the plugin runtime (group "plugins") and the cat's drawing (group "cat"). The page says so (`keep`
// and one of the files), and the whole group is kept, for offline visits and in every later build
// (USED). An update brings the plugin runtime with the rest of the build, and the cat's drawing once
// the app has started (`started`). Each build's cache lists its own (OPTIONAL_LIST), so a page only
// ever gets the ones of the build it started. Offline, one never used is answered with a 503.
//
// Every download is checked against its SHA-256: a deployment that lands mid-download (another build's `index.html`) fails
// the download instead of mixing into the kept build. A new build changes this file, so the
// browser installs the new worker, which keeps the whole new build before taking over.
//
// A launch only ever starts a build whose every file is kept, so a half-downloaded update can't
// break it. It asks for `build.json` (waiting at most NAVIGATE_TIMEOUT_MS): offline, slow or
// unchanged, the kept build starts; when a new build is deployed, it is downloaded first
// (waiting at most UPDATE_TIMEOUT_MS; the download goes on in the background after that) and
// started. When the site has no `build.json` (the app was removed), launches go to the network,
// the kept build answering when that fails. So they do when `build.json` is redirected or
// refused (a sign-in in front of the app): the browser then shows the sign-in. Each page then
// gets its files from the build it started (remembered in PAGES), never from another build
// with a file of the same name.
//
// A cache is only deleted when nothing uses it: a download holds its lock (Web Locks, shared,
// in any tab or worker; the browser releases it when the download ends or its worker stops), and
// an open page uses the build it started. Then unfinished downloads are dropped, and so are
// builds replaced by a newer worker (RETIRED). The origin is shared with other apps (github.io)
// and other copies of this one (the release zip works from any path): only caches named after
// this worker's path (CACHE_PREFIX…, PAGES) are ever touched.
//
// Unbuilt (VERSION "dev", as debug builds get it), the worker retires: it drops what a release
// build kept and unregisters, so `trunk serve` after `trunk serve --release --no-autoreload`
// shows the development build. Deploying this file unbuilt switches the worker off for everyone.
/* @build */ const VERSION = "dev", FILES = [], LANGUAGES = [], OPTIONAL = [];
const RETIRE = VERSION === "dev";

const PATH = new URL(self.registration.scope).pathname;
const CACHE_PREFIX = `solidcraft-app ${PATH} `;
const CACHE = CACHE_PREFIX + VERSION;
/** Which build each open page started: page id → cache name (or NETWORK). */
const PAGES = `solidcraft-app-pages ${PATH}`;
/** The id of the language the app was last used in, when that language is a file of its own. */
const LANGUAGE = `solidcraft-app-language ${PATH}`;
const LANGUAGE_ENTRY = "~language";
/** The groups of optional files used in this browser: an entry each. */
const USED = `solidcraft-app-used ${PATH}`;
/** The group an update brings before it starts; the others wait until the app has started. */
const WITH_BUILD = "plugins";
/** The entry with the optional files of a build (group, file and SHA-256). */
const OPTIONAL_LIST = "build-optional";
/** A page that came from the network gets its files from there too. */
const NETWORK = "network";
const NAVIGATE_TIMEOUT_MS = 4000;
const UPDATE_TIMEOUT_MS = 20000;
/** The entry that marks a cache as holding its whole build. */
const COMPLETE = "build-complete";
/** The entry that marks a build replaced by a newer worker. */
const RETIRED = "build-retired";
/** A page remembered this recently may still be loading (not yet listed among the clients). A slow
 * device can take minutes between the launch's answer and the page appearing; a live page's record is
 * kept for as long as it is listed. */
const PAGE_LOADING_MS = 10 * 60 * 1000;

const url = (file) => new URL(file, self.registration.scope).href;
const has = (name, entry) => caches.match(url(entry), { cacheName: name }).then(Boolean);
/** A kept build holds its whole app: COMPLETE, or kept by an earlier worker that left the separate
 * Forms worker's files for later ("build-usable"); this build has none. */
const whole = async (name) => (await has(name, COMPLETE)) || has(name, "build-usable");

/** Run `fn` while using the cache `name`: it isn't deleted meanwhile. */
const using = (name, fn) => navigator.locks.request(name, { mode: "shared" }, fn);

/** Delete the cache `name` if nothing is using it and `unwanted()` (asked once no one can start to) agrees. */
const drop = (name, unwanted) =>
  navigator.locks.request(name, { ifAvailable: true }, async (free) => free && (await unwanted()) && caches.delete(name));

const hex = (buffer) => Array.from(new Uint8Array(buffer), (b) => b.toString(16).padStart(2, "0")).join("");
const digest = async (body) => hex(await crypto.subtle.digest("SHA-256", body));

/** A file's bytes and headers, fetched with HTTP cache mode `mode`; fails unless they are this build's. */
async function download(file, sha256, mode, signal) {
  const response = await fetch(new Request(url(file), { cache: mode }), { signal });
  if (!response.ok) throw new Error(`${file}: HTTP ${response.status}`);
  const body = await response.arrayBuffer();
  if ((await digest(body)) !== sha256) throw new Error(`${file}: not this build's`);
  return [body, response.headers];
}

/** The bytes of a file of a build as a response to keep. */
async function fetched(file, sha256, signal) {
  // The browser's HTTP cache first (the page has just loaded most files), which saves asking
  // the server. A copy only counts when its SHA-256 is this build's, so a stale one never mixes
  // builds; anything else is revalidated with the server (`no-cache`).
  const cached = await download(file, sha256, "force-cache", signal).catch(() => null);
  const [body, headers] = cached || (await download(file, sha256, "no-cache", signal));
  return new Response(body, { headers });
}

/** The same file as an earlier build kept it, or undefined: most updates leave the optional files as they were. */
async function keptBefore(file, sha256) {
  for (const name of await caches.keys()) {
    const kept = name.startsWith(CACHE_PREFIX) && (await caches.match(url(file), { cacheName: name }));
    if (kept && (await digest(await kept.clone().arrayBuffer())) === sha256) return kept;
  }
}

/** Put the files of a build that `cache` lacks into it. The first one that fails cancels the others. */
async function fill(cache, files) {
  const cancel = new AbortController();
  const results = await Promise.allSettled(
    files.map(async ({ file, sha256, group }) => {
      try {
        if (await cache.match(url(file))) return;
        const before = group && (await keptBefore(file, sha256));
        await cache.put(url(file), before || (await fetched(file, sha256, cancel.signal)));
      } catch (error) {
        cancel.abort();
        throw error;
      }
    }),
  );
  const failed = results.find((r) => r.status === "rejected");
  if (failed) throw failed.reason;
}

/** The optional files of the kept build `name`; null when an earlier worker kept it, which wrote no list. */
const optionalOf = (name) => caches.match(url(OPTIONAL_LIST), { cacheName: name }).then((list) => (list ? list.json() : null));

const remember = async (group) => (await caches.open(USED)).put(url(group), new Response(""));

/**
 * The groups among the files `optional` that were used in this browser. A build with no list is from
 * before they were optional: it has them all, so whoever has that build goes on having them.
 */
async function usedOf(optional) {
  let all = false;
  for (const name of await caches.keys()) {
    if (name.startsWith(CACHE_PREFIX) && (await whole(name)) && !(await optionalOf(name))) all = true;
  }
  const used = [];
  for (const group of new Set(optional.map((f) => f.group))) {
    if (all) await remember(group);
    if (all || (await has(USED, group))) used.push(group);
  }
  return used;
}

/** The downloads of a group under way: a page asks for a group's files all at once. */
const filling = new Map();

/** Keep the optional files `group` of the kept build `name`. */
function keepGroup(name, group) {
  const key = `${name} ${group}`;
  if (!filling.has(key)) {
    const kept = using(name, async () => {
      if (!(await whole(name))) return;
      const files = ((await optionalOf(name)) ?? []).filter((f) => f.group === group);
      await fill(await caches.open(name), files);
    });
    filling.set(key, kept.finally(() => filling.delete(key)));
  }
  return filling.get(key);
}

/**
 * The page `client` has used the optional file `file`: keep its group from now on. Or, with no file, its
 * app has started: keep the groups in use that an update left for later. In the page's build, and in this
 * worker's, which the next launch starts.
 */
async function keepOptional(client, file) {
  const page = await startedBy(client).catch(() => null);
  const builds = new Map();
  for (const name of [page, CACHE]) if (name && name !== NETWORK) builds.set(name, (await optionalOf(name)) ?? []);
  const listed = [...builds.values()].flat();
  const group = listed.find((f) => f.file === file)?.group;
  if (file && !group) return;
  if (group) await remember(group);
  const groups = group ? [group] : await usedOf(listed);
  for (const name of builds.keys()) for (const each of groups) await keepGroup(name, each).catch(() => {});
}

/** The entry of `languages` (a build's language files) for the language in use, if it has a file. */
async function languageInUse(languages) {
  const id = await caches.match(url(LANGUAGE_ENTRY), { cacheName: LANGUAGE }).then((r) => r?.text());
  return id && languages.find((language) => language.id === id);
}

/**
 * Keep every file of a build, the file of the language in use, and the plugin runtime where it was used (an earlier partial download is
 * resumed, and what a first visit's page already kept is used: index.html puts only files with this
 * build's SHA-256 here); resolves to its cache's name. The first file that fails cancels the others.
 */
function keep(version, files, languages, optional) {
  const name = CACHE_PREFIX + version;
  return using(name, async () => {
    const cache = await caches.open(name);
    await cache.delete(url(RETIRED)); // Back in use (a rollback).
    const used = await usedOf(optional);
    await cache.put(url(OPTIONAL_LIST), new Response(JSON.stringify(optional)));
    // Also for a complete build: the worker before this one may have kept it without them.
    const runtime = optional.filter((f) => f.group === WITH_BUILD && used.includes(f.group));
    if (await has(name, COMPLETE)) {
      await fill(cache, runtime);
      return name;
    }
    const language = await languageInUse(languages).catch(() => null);
    await fill(cache, [...files, ...(language ? [language] : []), ...runtime]);
    await cache.put(url(COMPLETE), new Response(version));
    return name;
  });
}

const pageEntry = (id) => url(`~page/${encodeURIComponent(id)}`);

/** Remember which build a page started. */
async function started(id, build) {
  if (!id) return;
  const record = JSON.stringify({ build, at: Date.now() });
  await (await caches.open(PAGES)).put(pageEntry(id), new Response(record));
}

/**
 * The build a page started, or null when it was not remembered. Never this worker's build instead:
 * after an update that is another build than the page's, and its files would be mixed into the page.
 */
async function startedBy(id) {
  const response = id ? await caches.match(pageEntry(id), { cacheName: PAGES }) : null;
  return response ? (await response.json()).build : null;
}

/**
 * The app in the page `client` uses `language` now (its id, file and SHA-256), or null for one that has
 * no file: remember that for updates, and keep the file, and no other language's, with the page's build.
 */
async function keepLanguage(client, language) {
  if (language) await (await caches.open(LANGUAGE)).put(url(LANGUAGE_ENTRY), new Response(language.id));
  else await caches.delete(LANGUAGE);
  // A page from the network (a first visit) starts offline from this worker's build next time, so that
  // build's file is the one to keep.
  const started = await startedBy(client).catch(() => null);
  const name = started && started !== NETWORK ? started : CACHE;
  const file = language && name === CACHE ? LANGUAGES.find(({ id }) => id === language.id) : language;
  await using(name, async () => {
    if (!(await whole(name))) return;
    const cache = await caches.open(name);
    if (file && !(await cache.match(url(file.file)))) await cache.put(url(file.file), await fetched(file.file, file.sha256));
    for (const request of await cache.keys()) {
      if (request.url.startsWith(url("languages/")) && !(file && request.url === url(file.file))) await cache.delete(request);
    }
  });
}

/** One at a time, in the order they were said, so the last one is what stays. */
let languageKept = Promise.resolve();
self.addEventListener("message", (event) => {
  const { keep: file, started: running, language } = event.data ?? {};
  if (!RETIRE && (running === true || (file && typeof file === "string"))) {
    event.waitUntil(keepOptional(event.source?.id, file).catch(() => {}));
    return;
  }
  const valid = language === null || ["id", "file", "sha256"].every((key) => typeof language?.[key] === "string");
  if (RETIRE || !valid) return;
  languageKept = languageKept.then(() => keepLanguage(event.source?.id, language)).catch(() => {});
  event.waitUntil(languageKept);
});

/** The builds open pages use (pages closed since are forgotten). */
async function inUse() {
  const open = new Set((await self.clients.matchAll({ includeUncontrolled: true })).map((c) => c.id));
  const pages = await caches.open(PAGES);
  const builds = new Set();
  for (const request of await pages.keys()) {
    const id = decodeURIComponent(request.url.split("~page/")[1] ?? "");
    const record = await pages.match(request).then((r) => r?.json()).catch(() => null);
    if (record && (open.has(id) || Date.now() - record.at < PAGE_LOADING_MS)) builds.add(record.build);
    else await pages.delete(request);
  }
  return builds;
}

/** Drop unfinished downloads nothing is using, and replaced builds no open page uses. */
async function sweep() {
  for (const name of await caches.keys()) {
    if (!name.startsWith(CACHE_PREFIX) || name === CACHE) continue;
    await drop(name, async () => !(await whole(name)) || ((await has(name, RETIRED)) && !(await inUse()).has(name)));
  }
}

self.addEventListener("install", (event) => {
  // Clean up first: a page open for days sees updates (and failed ones) without any launch.
  const install = () => sweep().catch(() => {}).then(() => keep(VERSION, FILES, LANGUAGES, OPTIONAL));
  event.waitUntil(RETIRE ? self.skipWaiting() : install().then(() => self.skipWaiting()));
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      if (RETIRE) {
        for (const name of await caches.keys()) if (name.startsWith(CACHE_PREFIX) || [PAGES, LANGUAGE, USED].includes(name)) await caches.delete(name);
        return self.registration.unregister();
      }
      const older = (await caches.keys()).filter((name) => name.startsWith(CACHE_PREFIX) && name !== CACHE);
      // Claim first: from the moment this worker is the active one, a page the old worker controlled has
      // no controller until it is claimed, and a request it makes then goes straight to the network, which
      // serves the newest build, not the page's. Nothing slow goes before this.
      await self.clients.claim();
      for (const name of older) await (await caches.open(name)).put(url(RETIRED), new Response(""));
      await sweep();
      // With no earlier build kept, the pages open when the first worker takes over came from the
      // network, and get their files from it. After an update a page with no record is not
      // assumed to be anything: its record may only be late, and the network now serves a newer
      // build than the page's.
      if (!older.length) {
        for (const client of await self.clients.matchAll({ includeUncontrolled: true })) {
          if (!(await startedBy(client.id).catch(() => null))) await started(client.id, NETWORK).catch(() => {});
        }
      }
    })(),
  );
});

/** The promise's value, or null when it fails or takes longer than `ms`. */
function within(ms, promise) {
  return Promise.race([promise.catch(() => null), new Promise((resolve) => setTimeout(resolve, ms, null))]);
}

/** No app is deployed here any more (the server says `build.json` doesn't exist). */
const GONE = "gone";

/** The site wants a sign-in first (`build.json` is redirected, often to another origin, or refused). */
const SIGN_IN = "sign-in";

/** The deployed build's version and files, GONE, SIGN_IN, or null (unknown: offline, failing, invalid). */
async function deployed() {
  // `manual`: a redirect to another origin would only fail (CORS), looking like being offline.
  const response = await fetch(url("build.json"), { cache: "no-cache", redirect: "manual" });
  if (response.type === "opaqueredirect" || response.status === 401 || response.status === 403) return SIGN_IN;
  if (response.status === 404 || response.status === 410) return GONE;
  const build = response.ok ? await response.json() : null;
  const valid = build && typeof build.version === "string" && Array.isArray(build.files);
  if (!valid) return null;
  const languages = Array.isArray(build.languages) ? build.languages : [];
  const optional = Array.isArray(build.optional) ? build.optional : [];
  const listed = [...build.files, ...languages, ...optional].every((f) => typeof f.file === "string" && typeof f.sha256 === "string");
  return listed && optional.every((f) => typeof f.group === "string") ? { ...build, languages, optional } : null;
}

/** Keep the worker alive for `promise` (allowed while the launch is being answered). */
function extend(event, promise) {
  try {
    event.waitUntil(promise.catch(() => {}));
  } catch {
    // The event has ended; the work goes on while the worker runs.
  }
}

/** A launch: the start page of a complete build (whatever query the URL has: `?sample`), and that build. */
async function launch(event) {
  const kept = await caches.match(url("index.html"), { cacheName: CACHE });
  if (!kept) return [await fetch(event.request), NETWORK]; // Nothing kept yet (the first visit).
  extend(event, sweep());
  const build = await within(NAVIGATE_TIMEOUT_MS, deployed());
  if (build === SIGN_IN) return [await fetch(event.request), NETWORK];
  if (build === GONE) {
    const page = await fetch(event.request).catch(() => null);
    return page && page.ok ? [page, NETWORK] : [kept, CACHE];
  }
  if (!build || build.version === VERSION) return [kept, CACHE];
  const download = keep(build.version, build.files, build.languages, build.optional);
  extend(event, download);
  const name = await within(UPDATE_TIMEOUT_MS, download);
  const page = name && (await caches.match(url("index.html"), { cacheName: name }));
  return page ? [page, name] : [kept, CACHE];
}

/**
 * A launch that fails unexpectedly still starts the kept build (or asks the network). A newer
 * worker only takes over once the launch has ended, by when its page is remembered (in use).
 */
async function launchOrKept(event) {
  let page, build;
  try {
    [page, build] = await launch(event);
  } catch {
    page = await caches.match(url("index.html"), { cacheName: CACHE }).catch(() => null);
    build = page ? CACHE : NETWORK;
    page = page || (await fetch(event.request));
  }
  await started(event.resultingClientId, build).catch(() => {});
  return page;
}

/** A page's files (and its workers') come from the build it started, else the network. */
async function asset(event) {
  const build = await startedBy(event.clientId).catch(() => null);
  // A dedicated worker a page starts (the Forms compute worker, which runs the page's own wasm) gets
  // its files from the page's build too.
  if (event.request.destination === "worker" && event.resultingClientId && build) await started(event.resultingClientId, build).catch(() => {});
  const options = { cacheName: build, ignoreSearch: true };
  if (build && build !== NETWORK) {
    const kept = await caches.match(event.request, options);
    if (kept) return kept;
    // An optional file not kept yet. Never just the network's: that may be another build's by now.
    const file = event.request.url.split(/[?#]/)[0];
    const group = (await optionalOf(build).catch(() => null))?.find((f) => url(f.file) === file)?.group;
    if (group) {
      const now = await keepGroup(build, group).then(() => caches.match(event.request, options)).catch(() => null);
      return now || new Response("This part of the app needs the internet the first time it is used.", { status: 503, headers: { "Content-Type": "text/plain" } });
    }
  }
  // A worker whose page isn't known (a browser that doesn't say which worker a worker script
  // starts): this service worker's build's copy, else the network. The app's script is named after
  // its contents, so its copy is the page's own.
  if (!build && (await self.clients.get(event.clientId).catch(() => null))?.type === "worker") {
    return (await caches.match(event.request, { cacheName: CACHE, ignoreSearch: true })) || fetch(event.request);
  }
  // A page whose build is not known, or whose build's copy is gone, would get another build's files
  // (a mixed page that never starts). It fails visibly instead: reloading starts a whole build.
  if (!build || (build !== NETWORK && !(await caches.has(build)))) {
    return new Response("This page's version of the app is no longer kept. Reload the page.", { status: 503, headers: { "Content-Type": "text/plain" } });
  }
  return fetch(event.request);
}

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (RETIRE || request.method !== "GET" || new URL(request.url).origin !== self.location.origin) return;
  const path = request.url.split(/[?#]/)[0];
  const start = request.mode === "navigate" && (path === url("") || path === url("index.html"));
  event.respondWith(start ? launchOrKept(event) : asset(event));
});
