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
//! In SolidCat she speaks from the cat in the view. The box is beside that cat only while it sits
//! still in the bottom right corner. A message from a cat that walks, sits elsewhere, or is out of
//! sight is a normal toast (`cat_helper:toast`) with the same buttons, and it stays one until answered.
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

/// What the person did on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Pet,
    NotNow,
    Feed,
    Yarn,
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
    yarn_signal: bool,
    yarn_out: bool,
    /// She has come this run: she comes once.
    visited: bool,
    /// [`Helper::visit_now`]: come even if the window is not focused.
    forced: bool,
    /// When (the clock's seconds) Pet me was pressed, while the animation plays or lingers.
    pet_at: Option<f64>,
    textures: Option<Textures>,
    menu_feed: Option<bool>,
    snooze_until: f64,
    nudge_minutes: Option<u32>,
    nudge_answer: Option<bool>,
    rest: Rest,
    /// Where the message on screen goes. Set when it opens: a toast stays a toast.
    place: Option<MessagePlace>,
}

/// Where SolidCat's message goes: a box beside a cat that sits still in the corner, and the
/// normal toast for any other cat, or none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MessagePlace {
    /// Beside the cat, which rests at this rect.
    Box(egui::Rect),
    Toast,
}

/// Seconds the cat keeps its place before it counts as still.
const STILL_AFTER: f64 = 0.6;
/// Points the cat's place may shift while it still counts as the same place.
const STILL_WITHIN: f32 = 1.5;
/// Points between a cat in the corner and the corner itself, at most.
const CORNER_WITHIN: f32 = 32.0;

/// How long the cat has kept its place.
#[derive(Default)]
struct Rest {
    at: Option<(egui::Rect, f64)>,
}

impl Rest {
    /// Follow the cat; gives its resting place once it has kept it for [`STILL_AFTER`].
    fn follow(&mut self, sprite: Option<egui::Rect>, now: f64) -> Option<egui::Rect> {
        let Some(sprite) = sprite else {
            self.at = None;
            return None;
        };
        match self.at {
            Some((at, since)) if (at.min - sprite.min).abs().max_elem() <= STILL_WITHIN && (at.max - sprite.max).abs().max_elem() <= STILL_WITHIN => {
                (now - since >= STILL_AFTER).then_some(at)
            }
            _ => {
                self.at = Some((sprite, now));
                None
            }
        }
    }
}

/// Whether a cat at `sprite` sits in the bottom right corner, whose point on the floor is `corner`.
fn in_corner(sprite: egui::Rect, corner: egui::Pos2) -> bool {
    (sprite.right_bottom() - corner).abs().max_elem() <= CORNER_WITHIN
}

/// The place of a message: `was` is where it is now, `resting` a still cat's place.
fn message_place(was: Option<MessagePlace>, resting: Option<egui::Rect>, corner: Option<egui::Pos2>) -> MessagePlace {
    if was == Some(MessagePlace::Toast) {
        return MessagePlace::Toast;
    }
    match (resting, corner) {
        (Some(cat), Some(corner)) if in_corner(cat, corner) => MessagePlace::Box(cat),
        _ => MessagePlace::Toast,
    }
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
        // The interactive cat itself is petted or fed by the caller (`cat_overlay::action`), so
        // the card's own pet signal would pet it a second time, and pet it after a treat.
        self.signal = None;
    }

    /// What SolidCat says now.
    fn message(&self) -> String {
        if let Some(n) = self.nudge_minutes {
            return crate::tr!("cat.nudge.question", n = &n.to_string());
        }
        match self.menu_feed {
            Some(true) => crate::tr!("cat.menu.fed").to_string(),
            Some(false) => crate::tr!("cat.menu.purr").to_string(),
            None => crate::tr!("cat.helper.hello").to_string(),
        }
    }

    /// Close the card; she does not come back this run.
    pub fn close(&mut self) {
        self.open = false;
        self.pet_at = None;
        self.menu_feed = None;
    }

    /// Say nothing for now: no message shows, and the quiet time starts again. A visit cut short
    /// does not count as this run's visit.
    fn hush(&mut self, now: f64) {
        if self.open && self.menu_feed.is_none() && self.pet_at.is_none() {
            self.visited = false;
        }
        self.close();
        self.previous = Some(now);
        self.active = 0.0;
        self.idle = 0.0;
        self.nudge_minutes = None;
        self.place = None;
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
            Answer::Yarn => self.yarn_signal = true,
            Answer::NotNow => self.close(),
        }
    }
}

