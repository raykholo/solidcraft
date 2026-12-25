//! Design and linked-file invalidations delivered beside the window on the command worker.

use std::collections::BTreeMap;
use std::sync::{Arc, mpsc};

use solidcraft_engine::plugin::{AppState, DesignToken, LinkChange};

use crate::SolveApp;

const INTERVAL: f64 = 0.1;
/// On the web a listener runs on the window's frame. One that starts between the two presses of a
/// double-click hides the second, so it waits this many seconds after a click.
const CLICK_REST: f32 = 0.45;

struct Job {
    camera: solidcraft_viewport::Camera,
    uid: u64,
    notification: Notification,
    link_snapshot: Arc<BTreeMap<u64, LinkChange>>,
    panels: BTreeMap<String, solidcraft_engine::plugin::PanelPackage>,
    timers: Vec<solidcraft_engine::plugin::PanelTimer>,
    done: mpsc::Receiver<AppState>,
}

#[derive(Clone)]
struct Notification {
    token: Option<DesignToken>,
    design_changed: bool,
    view_changed: bool,
    links: BTreeMap<u64, LinkChange>,
    panels: std::collections::BTreeSet<(String, String)>,
}

#[derive(Default)]
pub(crate) struct State {
    opened: std::collections::BTreeSet<(String, String)>,
    observed_uid: Option<u64>,
    observed_view: Option<serde_json::Value>,
    observed: Option<DesignToken>,
    observed_sketch: Option<u64>,
    observed_links: Arc<BTreeMap<u64, LinkChange>>,
    pending: Option<(Notification, f64)>,
    view_due: Option<f64>,
    job: Option<Job>,
    follow_ups: Vec<FollowUp>,
    observed_window: Option<serde_json::Value>,
    /// "mouse" or "touchpad": what the user last scrolled or pinched with, where that can be told.
    pointer: Option<&'static str>,
}

/// What must stay as it is for a follow-up press to still make sense.
#[derive(Clone, PartialEq)]
struct Seen {
    token: Option<DesignToken>,
    sketch: Option<u64>,
    view: Option<serde_json::Value>,
}

/// A button of its own panel that a listener asked to have pressed once the user pauses
/// (`follow_up` in its reply). The press takes the same path, with the same checks, as a click.
struct FollowUp {
    plugin: String,
    panel: String,
    button: String,
    entry: String,
    due: f64,
    seen: Seen,
}

/// The shortest and longest wait a listener may ask for, in seconds.
const FOLLOW_UP_WAIT: (f64, f64) = (0.25, 10.0);

/// `{"follow_up": {"panel": …, "button": …, "entry": …, "after_ms": …}}` in a listener's reply.
fn follow_up(plugin: &str, reply: &serde_json::Value, seen: &Seen, now: f64) -> Option<FollowUp> {
    let ask = reply.get("follow_up")?;
    let text = |key: &str| ask.get(key).and_then(serde_json::Value::as_str).filter(|text| !text.is_empty() && text.len() <= 128).map(str::to_owned);
    let wait = ask.get("after_ms").and_then(serde_json::Value::as_f64).unwrap_or(1000.0) / 1000.0;
    Some(FollowUp {
        plugin: plugin.to_owned(),
        panel: text("panel")?,
        button: text("button")?,
        entry: text("entry")?,
        due: now + wait.clamp(FOLLOW_UP_WAIT.0, FOLLOW_UP_WAIT.1),
        seen: seen.clone(),
    })
}

impl State {
    /// Keep the newest token without postponing a burst indefinitely.
    pub(crate) fn observe(&mut self, token: Option<DesignToken>, now: f64) {
        if self.observed == token {
            return;
        }
        self.invalidate(token, now);
    }

    /// Opening or finishing a sketch can leave the geometry, and so the token, as it was. Listeners
    /// that read the open sketch still need to hear of it.
    fn observe_sketch(&mut self, sketch: Option<u64>, now: f64) {
        if self.observed_sketch == sketch {
            return;
        }
        self.observed_sketch = sketch;
        self.invalidate(self.observed.clone(), now);
    }

    /// Choosing a tool, clicking what it asks for, or another theme or view control changes nothing in
    /// the design. Listeners that guide someone through a tool still need to hear of it.
    fn observe_window(&mut self, window: serde_json::Value, now: f64) {
        if self.observed_window.as_ref() == Some(&window) {
            return;
        }
        if self.observed_window.replace(window).is_some() {
            self.invalidate(self.observed.clone(), now);
        }
    }

