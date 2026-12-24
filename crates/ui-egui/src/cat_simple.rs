//! The simple cat, for a window without compute shaders (a browser with WebGL2 alone), where the
//! overlay's shader can't run. The app draws it itself with egui, from the same drawing and in the
//! same coat ([`crate::cat_paint`]): it sits at the lower left of the view, blinks, moves its ears
//! and tail, looks toward a pointer that comes near, walks to another free place now and then, lies
//! down, sleeps, and wakes up when the design changes.
//!
//! Its poses and their timing are the shader's (`vendor/solidcat/src/pointer-cat.wgsl` and
//! `cat-idle.wgsl`), and so is the floor it walks on (`cat-space.wgsl`), which keeps it off every
//! panel, bar, and button the app tells the overlay about. It asks for another frame only when its
//! next picture is due.

use std::collections::BTreeMap;

use solidcraft_engine::plugin::shader::Sprite;

use crate::SolveApp;
use crate::cat_paint::{Look, Painted, Painting, as_drawn};
use crate::cat_pictures::{ATLAS, MASK, Sheet};
use crate::plugin_shaders::TargetKey;

/// The poses in the drawing: the first cell, how many there are, and how many a second
/// (`vendor/solidcat/art/atlas-layout.json`).
type Pose = (usize, usize, f64);
const WALK: Pose = (0, 16, 32.0);
const SIT: Pose = (44, 12, 4.0);
const LOAF: Pose = (56, 11, 3.0);
const STRETCH: Pose = (76, 8, 5.0);
const NAP: Pose = (84, 9, 4.0);
const WATCH: Pose = (161, 3, 3.0);
const EAT: Pose = (167, 3, 4.0);
/// The curled up cat, which stands still for a person who asked for less motion.
const CURLED: usize = NAP.0 + 2;
/// The cells painted ahead, in the frames drawn anyway: what it does first comes first.
const AHEAD: [Pose; 7] = [SIT, WALK, LOAF, NAP, WATCH, STRETCH, EAT];

/// The cell in points at size 1, and the ground line in it.
const CELL_PT: [f32; 2] = [170.0, 110.0];
const GROUND: f32 = 104.0;
/// Points a second, and points for each turn of the legs, both at size 1.
const WALK_SPEED: f32 = 63.636;
const WALK_STRIDE: f32 = 31.818;
/// The size setting's default (`plugin.json`).
const SIZE: f32 = 0.66;
/// The largest cat whose box a click target may have (256 points wide).
const MAX_SCALE: f32 = 1.5;
/// How near the pointer has to be for the cat to look at it, in points.
const NEAR: f32 = 240.0;
/// Seconds without a change to the design until it lies down.
const LIE_DOWN: f64 = 45.0;
/// The same at night, for a cat with night naps.
const LIE_DOWN_AT_NIGHT: f64 = 10.0;
/// How fast the view has to turn for the cat to watch it.
const TURNING: f32 = 0.15;
/// Seconds between two walks: at least, and at most.
const WALK_AFTER: [f64; 2] = [20.0, 40.0];
/// The frames of the stretch, in the shader's order.
const STRETCHING: [usize; 15] = [0, 1, 2, 3, 3, 3, 3, 4, 5, 6, 6, 6, 5, 7, 7];
/// How much of a cell is painted a frame, in reads of the drawing: about 0.2 ms.
const WORK: u32 = 24_000;
/// Until the next frame while the picture due now is still being painted.
const PAINTING: f64 = 0.033;

/// Where the cat can be along the bottom of the view, in points from the view's corner.
struct Floor {
    width: f32,
    height: f32,
    scale: f32,
    /// The top of the cat's cell.
    top: f32,
    /// Stretches the cat's middle can't be in, because a panel, bar, or button is there.
    taken: Vec<[f32; 2]>,
}

