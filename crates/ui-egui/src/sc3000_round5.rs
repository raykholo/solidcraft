//! Session-only Free Edition notices. No engine, storage, or service access.
use crate::{SolveApp, ui_kit};
use solidcraft_ui_text::tr_by_id;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Buy,
    Bought,
    Help,
    Forum,
    Own,
    Out,
    Subscribed,
}

pub struct Round5 {
    pub active: Option<Page>,
    queue: VecDeque<Page>,
    pub visited: usize,
    sent: usize,
    spent: usize,
    refill: bool,
    input: String,
    lines: Vec<String>,
}
impl Default for Round5 {
    fn default() -> Self {
        Self { active: None, queue: VecDeque::new(), visited: 0, sent: 0, spent: 0, refill: false, input: String::new(), lines: Vec::new() }
    }
}
impl Round5 {
    pub fn request(&mut self, page: Page) {
        self.queue.push_back(page);
    }
    pub fn tokens(&self) -> usize {
        [1000, 610, 250, 40, 0][self.spent.min(4)]
    }
    pub fn close(&mut self) {
        self.active = None;
        if self.refill {
            self.spent = 0;
            self.refill = false;
        }
    }
    pub fn send(&mut self, text: String) {
        if text.trim().is_empty() {
            return;
        }
        if self.tokens() == 0 {
            self.request(Page::Out);
            return;
        }
        self.lines.push(text.chars().take(10000).collect());
        self.lines.push(tr_by_id(&format!("sc3000.round5.reply{}", self.sent % 5)).to_string());
        self.sent = self.sent.wrapping_add(1);
        self.spent += 1;
        if self.lines.len() > 200 {
            self.lines.drain(..2);
        }
    }
    fn next_help(&mut self, page: Page) {
        self.active = Some(page);
        self.visited = self.visited.saturating_add(1);
    }
}
// The id is built at run time and the lookup borrows it, so hand back an owned string.
fn text(key: &str) -> String {
    tr_by_id(&format!("sc3000.round5.{key}")).to_owned()
}
fn button(ui: &mut egui::Ui, key: &str, handle: &str) -> bool {
    let r = ui_kit::button(ui, text(key), ui_kit::Button::Normal);
    crate::scenario::publish_target(handle, r.rect);
    r.clicked()
}
pub fn show(app: &mut SolveApp, ctx: &egui::Context) {
    let busy = crate::sc3000_helper::busy(app, ctx);
    let s = &mut app.help.sc3000_round5;
    if s.active.is_none() && !busy {
        s.active = s.queue.pop_front();
        if s.active == Some(Page::Help) {
            s.visited = s.visited.saturating_add(1);
        }
        if s.active == Some(Page::Out) {
            s.refill = true;
        }
    }
    let Some(page) = s.active else {
        return;
    };
    let (title, body) = match page {
        Page::Buy => ("buy_title", "buy_body"),
        Page::Bought => ("buy_title", "bought"),
        Page::Help => ("help_title", "help_body"),
        Page::Forum => ("forum_title", "forum_body"),
        Page::Own => ("own_title", "own_body"),
        Page::Out => ("out_title", "out_body"),
        Page::Subscribed => ("own_title", "subscribed"),
    };
    let closed = ui_kit::Window::new(egui::Id::unique("sc3000_round5"), "help", &text(title)).show_body(ctx, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        ui.label(text(body));
        match page {
            Page::Buy => {
                if button(ui, "buy", "sc3000_buy:buy") {
                    s.active = Some(Page::Bought);
                }
                if button(ui, "continue", "sc3000_buy:continue") {
                    s.close();
                }
            }
            Page::Bought => {
                if button(ui, "close", "sc3000_buy:close") {
                    s.close();
                }
            }
            Page::Help | Page::Forum => {
                ui.label(text("visited").replace("{n}", &s.visited.to_string()));
                if s.visited >= 10 {
                    ui.label(text("seasoned"));
                }
                let (key, handle, next) =
                    if page == Page::Help { ("forum", "sc3000_helploop:forum", Page::Forum) } else { ("help", "sc3000_helploop:help", Page::Help) };
                if button(ui, key, handle) {
                    s.next_help(next);
                }
                if button(ui, "close", "sc3000_helploop:close") {
                    s.close();
                }
            }
            Page::Own | Page::Out => {
                let (key, handle, dismiss, dh) = if page == Page::Own {
                    ("subscribe", "sc3000_agent:subscribe", "keep", "sc3000_agent:keep")
                } else {
                    ("upgrade", "sc3000_agent:upgrade", "later", "sc3000_agent:later")
                };
                if button(ui, key, handle) {
                    s.active = Some(Page::Subscribed);
                }
                if button(ui, dismiss, dh) {
                    s.close();
                }
            }
            Page::Subscribed => {
                if button(ui, "close", "sc3000_agent:close") {
                    s.close();
                }
            }
        }
    });
    if closed || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        s.close();
    }
}
pub fn chat_content(s: &mut Round5, ui: &mut egui::Ui) {
    ui.label(text("agent"));
    let r = ui.label(text("tokens").replace("{n}", &s.tokens().to_string()));
    crate::scenario::publish_target("sc3000_agent:tokens", r.rect);
    // How many messages went through, so a browser check can tell a send that landed from one a slow frame lost.
    crate::scenario::publish_target(&format!("sc3000_agent:sent:{}", s.sent), r.rect);
    if button(ui, "own", "sc3000_agent:own") {
        s.request(Page::Own);
    }
    egui::ScrollArea::vertical().max_height(240.0).stick_to_bottom(true).show(ui, |ui| {
        for line in &s.lines {
            ui.label(line);
        }
    });
    let r = ui.text_edit_singleline(&mut s.input);
    crate::scenario::publish_target("sc3000_agent:input", r.rect);
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if button(ui, "send", "sc3000_agent:send") || enter {
        let input = std::mem::take(&mut s.input);
        s.send(input);
    }
}
pub fn chat_window(app: &mut SolveApp, ctx: &egui::Context) {
    if !app.agent_chat.open {
        return;
    }
    let closed = ui_kit::Window::new(egui::Id::unique("sc3000_local_agent"), "help", &text("agent")).show_body(ctx, |ui| {
        chat_content(&mut app.help.sc3000_round5, ui);
    });
    if closed {
        app.agent_chat.open = false;
    }
}
pub fn watermark(ui: &egui::Ui, rect: egui::Rect) {
    let painter = ui.painter().with_clip_rect(rect);
    let pos = rect.right_bottom() - egui::vec2(16.0, 80.0);
    let rects = watermark_rects(rect.width(), pos, |text, wrap| {
        let galley = painter.layout(text, egui::FontId::proportional(12.0), egui::Color32::PLACEHOLDER, wrap);
        galley.size()
    });
    // A faint backing like the parody note's keeps both lines readable over a model, in any language.
    painter.rect_filled(rects.backing, 4.0, ui.visuals().extreme_bg_color.gamma_multiply(0.6));
    let color = ui.visuals().text_color().gamma_multiply(0.55);
    for (key, line) in [("watermark", rects.title), ("watermark_note", rects.note)] {
        let galley = painter.layout(text(key), egui::FontId::proportional(12.0), color, rects.wrap);
        // Right-align each wrapped row inside its line box.
        painter.galley(egui::pos2(line.right() - galley.size().x, line.top()), galley, color);
    }
    crate::sc3000_helper::keep_stack_rect(ui.ctx(), "sc3000_stack_note", rects.backing);
    crate::scenario::publish_target("sc3000_watermark", rects.backing);
}

