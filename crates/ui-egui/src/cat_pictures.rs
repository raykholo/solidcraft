//! The cat's larger pictures: inside the program, except in SolidCat's browser build. There they are
//! files beside the page, fetched after the first frame, so the program is smaller and nothing waits
//! for them: until a picture is here, whatever shows it does without.
//!
//! The program still knows exactly which pictures are its own. The build writes each one's SHA-256
//! into the program ([`PICTURES`], build.rs), and bytes that don't have it are refused, so a picture
//! from beside the page is as surely the build's own as one compiled in.
//!
//! What shows a picture asks for it ([`ask`]) and takes it when it is here ([`bytes`]). The page
//! fetches what was asked for ([`take_wanted`]) and hands in what came ([`arrived`]). One that failed
//! is asked for again when the person comes back to the window ([`came_back`]), and not before.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

/// One picture of the build.
pub struct Picture {
    /// Its file name in the repository, which is what the code calls it.
    pub name: &'static str,
    /// Where the browser build has it, from the page's folder: its name with its hash.
    pub file: &'static str,
    /// Lower-case hex SHA-256 of its bytes.
    pub sha256: &'static str,
    pub size: usize,
    /// Its bytes, in the builds that have them inside.
    inside: Option<&'static [u8]>,
}

// `BESIDE`, whether this build has the pictures beside the page, and `PICTURES` (build.rs).
include!(concat!(env!("OUT_DIR"), "/cat_pictures.rs"));

/// The overlay cat's drawing.
pub(crate) const ATLAS: &str = "cat-atlas.png";
/// Which part of the drawing takes which color of the coat.
pub(crate) const MASK: &str = "cat-mask.png";
/// The start page's picture of the food bowl.
#[cfg(feature = "solidcat")]
pub(crate) const BOWL: &str = "catbowl.png";
/// The pet animation's frames.
pub(crate) const PET: &str = "pet-me-frames.png";

/// How far a picture beside the page has come. One that isn't in the table was never asked for.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Wanted,
    Fetching,
    Failed,
    Here(&'static [u8]),
}

type Stages = BTreeMap<&'static str, Stage>;

#[cfg(not(test))]
static STAGES: std::sync::Mutex<Stages> = std::sync::Mutex::new(Stages::new());

// Each test thread has its own, and only one that asks to has the pictures beside the page.
#[cfg(test)]
thread_local! {
    static STAGES: std::cell::RefCell<Stages> = const { std::cell::RefCell::new(Stages::new()) };
    static TEST_BESIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn stages<T>(with: impl FnOnce(&mut Stages) -> T) -> T {
    #[cfg(not(test))]
    {
        with(&mut STAGES.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }
    #[cfg(test)]
    {
        STAGES.with(|stages| with(&mut stages.borrow_mut()))
    }
}

fn beside() -> bool {
    #[cfg(test)]
    if TEST_BESIDE.get() {
        return true;
    }
    BESIDE
}

fn find(name: &str) -> Option<&'static Picture> {
    PICTURES.iter().find(|picture| picture.name == name)
}

/// Say that `name` will be shown, so the page fetches it. Every frame is fine: it is fetched once.
pub(crate) fn ask(name: &str) {
    if beside()
        && let Some(picture) = find(name)
    {
        stages(|stages| {
            stages.entry(picture.name).or_insert(Stage::Wanted);
        });
    }
}

/// The picture, when it is here.
pub(crate) fn bytes(name: &str) -> Option<&'static [u8]> {
    if !beside() {
        return find(name)?.inside;
    }
    match stages(|stages| stages.get(name).copied()) {
        Some(Stage::Here(bytes)) => Some(bytes),
        _ => None,
    }
}

/// Whether a picture waits to be fetched: the page then draws another frame, which fetches it.
pub fn wanted() -> bool {
    BESIDE && stages(|stages| stages.values().any(|stage| *stage == Stage::Wanted))
}