/// The Learn plugin's panel is open. A learner would read a message as part of the lesson.
fn learning(app: &SolveApp) -> bool {
    app.session.plugin_state.timer_open_plugins.as_ref().is_some_and(|open| open.contains("learn"))
}

/// Something is in the way: a dialog or window is open, a command runs, a field is being typed in.
pub fn blocked(app: &SolveApp, ctx: &egui::Context) -> bool {
    app.dialog.is_some()
        || app.deferred.is_some()
        || app.delete_check.is_some()
        || app.saving.is_some()
        || app.file_picker.is_some()
        || app.disk_prompt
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
    let Ok(image) = image::load_from_memory(bytes) else {
        // Keep the helper usable if bundled artwork cannot be decoded. A square also
        // supplies one transparent animation frame to the strip loader.
        return egui::ColorImage::new([1, 1], vec![egui::Color32::TRANSPARENT]);
    };
    let rgba = image.to_rgba8();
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

/// The pet animation's frames as textures, named from `name`: none until its picture is here.
pub(crate) fn pet_textures(ctx: &egui::Context, name: &str) -> Vec<egui::TextureHandle> {
    let load = |(n, image)| ctx.load_texture(format!("{name}_{n}"), image, egui::TextureOptions::LINEAR);
    let Some(strip) = crate::cat_pictures::bytes(crate::cat_pictures::PET) else { return Vec::new() };
    frames(&decode(strip)).into_iter().enumerate().map(load).collect()
}

fn textures(ctx: &egui::Context) -> Textures {
    let load = |name: &str, image| ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
    Textures {
        face_64: load("cat_helper_face_64", decode(FACE_64)),
        face_32: load("cat_helper_face_32", decode(FACE_32)),
        pet: pet_textures(ctx, "cat_helper_pet"),
    }
}

pub(crate) fn nudge_due(dirty: bool, minutes: f32, enabled: bool, threshold: u32, now: f64, snooze: f64) -> bool {
    dirty && enabled && minutes >= threshold.clamp(1, 120) as f32 && now >= snooze
}

pub(crate) fn save_nudge(app: &SolveApp) -> bool {
    let (dirty, minutes) = crate::plugin_shaders::unsaved_values(app);
    crate::edition::SOLIDCAT
        && nudge_due(
            dirty != 0,
            minutes,
            app.preferences.cat_save_nudge,
            app.preferences.cat_save_nudge_minutes,
            crate::now_ms() / 1000.0,
            app.help.cat_helper.snooze_until,
        )
}

/// Publish before chrome is painted, including pages that return early from `cad_ui`.
#[cfg(feature = "solidcat")]
pub(crate) fn prepare(app: &SolveApp, ctx: &egui::Context) {
    let due = save_nudge(app);
    let changed = ctx.data_mut(|d| {
        let id = egui::Id::unique("cat_save_nudge");
        let changed = d.get_temp::<bool>(id) != Some(due);
        d.insert_temp(id, due);
        changed
    });
    if changed {
        let (dirty, minutes) = crate::plugin_shaders::unsaved_values(app);
        log::info!("cat: save nudge due={due} dirty={dirty} minutes={minutes:.3} threshold={}", app.preferences.cat_save_nudge_minutes);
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
    if learning(app) {
        app.help.cat_helper.hush(frame.now);
        crate::scenario::publish_count("cat_helper:on", 0.0);
        crate::scenario::publish_count("cat_helper:frame", -1.0);
        return;
    }
    let due = save_nudge(app);
    let sprite = crate::plugin_overlay::cat_sprite(app, ctx);
    let resting = app.help.cat_helper.rest.follow(sprite, frame.now);
    app.help.cat_helper.nudge_minutes = if due && !frame.blocked { Some(crate::plugin_shaders::unsaved_values(app).1.floor() as u32) } else { None };
    let mut greeted = app.preferences.cat_helper_greeted;
    app.help.cat_helper.tick(frame, &mut greeted);
    if greeted != app.preferences.cat_helper_greeted {
        app.preferences.cat_helper_greeted = greeted;
    }
    crate::scenario::publish_count("cat_helper:on", if app.help.cat_helper.open { 1.0 } else { 0.0 });
    crate::scenario::publish_count("cat_helper:frame", app.help.cat_helper.pet_frame(frame.now).map_or(-1.0, |n| n as f64));
    if !app.help.cat_helper.open && app.help.cat_helper.nudge_minutes.is_none() {
        app.help.cat_helper.place = None;
        return;
    }
    if crate::edition::SOLIDCAT {
        // A cat that is switched off says nothing.
        if !crate::cat_overlay::is_on(app) {
            app.help.cat_helper.place = None;
            return;
        }
        let view = crate::plugin_overlay::cat_view(ctx);
        let corner = view.map(|view| corner(view, &[], noted(ctx, "view_actions"), noted(ctx, "history_strip")));
        let place = message_place(app.help.cat_helper.place, resting, corner);
        app.help.cat_helper.place = Some(place);
    }
    // The clocks run while the window is focused, even with nothing else moving.
    ctx.request_repaint_after(std::time::Duration::from_millis(if app.help.cat_helper.petting(frame.now) { 50 } else { 500 }));
    app.help.cat_helper.yarn_out = app.cat_signals.yarn_out(crate::now_ms() / 1000.0);
    card(&mut app.help.cat_helper, ctx, frame.now);
    settle(app);
}

/// Act on the buttons pressed in the box or the toast.
fn settle(app: &mut SolveApp) {
    if std::mem::take(&mut app.help.cat_helper.yarn_signal) {
        app.cat_signals.toggle_yarn(crate::now_ms() / 1000.0);
    }
    if let Some(save) = app.help.cat_helper.nudge_answer.take() {
        app.help.cat_helper.snooze_until = crate::now_ms() / 1000.0 + f64::from(app.preferences.cat_save_nudge_minutes.clamp(1, 120)) * 60.0;
        if save {
            log::info!("cat: save nudge -> save");
            crate::toolbar::save(app);
        } else {
            log::info!("cat: save nudge -> later");
        }
    }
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
        let entry = d.get_temp_mut_or_default::<(u64, Vec<egui::Rect>)>(egui::Id::unique("cat_toasts"));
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
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("cat_helper_rect", name)), (frame, rect)));
}

