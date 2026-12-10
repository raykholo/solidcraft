//! Which edition of the app this is: the name it goes by and the look it starts with.
//!
//! Stock SolidCraft is the default. The `solidcat` feature builds SolidCAT, SolidCraft with a cat:
//! the cat edition (the `cat` feature: [`crate::cat_tree`]) under its own name and with the orange
//! cat theme. Every place that names the app, and every default that differs by edition, reads
//! it here, so another edition is one more branch in this file and not a search through the UI.

/// Whether this is the SolidCAT build.
pub const SOLIDCAT: bool = cfg!(feature = "solidcat");

/// The app's name: the title bar's, the window title's, the start page's.
pub const NAME: &str = if SOLIDCAT { "SolidCAT" } else { "SolidCraft" };

/// What a bug report's first line adds after "SolidCraft <version>": nothing for SolidCraft itself.
pub const BUILD_NOTE: &str = if SOLIDCAT { " (SolidCAT build)" } else { "" };

/// The window icon, 64 by 64 pixels of straight-alpha RGBA: the cat-ear cube, under `solidcat`
/// (`assets/icons/app/solidcat`); none for SolidCraft itself, whose icon is drawn by the viewport crate.
pub const WINDOW_ICON_64: Option<&[u8]> = if SOLIDCAT { Some(include_bytes!("../../../assets/icons/app/solidcat/solidcat-64.rgba")) } else { None };

/// The label of the About command and the About window's title.
pub fn about_label() -> &'static str {
    if SOLIDCAT { "About SolidCAT" } else { solidcraft_ui_text::tr_label("About SolidCraft") }
}

/// The `theme` preference's default: a theme file's id, or `dark`.
pub const DEFAULT_THEME: &str = if SOLIDCAT { "solidcat-dark" } else { "dark" };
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
        assert_eq!(NAME, "SolidCAT");
        assert_eq!(about_label(), "About SolidCAT");
        assert_eq!(BUILD_NOTE, " (SolidCAT build)");
        let icon = WINDOW_ICON_64.expect("SolidCAT has its own window icon");
        assert_eq!(icon.len(), 64 * 64 * 4);
        assert!(icon.chunks(4).any(|p| p[3] == 0) && icon.chunks(4).any(|p| p[3] == 255), "a transparent corner and a solid cube");
        assert_eq!(
            about_line("0.59.0").as_deref(),
            Some("SolidCAT is SolidCraft with a cat: a build of SolidCraft 0.59.0 with our cat navigator and theme.")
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
        assert_eq!((DEFAULT_THEME, DEFAULT_THEME_DAY, DEFAULT_THEME_NIGHT), ("solidcat-dark", "solidcat", "solidcat-dark"));
    }

    /// Both SolidCAT themes are built in (a light and a dark one), under any edition, so the
    /// theme picker offers them and a saved choice survives a build without the feature.
    #[test]
    fn the_solidcat_themes_are_built_in_one_light_and_one_dark() {
        crate::test_support::host_data();
        let light = find("solidcat", &[]).expect("SolidCAT is built in");
        let dark = find("solidcat-dark", &[]).expect("SolidCAT, night is built in");
        assert_eq!((light.name.as_str(), light.base), ("SolidCAT, day", Base::Light));
        assert_eq!((dark.name.as_str(), dark.base), ("SolidCAT, night", Base::Dark));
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

    /// SolidCAT's empty-state and tip lines are in the catalog (English here; German in the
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
