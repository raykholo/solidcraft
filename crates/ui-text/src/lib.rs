//! Translated interface text: message catalogs, lookup by stable id, label resolution, `{name}`
//! substitution, the language choice and the per-thread language. Front-end neutral: it holds no
//! app types and draws nothing.
//!
//! A host on the web can leave languages out of its program and fetch each from a file beside its
//! page when it is chosen ([`Catalog::fetched`]).
//!
//! The host installs its catalogs once at startup with [`install`], before the first message is
//! read. Every lookup searches the installed list; English is the installed catalog with the id
//! `en` and is the fallback for a message a translation lacks. With nothing installed (or no `en`
//! catalog among them) every id reads as itself, the language is `en` and no other language is
//! supported.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Read as _;
use std::sync::OnceLock;

use sha2::Digest as _;

pub mod bidi;
pub mod numbered;

pub use numbered::{Filled, Msg};

/// A catalog's messages: stable id → text.
pub type Messages = BTreeMap<String, String>;

/// The id of the fallback catalog.
const ENGLISH_ID: &str = "en";

/// The English shared catalogue as JSON (`locales/en.json`): the messages the shared crates own.
/// A shared crate's tests read it to check that the ids the crate names are in it.
pub const SHARED_ENGLISH: &str = include_str!("../locales/en.json");

/// Every shared catalogue as JSON, `(language id, {"id": "text", …})`, sorted by language id: the
/// messages the shared crates own (the words of the kit's Preferences window and pages), one entry
/// per file of `locales/`. A host merges each into its own catalogue for that language, so it has
/// the kit's words in every language the kit has them without reading files at build time. An id
/// is in a host's catalogue or here, never both. Only what a host names is linked into it.
pub const SHARED: &[(&str, &str)] = &[
    ("ar", include_str!("../locales/ar.json")),
    ("bg", include_str!("../locales/bg.json")),
    ("bs", include_str!("../locales/bs.json")),
    ("ca", include_str!("../locales/ca.json")),
    ("cs", include_str!("../locales/cs.json")),
    ("da", include_str!("../locales/da.json")),
    ("de", include_str!("../locales/de.json")),
    ("en", SHARED_ENGLISH),
    ("en-GB", include_str!("../locales/en-GB.json")),
    ("es", include_str!("../locales/es.json")),
    ("fi", include_str!("../locales/fi.json")),
    ("fr", include_str!("../locales/fr.json")),
    ("gl", include_str!("../locales/gl.json")),
    ("he", include_str!("../locales/he.json")),
    ("hi", include_str!("../locales/hi.json")),
    ("hr", include_str!("../locales/hr.json")),
    ("hu", include_str!("../locales/hu.json")),
    ("id", include_str!("../locales/id.json")),
    ("it", include_str!("../locales/it.json")),
    ("ja", include_str!("../locales/ja.json")),
    ("ka", include_str!("../locales/ka.json")),
    ("ko", include_str!("../locales/ko.json")),
    ("lo", include_str!("../locales/lo.json")),
    ("lv", include_str!("../locales/lv.json")),
    ("ms", include_str!("../locales/ms.json")),
    ("nb", include_str!("../locales/nb.json")),
    ("nl", include_str!("../locales/nl.json")),
    ("pl", include_str!("../locales/pl.json")),
    ("pt-BR", include_str!("../locales/pt-BR.json")),
    ("pt-PT", include_str!("../locales/pt-PT.json")),
    ("ro", include_str!("../locales/ro.json")),
    ("ru", include_str!("../locales/ru.json")),
    ("sr", include_str!("../locales/sr.json")),
    ("sv", include_str!("../locales/sv.json")),
    ("tr", include_str!("../locales/tr.json")),
    ("uk", include_str!("../locales/uk.json")),
    ("vi", include_str!("../locales/vi.json")),
    ("zh", include_str!("../locales/zh.json")),
    ("zh-TW", include_str!("../locales/zh-TW.json")),
];

/// The shared catalogue for `language` as JSON (see [`SHARED`]), or `None` when the shared crates
/// have no messages in that language.
pub fn shared_catalogue(language: &str) -> Option<&'static str> {
    SHARED.iter().find(|(id, _)| *id == language).map(|(_, json)| *json)
}

/// The shared messages for `language` merged into `messages`, which keeps its own text for an id
/// it already has. Returns the ids both had: a host's catalogue and the shared one should hold
/// each id once, so a host's test can check the list is empty. An invalid shared catalogue (which
/// this crate's tests rule out) adds nothing.
pub fn merge_shared(language: &str, messages: &mut Messages) -> Vec<String> {
    let shared: Messages = shared_catalogue(language).and_then(|json| serde_json::from_str(json).ok()).unwrap_or_default();
    let mut both = Vec::new();
    for (id, text) in shared {
        match messages.entry(id) {
            std::collections::btree_map::Entry::Occupied(kept) => both.push(kept.key().clone()),
            std::collections::btree_map::Entry::Vacant(free) => {
                free.insert(text);
            }
        }
    }
    both
}

/// The folder beside a host's web page with the files of the languages its program leaves out
/// ([`Catalog::fetched`]).
pub const LANGUAGE_FILES: &str = "languages";

/// How a language file's name ends: `<id>-<16 hex digits>.lang`.
pub const LANGUAGE_FILE_EXTENSION: &str = ".lang";

/// More than any language's table takes unpacked (Georgian's, the largest, is 1.2 MB), so a broken
/// file can't take the memory.
const LARGEST_TABLE: u64 = 16 * 1024 * 1024;

/// Why [`Catalog::provide`] didn't take a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRefused {
    /// It isn't a packed language file, or it was cut short.
    Broken,
    /// It holds other texts than the ones this program was built with: another version's file.
    OtherVersion,
}

impl std::fmt::Display for FileRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Broken => "it is not a whole language file",
            Self::OtherVersion => "it is another version's",
        })
    }
}

impl std::error::Error for FileRefused {}

/// A fetched language file, unpacked.
struct Arrived {
    /// The table of texts in reading order, as the file holds it.
    reading: Vec<u8>,
    /// The table in display order, for a language with right-to-left text.
    shown: Option<Vec<u8>>,
}

