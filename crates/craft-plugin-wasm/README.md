# craft-plugin-wasm

App-independent WebAssembly component execution for
[`craft-plugin`](../craft-plugin/README.md). The app supplies commands through `PluginHost`;
this crate has no SolidCraft or CAD dependency.

## Public API and lifecycle

- `run(host, manifest, component, entry, params)` uses default runtime options.
- `run_with_options(...)` also accepts trusted `RuntimeOptions`.
- On browsers, `precompile_async(...)` prepares components before synchronous calls.
  `precompile(...)` checks the prepared cache without running guest code.
- `describe_ui(host, manifest, component)` reads and validates static panel declarations without command or file authority.
- `run_ui_event(host, manifest, component, entry, params, event)` delivers a declared panel action and runs its ordinary entry in the same transaction.
- Entry calls return `(host, Result<serde_json::Value>)`; `describe_ui` returns
  `(host, Result<craft_plugin::ui::Declarations>)`. Both retain the host on failure.
  The owned host must implement `PluginHost + 'static` because Wasmtime stores own their host data.

Each native invocation prepares a component and creates a fresh store. After preparation, the
runtime begins the app transaction, instantiates the component and calls its requested
entry. Preparation failures return the host without starting a transaction. Guest failures
request rollback; a successful JSON result requests `commit_transaction`.

Granted file writes are staged, and reads in that invocation can see staged content.
A guest failure or failed app commit discards staged writes without replacing targets.
After app commit, the runtime publishes writes in call order. Publication across several
files is not atomic: an error can leave the app committed and some files changed.
The returned error reports that possibility; this is not an unconditional rollback guarantee.

Panel plugins use the additive `panel-plugin` world. Their typed `ui-provider.describe`
records must match `runtime.ui` exactly before panel host calls are enabled. The runtime
validates slash paths and typed values, then forwards `set-data`, `clear-data` and
`show-panel` to `PluginHost`. The app stages these changes with its command transaction
and merges successful data updates once per frame. Existing command and importer
worlds, including the frozen 0.1 interfaces, retain their original behavior.

The caller owns approval and must enforce `HostLimits::check` before calling `run`.
Use `HostLimits::check_importer` before `run_import` to retain the importer's separate defaults.
The runtime validates the runtime declaration and applies its requested budgets; it does
not obtain user consent or install packages.

## Sandbox and targets

Native execution uses Wasmtime on x86-64 and AArch64. Browser `wasm32` execution uses the
browser's WebAssembly engine through the `browser` module. Other architectures return the
supplied host with an unsupported-execution error.

The browser must first call `precompile_async`. The build-staged jco-transpile 0.26.0 component
produces core modules and synchronous instantiation glue. Every core module is compiled with
`WebAssembly.compile` before an invocation. This avoids Chrome's main-thread synchronous
compilation limit for large modules, including componentize-js components. Generated glue
is loaded from a temporary local Blob URL; the deployment's CSP must permit Blob modules.
No CDN, package registry, or remote plugin service is contacted by the runtime. The tool's
four modules are fetched from the same-origin build assets. Its private WASI stubs have no files or environment;
plugin imports remain limited to Craft interfaces.

Prepared modules are cached in memory by exact component bytes and memory budget. The cache
holds at most eight components and is lost on reload. Synchronous `precompile` and
`check_component` require a prepared cache entry; they cannot block the browser event loop
waiting for compilation. Each invocation creates fresh plugin instances. A missing or evicted
cache entry requires asynchronous preparation again.

Browser support currently covers command entries and panels using the 0.2 Craft package,
including ui-v2, design-state, and user-storage. Other worlds and interfaces fail closed;
they have not acquired browser filesystem or importer authority.

The [WIT](../craft-plugin/wit/plugin.wit) imports app commands, logging, progress,
cancellation, named files and a clock. No WASI is linked. Commands are intersected with
the host catalog; read entries cannot invoke commands marked edit, and a command in a
sensitive group needs that group requested by the manifest and granted by the host. A
component importing another version of the `craft:plugin` interfaces is refused before
instantiation with `HostError::UnsupportedCapability`. File access requires
matching approved grants and `PluginHost::authorize_file_path` approval for each complete
path. A symbolic link (or Windows junction) anywhere in a requested path inside a granted
folder is refused, not followed. There is no ambient filesystem access. Wall time requires
clock permission.
Requests for `net` and reserved socket, HTTP and fetch imports are refused.

The additive `user-storage` interface requires `user-storage@0.1` in a command plugin's
manifest. It delegates JSON get/set/remove/list calls to the host for the calling plugin
alone. A `read` entry cannot set or remove settings, even when the capability is present.
Keys and JSON inputs (at most 1 MiB before parsing) are checked before delegation; the host applies the
shared map budgets (128 keys and 64 KiB), persistence and commit/rollback policy. Existing
0.1 and 0.2 components continue linking without importing the new interface.

On native targets, fuel, epoch interruption, and store limits bound guest execution. Defaults are
10,000,000 fuel, 64 MiB memory, 256 host calls and 5000 ms of guest compute.
Call and deadline budgets come from the manifest and are checked against user host ceilings
by the caller. One linear memory is allowed; memory64 is
disabled. Components are capped at 16 MiB and JSON parameters/results at 1 MiB each.
`RuntimeOptions` defaults to a 512 KiB stack and accepts 64 KiB..64 MiB.
Compilation and app-native host work are outside guest fuel and deadline accounting.
Instantiation and guest execution share the guest compute deadline; native host work pauses
that deadline. Native commands keep their existing limits and cancellation behavior.
A refused host call discards the transaction even if the guest catches its error.