    fn invalidate(&mut self, token: Option<DesignToken>, now: f64) {
        self.observed = token.clone();
        let (pending, due) = self.pending.get_or_insert_with(|| {
            (
                Notification { token: token.clone(), design_changed: false, view_changed: false, links: BTreeMap::new(), panels: Default::default() },
                now + INTERVAL,
            )
        });
        if !pending.design_changed && pending.links.is_empty() && pending.panels.is_empty() {
            *due = now + INTERVAL;
        }
        pending.token = token;
        pending.design_changed = true;
    }

    fn observe_view(&mut self, view: serde_json::Value, now: f64) {
        if self.observed_view.as_ref() == Some(&view) {
            return;
        }
        self.observed_view = Some(view);
        let (pending, _) = self.pending.get_or_insert_with(|| {
            (
                Notification {
                    token: self.observed.clone(),
                    design_changed: false,
                    view_changed: false,
                    links: BTreeMap::new(),
                    panels: Default::default(),
                },
                now + INTERVAL,
            )
        });
        pending.view_changed = true;
        self.view_due = Some(now + INTERVAL);
    }

    fn observe_links(&mut self, links: Arc<BTreeMap<u64, LinkChange>>, now: f64) {
        if self.observed_links == links {
            return;
        }
        // Disk observations do not change the modelling token. Keep their invalidation
        // separate so existing design.changed listeners are not invoked by a link check.
        for (component, link) in links.iter() {
            if self.observed_links.get(component) != Some(link) {
                let (pending, due) = self.pending.get_or_insert_with(|| {
                    (
                        Notification {
                            token: self.observed.clone(),
                            design_changed: false,
                            view_changed: false,
                            links: BTreeMap::new(),
                            panels: Default::default(),
                        },
                        now + INTERVAL,
                    )
                });
                if !pending.design_changed && pending.links.is_empty() && pending.panels.is_empty() {
                    *due = now + INTERVAL;
                }
                pending.links.insert(*component, link.clone());
            }
        }
        if let Some((pending, _)) = &mut self.pending {
            pending.links.retain(|component, _| links.contains_key(component));
        }
        self.observed_links = links;
    }

    fn observe_panels(&mut self, opened: std::collections::BTreeSet<(String, String)>, now: f64) {
        let newly_opened: Vec<_> = opened.difference(&self.opened).cloned().collect();
        if !newly_opened.is_empty() {
            let token = self.observed.clone();
            let (pending, due) = self.pending.get_or_insert_with(|| {
                (
                    Notification { token, design_changed: false, view_changed: false, links: BTreeMap::new(), panels: Default::default() },
                    now + INTERVAL,
                )
            });
            if !pending.design_changed && pending.links.is_empty() && pending.panels.is_empty() {
                *due = now + INTERVAL;
            }
            pending.panels.extend(newly_opened);
        }
        if let Some((pending, _)) = &mut self.pending {
            pending.panels.retain(|panel| opened.contains(panel));
            if !pending.design_changed && !pending.view_changed && pending.links.is_empty() && pending.panels.is_empty() {
                self.pending = None;
            }
        }
        self.opened = opened;
    }

    fn retry(&mut self, mut notification: Notification, now: f64) {
        notification.links.retain(|component, link| self.observed_links.get(component) == Some(link));
        if notification.view_changed && self.view_due.is_none() {
            self.view_due = Some(now + INTERVAL);
        }
        if let Some((pending, due)) = &mut self.pending {
            if !pending.design_changed && pending.links.is_empty() && pending.panels.is_empty() {
                *due = now + INTERVAL;
            }
            pending.panels.extend(notification.panels.clone());
            pending.design_changed |= notification.design_changed;
            pending.view_changed |= notification.view_changed;
            for (component, link) in notification.links {
                pending.links.entry(component).or_insert(link);
            }
        } else if notification.view_changed || notification.design_changed || !notification.links.is_empty() || !notification.panels.is_empty() {
            self.pending = Some((notification, now + INTERVAL));
        }
    }