/// One language's messages, parsed from JSON (`{"id": "text", …}`) the first time they are read.
pub struct Catalog {
    pub id: &'static str,
    pub name: &'static str,
    /// The catalog as JSON. May be empty for one with a table ([`Catalog::numbered`]).
    pub source: &'static str,
    /// The catalog's table of numbered texts ([`numbered`]) deflated (zlib), or empty when the
    /// host has none.
    packed_table: &'static [u8],
    /// The name of the file the catalog is fetched from, or empty for an embedded one.
    file: &'static str,
    /// What that file held, once the host has provided it.
    arrived: OnceLock<Arrived>,
    /// [`Self::packed_table`] inflated, the first time it is read.
    table: OnceLock<Vec<u8>>,
    messages: OnceLock<Messages>,
    /// The messages in display order, for a catalog with right-to-left text (see [`bidi`]).
    shown: OnceLock<Option<Messages>>,
    /// English text → the ids with that text, for resolving a source label (see [`Locale::label`]).
    label_ids: OnceLock<BTreeMap<&'static str, Vec<&'static str>>>,
    /// The ids, sorted: a message's place among them is its number in a table ([`numbered`]).
    ids: OnceLock<Vec<&'static str>>,
    /// The [`numbered::fingerprint`] of [`Self::ids`].
    ids_fingerprint: OnceLock<u32>,
}

impl Catalog {
    pub const fn new(id: &'static str, name: &'static str, source: &'static str) -> Self {
        Self {
            id,
            name,
            source,
            packed_table: &[],
            file: "",
            arrived: OnceLock::new(),
            table: OnceLock::new(),
            messages: OnceLock::new(),
            shown: OnceLock::new(),
            label_ids: OnceLock::new(),
            ids: OnceLock::new(),
            ids_fingerprint: OnceLock::new(),
        }
    }

    /// [`Catalog::new`] with the catalog's table of numbered texts ([`numbered::encode`], made by
    /// a build script of the same messages), deflated (zlib). A catalog with a table is read from
    /// it, by id as by number, so only the English one needs its JSON too (for the ids, and for
    /// the labels that are found by their English text): the others may give an empty `source`.
    /// The table is inflated when the catalog is first read, so a program that embeds many
    /// languages carries each at a fraction of its size and unpacks only the ones it shows.
    pub const fn numbered(id: &'static str, name: &'static str, source: &'static str, packed_table: &'static [u8]) -> Self {
        Self {
            id,
            name,
            source,
            packed_table,
            file: "",
            arrived: OnceLock::new(),
            table: OnceLock::new(),
            messages: OnceLock::new(),
            shown: OnceLock::new(),
            label_ids: OnceLock::new(),
            ids: OnceLock::new(),
            ids_fingerprint: OnceLock::new(),
        }
    }

    /// A language the program leaves out: its texts come from `file` in [`LANGUAGE_FILES`] beside
    /// the page, which the host fetches when the language is chosen and hands to
    /// [`Self::provide`]. Until then [`Locale::for_language`] gives English for it. The name ends
    /// in the start of the SHA-256 of the texts, so it is this version's file and no other's.
    pub const fn fetched(id: &'static str, name: &'static str, file: &'static str) -> Self {
        let mut catalog = Self::new(id, name, "");
        catalog.file = file;
        catalog
    }