impl Floor {
    /// `edges` are the outlines the overlay's shader is told about (`sc_edge`).
    fn new(size: egui::Vec2, scale: f32, edges: &[[f32; 4]]) -> Self {
        let (width, height) = (size.x, size.y);
        // Only a strip along the bottom is the floor: a panel at the right is in the way, it doesn't lift the floor.
        let strip = |[x, y, w, _]: &[f32; 4]| x + w > width - CELL_PT[0] * scale - 16.0 && *y > height * 0.5 && *w > width * 0.5;
        let bottom = edges.iter().filter(|edge| strip(edge)).fold(height, |bottom, edge| bottom.min(edge[1]));
        let top = (bottom - GROUND * scale).max(0.0);
        let (paws, half) = (top + GROUND * scale, CELL_PT[0] * 0.5 * scale + 8.0);
        let in_the_way = |[_, y, _, h]: &&[f32; 4]| paws > y + 1.0 && top < y + h + 8.0;
        let taken = edges.iter().filter(in_the_way).map(|[x, _, w, _]| [x - half, x + w + half]).collect();
        Self { width, height, scale, top, taken }
    }

    fn free_at(&self, x: f32) -> bool {
        let half = CELL_PT[0] * 0.5 * self.scale;
        x - half >= 0.0
            && x + half <= self.width
            && CELL_PT[1] * self.scale + 8.0 <= self.height
            && !self.taken.iter().any(|[from, to]| x > *from && x < *to)
    }

    /// The free place nearest to `aim`, when there is one.
    fn free_near(&self, aim: f32) -> Option<f32> {
        let from = CELL_PT[0] * 0.5 * self.scale + 8.0;
        let to = (self.width - from).max(from);
        let aim = aim.clamp(from, to);
        let beside = self.taken.iter().flat_map(|[left, right]| [left - 0.5, right + 0.5]);
        [aim, from, to].into_iter().chain(beside).filter(|x| self.free_at(*x)).min_by(|a, b| (a - aim).abs().total_cmp(&(b - aim).abs()))
    }

    /// Whether everything between two places is free too, so the cat can walk there.
    fn way_free(&self, a: f32, b: f32) -> bool {
        let (from, to) = (a.min(b), a.max(b));
        self.free_at(a) && self.free_at(b) && !self.taken.iter().any(|[left, right]| to > *left && from < *right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Sit,
    Loaf,
    Nap,
    GetUp,
    Stretch,
    Walk,
    /// Petted, or given a treat.
    Pet,
    Eat,
}

/// What the cat notices in a frame.
struct Seen<'a> {
    now: f64,
    floor: &'a Floor,
    /// The pointer in the view, in points from its corner.
    pointer: Option<egui::Pos2>,
    /// The design changed since the last frame.
    changed: bool,
    /// How fast it walks, against the drawing's own speed: a calm cat strolls.
    pace: f32,
    /// Its walking pictures are painted: it doesn't start out before.
    can_walk: bool,
    /// The design was just saved, and the cat stretches after that.
    saved: bool,
    /// It is night, and the cat naps early then.
    night: bool,
    /// The view turning, -1 left to 1 right, for a cat that watches it.
    spin: f32,
}

/// The cat's mind.
struct Cat {
    mode: Mode,
    /// Since when, on the app's clock, in seconds.
    since: f64,
    /// The cat's middle.
    x: f32,
    /// 1 looks right, -1 left.
    face: f32,
    goal: f32,
    /// When something last kept it awake.
    awake: f64,
    walk_at: f64,
    last: f64,
    luck: u64,
    /// Shifts its blinks and flicks, so they don't come with the clock.
    seed: f64,
}

/// The picture for now: its cell, and in how many seconds the next one is due.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    cell: usize,
    due: f64,
}

/// The frame of a loop of `fps` pictures a second at `time`, and the seconds left of it.
fn beat(time: f64, fps: f64) -> (usize, f64) {
    let frame = (time.max(0.0) * fps).floor();
    (frame as usize, ((frame + 1.0) / fps - time.max(0.0)).max(0.0))
}

impl Cat {
    fn new(now: f64, x: f32, luck: u64) -> Self {
        let mut cat = Self { mode: Mode::Sit, since: now, x, face: 1.0, goal: x, awake: now, walk_at: now, last: now, luck, seed: 0.0 };
        cat.seed = cat.chance();
        cat.rest_until_the_next_walk(now);
        cat
    }

