use crate::audio::Audio;
use crate::cli::RunOpts;
use crate::ipc::{self, IpcRequest};
use crate::platform::{self, Platform};
use crate::tray;
use anyhow::{Context, Result};
use catcursor_core::{brain::FOLLOW_OFFSET, render, CatBrain, ExternalEvent, Frame, Input, CANVAS};
use std::collections::HashSet;
use std::fmt::Display;
use std::num::NonZeroU32;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// How the window is placed: its centre relative to the frame, and the way a 3D cat looks.
#[derive(Clone, Copy, Debug, Default)]
struct Placement {
    dx: f32,
    dy: f32,
    faces_left: Option<bool>,
}

/// Put the beak target on the pointer: `peck` is the canvas point (facing right) the beak
/// strikes at the peak of a left click. The cat sits to the right of the pointer looking left
/// at it, or mirrored where the window would leave `screen` (left, right) on that side.
fn model_placement(
    frame: &Frame,
    scale: f32,
    peck: (f32, f32),
    replace_cursor: bool,
    screen: Option<(f32, f32)>,
) -> Placement {
    // With the pointer hidden the cat stands in for it, so it stays on the hotspot.
    if replace_cursor {
        return Placement::default();
    }
    let centre = CANVAS as f32 / 2.0;
    // `frame` trails `pointer + FOLLOW_OFFSET`; undo that and keep the lag.
    let follow = (FOLLOW_OFFSET.0 * scale, FOLLOW_OFFSET.1 * scale);
    let reach = (peck.0 - centre) * scale;
    let faces_left =
        screen.is_none_or(|(_, right)| frame.x - follow.0 + reach + centre * scale <= right);
    Placement {
        dx: if faces_left { reach } else { -reach } - follow.0,
        dy: (centre - peck.1) * scale - follow.1,
        faces_left: Some(faces_left),
    }
}

enum CatRenderer {
    Vector,
    #[cfg(target_os = "linux")]
    Model(Box<crate::model::ModelRenderer>),
}

impl CatRenderer {
    fn load(model: Option<&str>) -> Result<Self> {
        match model {
            None => Ok(Self::Vector),
            Some(id) => {
                #[cfg(target_os = "linux")]
                {
                    Ok(Self::Model(Box::new(crate::model::ModelRenderer::load(
                        id,
                    )?)))
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let _ = id;
                    anyhow::bail!("3D models are only supported on Linux")
                }
            }
        }
    }

    /// The 2D cat keeps its own follow offset; only the 3D model is aimed at the pointer.
    fn placement(
        &self,
        frame: &Frame,
        scale: f32,
        replace_cursor: bool,
        screen: Option<(f32, f32)>,
    ) -> Placement {
        match self {
            Self::Vector => Placement::default(),
            #[cfg(target_os = "linux")]
            Self::Model(model) => {
                model_placement(frame, scale, model.peck_point(), replace_cursor, screen)
            }
        }
    }

    fn render(
        &mut self,
        frame: &Frame,
        scale: f32,
        dt: f32,
        placement: Placement,
    ) -> Result<Pixmap> {
        match self {
            Self::Vector => Ok(render(frame, scale)),
            #[cfg(target_os = "linux")]
            Self::Model(model) => {
                model.face_pointer(placement.faces_left);
                model.render(frame, scale, dt)
            }
        }
    }
}

pub fn run(opts: RunOpts) -> Result<()> {
    let mut platform = platform::open(&opts.backend)?;
    let mut renderer = CatRenderer::load(opts.model.as_deref())?;
    let info = platform.info();
    eprintln!("catcursor: backend {} ({})", info.backend, info.detail);

    let ipc_rx = ipc::spawn_server()?;
    let (tray_tx, tray_rx) = mpsc::channel();
    tray::spawn(tray_tx);

    let mut brain = CatBrain::new(opts.scale);
    brain.sound_on = !opts.mute;
    if opts.paused {
        brain.tick(&Input {
            pointer_x: 0.0,
            pointer_y: 0.0,
            buttons: Default::default(),
            scroll: 0.0,
            dt: 0.0,
            time: 0.0,
            replace_cursor: opts.replace_cursor,
            events: vec![ExternalEvent::Pause],
        });
    }
    if opts.replace_cursor && !opts.paused {
        platform.set_cursor_hidden(true)?;
    }

    let audio = Audio::new();
    let result = if platform.uses_shell_overlay() {
        gnome_loop(
            &mut *platform,
            &mut brain,
            &mut renderer,
            &opts,
            ipc_rx,
            tray_rx,
            audio,
        )
    } else {
        x11_loop(
            &mut *platform,
            &mut brain,
            &mut renderer,
            &opts,
            ipc_rx,
            tray_rx,
            audio,
        )
    };
    ipc::remove_socket();
    result
}

