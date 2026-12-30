//! Cat personality and chase logic. No OS calls.

use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default)]
pub struct Buttons {
    pub left: bool,
    pub right: bool,
    pub middle: bool,
    pub left_pressed: bool,
    pub right_pressed: bool,
    pub middle_pressed: bool,
}

#[derive(Clone, Debug)]
pub enum ExternalEvent {
    React(String),
    Pause,
    Resume,
    TogglePause,
    Sound(bool),
    Scale(f32),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundCue {
    Meow,
    MeowSoft,
    Purr,
    Hiss,
    Chirp,
    Thump,
    Wake,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Walk,
    Run,
    Sit,
    LieDown,
    Sleep,
    Wake,
    PawLeft,
    PawRight,
    PawBoth,
    SpinFall,
    PurrTurn,
    Stretch,
    Meow,
    Roll,
    Hiss,
    Confuse,
    ScrollUp,
    ScrollDown,
    Volume,
    Load,
    Drag,
    Typing,
}

/// Where a resting cat sits relative to a visible pointer, in canvas pixels at scale 1.
pub const FOLLOW_OFFSET: (f32, f32) = (18.0, 22.0);
const SCROLL_TICK: f32 = 0.83;
/// Typing ends this long after the last `typing` event.
const TYPING_IDLE_TIME: f32 = 1.2;
const VOLUME_TIME: f32 = 1.0;
const LOAD_TIME: f32 = 2.4;
const DRAG_DISTANCE: f32 = 24.0;

impl State {
    pub const ALL: [State; 23] = [
        State::Idle,
        State::Walk,
        State::Run,
        State::Sit,
        State::LieDown,
        State::Sleep,
        State::Wake,
        State::PawLeft,
        State::PawRight,
        State::PawBoth,
        State::SpinFall,
        State::PurrTurn,
        State::Stretch,
        State::Meow,
        State::Roll,
        State::Hiss,
        State::Confuse,
        State::ScrollUp,
        State::ScrollDown,
        State::Volume,
        State::Load,
        State::Drag,
        State::Typing,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Walk => "walk",
            State::Run => "run",
            State::Sit => "sit",
            State::LieDown => "lie_down",
            State::Sleep => "sleep",
            State::Wake => "wake",
            State::PawLeft => "paw_left",
            State::PawRight => "paw_right",
            State::PawBoth => "paw_both",
            State::SpinFall => "spin_fall",
            State::PurrTurn => "purr_turn",
            State::Stretch => "stretch",
            State::Meow => "meow",
            State::Roll => "roll",
            State::Hiss => "hiss",
            State::Confuse => "confuse",
            State::ScrollUp => "scroll_up",
            State::ScrollDown => "scroll_down",
            State::Volume => "volume",
            State::Load => "load",
            State::Drag => "drag",
            State::Typing => "typing",
        }
    }

    /// Whether the cat is drawn smaller: resting, typing or answering a right click.
    pub fn shrinks(self) -> bool {
        matches!(
            self,
            State::Idle
                | State::Sit
                | State::LieDown
                | State::Sleep
                | State::Typing
                | State::PawRight
        )
    }

