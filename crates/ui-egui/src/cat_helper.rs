//! SolidCat: Purrcy, the cat helper.
//!
//! **Purrcy** is a small ginger cat in a card at the bottom right who says hello, offers to sit on
//! the keyboard and can do nothing else. The card has the layout of SolidCraft 3000's Cumulo (a
//! face on the left, the name in the accent tone, the text, a row of three buttons with the first
//! the primary one, and small dim print under it). **Pet me** plays the face's pet animation
//! once; **Feed me** and **Not now** close the card.
//!
//! When she comes: on the very first launch, a few seconds in; after that at most once a run, once
//! the window has been focused and left alone for about two minutes. Never over a dialog or window,
//! never while a command runs or a field is being typed in, and not at all with the off switch
//! (Preferences > General > "Cat helper") off. She keeps nothing, sends nothing, and makes no request.
//!
//! Control protocol handles, while the card is shown: `cat_helper` (the card), `cat_helper:face`,
//! `cat_helper:text`, `cat_helper:pet`, `cat_helper:not_now` and `cat_helper:feed`; counts
//! `cat_helper:on` (1 while shown, else 0) and `cat_helper:frame` (the pet animation's frame, -1
//! when it is not playing). See docs/control-protocol.md.

use solidcraft_ui_text::tr_by_id;

use crate::SolveApp;
use crate::ui_kit;

/// Seconds of focused use before the first-launch visit.
pub const FIRST_AFTER: f64 = 3.0;
/// Seconds the window is focused and left alone before the later visit.
pub const IDLE_AFTER: f64 = 120.0;
/// The pet animation: 15 frames, 10 a second, played once.
pub const PET_FRAMES: usize = 15;
pub const PET_FPS: f64 = 10.0;
/// Seconds the card stays after the last pet frame, then closes.
pub const PET_LINGER: f64 = 1.0;

const FACE_64: &[u8] = include_bytes!("../assets/cat/cat-face-64.png");
const FACE_32: &[u8] = include_bytes!("../assets/cat/cat-face-32.png");
const PET_STRIP: &[u8] = include_bytes!("../assets/cat/pet-me-frames.png");

/// What the person did on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Pet,
    NotNow,
    Feed,
}

/// The overlay cat is petted: it purrs and slow-blinks. The built-in overlay receives the action.
pub fn on_pet(app: &mut SolveApp) {
    crate::cat_overlay::action(app, true);
}

/// The overlay cat is fed: it eats a treat. The built-in overlay receives the action.
pub fn on_feed(app: &mut SolveApp) {
    crate::cat_overlay::action(app, false);
}

/// What [`Helper::tick`] needs to know about the frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// The clock, in seconds.
    pub now: f64,
    /// The window has focus.
    pub focused: bool,
    /// The person pressed, clicked, or moved something this frame.
    pub input: bool,
    /// A dialog or window is open, a command runs, or a field is being typed in.
    pub blocked: bool,
    /// The off switch is on.
    pub enabled: bool,
}

/// Purrcy's comings and goings.
#[derive(Default)]
pub struct Helper {
    previous: Option<f64>,
    /// Seconds of focused use.
    active: f64,
    /// Seconds focused and left alone.
    idle: f64,
    /// The card is shown.
    pub open: bool,
    signal: Option<bool>,
    /// She has come this run: she comes once.
    visited: bool,
    /// [`Helper::visit_now`]: come even if the window is not focused.
    forced: bool,
    /// When (the clock's seconds) Pet me was pressed, while the animation plays or lingers.
    pet_at: Option<f64>,
    textures: Option<Textures>,
    menu_feed: Option<bool>,
}

struct Textures {
    face_64: egui::TextureHandle,
    face_32: egui::TextureHandle,
    pet: Vec<egui::TextureHandle>,
}

impl Helper {
    /// Seconds of focused use.
    pub fn active(&self) -> f64 {
        self.active
    }

    /// Whether she has come this run.
    pub fn visited(&self) -> bool {
        self.visited
    }