    fn take_notification(&mut self, now: f64) -> Option<Notification> {
        let (pending, due) = self.pending.as_mut()?;
        // Publish design and link results independently of camera settlement. Keeping
        // view delivery in a separate job also keeps its stale-camera check local.
        let notification = if now >= *due && (pending.design_changed || !pending.links.is_empty() || !pending.panels.is_empty()) {
            Notification {
                token: pending.token.clone(),
                design_changed: std::mem::take(&mut pending.design_changed),
                view_changed: false,
                links: std::mem::take(&mut pending.links),
                panels: std::mem::take(&mut pending.panels),
            }
        } else if pending.view_changed && self.view_due.is_some_and(|due| now >= due) {
            pending.view_changed = false;
            self.view_due = None;
            Notification {
                token: pending.token.clone(),
                design_changed: false,
                view_changed: true,
                links: BTreeMap::new(),
                panels: Default::default(),
            }
        } else {
            return None;
        };
        if !pending.design_changed && !pending.view_changed && pending.links.is_empty() && pending.panels.is_empty() {
            self.pending = None;
        }
        Some(notification)
    }

    /// Any press in this plugin's panels answers what its listener was waiting for.
    pub(crate) fn pressed(&mut self, plugin: &str) {
        self.follow_ups.retain(|follow_up| follow_up.plugin != plugin);
    }

    /// The follow-ups whose wait is over. One is dropped when something changed since its listener
    /// asked: the listener hears of the change and asks again if it still wants to. While the user
    /// is `busy` (a mouse button down, a shape half drawn, a value being typed) they wait.
    fn due_follow_ups(&mut self, now: f64, seen: &Seen, busy: bool) -> Vec<FollowUp> {
        self.follow_ups.retain(|follow_up| follow_up.seen == *seen);
        if busy {
            return Vec::new();
        }
        let (due, waiting) = std::mem::take(&mut self.follow_ups).into_iter().partition(|follow_up| now >= follow_up.due);
        self.follow_ups = waiting;
        due
    }

    #[cfg(test)]
    pub(crate) fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// Test helper for design and linked-file delivery; drain view-only notifications separately.
    #[cfg(test)]
    pub(crate) fn take_due(&mut self, now: f64) -> Option<Option<DesignToken>> {
        while let Some(notification) = self.take_notification(now) {
            if notification.design_changed || !notification.links.is_empty() {
                return Some(notification.token);
            }
        }
        None
    }
}

pub(crate) fn observe(app: &mut SolveApp) {
    // A lesson starts from an empty design, so the sample a first visit opens makes way for it.
    #[cfg(feature = "solidcat")]
    if app.plugins.events.opened.iter().any(|(plugin, _)| plugin == "learn") {
        crate::home::clear_launch_bowl(app);
    }
    let token = app.session.design_token();
    if app.plugins.events.observed_uid != Some(app.session.uid) {
        app.session.plugin_state.listener_data = Default::default();
        app.plugins.events.observed_uid = Some(app.session.uid);
        app.plugins.events.pending = None;
        app.plugins.events.opened.clear();
        app.plugins.events.follow_ups.clear();
        app.plugins.events.view_due = None;
        app.plugins.events.observed_links = Default::default();
        app.plugins.events.observed_sketch = app.session.active_sketch;
        app.plugins.events.invalidate(Some(token), app.now);
    } else {
        app.plugins.events.observe(Some(token), app.now);
        app.plugins.events.observe_sketch(app.session.active_sketch, app.now);
    }
    let mut camera = app.cam;
    camera.fov = app.view_fov();
    app.session.plugin_state.view_camera = Some(camera);
    if let Ok(view) = serde_json::to_value(camera) {
        app.plugins.events.observe_view(view, app.now);
    }
    let opened: std::collections::BTreeSet<_> = app
        .session
        .plugin_panels()
        .into_iter()
        .filter(|panel| {
            panel.panel.on_show.is_some()
                && crate::plugin_workspaces::panel_allowed(app, &panel.plugin, &panel.panel.id)
                && app.panel_runtime.as_ref().is_some_and(|integration| {
                    crate::panel_runtime::plugin_instance(&panel.plugin, &panel.panel)
                        .ok()
                        .is_some_and(|id| integration.runtime().layout().layout().instance(&id).is_ok_and(|instance| instance.requested_open))
                })
        })
        .map(|panel| (panel.plugin, panel.panel.id))
        .collect();
    app.plugins.events.observe_panels(opened, app.now);
    app.plugins.events.observe_links(app.session.plugin_state.link_changes.clone(), app.now);
}

pub(crate) fn command_completed(app: &mut SolveApp, id: &str, succeeded: bool) {
    observe(app);
    // Undo and redo also restore display-only history. Those successful host actions
    // invalidate listeners even when they restore the same modelling token.
    if succeeded && solidcraft_engine::find_command(id).is_some_and(|spec| matches!(spec.id, "edit.undo" | "edit.redo")) {
        app.plugins.events.invalidate(Some(app.session.design_token()), app.now);
    }
}

