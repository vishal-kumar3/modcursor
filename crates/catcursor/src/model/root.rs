//! Whole-body "root" channels: authored curves per state, applied by the renderer.
//! Angles are degrees and offsets are canvas pixels at scale 1.

use super::anim;
use catcursor_core::{Frame, State};
use glam::{Mat4, Vec3};
use serde::Deserialize;
use std::f32::consts::{PI, TAU};

/// How long the brain keeps a scroll state after a notch.
const SCROLL_TICK: f32 = 0.83;
const YAW_SMOOTHING: f32 = 12.0;
/// Key segments this short are linear ("snap"); longer ones ease in and out.
const SNAP: f32 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root {
    pub yaw: f32,
    pub roll: f32,
    pub barrel: f32,
    pub pitch: f32,
    pub tx: f32,
    pub ty: f32,
    pub scale: f32,
    pub scale_y: f32,
}

impl Default for Root {
    fn default() -> Self {
        Self {
            yaw: 45.0,
            roll: 0.0,
            barrel: 0.0,
            pitch: 0.0,
            tx: 0.0,
            ty: 0.0,
            scale: 1.0,
            scale_y: 1.0,
        }
    }
}

impl Root {
    /// The same pose reflected left to right.
    pub fn mirrored(self) -> Self {
        Self {
            yaw: -self.yaw,
            roll: -self.roll,
            barrel: -self.barrel,
            tx: -self.tx,
            ..self
        }
    }

    fn blend(self, to: Self, k: f32) -> Self {
        let angle = |a: f32, b: f32| a + ((b - a + 180.0).rem_euclid(360.0) - 180.0) * k;
        let value = |a: f32, b: f32| a + (b - a) * k;
        Self {
            yaw: angle(self.yaw, to.yaw),
            roll: angle(self.roll, to.roll),
            barrel: angle(self.barrel, to.barrel),
            pitch: angle(self.pitch, to.pitch),
            tx: value(self.tx, to.tx),
            ty: value(self.ty, to.ty),
            scale: value(self.scale, to.scale),
            scale_y: value(self.scale_y, to.scale_y),
        }
    }

    /// `T · Rz(roll) · S · Rx(15°) · Ry(yaw) · Rz(barrel) · Rx(pitch) · T(-pivot)`.
    pub fn transform(&self, pivot_y: f32, units_per_px: f32) -> Mat4 {
        Mat4::from_translation(Vec3::new(self.tx, self.ty, 0.0) * units_per_px)
            * Mat4::from_rotation_z(self.roll.to_radians())
            * Mat4::from_scale(Vec3::new(1.0, self.scale_y, 1.0) * self.scale)
            * Mat4::from_rotation_x(15.0_f32.to_radians())
            * Mat4::from_rotation_y(self.yaw.to_radians())
            * Mat4::from_rotation_z(self.barrel.to_radians())
            * Mat4::from_rotation_x(self.pitch.to_radians())
            * Mat4::from_translation(Vec3::new(0.0, -pivot_y, 0.0))
    }
}

/// A manifest curve: a constant, `[seconds, value]` keys, or a sine wave.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Curve {
    Constant(f32),
    Keys(Vec<[f32; 2]>),
    Wave {
        /// `[amplitude, period in seconds]`
        wave: [f32; 2],
        #[serde(default)]
        base: f32,
        /// The wave stops (value `base`) after this many seconds.
        #[serde(default)]
        until: Option<f32>,
    },
}

impl Curve {
    pub fn value(&self, t: f32) -> f32 {
        match self {
            Self::Constant(value) => *value,
            Self::Keys(points) => keys(points, t),
            Self::Wave { wave, base, until } => {
                if until.is_some_and(|until| t > until) {
                    *base
                } else {
                    base + wave[0] * (TAU * t / wave[1]).sin()
                }
            }
        }
    }

    pub fn is_valid(&self) -> bool {
        match self {
            Self::Constant(value) => value.is_finite(),
            Self::Keys(points) => {
                !points.is_empty()
                    && points.iter().flatten().all(|value| value.is_finite())
                    && points.windows(2).all(|pair| pair[0][0] < pair[1][0])
            }
            Self::Wave { wave, base, until } => {
                wave[0].is_finite()
                    && wave[1].is_finite()
                    && wave[1] > 0.0
                    && base.is_finite()
                    && until.is_none_or(f32::is_finite)
            }
        }
    }
}

/// Per-model replacements for the default curves of a state.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Overrides {
    pub yaw: Option<Curve>,
    pub roll: Option<Curve>,
    pub barrel: Option<Curve>,
    pub pitch: Option<Curve>,
    pub tx: Option<Curve>,
    pub ty: Option<Curve>,
    pub scale: Option<Curve>,
    pub scale_y: Option<Curve>,
}