    /// Advance the clocks and decide whether she comes. `greeted` is the stored fact that she has
    /// said hello on this computer before.
    pub fn tick(&mut self, frame: Frame, greeted: &mut bool) {
        let delta = self.previous.map_or(0.0, |last| (frame.now - last).clamp(0.0, 1.0));
        self.previous = Some(frame.now);
        if frame.focused {
            self.active += delta;
            self.idle += delta;
        }
        if frame.input {
            self.idle = 0.0;
        }
        if !frame.enabled {
            self.open = false;
            self.pet_at = None;
            return;
        }
        if let Some(at) = self.pet_at
            && frame.now >= at + PET_FRAMES as f64 / PET_FPS + PET_LINGER
        {
            self.close();
        }
        if self.open || self.visited || frame.blocked || !(frame.focused || self.forced) {
            return;
        }
        let first = !*greeted && self.active >= FIRST_AFTER;
        if first || (*greeted && self.idle >= IDLE_AFTER) {
            self.open = true;
            self.visited = true;
            *greeted = true;
        }
    }

    /// Bring the visit forward to the next frame (for tests and the browser check).
    pub fn visit_now(&mut self) {
        self.active = self.active.max(FIRST_AFTER);
        self.idle = self.idle.max(IDLE_AFTER);
        self.forced = true;
    }

    /// A short explicit title-bar reaction, independent of idle visits.
    #[cfg(feature = "solidcat")]
    pub(crate) fn menu_reaction(&mut self, now: f64, feed: bool) {
        self.close();
        self.open = true;
        self.menu_feed = Some(feed);
        self.answer(Answer::Pet, now);
        // The interactive cat itself is petted or fed by the caller (`cat_overlay::action`).
    }

    /// Close the card; she does not come back this run.
    pub fn close(&mut self) {
        self.open = false;
        self.pet_at = None;
        self.menu_feed = None;
    }

    /// The pet animation's frame at `now`: none before Pet me, the last one after it ends.
    pub fn pet_frame(&self, now: f64) -> Option<usize> {
        let at = self.pet_at?;
        Some((((now - at).max(0.0) * PET_FPS) as usize).min(PET_FRAMES - 1))
    }

    /// Whether the pet animation is under way.
    pub fn petting(&self, now: f64) -> bool {
        self.pet_at.is_some_and(|at| now < at + PET_FRAMES as f64 / PET_FPS)
    }

    /// The answer to a button: Pet me plays the animation once and closes after a moment; Feed me
    /// and Not now close the card.
    pub fn answer(&mut self, answer: Answer, now: f64) {
        match answer {
            Answer::Pet => {
                if self.pet_at.is_none() {
                    self.pet_at = Some(now);
                    self.signal = Some(true);
                }
            }
            Answer::Feed => {
                self.signal = Some(false);
                self.close();
            }
            Answer::NotNow => self.close(),
        }
    }
}

/// Something is in the way: a dialog or window is open, a command runs, a field is being typed in.
pub fn blocked(app: &SolveApp, ctx: &egui::Context) -> bool {
    app.dialog.is_some()
        || app.deferred.is_some()
        || app.delete_check.is_some()
        || app.saving.is_some()
        || app.file_picker.is_some()
        || !app.rebuild_queue.is_empty()
        || app.session.provisional
        || app.prefs_window.shell.open
        || app.keymap.open
        || app.ui.palette_open
        || app.help.about
        || ui_kit::Container::modal_input_blocked(ctx)
        || ctx.memory(|memory| memory.top_modal_layer().is_some())
        || ctx.egui_wants_keyboard_input()
}

fn decode(bytes: &[u8]) -> egui::ColorImage {
    let rgba = image::load_from_memory(bytes).expect("the cat art is a PNG").to_rgba8();
    egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
}

/// The pet animation's frames: one row of 64 by 64 pictures.
fn frames(strip: &egui::ColorImage) -> Vec<egui::ColorImage> {
    let [width, height] = strip.size;
    let side = height;
    (0..width / side)
        .map(|n| {
            let mut pixels = Vec::with_capacity(side * side);
            for row in 0..height {
                pixels.extend_from_slice(&strip.pixels[row * width + n * side..row * width + (n + 1) * side]);
            }
            egui::ColorImage { size: [side, side], source_size: egui::vec2(side as f32, side as f32), pixels }
        })
        .collect()
}

fn textures(ctx: &egui::Context) -> Textures {
    let load = |name: &str, image| ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
    Textures {
        face_64: load("cat_helper_face_64", decode(FACE_64)),
        face_32: load("cat_helper_face_32", decode(FACE_32)),
        pet: frames(&decode(PET_STRIP)).into_iter().enumerate().map(|(n, f)| load(&format!("cat_helper_pet_{n}"), f)).collect(),
    }
}

