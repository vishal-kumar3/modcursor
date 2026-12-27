use anyhow::{bail, Context, Result};
use asset::Model;
use catcursor_core::{Frame, State, CANVAS};
use glam::{Mat3, Mat4, Vec3};
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

pub mod anim;
pub mod asset;
pub mod gpu;

pub struct ModelRenderer {
    model: Model,
    gpu: gpu::Gpu,
    clip: Option<usize>,
    time: f32,
    blend_from: Option<Vec<asset::Trs>>,
    blend_elapsed: f32,
    last_pose: Option<Vec<asset::Trs>>,
}

impl ModelRenderer {
    pub fn load(id: &str) -> Result<Self> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            bail!("invalid model id '{id}' (expected [a-z0-9-]+)");
        }
        let directory = model_directory(id)?;
        let model = asset::load(&directory)?;
        Self::from_model(id, model)
    }

    fn from_model(id: &str, model: Model) -> Result<Self> {
        if !model.fallback_states.is_empty() {
            eprintln!(
                "catcursor: model '{id}' uses fallback animation mappings for: {}",
                model.fallback_states.join(", ")
            );
        }
        let gpu = gpu::Gpu::new(&model.texture)
            .with_context(|| format!("initializing GPU renderer for model '{id}'"))?;
        eprintln!(
            "catcursor: renderer 3d {id} ({}, {:?})",
            gpu.adapter_name(),
            gpu.backend()
        );
        Ok(Self {
            model,
            gpu,
            clip: None,
            time: 0.0,
            blend_from: None,
            blend_elapsed: 0.0,
            last_pose: None,
        })
    }

    pub fn render(&mut self, frame: &Frame, scale: f32, dt: f32) -> Result<Pixmap> {
        let clip = *self
            .model
            .state_clips
            .get(frame.state.as_str())
            .with_context(|| {
                format!(
                    "model has no animation mapping for state '{}'",
                    frame.state.as_str()
                )
            })?;
        if self.clip != Some(clip) {
            self.blend_from = self.last_pose.clone();
            self.blend_elapsed = 0.0;
            self.time = 0.0;
            self.clip = Some(clip);
        }
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            0.0
        };
        let speed = if frame.state == State::Run {
            1.625
        } else {
            1.0
        };
        self.time += dt * speed;
        if self.blend_from.is_some() {
            self.blend_elapsed += dt;
        }
        let sampled = anim::sample(&self.model, clip, self.time);
        let pose = if let Some(from) = &self.blend_from {
            let amount = self.blend_elapsed / 0.12;
            let blended = anim::blend(from, &sampled, amount);
            if amount >= 1.0 {
                self.blend_from = None;
            }
            blended
        } else {
            sampled
        };
        self.last_pose = Some(pose.clone());

        let size = (CANVAS as f32 * scale).round() as u32;
        if size == 0 || !scale.is_finite() {
            bail!("invalid render scale {scale}");
        }
        let world = anim::world_matrices(&self.model.nodes, &pose);
        let yaw = if frame.pose.facing.cos() < 0.0 {
            -60.0_f32.to_radians()
        } else {
            60.0_f32.to_radians()
        };
        let angle = -(frame.pose.spin + frame.pose.roll);
        let model_transform = Mat4::from_rotation_z(angle)
            * Mat4::from_rotation_x(15.0_f32.to_radians())
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_translation(Vec3::new(0.0, -0.255, 0.0));
        let view = Mat4::from_translation(Vec3::new(0.0, 0.0, -2.0));
        let half_extent = 0.42 / self.model.scale;
        let projection = Mat4::orthographic_rh(
            -half_extent,
            half_extent,
            -half_extent,
            half_extent,
            0.1,
            10.0,
        );
        let view_projection = projection * view * model_transform;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for (node_index, node) in self.model.nodes.iter().enumerate() {
            let Some(mesh_index) = node.mesh else {
                continue;
            };
            let mesh = &self.model.meshes[mesh_index];
            let transform = view_projection * world[node_index];
            let normal_transform = Mat3::from_mat4(model_transform * world[node_index])
                .inverse()
                .transpose();
            let first = u32::try_from(vertices.len()).context("model has too many vertices")?;
            vertices.extend(mesh.vertices.iter().map(|vertex| {
                gpu::Vertex {
                    position: transform.project_point3(vertex.position).to_array(),
                    normal: (normal_transform * vertex.normal)
                        .normalize_or_zero()
                        .to_array(),
                    uv: vertex.uv,
                }
            }));
            indices.extend(mesh.indices.iter().map(|index| first + index));
        }
        self.gpu
            .render(&vertices, &indices, size)
            .with_context(|| format!("rendering model clip '{}'", self.model.clips[clip].name))
    }
}

fn model_directory(id: &str) -> Result<PathBuf> {
    let exe = std::env::current_exe().context("locating catcursor executable")?;
    resolve_model_directory(
        id,
        std::env::var_os("CATCURSOR_MODELS_DIR")
            .as_deref()
            .map(Path::new),
        &exe,
    )
}

