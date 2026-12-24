//! What SolidCat's page draws with: WebGPU, or WebGL2.
//!
//! On a computer without a usable graphics card (a virtual machine, a remote desktop, a card the
//! browser refuses) a browser can still offer WebGPU, drawn in software. The app doesn't get far with
//! it: a buffer is refused, and wgpu panics, or the device is lost and the page stays white. WebGL2 in
//! software works there. So:
//!
//! - Before the app starts, a software adapter means WebGL2 ([`choose`]). index.html asks the browser
//!   for its adapter while the app downloads, and this reads that answer: nothing is asked for twice.
//! - WebGPU that fails while the page is starting ([`may_restart`]) loads the page again, once, with
//!   WebGL2. The tab remembers it (session storage), and a tab that remembers it never tries WebGPU by
//!   itself, so there is no loop: without a place to remember it, the page isn't loaded again.
//! - It is loaded again only when no unsaved work would go with it. The copies the page keeps of
//!   unsaved designs (src/keep.rs) are written first, and offered after, as after a crash.
//! - `?webgl`, `?webgpu`, and Preferences > Graphics choose for the person.
//!
//! Stock SolidCraft takes part in none of it: only `?webgl` and `?webgpu` count there, as before.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use solidcraft_ui_egui::browser_graphics::Why;

/// WebGPU that fails within this time (ms) of the app's start is a failed start. Longer than a start
/// takes on a graphics card, as a start in software is slow.
const STARTING_MS: f64 = 20_000.0;

/// The person's lasting choice (Preferences > Graphics, `?webgl`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Saved {
    #[default]
    Auto,
    Webgpu,
    Webgl,
}

impl Saved {
    /// As the `graphics_backend` preference names it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Webgpu => "webgpu",
            Self::Webgl => "webgl",
        }
    }

    /// `None` for an API that isn't a browser's (settings brought from the desktop).
    pub fn of(id: &str) -> Option<Self> {
        [Self::Auto, Self::Webgpu, Self::Webgl].into_iter().find(|saved| saved.id() == id)
    }
}

/// What the browser's WebGPU draws with, as index.html's `solidcraftWebgpu` says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapter {
    Card,
    Software,
    Missing,
    /// The page couldn't tell: wgpu finds out, as in the stock app.
    Unknown,
}

impl Adapter {
    pub fn of(word: Option<&str>) -> Self {
        match word {
            Some("card") => Self::Card,
            Some("software") => Self::Software,
            Some("none") => Self::Missing,
            _ => Self::Unknown,
        }
    }
}

/// What was asked for, and what the tab remembers. index.html's script decides from the same, in the
/// same order.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asked {
    /// `?webgl` and `?webgpu` in the page's address.
    pub webgl: bool,
    pub webgpu: bool,
    /// WebGPU failed at a start in this tab.
    pub failed: bool,
    pub saved: Saved,
}

/// What the page starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub webgl: bool,
    pub why: Why,
}

/// The choice where the adapter doesn't matter; `None`: it depends on the adapter ([`by_adapter`]).
/// A failed start counts for more than a lasting choice of WebGPU: the person could never get to
/// Preferences to change it.
pub fn choose(asked: Asked) -> Option<Choice> {
    let choice = |webgl, why| Some(Choice { webgl, why });
    match asked {
        Asked { webgl: true, .. } => choice(true, Why::Address),
        Asked { webgpu: true, .. } => choice(false, Why::Address),
        Asked { failed: true, .. } => choice(true, Why::Failed),
        Asked { saved: Saved::Webgl, .. } => choice(true, Why::Asked),
        Asked { saved: Saved::Webgpu, .. } => choice(false, Why::Asked),
        Asked { saved: Saved::Auto, .. } => None,
    }
}

pub fn by_adapter(adapter: Adapter) -> Choice {
    match adapter {
        Adapter::Software => Choice { webgl: true, why: Why::Software },
        Adapter::Missing => Choice { webgl: true, why: Why::Missing },
        Adapter::Card | Adapter::Unknown => Choice { webgl: false, why: Why::Usual },
    }
}