pub fn show(app: &mut SolveApp, ctx: &egui::Context) {
    let frame = Frame {
        now: ctx.input(|i| i.time),
        focused: ctx.input(|i| i.focused),
        input: ctx.input(|i| !i.events.is_empty() || i.pointer.delta() != egui::Vec2::ZERO),
        blocked: blocked(app, ctx),
        enabled: app.preferences.cat_helper || (crate::edition::SOLIDCAT && app.help.cat_helper.menu_feed.is_some()),
    };
    // Preferences owns a transaction. Wait for fresh quiet time after it closes too,
    // so Cancel cannot immediately be followed by an unrelated preference write.
    if app.prefs_window.shell.open {
        app.help.cat_helper.active = 0.0;
        app.help.cat_helper.idle = 0.0;
    }
    let mut greeted = app.preferences.cat_helper_greeted;
    app.help.cat_helper.tick(frame, &mut greeted);
    if greeted != app.preferences.cat_helper_greeted {
        app.preferences.cat_helper_greeted = greeted;
    }
    crate::scenario::publish_count("cat_helper:on", if app.help.cat_helper.open { 1.0 } else { 0.0 });
    crate::scenario::publish_count("cat_helper:frame", app.help.cat_helper.pet_frame(frame.now).map_or(-1.0, |n| n as f64));
    if !app.help.cat_helper.open {
        return;
    }
    // The clocks run while the window is focused, even with nothing else moving.
    ctx.request_repaint_after(std::time::Duration::from_millis(if app.help.cat_helper.petting(frame.now) { 50 } else { 500 }));
    card(&mut app.help.cat_helper, ctx, frame.now);
    if let Some(pet) = app.help.cat_helper.signal.take() {
        if pet {
            on_pet(app);
        } else {
            on_feed(app);
        }
    }
}

fn button(ui: &mut egui::Ui, id: &str, kind: ui_kit::Button, handle: &str) -> bool {
    let response = ui_kit::button(ui, tr_by_id(id), kind);
    crate::scenario::publish_target(handle, response.rect);
    response.clicked()
}

// Toast geometry is tagged with its frame so a dismissed notice reserves no space.
#[cfg(feature = "solidcat")]
pub(crate) fn note_toast(ctx: &egui::Context, rect: egui::Rect) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_default::<(u64, Vec<egui::Rect>)>(egui::Id::new("cat_toasts"));
        if entry.0 != frame {
            *entry = (frame, Vec::new());
        }
        entry.1.push(rect);
    });
}

/// Notes where `name` (the view actions bar, the History strip) was painted this frame, for the
/// card to line up with.
pub(crate) fn note_rect(ctx: &egui::Context, name: &'static str, rect: egui::Rect) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(("cat_helper_rect", name)), (frame, rect)));
}

/// [`note_rect`]'s rect for `name`, painted this frame or the one before (the card may be shown
/// before the view in a frame).
fn noted(ctx: &egui::Context, name: &'static str) -> Option<egui::Rect> {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<(u64, egui::Rect)>(egui::Id::new(("cat_helper_rect", name))))
        .filter(|(seen, _)| frame.saturating_sub(*seen) <= 1)
        .map(|(_, rect)| rect)
}

/// The card's bottom right corner: level with the bottom of the view actions bar (`actions`) and
/// above the History strip (`strip`) when they are shown, else the window's corner; above any toast.
fn corner(screen: egui::Rect, toasts: &[egui::Rect], actions: Option<egui::Rect>, strip: Option<egui::Rect>) -> egui::Pos2 {
    let t = solidcraft_theme::Tokens::get();
    let mut at = screen.right_bottom() - egui::vec2(t.space_8, t.space_8);
    if let Some(actions) = actions {
        at.y = at.y.min(actions.bottom());
    }
    if let Some(strip) = strip {
        at.y = at.y.min(strip.top() - t.space_8);
    }
    for rect in toasts {
        if rect.right() > at.x - t.space_24 * 14.0 {
            at.y = at.y.min(rect.top() - t.space_8);
        }
    }
    at
}

