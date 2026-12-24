//! Vector images a plugin package ships: an entry's icon, ribbon group icons, panel button icons
//! and pictures for a choice's options.
//!
//! An entry's `input_schema` names them with [`KEY`]: at its top, the command or importer's icon (its ribbon
//! button, its menu rows and its dialog's header); on a `oneOf` option, that option's picture in
//! the dropdown. Each names an `.svg` file inside the package by a relative path.
//!
//! The file is read once, when the plugins are listed, from the package folder only: no network,
//! no path outside the folder, no link, at most 64 KiB. It must be an icon in the app's own SVG
//! subset (`solidcraft_ui_kit::icons`), the check the built-in icons pass: a 64 by 64 view box,
//! absolute paths, circles, groups, masks and clips, and colours that name the icon palette's
//! roles (or `currentColor`), so it is drawn in the theme's colours like the app's icons. Text,
//! images, scripts, styles, links and references to other files are not in the subset, so such a
//! file is refused. A refused or missing image is left out (an entry keeps the generic plugin
//! icon) and logged; it never stops the plugin from working.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::Path;

use serde_json::Value;
use solidcraft_engine::plugin::images;

pub(crate) use images::{KEY, referenced, valid_path};

/// The icon every plugin entry has when it names none of its own.
pub(crate) const GENERIC: &str = "prefs_plugins";

/// The largest image file read.
const MAX_BYTES: u64 = images::MAX_BYTES as u64;

/// The most images one package may name.
const MAX_IMAGES: usize = images::MAX_IMAGES;

/// The most pictures of plugin panels kept at once, for all panels.
const MAX_PANEL_PICTURES: usize = 64;

/// A PNG picture of the package at `dir` for its kit `image` controls, decoded. The path comes
/// from the plugin's tree or its data, so it is checked as other package artwork is, the same on
/// every system ([`solidcraft_engine::plugin::swatches::read_artwork`]): plain names separated by
/// `/` (no `..`, `\\`, drive or root), no link, inside the package, at most 512 KiB, and at most
/// 1024 pixels on a side.
fn package_picture(dir: &Path, rel: &str) -> Result<egui::ColorImage, String> {
    use solidcraft_engine::plugin::swatches;
    if !rel.ends_with(".png") {
        return Err("only .png files are allowed".into());
    }
    let image = swatches::decode_image(rel, &swatches::read_artwork(dir, rel)?)?;
    Ok(egui::ColorImage::from_rgba_unmultiplied(image.size, &image.rgba))
}

/// Which picture: the package's folder, its approval (another one once the package is replaced),
/// and the path in it.
type PictureKey = (std::path::PathBuf, String, String);

enum Picture {
    /// Being read on a thread of its own.
    Reading,
    /// Read, and not yet a texture.
    Read(egui::ColorImage),
    Ready(egui::TextureHandle),
    /// Not a usable picture: logged once, and not read again.
    Refused,
}

/// The pictures plugin panels show, each with the pass it was last drawn in. Kept per egui
/// context, as textures are.
#[derive(Default)]
struct PanelPictures(std::collections::HashMap<PictureKey, (u64, Picture)>);