/// An integration point for the plugin panel host. Listener output is transient host data.
fn panel_data(app: &mut SolveApp, data: Arc<BTreeMap<String, serde_json::Value>>) {
    app.session.plugin_state.listener_data = data;
}

/// A closed dock must not keep a plugin listener running in the background.
fn open_plugins(app: &SolveApp) -> std::collections::BTreeSet<String> {
    let mut open = open_panels(app);
    if let Some(plugin) = crate::plugin_workspaces::active_plugin(app) {
        open.insert(plugin.to_owned());
    }
    open
}

fn open_panels(app: &SolveApp) -> std::collections::BTreeSet<String> {
    let mut open = std::collections::BTreeSet::new();
    if let Some(integration) = &app.panel_runtime {
        for panel in app.session.plugin_panels() {
            if crate::plugin_workspaces::panel_allowed(app, &panel.plugin, &panel.panel.id)
                && crate::panel_runtime::plugin_instance(&panel.plugin, &panel.panel)
                    .ok()
                    .is_some_and(|id| integration.runtime().layout().layout().instance(&id).is_ok_and(|instance| instance.requested_open))
            {
                open.insert(panel.plugin);
            }
        }
    }
    open
}

fn completed(app: &mut SolveApp, job: Job, mut state: AppState) {
    if job.uid != app.session.uid {
        return;
    }
    let mut camera = app.cam;
    camera.fov = app.view_fov();
    if job.notification.view_changed && job.camera != camera {
        observe(app);
        app.plugins.events.retry(job.notification, app.now);
        return;
    }
    let token = Some(app.session.design_token());
    if job.notification.token != token {
        // A modelling edit also supersedes a links-only result. Carry its links to the
        // latest token without replacing the edit's pending design invalidation.
        observe(app);
        let mut notification = job.notification;
        notification.token = token;
        app.plugins.events.retry(notification, app.now);
        return;
    }
    // A disk check can supersede the worker without changing the modelling token. Preserve
    // any whole-design invalidation too, so rejecting this output cannot lose its delivery.
    if job.link_snapshot != app.session.plugin_state.link_changes {
        app.plugins.events.retry(job.notification, app.now);
        return;
    }
    // A panel action can change transient data without changing the design token.
    // Re-run against that state rather than overwrite it or exceed the worker's
    // retained-data budget by combining independently checked snapshots.
    if job.panels != app.session.plugin_state.panels || job.timers != app.session.plugin_state.timers {
        app.plugins.events.retry(job.notification, app.now);
        return;
    }
    let open = open_plugins(app);
    let Some(candidate) = panel_candidate(app, &state, &open) else {
        app.plugins.events.retry(job.notification, app.now);
        return;
    };
    app.session.plugin_state.panels = candidate.plugin_state.panels;
    let ids: std::collections::BTreeSet<_> =
        app.session.plugin_state.listener_failures.keys().chain(state.listener_failures.keys()).cloned().collect();
    for id in ids {
        // Revoking a grant while a listener runs keeps it revoked. Each successful entry
        // clears its own previous failure, without adopting unrelated scratch state.
        if app.preferences.plugin_grants.get(&id) == state.grants.get(&id) && !app.preferences.disabled_plugins.contains(&id) {
            if let Some(failures) = state.listener_entry_failures.remove(&id) {
                app.session.plugin_state.listener_entry_failures.insert(id.clone(), failures);
            } else {
                app.session.plugin_state.listener_entry_failures.remove(&id);
            }
            if state.listener_stale.contains(&id) {
                app.session.plugin_state.listener_stale.insert(id.clone());
            } else {
                app.session.plugin_state.listener_stale.remove(&id);
            }
            if let Some(error) = state.listener_failures.remove(&id) {
                app.session.plugin_state.listener_failures.insert(id, error);
            } else {
                app.session.plugin_state.listener_failures.remove(&id);
            }
        }
    }
    let mut data = candidate.plugin_state.listener_data;
    take_follow_ups(app, &mut data);
    panel_data(app, data);
}

/// What scrolled or pinched last. A wheel moves by lines and a touchpad by points; a browser reports
/// both by points, so there only a pinch tells.
fn pointer_used(input: &egui::InputState) -> Option<&'static str> {
    input.events.iter().rev().find_map(|event| match event {
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, .. } => Some("mouse"),
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, .. } if !cfg!(target_arch = "wasm32") => Some("touchpad"),
        egui::Event::Zoom(_) => Some("touchpad"),
        _ => None,
    })
}