fn card(helper: &mut Helper, ctx: &egui::Context, now: f64) {
    let t = solidcraft_theme::Tokens::get();
    let screen = ctx.content_rect();
    let current = ctx.cumulative_frame_nr();
    let toasts = ctx
        .data(|d| d.get_temp::<(u64, Vec<egui::Rect>)>(egui::Id::new("cat_toasts")))
        .filter(|(frame, _)| *frame == current)
        .map(|(_, rects)| rects)
        .unwrap_or_default();
    let at = if crate::edition::SOLIDCAT {
        corner(screen, &toasts, noted(ctx, "view_actions"), noted(ctx, "history_strip"))
    } else {
        egui::pos2(screen.right() - t.space_16, screen.bottom() - t.space_24 * 8.0)
    };
    let frame = helper.pet_frame(now);
    let textures = helper.textures.get_or_insert_with(|| textures(ctx));
    let mut answer = None;
    let shown = ui_kit::Container::new(ctx, ui_kit::Surface::Popup)
        .area(egui::Id::unique("cat_helper"))
        .order(egui::Order::Foreground)
        // Bottom right, clear of the view's toasts and the status bar.
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(at)
        .show(ctx, |ui| {
            let popup = ui_kit::Container::popup_frame(ui.style());
            ui_kit::Container::show_backing(ui, popup, |ui| {
                ui.set_max_width(t.space_24 * 14.0);
                ui.horizontal_top(|ui| {
                    // The 32 px face at a small interface scale, the 64 px one otherwise.
                    let side = t.space_24 * 2.0;
                    let (face, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                    let texture = match frame {
                        Some(n) => &textures.pet[n.min(textures.pet.len() - 1)],
                        None if side * ctx.pixels_per_point() < 48.0 => &textures.face_32,
                        None => &textures.face_64,
                    };
                    ui.painter().image(texture.id(), face, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), t.file_image_tint);
                    crate::scenario::publish_rect("cat_helper:face", face);
                    ui.vertical(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.label(egui::RichText::new(crate::tr!("cat.helper.name")).strong().color(t.accent));
                        if helper.menu_feed == Some(true) {
                            let (bowl, _) = ui.allocate_exact_size(egui::vec2(t.space_24, t.space_16), egui::Sense::hover());
                            let stroke = egui::Stroke::new(1.5, t.accent);
                            let rim = bowl.top() + t.space_4;
                            ui.painter().line_segment([egui::pos2(bowl.left(), rim), egui::pos2(bowl.right(), rim)], stroke);
                            ui.painter().add(egui::Shape::line(
                                vec![
                                    egui::pos2(bowl.left(), rim),
                                    egui::pos2(bowl.left() + t.space_4, bowl.bottom()),
                                    egui::pos2(bowl.right() - t.space_4, bowl.bottom()),
                                    egui::pos2(bowl.right(), rim),
                                ],
                                stroke,
                            ));
                        }
                        let text = ui.label(match helper.menu_feed {
                            Some(true) => crate::tr!("cat.menu.fed"),
                            Some(false) => crate::tr!("cat.menu.purr"),
                            None => crate::tr!("cat.helper.hello"),
                        });
                        crate::scenario::publish_rect("cat_helper:text", text.rect);
                        if helper.menu_feed.is_none() {
                            ui.horizontal_wrapped(|ui| {
                                if button(ui, "cat.helper.pet", ui_kit::Button::Primary, "cat_helper:pet") {
                                    answer = Some(Answer::Pet);
                                }
                                if button(ui, "cat.helper.not_now", ui_kit::Button::Normal, "cat_helper:not_now") {
                                    answer = Some(Answer::NotNow);
                                }
                                if button(ui, "cat.helper.feed", ui_kit::Button::Normal, "cat_helper:feed") {
                                    answer = Some(Answer::Feed);
                                }
                            });
                        }
                        ui.label(egui::RichText::new(crate::tr!("cat.helper.parody")).small().color(t.text_dim));
                    });
                });
            });
        });
    crate::scenario::publish_rect("cat_helper", shown.response.rect);
    // The cat is told where the card is, so it sits on top of it rather than walking under it.
    solidcraft_ui_kit::overlay_edges::record(ctx, shown.response.layer_id, shown.response.rect, solidcraft_ui_kit::overlay_edges::kinds::PANEL);
    if let Some(answer) = answer {
        helper.answer(answer, now);
    }
}

#[cfg(test)]
#[path = "cat_helper_tests.rs"]
mod tests;