    /// 0 to 1, another one each time (SplitMix64).
    fn chance(&mut self) -> f64 {
        self.luck = self.luck.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = (self.luck ^ (self.luck >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 32) as f64 / f64::from(u32::MAX)
    }

    fn rest_until_the_next_walk(&mut self, now: f64) {
        self.walk_at = now + WALK_AFTER[0] + (WALK_AFTER[1] - WALK_AFTER[0]) * self.chance();
    }

    fn turn_to(&mut self, mode: Mode, now: f64) {
        (self.mode, self.since) = (mode, now);
    }

    /// The person petted it, or gave it a treat.
    fn poked(&mut self, pet: bool, now: f64) {
        self.awake = now;
        self.turn_to(if pet { Mode::Pet } else { Mode::Eat }, now);
    }

    /// One frame. `false` when there is no free place for it in the view.
    fn update(&mut self, seen: &Seen) -> bool {
        let (now, floor) = (seen.now, seen.floor);
        let dt = (now - self.last).clamp(0.0, 0.1);
        self.last = now;
        if !floor.free_at(self.x) {
            // A panel that opens on the cat moves it to the nearest free floor at once.
            let Some(to) = floor.free_near(self.x) else { return false };
            self.x = to;
            if self.mode == Mode::Walk {
                self.turn_to(Mode::Sit, now);
            }
        }
        if seen.changed {
            self.awake = now;
            match self.mode {
                Mode::Nap => self.turn_to(Mode::GetUp, now),
                Mode::Loaf => self.turn_to(Mode::Sit, now),
                _ => {}
            }
        }
        if seen.saved && matches!(self.mode, Mode::Sit | Mode::Loaf) {
            self.turn_to(Mode::Stretch, now);
        }
        let age = now - self.since;
        let lie_down = if seen.night { LIE_DOWN_AT_NIGHT } else { LIE_DOWN };
        match self.mode {
            Mode::Sit if now >= self.walk_at && seen.can_walk => self.set_out(seen),
            Mode::Sit if age >= 6.0 && now - self.awake >= lie_down => self.turn_to(Mode::Loaf, now),
            Mode::Loaf if age >= 8.0 + 6.0 * self.seed => self.turn_to(Mode::Nap, now),
            Mode::GetUp if age >= 1.0 => self.turn_to(Mode::Stretch, now),
            Mode::Stretch if age >= STRETCHING.len() as f64 / STRETCH.2 => self.turn_to(Mode::Sit, now),
            Mode::Pet | Mode::Eat if age >= 3.0 => self.turn_to(Mode::Sit, now),
            Mode::Walk => {
                let reach = WALK_SPEED * seen.pace * floor.scale * dt as f32;
                let next = self.x + (self.goal - self.x).clamp(-reach, reach);
                let arrived = (self.goal - next).abs() < 0.01;
                let free = floor.way_free(self.x, next);
                if free {
                    self.x = next;
                }
                if arrived || !free {
                    self.turn_to(Mode::Sit, now);
                    self.rest_until_the_next_walk(now);
                }
            }
            _ => {}
        }
        if self.watches(seen) {
            self.face = if seen.spin > 0.0 { 1.0 } else { -1.0 };
        } else if matches!(self.mode, Mode::Sit | Mode::Loaf)
            && let Some(pointer) = self.near(floor, seen.pointer)
            && (pointer.x - self.x).abs() > CELL_PT[0] * floor.scale * 0.35
        {
            self.face = if pointer.x >= self.x { 1.0 } else { -1.0 };
        }
        true
    }

    /// Whether it follows the turning view with its head.
    fn watches(&self, seen: &Seen) -> bool {
        self.mode == Mode::Sit && seen.spin.abs() > TURNING
    }

    /// Starts a walk to another free place it can reach without crossing a panel.
    fn set_out(&mut self, seen: &Seen) {
        let floor = seen.floor;
        for _ in 0..4 {
            let aim = self.chance() as f32 * floor.width;
            let far = |goal: &f32| (goal - self.x).abs() > CELL_PT[0] * floor.scale;
            if let Some(goal) = floor.free_near(aim).filter(|goal| far(goal) && floor.way_free(self.x, *goal)) {
                self.goal = goal;
                self.face = if goal >= self.x { 1.0 } else { -1.0 };
                self.turn_to(Mode::Walk, seen.now);
                return;
            }
        }
        // Nowhere to go: again in four seconds.
        self.walk_at = seen.now + 4.0;
    }

    /// The pointer when it is near the cat's middle.
    fn near(&self, floor: &Floor, pointer: Option<egui::Pos2>) -> Option<egui::Pos2> {
        let middle = egui::pos2(self.x, floor.top + CELL_PT[1] * 0.5 * floor.scale);
        pointer.filter(|pointer| pointer.distance(middle) < NEAR)
    }

    /// Where the cat is drawn: a walk goes in whole frames of the gait, so a paw on the ground stays put.
    fn drawn_x(&self, scale: f32) -> f32 {
        if self.mode != Mode::Walk {
            return self.x;
        }
        let step = (WALK_STRIDE * scale).max(1.0) / WALK.1 as f32;
        (self.x * self.face / step + 0.5).floor() * step * self.face
    }

    fn shown(&self, seen: &Seen) -> Shown {
        let now = seen.now;
        let age = (now - self.since).max(0.0);
        match self.mode {
            Mode::Walk => {
                // The frame comes from the distance walked, not from the clock.
                let step = (WALK_STRIDE * seen.floor.scale).max(1.0) / WALK.1 as f32;
                let steps = self.x * self.face / step + 0.5;
                let frame = (steps.floor() as i64).rem_euclid(WALK.1 as i64) as usize;
                let speed = (WALK_SPEED * seen.pace * seen.floor.scale).max(1.0);
                Shown { cell: WALK.0 + frame, due: f64::from((1.0 - (steps - steps.floor())) * step / speed) }
            }
            Mode::Nap if age < 1.5 => {
                let (frame, due) = beat(age, 2.0);
                Shown { cell: NAP.0 + frame.min(2), due }
            }
            Mode::Nap => {
                // It breathes, and every eleven seconds an ear twitches.
                let twitch = (now / 11.0 + self.seed * 0.5).fract() * 11.0;
                if twitch < 0.5 {
                    let (frame, due) = beat(twitch, 4.0);
                    return Shown { cell: NAP.0 + 7 + frame % 2, due };
                }
                let (frame, due) = beat(now, 1.25);
                Shown { cell: NAP.0 + 3 + frame % 4, due: due.min(11.0 - twitch) }
            }
            Mode::GetUp => {
                let (frame, due) = beat(age, 3.0);
                Shown { cell: NAP.0 + 2 - frame.min(2), due }
            }
            Mode::Stretch => {
                let (frame, due) = beat(age, STRETCH.2);
                Shown { cell: STRETCH.0 + STRETCHING.get(frame).copied().unwrap_or(7), due }
            }
            Mode::Pet => Shown { cell: SIT.0 + 4, due: (3.0 - age).max(0.0) },
            Mode::Eat => {
                let (frame, due) = beat(age, EAT.2);
                Shown { cell: EAT.0 + frame % EAT.1, due }
            }
            Mode::Sit if self.watches(seen) => {
                let (frame, due) = beat(now, WATCH.2);
                Shown { cell: WATCH.0 + frame % WATCH.1, due }
            }
            Mode::Sit => {
                let (frame, due) = beat(now, SIT.2);
                self.resting(seen, SIT.0, (frame % 4, due), [4, 7, 9])
            }
            Mode::Loaf => {
                let (frame, due) = beat(now, LOAF.2);
                self.resting(seen, LOAF.0, ([0, 1, 2, 1][frame % 4], due), [3, 6, 8])
            }
        }
    }

    /// Sitting and lying share their idle life; only the cells differ: `blink`, `ears`, and `flick` are
    /// the first of each, counted from `first`.
    fn resting(&self, seen: &Seen, first: usize, (frame, due): (usize, f64), [blink, ears, flick]: [usize; 3]) -> Shown {
        let now = seen.now;
        if let Some(pointer) = self.near(seen.floor, seen.pointer) {
            let turn = (now / 2.6 + self.seed).fract();
            if turn < 0.36 {
                let (frame, due) = beat(turn, 1.0 / 0.12);
                return Shown { cell: first + flick + frame.min(2), due: due * 2.6 };
            }
            return Shown { cell: self.looking(seen.floor, pointer, first + ears), due: (1.0 - turn) * 2.6 };
        }
        // A slow blink every nine seconds.
        let blinking = (now / 9.0 + self.seed * 0.37).fract() * 9.0 - 6.0;
        if (0.0..1.2).contains(&blinking) {
            let (frame, due) = beat(blinking, 1.0 / 0.3);
            return Shown { cell: first + blink + [0, 1, 1, 2][frame.min(3)], due };
        }
        Shown { cell: first + frame, due: if blinking < 0.0 { due.min(-blinking) } else { due } }
    }

    /// The cell that looks at a near pointer: up at one above the head, else with the ears toward it.
    fn looking(&self, floor: &Floor, pointer: egui::Pos2, ears: usize) -> usize {
        let ahead = (pointer.x - self.x) * self.face;
        let above = floor.top + 45.0 * floor.scale - pointer.y;
        if self.mode == Mode::Sit && above > 20.0 * floor.scale && above > ahead.abs() * 0.5 {
            return WATCH.0 + if ahead.abs() <= above * 0.5 { 1 } else { usize::from(ahead > 0.0) * 2 };
        }
        ears + usize::from(ahead < 0.0)
    }
}

/// A painted cell on the graphics card.
struct Picture {
    texture: egui::TextureHandle,
    /// The part of the cell the cat fills.
    cat: egui::Rect,
}

/// The simple cat, kept with the app's cat state. Empty while it isn't drawn.
#[derive(Default)]
pub(crate) struct State {
    cat: Option<Cat>,
    look: Option<Look>,
    pictures: BTreeMap<usize, Picture>,
    painting: Option<Painting>,
    /// The picture shown last, which stays until the next one is painted.
    last: Option<(usize, egui::TextureHandle, egui::Rect)>,
    /// The view it is in, and the frame and the time that was last drawn.
    view: Option<(TargetKey, u64, f64)>,
    revision: u64,
    action: i16,
    /// The seconds since the last save, a frame ago (-1: none).
    saved: f32,
    /// The overlay's key while the cat is on the screen.
    drawing: Option<&'static str>,
    /// The picture sheet a thread unpacks now.
    #[cfg(not(target_arch = "wasm32"))]
    unpacking: Option<&'static str>,
}

/// The overlay this cat stands in for, while it is on the screen.
pub(crate) fn drawing(app: &SolveApp) -> Option<&str> {
    app.cat_overlay.simple.drawing
}

/// Whether this cat is in another view than the one drawn, or clicked, now: there is only one, and
/// where it would be in this view, a click is the app's.
pub(crate) fn elsewhere(app: &mut SolveApp, ctx: &egui::Context) -> bool {
    let Some((owner, ..)) = app.cat_overlay.simple.view else { return false };
    owner != (ctx.viewport_id(), app.viewport.scene_slot())
}

/// Forgets the cat and its pictures, when it is switched off or can't be drawn here.
pub(crate) fn stop(app: &mut SolveApp) {
    let state = &app.cat_overlay.simple;
    if state.view.is_none() && state.look.is_none() {
        return;
    }
    app.cat_overlay.simple = State::default();
    app.plugin_shaders.overlay_input = Default::default();
}

/// The [`Sheet`] `name`, unpacked once: on a thread of its own, and in the browser, which has none, in
/// a frame of its own. `Some(None)` when it can't be read, `None` until it is ready.
fn unpacked(state: &mut State, ctx: &egui::Context, name: &'static str) -> Option<Option<std::sync::Arc<Sheet>>> {
    if let Some(sheet) = crate::cat_pictures::sheet_here(name) {
        return Some(sheet);
    }
    crate::cat_pictures::ask(name);
    crate::cat_pictures::bytes(name)?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        if state.unpacking == Some(name) {
            return None;
        }
        state.unpacking = Some(name);
        let repaint = ctx.clone();
        let work = move || {
            crate::cat_pictures::sheet(name);
            repaint.request_repaint();
        };
        if crate::worker::spawn("cat drawing", work).is_ok() {
            return None;
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = state;
    crate::cat_pictures::sheet(name);
    ctx.request_repaint();
    None
}

impl State {
    /// Has the look for `palette`, once its sheets are unpacked. A cat that changes its coat keeps the
    /// old one until the new one is painted.
    fn dress(&mut self, ctx: &egui::Context, palette: [[f32; 4]; 16]) -> Option<()> {
        if self.look.as_ref().is_some_and(|look| *look.palette() == palette) {
            return Some(());
        }
        let atlas = unpacked(self, ctx, ATLAS)??;
        let mask = if as_drawn(&palette) { None } else { Some(unpacked(self, ctx, MASK)??) };
        self.look = Some(Look::new(palette, atlas, mask)?);
        self.pictures.clear();
        self.painting = None;
        Some(())
    }

    /// Paints for one frame: first the cell being painted, then `wanted`, then one it will need soon.
    fn paint(&mut self, ctx: &egui::Context, wanted: usize) {
        let Some(look) = &self.look else { return };
        if self.painting.is_none() {
            let ahead = AHEAD.iter().flat_map(|(first, count, _)| *first..first + count);
            let next = std::iter::once(wanted).chain(ahead).find(|cell| !self.pictures.contains_key(cell));
            self.painting = next.map(Painting::new);
        }
        if self.painting.as_mut().is_some_and(|painting| painting.advance(look, WORK))
            && let Some(done) = self.painting.take()
        {
            let cell = done.cell;
            let Painted { image, cat } = done.finish();
            self.pictures.insert(cell, Picture { texture: ctx.load_texture("simple_cat", image, egui::TextureOptions::LINEAR), cat });
        }
    }

    fn has(&self, (first, count, _): Pose) -> bool {
        (first..first + count).all(|cell| self.pictures.contains_key(&cell))
    }
}

/// How big the cat is, as `cat_scale` in the shader: the size setting times the coat's own size.
fn scale(app: &SolveApp, key: &str, coat_size: f32) -> f32 {
    let size = app.preferences.shader_settings.get(&format!("{key}/size")).copied().filter(|size| size.is_finite()).unwrap_or(SIZE);
    let coat_size = if coat_size == 0.0 { 1.0 } else { coat_size.clamp(0.5, 2.0) };
    (size.clamp(0.25, 1.5) * coat_size).min(MAX_SCALE)
}

/// Draws the cat over the view `rect`, where [`crate::plugin_overlay::paint`] draws the overlay's
/// picture elsewhere: over the model, under every panel.
pub(crate) fn show(app: &mut SolveApp, painter: &egui::Painter, rect: egui::Rect) {
    let ctx = painter.ctx().clone();
    let now = ctx.input(|i| i.time);
    let view = (ctx.viewport_id(), app.viewport.scene_slot());
    let number = ctx.cumulative_frame_nr();
    // One cat: another view of the design has it, for as long as that view is drawn. The views of one
    // window are drawn in the same frames; another window draws when it likes.
    let taken = |(owner, frame, at): (TargetKey, u64, f64)| {
        owner != view && if owner.0 == view.0 { number <= frame.saturating_add(1) } else { now - at < 2.0 }
    };
    if app.cat_overlay.simple.view.is_some_and(taken) {
        return;
    }
    app.cat_overlay.simple.view = Some((view, number, now));
    let key = if app.preferences.overlay_shader == crate::cat_overlay::STILL { crate::cat_overlay::STILL } else { crate::cat_overlay::ANIMATED };
    let still = key == crate::cat_overlay::STILL || crate::cat_overlay::reduced_motion(app, &ctx);
    let palette = crate::cat_coat::themed(app, crate::cat_overlay::ID).palette_with_chonk(app.preferences.cat_chonk);
    let dressed = app.cat_overlay.simple.dress(&ctx, palette).is_some();
    if !dressed && app.cat_overlay.simple.last.is_none() {
        // Its pictures aren't here yet.
        return;
    }

    let scale = scale(app, key, palette[15][2]);
    let frame = crate::plugin_shaders::view_frame_values(app, &ctx, rect);
    let edges = frame.edges.get(..frame.edge_count as usize).unwrap_or(&frame.edges);
    let floor = Floor::new(rect.size(), scale, edges);
    let focused = ctx.input(|i| i.focused);
    let over_a_panel = frame.activity & 4 != 0;
    // Only the person's own pointer: an agent's has a drawing of its own here.
    let pointer = app.agent.human_pos.filter(|p| focused && !over_a_panel && rect.contains(*p)).map(|p| (p - rect.min).to_pos2());
    let pace = if crate::cat_signals::effective_energy(app) > 0.5 { 0.9 } else { 0.5 };
    let (revision, action) = (app.session.revision, app.cat_overlay.action);
    // What the app told the overlay's shader: the cat's habits that are on, and what they wait for.
    let told = app.session.plugin_state.shader_values.get(crate::cat_overlay::ID);
    let habits = told[14] as u32;
    let night = habits & crate::cat_signals::NIGHT_NAP != 0 && !(6.0..22.0).contains(&told[13]);
    let spin = if habits & crate::cat_signals::ORBIT != 0 { told[12] } else { 0.0 };

    let state = &mut app.cat_overlay.simple;
    if state.cat.is_none() {
        let Some(home) = floor.free_near(0.0) else {
            app.plugin_shaders.overlay_input = Default::default();
            state.drawing = None;
            return;
        };
        state.cat = Some(Cat::new(now, home, crate::now_ms() as u64));
        (state.revision, state.action, state.saved) = (revision, action, told[8]);
    }
    let changed = std::mem::replace(&mut state.revision, revision) != revision;
    let poked = std::mem::replace(&mut state.action, action) != action;
    // A new save's age starts again from nothing.
    let before = std::mem::replace(&mut state.saved, told[8]);
    let saved = habits & crate::cat_signals::SAVED != 0 && (0.0..3.0).contains(&told[8]) && (before < 0.0 || told[8] < before);
    let can_walk = state.has(WALK);
    let Some(cat) = &mut state.cat else { return };
    if poked {
        cat.poked(action > 0, now);
    }
    let seen = Seen { now, floor: &floor, pointer, changed, pace, can_walk, saved, night, spin };
    // Still: curled up at home, and no clock runs.
    let place = if still { floor.free_near(0.0) } else { cat.update(&seen).then(|| cat.drawn_x(scale)) };
    let face = if still { 1.0 } else { cat.face };
    let Shown { cell, due } = if still { Shown { cell: CURLED, due: f64::INFINITY } } else { cat.shown(&seen) };
    // A walk that is due waits for its pictures.
    let waits_to_walk = !still && !can_walk && cat.mode == Mode::Sit && now >= cat.walk_at;

    if dressed {
        // A still cat needs no other picture.
        if !still || !state.pictures.contains_key(&cell) {
            state.paint(&ctx, cell);
        }
        if let Some(picture) = state.pictures.get(&cell) {
            state.last = Some((cell, picture.texture.clone(), picture.cat));
        }
    }
    let late = dressed && (waits_to_walk || !state.pictures.contains_key(&cell));
    let next = if late { due.min(PAINTING) } else { due };
    if next.is_finite() {
        // Behind another window it moves less often. A hair late, so the next picture is due by then.
        let next = if focused { next } else { next.max(0.1) };
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(next.max(0.0) + 0.002));
    }

    let shown = place.zip(state.last.as_ref()).map(|(x, (_, texture, cat))| {
        let size = egui::vec2(CELL_PT[0], CELL_PT[1]) * scale;
        let cell = egui::Rect::from_min_size(egui::pos2(x - size.x * 0.5, floor.top), size);
        // The part of the cell the cat fills, the right way round.
        let (left, right) = if face < 0.0 { (1.0 - cat.right(), 1.0 - cat.left()) } else { (cat.left(), cat.right()) };
        let body = egui::Rect::from_min_max(
            egui::pos2(cell.left() + left * size.x, cell.top() + cat.top() * size.y),
            egui::pos2(cell.left() + right * size.x, cell.top() + cat.bottom() * size.y),
        );
        (texture.id(), cell, body)
    });
    state.drawing = shown.map(|_| key);
    let mut sprites = Vec::new();
    if let Some((texture, cell, body)) = shown {
        let uv = if face < 0.0 { [1.0, 0.0] } else { [0.0, 1.0] };
        let uv = egui::Rect::from_min_max(egui::pos2(uv[0], 0.0), egui::pos2(uv[1], 1.0));
        painter.with_clip_rect(rect).image(
            texture,
            cell.translate(rect.min.to_vec2()),
            uv,
            solidcraft_theme::Tokens::get().texture_tint,
        );
        // The first is where the cat is, for what is shown beside it. Only the cat itself takes a click,
        // not the empty part of its picture, and only one the app has no use for (`overlay_click`).
        let sprite = |r: egui::Rect, clicks| Sprite { rect: [r.left(), r.top(), r.width(), r.height()], show: true, clicks };
        sprites.push(sprite(cell, false));
        if body.is_positive() {
            sprites.push(sprite(body, true));
        }
    }
    let input = &mut app.plugin_shaders.overlay_input;
    if input.key != app.preferences.overlay_shader {
        *input = crate::plugin_shaders::OverlayInput { key: app.preferences.overlay_shader.clone(), ..Default::default() };
    }
    input.sprites = sprites;
}

#[cfg(test)]
#[path = "cat_simple_tests.rs"]
mod tests;
