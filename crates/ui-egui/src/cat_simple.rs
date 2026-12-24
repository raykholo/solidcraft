//! The simple cat, for a window without compute shaders (a browser with WebGL2 alone), where the
//! overlay's shader can't run. The app draws it itself with egui, from the same drawing and in the
//! same coat ([`crate::cat_paint`]): it sits at the lower left of the view, blinks, moves its ears
//! and tail, grooms, looks toward a pointer that comes near, walks to another free place now and then,
//! lies down, sleeps, and wakes up when the design changes. The habits a person can switch on are the
//! other cat's too: it stretches after a save, starts at a refused command, watches the view turn,
//! leaves paw prints, naps at night, waits under Save when that is due, and plays with the ball of yarn
//! ([`crate::cat_yarn`]). It doesn't climb, hide in the part, ride the pointer, visit the cat tree, or
//! act as an agent's pointer (an agent keeps its arrow here).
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
use crate::cat_yarn::{Ball, Room};
use crate::plugin_shaders::TargetKey;

/// The poses in the drawing: the first cell, how many there are, and how many a second
/// (`vendor/solidcat/art/atlas-layout.json`).
type Pose = (usize, usize, f64);
const WALK: Pose = (0, 16, 32.0);
const RUN: Pose = (16, 8, 42.0);
const SIT: Pose = (44, 12, 4.0);
const LOAF: Pose = (56, 11, 3.0);
const GROOM: Pose = (67, 9, 5.0);
const STRETCH: Pose = (76, 8, 5.0);
const NAP: Pose = (84, 9, 4.0);
const BAT: Pose = (157, 4, 8.0);
const WATCH: Pose = (161, 3, 3.0);
const EAT: Pose = (167, 3, 4.0);
/// The curled up cat, which stands still for a person who asked for less motion.
const CURLED: usize = NAP.0 + 2;
/// The cells painted ahead, in the frames drawn anyway: what it does first comes first.
const AHEAD: [Pose; 10] = [SIT, WALK, LOAF, NAP, GROOM, WATCH, STRETCH, EAT, RUN, BAT];

/// The cell in points at size 1, and the ground line in it.
const CELL_PT: [f32; 2] = [170.0, 110.0];
const GROUND: f32 = 104.0;
/// Points a second, and points for each turn of the legs, both at size 1.
const WALK_SPEED: f32 = 63.636;
const WALK_STRIDE: f32 = 31.818;
const RUN_SPEED: f32 = 227.273;
const RUN_STRIDE: f32 = 43.29;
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
/// Seconds from sitting down, or from the last time, until it grooms: at least, and at most.
const GROOM_AFTER: [f64; 2] = [9.0, 24.0];
/// It doesn't start to groom when it lies down this soon.
const GROOM_ENDS: f64 = 12.0;
/// The frames of the grooming, in the shader's order.
const GROOMING: [usize; 28] = [0, 0, 1, 2, 3, 2, 3, 2, 3, 7, 4, 5, 6, 5, 4, 5, 6, 5, 4, 7, 3, 2, 8, 8, 0, 0, 0, 0];
/// Seconds it runs from a refusal beside it, and seconds it minds one at all.
const FLEE: f64 = 0.65;
const MINDS: f32 = 4.0;
/// Seconds between two paw prints, and until one is gone.
const PRINT_EVERY: f64 = 0.5;
const PRINT_STAYS: f64 = 4.0;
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

/// How it gets about at an energy setting: the pose, points a second, and points for each turn of the
/// legs, at size 1. A calm cat strolls, a playful one walks, and with zoomies and chaos it runs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gait {
    pose: Pose,
    speed: f32,
    stride: f32,
}

impl Gait {
    fn of(energy: f32) -> Self {
        let walk = |speed| Self { pose: WALK, speed, stride: WALK_STRIDE };
        let run = |speed| Self { pose: RUN, speed, stride: RUN_STRIDE };
        match energy {
            e if e > 2.5 => run(RUN_SPEED * 1.25),
            e if e > 1.5 => run(RUN_SPEED),
            e if e > 0.5 => walk(WALK_SPEED * 0.9),
            _ => walk(WALK_SPEED * 0.5),
        }
    }