impl Overrides {
    pub fn curves(&self) -> impl Iterator<Item = &Curve> {
        [
            &self.yaw,
            &self.roll,
            &self.barrel,
            &self.pitch,
            &self.tx,
            &self.ty,
            &self.scale,
            &self.scale_y,
        ]
        .into_iter()
        .flatten()
    }

    fn apply(&self, root: &mut Root, t: f32) {
        for (curve, target) in [
            (&self.yaw, &mut root.yaw),
            (&self.roll, &mut root.roll),
            (&self.barrel, &mut root.barrel),
            (&self.pitch, &mut root.pitch),
            (&self.tx, &mut root.tx),
            (&self.ty, &mut root.ty),
            (&self.scale, &mut root.scale),
            (&self.scale_y, &mut root.scale_y),
        ] {
            if let Some(curve) = curve {
                *target = curve.value(t);
            }
        }
    }
}

fn keys(points: &[[f32; 2]], t: f32) -> f32 {
    let upper = points.partition_point(|point| point[0] <= t);
    if upper == 0 {
        return points[0][1];
    }
    if upper == points.len() {
        return points[upper - 1][1];
    }
    let [t0, a] = points[upper - 1];
    let [t1, b] = points[upper];
    let mut k = (t - t0) / (t1 - t0);
    if t1 - t0 > SNAP + 1e-4 {
        k = anim::smoothstep(k);
    }
    a + (b - a) * k
}

/// The chicken's curves (facing right); other models override them in their manifest.
fn defaults(state: State, t: f32) -> Root {
    let mut root = Root::default();
    match state {
        State::LieDown => root.yaw = keys(&[[0.0, 45.0], [0.3, 30.0], [1.7, 45.0]], t),
        State::Wake => {
            root.yaw = keys(&[[0.17, 45.0], [0.25, 20.0], [1.2, 20.0], [1.6, 45.0]], t);
            root.ty = keys(&[[0.17, 0.0], [0.25, 16.0], [0.65, 16.0], [0.85, 0.0]], t);
        }
        State::PawLeft => {
            root.yaw = 50.0;
            root.scale = keys(&[[0.05, 1.0], [0.12, 1.1], [0.2, 1.1], [0.42, 1.0]], t);
        }
        State::PawRight => root.yaw = 20.0,
        State::Confuse => root.yaw = 0.0,
        State::PawBoth => {
            root.yaw = 10.0;
            root.ty = keys(&[[0.09, 0.0], [0.2, 28.0], [0.34, 28.0], [0.46, 0.0]], t);
        }
        State::Stretch => {
            root.yaw = 85.0;
            root.tx = keys(&[[0.0, 0.0], [0.7, -12.0], [1.6, -12.0], [2.2, 0.0]], t);
        }
        State::Meow => root.yaw = 60.0,
        State::Volume => {
            root.yaw = 0.0;
            if t < 0.875 {
                root.roll = 14.0 * (TAU * t / 0.5).sin();
            }
        }
        State::Roll => {
            root.yaw = keys(&[[0.0, 45.0], [0.12, 90.0], [0.85, 90.0], [1.0, 45.0]], t);
            root.barrel = keys(&[[0.1, 0.0], [0.85, 360.0]], t);
            root.ty = keys(&[[0.0, 0.0], [0.12, -6.0], [0.85, -6.0], [1.0, 0.0]], t);
        }
        State::Hiss => {
            root.yaw = 12.0;
            root.scale = keys(&[[0.04, 1.0], [0.12, 1.12], [1.3, 1.12], [1.6, 1.0]], t);
        }
        State::ScrollUp | State::ScrollDown => root.yaw = 60.0,
        State::Load => root.yaw = 75.0,
        State::Drag => {
            let swing = (TAU * t / 0.9).sin();
            root.yaw = 25.0;
            root.roll = 18.0 * swing;
            root.tx = 10.0 * swing;
            root.ty = 8.0;
        }
        State::PurrTurn => root.yaw = keys(&[[0.1, 45.0], [2.2, 405.0]], t),
        State::SpinFall => {
            root.roll = keys(
                &[
                    [0.0, 0.0],
                    // A wide stagger that cannot pass for a head tilt.
                    [0.12, 30.0],
                    [0.3, -30.0],
                    [0.45, 26.0],
                    [0.55, 0.0],
                    // Accelerating topple.
                    [0.6, -4.0],
                    [0.65, -15.0],
                    [0.7, -34.0],
                    [0.75, -61.0],
                    [0.8, -95.0],
                    [0.9, -87.0],
                    [1.0, -95.0],
                    [2.6, -95.0],
                    [3.05, 0.0],
                ],
                t,
            );
            root.tx = keys(
                &[
                    [0.0, 0.0],
                    [0.12, -10.0],
                    [0.3, 10.0],
                    [0.45, -8.0],
                    [0.55, 0.0],
                ],
                t,
            );
            root.ty = keys(&[[0.55, 0.0], [0.8, -22.0], [2.6, -22.0], [3.05, 0.0]], t);
        }
        _ if state.as_str() == "typing" => root.yaw = 8.0,
        _ => {}
    }
    root
}

