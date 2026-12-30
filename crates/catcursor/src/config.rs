//! The user's config file: where it is, reading it, and noticing when it changes.

use anyhow::{anyhow, bail, Context, Result};
use catcursor_core::Settings;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const TEMPLATE: &str = include_str!("config.toml");
/// How often the running overlay looks for changes.
const CHECK_EVERY: Duration = Duration::from_millis(500);

/// `CATCURSOR_CONFIG`, else `catcursor/config.toml` in the user's config directory.
pub fn path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("CATCURSOR_CONFIG") {
        return Ok(path.into());
    }
    #[cfg(windows)]
    let directory = PathBuf::from(std::env::var_os("APPDATA").context("APPDATA is not set")?);
    #[cfg(not(windows))]
    let directory = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(directory) if !directory.is_empty() => PathBuf::from(directory),
        _ => PathBuf::from(
            std::env::var_os("HOME").context("neither XDG_CONFIG_HOME nor HOME is set")?,
        )
        .join(".config"),
    };
    Ok(directory.join("catcursor/config.toml"))
}

pub fn parse(text: &str) -> Result<Settings> {
    let settings: Settings = toml::from_str(text)?;
    settings.validate().map_err(|error| anyhow!(error))?;
    Ok(settings)
}

/// The defaults when there is no file.
fn read(path: &Path) -> Result<Settings> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text).with_context(|| format!("config {}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

pub struct Config {
    path: PathBuf,
    stamp: Stamp,
    checked: Instant,
    pub settings: Settings,
}

impl Config {
    pub fn load() -> Result<Self> {
        Self::open(path()?)
    }

    fn open(path: PathBuf) -> Result<Self> {
        let stamp = stamp(&path);
        Ok(Self {
            settings: read(&path)?,
            stamp,
            path,
            checked: Instant::now(),
        })
    }

    /// The previous settings if the file has just changed. A file that cannot be used is
    /// reported once and the settings are kept.
    pub fn poll(&mut self) -> Option<Result<Settings>> {
        if self.checked.elapsed() < CHECK_EVERY {
            return None;
        }
        self.checked = Instant::now();
        self.reload()
    }

    fn reload(&mut self) -> Option<Result<Settings>> {
        let stamp = stamp(&self.path);
        if stamp == self.stamp {
            return None;
        }
        self.stamp = stamp;
        Some(read(&self.path).map(|new| std::mem::replace(&mut self.settings, new)))
    }
}

/// Write the commented default file, never over an existing one.
pub fn init() -> Result<()> {
    let path = path()?;
    if path.exists() {
        bail!("{} already exists", path.display());
    }
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)
            .with_context(|| format!("creating {}", directory.display()))?;
    }
    std::fs::write(&path, TEMPLATE).with_context(|| format!("writing {}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(())
}

pub fn check() -> Result<()> {
    let path = path()?;
    read(&path)?;
    if path.exists() {
        println!("{} is valid", path.display());
    } else {
        println!("no file at {}: using the defaults", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse, Config, TEMPLATE};
    use catcursor_core::Settings;

    #[test]
    fn the_template_spells_out_the_defaults() {
        assert_eq!(parse(TEMPLATE).unwrap(), Settings::default());
        // Commented examples must be valid once enabled.
        let enabled: String = TEMPLATE
            .lines()
            .map(|line| match line.strip_prefix("# ") {
                Some(example) if example.contains(" = ") && !example.contains('`') => example,
                _ => line,
            })
            .collect::<Vec<_>>()
            .join("\n");
        let settings = parse(&enabled).unwrap();
        assert_eq!(settings.durations.len(), 17);
        for (name, &seconds) in &settings.durations {
            let state = catcursor_core::State::from_name(name).unwrap();
            assert_eq!(Settings::default().duration(state), Some(seconds), "{name}");
        }
    }

    #[test]
    fn mistakes_are_named() {
        for (text, expected) in [
            ("scael = 2.0", "scael"),
            ("[reactions]\nleft_click = \"fly\"", "reactions.left_click"),
            ("[follow]\nmax_speed = 0.0", "follow.max_speed"),
        ] {
            let error = format!("{:#}", parse(text).unwrap_err());
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn a_saved_change_is_picked_up_and_a_broken_one_keeps_the_old_settings() {
        let path = std::env::temp_dir().join(format!("catcursor-{}.toml", std::process::id()));
        std::fs::write(&path, "scale = 2.0").unwrap();
        let mut config = Config::open(path.clone()).unwrap();
        assert!(config.reload().is_none());
        std::fs::write(&path, "scale = 1.50").unwrap();
        assert_eq!(config.reload().unwrap().unwrap().scale, 2.0);
        assert_eq!(config.settings.scale, 1.5);
        std::fs::write(&path, "scale = 100.0").unwrap();
        assert!(config.reload().unwrap().is_err());
        assert_eq!(config.settings.scale, 1.5);
        std::fs::remove_file(path).unwrap();
    }
}