/// The files to fetch now. The caller hands each one to [`arrived`], whatever comes of it.
pub fn take_wanted() -> Vec<&'static str> {
    stages(|stages| {
        let mut files = Vec::new();
        for picture in PICTURES {
            if let Some(stage) = stages.get_mut(picture.name).filter(|stage| **stage == Stage::Wanted) {
                *stage = Stage::Fetching;
                files.push(picture.file);
            }
        }
        files
    })
}

/// What came of fetching `file`. Bytes that aren't the build's own picture count as a failure.
pub fn arrived(file: &str, result: Result<Vec<u8>, String>) {
    let Some(picture) = PICTURES.iter().find(|picture| picture.file == file) else { return };
    if stages(|stages| stages.get(picture.name).copied()) != Some(Stage::Fetching) {
        return;
    }
    let genuine = result.and_then(|bytes| if is_picture(picture, &bytes) { Ok(bytes) } else { Err("it isn't this build's picture".to_owned()) });
    let stage = match genuine {
        // Kept for as long as the page is open, as the ones inside the program are.
        Ok(bytes) => Stage::Here(Box::leak(bytes.into_boxed_slice())),
        Err(why) => {
            log::warn!("cat: {file} didn't load: {why}; the next try is when the window comes back");
            Stage::Failed
        }
    };
    stages(|stages| stages.insert(picture.name, stage));
}

/// The person came back to the window: what failed may be fetched again. Whether anything did.
pub fn came_back() -> bool {
    stages(|stages| {
        let mut again = false;
        for stage in stages.values_mut().filter(|stage| **stage == Stage::Failed) {
            *stage = Stage::Wanted;
            again = true;
        }
        again
    })
}

fn is_picture(picture: &Picture, bytes: &[u8]) -> bool {
    bytes.len() == picture.size && Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>() == picture.sha256
}

/// This test's thread has the pictures beside the page, none of them here yet.
#[cfg(test)]
pub(crate) fn beside_the_page() {
    TEST_BESIDE.set(true);
    stages(Stages::clear);
}

/// Unpacks a picture of the cat's overlay: its size and straight RGBA, at most `side` pixels on a side.
/// The browser's are WebP, which is smaller and has every pixel the PNG has, those under full
/// transparency too. A plugin's own pictures stay PNG only, so this is for the cat's alone.
pub(crate) fn decode(bytes: &[u8], side: u32) -> Result<([u32; 2], Vec<u8>), String> {
    use image::ImageDecoder as _;
    use solidcraft_engine::plugin::shader::{MAX_TEXTURE_SIDE, decode_atlas_within};
    if !image::guess_format(bytes).is_ok_and(|format| format == image::ImageFormat::WebP) {
        return decode_atlas_within(bytes, side);
    }
    let side = side.clamp(1, MAX_TEXTURE_SIDE);
    let decoder = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| format!("not a valid WebP: {e}"))?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || width > side || height > side {
        return Err(format!("must be at most {side} × {side} pixels"));
    }
    let rgba = image::DynamicImage::from_decoder(decoder).map_err(|e| format!("WebP: {e}"))?.into_rgba8();
    Ok(([width, height], rgba.into_raw()))
}

/// The cells of the drawing: 8 in a row, each 255 by 165 pixels, 27 rows (`atlas-layout.json`).
pub(crate) const COLUMNS: usize = 8;
pub(crate) const CELL: [usize; 2] = [255, 165];
const SHEET: [u32; 2] = [2040, 4455];
/// The rows of cells the simple cat ([`crate::cat_simple`]) and the still pictures read: walk, run, sit,
/// loaf, groom, stretch, nap, bat, watch, eat, and at the end the yarn, the Persian's heads, and the
/// mask's tables.
const KEPT_ROWS: [usize; 16] = [0, 1, 2, 5, 6, 7, 8, 9, 10, 11, 19, 20, 21, 24, 25, 26];

/// The drawing or its mask, unpacked once and kept: only the rows in [`KEPT_ROWS`], 16 of its 27. The other cells read as empty.
pub(crate) struct Sheet {
    /// Straight RGBA, one entry for each row of cells; empty for a row that isn't kept.
    rows: Vec<Vec<u8>>,
}

