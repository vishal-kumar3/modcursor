//! Global typing and wheel input from `/dev/input`, for sessions where the
//! display server does not show them to us.
//!
//! Privacy: a key code is only compared against the button range, then dropped.
//! Nothing but "a key went down" and a wheel delta leaves this module, and key
//! state is never queried.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

// From linux/input-event-codes.h.
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const REL_WHEEL: u16 = 8;
const REL_WHEEL_HI_RES: u16 = 11;
/// Codes from here up are mouse, pad and other buttons, not typing.
const BTN_MISC: u16 = 0x100;
/// KEY_Q..KEY_P, KEY_A..KEY_L, KEY_Z..KEY_M.
const LETTERS: [std::ops::RangeInclusive<usize>; 3] = [16..=25, 30..=38, 44..=50];
/// ABS_X, ABS_Y, ABS_MT_POSITION_X, ABS_MT_POSITION_Y.
const POSITION_AXES: [usize; 4] = [0, 1, 0x35, 0x36];
const HI_RES_PER_NOTCH: f32 = 120.0;
const RESCAN: Duration = Duration::from_secs(2);

const EVENT_SIZE: usize = std::mem::size_of::<libc::input_event>();

const DENIED: &str = "permission denied on /dev/input, so these reactions are off. \
     To enable them run `sudo usermod -aG input $USER`, then log out and back in";

/// What a device is read for.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Device {
    keyboard: bool,
    wheel: bool,
    hi_res: bool,
}

/// Start watching every keyboard and wheel, including ones plugged in later.
/// Sets `pressed` on a key press and adds wheel notches (up is positive) to
/// `scroll`. Failures arrive on the returned channel.
pub(super) fn start(pressed: Arc<AtomicBool>, scroll: Arc<Mutex<f32>>) -> Receiver<String> {
    let (problems, receiver) = mpsc::channel();
    thread::spawn(move || {
        let open = Arc::new(Mutex::new(HashSet::new()));
        loop {
            if let Err(problem) = scan(&open, &pressed, &scroll, &problems) {
                if problems.send(problem).is_err() {
                    return;
                }
            }
            thread::sleep(RESCAN);
        }
    });
    receiver
}

fn scan(
    open: &Arc<Mutex<HashSet<PathBuf>>>,
    pressed: &Arc<AtomicBool>,
    scroll: &Arc<Mutex<f32>>,
    problems: &Sender<String>,
) -> Result<(), String> {
    let list = |err| format!("cannot list /dev/input: {err}");
    let mut failure = Ok(());
    for entry in fs::read_dir("/dev/input").map_err(list)? {
        let name = entry.map_err(list)?.file_name();
        let Some(name) = name.to_str().filter(|name| name.starts_with("event")) else {
            continue;
        };
        let path = Path::new("/dev/input").join(name);
        if open.lock().unwrap().contains(&path) {
            continue;
        }
        let device = match probe(name) {
            Ok(Some(device)) => device,
            Ok(None) => continue,
            Err(err) => {
                failure = Err(err);
                continue;
            }
        };
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                failure = Err(DENIED.to_string());
                continue;
            }
            // Unplugged since it was listed.
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => {
                failure = Err(format!("cannot open {}: {err}", path.display()));
                continue;
            }
        };
        open.lock().unwrap().insert(path.clone());
        let (open, pressed, scroll, problems) = (
            open.clone(),
            pressed.clone(),
            scroll.clone(),
            problems.clone(),
        );
        thread::spawn(move || {
            if let Err(err) = read(file, device, &pressed, &scroll) {
                // ENODEV is an ordinary unplug.
                if err.raw_os_error() != Some(libc::ENODEV) {
                    let _ = problems.send(format!("cannot read {}: {err}", path.display()));
                }
            }
            open.lock().unwrap().remove(&path);
        });
    }
    failure
}

/// Read capabilities from sysfs, so other devices are never even opened.
fn probe(name: &str) -> Result<Option<Device>, String> {
    let dir = Path::new("/sys/class/input")
        .join(name)
        .join("device/capabilities");
    let bits = |kind: &str| match fs::read_to_string(dir.join(kind)) {
        Ok(text) => parse_bits(&text)
            .ok_or_else(|| format!("unreadable {kind} capabilities for {name}: {text:?}")),
        Err(err) => Err(format!("cannot read {kind} capabilities for {name}: {err}")),
    };
    Ok(classify(
        &bits("ev")?,
        &bits("key")?,
        &bits("rel")?,
        &bits("abs")?,
    ))
}

