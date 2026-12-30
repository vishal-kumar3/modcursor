//! A pet that keeps company with the pointer instead of being pinned to it: it trails the
//! path the pointer came along, catches up when left behind and never rests on top of it.

use crate::settings::Follow;

/// The screen area a pet should stay inside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    fn holds(&self, (x, y): (f32, f32), radius: f32) -> bool {
        x - radius >= self.left
            && x + radius <= self.right
            && y - radius >= self.top
            && y + radius <= self.bottom
    }
}

pub(crate) struct Companion {
    pub x: f32,
    pub y: f32,
    vx: f32,
    vy: f32,
    /// Dragged behind the pointer; the line between them is the direction of travel.
    leash: (f32, f32),
    heading: (f32, f32),
    /// Where the pointer was when the pet came to rest.
    settled: Option<(f32, f32)>,
    started: bool,
}

impl Default for Companion {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            leash: (0.0, 0.0),
            heading: (1.0, 0.0),
            settled: None,
            started: false,
        }
    }
}

impl Companion {
    pub fn speed(&self) -> f32 {
        self.vx.hypot(self.vy)
    }

    /// Radians, screen coordinates: the way the pointer has been travelling.
    pub fn heading(&self) -> f32 {
        self.heading.1.atan2(self.heading.0)
    }

    /// Follow the direction of travel without moving the pet.
    pub fn track(&mut self, pointer: (f32, f32), nudge: f32) {
        if !self.started {
            self.leash = pointer;
        }
        let (dx, dy) = (pointer.0 - self.leash.0, pointer.1 - self.leash.1);
        let length = dx.hypot(dy);
        let slack = nudge.max(1.0);
        if length > slack {
            self.heading = (dx / length, dy / length);
            self.leash = (
                pointer.0 - self.heading.0 * slack,
                pointer.1 - self.heading.1 * slack,
            );
        }
    }

    /// Stop where it is.
    pub fn halt(&mut self) {
        (self.vx, self.vy) = (0.0, 0.0);
    }

    /// Put the pet exactly on the pointer, as when it stands in for the cursor.
    pub fn pin(&mut self, pointer: (f32, f32)) {
        (self.x, self.y) = pointer;
        (self.vx, self.vy) = (0.0, 0.0);
        self.settled = None;
        self.started = true;
    }

    /// Where the pet belongs: `distance` behind the pointer, turned aside if that is off screen.
    fn spot(
        &self,
        pointer: (f32, f32),
        distance: f32,
        radius: f32,
        screen: Option<Rect>,
    ) -> (f32, f32) {
        let (hx, hy) = self.heading;
        let behind = [(hx, hy), (-hy, hx), (hy, -hx), (-hx, -hy)]
            .map(|(x, y)| (pointer.0 - x * distance, pointer.1 - y * distance));
        screen
            .and_then(|screen| behind.into_iter().find(|&spot| screen.holds(spot, radius)))
            .unwrap_or(behind[0])
    }

    /// Advance towards the pointer. `radius` is the pet's size and `pace` slows it down.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        pointer: (f32, f32),
        dt: f32,
        radius: f32,
        follow: &Follow,
        screen: Option<Rect>,
        pace: f32,
    ) {
        let first = !self.started;
        self.track(pointer, follow.nudge);
        let distance = follow.gap + radius;
        let spot = self.spot(pointer, distance, radius, screen);
        if first {
            (self.x, self.y) = spot;
            self.settled = Some(pointer);
            self.started = true;
            return;
        }
        if let Some((px, py)) = self.settled {
            let nudged = (pointer.0 - px).hypot(pointer.1 - py) <= follow.nudge;
            let covered = (pointer.0 - self.x).hypot(pointer.1 - self.y) < radius - 1.0;
            if nudged && !covered {
                return;
            }
            self.settled = None;
        }
        let (dx, dy) = (spot.0 - self.x, spot.1 - self.y);
        let left = dx.hypot(dy);
        let max = follow.max_speed * pace;
        // Brake in time to stop on the spot.
        let wanted = max
            .min((1.4 * follow.acceleration * left).sqrt())
            .min(left * 10.0);
        let (wx, wy) = if left > 0.0 {
            (dx / left * wanted, dy / left * wanted)
        } else {
            (0.0, 0.0)
        };
        let change = (wx - self.vx).hypot(wy - self.vy);
        let limit = follow.acceleration * dt;
        let share = if change > limit { limit / change } else { 1.0 };
        self.vx += (wx - self.vx) * share;
        self.vy += (wy - self.vy) * share;
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        if (spot.0 - self.x).hypot(spot.1 - self.y) < 2.0 && self.speed() < 40.0 {
            (self.x, self.y) = spot;
            (self.vx, self.vy) = (0.0, 0.0);
            self.settled = Some(pointer);
        }
    }
}
