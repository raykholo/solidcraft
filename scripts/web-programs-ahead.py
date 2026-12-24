#!/usr/bin/env python3
"""Write a built web app's programs-ahead.json: the WebGL programs it links, in the order it links them.

    python3 scripts/web-programs-ahead.py <the built site's folder>

apps/solidcraft-web/programs-ahead.js compiles these while the app is still downloading, so that a
first visit finds them in the browser's program cache. The script opens the site in headless Chrome
with WebGL, uses it (start page, empty design, box, mouse-over, selection, section view, then a still
view, where SolidCat makes the programs a gesture may need), and notes the text and attribute
bindings of every program linked. `cargo xtask web-offline` runs it after a
release build, before it lists the site's files.

The same site gives the same file, byte for byte: Chrome always draws with its own software
renderer here, whatever the computer has, and wgpu writes the same text for every WebGL2 browser
(programs-ahead.js says what could change it). Every step waits until nothing more is linked;
only on a machine too slow for the still view's time is the list shorter, and a warning says so.

Chrome comes from CHROME or the usual places. Without it, or when a step fails, no file is left
behind, one line says so, and the site works as before. Python's standard library only.
"""
import base64
import functools
import glob
import http.server
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

FILE = "programs-ahead.json"
VERSION = 1
VERTEX_SHADER, FRAGMENT_SHADER = 0x8B31, 0x8B30
# The extensions that change the text wgpu writes for WebGL2 (programs-ahead.js explains).
TEXT_EXTENSIONS = ["GL_EXT_texture_shadow_lod"]
# The software renderer takes seconds for a large program; the whole visit takes a few minutes at most.
TIME_LIMIT = 480
# A step is over when nothing was linked for this long, with frames drawn meanwhile.
QUIET = 2.0
# The app rests up to a second between programs it links in a still view, and a frame can take as long.
STILL_QUIET, STILL_LIMIT = 6.0, 180

# Runs in the page before its own scripts.
NOTE_PROGRAMS = """(() => {
  const gl = WebGL2RenderingContext.prototype, text = new WeakMap(), parts = new WeakMap();
  const seen = window.__programs = { glsl: null, supported: [], links: [] };
  const of = (program) => parts.get(program) ?? parts.set(program, { shaders: [], attributes: [] }).get(program);
  const wrap = (name, note) => { const real = gl[name]; gl[name] = function (...args) { note.call(this, ...args); return real.apply(this, args); }; };
  wrap("shaderSource", (shader, source) => text.set(shader, source));
  wrap("attachShader", function (program, shader) { of(program).shaders.push([this.getShaderParameter(shader, this.SHADER_TYPE), text.get(shader)]); });
  wrap("bindAttribLocation", (program, index, name) => of(program).attributes.push([index, name]));
  wrap("linkProgram", function (program) {
    if (!seen.glsl) {
      seen.glsl = this.getParameter(this.SHADING_LANGUAGE_VERSION);
      seen.supported = this.getSupportedExtensions();
    }
    seen.links.push(structuredClone(of(program)));
  });
})()"""

READY = "!!window.solidcraft && !document.getElementById('solidcraft_loading')"
FAILED = "(document.getElementById('solidcraft_loading')?.textContent ?? '').match(/failed to start.*/)?.[0] ?? null"
FRAMES = "new Promise((done) => { let n = 3; const next = () => --n ? requestAnimationFrame(next) : done(window.__programs.links.length); requestAnimationFrame(next); })"


class Failed(Exception):
    pass


def find_chrome():
    if os.environ.get("CHROME"):
        return os.environ["CHROME"]
    installed = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ]
    names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"]
    return next((p for p in installed if os.path.isfile(p)), None) or next(filter(None, map(shutil.which, names)), None)