/// The picture `rel` of the package at `dir` as a texture. `None` while a thread reads and decodes
/// it (the window draws again when it is done), and when it can't be used. When as many as
/// [`MAX_PANEL_PICTURES`] are kept, the one drawn longest ago gives way; with all of them on
/// screen, a further one is not read.
pub(crate) fn panel_picture(ctx: &egui::Context, dir: &Path, approval: &str, rel: &str) -> Option<egui::TextureHandle> {
    type Shared = std::sync::Arc<std::sync::Mutex<PanelPictures>>;
    let shared = ctx.data_mut(|data| data.get_temp_mut_or_default::<Shared>(egui::Id::unique("plugin-panel-pictures")).clone());
    let now = ctx.cumulative_pass_nr();
    let key: PictureKey = (dir.to_path_buf(), approval.to_owned(), rel.to_owned());
    let mut pictures = shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((drawn, picture)) = pictures.0.get_mut(&key) {
        *drawn = now;
        if let Picture::Read(image) = picture {
            let texture = ctx.load_texture(format!("plugin-picture:{rel}"), std::mem::take(image), egui::TextureOptions::LINEAR);
            *picture = Picture::Ready(texture);
        }
        return match picture {
            Picture::Ready(texture) => Some(texture.clone()),
            _ => None,
        };
    }
    if pictures.0.len() >= MAX_PANEL_PICTURES {
        // One being read stays, so no more than that many threads ever run.
        let idle = pictures.0.iter().filter(|(_, (drawn, picture))| drawn + 1 < now && !matches!(picture, Picture::Reading));
        let oldest = idle.min_by_key(|(_, (drawn, _))| *drawn).map(|(key, _)| key.clone())?;
        pictures.0.remove(&oldest);
    }
    pictures.0.insert(key.clone(), (now, Picture::Reading));
    drop(pictures);
    let (ctx, done, to_read) = (ctx.clone(), shared.clone(), key.clone());
    let read = move || {
        let picture = match package_picture(&to_read.0, &to_read.2) {
            Ok(image) => Picture::Read(image),
            Err(why) => {
                log::warn!("plugin {}: picture {}: {why}", to_read.0.display(), to_read.2);
                Picture::Refused
            }
        };
        if let Some(kept) = done.lock().unwrap_or_else(std::sync::PoisonError::into_inner).0.get_mut(&to_read) {
            kept.1 = picture;
        }
        ctx.request_repaint();
    };
    if let Err(error) = std::thread::Builder::new().name("plugin-picture".into()).spawn(read) {
        log::warn!("could not read a plugin picture: {error}");
        shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner).0.insert(key, (now, Picture::Refused));
    }
    None
}

/// Every image the entries' schemas name, read from the package at `dir`: each relative path
/// with the icon name it is drawn by. Paths that are not usable are left out.
#[cfg(test)]
pub(crate) fn load(dir: &Path, plugin_id: &str, entries: &[solidcraft_engine::plugin::Entry]) -> BTreeMap<String, String> {
    load_all(dir, plugin_id, entries, &[], None)
}

/// Load entry images, explicit ribbon group icons and panel button `.svg` icons through the same
/// package and SVG checks.
pub(crate) fn load_all(
    dir: &Path,
    plugin_id: &str,
    entries: &[solidcraft_engine::plugin::Entry],
    groups: &[solidcraft_engine::plugin::RibbonGroup],
    ui: Option<&solidcraft_engine::plugin::ui::Declarations>,
) -> BTreeMap<String, String> {
    let mut named = Vec::new();
    named.extend(groups.iter().filter_map(|group| group.icon.clone()));
    for entry in entries {
        named.extend(referenced(&entry.input_schema));
    }
    if let Some(ui) = ui {
        named.extend(ui.panel_icons().into_iter().map(|(_, icon)| icon));
    }
    named.sort();
    named.dedup();
    for rel in named.iter().skip(MAX_IMAGES) {
        log::warn!("plugin {plugin_id}: image {rel}: the package names more than {MAX_IMAGES} images");
    }
    let mut images = BTreeMap::new();
    for rel in named.into_iter().take(MAX_IMAGES) {
        match read(dir, plugin_id, &rel) {
            Ok(name) => {
                images.insert(rel, name);
            }
            Err(why) => log::warn!("plugin {plugin_id}: image {rel}: {why}"),
        }
    }
    images
}

/// Shared across the inventory and open dialogs. Files and decoding stay off the window thread.
pub(crate) type Swatches = std::sync::Arc<PendingArtwork>;

#[derive(Debug, Default)]
pub(crate) struct PendingArtwork {
    ready: std::sync::OnceLock<Artwork>,
    contexts: std::sync::Mutex<Vec<egui::Context>>,
}

#[cfg(test)]
impl From<Artwork> for PendingArtwork {
    fn from(artwork: Artwork) -> Self {
        Self { ready: std::sync::OnceLock::from(artwork), contexts: Default::default() }
    }
}

impl PendingArtwork {
    pub(crate) fn get(&self) -> Option<&Artwork> {
        self.ready.get()
    }

    pub(crate) fn set(&self, artwork: Artwork) -> Result<(), Artwork> {
        self.ready.set(artwork)?;
        if let Ok(mut contexts) = self.contexts.lock() {
            for ctx in contexts.drain(..) {
                ctx.request_repaint();
            }
        }
        Ok(())
    }