pub(crate) struct WatermarkRects {
    pub wrap: f32,
    pub title: egui::Rect,
    pub note: egui::Rect,
    pub backing: egui::Rect,
}

/// Lays out the two watermark lines right-aligned at `bottom_right`, wrapped to the width the view leaves
/// inside 16 px margins, and the padded backing behind both. `size` measures a text at a wrap width.
pub(crate) fn watermark_rects(view_width: f32, bottom_right: egui::Pos2, size: impl Fn(String, f32) -> egui::Vec2) -> WatermarkRects {
    let wrap = (view_width - 48.0).max(80.0);
    let note = size(text("watermark_note"), wrap);
    let title = size(text("watermark"), wrap);
    let note = egui::Rect::from_min_size(bottom_right - note, note);
    let title = egui::Rect::from_min_size(egui::pos2(bottom_right.x - title.x, note.top() - 4.0 - title.y), title);
    let backing = title.union(note).expand2(egui::vec2(8.0, 4.0));
    WatermarkRects { wrap, title, note, backing }
}
#[cfg(test)]
#[path = "sc3000_round5_tests.rs"]
mod tests;

/// Join English items, using a serial comma for three or more items.
/// Keep translated lists in their locale's message rather than using this helper.
pub fn english_list(items: &[impl AsRef<str>], conj: &str) -> String {
    let Some((last, rest)) = items.split_last() else {
        return String::new();
    };
    if rest.is_empty() {
        return last.as_ref().to_owned();
    }
    let mut result = rest.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
    if rest.len() > 1 {
        result.push(',');
    }
    result.push(' ');
    result.push_str(conj);
    result.push(' ');
    result.push_str(last.as_ref());
    result
}
