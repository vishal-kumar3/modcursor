use anyhow::{bail, Context, Result};
use catcursor_core::State;
use glam::{Quat, Vec3};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: String,
    name: String,
    species: String,
    version: u32,
    glb: String,
    license: String,
    preview: String,
    scale: f32,
    required_animations: Vec<String>,
    optional_animations: Vec<String>,
    animations: BTreeMap<String, String>,
    fallback: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trs {
    pub t: Vec3,
    pub r: Quat,
    pub s: Vec3,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub rest: Trs,
    pub mesh: Option<usize>,
}

#[derive(Clone, Debug)]
pub enum Keys {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub node: usize,
    pub times: Vec<f32>,
    pub keys: Keys,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub name: String,
    pub duration: f32,
    pub channels: Vec<Channel>,
}

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub nodes: Vec<Node>,
    pub meshes: Vec<Mesh>,
    pub clips: Vec<Clip>,
    pub texture: Texture,
    pub scale: f32,
    pub state_clips: HashMap<&'static str, usize>,
    pub fallback_states: Vec<&'static str>,
}

pub fn load(dir: &Path) -> Result<Model> {
    load_inner(dir).with_context(|| format!("loading model package at {}", dir.display()))
}

fn load_inner(dir: &Path) -> Result<Model> {
    let manifest_path = dir.join("manifest.json");
    let manifest_bytes = fs::read(&manifest_path)
        .with_context(|| format!("reading manifest {}", manifest_path.display()))?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("parsing manifest {}", manifest_path.display()))?;
    validate_manifest(&manifest, dir, &manifest_path)?;

    let glb_path = dir.join(&manifest.glb);
    let glb_size = fs::metadata(&glb_path)
        .with_context(|| format!("checking GLB {}", glb_path.display()))?
        .len();
    if glb_size > 8 * 1024 * 1024 {
        bail!("GLB {} exceeds the 8 MiB limit", glb_path.display());
    }
    let glb_bytes =
        fs::read(&glb_path).with_context(|| format!("reading GLB {}", glb_path.display()))?;
    if glb_bytes.len() > 8 * 1024 * 1024 {
        bail!("GLB {} exceeds the 8 MiB limit", glb_path.display());
    }
    let gltf = gltf::Gltf::from_slice(&glb_bytes)
        .with_context(|| format!("parsing GLB {}", glb_path.display()))?;
    validate_document(&gltf, &glb_path)?;
    let blob = gltf
        .blob
        .as_deref()
        .context("GLB has no embedded binary chunk")
        .with_context(|| format!("reading binary chunk in {}", glb_path.display()))?;

    let mut parents = vec![None; gltf.nodes().count()];
    for node in gltf.nodes() {
        for child in node.children() {
            if parents[child.index()].replace(node.index()).is_some() {
                bail!(
                    "node {} has more than one parent in {}",
                    child.index(),
                    glb_path.display()
                );
            }
        }
    }
    let nodes: Vec<_> = gltf
        .nodes()
        .map(|node| {
            let (translation, rotation, scale) = node.transform().decomposed();
            let trs = Trs {
                t: Vec3::from_array(translation),
                r: Quat::from_array(rotation),
                s: Vec3::from_array(scale),
            };
            if !trs.t.is_finite() || !trs.r.is_finite() || !trs.s.is_finite() {
                bail!(
                    "node {} has a non-finite transform in {}",
                    node.index(),
                    glb_path.display()
                );
            }
            Ok(Node {
                name: node.name().unwrap_or("").to_owned(),
                parent: parents[node.index()],
                rest: trs,
                mesh: node.mesh().map(|mesh| mesh.index()),
            })
        })
        .collect::<Result<_>>()?;

    let mut mesh_data = Vec::new();
    let mut texture_index = None;
    for mesh in gltf.meshes() {
        if mesh.weights().is_some() {
            bail!(
                "mesh '{}' has morph weights in {}",
                mesh.name().unwrap_or(""),
                glb_path.display()
            );
        }
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                bail!(
                    "mesh '{}' has a non-triangle primitive in {}",
                    mesh.name().unwrap_or(""),
                    glb_path.display()
                );
            }
            if primitive.morph_targets().next().is_some() {
                bail!(
                    "mesh '{}' has morph targets in {}",
                    mesh.name().unwrap_or(""),
                    glb_path.display()
                );
            }
            let material = primitive.material();
            if material.alpha_mode() != gltf::material::AlphaMode::Opaque {
                bail!(
                    "material '{}' is not OPAQUE in {}",
                    material.name().unwrap_or(""),
                    glb_path.display()
                );
            }
            let info = material
                .pbr_metallic_roughness()
                .base_color_texture()
                .with_context(|| {
                    format!(
                        "material '{}' has no base colour texture in {}",
                        material.name().unwrap_or(""),
                        glb_path.display()
                    )
                })?;
            let source = info.texture().source();
            if let Some(expected) = texture_index {
                if expected != source.index() {
                    bail!(
                        "model references multiple base colour images in {}",
                        glb_path.display()
                    );
                }
            } else {
                texture_index = Some(source.index());
            }

            let reader = primitive.reader(|buffer| match buffer.source() {
                gltf::buffer::Source::Bin => Some(blob),
                gltf::buffer::Source::Uri(_) => None,
            });
            let positions = reader
                .read_positions()
                .with_context(|| {
                    format!(
                        "mesh '{}' is missing POSITION data in {}",
                        mesh.name().unwrap_or(""),
                        glb_path.display()
                    )
                })?
                .map(Vec3::from_array)
                .collect::<Vec<_>>();
            let normals = reader
                .read_normals()
                .with_context(|| {
                    format!(
                        "mesh '{}' is missing NORMAL data in {}",
                        mesh.name().unwrap_or(""),
                        glb_path.display()
                    )
                })?
                .map(Vec3::from_array)
                .collect::<Vec<_>>();
            let uvs = reader
                .read_tex_coords(0)
                .with_context(|| {
                    format!(
                        "mesh '{}' is missing TEXCOORD_0 data in {}",
                        mesh.name().unwrap_or(""),
                        glb_path.display()
                    )
                })?
                .into_f32()
                .map(|uv| [uv[0], uv[1]])
                .collect::<Vec<_>>();
            if positions.len() != normals.len() || positions.len() != uvs.len() {
                bail!(
                    "mesh '{}' has mismatched vertex attributes in {}",
                    mesh.name().unwrap_or(""),
                    glb_path.display()
                );
            }
            let base_index = u32::try_from(vertices.len()).context("too many mesh vertices")?;
            for ((position, normal), uv) in positions.into_iter().zip(normals).zip(uvs) {
                if !position.is_finite() || !normal.is_finite() || !uv.iter().all(|v| v.is_finite())
                {
                    bail!(
                        "mesh '{}' has non-finite vertex data in {}",
                        mesh.name().unwrap_or(""),
                        glb_path.display()
                    );
                }
                vertices.push(Vertex {
                    position,
                    normal,
                    uv,
                });
            }
            let primitive_indices = reader
                .read_indices()
                .map(|values| values.into_u32().collect::<Vec<_>>())
                .unwrap_or_else(|| (0..(vertices.len() as u32 - base_index)).collect());
            if primitive_indices.len() % 3 != 0
                || primitive_indices
                    .iter()
                    .any(|index| *index >= vertices.len() as u32 - base_index)
            {
                bail!(
                    "mesh '{}' has invalid triangle indices in {}",
                    mesh.name().unwrap_or(""),
                    glb_path.display()
                );
            }
            indices.extend(
                primitive_indices
                    .into_iter()
                    .map(|index| index + base_index),
            );
        }
        mesh_data.push(Mesh { vertices, indices });
    }
    let texture_index = texture_index.context("model has no base colour texture")?;
    let image = gltf
        .images()
        .nth(texture_index)
        .context("base colour texture image is missing")?;
    let (texture_bytes, mime_type) = match image.source() {
        gltf::image::Source::View { view, mime_type } => {
            let start = view.offset();
            let end = start
                .checked_add(view.length())
                .context("image buffer view length overflow")?;
            let bytes = blob.get(start..end).with_context(|| {
                format!(
                    "image buffer view is out of bounds in {}",
                    glb_path.display()
                )
            })?;
            (bytes, mime_type)
        }
        gltf::image::Source::Uri { uri, .. } => {
            bail!(
                "external image URI '{uri}' is not supported in {}",
                glb_path.display()
            )
        }
    };
    if mime_type != "image/png" {
        bail!("base colour texture must be PNG in {}", glb_path.display());
    }
    let texture = decode_png(texture_bytes).with_context(|| {
        format!(
            "decoding embedded base colour PNG in {}",
            glb_path.display()
        )
    })?;

    let mut clips = Vec::new();
    let mut clip_indices = HashMap::new();
    for animation in gltf.animations() {
        let name = animation
            .name()
            .with_context(|| format!("unnamed animation in {}", glb_path.display()))?
            .to_owned();
        let mut channels = Vec::new();
        let mut duration: f32 = 0.0;
        for channel in animation.channels() {
            let sampler = channel.sampler();
            if sampler.interpolation() != gltf::animation::Interpolation::Linear {
                bail!(
                    "animation '{name}' uses non-LINEAR interpolation in {}",
                    glb_path.display()
                );
            }
            let reader = channel.reader(|buffer| match buffer.source() {
                gltf::buffer::Source::Bin => Some(blob),
                gltf::buffer::Source::Uri(_) => None,
            });
            let times = reader
                .read_inputs()
                .with_context(|| {
                    format!(
                        "animation '{name}' has no key times in {}",
                        glb_path.display()
                    )
                })?
                .collect::<Vec<_>>();
            if times.is_empty()
                || times.iter().any(|time| !time.is_finite())
                || times.windows(2).any(|pair| pair[0] >= pair[1])
            {
                bail!(
                    "animation '{name}' has non-increasing key times in {}",
                    glb_path.display()
                );
            }
            duration = duration.max(*times.last().unwrap());
            let node = channel.target().node().index();
            let keys = match (channel.target().property(), reader.read_outputs()) {
                (
                    gltf::animation::Property::Translation,
                    Some(gltf::animation::util::ReadOutputs::Translations(values)),
                ) => Keys::Translation(values.map(Vec3::from_array).collect()),
                (
                    gltf::animation::Property::Rotation,
                    Some(gltf::animation::util::ReadOutputs::Rotations(values)),
                ) => Keys::Rotation(values.into_f32().map(Quat::from_array).collect()),
                (
                    gltf::animation::Property::Scale,
                    Some(gltf::animation::util::ReadOutputs::Scales(values)),
                ) => Keys::Scale(values.map(Vec3::from_array).collect()),
                (gltf::animation::Property::MorphTargetWeights, _) => {
                    bail!(
                        "animation '{name}' targets morph weights in {}",
                        glb_path.display()
                    )
                }
                _ => bail!(
                    "animation '{name}' has invalid key values in {}",
                    glb_path.display()
                ),
            };
            let key_count = match &keys {
                Keys::Translation(values) | Keys::Scale(values) => values.len(),
                Keys::Rotation(values) => values.len(),
            };
            if key_count != times.len() {
                bail!(
                    "animation '{name}' has mismatched input/output counts in {}",
                    glb_path.display()
                );
            }
            channels.push(Channel { node, times, keys });
        }
        if !duration.is_finite() || duration <= 0.0 {
            bail!(
                "animation '{name}' has invalid duration in {}",
                glb_path.display()
            );
        }
        let index = clips.len();
        if clip_indices.insert(name.clone(), index).is_some() {
            bail!("duplicate animation '{name}' in {}", glb_path.display());
        }
        clips.push(Clip {
            name,
            duration,
            channels,
        });
    }

    for name in &manifest.required_animations {
        clip_index(&manifest, name, &clip_indices, &manifest_path, &glb_path)
            .with_context(|| format!("required animation '{name}'"))?;
    }
    let mut state_clips = HashMap::new();
    let mut fallback_states = Vec::new();
    for state in State::ALL {
        let state_name = state.as_str();
        let clip_index = clip_index(
            &manifest,
            state_name,
            &clip_indices,
            &manifest_path,
            &glb_path,
        )
        .with_context(|| format!("state '{state_name}'"))?;
        if !manifest.animations.contains_key(state_name) {
            fallback_states.push(state_name);
        }
        state_clips.insert(state_name, clip_index);
    }

    Ok(Model {
        nodes,
        meshes: mesh_data,
        clips,
        texture,
        scale: manifest.scale,
        state_clips,
        fallback_states,
    })
}