    /// Points for each of its pictures, at `scale`.
    fn step(&self, scale: f32) -> f32 {
        (self.stride * scale).max(1.0) / self.pose.1 as f32
    }

    /// The picture at `x`, going toward `face`: from the way it has gone, not from the clock, so a
    /// paw on the ground stays put.
    fn shown(&self, x: f32, face: f32, scale: f32) -> Shown {
        let step = self.step(scale);
        let steps = x * face / step + 0.5;
        let frame = (steps.floor() as i64).rem_euclid(self.pose.1 as i64) as usize;
        let speed = (self.speed * scale).max(1.0);
        Shown { cell: self.pose.0 + frame, due: f64::from((1.0 - (steps - steps.floor())) * step / speed) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Sit,
    Groom,
    Loaf,
    Nap,
    GetUp,
    Stretch,
    Walk,
    /// Petted, or given a treat.
    Pet,
    Eat,
    /// A command was refused: it turns to the message, and runs from one beside it.
    Alert,
    /// Beside the ball of yarn.
    Play,
}

/// What the cat notices in a frame.
struct Seen<'a> {
    now: f64,
    floor: &'a Floor,
    /// The pointer in the view, in points from its corner.
    pointer: Option<egui::Pos2>,
    /// The design changed since the last frame.
    changed: bool,
    /// The energy setting: 0 calm, 1 playful, 2 zoomies, 3 chaos.
    energy: f32,
    /// The pictures of its [`Gait`] are painted: it doesn't start out before.
    can_walk: bool,
    /// The design was just saved, and the cat stretches after that.
    saved: bool,
    /// It is night, and the cat naps early then.
    night: bool,
    /// The view turning, -1 left to 1 right, for a cat that watches it.
    spin: f32,
    /// The seconds since a command was refused, and where the message is, for a cat that minds.
    refused: Option<(f32, egui::Pos2)>,
    /// The middle of the Save button, while its reminder is due.
    save: Option<f32>,
    /// Where the ball of yarn is, while it is out, and the seconds since the cat hit it.
    ball: Option<f32>,
    batted: Option<f64>,
    /// It leaves paw prints.
    prints: bool,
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
    groom_at: f64,
    /// How old the refusal it last minded was a frame ago (-1: none).
    minded: f32,
    /// Its paw prints: where, and since when.
    prints: Vec<(f32, f64)>,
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
        let mut cat = Self {
            mode: Mode::Sit,
            since: now,
            x,
            face: 1.0,
            goal: x,
            awake: now,
            walk_at: now,
            groom_at: now,
            minded: -1.0,
            prints: Vec::new(),
            last: now,
            luck,
            seed: 0.0,
        };
        cat.seed = cat.chance();
        cat.groom_later(now);
        cat.rest_until_the_next_walk(now, 1.0);
        cat
    }