/// The view control, the theme, the running tool or open form and whether the design is in its file, for
/// `view.camera`'s `window`.
fn window(app: &SolveApp, ctx: &egui::Context) -> serde_json::Value {
    let tool = app
        .tool
        .as_ref()
        .map(|tool| serde_json::json!({"command": tool.cmd, "points": tool.pts.len(), "picks": tool.picks.len() + tool.point_picks.len()}));
    let form = app
        .dialog
        .as_ref()
        .map(|form| serde_json::json!({"command": form.command(), "picks": form.inputs.iter().map(|input| input.items.len()).sum::<usize>()}));
    serde_json::json!({
        "navigator": app.preferences.navigator_style,
        "theme": if ctx.global_style().visuals.dark_mode { "dark" } else { "light" },
        "navigation": app.preferences.nav,
        "tool": tool,
        "dialog": app.dialog.is_some(),
        "form": form,
        "saved": app.session.path.is_some() && !app.session.is_dirty(),
    })
}

fn seen(app: &SolveApp) -> Seen {
    let mut camera = app.cam;
    camera.fov = app.view_fov();
    Seen { token: Some(app.session.design_token()), sketch: app.session.active_sketch, view: serde_json::to_value(camera).ok() }
}

/// Moves the listeners' `follow_up` requests out of their replies, so each is taken once.
fn take_follow_ups(app: &mut SolveApp, data: &mut Arc<BTreeMap<String, serde_json::Value>>) {
    if !data.values().any(|reply| reply.get("follow_up").is_some()) {
        return;
    }
    let seen = seen(app);
    for (key, reply) in Arc::make_mut(data) {
        let Some((plugin, _)) = key.split_once('.') else { continue };
        let asked = follow_up(plugin, reply, &seen, app.now);
        if let Some(reply) = reply.as_object_mut() {
            reply.remove("follow_up");
        }
        if let Some(asked) = asked {
            // One at a time for each plugin: the newest answer counts.
            app.plugins.events.pressed(plugin);
            app.plugins.events.follow_ups.push(asked);
        }
    }
}

/// Presses the buttons whose time has come, through the panel's own queue: approval, panel and
/// entry are checked there as for a click.
fn press_follow_ups(app: &mut SolveApp, ctx: &egui::Context) {
    if app.plugins.events.follow_ups.is_empty() {
        return;
    }
    // A shape half drawn (a line's chain runs until Esc) or an open command is not finished yet.
    let drawing = app.tool.as_ref().is_some_and(|tool| !tool.pts.is_empty() || !tool.picks.is_empty());
    let busy = drawing || app.dialog.is_some() || ctx.input(|input| input.pointer.any_down()) || ctx.text_edit_focused();
    let seen = seen(app);
    let due = app.plugins.events.due_follow_ups(app.now, &seen, busy);
    if due.is_empty() {
        return;
    }
    let panels = app.session.plugin_panels();
    for FollowUp { plugin, panel, button, entry, .. } in due {
        let Some(open) = panels.iter().find(|open| open.plugin == plugin && open.panel.id == panel) else { continue };
        let event = solidcraft_engine::plugin::ui::UiEvent {
            panel,
            event: solidcraft_engine::plugin::ui::EventKind::Press,
            path: button,
            row: None,
            value: None,
        };
        crate::panel_runtime::queue_selection(app, plugin, open.approval.clone(), entry, event);
    }
    ctx.request_repaint();
}

/// Validate the exact combination that will be published, including closed panels' live data.
pub(crate) fn panel_candidate(app: &SolveApp, state: &AppState, open: &std::collections::BTreeSet<String>) -> Option<solidcraft_engine::Session> {
    let mut candidate = app.session.scratch();
    for (id, package) in &state.panels {
        if open.contains(id)
            && !app.preferences.disabled_plugins.contains(id)
            && app.preferences.plugin_grants.get(id) == state.grants.get(id)
            && app.preferences.plugin_grants.get(id).and_then(|grant| grant.package_hash.as_deref()) == Some(package.approval.as_str())
            && let Some(live) = candidate.plugin_state.panels.get_mut(id).filter(|live| live.approval == package.approval)
        {
            // Adopt data only: a listener cannot change placement or declarations.
            live.data.clone_from(&package.data);
        }
    }
    candidate.plugin_state.listener_data = state.listener_data.clone();
    Arc::make_mut(&mut candidate.plugin_state.listener_data).retain(|key, _| {
        key.split_once('.').is_some_and(|(id, _)| {
            app.preferences.plugin_grants.get(id).is_some_and(|grant| grant.package_hash.is_some())
                && app.preferences.plugin_grants.get(id) == state.grants.get(id)
                && !app.preferences.disabled_plugins.contains(id)
        })
    });
    solidcraft_engine::plugin::check_retained_data(&candidate).ok()?;
    Some(candidate)
}

