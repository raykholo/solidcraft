//! Design and linked-file invalidations delivered beside the window on the command worker.

use std::collections::BTreeMap;
use std::sync::{Arc, mpsc};

use solidcraft_engine::plugin::{AppState, DesignToken, LinkChange};

use crate::SolveApp;

const INTERVAL: f64 = 0.1;

struct Job {
    uid: u64,
    notification: Notification,
    link_snapshot: Arc<BTreeMap<u64, LinkChange>>,
    panels: BTreeMap<String, solidcraft_engine::plugin::PanelPackage>,
    done: mpsc::Receiver<AppState>,
}

#[derive(Clone)]
struct Notification {
    token: Option<DesignToken>,
    design_changed: bool,
    links: BTreeMap<u64, LinkChange>,
}

#[derive(Default)]
pub(crate) struct State {
    observed_uid: Option<u64>,
    observed: Option<DesignToken>,
    observed_links: Arc<BTreeMap<u64, LinkChange>>,
    pending: Option<(Notification, f64)>,
    job: Option<Job>,
    practice: BTreeMap<u64, PracticeListeners>,
}

#[derive(Default)]
struct PracticeListeners {
    observations: Box<State>,
    job: Option<Job>,
}

impl State {
    /// Keep the newest token without postponing a burst indefinitely.
    pub(crate) fn observe(&mut self, token: Option<DesignToken>, now: f64) {
        if self.observed == token {
            return;
        }
        self.invalidate(token, now);
    }

    fn invalidate(&mut self, token: Option<DesignToken>, now: f64) {
        self.observed = token.clone();
        let (pending, _) = self
            .pending
            .get_or_insert_with(|| (Notification { token: token.clone(), design_changed: false, links: BTreeMap::new() }, now + INTERVAL));
        pending.token = token;
        pending.design_changed = true;
    }

    fn observe_links(&mut self, links: Arc<BTreeMap<u64, LinkChange>>, now: f64) {
        if self.observed_links == links {
            return;
        }
        // Disk observations do not change the modelling token. Keep their invalidation
        // separate so existing design.changed listeners are not invoked by a link check.
        for (component, link) in links.iter() {
            if self.observed_links.get(component) != Some(link) {
                let (pending, _) = self.pending.get_or_insert_with(|| {
                    (Notification { token: self.observed.clone(), design_changed: false, links: BTreeMap::new() }, now + INTERVAL)
                });
                pending.links.insert(*component, link.clone());
            }
        }
        if let Some((pending, _)) = &mut self.pending {
            pending.links.retain(|component, _| links.contains_key(component));
        }
        self.observed_links = links;
    }

    fn retry(&mut self, mut notification: Notification, now: f64) {
        notification.links.retain(|component, link| self.observed_links.get(component) == Some(link));
        if let Some((pending, _)) = &mut self.pending {
            pending.design_changed |= notification.design_changed;
            for (component, link) in notification.links {
                pending.links.entry(component).or_insert(link);
            }
        } else if notification.design_changed || !notification.links.is_empty() {
            self.pending = Some((notification, now + INTERVAL));
        }
    }

    fn take_notification(&mut self, now: f64) -> Option<Notification> {
        if self.pending.as_ref().is_some_and(|(_, due)| now >= *due) { self.pending.take().map(|(notification, _)| notification) } else { None }
    }

    #[cfg(test)]
    pub(crate) fn take_due(&mut self, now: f64) -> Option<Option<DesignToken>> {
        self.take_notification(now).map(|notification| notification.token)
    }
}

pub(crate) fn observe(app: &mut SolveApp) {
    let token = app.session.design_token();
    if app.plugins.events.observed_uid != Some(app.session.uid) {
        let uid = app.session.uid;
        Arc::make_mut(&mut app.session.plugin_state.listener_data)
            .retain(|key, _| key.split_once('.').is_some_and(|(plugin, _)| app.plugin_menu.practice_tabs.get(plugin) == Some(&uid)));
        app.plugins.events.observed_uid = Some(app.session.uid);
        app.plugins.events.pending = None;
        app.plugins.events.observed_links = Default::default();
        app.plugins.events.invalidate(Some(token), app.now);
    } else {
        app.plugins.events.observe(Some(token), app.now);
    }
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
    let mut open = std::collections::BTreeSet::new();
    if let Some(plugin) = crate::plugin_workspaces::active_plugin(app) {
        open.insert(plugin.to_owned());
    }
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
    open.retain(|plugin| !app.plugin_menu.practice_tabs.contains_key(plugin));
    open
}

