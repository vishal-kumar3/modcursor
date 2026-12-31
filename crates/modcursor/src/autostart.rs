use anyhow::Result;
#[cfg(target_os = "linux")]
use {anyhow::Context, std::fs, std::path::PathBuf};

pub fn set(enable: String) -> Result<()> {
    let on = enable == "enable";
    #[cfg(target_os = "linux")]
    {
        let path = desktop_file()?;
        if on {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("modcursor"));
            let body = format!(
                "[Desktop Entry]\nType=Application\nName=Modcursor\nComment=Customizable animated cursor that follows the pointer\nExec={} run\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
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
        if on {
            println!("autostart enabled: {}", run_key::enable()?);
        } else if run_key::disable()? {
            println!("autostart disabled");
        } else {
            println!("autostart already disabled");
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = on;
        anyhow::bail!("autostart is not supported on this OS");
    }
}

/// Whether the overlay is set to start at login.
pub fn enabled() -> Result<bool> {
    #[cfg(target_os = "linux")]
    {
        let path = desktop_file()?;
        path.try_exists()
            .with_context(|| format!("checking {}", path.display()))
    }
    #[cfg(windows)]
    {
        run_key::enabled()
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        anyhow::bail!("autostart is not supported on this OS");
    }
}

#[cfg(windows)]
mod run_key {
    use anyhow::{Context, Result};
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };

    const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    const VALUE: PCWSTR = w!("modcursor");

    /// Write the value and return the command it holds.
    pub fn enable() -> Result<String> {
        let exe = std::env::current_exe().context("locating modcursor executable")?;
        let command: Vec<u16> = "\""
            .encode_utf16()
            .chain(exe.as_os_str().encode_wide())
            .chain("\" run\0".encode_utf16())
            .collect();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                size_of_val(command.as_slice()) as u32,
            )
        }
        .ok()
        .context("writing the Run registry value")?;
        Ok(format!("\"{}\" run", exe.display()))
    }

    /// Whether there was a value to delete.
    pub fn disable() -> Result<bool> {
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, VALUE) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(false);
        }
        status.ok().context("deleting the Run registry value")?;
        Ok(true)
    }

    pub fn enabled() -> Result<bool> {
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            )
        };
        match status {
            ERROR_SUCCESS => Ok(true),
            ERROR_FILE_NOT_FOUND => Ok(false),
            status => {
                status.ok().context("reading the Run registry value")?;
                Ok(true)
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn desktop_file() -> Result<PathBuf> {
    Ok(autostart_dir()?.join("modcursor.desktop"))
}

#[cfg(target_os = "linux")]
fn autostart_dir() -> Result<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(xdg).join("autostart"));
    }
    let home = std::env::var("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join(".config/autostart"))
}