    /// The name of the file the host fetches this catalog from; `None` for an embedded one.
    pub fn file(&self) -> Option<&'static str> {
        (!self.file.is_empty()).then_some(self.file)
    }

    /// Whether the catalog's texts are here: embedded, or fetched and provided.
    pub fn is_ready(&self) -> bool {
        self.file.is_empty() || self.arrived.get().is_some()
    }

    /// Take the bytes of the catalog's file ([`Self::file`]): from now on the language reads from
    /// them. Refused, and the language stays unavailable, unless they are exactly the texts the
    /// file is named after. An embedded catalog, or one that has its file, ignores them.
    pub fn provide(&self, packed: &[u8]) -> Result<(), FileRefused> {
        if self.is_ready() {
            return Ok(());
        }
        let mut reading = Vec::new();
        flate2::read::ZlibDecoder::new(packed).take(LARGEST_TABLE).read_to_end(&mut reading).map_err(|_| FileRefused::Broken)?;
        let digest: String = sha2::Sha256::digest(&reading).iter().take(8).map(|byte| format!("{byte:02x}")).collect();
        let named = self.file.strip_suffix(LANGUAGE_FILE_EXTENSION).and_then(|name| name.rsplit_once('-')).map(|(_, digest)| digest);
        if named != Some(digest.as_str()) {
            return Err(FileRefused::OtherVersion);
        }
        let texts = numbered::texts(&reading).ok_or(FileRefused::Broken)?;
        let shown = if texts.iter().flatten().any(|text| bidi::has_rtl(text)) {
            Some(numbered::with_texts(&reading, bidi::visual_template).ok_or(FileRefused::Broken)?)
        } else {
            None
        };
        // Provided twice at once, both are the same texts.
        let _ = self.arrived.set(Arrived { reading, shown });
        Ok(())
    }

    /// The messages in reading order, as the catalog holds them. An invalid catalog is logged and
    /// reads as empty.
    pub fn messages(&'static self) -> &'static Messages {
        self.messages.get_or_init(|| match serde_json::from_str(if self.source.is_empty() { "{}" } else { self.source }) {
            Ok(messages) => messages,
            Err(error) => {
                log::error!("invalid embedded {} message catalog: {error}", self.id);
                Messages::new()
            }
        })
    }

    /// The messages as egui must be given them: right-to-left lines in display order, since egui
    /// has no bidirectional layout (see [`bidi`]). The same map as [`Self::messages`] for every
    /// other catalog.
    fn shown(&'static self) -> &'static Messages {
        let shown = self.shown.get_or_init(|| {
            let messages = self.messages();
            messages
                .values()
                .any(|text| bidi::has_rtl(text))
                .then(|| messages.iter().map(|(id, text)| (id.clone(), bidi::visual_template(text).into_owned())).collect())
        });
        match shown {
            Some(shown) => shown,
            None => self.messages(),
        }
    }

    /// Each message text without a placeholder → the ids that have it, in id order. Ids
    /// under [`READ_BY_ID_ONLY`] are left out.
    fn label_ids(&'static self) -> &'static BTreeMap<&'static str, Vec<&'static str>> {
        self.label_ids.get_or_init(|| {
            let mut ids: BTreeMap<_, Vec<_>> = BTreeMap::new();
            let labels = self.messages().iter().filter(|(id, text)| !text.contains('{') && !is_read_by_id_only(id));
            for (id, text) in labels {
                ids.entry(text.as_str()).or_default().push(id.as_str());
            }
            ids
        })
    }

    /// The ids, sorted by their bytes.
    pub(crate) fn ids(&'static self) -> &'static [&'static str] {
        self.ids.get_or_init(|| self.messages().keys().map(String::as_str).collect())
    }

    /// The [`numbered::fingerprint`] of the ids.
    pub(crate) fn ids_fingerprint(&'static self) -> u32 {
        *self.ids_fingerprint.get_or_init(|| numbered::fingerprint(self.ids().iter().copied()))
    }

    /// The table of numbered texts, inflated the first time it is read; empty when the catalog has
    /// none. A table that does not inflate is logged and reads as empty, so its messages fall back
    /// to English. A fetched catalog's is empty until its file is here.
    fn table(&'static self) -> &'static [u8] {
        if !self.file.is_empty() {
            return self.arrived.get().map_or(&[], |file| file.shown.as_deref().unwrap_or(&file.reading));
        }
        self.table.get_or_init(|| {
            if self.packed_table.is_empty() {
                return Vec::new();
            }
            let mut table = Vec::new();
            match flate2::read::ZlibDecoder::new(self.packed_table).read_to_end(&mut table) {
                Ok(_) => table,
                Err(error) => {
                    log::error!("invalid packed {} message table: {error}", self.id);
                    Vec::new()
                }
            }
        })
    }

    /// The table in reading order: [`Self::table`], but for a fetched right-to-left catalog.
    fn reading_table(&'static self) -> &'static [u8] {
        match self.arrived.get() {
            Some(file) => &file.reading,
            None => self.table(),
        }
    }

    /// The id of `msg`, when it was numbered among this catalog's ids.
    fn id_of(&'static self, msg: Msg) -> Option<&'static str> {
        self.ids().get(msg.place_in(self.ids_fingerprint())?).copied()
    }

    /// The language's own name as the language list draws it.
    pub fn display_name(&self) -> Cow<'static, str> {
        bidi::visual(self.name)
    }
}

/// Id prefixes (ending in `.`) or exact ids of messages the interface reads only by id,
/// never by their English text.
///
/// Their words have a narrower meaning than the same English label elsewhere: the weld
/// panel's "Fillet" is a fillet weld, its "Arc" a welding arc (#24054), `ui.fit_close` is
/// a hole clearance fit rather than a Close button, `ui.cell_grid.web` is cell wall width
/// rather than the Web command, `ui.properties.frame` / `render.stage_frame` are coordinate
/// or stage frames rather than camera framing, `ui.tab_slot.layout` / `ui.drawing_panel.layout`
/// are sub-section layouts rather than the Layout tab, `update.button` is the app updater
/// rather than a document update action, `ui.sheet_jog.measure` (how a jog's offset is
/// measured) and `ui.model_gdt.measure` (what a model dimension measures) are rows of their
/// dialogs rather than the Measure command (#28027), and the joint plate's and its fabrication
/// rules' words are read by id only so its "Arc" (a plate outline) doesn't replace shared
/// labels (#21885).
const READ_BY_ID_ONLY: &[&str] = &[
    "ui.joint_plate_title",
    "ui.joint_plate.",
    "ui.joint_rules.",
    "ui.weld.",
    "ui.fit_close",
    "ui.fit_normal",
    "ui.cell_grid.web",
    "ui.properties.frame",
    "ui.sheet_jog.measure",
    "ui.model_gdt.measure",
    "render.stage_frame",
    "ui.tab_slot.layout",
    "ui.drawing_panel.layout",
    "update.button",
];

fn is_read_by_id_only(id: &str) -> bool {
    READ_BY_ID_ONLY.iter().any(|entry| if entry.ends_with('.') { id.starts_with(entry) } else { id == *entry })
}

/// The installed catalogs, and the English one among them.
struct Installed {
    locales: &'static [&'static Catalog],
    english: &'static Catalog,
}

static INSTALLED: OnceLock<Installed> = OnceLock::new();

/// English when none is installed: no messages, so every id reads as itself.
static NO_MESSAGES: Catalog = Catalog::new(ENGLISH_ID, "English", "{}");

/// Install the host's catalogs, once per process, before the first message is read. English (the
/// catalog with the id `en`) is the fallback; list it first. Installing the same list again does
/// nothing; a different list is ignored and logged.
pub fn install(locales: &'static [&'static Catalog]) {
    let english = match locales.iter().copied().find(|catalog| catalog.id == ENGLISH_ID) {
        Some(english) => english,
        None => {
            log::warn!("the installed message catalogs have no `{ENGLISH_ID}` catalog: untranslated ids read as themselves");
            &NO_MESSAGES
        }
    };
    if let Err(ignored) = INSTALLED.set(Installed { locales, english })
        && let Some(installed) = INSTALLED.get()
        && !same_catalogs(installed.locales, ignored.locales)
    {
        log::warn!("message catalogs are already installed: a second, different list is ignored");
    }
}

fn same_catalogs(a: &[&Catalog], b: &[&Catalog]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| std::ptr::eq(*a, *b))
}

/// The installed catalogs, in the host's order (none before [`install`]).
pub fn locales() -> &'static [&'static Catalog] {
    INSTALLED.get().map_or(&[], |installed| installed.locales)
}

fn english() -> &'static Catalog {
    INSTALLED.get().map_or(&NO_MESSAGES, |installed| installed.english)
}

pub fn is_supported(id: &str) -> bool {
    let id = normalize_legacy_id(id.trim()).replace('_', "-");
    locales().iter().any(|catalog| catalog.id.eq_ignore_ascii_case(&id))
}

/// Normalizes legacy ISO 639-1 Hebrew codes (`iw`, `iw-IL`, `iw_IL`) to modern `he` tags.
fn normalize_legacy_id(tag: &str) -> Cow<'_, str> {
    if tag.eq_ignore_ascii_case("iw") {
        Cow::Borrowed("he")
    } else if tag.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("iw"))
        && tag.as_bytes().get(2).is_some_and(|b| matches!(b, b'-' | b'_'))
        && let Some(rest) = tag.get(2..)
    {
        Cow::Owned(format!("he{rest}"))
    } else {
        Cow::Borrowed(tag)
    }
}

/// The `language` preference value that follows the system (#10138). Not a catalog id: it
/// resolves through [`system_language`] wherever a catalog is needed.
pub const SYSTEM: &str = "system";

/// Catalogs that are only used when chosen in the preferences, never from the system's language:
/// Serbian in Latin script, so a system set to `sr-Latn-RS` keeps the Cyrillic `sr` it always had.
const CHOSEN_BY_HAND: &[&str] = &["sr-Latn"];

/// Catalogs whose script has no bundled font in the web build yet: on `wasm32`, both system
/// matching and lookup fall back to English so the interface never draws empty boxes.
const NO_WEB_FONT: &[&str] = &["hi"];