    fn watch(&self, ctx: &egui::Context) {
        if let Ok(mut contexts) = self.contexts.lock() {
            if self.ready.get().is_some() {
                return;
            }
            if !contexts.iter().any(|known| known == ctx) {
                contexts.push(ctx.clone());
            }
        }
    }
}

/// Replace registrations as soon as a new artwork generation is observed, even while pending.
pub(crate) fn register_panel(ctx: &egui::Context, prefix: &str, artwork: Option<&Swatches>) {
    type Registration = (Option<Swatches>, Vec<String>);
    let key = egui::Id::unique(("plugin-panel-artwork", prefix));
    let (previous, paths) = ctx.data_mut(|data| data.get_temp::<Registration>(key)).unwrap_or_default();
    let same = match (&previous, artwork) {
        (Some(previous), Some(current)) => std::sync::Arc::ptr_eq(previous, current),
        (None, None) => true,
        _ => false,
    };
    if !same {
        for path in paths {
            crate::ui_kit::plugin_ui::set_image(ctx, prefix, &path, None);
        }
    }
    let mut paths = Vec::new();
    if let Some(artwork) = artwork {
        artwork.watch(ctx);
        if let Some(ready) = artwork.get() {
            for (path, picture) in &ready.pictures {
                crate::ui_kit::plugin_ui::set_image(ctx, prefix, path, Some(picture.texture(ctx)));
                paths.push(path.clone());
            }
        }
    }
    ctx.data_mut(|data| data.insert_temp(key, (artwork.cloned(), paths)));
}

/// The decoded package rasters, kept apart by the annotation that named them: a file accepted as
/// a larger `x-solidcraft-image` picture may still have failed the swatch limits.
#[derive(Debug, Default)]
pub(crate) struct Artwork {
    pub(crate) swatches: BTreeMap<String, Swatch>,
    pub(crate) pictures: BTreeMap<String, Swatch>,
}

#[derive(Debug)]
pub(crate) struct Swatch {
    image: egui::ColorImage,
    key: egui::Id,
}

impl Swatch {
    /// Upload once in each egui context. A content key prevents stale textures after a reload.
    pub(crate) fn texture(&self, ctx: &egui::Context) -> egui::load::SizedTexture {
        let cached = ctx.data(|data| data.get_temp::<egui::TextureHandle>(self.key));
        let texture = match cached {
            Some(texture) => texture,
            None => {
                let texture = ctx.load_texture("plugin swatch", self.image.clone(), egui::TextureOptions::LINEAR);
                ctx.data_mut(|data| data.insert_temp(self.key, texture.clone()));
                texture
            }
        };
        egui::load::SizedTexture::new(texture.id(), texture.resolution_vec2())
    }
}

pub(crate) fn read_swatches(dir: &Path, entries: &[solidcraft_engine::plugin::Entry]) -> Artwork {
    let report = solidcraft_engine::plugin::swatches::check(entries, |rel| solidcraft_engine::plugin::read_artwork(dir, rel));
    for warning in &report.warnings {
        log::warn!("plugin {}: {warning}", dir.display());
    }
    artwork(report)
}

fn artwork(report: solidcraft_engine::plugin::swatches::Report) -> Artwork {
    let texture = |(path, image): (String, solidcraft_engine::plugin::swatches::Swatch)| {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        image.size.hash(&mut hash);
        image.rgba.hash(&mut hash);
        let key = egui::Id::unique(("plugin_swatch", hash.finish()));
        (path, Swatch { image: egui::ColorImage::from_rgba_unmultiplied(image.size, &image.rgba), key })
    };
    Artwork { swatches: report.images.into_iter().map(texture).collect(), pictures: report.pictures.into_iter().map(texture).collect() }
}

