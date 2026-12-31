use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "modcursor",
    version,
    about = "A customizable animated cursor that follows the pointer"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Start with sound muted
    #[arg(long, global = true)]
    pub mute: bool,

    /// Cat scale, 0.5 to 3.0
    #[arg(long, global = true, value_parser = parse_scale)]
    pub scale: Option<f32>,

    /// Draw a 3D model instead of the 2D cat, e.g. voxel-chicken; "none" for the 2D cat
    #[arg(long, global = true)]
    pub model: Option<String>,

    /// Hide the system pointer so the cat is the cursor
    #[arg(long, global = true)]
    pub replace_cursor: bool,

    /// Force a backend: auto, x11, gnome, windows
    #[arg(long, global = true, default_value = "auto")]
    pub backend: String,

    /// Start paused
    #[arg(long, global = true)]
    pub paused: bool,
}

impl Cli {
    pub fn run_opts(&self) -> RunOpts {
        RunOpts {
            mute: self.mute,
            scale: self.scale,
            model: self.model.clone(),
            replace_cursor: self.replace_cursor,
            backend: self.backend.clone(),
            paused: self.paused,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RunOpts {
    pub mute: bool,
    pub scale: Option<f32>,
    pub model: Option<String>,
    pub replace_cursor: bool,
    pub backend: String,
    pub paused: bool,
}

#[derive(Subcommand, Clone, Copy, Debug)]
pub enum ConfigAction {
    /// Write a commented file with the defaults
    Init,
    /// Say where the file is
    Path,
    /// Report mistakes in the file
    Check,
}

#[derive(Subcommand, Clone, Copy, Debug)]
pub enum HooksAction {
    /// Source the hooks from your shell startup files: bash, zsh and fish, or PowerShell on Windows
    Install,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Run the overlay (default)
    Run,
    /// Open the settings window
    Settings,
    /// Send a named reaction to the running overlay
    React {
        event: String,
        /// The exit code, for nonzero-exit
        code: Option<i32>,
    },
    /// The config file: init, path or check
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Terminal reactions: install the shell hooks
    Hooks {
        #[command(subcommand)]
        action: HooksAction,
    },
    /// Hide the cat until resumed
    Pause,
    /// Show a paused cat again
    Resume,
    /// Switch between paused and running
    Toggle,
    /// Stop the running overlay
    Quit,
    /// Print the cat's state, pause, sound and scale
    Status,
    /// Turn sound on or off
    Sound {
        #[arg(value_parser = ["on", "off", "toggle"])]
        state: String,
    },
    /// Resize the cat (0.5 to 3.0)
    Scale {
        #[arg(value_parser = parse_scale)]
        value: f32,
    },
    /// Start the overlay at login: enable or disable
    Autostart {
        #[arg(value_parser = ["enable", "disable"])]
        enable: String,
    },
    /// Print shell hook install notes
    InstallShell,
}

pub fn parse_scale(value: &str) -> Result<f32, String> {
    match value.parse::<f32>() {
        Ok(scale) if (0.5..=3.0).contains(&scale) => Ok(scale),
        _ => Err(format!(
            "invalid scale '{value}' (expected a number from 0.5 to 3.0)"
        )),
    }
}

pub fn print_shell_help() -> anyhow::Result<()> {
    #[cfg(windows)]
    println!(
        "\
`modcursor hooks install` sets up Windows PowerShell and PowerShell 7 for you.
To do it by hand, run `notepad $PROFILE.CurrentUserAllHosts` and add:

  . \"$env:LOCALAPPDATA\\Programs\\modcursor\\shell\\modcursor.ps1\"

Profiles need an execution policy that allows local scripts:
  Set-ExecutionPolicy -Scope CurrentUser RemoteSigned
The hook reports unknown and failing commands in the background.
To report unknown commands only: $env:MODCURSOR_HOOK_EXIT = '0'
"
    );
    #[cfg(not(windows))]
    println!(
        "\
`modcursor hooks install` sets up bash, zsh and fish for you.
To do it by hand, source one of these from your rc file:

  bash:  source /usr/share/modcursor/shell/modcursor.bash
  zsh:   source /usr/share/modcursor/shell/modcursor.zsh
  fish:  source /usr/share/modcursor/shell/modcursor.fish

They report unknown and failing commands in the background.
To report unknown commands only: export MODCURSOR_HOOK_EXIT=0
"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Cli, Command};
    use clap::Parser;

    #[test]
    fn model_flag_is_global_and_copied_to_run_options() {
        let cli = Cli::try_parse_from(["modcursor", "--model", "voxel-chicken"]).unwrap();
        assert!(cli.command.is_none());
        assert_eq!(cli.run_opts().model.as_deref(), Some("voxel-chicken"));

        let cli = Cli::try_parse_from(["modcursor", "run", "--model", "voxel-chicken"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Run)));
        assert_eq!(cli.run_opts().model.as_deref(), Some("voxel-chicken"));
    }
}