/// Match the system's preferred locale tags against the catalogs: the exact tag first
/// (`zh-TW`, `pt-BR`, `en-GB`), then the tag's base language (`zh-CN` → `zh`, `de-AT` → `de`),
/// then English. Legacy `iw` tags resolve as Hebrew (`he`), and a Chinese tag goes by its script
/// or region instead ([`chinese_catalog`]). Tags come in the system's order of preference; the
/// first one that matches wins.
/// A catalog in [`CHOSEN_BY_HAND`] is never picked from the system's tags.
/// On the web (`wasm32`), a catalog in [`NO_WEB_FONT`] is skipped so browsers stay on English.
pub fn match_system_tags(tags: &[String]) -> &'static str {
    match_system_tags_for(tags, cfg!(target_arch = "wasm32"))
}

fn match_system_tags_for(tags: &[String], web: bool) -> &'static str {
    let allowed = |id: &str| !(web && NO_WEB_FONT.contains(&id));
    for tag in tags {
        let tag = normalize_legacy_id(tag.trim()).replace('_', "-");
        if let Some(catalog) = chinese_catalog(&tag) {
            return catalog;
        }
        if let Some(catalog) =
            locales().iter().find(|catalog| catalog.id.eq_ignore_ascii_case(&tag) && !CHOSEN_BY_HAND.contains(&catalog.id) && allowed(catalog.id))
        {
            return catalog.id;
        }
        let base = tag.split('-').next().unwrap_or(&tag);
        if let Some(catalog) = locales().iter().find(|catalog| catalog.id.eq_ignore_ascii_case(base) && allowed(catalog.id)) {
            return catalog.id;
        }
    }
    ENGLISH_ID
}

/// The catalog for a Chinese tag (#10306): by its script when it has one (`Hant` → `zh-TW`,
/// `Hans` → `zh`), else by its region (`TW`, `HK` and `MO` use Traditional characters, so
/// `zh-TW`; any other region, or none, `zh`). macOS lists its languages with a script
/// (`zh-Hant-TW`), which no catalog matches exactly, and the base `zh` is Simplified.
fn chinese_catalog(tag: &str) -> Option<&'static str> {
    let mut parts = tag.split('-');
    if !parts.next().is_some_and(|base| base.eq_ignore_ascii_case("zh")) {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    let traditional = match rest.iter().find(|part| part.len() == 4) {
        Some(script) => script.eq_ignore_ascii_case("Hant"),
        None => rest.iter().any(|part| ["TW", "HK", "MO"].iter().any(|region| part.eq_ignore_ascii_case(region))),
    };
    let id = if traditional { "zh-TW" } else { "zh" };
    locales().iter().find(|catalog| catalog.id == id).map(|catalog| catalog.id)
}

/// The catalog id the system asks for, read once per process after [`install`]: the OS locale on
/// desktop (Windows, macOS, Linux/BSD) and `navigator.languages` in the browser. English before
/// anything is installed.
pub fn system_language() -> &'static str {
    if INSTALLED.get().is_none() {
        return ENGLISH_ID;
    }
    SYSTEM_LANGUAGE.get_or_init(|| {
        // Tests read the same words on every PC, whatever its language.
        if cfg!(test) { ENGLISH_ID } else { match_system_tags(&sys_locale::get_locales().collect::<Vec<_>>()) }
    })
}

static SYSTEM_LANGUAGE: OnceLock<&'static str> = OnceLock::new();

/// The system's own locale tag, as the OS gives it (`en-AU`, `en_AU.UTF-8`; `navigator.language` in
/// the browser), for what follows the region rather than the language, such as how a date is
/// written. `None` when the system gives none.
pub fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// `cfg!(test)` for the tests outside this crate, which link it without that: their harness
/// calls this first, so the system language reads as English on every PC.
pub fn pin_system_language() {
    let _ = SYSTEM_LANGUAGE.set(ENGLISH_ID);
}

/// The catalog id a `language` preference resolves to: the saved choice, or the system's for
/// [`SYSTEM`]; English while the choice's file isn't here ([`Locale::for_language`]). For callers that need the id as text (font fallbacks), not a [`Locale`].
pub fn effective_language(preference: &str) -> &'static str {
    Locale::for_language(preference).0.id
}

