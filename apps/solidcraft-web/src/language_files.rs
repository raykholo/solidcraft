//! The languages the browser build leaves out of its program. It holds English; the language a
//! person uses is a file of its own beside the page (`languages/`, written by `cargo xtask
//! web-offline`), fetched when it is chosen, at start or in Preferences.
//!
//! Which language shows is never decided here: it follows the preference, and is English while the
//! chosen language's file isn't there (`Locale::for_language`). So whatever order files arrive in,
//! the last choice wins, and a file for an earlier choice is only kept for when it is chosen again.
//!
//! `chosen` is the catalog the preference names (`Locale::chosen`), here or not.

use std::collections::BTreeMap;

use sha2::{Digest as _, Sha256};
use solidcraft_ui_text::{Catalog, LANGUAGE_FILES};

/// What the service worker keeps for offline use: the file of the language in use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InUse {
    pub id: &'static str,
    /// Relative to the page.
    pub file: String,
    /// Of the file as it was served, which the worker checks its own copy against.
    pub sha256: String,
}

#[derive(Default)]
pub struct LanguageFiles {
    /// The languages whose files are on their way.
    coming: Vec<&'static str>,
    /// The chosen language whose file couldn't be had: said once, and not asked for again until
    /// another language has been chosen.
    failed: Option<&'static str>,
    /// Language → the SHA-256 of its file, for those that came.
    came: BTreeMap<&'static str, String>,
    /// The language the service worker was last told of.
    told: Option<&'static str>,
}

/// A catalog's file, relative to the page.
pub fn path(catalog: &Catalog) -> Option<String> {
    catalog.file().map(|file| format!("{LANGUAGE_FILES}/{file}"))
}

impl LanguageFiles {
    /// Every frame: whether to fetch the chosen language's file now.
    pub fn wants(&mut self, chosen: &Catalog) -> bool {
        if self.failed.is_some_and(|failed| failed != chosen.id) {
            self.failed = None;
        }
        if chosen.is_ready() || self.failed.is_some() || self.coming.contains(&chosen.id) {
            return false;
        }
        self.coming.push(chosen.id);
        true
    }

    /// A fetch asked for by [`Self::wants`] has ended. The language shows from now on if it is
    /// still the one chosen. An error is to be told to the person: only for the language chosen
    /// now, and once.
    pub fn arrived(&mut self, chosen: &Catalog, catalog: &Catalog, file: Result<Vec<u8>, String>) -> Result<(), String> {
        self.coming.retain(|id| *id != catalog.id);
        let taken = file.and_then(|bytes| {
            catalog.provide(&bytes).map_err(|why| why.to_string())?;
            Ok(Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect())
        });
        match taken {
            Ok(sha256) => {
                self.came.insert(catalog.id, sha256);
                Ok(())
            }
            Err(why) if chosen.id == catalog.id => {
                self.failed = Some(catalog.id);
                Err(why)
            }
            // Another language has been chosen since. Chosen again, this one is asked for again.
            Err(_) => Ok(()),
        }
    }

