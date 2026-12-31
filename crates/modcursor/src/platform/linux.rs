use super::{evdev_input, Platform, PointerSample, SessionInfo};
use anyhow::{anyhow, bail, Context, Result};
use modcursor_core::{Buttons, Rect};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{ConnectionExt as _, Window};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

pub fn open(backend: &str) -> Result<Box<dyn Platform>> {
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some() || session == "wayland";
    let gnome = is_gnome();
    let want = backend;

    if want == "gnome" || (want == "auto" && wayland && gnome) {
        return GnomeShell::connect().map(|p| Box::new(p) as Box<dyn Platform>);
    }
    if want == "x11" || std::env::var_os("DISPLAY").is_some() {
        match X11Backend::connect() {
            Ok(p) => return Ok(Box::new(p)),
            Err(err) if want == "x11" => return Err(err),
            Err(err) => {
                if wayland {
                    bail!(wayland_fail(&err));
                }
                return Err(err);
            }
        }
    }
    if wayland {
        bail!(wayland_fail(&anyhow!("no DISPLAY for XWayland")));
    }
    bail!("no graphical session found (need X11 DISPLAY, or GNOME Wayland with the modcursor extension)");
}

fn is_gnome() -> bool {
    let desk = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_uppercase();
    let session = std::env::var("XDG_SESSION_DESKTOP")
        .unwrap_or_default()
        .to_uppercase();
    desk.contains("GNOME") || session.contains("GNOME")
}

fn wayland_fail(err: &anyhow::Error) -> String {
    format!(
        "Wayland session could not start a working overlay ({err}).\n\
         GNOME: install and enable the modcursor GNOME Shell extension, then log out and back in.\n\
         See README.md for GNOME, KDE, and wlroots notes."
    )
}

struct VolumeWatch {
    flag: Arc<AtomicBool>,
}

impl VolumeWatch {
    fn start() -> Self {
        let flag = Arc::new(AtomicBool::new(false));
        let out = flag.clone();
        thread::spawn(move || {
            if let Err(err) = watch_volume(&out) {
                eprintln!("modcursor: volume reactions disabled ({err:#})");
            }
        });
        Self { flag }
    }

    fn take(&self) -> bool {
        self.flag.swap(false, Ordering::Relaxed)
    }
}

fn watch_volume(changed: &AtomicBool) -> Result<()> {
    let mut child = Command::new("pactl")
        .arg("subscribe")
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot run pactl; install pulseaudio-utils")?;
    let stdout = child.stdout.take().context("pactl has no stdout")?;
    let mut last = sink_volume();
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if !is_sink_change(&line) {
            continue;
        }
        // Sinks also report changes when playback starts, including our own
        // meow, so only react when the level or mute state really moved.
        let now = sink_volume();
        if now.is_some() && now != last {
            if last.is_some() {
                changed.store(true, Ordering::Relaxed);
            }
            last = now;
        }
    }
    let status = child.wait().context("wait for pactl")?;
    bail!("pactl subscribe ended: {status}");
}

/// `sink #N`, not the `sink-input` events every new sound produces.
fn is_sink_change(line: &str) -> bool {
    line.contains("'change' on sink #")
}

fn sink_volume() -> Option<String> {
    let mut state = String::new();
    for query in ["get-sink-volume", "get-sink-mute"] {
        let out = Command::new("pactl")
            .args([query, "@DEFAULT_SINK@"])
            .env("LC_ALL", "C")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        state.push_str(&String::from_utf8_lossy(&out.stdout));
    }
    Some(state)
}

const TYPING_INTERVAL: Duration = Duration::from_millis(250);

/// All that is kept about the keyboard: that some key went down, and when that
/// was last reported.
#[derive(Default)]
pub(super) struct Typing {
    pub(super) pressed: Arc<AtomicBool>,
    reported: Option<Instant>,
}

impl Typing {
    pub(super) fn take(&mut self, now: Instant) -> bool {
        // Presses inside the interval are dropped, not queued, so a stale one
        // cannot wake the cat after typing has stopped.
        let pressed = self.pressed.swap(false, Ordering::Relaxed);
        let recent = self
            .reported
            .is_some_and(|at| now.duration_since(at) < TYPING_INTERVAL);
        let due = pressed && !recent;
        if due {
            self.reported = Some(now);
        }
        due
    }
}

