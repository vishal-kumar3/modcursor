//! Reading and writing the config file without losing what the user wrote in it.

use crate::config::{parse, TEMPLATE};
use anyhow::{bail, Context, Result};
use modcursor_core::Settings;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table, TableLike};

pub struct Store {
    pub path: PathBuf,
    /// The file as last read or written; `None` when there was none.
    text: Option<String>,
}

pub enum Saved {
    Written,
    /// Someone else changed the file since it was read; nothing was written.
    Conflict,
}

fn read(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

impl Store {
    pub fn new(path: PathBuf) -> Self {
        Self { path, text: None }
    }

    /// The settings on disk, or the defaults without a file. An unusable file is an error and
    /// is remembered, so that `changed` only reports later edits.
    pub fn load(&mut self) -> Result<Settings> {
        self.text = read(&self.path)?;
        match &self.text {
            Some(text) => parse(text).with_context(|| format!("config {}", self.path.display())),
            None => Ok(Settings::default()),
        }
    }

    pub fn exists(&self) -> bool {
        self.text.is_some()
    }

    pub fn changed(&self) -> bool {
        read(&self.path).is_ok_and(|text| text != self.text)
    }

    /// Write `settings`. With `overwrite`, a file changed by someone else is updated too.
    pub fn save(&mut self, settings: &Settings, overwrite: bool) -> Result<Saved> {
        settings.validate().map_err(anyhow::Error::msg)?;
        let disk = read(&self.path)?;
        if disk != self.text && !overwrite {
            return Ok(Saved::Conflict);
        }
        let text = update(disk.as_deref().unwrap_or(TEMPLATE), settings)
            .with_context(|| format!("not replacing {}", self.path.display()))?;
        write_atomic(&self.path, &text)?;
        self.text = Some(text);
        Ok(Saved::Written)
    }
}

/// `text` with the values that differ from `settings` changed, and nothing else.
pub fn update(text: &str, settings: &Settings) -> Result<String> {
    let old = parse(text)?;
    let mut document: DocumentMut = text.parse().context("parsing the file")?;
    let (old, new) = (value_of(&old)?, value_of(settings)?);
    let mut orphans = String::new();
    merge(document.as_table_mut(), &old, &new, &mut orphans)?;
    if !orphans.is_empty() {
        let trailing = document.trailing().as_str().unwrap_or("").to_owned();
        document.set_trailing(format!("{trailing}{orphans}"));
    }
    let result = document.to_string();
    if parse(&result)? != *settings {
        bail!("the edited file would not read back as the settings shown");
    }
    Ok(result)
}

fn value_of(settings: &Settings) -> Result<toml::Table> {
    toml::Table::try_from(settings).context("serializing the settings")
}

/// Comments belonging to removed entries move to the next entry, or to the end of the file.
fn merge(
    table: &mut dyn TableLike,
    old: &toml::Table,
    new: &toml::Table,
    orphans: &mut String,
) -> Result<()> {
    for key in old.keys().filter(|key| !new.contains_key(*key)) {
        let comments = table
            .key(key)
            .and_then(|key| key.leaf_decor().prefix())
            .and_then(|prefix| prefix.as_str())
            .filter(|prefix| prefix.contains('#'))
            .map(str::to_owned);
        let next = table
            .iter()
            .map(|(name, _)| name.to_owned())
            .skip_while(|name| name != key)
            .nth(1);
        table.remove(key);
        let Some(mut comments) = comments else {
            continue;
        };
        match next.and_then(|next| table.key_mut(&next)) {
            Some(mut next) => {
                let decor = next.leaf_decor_mut();
                comments.push_str(decor.prefix().and_then(|p| p.as_str()).unwrap_or(""));
                decor.set_prefix(comments);
            }
            None => orphans.push_str(&comments),
        }
    }
    for (key, value) in new {
        if old.get(key) == Some(value) {
            continue;
        }
        match value {
            toml::Value::Table(new_table) => {
                if !table.contains_key(key) {
                    table.insert(key, Item::Table(Table::new()));
                }
                let empty = toml::Table::new();
                let old_table = old.get(key).and_then(|v| v.as_table()).unwrap_or(&empty);
                let inner = table
                    .get_mut(key)
                    .and_then(Item::as_table_like_mut)
                    .with_context(|| format!("'{key}' in the file is not a table"))?;
                merge(inner, old_table, new_table, orphans)?;
            }
            value => set(table, key, edit_value(value)?),
        }
    }
    Ok(())
}

fn set(table: &mut dyn TableLike, key: &str, mut value: toml_edit::Value) {
    match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

fn edit_value(value: &toml::Value) -> Result<toml_edit::Value> {
    Ok(match value {
        toml::Value::String(text) => text.as_str().into(),
        toml::Value::Integer(number) => (*number).into(),
        // Every float setting is an f32: write its shortest form, not 0.699999988.
        toml::Value::Float(number) => (*number as f32).to_string().parse::<f64>()?.into(),
        toml::Value::Boolean(flag) => (*flag).into(),
        toml::Value::Array(items) => toml_edit::Value::Array(
            items
                .iter()
                .map(edit_value)
                .collect::<Result<toml_edit::Array>>()?,
        ),
        other => bail!("unsupported setting type {}", other.type_str()),
    })
}

/// Replace `path` in one step, following a symlink so that it stays one.
fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let directory = match target.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(directory).with_context(|| format!("creating {}", directory.display()))?;
    let temporary = directory.join(format!(".config.toml.{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        if let Ok(metadata) = fs::metadata(&target) {
            file.set_permissions(metadata.permissions())?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &target)
    })();
    if result.is_err() {
        // Already failing; a leftover temporary file is harmless.
        let _ = fs::remove_file(&temporary);
    }
    result.with_context(|| format!("writing {}", target.display()))
}

#[cfg(test)]
mod tests;