pub(crate) fn load_panel_artwork(
    dir: &Path,
    entries: &[solidcraft_engine::plugin::Entry],
    declarations: &solidcraft_engine::plugin::ui::Declarations,
) -> Swatches {
    let swatches = Swatches::default();
    let referenced = entries.iter().any(|entry| {
        entry.input_schema.get("properties").and_then(Value::as_object).into_iter().flat_map(|p| p.values()).any(|property| {
            property.get("oneOf").and_then(Value::as_array).into_iter().flatten().any(|option| {
                option.get(solidcraft_engine::plugin::swatches::KEY).is_some() || option.get(solidcraft_engine::plugin::swatches::IMAGE_KEY).is_some()
            })
        })
    });
    if !referenced && declarations.panel_images().is_empty() {
        let _ = swatches.set(Artwork::default());
        return swatches;
    }
    let (dir, entries, result) = (dir.to_path_buf(), entries.to_vec(), swatches.clone());
    let declarations = declarations.clone();
    let load = move || {
        let mut loaded = read_swatches(&dir, &entries);
        let report = solidcraft_engine::plugin::swatches::load_panel_images(&declarations, |rel| solidcraft_engine::plugin::read_artwork(&dir, rel));
        for warning in &report.warnings {
            log::warn!("plugin panel image: {warning}");
        }
        loaded.pictures.extend(artwork(report).pictures);
        let _ = result.set(loaded);
    };
    // The web has no worker threads, and its packages are already in memory.
    if cfg!(target_arch = "wasm32") {
        load();
    } else if let Err(error) = std::thread::Builder::new().name("plugin-swatches".into()).spawn(load) {
        log::warn!("could not load plugin swatches: {error}");
        let _ = swatches.set(Artwork::default());
    }
    swatches
}

/// Read, check and add the image `rel` of the package at `dir`: the icon name it is drawn by.
fn read(dir: &Path, plugin_id: &str, rel: &str) -> Result<String, String> {
    if !valid_path(rel) {
        return Err("not a relative .svg path inside the package".into());
    }
    #[cfg(target_arch = "wasm32")]
    let bytes = solidcraft_engine::plugin::read_package_file(dir, rel, MAX_BYTES as usize)?;
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = read_plain_file(dir, rel)?;
    let src = images::source(&bytes)?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut hash);
    let name = format!("plugin:{plugin_id}:{rel}:{:016x}", hash.finish());
    solidcraft_ui_kit::icons::add(&name, src)?;
    Ok(name)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_plain_file(dir: &Path, rel: &str) -> Result<Vec<u8>, String> {
    let path = dir.join(rel);
    // Every component a plain folder or file: no link leads out of the package.
    let mut at = dir.to_path_buf();
    for part in rel.split('/') {
        at.push(part);
        let meta = std::fs::symlink_metadata(&at).map_err(|_| "not found in the package".to_string())?;
        if meta.file_type().is_symlink() {
            return Err("a link".into());
        }
    }
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(format!("not a file of at most {} KiB", MAX_BYTES / 1024));
    }
    std::fs::read(&path).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "plugin_images_tests.rs"]
mod tests;

/// Runtime pictures arrive decoded from the command worker; the window only uploads pixels.
pub(crate) fn register_runtime_panel(
    ctx: &egui::Context,
    prefix: &str,
    pictures: &std::sync::Arc<BTreeMap<String, solidcraft_engine::plugin::swatches::Swatch>>,
) {
    type Cached = (std::sync::Arc<BTreeMap<String, solidcraft_engine::plugin::swatches::Swatch>>, std::sync::Arc<Artwork>);
    let key = egui::Id::unique(("plugin-runtime-pictures", prefix));
    let cached = ctx.data_mut(|data| data.get_temp::<Cached>(key));
    if let Some((previous, _)) = &cached {
        for path in previous.keys().filter(|path| !pictures.contains_key(*path)) {
            crate::ui_kit::plugin_ui::set_image(ctx, prefix, path, None);
        }
    }
    let loaded = match cached {
        Some((previous, loaded)) if std::sync::Arc::ptr_eq(&previous, pictures) => loaded,
        _ => {
            let loaded =
                std::sync::Arc::new(artwork(solidcraft_engine::plugin::swatches::Report { pictures: (**pictures).clone(), ..Default::default() }));
            ctx.data_mut(|data| data.insert_temp(key, (pictures.clone(), loaded.clone())));
            loaded
        }
    };
    for (path, picture) in &loaded.pictures {
        crate::ui_kit::plugin_ui::set_image(ctx, prefix, path, Some(picture.texture(ctx)));
    }
}