struct X11Backend {
    conn: RustConnection,
    root: Window,
    hidden: bool,
    buttons: Arc<Mutex<Buttons>>,
    scroll: Arc<Mutex<f32>>,
    typing: Typing,
    volume: VolumeWatch,
}

impl X11Backend {
    fn connect() -> Result<Self> {
        let (conn, screen_num) = RustConnection::connect(None).context("X11 connect")?;
        let root = conn.setup().roots[screen_num].root;
        let _ = conn.xfixes_query_version(5, 0);
        let _ = conn.shape_query_version();
        let buttons = Arc::new(Mutex::new(Buttons::default()));
        let scroll = Arc::new(Mutex::new(0.0));
        let typing = Typing::default();
        spawn_xi2(buttons.clone(), scroll.clone(), typing.pressed.clone());
        // Probe pointer once so we fail early on a dead XWayland.
        let _ = conn.query_pointer(root)?.reply().context("XQueryPointer")?;
        Ok(Self {
            conn,
            root,
            hidden: false,
            buttons,
            scroll,
            typing,
            volume: VolumeWatch::start(),
        })
    }
}

fn spawn_xi2(buttons: Arc<Mutex<Buttons>>, scroll: Arc<Mutex<f32>>, typed: Arc<AtomicBool>) {
    thread::spawn(move || {
        let unavailable = |why: &str| {
            eprintln!("modcursor: click, scroll and typing reactions unavailable: {why}");
        };
        let Ok((conn, screen_num)) = RustConnection::connect(None) else {
            return unavailable("cannot connect to the X server");
        };
        // XI2 requires announcing the client version before selecting events.
        if conn
            .xinput_xi_query_version(2, 2)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_none()
        {
            return unavailable("the X server has no XInput 2");
        }
        let root = conn.setup().roots[screen_num].root;
        let scroll_axes = conn
            .xinput_xi_query_device(xinput::Device::ALL)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| {
                reply
                    .infos
                    .into_iter()
                    .flat_map(|device| {
                        device.classes.into_iter().filter_map(move |class| {
                            let xinput::DeviceClassData::Scroll(axis) = class.data else {
                                return None;
                            };
                            let increment = fp3232(axis.increment);
                            (increment != 0.0).then_some((
                                (class.sourceid, axis.number),
                                (axis.scroll_type == xinput::ScrollType::VERTICAL, increment),
                            ))
                        })
                    })
                    .collect::<HashMap<_, _>>()
            })
            .unwrap_or_default();
        let mut mask = xinput::XIEventMask::RAW_BUTTON_PRESS
            | xinput::XIEventMask::RAW_BUTTON_RELEASE
            | xinput::XIEventMask::RAW_KEY_PRESS;
        if !scroll_axes.is_empty() {
            mask |= xinput::XIEventMask::RAW_MOTION;
        }
        let evmask = xinput::EventMask {
            deviceid: xinput::Device::ALL_MASTER.into(),
            mask: vec![mask],
        };
        if conn
            .xinput_xi_select_events(root, &[evmask])
            .ok()
            .and_then(|cookie| cookie.check().ok())
            .is_none()
        {
            return unavailable("XISelectEvents failed");
        }
        let _ = conn.flush();
        loop {
            let event = match conn.wait_for_event() {
                Ok(event) => event,
                Err(err) => return unavailable(&format!("lost the X server connection ({err})")),
            };
            match event {
                // Privacy: the event is discarded unread; never use its key.
                Event::XinputRawKeyPress(_) => typed.store(true, Ordering::Relaxed),
                Event::XinputRawButtonPress(ev) => apply_button(&buttons, &scroll, ev.detail, true),
                Event::XinputRawButtonRelease(ev) => {
                    apply_button(&buttons, &scroll, ev.detail, false)
                }
                Event::XinputRawMotion(ev) => {
                    let delta = raw_scroll_delta(&ev, &scroll_axes);
                    if delta != 0.0 {
                        *scroll.lock().unwrap() += delta;
                    }
                }
                _ => {}
            }
        }
    });
}

fn fp3232(value: xinput::Fp3232) -> f64 {
    f64::from(value.integral) + f64::from(value.frac) / 4_294_967_296.0
}