class Tab:
    """Chrome's first tab, driven over the DevTools protocol (a small WebSocket client)."""

    def __init__(self, port, deadline):
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=30) as answer:
            page = next((t for t in json.load(answer) if t["type"] == "page"), None)
        if page is None:
            raise Failed("Chrome has no page to drive")
        path = page["webSocketDebuggerUrl"].split(f":{port}", 1)[1]
        self.deadline, self.calls = deadline, 0
        self.socket = socket.create_connection(("127.0.0.1", port), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        self.socket.sendall(
            f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode()
        )
        self.stream = self.socket.makefile("rb")
        if b" 101 " not in self.stream.readline():
            raise Failed("Chrome refused the DevTools connection")
        while self.stream.readline().strip():
            pass

    def _send(self, opcode, data):
        length = len(data)
        if length < 126:
            size = bytes([0x80 | length])
        elif length < 1 << 16:
            size = bytes([0x80 | 126]) + struct.pack(">H", length)
        else:
            size = bytes([0x80 | 127]) + struct.pack(">Q", length)
        # A client's frames are masked; a mask of zeros leaves the data as it is.
        self.socket.sendall(bytes([0x80 | opcode]) + size + bytes(4) + data)

    def _exactly(self, count):
        data = self.stream.read(count)
        if data is None or len(data) != count:
            raise Failed("Chrome closed the DevTools connection")
        return data

    def _receive(self):
        message = b""
        while True:
            self.socket.settimeout(max(0.1, self.deadline - time.monotonic()))
            first, length = self._exactly(2)
            length &= 0x7F
            if length == 126:
                (length,) = struct.unpack(">H", self._exactly(2))
            elif length == 127:
                (length,) = struct.unpack(">Q", self._exactly(8))
            data, opcode = self._exactly(length), first & 0x0F
            if opcode == 9:
                self._send(10, data)
            elif opcode == 8:
                raise Failed("Chrome closed the DevTools connection")
            elif opcode < 3:
                message += data
                if first & 0x80:
                    return json.loads(message)

    def call(self, method, **params):
        self.calls += 1
        self._send(1, json.dumps({"id": self.calls, "method": method, "params": params}).encode())
        while True:
            answer = self._receive()
            if answer.get("id") == self.calls:
                if "error" in answer:
                    raise Failed(f"{method}: {answer['error'].get('message')}")
                return answer["result"]

    def eval(self, script):
        answer = self.call("Runtime.evaluate", expression=script, awaitPromise=True, returnByValue=True)
        if "exceptionDetails" in answer:
            thrown = answer["exceptionDetails"]
            raise Failed(str(thrown.get("exception", {}).get("description") or thrown.get("text")).splitlines()[0])
        return answer["result"].get("value")

    def mouse(self, kind, x, y, **more):
        self.call("Input.dispatchMouseEvent", type=kind, x=x, y=y, **more)


class Chrome:
    """A headless Chrome of its own, with a new profile; gone with everything it wrote on exit."""

    def __init__(self, executable, arguments, deadline):
        self.profile = tempfile.mkdtemp(prefix="solidcraft-programs-")
        command = [executable, "--headless=new", f"--user-data-dir={self.profile}", "--remote-debugging-port=0", "--no-first-run"]
        command += ["--no-default-browser-check", *arguments]
        if sys.platform.startswith("linux"):
            # Linux CI runners don't allow Chrome's sandbox; it only opens this site.
            command.append("--no-sandbox")
        self.deadline = deadline
        try:
            self.process = subprocess.Popen([*command, "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except OSError:
            shutil.rmtree(self.profile, ignore_errors=True)
            raise

    def __enter__(self):
        return self

    def tab(self):
        listening = Path(self.profile, "DevToolsActivePort")
        limit = min(self.deadline, time.monotonic() + 30)
        while time.monotonic() < limit and self.process.poll() is None:
            lines = listening.read_text().splitlines() if listening.exists() else []
            if lines and lines[0].isdigit():
                return Tab(int(lines[0]), self.deadline)
            time.sleep(0.1)
        raise Failed("Chrome didn't start")

    def __exit__(self, *_):
        self.process.kill()
        self.process.wait()
        # Chrome's helper processes may still be writing for a moment.
        for _ in range(20):
            shutil.rmtree(self.profile, ignore_errors=True)
            if not os.path.exists(self.profile):
                break
            time.sleep(0.1)


class Site(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, ".js": "text/javascript", ".wasm": "application/wasm"}

    def log_message(self, *_):
        pass


def serve(folder):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Site, directory=str(folder)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def settle(tab, quiet=QUIET, limit=TIME_LIMIT):
    """Wait until frames are drawn and nothing was linked for `quiet` seconds, or `limit` is over; whether it was quiet."""
    count, since = tab.eval(FRAMES), time.monotonic()
    end = since + limit
    while time.monotonic() - since < quiet and time.monotonic() < end:
        time.sleep(0.1)
        now = tab.eval(FRAMES)
        if now != count:
            count, since = now, time.monotonic()
        if time.monotonic() > tab.deadline:
            raise Failed("the page went on linking programs")
    return time.monotonic() - since >= quiet


def visit(tab, url):
    """Use the app as a first visit does; returns what NOTE_PROGRAMS noted."""
    width, height = 1366, 768
    tab.call("Page.enable")
    tab.call("Emulation.setDeviceMetricsOverride", width=width, height=height, deviceScaleFactor=1, mobile=False)
    tab.call("Page.addScriptToEvaluateOnNewDocument", source=NOTE_PROGRAMS)
    tab.call("Page.navigate", url=url)
    while not tab.eval(READY):
        failure = tab.eval(FAILED)
        if failure:
            raise Failed(f"the app {failure}")
        if time.monotonic() > tab.deadline:
            raise Failed("the app didn't start")
        time.sleep(0.2)
    settle(tab)
    tab.eval("window.solidcraft.request('ui.home', { open: false }).then(() => null)")
    settle(tab)
    tab.eval("window.solidcraft.execute('solid.box', { length: 40, width: 30, height: 20 }).then(() => null)")
    tab.eval("window.solidcraft.request('ui.camera', { fit: true }).then(() => null)")
    settle(tab)
    # The model is in the middle of the view, which the panels on the left push to the right.
    x, y = round(width * 0.6), round(height * 0.55)
    for step in range(8):
        tab.mouse("mouseMoved", x - 70 + 10 * step, y)
    settle(tab)
    if not tab.eval("window.solidcraft.request('ui.inspect').then((ui) => !!ui.hover)"):
        raise Failed("the mouse isn't over the box")
    tab.mouse("mousePressed", x, y, button="left", buttons=1, clickCount=1)
    tab.mouse("mouseReleased", x, y, button="left", clickCount=1)
    settle(tab)
    tab.eval("window.solidcraft.execute('inspect.section', { plane: { origin: [0, 0, 10], normal: [0, 0, 1] } }).then(() => null)")
    settle(tab)
    # SolidCat links the rest while nothing moves, but not on a software renderer, where each takes
    # seconds, unless it's told another reason why nothing was linked ahead. The move draws a frame.
    tab.eval("(window.solidcraftProgramsAhead ??= {}).skipped = 'the list is being written'")
    tab.mouse("mouseMoved", x + 5, y + 5)
    if not settle(tab, STILL_QUIET, min(STILL_LIMIT, tab.deadline - time.monotonic() - 30)):
        print("web-programs-ahead: warning: time ran out in the still view, so the list lacks some programs; those link when first used", file=sys.stderr)
    return tab.eval("window.__programs")


def listed(seen):
    """The file for what NOTE_PROGRAMS noted: each text once, each program once, in the order linked."""
    shaders, programs = [], []
    for link in seen["links"]:
        stages = {}
        for kind, text in link["shaders"]:
            if not isinstance(text, str) or kind in stages:
                raise Failed("a program isn't one vertex and one fragment shader")
            if text not in shaders:
                shaders.append(text)
            stages[kind] = shaders.index(text)
        if set(stages) != {VERTEX_SHADER, FRAGMENT_SHADER}:
            raise Failed("a program isn't one vertex and one fragment shader")
        program = {"vertex": stages[VERTEX_SHADER], "fragment": stages[FRAGMENT_SHADER], "attributes": sorted(link["attributes"])}
        if program not in programs:
            programs.append(program)
    if not programs:
        raise Failed("the app linked no WebGL programs")
    browser = {
        "glsl": seen["glsl"].split(" (")[0],
        "with": [e for e in TEXT_EXTENSIONS if e in seen["supported"]],
        "without": [e for e in TEXT_EXTENSIONS if e not in seen["supported"]],
    }
    return {"version": VERSION, "variants": [{**browser, "shaders": shaders, "programs": programs}]}


def written(contents):
    return (json.dumps(contents, ensure_ascii=False, separators=(",", ":")) + "\n").encode()


def record(site, chrome):
    deadline = time.monotonic() + TIME_LIMIT
    server = serve(site)
    try:
        # Software drawing on every computer, so that the file doesn't depend on this one's.
        with Chrome(chrome, ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"], deadline) as browser:
            # `?webgl`: WebGL also where this Chrome has WebGPU.
            return listed(visit(browser.tab(), f"http://127.0.0.1:{server.server_address[1]}/?webgl"))
    finally:
        server.shutdown()
        server.server_close()


def main(arguments):
    if len(arguments) != 1 or not Path(arguments[0], "index.html").is_file():
        print("web-programs-ahead: give the built site's folder", file=sys.stderr)
        return 2
    site = Path(arguments[0])
    out = site / FILE
    # An older build's list would only be downloaded for nothing.
    out.unlink(missing_ok=True)
    chrome = find_chrome()
    if chrome is None:
        print(f"web-programs-ahead: no Chrome here (set CHROME to its executable), so the site ships without {FILE}")
        return 0
    try:
        contents = record(site, chrome)
    except (Failed, OSError, ValueError, KeyError) as error:
        print(f"web-programs-ahead: {error}; the site ships without {FILE}", file=sys.stderr)
        return 1
    data = written(contents)
    out.write_bytes(data)
    print(f"web-programs-ahead: {FILE} has {len(contents['variants'][0]['programs'])} programs ({len(data) // 1000} KB)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
