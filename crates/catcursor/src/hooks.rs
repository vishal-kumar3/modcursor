//! `catcursor hooks install`: source the shell hooks from the user's startup files.

#[cfg(any(not(windows), test))]
use anyhow::Context;
use anyhow::Result;
#[cfg(any(not(windows), test))]
use std::path::{Path, PathBuf};

#[cfg(any(not(windows), test))]
struct Shell {
    name: &'static str,
    script: &'static str,
    rc: PathBuf,
}

#[cfg(not(windows))]
fn variable_path(variable: &str, fallback: PathBuf) -> PathBuf {
    match std::env::var_os(variable) {
        Some(value) if !value.is_empty() => value.into(),
        _ => fallback,
    }
}

fn installed(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

pub fn install() -> Result<()> {
    #[cfg(windows)]
    {
        powershell::install()
    }
    #[cfg(not(windows))]
    {
        install_unix()
    }
}

#[cfg(not(windows))]
fn install_unix() -> Result<()> {
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
    let config = variable_path("XDG_CONFIG_HOME", home.join(".config"));
    let data = variable_path("XDG_DATA_HOME", home.join(".local/share"));
    let shells = [
        Shell {
            name: "bash",
            script: include_str!("../../../share/shell/catcursor.bash"),
            rc: home.join(".bashrc"),
        },
        Shell {
            name: "zsh",
            script: include_str!("../../../share/shell/catcursor.zsh"),
            rc: variable_path("ZDOTDIR", home.clone()).join(".zshrc"),
        },
        Shell {
            name: "fish",
            script: include_str!("../../../share/shell/catcursor.fish"),
            rc: config.join("fish/config.fish"),
        },
    ];
    for shell in shells {
        if installed(shell.name) {
            println!("{}", add(&shell, &data.join("catcursor/shell"))?);
        } else {
            println!("{}: not installed, skipped", shell.name);
        }
    }
    println!("Open a new terminal to use the hooks. Other shells (sh, dash) have none.");
    Ok(())
}

/// Write the hook and source it from the rc file, unless the file already sources one.
#[cfg(any(not(windows), test))]
fn add(shell: &Shell, directory: &Path) -> Result<String> {
    let file = format!("catcursor.{}", shell.name);
    let hook = directory.join(&file);
    std::fs::create_dir_all(directory)
        .with_context(|| format!("creating {}", directory.display()))?;
    std::fs::write(&hook, shell.script).with_context(|| format!("writing {}", hook.display()))?;

    let mut text = match std::fs::read_to_string(&shell.rc) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error).with_context(|| format!("reading {}", shell.rc.display())),
    };
    let rc = shell.rc.display();
    if let Some(line) = text
        .lines()
        .find(|line| !line.trim_start().starts_with('#') && line.contains(&file))
    {
        return Ok(format!("{}: {rc} already has: {}", shell.name, line.trim()));
    }
    let hook = hook.display();
    let source = if shell.name == "fish" {
        format!("test -f \"{hook}\"; and source \"{hook}\"")
    } else {
        format!("[ -f \"{hook}\" ] && . \"{hook}\"")
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{source}\n"));
    if let Some(parent) = shell.rc.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(&shell.rc, text).with_context(|| format!("writing {rc}"))?;
    Ok(format!("{}: added to {rc}", shell.name))
}

#[cfg(any(windows, test))]
mod powershell {
    use anyhow::{Context, Result};
    use std::path::Path;

    const HOOK: &str = "catcursor.ps1";
    /// ASCII, so it reads the same whatever encoding the profile has.
    const SOURCE: &str = "if (Test-Path -LiteralPath \"$env:LOCALAPPDATA\\catcursor\\shell\\catcursor.ps1\") { . \"$env:LOCALAPPDATA\\catcursor\\shell\\catcursor.ps1\" }";

    #[cfg(windows)]
    pub fn install() -> Result<()> {
        use anyhow::bail;

        let local = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
        let directory = std::path::PathBuf::from(local).join("catcursor\\shell");
        std::fs::create_dir_all(&directory)
            .with_context(|| format!("creating {}", directory.display()))?;
        let hook = directory.join(HOOK);
        std::fs::write(&hook, include_str!("../../../share/shell/catcursor.ps1"))
            .with_context(|| format!("writing {}", hook.display()))?;

        let mut found = false;
        let mut failed = false;
        for (name, program) in [
            ("Windows PowerShell", "powershell.exe"),
            ("PowerShell 7", "pwsh.exe"),
        ] {
            if !super::installed(program) {
                println!("{name}: not installed, skipped");
                continue;
            }
            found = true;
            let result = query(program).and_then(|(profile, policy)| {
                println!("{name}: {}", add(&profile)?);
                if matches!(policy.as_str(), "Restricted" | "AllSigned") {
                    eprintln!(
                        "catcursor: {name}: the execution policy is {policy}, which blocks the \
                         profile. To allow local scripts, run in {name}: \
                         Set-ExecutionPolicy -Scope CurrentUser RemoteSigned"
                    );
                }
                Ok(())
            });
            if let Err(error) = result {
                eprintln!("catcursor: {name}: {error:#}");
                failed = true;
            }
        }
        if !found {
            bail!("neither powershell.exe nor pwsh.exe is on PATH");
        }
        if failed {
            bail!("the PowerShell hook was not installed everywhere");
        }
        println!("Open a new terminal to use the hook. Command Prompt has none.");
        Ok(())
    }

