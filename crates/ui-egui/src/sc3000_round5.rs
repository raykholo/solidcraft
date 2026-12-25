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
    /// How large the page's parody note is, in points; `None` where there is no page.
    pub note: Option<egui::Vec2>,
}
impl Default for Round5 {
    fn default() -> Self {
        Self {
            active: None,
            queue: VecDeque::new(),
            visited: 0,
            sent: 0,
            spent: 0,
            refill: false,
            input: String::new(),
            lines: Vec::new(),
            note: None,
        }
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
    /// New chat in the panel's header: the conversation goes, the tokens already spent don't come back.
    pub fn new_chat(&mut self) {
        self.lines.clear();
        self.input.clear();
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
    let title = text(title);
    let card = ui_kit::Window::new(egui::Id::unique("sc3000_round5"), "help", &title);
    // The paywall opens by itself after a design does, so the view keeps its keys.
    let card = if page == Page::Buy { card.leave_keys_to_view() } else { card };
    let closed = card.show_body(ctx, |ui| {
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
/// Taller panels at the bottom are side panels, which the note may lie on.
const BAR_HEIGHT: f32 = 120.0;
/// The page's note keeps this far from the view's edges and from what it sits above.
const NOTE_GAP: f32 = 8.0;

/// `rect`, moved up until it is clear of every one of `others`.
fn above(mut rect: egui::Rect, others: &[egui::Rect]) -> egui::Rect {
    // Each step clears one of them for good: it never comes down again.
    for _ in 0..others.len() {
        let Some(other) = others.iter().find(|other| other.expand(NOTE_GAP - 0.5).intersects(rect)) else { break };
        rect = rect.translate(egui::vec2(0.0, other.top() - NOTE_GAP - rect.bottom()));
    }
    rect
}

/// What lies along the view's bottom: the History bar, the view's buttons, and the back-up note.
fn along_the_bottom(app: &SolveApp) -> Vec<egui::Rect> {
    let Some(layout) = app.viewport.layout.as_ref().filter(|_| !app.home.open) else { return Vec::new() };
    let panels = layout.panel_obstacles.iter().flatten().map(|panel| crate::panel_runtime::egui_rect(*panel));
    let bars = panels.filter(|bar| bar.bottom() > layout.viewport.bottom() - 24.0 && bar.height() < BAR_HEIGHT);
    bars.chain([layout.navigation]).chain(app.help.sc3000_account.nag_rect()).filter(|rect| rect.is_positive()).collect()
}

/// Where the page's parody note goes, for its size in points ([`Round5::note`]): the bottom left
/// corner, above whatever lies there.
pub fn note_rect(app: &SolveApp) -> Option<egui::Rect> {
    let view = app.viewport.layout.as_ref().filter(|_| !app.home.open)?.viewport;
    let size = app.help.sc3000_round5.note?;
    let corner = view.left_bottom() + egui::vec2(NOTE_GAP, -NOTE_GAP - size.y);
    Some(above(egui::Rect::from_min_size(corner, size), &along_the_bottom(app)))
}

/// How far the page's note must sit above its corner of the view.
pub fn note_lift(app: &SolveApp) -> f32 {
    let bottom = app.viewport.layout.as_ref().map_or(0.0, |layout| layout.viewport.bottom());
    note_rect(app).map_or(0.0, |note| bottom - NOTE_GAP - note.bottom())
}

/// Half as wide as the widest note in the middle of the window.
const HALF_A_NOTE: f32 = 240.0;

/// Where a note in the middle of the window must end to cover nothing along the bottom, the page's
/// own note included where the window is so narrow that it reaches the middle.
pub fn lowest_in_the_middle(app: &SolveApp, window: egui::Rect) -> f32 {
    let middle = egui::Rangef::new(window.center().x - HALF_A_NOTE, window.center().x + HALF_A_NOTE);
    let below = along_the_bottom(app).into_iter().chain(note_rect(app));
    below.filter(|rect| rect.x_range().intersects(middle)).map(|rect| rect.top() - NOTE_GAP).fold(window.bottom(), f32::min)
}

/// Where the view `rect` has its watermark, whose backing is `size` large: clear of what lies along the
/// bottom, and of the page's note.
fn watermark_rect(app: &SolveApp, rect: egui::Rect, size: egui::Vec2) -> egui::Rect {
    let mut others = along_the_bottom(app);
    others.extend(note_rect(app));
    above(egui::Rect::from_min_size(rect.right_bottom() - egui::vec2(16.0, 80.0) + WATERMARK_PAD - size, size), &others)
}

/// Between the watermark's two lines and the edge of the backing behind them.
const WATERMARK_PAD: egui::Vec2 = egui::vec2(8.0, 4.0);

/// How wide the watermark's lines may be in a view this wide: they wrap inside 16 px margins.
fn watermark_wrap(view_width: f32) -> f32 {
    (view_width - 48.0).max(80.0)
}

pub fn watermark(app: &SolveApp, ui: &egui::Ui, rect: egui::Rect) {
    let painter = ui.painter().with_clip_rect(rect);
    let color = ui.visuals().text_color().gamma_multiply(0.55);
    let wrap = watermark_wrap(rect.width());
    let line = |key| painter.layout(text(key), egui::FontId::proportional(12.0), color, wrap);
    let (name, note) = (line("watermark"), line("watermark_note"));
    let size = egui::vec2(name.size().x.max(note.size().x), name.size().y + 4.0 + note.size().y);
    let at = watermark_rect(app, rect, size + 2.0 * WATERMARK_PAD);
    // A faint backing like the page's note's keeps both lines readable over a model, in any language.
    painter.rect_filled(at, 4.0, ui.visuals().extreme_bg_color.gamma_multiply(0.6));
    let lines = at.shrink2(WATERMARK_PAD);
    let bottom = lines.bottom() - note.size().y;
    for (galley, top) in [(name, lines.top()), (note, bottom)] {
        painter.galley(egui::pos2(lines.right() - galley.size().x, top), galley, color);
    }
    crate::scenario::publish_target("sc3000_watermark", at);
    crate::scenario::publish_handle("sc3000_watermark:top_left", at.left_top());
    crate::scenario::publish_handle("sc3000_watermark:bottom_right", at.right_bottom());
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
