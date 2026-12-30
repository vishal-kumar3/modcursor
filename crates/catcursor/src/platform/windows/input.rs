//! Raw Input for clicks, wheel and typing, delivered to a message-only window.

use super::logic::Mouse;
use super::window::Window;
use anyhow::{Context, Result};
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTDEVICE_FLAGS, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_HEADER, RID_INPUT,
    RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT,
};

const GENERIC_DESKTOP: u16 = 0x01;
const USAGE_MOUSE: u16 = 0x02;
const USAGE_KEYBOARD: u16 = 0x06;

#[derive(Default)]
pub struct Seen {
    pub mouse: Mouse,
    /// All that is kept about the keyboard.
    pub typed: bool,
    pub error: Option<String>,
}

thread_local! {
    /// Filled by the window procedure, on the thread that pumps messages.
    static SEEN: RefCell<Seen> = RefCell::default();
}

pub fn with_seen<T>(use_it: impl FnOnce(&mut Seen) -> T) -> T {
    SEEN.with_borrow_mut(use_it)
}

fn read(input: HRAWINPUT) {
    let header_size = size_of::<RAWINPUTHEADER>() as u32;
    let mut header = RAWINPUTHEADER::default();
    let mut size = header_size;
    // SAFETY: the buffer holds `size` bytes.
    let got = unsafe {
        GetRawInputData(
            input,
            RID_HEADER,
            Some((&raw mut header).cast::<c_void>()),
            &mut size,
            header_size,
        )
    };
    if got == u32::MAX {
        return failed();
    }
    // Privacy: for a keyboard only this header is read, never the key data.
    if header.dwType == RIM_TYPEKEYBOARD.0 {
        with_seen(|seen| seen.typed = true);
    } else if header.dwType == RIM_TYPEMOUSE.0 {
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        // SAFETY: the buffer holds `size` bytes.
        let got = unsafe {
            GetRawInputData(
                input,
                RID_INPUT,
                Some((&raw mut raw).cast::<c_void>()),
                &mut size,
                header_size,
            )
        };
        if got == u32::MAX {
            return failed();
        }
        // SAFETY: the header said this is mouse data.
        let buttons = unsafe { raw.data.mouse.Anonymous.Anonymous };
        with_seen(|seen| {
            seen.mouse
                .event(buttons.usButtonFlags, buttons.usButtonData)
        });
    }
}

fn failed() {
    let error = windows::core::Error::from_thread();
    with_seen(|seen| seen.error = Some(format!("GetRawInputData: {error}")));
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_INPUT {
        read(HRAWINPUT(lparam.0 as *mut c_void));
    }
    // Also releases the raw input data.
    DefWindowProcW(hwnd, message, wparam, lparam)
}

fn register(flags: RAWINPUTDEVICE_FLAGS, target: HWND) -> windows::core::Result<()> {
    let devices = [USAGE_MOUSE, USAGE_KEYBOARD].map(|usage| RAWINPUTDEVICE {
        usUsagePage: GENERIC_DESKTOP,
        usUsage: usage,
        dwFlags: flags,
        hwndTarget: target,
    });
    // SAFETY: the slice and element size are correct.
    unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) }
}

/// Held so that raw input stays registered until it is dropped.
pub struct RawInput {
    _window: Window,
}

impl RawInput {
    pub fn new() -> Result<Self> {
        let window = Window::new(
            w!("catcursor-input"),
            procedure,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0),
            Some(HWND_MESSAGE),
        )
        .context("create the input window")?;
        register(RIDEV_INPUTSINK, window.0).context("register for raw input")?;
        Ok(Self { _window: window })
    }
}

impl Drop for RawInput {
    fn drop(&mut self) {
        // Removal requires a null target; the window field is destroyed afterwards.
        if let Err(err) = register(RIDEV_REMOVE, HWND::default()) {
            eprintln!("catcursor: unregister raw input: {err}");
        }
    }
}
