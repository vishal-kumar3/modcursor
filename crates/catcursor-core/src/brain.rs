//! Cat personality and chase logic. No OS calls.

use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default)]
pub struct Buttons {
    pub left: bool,
    pub right: bool,
    pub middle: bool,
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
}

impl State {
    pub const ALL: [State; 17] = [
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
        }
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
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub facing: f32,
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
    have_pointer: bool,
    prev_buttons: Buttons,
    gait: f32,
    blink_t: f32,
    next_blink: f32,
    roll_v: f32,
    samples: Vec<(f32, f32, f32)>,
    last_shake: f32,
    last_react: f32,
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
            have_pointer: false,
            prev_buttons: Buttons::default(),
            gait: 0.0,
            blink_t: 0.0,
            next_blink: 2.4,
            roll_v: 0.0,
            samples: Vec::new(),
            last_shake: -10.0,
            last_react: -10.0,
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
        for ev in &input.events {
            self.apply_event(ev, input.time);
        }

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
        let speed = if dt > 0.0 { step / dt } else { 0.0 };
        self.last_px = input.pointer_x;
        self.last_py = input.pointer_y;

        self.samples
            .push((input.time, input.pointer_x, input.pointer_y));
        self.samples.retain(|s| input.time - s.0 < 1.2);