/// The page's start, as far as its graphics go. All `false` in the stock app, where nothing here acts.
#[derive(Clone, Copy, Debug, Default)]
pub struct Start {
    /// When the app began (ms, the page's clock).
    pub began: f64,
    /// It draws, or is about to draw, with WebGPU.
    pub webgpu: bool,
    /// The address asks for WebGPU: the person decides, not the page.
    pub forced: bool,
    /// The device and egui's own pipelines were made.
    pub made: bool,
    /// The page is being loaded again.
    pub leaving: bool,
    /// Unsaved work that no copy in the browser holds yet.
    pub unkept: bool,
}

/// Whether WebGPU that fails now (`now`, ms) is a failed start, which WebGL2 may put right.
pub fn may_restart(start: Start, now: f64) -> bool {
    start.webgpu && !start.forced && !start.leaving && now - start.began <= STARTING_MS
}

/// Whether a panic came from the browser refusing something of the graphics: wgpu unwraps what the
/// browser answers, and egui's renderer does so with what wgpu answers.
pub fn from_graphics(file: &str, reason: &str) -> bool {
    let file = file.replace('\\', "/");
    file.ends_with("src/backend/webgpu.rs") || file.contains("egui-wgpu/src/") || reason.contains("createBuffer") || reason.starts_with("wgpu error")
}

/// `address` without `webgl` and `webgpu`, and then with `webgl` if asked; `None` where that is the
/// address it is already.
pub fn readdress(address: &str, webgl: bool) -> Option<String> {
    let mut url = url::Url::parse(address).ok()?;
    let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    let asks = |key: &str| key == "webgl" || key == "webgpu";
    if !webgl && !pairs.iter().any(|(key, _)| asks(key)) {
        return None;
    }
    url.set_query(None);
    for (key, value) in pairs.iter().filter(|(key, _)| !asks(key)) {
        url.query_pairs_mut().append_pair(key, value);
    }
    if webgl {
        url.query_pairs_mut().append_key_only("webgl");
    }
    Some(url.into())
}

#[cfg(target_arch = "wasm32")]
pub use page::*;

#[cfg(target_arch = "wasm32")]
mod page {
    use std::cell::{Cell, RefCell};

    use solidcraft_ui_egui::browser_graphics::{BrowserGraphics, Why};
    use solidcraft_ui_egui::edition::SOLIDCAT;
    use wasm_bindgen::JsCast as _;

    use super::{Adapter, Asked, Choice, Saved, Start};

    /// Where `?webgl` is remembered. The installed app starts from its manifest's start URL, which
    /// has no query, so the choice has to outlive the page it was made on. Each of these keys is
    /// stored under `crate::channel::key`, and index.html reads them too.
    const WEBGL_KEY: &str = "solidcraft.webgl";
    /// The lasting choice of WebGPU (Preferences only).
    const WEBGPU_KEY: &str = "solidcraft.webgpu";
    /// In the tab's session storage: WebGPU failed at a start here.
    const FAILED_KEY: &str = "solidcraft.webgpu-failed";

    thread_local! {
        static START: Cell<Start> = Cell::new(Start::default());
        /// What to do once when the device is lost, and what the loss calls ([`lost`]).
        static ON_LOSS: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    }

    fn update(change: impl FnOnce(&mut Start)) {
        START.with(|start| {
            let mut now = start.get();
            change(&mut now);
            start.set(now);
        });
    }

    /// The page's clock (ms), which a corrected system clock doesn't move.
    pub fn clock() -> f64 {
        web_sys::window().and_then(|w| w.performance()).map_or(0.0, |p| p.now())
    }

    fn local() -> Option<web_sys::Storage> {
        // An embed neither reads nor writes what the browser keeps for the app.
        crate::Launch::parse(&crate::web::query()).persists().then(|| web_sys::window()?.local_storage().ok().flatten()).flatten()
    }

    fn session() -> Option<web_sys::Storage> {
        web_sys::window()?.session_storage().ok().flatten()
    }

    fn holds(storage: Option<&web_sys::Storage>, name: &str) -> bool {
        storage.and_then(|s| s.get_item(&crate::channel::key(name)).ok().flatten()).is_some()
    }

    fn keep(storage: &web_sys::Storage, name: &str, on: bool) {
        let key = crate::channel::key(name);
        let _ = if on { storage.set_item(&key, "1") } else { storage.remove_item(&key) };
    }