impl Sheet {
    fn new(size: [u32; 2], rgba: &[u8]) -> Result<Self, String> {
        if size != SHEET {
            return Err(format!("is {} by {} pixels, not {} by {}", size[0], size[1], SHEET[0], SHEET[1]));
        }
        let row = rgba.chunks_exact(SHEET[0] as usize * CELL[1] * 4);
        Ok(Self { rows: row.enumerate().map(|(i, row)| if KEPT_ROWS.contains(&i) { row.to_vec() } else { Vec::new() }).collect() })
    }

    /// The pixel at `x`, `y` in `cell`; nothing outside it.
    pub(crate) fn texel(&self, cell: usize, x: usize, y: usize) -> [u8; 4] {
        if x >= CELL[0] || y >= CELL[1] {
            return [0; 4];
        }
        let at = (y * SHEET[0] as usize + cell % COLUMNS * CELL[0] + x) * 4;
        self.rows.get(cell / COLUMNS).and_then(|row| row.get(at..at + 4)).and_then(|px| px.try_into().ok()).unwrap_or_default()
    }

    /// The whole picture again, as it was unpacked, but for the rows that aren't kept.
    pub(crate) fn whole(&self) -> crate::plugin_shaders::Pixels {
        let length = SHEET[0] as usize * CELL[1] * 4;
        let mut rgba = Vec::with_capacity(length * self.rows.len());
        for (i, row) in self.rows.iter().enumerate() {
            rgba.extend_from_slice(row);
            rgba.resize(length * (i + 1), 0);
        }
        (SHEET, rgba)
    }
}

type Sheets = BTreeMap<&'static str, Option<std::sync::Arc<Sheet>>>;

static SHEETS: std::sync::Mutex<Sheets> = std::sync::Mutex::new(Sheets::new());

/// The picture `name` as a [`Sheet`], unpacked the first time (which takes a while) and never again.
/// `None` when it isn't here yet or can't be read.
pub(crate) fn sheet(name: &'static str) -> Option<std::sync::Arc<Sheet>> {
    // Held while unpacking: who asks meanwhile waits for this one instead of unpacking another.
    let mut sheets = SHEETS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(known) = sheets.get(name) {
        return known.clone();
    }
    let packed = bytes(name)?;
    let read = decode(packed, SHEET[1]).and_then(|(size, rgba)| Sheet::new(size, &rgba));
    let sheet = read.map(std::sync::Arc::new).map_err(|why| log::warn!("cat: {name}: {why}")).ok();
    sheets.insert(name, sheet.clone());
    sheet
}

/// The [`Sheet`] `name` if it has been unpacked (`Some(None)`: it can't be read). Never waits.
pub(crate) fn sheet_here(name: &str) -> Option<Option<std::sync::Arc<Sheet>>> {
    SHEETS.try_lock().ok()?.get(name).cloned()
}

