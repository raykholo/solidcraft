//! Coat selection and the still preview. Validation is shared with the headless CLI.
#[cfg(feature = "cat")]
use crate::ui_kit::BackingTooltipExt as _;
pub use solidcraft_engine::plugin::cat_coat::Coat;

#[cfg(any(feature = "cat", test))]
pub(crate) const PICKER_COATS: &[(&str, &str)] = &[
    ("default", "cat.coat.default"),
    ("tabby", "cat.coat.tabby"),
    ("tuxedo", "cat.coat.tuxedo"),
    ("calico", "cat.coat.calico"),
    ("persian", "cat.coat.persian"),
    ("scottish-fold", "cat.coat.scottish-fold"),
];

/// Uniform bytes shared by still and animated shader uploads, including host slot 15.
pub(crate) fn palette_bytes(coat: &Coat, chonk: f32) -> Vec<u8> {
    coat.palette_with_chonk(chonk).iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
}

pub(crate) fn selected(prefs: &crate::prefs::Prefs, plugin: &str) -> (Coat, Option<String>) {
    if plugin != "cat-chases-mouse" {
        return (Coat::default(), None);
    }
    if matches!(prefs.cat_coat.as_str(), "lion" | "tiger") {
        return (Coat::default(), None);
    }
    match Coat::selected(&prefs.cat_coat, &prefs.cat_coat_json) {
        Ok(coat) => (coat, None),
        Err(reason) => (Coat::default(), Some(reason)),
    }
}

#[cfg(feature = "cat")]
const ERROR_ID: &str = "cat_coat_error";

/// Ask for a coat file and wear it, or keep why it can't be used for [`file_error`].
#[cfg(feature = "cat")]
pub(crate) fn choose_file(app: &mut crate::SolveApp, ctx: &egui::Context) {
    let ctx = ctx.clone();
    app.pick_file(tr!("cat.coat.label"), &["json"], move |app, path| {
        let Some(path) = path else { return };
        let result = solidcraft_engine::io::vfs::read(&path, 8192)
            .map_err(|e| format!("coat: {}", e.to_string().replace(['\n', '\r'], " ")))
            .and_then(|bytes| {
                let text = String::from_utf8(bytes).map_err(|_| "coat: expected UTF-8".to_owned())?;
                Coat::parse(&text)?;
                Ok(text)
            });
        let error = match result {
            Ok(text) => {
                app.preferences.cat_coat = "file".into();
                app.preferences.cat_coat_json = text;
                None
            }
            Err(e) => Some(e),
        };
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(ERROR_ID), error));
    });
}

/// Why the chosen coat file can't be used, when it can't.
#[cfg(feature = "cat")]
pub(crate) fn file_error(app: &crate::SolveApp, ui: &mut egui::Ui) {
    let error = ui
        .ctx()
        .data(|d| d.get_temp::<Option<String>>(egui::Id::unique(ERROR_ID)))
        .flatten()
        .or_else(|| selected(&app.preferences, "cat-chases-mouse").1);
    if let Some(reason) = error {
        ui.label(tr!(app, "cat.coat.error", reason = reason.as_str()));
    }
}

/// The page that says how to draw a coat like one's own cat.
#[cfg(feature = "cat")]
pub(crate) fn make_link(app: &crate::SolveApp, ui: &mut egui::Ui) {
    ui.hyperlink_to(tr!(app, "cat.coat.make"), "https://raw.githubusercontent.com/raykholo/sc-cat/main/docs/your-own-cat.md");
}