    fn busy(self) -> bool {
        matches!(
            self,
            State::Wake
                | State::PawLeft
                | State::PawRight
                | State::PawBoth
                | State::SpinFall
                | State::PurrTurn
                | State::Stretch
                | State::Meow
                | State::Hiss
                | State::Confuse
                | State::LieDown
                | State::ScrollUp
                | State::ScrollDown
                | State::Volume
                | State::Load
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub facing: f32,
    pub movement: f32,
    pub state_time: f32,
    pub bob: f32,
    pub gait: f32,
    pub sit: f32,
    pub lie: f32,
    pub sleep: f32,
    pub eye_open: f32,
    pub mouth: f32,
    pub paw_l: f32,
    pub paw_r: f32,
    pub roll: f32,
    pub spin: f32,
    pub stretch: f32,
    pub ear_flat: f32,
    pub tail: f32,
    pub zzz: f32,
    pub dizzy: f32,
    pub look_x: f32,
    pub look_y: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            facing: 0.0,
            movement: 0.0,
            state_time: 0.0,
            bob: 0.0,
            gait: 0.0,
            sit: 0.0,
            lie: 0.0,
            sleep: 0.0,
            eye_open: 1.0,
            mouth: 0.0,
            paw_l: 0.0,
            paw_r: 0.0,
            roll: 0.0,
            spin: 0.0,
            stretch: 0.0,
            ear_flat: 0.0,
            tail: 0.0,
            zzz: 0.0,
            dizzy: 0.0,
            look_x: 0.0,
            look_y: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub pose: Pose,
    pub state: State,
    pub sound: Option<SoundCue>,
    pub paused: bool,
}

#[derive(Clone, Debug)]
pub struct Input {
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub buttons: Buttons,
    pub scroll: f32,
    pub dt: f32,
    pub time: f32,
    pub replace_cursor: bool,
    pub events: Vec<ExternalEvent>,
}

pub struct CatBrain {
    pub scale: f32,
    pub sound_on: bool,
    paused: bool,
    quit: bool,
    state: State,
    state_t: f32,
    still_t: f32,
    x: f32,
    y: f32,
    facing: f32,
    last_px: f32,
    last_py: f32,
    velocity_x: f32,
    velocity_y: f32,
    have_pointer: bool,
    prev_buttons: Buttons,
    gait: f32,
    blink_t: f32,
    next_blink: f32,
    roll_v: f32,
    samples: Vec<(f32, f32, f32)>,
    last_shake: f32,
    last_react: f32,
    press_x: f32,
    press_y: f32,
    scroll_accum: f32,
    last_typed: f32,
}

impl CatBrain {
    pub fn new(scale: f32) -> Self {
        Self {
            scale: scale.clamp(0.5, 3.0),
            sound_on: true,
            paused: false,
            quit: false,
            state: State::Idle,
            state_t: 0.0,
            still_t: 0.0,
            x: 0.0,
            y: 0.0,
            facing: 0.0,
            last_px: 0.0,
            last_py: 0.0,
            velocity_x: 0.0,
            velocity_y: 0.0,
            have_pointer: false,
            prev_buttons: Buttons::default(),
            gait: 0.0,
            blink_t: 0.0,
            next_blink: 2.4,
            roll_v: 0.0,
            samples: Vec::new(),
            last_shake: -10.0,
            last_react: -10.0,
            press_x: 0.0,
            press_y: 0.0,
            scroll_accum: 0.0,
            last_typed: -10.0,
        }
    }

    pub fn wants_quit(&self) -> bool {
        self.quit
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn tick(&mut self, input: &Input) -> Frame {
        let mut sound = None;
        for ev in &input.events {
            if let Some(cue) = self.apply_event(ev, input.time) {
                sound = Some(cue);
            }
        }
        let commanded_sleep = self.state == State::Sleep
            && self.state_t == 0.0
            && input
                .events
                .iter()
                .any(|event| matches!(event, ExternalEvent::React(name) if name == "sleep"));

        let dt = input.dt.clamp(0.0, 0.05);
        if !self.have_pointer {
            self.x = input.pointer_x;
            self.y = input.pointer_y;
            self.last_px = input.pointer_x;
            self.last_py = input.pointer_y;
            self.have_pointer = true;
        }

        let dx = input.pointer_x - self.last_px;
        let dy = input.pointer_y - self.last_py;
        let step = (dx * dx + dy * dy).sqrt();
        let raw_vx = if dt > 0.0 { dx / dt } else { 0.0 };
        let raw_vy = if dt > 0.0 { dy / dt } else { 0.0 };
        let velocity_blend = 1.0 - (-12.0 * dt).exp();
        self.velocity_x += (raw_vx - self.velocity_x) * velocity_blend;
        self.velocity_y += (raw_vy - self.velocity_y) * velocity_blend;
        let speed = self.velocity_x.hypot(self.velocity_y);
        self.last_px = input.pointer_x;
        self.last_py = input.pointer_y;

        self.samples
            .push((input.time, input.pointer_x, input.pointer_y));
        self.samples.retain(|s| input.time - s.0 < 1.2);

        if !self.paused {
            if commanded_sleep {
                self.prev_buttons = input.buttons;
                self.velocity_x = 0.0;
                self.velocity_y = 0.0;
            } else if let Some(cue) = self.react_pointer(input, step, speed, dt) {
                sound = Some(cue);
            }
        }

        let target = self.follow_target(input);
        let follow = if self.state == State::Sleep { 0.0 } else { 1.0 };
        let chase = match self.state {
            State::Run => 14.0,
            State::Walk => 8.0,
            State::SpinFall | State::PurrTurn | State::Roll => 4.0,
            _ => 6.0,
        };
        if follow > 0.0 {
            let k = 1.0 - (-chase * dt).exp();
            self.x += (target.0 - self.x) * k;
            self.y += (target.1 - self.y) * k;
        }

        self.state_t += dt;
        self.blink_t += dt;
        if self.blink_t > self.next_blink {
            self.blink_t = 0.0;
            self.next_blink = 2.2 + (input.time * 1.7).sin().abs() * 2.0;
        }

        self.advance_state(input.time, dt, speed);
        let pose = self.pose(input, speed);
        Frame {
            x: self.x,
            y: self.y,
            pose,
            state: self.state,
            sound: if self.sound_on { sound } else { None },
            paused: self.paused,
        }
    }

    fn apply_event(&mut self, ev: &ExternalEvent, time: f32) -> Option<SoundCue> {
        match ev {
            ExternalEvent::Pause => self.paused = true,
            ExternalEvent::Resume => self.paused = false,
            ExternalEvent::TogglePause => self.paused = !self.paused,
            ExternalEvent::Sound(on) => self.sound_on = *on,
            ExternalEvent::Scale(s) => self.scale = s.clamp(0.5, 3.0),
            ExternalEvent::Quit => self.quit = true,
            // Handled apart from other reactions: it repeats while keys are
            // pressed, so it must not unpause or use up their cooldown.
            ExternalEvent::React(name) if name == "typing" => self.typed(time),
            ExternalEvent::React(name) => {
                if time - self.last_react < 0.25 {
                    return None;
                }
                self.last_react = time;
                self.paused = false;
                match name.as_str() {
                    "command-not-found" | "cnf" | "hiss" => {
                        self.restart(State::Hiss);
                        return Some(SoundCue::Hiss);
                    }
                    "nonzero-exit" | "fail" | "confuse" => {
                        self.restart(State::Confuse);
                        return Some(SoundCue::Chirp);
                    }
                    "meow" => {
                        self.restart(State::Meow);
                        return Some(SoundCue::Meow);
                    }
                    "volume" => {
                        self.restart(State::Volume);
                        return Some(SoundCue::Meow);
                    }
                    "load" => self.restart(State::Load),
                    "shake" | "hard" => {
                        self.restart(State::SpinFall);
                        return Some(SoundCue::MeowSoft);
                    }
                    "purr" | "gentle" => {
                        self.restart(State::PurrTurn);
                        return Some(SoundCue::Purr);
                    }
                    "stretch" => self.restart(State::Stretch),
                    "sleep" => self.restart(State::Sleep),
                    "wake" => {
                        self.restart(State::Wake);
                        return Some(SoundCue::Wake);
                    }
                    "roll" => {
                        self.roll_v = 8.0;
                        self.restart(State::Roll);
                    }
                    "paw-left" | "left" => {
                        self.restart(State::PawLeft);
                        return Some(SoundCue::Thump);
                    }
                    "paw-right" | "right" => {
                        self.restart(State::PawRight);
                        return Some(SoundCue::Thump);
                    }
                    "paw-both" | "middle" | "flap" => {
                        self.restart(State::PawBoth);
                        return Some(SoundCue::Thump);
                    }
                    _ => {
                        self.restart(State::Meow);
                        return Some(SoundCue::Meow);
                    }
                }
            }
        }
        None
    }

    fn typed(&mut self, time: f32) {
        if self.paused {
            return;
        }
        self.still_t = 0.0;
        // Lying down counts as busy, but typing should still rouse the cat.
        let occupied = self.state != State::LieDown
            && (self.state.busy() || matches!(self.state, State::Roll | State::Drag));
        if !occupied {
            self.last_typed = time;
            self.enter(State::Typing);
        }
    }

    fn react_pointer(&mut self, input: &Input, step: f32, speed: f32, dt: f32) -> Option<SoundCue> {
        let mut sound = None;
        let sleeping = matches!(self.state, State::Sleep | State::LieDown | State::Sit);
        if step > 0.05 {
            self.still_t = 0.0;
            if matches!(self.state, State::Sleep | State::LieDown) {
                if step > 26.0 || speed > 400.0 {
                    self.enter(State::Run);
                } else {
                    self.enter(State::Wake);
                    sound = Some(SoundCue::Wake);
                }
            } else if self.state == State::Sit && step > 4.0 {
                self.enter(State::Idle);
            }
        } else {
            self.still_t += dt;
        }

        let left_pressed =
            input.buttons.left_pressed || (input.buttons.left && !self.prev_buttons.left);
        let right_pressed =
            input.buttons.right_pressed || (input.buttons.right && !self.prev_buttons.right);
        let middle_pressed =
            input.buttons.middle_pressed || (input.buttons.middle && !self.prev_buttons.middle);
        let clicked = left_pressed || right_pressed || middle_pressed;
        if left_pressed {
            self.press_x = input.pointer_x;
            self.press_y = input.pointer_y;
            self.restart(State::PawLeft);
            sound = Some(SoundCue::Thump);
        } else if right_pressed {
            self.restart(State::PawRight);
            sound = Some(SoundCue::Thump);
        } else if middle_pressed {
            self.restart(State::PawBoth);
            sound = Some(SoundCue::Thump);
        }
        if input.buttons.left {
            let moved = (input.pointer_x - self.press_x).hypot(input.pointer_y - self.press_y);
            if moved > DRAG_DISTANCE && self.state != State::Drag {
                self.enter(State::Drag);
            }
        } else if self.prev_buttons.left && self.state == State::Drag {
            self.enter(State::Idle);
        }
        self.prev_buttons = input.buttons;

        if (self.scroll_accum > 0.0 && input.scroll < 0.0)
            || (self.scroll_accum < 0.0 && input.scroll > 0.0)
        {
            self.scroll_accum = 0.0;
        }
        self.scroll_accum += input.scroll;
        let scroll_state = if self.scroll_accum >= 1.0 {
            Some(State::ScrollUp)
        } else if self.scroll_accum <= -1.0 {
            Some(State::ScrollDown)
        } else {
            None
        };
        if let Some(state) = scroll_state {
            if !clicked {
                self.scroll_accum -= if state == State::ScrollUp { 1.0 } else { -1.0 };
                self.restart(state);
            }
        }

        if !clicked && scroll_state.is_none() && !self.state.busy() {
            if let Some(kind) = self.detect_shake() {
                if input.time - self.last_shake > 1.2 {
                    self.last_shake = input.time;
                    match kind {
                        Shake::Hard => {
                            self.restart(State::SpinFall);
                            sound = Some(SoundCue::MeowSoft);
                        }
                        Shake::Gentle => {
                            self.restart(State::PurrTurn);
                            sound = Some(SoundCue::Purr);
                        }
                    }
                }
            }
        }

        if !self.state.busy() && self.state != State::Roll && self.state != State::Drag && !sleeping
        {
            if speed > 185.0 {
                self.enter_keep(State::Run);
            } else if speed > 6.0 {
                self.enter_keep(State::Walk);
            } else if self.still_t > 0.35 && matches!(self.state, State::Walk | State::Run) {
                self.enter(State::Idle);
            }
        }

        if !self.state.busy()
            && matches!(
                self.state,
                State::Idle | State::Walk | State::Run | State::Sit
            )
        {
            if self.still_t > 6.5 {
                if self.state != State::Sleep {
                    self.enter(State::Sleep);
                }
            } else if self.still_t > 4.0 {
                if !matches!(self.state, State::LieDown | State::Sleep) {
                    self.enter(State::LieDown);
                }
            } else if self.still_t > 1.6 && self.state != State::Sit {
                self.enter(State::Sit);
            }
        }

        sound
    }

    fn detect_shake(&self) -> Option<Shake> {
        if self.samples.len() < 6 {
            return None;
        }
        let mut reversals = 0;
        let mut hard = 0;
        // Option, because 0.0 is a real direction (straight down).
        let mut prev_dir: Option<f32> = None;
        for w in self.samples.windows(2) {
            let dx = w[1].1 - w[0].1;
            let dy = w[1].2 - w[0].2;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 6.0 {
                continue;
            }
            let dir = dx.atan2(dy);
            if let Some(prev) = prev_dir {
                let mut d = dir - prev;
                while d > TAU / 2.0 {
                    d -= TAU;
                }
                while d < -TAU / 2.0 {
                    d += TAU;
                }
                if d.abs() > 2.2 {
                    reversals += 1;
                    let dt = (w[1].0 - w[0].0).max(0.001);
                    if dist / dt > 900.0 && dist > 40.0 {
                        hard += 1;
                    }
                }
            }
            prev_dir = Some(dir);
        }
        // `samples` only holds the last 1.2 s, which bounds the shake window.
        if hard >= 3 {
            Some(Shake::Hard)
        } else if reversals >= 3 {
            Some(Shake::Gentle)
        } else {
            None
        }
    }

    fn follow_target(&self, input: &Input) -> (f32, f32) {
        if input.replace_cursor {
            (input.pointer_x, input.pointer_y)
        } else {
            let ox = FOLLOW_OFFSET.0 * self.scale;
            let oy = FOLLOW_OFFSET.1 * self.scale;
            (input.pointer_x + ox, input.pointer_y + oy)
        }
    }

    fn enter(&mut self, state: State) {
        if self.state != state {
            self.state = state;
            self.state_t = 0.0;
        }
    }

    fn restart(&mut self, state: State) {
        self.state = state;
        self.state_t = 0.0;
    }

    fn enter_keep(&mut self, state: State) {
        if self.state != state {
            self.state = state;
        }
    }

    fn advance_state(&mut self, time: f32, dt: f32, speed: f32) {
        let done = match self.state {
            State::PawLeft | State::PawRight => self.state_t > 0.42,
            State::PawBoth => self.state_t > 0.52,
            State::SpinFall => self.state_t > 3.2,
            State::PurrTurn => self.state_t > 2.4,
            State::Stretch => self.state_t > 2.2,
            State::Meow => self.state_t > 1.1,
            State::ScrollUp | State::ScrollDown => self.state_t > SCROLL_TICK,
            State::Volume => self.state_t > VOLUME_TIME,
            State::Load => self.state_t > LOAD_TIME,
            State::Wake => self.state_t > 1.6,
            State::LieDown => self.state_t > 2.0,
            State::Hiss => self.state_t > 1.6,
            State::Confuse => self.state_t > 1.2,
            State::Roll => self.state_t >= 1.0,
            State::Typing => time - self.last_typed >= TYPING_IDLE_TIME,
            _ => false,
        };
        if self.state == State::LieDown && done {
            self.enter(State::Sleep);
            return;
        }
        if done {
            self.enter(State::Idle);
        }
        match self.state {
            State::Walk | State::Run => {
                self.gait += dt * (speed * std::f32::consts::TAU / 48.0).clamp(0.0, 14.0)
            }
            _ => self.gait += dt * 1.5,
        }
        if speed > 8.0 {
            // facing updated in pose()
        }
    }

    fn pose(&mut self, input: &Input, speed: f32) -> Pose {
        let mut p = Pose::default();
        let look_dx = input.pointer_x - self.x;
        let look_dy = input.pointer_y - self.y;
        if speed > 6.0 {
            let want = self.velocity_y.atan2(self.velocity_x);
            self.facing = lerp_angle(
                self.facing,
                want,
                1.0 - (-10.0 * input.dt.clamp(0.0, 0.05)).exp(),
            );
        }
        p.facing = self.facing;
        p.movement = (speed / 185.0).clamp(0.0, 1.0);
        p.state_time = self.state_t;
        p.look_x = (look_dx / 80.0).clamp(-1.0, 1.0);
        p.look_y = (look_dy / 80.0).clamp(-1.0, 1.0);
        p.gait = self.gait;
        p.tail = (input.time * 3.0).sin();
        p.bob = match self.state {
            State::Walk => (self.gait * 2.0).sin() * 1.6,
            State::Run => (self.gait * 2.0).sin() * 2.4,
            State::Idle => (input.time * 2.2).sin() * 0.6,
            _ => 0.0,
        };
        p.eye_open = if self.blink_t < 0.12 && !matches!(self.state, State::Sleep) {
            0.08
        } else {
            1.0
        };

        match self.state {
            State::Sit => {
                p.sit = 1.0;
                p.tail = (input.time * 1.6).sin();
            }
            State::LieDown => {
                let u = (self.state_t / 2.0).clamp(0.0, 1.0);
                p.sit = 1.0 - u;
                p.lie = u;
            }
            State::Sleep => {
                p.lie = 1.0;
                p.sleep = 1.0;
                p.eye_open = 0.0;
                p.zzz = 0.5 + 0.5 * (input.time * 1.4).sin();
                p.bob = (input.time * 1.3).sin() * 0.8;
            }
            State::Wake => {
                let u = (self.state_t / 1.6).clamp(0.0, 1.0);
                p.lie = 1.0 - u;
                p.stretch = (u * std::f32::consts::PI).sin();
                p.eye_open = u;
            }
            State::PawLeft => p.paw_l = paw_curve(self.state_t / 0.42),
            State::PawRight => p.paw_r = paw_curve(self.state_t / 0.42),
            State::PawBoth => {
                let v = paw_curve(self.state_t / 0.52);
                p.paw_l = v;
                p.paw_r = v;
            }
            State::SpinFall => {
                let u = (self.state_t / 3.2).clamp(0.0, 1.0);
                p.spin = u * TAU * 2.0;
                p.dizzy = 1.0;
                p.eye_open = 0.4;
                if u > 0.55 {
                    p.lie = ((u - 0.55) / 0.45).min(1.0);
                }
            }
            State::PurrTurn => {
                let u = (self.state_t / 2.4).clamp(0.0, 1.0);
                p.spin = u * TAU;
                p.mouth = 0.15;
            }
            State::Stretch => {
                p.stretch = (self.state_t / 2.2 * std::f32::consts::PI).sin().abs();
            }
            State::Meow | State::Volume => {
                p.mouth = (self.state_t * 14.0).sin().abs();
                p.sit = 0.35;
            }
            State::Typing => {
                let tap = (self.state_t * TAU * 3.0).sin();
                p.paw_l = tap.max(0.0);
                p.paw_r = (-tap).max(0.0);
                p.sit = 0.5;
            }
            State::Load => {
                p.sit = 0.25;
                p.bob = (self.state_t * 7.0).sin() * 1.2;
                p.facing += (self.state_t * 5.0).sin() * 0.12;
            }
            State::Roll => p.roll = self.state_t * self.roll_v.signum() * TAU,
            State::ScrollUp => p.roll = self.state_t * TAU,
            State::ScrollDown => p.roll = -self.state_t * TAU,
            State::Hiss => {
                p.ear_flat = 1.0;
                p.mouth = 0.7;
                p.sit = 0.2;
                p.look_x = 0.0;
            }
            State::Confuse => {
                p.facing += (self.state_t * 10.0).sin() * 0.25;
                p.mouth = 0.2;
            }
            _ => {}
        }
        p
    }
}

enum Shake {
    Gentle,
    Hard,
}

fn paw_curve(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    if u < 0.45 {
        u / 0.45
    } else {
        1.0 - (u - 0.45) / 0.55
    }
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut d = b - a;
    while d > TAU / 2.0 {
        d -= TAU;
    }
    while d < -TAU / 2.0 {
        d += TAU;
    }
    a + d * t
}

/// Quantize a facing angle to 8 compass directions. 0 is east.
pub fn dir8(facing: f32) -> u8 {
    let mut a = facing;
    while a < 0.0 {
        a += TAU;
    }
    while a >= TAU {
        a -= TAU;
    }
    ((a + TAU / 16.0) / (TAU / 8.0)).floor() as u8 % 8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(t: f32, x: f32, y: f32) -> Input {
        Input {
            pointer_x: x,
            pointer_y: y,
            buttons: Buttons::default(),
            scroll: 0.0,
            dt: 1.0 / 60.0,
            time: t,
            replace_cursor: false,
            events: vec![],
        }
    }

    fn hold(brain: &mut CatBrain, seconds: f32, x: f32, y: f32) -> Frame {
        let mut t = 0.0;
        let mut frame = brain.tick(&input(0.0, x, y));
        while t < seconds {
            t += 1.0 / 60.0;
            frame = brain.tick(&input(t, x, y));
        }
        frame
    }

    #[test]
    fn inactivity_goes_sit_lie_sleep() {
        let mut brain = CatBrain::new(1.0);
        let sit = hold(&mut brain, 1.8, 100.0, 100.0);
        assert_eq!(sit.state, State::Sit);
        let lie = hold(&mut brain, 2.5, 100.0, 100.0);
        assert!(matches!(lie.state, State::LieDown | State::Sleep));
        let sleep = hold(&mut brain, 3.0, 100.0, 100.0);
        assert_eq!(sleep.state, State::Sleep);
    }

    #[test]
    fn walk_and_run_follow_speed() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 0.0, 0.0));
        let walk = brain.tick(&Input {
            pointer_x: 2.0,
            pointer_y: 0.0,
            dt: 1.0 / 60.0,
            time: 0.016,
            ..input(0.016, 2.0, 0.0)
        });
        // 2 px / 16 ms ≈ 120 px/s → walk
        assert_eq!(walk.state, State::Walk);
        let run = brain.tick(&Input {
            pointer_x: 20.0,
            pointer_y: 0.0,
            dt: 1.0 / 60.0,
            time: 0.032,
            ..input(0.032, 20.0, 0.0)
        });
        assert_eq!(run.state, State::Run);
    }