fn raw_scroll_delta(
    event: &xinput::RawMotionEvent,
    axes: &HashMap<(u16, u16), (bool, f64)>,
) -> f32 {
    let mut value_index = 0;
    let mut delta = 0.0;
    for (word_index, word) in event.valuator_mask.iter().enumerate() {
        for bit in 0..32 {
            if word & (1 << bit) == 0 {
                continue;
            }
            if let Some(value) = event.axisvalues.get(value_index) {
                let axis_number = (word_index * 32 + bit) as u16;
                if let Some((vertical, increment)) = axes.get(&(event.sourceid, axis_number)) {
                    if *vertical {
                        delta -= (fp3232(*value) / increment) as f32;
                    }
                }
            }
            value_index += 1;
        }
    }
    delta
}

fn apply_button(buttons: &Arc<Mutex<Buttons>>, scroll: &Arc<Mutex<f32>>, detail: u32, down: bool) {
    match detail {
        1 => {
            let mut buttons = buttons.lock().unwrap();
            buttons.left = down;
            buttons.left_pressed |= down;
        }
        2 => {
            let mut buttons = buttons.lock().unwrap();
            buttons.middle = down;
            buttons.middle_pressed |= down;
        }
        3 => {
            let mut buttons = buttons.lock().unwrap();
            buttons.right = down;
            buttons.right_pressed |= down;
        }
        4 if down => *scroll.lock().unwrap() += 1.0,
        5 if down => *scroll.lock().unwrap() -= 1.0,
        6 if down => *scroll.lock().unwrap() += 0.5,
        7 if down => *scroll.lock().unwrap() -= 0.5,
        _ => {}
    }
}

impl Platform for X11Backend {
    fn poll(&mut self) -> Result<PointerSample> {
        let reply = self.conn.query_pointer(self.root)?.reply()?;
        let scroll = {
            let mut s = self.scroll.lock().unwrap();
            let v = *s;
            *s = 0.0;
            v
        };
        let buttons = take_button_sample(&self.buttons);
        Ok(PointerSample {
            x: reply.root_x as f32,
            y: reply.root_y as f32,
            buttons,
            scroll,
        })
    }

    fn set_cursor_hidden(&mut self, hidden: bool) -> Result<()> {
        if hidden == self.hidden {
            return Ok(());
        }
        if hidden {
            self.conn.xfixes_hide_cursor(self.root)?.check()?;
        } else {
            self.conn.xfixes_show_cursor(self.root)?.check()?;
        }
        self.conn.flush()?;
        self.hidden = hidden;
        Ok(())
    }

    fn after_present(
        &mut self,
        window_xid: Option<u32>,
        rgba: &[u8],
        w: u32,
        h: u32,
    ) -> Result<()> {
        let Some(xid) = window_xid else { return Ok(()) };
        let rects = alpha_rects(rgba, w, h, 24);
        self.conn
            .shape_rectangles(
                shape::SO::SET,
                shape::SK::BOUNDING,
                x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                xid,
                0,
                0,
                &rects,
            )?
            .check()
            .context("set overlay window shape")?;
        self.conn
            .shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                xid,
                0,
                0,
                &[],
            )?
            .check()
            .context("set click-through input region")?;
        self.conn.flush()?;
        Ok(())
    }

    fn take_volume_changed(&mut self) -> bool {
        self.volume.take()
    }

    fn take_typed(&mut self) -> bool {
        self.typing.take(Instant::now())
    }

    fn info(&self) -> SessionInfo {
        SessionInfo {
            backend: "x11".into(),
            detail: "XQueryPointer + XI2 + XShape overlay".into(),
        }
    }
}

fn take_button_sample(buttons: &Arc<Mutex<Buttons>>) -> Buttons {
    let mut buttons = buttons.lock().unwrap();
    let sample = *buttons;
    buttons.left_pressed = false;
    buttons.right_pressed = false;
    buttons.middle_pressed = false;
    sample
}

fn alpha_rects(rgba: &[u8], w: u32, h: u32, thresh: u8) -> Vec<x11rb::protocol::xproto::Rectangle> {
    let mut rects = Vec::new();
    for y in 0..h {
        let mut x = 0;
        while x < w {
            let i = ((y * w + x) * 4 + 3) as usize;
            if i >= rgba.len() || rgba[i] < thresh {
                x += 1;
                continue;
            }
            let start = x;
            x += 1;
            while x < w {
                let j = ((y * w + x) * 4 + 3) as usize;
                if j >= rgba.len() || rgba[j] < thresh {
                    break;
                }
                x += 1;
            }
            rects.push(x11rb::protocol::xproto::Rectangle {
                x: start as i16,
                y: y as i16,
                width: (x - start) as u16,
                height: 1,
            });
        }
    }
    rects
}

