//! Everything a user can tune. Parsing the file is the caller's job.

use crate::brain::{SoundCue, State};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An event mapped to this animation does nothing.
pub const NONE: &str = "none";

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Model id, or empty for the 2D cat. Read at start only.
    pub model: String,
    pub scale: f32,
    pub sound: bool,
    /// Loudness, 0 to 1.
    pub sound_volume: f32,
    /// Animation → `false` to leave out the 2D effects drawn over a 3D model.
    pub effects: BTreeMap<String, bool>,
    pub replace_cursor: bool,
    pub follow: Follow,
    pub facing: Facing,
    pub movement: Movement,
    pub idle: Idle,
    pub shrink: Shrink,
    pub click: Click,
    pub scroll: Scroll,
    pub shake: Shake,
    pub terminal: Terminal,
    pub reactions: Reactions,
    /// Extra `catcursor react <name>` names → animation.
    pub custom: BTreeMap<String, String>,
    /// Animation → seconds, replacing the built-in length.
    pub durations: BTreeMap<String, f32>,
    /// Animation → sound, replacing the built-in sound.
    pub sounds: BTreeMap<String, String>,
}

/// How a 3D model keeps company with the pointer. Distances are pixels.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Follow {
    /// Space between the pointer and the resting pet.
    pub gap: f32,
    pub max_speed: f32,
    pub acceleration: f32,
    /// Pointer moves shorter than this do not move a resting pet.
    pub nudge: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Facing {
    /// Higher turns faster.
    pub turn_rate: f32,
    /// Degrees the head tips when the pointer is straight above or below.
    pub head_tilt: f32,
    pub body_tilt: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Movement {
    /// Pixels per second above which the pet walks, then runs.
    pub walk_speed: f32,
    pub run_speed: f32,
}

/// Seconds without movement.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Idle {
    pub sit_after: f32,
    pub lie_after: f32,
    pub sleep_after: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shrink {
    /// Resting size of a 3D model, 1.0 to keep it full size.
    pub size: f32,
    pub seconds: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Click {
    /// Whether a 3D model dashes to the point of a left click.
    pub lunge: bool,
    pub reach_seconds: f32,
    pub hold_seconds: f32,
    pub return_seconds: f32,
    pub drag_distance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scroll {
    /// Whether a 3D model curls into a ball.
    pub ball: bool,
    /// Ball turns per second for one notch, and at most.
    pub turns_per_second: f32,
    pub max_turns_per_second: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shake {
    /// Movement between two samples below this is ignored.
    pub min_step: f32,
    pub reversals: u32,
    pub window_seconds: f32,
    /// Average pixels per second from which a shake counts as fast.
    pub fast_speed: f32,
    /// How long a slow shake waits for it to turn fast.
    pub decide_seconds: f32,
    pub cooldown_seconds: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Terminal {
    /// Exit codes that are not reported as a failed command.
    pub ignore_exit_codes: Vec<i32>,
}

/// Event → animation name, or `none`.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Reactions {
    pub left_click: String,
    pub right_click: String,
    pub middle_click: String,
    pub drag: String,
    pub scroll_up: String,
    pub scroll_down: String,
    pub slow_shake: String,
    pub fast_shake: String,
    pub typing: String,
    pub volume: String,
    pub command_not_found: String,
    pub command_failed: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model: String::new(),
            scale: 1.0,
            sound: true,
            sound_volume: 1.0,
            effects: BTreeMap::new(),
            replace_cursor: false,
            follow: Follow::default(),
            facing: Facing::default(),
            movement: Movement::default(),
            idle: Idle::default(),
            shrink: Shrink::default(),
            click: Click::default(),
            scroll: Scroll::default(),
            shake: Shake::default(),
            terminal: Terminal::default(),
            reactions: Reactions::default(),
            custom: BTreeMap::new(),
            durations: BTreeMap::new(),
            sounds: BTreeMap::new(),
        }
    }
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            gap: 40.0,
            max_speed: 1400.0,
            acceleration: 5000.0,
            nudge: 24.0,
        }
    }
}

impl Default for Facing {
    fn default() -> Self {
        Self {
            turn_rate: 12.0,
            head_tilt: 30.0,
            body_tilt: 10.0,
        }
    }
}

impl Default for Movement {
    fn default() -> Self {
        Self {
            walk_speed: 6.0,
            run_speed: 185.0,
        }
    }
}