    #[test]
    fn slow_movement_enter_walk_and_exposes_smoothed_movement() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 0.0, 0.0));
        let mut slow = brain.tick(&input(1.0 / 60.0, 0.12, 0.0));
        for i in 2..=30 {
            let time = i as f32 / 60.0;
            slow = brain.tick(&input(time, time * 7.2, 0.0));
        }
        assert_eq!(slow.state, State::Walk);
        assert!(slow.pose.movement > 0.0);
        assert!(slow.pose.movement < 0.1);
    }

    #[test]
    fn facing_tracks_smoothed_cursor_direction() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 0.0, 0.0));
        let mut frame = brain.tick(&input(1.0 / 60.0, 4.0, 0.0));
        for i in 2..=30 {
            frame = brain.tick(&input(i as f32 / 60.0, i as f32 * 4.0, 0.0));
        }
        assert!(
            frame.pose.facing.abs() < 0.1,
            "east heading: {}",
            frame.pose.facing
        );

        for i in 31..=60 {
            frame = brain.tick(&input(i as f32 / 60.0, 120.0, (i - 30) as f32 * 4.0));
        }
        assert!(
            (frame.pose.facing - std::f32::consts::FRAC_PI_2).abs() < 0.2,
            "south heading: {}",
            frame.pose.facing
        );
    }

    #[test]
    fn walk_gait_rate_increases_with_cursor_speed() {
        fn gait_after(speed: f32) -> f32 {
            let mut brain = CatBrain::new(1.0);
            brain.tick(&input(0.0, 0.0, 0.0));
            let mut frame = brain.tick(&input(1.0 / 60.0, speed / 60.0, 0.0));
            for i in 2..=60 {
                let time = i as f32 / 60.0;
                frame = brain.tick(&input(time, time * speed, 0.0));
            }
            assert!(matches!(frame.state, State::Walk | State::Run));
            frame.pose.gait
        }
        assert!(gait_after(90.0) > gait_after(12.0) + 2.0);
    }

    #[test]
    fn left_click_swats() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 10.0, 10.0));
        let mut inp = input(0.016, 10.0, 10.0);
        inp.buttons.left = true;
        let frame = brain.tick(&inp);
        assert_eq!(frame.state, State::PawLeft);
    }

    #[test]
    fn latched_short_click_is_seen_and_repeated_click_restarts_the_swipe() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 10.0, 10.0));

        let mut tap = input(0.016, 10.0, 10.0);
        tap.buttons.left_pressed = true;
        let first = brain.tick(&tap);
        assert_eq!(first.state, State::PawLeft);
        assert_eq!(first.sound, Some(SoundCue::Thump));

        let mut in_progress = first;
        for i in 2..=12 {
            in_progress = brain.tick(&input(i as f32 / 60.0, 10.0, 10.0));
        }
        assert!(in_progress.pose.state_time > 0.1);

        let mut second_tap = input(13.0 / 60.0, 10.0, 10.0);
        second_tap.buttons.left_pressed = true;
        let restarted = brain.tick(&second_tap);
        assert_eq!(restarted.state, State::PawLeft);
        assert!(restarted.pose.state_time < 0.05);
        assert_eq!(restarted.sound, Some(SoundCue::Thump));
    }

    #[test]
    fn command_not_found_hisses() {
        let mut brain = CatBrain::new(1.0);
        let mut inp = input(0.0, 10.0, 10.0);
        inp.events
            .push(ExternalEvent::React("command-not-found".into()));
        let frame = brain.tick(&inp);
        assert_eq!(frame.state, State::Hiss);
        assert_eq!(frame.sound, Some(SoundCue::Hiss));
    }

    #[test]
    fn dir8_covers_compass() {
        for dir in 0..8u8 {
            let angle = f32::from(dir) * TAU / 8.0;
            assert_eq!(dir8(angle), dir);
            assert_eq!(dir8(angle - TAU), dir);
        }
    }

    #[test]
    fn moving_wakes_a_sleeping_cat() {
        let mut brain = CatBrain::new(1.0);
        assert_eq!(hold(&mut brain, 7.5, 100.0, 100.0).state, State::Sleep);
        assert_eq!(brain.tick(&input(7.52, 103.0, 100.0)).state, State::Wake);

        let mut brain = CatBrain::new(1.0);
        hold(&mut brain, 7.5, 100.0, 100.0);
        assert_eq!(brain.tick(&input(7.52, 200.0, 100.0)).state, State::Run);
    }

    #[test]
    fn click_wakes_the_sleeping_cat_with_a_paw_reaction() {
        let mut brain = CatBrain::new(1.0);
        assert_eq!(hold(&mut brain, 7.5, 100.0, 100.0).state, State::Sleep);

        let mut click = input(7.52, 100.0, 100.0);
        click.buttons.left_pressed = true;
        let frame = brain.tick(&click);
        assert_eq!(frame.state, State::PawLeft);
        assert_eq!(frame.sound, Some(SoundCue::Thump));
    }

    #[test]
    fn click_takes_priority_over_a_simultaneous_shake() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 500.0, 500.0));
        for i in 1..=4 {
            let x = if i % 2 == 1 { 620.0 } else { 500.0 };
            brain.tick(&input(i as f32 / 60.0, x, 500.0));
        }

        let mut final_reversal = input(5.0 / 60.0, 620.0, 500.0);
        final_reversal.buttons.left_pressed = true;
        let frame = brain.tick(&final_reversal);
        assert_eq!(frame.state, State::PawLeft);
        assert_eq!(frame.sound, Some(SoundCue::Thump));
    }

    /// Alternate the pointer between two spots after `idle` seconds of history.
    fn shake(idle: f32, dx: f32, dy: f32, every: usize) -> State {
        let mut brain = CatBrain::new(1.0);
        hold(&mut brain, idle, 500.0, 500.0);
        let mut state = State::Idle;
        for i in 0..60 {
            let side = ((i / every) % 2) as f32;
            let t = idle + (i + 1) as f32 / 60.0;
            state = brain
                .tick(&input(t, 500.0 + dx * side, 500.0 + dy * side))
                .state;
            if matches!(state, State::SpinFall | State::PurrTurn) {
                break;
            }
        }
        state
    }

    #[test]
    fn hard_shake_falls_after_the_sample_window_is_full() {
        assert_eq!(shake(3.0, 120.0, 0.0, 4), State::SpinFall);
    }

    #[test]
    fn gentle_shake_purrs_in_both_axes() {
        assert_eq!(shake(3.0, 12.0, 0.0, 8), State::PurrTurn);
        assert_eq!(shake(3.0, 0.0, 12.0, 8), State::PurrTurn);
    }

    #[test]
    fn named_reactions_pick_their_state() {
        for (name, want) in [
            ("command-not-found", State::Hiss),
            ("nonzero-exit", State::Confuse),
            ("meow", State::Meow),
            ("volume", State::Volume),
            ("load", State::Load),
            ("shake", State::SpinFall),
            ("purr", State::PurrTurn),
            ("stretch", State::Stretch),
            ("sleep", State::Sleep),
            ("wake", State::Wake),
            ("roll", State::Roll),
            ("paw-left", State::PawLeft),
            ("paw-right", State::PawRight),
            ("paw-both", State::PawBoth),
            ("flap", State::PawBoth),
            ("typing", State::Typing),
            ("unknown", State::Meow),
        ] {
            let mut brain = CatBrain::new(1.0);
            let mut inp = input(0.0, 10.0, 10.0);
            inp.events.push(ExternalEvent::React(name.into()));
            assert_eq!(brain.tick(&inp).state, want, "react {name}");
        }
    }

    #[test]
    fn scroll_direction_picks_the_tick_and_settles() {
        for (scroll, want) in [(1.0, State::ScrollUp), (-1.0, State::ScrollDown)] {
            let mut brain = CatBrain::new(1.0);
            brain.tick(&input(0.0, 10.0, 10.0));
            let mut inp = input(0.016, 10.0, 10.0);
            inp.scroll = scroll;
            assert_eq!(brain.tick(&inp).state, want);
            let mut frame = brain.tick(&input(0.2, 10.0, 10.0));
            for i in 3..=90 {
                frame = brain.tick(&input(i as f32 / 60.0, 10.0, 10.0));
            }
            assert_eq!(frame.state, State::Idle, "tick ends after {want:?}");
        }
    }

    #[test]
    fn scroll_ticks_accumulate_smooth_deltas_and_direction_changes_interrupt() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 10.0, 10.0));

        for (i, delta) in [0.35, 0.35, 0.30].into_iter().enumerate() {
            let mut inp = input((i + 1) as f32 / 60.0, 10.0, 10.0);
            inp.scroll = delta;
            let frame = brain.tick(&inp);
            assert_eq!(
                frame.state,
                if i < 2 { State::Idle } else { State::ScrollUp }
            );
        }

        let mut reverse = input(0.08, 10.0, 10.0);
        reverse.scroll = -1.0;
        let frame = brain.tick(&reverse);
        assert_eq!(frame.state, State::ScrollDown);
        assert!(frame.pose.state_time < 0.05);

        let next = brain.tick(&input(0.1, 10.0, 10.0));
        assert!(next.pose.state_time > frame.pose.state_time);
    }

    #[test]
    fn reversing_smooth_scroll_discards_the_incomplete_old_direction() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 10.0, 10.0));

        let mut partial = input(0.016, 10.0, 10.0);
        partial.scroll = 0.6;
        assert_eq!(brain.tick(&partial).state, State::Idle);

        let mut reverse = input(0.032, 10.0, 10.0);
        reverse.scroll = -1.0;
        assert_eq!(brain.tick(&reverse).state, State::ScrollDown);
    }

    #[test]
    fn dragging_with_left_held_enters_drag_until_release() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 100.0, 100.0));
        let mut press = input(0.016, 100.0, 100.0);
        press.buttons.left = true;
        brain.tick(&press);

        let mut frame = brain.tick(&input(0.032, 100.0, 100.0));
        for i in 3..=40 {
            let mut held = input(i as f32 / 60.0, 100.0 + i as f32 * 3.0, 100.0);
            held.buttons.left = true;
            frame = brain.tick(&held);
        }
        assert_eq!(frame.state, State::Drag);

        let mut release = input(0.7, 220.0, 100.0);
        release.buttons.left = false;
        assert_ne!(brain.tick(&release).state, State::Drag);
        let mut frame = brain.tick(&input(0.717, 220.0, 100.0));
        for i in 2..=90 {
            frame = brain.tick(&input(0.717 + i as f32 / 60.0, 220.0, 100.0));
        }
        assert_eq!(frame.state, State::Idle);
    }

    #[test]
    fn a_short_press_is_a_paw_not_a_drag() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 100.0, 100.0));
        let mut press = input(0.016, 100.0, 100.0);
        press.buttons.left = true;
        brain.tick(&press);
        let mut held = input(0.05, 105.0, 100.0);
        held.buttons.left = true;
        assert_eq!(brain.tick(&held).state, State::PawLeft);
    }

    #[test]
    fn volume_reaction_chirps_once() {
        let mut brain = CatBrain::new(1.0);
        let mut inp = input(0.0, 10.0, 10.0);
        inp.events.push(ExternalEvent::React("volume".into()));
        let first = brain.tick(&inp);
        assert_eq!(first.state, State::Volume);
        assert_eq!(first.sound, Some(SoundCue::Meow));
        let second = brain.tick(&input(0.016, 10.0, 10.0));
        assert_eq!(second.sound, None);
    }

    fn typing(t: f32) -> Input {
        let mut inp = input(t, 10.0, 10.0);
        inp.events.push(ExternalEvent::React("typing".into()));
        inp
    }

    #[test]
    fn typing_lasts_until_1_2_seconds_without_keys() {
        let mut brain = CatBrain::new(1.0);
        // Long enough to be asleep, so typing also has to wake the cat.
        assert_eq!(hold(&mut brain, 7.5, 10.0, 10.0).state, State::Sleep);
        let first = brain.tick(&typing(7.6));
        assert_eq!(first.state, State::Typing);
        assert_eq!(first.sound, None);
        assert_eq!(brain.tick(&typing(8.6)).state, State::Typing);
        assert_eq!(
            brain.tick(&input(9.7, 10.0, 10.0)).state,
            State::Typing,
            "the second key event extends typing"
        );
        assert_eq!(brain.tick(&input(9.81, 10.0, 10.0)).state, State::Idle);
    }

    #[test]
    fn a_click_interrupts_typing() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&typing(0.0));
        let mut click = input(0.1, 10.0, 10.0);
        click.buttons.left_pressed = true;
        assert_eq!(brain.tick(&click).state, State::PawLeft);
        assert_eq!(brain.tick(&typing(0.2)).state, State::PawLeft);
    }

    #[test]
    fn typing_does_not_block_other_reactions_or_unpause() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&typing(1.0));
        let mut hiss = input(1.1, 10.0, 10.0);
        hiss.events
            .push(ExternalEvent::React("command-not-found".into()));
        assert_eq!(brain.tick(&hiss).state, State::Hiss);

        let mut pause = typing(3.0);
        pause.events.insert(0, ExternalEvent::Pause);
        let frame = brain.tick(&pause);
        assert!(frame.paused);
        assert_ne!(frame.state, State::Typing);
    }

    #[test]
    fn load_reaction_plays_a_distinct_no_sound_pose_for_2_4_seconds() {
        let mut brain = CatBrain::new(1.0);
        let mut start = input(0.0, 10.0, 10.0);
        start.events.push(ExternalEvent::React("load".into()));
        let first = brain.tick(&start);
        assert_eq!(first.state, State::Load);
        assert_eq!(first.sound, None);
        assert_ne!(first.pose.bob, 0.0);

        let mut frame = first;
        for i in 1..=143 {
            frame = brain.tick(&input(i as f32 / 60.0, 10.0, 10.0));
        }
        assert_eq!(frame.state, State::Load);
        frame = brain.tick(&input(145.0 / 60.0, 10.0, 10.0));
        assert_eq!(frame.state, State::Idle);
    }

    #[test]
    fn commanded_sleep_ignores_motion_in_its_start_frame_then_wakes() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 10.0, 10.0));

        let mut sleep = input(0.016, 100.0, 100.0);
        sleep.events.push(ExternalEvent::React("sleep".into()));
        assert_eq!(brain.tick(&sleep).state, State::Sleep);
        assert_eq!(brain.tick(&input(0.032, 100.0, 100.0)).state, State::Sleep);

        let wake = brain.tick(&input(0.048, 103.0, 100.0));
        assert_eq!(wake.state, State::Wake);
        assert_eq!(wake.sound, Some(SoundCue::Wake));
    }

    #[test]
    fn roll_uses_a_fixed_one_second_duration() {
        let mut brain = CatBrain::new(1.0);
        let mut start = input(0.0, 10.0, 10.0);
        start.events.push(ExternalEvent::React("roll".into()));
        assert_eq!(brain.tick(&start).state, State::Roll);

        let mut frame = brain.tick(&input(1.0 / 60.0, 10.0, 10.0));
        for i in 1..=58 {
            frame = brain.tick(&input(i as f32 / 60.0, 10.0, 10.0));
        }
        assert_eq!(frame.state, State::Roll);
        assert!(frame.pose.roll > 5.0);
        frame = brain.tick(&input(59.0 / 60.0, 10.0, 10.0));
        assert_eq!(frame.state, State::Idle);
    }
}