fn validate_manifest(manifest: &Manifest, dir: &Path, path: &Path) -> Result<()> {
    if manifest.version != 1 {
        bail!(
            "unsupported manifest version {} in {}",
            manifest.version,
            path.display()
        );
    }
    let directory_name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .context("model directory name is not valid UTF-8")?;
    if manifest.id != directory_name {
        bail!(
            "manifest id '{}' does not match model directory '{}' in {}",
            manifest.id,
            directory_name,
            path.display()
        );
    }
    if manifest.name.trim().is_empty() || manifest.species.trim().is_empty() {
        bail!(
            "manifest name and species must be nonempty in {}",
            path.display()
        );
    }
    if !manifest.scale.is_finite() || !(0.25..=4.0).contains(&manifest.scale) {
        bail!(
            "manifest scale must be finite and in 0.25..=4.0 in {}",
            path.display()
        );
    }
    if manifest.preview.trim().is_empty() {
        bail!("manifest preview must be nonempty in {}", path.display());
    }
    for (field, filename) in [("glb", &manifest.glb), ("license", &manifest.license)] {
        if !is_plain_filename(filename) {
            bail!(
                "manifest {field} must be a plain filename, got '{filename}' in {}",
                path.display()
            );
        }
        let file_path = dir.join(filename);
        if !file_path.is_file() {
            bail!(
                "manifest {field} file does not exist: {}",
                file_path.display()
            );
        }
    }
    for name in manifest
        .required_animations
        .iter()
        .chain(manifest.optional_animations.iter())
    {
        if name.trim().is_empty() {
            bail!(
                "manifest contains an empty animation name in {}",
                path.display()
            );
        }
    }
    Ok(())
}

