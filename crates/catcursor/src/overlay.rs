use crate::audio::Audio;
use crate::cli::RunOpts;
use crate::config::Config;
use crate::ipc::{self, IpcRequest};
use crate::platform::{self, Platform};
use crate::tray;
use anyhow::Result;
use catcursor_core::{render, CatBrain, ExternalEvent, Frame, Input, Settings, CANVAS};
use std::collections::HashSet;
use std::fmt::Display;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// How often a shell overlay is asked for the screen size.
const SCREEN_EVERY: Duration = Duration::from_secs(2);

/// The config file with the command line, which wins over it.
struct Live {
    config: Config,
    scale: Option<f32>,
    mute: bool,
    replace_cursor: bool,
    model: Option<String>,
}

/// The model to load, `None` for the 2D cat.
fn model_id(id: &str) -> Option<&str> {
    Some(id).filter(|id| !matches!(*id, "" | "none"))
}

impl Live {
    fn replace_cursor(&self) -> bool {
        self.replace_cursor || self.config.settings.replace_cursor
    }

    /// Apply a saved change to the running cat.
    fn refresh(&mut self, brain: &mut CatBrain, renderer: &mut CatRenderer) {
        match self.config.poll() {
            None => {}
            Some(Err(error)) => eprintln!("catcursor: keeping the previous settings: {error:#}"),
            Some(Ok(old)) => {
                let new = &self.config.settings;
                // Only what changed, so `catcursor scale` and `sound` are not undone.
                if new.scale != old.scale && self.scale.is_none() {
                    brain.scale = new.scale;
                }
                if new.sound != old.sound && !self.mute {
                    brain.sound_on = new.sound;
                }
                if new.model != old.model && self.model.is_none() {
                    match CatRenderer::load(model_id(&new.model)) {
                        Ok(loaded) => {
                            *renderer = loaded;
                            renderer.embody(brain);
                        }
                        Err(error) => eprintln!("catcursor: keeping the previous model: {error:#}"),
                    }
                }
                configure(brain, renderer, new);
            }
        }
    }
}

fn configure(brain: &mut CatBrain, renderer: &mut CatRenderer, settings: &Settings) {
    brain.set_settings(settings.clone());
    if let CatRenderer::Model(model) = renderer {
        model.configure(settings);
    }
}

/// Where the window's centre goes relative to the frame, so that the middle of the model is
/// on it: its beak when the pet stands in for the pointer, or on the clicked point at the
/// peak of a strike.
fn model_placement(
    frame: &Frame,
    scale: f32,
    points: crate::model::Points,
    replace_cursor: bool,
) -> (f32, f32) {
    let half = CANVAS as f32 / 2.0;
    let from_centre = |(x, y): (f32, f32)| ((x - half) * scale, (y - half) * scale);
    let anchor = from_centre(if replace_cursor {
        points.rest_beak
    } else {
        points.centre
    });
    let mut offset = (-anchor.0, -anchor.1);
    if let Some(strike) = frame.strike {
        let beak = from_centre(points.strike_beak);
        offset.0 += (strike.x - beak.0 - frame.x - offset.0) * strike.weight;
        offset.1 += (strike.y - beak.1 - frame.y - offset.1) * strike.weight;
    }
    offset
}

enum CatRenderer {
    Vector,
    Model(Box<crate::model::ModelRenderer>),
}

impl CatRenderer {
    fn load(model: Option<&str>) -> Result<Self> {
        match model {
            None => Ok(Self::Vector),
            Some(id) => Ok(Self::Model(Box::new(crate::model::ModelRenderer::load(
                id,
            )?))),
        }
    }

    fn embody(&self, brain: &mut CatBrain) {
        match self {
            Self::Vector => brain.clear_body(),
            Self::Model(model) => brain.set_body(model.radius()),
        }
    }

    /// The picture, and where its centre goes relative to the frame.
    fn render(
        &mut self,
        frame: &Frame,
        scale: f32,
        dt: f32,
        replace_cursor: bool,
    ) -> Result<(Pixmap, (f32, f32))> {
        match self {
            // The 2D cat keeps its own follow offset.
            Self::Vector => Ok((render(frame, scale), (0.0, 0.0))),
            Self::Model(model) => {
                let pixmap = model.render(frame, scale, dt)?;
                let offset = model_placement(frame, scale, model.points(), replace_cursor);
                Ok((pixmap, offset))
            }
        }
    }
}

