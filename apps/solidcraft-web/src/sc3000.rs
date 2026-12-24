//! Browser-local cloud theatre. No request or design data enters this state.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
use solidcraft_ui_egui::ui_kit::{self, Container, Surface};
use solidcraft_ui_text::tr_by_id;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scene {
    Update(f64),
    Sync(f64),
    Conflict,
    Outage(f64),
    FilletOutage,
    DrawingPdf { reported: bool },
}

pub(crate) fn update_progress(elapsed: f64) -> f32 {
    (elapsed / 2.0).clamp(0.0, 0.99) as f32
}

pub(crate) struct Cloud {
    pub(crate) scene: Option<Scene>,
    pub(crate) popup_blocked: bool,
    pub(crate) phone: crate::sc3000_phone::Phone,
    pub(crate) banner_at: f64,
    pub(crate) dismissals: u8,
    /// Where the banner's Dismiss was drawn this frame. Published after the app has drawn: the app
    /// starts its frame by clearing every published target, and the banner draws before it.
    dismiss: Option<egui::Rect>,
    /// The bottom strip's height last told to the page (CSS px), so the parody note sits above it.
    note_lift: [f32; 2],
    /// The parody note's text last given to the page, in the person's language.
    note_text: String,
    active: f64,
    previous: Option<f64>,
    next_outage: f64,
    saves: u64,
    pending_save: bool,
    pending_outage: bool,
    pending_fillet: bool,
    fillets_seen: u64,
    fillet_times: std::collections::VecDeque<f64>,
    fillet_notice_after: f64,
    date: String,
    build: String,
    toast: Option<(Toast, f64)>,
    /// The units menu's parsecs picks seen so far.
    parsecs: u64,
    konami: usize,
    last_search: String,
    pending_tip: bool,
    tip_index: usize,
    /// The About window sometimes shows the cloud version string; set once per load.
    pub(crate) odd_version: bool,
    offline: bool,
    offline_dismissed: bool,
}

/// Small dismissible notes in a bottom strip. None of them touches the design.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Toast {
    Salmon,
    Credits,
    Upload,
    Tip,
    Parsecs,
    Phone,
}

impl Toast {
    fn seconds(self) -> f64 {
        match self {
            Toast::Salmon => 5.0,
            Toast::Credits => 6.0,
            Toast::Upload => 2.0,
            Toast::Tip => 10.0,
            Toast::Parsecs | Toast::Phone => 10.0,
        }
    }
}

const TIPS: [&str; 4] = ["sc3000.web.tip_0", "sc3000.web.tip_1", "sc3000.web.tip_2", "sc3000.web.tip_3"];
const KONAMI: [egui::Key; 10] = [
    egui::Key::ArrowUp,
    egui::Key::ArrowUp,
    egui::Key::ArrowDown,
    egui::Key::ArrowDown,
    egui::Key::ArrowLeft,
    egui::Key::ArrowRight,
    egui::Key::ArrowLeft,
    egui::Key::ArrowRight,
    egui::Key::B,
    egui::Key::A,
];

/// Progress through the Konami code after `key`; a full match returns `KONAMI.len()`.
pub(crate) fn konami_step(progress: usize, key: egui::Key) -> usize {
    if KONAMI.get(progress) == Some(&key) {
        progress + 1
    } else if key == KONAMI[0] {
        1
    } else {
        0
    }
}

/// The fake upload bar's percentage: 100, then 99, then 100 again over two seconds.
pub(crate) fn upload_percent(elapsed: f64) -> u32 {
    if (0.67..1.33).contains(&elapsed) { 99 } else { 100 }
}

/// True for the search words that dispatch the salmon.
pub(crate) fn salmon_query(text: &str) -> bool {
    matches!(text.trim().to_lowercase().as_str(), "salmon" | "fish")
}

#[cfg(target_arch = "wasm32")]
fn chance(probability: f64) -> bool {
    js_sys::Math::random() < probability
}

#[cfg(not(target_arch = "wasm32"))]
fn chance(_probability: f64) -> bool {
    false
}