    /// The language in use, when it changed since the last call: `Some(None)` for one the program
    /// holds, which needs no file. `None` too while the chosen language's file isn't here, so the
    /// one kept before stays.
    pub fn in_use_changed(&mut self, chosen: &Catalog) -> Option<Option<InUse>> {
        if !chosen.is_ready() || self.told == Some(chosen.id) {
            return None;
        }
        self.told = Some(chosen.id);
        Some(path(chosen).zip(self.came.get(chosen.id)).map(|(file, sha256)| InUse { id: chosen.id, file, sha256: sha256.clone() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcraft_ui_text::{LANGUAGE_FILE_EXTENSION, numbered};

    static ENGLISH: Catalog = Catalog::new("en", "English", "{}");

    /// A language file's name and bytes, as the build writes them (crates/ui-egui/catalogs.rs).
    fn file(id: &str, cancel: &str) -> (String, Vec<u8>) {
        let table = numbered::encode(&["ui.cancel", "ui.open"], |key| (key == "ui.cancel").then_some(cancel)).unwrap();
        let digest: String = Sha256::digest(&table).iter().take(8).map(|byte| format!("{byte:02x}")).collect();
        let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut packer, &table).unwrap();
        (format!("{id}-{digest}{LANGUAGE_FILE_EXTENSION}"), packer.finish().unwrap())
    }

    /// A language left out of the program, and its file's bytes.
    fn language(id: &'static str, cancel: &str) -> (Catalog, Vec<u8>) {
        let (name, bytes) = file(id, cancel);
        (Catalog::fetched(id, id, Box::leak(name.into_boxed_str())), bytes)
    }

    /// A file that isn't there: English stays, the reason is given once, and it isn't asked for
    /// again until another language has been chosen in between.
    #[test]
    fn a_missing_file_keeps_english_and_says_so_once() {
        let mut files = LanguageFiles::default();
        let (german, _) = language("de", "Abbrechen");
        assert!(files.wants(&german));
        assert!(!files.wants(&german), "one fetch at a time");
        assert_eq!(files.arrived(&german, &german, Err("HTTP 404".into())), Err("HTTP 404".into()));
        for _frame in 0..3 {
            assert!(!files.wants(&german));
        }
        assert!(!german.is_ready());
        assert_eq!(files.in_use_changed(&german), None, "what was kept for offline use stays");
        assert!(!files.wants(&ENGLISH));
        assert!(files.wants(&german), "chosen again, asked for again");
    }

    #[test]
    fn a_file_of_another_version_keeps_english_and_says_so() {
        let mut files = LanguageFiles::default();
        let (german, _) = language("de", "Abbrechen");
        assert!(files.wants(&german));
        assert!(files.arrived(&german, &german, Ok(file("de", "Abbruch").1)).is_err());
        assert!(!german.is_ready() && !files.wants(&german));
    }

    /// Two choices in quick succession: the last one is in use, in whatever order their files come.
    #[test]
    fn the_last_choice_wins() {
        let mut files = LanguageFiles::default();
        let ((german, german_file), (french, french_file)) = (language("de", "Abbrechen"), language("fr", "Annuler"));
        assert!(files.wants(&german) && files.wants(&french));
        files.arrived(&french, &french, Ok(french_file)).unwrap();
        assert!(french.is_ready());
        assert_eq!(files.in_use_changed(&french).unwrap().unwrap().id, "fr");
        // The first choice's file comes last, and changes nothing.
        files.arrived(&french, &german, Ok(german_file)).unwrap();
        assert_eq!(files.in_use_changed(&french), None);
        // It is there when chosen after all, with no second fetch.
        assert!(german.is_ready() && !files.wants(&german));
    }

    /// A failure that comes after another language was chosen is nobody's concern.
    #[test]
    fn a_failure_for_an_earlier_choice_says_nothing() {
        let mut files = LanguageFiles::default();
        let (german, _) = language("de", "Abbrechen");
        assert!(files.wants(&german));
        assert_eq!(files.arrived(&ENGLISH, &german, Err("offline".into())), Ok(()));
        assert!(files.wants(&german));
    }

    /// The service worker is told of the language in use when that changes, and of English, which
    /// needs no file.
    #[test]
    fn the_language_in_use_is_kept_for_offline_use() {
        let mut files = LanguageFiles::default();
        let (german, bytes) = language("de", "Abbrechen");
        assert_eq!(files.in_use_changed(&ENGLISH), Some(None));
        assert_eq!(files.in_use_changed(&ENGLISH), None);
        assert!(files.wants(&german));
        assert_eq!(files.in_use_changed(&german), None, "not before its file is here");
        let sha256: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        files.arrived(&german, &german, Ok(bytes)).unwrap();
        let kept = InUse { id: "de", file: path(&german).unwrap(), sha256 };
        assert!(kept.file.starts_with("languages/de-") && kept.file.ends_with(".lang"));
        assert_eq!(files.in_use_changed(&german), Some(Some(kept.clone())));
        assert_eq!(files.in_use_changed(&german), None);
        assert_eq!(files.in_use_changed(&ENGLISH), Some(None));
        assert_eq!(files.in_use_changed(&german), Some(Some(kept)), "and again when chosen again");
    }
}
