//! The controls UI versions 3 and 4 added to version 2's vocabulary: `file` (version 3), and
//! `paragraph`, `heading` and the package `image` (version 4, drawn here as `picture`). [`legacy`]
//! checks and rewrites the trees that use them, and [`Reading`] keeps what a press brought in view.
//! They are no part of [`super::KIT`]: its schema and its list are the kit's `#[plugin]` functions.
//!
//! [`legacy`]: super::legacy

use std::collections::BTreeMap;

use serde_json::Value;
use solidcraft_theme::Tokens;

use super::{Call, EventKind, Export, IntoOutcome as _, Kind, Out, Param, Refusal, optional, schema_of, to_json};
use crate::{Button, Text, button, row, text, text_field_reserving};

/// The most extensions a `file` control's `extensions` lists, and the longest one.
pub const MAX_EXTENSIONS: usize = 32;
pub const MAX_EXTENSION_LEN: usize = 16;

/// A `file` control's extensions, lower case: 1 to [`MAX_EXTENSIONS`] names of 1 to
/// [`MAX_EXTENSION_LEN`] letters or digits, comma-separated, without dots.
pub fn extensions(text: &str) -> Option<Vec<String>> {
    let list: Vec<String> = text.split(',').map(str::to_ascii_lowercase).collect();
    let name = |name: &String| (1..=MAX_EXTENSION_LEN).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric());
    (list.len() <= MAX_EXTENSIONS && list.iter().all(name)).then_some(list)
}

const fn text_prop(name: &'static str, kind: Kind, optional: fn() -> bool) -> Param {
    Param { name, kind, schema: Some(schema_of::<String>), optional }
}

fn left_out() -> bool {
    true
}

static PICTURE: Export = Export {
    name: "picture",
    doc: "A still picture the host decoded from the plugin's package, bounded to the width it has.",
    params: &[text_prop("file", Kind::Prop, optional::<String>), text_prop("alt", Kind::Prop, left_out)],
    call: picture,
};

static FILE: Export = Export {
    name: "file",
    doc: "A file's path in a labelled row, with Browse for the system's file dialog.",
    params: &[
        text_prop("label", Kind::Prop, optional::<String>),
        text_prop("value", Kind::Value, left_out),
        text_prop("extensions", Kind::Prop, left_out),
        text_prop("grant", Kind::Prop, left_out),
    ],
    call: file,
};

/// Every control of this file, found after the kit's own.
pub(super) static CONTROLS: &[&Export] = &[&crate::text::__plugin_paragraph, &crate::text::__plugin_heading, &PICTURE, &FILE];

fn picture(ui: &mut egui::Ui, call: &mut Call<'_, '_>) -> Result<(), Refusal> {
    let (file, alt) = (call.text("file")?, call.text("alt")?);
    let texture = ui.ctx().data(|data| data.get_temp::<egui::load::SizedTexture>(image_id(call.out.host.prefix, &file)));
    let response = match texture {
        Some(texture) => crate::picture(ui, texture, &alt),
        None => crate::paragraph(ui, &alt),
    };
    call.finish(ui, &response.outcome(), None);
    Ok(())
}

/// The path is sent when a file is chosen, or typed and confirmed with Enter or by leaving the field.
fn file(ui: &mut egui::Ui, call: &mut Call<'_, '_>) -> Result<(), Refusal> {
    let (label, source) = (call.text("label")?, Value::String(call.text("value")?));
    // While the field has the focus its text is the user's draft; then the draft holds it until the
    // plugin's value follows.
    let shown = call.out.shown(ui, call.id, &source);
    let mut path = shown.as_str().unwrap_or_default().to_owned();
    call.value = Some((source, shown));
    let mut browse = None;
    let words = call.out.host.browse;
    let response = row(ui, &label, |ui| {
        let Some(words) = words else { return text_field_reserving(ui, &mut path, "", 0.0).1 };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            browse = Some(button(ui, words, Button::Normal));
            text_field_reserving(ui, &mut path, "", 0.0).1
        })
        .inner
    });
    call.finish(ui, &response.outcome(), Some(to_json(&path)));
    let handle = format!("{}:{}", call.out.host.prefix, call.id);
    if let Some(browse) = browse {
        solidcraft_ui_registry::publish_rect(&format!("{handle}:browse"), browse.rect);
        if browse.clicked() {
            call.fire(EventKind::Browse, "on_change", None);
        }
    }
    if call.text("grant")? == "read" {
        let key = format!("{handle}:read-once");
        let note = text(ui, call.out.host.read_once, Text::Note(&key));
        solidcraft_ui_registry::publish_rect(&key, note.rect);
    }
    Ok(())
}