#[cfg(target_arch = "wasm32")]
fn browser_online() -> bool {
    let Some(window) = web_sys::window() else { return true };
    let Ok(navigator) = js_sys::Reflect::get(&window, &"navigator".into()) else { return true };
    js_sys::Reflect::get(&navigator, &"onLine".into()).ok().and_then(|v| v.as_bool()).unwrap_or(true)
}

#[cfg(not(target_arch = "wasm32"))]
fn browser_online() -> bool {
    true
}

/// Tell the page how far up the parody note must sit: the strip's height, and what the app has above it (CSS px).
#[cfg(target_arch = "wasm32")]
fn set_note_lift([strip, bars]: [f32; 2]) {
    use wasm_bindgen::{JsCast, JsValue};
    let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) else { return };
    let Ok(style) = js_sys::Reflect::get(&root, &"style".into()) else { return };
    let Ok(set) = js_sys::Reflect::get(&style, &"setProperty".into()).and_then(|f| f.dyn_into::<js_sys::Function>().map_err(JsValue::from)) else {
        return;
    };
    for (name, px) in [("--sc3000-strip", strip), ("--sc3000-bars", bars)] {
        let _ = set.call2(&style, &name.into(), &format!("{px}px").into());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_note_lift(_lift: [f32; 2]) {}

/// How large the page's parody note is (CSS px).
#[cfg(target_arch = "wasm32")]
pub(crate) fn note_size() -> Option<egui::Vec2> {
    let note = web_sys::window()?.document()?.get_element_by_id("sc3000-note")?.get_bounding_client_rect();
    Some(egui::vec2(note.width() as f32, note.height() as f32))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub(crate) fn note_size() -> Option<egui::Vec2> {
    None
}

/// Put the parody note's text, either side of its SolidCraft link, in the person's language. Plain
/// text (`textContent`), never markup.
#[cfg(target_arch = "wasm32")]
fn set_note_text(before: &str, after: &str) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    for (id, text) in [("sc3000-note-before", before), ("sc3000-note-after", after)] {
        if let Some(element) = document.get_element_by_id(id) {
            let _ = js_sys::Reflect::set(&element, &"textContent".into(), &text.into());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_note_text(_before: &str, _after: &str) {}

impl Cloud {
    pub(crate) fn new(daily_update: bool, date: String, build: String) -> Self {
        Self {
            scene: daily_update.then_some(Scene::Update(0.0)),
            phone: Default::default(),
            popup_blocked: false,
            banner_at: 0.0,
            dismissals: 0,
            dismiss: None,
            note_lift: [0.0; 2],
            note_text: String::new(),
            active: 0.0,
            previous: None,
            next_outage: 600.0,
            pending_outage: false,
            pending_fillet: false,
            fillets_seen: 0,
            fillet_times: Default::default(),
            fillet_notice_after: 0.0,
            saves: 0,
            pending_save: false,
            date,
            build,
            toast: None,
            parsecs: 0,
            konami: 0,
            last_search: String::new(),
            pending_tip: false,
            tip_index: 0,
            odd_version: false,
            offline: false,
            offline_dismissed: false,
        }
    }

    /// A UI-only export choice. No engine command, file, network request or design is changed.
    pub(crate) fn drawing_pdf_export(&mut self) {
        self.scene = Some(Scene::DrawingPdf { reported: false });
    }

    /// Full-window incident desk: original cloud theatre, using the same kit and theme as the other scenes.
    fn drawing_pdf_screen(&mut self, ctx: &egui::Context, mut reported: bool) {
        let t = solidcraft_theme::Tokens::get();
        let bounds = ctx.content_rect();
        let pad = t.space_16;
        let mut relaunch = false;
        Container::new(ctx, Surface::Window).modal(egui::Id::unique("sc3000_pdf_incident")).backdrop_color(t.panel).show(ctx, |ui| {
            ui.set_min_size((bounds.size() - egui::vec2(pad * 2.0, pad * 2.0)).max(egui::Vec2::ZERO));
            ui.set_max_size(ui.min_size());
            egui::ScrollArea::vertical().show(ui, |ui| {
                let width = ui.available_width().min(t.form_card_width * 1.5);
                ui.add_space(if bounds.height() > 600.0 { t.space_24 * 2.0 } else { t.space_8 });
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.label(egui::RichText::new(solidcraft_ui_egui::tr!("sc3000.pdf.station")).monospace().color(t.text_dim));
                        ui.separator();
                        ui.add_space(t.space_24);
                        // A stalled paper packet between a sheet and three cloud-service slots.
                        // Original code-drawn art; no remote asset or product mark.
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(200.0, 84.0), egui::Sense::hover());
                        let at = |x, y| rect.min + egui::vec2(x, y);
                        let pen = egui::Stroke::new(2.0, t.accent);
                        let sheet = egui::Rect::from_min_size(at(2.0, 8.0), egui::vec2(42.0, 58.0));
                        ui.painter().rect_stroke(sheet, 0.0, pen, egui::StrokeKind::Inside);
                        for y in [23.0, 34.0, 45.0] {
                            ui.painter().line_segment([at(11.0, y), at(34.0, y)], pen);
                        }
                        for x in [57.0, 70.0, 105.0, 118.0] {
                            ui.painter().line_segment([at(x, 37.0), at(x + 6.0, 37.0)], pen);
                        }
                        let error = egui::Stroke::new(2.0, t.error);
                        ui.painter().line_segment([at(84.0, 29.0), at(96.0, 45.0)], error);
                        ui.painter().line_segment([at(84.0, 45.0), at(96.0, 29.0)], error);
                        for y in [8.0, 29.0, 50.0] {
                            let slot = egui::Rect::from_min_size(at(140.0, y), egui::vec2(54.0, 17.0));
                            ui.painter().rect_stroke(slot, 0.0, pen, egui::StrokeKind::Inside);
                            ui.painter().circle_filled(at(182.0, y + 8.0), 2.5, t.error);
                        }
                        ui.label(egui::RichText::new(solidcraft_ui_egui::tr!("sc3000.pdf.title")).size(t.font_title).strong());
                        ui.add_space(t.space_12);
                        ui.label(solidcraft_ui_egui::tr!("sc3000.pdf.body"));
                        ui.add_space(t.space_16);
                        ui.label(egui::RichText::new(solidcraft_ui_egui::tr!("sc3000.pdf.code")).monospace().color(t.error));
                        ui.label(egui::RichText::new(solidcraft_ui_egui::tr!("sc3000.pdf.status")).monospace().small().color(t.text_dim));
                        ui.add_space(t.space_16);
                        ui.label(solidcraft_ui_egui::tr!("sc3000.pdf.recovery"));
                        ui.add_space(t.space_24);
                        ui.horizontal_wrapped(|ui| {
                            if ui_kit::button(ui, solidcraft_ui_egui::tr!("sc3000.pdf.report"), ui_kit::Button::Normal).clicked() {
                                reported = true;
                            }
                            relaunch |= ui_kit::button(ui, solidcraft_ui_egui::tr!("sc3000.pdf.relaunch"), ui_kit::Button::Normal).clicked();
                        });
                        if reported {
                            ui.label(solidcraft_ui_egui::tr!("sc3000.pdf.sent"));
                        }
                        ui.add_space(t.space_24);
                        ui.separator();
                        ui.label(egui::RichText::new(solidcraft_ui_egui::tr!("sc3000.pdf.footer")).small().color(t.text_dim));
                    });
                });
            });
        });
        self.scene = if relaunch { None } else { Some(Scene::DrawingPdf { reported }) };
    }

    /// Starts a note, replacing any note already showing.
    pub(crate) fn toast(&mut self, toast: Toast, now: f64) {
        self.toast = Some((toast, now));
    }

    /// Hidden triggers and timed notes. Reads input only; it never changes the design.
    fn extras(&mut self, ctx: &egui::Context, now: f64, search: &str) {
        self.toast = self.toast.filter(|(toast, start)| now - start < toast.seconds());
        let keys: Vec<egui::Key> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, repeat: false, .. } => Some(*key),
                    _ => None,
                })
                .collect()
        });
        for key in keys {
            self.konami = konami_step(self.konami, key);
            if self.konami == KONAMI.len() {
                self.konami = 0;
                self.toast(Toast::Credits, now);
            }
        }
        let wants_salmon = salmon_query(search);
        if wants_salmon && !salmon_query(&self.last_search) {
            self.toast(Toast::Salmon, now);
        }
        if search != self.last_search {
            self.last_search = search.to_owned();
        }
        if self.pending_tip && self.scene.is_none() && self.toast.is_none() {
            self.pending_tip = false;
            self.toast(Toast::Tip, now);
        }
        if browser_online() {
            self.offline = false;
            self.offline_dismissed = false;
        } else {
            self.offline = true;
        }
    }

    /// The bottom strip for notes and the offline banner. Dismissible, never modal. `bars`: how far
    /// the page's note must stay clear of what the app has above the strip (`note_lift`).
    pub(crate) fn strip(&mut self, ui: &mut egui::Ui, bars: f32) {
        let now = ui.input(|i| i.time);
        let mut height = 0.0;
        if let Some((toast, start)) = self.toast {
            let elapsed = now - start;
            let mut dismiss = false;
            let shown = Container::new(ui.ctx(), Surface::Chrome).edge("sc3000_toast", ui_kit::Edge::Bottom).show(ui, |ui| match toast {
                Toast::Salmon => {
                    salmon_swim(ui, (elapsed / toast.seconds()) as f32, elapsed, false);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(solidcraft_ui_egui::tr!("sc3000.web.salmon_dispatched"));
                        dismiss |= ui_kit::button(ui, solidcraft_ui_egui::tr!("sc3000.web.dismiss"), ui_kit::Button::Normal).clicked();
                    });
                }
                _ => {
                    ui.horizontal_wrapped(|ui| {
                        match toast {
                            Toast::Credits => ui.label(solidcraft_ui_egui::tr!("sc3000.web.credits")),
                            Toast::Tip => ui.label(tr_by_id(TIPS[self.tip_index % TIPS.len()])),
                            Toast::Parsecs => ui.label(solidcraft_ui_egui::tr!("sc3000.web.parsecs")),
                            Toast::Phone => ui.label(solidcraft_ui_egui::tr!("sc3000.phone.toast")),
                            _ => {
                                let percent = upload_percent(elapsed);
                                ui.label(solidcraft_ui_egui::tr!("sc3000.web.upload", percent = &percent.to_string()));
                                ui.add(egui::ProgressBar::new(percent as f32 / 100.0).desired_width(ui.spacing().slider_width));
                                ui.spinner()
                            }
                        };
                        dismiss |= ui_kit::button(ui, solidcraft_ui_egui::tr!("sc3000.web.dismiss"), ui_kit::Button::Normal).clicked();
                    });
                }
            });
            height += shown.response.rect.height();
            if dismiss {
                self.toast = None;
            }
        }
        if self.offline && !self.offline_dismissed {
            let shown = Container::new(ui.ctx(), Surface::Chrome).edge("sc3000_offline", ui_kit::Edge::Bottom).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(solidcraft_ui_egui::tr!("sc3000.web.offline"));
                    if ui_kit::button(ui, solidcraft_ui_egui::tr!("sc3000.web.dismiss"), ui_kit::Button::Normal).clicked() {
                        self.offline_dismissed = true;
                    }
                });
            });
            height += shown.response.rect.height();
        }
        // The page's parody note (packaging/sc3000-note.sh) sits in the bottom-left corner: lift it
        // above the strip, and above the bars and buttons it would cover.
        let lift = [height, bars].map(|points| (points * ui.ctx().zoom_factor()).round());
        if lift != self.note_lift {
            self.note_lift = lift;
            set_note_lift(lift);
        }
        // And speak the person's language (Preferences, or the browser's).
        let (before, after) = (solidcraft_ui_egui::tr!("sc3000.web.note_before"), solidcraft_ui_egui::tr!("sc3000.web.note_after"));
        if self.note_text.len() != before.len() + after.len() || !self.note_text.starts_with(before) || !self.note_text.ends_with(after) {
            self.note_text = format!("{before}{after}");
            set_note_text(before, after);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn browser() -> Self {
        let now = js_sys::Date::new_0();
        let date = format!("{}-{:02}-{:02}", now.get_full_year(), now.get_month() + 1, now.get_date());
        let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
        let seen = storage.as_ref().and_then(|s| s.get_item("sc3000_update_day").ok().flatten());
        let tip_seen = storage.as_ref().and_then(|s| s.get_item("sc3000_tip_day").ok().flatten());
        if let Some(storage) = storage {
            let _ = storage.set_item("sc3000_update_day", &date);
            let _ = storage.set_item("sc3000_tip_day", &date);
        }
        // UTC dates avoid daylight-saving shifts when counting the calendar day.
        let start = js_sys::Date::utc(f64::from(now.get_full_year()), 0.0);
        let today =
            js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(js_sys::Date::utc(f64::from(now.get_full_year()), f64::from(now.get_month()))));
        today.set_utc_date(now.get_date());
        let day = ((today.get_time() - start) / 86_400_000.0) as u32 + 1;
        let new_tip = tip_seen.as_deref() != Some(&date);
        let mut cloud = Self::new(seen.as_deref() != Some(&date), date, format!("3000.{day}.{}", (js_sys::Math::random() * 10000.0) as u32));
        cloud.pending_outage = js_sys::Math::random() < 0.05;
        cloud.pending_tip = new_tip;
        cloud.tip_index = day as usize;
        cloud.odd_version = js_sys::Math::random() < 0.125;
        cloud
    }

    pub(crate) fn tick(&mut self, now: f64, focused: bool, outage_roll: bool) {
        let delta = self.previous.map_or(0.0, |last| (now - last).clamp(0.0, 1.0));
        self.previous = Some(now);
        if focused {
            self.active += delta;
        }
        match self.scene {
            Some(Scene::Update(elapsed)) => self.scene = Some(Scene::Update(elapsed + delta)),
            Some(Scene::Sync(elapsed)) if elapsed + delta >= 3.0 => self.scene = Some(Scene::Conflict),
            Some(Scene::Sync(elapsed)) => self.scene = Some(Scene::Sync(elapsed + delta)),
            Some(Scene::Outage(elapsed)) if elapsed + delta >= 5.0 => self.scene = None,
            Some(Scene::Outage(elapsed)) => self.scene = Some(Scene::Outage(elapsed + delta)),
            _ => {}
        }
        if self.scene.is_none() && self.phone.step.is_none() && !self.popup_blocked {
            if self.pending_fillet {
                self.pending_fillet = false;
                self.scene = Some(Scene::FilletOutage);
            } else if self.pending_save {
                self.pending_save = false;
                self.scene = Some(Scene::Sync(0.0));
            } else if self.pending_outage {
                self.pending_outage = false;
                self.scene = Some(Scene::Outage(0.0));
            } else if self.active >= self.next_outage {
                self.next_outage = self.active + 600.0;
                if outage_roll {
                    self.scene = Some(Scene::Outage(0.0));
                }
            }
        }
    }

    /// A rolling browser-local hour, with at most four timestamps and one notice per hour.
    /// This observes successful operations; it never cancels or changes a CAD command.
    pub(crate) fn record_fillets(&mut self, now: f64, count: u64) -> bool {
        let added = count.saturating_sub(self.fillets_seen).min(4);
        self.fillets_seen = count;
        self.fillet_times.retain(|at| now - at < 3600.0);
        for _ in 0..added {
            if self.fillet_times.len() == 4 {
                self.fillet_times.pop_front();
            }
            self.fillet_times.push_back(now);
        }
        if added > 0 && self.fillet_times.len() == 4 && now >= self.fillet_notice_after {
            self.fillet_notice_after = now + 3600.0;
            true
        } else {
            false
        }
    }

    pub(crate) fn banner(&mut self, ui: &mut egui::Ui) {
        self.dismiss = None;
        if ui.input(|i| i.time) < self.banner_at {
            return;
        }
        Container::new(ui.ctx(), Surface::Chrome).edge("sc3000_banner", ui_kit::Edge::Top).show(ui, |ui| {
            ui.add_space(f32::from(self.dismissals.min(8)) * ui.spacing().item_spacing.y * 0.25);
            ui.horizontal_wrapped(|ui| {
                ui.label(solidcraft_ui_egui::tr!("sc3000.web.banner", date = &self.date));
                let dismiss = ui_kit::button(ui, solidcraft_ui_egui::tr!("sc3000.web.dismiss"), ui_kit::Button::Normal);
                self.dismiss = Some(dismiss.rect);
                if dismiss.clicked() {
                    self.banner_at = ui.input(|i| i.time) + 60.0;
                    self.dismissals = self.dismissals.saturating_add(1);
                }
            });
        });
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context, saves: u64, fillets: u64, parsecs: u64, search: &str) {
        // The browser check clicks Dismiss while Community Support is open: nothing covers it.
        if let Some(rect) = self.dismiss {
            solidcraft_ui_egui::scenario::publish_target("sc3000:banner:dismiss", rect);
        }
        if let Some(Scene::DrawingPdf { reported }) = self.scene {
            self.drawing_pdf_screen(ctx, reported);
            return;
        }
        let now = ctx.input(|i| i.time);
        if parsecs != self.parsecs {
            self.parsecs = parsecs;
            self.toast(Toast::Parsecs, now);
        }
        if saves != self.saves {
            self.saves = saves;
            self.pending_save = true;
            if chance(0.25) {
                self.toast(Toast::Upload, now);
            }
        }
        self.extras(ctx, now, search);
        #[cfg(target_arch = "wasm32")]
        let roll = js_sys::Math::random() < 0.05;
        #[cfg(not(target_arch = "wasm32"))]
        let roll = false;
        if self.record_fillets(ctx.input(|i| i.time), fillets) {
            self.pending_fillet = true;
        }
        self.tick(ctx.input(|i| i.time), ctx.input(|i| i.focused), roll);
        let swimming = self.toast.is_some_and(|(t, _)| t == Toast::Salmon) || matches!(self.scene, Some(Scene::Outage(_)));
        ctx.request_repaint_after(std::time::Duration::from_millis(if swimming { 33 } else { 100 }));
        if self.phone.step.is_some() {
            if self.phone.show(ctx, now) {
                self.toast(Toast::Phone, now);
            }
            return;
        }
        let Some(scene) = self.scene else { return };
        let mut close = false;
        let response = Container::new(ctx, Surface::Window).modal(egui::Id::unique("sc3000_cloud")).show(ctx, |ui| {
            // Wrap at the available width so the joke also fits a small browser window.
            let t = solidcraft_theme::Tokens::get();
            ui.set_max_width((ctx.content_rect().width() - t.space_16 * 3.0).clamp(t.form_card_width / 3.0, t.form_card_width * 1.5));
            match scene {
                Scene::DrawingPdf { .. } => {} // Rendered by the full-window incident desk above.
                Scene::Update(elapsed) => {
                    ui.heading(solidcraft_ui_egui::tr!("sc3000.web.update", build = &self.build));
                    if elapsed < 10.0 {
                        ui.add(egui::ProgressBar::new(update_progress(elapsed)).show_percentage());
                    } else {
                        for id in ["sc3000.web.change_extrude", "sc3000.web.change_cloud", "sc3000.web.change_fillet"] {
                            ui.label(tr_by_id(id));
                        }
                    }
                }
                Scene::Sync(_) => {
                    ui.label(solidcraft_ui_egui::tr!("sc3000.web.sync"));
                    ui.spinner();
                }
                Scene::Conflict => {
                    ui.heading(solidcraft_ui_egui::tr!("sc3000.web.conflict"));
                    ui.label(solidcraft_ui_egui::tr!("sc3000.web.identical"));
                    for id in ["sc3000.web.yours", "sc3000.web.yours_copy"] {
                        close |= ui_kit::button(ui, tr_by_id(id), ui_kit::Button::Normal).clicked();
                    }
                }
                Scene::FilletOutage => {
                    salmon(ui);
                    ui.label(solidcraft_ui_egui::tr!("sc3000.web.fillet_outage"));
                }
                Scene::Outage(elapsed) => {
                    ui.heading(solidcraft_ui_egui::tr!("sc3000.web.outage"));
                    salmon_swim(ui, (elapsed / 5.0) as f32, elapsed, true);
                    ui.spinner();
                }
            }
            close |= ui_kit::button(ui, solidcraft_ui_egui::tr!("sc3000.web.continue"), ui_kit::Button::Normal).clicked();
        });
        if close || response.should_close() {
            self.scene = None;
        }
    }
}

