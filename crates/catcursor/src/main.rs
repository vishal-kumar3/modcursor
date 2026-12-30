// Windows is a stub, so most of the Linux-facing code is unused elsewhere.
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

mod audio;
mod autostart;
mod cli;
mod config;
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
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        None | Some(Command::Run) => overlay::run(cli.run_opts()),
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