fn image_id(prefix: &str, file: &str) -> egui::Id {
    egui::Id::unique(("plugin-ui-image", prefix, file))
}

/// Register or remove a package picture decoded and bounded by the host.
/// The prefix is the same plugin-and-panel prefix supplied to [`super::Host`].
pub fn set_image(ctx: &egui::Context, prefix: &str, file: &str, texture: Option<egui::load::SizedTexture>) {
    let id = image_id(prefix, file);
    ctx.data_mut(|data| {
        if let Some(texture) = texture {
            data.insert_temp(id, texture);
        } else {
            data.remove::<egui::load::SizedTexture>(id);
        }
    });
}

/// In a `line`, a button that doesn't fit beside the others goes to the next line whole. Its own
/// scope only gets the width that is left, and would break the label there.
pub(super) fn whole_button(ui: &mut egui::Ui, label: &str) {
    if ui.layout().main_wrap
        && ui.cursor().left() > ui.max_rect().left() + 1.0
        && ui.available_size_before_wrap().x < crate::actions::button_width(ui, label)
    {
        ui.end_row();
    }
}

/// What a panel's reader last saw, so that a scrolled panel shows what a press brought: a text that
/// changes after one comes into view, and a new page starts at its top.
#[derive(Clone, Default)]
pub(super) struct Reading {
    texts: BTreeMap<String, String>,
    /// When a control was last used, until its answer has come into view.
    pressed: Option<f64>,
    /// The text to bring into view, and whether a new page starts there, with the frame that found
    /// it: a frame laid out again needs it again.
    target: Option<(u64, String, bool)>,
}

/// The texts of the frame being drawn, for [`Out::read`].
#[derive(Default)]
pub(super) struct Page {
    /// The first text drawn, and whether the first heading has been drawn.
    first: Option<String>,
    headed: bool,
    /// Whether the page's first text or first heading changed: a new page.
    new: bool,
    /// The last other text that changed: an answer to a press, or a heading further down.
    changed: Option<String>,
    rects: BTreeMap<String, egui::Rect>,
}

/// How long after a press a changed text counts as its answer.
const ANSWER_SECONDS: f64 = 5.0;

fn reading_id(prefix: &str, root: &Value) -> egui::Id {
    egui::Id::unique(("plugin-ui-reading", prefix, root.get("id").and_then(Value::as_str)))
}

impl Reading {
    pub(super) fn load(ui: &egui::Ui, prefix: &str, root: &Value) -> Self {
        ui.ctx().data_mut(|data| data.remove_temp::<Self>(reading_id(prefix, root))).unwrap_or_default()
    }
}

impl Out<'_> {
    /// Note a text that was drawn, and whether it changed.
    pub(super) fn follow(&mut self, ui: &egui::Ui, id: &str, text: String, heading: bool, rect: egui::Rect) {
        let now = ui.input(|input| input.time);
        let changed = self.reading.texts.get(id).is_some_and(|old| *old != text) && !text.is_empty();
        self.reading.texts.insert(id.into(), text);
        self.page.rects.insert(id.into(), rect);
        let starts = self.page.first.is_none() || (heading && !self.page.headed);
        self.page.first.get_or_insert_with(|| id.into());
        self.page.headed |= heading;
        let answers = self.reading.pressed.is_some_and(|at| now - at <= ANSWER_SECONDS);
        if changed && starts && (heading || answers) {
            self.page.new = true;
        } else if changed && (heading || answers) {
            self.page.changed = Some(id.into());
        }
    }

    /// Bring what changed into view: a new page from its first text on, however many texts under
    /// it changed too; else the text that answers, no further than needed.
    pub(super) fn read(&mut self, ui: &egui::Ui, root: &Value) {
        let frame = ui.ctx().cumulative_frame_nr();
        let found = if self.page.new { self.page.first.take() } else { self.page.changed.take() };
        if let Some(id) = found {
            self.reading.target = Some((frame, id, self.page.new));
            self.reading.pressed = None;
        }
        if let Some((_, id, page)) = self.reading.target.as_ref().filter(|(at, ..)| *at == frame)
            && let Some(rect) = self.page.rects.get(id)
        {
            ui.scroll_to_rect(rect.expand2(egui::vec2(0.0, Tokens::get().space_8)), page.then_some(egui::Align::TOP));
        }
        // Browse is no answer yet: the file is still to be chosen.
        if self.fired.iter().any(|fired| fired.kind != EventKind::Browse) {
            self.reading.pressed = Some(ui.input(|input| input.time));
        }
        let (id, reading) = (reading_id(self.host.prefix, root), std::mem::take(&mut self.reading));
        ui.ctx().data_mut(|data| data.insert_temp(id, reading));
    }
}
