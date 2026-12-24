//! The part of the page that can be seen. A phone's or a tablet's on-screen keyboard lies over the
//! page without making it smaller, so what was at the bottom (a dialog's fields and its OK) would be
//! under the keyboard. The canvas follows the browser's visual viewport instead: the app then lays
//! itself out above the keyboard, and has the whole page again when it closes.

/// What the keyboard leaves of a page `page` points tall: the canvas's top and height, or `None`
/// when it has the whole page. `top` and `height` are the visual viewport's. A page the user
/// zoomed in with two fingers (`scale` above 1) shows a part of itself for another reason, and a
/// height that is no number, or too small to draw in, is no room to lay out in.
fn canvas_place(page: f64, top: f64, height: f64, scale: f64) -> Option<(f64, f64)> {
    let whole = !(page - height).is_finite() || page - height < 1.0;
    if whole || height < 1.0 || !top.is_finite() || (scale - 1.0).abs() > 0.01 {
        return None;
    }
    Some((top.max(0.0), height))
}

#[cfg(target_arch = "wasm32")]
pub use web::{finger_first, install};

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    /// Whether the device's main pointer is a finger, as the browser says.
    pub fn finger_first(window: &web_sys::Window) -> bool {
        window.match_media("(pointer: coarse)").ok().flatten().is_some_and(|query| query.matches())
    }

    /// Keep the canvas to what can be seen, for as long as the page lives. egui follows the canvas's
    /// size by itself.
    pub fn install(window: &web_sys::Window, canvas: &web_sys::HtmlCanvasElement) {
        let Some(viewport) = window.visual_viewport() else { return };
        let (page, seen, canvas) = (window.clone(), viewport.clone(), canvas.clone());
        let on = Closure::<dyn FnMut()>::new(move || {
            // The height the canvas has without this: the page's own. Some browsers take the keyboard
            // off the window's `innerHeight`, which would hide it here.
            let tall = page.document().and_then(|d| d.document_element()).map_or(f64::NAN, |e| f64::from(e.client_height()));
            let style = canvas.style();
            // A style the browser refuses leaves the canvas as it was.
            match super::canvas_place(tall, seen.offset_top(), seen.height(), seen.scale()) {
                Some((top, height)) => {
                    let _ = style.set_property("top", &format!("{top}px"));
                    let _ = style.set_property("height", &format!("{height}px"));
                }
                None => {
                    let _ = style.remove_property("top");
                    let _ = style.remove_property("height");
                }
            }
        });
        for event in ["resize", "scroll"] {
            let _ = viewport.add_event_listener_with_callback(event, on.as_ref().unchecked_ref());
        }
        on.forget();
    }
}

#[cfg(test)]
mod tests {
    use super::canvas_place;

    #[test]
    fn the_canvas_takes_what_the_keyboard_leaves() {
        assert_eq!(canvas_place(844.0, 0.0, 844.0, 1.0), None, "no keyboard: the whole page");
        assert_eq!(canvas_place(844.0, 0.0, 508.0, 1.0), Some((0.0, 508.0)));
        assert_eq!(canvas_place(844.0, 120.0, 508.0, 1.0), Some((120.0, 508.0)), "the browser scrolled the page");
        assert_eq!(canvas_place(844.0, 50.0, 422.0, 2.0), None, "a page zoomed in is no keyboard");
        assert_eq!(canvas_place(f64::NAN, 0.0, 508.0, 1.0), None);
        assert_eq!(canvas_place(844.0, 0.0, 0.0, 1.0), None);
    }
}