fn gnome_loop(
    platform: &mut dyn Platform,
    brain: &mut CatBrain,
    renderer: &mut CatRenderer,
    opts: &RunOpts,
    ipc_rx: Receiver<IpcRequest>,
    tray_rx: Receiver<String>,
    audio: Audio,
) -> Result<()> {
    let start = Instant::now();
    let mut last = Instant::now();
    let mut warnings = Warnings::default();
    loop {
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32();
        last = now;
        let sample = match platform.poll() {
            Ok(sample) => sample,
            Err(err) => {
                warnings.check("hiding the cat", platform.hide_overlay());
                warnings.check(
                    "restoring the system pointer",
                    platform.set_cursor_hidden(false),
                );
                return Err(err);
            }
        };
        let mut events = drain_events(&ipc_rx, &tray_rx, brain);
        // A volume change must not wake a paused cat.
        if platform.take_volume_changed() && !brain.paused() {
            events.push(ExternalEvent::React("volume".into()));
        }
        if platform.take_typed() && !brain.paused() {
            events.push(ExternalEvent::React("typing".into()));
        }
        warnings.check("reading typing and scroll input", platform.check_input());
        let frame = brain.tick(&Input {
            pointer_x: sample.x,
            pointer_y: sample.y,
            buttons: sample.buttons,
            scroll: sample.scroll,
            dt,
            time: start.elapsed().as_secs_f32(),
            replace_cursor: opts.replace_cursor,
            events,
        });
        if let Some(cue) = frame.sound {
            audio.play(cue);
        }
        if brain.wants_quit() {
            warnings.check("hiding the cat", platform.hide_overlay());
            platform.set_cursor_hidden(false)?;
            break;
        }
        warnings.check(
            "toggling the system pointer",
            platform.set_cursor_hidden(opts.replace_cursor && !frame.paused),
        );
        if frame.paused {
            warnings.check("hiding the cat", platform.hide_overlay());
        } else {
            // The shell reports no screen size, so the model cannot swap sides at its edges.
            let placement = renderer.placement(&frame, brain.scale, opts.replace_cursor, None);
            let pixmap = match renderer.render(&frame, brain.scale, dt, placement) {
                Ok(pixmap) => pixmap,
                Err(err) => {
                    warnings.check("hiding the cat", platform.hide_overlay());
                    warnings.check(
                        "restoring the system pointer",
                        platform.set_cursor_hidden(false),
                    );
                    return Err(err);
                }
            };
            let png = pixmap.encode_png().context("encode png")?;
            let size = pixmap.width() as i32;
            platform.present_png(
                (frame.x + placement.dx).round() as i32 - size / 2,
                (frame.y + placement.dy).round() as i32 - size / 2,
                &png,
            )?;
        }
        let sleep = if frame.paused || frame.state == catcursor_core::State::Sleep {
            Duration::from_millis(80)
        } else {
            Duration::from_millis(16)
        };
        std::thread::sleep(sleep);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn x11_loop(
    platform: &mut dyn Platform,
    brain: &mut CatBrain,
    renderer: &mut CatRenderer,
    opts: &RunOpts,
    ipc_rx: Receiver<IpcRequest>,
    tray_rx: Receiver<String>,
    audio: Audio,
) -> Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::rc::Rc;
    use winit::application::ApplicationHandler;
    use winit::dpi::{PhysicalPosition, PhysicalSize};
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::platform::x11::WindowAttributesExtX11;
    use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

    struct App<'a> {
        platform: &'a mut dyn Platform,
        brain: &'a mut CatBrain,
        renderer: &'a mut CatRenderer,
        opts: &'a RunOpts,
        ipc_rx: Receiver<IpcRequest>,
        tray_rx: Receiver<String>,
        audio: Audio,
        window: Option<Rc<Window>>,
        surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
        context: Option<softbuffer::Context<Rc<Window>>>,
        start: Instant,
        last: Instant,
        next_tick: Instant,
        xid: Option<u32>,
        warnings: Warnings,
        error: Option<anyhow::Error>,
    }

    impl ApplicationHandler for App<'_> {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let size = ((CANVAS as f32) * self.brain.scale).round() as u32;
            let attrs = WindowAttributes::default()
                .with_title("catcursor")
                .with_visible(false)
                .with_decorations(false)
                // The X Shape mask provides transparency. An ARGB visual would
                // be invisible under a compositor, as softbuffer sets no alpha.
                .with_transparent(false)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_inner_size(PhysicalSize::new(size, size))
                .with_resizable(false)
                .with_override_redirect(true)
                .with_x11_window_type(vec![winit::platform::x11::WindowType::Tooltip]);
            let window = Rc::new(event_loop.create_window(attrs).expect("window"));
            self.warnings
                .check("click-through setup", window.set_cursor_hittest(false));
            window.set_outer_position(PhysicalPosition::new(0, 0));
            self.xid = window_xid(&window);
            let context = softbuffer::Context::new(window.clone()).expect("softbuffer context");
            let surface =
                softbuffer::Surface::new(&context, window.clone()).expect("softbuffer surface");
            self.context = Some(context);
            self.surface = Some(surface);
            self.window = Some(window);
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            _id: WindowId,
            event: WindowEvent,
        ) {
            if matches!(event, WindowEvent::CloseRequested) {
                event_loop.exit();
            }
        }

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            let Some(window) = self.window.clone() else {
                return;
            };
            let now = Instant::now();
            // X events wake the loop early; only tick when a frame is due.
            if now < self.next_tick {
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
                return;
            }
            let dt = now.duration_since(self.last).as_secs_f32();
            self.last = now;
            let sample = match self.platform.poll() {
                Ok(s) => s,
                Err(err) => {
                    self.error = Some(err.context("pointer poll failed"));
                    event_loop.exit();
                    return;
                }
            };
            let mut events = drain_events(&self.ipc_rx, &self.tray_rx, self.brain);
            // A volume change must not wake a paused cat.
            if self.platform.take_volume_changed() && !self.brain.paused() {
                events.push(ExternalEvent::React("volume".into()));
            }
            if self.platform.take_typed() && !self.brain.paused() {
                events.push(ExternalEvent::React("typing".into()));
            }
            let frame = self.brain.tick(&Input {
                pointer_x: sample.x,
                pointer_y: sample.y,
                buttons: sample.buttons,
                scroll: sample.scroll,
                dt,
                time: self.start.elapsed().as_secs_f32(),
                replace_cursor: self.opts.replace_cursor,
                events,
            });
            if let Some(cue) = frame.sound {
                self.audio.play(cue);
            }
            if self.brain.wants_quit() {
                self.warnings.check(
                    "restoring the system pointer",
                    self.platform.set_cursor_hidden(false),
                );
                event_loop.exit();
                return;
            }
            self.warnings.check(
                "toggling the system pointer",
                self.platform
                    .set_cursor_hidden(self.opts.replace_cursor && !frame.paused),
            );
            if frame.paused {
                window.set_visible(false);
            } else {
                let screen = event_loop
                    .available_monitors()
                    .map(|m| {
                        let left = m.position().x as f32;
                        (left, left + m.size().width as f32)
                    })
                    .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
                let placement = self.renderer.placement(
                    &frame,
                    self.brain.scale,
                    self.opts.replace_cursor,
                    screen,
                );
                let pixmap = match self
                    .renderer
                    .render(&frame, self.brain.scale, dt, placement)
                {
                    Ok(pixmap) => pixmap,
                    Err(err) => {
                        self.warnings.check(
                            "restoring the system pointer",
                            self.platform.set_cursor_hidden(false),
                        );
                        window.set_visible(false);
                        self.error = Some(err);
                        event_loop.exit();
                        return;
                    }
                };
                window.set_visible(true);
                let w = pixmap.width();
                let h = pixmap.height();
                let _ = window.request_inner_size(PhysicalSize::new(w, h));
                window.set_outer_position(PhysicalPosition::new(
                    (frame.x + placement.dx).round() as i32 - w as i32 / 2,
                    (frame.y + placement.dy).round() as i32 - h as i32 / 2,
                ));
                if let Some(surface) = self.surface.as_mut() {
                    let drawn = surface
                        .resize(NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap())
                        .and_then(|()| {
                            let mut buf = surface.buffer_mut()?;
                            for (i, chunk) in pixmap.data().chunks_exact(4).enumerate() {
                                let r = chunk[0] as u32;
                                let g = chunk[1] as u32;
                                let b = chunk[2] as u32;
                                buf[i] = b | (g << 8) | (r << 16);
                            }
                            buf.present()
                        });
                    self.warnings.check("drawing the cat", drawn);
                }
                self.warnings.check(
                    "shaping the overlay window",
                    self.platform.after_present(self.xid, pixmap.data(), w, h),
                );
                self.warnings
                    .check("click-through setup", window.set_cursor_hittest(false));
            }
            let wait = if frame.paused || frame.state == catcursor_core::State::Sleep {
                Duration::from_millis(80)
            } else {
                Duration::from_millis(16)
            };
            self.next_tick = now + wait;
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
        }
    }

    fn window_xid(window: &Window) -> Option<u32> {
        let handle = window.window_handle().ok()?;
        match handle.as_raw() {
            RawWindowHandle::Xlib(h) => Some(h.window as u32),
            RawWindowHandle::Xcb(h) => Some(h.window.get()),
            _ => None,
        }
    }

    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now()));
    let mut app = App {
        platform,
        brain,
        renderer,
        opts,
        ipc_rx,
        tray_rx,
        audio,
        window: None,
        surface: None,
        context: None,
        start: Instant::now(),
        last: Instant::now(),
        next_tick: Instant::now(),
        xid: None,
        warnings: Warnings::default(),
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

#[cfg(not(target_os = "linux"))]
fn x11_loop(
    _platform: &mut dyn Platform,
    _brain: &mut CatBrain,
    _renderer: &mut CatRenderer,
    _opts: &RunOpts,
    _ipc_rx: Receiver<IpcRequest>,
    _tray_rx: Receiver<String>,
    _audio: Audio,
) -> Result<()> {
    anyhow::bail!("native overlay is only implemented on Linux X11 in this build");
}

fn drain_events(
    ipc_rx: &Receiver<IpcRequest>,
    tray_rx: &Receiver<String>,
    brain: &mut CatBrain,
) -> Vec<ExternalEvent> {
    let mut events = Vec::new();
    while let Ok(req) = ipc_rx.try_recv() {
        if req.line == "status" {
            let _ = req.reply.send(format!(
                "ok state={} paused={} sound={} scale={:.2}",
                brain.state().as_str(),
                brain.paused(),
                brain.sound_on,
                brain.scale
            ));
            continue;
        }
        if req.line == "sound-toggle" || req.line == "sound toggle" {
            events.push(ExternalEvent::Sound(!brain.sound_on));
            let _ = req.reply.send("ok".into());
            continue;
        }
        match ipc::parse_line(&req.line) {
            Ok(ev) => {
                let quit = matches!(ev, ExternalEvent::Quit);
                events.push(ev);
                let _ = req.reply.send("ok".into());
                if quit {
                    break;
                }
            }
            Err(err) => {
                let _ = req.reply.send(format!("error {err}"));
            }
        }
    }
    while let Ok(line) = tray_rx.try_recv() {
        if line == "sound-toggle" {
            events.push(ExternalEvent::Sound(!brain.sound_on));
        } else if let Ok(ev) = ipc::parse_line(&line) {
            events.push(ev);
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Move the pointer to `to`, let the cat settle, and return where on screen the beak
    /// target of the placed window is, and whether the cat looks left.
    fn settled_beak(brain: &mut CatBrain, to: (f32, f32), peck: (f32, f32)) -> (f32, f32, bool) {
        let mut frame = None;
        for i in 0..200 {
            frame = Some(brain.tick(&Input {
                pointer_x: to.0,
                pointer_y: to.1,
                buttons: Default::default(),
                scroll: 0.0,
                dt: 0.016,
                time: i as f32 * 0.016,
                replace_cursor: false,
                events: Vec::new(),
            }));
        }
        let frame = frame.unwrap();
        let place = model_placement(&frame, brain.scale, peck, false, Some((0.0, 2000.0)));
        let left = place.faces_left.unwrap();
        let x = if left { CANVAS as f32 - peck.0 } else { peck.0 };
        let half = CANVAS as f32 / 2.0;
        (
            frame.x + place.dx + (x - half) * brain.scale,
            frame.y + place.dy + (peck.1 - half) * brain.scale,
            left,
        )
    }

    #[test]
    fn model_beak_target_is_on_the_pointer_from_either_side() {
        let mut brain = CatBrain::new(2.0);
        let peck = (120.0, 130.0);
        // Room on the right: sit there looking left. No room: mirror.
        for (to, faces_left) in [((500.0, 300.0), true), ((1990.0, 700.0), false)] {
            let (x, y, left) = settled_beak(&mut brain, to, peck);
            assert_eq!(left, faces_left);
            assert!((x - to.0).abs() < 1.0 && (y - to.1).abs() < 1.0, "{x},{y}");
        }
    }
}

/// Report each distinct overlay failure once instead of once per frame.
#[derive(Default)]
struct Warnings(HashSet<String>);

impl Warnings {
    fn check<E: Display>(&mut self, what: &str, result: Result<(), E>) {
        if let Err(err) = result {
            let message = format!("{what} failed: {err:#}");
            if self.0.insert(message.clone()) {
                eprintln!("catcursor: {message}");
            }
        }
    }
}