#[cfg(test)]
pub(crate) fn drain(app: &mut SolveApp) -> Result<(), String> {
    if let Some(job) = app.plugins.events.job.take() {
        let state = job.done.recv().map_err(|error| error.to_string())?;
        completed(app, job, state);
    }
    Ok(())
}

/// Give the session this frame's time, and when it was read, for the timers plugins ask for.
pub(crate) fn read_clock(app: &mut SolveApp) {
    app.session.plugin_state.timer_now_ms = (app.now * 1000.0).max(0.0) as u64;
    app.session.plugin_state.timer_clock = Some(web_time::Instant::now());
}

pub(crate) fn tick(app: &mut SolveApp, ctx: &egui::Context) {
    tick_on(app, ctx, !cfg!(target_arch = "wasm32"));
}

/// [`tick`], on a platform with worker `threads` or (the web) without.
pub(crate) fn tick_on(app: &mut SolveApp, ctx: &egui::Context, threads: bool) {
    let hold = !threads && ctx.input(|i| i.pointer.any_down() || i.pointer.time_since_last_click() < CLICK_REST);
    tick_with_spawner(app, ctx, hold, |mut scratch, notification| {
        let run = move || {
            let links: Vec<_> = notification.links.into_values().collect();
            solidcraft_engine::plugin::view_notifications(
                &mut scratch,
                notification.token,
                notification.design_changed,
                &links,
                notification.view_changed,
            );
            let now_ms = scratch.plugin_state.timer_now_ms;
            solidcraft_engine::plugin::timer_notifications(&mut scratch, now_ms);
            for (plugin, panel) in &notification.panels {
                solidcraft_engine::plugin::panel_shown(&mut scratch, plugin, panel);
            }
            scratch.plugin_state
        };
        // Without worker threads (the web) the listeners run here, on the window's frame. A
        // spawn there always fails, and retrying it kept the window repainting at rest (15 frames
        // a second) without ever delivering the change.
        if !threads {
            return Some(answered(run()));
        }
        let progress = Arc::new(solidcraft_engine::doc::progress::Progress::default());
        crate::control_job::spawn(None, progress, run)
    });
}

/// A worker's answer that is already in.
fn answered(state: AppState) -> mpsc::Receiver<AppState> {
    let (tx, rx) = mpsc::channel();
    let _ = tx.send(state);
    rx
}

#[cfg(test)]
pub(crate) fn tick_with_spawner_for_test(
    app: &mut SolveApp,
    ctx: &egui::Context,
    spawn: impl FnOnce(solidcraft_engine::Session, Option<DesignToken>) -> Option<mpsc::Receiver<AppState>>,
) {
    tick_with_spawner(app, ctx, false, |scratch, notification| spawn(scratch, notification.token));
}

