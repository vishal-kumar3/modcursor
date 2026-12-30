//! Hiding the system pointer, and every way of getting it back.

use anyhow::{anyhow, bail, Context, Result};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Mutex, MutexGuard, TryLockError};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateCursor, DestroyCursor, SetSystemCursor, SystemParametersInfoW, OCR_APPSTARTING,
    OCR_CROSS, OCR_HAND, OCR_HELP, OCR_IBEAM, OCR_NO, OCR_NORMAL, OCR_SIZEALL, OCR_SIZENESW,
    OCR_SIZENS, OCR_SIZENWSE, OCR_SIZEWE, OCR_UP, OCR_WAIT, SPI_SETCURSORS,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

const GUARD_EXE: &str = "catcursor-guard.exe";
const GUARD_TIMEOUT: Duration = Duration::from_secs(5);
/// A failed hide is asked for again every frame; only try this often.
const RETRY: Duration = Duration::from_secs(5);

struct State {
    hidden: bool,
    /// Set when the process or session is ending; no more hiding.
    closed: bool,
}

/// Shared with the panic hook and the console handler, which run on any thread.
static STATE: Mutex<State> = Mutex::new(State {
    hidden: false,
    closed: false,
});

fn state() -> MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Reload the user's cursors.
pub fn restore() -> Result<()> {
    // SAFETY: SPI_SETCURSORS takes no parameter.
    unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .context("restore the system cursors")
}

fn report(result: Result<()>) {
    if let Err(err) = result {
        eprintln!("catcursor: {err:#}");
    }
}

/// The session or process is ending.
pub fn shut_down() {
    let mut state = state();
    state.closed = true;
    state.hidden = false;
    report(restore());
}

unsafe extern "system" fn on_console_event(_event: u32) -> BOOL {
    shut_down();
    // Let the default handler end the process.
    BOOL(0)
}

pub fn install_hooks() -> Result<()> {
    // SAFETY: the handler is a static function that lives as long as the process.
    unsafe { SetConsoleCtrlHandler(Some(on_console_event), true) }
        .context("watch for the console closing")?;
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(restore());
        // The panicking thread may hold the lock already.
        match STATE.try_lock() {
            Ok(mut state) => state.hidden = false,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().hidden = false,
            Err(TryLockError::WouldBlock) => {}
        }
        previous(info);
    }));
    Ok(())
}

/// Start the process that restores the cursors if this one is killed, and wait
/// until it is watching.
fn start_guard() -> Result<Child> {
    let path = std::env::current_exe()
        .context("find the catcursor executable")?
        .with_file_name(GUARD_EXE);
    let mut child = Command::new(&path)
        .arg(std::process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("start {}", path.display()))?;
    let answer = child
        .stdout
        .take()
        .context("the cursor guard has no output")
        .and_then(|stdout| {
            let (tx, rx) = mpsc::channel();
            thread::Builder::new().spawn(move || {
                let mut line = String::new();
                let read = BufReader::new(stdout).read_line(&mut line);
                // The receiver is gone only if we already gave up waiting.
                let _ = tx.send(read.map(|_| line));
            })?;
            rx.recv_timeout(GUARD_TIMEOUT)
                .context("the cursor guard did not answer")?
                .context("read from the cursor guard")
        });
    match answer {
        Ok(line) if line.trim() == "ready" => Ok(child),
        other => {
            let why = match other {
                Ok(line) if line.trim().is_empty() => anyhow!("the cursor guard exited"),
                Ok(line) => anyhow!("{}", line.trim()),
                Err(err) => err,
            };
            match child.kill().and_then(|()| child.wait()) {
                Ok(_) => Err(why),
                Err(err) => Err(why.context(format!("cannot stop the cursor guard ({err})"))),
            }
        }
    }
}

fn blank_system_cursors() -> Result<()> {
    // AND all ones with XOR all zeros is fully transparent.
    let and = [0xff_u8; 32 * 32 / 8];
    let xor = [0_u8; 32 * 32 / 8];
    for id in [
        OCR_NORMAL,
        OCR_IBEAM,
        OCR_WAIT,
        OCR_CROSS,
        OCR_UP,
        OCR_SIZENWSE,
        OCR_SIZENESW,
        OCR_SIZEWE,
        OCR_SIZENS,
        OCR_SIZEALL,
        OCR_NO,
        OCR_HAND,
        OCR_APPSTARTING,
        OCR_HELP,
    ] {
        // SAFETY: both masks hold 32x32 bits. SetSystemCursor takes ownership of
        // the cursor on success, so each id needs its own.
        unsafe {
            let cursor = CreateCursor(None, 0, 0, 32, 32, and.as_ptr().cast(), xor.as_ptr().cast())
                .context("create a blank cursor")?;
            if let Err(err) = SetSystemCursor(cursor, id) {
                // Already failing; the handle may or may not still be ours.
                let _ = DestroyCursor(cursor);
                return Err(err).context("hide a system cursor");
            }
        }
    }
    Ok(())
}

pub struct Cursor {
    guard: Option<Child>,
    failure: Option<(Instant, String)>,
    /// Why the pointer must never be hidden in this run.
    unrestorable: Option<String>,
}

impl Cursor {
    pub fn new(unrestorable: Option<String>) -> Self {
        Self {
            guard: None,
            failure: None,
            unrestorable,
        }
    }

    /// Cheap when nothing changes; called every frame. `reloaded` says Windows may
    /// have put the real cursors back.
    pub fn set(&mut self, hidden: bool, reloaded: bool) -> Result<()> {
        if !hidden {
            let mut state = state();
            if state.hidden {
                restore()?;
                state.hidden = false;
            }
            return Ok(());
        }
        if let Some(message) = &self.unrestorable {
            bail!("{message}");
        }
        if let Some((at, message)) = &self.failure {
            if at.elapsed() < RETRY {
                bail!("{message}");
            }
        }
        let result = self.hide(reloaded);
        self.failure = result
            .as_ref()
            .err()
            .map(|err| (Instant::now(), format!("{err:#}")));
        result
    }

    fn hide(&mut self, reloaded: bool) -> Result<()> {
        // A guard that cannot be checked is replaced, like one that has exited.
        let watching = self
            .guard
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)));
        if !watching {
            match start_guard() {
                Ok(child) => self.guard = Some(child),
                Err(err) => {
                    self.set(false, false)?;
                    return Err(err.context("not hiding the pointer without its guard"));
                }
            }
        }
        let mut state = state();
        if state.closed {
            bail!("not hiding the pointer while the session is ending");
        }
        if state.hidden && !reloaded {
            return Ok(());
        }
        // Set first, so that a partial failure is still restored.
        state.hidden = true;
        if let Err(err) = blank_system_cursors() {
            restore().with_context(|| format!("after failing to hide the pointer ({err:#})"))?;
            state.hidden = false;
            return Err(err);
        }
        Ok(())
    }
}

impl Drop for Cursor {
    fn drop(&mut self) {
        report(self.set(false, false));
    }
}