fn is_plain_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\'])
        && name != "."
        && name != ".."
        && Path::new(name).components().count() == 1
        && Path::new(name).file_name().and_then(|value| value.to_str()) == Some(name)
}

fn resolve<'a>(manifest: &'a Manifest, name: &'a str) -> Result<&'a str> {
    let mut key = name;
    for _ in 0..=manifest.fallback.len() {
        if let Some(clip) = manifest.animations.get(key) {
            return Ok(clip);
        }
        key = manifest
            .fallback
            .get(key)
            .with_context(|| format!("no animation or fallback for '{key}'"))?;
    }
    bail!("fallback cycle at '{name}'")
}

fn clip_index(
    manifest: &Manifest,
    name: &str,
    clips: &HashMap<String, usize>,
    manifest_path: &Path,
    glb_path: &Path,
) -> Result<usize> {
    let clip = resolve(manifest, name)
        .with_context(|| format!("resolving '{name}' in {}", manifest_path.display()))?;
    clips.get(clip).copied().with_context(|| {
        format!(
            "'{name}' resolves to missing clip '{clip}' in {}",
            glb_path.display()
        )
    })
}

fn validate_document(gltf: &gltf::Gltf, path: &Path) -> Result<()> {
    if let Some(extension) = gltf.extensions_required().next() {
        bail!(
            "required extension '{extension}' is unsupported in {}",
            path.display()
        );
    }
    if gltf.skins().next().is_some() {
        bail!("skinned models are unsupported in {}", path.display());
    }
    if gltf
        .buffers()
        .any(|buffer| matches!(buffer.source(), gltf::buffer::Source::Uri(_)))
    {
        bail!("external buffer URI is unsupported in {}", path.display());
    }
    if gltf
        .images()
        .any(|image| matches!(image.source(), gltf::image::Source::Uri { .. }))
    {
        bail!("external image URI is unsupported in {}", path.display());
    }
    if gltf.nodes().any(|node| node.weights().is_some()) {
        bail!("node morph weights are unsupported in {}", path.display());
    }
    Ok(())
}