fn completed(app: &mut SolveApp, job: Job, mut state: AppState) {
    if job.uid != app.session.uid {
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
    if job.panels != app.session.plugin_state.panels {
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
            if let Some(error) = state.listener_failures.remove(&id) {
                app.session.plugin_state.listener_failures.insert(id, error);
            } else {
                app.session.plugin_state.listener_failures.remove(&id);
            }
        }
    }
    let mut data = candidate.plugin_state.listener_data;
    Arc::make_mut(&mut data).retain(|key, _| key.split_once('.').is_none_or(|(plugin, _)| !app.plugin_menu.practice_tabs.contains_key(plugin)));
    for (key, value) in app.session.plugin_state.listener_data.iter() {
        if key.split_once('.').is_some_and(|(plugin, _)| app.plugin_menu.practice_tabs.contains_key(plugin)) {
            Arc::make_mut(&mut data).insert(key.clone(), value.clone());
        }
    }
    panel_data(app, data);
}

/// Validate the exact combination that will be published, including closed panels' live data.
pub(crate) fn panel_candidate(app: &SolveApp, state: &AppState, open: &std::collections::BTreeSet<String>) -> Option<solidcraft_engine::Session> {
    panel_candidate_for(&app.session, &app.preferences.plugin_grants, &app.preferences.disabled_plugins, state, open)
}

