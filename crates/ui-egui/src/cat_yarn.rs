//! The simple cat's ball of yarn ([`crate::cat_simple`]): `vendor/solidcat/src/cat-yarn.wgsl` in Rust,
//! with the same weight, bounce, and roll. It falls to the floor, rolls against panels, can be
//! dragged and thrown, unwinds as it goes, and the cat bats it. Points are the view's, from its corner.

use egui::{Pos2, Rect, Vec2, pos2, vec2};

/// The ball's radius.
const RADIUS: f32 = 10.0;
/// How much farther out than the ball itself a press still takes it.
const REACH: f32 = 5.0;
/// Points a second a second, downward.
const WEIGHT: f32 = 900.0;
/// What is left of its speed after a wall, and after the ground.
const BOUNCE: [f32; 2] = [0.58, 0.48];
/// The longest step it moves in, in seconds, so it can't pass through a bar.
const STEP: f32 = 0.004;
/// How fast a hand can throw it, in points a second, and how quickly the hand's speed is taken over.
const THROW: f32 = 1800.0;
const HAND: f32 = 0.04;
/// The cat's push, sideways and up, and the seconds until its next one.
const PUSH: f32 = 180.0;
const BAT_AGAIN: f64 = 3.0;
/// The first of its pictures: three sizes as it unwinds, and four turns of each.
pub(crate) const PICTURES: (usize, usize) = (194, 12);
/// The part of the 170 by 110 point cell the ball and its thread fill.
pub(crate) const BOX: Vec2 = vec2(110.0, 40.0);

/// Where the ball can be.
pub(crate) struct Room<'a> {
    pub(crate) width: f32,
    /// The line the cat stands on.
    pub(crate) floor: f32,
    /// Panels and bars: left, top, width, and height.
    pub(crate) panels: &'a [[f32; 4]],
}

impl Room<'_> {
    /// `at`, moved into the room.
    fn inside(&self, at: Pos2) -> Pos2 {
        pos2(at.x.clamp(RADIUS, (self.width - RADIUS).max(RADIUS)), at.y.clamp(RADIUS, (self.floor - RADIUS).max(RADIUS)))
    }
}

pub(crate) struct Ball {
    pub(crate) at: Pos2,
    speed: Vec2,
    /// A hand has it.
    pub(crate) held: bool,
    /// 1 while it is out; it fades when it is put away.
    pub(crate) shown: f32,
    /// How far it has unwound, 0 to 1.
    pub(crate) wind: f32,
    /// When the cat hit it last.
    batted: Option<f64>,
    hand: Option<Pos2>,
    hand_speed: Vec2,
    last: f64,
}

impl Ball {
    /// A new ball, dropped from the top of the view.
    pub(crate) fn new(room: &Room, now: f64) -> Self {
        Self {
            at: room.inside(pos2(room.width * 0.5, RADIUS)),
            speed: Vec2::ZERO,
            held: false,
            shown: 1.0,
            wind: 0.0,
            batted: None,
            hand: None,
            hand_speed: Vec2::ZERO,
            last: now,
        }
    }

    /// Whether `hand` is near enough to take it.
    pub(crate) fn under(&self, hand: Pos2) -> bool {
        self.at.distance(hand) <= RADIUS + REACH
    }

    /// What a press has to hit.
    pub(crate) fn target(&self) -> Rect {
        Rect::from_center_size(self.at, Vec2::splat(2.0 * (RADIUS + REACH)))
    }

    /// Whether it needs another frame soon.
    pub(crate) fn moves(&self) -> bool {
        self.held || self.speed != Vec2::ZERO || self.shown < 1.0
    }

    /// Which of its pictures shows it now.
    pub(crate) fn picture(&self) -> usize {
        let wind = (self.wind * 3.0).floor().clamp(0.0, 2.0) as usize;
        PICTURES.0 + wind * 4 + (self.at.x / 8.0).floor().rem_euclid(4.0) as usize
    }

    /// Seconds since the cat hit it.
    pub(crate) fn since_bat(&self, now: f64) -> Option<f64> {
        self.batted.map(|at| now - at)
    }

    /// The cat at `cat`, `size` large, gives it a push, if it is near, on the ground, and rested.
    pub(crate) fn bat(&mut self, cat: f32, size: f32, room: &Room, now: f64) {
        let rested = self.since_bat(now).is_none_or(|since| since >= BAT_AGAIN);
        if rested && !self.held && (cat - self.at.x).abs() < 50.0 * size && (self.at.y - room.floor).abs() < 25.0 {
            self.speed = vec2(if self.at.x >= cat { PUSH } else { -PUSH }, -PUSH);
            self.batted = Some(now);
        }
    }