/// [`note_rect`]'s rect for `name`, painted this frame or the one before (the card may be shown
/// before the view in a frame).
fn noted(ctx: &egui::Context, name: &'static str) -> Option<egui::Rect> {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<(u64, egui::Rect)>(egui::Id::unique(("cat_helper_rect", name))))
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

/// Supply a floor at the painted controls' baseline, in overlay view points.
/// Real panels remain obstacles and may provide a higher perch.
pub(crate) fn resting_edge(ctx: &egui::Context, view: egui::Rect) -> solidcraft_ui_kit::overlay_edges::Listed {
    floor_edge(view, noted(ctx, "view_actions"), noted(ctx, "history_strip"))
}

fn floor_edge(view: egui::Rect, actions: Option<egui::Rect>, strip: Option<egui::Rect>) -> solidcraft_ui_kit::overlay_edges::Listed {
    let at = corner(view, &[], actions, strip);
    solidcraft_ui_kit::overlay_edges::Listed { rect: [0.0, at.y - view.top(), view.width(), 1.0], kind: solidcraft_ui_kit::overlay_edges::kinds::BAR }
}

fn card(helper: &mut Helper, ctx: &egui::Context, now: f64) {
    if crate::edition::SOLIDCAT {
        if let Some(MessagePlace::Box(cat)) = helper.place {
            bubble(helper, ctx, now, cat);
        }
        return;
    }
    let t = solidcraft_theme::Tokens::get();
    let screen = ctx.content_rect();
    let current = ctx.cumulative_frame_nr();
    let toasts = ctx
        .data(|d| d.get_temp::<(u64, Vec<egui::Rect>)>(egui::Id::unique("cat_toasts")))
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
                        Some(n) => textures.pet.get(n).or(textures.pet.last()).unwrap_or(&textures.face_64),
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
                                if crate::edition::SOLIDCAT {
                                    let label: &str = if helper.yarn_out { crate::tr!("cat.yarn.away") } else { crate::tr!("cat.yarn.ball") };
                                    let response = ui_kit::button(ui, label, ui_kit::Button::Normal);
                                    crate::scenario::publish_target("cat_helper:yarn", response.rect);
                                    if response.clicked() {
                                        answer = Some(Answer::Yarn);
                                    }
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

/// Choose a body beside the head. Flip at the screen edge.
fn bubble_rect(screen: egui::Rect, head: egui::Pos2, size: egui::Vec2) -> egui::Rect {
    let gap = egui::vec2(25.0, 25.0);
    let right = head + gap;
    let left = head - size - gap;
    let candidate = egui::pos2(
        if egui::Rect::from_min_size(right, size).right() <= screen.right() { right.x } else { left.x },
        if left.y >= screen.top() { left.y } else { right.y },
    );
    let limit = (screen.max - size).max(screen.min);
    egui::Rect::from_min_size(candidate.max(screen.min).min(limit), size)
}

fn bubble_tail(body: egui::Rect, head: egui::Pos2) -> Vec<egui::Pos2> {
    let x = head.x.clamp(body.left() + 16.0, body.right() - 16.0);
    let y = if head.y < body.center().y { body.top() } else { body.bottom() };
    vec![egui::pos2(x - 10.0, y), head, egui::pos2(x + 10.0, y)]
}

/// A message waits for the normal toast.
#[cfg(feature = "solidcat")]
pub(crate) fn toast_pending(app: &SolveApp) -> bool {
    let helper = &app.help.cat_helper;
    helper.place == Some(MessagePlace::Toast) && (helper.open || helper.nudge_minutes.is_some())
}

/// The message as a normal toast: the box's buttons and handles in the toast corner. Returns its rect.
#[cfg(feature = "solidcat")]
pub(crate) fn toast(app: &mut SolveApp, ui: &egui::Ui, free: egui::Rect) -> Option<egui::Rect> {
    use ui_kit::toast::{Action, Extras, Lead};
    if !toast_pending(app) {
        return None;
    }
    let now = ui.input(|i| i.time);
    let helper = &mut app.help.cat_helper;
    let nudge = helper.nudge_minutes.is_some();
    let reaction = !nudge && helper.menu_feed.is_some();
    let mut text = helper.message();
    if !nudge && !reaction {
        text = format!("{text}\n{}", crate::tr!("cat.helper.parody"));
    }
    let yarn: &str = if helper.yarn_out { crate::tr!("cat.yarn.away") } else { crate::tr!("cat.yarn.ball") };
    let actions: Vec<(&str, Action, &str)> = if nudge {
        vec![
            (crate::tr!("cat.nudge.later"), Action::Secondary, "cat_helper:later"),
            (crate::tr!("cat.nudge.save"), Action::Primary, "cat_helper:save"),
        ]
    } else if reaction {
        Vec::new()
    } else {
        vec![
            (crate::tr!("cat.helper.not_now"), Action::Secondary, "cat_helper:not_now"),
            (yarn, Action::Secondary, "cat_helper:yarn"),
            (crate::tr!("cat.helper.feed"), Action::Secondary, "cat_helper:feed"),
            (crate::tr!("cat.helper.pet"), Action::Primary, "cat_helper:pet"),
        ]
    };
    let labels: Vec<(&str, Action)> = actions.iter().map(|(label, kind, _)| (*label, *kind)).collect();
    let extras = Extras { close: Some("cat_helper:close"), ..Default::default() };
    let place = match crate::viewport::ToastPlace::current(ui.ctx()) {
        crate::viewport::ToastPlace::Corner => ui_kit::toast::Place::Corner,
        crate::viewport::ToastPlace::Centre => ui_kit::toast::Place::Centre,
    };
    let shown = ui_kit::toast::show(ui, free, place, text, Lead::Dot(false), &labels, extras)?;
    note_toast(ui.ctx(), shown.rect);
    crate::scenario::publish_rect("cat_helper", shown.rect);
    crate::scenario::publish_rect("cat_helper:text", shown.rect);
    crate::scenario::publish_rect("cat_helper:toast", shown.rect);
    for ((_, _, handle), button) in actions.iter().zip(&shown.buttons) {
        crate::scenario::publish_target(handle, *button);
    }
    let pressed = shown.clicked.and_then(|i| actions.get(i)).map(|(_, _, handle)| *handle);
    if nudge {
        match pressed {
            Some("cat_helper:save") => helper.nudge_answer = Some(true),
            Some(_) => helper.nudge_answer = Some(false),
            None if shown.closed => helper.nudge_answer = Some(false),
            None => {}
        }
    } else {
        let answer = match pressed {
            Some("cat_helper:pet") => Some(Answer::Pet),
            Some("cat_helper:feed") => Some(Answer::Feed),
            Some("cat_helper:yarn") => Some(Answer::Yarn),
            Some(_) => Some(Answer::NotNow),
            None => shown.closed.then_some(Answer::NotNow),
        };
        if let Some(answer) = answer {
            helper.answer(answer, now);
        }
    }
    settle(app);
    Some(shown.rect)
}

fn bubble(helper: &mut Helper, ctx: &egui::Context, now: f64, sprite: egui::Rect) {
    let t = solidcraft_theme::Tokens::get();
    // A fixed point of the resting cat: the box holds still however the cat turns its head.
    let head = egui::pos2(sprite.left() + sprite.width() * 0.2, sprite.top() + sprite.height() * 0.22);
    let text = helper.message();
    let footnote = crate::tr!("cat.helper.parody").to_string();
    let style = ctx.global_style();
    let small_font = egui::TextStyle::Small.resolve(&style);
    let width = ctx.fonts_mut(|f| {
        let foot = f.layout_no_wrap(footnote.clone(), small_font, t.text_dim).size().x;
        // The footnote sets the width (on one line); the message wraps inside it.
        foot.max(300.0)
    });
    let size_key = egui::Id::unique("cat_bubble_size");
    let size = ctx.data(|d| d.get_temp::<egui::Vec2>(size_key)).unwrap_or(egui::vec2(width + 24.0, 150.0));
    let body = bubble_rect(ctx.content_rect().shrink(8.0), head, size);
    let mut answer = None;
    let shown = ui_kit::Container::new(ctx, ui_kit::Surface::Popup)
        .area(egui::Id::unique("cat_helper"))
        .order(egui::Order::Foreground)
        .fixed_pos(body.min)
        .show(ctx, |ui| {
            let popup = ui_kit::Container::popup_frame(ui.style());
            ui_kit::Container::show_backing(ui, popup, |ui| {
                ui.set_width(width);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let text = ui.label(&text);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                crate::scenario::publish_rect("cat_helper:text", text.rect);
                ui.horizontal(|ui| {
                    if helper.nudge_minutes.is_some() {
                        if button(ui, "cat.nudge.save", ui_kit::Button::Primary, "cat_helper:save") {
                            helper.nudge_answer = Some(true);
                        }
                        if button(ui, "cat.nudge.later", ui_kit::Button::Normal, "cat_helper:later") {
                            helper.nudge_answer = Some(false);
                        }
                    } else if helper.menu_feed.is_none() {
                        if button(ui, "cat.helper.pet", ui_kit::Button::Primary, "cat_helper:pet") {
                            answer = Some(Answer::Pet);
                        }
                        if button(ui, "cat.helper.not_now", ui_kit::Button::Normal, "cat_helper:not_now") {
                            answer = Some(Answer::NotNow);
                        }
                        if crate::edition::SOLIDCAT {
                            let label: &str = if helper.yarn_out { crate::tr!("cat.yarn.away") } else { crate::tr!("cat.yarn.ball") };
                            let response = ui_kit::button(ui, label, ui_kit::Button::Normal);
                            crate::scenario::publish_target("cat_helper:yarn", response.rect);
                            if response.clicked() {
                                answer = Some(Answer::Yarn);
                            }
                        }
                        if button(ui, "cat.helper.feed", ui_kit::Button::Normal, "cat_helper:feed") {
                            answer = Some(Answer::Feed);
                        }
                    }
                });
                ui.label(egui::RichText::new(&footnote).small().color(t.text_dim));
            });
        });
    let rect = shown.response.rect;
    ctx.data_mut(|d| d.insert_temp(size_key, rect.size()));
    let popup = ui_kit::Container::popup_frame(&style);
    ctx.layer_painter(shown.response.layer_id).add(egui::Shape::convex_polygon(bubble_tail(rect, head), popup.fill, popup.stroke));
    crate::scenario::publish_rect("cat_helper", rect);
    crate::scenario::publish_rect("cat_helper:face", sprite);
    // The bubble follows the head: listing it as an obstacle makes its own cat stand on it.
    if !crate::edition::SOLIDCAT {
        solidcraft_ui_kit::overlay_edges::record(ctx, shown.response.layer_id, rect, solidcraft_ui_kit::overlay_edges::kinds::PANEL);
    }
    if let Some(answer) = answer {
        helper.answer(answer, now);
    }
}

#[cfg(test)]
#[path = "cat_helper_tests.rs"]
mod tests;