/// Immutable locale reference. Catalogs parse once; lookups are logarithmic.
#[derive(Clone, Copy)]
pub struct Locale(&'static Catalog);

impl Locale {
    /// A locale reading `catalog`, with English as its fallback.
    pub const fn new(catalog: &'static Catalog) -> Self {
        Self(catalog)
    }

    /// The locale for a `language` preference; English while its catalog's file isn't here
    /// ([`Catalog::is_ready`]), so everything that goes by the language in use, right-to-left
    /// layout and fonts among it, changes together when the file arrives.
    pub fn for_language(id: &str) -> Self {
        let chosen = Self::chosen(id);
        if chosen.0.is_ready() { chosen } else { Self(english()) }
    }

    /// The locale a `language` preference names, also while its catalog's file isn't here: to show
    /// which language is chosen, and to fetch its file.
    pub fn chosen(id: &str) -> Self {
        let id = if id == SYSTEM { system_language().to_string() } else { normalize_legacy_id(id.trim()).replace('_', "-") };
        let catalog = locales().iter().copied().find(|catalog| catalog.id.eq_ignore_ascii_case(&id)).unwrap_or_else(english);
        if cfg!(target_arch = "wasm32") && NO_WEB_FONT.contains(&catalog.id) {
            return Self(english());
        }
        Self(catalog)
    }

    /// The catalog this locale reads.
    pub fn catalog(self) -> &'static Catalog {
        self.0
    }

    pub fn name(self) -> &'static str {
        self.0.name
    }

    /// The language's own name as the language list draws it.
    pub fn display_name(self) -> Cow<'static, str> {
        self.0.display_name()
    }

    /// This catalog's own text for `id`, as it is shown: from its table when it has one, else from
    /// its JSON. No fall back to English.
    fn own(self, id: &str) -> Option<&'static str> {
        if self.0.packed_table.is_empty() && self.0.file.is_empty() {
            return self.0.shown().get(id).map(String::as_str);
        }
        numbered::lookup(self.0.table(), Msg::of(id)?)
    }

    /// The message with the id `id` in reading order, as the catalog holds it, in this language
    /// only: `None` when the language lacks it. What a design stores, where [`Self::text`] is what
    /// egui draws (right-to-left lines in display order). A catalog that embeds its JSON reads it;
    /// one that left it out (a release build) reads its table, which holds reading order for every
    /// language but a right-to-left one, so those must embed their JSON. A fetched catalog's file
    /// holds reading order for every language.
    pub fn reading(self, id: &str) -> Option<&'static str> {
        if !self.0.source.is_empty() {
            return self.0.messages().get(id).map(String::as_str);
        }
        numbered::lookup(self.0.reading_table(), Msg::of(id)?)
    }

    /// The message with the id `id`: in this language, then in English, then the id itself. For
    /// an id built at run time; one written in the code is `tr!("id")`, which checks it.
    pub fn text(self, id: &str) -> &str {
        self.own(id).or_else(|| english().messages().get(id).map(String::as_str)).unwrap_or(id)
    }

    /// Translate source labels from engine/UI tables, preserving unknown labels.
    /// Also accepts stable IDs while table helpers migrate away from source text.
    pub fn label(self, label: &str) -> &str {
        let english = english();
        // Stable IDs are authoritative. An untranslated legacy ID identical to its
        // English caption can still use another translated ID for that source label.
        if english.messages().get(label).is_some_and(|text| text != label || self.own(label).is_some()) {
            return self.text(label);
        }
        if let Some(candidates) = english.label_ids().get(label) {
            // Preserve the old last-ID preference among available translations. A new
            // English-only alias must not hide a translation that already exists here.
            if let Some(text) = candidates.iter().rev().find_map(|id| self.own(id)) {
                return text;
            }
            if let Some(id) = candidates.last() {
                return self.text(id);
            }
        }
        self.text(label)
    }

    /// A command's label in this language, from the command's own entry: `cmd.<id>`, or
    /// `cmd.<id with its dots as underscores>` as most entries are named. Several entries
    /// can share one English text ("Export" is the Export command, the start page's button
    /// and two of Preferences'), and [`Self::label`] cannot tell which is meant.
    ///
    /// `label` is the English text the caller has for the command. The own entry is taken
    /// only where its English text is that label: a label a command shows in place of its
    /// own, an id that is no command's and a language without the own entry are translated
    /// as any label is ([`Self::label`]).
    pub fn command<'a>(self, id: &str, label: &'a str) -> &'a str {
        let english = english().messages();
        for key in [format!("cmd.{id}"), format!("cmd.{}", id.replace('.', "_"))] {
            if english.get(&key).is_some_and(|text| text == label) {
                if let Some(text) = self.own(&key) {
                    return text;
                }
                break;
            }
        }
        self.label(label)
    }

    pub fn format(self, id: &str, args: &[(&str, &str)]) -> String {
        interpolate(self.text(id), args)
    }

    /// The message `msg` in this language: what `tr!(locale, "id")` calls.
    pub fn tr(self, msg: Msg) -> &'static str {
        self.message(msg)
    }

    /// A message with its placeholders' values (`msg!("id", name = value)`), in this language.
    pub fn fill<const N: usize>(self, filled: Filled<'_, N>) -> String {
        filled.fill_in(self)
    }

    /// The message `msg` in this language, then in English, then its id, as [`Self::text`] gives.
    ///
    /// A catalog with a table is read from it. One without (`Catalog::new`, another host's) is
    /// read by the id, which the English catalog's ids give back from the place; so is a message
    /// no table has, which reads as its id. A message numbered among other ids than the installed
    /// English catalog's, or read before any is installed, reads as the id the macro kept.
    pub fn message(self, msg: Msg) -> &'static str {
        if let Some(text) = numbered::lookup(self.0.table(), msg).or_else(|| numbered::lookup(english().table(), msg)) {
            return text;
        }
        match english().id_of(msg) {
            Some(id) => self.text(id),
            None => msg.unread(),
        }
    }
}

/// One-pass substitution: argument values are literal, even when they contain braces.
/// Missing arguments remain visible rather than crashing or silently removing text.
pub(crate) fn interpolate(template: &str, args: &[(&str, &str)]) -> String {
    let mut output = String::with_capacity(template.len());
    let mut remaining = template;
    while let Some((before, after)) = remaining.split_once('{') {
        output.push_str(before);
        let Some((name, rest)) = after.split_once('}') else {
            output.push('{');
            output.push_str(after);
            return output;
        };
        if let Some((_, value)) = args.iter().find(|(key, _)| *key == name) {
            output.push_str(value);
        } else {
            output.push('{');
            output.push_str(name);
            output.push('}');
        }
        remaining = rest;
    }
    output.push_str(remaining);
    output
}

thread_local! {
    // Helpers without an app reference share a render scope. Nested renders restore
    // their caller's locale; no owned language strings or persistent global setting.
    // `None` is English.
    static CURRENT: Cell<Option<Locale>> = const { Cell::new(None) };
    /// Theme-authored language maps are already resolved and are not catalog source labels.
    static RESOLVED_LABELS: Cell<bool> = const { Cell::new(false) };
}

/// This thread's locale (English outside any [`scope`]).
pub fn locale() -> Locale {
    CURRENT.with(Cell::get).unwrap_or_else(|| Locale(english()))
}

#[must_use]
pub struct ResolvedLabels {
    previous: bool,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

/// Shared controls can render supplied translations verbatim while retaining catalog messages.
pub fn resolved_labels() -> ResolvedLabels {
    label_scope(true)
}

/// Whether this thread is in a [`resolved_labels`] scope, where [`tr_label`] and [`tr_command`]
/// give their labels back unchanged: a cache of translated labels keys on it with [`language`].
pub fn labels_resolved() -> bool {
    RESOLVED_LABELS.with(Cell::get)
}

/// Restore catalog lookup for content embedded in a surface with pretranslated labels.
pub fn catalog_labels() -> ResolvedLabels {
    label_scope(false)
}

fn label_scope(resolved: bool) -> ResolvedLabels {
    let previous = RESOLVED_LABELS.with(|labels| labels.replace(resolved));
    ResolvedLabels { previous, _thread: std::marker::PhantomData }
}

impl Drop for ResolvedLabels {
    fn drop(&mut self) {
        RESOLVED_LABELS.with(|labels| labels.set(self.previous));
    }
}

#[must_use]
pub struct LanguageScope {
    previous: Option<Locale>,
    // Drop on the thread where the scope was entered.
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

pub fn scope(id: &str) -> LanguageScope {
    let previous = CURRENT.with(|current| current.replace(Some(Locale::for_language(id))));
    LanguageScope { previous, _thread: std::marker::PhantomData }
}

impl Drop for LanguageScope {
    fn drop(&mut self) {
        CURRENT.with(|current| current.set(self.previous));
    }
}

/// This thread's language, to carry into a worker thread with [`scope`].
pub fn language() -> &'static str {
    locale().0.id
}

/// The message `msg` (from `msg!`; `tr!("id")` says both) in this thread's language.
///
/// It also still takes an id as a string, `tr("ui.x")`, as it did before `tr!`, so a branch
/// written then keeps compiling once it takes in `main`; see [`Key`]. New code writes `tr!`
/// (`cargo xtask ui-text-ids` fails a pull request that adds a string-key call).
pub fn tr<'a>(msg: impl Key<'a>) -> &'a str {
    msg.read(locale())
}