    /// Puts it on the floor, where it stays: nothing moves for a person who asked for less motion.
    pub(crate) fn lie(&mut self, room: &Room, now: f64) {
        self.at = room.inside(pos2(self.at.x, room.floor));
        (self.speed, self.held, self.shown, self.last) = (Vec2::ZERO, false, 1.0, now);
    }

    /// One frame. `out`: it isn't put away. `hand`: the pointer in the view, and whether its press is
    /// the overlay's and not the app's. `false` once it is gone.
    pub(crate) fn update(&mut self, now: f64, out: bool, hand: Option<(Pos2, bool)>, room: &Room) -> bool {
        let dt = (now - self.last).clamp(0.0, 0.1) as f32;
        self.last = now;
        self.shown = if out { 1.0 } else { self.shown - dt * 2.0 };
        if self.shown <= 0.0 {
            return false;
        }
        if let (Some((to, _)), Some(from)) = (hand, self.hand)
            && dt > 0.0005
        {
            let fast = ((to - from) / dt).clamp(Vec2::splat(-THROW), Vec2::splat(THROW));
            self.hand_speed += (fast - self.hand_speed) * (1.0 - cad_geom::det::exp(f64::from(-dt / HAND)) as f32);
        } else if hand.is_none() {
            self.hand_speed = Vec2::ZERO;
        }
        self.hand = hand.map(|(at, _)| at);
        match hand {
            Some((at, true)) if out && (self.held || self.under(at)) => {
                (self.held, self.at, self.speed) = (true, room.inside(at), Vec2::ZERO);
            }
            _ => {
                if std::mem::take(&mut self.held) {
                    self.speed = self.hand_speed;
                }
                let steps = (dt / STEP).ceil().max(1.0);
                for _ in 0..steps as u32 {
                    self.step(dt / steps, room);
                }
            }
        }
        let speed = self.speed.length();
        self.wind = (self.wind + if speed > 2.0 { speed * dt / 1500.0 } else { -dt * 0.3 }).clamp(0.0, 1.0);
        true
    }

    fn step(&mut self, dt: f32, room: &Room) {
        let before = self.at;
        self.speed.y += WEIGHT * dt;
        self.at += self.speed * dt;
        let inside = room.inside(self.at).x;
        if inside != self.at.x {
            (self.at.x, self.speed.x) = (inside, -self.speed.x * BOUNCE[0]);
        }
        self.at.y = self.at.y.max(RADIUS);
        let mut ground = room.floor - RADIUS;
        for &[left, top, width, height] in room.panels {
            let (right, bottom) = (left + width, top + height);
            if width <= 0.0 || height <= 0.0 || self.at.x + RADIUS <= left || self.at.x - RADIUS >= right {
                continue;
            }
            if before.y + RADIUS <= top + 0.5 {
                // It was above this one: a place to lie on.
                ground = ground.min(top - RADIUS);
            } else if self.at.y + RADIUS > top && self.at.y - RADIUS < bottom {
                if before.y - RADIUS >= bottom {
                    (self.at.y, self.speed.y) = (bottom + RADIUS, self.speed.y.abs() * BOUNCE[0]);
                } else {
                    let after = before.x > left + width * 0.5;
                    (self.at.x, self.speed.x) = (if after { right + RADIUS } else { left - RADIUS }, -self.speed.x * BOUNCE[0]);
                }
            }
        }
        if self.at.y >= ground {
            self.at.y = ground;
            self.speed.y = if self.speed.y.abs() < 35.0 { 0.0 } else { -self.speed.y.abs() * BOUNCE[1] };
            self.speed.x *= cad_geom::det::exp(f64::from(-3.0 * dt)) as f32;
            if self.speed.x.abs() < 2.0 {
                self.speed.x = 0.0;
            }
        }
    }

