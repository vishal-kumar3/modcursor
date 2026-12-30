use super::anim::{BoneOffset, Segment, StateAnim};
use super::ball;
use super::effects;
use super::root::{Curve, Overrides};
use anyhow::{bail, Context, Result};
use catcursor_core::State;
use glam::{Mat4, Quat, Vec3};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    animations: BTreeMap<String, Entry>,
    fallback: BTreeMap<String, String>,
    /// Height in model units that rotations turn about.
    pivot_y: Option<f32>,
    /// Canvas pixels added to every state's vertical position.
    #[serde(default)]
    offset_y: f32,
    #[serde(default)]
    anchors: BTreeMap<String, AnchorSpec>,
    #[serde(default)]
    effects: effects::Layout,
    #[serde(default)]
    ball: BallSpec,
}

/// How the model curls up; without it the mesh is only rounded off.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct BallSpec {
    bones: BTreeMap<String, TuckSpec>,
    roundness: Option<f32>,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct TuckSpec {
    rx: f32,
    ry: f32,
    rz: f32,
    #[serde(rename = "move")]
    shift: [f32; 3],
    scale: f32,
}

impl Default for TuckSpec {
    fn default() -> Self {
        Self {
            rx: 0.0,
            ry: 0.0,
            rz: 0.0,
            shift: [0.0; 3],
            scale: 1.0,
        }
    }
}

/// A state's manifest mapping: a clip name, or an object with timing options.
#[derive(Deserialize)]
#[serde(try_from = "serde_json::Value")]
enum Entry {
    Clip(String),
    Spec(Box<Spec>),
}

impl TryFrom<serde_json::Value> for Entry {
    type Error = String;