    /// The person's lasting choice.
    pub fn saved() -> Saved {
        let storage = local();
        if holds(storage.as_ref(), WEBGL_KEY) {
            Saved::Webgl
        } else if SOLIDCAT && holds(storage.as_ref(), WEBGPU_KEY) {
            Saved::Webgpu
        } else {
            Saved::Auto
        }
    }

    /// Keep the choice made in Preferences, for the next time the page is opened. An address that asks
    /// for the other one would undo it at the next start, so it no longer asks.
    pub fn save(choice: Saved) {
        if let Some(storage) = local() {
            keep(&storage, WEBGL_KEY, choice == Saved::Webgl);
            keep(&storage, WEBGPU_KEY, choice == Saved::Webgpu);
        }
        clear_address();
    }

    /// Have the next start try WebGPU again, where it is what to start with.
    pub fn forget_failure() {
        if let Some(storage) = session() {
            keep(&storage, FAILED_KEY, false);
        }
    }

    /// What was asked for: `?webgl` now (remembered) or before (until `?webgpu`), and the rest.
    fn asked() -> Asked {
        let query = crate::web::query();
        let (webgl, webgpu) = (crate::query_flag(&query, "webgl"), crate::query_flag(&query, "webgpu"));
        if webgl || webgpu {
            if let Some(storage) = local() {
                keep(&storage, WEBGL_KEY, webgl);
                if SOLIDCAT && webgl {
                    keep(&storage, WEBGPU_KEY, false);
                }
            }
            if SOLIDCAT && webgpu && !webgl {
                forget_failure();
            }
        }
        Asked { webgl, webgpu, failed: SOLIDCAT && holds(session().as_ref(), FAILED_KEY), saved: saved() }
    }

    /// The adapter index.html asked the browser for while the app downloaded.
    async fn adapter() -> Adapter {
        let Some((window, ask)) = crate::web::page_function("solidcraftWebgpu") else { return Adapter::Unknown };
        let Some(answer) = ask.call0(&window).ok().and_then(|answer| answer.dyn_into::<js_sys::Promise>().ok()) else { return Adapter::Unknown };
        let word = wasm_bindgen_futures::JsFuture::from(answer).await.ok().and_then(|word| word.as_string());
        Adapter::of(word.as_deref())
    }

    /// What the page starts with. Called once, when the app begins.
    pub async fn begin() -> Choice {
        let asked = asked();
        let choice = match super::choose(asked) {
            Some(choice) => choice,
            // wgpu decides alone in the stock app: WebGPU where the browser has it.
            None if !SOLIDCAT => Choice { webgl: false, why: Why::Usual },
            None => super::by_adapter(adapter().await),
        };
        if SOLIDCAT {
            log::info!("graphics: {} ({:?})", if choice.webgl { "WebGL2" } else { "WebGPU" }, choice.why);
            update(|start| *start = Start { began: clock(), webgpu: !choice.webgl, forced: asked.webgpu && !asked.webgl, ..Start::default() });
        }
        choice
    }

    /// The device is made, on `backend`: what Preferences shows of it, where it offers the choice.
    pub fn made(choice: Choice, backend: eframe::wgpu::Backend) -> Option<BrowserGraphics> {
        if !SOLIDCAT {
            return None;
        }
        let webgl = backend != eframe::wgpu::Backend::BrowserWebGpu;
        update(|start| {
            start.made = true;
            start.webgpu = !webgl;
        });
        // wgpu found no WebGPU after all.
        let why = if webgl && !choice.webgl { Why::Missing } else { choice.why };
        Some(BrowserGraphics { webgl, why, kept: local().is_some(), retry: false })
    }

    /// Whether WebGPU that fails now is a failed start that the page puts right by itself.
    pub fn starting() -> bool {
        super::may_restart(START.get(), clock())
    }

    /// The same where the address asks for WebGPU: there the page only offers to start again.
    pub fn starting_as_asked() -> bool {
        super::may_restart(Start { forced: false, ..START.get() }, clock())
    }

    /// The page is being loaded again by itself: it asks nobody first.
    pub fn leaving() -> bool {
        START.get().leaving
    }

    pub fn unkept() -> bool {
        START.get().unkept
    }

    pub fn set_unkept(unkept: bool) {
        update(|start| start.unkept = unkept);
    }

