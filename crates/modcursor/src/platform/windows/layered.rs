//! The click-through, always-on-top layered window the cat is drawn in.

use super::cursor;
use super::logic::rgba_to_bgra;
use super::window::Window;
use anyhow::{bail, Context, Result};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST, SPI_SETCURSORS,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_CLOSE,
    WM_DISPLAYCHANGE, WM_ENDSESSION, WM_SETTINGCHANGE, WM_THEMECHANGED, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// Other topmost windows can cover us, so take the top again now and then.
const RAISE_EVERY: Duration = Duration::from_millis(500);

/// Someone asked the window to close (`taskkill` without `/F`).
pub static CLOSE_REQUESTED: AtomicBool = AtomicBool::new(false);
/// Windows may have reloaded the system cursors.
pub static CURSORS_RELOADED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CLOSE => {
            CLOSE_REQUESTED.store(true, Ordering::Relaxed);
            return LRESULT(0);
        }
        // Logoff and shutdown: programs with windows get no console event.
        WM_ENDSESSION if wparam.0 != 0 => cursor::shut_down(),
        WM_SETTINGCHANGE if wparam.0 == SPI_SETCURSORS.0 as usize => {
            CURSORS_RELOADED.store(true, Ordering::Relaxed)
        }
        WM_DISPLAYCHANGE | WM_THEMECHANGED => CURSORS_RELOADED.store(true, Ordering::Relaxed),
        _ => {}
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

/// A top-down 32-bit bitmap selected into its own memory DC.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl Surface {
    fn new(width: u32, height: u32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: i32::try_from(width)?,
                biHeight: -i32::try_from(height)?,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `info` and `bits` are valid for the call; the DC is deleted on
        // every failure path, and by Drop otherwise.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                bail!("CreateCompatibleDC failed");
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(err) => {
                    // Nothing to add if cleaning up fails too.
                    let _ = DeleteDC(dc);
                    return Err(err).context("CreateDIBSection");
                }
            };
            let previous = SelectObject(dc, bitmap.into());
            let surface = Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
            };
            if previous.is_invalid() || surface.bits.is_null() {
                bail!("cannot set up the overlay bitmap");
            }
            Ok(surface)
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the DIB holds width * height 4-byte pixels and lives as long as
        // `self`; nothing else writes to it.
        unsafe {
            std::slice::from_raw_parts_mut(
                self.bits,
                self.width as usize * self.height as usize * 4,
            )
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: the handles are ours; the bitmap is deselected before deletion.
        unsafe {
            if !self.previous.is_invalid() {
                SelectObject(self.dc, self.previous);
            }
            let bitmap = DeleteObject(self.bitmap.into()).as_bool();
            let dc = DeleteDC(self.dc).as_bool();
            if !bitmap || !dc {
                eprintln!("modcursor: cannot free the overlay bitmap");
            }
        }
    }
}

pub struct Overlay {
    window: Window,
    surface: Option<Surface>,
    visible: bool,
    raised: Option<Instant>,
}

impl Overlay {
    pub fn new() -> Result<Self> {
        let window = Window::new(
            w!("modcursor-overlay"),
            procedure,
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            WS_POPUP,
            None,
        )
        .context("create the overlay window")?;
        Ok(Self {
            window,
            surface: None,
            visible: false,
            raised: None,
        })
    }

    pub fn present(&mut self, x: i32, y: i32, frame: &tiny_skia::Pixmap) -> Result<()> {
        let (width, height) = (frame.width(), frame.height());
        let fits = self
            .surface
            .as_ref()
            .is_some_and(|s| s.width == width && s.height == height);
        if !fits {
            self.surface = None;
        }
        let surface = match &mut self.surface {
            Some(surface) => surface,
            empty => empty.insert(Surface::new(width, height)?),
        };
        rgba_to_bgra(frame.data(), surface.pixels());
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        // SAFETY: the window and DC are live and the pointers outlive the call.
        unsafe {
            UpdateLayeredWindow(
                self.window.0,
                None,
                Some(&POINT { x, y }),
                Some(&size),
                Some(surface.dc),
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .context("draw the overlay window")?;
            if !self.visible {
                // Returns the previous visibility, not an error.
                let _ = ShowWindow(self.window.0, SW_SHOWNOACTIVATE);
                self.visible = true;
                self.raised = None;
            }
            if self.raised.is_none_or(|at| at.elapsed() >= RAISE_EVERY) {
                SetWindowPos(
                    self.window.0,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
                .context("keep the overlay on top")?;
                self.raised = Some(Instant::now());
            }
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.visible {
            // SAFETY: the window is live. The result is the previous visibility.
            let _ = unsafe { ShowWindow(self.window.0, SW_HIDE) };
            self.visible = false;
        }
    }
}