/// Fetches what was asked for, as the page does; gives how many files that was.
#[cfg(test)]
pub(crate) fn fetch_for_test() -> usize {
    let files = take_wanted();
    for file in &files {
        let inside = PICTURES.iter().find(|picture| picture.file == *file).and_then(|picture| picture.inside);
        arrived(file, inside.map(<[u8]>::to_vec).ok_or_else(|| "not in this build".to_owned()));
    }
    files.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_has_its_pictures_inside_unless_they_are_beside_the_page() {
        for picture in PICTURES {
            assert!(is_picture(picture, bytes(picture.name).unwrap()), "{}", picture.name);
            let (stem, hash) = picture.file.trim_end_matches(".png").rsplit_once('-').unwrap();
            assert_eq!(format!("cat/{}", picture.name), format!("{stem}.png"));
            assert!(hash.len() == 16 && picture.sha256.starts_with(hash), "{}", picture.file);
        }
        ask(ATLAS);
        assert!(take_wanted().is_empty(), "nothing to fetch");
    }

    /// The browser's WebP pictures are the PNGs of every other build, to the last hidden pixel, and what
    /// unpacks a plugin's pictures still takes PNG only.
    #[test]
    fn the_browsers_pictures_have_the_same_pixels() {
        let pairs: [(&str, &[u8]); 2] =
            [(ATLAS, include_bytes!("../assets/cat/cat-atlas.webp")), (MASK, include_bytes!("../assets/cat/cat-mask.webp"))];
        for (name, webp) in pairs {
            let png = bytes(name).unwrap();
            assert!(webp.len() < png.len(), "{name}");
            // Not assert_eq: a difference would print 36 MB.
            assert!(decode(webp, 8192).unwrap() == decode(png, 8192).unwrap(), "{name}: make its WebP again, see assets/cat/web-pictures.txt");
            assert!(decode(webp, 1024).unwrap_err().contains("1024"), "{name}");
            assert!(decode(&webp[..webp.len() / 2], 8192).is_err(), "{name}, cut short");
            assert!(solidcraft_engine::plugin::shader::decode_atlas(webp).is_err(), "{name}");
        }
    }

    /// The kept part of the drawing has the pixels of the drawing, and its other rows are empty.
    #[test]
    fn a_kept_sheet_has_the_drawings_own_pixels_and_is_unpacked_once() {
        let kept = sheet(ATLAS).unwrap();
        assert!(std::sync::Arc::ptr_eq(&kept, &sheet(ATLAS).unwrap()));
        let (size, rgba) = decode(bytes(ATLAS).unwrap(), 8192).unwrap();
        let (whole_size, whole) = kept.whole();
        assert!(whole_size == size && whole.len() == rgba.len());
        let row = size[0] as usize * CELL[1] * 4;
        for (i, (was, now)) in rgba.chunks(row).zip(whole.chunks(row)).enumerate() {
            assert!(if KEPT_ROWS.contains(&i) { was == now } else { now.iter().all(|b| *b == 0) }, "row {i}");
        }
        // The first sitting cell is the fifth of the sixth row.
        let at = ((5 * 165 + 100) * size[0] as usize + 4 * 255 + 120) * 4;
        assert_eq!(kept.texel(44, 120, 100), rgba[at..at + 4]);
        assert_eq!(kept.texel(44, 255, 0), [0; 4]);
    }

    #[test]
    fn a_picture_is_fetched_once_and_only_when_asked_for() {
        beside_the_page();
        assert!(bytes(ATLAS).is_none() && take_wanted().is_empty());
        ask(ATLAS);
        ask(ATLAS);
        assert!(bytes(ATLAS).is_none(), "still on its way");
        assert_eq!(fetch_for_test(), 1);
        ask(ATLAS);
        assert!(bytes(ATLAS).is_some() && take_wanted().is_empty());
        assert!(bytes(MASK).is_none(), "nobody asked for the mask");
    }

    #[test]
    fn a_picture_that_never_arrives_is_tried_again_only_when_the_window_comes_back() {
        beside_the_page();
        ask(ATLAS);
        assert!(!came_back(), "nothing has failed");
        let file = take_wanted()[0];
        arrived(file, Err("HTTP 404".into()));
        ask(ATLAS);
        assert!(bytes(ATLAS).is_none() && take_wanted().is_empty(), "not over and over");
        assert!(came_back());
        assert_eq!(fetch_for_test(), 1);
        assert!(bytes(ATLAS).is_some() && !came_back());
    }

    #[test]
    fn bytes_that_are_not_the_builds_picture_are_refused() {
        beside_the_page();
        let real = find(ATLAS).unwrap().inside.unwrap();
        let mut changed = real.to_vec();
        changed[real.len() / 2] ^= 1;
        for wrong in [changed, real[..real.len() - 1].to_vec(), b"<html>Sign in</html>".to_vec(), Vec::new()] {
            ask(ATLAS);
            came_back();
            arrived(take_wanted()[0], Ok(wrong));
            assert!(bytes(ATLAS).is_none());
        }
        arrived(find(MASK).unwrap().file, Ok(find(MASK).unwrap().inside.unwrap().to_vec()));
        assert!(bytes(MASK).is_none(), "one nobody fetched is not taken either");
    }
}
