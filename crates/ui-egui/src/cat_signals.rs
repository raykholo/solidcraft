//! SolidCat: what the host tells the overlay cat, as 16 numbers.
//!
//! The built-in overlay reads these values each frame through `cat_overlay`.
//!
//! | slot | meaning |
//! |---|---|
//! | 0-7 | the cat tree's anchors in view points ([`crate::cat_tree::Tree::anchors`]: perch x, y, door x, y, door visible, hook x, y, hook visible), -1 when not drawn |
//! | 8 | `saved_age`: seconds since the last successful save, -1 never, at most 60 |
//! | 9 | `refused_age`: seconds since an error message was shown (a command refused), -1 none, at most 60 |
//! | 10, 11 | `refused_x`, `refused_y`: the centre of that message in view points, -1 none |
//! | 12 | `orbit_spin`: -1 the view turning left to +1 turning right, 0 still, from the camera's yaw rate, smoothed |
//! | 13 | `local_hour`: 0 to 23.99, the local time of day |
//! | 14 | the cat's behaviours that are on, as a bit mask ([`mask`]); SolidCat adds 32 ([`SAVE_NUDGE`]) while its save reminder is due |
//! | 15 | signed action sequence, supplied by `cat_overlay`: positive pet, negative treat |
//!
//! Turning right is the camera's yaw growing (the model seems to turn clockwise seen from above);
//! one quarter turn a second is full speed.
//!
//! The local hour is the UTC time of day plus the offset the host gave ([`CatSignals::utc_offset_minutes`]):
//! the browser build reads it from the page's `Date`; the desktop apps read the machine's own
//! offset (its time zone, daylight saving included) when the host gives none.

use egui::Pos2;

use crate::SolveApp;

/// Slots in the array.
pub const SLOTS: usize = 16;
/// Ages stop at this many seconds.
pub const MAX_AGE: f32 = 60.0;
/// The yaw rate, in radians a second, that reads as full spin: a quarter turn a second.
pub const FULL_SPIN: f64 = std::f64::consts::FRAC_PI_2;
/// The spin eases toward the camera's with this time constant, in seconds.
pub const SPIN_EASE: f64 = 0.2;
/// A spin this small reads as still.
pub const SPIN_DEAD: f32 = 0.02;
/// The largest hour, so the slot stays under 24.
pub const MAX_HOUR: f32 = 23.99;

/// The bits of slot 14: which of the cat's behaviours are on.
pub const SAVED: u32 = 1;
pub const REFUSED: u32 = 2;
pub const ORBIT: u32 = 4;
pub const PAW_PRINTS: u32 = 8;
pub const NIGHT_NAP: u32 = 16;
/// SolidCat's save reminder is due: the cat walks to the Save button (an edge of kind SAVE).
pub const SAVE_NUDGE: u32 = 32;
/// The cat is the agent pointer; its paw is the hotspot.
pub const AGENT_CAT: u32 = 64;
/// The agent is in a click phase.
pub const AGENT_CLICK: u32 = 128;
/// The yarn ball is out.
pub const YARN: u32 = 256;

/// When things last happened, in seconds on the app's clock.
#[derive(Clone, Debug, Default)]
pub struct CatSignals {
    saved_at: Option<f64>,
    yarn_touched_at: Option<f64>,
    refused_at: Option<f64>,
    /// Where the refusal's message was last seen, in view points.
    refused_at_point: Option<(f32, f32)>,
    /// The last yaw sample (radians, seconds) and the spin it gave, -1 to 1.
    yaw: Option<(f64, f64)>,
    spin: f32,
    /// Minutes east of UTC, as the host knows them; none reads as UTC.
    pub utc_offset_minutes: Option<i32>,
}

impl CatSignals {
    pub fn yarn_out(&self, now: f64) -> bool {
        self.yarn_touched_at.is_some_and(|at| now - at < 120.0)
    }

    pub fn toggle_yarn(&mut self, now: f64) {
        self.yarn_touched_at = if self.yarn_out(now) { None } else { Some(now) };
    }

    pub fn touch_yarn(&mut self, now: f64) {
        if self.yarn_out(now) {
            self.yarn_touched_at = Some(now);
        }
    }