    /// 0 to 1, another one each time (SplitMix64).
    fn chance(&mut self) -> f64 {
        self.luck = self.luck.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = (self.luck ^ (self.luck >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 32) as f64 / f64::from(u32::MAX)
    }

    /// The more energy, the sooner.
    fn rest_until_the_next_walk(&mut self, now: f64, energy: f32) {
        let wait = WALK_AFTER[0] + (WALK_AFTER[1] - WALK_AFTER[0]) * self.chance();
        self.walk_at = now + wait / f64::from(energy.max(1.0));
    }

    fn groom_later(&mut self, now: f64) {
        self.groom_at = now + GROOM_AFTER[0] + (GROOM_AFTER[1] - GROOM_AFTER[0]) * self.chance();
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
        let new_refusal = self.mind(seen);
        if matches!(self.mode, Mode::Sit | Mode::Loaf) {
            if new_refusal {
                self.turn_to(Mode::Alert, now);
            } else if seen.saved {
                self.turn_to(Mode::Stretch, now);
            }
        }
        self.be_called(seen);
        let age = now - self.since;
        let lie_down = if seen.night { LIE_DOWN_AT_NIGHT } else { LIE_DOWN };
        match self.mode {
            Mode::Sit if now >= self.walk_at && seen.can_walk && seen.save.is_none() => self.set_out(seen),
            Mode::Sit if now >= self.groom_at && now - self.awake < lie_down - GROOM_ENDS => {
                self.groom_later(now);
                self.turn_to(Mode::Groom, now);
            }
            Mode::Groom if age >= GROOMING.len() as f64 / GROOM.2 => self.turn_to(Mode::Sit, now),
            Mode::Sit if age >= 6.0 && now - self.awake >= lie_down => self.turn_to(Mode::Loaf, now),
            Mode::Loaf if age >= 8.0 + 6.0 * self.seed => self.turn_to(Mode::Nap, now),
            Mode::GetUp if age >= 1.0 => self.turn_to(Mode::Stretch, now),
            Mode::Stretch if age >= STRETCHING.len() as f64 / STRETCH.2 => {
                // It has just got up, or a save made it stretch: it sits a while before it grooms.
                self.groom_later(now);
                self.turn_to(Mode::Sit, now);
            }
            Mode::Pet | Mode::Eat if age >= 3.0 => self.turn_to(Mode::Sit, now),
            Mode::Walk => {
                let reach = Gait::of(seen.energy).speed * floor.scale * dt as f32;
                let next = self.x + (self.goal - self.x).clamp(-reach, reach);
                let arrived = (self.goal - next).abs() < 0.01;
                let free = floor.way_free(self.x, next);
                if free {
                    self.x = next;
                    if seen.prints && self.prints.last().is_none_or(|(_, at)| now - at >= PRINT_EVERY) {
                        self.prints.push((next, now));
                    }
                }
                if arrived || !free {
                    self.turn_to(Mode::Sit, now);
                    self.rest_until_the_next_walk(now, seen.energy);
                }
            }
            Mode::Alert => match seen.refused {
                None => self.turn_to(Mode::Sit, now),
                Some((_, message)) => {
                    self.face = if message.x >= self.x { 1.0 } else { -1.0 };
                    if self.flees(seen) {
                        let away = self.x - self.face * RUN_SPEED * floor.scale * dt as f32;
                        if floor.way_free(self.x, away) {
                            self.x = away;
                        }
                    }
                }
            },
            _ => {}
        }
        self.prints.retain(|(_, at)| seen.prints && now - at < PRINT_STAYS);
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

    /// Whether there is a refusal it hasn't minded yet. A new one's age starts again from nothing.
    fn mind(&mut self, seen: &Seen) -> bool {
        let age = seen.refused.map_or(-1.0, |(age, _)| age);
        let before = std::mem::replace(&mut self.minded, age);
        age >= 0.0 && (before < 0.0 || age < before)
    }

    /// Whether it runs from the message of a refusal, which is beside it.
    fn flees(&self, seen: &Seen) -> bool {
        let beside = |message: egui::Pos2| {
            let paws = egui::pos2(self.x, seen.floor.top + GROUND * seen.floor.scale);
            message.distance(paws) < CELL_PT[0] * seen.floor.scale * 2.0
        };
        self.mode == Mode::Alert && seen.now - self.since < FLEE && seen.refused.is_some_and(|(_, message)| beside(message))
    }

    /// The Save button whose reminder is due, or else the ball of yarn, calls it, and keeps it awake.
    fn be_called(&mut self, seen: &Seen) {
        let (now, floor) = (seen.now, seen.floor);
        if self.mode == Mode::Play && (seen.ball.is_none() || seen.save.is_some()) {
            // The times it had planned went by while it played.
            self.groom_later(now);
            self.rest_until_the_next_walk(now, seen.energy);
            self.turn_to(Mode::Sit, now);
        }
        let goal = match (seen.save, seen.ball) {
            (Some(save), _) => Some(save),
            (None, Some(ball)) => {
                // A paw's reach away.
                let (off, side) = ((ball - self.x).abs(), if ball >= self.x { 1.0 } else { -1.0 });
                let beside = (20.0 * floor.scale..=48.0 * floor.scale).contains(&off);
                (!beside).then_some(ball - side * 40.0 * floor.scale)
            }
            (None, None) => return,
        };
        self.awake = now;
        match self.mode {
            Mode::Nap => self.turn_to(Mode::GetUp, now),
            Mode::Sit | Mode::Groom | Mode::Loaf | Mode::Walk | Mode::Play => {
                // One that can't be reached is watched from here.
                let way = goal.filter(|_| seen.can_walk).and_then(|goal| floor.free_near(goal));
                if let Some(goal) = way.filter(|goal| (goal - self.x).abs() > 2.0 && floor.way_free(self.x, *goal)) {
                    self.goal = goal;
                    self.face = if goal >= self.x { 1.0 } else { -1.0 };
                    if self.mode != Mode::Walk {
                        self.turn_to(Mode::Walk, now);
                    }
                } else if let (None, Some(ball)) = (seen.save, seen.ball) {
                    self.face = if ball >= self.x { 1.0 } else { -1.0 };
                    if self.mode != Mode::Play {
                        self.turn_to(Mode::Play, now);
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether it follows the turning view with its head.
    fn watches(&self, seen: &Seen) -> bool {
        matches!(self.mode, Mode::Sit | Mode::Loaf) && seen.spin.abs() > TURNING
    }

    /// The way its picture faces: it runs from a refusal with its back to it.
    fn drawn_face(&self, seen: &Seen) -> f32 {
        if self.flees(seen) { -self.face } else { self.face }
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
    fn drawn_x(&self, seen: &Seen) -> f32 {
        if self.mode != Mode::Walk {
            return self.x;
        }
        let step = Gait::of(seen.energy).step(seen.floor.scale);
        (self.x * self.face / step + 0.5).floor() * step * self.face
    }

    fn shown(&self, seen: &Seen) -> Shown {
        let now = seen.now;
        let age = (now - self.since).max(0.0);
        match self.mode {
            Mode::Walk => Gait::of(seen.energy).shown(self.x, self.face, seen.floor.scale),
            Mode::Alert if self.flees(seen) => Gait::of(2.0).shown(self.x, -self.face, seen.floor.scale),
            Mode::Alert => self.attentive(now, SIT.0 + 9, SIT.0 + 7),
            Mode::Play => match seen.batted.filter(|since| (0.0..0.5).contains(since)) {
                Some(since) => {
                    let (frame, due) = beat(since, BAT.2);
                    Shown { cell: BAT.0 + frame.min(BAT.1 - 1), due }
                }
                None => {
                    let (frame, due) = beat(now, WATCH.2);
                    Shown { cell: WATCH.0 + frame % WATCH.1, due }
                }
            },
            Mode::Groom => {
                let (frame, due) = beat(age, GROOM.2);
                Shown { cell: GROOM.0 + GROOMING.get(frame).copied().unwrap_or(0), due }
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
            Mode::Sit | Mode::Loaf if self.watches(seen) => {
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
            return self.attentive(now, first + flick, self.looking(seen.floor, pointer, first + ears));
        }
        // A slow blink every nine seconds.
        let blinking = (now / 9.0 + self.seed * 0.37).fract() * 9.0 - 6.0;
        if (0.0..1.2).contains(&blinking) {
            let (frame, due) = beat(blinking, 1.0 / 0.3);
            return Shown { cell: first + blink + [0, 1, 1, 2][frame.min(3)], due };
        }
        Shown { cell: first + frame, due: if blinking < 0.0 { due.min(-blinking) } else { due } }
    }

    /// Something has its attention: it keeps to the cell `look`, and now and then its tail flicks (from
    /// the cell `flick` on).
    fn attentive(&self, now: f64, flick: usize, look: usize) -> Shown {
        let turn = (now / 2.6 + self.seed).fract();
        if turn < 0.36 {
            let (frame, due) = beat(turn, 1.0 / 0.12);
            return Shown { cell: flick + frame.min(2), due: due * 2.6 };
        }
        Shown { cell: look, due: (1.0 - turn) * 2.6 }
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
    /// The ball of yarn, while it is out, and its picture, which stays as the cat's does.
    ball: Option<Ball>,
    ball_picture: Option<egui::TextureHandle>,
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

    /// Paints for one frame: first the cell being painted, then the `wanted` ones, then one it will
    /// need soon, those of `going` before the others.
    fn paint(&mut self, ctx: &egui::Context, wanted: impl Iterator<Item = usize>, going: Pose) {
        let Some(look) = &self.look else { return };
        if self.painting.is_none() {
            let ahead = [SIT, going].into_iter().chain(AHEAD).flat_map(|(first, count, _)| first..first + count);
            let next = wanted.chain(ahead).find(|cell| !self.pictures.contains_key(cell));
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

/// A place in the view the overlay's input knows about.
fn sprite(r: egui::Rect, clicks: bool) -> Sprite {
    Sprite { rect: [r.left(), r.top(), r.width(), r.height()], show: true, clicks }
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
    // While the overlay has the person's press, the pointer may have the ball of yarn.
    let grabs = app.plugin_shaders.overlay_input.captured;
    let hand = app.agent.human_pos.filter(|p| focused && (grabs || rect.contains(*p))).map(|p| ((p - rect.min).to_pos2(), grabs));
    let energy = crate::cat_signals::effective_energy(app);
    let (revision, action) = (app.session.revision, app.cat_overlay.action);
    // What the app told the overlay's shader: the cat's habits that are on, and what they wait for.
    let told = app.session.plugin_state.shader_values.get(crate::cat_overlay::ID);
    let habits = told[14] as u32;
    let night = habits & crate::cat_signals::NIGHT_NAP != 0 && !(6.0..22.0).contains(&told[13]);
    let spin = if habits & crate::cat_signals::ORBIT != 0 { told[12] } else { 0.0 };
    let minds = habits & crate::cat_signals::REFUSED != 0 && (0.0..MINDS).contains(&told[9]) && told[10] >= 0.0 && told[11] >= 0.0;
    // The message's place is the window's, and the cat's the view's.
    let refused = minds.then(|| (told[9], (egui::pos2(told[10], told[11]) - rect.min).to_pos2()));
    let kinds = || edges.iter().zip(&frame.edge_kinds);
    let is_save = |(_, kind): &(&[f32; 4], &u32)| **kind == solidcraft_ui_kit::overlay_edges::kinds::SAVE;
    let save = (habits & crate::cat_signals::SAVE_NUDGE != 0).then(|| kinds().find(is_save)).flatten().map(|([x, _, w, _], _)| x + w * 0.5);
    let is_panel = |(_, kind): &(&[f32; 4], &u32)| **kind <= solidcraft_ui_kit::overlay_edges::kinds::BAR;
    let panels: Vec<[f32; 4]> = kinds().filter(is_panel).map(|(edge, _)| *edge).collect();
    let paws = floor.top + GROUND * scale;
    let room = Room { width: rect.width(), floor: paws, panels: &panels };
    let yarn_out = habits & crate::cat_signals::YARN != 0;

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
    let gait = Gait::of(energy);
    let can_walk = state.has(gait.pose);
    if yarn_out && state.ball.is_none() {
        state.ball = Some(Ball::new(&room, now));
    }
    if let Some(ball) = &mut state.ball {
        let stays = if still {
            ball.lie(&room, now);
            yarn_out
        } else {
            ball.update(now, yarn_out, hand, &room)
        };
        if !stays {
            (state.ball, state.ball_picture) = (None, None);
        }
    }
    let Some(cat) = &mut state.cat else { return };
    if poked {
        cat.poked(action > 0, now);
    }
    let mut seen = Seen {
        now,
        floor: &floor,
        pointer,
        changed,
        energy,
        can_walk,
        saved,
        night,
        spin,
        refused,
        save,
        ball: state.ball.as_ref().filter(|_| yarn_out).map(|ball| ball.at.x),
        batted: None,
        prints: habits & crate::cat_signals::PAW_PRINTS != 0,
    };
    // Still: curled up at home, and no clock runs.
    let place = if still { floor.free_near(0.0) } else { cat.update(&seen).then(|| cat.drawn_x(&seen)) };
    if let Some(ball) = &mut state.ball {
        if cat.mode == Mode::Play && !still {
            ball.bat(cat.x, scale, &room, now);
        }
        seen.batted = ball.since_bat(now);
    }
    let face = if still { 1.0 } else { cat.drawn_face(&seen) };
    let Shown { cell, due } = if still { Shown { cell: CURLED, due: f64::INFINITY } } else { cat.shown(&seen) };
    // A walk that is due waits for its pictures.
    let called = save.is_some() || seen.ball.is_some();
    let waits_to_walk = !still && !can_walk && matches!(cat.mode, Mode::Sit | Mode::Play) && (called || now >= cat.walk_at);
    let prints = if still { Vec::new() } else { cat.prints.clone() };
    let ball_cell = state.ball.as_ref().map(Ball::picture);

    if dressed {
        // A still cat needs no other picture.
        let wanted = || std::iter::once(cell).chain(ball_cell);
        if !still || !wanted().all(|cell| state.pictures.contains_key(&cell)) {
            state.paint(&ctx, wanted(), gait.pose);
        }
        if let Some(picture) = ball_cell.and_then(|cell| state.pictures.get(&cell)) {
            state.ball_picture = Some(picture.texture.clone());
        }
        if let Some(picture) = state.pictures.get(&cell) {
            state.last = Some((cell, picture.texture.clone(), picture.cat));
        }
    }
    let late = dressed && (waits_to_walk || !std::iter::once(cell).chain(ball_cell).all(|cell| state.pictures.contains_key(&cell)));
    let rolls = !still && state.ball.as_ref().is_some_and(Ball::moves);
    let next = if late || rolls { due.min(PAINTING) } else { due };
    // The paw prints fade.
    let next = if prints.is_empty() { next } else { next.min(0.2) };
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
    let over = painter.with_clip_rect(rect);
    let tokens = solidcraft_theme::Tokens::get();
    let ink = tokens.viewport_bottom.lerp_to_gamma(tokens.text, 0.5);
    for (x, at) in prints {
        let strength = 0.16 * (1.0 - ((now - at) / PRINT_STAYS) as f32).clamp(0.0, 1.0);
        for aside in [egui::vec2(-6.0, -1.0), egui::vec2(6.0, 1.0)] {
            let middle = rect.min + egui::vec2(x, paws) + aside * scale;
            over.add(egui::Shape::ellipse_filled(middle, egui::vec2(3.3, 2.1) * scale, ink.gamma_multiply(strength)));
        }
    }
    // One click target at most: the ball, while the pointer has it, or is on it, and else the cat.
    let takes_ball = !still && state.ball.as_ref().is_some_and(|ball| ball.held || hand.is_some_and(|(at, _)| ball.under(at)));
    if let Some((texture, cell, body)) = shown {
        let uv = if face < 0.0 { [1.0, 0.0] } else { [0.0, 1.0] };
        let uv = egui::Rect::from_min_max(egui::pos2(uv[0], 0.0), egui::pos2(uv[1], 1.0));
        over.image(texture, cell.translate(rect.min.to_vec2()), uv, tokens.texture_tint);
        // The first is where the cat is, for what is shown beside it. Only the cat itself takes a click,
        // not the empty part of its picture, and only one the app has no use for (`overlay_click`).
        sprites.push(sprite(cell, false));
        if body.is_positive() {
            sprites.push(sprite(body, !takes_ball));
        }
    }
    if let (Some(ball), Some(texture)) = (&state.ball, &state.ball_picture) {
        let middle = rect.min + ball.at.to_vec2();
        let thread: Vec<egui::Pos2> = ball.thread().into_iter().map(|point| middle + point).collect();
        if thread.len() > 1 {
            over.add(egui::Shape::line(thread, egui::Stroke::new(1.6, crate::cat_paint::thread().gamma_multiply(ball.shown))));
        }
        let part = crate::cat_yarn::BOX / egui::vec2(CELL_PT[0], CELL_PT[1]);
        let uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), part);
        over.image(texture.id(), egui::Rect::from_center_size(middle, crate::cat_yarn::BOX), uv, tokens.texture_tint.gamma_multiply(ball.shown));
        // The cat's place comes first in the list, so without a cat there is no ball to press.
        if takes_ball && !sprites.is_empty() {
            sprites.push(sprite(ball.target(), true));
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