    /// Have the tab's next start use WebGL2. `false`: the browser doesn't keep that, so loading the
    /// page again would fail the same way, again and again.
    pub fn use_webgl_next() -> bool {
        let Some(storage) = session() else { return false };
        keep(&storage, FAILED_KEY, true);
        holds(Some(&storage), FAILED_KEY)
    }

    /// Load the page again by itself.
    pub fn restart() {
        log::warn!("graphics: WebGPU failed while the page was starting; it starts again with WebGL2");
        update(|start| start.leaving = true);
        reload();
    }

    /// Load the page again. Where WebGPU failed, an address that asks for it no longer does.
    pub fn reload() {
        if SOLIDCAT && holds(session().as_ref(), FAILED_KEY) {
            clear_address();
        }
        if let Some(window) = web_sys::window() {
            let _ = window.location().reload();
        }
    }

    /// Load the page again with WebGL2, as the person asked: for this tab, or, where the browser keeps
    /// nothing for a tab, through the address.
    pub fn reload_with_webgl() {
        if use_webgl_next() {
            reload();
            return;
        }
        let Some(location) = web_sys::window().map(|w| w.location()) else { return };
        if let Some(address) = location.href().ok().and_then(|href| super::readdress(&href, true)) {
            let _ = location.replace(&address);
        }
    }