fn resolve_model_directory(id: &str, models_dir: Option<&Path>, exe: &Path) -> Result<PathBuf> {
    if let Some(models_dir) = models_dir {
        let path = models_dir.join(id);
        if !path.is_dir() {
            bail!(
                "model directory {} not found (CATCURSOR_MODELS_DIR is set; it is used exclusively)",
                path.display()
            );
        }
        return Ok(path);
    }
    let exe_dir = exe
        .parent()
        .context("catcursor executable has no parent directory")?;
    let models_dir = exe_dir.join("../share/catcursor/models");
    let path = models_dir.join(id);
    if !path.is_dir() {
        bail!(
            "model directory {} not found; set CATCURSOR_MODELS_DIR to a models directory",
            path.display()
        );
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{asset, ModelRenderer};
    use catcursor_core::{brain::Pose, Frame, State, CANVAS};
    use std::path::Path;

    fn frame(state: State, facing: f32) -> Frame {
        Frame {
            x: 0.0,
            y: 0.0,
            pose: Pose {
                facing,
                ..Default::default()
            },
            state,
            sound: None,
            paused: false,
        }
    }

    fn renderer() -> ModelRenderer {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/voxel-chicken");
        ModelRenderer::from_model("voxel-chicken", asset::load(&dir).unwrap()).unwrap()
    }

    #[test]
    #[ignore = "requires a usable Vulkan or GL adapter"]
    fn model_frames_are_transparent_animated_and_fit_the_canvas() {
        let mut renderer = renderer();
        let mut review = Vec::new();
        for (state, clip) in [
            (State::Idle, "idle"),
            (State::Walk, "walk"),
            (State::PawBoth, "flap"),
        ] {
            renderer.render(&frame(state, 0.0), 1.0, 0.1).unwrap();
            renderer.render(&frame(state, 0.0), 1.0, 0.1).unwrap();
            for (facing, direction) in [(0.0, "right"), (std::f32::consts::PI, "left")] {
                let pixmap = renderer.render(&frame(state, facing), 1.0, 0.0).unwrap();
                validate_alpha_and_bounds(&pixmap);
                review.push((format!("{clip}-{direction}"), pixmap));
            }
        }
        assert_ne!(
            review[0].1.data(),
            review[2].1.data(),
            "Walk should differ from Idle"
        );
        assert_ne!(
            review[2].1.data(),
            review[4].1.data(),
            "Flap should differ from Walk"
        );
        let review_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/model-review");
        std::fs::create_dir_all(&review_dir).unwrap();
        for (name, pixmap) in review {
            std::fs::write(
                review_dir.join(format!("voxel-chicken-{name}.png")),
                pixmap.encode_png().unwrap(),
            )
            .unwrap();
        }

        let right = renderer.render(&frame(State::Idle, 0.0), 1.0, 0.0).unwrap();
        let left = renderer
            .render(&frame(State::Idle, std::f32::consts::PI), 1.0, 0.0)
            .unwrap();
        assert_ne!(
            right.data(),
            left.data(),
            "left/right yaw should change the view"
        );
        let first = renderer.render(&frame(State::Walk, 0.0), 1.0, 0.1).unwrap();
        let second = renderer.render(&frame(State::Walk, 0.0), 1.0, 0.1).unwrap();
        assert_ne!(first.data(), second.data(), "Walk should animate over time");

        for state in State::ALL {
            for spin in [0.0, 0.5, 1.5, 3.0] {
                let mut rotated = frame(state, 0.0);
                rotated.pose.spin = spin;
                let image = renderer.render(&rotated, 0.5, 0.016).unwrap();
                assert_eq!(image.width(), (CANVAS as f32 * 0.5).round() as u32);
                validate_alpha_and_bounds(&image);
            }
            let large = renderer
                .render(&frame(state, std::f32::consts::PI), 3.0, 0.016)
                .unwrap();
            assert_eq!(large.width(), (CANVAS as f32 * 3.0).round() as u32);
            validate_alpha_and_bounds(&large);
        }

        renderer.gpu.destroy_device();
        assert!(renderer
            .render(&frame(State::Idle, 0.0), 1.0, 0.016)
            .is_err());
    }

    fn validate_alpha_and_bounds(pixmap: &tiny_skia::Pixmap) {
        let size = pixmap.width() as usize;
        let bytes = pixmap.data();
        let mut visible = false;
        for y in 0..size {
            for x in 0..size {
                let alpha = bytes[(y * size + x) * 4 + 3];
                assert!(alpha == 0 || alpha == 255, "unexpected alpha value {alpha}");
                visible |= alpha != 0;
                if x == 0 || y == 0 || x + 1 == size || y + 1 == size {
                    assert_eq!(alpha, 0, "opaque border pixel at {x},{y}");
                }
            }
        }
        assert!(visible, "renderer produced an empty frame");
    }
}

#[cfg(test)]
mod model_path_tests {
    use super::resolve_model_directory;
    use std::path::Path;

    #[test]
    fn model_directory_override_is_exclusive() {
        let exe = Path::new("/usr/bin/catcursor");
        let override_root = Path::new("/definitely/missing/models");
        let error = resolve_model_directory("voxel-chicken", Some(override_root), exe)
            .unwrap_err()
            .to_string();
        assert!(error.contains("/definitely/missing/models/voxel-chicken"));
        assert!(error.contains("CATCURSOR_MODELS_DIR"));
    }
}