/// A sysfs bitmap: hex `long` words, most significant first.
fn parse_bits(text: &str) -> Option<Vec<usize>> {
    let mut words = text
        .split_whitespace()
        .map(|word| usize::from_str_radix(word, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    words.reverse();
    Some(words)
}

fn has_bit(words: &[usize], bit: usize) -> bool {
    let width = usize::BITS as usize;
    words
        .get(bit / width)
        .is_some_and(|word| word & (1 << (bit % width)) != 0)
}

/// Keyboards and wheels only. Anything reporting a position (touchpad,
/// touchscreen, tablet, joystick) is left alone.
fn classify(ev: &[usize], key: &[usize], rel: &[usize], abs: &[usize]) -> Option<Device> {
    if has_bit(ev, EV_ABS.into()) && POSITION_AXES.iter().any(|&axis| has_bit(abs, axis)) {
        return None;
    }
    let keyboard =
        has_bit(ev, EV_KEY.into()) && LETTERS.into_iter().flatten().all(|code| has_bit(key, code));
    let wheel = has_bit(ev, EV_REL.into()) && has_bit(rel, REL_WHEEL.into());
    let hi_res = wheel && has_bit(rel, REL_WHEEL_HI_RES.into());
    (keyboard || wheel).then_some(Device {
        keyboard,
        wheel,
        hi_res,
    })
}

fn read(
    mut file: File,
    device: Device,
    pressed: &AtomicBool,
    scroll: &Mutex<f32>,
) -> std::io::Result<()> {
    let mut buffer = [0u8; EVENT_SIZE * 64];
    loop {
        let len = match file.read(&mut buffer) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(len) => len,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        };
        for event in buffer[..len].chunks_exact(EVENT_SIZE) {
            // `struct input_event` ends in u16 type, u16 code, i32 value.
            let tail = &event[EVENT_SIZE - 8..];
            record(
                device,
                u16::from_ne_bytes([tail[0], tail[1]]),
                u16::from_ne_bytes([tail[2], tail[3]]),
                i32::from_ne_bytes([tail[4], tail[5], tail[6], tail[7]]),
                pressed,
                scroll,
            );
        }
        // Do not leave key codes lying around.
        buffer.fill(0);
    }
}

fn record(
    device: Device,
    kind: u16,
    code: u16,
    value: i32,
    pressed: &AtomicBool,
    scroll: &Mutex<f32>,
) {
    match (kind, code) {
        // 1 is a press; 0 (release) and 2 (autorepeat) are ignored.
        (EV_KEY, code) if device.keyboard && code < BTN_MISC && value == 1 => {
            pressed.store(true, Ordering::Relaxed);
        }
        // A high-resolution wheel reports both codes; count only one.
        (EV_REL, REL_WHEEL) if device.wheel && !device.hi_res => {
            *scroll.lock().unwrap() += value as f32;
        }
        (EV_REL, REL_WHEEL_HI_RES) if device.hi_res => {
            *scroll.lock().unwrap() += value as f32 / HI_RES_PER_NOTCH;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::linux::Typing;
    use super::*;
    use std::time::Instant;

    const KEY_A: u16 = 30;
    const BTN_LEFT: u16 = 0x110;
    const BOTH: Device = Device {
        keyboard: true,
        wheel: true,
        hi_res: false,
    };

    fn feed(device: Device, events: &[(u16, u16, i32)]) -> (bool, f32) {
        let pressed = AtomicBool::new(false);
        let scroll = Mutex::new(0.0);
        for &(kind, code, value) in events {
            record(device, kind, code, value, &pressed, &scroll);
        }
        let total = *scroll.lock().unwrap();
        (pressed.into_inner(), total)
    }

    #[test]
    fn only_key_presses_count_as_typing() {
        assert!(feed(BOTH, &[(EV_KEY, KEY_A, 1)]).0);
        let other = [
            (EV_KEY, KEY_A, 0),
            (EV_KEY, KEY_A, 2),
            (EV_KEY, BTN_LEFT, 1),
        ];
        assert!(!feed(BOTH, &other).0);
    }

    #[test]
    fn a_second_press_within_the_interval_is_suppressed() {
        let mut typing = Typing::default();
        let scroll = Mutex::new(0.0);
        let start = Instant::now();
        let press = |typing: &Typing| record(BOTH, EV_KEY, KEY_A, 1, &typing.pressed, &scroll);

        press(&typing);
        assert!(typing.take(start));
        press(&typing);
        assert!(!typing.take(start + Duration::from_millis(249)));
        press(&typing);
        assert!(typing.take(start + Duration::from_millis(250)));
    }

    #[test]
    fn one_wheel_notch_is_one_unit_up_positive() {
        assert_eq!(feed(BOTH, &[(EV_REL, REL_WHEEL, 1)]).1, 1.0);
        assert_eq!(feed(BOTH, &[(EV_REL, REL_WHEEL, -1)]).1, -1.0);
        let hi_res = Device {
            hi_res: true,
            ..BOTH
        };
        let notch = [(EV_REL, REL_WHEEL_HI_RES, 120), (EV_REL, REL_WHEEL, 1)];
        assert_eq!(feed(hi_res, &notch).1, 1.0);
    }

    #[test]
    fn only_keyboards_and_wheels_are_opened() {
        let bits = |set: &[usize]| {
            let mut words = vec![0; 12];
            for &bit in set {
                words[bit / usize::BITS as usize] |= 1 << (bit % usize::BITS as usize);
            }
            words
        };
        let letters: Vec<usize> = LETTERS.into_iter().flatten().collect();
        let keys = bits(&letters);
        let kind = |ev: &[usize], key: &[usize], rel: &[usize], abs: &[usize]| {
            classify(&bits(ev), key, &bits(rel), &bits(abs))
        };

        assert!(kind(&[1], &keys, &[], &[]).is_some());
        assert!(kind(&[2], &[], &[8], &[]).is_some());
        // Power button, touchpad, and a keyboard-like absolute device.
        assert!(kind(&[1], &bits(&[116]), &[], &[]).is_none());
        assert!(kind(&[1, 3], &bits(&[0x145]), &[], &[0, 1]).is_none());
        assert!(kind(&[1, 3], &keys, &[], &[0]).is_none());
        // ABS_VOLUME alone does not disqualify a keyboard.
        assert!(kind(&[1, 3], &keys, &[], &[32]).is_some());
    }
}