/// How long after a wheel event the Shell may still report the same notch.
const SHELL_ECHO: Duration = Duration::from_millis(100);

/// The Shell sees wheel events only over its own chrome, where evdev sees them
/// too. Its value is kept otherwise, because it also covers touchpads.
fn merge_scroll(wheel: f32, shell: f32, last_wheel: &mut Option<Instant>, now: Instant) -> f32 {
    if wheel != 0.0 {
        *last_wheel = Some(now);
        wheel
    } else if last_wheel.is_some_and(|at| now.duration_since(at) < SHELL_ECHO) {
        0.0
    } else {
        shell
    }
}

struct GnomeShell {
    conn: zbus::blocking::Connection,
    typing: Typing,
    wheel: Arc<Mutex<f32>>,
    last_wheel: Option<Instant>,
    input_problems: Receiver<String>,
    volume: VolumeWatch,
    hidden: bool,
    shown: bool,
}

impl GnomeShell {
    fn connect() -> Result<Self> {
        let conn = zbus::blocking::Connection::session().context("session D-Bus")?;
        let _: String = gnome_proxy(&conn)?
            .call("Ping", &())
            .context("modcursor GNOME Shell extension is not running. Enable it, then log out and back in on Wayland.")?;
        let typing = Typing::default();
        let wheel = Arc::new(Mutex::new(0.0));
        let input_problems = evdev_input::start(typing.pressed.clone(), wheel.clone());
        Ok(Self {
            conn,
            typing,
            wheel,
            last_wheel: None,
            input_problems,
            volume: VolumeWatch::start(),
            hidden: false,
            shown: false,
        })
    }
}

fn gnome_proxy(conn: &zbus::blocking::Connection) -> Result<zbus::blocking::Proxy<'_>> {
    zbus::blocking::Proxy::new(
        conn,
        "org.modcursor.Gnome",
        "/org/modcursor/Gnome",
        "org.modcursor.Gnome",
    )
    .context("create GNOME overlay proxy")
}

fn is_signature_mismatch(message: &str) -> bool {
    message.to_ascii_lowercase().contains("signature mismatch")
}

fn gnome_extension_version_error(err: &zbus::Error) -> anyhow::Error {
    anyhow!(
        "the installed or loaded GNOME Shell extension does not match this modcursor version \
         (GetPointer D-Bus signature mismatch: {err}). Update the extension by copying the \
         matching gnome/43 or gnome/45/modcursor@desk directory to \
         ~/.local/share/gnome-shell/extensions/modcursor@desk/ (or reinstall modcursor), \
         then log out and back in on Wayland"
    )
}

impl Platform for GnomeShell {
    fn poll(&mut self) -> Result<PointerSample> {
        let proxy = gnome_proxy(&self.conn)?;
        let (x, y, buttons, pressed, scroll): (i32, i32, u32, u32, f64) =
            match proxy.call("GetPointer", &()) {
                Ok(sample) => sample,
                Err(err) if is_signature_mismatch(&format!("{err:#}")) => {
                    return Err(gnome_extension_version_error(&err));
                }
                Err(err) => return Err(err.into()),
            };
        let wheel = std::mem::take(&mut *self.wheel.lock().unwrap());
        let scroll = merge_scroll(wheel, scroll as f32, &mut self.last_wheel, Instant::now());
        Ok(PointerSample {
            x: x as f32,
            y: y as f32,
            buttons: Buttons {
                left: buttons & 1 != 0,
                right: buttons & 2 != 0,
                middle: buttons & 4 != 0,
                left_pressed: pressed & 1 != 0,
                right_pressed: pressed & 2 != 0,
                middle_pressed: pressed & 4 != 0,
            },
            scroll,
        })
    }

    fn set_cursor_hidden(&mut self, hidden: bool) -> Result<()> {
        if hidden == self.hidden {
            return Ok(());
        }
        let proxy = gnome_proxy(&self.conn)?;
        let _: () = proxy.call("SetCursorHidden", &(hidden))?;
        self.hidden = hidden;
        Ok(())
    }

    fn after_present(
        &mut self,
        _window_xid: Option<u32>,
        _rgba: &[u8],
        _w: u32,
        _h: u32,
    ) -> Result<()> {
        Ok(())
    }

