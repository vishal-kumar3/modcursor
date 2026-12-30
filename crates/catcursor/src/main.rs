mod audio;
mod autostart;
mod cli;
mod config;
#[cfg(windows)]
mod console {
    //! `catcursor.exe` is a console program so the CLI prints. Autostart and double clicks
    //! give it a console of its own, which `run` and `settings` drop.

    use std::fs::{File, OpenOptions};
    use std::os::windows::io::IntoRawHandle;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{
        FreeConsole, GetConsoleMode, GetConsoleProcessList, GetStdHandle, SetStdHandle,
        CONSOLE_MODE, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    const LOG_LIMIT: u64 = 1 << 20;

    static DETACHED: AtomicBool = AtomicBool::new(false);

    pub fn detach_if_own() {
        let mut processes = [0u32; 2];
        if unsafe { GetConsoleProcessList(&mut processes) } != 1 {
            return;
        }
        // Keep output that was redirected to a file or pipe.
        let replace = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|id| {
            let handle = unsafe { GetStdHandle(id) }.unwrap_or_default();
            let mut mode = CONSOLE_MODE(0);
            let console = unsafe { GetConsoleMode(handle, &mut mode) }.is_ok();
            (id, handle.is_invalid() || console)
        });
        if let Err(error) = unsafe { FreeConsole() } {
            eprintln!("catcursor: closing the console failed: {error}");
            return;
        }
        DETACHED.store(true, Ordering::SeqCst);
        std::panic::set_hook(Box::new(|panic| show(&format!("catcursor: {panic}"))));

        let log = match open_log() {
            // Stays open for the life of the process.
            Ok(file) => HANDLE(file.into_raw_handle()),
            Err(error) => {
                show(&format!(
                    "catcursor: warnings will not be saved, the log file failed: {error}"
                ));
                HANDLE::default()
            }
        };
        // The console's handles are dead now.
        for (id, stale) in replace.into_iter().chain([(STD_INPUT_HANDLE, true)]) {
            let handle = if id == STD_INPUT_HANDLE {
                HANDLE::default()
            } else {
                log
            };
            if stale {
                if let Err(error) = unsafe { SetStdHandle(id, handle) } {
                    show(&format!("catcursor: redirecting output failed: {error}"));
                }
            }
        }
    }

    /// `%LOCALAPPDATA%\catcursor\catcursor.log`, started over once it is large.
    fn open_log() -> std::io::Result<File> {
        let base = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| std::io::Error::other("LOCALAPPDATA is not set"))?;
        let directory = PathBuf::from(base).join("catcursor");
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("catcursor.log");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_LIMIT) {
            std::fs::remove_file(&path)?;
        }
        OpenOptions::new().create(true).append(true).open(path)
    }

    fn show(message: &str) {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(message),
                w!("Catcursor"),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    /// A fatal error has nowhere to be printed once the console is gone.
    pub fn show_if_detached(message: &str) {
        if DETACHED.load(Ordering::SeqCst) {
            show(message);
        }
    }
}
mod hooks;
mod ipc;
mod overlay;
mod platform;
mod settings_ui;
mod tray;

mod model;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Command, ConfigAction, HooksAction};

fn main() {
    if let Err(err) = real_main() {
        eprintln!("catcursor: {err:#}");
        #[cfg(windows)]
        console::show_if_detached(&format!("catcursor: {err:#}"));
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    let cli = Cli::parse();
    #[cfg(windows)]
    if matches!(
        cli.command,
        None | Some(Command::Run) | Some(Command::Settings)
    ) {
        console::detach_if_own();
    }
    match cli.command {
        None | Some(Command::Run) => {
            let result = overlay::run(cli.run_opts());
            #[cfg(windows)]
            tray::remove();
            result
        }
        Some(Command::Settings) => settings_ui::run(),
        Some(Command::React { event, code }) => match code {
            Some(code) => ipc::client_send(&format!("react {event} {code}")),
            None => ipc::client_send(&format!("react {event}")),
        },
        Some(Command::Config { action }) => match action {
            ConfigAction::Init => config::init(),
            ConfigAction::Check => config::check(),
            ConfigAction::Path => {
                println!("{}", config::path()?.display());
                Ok(())
            }
        },
        Some(Command::Hooks { action }) => match action {
            HooksAction::Install => hooks::install(),
        },
        Some(Command::Pause) => ipc::client_send("pause"),
        Some(Command::Resume) => ipc::client_send("resume"),
        Some(Command::Toggle) => ipc::client_send("toggle"),
        Some(Command::Quit) => ipc::client_send("quit"),
        Some(Command::Status) => ipc::client_send("status"),
        Some(Command::Sound { state }) => ipc::client_send(&format!("sound {state}")),
        Some(Command::Scale { value }) => ipc::client_send(&format!("scale {value}")),
        Some(Command::Autostart { enable }) => autostart::set(enable),
        Some(Command::InstallShell) => cli::print_shell_help(),
    }
}