pub fn run(opts: RunOpts) -> Result<()> {
    let live = Live {
        config: Config::load()?,
        scale: opts.scale,
        mute: opts.mute,
        replace_cursor: opts.replace_cursor,
        model: opts.model,
    };
    let settings = &live.config.settings;
    let mut platform = platform::open(&opts.backend)?;
    let model = live.model.as_deref().unwrap_or(&settings.model);
    let mut renderer = CatRenderer::load(model_id(model))?;
    let info = platform.info();
    eprintln!("catcursor: backend {} ({})", info.backend, info.detail);

    let ipc_rx = ipc::spawn_server()?;
    let (tray_tx, tray_rx) = mpsc::channel();
    tray::spawn(tray_tx);

    let mut brain = CatBrain::new(opts.scale.unwrap_or(settings.scale));
    brain.sound_on = !opts.mute && settings.sound;
    configure(&mut brain, &mut renderer, settings);
    renderer.embody(&mut brain);
    if opts.paused {
        brain.tick(&Input {
            pointer_x: 0.0,
            pointer_y: 0.0,
            buttons: Default::default(),
            scroll: 0.0,
            dt: 0.0,
            time: 0.0,
            replace_cursor: live.replace_cursor(),
            events: vec![ExternalEvent::Pause],
        });
    }
    if live.replace_cursor() && !opts.paused {
        platform.set_cursor_hidden(true)?;
    }

    let audio = Audio::new();
    let result = if platform.uses_shell_overlay() {
        shell_loop(
            &mut *platform,
            &mut brain,
            &mut renderer,
            live,
            ipc_rx,
            tray_rx,
            audio,
        )
    } else {
        x11_loop(
            &mut *platform,
            &mut brain,
            &mut renderer,
            live,
            ipc_rx,
            tray_rx,
            audio,
        )
    };
    ipc::remove_socket();
    result
}

