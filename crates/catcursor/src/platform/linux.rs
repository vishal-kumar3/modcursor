use super::{Platform, PointerSample, SessionInfo};
use anyhow::{anyhow, bail, Context, Result};
use catcursor_core::Buttons;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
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
    bail!("no graphical session found (need X11 DISPLAY, or GNOME Wayland with the catcursor extension)");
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
         GNOME: install and enable the catcursor GNOME Shell extension, then log out and back in.\n\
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
                eprintln!("catcursor: volume reactions disabled ({err:#})");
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

struct X11Backend {
    conn: RustConnection,
    root: Window,
    hidden: bool,
    buttons: Arc<Mutex<Buttons>>,
    scroll: Arc<Mutex<f32>>,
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
        spawn_xi2(buttons.clone(), scroll.clone());
        // Probe pointer once so we fail early on a dead XWayland.
        let _ = conn.query_pointer(root)?.reply().context("XQueryPointer")?;
        Ok(Self {
            conn,
            root,
            hidden: false,
            buttons,
            scroll,
            volume: VolumeWatch::start(),
        })
    }
}

fn spawn_xi2(buttons: Arc<Mutex<Buttons>>, scroll: Arc<Mutex<f32>>) {
    thread::spawn(move || {
        let unavailable = |why: &str| {
            eprintln!("catcursor: click and scroll reactions unavailable: {why}");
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
        let mask = xinput::XIEventMask::RAW_BUTTON_PRESS | xinput::XIEventMask::RAW_BUTTON_RELEASE;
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
            let Ok(event) = conn.wait_for_event() else {
                break;
            };
            match event {
                Event::XinputRawButtonPress(ev) => apply_button(&buttons, &scroll, ev.detail, true),
                Event::XinputRawButtonRelease(ev) => {
                    apply_button(&buttons, &scroll, ev.detail, false)
                }
                _ => {}
            }
        }
    });
}

fn apply_button(buttons: &Arc<Mutex<Buttons>>, scroll: &Arc<Mutex<f32>>, detail: u32, down: bool) {
    match detail {
        1 => buttons.lock().unwrap().left = down,
        2 => buttons.lock().unwrap().middle = down,
        3 => buttons.lock().unwrap().right = down,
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
        let buttons = *self.buttons.lock().unwrap();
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

    fn info(&self) -> SessionInfo {
        SessionInfo {
            backend: "x11".into(),
            detail: "XQueryPointer + XI2 + XShape overlay".into(),
        }
    }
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

struct GnomeShell {
    conn: zbus::blocking::Connection,
    volume: VolumeWatch,
    hidden: bool,
    shown: bool,
}

impl GnomeShell {
    fn connect() -> Result<Self> {
        let conn = zbus::blocking::Connection::session().context("session D-Bus")?;
        let _: String = gnome_proxy(&conn)?
            .call("Ping", &())
            .context("catcursor GNOME Shell extension is not running. Enable it, then log out and back in on Wayland.")?;
        Ok(Self {
            conn,
            volume: VolumeWatch::start(),
            hidden: false,
            shown: false,
        })
    }
}

fn gnome_proxy(conn: &zbus::blocking::Connection) -> Result<zbus::blocking::Proxy<'_>> {
    zbus::blocking::Proxy::new(
        conn,
        "org.catcursor.Gnome",
        "/org/catcursor/Gnome",
        "org.catcursor.Gnome",
    )
    .context("create GNOME overlay proxy")
}

impl Platform for GnomeShell {
    fn poll(&mut self) -> Result<PointerSample> {
        let proxy = gnome_proxy(&self.conn)?;
        let (x, y, buttons, scroll): (i32, i32, u32, f64) = proxy.call("GetPointer", &())?;
        Ok(PointerSample {
            x: x as f32,
            y: y as f32,
            buttons: Buttons {
                left: buttons & 1 != 0,
                right: buttons & 2 != 0,
                middle: buttons & 4 != 0,
            },
            scroll: scroll as f32,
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

    fn present_png(&mut self, x: i32, y: i32, png: &[u8]) -> Result<()> {
        let proxy = gnome_proxy(&self.conn)?;
        let _: () = proxy.call("Present", &(x, y, png))?;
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
    fn only_real_sinks_count_as_volume_changes() {
        assert!(is_sink_change("Event 'change' on sink #0"));
        assert!(!is_sink_change("Event 'new' on sink-input #12"));
        assert!(!is_sink_change("Event 'change' on sink-input #12"));
    }
}