/// What [`tr`] and the app's `tr` take: a checked [`Msg`], or, for code written before `tr!`, an
/// id as a string, read as [`tr_by_id`] reads it (this language, then English, then the id), so
/// both find the same text in every build, a release's table-only catalogs included.
///
/// Only for branches started before `tr!`: new code writes `tr!("id")`, or `tr_by_id` for an id
/// built at run time, and `cargo xtask ui-text-ids` fails a pull request that adds a string-key
/// call. Not `#[deprecated]`, since `clippy -D warnings` would make that the same build error.
#[doc(hidden)]
pub trait Key<'a> {
    fn read(self, locale: Locale) -> &'a str;
}

impl<'a> Key<'a> for Msg {
    fn read(self, locale: Locale) -> &'a str {
        locale.message(self)
    }
}

impl<'a> Key<'a> for &'a str {
    fn read(self, locale: Locale) -> &'a str {
        locale.text(self)
    }
}

impl<'a> Key<'a> for &'a String {
    fn read(self, locale: Locale) -> &'a str {
        locale.text(self)
    }
}

/// The message with the id `id` in this thread's language, for an id built at run time. An id
/// written in the code is `tr!("id")`, which checks it against the English catalog.
pub fn tr_by_id(id: &str) -> &str {
    locale().text(id)
}

pub fn tr_label(label: &str) -> &str {
    if RESOLVED_LABELS.with(Cell::get) { label } else { locale().label(label) }
}

/// The label of the command `id` in this thread's language ([`Locale::command`]).
pub fn tr_command<'a>(id: &str, label: &'a str) -> &'a str {
    if RESOLVED_LABELS.with(Cell::get) { label } else { locale().command(id, label) }
}

/// Every English catalog entry `(id, text)`, for Preferences search to match a translation
/// back to the words it was written in.
pub fn each_english_message(mut f: impl FnMut(&str, &str)) {
    for (id, text) in english().messages() {
        f(id, text);
    }
}

pub fn format(id: &str, args: &[(&str, &str)]) -> String {
    locale().format(id, args)
}