/// For backends that draw the overlay themselves: the GNOME Shell and Windows.
fn shell_loop(
    platform: &mut dyn Platform,
    brain: &mut CatBrain,
    renderer: &mut CatRenderer,
    mut live: Live,
    ipc_rx: Receiver<IpcRequest>,
    tray_rx: Receiver<String>,
    audio: Audio,
) -> Result<()> {
    let start = Instant::now();
    let mut last = Instant::now();
    let mut warnings = Warnings::default();
    let mut screen_asked: Option<Instant> = None;
    loop {
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32();
        last = now;
        live.refresh(brain, renderer);
        let replace_cursor = live.replace_cursor();
        if screen_asked.is_none_or(|at| now.duration_since(at) >= SCREEN_EVERY) {
            screen_asked = Some(now);
            match platform.screen() {
                Ok(screen) => brain.set_screen(screen),
                Err(err) => warnings.check("reading the screen size", Err(err)),
            }
        }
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
        warnings.check("reading input or volume", platform.check_input());
        let frame = brain.tick(&Input {
            pointer_x: sample.x,
            pointer_y: sample.y,
            buttons: sample.buttons,
            scroll: sample.scroll,
            dt,
            time: start.elapsed().as_secs_f32(),
            replace_cursor,
            events,
        });
        if let Some(cue) = frame.sound {
            audio.play(cue, live.config.settings.sound_volume);
        }
        if brain.wants_quit() {
            warnings.check("hiding the cat", platform.hide_overlay());
            platform.set_cursor_hidden(false)?;
            break;
        }
        warnings.check(
            "toggling the system pointer",
            platform.set_cursor_hidden(replace_cursor && !frame.paused),
        );
        if frame.paused {
            warnings.check("hiding the cat", platform.hide_overlay());
        } else {
            let (pixmap, offset) = match renderer.render(&frame, brain.scale, dt, replace_cursor) {
                Ok(rendered) => rendered,
                Err(err) => {
                    warnings.check("hiding the cat", platform.hide_overlay());
                    warnings.check(
                        "restoring the system pointer",
                        platform.set_cursor_hidden(false),
                    );
                    return Err(err);
                }
            };
            let size = pixmap.width() as i32;
            platform.present(
                (frame.x + offset.0).round() as i32 - size / 2,
                (frame.y + offset.1).round() as i32 - size / 2,
                &pixmap,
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
    live: Live,
    ipc_rx: Receiver<IpcRequest>,
    tray_rx: Receiver<String>,
    audio: Audio,
) -> Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::num::NonZeroU32;
    use std::rc::Rc;
    use winit::application::ApplicationHandler;
    use winit::dpi::{PhysicalPosition, PhysicalSize};
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::platform::x11::WindowAttributesExtX11;
    use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

    use catcursor_core::Rect;

    struct App<'a> {
        platform: &'a mut dyn Platform,
        brain: &'a mut CatBrain,
        renderer: &'a mut CatRenderer,
        live: Live,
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
            // Resized to each picture afterwards.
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
            self.live.refresh(self.brain, self.renderer);
            let replace_cursor = self.live.replace_cursor();
            self.brain.set_screen(
                event_loop
                    .available_monitors()
                    .map(|monitor| {
                        let (at, size) = (monitor.position(), monitor.size());
                        Rect {
                            left: at.x as f32,
                            top: at.y as f32,
                            right: at.x as f32 + size.width as f32,
                            bottom: at.y as f32 + size.height as f32,
                        }
                    })
                    .reduce(|a, b| Rect {
                        left: a.left.min(b.left),
                        top: a.top.min(b.top),
                        right: a.right.max(b.right),
                        bottom: a.bottom.max(b.bottom),
                    }),
            );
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
                replace_cursor,
                events,
            });
            if let Some(cue) = frame.sound {
                self.audio.play(cue, self.live.config.settings.sound_volume);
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
                    .set_cursor_hidden(replace_cursor && !frame.paused),
            );
            if frame.paused {
                window.set_visible(false);
            } else {
                let (pixmap, offset) =
                    match self
                        .renderer
                        .render(&frame, self.brain.scale, dt, replace_cursor)
                    {
                        Ok(rendered) => rendered,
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
                    (frame.x + offset.0).round() as i32 - w as i32 / 2,
                    (frame.y + offset.1).round() as i32 - h as i32 / 2,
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
        live,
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
    _live: Live,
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
        if line == "settings" {
            if let Err(error) = open_settings() {
                eprintln!("catcursor: opening the settings window failed: {error:#}");
            }
        } else if line == "sound-toggle" {
            events.push(ExternalEvent::Sound(!brain.sound_on));
        } else if let Ok(ev) = ipc::parse_line(&line) {
            events.push(ev);
        }
    }
    events
}

/// The settings window runs in its own process, with its own event loop.
fn open_settings() -> std::io::Result<()> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command.arg("settings");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console for the child.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::model_placement;
    use crate::model::Points;
    use catcursor_core::{brain::Pose, Frame, State, Strike, CANVAS};

    #[test]
    fn the_window_puts_the_body_or_the_beak_where_the_frame_says() {
        let scale = 2.0;
        let points = Points {
            centre: (90.0, 110.0),
            rest_beak: (130.0, 100.0),
            strike_beak: (150.0, 140.0),
        };
        let mut frame = Frame {
            x: 500.0,
            y: 300.0,
            pose: Pose::default(),
            state: State::Idle,
            sound: None,
            paused: false,
            aim: None,
            strike: None,
            ball: None,
        };
        let on_screen = |frame: &Frame, replace: bool, (x, y): (f32, f32)| {
            let (dx, dy) = model_placement(frame, scale, points, replace);
            let half = CANVAS as f32 / 2.0;
            (
                frame.x + dx + (x - half) * scale,
                frame.y + dy + (y - half) * scale,
            )
        };
        assert_eq!(on_screen(&frame, false, points.centre), (500.0, 300.0));
        assert_eq!(on_screen(&frame, true, points.rest_beak), (500.0, 300.0));
        frame.strike = Some(Strike {
            x: 700.0,
            y: 250.0,
            weight: 1.0,
        });
        for replace in [false, true] {
            assert_eq!(
                on_screen(&frame, replace, points.strike_beak),
                (700.0, 250.0)
            );
        }
    }
}