fn panel_candidate_for(
    session: &solidcraft_engine::Session,
    grants: &BTreeMap<String, solidcraft_engine::plugin::Grants>,
    disabled: &std::collections::BTreeSet<String>,
    state: &AppState,
    open: &std::collections::BTreeSet<String>,
) -> Option<solidcraft_engine::Session> {
    let mut candidate = session.scratch();
    for (id, package) in &state.panels {
        if open.contains(id)
            && !disabled.contains(id)
            && grants.get(id) == state.grants.get(id)
            && grants.get(id).and_then(|grant| grant.package_hash.as_deref()) == Some(package.approval.as_str())
            && let Some(live) = candidate.plugin_state.panels.get_mut(id).filter(|live| live.approval == package.approval)
        {
            // Adopt data only: a listener cannot change placement or declarations.
            live.data.clone_from(&package.data);
        }
    }
    candidate.plugin_state.listener_data = state.listener_data.clone();
    Arc::make_mut(&mut candidate.plugin_state.listener_data).retain(|key, _| {
        key.split_once('.').is_some_and(|(id, _)| {
            grants.get(id).is_some_and(|grant| grant.package_hash.is_some()) && grants.get(id) == state.grants.get(id) && !disabled.contains(id)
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

pub(crate) fn tick(app: &mut SolveApp, ctx: &egui::Context) {
    tick_on(app, ctx, !cfg!(target_arch = "wasm32"));
}

/// [`tick`], on a platform with worker `threads` or (the web) without.
pub(crate) fn tick_on(app: &mut SolveApp, ctx: &egui::Context, threads: bool) {
    tick_practice(app, ctx, threads);
    tick_with_spawner(app, ctx, |mut scratch, notification| {
        let run = move || {
            let links: Vec<_> = notification.links.into_values().collect();
            solidcraft_engine::plugin::design_notifications(&mut scratch, notification.token, notification.design_changed, &links);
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
    tick_with_spawner(app, ctx, |scratch, notification| spawn(scratch, notification.token));
}

fn tick_with_spawner(
    app: &mut SolveApp,
    ctx: &egui::Context,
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
    if let Some(job) = app.plugins.events.job.take() {
        match job.done.try_recv() {
            Ok(state) => completed(app, job, state),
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
        if app.plugins.events.job.is_none()
            && let Some(notification) = app.plugins.events.take_notification(app.now)
        {
            // The worker replaces outputs only for invoked listeners and prunes caches of
            // packages without current approval. Other event subscriptions keep their data.
            let mut scratch = app.session.scratch();
            scratch.plugin_state.listener_open_plugins = Some(open_plugins(app));
            let retry = notification.clone();
            if let Some(done) = spawn(scratch, notification) {
                app.plugins.events.job = Some(Job {
                    uid: app.session.uid,
                    notification: retry,
                    link_snapshot: app.session.plugin_state.link_changes.clone(),
                    panels: app.session.plugin_state.panels.clone(),
                    done,
                });
            } else {
                app.plugins.events.retry(retry, app.now);
            }
        }
    }
    if app.plugins.events.pending.is_some() || app.plugins.events.job.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// Bound panels observe their own design even while its tab is behind the user's design.
fn tick_practice(app: &mut SolveApp, ctx: &egui::Context, threads: bool) {
    let mut listeners = std::mem::take(&mut app.plugins.events.practice);
    let bindings = app.plugin_menu.practice_tabs.clone();
    let grants = app.preferences.plugin_grants.clone();
    let disabled = app.preferences.disabled_plugins.clone();
    let limits = crate::plugins::host_limits(&app.preferences);
    let owners: std::collections::BTreeSet<_> = bindings.values().copied().collect();
    listeners.retain(|uid, _| owners.contains(uid) && crate::documents::render_owner(app, *uid).is_some());
    for uid in owners {
        let Some(session) = crate::documents::render_owner(app, uid) else { continue };
        let open: std::collections::BTreeSet<_> = session
            .plugin_panels()
            .into_iter()
            .filter_map(|panel| {
                (bindings.get(&panel.plugin) == Some(&uid)
                    && crate::plugin_workspaces::panel_allowed(app, &panel.plugin, &panel.panel.id)
                    && app.panel_runtime.as_ref().is_some_and(|integration| {
                        crate::panel_runtime::plugin_instance(&panel.plugin, &panel.panel)
                            .ok()
                            .is_some_and(|id| integration.runtime().layout().layout().instance(&id).is_ok_and(|instance| instance.requested_open))
                    }))
                .then_some(panel.plugin)
            })
            .collect();
        if open.is_empty() {
            listeners.remove(&uid);
            continue;
        }
        let token = session.design_token();
        let listener = listeners.entry(uid).or_default();
        listener.observations.observe(Some(token.clone()), app.now);
        listener.observations.observe_links(session.plugin_state.link_changes.clone(), app.now);
        if let Some(job) = listener.job.take() {
            let retry = Notification { token: Some(token.clone()), ..job.notification.clone() };
            match job.done.try_recv() {
                Ok(state) => {
                    let valid = job.notification.token == Some(token.clone())
                        && job.panels == session.plugin_state.panels
                        && job.link_snapshot == session.plugin_state.link_changes;
                    if valid {
                        if let Some(mut candidate) = panel_candidate_for(session, &grants, &disabled, &state, &open) {
                            let mut data = session.plugin_state.listener_data.clone();
                            Arc::make_mut(&mut data).retain(|key, _| key.split_once('.').is_none_or(|(plugin, _)| !open.contains(plugin)));
                            for (key, value) in candidate.plugin_state.listener_data.iter() {
                                if key.split_once('.').is_some_and(|(plugin, _)| open.contains(plugin)) {
                                    Arc::make_mut(&mut data).insert(key.clone(), value.clone());
                                }
                            }
                            candidate.plugin_state.listener_data = data;
                            if solidcraft_engine::plugin::check_retained_data(&candidate).is_err() {
                                listener.observations.retry(retry.clone(), app.now);
                                continue;
                            }
                            let owner = if app.session.uid == uid {
                                Some(&mut app.session)
                            } else {
                                app.docs.background_slot_mut(uid).map(|slot| &mut slot.session)
                            };
                            if let Some(owner) = owner {
                                owner.plugin_state.panels = candidate.plugin_state.panels;
                                owner.plugin_state.listener_data = candidate.plugin_state.listener_data;
                                for plugin in &open {
                                    if grants.get(plugin) == state.grants.get(plugin) && !disabled.contains(plugin) {
                                        if let Some(failures) = state.listener_entry_failures.get(plugin) {
                                            owner.plugin_state.listener_entry_failures.insert(plugin.clone(), failures.clone());
                                        } else {
                                            owner.plugin_state.listener_entry_failures.remove(plugin);
                                        }
                                        if let Some(error) = state.listener_failures.get(plugin) {
                                            owner.plugin_state.listener_failures.insert(plugin.clone(), error.clone());
                                        } else {
                                            owner.plugin_state.listener_failures.remove(plugin);
                                        }
                                    }
                                }
                            }
                        } else {
                            listener.observations.retry(retry.clone(), app.now);
                        }
                    } else {
                        listener.observations.retry(retry.clone(), app.now);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => listener.job = Some(job),
                Err(mpsc::TryRecvError::Disconnected) => listener.observations.retry(retry, app.now),
            }
        }
        if listener.job.is_none()
            && let Some(notification) = listener.observations.take_notification(app.now)
        {
            let Some(session) = crate::documents::render_owner(app, uid) else { continue };
            let mut scratch = session.scratch();
            scratch.plugin_state.grants = grants.clone();
            scratch.disabled_plugins = disabled.clone();
            scratch.plugin_limits = limits;
            scratch.plugin_state.listener_open_plugins = Some(open);
            let link_snapshot = session.plugin_state.link_changes.clone();
            let panels = session.plugin_state.panels.clone();
            let delivered = notification.clone();
            let run = move || {
                let links: Vec<_> = delivered.links.into_values().collect();
                solidcraft_engine::plugin::design_notifications(&mut scratch, delivered.token, delivered.design_changed, &links);
                scratch.plugin_state
            };
            let done = if threads {
                crate::control_job::spawn(None, Arc::new(solidcraft_engine::doc::progress::Progress::default()), run)
            } else {
                Some(answered(run()))
            };
            if let Some(done) = done {
                listener.job = Some(Job { uid, notification, link_snapshot, panels, done });
            } else {
                listener.observations.retry(notification, app.now);
            }
        }
        if listener.job.is_some() || listener.observations.pending.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
    app.plugins.events.practice = listeners;
}
