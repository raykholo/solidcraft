// Links the app's WebGL programs while the app is still downloading (index.html starts this worker
// where the app will draw with WebGL).
//
// WebGL links a program when a draw first needs it, and wgpu asks for the result at once, which
// stops the page: 0.1 to 0.5 s for each large program of a first visit. The browser keeps linked
// programs, by their text, for every context. So this worker links the same programs in a context
// of its own and lets the browser do that in the background (KHR_parallel_shader_compile); the
// app's own link then finds them. Not finding one costs what it cost before.
//
// The programs come from programs-ahead.json, which scripts/web-programs-ahead.py writes for each
// release build:
//   { "version": 1, "variants": [{ "glsl", "with", "without", "shaders": [text],
//     "programs": [{ "vertex", "fragment": index in shaders, "attributes": [[index, name]] }] }] }
//
// A variant is for browsers with that GLSL version, every extension of `with` and none of
// `without`. What changes the text wgpu writes (wgpu-hal 30 gles, naga 30 back/glsl):
//   - the GLSL version: always "300 es" with WebGL2;
//   - `GL_EXT_texture_shadow_lod` (textureLod instead of textureGrad on shadow maps): wgpu looks for
//     the name with GL_ in front, which no browser reports;
//   - draw parameters, binding layouts, image bounds checks, storage buffers, and early depth tests:
//     desktop OpenGL or OpenGL ES 3.1 only.
// The attributes' and textures' places come from the shaders and the pipeline layout, never from the
// device's limits; with GLSL 300 es they are in the text, so no attribute is bound by name. So one
// variant serves every browser today.
"use strict";

const LIST = "programs-ahead.json";
/** How often to ask whether programs are done, and for how long. */
const POLL_MS = 100, GIVE_UP_MS = 60000;
const SOFTWARE = /swiftshader|llvmpipe|softpipe|lavapipe|software|basic render|mesa offscreen/i;

/** The list's variant for this browser, or null (also for a list that isn't whole). */
function variantFor(list, glsl, extensions) {
  const texts = (value) => Array.isArray(value) && value.every((t) => typeof t === "string");
  if (list?.version !== 1 || !Array.isArray(list.variants)) return null;
  const variant = list.variants.find(
    (v) => v && texts(v.with) && texts(v.without) && v.glsl === glsl && v.with.every((e) => extensions.includes(e)) && !v.without.some((e) => extensions.includes(e)),
  );
  if (!variant || !texts(variant.shaders) || !Array.isArray(variant.programs)) return null;
  const whole = (p) =>
    typeof variant.shaders[p?.vertex] === "string" &&
    typeof variant.shaders[p.fragment] === "string" &&
    Array.isArray(p.attributes) &&
    p.attributes.every((a) => Array.isArray(a) && Number.isInteger(a[0]) && typeof a[1] === "string");
  return variant.programs.every(whole) ? variant : null;
}

/** A context to link in, or why there is none. */
function context() {
  // `antialias: false`, as wgpu asks for the app's.
  const gl = typeof OffscreenCanvas === "function" ? new OffscreenCanvas(1, 1).getContext("webgl2", { antialias: false }) : null;
  if (!gl) return { skipped: "no WebGL2" };
  const parallel = gl.getExtension("KHR_parallel_shader_compile");
  const names = gl.getExtension("WEBGL_debug_renderer_info");
  const skipped = !parallel ? "no parallel linking" : SOFTWARE.test(gl.getParameter(names ? names.UNMASKED_RENDERER_WEBGL : gl.RENDERER)) ? "software renderer" : null;
  if (skipped) release(gl);
  return skipped ? { skipped } : { gl, parallel };
}

/** Give the context back at once, not when it is collected. */
function release(gl) {
  gl.getExtension("WEBGL_lose_context")?.loseContext();
}

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

/** `tell` gets the counts whenever they change; resolves when the context is given back. */
async function linkAhead(tell) {
  const { gl, parallel, skipped } = context();
  if (skipped) return tell({ skipped });
  const programs = [];
  try {
    const response = await fetch(LIST, { priority: "low" });
    const list = response.ok ? await response.json().catch(() => null) : null;
    // "WebGL GLSL ES 3.00 (what the browser adds)"
    const variant = variantFor(list, gl.getParameter(gl.SHADING_LANGUAGE_VERSION).split(" (")[0], gl.getSupportedExtensions() ?? []);
    if (!variant) return tell({ skipped: "no list for this browser" });

    const shaders = new Map();
    const shader = (index, type) => {
      if (!shaders.has(index)) {
        const made = gl.createShader(type);
        gl.shaderSource(made, variant.shaders[index]);
        gl.compileShader(made);
        shaders.set(index, made);
      }
      return shaders.get(index);
    };
    // One program a task, each sent on its way at once, so that the app's own drawing gets its turn
    // in the browser's graphics process.
    for (const { vertex, fragment, attributes } of variant.programs) {
      const program = gl.createProgram();
      gl.attachShader(program, shader(vertex, gl.VERTEX_SHADER));
      gl.attachShader(program, shader(fragment, gl.FRAGMENT_SHADER));
      for (const [index, name] of attributes) gl.bindAttribLocation(program, index, name);
      gl.linkProgram(program);
      gl.flush();
      programs.push(program);
      tell({ asked: programs.length });
      await wait(0);
    }
    for (const made of shaders.values()) gl.deleteShader(made);

    // Only COMPLETION_STATUS_KHR may be asked of a program that is being linked: anything else waits.
    let ready = 0;
    for (const end = performance.now() + GIVE_UP_MS; performance.now() < end; await wait(POLL_MS)) {
      const before = ready;
      // A lost context answers that everything is done.
      while (!gl.isContextLost() && ready < programs.length && gl.getProgramParameter(programs[ready], parallel.COMPLETION_STATUS_KHR)) {
        // It is done, so its result costs nothing, and asking has the browser finish with it.
        gl.getProgramParameter(programs[ready], gl.LINK_STATUS);
        ready += 1;
      }
      if (ready !== before) tell({ ready });
      if (ready === programs.length || gl.isContextLost()) break;
    }
  } finally {
    // The kept programs belong to the browser, not to this context: they are found after it is gone.
    // (A program still being linked would be dropped, so this comes last.)
    for (const program of programs) gl.deleteProgram(program);
    release(gl);
  }
}

self.addEventListener(
  "message",
  async ({ data: opened }) => {
    // `ms`: how long after the page opened.
    const tell = (news) => self.postMessage({ ...news, ms: Math.round(performance.timeOrigin + performance.now() - opened) });
    await linkAhead(tell).catch(() => {});
    self.close();
  },
  { once: true },
);
