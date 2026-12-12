//! Which edition of the app this is: the name it goes by and the look it starts with.
//!
//! Stock SolidCraft is the default. The `solidcat` feature builds SolidCat, SolidCraft with a cat:
//! the cat edition (the `cat` feature: [`crate::cat_tree`]) under its own name and with the orange
//! cat theme. Every place that names the app, and every default that differs by edition, reads
//! it here, so another edition is one more branch in this file and not a search through the UI.

/// Whether this is the SolidCat build.
pub const SOLIDCAT: bool = cfg!(feature = "solidcat");

/// The app's name: the title bar's, the window title's, the start page's.
pub const NAME: &str = if SOLIDCAT { "SolidCat" } else { "SolidCraft" };

/// What a bug report's first line adds after "SolidCraft <version>": nothing for SolidCraft itself.
pub const BUILD_NOTE: &str = if SOLIDCAT { " (SolidCat build)" } else { "" };

/// The window icon, 64 by 64 pixels of straight-alpha RGBA: the cat-ear cube, under `solidcat`
/// (`assets/icons/app/solidcat`); none for SolidCraft itself, whose icon is drawn by the viewport crate.
pub const WINDOW_ICON_64: Option<&[u8]> = if SOLIDCAT { Some(include_bytes!("../../../assets/icons/app/solidcat/solidcat-64.rgba")) } else { None };