/// `hold` keeps what is due for a later frame.
fn tick_with_spawner(
    app: &mut SolveApp,
    ctx: &egui::Context,
    hold: bool,
    spawn: impl FnOnce(solidcraft_engine::Session, Notification) -> Option<mpsc::Receiver<AppState>>,
) {
    // Preferences can change during this frame, and another tab may hold an older policy.
    // Only synchronize when needed: the frame's normal policy refresh already ran in logic.
    if app.session.disabled_plugins != app.preferences.disabled_plugins
        || app.session.plugin_state.grants != app.preferences.plugin_grants
        || app.session.plugin_limits != crate::plugins::host_limits(&app.preferences)
    {
        crate::plugins::sync_policy(app);
    }
    app.session.plugin_state.timer_now_ms = (app.now * 1000.0).max(0.0) as u64;
    app.plugins.events.pointer = ctx.input(pointer_used).or(app.plugins.events.pointer);
    let mut window = window(app, ctx);
    app.plugins.events.observe_window(window.clone(), app.now);
    window["pointer"] = serde_json::json!(app.plugins.events.pointer);
    app.session.plugin_state.window = Some(window);
    app.session.plugin_state.listener_open_plugins = Some(open_plugins(app));
    app.session.plugin_state.timer_open_plugins = Some(open_panels(app));
    solidcraft_engine::plugin::prune_panel_timers(&mut app.session);
    if let Some(job) = app.plugins.events.job.take() {
        match job.done.try_recv() {
            Ok(state) => {
                completed(app, job, state);
                // This frame's panels are drawn already, so the answer needs one more frame: at
                // rest the next would come only with the next input.
                ctx.request_repaint();
            }
            Err(mpsc::TryRecvError::Empty) => app.plugins.events.job = Some(job),
            Err(mpsc::TryRecvError::Disconnected) => {
                log::error!("design-changed command worker disconnected");
                if job.uid == app.session.uid {
                    app.plugins.events.retry(job.notification, app.now);
                }
            }
        }
    }
    // The live design remains owned by the window. Evaluation and file loads still under way
    // are not committed changes; their latest invalidation waits for the finished action.
    if app.applying.is_none() && app.deferred.is_none() && app.control_job.is_none() && !app.file_load.busy() {
        observe(app);
        if !hold
            && app.plugins.events.job.is_none()
            && let Some(notification) = app.plugins.events.take_notification(app.now).or_else(|| {
                app.session.plugin_state.timers.iter().any(|timer| timer.due_ms <= app.session.plugin_state.timer_now_ms).then(|| Notification {
                    token: Some(app.session.design_token()),
                    design_changed: false,
                    view_changed: false,
                    links: BTreeMap::new(),
                    panels: Default::default(),
                })
            })
        {
            // The worker replaces outputs only for invoked listeners and prunes caches of
            // packages without current approval. Other event subscriptions keep their data.
            let mut scratch = app.session.scratch();
            scratch.plugin_state.listener_open_plugins = Some(open_plugins(app));
            let mut camera = app.cam;
            camera.fov = app.view_fov();
            scratch.camera = Some(camera);
            let retry = notification.clone();
            if let Some(done) = spawn(scratch, notification) {
                // Consume the dispatch independently of its output: a stale result or a
                // disconnected worker must never make a one-shot entry run twice.
                let now_ms = app.session.plugin_state.timer_now_ms;
                let _ = solidcraft_engine::plugin::advance_panel_timers(&mut app.session, now_ms);
                app.plugins.events.job = Some(Job {
                    camera,
                    uid: app.session.uid,
                    notification: retry,
                    link_snapshot: app.session.plugin_state.link_changes.clone(),
                    panels: app.session.plugin_state.panels.clone(),
                    timers: app.session.plugin_state.timers.clone(),
                    done,
                });
            } else {
                app.plugins.events.retry(retry, app.now);
            }
        }
    }
    press_follow_ups(app, ctx);
    if app.plugins.events.pending.is_some()
        || app.plugins.events.job.is_some()
        || !app.plugins.events.follow_ups.is_empty()
        || !app.session.plugin_state.timers.is_empty()
    {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;

    #[test]
    fn camera_changes_do_not_postpone_design_notifications() {
        let mut state = State::default();
        state.invalidate(None, 0.0);
        state.observe_view(serde_json::json!({"yaw": 1}), 0.0);
        state.observe_view(serde_json::json!({"yaw": 2}), 0.05);
        state.observe_view(serde_json::json!({"yaw": 3}), 0.1);
        let design = state.take_notification(0.1).unwrap();
        assert!(design.design_changed);
        assert!(!design.view_changed);
        state.observe_view(serde_json::json!({"yaw": 4}), 0.15);
        assert!(state.take_notification(0.2).is_none());
        let view = state.take_notification(0.26).unwrap();
        assert!(view.view_changed);
        assert!(!view.design_changed);
    }

    #[test]
    fn settled_view_is_delivered_separately_from_design() {
        let mut state = State::default();
        state.invalidate(None, 0.0);
        state.observe_view(serde_json::json!({"yaw": 1}), 0.0);
        assert!(!state.take_notification(0.11).unwrap().view_changed);
        let view = state.take_notification(0.11).unwrap();
        assert!(view.view_changed);
        assert!(!view.design_changed);
        assert!(state.take_notification(1.0).is_none());
    }

    #[test]
    fn view_changes_settle_and_coalesce() {
        let mut state = State::default();
        state.observe_view(serde_json::json!({"yaw": 1}), 0.0);
        state.observe_view(serde_json::json!({"yaw": 2}), 0.05);
        assert!(state.take_notification(0.11).is_none());
        let notification = state.take_notification(0.16).unwrap();
        assert!(notification.view_changed);
        assert!(!notification.design_changed);
        state.observe_view(serde_json::json!({"yaw": 2}), 0.2);
        assert!(state.take_notification(1.0).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_and_finishing_a_sketch_each_notify_once() {
        let mut state = State::default();
        state.observe_sketch(None, 0.0);
        assert!(state.take_notification(0.2).is_none());
        state.observe_sketch(Some(3), 1.0);
        assert!(state.take_notification(1.2).unwrap().design_changed);
        state.observe_sketch(Some(3), 2.0);
        assert!(state.take_notification(2.2).is_none());
        state.observe_sketch(None, 3.0);
        assert!(state.take_notification(3.2).unwrap().design_changed);
    }

    #[test]
    fn a_tool_and_its_clicks_notify_once_each() {
        let mut state = State::default();
        state.observe_window(serde_json::json!({"tool": null}), 0.0);
        assert!(state.take_notification(0.2).is_none());
        for (at, tool) in [
            (1.0, serde_json::json!({"command": "sketch.line", "points": 0})),
            (2.0, serde_json::json!({"command": "sketch.line", "points": 1})),
            (3.0, serde_json::json!(null)),
        ] {
            state.observe_window(serde_json::json!({ "tool": tool }), at);
            state.observe_window(serde_json::json!({ "tool": tool }), at + 0.05);
            assert!(state.take_notification(at + 0.2).unwrap().design_changed);
            assert!(state.take_notification(at + 0.4).is_none());
        }
    }

    fn asked(after_ms: u64) -> serde_json::Value {
        serde_json::json!({"follow_up": {"panel": "main", "button": "next", "entry": "next", "after_ms": after_ms}})
    }

    fn at(sketch: Option<u64>) -> Seen {
        Seen { token: None, sketch, view: None }
    }

    #[test]
    fn a_follow_up_is_pressed_once_after_its_wait() {
        let mut state = State::default();
        state.follow_ups.extend(follow_up("p", &asked(1000), &at(None), 5.0));
        assert!(state.due_follow_ups(5.9, &at(None), false).is_empty());
        let due = state.due_follow_ups(6.0, &at(None), false);
        assert_eq!((due.len(), due[0].button.as_str(), due[0].entry.as_str()), (1, "next", "next"));
        assert!(state.due_follow_ups(9.0, &at(None), false).is_empty());
    }

    #[test]
    fn a_follow_up_waits_for_the_user_and_is_dropped_when_something_changes() {
        let mut state = State::default();
        state.follow_ups.extend(follow_up("p", &asked(1000), &at(None), 0.0));
        assert!(state.due_follow_ups(3.0, &at(None), true).is_empty(), "a mouse button is down");
        assert_eq!(state.due_follow_ups(3.1, &at(None), false).len(), 1);
        state.follow_ups.extend(follow_up("p", &asked(1000), &at(None), 4.0));
        assert!(state.due_follow_ups(4.5, &at(Some(2)), false).is_empty());
        assert!(state.due_follow_ups(6.0, &at(None), false).is_empty(), "a sketch was opened in between");
        state.follow_ups.extend(follow_up("p", &asked(1000), &at(None), 7.0));
        state.pressed("other");
        state.pressed("p");
        assert!(state.due_follow_ups(9.0, &at(None), false).is_empty(), "the user pressed a button themselves");
    }

    #[test]
    fn a_follow_up_needs_all_its_names_and_a_sensible_wait() {
        assert!(follow_up("p", &serde_json::json!({}), &at(None), 0.0).is_none());
        assert!(follow_up("p", &serde_json::json!({"follow_up": {"panel": "main", "button": "next"}}), &at(None), 0.0).is_none());
        assert_eq!(follow_up("p", &asked(0), &at(None), 0.0).unwrap().due, 0.25);
        assert_eq!(follow_up("p", &asked(3_600_000), &at(None), 0.0).unwrap().due, 10.0);
    }

    #[test]
    fn on_show_is_queued_once_per_opening() {
        let mut state = State::default();
        let opened = std::collections::BTreeSet::from([("sample".into(), "jobs".into())]);
        state.observe_panels(opened.clone(), 0.0);
        let first = state.take_notification(0.2).unwrap();
        assert_eq!(first.panels, opened);
        assert!(!first.design_changed);
        state.observe_panels(opened.clone(), 1.0);
        assert!(state.take_notification(1.2).is_none());
        state.observe_panels(Default::default(), 2.0);
        state.observe_panels(opened.clone(), 3.0);
        assert_eq!(state.take_notification(3.2).unwrap().panels, opened);
        state.observe_panels(Default::default(), 4.0);
        state.observe_panels(opened, 5.0);
        state.observe_panels(Default::default(), 5.01);
        assert!(state.take_notification(5.2).is_none());
    }
}