impl Default for Idle {
    fn default() -> Self {
        Self {
            sit_after: 1.6,
            lie_after: 4.0,
            sleep_after: 6.5,
        }
    }
}

impl Default for Shrink {
    fn default() -> Self {
        Self {
            size: 0.7,
            seconds: 0.4,
        }
    }
}

impl Default for Click {
    fn default() -> Self {
        Self {
            lunge: true,
            reach_seconds: 0.16,
            hold_seconds: 0.08,
            return_seconds: 0.2,
            drag_distance: 24.0,
        }
    }
}

impl Default for Scroll {
    fn default() -> Self {
        Self {
            ball: true,
            turns_per_second: 1.4,
            max_turns_per_second: 4.0,
        }
    }
}

impl Default for Shake {
    fn default() -> Self {
        Self {
            min_step: 6.0,
            reversals: 3,
            window_seconds: 1.2,
            fast_speed: 1500.0,
            decide_seconds: 0.3,
            cooldown_seconds: 1.2,
        }
    }
}

impl Default for Terminal {
    fn default() -> Self {
        // Not found (it has its own reaction), Ctrl+C, broken pipe, Ctrl+Z.
        Self {
            ignore_exit_codes: vec![127, 130, 141, 148],
        }
    }
}

impl Default for Reactions {
    fn default() -> Self {
        let name = |state: State| state.as_str().to_owned();
        Self {
            left_click: name(State::PawLeft),
            right_click: name(State::PawRight),
            middle_click: name(State::PawBoth),
            drag: name(State::Drag),
            scroll_up: name(State::ScrollUp),
            scroll_down: name(State::ScrollDown),
            slow_shake: name(State::PurrTurn),
            fast_shake: name(State::SpinFall),
            typing: name(State::Typing),
            volume: name(State::Volume),
            command_not_found: name(State::Hiss),
            command_failed: name(State::Confuse),
        }
    }
}

impl Reactions {
    fn entries(&self) -> [(&'static str, &str); 12] {
        [
            ("left_click", &self.left_click),
            ("right_click", &self.right_click),
            ("middle_click", &self.middle_click),
            ("drag", &self.drag),
            ("scroll_up", &self.scroll_up),
            ("scroll_down", &self.scroll_down),
            ("slow_shake", &self.slow_shake),
            ("fast_shake", &self.fast_shake),
            ("typing", &self.typing),
            ("volume", &self.volume),
            ("command_not_found", &self.command_not_found),
            ("command_failed", &self.command_failed),
        ]
    }
}

fn default_duration(state: State) -> Option<f32> {
    Some(match state {
        State::PawLeft => 0.45,
        State::PawRight => 0.42,
        State::PawBoth => 0.52,
        State::SpinFall => 3.2,
        State::PurrTurn => 2.4,
        State::Stretch => 2.2,
        State::Meow => 1.1,
        State::ScrollUp | State::ScrollDown => 0.83,
        State::Volume => 1.0,
        State::Load => 2.4,
        State::Wake => 1.6,
        State::LieDown => 2.0,
        State::Hiss => 1.6,
        State::Confuse => 1.2,
        State::Roll => 1.0,
        // Time without keys before typing ends.
        State::Typing => 1.2,
        _ => return None,
    })
}

fn default_sound(state: State) -> Option<SoundCue> {
    Some(match state {
        State::PawLeft | State::PawRight | State::PawBoth => SoundCue::Thump,
        State::SpinFall => SoundCue::MeowSoft,
        State::PurrTurn => SoundCue::Purr,
        State::Meow | State::Volume => SoundCue::Meow,
        State::Hiss => SoundCue::Hiss,
        State::Confuse => SoundCue::Chirp,
        State::Wake => SoundCue::Wake,
        _ => return None,
    })
}

impl Settings {
    /// The animation for a mapped name; `None` for `none`.
    pub(crate) fn state(name: &str) -> Option<State> {
        State::from_name(name)
    }

    /// How long a one-shot animation lasts; `None` for those that last while their cause does.
    pub fn duration(&self, state: State) -> Option<f32> {
        default_duration(state).map(|default| {
            self.durations
                .get(state.as_str())
                .copied()
                .unwrap_or(default)
        })
    }

    pub fn effects_enabled(&self, state: State) -> bool {
        self.effects.get(state.as_str()).copied().unwrap_or(true)
    }