/// Paint the edition's mark using the same original artwork as the window icon.
pub fn brand_mark(painter: &egui::Painter, at: egui::Pos2) {
    if let Some(rgba) = WINDOW_ICON_64 {
        let id = egui::Id::unique("solidcat.brand_mark");
        let ctx = painter.ctx();
        // Made outside `data_mut`: `load_texture` takes the context lock `data_mut` holds, so
        // making it inside would hang the first frame for good.
        let cached = ctx.data_mut(|data| data.get_temp::<egui::TextureHandle>(id));
        let texture = cached.unwrap_or_else(|| {
            let texture =
                ctx.load_texture("solidcat.brand_mark", egui::ColorImage::from_rgba_unmultiplied([64, 64], rgba), egui::TextureOptions::LINEAR);
            ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
        painter.image(
            texture.id(),
            egui::Rect::from_center_size(at, egui::vec2(28.0, 28.0)),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            solidcraft_theme::Tokens::get().texture_tint,
        );
    } else {
        solidcraft_look::glyphs::brand_mark(painter, at);
    }
}

/// The label of the About command and the About window's title.
/// `text` with the product name this build ships as: SolidCat says "SolidCat" where a message names the app.
pub fn named(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    if SOLIDCAT { text.replace("SolidCraft", NAME) } else { text.to_owned() }
}

pub fn about_label() -> &'static str {
    if SOLIDCAT { "About SolidCat" } else { solidcraft_ui_text::tr_label("About SolidCraft") }
}

/// The `theme` preference's default: a theme file's id, or `dark`.
pub const DEFAULT_THEME: &str = if SOLIDCAT { "system" } else { "dark" };
/// The theme used when the operating system is light.
pub const DEFAULT_THEME_DAY: &str = if SOLIDCAT { "solidcat" } else { "light" };
/// The theme used when the operating system is dark.
pub const DEFAULT_THEME_NIGHT: &str = if SOLIDCAT { "solidcat-dark" } else { "dark" };

/// The line the About window adds for an edition of SolidCraft, built on `version`; none for
/// SolidCraft itself.
pub fn about_line(version: &str) -> Option<String> {
    SOLIDCAT.then(|| format!("{NAME} is SolidCraft with a cat: a build of SolidCraft {version} with our cat navigator and theme."))
}

/// Join English items with a serial comma for lists of three or more.
pub fn english_list(items: &[&str], conj: &str) -> String {
    match items {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [first, last] => format!("{first} {conj} {last}"),
        [first, middle @ .., last] => {
            let mut text = (*first).to_owned();
            for item in middle {
                text.push_str(", ");
                text.push_str(item);
            }
            text.push_str(", ");
            text.push_str(conj);
            text.push(' ');
            text.push_str(last);
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_uses_this_builds_product_name() {
        let text = super::named("SolidCraft closed unexpectedly");
        assert_eq!(text, if super::SOLIDCAT { "SolidCat closed unexpectedly" } else { "SolidCraft closed unexpectedly" });
    }

    #[test]
    fn english_lists_use_serial_commas() {
        for conj in ["and", "or"] {
            assert_eq!(english_list(&[], conj), "");
            assert_eq!(english_list(&["cat"], conj), "cat");
            assert_eq!(english_list(&["cat", "dog"], conj), format!("cat {conj} dog"));
            assert_eq!(english_list(&["cat", "dog", "bird"], conj), format!("cat, dog, {conj} bird"));
            assert_eq!(english_list(&["cat", "dog", "bird", "fish"], conj), format!("cat, dog, bird, {conj} fish"));
        }
    }

    use crate::theme_files::{Base, find};

    #[cfg(feature = "solidcat")]
    #[test]
    fn solidcat_is_named_solidcat_and_says_what_it_is() {
        assert_eq!(NAME, "SolidCat");
        assert_eq!(about_label(), "About SolidCat");
        assert_eq!(BUILD_NOTE, " (SolidCat build)");
        let icon = WINDOW_ICON_64.expect("SolidCat has its own window icon");
        assert_eq!(icon.len(), 64 * 64 * 4);
        assert!(icon.chunks(4).any(|p| p[3] == 0) && icon.chunks(4).any(|p| p[3] == 255), "a transparent corner and a solid cube");
        assert_eq!(
            about_line("0.59.0").as_deref(),
            Some("SolidCat is SolidCraft with a cat: a build of SolidCraft 0.59.0 with our cat navigator and theme.")
        );
    }

    #[cfg(not(feature = "solidcat"))]
    #[test]
    fn solidcraft_is_named_solidcraft_and_adds_no_line() {
        assert_eq!(NAME, "SolidCraft");
        assert_eq!((about_label(), BUILD_NOTE), ("About SolidCraft", ""));
        assert_eq!(WINDOW_ICON_64, None);
        assert_eq!(about_line("0.59.0"), None);
        assert_eq!((DEFAULT_THEME, DEFAULT_THEME_DAY, DEFAULT_THEME_NIGHT), ("dark", "light", "dark"));
    }

    /// The default theme is the orange cat theme under `solidcat` and the stock Dark and Light
    /// otherwise; whichever it is, the preferences start on it.
    #[test]
    fn the_default_theme_is_the_editions_and_the_preferences_start_on_it() {
        let p = crate::prefs::Prefs::default();
        assert_eq!((p.theme.as_str(), p.theme_day.as_str(), p.theme_night.as_str()), (DEFAULT_THEME, DEFAULT_THEME_DAY, DEFAULT_THEME_NIGHT));
        #[cfg(feature = "solidcat")]
        assert_eq!((DEFAULT_THEME, DEFAULT_THEME_DAY, DEFAULT_THEME_NIGHT), ("system", "solidcat", "solidcat-dark"));
    }

    /// Both SolidCat themes are built in (a light and a dark one), under any edition, so the
    /// theme picker offers them and a saved choice survives a build without the feature.
    #[test]
    fn the_solidcat_themes_are_built_in_one_light_and_one_dark() {
        crate::test_support::host_data();
        let light = find("solidcat", &[]).expect("SolidCat is built in");
        let dark = find("solidcat-dark", &[]).expect("SolidCat Dark is built in");
        assert_eq!((light.name.as_str(), light.base), ("SolidCat", Base::Light));
        assert_eq!((dark.name.as_str(), dark.base), ("SolidCat Dark", Base::Dark));
        for theme in [light, dark] {
            let t = crate::theme_files::resolve(theme);
            // An orange accent (red high, blue low) that carries its own label ink; the accent is
            // never text, so links and the focus colour (`form_primary`) are a shade that reads.
            assert!(t.accent.r() > 200 && t.accent.b() < 100 && t.accent.g() > 100, "{}: {:?}", theme.id, t.accent);
            assert!(solidcraft_theme::contrast_ratio(t.on_accent, t.accent) >= 4.5, "{}: label on accent", theme.id);
            assert!(solidcraft_theme::contrast_ratio(t.form_primary, t.dialog_body) >= 4.5, "{}: link on background", theme.id);
            assert!(solidcraft_theme::contrast_ratio(t.text, t.dialog_body) >= 7.0, "{}: text on background", theme.id);
        }
    }

    #[test]
    fn solidcat_interactive_colours_never_inherit_stock_blue() {
        crate::test_support::host_data();
        let keys = [
            "accent",
            "accent_soft",
            "form_primary",
            "form_accent",
            "form_fill",
            "form_tab_ink",
            "selected_bg",
            "selected_ink",
            "panel",
            "panel_header",
            "toolbar",
            "sel_edge",
            "sel_vertex",
            "sel_profile_edge",
            "timeline_marker",
            "chip",
            "hover",
        ];
        let stock = [
            crate::theme_files::export("Light", Base::Light, &solidcraft_theme::Tokens::light(), None),
            crate::theme_files::export("Dark", Base::Dark, &solidcraft_theme::Tokens::dark(), None),
        ];
        for source in [include_str!("../../look/themes/solidcat.json"), include_str!("../../look/themes/solidcat-dark.json")] {
            let cat: serde_json::Value = serde_json::from_str(source).unwrap();
            for key in keys {
                let value = cat["colors"][key].as_str().expect(key);
                for theme in &stock {
                    if let Some(blue) = theme["colors"][key].as_str() {
                        let rgb = u32::from_str_radix(&blue[1..7], 16).unwrap();
                        if (rgb & 255) > (rgb >> 16) {
                            assert!(!value.eq_ignore_ascii_case(blue), "stock blue: {key}");
                        }
                    }
                }
            }
        }
    }

    /// SolidCat's empty-state and tip lines are in the catalog (English here; German in the
    /// pending file) and say what the approved mock-ups say.
    #[test]
    fn the_cat_lines_are_in_the_catalog() {
        crate::test_support::host_data();
        let say = |id| solidcraft_ui_text::tr_by_id(id).to_string();
        assert_eq!(say("cat.recent_empty"), "No recent designs. Clean paws, fresh start.");
        assert_eq!(say("cat.search_none"), "No match. The cat looked under the sofa too. Try fewer words.");
        assert_eq!(say("cat.tip_search"), "Tip: press S to search commands. Quicker than chasing a laser dot.");
    }
}