    fn screen(&mut self) -> Result<Option<Rect>> {
        let (width, height): (i32, i32) = gnome_proxy(&self.conn)?.call("GetScreen", &()).context(
            "the GNOME Shell extension is out of date: update it, then log out and back in",
        )?;
        Ok(Some(Rect {
            left: 0.0,
            top: 0.0,
            right: width as f32,
            bottom: height as f32,
        }))
    }

    fn present(&mut self, x: i32, y: i32, frame: &tiny_skia::Pixmap) -> Result<()> {
        let png = frame.encode_png().context("encode png")?;
        let proxy = gnome_proxy(&self.conn)?;
        let _: () = proxy.call("Present", &(x, y, png.as_slice()))?;
        self.shown = true;
        Ok(())
    }

    fn hide_overlay(&mut self) -> Result<()> {
        if self.shown {
            let _: () = gnome_proxy(&self.conn)?.call("Hide", &())?;
            self.shown = false;
        }
        Ok(())
    }

    fn uses_shell_overlay(&self) -> bool {
        true
    }

    fn take_volume_changed(&mut self) -> bool {
        self.volume.take()
    }

    fn take_typed(&mut self) -> bool {
        self.typing.take(Instant::now())
    }

    fn check_input(&mut self) -> Result<()> {
        match self.input_problems.try_recv() {
            Ok(problem) => Err(anyhow!(problem)),
            Err(_) => Ok(()),
        }
    }

    fn info(&self) -> SessionInfo {
        SessionInfo {
            backend: "gnome-wayland".into(),
            detail: "GNOME Shell extension overlay via D-Bus".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_dbus_signature_mismatch_errors() {
        assert!(is_signature_mismatch(
            "MethodError: Signature mismatch: got `(iiud)`, expected `(iiuud)`"
        ));
        assert!(!is_signature_mismatch(
            "org.freedesktop.DBus.Error.AccessDenied"
        ));
    }

    #[test]
    fn a_tap_between_polls_keeps_the_press_until_sampled() {
        let buttons = Arc::new(Mutex::new(Buttons::default()));
        let scroll = Arc::new(Mutex::new(0.0));

        apply_button(&buttons, &scroll, 1, true);
        apply_button(&buttons, &scroll, 1, false);

        let sampled = take_button_sample(&buttons);
        assert!(!sampled.left);
        assert!(sampled.left_pressed);
        assert!(!take_button_sample(&buttons).left_pressed);
    }

    #[test]
    fn typing_is_reported_once_per_interval_and_never_late() {
        let mut typing = Typing::default();
        let start = Instant::now();
        let press = |typing: &Typing| typing.pressed.store(true, Ordering::Relaxed);

        press(&typing);
        assert!(typing.take(start));
        press(&typing);
        assert!(!typing.take(start + Duration::from_millis(100)));
        assert!(!typing.take(start + TYPING_INTERVAL));
        press(&typing);
        assert!(typing.take(start + TYPING_INTERVAL));
    }

    #[test]
    fn raw_vertical_scroll_is_normalized_to_up_positive() {
        let event = xinput::RawMotionEvent {
            response_type: 0,
            extension: 0,
            sequence: 0,
            length: 0,
            event_type: 0,
            deviceid: 8,
            time: 0,
            detail: 0,
            sourceid: 8,
            flags: Default::default(),
            valuator_mask: vec![1 << 2],
            axisvalues: vec![xinput::Fp3232 {
                integral: 1,
                frac: 0,
            }],
            axisvalues_raw: vec![],
        };
        let axes = HashMap::from([((8, 2), (true, 1.0))]);
        assert_eq!(raw_scroll_delta(&event, &axes), -1.0);
    }

    #[test]
    fn a_wheel_notch_seen_by_evdev_and_the_shell_counts_once() {
        let mut last = None;
        let start = Instant::now();
        let later = |ms| start + Duration::from_millis(ms);

        assert_eq!(merge_scroll(1.0, 0.0, &mut last, start), 1.0);
        assert_eq!(merge_scroll(0.0, 1.0, &mut last, later(16)), 0.0);
        // A touchpad, which evdev does not read.
        assert_eq!(merge_scroll(0.0, -0.5, &mut last, later(100)), -0.5);
    }

    #[test]
    fn only_real_sinks_count_as_volume_changes() {
        assert!(is_sink_change("Event 'change' on sink #0"));
        assert!(!is_sink_change("Event 'new' on sink-input #12"));
        assert!(!is_sink_change("Event 'change' on sink-input #12"));
    }
}