fn decode_png(bytes: &[u8]) -> Result<Texture> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().context("invalid PNG header")?;
    let mut decoded = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut decoded)
        .context("invalid PNG data")?;
    if info.bit_depth != png::BitDepth::Eight {
        bail!("base colour PNG must expand to 8 bits per channel");
    }
    let channels = info.color_type.samples() as usize;
    let expected = (info.width as usize)
        .checked_mul(info.height as usize)
        .and_then(|pixels| pixels.checked_mul(channels))
        .context("PNG dimensions overflow")?;
    if info.buffer_size() != expected {
        bail!("PNG decoded to an unsupported row layout");
    }
    let source = &decoded[..info.buffer_size()];
    let mut rgba = Vec::with_capacity(info.width as usize * info.height as usize * 4);
    for pixel in source.chunks_exact(channels) {
        match info.color_type {
            png::ColorType::Grayscale => {
                rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], 255])
            }
            png::ColorType::GrayscaleAlpha => {
                rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]])
            }
            png::ColorType::Rgb => rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]),
            png::ColorType::Rgba => rgba.extend_from_slice(pixel),
            png::ColorType::Indexed => bail!("palette PNG was not expanded"),
        }
    }
    Ok(Texture {
        width: info.width,
        height: info.height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::{clip_index, is_plain_filename, load, resolve, validate_document, Manifest};
    use std::collections::{BTreeMap, HashMap};
    use std::path::Path;

    #[test]
    fn shipped_package_loads_and_every_brain_state_resolves() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/voxel-chicken");
        let model = load(&dir).unwrap();
        assert_eq!(model.state_clips.len(), catcursor_core::State::ALL.len());
        assert!(model.fallback_states.contains(&"sleep"));
        assert_eq!(model.texture.width, 256);
        assert_eq!(model.texture.height, 256);
        assert_eq!(
            model
                .nodes
                .iter()
                .find(|node| node.name == "Chicken")
                .unwrap()
                .rest
                .t,
            glam::Vec3::ZERO
        );
        assert!(
            model
                .nodes
                .iter()
                .find(|node| node.name == "Head")
                .unwrap()
                .rest
                .t
                .z
                > 0.0
        );
        let lowest_y = model
            .nodes
            .iter()
            .filter_map(|node| node.mesh.map(|mesh| (node, mesh)))
            .flat_map(|(node, mesh)| {
                let mut offset = node.rest.t;
                let mut parent = node.parent;
                while let Some(index) = parent {
                    offset += model.nodes[index].rest.t;
                    parent = model.nodes[index].parent;
                }
                model.meshes[mesh]
                    .vertices
                    .iter()
                    .map(move |vertex| vertex.position.y + offset.y)
            })
            .fold(f32::INFINITY, f32::min);
        assert!(
            lowest_y.abs() < 1e-6,
            "feet should rest at y=0, got {lowest_y}"
        );

        let clip = |state| model.clips[model.state_clips[state]].name.as_str();
        assert_eq!(clip("idle"), "Idle");
        assert_eq!(clip("walk"), "Walk");
        assert_eq!(clip("run"), "Walk");
        assert_eq!(clip("paw_both"), "Flap");
    }

    #[test]
    fn manifest_fallback_resolution_rejects_missing_entries_and_cycles() {
        let mut manifest = Manifest {
            id: "fixture".into(),
            name: "fixture".into(),
            species: "fixture".into(),
            version: 1,
            glb: "model.glb".into(),
            license: "LICENSE.txt".into(),
            preview: "preview.png".into(),
            scale: 1.0,
            required_animations: vec![],
            optional_animations: vec![],
            animations: BTreeMap::from([("idle".into(), "Idle".into())]),
            fallback: BTreeMap::from([("sit".into(), "idle".into())]),
        };
        assert_eq!(resolve(&manifest, "sit").unwrap(), "Idle");
        assert!(resolve(&manifest, "missing").is_err());
        manifest.fallback = BTreeMap::from([
            ("sit".into(), "sleep".into()),
            ("sleep".into(), "sit".into()),
        ]);
        assert!(resolve(&manifest, "sit")
            .unwrap_err()
            .to_string()
            .contains("cycle"));
        manifest.fallback.clear();
        assert!(clip_index(
            &manifest,
            "idle",
            &HashMap::new(),
            Path::new("manifest.json"),
            Path::new("model.glb")
        )
        .unwrap_err()
        .to_string()
        .contains("missing clip"));
    }

    #[test]
    fn skinned_gltf_documents_are_rejected() {
        let bytes = br#"{"asset":{"version":"2.0"},"skins":[{"joints":[]}]}"#;
        let gltf = gltf::Gltf::from_slice_without_validation(bytes).unwrap();
        let error = validate_document(&gltf, Path::new("skinned.glb")).unwrap_err();
        assert!(error.to_string().contains("skinned models are unsupported"));
        assert!(error.to_string().contains("skinned.glb"));
    }

    #[test]
    fn model_files_must_be_plain_names() {
        for invalid in ["", ".", "..", "../x", "sub/file", "sub\\file"] {
            assert!(!is_plain_filename(invalid), "{invalid}");
        }
        assert!(is_plain_filename("model.glb"));
    }
}