/// Format a shared message in the current language, with embedded English for headless hosts.
pub fn format_with_shared_english(id: &str, args: &[(&str, &str)]) -> String {
    static SHARED: Catalog = Catalog::new(ENGLISH_ID, "English", SHARED_ENGLISH);
    let text = tr_by_id(id);
    let template = if text == id { SHARED.messages().get(id).map_or(id, String::as_str) } else { text };
    interpolate(template, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    static ENGLISH: Catalog = Catalog::new(
        "en",
        "English",
        r#"{"ui.cancel":"Cancel","ui.open":"Open","Pitch":"Pitch","coupling.pitch":"Pitch","ui.profile":"Profile",
            "dialog.selected_count":"↖ {count} selected","ui.only_english":"Only in English"}"#,
    );
    static GERMAN: Catalog =
        Catalog::new("de", "Deutsch", r#"{"ui.cancel":"Abbrechen","ui.profile":"Profil","dialog.selected_count":"{count} ausgewählt"}"#);
    static JAPANESE: Catalog = Catalog::new("ja", "日本語", r#"{"document.save_changes":"{name} への変更を保存しますか？"}"#);
    static HEBREW: Catalog = Catalog::new("he", "עברית", r#"{"ui.cancel":"ביטול חלון"}"#);
    static HINDI: Catalog = Catalog::new("hi", "हिन्दी", r#"{"ui.cancel":"रद्द करें"}"#);
    /// Left out of the program, and its file never comes.
    static KOREAN: Catalog = Catalog::fetched("ko", "한국어", "ko-0000000000000000.lang");
    static CHINESE: Catalog = Catalog::new("zh", "中文", "{}");
    static CHINESE_TRADITIONAL: Catalog = Catalog::new("zh-TW", "繁體中文", "{}");
    static LOCALES: &[&Catalog] = &[&ENGLISH, &GERMAN, &JAPANESE, &HEBREW, &HINDI, &KOREAN, &CHINESE, &CHINESE_TRADITIONAL];

    fn installed() {
        install(LOCALES);
    }

    fn deflated(bytes: &[u8]) -> &'static [u8] {
        let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut packer, bytes).unwrap();
        Box::leak(packer.finish().unwrap().into_boxed_slice())
    }

    /// A catalog with only a deflated table, as the app embeds all but English, reads its texts
    /// from it by id and by number, and English where the table lacks one.
    #[test]
    fn a_catalog_reads_its_deflated_table() {
        installed();
        let ja = |id: &str| match id {
            "ui.cancel" => Some("キャンセル"),
            "dialog.selected_count" => Some("{count} 件を選択"),
            _ => None,
        };
        let table = numbered::encode(ENGLISH.ids(), ja).unwrap();
        let catalog: &'static Catalog = Box::leak(Box::new(Catalog::numbered("ja", "日本語", "", deflated(&table))));
        let ja = Locale::new(catalog);
        assert_eq!(ja.text("ui.cancel"), "キャンセル");
        assert_eq!(ja.tr(Msg::of("ui.cancel").unwrap()), "キャンセル");
        assert_eq!(ja.fill(Filled::checked(Msg::of("dialog.selected_count").unwrap(), [("count", "2")])), "2 件を選択");
        assert_eq!(ja.text("ui.open"), "Open");
    }

    /// Bytes that are no zlib stream, or one cut short, read as no table: English, never a panic.
    #[test]
    fn a_broken_deflated_table_reads_as_english() {
        installed();
        let table = numbered::encode(ENGLISH.ids(), |id| (id == "ui.cancel").then_some("Abbrechen")).unwrap();
        let whole = deflated(&table);
        for broken in [&b"not a zlib stream"[..], &whole[..whole.len() / 2], &[0xff; 4]] {
            let catalog: &'static Catalog = Box::leak(Box::new(Catalog::numbered("de", "Deutsch", "", broken)));
            let de = Locale::new(catalog);
            assert_eq!(de.text("ui.cancel"), "Cancel");
            assert_eq!(de.tr(Msg::of("ui.cancel").unwrap()), "Cancel");
        }
    }

    /// A language file's name and bytes, as the build writes them (crates/ui-egui/catalogs.rs).
    fn language_file(id: &str, texts: &[(&str, &str)]) -> (&'static str, &'static [u8]) {
        let table = numbered::encode(ENGLISH.ids(), |id| texts.iter().find(|(key, _)| *key == id).map(|(_, text)| *text)).unwrap();
        let digest: String = sha2::Sha256::digest(&table).iter().take(8).map(|byte| format!("{byte:02x}")).collect();
        (Box::leak(format!("{id}-{digest}{LANGUAGE_FILE_EXTENSION}").into_boxed_str()), deflated(&table))
    }

    fn fetched(id: &'static str, file: &'static str) -> &'static Catalog {
        Box::leak(Box::new(Catalog::fetched(id, "Test", file)))
    }

    /// A catalog the program leaves out reads as English until its file is provided, then by id
    /// and by number as an embedded one does, with English where it lacks a text.
    #[test]
    fn a_fetched_catalog_reads_english_until_its_file_is_here() {
        installed();
        let (file, bytes) = language_file("de", &[("ui.cancel", "Abbrechen")]);
        let catalog = fetched("de", file);
        let de = Locale::new(catalog);
        let cancel = Msg::of("ui.cancel").unwrap();
        assert_eq!(catalog.file(), Some(file));
        assert!(!catalog.is_ready());
        assert_eq!((de.text("ui.cancel"), de.tr(cancel), de.reading("ui.cancel")), ("Cancel", "Cancel", None));
        assert_eq!(catalog.provide(bytes), Ok(()));
        assert!(catalog.is_ready());
        assert_eq!((de.text("ui.cancel"), de.tr(cancel), de.reading("ui.cancel")), ("Abbrechen", "Abbrechen", Some("Abbrechen")));
        assert_eq!(de.text("ui.open"), "Open");
        // An embedded catalog has no file and is always there.
        assert!(GERMAN.is_ready() && GERMAN.file().is_none());
    }

    /// A file of another version of the app, one cut short and one that is something else (a
    /// server's own page for a missing file) are refused: the language stays English, and the
    /// right file is still taken afterwards.
    #[test]
    fn a_language_file_of_another_version_is_refused() {
        installed();
        let (file, bytes) = language_file("de", &[("ui.cancel", "Abbrechen")]);
        let (_, other) = language_file("de", &[("ui.cancel", "Abbruch")]);
        let catalog = fetched("de", file);
        assert_eq!(catalog.provide(other), Err(FileRefused::OtherVersion));
        assert_eq!(catalog.provide(b"<!DOCTYPE html>"), Err(FileRefused::Broken));
        for cut in 0..bytes.len() / 2 {
            assert!(catalog.provide(&bytes[..cut]).is_err(), "{cut} of {} bytes", bytes.len());
        }
        assert!(!catalog.is_ready());
        assert_eq!(Locale::new(catalog).text("ui.cancel"), "Cancel");
        assert_eq!(catalog.provide(bytes), Ok(()));
        assert_eq!(Locale::new(catalog).text("ui.cancel"), "Abbrechen");
    }

    /// A right-to-left language's file holds reading order, which a design stores; the interface
    /// gets display order, as from an embedded catalog.
    #[test]
    fn a_fetched_right_to_left_catalog_is_shown_in_display_order() {
        installed();
        let text = "ביטול חלון";
        let (file, bytes) = language_file("he", &[("ui.cancel", text), ("ui.open", "")]);
        let catalog = fetched("he", file);
        catalog.provide(bytes).unwrap();
        let he = Locale::new(catalog);
        assert_eq!(he.text("ui.cancel"), bidi::visual_template(text));
        assert_eq!(he.reading("ui.cancel"), Some(text));
        assert_eq!(he.text("ui.open"), "");
        assert_eq!(he.text("ui.profile"), "Profile");
    }

    #[test]
    fn installed_catalogs_are_looked_up_by_id() {
        installed();
        assert_eq!(locales().len(), LOCALES.len());
        assert!(is_supported("de"));
        assert!(!is_supported("fr"));
        assert!(!is_supported(SYSTEM));
        assert_eq!(Locale::for_language("de").name(), "Deutsch");
        assert_eq!(Locale::for_language("de").text("ui.cancel"), "Abbrechen");
        assert_eq!(Locale::for_language("ja").name(), "日本語");
        assert_eq!(effective_language("de"), "de");
        assert_eq!(effective_language(SYSTEM), "en", "tests take English as the system language");
        // Installing the same list again changes nothing.
        installed();
        assert_eq!(Locale::for_language("de").text("ui.cancel"), "Abbrechen");
    }

    /// A chosen language whose file isn't here is English for everything that asks which language
    /// is in use, and still itself where the choice is shown.
    #[test]
    fn a_language_without_its_file_is_english_but_stays_chosen() {
        installed();
        assert_eq!(effective_language("ko"), "en");
        assert_eq!(Locale::for_language("ko").name(), "English");
        assert_eq!(Locale::chosen("ko").name(), "한국어");
        assert!(is_supported("ko"));
        let _ko = scope("ko");
        assert_eq!(language(), "en");
    }

    #[test]
    fn catalog_validation_accepts_the_same_regional_ids_as_lookup() {
        installed();
        for id in ["zh-TW", "zh_TW", " ZH_tw "] {
            assert_eq!(Locale::for_language(id).catalog().id, "zh-TW", "{id}");
            assert!(is_supported(id), "{id}");
        }
        assert!(!is_supported("zh_XX"));
        assert!(!is_supported(SYSTEM));
    }

    #[test]
    fn a_missing_translation_falls_back_to_english_and_an_unknown_language_reads_english() {
        installed();
        assert_eq!(Locale::for_language("de").text("ui.open"), "Open");
        assert_eq!(Locale::for_language("fr").name(), "English");
        assert_eq!(Locale::for_language("fr").text("ui.cancel"), "Cancel");
    }

    #[test]
    fn a_missing_id_reads_as_itself() {
        installed();
        assert_eq!(Locale::for_language("de").text("ui.no_such_message"), "ui.no_such_message");
        assert_eq!(Locale::for_language("de").label("original unknown caption"), "original unknown caption");
        assert_eq!(tr_by_id("ui.no_such_message"), "ui.no_such_message");
    }

    /// Catalogs without tables (another host's, made with `Catalog::new`) answer a numbered
    /// message as they answer its id.
    #[test]
    fn a_numbered_message_reads_from_catalogs_without_tables() {
        installed();
        let de = Locale::for_language("de");
        let msg = |id| Msg::of(id).unwrap();
        assert_eq!(de.tr(msg("ui.cancel")), "Abbrechen");
        assert_eq!(de.tr(msg("ui.only_english")), "Only in English");
        assert_eq!(de.fill(Filled::checked(msg("dialog.selected_count"), [("count", "2")])), "2 ausgewählt");
        assert!(Msg::of("ui.no_such_message").is_none());
        // Numbered among other ids: nothing says which message it is but the id the build kept.
        assert_eq!(de.tr(Msg::checked(0, 1, "ui.kept")), "ui.kept");
        assert_eq!(de.tr(Msg::checked(0, 1, "")), "");
    }

    #[test]
    fn templates_allow_reordering_and_literal_braces_in_values() {
        installed();
        assert_eq!(interpolate("{second} then {first}", &[("first", "{second}"), ("second", "B")]), "B then {second}");
        assert_eq!(interpolate("{missing} / {", &[]), "{missing} / {");
        assert_eq!(Locale::for_language("ja").format("document.save_changes", &[("name", "My {design}")]), "My {design} への変更を保存しますか？");
        assert_eq!(Locale::for_language("en").format("dialog.selected_count", &[("count", "2")]), "↖ 2 selected");
    }

    #[test]
    fn labels_resolve_by_english_text_or_id() {
        installed();
        let de = Locale::for_language("de");
        assert_eq!(de.label("Profile"), "Profil", "by its English text");
        assert_eq!(de.label("ui.profile"), "Profil", "by its id");
        static LEGACY: Catalog = Catalog::new("test-legacy", "Test", r#"{"Pitch":"legacy pitch"}"#);
        static ALIAS: Catalog = Catalog::new("test-alias", "Test", r#"{"coupling.pitch":"mechanical pitch"}"#);
        let legacy = Locale::new(&LEGACY);
        assert_eq!(legacy.label("Pitch"), "legacy pitch");
        assert_eq!(legacy.label("coupling.pitch"), "Pitch");
        let alias = Locale::new(&ALIAS);
        assert_eq!(alias.label("Pitch"), "mechanical pitch");
        assert_eq!(alias.label("coupling.pitch"), "mechanical pitch");
    }

    #[test]
    fn scopes_restore_the_previous_language_and_resolved_labels_are_verbatim() {
        installed();
        assert_eq!(language(), "en");
        {
            let _de = scope("de");
            assert_eq!(language(), "de");
            assert_eq!(tr_by_id("ui.cancel"), "Abbrechen");
            assert_eq!(tr_label("Profile"), "Profil");
            {
                let _labels = resolved_labels();
                assert_eq!(tr_label("Profile"), "Profile");
                assert_eq!(tr_by_id("ui.cancel"), "Abbrechen", "stable catalog messages remain translated");
            }
            assert_eq!(tr_label("Profile"), "Profil");
            {
                let _ja = scope("ja");
                assert_eq!(language(), "ja");
            }
            assert_eq!(language(), "de");
            assert_eq!(format("dialog.selected_count", &[("count", "3")]), "3 ausgewählt");
        }
        assert_eq!(language(), "en");
        assert_eq!(tr_by_id("ui.cancel"), "Cancel");
    }

    #[test]
    fn right_to_left_messages_come_back_in_display_order() {
        installed();
        assert_eq!(Locale::for_language("he").text("ui.cancel"), bidi::visual_template("ביטול חלון"));
        assert_ne!(Locale::for_language("he").text("ui.cancel"), "ביטול חלון");
    }

    #[test]
    fn system_tags_match_the_installed_catalogs() {
        installed();
        let tags = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(match_system_tags(&tags(&["de-AT"])), "de");
        assert_eq!(match_system_tags(&tags(&["zh-Hant-TW"])), "zh-TW");
        assert_eq!(match_system_tags(&tags(&["zh-CN"])), "zh");
        assert_eq!(match_system_tags(&tags(&["xx-YY", "ja"])), "ja");
        assert_eq!(match_system_tags(&tags(&["iw"])), "he");
        assert_eq!(match_system_tags(&tags(&["iw-IL"])), "he");
        assert_eq!(match_system_tags(&tags(&["iw_IL"])), "he");
        assert_eq!(match_system_tags(&tags(&["fr-FR"])), "en", "no catalog: English");
        assert!(is_supported("he"));
        assert!(is_supported("iw"));
        assert_eq!(Locale::for_language("iw").catalog().id, "he");
        assert_eq!(Locale::for_language("iw_IL").catalog().id, "en");
        assert_eq!(match_system_tags_for(&tags(&["hi-IN"]), false), "hi");
        assert_eq!(match_system_tags_for(&tags(&["hi"]), false), "hi");
        assert_eq!(match_system_tags_for(&tags(&["hi-IN"]), true), "en", "web has no Devanagari font yet");
        assert_eq!(match_system_tags_for(&tags(&["hi"]), true), "en", "web has no Devanagari font yet");
        assert_eq!(match_system_tags_for(&tags(&["hi-IN", "de-DE"]), true), "de", "web falls through to the next supported tag");
    }

    #[test]
    fn english_messages_are_listed() {
        installed();
        let mut ids = Vec::new();
        each_english_message(|id, _| ids.push(id.to_string()));
        assert!(ids.iter().any(|id| id == "ui.cancel"));
        assert_eq!(ids.len(), ENGLISH.messages().len());
    }

    /// `SHARED` lists every file of `locales/` once, sorted, each a catalogue of texts, so a host
    /// merging it misses no language the shared crates have.
    #[test]
    fn shared_lists_every_shared_catalogue() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.path().file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")).map(str::to_owned))
            .collect();
        files.sort();
        let listed: Vec<String> = SHARED.iter().map(|(id, _)| (*id).to_owned()).collect();
        let mut sorted = listed.clone();
        sorted.sort();
        assert_eq!(listed, sorted, "SHARED is sorted by language id");
        assert_eq!(listed, files, "SHARED lists every file of locales/ and only those");
        for (id, json) in SHARED {
            let messages: Messages = serde_json::from_str(json).unwrap_or_else(|e| panic!("locales/{id}.json: {e}"));
            assert!(!messages.is_empty(), "locales/{id}.json has messages");
            assert_eq!(std::fs::read_to_string(dir.join(format!("{id}.json"))).unwrap().replace("\r\n", "\n"), json.replace("\r\n", "\n"));
        }
        assert_eq!(shared_catalogue("en"), Some(SHARED_ENGLISH));
        assert_eq!(shared_catalogue("xx"), None);
    }

    /// Merging keeps the host's own text for an id both have, and names it.
    #[test]
    fn merge_shared_adds_the_shared_messages_and_names_the_repeats() {
        let english: Messages = serde_json::from_str(SHARED_ENGLISH).unwrap();
        let (repeated, _) = english.iter().next().unwrap();
        let mut host = Messages::from([(repeated.clone(), "the host's".to_owned()), ("host.own".to_owned(), "Own".to_owned())]);
        assert_eq!(merge_shared("en", &mut host), vec![repeated.clone()]);
        assert_eq!(host[repeated], "the host's");
        assert_eq!(host.len(), english.len() + 1);
        let mut none = Messages::new();
        assert!(merge_shared("xx", &mut none).is_empty() && none.is_empty());
    }
}