    /// The thread behind it, from the ball's own middle: longer the more it has unwound.
    pub(crate) fn thread(&self) -> Vec<Vec2> {
        use cad_geom::det::DetMath as _;
        let long = 40.0 * self.wind;
        let points = (long / 2.0).ceil() as usize;
        if points == 0 {
            return Vec::new();
        }
        (0..=points)
            .map(|i| {
                let x = -RADIUS - (i as f32 * 2.0).min(long);
                vec2(x, 8.0 + 2.0 * (x * 0.25).det_sin())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Room = Room { width: 800.0, floor: 500.0, panels: &[] };

    /// Runs `ball` for `seconds` at 30 frames a second, and gives the time after it.
    fn roll(ball: &mut Ball, room: &Room, from: f64, seconds: f64, hand: Option<(Pos2, bool)>) -> f64 {
        let frames = (seconds * 30.0) as usize;
        for i in 1..=frames {
            assert!(ball.update(from + i as f64 / 30.0, true, hand, room));
            assert!(ball.at.x >= RADIUS && ball.at.x <= room.width - RADIUS && ball.at.y <= room.floor - RADIUS + 1e-3, "{:?}", ball.at);
        }
        from + frames as f64 / 30.0
    }

    #[test]
    fn it_falls_to_the_floor_and_comes_to_rest() {
        let mut ball = Ball::new(&ROOM, 0.0);
        assert_eq!(ball.at, pos2(400.0, RADIUS));
        roll(&mut ball, &ROOM, 0.0, 10.0, None);
        assert_eq!(ball.at, pos2(400.0, 490.0));
        assert!(!ball.moves(), "and asks for no more frames");
    }

    #[test]
    fn it_lies_on_a_bar_and_stops_at_a_panel() {
        let panels = [[300.0, 300.0, 200.0, 20.0], [700.0, 0.0, 100.0, 500.0]];
        let room = Room { panels: &panels, ..ROOM };
        let mut ball = Ball::new(&room, 0.0);
        let now = roll(&mut ball, &room, 0.0, 10.0, None);
        assert_eq!(ball.at.y, 290.0, "on the bar");
        ball.at = pos2(600.0, 490.0);
        ball.speed = vec2(900.0, 0.0);
        roll(&mut ball, &room, now, 10.0, None);
        assert!(ball.at.x <= 690.0, "the panel is in its way: {:?}", ball.at);
    }

    #[test]
    fn a_hand_that_has_it_can_throw_it() {
        let mut ball = Ball::new(&ROOM, 0.0);
        let now = roll(&mut ball, &ROOM, 0.0, 10.0, None);
        // A press beside it, or one that is the app's, doesn't take it.
        assert!(ball.update(now + 0.03, true, Some((pos2(440.0, 490.0), true)), &ROOM) && !ball.held);
        assert!(ball.update(now + 0.06, true, Some((ball.at, false)), &ROOM) && !ball.held);
        for i in 0..10 {
            let hand = pos2(400.0 + 20.0 * i as f32, 490.0 - 10.0 * i as f32);
            assert!(ball.update(now + 0.1 + 0.03 * f64::from(i), true, Some((hand, true)), &ROOM));
            assert!(ball.held && ball.at == hand);
        }
        let hand = ball.at;
        assert!(ball.update(now + 0.4, true, Some((hand, false)), &ROOM));
        assert!(!ball.held && ball.speed.x > 100.0 && ball.at.x > hand.x, "{:?}", ball.speed);
    }

    #[test]
    fn the_cat_bats_it_now_and_then() {
        let mut ball = Ball::new(&ROOM, 0.0);
        let now = roll(&mut ball, &ROOM, 0.0, 10.0, None);
        ball.bat(200.0, 1.0, &ROOM, now);
        assert!(!ball.moves(), "too far away");
        ball.bat(370.0, 1.0, &ROOM, now);
        assert!(ball.speed.x > 0.0 && ball.speed.y < 0.0, "away from the cat");
        ball.speed = Vec2::ZERO;
        ball.bat(370.0, 1.0, &ROOM, now + 1.0);
        assert_eq!(ball.speed, Vec2::ZERO, "not at once again");
        ball.bat(370.0, 1.0, &ROOM, now + 3.5);
        assert!(ball.moves());
    }

    #[test]
    fn it_unwinds_as_it_rolls_and_fades_when_it_is_put_away() {
        let mut ball = Ball::new(&ROOM, 0.0);
        assert!(ball.thread().is_empty());
        roll(&mut ball, &ROOM, 0.0, 0.5, None);
        assert!(ball.wind > 0.0 && !ball.thread().is_empty());
        for wind in [0.0, 0.4, 1.0] {
            ball.wind = wind;
            assert!((PICTURES.0..PICTURES.0 + PICTURES.1).contains(&ball.picture()));
        }
        assert!(ball.update(0.55, false, None, &ROOM) && ball.shown < 1.0);
        let gone = (0..20).any(|i| !ball.update(0.6 + 0.05 * f64::from(i), false, None, &ROOM));
        assert!(gone);
    }
}