    /// The all-hosts profile and the execution policy, as that PowerShell sees them.
    #[cfg(windows)]
    fn query(program: &str) -> Result<(std::path::PathBuf, String)> {
        // Character codes keep a non-ASCII path intact without touching the console's encoding.
        const SCRIPT: &str = "[int[]][char[]]$PROFILE.CurrentUserAllHosts -join ','; \
                              [string](Get-ExecutionPolicy)";
        let output = std::process::Command::new(program)
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            // Inherited values override the user's policy and break module loading
            // between the two PowerShells.
            .env_remove("PSExecutionPolicyPreference")
            .env_remove("PSModulePath")
            .output()
            .with_context(|| format!("running {program}"))?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::ensure!(
            output.status.success(),
            "{program} failed: {}",
            stderr.trim()
        );
        parse_query(&String::from_utf8_lossy(&output.stdout))
            .with_context(|| format!("unexpected answer from {program}: {}", stderr.trim()))
    }

    pub(super) fn parse_query(output: &str) -> Option<(std::path::PathBuf, String)> {
        let mut lines = output.lines().map(str::trim).filter(|l| !l.is_empty());
        let codes: Vec<u16> = lines
            .next()?
            .split(',')
            .map(|code| code.parse().ok())
            .collect::<Option<_>>()?;
        let profile = String::from_utf16(&codes).ok()?;
        Some((profile.into(), lines.next()?.to_string()))
    }

    /// Source the hook from the profile, unless it already does. The profile's bytes are
    /// kept: PowerShell profiles may be ANSI, UTF-8 or UTF-16.
    pub(super) fn add(profile: &Path) -> Result<String> {
        let shown = profile.display();
        let mut bytes = match std::fs::read(profile) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error).with_context(|| format!("reading {shown}")),
        };
        let wide: Option<fn(u16) -> [u8; 2]> = match bytes.get(..2) {
            Some([0xff, 0xfe]) => Some(u16::to_le_bytes),
            Some([0xfe, 0xff]) => Some(u16::to_be_bytes),
            _ => None,
        };
        let text = match wide {
            Some(order) => {
                // `order` also turns a pair read as little endian into the file's order.
                let units: Vec<u16> = bytes[2..]
                    .chunks_exact(2)
                    .map(|pair| u16::from_le_bytes(order(u16::from_le_bytes([pair[0], pair[1]]))))
                    .collect();
                String::from_utf16_lossy(&units)
            }
            None => String::from_utf8_lossy(&bytes).into_owned(),
        };
        if text
            .lines()
            .any(|line| !line.trim_start().starts_with('#') && line.contains(HOOK))
        {
            return Ok(format!("{shown} already sources {HOOK}"));
        }
        let newline = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\r\n"
        };
        let added = format!("{newline}{SOURCE}\r\n");
        match wide {
            Some(order) => bytes.extend(added.encode_utf16().flat_map(order)),
            None => bytes.extend(added.bytes()),
        }
        if let Some(parent) = profile.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(profile, bytes).with_context(|| format!("writing {shown}"))?;
        Ok(format!("added to {shown}"))
    }
}

#[cfg(test)]
mod tests {
    use super::{add, powershell, Shell};

    #[test]
    fn the_powershell_profile_keeps_its_encoding_and_sources_the_hook_once() {
        let root = std::env::temp_dir().join(format!("catcursor-ps-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let utf16 = |text: &str, order: fn(u16) -> [u8; 2]| -> Vec<u8> {
            std::iter::once(0xfeff)
                .chain(text.encode_utf16())
                .flat_map(order)
                .collect()
        };
        let old = "# . catcursor.ps1\r\n$name = 'José'";
        for (name, before) in [
            (
                "ansi.ps1",
                b"# . catcursor.ps1\r\n$name = 'Jos\xe9'".to_vec(),
            ),
            ("le.ps1", utf16(old, u16::to_le_bytes)),
            ("be.ps1", utf16(old, u16::to_be_bytes)),
        ] {
            let profile = root.join(name);
            std::fs::write(&profile, &before).unwrap();
            powershell::add(&profile).unwrap();
            let after = std::fs::read(&profile).unwrap();
            assert!(after.starts_with(&before), "{name}");
            assert!(after.len() > before.len(), "{name}");
            powershell::add(&profile).unwrap();
            assert_eq!(std::fs::read(&profile).unwrap(), after, "{name}");
        }
        let (path, policy) = powershell::parse_query("67,58,92,233\r\nRestricted\r\n").unwrap();
        assert_eq!(path.to_str(), Some("C:\\é"));
        assert_eq!(policy, "Restricted");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_hook_is_sourced_once_and_the_rc_file_is_kept() {
        let root = std::env::temp_dir().join(format!("catcursor-hooks-{}", std::process::id()));
        let shell = Shell {
            name: "bash",
            script: "# hook",
            rc: root.join(".bashrc"),
        };
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&shell.rc, "# source catcursor.bash\nalias ll='ls -l'").unwrap();
        for _ in 0..2 {
            add(&shell, &root.join("data")).unwrap();
        }
        let text = std::fs::read_to_string(&shell.rc).unwrap();
        assert!(text.starts_with("# source catcursor.bash\nalias ll='ls -l'\n"));
        assert_eq!(text.matches("&& . ").count(), 1, "{text}");
        assert!(root.join("data/catcursor.bash").is_file());
        std::fs::remove_dir_all(root).unwrap();
    }
}
