mod cursor;
mod input;
mod layered;
mod logic;
mod volume;
mod window;

use super::{Platform, PointerSample, SessionInfo};
use anyhow::{bail, Context, Result};
use modcursor_core::{Buttons, Rect};
use std::sync::atomic::Ordering;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE, POINT,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, GetThreadDpiAwarenessContext, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

pub fn open(backend: &str) -> Result<Box<dyn Platform>> {
    if !matches!(backend, "auto" | "windows") {
        bail!("backend '{backend}' is not available on Windows (use auto or windows)");
    }
    // Before any window or coordinate, so that everything is in physical pixels.
    set_dpi_aware()?;
    // Before the startup restore, which would otherwise unhide another instance's pointer.
    let instance = Instance::claim()?;
    cursor::install_hooks()?;
    // A previous run may have died with the pointer hidden. If cursors cannot be restored,
    // run on but never hide them.
    let unrestorable = cursor::restore().err().map(|error| {
        eprintln!("modcursor: {error:#}; hiding the system pointer is disabled");
        format!("not hiding the pointer, it could not be brought back: {error:#}")
    });
    Ok(Box::new(WindowsBackend {
        cursor: cursor::Cursor::new(unrestorable),
        overlay: layered::Overlay::new()?,
        _input: input::RawInput::new()?,
        volume: volume::VolumeWatch::start()?,
        typing: logic::Throttle::default(),
        position: (0, 0),
        desktop_away: false,
        problem: None,
        _instance: instance,
    }))
}

fn set_dpi_aware() -> Result<()> {
    // SAFETY: no pointers involved.
    unsafe {
        if let Err(err) = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        {
            // It can only be set once, for instance by a manifest.
            let already = AreDpiAwarenessContextsEqual(
                GetThreadDpiAwarenessContext(),
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
            if !already.as_bool() {
                return Err(err).context("become per-monitor DPI aware");
            }
        }
    }
    Ok(())
}

/// A named mutex held while this process may own the system cursors.
struct Instance(HANDLE);

impl Instance {
    fn claim() -> Result<Self> {
        // SAFETY: the name is a static string; GetLastError directly follows.
        unsafe {
            let handle = CreateMutexW(None, false, w!("Local\\modcursor-overlay"))
                .context("check for another modcursor")?;
            let existed = GetLastError() == ERROR_ALREADY_EXISTS;
            let instance = Self(handle);
            if existed {
                bail!("another modcursor is already running");
            }
            Ok(instance)
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        if let Err(err) = unsafe { CloseHandle(self.0) } {
            eprintln!("modcursor: close the instance mutex: {err}");
        }
    }
}

struct WindowsBackend {
    // First, so the pointer is restored before anything else is torn down.
    cursor: cursor::Cursor,
    overlay: layered::Overlay,
    _input: input::RawInput,
    volume: volume::VolumeWatch,
    typing: logic::Throttle,
    position: (i32, i32),
    /// The lock screen or a UAC prompt has the input desktop.
    desktop_away: bool,
    problem: Option<String>,
    _instance: Instance,
}

fn held(key: u16) -> bool {
    // SAFETY: no pointers. Only ever asked about mouse buttons.
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

impl Platform for WindowsBackend {
    fn poll(&mut self) -> Result<PointerSample> {
        window::pump_messages();
        if layered::CLOSE_REQUESTED.load(Ordering::Relaxed) {
            bail!("the overlay window was asked to close");
        }
        let mut point = POINT::default();
        // SAFETY: `point` is valid for the call.
        match unsafe { GetCursorPos(&mut point) } {
            Ok(()) => {
                self.position = (point.x, point.y);
                self.desktop_away = false;
            }
            // Expected on the secure desktop; quitting on every screen lock would be wrong.
            Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                if !self.desktop_away {
                    self.problem = Some(format!("the desktop is locked or protected: {err}"));
                }
                self.desktop_away = true;
            }
            Err(err) => return Err(err).context("GetCursorPos"),
        }
        // SAFETY: no pointers.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let down = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(|key| held(key.0));
        let (mut buttons, mut scroll) = input::with_seen(|seen| seen.mouse.take(down, swapped));
        if self.desktop_away {
            (buttons, scroll) = (Buttons::default(), 0.0);
        }
        Ok(PointerSample {
            x: self.position.0 as f32,
            y: self.position.1 as f32,
            buttons,
            scroll,
        })
    }

    fn set_cursor_hidden(&mut self, hidden: bool) -> Result<()> {
        // Cleared only once a hide has had the chance to act on it.
        let reloaded = hidden && layered::CURSORS_RELOADED.swap(false, Ordering::Relaxed);
        let result = self.cursor.set(hidden, reloaded);
        if reloaded && result.is_err() {
            layered::CURSORS_RELOADED.store(true, Ordering::Relaxed);
        }
        result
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

    fn take_volume_changed(&mut self) -> bool {
        self.volume.take_changed()
    }

    fn take_typed(&mut self) -> bool {
        let pressed = input::with_seen(|seen| std::mem::take(&mut seen.typed));
        self.typing.take(pressed, Instant::now())
    }

    fn check_input(&mut self) -> Result<()> {
        let problem = input::with_seen(|seen| seen.error.take())
            .or_else(|| self.problem.take())
            .or_else(|| self.volume.take_error());
        match problem {
            Some(problem) => bail!(problem),
            None => Ok(()),
        }
    }

    fn info(&self) -> SessionInfo {
        SessionInfo {
            backend: "windows".into(),
            detail: "layered window, Raw Input, IAudioEndpointVolume".into(),
        }
    }

    fn screen(&mut self) -> Result<Option<Rect>> {
        // SAFETY: no pointers.
        let [left, top, width, height] = [
            SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
            SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN,
        ]
        .map(|metric| unsafe { GetSystemMetrics(metric) });
        if width <= 0 || height <= 0 {
            bail!("Windows reports no screen");
        }
        Ok(Some(Rect {
            left: left as f32,
            top: top as f32,
            right: (left + width) as f32,
            bottom: (top + height) as f32,
        }))
    }

    fn present(&mut self, x: i32, y: i32, frame: &tiny_skia::Pixmap) -> Result<()> {
        match self.overlay.present(x, y, frame) {
            // An error here ends the program, which a locked screen must not do.
            Err(err) if self.desktop_away => {
                self.problem = Some(format!("{err:#}"));
                Ok(())
            }
            result => result,
        }
    }

    fn hide_overlay(&mut self) -> Result<()> {
        self.overlay.hide();
        Ok(())
    }

    fn uses_shell_overlay(&self) -> bool {
        true
    }
}