/// The pretend Cloud Account's one `localStorage` entry: a Cloud ID, a password's length and when
/// it was set (never the password; see `solidcraft_ui_egui::sc3000_account`).
const ACCOUNT_KEY: &str = "sc3000_account";

/// The account's store in this browser. Every access is guarded: a browser that blocks storage,
/// or throws on it, reads as no account and keeps nothing, and the account lasts for the tab.
#[cfg(target_arch = "wasm32")]
pub(crate) struct AccountStorage;

#[cfg(target_arch = "wasm32")]
fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[cfg(target_arch = "wasm32")]
impl solidcraft_ui_egui::sc3000_account::Store for AccountStorage {
    fn read(&self) -> Option<String> {
        local_storage()?.get_item(ACCOUNT_KEY).ok().flatten()
    }

    fn write(&self, value: &str) -> bool {
        local_storage().is_some_and(|storage| storage.set_item(ACCOUNT_KEY, value).is_ok())
    }
}

/// The splash line under the loading bar.
#[cfg(target_arch = "wasm32")]
const SPLASH_ID: &str = "sc3000-splash";

#[cfg(target_arch = "wasm32")]
pub(crate) fn brand(document: &web_sys::Document) {
    document.set_title(solidcraft_ui_egui::tr!("sc3000.web.title"));
    if let Some(loading) = document.get_element_by_id("solidcraft_loading") {
        // packaging/sc3000-note.sh puts the line in the page, there while the app downloads; a page
        // without it (`trunk serve`) gets it here.
        let line = document.get_element_by_id(SPLASH_ID).or_else(|| {
            let line = document.create_element("p").ok()?;
            line.set_id(SPLASH_ID);
            loading.append_child(&line).ok()?;
            Some(line)
        });
        if let Some(line) = line {
            line.set_text_content(Some(solidcraft_ui_egui::tr!("sc3000.web.splash")));
        }
        // The page's own mark and bar say the edition's name to a screen reader too.
        let name = solidcraft_ui_egui::tr!("sc3000.web.title");
        if let Ok(Some(mark)) = loading.query_selector("img") {
            let _ = mark.set_attribute("alt", name);
        }
        if let Some(bar) = document.get_element_by_id("solidcraft_progress") {
            let _ = bar.set_attribute("aria-label", &format!("Loading {name}"));
        }
        // A rare cameo: about one load in twenty, the same code-drawn salmon swims past.
        if js_sys::Math::random() < 0.05
            && let Ok(fish) = document.create_element("div")
        {
            let _ = fish.set_attribute("style", "overflow:hidden;width:min(320px,80vw);margin:8px auto");
            fish.set_inner_html(&salmon_svg());
            let _ = loading.append_child(&fish);
        }
    }
}

