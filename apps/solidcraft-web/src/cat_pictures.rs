//! Fetches the cat's pictures, files beside the page, once the first frame has asked for them
//! (`solidcraft_ui_egui::cat_pictures`). The app never waits for one.

use solidcraft_ui_egui::cat_pictures;
use wasm_bindgen::JsCast;

/// At the start of a frame: fetches what the frames before it asked for.
pub(crate) fn fetch_wanted(ctx: &egui::Context) {
    for file in cat_pictures::take_wanted() {
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let result = crate::web::fetch_file(&format!("./{file}")).await;
            let came = result.is_ok();
            cat_pictures::arrived(file, result);
            if came {
                crate::web::keep_offline(file);
            }
            ctx.request_repaint();
        });
    }
}

/// Tries again what failed when the person comes back to the window, or to the page's tab.
pub(crate) fn watch_return(window: &web_sys::Window, ctx: &egui::Context) {
    let ctx = ctx.clone();
    let on_return = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        let shown = web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.visibility_state() == web_sys::VisibilityState::Visible);
        if shown && cat_pictures::came_back() {
            ctx.request_repaint();
        }
    });
    let _ = window.add_event_listener_with_callback("focus", on_return.as_ref().unchecked_ref());
    if let Some(document) = window.document() {
        let _ = document.add_event_listener_with_callback("visibilitychange", on_return.as_ref().unchecked_ref());
    }
    // The listeners live as long as the page.
    on_return.forget();
}