/// States whose yaw follows the direction of travel instead of being mirrored.
pub fn follows_heading(state: State) -> bool {
    matches!(state, State::Walk | State::Run)
}

fn scroll_direction(state: State) -> Option<f32> {
    match state {
        State::ScrollUp => Some(-1.0),
        State::ScrollDown => Some(1.0),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct Scroll {
    direction: f32,
    start: f32,
    target: f32,
}

/// Turns brain frames into screen-space root values, blending across state changes.
#[derive(Default)]
pub struct Rig {
    state: Option<State>,
    state_time: Option<f32>,
    flipped: bool,
    from: Option<Root>,
    elapsed: f32,
    last: Option<Root>,
    heading: Option<f32>,
    scroll: Option<Scroll>,
}

impl Rig {
    /// Whether the facing-right render has to be mirrored.
    pub fn flipped(&self) -> bool {
        self.flipped
    }

    pub fn update(&mut self, frame: &Frame, overrides: Option<&Overrides>, dt: f32) -> Root {
        let state = frame.state;
        let t = finite(frame.pose.state_time);
        let facing = finite(frame.pose.facing);
        let flipped = !follows_heading(state) && facing.cos() < 0.0;
        let restarted = anim::restarted(self.state, state, self.state_time, t);
        let changed = self.state != Some(state) || restarted;
        if changed || flipped != self.flipped {
            self.from = self.last;
            self.elapsed = 0.0;
        }
        if changed {
            self.start_scroll(state);
        }
        self.state = Some(state);
        self.state_time = Some(t);
        self.flipped = flipped;

        let mut root = defaults(state, t);
        if let Some(overrides) = overrides {
            overrides.apply(&mut root, t);
        }
        if flipped {
            root = root.mirrored();
        }
        if follows_heading(state) {
            let target = PI / 2.0 - facing;
            let heading = self.heading.map_or(target, |heading| {
                anim::smooth_angle(heading, target, dt, YAW_SMOOTHING)
            });
            self.heading = Some(heading);
            root.yaw = heading.to_degrees();
        } else {
            self.heading = None;
        }
        if let Some(scroll) = self.scroll {
            let progress = (t / SCROLL_TICK).clamp(0.0, 1.0);
            // Never mirrored: scrolling up always turns the same way.
            root.roll = scroll.start + (scroll.target - scroll.start) * progress;
            let travel = if scroll.direction < 0.0 { 12.0 } else { -6.0 };
            root.ty += travel * (root.roll.to_radians() / 2.0).sin().abs();
        }

        if let Some(from) = self.from {
            self.elapsed += dt.clamp(0.0, 0.1);
            let duration = anim::blend_duration(state);
            let target_roll = root.roll;
            root = from.blend(root, anim::smoothstep(self.elapsed / duration));
            if self.scroll.is_some() {
                root.roll = target_roll;
            }
            if self.elapsed >= duration {
                self.from = None;
            }
        }
        self.last = Some(root);
        root
    }

    /// One full turn per notch; a notch during a turn queues at most one more.
    fn start_scroll(&mut self, state: State) {
        let Some(direction) = scroll_direction(state) else {
            self.scroll = None;
            return;
        };
        let roll = self.last.map_or(0.0, |root| root.roll);
        let start = (roll + 180.0).rem_euclid(360.0) - 180.0;
        let shift = start - roll;
        let target = match self.scroll {
            Some(previous) if previous.direction == direction => {
                let mut target = previous.target + shift + direction * 360.0;
                while (target - start) * direction > 720.0 {
                    target -= direction * 360.0;
                }
                target
            }
            _ => (start / 360.0).round() * 360.0 + direction * 360.0,
        };
        self.scroll = Some(Scroll {
            direction,
            start,
            target,
        });
    }
}

fn finite(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::{Rig, Root};
    use catcursor_core::{CatBrain, ExternalEvent, Input, State};

    fn input(step: u32, scroll: f32, events: Vec<ExternalEvent>) -> Input {
        Input {
            pointer_x: 10.0,
            pointer_y: 10.0,
            buttons: Default::default(),
            scroll,
            dt: 1.0 / 60.0,
            time: step as f32 / 60.0,
            replace_cursor: false,
            events,
        }
    }

    /// Unwrapped roll travelled and the last scroll frame, driving a real brain.
    fn scroll(notches: &[u32], delta: f32) -> (f32, Root) {
        let mut brain = CatBrain::new(1.0);
        let mut rig = Rig::default();
        rig.update(&brain.tick(&input(0, 0.0, vec![])), None, 1.0 / 60.0);
        let (mut travelled, mut last) = (0.0, Root::default());
        for step in 1..180 {
            let notch = if notches.contains(&step) { delta } else { 0.0 };
            let frame = brain.tick(&input(step, notch, vec![]));
            let root = rig.update(&frame, None, 1.0 / 60.0);
            let turned = (root.roll - last.roll + 180.0).rem_euclid(360.0) - 180.0;
            assert!(turned.abs() < 40.0, "roll jumped {turned} at step {step}");
            travelled += turned;
            last = root;
        }
        (travelled, last)
    }

    #[test]
    fn one_scroll_notch_is_exactly_one_turn_over_the_scroll_tick() {
        for (delta, turn) in [(1.0, -360.0), (-1.0, 360.0)] {
            let (travelled, last) = scroll(&[1], delta);
            assert!((travelled - turn).abs() < 0.01, "{travelled}");
            assert!(last.roll.rem_euclid(360.0).min(360.0) < 0.01);
        }
        let mut brain = CatBrain::new(1.0);
        let mut rig = Rig::default();
        brain.tick(&input(0, 0.0, vec![]));
        let mut roll_at = Vec::new();
        for step in 1..=49 {
            let frame = brain.tick(&input(step, if step == 1 { -1.0 } else { 0.0 }, vec![]));
            roll_at.push(rig.update(&frame, None, 1.0 / 60.0).roll);
        }
        assert!(roll_at[24] > 160.0 && roll_at[24] < 200.0, "half way");
        assert!(
            roll_at[48] > 350.0,
            "almost done at 0.82 s: {}",
            roll_at[48]
        );
    }

    #[test]
    fn fast_notches_queue_one_extra_turn_and_end_upright() {
        let (travelled, _) = scroll(&[1, 10, 15, 20], 1.0);
        let turns = travelled / -360.0;
        assert!((turns - turns.round()).abs() < 1e-3, "{turns}");
        assert!((2.0 - 0.01..=3.0 + 0.01).contains(&turns), "{turns}");
    }

    #[test]
    fn a_shake_reads_differently_from_loading_from_the_first_moment() {
        let rolls = |name: &str| {
            let mut brain = CatBrain::new(1.0);
            let mut rig = Rig::default();
            (0..=60)
                .map(|step| {
                    let events = if step == 0 {
                        vec![ExternalEvent::React(name.into())]
                    } else {
                        vec![]
                    };
                    let frame = brain.tick(&input(step, 0.0, events));
                    rig.update(&frame, None, 1.0 / 60.0).roll
                })
                .collect::<Vec<_>>()
        };
        let (fall, load) = (rolls("shake"), rolls("load"));
        // A stagger to both sides, then lying down within the first second.
        assert!(fall[..33].iter().any(|roll| *roll > 20.0), "{fall:?}");
        assert!(fall[..33].iter().any(|roll| *roll < -20.0), "{fall:?}");
        assert!(fall[60] < -80.0, "{fall:?}");
        assert!(load.iter().all(|roll| roll.abs() < 1.0), "{load:?}");
    }

    #[test]
    fn roll_purr_and_fall_move_different_root_channels() {
        let pose = |name: &str| {
            let mut brain = CatBrain::new(1.0);
            let mut rig = Rig::default();
            let mut root = Root::default();
            for step in 0..=60 {
                let events = if step == 0 {
                    vec![ExternalEvent::React(name.into())]
                } else {
                    vec![]
                };
                let frame = brain.tick(&input(step, 0.0, events));
                if step == 0 {
                    assert_ne!(frame.state, State::Idle);
                }
                if step < 55 {
                    root = rig.update(&frame, None, 1.0 / 60.0);
                }
            }
            root
        };
        let (roll, purr, fall) = (pose("roll"), pose("purr"), pose("shake"));
        assert!(roll.barrel > 180.0 && roll.roll.abs() < 1.0, "{roll:?}");
        assert!(
            purr.yaw > 120.0 && purr.barrel == 0.0 && purr.roll == 0.0,
            "{purr:?}"
        );
        assert!(
            fall.roll < -80.0 && fall.barrel == 0.0 && (fall.yaw - 45.0).abs() < 1.0,
            "{fall:?}"
        );
    }
}