        let mut sound = None;
        if !self.paused {
            sound = self.react_pointer(input, step, speed, dt);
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

        self.advance_state(dt, speed);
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

    fn apply_event(&mut self, ev: &ExternalEvent, time: f32) {
        match ev {
            ExternalEvent::Pause => self.paused = true,
            ExternalEvent::Resume => self.paused = false,
            ExternalEvent::TogglePause => self.paused = !self.paused,
            ExternalEvent::Sound(on) => self.sound_on = *on,
            ExternalEvent::Scale(s) => self.scale = s.clamp(0.5, 3.0),
            ExternalEvent::Quit => self.quit = true,
            ExternalEvent::React(name) => {
                if time - self.last_react < 0.25 {
                    return;
                }
                self.last_react = time;
                self.paused = false;
                match name.as_str() {
                    "command-not-found" | "cnf" | "hiss" => self.enter(State::Hiss),
                    "nonzero-exit" | "fail" | "confuse" => self.enter(State::Confuse),
                    "meow" | "volume" => self.enter(State::Meow),
                    "shake" | "hard" => self.enter(State::SpinFall),
                    "purr" | "gentle" => self.enter(State::PurrTurn),
                    "stretch" => self.enter(State::Stretch),
                    "sleep" => self.enter(State::Sleep),
                    "wake" => self.enter(State::Wake),
                    "roll" => {
                        self.roll_v = 8.0;
                        self.enter(State::Roll);
                    }
                    "paw-left" | "left" => self.enter(State::PawLeft),
                    "paw-right" | "right" => self.enter(State::PawRight),
                    "paw-both" | "middle" => self.enter(State::PawBoth),
                    _ => self.enter(State::Meow),
                }
            }
        }
    }

    fn react_pointer(&mut self, input: &Input, step: f32, speed: f32, dt: f32) -> Option<SoundCue> {
        let mut sound = None;
        let sleeping = matches!(self.state, State::Sleep | State::LieDown | State::Sit);
        if step > 1.2 {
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

        if input.buttons.left && !self.prev_buttons.left {
            self.enter(State::PawLeft);
            sound = Some(SoundCue::Thump);
        } else if input.buttons.right && !self.prev_buttons.right {
            self.enter(State::PawRight);
            sound = Some(SoundCue::Thump);
        } else if input.buttons.middle && !self.prev_buttons.middle {
            self.enter(State::PawBoth);
            sound = Some(SoundCue::Thump);
        }
        self.prev_buttons = input.buttons;

        if input.scroll.abs() > 0.1 && !self.state.busy() {
            self.roll_v = (self.roll_v + input.scroll * 8.0).clamp(-18.0, 18.0);
            self.enter(State::Roll);
        }

        if let Some(kind) = self.detect_shake() {
            if input.time - self.last_shake > 1.2 {
                self.last_shake = input.time;
                match kind {
                    Shake::Hard => {
                        self.enter(State::SpinFall);
                        sound = Some(SoundCue::MeowSoft);
                    }
                    Shake::Gentle => {
                        self.enter(State::PurrTurn);
                        sound = Some(SoundCue::Purr);
                    }
                }
            }
        }

        if !self.state.busy() && self.state != State::Roll && !sleeping {
            if speed > 185.0 {
                self.enter_keep(State::Run);
            } else if speed > 20.0 {
                self.enter_keep(State::Walk);
            } else if self.still_t > 0.12 && matches!(self.state, State::Walk | State::Run) {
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

        if self.state == State::Meow && sound.is_none() && self.state_t < dt * 1.5 {
            sound = Some(SoundCue::Meow);
        }
        if self.state == State::Hiss && self.state_t < dt * 1.5 {
            sound = Some(SoundCue::Hiss);
        }
        if self.state == State::Confuse && self.state_t < dt * 1.5 {
            sound = Some(SoundCue::Chirp);
        }
        if self.state == State::PurrTurn && self.state_t < dt * 1.5 && sound.is_none() {
            sound = Some(SoundCue::Purr);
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
            let ox = 18.0 * self.scale;
            let oy = 22.0 * self.scale;
            (input.pointer_x + ox, input.pointer_y + oy)
        }
    }

    fn enter(&mut self, state: State) {
        if self.state != state {
            self.state = state;
            self.state_t = 0.0;
        }
    }

    fn enter_keep(&mut self, state: State) {
        if self.state != state {
            self.state = state;
        }
    }

    fn advance_state(&mut self, dt: f32, speed: f32) {
        let done = match self.state {
            State::PawLeft | State::PawRight => self.state_t > 0.42,
            State::PawBoth => self.state_t > 0.52,
            State::SpinFall => self.state_t > 3.2,
            State::PurrTurn => self.state_t > 2.4,
            State::Stretch => self.state_t > 2.2,
            State::Meow => self.state_t > 1.1,
            State::Wake => self.state_t > 1.6,
            State::LieDown => self.state_t > 2.0,
            State::Hiss => self.state_t > 1.3,
            State::Confuse => self.state_t > 1.2,
            State::Roll => {
                self.roll_v *= (-6.0 * dt).exp();
                self.roll_v.abs() < 0.4
            }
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
            State::Walk => self.gait += dt * 8.0,
            State::Run => self.gait += dt * 13.0,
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
        if speed > 12.0 {
            let want = (input.pointer_y - self.y).atan2(input.pointer_x - self.x);
            self.facing = lerp_angle(self.facing, want, 0.25);
        } else if look_dx.abs() + look_dy.abs() > 4.0 {
            let want = look_dy.atan2(look_dx);
            self.facing = lerp_angle(self.facing, want, 0.08);
        }
        p.facing = self.facing;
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
            State::Meow => {
                p.mouth = (self.state_t * 14.0).sin().abs();
                p.sit = 0.35;
            }
            State::Roll => {
                p.roll += self.roll_v * 0.08;
                p.roll = self.state_t * self.roll_v.signum() * 8.0;
            }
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
    fn left_click_swats() {
        let mut brain = CatBrain::new(1.0);
        brain.tick(&input(0.0, 10.0, 10.0));
        let mut inp = input(0.016, 10.0, 10.0);
        inp.buttons.left = true;
        let frame = brain.tick(&inp);
        assert_eq!(frame.state, State::PawLeft);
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
            ("volume", State::Meow),
            ("shake", State::SpinFall),
            ("purr", State::PurrTurn),
            ("stretch", State::Stretch),
            ("sleep", State::Sleep),
            ("wake", State::Wake),
            ("roll", State::Roll),
            ("paw-left", State::PawLeft),
            ("paw-right", State::PawRight),
            ("paw-both", State::PawBoth),
            ("unknown", State::Meow),
        ] {
            let mut brain = CatBrain::new(1.0);
            let mut inp = input(0.0, 10.0, 10.0);
            inp.events.push(ExternalEvent::React(name.into()));
            assert_eq!(brain.tick(&inp).state, want, "react {name}");
        }
    }
}