#[cfg(feature = "cat")]
pub(crate) fn control(app: &mut crate::SolveApp, ui: &mut egui::Ui) {
    let mut choose = false;
    ui.label(tr!(app, "cat.coat.label"));
    let key = match app.preferences.cat_coat.as_str() {
        "tabby" => "cat.coat.tabby",
        "tuxedo" => "cat.coat.tuxedo",
        "calico" => "cat.coat.calico",
        "persian" => "cat.coat.persian",
        "scottish-fold" => "cat.coat.scottish-fold",
        "file" => "cat.coat.file",
        _ => "cat.coat.default",
    };
    let label = if app.preferences.cat_coat == "default" {
        crate::prefs::active_theme_file(app)
            .filter(|f| f.cat.as_ref().is_some_and(|v| v.get("coat").is_some()))
            .map(|f| tr!(app, "cat.coat.theme", name = f.name.as_str()))
            .unwrap_or_else(|| app.tr(key).to_owned())
    } else {
        app.tr(key).to_owned()
    };
    crate::ui_kit::dropdown_menu(ui, "cat_coat", &label, |ui| {
        for &(id, key) in PICKER_COATS {
            let label = app.tr(key).to_owned();
            if crate::ui_kit::list_picker(ui, id, &label, app.preferences.cat_coat == id).clicked() {
                app.preferences.cat_coat = id.into();
            }
        }
        if crate::ui_kit::button(ui, tr!(app, "cat.coat.file"), crate::ui_kit::Button::Normal).clicked() {
            choose = true;
        }
    })
    .backing_on_hover_text(tr!(app, "cat.coat.tip"));
    if choose {
        choose_file(app, ui.ctx());
    }
    file_error(app, ui);
    make_link(app, ui);
    crate::cat_overlay::ask_for_pictures();
    if crate::plugin_overlay::cat_preview(app, ui) {
        return;
    }
    // Without a GPU pipeline, retain the cached sitting atlas cell.
    let texture_id = egui::Id::unique("cat_coat_preview");
    let mut texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(texture_id));
    if texture.is_none() {
        if let Some(pixels) = fallback_pixels(crate::cat_overlay::simple(app)) {
            texture = Some(ui.ctx().load_texture(
                "cat_coat_preview",
                egui::ColorImage::from_rgba_unmultiplied([255, 165], &pixels),
                egui::TextureOptions::LINEAR,
            ));
        }
        if let Some(t) = &texture {
            ui.ctx().data_mut(|d| d.insert_temp(texture_id, t.clone()));
        }
    }
    if let Some(t) = texture {
        ui.image((t.id(), egui::vec2(170., 110.)));
    }
}

/// The one chonk control: a kit row holding "Thin", the shared slider and "Max chonk".
#[cfg(feature = "cat")]
pub(crate) fn chonk_control(app: &mut crate::SolveApp, ui: &mut egui::Ui) {
    let label = tr!(app, "cat.chonk.label");
    let thin = tr!(app, "cat.chonk.thin");
    let max = tr!(app, "cat.chonk.max");
    crate::ui_kit::settings_row_help(ui, label, tr!(app, "cat.chonk.tip"), |ui| {
        ui.add(egui::Label::new(thin).extend());
        // Keep room for the right-hand end label, so the row does not clip it.
        let font = egui::TextStyle::Body.resolve(ui.style());
        let end = ui.painter().layout_no_wrap(max.to_owned(), font, ui.visuals().text_color()).size().x.ceil() + 1.0;
        let width = (ui.available_width() - end - ui.spacing().item_spacing.x).max(0.0);
        let response = crate::ui_kit::settings_control_width(ui, width, |ui| {
            crate::ui_kit::slider(ui, &mut app.preferences.cat_chonk, 0.0..=1.0, crate::ui_kit::Slider { step: Some(0.05), ..Default::default() })
        });
        ui.add(egui::Label::new(max).extend());
        // The response also covers the value box; the kit publishes the rail on its own.
        let Some(rail) = crate::scenario::rect_of(&format!("dialog:slider_track:{label}")) else { return };
        crate::scenario::publish_target("cat_chonk:slider", rail);
        // Arrow keys follow a press on the rail. A press on the value box keeps its own focus.
        if (response.clicked() || response.drag_started()) && response.interact_pointer_pos().is_some_and(|at| rail.contains(at)) {
            response.request_focus();
        }
    });
}

/// The cached sitting cell remains available without a graphics device. `kept`: from the drawing the
/// simple cat keeps unpacked ([`crate::cat_simple`]), so it isn't unpacked a second time.
#[cfg(feature = "cat")]
fn fallback_pixels(kept: bool) -> Option<Vec<u8>> {
    if kept {
        let sheet = crate::cat_pictures::sheet(crate::cat_pictures::ATLAS)?;
        return Some((0..165).flat_map(|y| (0..255).map(move |x| (x, y))).flat_map(|(x, y)| sheet.texel(44, x, y)).collect());
    }
    let (size, rgba) = crate::cat_pictures::decode(crate::cat_pictures::bytes(crate::cat_pictures::ATLAS)?, u32::MAX).ok()?;
    let width = size[0] as usize;
    let mut pixels: Vec<u8> = Vec::new();
    for y in 825..990 {
        pixels.extend_from_slice(rgba.get((y * width + 1020) * 4..(y * width + 1275) * 4)?);
    }
    (pixels.len() == 255 * 165 * 4).then_some(pixels)
}