## Validation

From the repository root, `cargo test -p craft-plugin-wasm` exercises original synthetic
components, transactions, traps, limits, file scope and staged writes on supported native
targets. `cargo xtask shared` also checks isolated shared-crate builds and tests.
See [the runtime reference](../../docs/plugin-runtime.md) for full limits and app policy.

### Browser budget differences

The browser bridge applies the shared manifest validation, component-size checks, JSON limits,
command allowlists, sensitive command groups, read-entry restrictions, panel validation,
user-storage checks, and host-call budgets. A refused host call remains a sticky failure even
if the component catches its WIT error. A command's own error (`command-failed`) is not a
refusal: as on native targets, it comes back to the component and the run goes on. The owned host is returned after commit or rollback.

Every guest core module is instrumented before compilation using wasmparser/wasm-encoder.
One imported mutable i64 global holds the manifest fuel budget across all core instances,
including start functions. Each original instruction checks and decrements it. A loop with
no host calls traps when it exhausts fuel. Fresh calls receive fresh budgets. Instruction
charging differs from Wasmtime's basic-block charging, so fuel quantities are not directly
comparable. Exhaustion returns the same structured `Exhausted` fuel error as native.

The engine's stack limit applies instead of `RuntimeOptions::stack_bytes`. Deadline and
cancellation checks run at host boundaries and after return; host callback time is excluded.
Fuel bounds host-free loops, but wall-clock interruption is not equivalent to native epochs.

Before compilation, locally defined Wasm32 memory maxima are capped to the approved page
budget; memory64 and shared memory are refused. This bounds each core memory, rather than
Wasmtime's aggregate store accounting. Browser core-module instantiation still uses
`WebAssembly.Instance`; a browser that refuses synchronous instantiation returns a trap.
Compilation is asynchronous. Transpilation and invocation can still occupy the UI thread.
The browser adapter requires executable Blob modules and is unsuitable for deployments that
forbid them. Native execution and its budgets are unchanged.

Browser tests use `wasm-bindgen-test` with the original command, panel, user-storage,
network-refusal, and interface-version fixtures. The screen fixture asserts an explicit
unsupported refusal; screen execution does not yet have browser parity.

To include the external Learn package in browser tests, set `CRAFT_PLUGIN_LEARN_TEST_DIR`
at build time to a directory containing `plugin.json` and `learn.wasm`. The build copies
those files into its output directory; package bytes are never committed. Missing files in a
configured directory fail the build. The optional test compares `describe_ui` with the
approved manifest, presses Start through `run_ui_event`, and invokes the read-only `check`
listener. The supplied Learn package is a Rust component of about 218 KB. It requires host
0.68.0; its sandbox test advertises that version explicitly. Normal installation on this
0.68.0 branch satisfies that minimum-version requirement.

The web host stores installed archives and per-plugin settings in OPFS, with no localStorage
fallback for large packages. Restoration is bounded to 256 MiB. Writes are serialized within
a tab; conflicts across tabs are not coordinated. Hosts may register embedded package files
through `SolveApp::register_bundled_plugin`; executable packages begin disabled and retain
their normal consent flow. The web build's `BUNDLED_PLUGINS` list is empty.

### Build-selected assets and packages

The web Trunk pre-build hook runs `python3 plugin-runtime.py`. It downloads jco-transpile
0.26.0 from npm, verifies SHA-256, caches the archive in `.lane`, and stages only the
instantiation glue, four core modules, and licence as same-origin `plugin-runtime/` assets.
No generated runtime binary is committed. The script accepts `SOLIDCRAFT_PLUGIN_RUNTIME_OUT`
for a browser-test server's asset root; serve that directory as `plugin-runtime/` relative
to the test document. Python 3 and network access (on the first build) are required.
The page fetches these files when a plugin first needs them, and the service worker keeps them from
then on, for offline use and across updates. Offline before that, preparing a plugin fails with a
message that says it needs the internet once.

This retains jco's synchronous component instantiation and existing WIT adapter. A switch
to wasm_component_layer has not been validated against the panel-v2 and Learn worlds;
it is not claimed as a supported alternative in this change.

`SOLIDCRAFT_WEB_BUNDLED_PLUGINS` names a directory of zip packages at build time. The web
build script embeds their files separately from the empty `BUNDLED_PLUGINS` constant.
Normal package validation, disabled-by-default installation, and consent still apply.
Do not configure this variable for upstream builds.

CI verification (not run locally):

```sh
cargo test -p craft-plugin-wasm
SOLIDCRAFT_PLUGIN_RUNTIME_OUT=.lane/test-runtime python3 apps/solidcraft-web/plugin-runtime.py
CRAFT_PLUGIN_BROWSER_TEST_ASSETS="$PWD/.lane/test-runtime" CRAFT_PLUGIN_LEARN_TEST_DIR="$PWD/.lane/learn-plugin" wasm-pack test --headless --chrome crates/craft-plugin-wasm
cargo check -p solidcraft-web --target wasm32-unknown-unknown --features solidcat
```

With `CRAFT_PLUGIN_BROWSER_TEST_ASSETS`, test builds embed the verified staged assets
into test output and need no custom HTTP server. Production builds use same-origin assets. The Learn fixture test is optional and unavailable to
public CI unless the package is supplied separately.
