use anyhow::{bail, Context, Result};
use asset::{Anchor, Model};
use catcursor_core::{Frame, State, CANVAS};
use glam::{Mat3, Mat4, Vec3};
use std::path::{Path, PathBuf};
use tiny_skia::{Pixmap, PixmapPaint, Transform};

pub mod anim;
pub mod asset;
mod effects;
pub mod gpu;
mod root;

/// Canvas pixels per model unit before the manifest scale.
const PX_PER_UNIT: f32 = CANVAS as f32 / 0.84;
/// Seconds into `paw_left` at which the head is fully down.
const PECK_PEAK: f32 = 0.16;

/// Canvas point, facing right, that the beak (or snout) strikes at the peak of a left click.
fn peck_point(model: &Model) -> Result<(f32, f32)> {
    let state = State::PawLeft;
    let clip = *model
        .state_clips
        .get(state.as_str())
        .context("model has no animation mapping for state 'paw_left'")?;
    let spec = model.setup.states.get(state.as_str());
    let pose = match spec {
        Some((spec, _)) => {
            let (clip, clip_time) = spec.locate(PECK_PEAK, false);
            let mut pose = anim::sample(model, clip, clip_time, false);
            spec.offset_bones(&model.nodes, &mut pose, PECK_PEAK, false);
            pose
        }
        None => anim::sample(model, clip, PECK_PEAK, false),
    };
    let frame = Frame {
        x: 0.0,
        y: 0.0,
        pose: catcursor_core::brain::Pose {
            state_time: PECK_PEAK,
            ..Default::default()
        },
        state,
        sound: None,
        paused: false,
    };
    let mut root = root::Rig::default().update(&frame, spec.map(|(_, root)| root), 0.0);
    root.ty += model.setup.offset_y;
    let [beak, ..] = model.setup.anchors;
    let beak = beak.context("model has no beak anchor")?;
    let world = anim::world_matrices(&model.nodes, &pose);
    let (x, y) = project(
        view_projection(model, root_transform(model, root)),
        &world,
        beak,
    );
    // Shrinking about this point keeps the model inside the canvas only if it is on it.
    Ok((x.clamp(0.0, CANVAS as f32), y.clamp(0.0, CANVAS as f32)))
}

fn root_transform(model: &Model, root: root::Root) -> Mat4 {
    root.transform(model.setup.pivot_y, 1.0 / (PX_PER_UNIT * model.scale))
}

fn view_projection(model: &Model, model_transform: Mat4) -> Mat4 {
    let view = Mat4::from_translation(Vec3::new(0.0, 0.0, -2.0));
    let half_extent = 0.42 / model.scale;
    let projection = Mat4::orthographic_rh(
        -half_extent,
        half_extent,
        -half_extent,
        half_extent,
        0.1,
        10.0,
    );
    projection * view * model_transform
}

/// Canvas position of an anchor in the unmirrored image.
fn project(view_projection: Mat4, world: &[Mat4], anchor: Anchor) -> (f32, f32) {
    let matrix = world[anchor.node] * anchor.inverse_bind.unwrap_or(Mat4::IDENTITY);
    let ndc = (view_projection * matrix).project_point3(anchor.at);
    (
        (ndc.x + 1.0) * CANVAS as f32 / 2.0,
        (1.0 - ndc.y) * CANVAS as f32 / 2.0,
    )
}

