//! Window creation and the message pump.

use anyhow::{bail, Context, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW, MSG, PM_REMOVE,
    WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSW, WNDPROC,
};

/// Destroyed on drop. Must stay on the thread that made it, which `HWND` ensures
/// by not being `Send`.
pub struct Window(pub HWND);

impl Window {
    pub fn new(
        class: PCWSTR,
        procedure: unsafe extern "system" fn(
            HWND,
            u32,
            windows::Win32::Foundation::WPARAM,
            windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::LRESULT,
        ex_style: WINDOW_EX_STYLE,
        style: WINDOW_STYLE,
        parent: Option<HWND>,
    ) -> Result<Self> {
        // SAFETY: a null name asks for this executable's module.
        let instance = unsafe { GetModuleHandleW(None) }.context("GetModuleHandleW")?;
        let procedure: WNDPROC = Some(procedure);
        let definition = WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // SAFETY: the class name is a static string and the procedure a static function.
        unsafe {
            if RegisterClassW(&definition) == 0 {
                bail!(
                    "register window class: {}",
                    windows::core::Error::from_thread()
                );
            }
            let hwnd = CreateWindowExW(
                ex_style,
                class,
                class,
                style,
                0,
                0,
                0,
                0,
                parent,
                None,
                Some(instance.into()),
                None,
            )?;
            Ok(Self(hwnd))
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: we own the window and are on its thread.
        if let Err(err) = unsafe { DestroyWindow(self.0) } {
            eprintln!("modcursor: destroy window: {err}");
        }
    }
}

/// Handle everything waiting for this thread's windows.
pub fn pump_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` is a valid MSG for both calls. TranslateMessage is left out
    // on purpose: no window here takes text.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}