    /// A save finished.
    pub fn saved(&mut self, now: f64) {
        self.saved_at = Some(now);
    }

    /// A command was refused: its message is, or is about to be, on screen.
    pub fn refused(&mut self, now: f64) {
        self.refused_at = Some(now);
        self.refused_at_point = None;
    }

    /// Where the refusal's message is now (its centre in view points), if it is on screen.
    pub fn message_at(&mut self, centre: Option<Pos2>) {
        if self.refused_at.is_some()
            && let Some(p) = centre
        {
            self.refused_at_point = Some((p.x, p.y));
        }
    }

    /// The camera's yaw (radians) at `now`; the spin follows its rate.
    pub fn orbit(&mut self, now: f64, yaw: f64) {
        if let Some((last_yaw, last_at)) = self.yaw {
            let dt = now - last_at;
            if dt <= 0.0 {
                return;
            }
            if dt > 1.0 {
                self.spin = 0.0;
            } else {
                let turn = (yaw - last_yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                let target = (turn / dt / FULL_SPIN).clamp(-1.0, 1.0);
                let ease = 1.0 - (-dt / SPIN_EASE).exp();
                self.spin += ((target - f64::from(self.spin)) * ease) as f32;
            }
        }
        self.yaw = Some((yaw, now));
    }

    /// The spin at `now`: what it was at the last sample, easing to still since.
    pub fn spin_at(&self, now: f64) -> f32 {
        let since = self.yaw.map_or(0.0, |(_, at)| (now - at).max(0.0));
        let spin = self.spin * (-since / SPIN_EASE).exp() as f32;
        if spin.abs() < SPIN_DEAD { 0.0 } else { spin.clamp(-1.0, 1.0) }
    }
}

/// An age in seconds as the slots carry it: -1 when it never happened, else 0 to [`MAX_AGE`].
pub fn age(at: Option<f64>, now: f64) -> f32 {
    at.map_or(-1.0, |at| ((now - at) as f32).clamp(0.0, MAX_AGE))
}

/// The local hour, 0 to 23.99, at `unix_ms` for a place `offset_minutes` east of UTC.
pub fn local_hour(unix_ms: f64, offset_minutes: i32) -> f32 {
    let seconds = (unix_ms / 1000.0 + f64::from(offset_minutes) * 60.0).rem_euclid(86_400.0);
    ((seconds / 3600.0) as f32).clamp(0.0, MAX_HOUR)
}

/// Slot 14: the behaviours that are on, one bit each (1 saved, 2 refused, 4 orbit, 8 paw prints,
/// 16 night nap; SolidCat adds 32, [`SAVE_NUDGE`]).
pub fn mask(saved: bool, refused: bool, orbit: bool, paw_prints: bool, night_nap: bool) -> u32 {
    [(saved, SAVED), (refused, REFUSED), (orbit, ORBIT), (paw_prints, PAW_PRINTS), (night_nap, NIGHT_NAP)]
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(0, |bits, (_, bit)| bits | bit)
}

/// The 16 numbers: `anchors` are slots 0 to 7 as they are, then the ages, the refusal's place, the
/// spin, `hour` (the local hour), the `mask` and 0. `now` is on the clock the events used.
pub fn values(anchors: &[f32; 8], signals: &CatSignals, now: f64, hour: f32, mask: u32) -> [f32; SLOTS] {
    let (x, y) = signals.refused_at_point.filter(|_| signals.refused_at.is_some()).unwrap_or((-1.0, -1.0));
    let mut v = [0.0; SLOTS];
    v[..8].copy_from_slice(anchors);
    v[8] = age(signals.saved_at, now);
    v[9] = age(signals.refused_at, now);
    v[10] = x;
    v[11] = y;
    v[12] = signals.spin_at(now);
    v[13] = hour.clamp(0.0, MAX_HOUR);
    v[14] = mask as f32;
    v[15] = 0.0;
    v
}

/// The behaviours the preferences have on.
pub fn mask_of(app: &SolveApp) -> u32 {
    let p = &app.preferences;
    mask(p.cat_stretch_after_saving, p.cat_react_when_refused, p.cat_watch_view_turn, p.cat_paw_prints, p.cat_night_naps)
}

/// Minutes east of UTC on this machine right now (its time zone, daylight saving included).
#[cfg(not(target_arch = "wasm32"))]
fn machine_offset_minutes() -> Option<i32> {
    Some(chrono::Local::now().offset().local_minus_utc() / 60)
}

/// The browser build has no machine clock to ask: the web app gives the page's offset.
#[cfg(target_arch = "wasm32")]
fn machine_offset_minutes() -> Option<i32> {
    None
}

/// The numbers now, from the app's own state.
pub fn current(app: &SolveApp) -> [f32; SLOTS] {
    let now = crate::now_ms();
    let offset = app.cat_signals.utc_offset_minutes.or_else(machine_offset_minutes).unwrap_or(0);
    let hour = local_hour(now, offset);
    let mut v = values(&app.cat_tree.anchors, &app.cat_signals, now / 1000.0, hour, mask_of(app));
    if crate::edition::SOLIDCAT {
        if crate::cat_helper::save_nudge(app) {
            v[14] = (mask_of(app) | SAVE_NUDGE) as f32;
        }
    }
    v[14] = (v[14] as u32 | agent_mask(app)) as f32;
    if crate::edition::SOLIDCAT && app.cat_signals.yarn_out(now / 1000.0) {
        v[14] = ((v[14] as u32) | YARN) as f32;
    }
    v[15] = effective_energy(app);
    v
}

/// The single visual energy value shared by the overlay and sketch label paint.
pub fn effective_energy(app: &crate::SolveApp) -> f32 {
    let reduced = app.panel_runtime().is_some_and(|r| r.environment().motion == crate::panel_runtime::Motion::Reduced);
    let theme = if app.preferences.theme == "system" {
        if app.ui.dark { &app.preferences.theme_night } else { &app.preferences.theme_day }
    } else {
        &app.preferences.theme
    };
    energy(&app.preferences.cat_energy, theme, reduced)
}

pub fn energy(setting: &str, theme: &str, reduced: bool) -> f32 {
    if reduced {
        return 0.0;
    }
    match setting {
        "playful" => 1.0,
        "zoomies" => 2.0,
        "chaos" => 3.0,
        "background" => match theme {
            "solidcat-peach" => 1.0,
            "solidcat-apricot" => 2.0,
            "solidcat-orange" => 3.0,
            _ => 0.0,
        },
        _ => 0.0,
    }
}

#[cfg(test)]
#[test]
fn cat_energy_levels_and_reduced_motion() {
    for (theme, expected) in [("solidcat", 0.0), ("solidcat-peach", 1.0), ("solidcat-apricot", 2.0), ("solidcat-orange", 3.0), ("solidcat-dark", 0.0)]
    {
        assert_eq!(energy("background", theme, false), expected);
        for (setting, level) in [("calm", 0.0), ("playful", 1.0), ("zoomies", 2.0), ("chaos", 3.0)] {
            assert_eq!(energy(setting, theme, false), level);
            assert_eq!(energy(setting, theme, true), 0.0);
        }
        assert_eq!(energy("background", theme, true), 0.0);
    }
}

/// Every frame, where the navigator is drawn: the camera's yaw, and where the error message is.
pub fn tick(app: &mut SolveApp) {
    let now = crate::now_ms() / 1000.0;
    let yaw = app.cam.yaw;
    let message = app.status.as_ref().filter(|s| s.2).and_then(|_| crate::scenario::rect_of("toast")).map(|r| r.center());
    app.cat_signals.orbit(now, yaw);
    app.cat_signals.message_at(message);
}

#[cfg(test)]
#[path = "cat_signals_tests.rs"]
mod tests;

pub(crate) fn agent_mask(app: &SolveApp) -> u32 {
    if app.preferences.cat_agent == "cat" && app.agent.active(app.ui.agent_cursor.show, app.now) {
        AGENT_CAT | if app.agent.clicking(app.now) { AGENT_CLICK } else { 0 }
    } else {
        0
    }
}
