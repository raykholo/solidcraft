//! Permission-gated Local Font Access. CSS font detection cannot provide glyph outlines.
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

fn method(object: &JsValue, name: &str) -> Result<js_sys::Function, JsValue> {
    js_sys::Reflect::get(object, &name.into())?.dyn_into()
}

/// Install only on browsers exposing the API. No permission prompt on startup.
pub fn install(ctx: &egui::Context) {
    if web_sys::window().is_some_and(|w| method(w.as_ref(), "queryLocalFonts").is_ok()) {
        solidcraft_ui_egui::fonts::set_local_font_access(ctx, request);
    }
}

fn request(ctx: &egui::Context) {
    let id = egui::Id::new("local_font_loading");
    if ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    // Invoke before yielding: the browser requires transient user activation.
    let pending = web_sys::window().ok_or_else(|| JsValue::from_str("window unavailable"))
        .and_then(|w| method(w.as_ref(), "queryLocalFonts")?.call0(w.as_ref()));
    ctx.data_mut(|d| d.insert_temp(id, true));
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let result = load(pending).await;
        if let Err(error) = &result {
            // Permission denial and unsupported contexts leave the existing fonts intact.
            log::warn!("local font access: {error:?}");
        }
        ctx.data_mut(|d| {
            d.insert_temp(id, false);
            d.insert_temp(egui::Id::new("local_font_result"), result.is_ok());
        });
        ctx.request_repaint();
    });
}

async fn load(pending: Result<JsValue, JsValue>) -> Result<(), JsValue> {
    let value = JsFuture::from(pending?.dyn_into::<js_sys::Promise>()?).await?;
    let fonts = js_sys::Array::from(&value);
    for font in fonts.iter().take(20_000) {
        let blob = method(&font, "blob")?.call0(&font)?;
        let blob = JsFuture::from(blob.dyn_into::<js_sys::Promise>()?).await?.dyn_into::<web_sys::Blob>()?;
        if blob.size() > (64 << 20) as f64 {
            continue;
        }
        let buffer = JsFuture::from(blob.array_buffer()).await?;
        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
        solidcraft_engine::sketch::provide_local_font(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
    }
    Ok(())
}
