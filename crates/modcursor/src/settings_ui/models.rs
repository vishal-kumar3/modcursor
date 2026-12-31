//! The models that can be picked, and importing a new one.

use crate::model::{asset, model_directories, user_models_directory};
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub directory: PathBuf,
}

fn manifest(directory: &Path) -> Result<serde_json::Value> {
    let path = directory.join("manifest.json");
    let bytes = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id != "none"
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Every model the overlay could load, first match of an id wins.
pub fn list() -> Result<Vec<Entry>> {
    Ok(list_in(&model_directories()?))
}

fn list_in(directories: &[PathBuf]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for directory in directories {
        // A search directory that does not exist has no models.
        let Ok(children) = fs::read_dir(directory) else {
            continue;
        };
        for child in children.flatten() {
            let path = child.path();
            let Some(id) = child.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !valid_id(&id)
                || !path.join("manifest.json").is_file()
                || entries.iter().any(|entry| entry.id == id)
            {
                continue;
            }
            // A broken manifest is still listed; its preview says what is wrong.
            let name = manifest(&path)
                .ok()
                .and_then(|manifest| manifest["name"].as_str().map(str::to_owned))
                .unwrap_or_else(|| id.clone());
            entries.push(Entry {
                id,
                name,
                directory: path,
            });
        }
    }
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    entries
}

#[derive(Debug, PartialEq)]
pub enum Import {
    Done(String),
    /// A user model with this id is already there; nothing was changed.
    Exists(String),
}

pub fn import(source: &Path, replace: bool) -> Result<Import> {
    import_into(source, &user_models_directory()?, replace)
}

fn import_into(source: &Path, models: &Path, replace: bool) -> Result<Import> {
    if !source.is_dir() {
        bail!("{} is not a folder", source.display());
    }
    let manifest = manifest(source)?;
    let id = manifest["id"]
        .as_str()
        .context("manifest.json has no string 'id'")?;
    if !valid_id(id) {
        bail!("invalid model id '{id}' (expected [a-z0-9-]+, and not 'none')");
    }
    let destination = models.join(id);
    if destination.exists() && !replace {
        return Ok(Import::Exists(id.to_owned()));
    }

    // The loader checks that the folder is named after the id, so copy first, then validate.
    let staging = models.join(format!(".import-{}", std::process::id()));
    let staged = staging.join(id);
    let result = copy_package(source, &staged, &manifest)
        .and_then(|()| asset::load(&staged).map(|_| ()))
        .and_then(|()| install(&staged, &destination, &staging));
    let cleaned = fs::remove_dir_all(&staging);
    result?;
    cleaned.with_context(|| format!("removing {}", staging.display()))?;
    Ok(Import::Done(id.to_owned()))
}

fn copy_package(source: &Path, staged: &Path, manifest: &serde_json::Value) -> Result<()> {
    fs::create_dir_all(staged).with_context(|| format!("creating {}", staged.display()))?;
    let mut files = vec!["manifest.json", "README.md"];
    files.extend(
        ["glb", "license", "preview"]
            .iter()
            .filter_map(|field| manifest[*field].as_str()),
    );
    for file in files {
        // Only plain names: the manifest must not reach outside its folder.
        if Path::new(file).file_name().and_then(|name| name.to_str()) != Some(file) {
            bail!("manifest file '{file}' must be a plain filename");
        }
        let from = source.join(file);
        // The loader reports the files that are required and missing.
        if from.is_file() {
            fs::copy(&from, staged.join(file))
                .with_context(|| format!("copying {}", from.display()))?;
        }
    }
    Ok(())
}

fn install(staged: &Path, destination: &Path, staging: &Path) -> Result<()> {
    let old = staging.join("replaced");
    let replacing = destination.exists();
    if replacing {
        fs::rename(destination, &old)
            .with_context(|| format!("moving aside {}", destination.display()))?;
    }
    if let Err(error) = fs::rename(staged, destination) {
        if replacing {
            fs::rename(&old, destination)
                .with_context(|| format!("restoring {}", destination.display()))?;
        }
        return Err(error).with_context(|| format!("installing {}", destination.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{import_into, list_in, Import};
    use std::fs;
    use std::path::{Path, PathBuf};

    fn scratch(name: &str) -> PathBuf {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../target/{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn imports_are_validated_and_never_overwrite_unasked() {
        let root = scratch("import-test");
        let (source, models) = (root.join("some folder"), root.join("models"));
        let chicken =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/voxel-chicken");
        fs::create_dir_all(&source).unwrap();
        for file in ["manifest.json", "model.glb", "LICENSE.txt"] {
            fs::copy(chicken.join(file), source.join(file)).unwrap();
        }
        let done = Import::Done("voxel-chicken".into());
        assert_eq!(import_into(&source, &models, false).unwrap(), done);
        assert_eq!(list_in(std::slice::from_ref(&models)).len(), 1);
        assert_eq!(
            import_into(&source, &models, false).unwrap(),
            Import::Exists("voxel-chicken".into())
        );

        // A broken replacement leaves the installed model alone.
        fs::write(source.join("model.glb"), b"junk").unwrap();
        assert!(import_into(&source, &models, true).is_err());
        assert!(
            fs::metadata(models.join("voxel-chicken/model.glb"))
                .unwrap()
                .len()
                > 4
        );
        assert_eq!(fs::read_dir(&models).unwrap().count(), 1);

        let manifest = fs::read_to_string(source.join("manifest.json")).unwrap();
        for id in ["../x", "Upper", "", "none"] {
            let changed = manifest.replace("\"voxel-chicken\"", &format!("\"{id}\""));
            fs::write(source.join("manifest.json"), changed).unwrap();
            let error = import_into(&source, &models, false).unwrap_err();
            assert!(error.to_string().contains("invalid model id"), "{id}");
        }
        fs::remove_dir_all(root).unwrap();
    }
}
