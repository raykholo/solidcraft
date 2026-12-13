//! Theme-owned software pointers, shared by desktop and web.
use crate::SolveApp;
use serde_json::Value;

pub(crate) fn paint(app: &SolveApp, ctx: &egui::Context) {
    if app.preferences.pointer_system || ctx.output(|o| o.cursor_icon) != egui::CursorIcon::Default {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let Some(block) = crate::prefs::active_theme_file(app).and_then(|f| f.pointer.as_ref()) else { return };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("theme_pointer")));
    if image(ctx, &painter, pos, block) {
        ctx.output_mut(|o| o.cursor_icon = egui::CursorIcon::None);
    }
}

pub(crate) fn image(ctx: &egui::Context, painter: &egui::Painter, pos: egui::Pos2, block: &Value) -> bool {
    let Some(uri) = block.get("image").and_then(Value::as_str) else { return false };
    let id = egui::Id::unique(("theme_pointer_image", uri));
    let mut texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id));
    if texture.is_none() {
        let Some(bytes) = crate::theme_files::pointer_png(uri) else { return false };
        let Ok(rgba) = image::load_from_memory(&bytes).map(|i| i.to_rgba8()) else { return false };
        texture = Some(ctx.load_texture(
            "theme_pointer",
            egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()),
            egui::TextureOptions::LINEAR,
        ));
        if let Some(t) = &texture {
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        }
    }
    let Some(texture) = texture else { return false };
    let hotspot = block.get("hotspot").and_then(Value::as_array);
    let x = hotspot.and_then(|v| v.first()).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let y = hotspot.and_then(|v| v.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let size = block.get("size").and_then(Value::as_f64).unwrap_or(texture.size()[0] as f64) as f32;
    let scale = ctx.pixels_per_point();
    painter.image(
        texture.id(),
        egui::Rect::from_min_size(
            pos - egui::vec2(x, y) / scale,
            egui::vec2(size, size * texture.size()[1] as f32 / texture.size()[0] as f32) / scale,
        ),
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        solidcraft_theme::Tokens::get().file_image_tint,
    );
    true
}