pub struct ModelRenderer {
    model: Model,
    gpu: gpu::Gpu,
    rig: root::Rig,
    clip: Option<usize>,
    state: Option<State>,
    previous_state_time: Option<f32>,
    time: f32,
    blend_from: Option<Vec<asset::Trs>>,
    blend_elapsed: f32,
    last_pose: Option<Vec<asset::Trs>>,
    peck: (f32, f32),
    size: f32,
    faces_left: Option<bool>,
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
        let gpu = gpu::Gpu::new(&model.texture)
            .with_context(|| format!("initializing GPU renderer for model '{id}'"))?;
        eprintln!(
            "catcursor: renderer 3d {id} ({}, {:?})",
            gpu.adapter_name(),
            gpu.backend()
        );
        let peck = peck_point(&model)?;
        Ok(Self {
            peck,
            size: 1.0,
            faces_left: None,
            model,
            gpu,
            rig: Default::default(),
            clip: None,
            state: None,
            previous_state_time: None,
            time: 0.0,
            blend_from: None,
            blend_elapsed: 0.0,
            last_pose: None,
        })
    }

    pub fn peck_point(&self) -> (f32, f32) {
        self.peck
    }

    /// The way the cat looks at its pointer; `None` when it covers the pointer. Walking and
    /// running keep their own heading either way.
    pub fn face_pointer(&mut self, faces_left: Option<bool>) {
        self.faces_left = faces_left;
    }

    pub fn render(&mut self, frame: &Frame, scale: f32, dt: f32) -> Result<Pixmap> {
        let faces_left = self.faces_left;
        let mut frame = frame.clone();
        if let Some(left) = faces_left {
            if !root::follows_heading(frame.state) {
                frame.pose.facing = if left { std::f32::consts::PI } else { 0.0 };
            }
        }
        let frame = &frame;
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
        let clip_changed = self.clip != Some(clip);
        let state_changed = self.state != Some(frame.state);
        let restarted = anim::restarted(
            self.state,
            frame.state,
            self.previous_state_time,
            frame.pose.state_time,
        );
        let reset_clip = clip_changed || state_changed || restarted;
        if reset_clip {
            self.blend_from = self.last_pose.clone();
            self.blend_elapsed = 0.0;
            self.clip = Some(clip);
            self.state = Some(frame.state);
        }
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let animation_dt = dt.min(0.1);
        self.previous_state_time = frame
            .pose
            .state_time
            .is_finite()
            .then_some(frame.pose.state_time);
        let speed = if matches!(frame.state, State::Walk | State::Run) {
            (0.25
                + if frame.pose.movement.is_finite() {
                    frame.pose.movement
                } else {
                    0.0
                })
            .clamp(0.6, 1.25)
        } else {
            1.0
        };
        self.time = anim::advance_clip_time(self.time, animation_dt, speed, reset_clip);
        if self.blend_from.is_some() {
            self.blend_elapsed += animation_dt;
        }
        let looping = anim::is_looping(frame.state, &self.model.clips[clip].name);
        let setup = &self.model.setup;
        let spec = setup.states.get(frame.state.as_str());
        let sampled = match spec {
            Some((spec, _)) => {
                let (clip, clip_time) = spec.locate(self.time, looping);
                let mut pose = anim::sample(&self.model, clip, clip_time, false);
                let state_time = frame.pose.state_time;
                let state_time = if state_time.is_finite() {
                    state_time
                } else {
                    0.0
                };
                spec.offset_bones(&self.model.nodes, &mut pose, state_time, looping);
                pose
            }
            None => anim::sample(&self.model, clip, self.time, looping),
        };
        let pose = if let Some(from) = &self.blend_from {
            let duration = anim::blend_duration(frame.state);
            let amount = anim::smoothstep(self.blend_elapsed / duration);
            let blended = anim::blend(from, &sampled, amount);
            if self.blend_elapsed >= duration {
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
        let placed = self.rig.update(frame, spec.map(|(_, root)| root), dt);
        let flipped = self.rig.flipped();
        // The rig works in screen space; a flipped image needs the facing-right values.
        let mut root = if flipped { placed.mirrored() } else { placed };
        root.ty += setup.offset_y;
        let model_transform = root_transform(&self.model, root);
        let full_size = view_projection(&self.model, model_transform);
        // Shrink about the point under the pointer, so the beak keeps its target at any size
        // and the window never has to change.
        self.size = anim::ease_size(self.size, frame.state, dt);
        let centre = CANVAS as f32 / 2.0;
        let fixed = match faces_left {
            // Screen position, after any mirroring.
            Some(true) => (CANVAS as f32 - self.peck.0, self.peck.1),
            Some(false) => self.peck,
            None => (centre, centre),
        };
        let x = if flipped {
            CANVAS as f32 - fixed.0
        } else {
            fixed.0
        };
        let fixed_ndc = Vec3::new(x / centre - 1.0, 1.0 - fixed.1 / centre, 0.0);
        let view_projection = Mat4::from_translation(fixed_ndc * (1.0 - self.size))
            * Mat4::from_scale(Vec3::new(self.size, self.size, 1.0))
            * full_size;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for (node_index, node) in self.model.nodes.iter().enumerate() {
            let Some(mesh_index) = node.mesh else {
                continue;
            };
            let mesh = &self.model.meshes[mesh_index];
            let transforms = |local: Mat4| {
                let normal_transform = Mat3::from_mat4(model_transform * local)
                    .inverse()
                    .transpose();
                (view_projection * local, normal_transform)
            };
            let rigid = transforms(world[node_index]);
            let joints = node
                .skin
                .map(|skin| anim::joint_matrices(&self.model.skins[skin], &world));
            let first = u32::try_from(vertices.len()).context("model has too many vertices")?;
            vertices.extend(mesh.vertices.iter().enumerate().map(|(index, vertex)| {
                let (transform, normal_transform) = match &joints {
                    Some(joints) => transforms(anim::skin_matrix(joints, &mesh.influences[index])),
                    None => rigid,
                };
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
        let mut pixmap = self
            .gpu
            .render(&vertices, &indices, size)
            .with_context(|| format!("rendering model clip '{}'", self.model.clips[clip].name))?;
        if flipped {
            flip(&mut pixmap);
        }

        let facing_left = frame.pose.facing.cos() < 0.0;
        let defaults = effects::Anchors::default();
        let project = |anchor: Option<Anchor>, fallback: (f32, f32)| {
            let Some(anchor) = anchor else {
                return fallback;
            };
            // Unshrunk: the effects are shrunk as a whole.
            let (x, y) = project(full_size, &world, anchor);
            // Effects are laid out facing right.
            let x = if flipped == facing_left {
                x
            } else {
                CANVAS as f32 - x
            };
            (x, y)
        };
        let pixels = size as f32 / CANVAS as f32;
        let shrink = Transform::from_row(
            self.size,
            0.0,
            0.0,
            self.size,
            fixed.0 * pixels * (1.0 - self.size),
            fixed.1 * pixels * (1.0 - self.size),
        );
        let [beak, eye_l, eye_r, head_top] = setup.anchors;
        // The click's burst goes behind the model, so it does not hide the striking beak.
        let over = if frame.state == State::PawLeft {
            let empty = Pixmap::new(size, size).context("allocating the effects layer")?;
            Some(std::mem::replace(&mut pixmap, empty))
        } else {
            None
        };
        effects::draw(
            &mut pixmap,
            &effects::Scene {
                state: frame.state.as_str(),
                time: frame.pose.state_time,
                facing_left,
                anchors: effects::Anchors {
                    beak: project(beak, defaults.beak),
                    eye_l: project(eye_l, defaults.eye_l),
                    eye_r: project(eye_r, defaults.eye_r),
                    head_top: project(head_top, defaults.head_top),
                },
                layout: &setup.effects,
                shrink,
            },
        );
        if let Some(model) = over {
            pixmap.draw_pixmap(
                0,
                0,
                model.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        Ok(pixmap)
    }
}

/// Mirror the image left to right.
fn flip(pixmap: &mut Pixmap) {
    let width = pixmap.width() as usize;
    for row in pixmap.pixels_mut().chunks_exact_mut(width) {
        row.reverse();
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

    fn render_settled_facing(
        renderer: &mut ModelRenderer,
        state: State,
        facing: f32,
    ) -> tiny_skia::Pixmap {
        let frame = frame(state, facing);
        for _ in 0..8 {
            renderer.render(&frame, 1.0, 0.1).unwrap();
        }
        renderer.render(&frame, 1.0, 0.0).unwrap()
    }

    #[test]
    #[ignore = "requires a usable Vulkan or GL adapter"]
    fn skinned_fox_animates_and_fits_the_canvas_in_every_state() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/fox");
        let mut renderer = ModelRenderer::from_model("fox", asset::load(&dir).unwrap()).unwrap();
        let first = renderer.render(&frame(State::Walk, 0.0), 1.0, 0.1).unwrap();
        let second = renderer.render(&frame(State::Walk, 0.0), 1.0, 0.1).unwrap();
        assert_ne!(first.data(), second.data(), "Walk should animate over time");
        for state in State::ALL {
            for facing in [0.0, std::f32::consts::FRAC_PI_2, std::f32::consts::PI] {
                for step in 0..45 {
                    let mut posed = frame(state, facing);
                    posed.pose.spin = step as f32 * 0.3;
                    let image = renderer.render(&posed, 1.0, 0.1).unwrap();
                    validate_alpha_and_bounds(&image);
                }
            }
        }
    }

    #[test]
    #[ignore = "requires a usable Vulkan or GL adapter"]
    fn model_frames_are_transparent_animated_and_fit_the_canvas() {
        let mut renderer = renderer();
        let mut review = Vec::new();
        for (state, clip) in [
            (State::Idle, "idle"),
            (State::Walk, "walk"),
            (State::PawBoth, "paw_both"),
        ] {
            renderer.render(&frame(state, 0.0), 1.0, 0.1).unwrap();
            renderer.render(&frame(state, 0.0), 1.0, 0.1).unwrap();
            for (facing, direction) in [(0.0, "right"), (std::f32::consts::PI, "left")] {
                let pixmap = render_settled_facing(&mut renderer, state, facing);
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
            "PawBoth should differ from Walk"
        );
        let right = render_settled_facing(&mut renderer, State::Idle, 0.0);
        let left = render_settled_facing(&mut renderer, State::Idle, std::f32::consts::PI);
        assert_ne!(
            right.data(),
            left.data(),
            "left/right yaw should change the view"
        );
        for (name, facing) in [
            ("up", -std::f32::consts::FRAC_PI_2),
            ("down", std::f32::consts::FRAC_PI_2),
        ] {
            let pixmap = render_settled_facing(&mut renderer, State::Idle, facing);
            validate_alpha_and_bounds(&pixmap);
            review.push((format!("idle-{name}"), pixmap));
        }
        let review_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/model-review");
        std::fs::create_dir_all(&review_dir).unwrap();
        for (name, pixmap) in &review {
            std::fs::write(
                review_dir.join(format!("voxel-chicken-{name}.png")),
                pixmap.encode_png().unwrap(),
            )
            .unwrap();
        }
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

    #[test]
    #[ignore = "requires a usable Vulkan or GL adapter"]
    fn a_left_click_strikes_the_pointer_with_the_beak_from_either_side() {
        let mut renderer = renderer();
        for left in [true, false] {
            renderer.face_pointer(Some(left));
            // Shrunk at rest, then still growing back while the head comes down.
            for _ in 0..30 {
                renderer
                    .render(&frame(State::Idle, 0.0), 1.0, 0.05)
                    .unwrap();
            }
            let mut peck = frame(State::PawLeft, 0.0);
            let images: Vec<_> = (0..=8)
                .map(|step| {
                    peck.pose.state_time = step as f32 * 0.02;
                    renderer.render(&peck, 1.0, 0.02).unwrap()
                })
                .collect();
            let (x, y) = renderer.peck_point();
            let x = if left { CANVAS as f32 - x } else { x };
            let beak_near = (-2..=2).any(|dx| {
                (-2..=2).any(|dy| {
                    let at = images[8].pixel((x as i32 + dx) as u32, (y as i32 + dy) as u32);
                    // The orange of the beak, not the red comb or the pale impact star.
                    at.is_some_and(|p| {
                        p.alpha() == 255 && p.red() > 150 && p.green() > 110 && p.blue() < 90
                    })
                })
            });
            assert!(beak_near, "no beak at {x},{y} (faces left: {left})");
        }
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