    fn try_from(value: serde_json::Value) -> Result<Self, String> {
        match value {
            serde_json::Value::String(clip) => Ok(Self::Clip(clip)),
            object @ serde_json::Value::Object(_) => serde_json::from_value(object)
                .map(Self::Spec)
                .map_err(|error| format!("animation object: {error}")),
            other => Err(format!(
                "animation must be a clip name or an object, got {other}"
            )),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    clip: String,
    from: Option<f32>,
    to: Option<f32>,
    hold_at: Option<f32>,
    #[serde(default)]
    reverse: bool,
    duration: Option<f32>,
    /// Further pieces played after this one.
    #[serde(default)]
    then: Vec<Spec>,
    #[serde(default)]
    root: Overrides,
    /// Comma-separated bone names → `rx`/`ry`/`rz` curves in degrees.
    #[serde(default)]
    bones: BTreeMap<String, BoneSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoneSpec {
    rx: Option<Curve>,
    ry: Option<Curve>,
    rz: Option<Curve>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnchorSpec {
    node: String,
    /// Mesh bind space for a skin joint, node-local otherwise.
    at: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub node: usize,
    /// Set when `node` is a joint: maps mesh bind space into the node.
    pub inverse_bind: Option<Mat4>,
    pub at: Vec3,
}

/// Everything in a package beyond geometry and the state-to-clip mapping.
#[derive(Clone, Debug)]
pub struct Setup {
    pub pivot_y: f32,
    pub offset_y: f32,
    /// States whose manifest entry is an object.
    pub states: HashMap<&'static str, (StateAnim, Overrides)>,
    /// Beak, left eye, right eye, head top.
    pub anchors: [Option<Anchor>; 4],
    pub effects: effects::Layout,
    pub ball: ball::Setup,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            pivot_y: 0.255,
            offset_y: 0.0,
            states: HashMap::new(),
            anchors: [None; 4],
            effects: Default::default(),
            ball: Default::default(),
        }
    }
}

/// Anchor names with the chicken's `Head`-space positions, used when a manifest has none.
const ANCHORS: [(&str, [f32; 3]); 4] = [
    ("beak", [0.0, 0.09, 0.12]),
    ("eye_l", [0.06, 0.105, 0.045]),
    ("eye_r", [-0.06, 0.105, 0.045]),
    ("head_top", [0.0, 0.21, 0.045]),
];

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
    pub skin: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse_bind: Vec<Mat4>,
}

#[derive(Clone, Copy, Debug)]
pub struct Influence {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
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
    /// One entry per vertex for skinned meshes, empty otherwise.
    pub influences: Vec<Influence>,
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
    pub skins: Vec<Skin>,
    pub clips: Vec<Clip>,
    pub texture: Texture,
    pub scale: f32,
    pub state_clips: HashMap<&'static str, usize>,
    pub setup: Setup,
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
                skin: node.skin().map(|skin| skin.index()),
            })
        })
        .collect::<Result<_>>()?;

    let mut mesh_data = Vec::new();
    let mut texture_index = None;
    for mesh in gltf.meshes() {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut influences = Vec::new();
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                bail!(
                    "mesh '{}' has a non-triangle primitive in {}",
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
            let skinned =
                read_influences(&primitive, blob, positions.len()).with_context(|| {
                    format!(
                        "mesh '{}' has invalid skin attributes in {}",
                        mesh.name().unwrap_or(""),
                        glb_path.display()
                    )
                })?;
            if !vertices.is_empty() && influences.is_empty() != skinned.is_empty() {
                bail!(
                    "mesh '{}' mixes skinned and unskinned primitives in {}",
                    mesh.name().unwrap_or(""),
                    glb_path.display()
                );
            }
            influences.extend(skinned);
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
        mesh_data.push(Mesh {
            vertices,
            indices,
            influences,
        });
    }
    let skins = load_skins(&gltf, blob, &nodes, &mesh_data)
        .with_context(|| format!("reading skins in {}", glb_path.display()))?;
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
            let valid_values = match &keys {
                Keys::Translation(values) | Keys::Scale(values) => {
                    values.iter().all(|value| value.is_finite())
                }
                Keys::Rotation(values) => values
                    .iter()
                    .all(|value| value.is_finite() && value.length_squared() > f32::EPSILON),
            };
            if !valid_values {
                bail!(
                    "animation '{name}' has non-finite or invalid key values in {}",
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
        state_clips.insert(state_name, clip_index);
    }
    let setup = load_setup(&manifest, &nodes, &skins, &clips, &clip_indices)
        .with_context(|| format!("in manifest {}", manifest_path.display()))?;

    Ok(Model {
        setup,
        nodes,
        meshes: mesh_data,
        skins,
        clips,
        texture,
        scale: manifest.scale,
        state_clips,
    })
}

fn read_influences(
    primitive: &gltf::Primitive,
    blob: &[u8],
    vertex_count: usize,
) -> Result<Vec<Influence>> {
    use gltf::accessor::{DataType, Dimensions};
    let (joints, weights) = match (
        primitive.get(&gltf::Semantic::Joints(0)),
        primitive.get(&gltf::Semantic::Weights(0)),
    ) {
        (None, None) => return Ok(Vec::new()),
        (Some(joints), Some(weights)) => (joints, weights),
        _ => bail!("JOINTS_0 and WEIGHTS_0 must be present together"),
    };
    if joints.dimensions() != Dimensions::Vec4
        || !matches!(joints.data_type(), DataType::U8 | DataType::U16)
    {
        bail!("JOINTS_0 must be VEC4 of u8 or u16");
    }
    if weights.dimensions() != Dimensions::Vec4 || weights.data_type() != DataType::F32 {
        bail!("WEIGHTS_0 must be VEC4 of f32");
    }
    let reader = primitive.reader(|buffer| match buffer.source() {
        gltf::buffer::Source::Bin => Some(blob),
        gltf::buffer::Source::Uri(_) => None,
    });
    let joints: Vec<_> = reader
        .read_joints(0)
        .context("JOINTS_0 data is out of bounds")?
        .into_u16()
        .collect();
    let weights: Vec<_> = reader
        .read_weights(0)
        .context("WEIGHTS_0 data is out of bounds")?
        .into_f32()
        .collect();
    if joints.len() != vertex_count || weights.len() != vertex_count {
        bail!("skin attribute count does not match POSITION");
    }
    joints
        .into_iter()
        .zip(weights)
        .map(|(joints, weights)| {
            check_weights(weights)?;
            Ok(Influence { joints, weights })
        })
        .collect()
}

fn check_weights(weights: [f32; 4]) -> Result<()> {
    let sum: f32 = weights.iter().sum();
    if !weights.iter().all(|w| w.is_finite() && *w >= 0.0) || (sum - 1.0).abs() > 1e-3 {
        bail!("WEIGHTS_0 must be non-negative and sum to 1, got {weights:?}");
    }
    Ok(())
}

fn load_skins(
    gltf: &gltf::Gltf,
    blob: &[u8],
    nodes: &[Node],
    meshes: &[Mesh],
) -> Result<Vec<Skin>> {
    use gltf::accessor::{DataType, Dimensions};
    let mut in_scene = HashSet::new();
    let mut pending: Vec<_> = gltf
        .default_scene()
        .or_else(|| gltf.scenes().next())
        .map(|scene| scene.nodes().collect())
        .unwrap_or_default();
    while let Some(node) = pending.pop() {
        if in_scene.insert(node.index()) {
            pending.extend(node.children());
        }
    }

    let skins = gltf
        .skins()
        .map(|skin| {
            let joints: Vec<_> = skin.joints().map(|joint| joint.index()).collect();
            if let Some(joint) = joints.iter().find(|joint| !in_scene.contains(joint)) {
                bail!("joint node {joint} is not in the scene");
            }
            let accessor = skin
                .inverse_bind_matrices()
                .context("skin has no inverseBindMatrices")?;
            if accessor.dimensions() != Dimensions::Mat4
                || accessor.data_type() != DataType::F32
                || accessor.count() != joints.len()
            {
                bail!("inverseBindMatrices must be one f32 MAT4 per joint");
            }
            let inverse_bind: Vec<_> = skin
                .reader(|buffer| match buffer.source() {
                    gltf::buffer::Source::Bin => Some(blob),
                    gltf::buffer::Source::Uri(_) => None,
                })
                .read_inverse_bind_matrices()
                .context("inverseBindMatrices data is out of bounds")?
                .map(|matrix| Mat4::from_cols_array_2d(&matrix))
                .collect();
            if inverse_bind.len() != joints.len() || !inverse_bind.iter().all(Mat4::is_finite) {
                bail!("inverseBindMatrices data is invalid");
            }
            Ok(Skin {
                joints,
                inverse_bind,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let mut mesh_skins = HashMap::new();
    for (index, node) in nodes.iter().enumerate() {
        let Some(mesh) = node.mesh else {
            if node.skin.is_some() {
                bail!("node {index} has a skin but no mesh");
            }
            continue;
        };
        if *mesh_skins.entry(mesh).or_insert(node.skin) != node.skin {
            bail!("mesh {mesh} is used with more than one skin");
        }
        let influences = &meshes[mesh].influences;
        match node.skin {
            None if !influences.is_empty() => bail!("node {index} has joint data but no skin"),
            None => {}
            Some(_) if influences.is_empty() => {
                bail!("node {index} has a skin but its mesh has no JOINTS_0/WEIGHTS_0")
            }
            Some(skin) => {
                let count = skins[skin].joints.len();
                if influences
                    .iter()
                    .flat_map(|influence| influence.joints)
                    .any(|joint| usize::from(joint) >= count)
                {
                    bail!("mesh {mesh} references a joint outside its skin");
                }
            }
        }
    }
    Ok(skins)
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
    if !manifest.fallback.is_empty() {
        bail!("manifest fallback must be empty in {}", path.display());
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

fn clip_index(
    manifest: &Manifest,
    name: &str,
    clips: &HashMap<String, usize>,
    manifest_path: &Path,
    glb_path: &Path,
) -> Result<usize> {
    let entry = manifest.animations.get(name).with_context(|| {
        format!(
            "no animation mapping for '{name}' in {}",
            manifest_path.display()
        )
    })?;
    let clip = match entry {
        Entry::Clip(clip) => clip,
        Entry::Spec(spec) => &spec.clip,
    };
    clips.get(clip).copied().with_context(|| {
        format!(
            "'{name}' resolves to missing clip '{clip}' in {}",
            glb_path.display()
        )
    })
}

fn load_setup(
    manifest: &Manifest,
    nodes: &[Node],
    skins: &[Skin],
    clips: &[Clip],
    clip_indices: &HashMap<String, usize>,
) -> Result<Setup> {
    let mut states = HashMap::new();
    for (name, entry) in &manifest.animations {
        let loaded = match entry {
            Entry::Clip(clip) => {
                if !clip_indices.contains_key(clip) {
                    bail!("'{name}' resolves to missing clip '{clip}'");
                }
                continue;
            }
            Entry::Spec(spec) => load_spec(spec, nodes, clips, clip_indices)
                .with_context(|| format!("animation object '{name}'"))?,
        };
        if let Some(state) = State::ALL.iter().find(|state| state.as_str() == name) {
            states.insert(state.as_str(), loaded);
        }
    }

    let pivot_y = manifest.pivot_y.unwrap_or(Setup::default().pivot_y);
    if !pivot_y.is_finite() || !manifest.offset_y.is_finite() {
        bail!("pivot_y and offset_y must be finite");
    }
    if let Some(name) = manifest
        .anchors
        .keys()
        .find(|name| !ANCHORS.iter().any(|(known, _)| known == name))
    {
        bail!("unknown anchor '{name}'");
    }
    let mut anchors = [None; 4];
    for (slot, (name, fallback)) in anchors.iter_mut().zip(ANCHORS) {
        let (node_name, at) = match manifest.anchors.get(name) {
            Some(spec) => (spec.node.as_str(), spec.at),
            None => ("Head", fallback),
        };
        let Some(node) = nodes.iter().position(|node| node.name == node_name) else {
            if manifest.anchors.contains_key(name) {
                bail!("anchor '{name}' names missing node '{node_name}'");
            }
            continue;
        };
        let inverse_bind = skins.iter().find_map(|skin| {
            let joint = skin.joints.iter().position(|&joint| joint == node)?;
            Some(skin.inverse_bind[joint])
        });
        *slot = Some(Anchor {
            node,
            inverse_bind,
            at: Vec3::from_array(at),
        });
    }

    Ok(Setup {
        pivot_y,
        offset_y: manifest.offset_y,
        states,
        anchors,
        effects: manifest.effects.clone(),
        ball: load_ball(&manifest.ball, nodes)?,
    })
}

fn load_ball(spec: &BallSpec, nodes: &[Node]) -> Result<ball::Setup> {
    let mut tucks = Vec::new();
    for (name, tuck) in &spec.bones {
        let node = nodes
            .iter()
            .position(|node| &node.name == name)
            .with_context(|| format!("ball: missing bone '{name}'"))?;
        let values = [tuck.rx, tuck.ry, tuck.rz, tuck.scale];
        if !values.iter().chain(&tuck.shift).all(|v| v.is_finite()) || tuck.scale <= 0.0 {
            bail!("ball: bone '{name}' needs finite values and a positive scale");
        }
        tucks.push(ball::Tuck {
            node,
            rotation: [tuck.rx, tuck.ry, tuck.rz],
            shift: Vec3::from_array(tuck.shift),
            scale: tuck.scale,
        });
    }
    tucks.sort_by_key(|tuck| depth(nodes, tuck.node));
    let roundness = spec.roundness.unwrap_or(ball::Setup::default().roundness);
    if !(0.0..=1.0).contains(&roundness) {
        bail!("ball: roundness must be between 0 and 1");
    }
    Ok(ball::Setup { tucks, roundness })
}

/// Number of parents above a node.
fn depth(nodes: &[Node], mut node: usize) -> usize {
    let mut depth = 0;
    while let Some(parent) = nodes[node].parent {
        node = parent;
        depth += 1;
    }
    depth
}

fn load_spec(
    spec: &Spec,
    nodes: &[Node],
    clips: &[Clip],
    clip_indices: &HashMap<String, usize>,
) -> Result<(StateAnim, Overrides)> {
    let mut segments = Vec::new();
    for (index, piece) in std::iter::once(spec).chain(&spec.then).enumerate() {
        if index > 0
            && (!piece.then.is_empty()
                || !piece.bones.is_empty()
                || piece.root.curves().next().is_some())
        {
            bail!("'then' pieces may only set clip timing");
        }
        let clip = *clip_indices
            .get(&piece.clip)
            .with_context(|| format!("missing clip '{}'", piece.clip))?;
        let length = clips[clip].duration;
        let from = piece.from.unwrap_or(0.0);
        let to = piece.to.unwrap_or(length);
        let inside = |time: f32| time.is_finite() && (0.0..=length + 0.01).contains(&time);
        if !inside(from) || !inside(to) || from >= to || !piece.hold_at.is_none_or(inside) {
            bail!(
                "times must lie inside clip '{}' (0..{length} s)",
                piece.clip
            );
        }
        let duration = piece.duration.unwrap_or(if piece.hold_at.is_some() {
            length
        } else {
            to - from
        });
        if !duration.is_finite() || duration <= 0.0 {
            bail!("duration must be positive");
        }
        segments.push(Segment {
            clip,
            from,
            to,
            hold_at: piece.hold_at,
            reverse: piece.reverse,
            duration,
        });
    }

    let mut bones = Vec::new();
    for (names, curves) in &spec.bones {
        for name in names.split(',') {
            let node = nodes
                .iter()
                .position(|node| node.name == name)
                .with_context(|| format!("missing bone '{name}'"))?;
            let rotation = [curves.rx.clone(), curves.ry.clone(), curves.rz.clone()];
            bones.push(BoneOffset { node, rotation });
        }
    }
    bones.sort_by_key(|bone| depth(nodes, bone.node));

    let bone_curves = bones.iter().flat_map(|bone| bone.rotation.iter().flatten());
    if !spec.root.curves().chain(bone_curves).all(Curve::is_valid) {
        bail!("curves need finite values and increasing key times");
    }
    Ok((StateAnim { segments, bones }, spec.root.clone()))
}

fn validate_document(gltf: &gltf::Gltf, path: &Path) -> Result<()> {
    if let Some(extension) = gltf.extensions_required().next() {
        bail!(
            "required extension '{extension}' is unsupported in {}",
            path.display()
        );
    }
    for mesh in gltf.meshes() {
        let name = mesh.name().unwrap_or("");
        if mesh.weights().is_some() {
            bail!("mesh '{name}' has morph weights in {}", path.display());
        }
        for primitive in mesh.primitives() {
            if primitive.morph_targets().next().is_some() {
                bail!("mesh '{name}' has morph targets in {}", path.display());
            }
            for (semantic, _) in primitive.attributes() {
                use gltf::Semantic::{Joints, Normals, Positions, TexCoords, Weights};
                if !matches!(
                    semantic,
                    Positions | Normals | TexCoords(0) | Joints(0) | Weights(0)
                ) {
                    bail!(
                        "mesh '{name}' has unsupported attribute {} in {}",
                        semantic.to_string(),
                        path.display()
                    );
                }
            }
        }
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
    use super::{check_weights, clip_index, is_plain_filename, load, validate_document, Manifest};
    use std::collections::{BTreeMap, HashMap};
    use std::path::Path;

    #[test]
    fn shipped_package_loads_and_every_brain_state_resolves() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/voxel-chicken");
        let model = load(&dir).unwrap();
        assert_eq!(model.state_clips.len(), catcursor_core::State::ALL.len());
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
        for node in &model.nodes {
            assert!(
                node.rest.r.dot(glam::Quat::IDENTITY).abs() > 1.0 - 1e-5,
                "node '{}' rest rotation should be identity, got {:?}",
                node.name,
                node.rest.r
            );
            assert!(
                node.rest.s.abs_diff_eq(glam::Vec3::ONE, 1e-5),
                "node '{}' rest scale should be unit, got {:?}",
                node.name,
                node.rest.s
            );
        }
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
        for (state, expected) in [
            ("idle", "Idle"),
            ("walk", "Move"),
            ("run", "Walk"),
            ("sit", "Sit"),
            ("lie_down", "LieDown"),
            ("sleep", "Rest"),
            ("wake", "Wake"),
            ("paw_left", "LeftClick"),
            ("paw_right", "RightClick"),
            ("paw_both", "MiddleClick"),
            ("spin_fall", "ShakeHard"),
            ("purr_turn", "ShakeGentle"),
            ("stretch", "Stretch"),
            ("meow", "Meow"),
            ("roll", "Roll"),
            ("hiss", "Hiss"),
            ("confuse", "Confuse"),
            ("scroll_up", "ScrollUp"),
            ("scroll_down", "ScrollDown"),
            ("volume", "Volume"),
            ("load", "Load"),
            ("drag", "Drag"),
        ] {
            assert_eq!(clip(state), expected, "state {state}");
        }
        let clips_by_name: HashMap<_, _> = model
            .clips
            .iter()
            .enumerate()
            .map(|(index, clip)| (clip.name.clone(), index))
            .collect();
        let manifest_bytes = std::fs::read(dir.join("manifest.json")).unwrap();
        let manifest: super::Manifest = serde_json::from_slice(&manifest_bytes).unwrap();
        assert_eq!(
            model.clips[clip_index(
                &manifest,
                "flap",
                &clips_by_name,
                &dir.join("manifest.json"),
                &dir.join("model.glb")
            )
            .unwrap()]
            .name,
            "Flap"
        );
    }

    #[test]
    fn clip_mapping_requires_a_direct_animation_entry() {
        let manifest = Manifest {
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
            animations: BTreeMap::from([("idle".into(), super::Entry::Clip("Idle".into()))]),
            fallback: BTreeMap::new(),
            pivot_y: None,
            offset_y: 0.0,
            anchors: BTreeMap::new(),
            effects: Default::default(),
            ball: Default::default(),
        };
        assert!(clip_index(
            &manifest,
            "sit",
            &HashMap::from([("Idle".to_owned(), 0)]),
            Path::new("manifest.json"),
            Path::new("model.glb")
        )
        .is_err());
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
    fn manifest_accepts_clip_names_and_objects_but_not_an_object_without_a_clip() {
        let parse = |entry: &str| {
            serde_json::from_str::<Manifest>(&format!(
                r#"{{"id":"a","name":"a","species":"a","version":1,"glb":"g","license":"l",
                "preview":"p","scale":1,"required_animations":[],"optional_animations":[],
                "animations":{{"idle":"Idle","sit":{entry}}},"fallback":{{}}}}"#
            ))
        };
        assert!(parse(r#""Sit""#).is_ok());
        assert!(parse(r#"{"clip":"Sit","hold_at":0.3,"reverse":true}"#).is_ok());
        let error = parse(r#"{"hold_at":0.3}"#).err().unwrap().to_string();
        assert!(error.contains("missing field `clip`"), "{error}");
        assert!(parse(r#"{"clip":"Sit","speed":2}"#).is_err());
    }

    #[test]
    fn skinned_fox_package_loads_and_every_brain_state_resolves() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/fox");
        let model = load(&dir).unwrap();
        assert_eq!(model.state_clips.len(), catcursor_core::State::ALL.len());
        assert_eq!(model.clips.len(), 12);
        assert_eq!(model.skins.len(), 1);
        let node = model.nodes.iter().find(|node| node.skin.is_some()).unwrap();
        let mesh = &model.meshes[node.mesh.unwrap()];
        assert_eq!(mesh.influences.len(), mesh.vertices.len());
        let clip = |state| model.clips[model.state_clips[state]].name.as_str();
        assert_eq!(clip("run"), "Gallop");
        assert_eq!(clip("lie_down"), "Death");
    }

    #[test]
    fn morph_targets_and_extra_attributes_are_rejected() {
        for (primitive, expected) in [
            (r#"{"attributes":{},"targets":[{}]}"#, "morph targets"),
            (r#"{"attributes":{"JOINTS_1":0}}"#, "JOINTS_1"),
        ] {
            let json = format!(
                r#"{{"asset":{{"version":"2.0"}},"accessors":[{{"componentType":5121,"count":1,"type":"VEC4"}}],"meshes":[{{"primitives":[{primitive}]}}]}}"#
            );
            let gltf = gltf::Gltf::from_slice_without_validation(json.as_bytes()).unwrap();
            let error = validate_document(&gltf, Path::new("bad.glb")).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    #[test]
    fn skin_weights_must_be_normalized() {
        assert!(check_weights([0.5, 0.25, 0.25, 0.0]).is_ok());
        for bad in [[0.5, 0.0, 0.0, 0.0], [1.5, -0.5, 0.0, 0.0], [f32::NAN; 4]] {
            assert!(check_weights(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn model_files_must_be_plain_names() {
        for invalid in ["", ".", "..", "../x", "sub/file", "sub\\file"] {
            assert!(!is_plain_filename(invalid), "{invalid}");
        }
        assert!(is_plain_filename("model.glb"));
    }
}