#[cfg(feature = "cat")]
pub(crate) const EXPORTED_DEFAULT: &str = include_str!("../../../assets/solidcat/coats/default.json");

/// The coat the cat wears in the `cat_coat` setting `id`: a theme may bring its own default.
#[cfg(feature = "cat")]
pub(crate) fn of_look(app: &crate::SolveApp, id: &str) -> Coat {
    if id == "default"
        && let Some(coat) = crate::prefs::active_theme_file(app)
            .and_then(|f| f.cat.as_ref())
            .and_then(|v| v.get("coat"))
            .and_then(|v| Coat::parse(&v.to_string()).ok())
    {
        return coat;
    }
    Coat::selected(id, &app.preferences.cat_coat_json).unwrap_or_default()
}

#[cfg(feature = "cat")]
pub(crate) fn themed(app: &crate::SolveApp, plugin: &str) -> Coat {
    if plugin == "cat-chases-mouse" && app.preferences.cat_coat == "default" {
        return of_look(app, "default");
    }
    selected(&app.preferences, plugin).0
}

#[cfg(feature = "cat")]
pub(crate) fn agent_mode(app: &crate::SolveApp) -> &str {
    if app.preferences.cat_agent != "theme" {
        return &app.preferences.cat_agent;
    }
    crate::prefs::active_theme_file(app)
        .and_then(|f| f.cat.as_ref())
        .and_then(|v| v.get("agent"))
        .and_then(serde_json::Value::as_str)
        .filter(|v| ["cat", "chase", "ignore"].contains(v))
        .unwrap_or("cat")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picker_contains_only_house_cats() {
        assert_eq!(PICKER_COATS.iter().map(|(id, _)| *id).collect::<Vec<_>>(), ["default", "tabby", "tuxedo", "calico", "persian", "scottish-fold"]);
        let mut prefs = crate::prefs::Prefs::default();
        for id in ["lion", "tiger"] {
            prefs.cat_coat = id.into();
            let (coat, error) = selected(&prefs, "cat-chases-mouse");
            assert_eq!(coat.palette(), Coat::default().palette());
            assert!(error.is_none());
        }
    }

    #[cfg(feature = "cat")]
    #[test]
    fn chonk_slider_clamps_and_follows_pointer_and_keyboard() {
        let mut h = crate::scenario::Harness::new();
        let ctx = crate::fonts::test_context();
        assert_eq!(h.app.preferences.cat_chonk, 0.3);
        let mut draw = |value: Option<f32>, events: Vec<egui::Event>| {
            if let Some(value) = value {
                h.app.preferences.cat_chonk = value;
            }
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut output = ctx.run_pass(input, |ctx| {
                let mut ui = egui::Ui::new(ctx.clone(), egui::Id::unique("chonk test"), egui::UiBuilder::new());
                chonk_control(&mut h.app, &mut ui);
            });
            output.textures_delta.clear();
            h.app.preferences.cat_chonk
        };
        let near = |got: f32, want: f32| assert!((got - want).abs() < 1e-6, "wanted {want}, got {got}");
        assert_eq!(draw(Some(-1.0), vec![]), 0.0);
        assert_eq!(draw(Some(2.0), vec![]), 1.0);
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let button =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };

        // A click in the middle of the rail, then arrow keys, with an idle frame between as a
        // real window draws.
        draw(Some(0.3), vec![]);
        let rail = crate::scenario::rect_of("cat_chonk:slider").unwrap();
        draw(None, vec![egui::Event::PointerMoved(rail.center()), button(rail.center(), true)]);
        near(draw(None, vec![button(rail.center(), false)]), 0.5);
        draw(None, vec![]);
        near(draw(None, vec![key(egui::Key::ArrowRight)]), 0.55);
        draw(None, vec![]);
        near(draw(None, vec![key(egui::Key::ArrowLeft)]), 0.5);

        // A drag past the right end.
        draw(None, vec![]);
        let past = egui::pos2(rail.right() + 20.0, rail.center().y);
        draw(None, vec![egui::Event::PointerMoved(rail.center()), button(rail.center(), true)]);
        near(draw(None, vec![egui::Event::PointerMoved(past)]), 1.0);
        draw(None, vec![button(past, false)]);
    }

    #[cfg(feature = "cat")]
    #[test]
    fn general_page_has_one_chonk_control_inside_its_row() {
        let mut h = crate::scenario::Harness::new();
        h.call("ui.prefs", serde_json::json!({"open": "General"}));
        h.frames(3);
        let targets = crate::scenario::rects("cat_chonk");
        assert_eq!(targets.len(), 1, "{targets:?}");
        assert!(crate::scenario::rects("prefs:cat_chonk").is_empty());
        let label = h.app.tr("cat.chonk.label").to_owned();
        let row = crate::scenario::rect_of(&format!("dialog:row:{label}")).unwrap();
        let rail = crate::scenario::rect_of("cat_chonk:slider").unwrap();
        assert!(row.expand(0.5).contains_rect(rail), "rail {rail:?} outside row {row:?}");
        assert!(rail.width() > rail.height(), "rail {rail:?}");
        // Only a checkbox and the section spacing separate the pointer row from the CAT heading.
        let pointer = h.app.tr("prefs.pointer").to_owned();
        let pointer = crate::scenario::rect_of(&format!("dialog:row:{pointer}")).unwrap();
        let heading = crate::scenario::rect_of("prefs:section:cat").unwrap();
        let gap = heading.top() - pointer.bottom();
        assert!(gap < 120.0, "blank space above CAT: {gap}");
    }

    #[test]
    fn shader_palette_preserves_chonk_breed_and_size() {
        for (coat, breed, size) in [
            (Coat::default(), 0.0_f32, 1.0_f32),
            (Coat::selected("persian", "").unwrap(), 1.0, 1.0),
            (Coat::selected("scottish-fold", "").unwrap(), 2.0, 1.0),
        ] {
            for chonk in [0.0_f32, 0.3, 1.0] {
                let bytes = palette_bytes(&coat, chonk);
                assert_eq!(bytes.len(), 256);
                let expected: Vec<u8> = [chonk, breed, size, 0.0].into_iter().flat_map(f32::to_le_bytes).collect();
                assert_eq!(&bytes[240..], expected.as_slice());
                let overlay: Vec<u8> = coat.palette_with_chonk(chonk).iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
                assert_eq!(bytes, overlay);
            }
        }
    }

    #[cfg(feature = "cat")]
    #[test]
    fn preview_falls_back_without_gpu() {
        let mut h = crate::scenario::Harness::new();
        let ctx = egui::Context::default();
        let mut output = ctx.run_pass(Default::default(), |ctx| {
            let mut ui = egui::Ui::new(ctx.clone(), egui::Id::unique("cat preview test"), egui::UiBuilder::new());
            assert!(!crate::plugin_overlay::cat_preview(&mut h.app, &mut ui));
            control(&mut h.app, &mut ui);
        });
        assert!(output.textures_delta.set.iter().any(|(_, deltas)| deltas.iter().any(|delta| delta.image.resolution() == [255, 165])));
        output.textures_delta.clear();
        let pixels = fallback_pixels(false).unwrap();
        assert!(pixels == fallback_pixels(true).unwrap(), "the kept drawing has the same sitting cat");
        assert!(pixels.as_chunks::<4>().0.iter().any(|rgba| rgba[3] > 0));
    }

    #[test]
    fn preference_palette() {
        let mut p = crate::prefs::Prefs::default();
        assert_eq!(selected(&p, "cat-chases-mouse").0.palette(), Coat::default().palette());
        p.cat_coat = "tuxedo".into();
        assert_eq!(selected(&p, "cat-chases-mouse").0.palette(), Coat::selected("tuxedo", "").unwrap().palette());
        p.cat_coat = "file".into();
        p.cat_coat_json = "broken".into();
        let (coat, reason) = selected(&p, "cat-chases-mouse");
        assert_eq!(coat.palette(), Coat::default().palette());
        assert!(reason.is_some());
    }
}
