//! What a browser page draws with, WebGPU or WebGL2, and the person's choice between them (the
//! Graphics page of Preferences). Only a host that offers the choice sets
//! [`crate::Services::browser_graphics`]: SolidCat's web app (`apps/solidcraft-web/src/graphics.rs`),
//! which also decides what Automatic means and keeps the choice where the page finds it before the
//! app has started.
use crate::prefs::graphics_backend_label;
use crate::{SolveApp, tr, ui_kit};

/// The choices, as the `graphics_backend` preference names them.
pub const CHOICES: &[&str] = &["auto", "webgpu", "webgl"];

/// What the page draws with, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowserGraphics {
    /// WebGL2; otherwise WebGPU.
    pub webgl: bool,
    pub why: Why,
    /// The page can keep a choice for its next start. An embedded page keeps nothing, so it offers none.
    pub kept: bool,
    /// WebGPU was picked after it had failed in this tab ([`Why::Failed`]): the next start tries it
    /// once more. Its lasting choice may have been WebGPU all along, so the preference can't tell.
    pub retry: bool,
}

/// Why the page draws with what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The person asked for it in Preferences.
    Asked,
    /// The page's address asks for it (`?webgl`, `?webgpu`).
    Address,
    /// The usual: WebGPU on a graphics card.
    Usual,
    /// The browser has no WebGPU here.
    Missing,
    /// The browser's WebGPU draws in software, which stops the app or crawls.
    Software,
    /// WebGPU failed while the page was starting, earlier in this tab.
    Failed,
}

/// The choices a host offers and keeps; `None`: this host has the desktop's, or none.
pub(crate) fn choices(app: &SolveApp) -> Option<&'static [&'static str]> {
    app.services.browser_graphics.filter(|graphics| graphics.kept).map(|_| CHOICES)
}

/// The sentence that explains `graphics`, where there is something to explain.
fn reason(graphics: BrowserGraphics) -> Option<&'static str> {
    match graphics.why {
        Why::Asked | Why::Usual => None,
        Why::Address => Some("web.graphics.why_address"),
        Why::Missing => Some("web.graphics.why_missing"),
        Why::Software => Some("web.graphics.why_software"),
        Why::Failed => Some("web.graphics.why_failed"),
    }
}

/// Whether choice `selected` waits for the page to be opened again.
fn waits(graphics: BrowserGraphics, selected: &str) -> bool {
    match selected {
        "webgl" => !graphics.webgl,
        // After a failed start, only picking WebGPU again has the next start try it.
        "webgpu" => graphics.webgl && (graphics.why != Why::Failed || graphics.retry),
        // `?webgl` is a lasting choice, so Automatic means it was changed since; `?webgpu` is none.
        _ => graphics.why == Why::Asked || (graphics.why == Why::Address && graphics.webgl),
    }
}