    pub fn sound_for(&self, state: State) -> Option<SoundCue> {
        match self.sounds.get(state.as_str()) {
            Some(name) => SoundCue::from_name(name),
            None => default_sound(state),
        }
    }

    /// Reject values that cannot work, naming the offending key.
    pub fn validate(&self) -> Result<(), String> {
        let positive = [
            ("follow.max_speed", self.follow.max_speed),
            ("follow.acceleration", self.follow.acceleration),
            ("facing.turn_rate", self.facing.turn_rate),
            ("movement.walk_speed", self.movement.walk_speed),
            ("movement.run_speed", self.movement.run_speed),
            ("idle.sit_after", self.idle.sit_after),
            ("shrink.seconds", self.shrink.seconds),
            ("click.reach_seconds", self.click.reach_seconds),
            ("click.return_seconds", self.click.return_seconds),
            ("click.drag_distance", self.click.drag_distance),
            ("scroll.turns_per_second", self.scroll.turns_per_second),
            ("shake.window_seconds", self.shake.window_seconds),
            ("shake.fast_speed", self.shake.fast_speed),
        ];
        for (key, value) in positive {
            if !(value.is_finite() && value > 0.0) {
                return Err(format!("{key} must be greater than 0, got {value}"));
            }
        }
        let not_negative = [
            ("follow.gap", self.follow.gap),
            ("follow.nudge", self.follow.nudge),
            ("facing.head_tilt", self.facing.head_tilt),
            ("facing.body_tilt", self.facing.body_tilt),
            ("click.hold_seconds", self.click.hold_seconds),
            ("shake.min_step", self.shake.min_step),
            ("shake.decide_seconds", self.shake.decide_seconds),
            ("shake.cooldown_seconds", self.shake.cooldown_seconds),
        ];
        for (key, value) in not_negative {
            if !(value.is_finite() && value >= 0.0) {
                return Err(format!("{key} must be 0 or more, got {value}"));
            }
        }
        if !(0.5..=3.0).contains(&self.scale) {
            return Err(format!("scale must be 0.5 to 3.0, got {}", self.scale));
        }
        if !(0.0..=1.0).contains(&self.sound_volume) {
            return Err(format!(
                "sound_volume must be 0 to 1, got {}",
                self.sound_volume
            ));
        }
        if let Some(name) = self
            .effects
            .keys()
            .find(|name| State::from_name(name).is_none())
        {
            return Err(format!("effects.{name}: unknown animation"));
        }
        if !(self.shrink.size > 0.0 && self.shrink.size <= 1.0) {
            return Err(format!(
                "shrink.size must be above 0 and at most 1, got {}",
                self.shrink.size
            ));
        }
        let max = self.scroll.max_turns_per_second;
        if !(max.is_finite() && max >= self.scroll.turns_per_second) {
            return Err(format!(
                "scroll.max_turns_per_second must be at least scroll.turns_per_second, got {max}"
            ));
        }
        if self.shake.reversals < 2 {
            return Err("shake.reversals must be 2 or more".into());
        }
        let idle = self.idle;
        if !(idle.sit_after < idle.lie_after
            && idle.lie_after < idle.sleep_after
            && idle.sleep_after.is_finite())
        {
            return Err("idle needs sit_after < lie_after < sleep_after".into());
        }

        let animation = |key: String, name: &str| {
            if name == NONE || State::from_name(name).is_some() {
                Ok(())
            } else {
                Err(format!("{key}: unknown animation '{name}'"))
            }
        };
        for (key, name) in self.reactions.entries() {
            animation(format!("reactions.{key}"), name)?;
        }
        for (key, name) in &self.custom {
            animation(format!("custom.{key}"), name)?;
        }
        for (name, &seconds) in &self.durations {
            if State::from_name(name).and_then(default_duration).is_none() {
                return Err(format!(
                    "durations.{name}: not an animation with a set length"
                ));
            }
            if !(seconds.is_finite() && seconds > 0.0) {
                return Err(format!("durations.{name} must be greater than 0"));
            }
        }
        for (name, sound) in &self.sounds {
            if State::from_name(name).is_none() {
                return Err(format!("sounds.{name}: unknown animation"));
            }
            if sound != NONE && SoundCue::from_name(sound).is_none() {
                return Err(format!("sounds.{name}: unknown sound '{sound}'"));
            }
        }
        Ok(())
    }
}