// The salmon, as local proportions (0..1 across, 0..1 down) shared by the painter and the splash SVG.
const FINS: [[(f32, f32); 3]; 5] = [
    [(0.32, 0.5), (0.10, 0.23), (0.16, 0.5)],
    [(0.32, 0.5), (0.16, 0.5), (0.10, 0.77)],
    [(0.47, 0.36), (0.50, 0.15), (0.63, 0.36)],
    [(0.36, 0.38), (0.38, 0.28), (0.43, 0.38)],
    [(0.52, 0.65), (0.60, 0.86), (0.66, 0.65)],
];
const SPOTS: [(f32, f32); 4] = [(0.43, 0.42), (0.51, 0.36), (0.58, 0.43), (0.65, 0.37)];
const EYE: (f32, f32) = (0.77, 0.43);
const SMILE: [(f32, f32); 3] = [(0.78, 0.58), (0.81, 0.61), (0.85, 0.58)];

fn oval() -> Vec<(f32, f32)> {
    (0..48)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::TAU / 48.0;
            (0.58 + angle.cos() * 0.31, 0.5 + angle.sin() * 0.23)
        })
        .collect()
}

/// The same salmon as inline SVG for the page's splash screen (fixed colours; no theme there).
fn salmon_svg() -> String {
    let points = |p: &[(f32, f32)]| p.iter().map(|(x, y)| format!("{:.1},{:.1}", x * 200.0, y * 100.0)).collect::<Vec<_>>().join(" ");
    let mut svg = String::from(
        "<style>@keyframes sc3000swim{from{transform:translateX(-110%)}to{transform:translateX(110%)}}</style>\
         <svg viewBox='0 0 200 100' width='120' role='img' aria-label='A friendly service salmon' \
         style='animation:sc3000swim 4s linear infinite' fill='#e8684a' stroke='#1b1b1b' stroke-width='2'>",
    );
    for fin in FINS {
        svg.push_str(&format!("<polygon points='{}'/>", points(&fin)));
    }
    svg.push_str(&format!("<polygon points='{}'/>", points(&oval())));
    svg.push_str(&format!("<polyline fill='none' points='{}'/>", points(&[(0.37, 0.53), (0.68, 0.53)])));
    for (x, y) in SPOTS {
        svg.push_str(&format!("<circle cx='{:.1}' cy='{:.1}' r='1.6' fill='#1b1b1b' stroke='none'/>", x * 200.0, y * 100.0));
    }
    svg.push_str(&format!("<circle cx='{:.1}' cy='{:.1}' r='3.2' fill='#1b1b1b' stroke='none'/>", EYE.0 * 200.0, EYE.1 * 100.0));
    svg.push_str(&format!("<polyline fill='none' points='{}'/></svg>", points(&SMILE)));
    svg
}