/// The choice on the Graphics page, with what is in use now. It counts from the next time the page
/// is opened; Cancel takes it back like every other preference.
pub(crate) fn row(app: &mut SolveApp, ui: &mut egui::Ui, label_width: f32) {
    let Some(mut graphics) = app.services.browser_graphics else { return };
    // Settings brought from the desktop may name an API no browser has: Automatic here.
    let selected = CHOICES.iter().copied().find(|id| *id == app.preferences.graphics_backend).unwrap_or("auto");
    let mut picked = None;
    if graphics.kept {
        ui_kit::settings_form(ui, label_width, |ui| {
            ui_kit::settings_row_help(ui, tr!(app, "prefs.graphics_api"), tr!(app, "web.graphics.help"), |ui| {
                let response = ui_kit::dropdown_menu(ui, "graphics_api", &graphics_backend_label(selected), |ui| {
                    for id in CHOICES {
                        if ui_kit::list_picker(ui, &format!("graphics_api:{id}"), &graphics_backend_label(id), selected == *id).clicked() {
                            picked = Some(*id);
                        }
                    }
                });
                crate::scenario::publish_target("prefs:graphics_backend", response.rect);
            });
        });
    }
    if let Some(id) = picked {
        app.preferences.graphics_backend = id.into();
        graphics.retry = graphics.why == Why::Failed && id == "webgpu";
        app.services.browser_graphics = Some(graphics);
    }
    let current = graphics_backend_label(if graphics.webgl { "webgl" } else { "webgpu" });
    let mut note = tr!(app, "web.graphics.running", current = &current);
    if let Some(why) = reason(graphics) {
        note = format!("{note} {}", app.tr_by_id(why));
    }
    ui_kit::text(ui, &note, ui_kit::Text::Hint("web_graphics_running"));
    let selected = picked.unwrap_or(selected);
    if graphics.kept && waits(graphics, selected) {
        let next = tr!(app, "web.graphics.next", selected = &graphics_backend_label(selected));
        ui_kit::text(ui, &next, ui_kit::Text::Hint("web_graphics_next"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SOFTWARE: BrowserGraphics = BrowserGraphics { webgl: true, why: Why::Software, kept: true, retry: false };

    #[test]
    fn a_choice_that_is_not_in_use_asks_for_a_reload() {
        let card = BrowserGraphics { webgl: false, why: Why::Usual, ..SOFTWARE };
        assert!(waits(card, "webgl") && !waits(card, "webgpu") && !waits(card, "auto"));
        assert!(waits(SOFTWARE, "webgpu") && !waits(SOFTWARE, "webgl") && !waits(SOFTWARE, "auto"));
        assert!(waits(BrowserGraphics { why: Why::Asked, ..SOFTWARE }, "auto"), "back to what the page picks");
        let address = BrowserGraphics { why: Why::Address, ..SOFTWARE };
        assert!(waits(address, "auto") && !waits(address, "webgl"));
        assert!(!waits(BrowserGraphics { webgl: false, ..address }, "auto"), "`?webgpu` stays in the address: a reload changes nothing");
    }

    /// WebGPU as the lasting choice failed: a reload alone starts with WebGL2 again, so none is
    /// promised until WebGPU is picked once more.
    #[test]
    fn after_a_failed_start_webgpu_waits_only_once_it_is_picked_again() {
        let failed = BrowserGraphics { why: Why::Failed, ..SOFTWARE };
        assert!(!waits(failed, "webgpu") && !waits(failed, "auto"));
        assert!(waits(BrowserGraphics { retry: true, ..failed }, "webgpu"));
    }

    /// An embedded page keeps nothing: it says what it draws with, and offers no choice it would drop.
    #[test]
    fn a_page_that_keeps_no_choice_offers_none() {
        let mut h = crate::scenario::Harness::new();
        h.app.services.browser_graphics = Some(BrowserGraphics { kept: false, ..SOFTWARE });
        assert!(choices(&h.app).is_none());
        assert_ne!(h.call("ui.prefs", json!({"graphics_backend": "webgl"}))["ok"], true);
        assert_eq!(h.app.preferences.graphics_backend, "auto");
    }

    /// The page's choices are taken only where the page offers them, and the desktop's never are there.
    #[test]
    fn the_graphics_page_offers_webgpu_and_webgl2_where_the_host_does() {
        let mut h = crate::scenario::Harness::new();
        assert!(choices(&h.app).is_none());
        assert_ne!(h.call("ui.prefs", json!({"graphics_backend": "webgl"}))["ok"], true);
        h.app.services.browser_graphics = Some(SOFTWARE);
        assert_eq!(h.call("ui.prefs", json!({"graphics_backend": "webgl"}))["ok"], true);
        assert_eq!(h.app.preferences.graphics_backend, "webgl");
        assert_ne!(h.call("ui.prefs", json!({"graphics_backend": "metal"}))["ok"], true);
        h.call("ui.prefs", json!({"open": "Graphics"}));
        crate::prefs::reveal_preference(&mut h, "prefs:graphics_backend");
        assert!(crate::scenario::rect_of("prefs:graphics_backend").is_some());
    }
}
