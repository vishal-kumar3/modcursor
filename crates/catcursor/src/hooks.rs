//! `catcursor hooks install`: source the shell hooks from the user's startup files.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

struct Shell {
    name: &'static str,
    script: &'static str,
    rc: PathBuf,
}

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

#[cfg(test)]
mod tests {
    use super::{add, Shell};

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