/// Original illustration: an analytic oval, forked tail, salmon fins, spots and a smile.
/// Coordinates are local drawing proportions; colours follow the active theme.
fn draw_salmon(painter: &egui::Painter, rect: egui::Rect) {
    let t = solidcraft_theme::Tokens::get();
    let width = rect.width();
    let point = |(x, y): (f32, f32)| rect.min + egui::vec2(x * rect.width(), y * rect.height());
    let body = t.error;
    let ink = t.text;
    let stroke = egui::Stroke::new(t.space_2, ink);
    for fin in FINS {
        painter.add(egui::Shape::convex_polygon(fin.into_iter().map(point).collect(), body, stroke));
    }
    painter.add(egui::Shape::convex_polygon(oval().into_iter().map(point).collect(), body, stroke));
    painter.line_segment([point((0.37, 0.53)), point((0.68, 0.53))], stroke);
    for spot in SPOTS {
        painter.circle_filled(point(spot), width * 0.008, ink);
    }
    painter.circle_filled(point(EYE), width * 0.016, ink);
    painter.circle_filled(point((0.774, 0.42)), width * 0.005, t.panel);
    painter.add(egui::Shape::line(SMILE.into_iter().map(point).collect(), stroke));
}

fn salmon(ui: &mut egui::Ui) {
    let t = solidcraft_theme::Tokens::get();
    let width = ui.available_width().min(t.form_card_width);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, width * 0.5), egui::Sense::hover());
    draw_salmon(ui.painter(), rect);
    ui.label(solidcraft_ui_egui::tr!("sc3000.web.salmon"));
}

/// The salmon swimming left to right across the available width, bobbing as it goes.
fn salmon_swim(ui: &mut egui::Ui, progress: f32, elapsed: f64, caption: bool) {
    let t = solidcraft_theme::Tokens::get();
    let width = ui.available_width().min(t.form_card_width * 1.5);
    let fish = (width * 0.35).min(t.form_card_width * 0.5);
    let (row, _) = ui.allocate_exact_size(egui::vec2(width, fish * 0.5 + t.space_8), egui::Sense::hover());
    let bob = (elapsed as f32 * 6.0).sin() * t.space_4;
    let x = row.min.x + (width - fish) * progress.clamp(0.0, 1.0);
    let rect = egui::Rect::from_min_size(egui::pos2(x, row.min.y + t.space_4 + bob), egui::vec2(fish, fish * 0.5));
    draw_salmon(&ui.painter().with_clip_rect(row.expand(t.space_8)), rect);
    if caption {
        ui.label(solidcraft_ui_egui::tr!("sc3000.web.salmon"));
    }
}
