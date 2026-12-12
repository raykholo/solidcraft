//! Optional software pointer, shared by native and web hosts.

pub(crate) fn paint(ctx: &egui::Context, enabled: bool) {
    if !enabled || ctx.output(|o| o.cursor_icon) != egui::CursorIcon::Default {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let id = egui::Id::unique("cat_paw_pointer_texture");
    let texture = ctx.data_mut(|data| data.get_temp::<egui::TextureHandle>(id)).or_else(|| {
        let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons/app/solidcat/cursor-32.png"));
        let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
        let image = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
        let texture = ctx.load_texture("cat_paw_pointer", image, egui::TextureOptions::LINEAR);
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
        Some(texture)
    });
    let Some(texture) = texture else {
        return;
    };
    // Artwork and hot spot are physical pixels; egui positions are logical points.
    let scale = ctx.pixels_per_point();
    let rect = egui::Rect::from_min_size(pos - egui::vec2(5.0, 9.0) / scale, egui::vec2(32.0, 32.0) / scale);
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("cat_paw_pointer"));
    ctx.layer_painter(layer).image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        solidcraft_theme::Tokens::get().file_image_tint,
    );
    ctx.output_mut(|o| o.cursor_icon = egui::CursorIcon::None);
}
