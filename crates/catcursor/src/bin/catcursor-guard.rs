//! Waits for catcursor to end, however it ends, then restores the system pointer.
//! Usage: `catcursor-guard <pid>`; prints `ready` once it is watching.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    if let Err(message) = guard::run() {
        // The parent reads this; if it cannot, it sees the pipe close.
        let _ = guard::say(&format!("error: {message}"));
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod guard {
    use std::io::Write;
    use std::time::Duration;
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, SystemParametersInfoW, MB_ICONERROR, MB_OK, SPI_SETCURSORS,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    pub fn say(line: &str) -> std::io::Result<()> {
        let mut out = std::io::stdout();
        writeln!(out, "{line}")?;
        out.flush()
    }

    pub fn run() -> Result<(), String> {
        let pid: u32 = std::env::args()
            .nth(1)
            .and_then(|arg| arg.parse().ok())
            .ok_or("usage: catcursor-guard <pid>")?;
        // SAFETY: no pointers; the handle is closed below.
        let parent = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }
            .map_err(|err| format!("cannot watch process {pid}: {err}"))?;
        say("ready").map_err(|err| format!("cannot answer: {err}"))?;
        // SAFETY: `parent` is a live handle with SYNCHRONIZE access.
        let waited = unsafe { WaitForSingleObject(parent, INFINITE) };
        // Restore even if the wait failed: a visible pointer is the safe outcome.
        restore();
        // SAFETY: we own the handle and are done with it.
        unsafe { CloseHandle(parent) }.map_err(|err| format!("close process handle: {err}"))?;
        if waited != WAIT_OBJECT_0 {
            return Err(format!("waiting for process {pid} failed"));
        }
        Ok(())
    }

    fn restore() {
        let mut failure = None;
        for _ in 0..10 {
            // SAFETY: SPI_SETCURSORS takes no parameter.
            let result = unsafe {
                SystemParametersInfoW(
                    SPI_SETCURSORS,
                    0,
                    None,
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                )
            };
            match result {
                Ok(()) => return,
                Err(err) => failure = Some(err),
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if let Some(err) = failure {
            // There is no console and no parent left to tell.
            let text = HSTRING::from(format!(
                "catcursor could not restore the mouse pointer: {err}\n\
                 Sign out and in again to get it back."
            ));
            // SAFETY: both strings outlive the call.
            unsafe { MessageBoxW(None, &text, w!("catcursor"), MB_OK | MB_ICONERROR) };
        }
    }
}
