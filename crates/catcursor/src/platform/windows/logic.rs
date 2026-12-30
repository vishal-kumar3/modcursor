//! The parts of the Windows backend that make no OS calls.

use catcursor_core::Buttons;
use std::time::{Duration, Instant};

// `RAWMOUSE::usButtonFlags` bits.
const LEFT_DOWN: u16 = 0x0001;
const RIGHT_DOWN: u16 = 0x0004;
const MIDDLE_DOWN: u16 = 0x0010;
const WHEEL: u16 = 0x0400;
const WHEEL_DELTA: f32 = 120.0;

const TYPING_INTERVAL: Duration = Duration::from_millis(250);

/// Premultiplied RGBA to the premultiplied BGRA that layered windows take.
pub fn rgba_to_bgra(src: &[u8], dst: &mut [u8]) {
    for (from, to) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
    }
}

/// Button presses and wheel travel since the last frame.
#[derive(Default)]
pub struct Mouse {
    /// Physical buttons: left, right, middle.
    pressed: [bool; 3],
    wheel: i32,
}

impl Mouse {
    pub fn event(&mut self, flags: u16, data: u16) {
        for (pressed, bit) in self
            .pressed
            .iter_mut()
            .zip([LEFT_DOWN, RIGHT_DOWN, MIDDLE_DOWN])
        {
            *pressed |= flags & bit != 0;
        }
        if flags & WHEEL != 0 {
            // Signed, positive away from the user (up).
            self.wheel = self.wheel.saturating_add(i32::from(data as i16));
        }
    }

    /// Buttons and scroll notches for one frame. `held` and the latched presses are
    /// physical; `swapped` is the left-handed mouse setting.
    pub fn take(&mut self, held: [bool; 3], swapped: bool) -> (Buttons, f32) {
        let [mut pressed_left, mut pressed_right, pressed_middle] =
            std::mem::take(&mut self.pressed);
        let [mut left, mut right, middle] = held;
        if swapped {
            std::mem::swap(&mut left, &mut right);
            std::mem::swap(&mut pressed_left, &mut pressed_right);
        }
        let buttons = Buttons {
            left,
            right,
            middle,
            left_pressed: pressed_left,
            right_pressed: pressed_right,
            middle_pressed: pressed_middle,
        };
        let scroll = std::mem::take(&mut self.wheel) as f32 / WHEEL_DELTA;
        (buttons, scroll)
    }
}

/// Reports typing at most once per interval, dropping what falls inside it.
#[derive(Default)]
pub struct Throttle(Option<Instant>);

impl Throttle {
    pub fn take(&mut self, pressed: bool, now: Instant) -> bool {
        let recent = self
            .0
            .is_some_and(|at| now.duration_since(at) < TYPING_INTERVAL);
        let due = pressed && !recent;
        if due {
            self.0 = Some(now);
        }
        due
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub scalar: f32,
    pub muted: bool,
}

/// Whether the level or mute state of the same device really moved.
pub fn level_changed(last: Option<Level>, now: Level) -> bool {
    last.is_some_and(|last| last.muted != now.muted || (last.scalar - now.scalar).abs() > 0.0005)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_swap_red_and_blue_and_keep_alpha() {
        let mut out = [0; 8];
        rgba_to_bgra(&[1, 2, 3, 4, 5, 6, 7, 8], &mut out);
        assert_eq!(out, [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn a_tap_between_frames_is_latched_once_and_follows_swapped_buttons() {
        let mut mouse = Mouse::default();
        mouse.event(LEFT_DOWN, 0);
        mouse.event(0x0002, 0); // left up
        let (buttons, _) = mouse.take([false; 3], false);
        assert!(buttons.left_pressed && !buttons.left);
        assert!(!mouse.take([false; 3], false).0.left_pressed);

        mouse.event(LEFT_DOWN, 0);
        let (buttons, _) = mouse.take([true, false, false], true);
        assert!(buttons.right && buttons.right_pressed);
        assert!(!buttons.left && !buttons.left_pressed);
    }

    #[test]
    fn wheel_travel_adds_up_in_notches_with_up_positive() {
        let mut mouse = Mouse::default();
        mouse.event(WHEEL, 120);
        mouse.event(WHEEL, 60);
        assert_eq!(mouse.take([false; 3], false).1, 1.5);
        mouse.event(WHEEL, -120_i16 as u16);
        assert_eq!(mouse.take([false; 3], false).1, -1.0);
        assert_eq!(mouse.take([false; 3], false).1, 0.0);
    }

    #[test]
    fn typing_is_reported_once_per_interval_and_never_late() {
        let mut typing = Throttle::default();
        let start = Instant::now();
        assert!(typing.take(true, start));
        assert!(!typing.take(true, start + Duration::from_millis(100)));
        assert!(!typing.take(false, start + TYPING_INTERVAL));
        assert!(typing.take(true, start + TYPING_INTERVAL));
    }

    #[test]
    fn only_a_moved_level_or_mute_counts_as_a_volume_change() {
        let level = |scalar, muted| Level { scalar, muted };
        assert!(!level_changed(None, level(0.5, false)));
        assert!(!level_changed(Some(level(0.5, false)), level(0.5, false)));
        assert!(level_changed(Some(level(0.5, false)), level(0.52, false)));
        assert!(level_changed(Some(level(0.5, false)), level(0.5, true)));
    }
}