    /// Take `?webgl` and `?webgpu` out of the page's address, which counts for more than any choice
    /// kept. The page stays, and loading it again still is a reload (src/files.rs `reloaded`).
    fn clear_address() {
        let Some(window) = web_sys::window() else { return };
        let address = window.location().href().ok().and_then(|href| super::readdress(&href, false));
        if let (Some(address), Ok(history)) = (address, window.history()) {
            let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&address));
        }
    }

    /// Whether to offer WebGL2 where the graphics stopped: the page draws with WebGPU, and loading it
    /// again alone wouldn't change that.
    pub fn offers_webgl() -> bool {
        START.get().webgpu && !holds(session().as_ref(), FAILED_KEY)
    }

    /// A panic at `file` with `reason`. `true`: the page is being loaded again, and there is nothing to
    /// say. Nothing of the app runs after a panic, so work no copy holds is gone either way; then the
    /// person is told, and chooses when to reload.
    pub fn panicked(file: &str, reason: &str) -> bool {
        if leaving() {
            return true;
        }
        // The first three also where the page doesn't restart by itself: the reload button then
        // starts with WebGL2.
        let again = super::from_graphics(file, reason) && starting_as_asked() && use_webgl_next() && starting() && !unkept();
        if again {
            restart();
        }
        again
    }

    /// The app didn't start. `true`: the graphics were why, and the page is being loaded again.
    pub fn start_failed() -> bool {
        let again = !START.get().made && starting() && use_webgl_next();
        if again {
            restart();
        }
        again
    }

    /// The app didn't start, on WebGPU, and the page doesn't start again by itself ([`start_failed`]):
    /// the address asks for WebGPU, or the browser keeps nothing for a tab.
    pub fn webgpu_refused() -> bool {
        !START.get().made && starting_as_asked()
    }

    /// What to do once if the device is lost.
    pub fn on_loss(then: impl FnOnce() + 'static) {
        ON_LOSS.with(|kept| *kept.borrow_mut() = Some(Box::new(then)));
    }

    /// The device was lost (`DeviceLost::on_lost`), or is of no use.
    pub fn lost() {
        let then = ON_LOSS.with(|kept| kept.borrow_mut().take());
        if let Some(then) = then {
            then();
        }
    }

    /// Wait `ms`; at once where the page has no timer.
    pub async fn wait(ms: i32) {
        let promise = js_sys::Promise::new(&mut |resolve, _| {
            let timed = web_sys::window().map(|w| w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms));
            if !matches!(timed, Some(Ok(_))) {
                let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
            }
        });
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEBGPU: Start = Start { began: 1000.0, webgpu: true, forced: false, made: true, leaving: false, unkept: false };

    #[test]
    fn a_software_adapter_starts_with_webgl2_and_a_card_with_webgpu() {
        assert_eq!(choose(Asked::default()), None, "the adapter decides");
        assert_eq!(by_adapter(Adapter::of(Some("software"))), Choice { webgl: true, why: Why::Software });
        assert_eq!(by_adapter(Adapter::of(Some("none"))), Choice { webgl: true, why: Why::Missing });
        for word in [Some("card"), None, Some("something new")] {
            assert_eq!(by_adapter(Adapter::of(word)), Choice { webgl: false, why: Why::Usual }, "{word:?}");
        }
    }

    #[test]
    fn the_address_counts_first_then_a_failed_start_then_preferences() {
        let every = Asked { webgl: true, webgpu: true, failed: true, saved: Saved::Webgpu };
        let chosen = |asked| choose(asked).map(|choice| (choice.webgl, choice.why));
        assert_eq!(chosen(every), Some((true, Why::Address)));
        assert_eq!(chosen(Asked { webgl: false, ..every }), Some((false, Why::Address)));
        assert_eq!(chosen(Asked { webgl: false, webgpu: false, ..every }), Some((true, Why::Failed)));
        assert_eq!(chosen(Asked { saved: Saved::Webgpu, ..Asked::default() }), Some((false, Why::Asked)));
        assert_eq!(chosen(Asked { saved: Saved::Webgl, ..Asked::default() }), Some((true, Why::Asked)));
    }

    #[test]
    fn webgpu_that_fails_at_the_start_is_tried_once_and_never_where_it_was_asked_for() {
        assert!(may_restart(WEBGPU, 1000.0) && may_restart(WEBGPU, 1000.0 + STARTING_MS));
        assert!(!may_restart(WEBGPU, 1001.0 + STARTING_MS), "a loss later isn't a failed start");
        assert!(!may_restart(Start { forced: true, ..WEBGPU }, 1000.0), "`?webgpu`");
        assert!(!may_restart(Start { leaving: true, ..WEBGPU }, 1000.0), "once");
        assert!(!may_restart(Start { webgpu: false, ..WEBGPU }, 1000.0), "after the restart it draws with WebGL2");
        assert!(!may_restart(Start::default(), 0.0), "stock SolidCraft");
        assert_eq!(choose(Asked { failed: true, ..Asked::default() }).map(|c| c.webgl), Some(true), "the start after a failed one");
    }

    #[test]
    fn only_a_panic_of_the_graphics_is_a_reason_to_change_them() {
        let refused = "called `Result::unwrap()` on an `Err` value: JsValue(RangeError: createBuffer failed)";
        assert!(from_graphics("/cargo/git/wgpu/src/backend/webgpu.rs", refused));
        assert!(from_graphics("C:\\cargo\\wgpu-30.0.2\\src\\backend\\webgpu.rs", "called `Option::unwrap()` on a `None` value"));
        assert!(from_graphics("vendor/egui/crates/egui-wgpu/src/renderer.rs", "Failed to create staging buffer"));
        assert!(!from_graphics("crates/engine/src/lib.rs", "index out of bounds"));
    }

    #[test]
    fn a_choice_is_named_as_the_preference_names_it() {
        for saved in [Saved::Auto, Saved::Webgpu, Saved::Webgl] {
            assert_eq!(Saved::of(saved.id()), Some(saved));
            assert!(solidcraft_ui_egui::browser_graphics::CHOICES.contains(&saved.id()));
        }
        assert_eq!(Saved::of("vulkan"), None, "settings from the desktop change nothing");
    }

    #[test]
    fn the_address_loses_the_graphics_and_nothing_else() {
        let without = readdress("https://example.org/app/?webgpu&open=https%3A%2F%2Fexample.org%2Fa.sc%3Fx%3D1#top", false);
        assert_eq!(without.as_deref(), Some("https://example.org/app/?open=https%3A%2F%2Fexample.org%2Fa.sc%3Fx%3D1#top"));
        assert_eq!(readdress("https://example.org/app/?webgpu", false).as_deref(), Some("https://example.org/app/"));
        assert_eq!(readdress("https://example.org/app/?webgl#top", false).as_deref(), Some("https://example.org/app/#top"));
        assert_eq!(readdress("https://example.org/app/?sample", false), None);
        assert_eq!(readdress("not an address", true), None);
        // With WebGL2 asked for, in place of WebGPU.
        assert_eq!(readdress("https://example.org/app/?webgpu", true).as_deref(), Some("https://example.org/app/?webgl"));
        assert_eq!(readdress("https://example.org/app/", true).as_deref(), Some("https://example.org/app/?webgl"));
    }
}
