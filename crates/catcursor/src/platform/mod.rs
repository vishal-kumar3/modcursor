use anyhow::Result;
use catcursor_core::{Buttons, Rect};

#[cfg(target_os = "linux")]
mod evdev_input;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[derive(Clone, Debug, Default)]
pub struct PointerSample {
    pub x: f32,
    pub y: f32,
    pub buttons: Buttons,
    pub scroll: f32,
}

#[derive(Clone, Debug)]
pub struct SessionInfo {
    pub backend: String,
    pub detail: String,
}

pub trait Platform {
    fn poll(&mut self) -> Result<PointerSample>;
    fn set_cursor_hidden(&mut self, hidden: bool) -> Result<()>;
    /// Shape the overlay window, for the X11 backend.
    #[cfg_attr(windows, allow(dead_code))]
    fn after_present(&mut self, window_xid: Option<u32>, rgba: &[u8], w: u32, h: u32)
        -> Result<()>;
    fn take_volume_changed(&mut self) -> bool;
    /// Whether keys were pressed since the last call, at most once per 250 ms.
    /// Never says which keys. Backends that cannot see them report nothing.
    fn take_typed(&mut self) -> bool {
        false
    }
    /// A pending failure in reading typing or scroll input, if any.
    fn check_input(&mut self) -> Result<()> {
        Ok(())
    }
    fn info(&self) -> SessionInfo;
    /// The area the shell draws on, for shell overlays.
    fn screen(&mut self) -> Result<Option<Rect>> {
        Ok(None)
    }
    /// Draw a frame with its top left corner at `x`, `y`, for shell overlays.
    fn present(&mut self, _x: i32, _y: i32, _frame: &tiny_skia::Pixmap) -> Result<()> {
        Ok(())
    }
    /// Take a shell-drawn cat off screen (pause and quit).
    fn hide_overlay(&mut self) -> Result<()> {
        Ok(())
    }
    fn uses_shell_overlay(&self) -> bool {
        false
    }
}

pub fn open(backend: &str) -> Result<Box<dyn Platform>> {
    #[cfg(target_os = "linux")]
    {
        linux::open(backend)
    }
    #[cfg(windows)]
    {
        windows::open(backend)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = backend;
        anyhow::bail!("unsupported OS");
    }
}
