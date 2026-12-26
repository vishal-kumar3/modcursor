use anyhow::{Context, Result};
use std::fs;
use std::path::PathBuf;

pub fn set(enable: String) -> Result<()> {
    let on = enable == "enable";
    #[cfg(target_os = "linux")]
    {
        let dir = autostart_dir()?;
        fs::create_dir_all(&dir)?;
        let path = dir.join("catcursor.desktop");
        if on {
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("catcursor"));
            let body = format!(
                "[Desktop Entry]\nType=Application\nName=Catcursor\nComment=Desktop cat that follows the pointer\nExec={} run\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
                exe.display()
            );
            fs::write(&path, body).with_context(|| format!("write {}", path.display()))?;
            println!("autostart enabled: {}", path.display());
        } else if path.exists() {
            fs::remove_file(&path)?;
            println!("autostart disabled");
        } else {
            println!("autostart already disabled");
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let _ = on;
        anyhow::bail!("Windows autostart is not implemented yet; see ARCHITECTURE.md");
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = on;
        anyhow::bail!("autostart is only wired on Linux for now");
    }
}

fn autostart_dir() -> Result<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(xdg).join("autostart"));
    }
    let home = std::env::var("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join(".config/autostart"))
}
