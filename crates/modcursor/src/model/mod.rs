use anyhow::{bail, Context, Result};
use asset::{Anchor, Model};
use glam::{Mat3, Mat4, Vec2, Vec3};
use modcursor_core::{Frame, Settings, State, CANVAS};
use std::path::PathBuf;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

pub mod anim;
pub mod asset;
mod ball;
mod effects;
pub mod gpu;
mod root;

/// Canvas pixels per model unit before the manifest scale.
const PX_PER_UNIT: f32 = CANVAS as f32 / 0.84;
/// Seconds into `paw_left` at which the head is fully down.
const PECK_PEAK: f32 = 0.16;

/// How big a model is, for keeping it beside the pointer.
fn body_radius(model: &Model, points: &[ball::Point]) -> f32 {
    let side = root::Root {
        yaw: 90.0,
        ty: model.setup.offset_y,
        ..Default::default()
    };
    let matrix = view_projection(model, root_transform(model, side));
    let (low, high) = points.iter().fold(
        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
        |(low, high), point| {
            let at = canvas_point(matrix, point.position);
            (low.min(at), high.max(at))
        },
    );
    (high - low).max_element() / 2.0
}

/// The pose a state shows `time` seconds in.
fn state_pose(model: &Model, state: State, time: f32) -> Result<Vec<asset::Trs>> {
    let clip = *model.state_clips.get(state.as_str()).with_context(|| {
        format!(
            "model has no animation mapping for state '{}'",
            state.as_str()
        )
    })?;
    Ok(match model.setup.states.get(state.as_str()) {
        Some((spec, _)) => {
            let (clip, clip_time) = spec.locate(time, false);
            let mut pose = anim::sample(model, clip, clip_time, false);
            spec.offset_bones(&model.nodes, &mut pose, time, false);
            pose
        }
        None => anim::sample(model, clip, time, false),
    })
}

/// The meshes in model units, posed.
fn mesh_points(model: &Model, world: &[Mat4]) -> Result<(Vec<ball::Point>, Vec<u32>)> {
    let mut points = Vec::new();
    let mut indices = Vec::new();
    for (node_index, node) in model.nodes.iter().enumerate() {
        let Some(mesh_index) = node.mesh else {
            continue;
        };
        let mesh = &model.meshes[mesh_index];
        let transforms = |local: Mat4| (local, Mat3::from_mat4(local).inverse().transpose());
        let rigid = transforms(world[node_index]);
        let joints = node
            .skin
            .map(|skin| anim::joint_matrices(&model.skins[skin], world));
        let first = u32::try_from(points.len()).context("model has too many vertices")?;
        points.extend(mesh.vertices.iter().enumerate().map(|(index, vertex)| {
            let (transform, normal) = match &joints {
                Some(joints) => transforms(anim::skin_matrix(joints, &mesh.influences[index])),
                None => rigid,
            };
            ball::Point {
                position: transform.transform_point3(vertex.position),
                normal: (normal * vertex.normal).normalize_or_zero(),
                uv: vertex.uv,
            }
        }));
        indices.extend(mesh.indices.iter().map(|index| first + index));
    }
    Ok((points, indices))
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

/// Where a point lands on the canvas, before any mirroring.
fn canvas_point(view_projection: Mat4, point: Vec3) -> Vec2 {
    let ndc = view_projection.project_point3(point);
    Vec2::new(ndc.x + 1.0, 1.0 - ndc.y) * (CANVAS as f32 / 2.0)
}

/// Canvas position of an anchor in the unmirrored image.
fn project(view_projection: Mat4, world: &[Mat4], anchor: Anchor) -> (f32, f32) {
    let matrix = world[anchor.node] * anchor.inverse_bind.unwrap_or(Mat4::IDENTITY);
    canvas_point(view_projection * matrix, anchor.at).into()
}

/// Where a model's parts are in the image last rendered, in canvas pixels at scale 1.
/// Animations that hop or sway do not move these.
#[derive(Clone, Copy, Debug)]
pub struct Points {
    /// The middle of the body.
    pub centre: (f32, f32),
    /// The beak (or snout) at rest.
    pub rest_beak: (f32, f32),
    /// The beak at the peak of a left click.
    pub strike_beak: (f32, f32),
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
    size: f32,
    head: Option<usize>,
    rest_pose: Vec<asset::Trs>,
    peck_pose: Vec<asset::Trs>,
    ball_pose: Vec<asset::Trs>,
    /// The middle of the body standing and curled up, in model units.
    body_centre: Vec3,
    ball: ball::Sphere,
    radius: f32,
    head_tilt: f32,
    shrink: modcursor_core::settings::Shrink,
    effects: std::collections::BTreeMap<String, bool>,
    points: Points,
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
            "modcursor: renderer 3d {id} ({}, {:?})",
            gpu.adapter_name(),
            gpu.backend()
        );
        if model.setup.anchors[0].is_none() {
            bail!("model has no beak anchor");
        }
        let posed =
            |pose: &[asset::Trs]| mesh_points(&model, &anim::world_matrices(&model.nodes, pose));
        let rest_pose = state_pose(&model, State::Idle, 0.0)?;
        let peck_pose = state_pose(&model, State::PawLeft, PECK_PEAK)?;
        let ball_pose = ball::pose(&model.nodes, &model.setup.ball);
        let (standing, _) = posed(&rest_pose)?;
        let (curled, _) = posed(&ball_pose)?;
        let (low, high) = ball::bounds(&standing);
        let body_centre = (low + high) / 2.0;
        let (low, high) = ball::bounds(&curled);
        let ball = ball::Sphere {
            centre: (low + high) / 2.0,
            radius: (high - low).element_sum() / 6.0,
        };
        let radius = body_radius(&model, &standing);
        let defaults = Settings::default();
        let centre = (CANVAS as f32 / 2.0, CANVAS as f32 / 2.0);
        Ok(Self {
            head: model.nodes.iter().position(|node| node.name == "Head"),
            size: 1.0,
            rig: Default::default(),
            clip: None,
            state: None,
            previous_state_time: None,
            time: 0.0,
            blend_from: None,
            blend_elapsed: 0.0,
            last_pose: None,
            rest_pose,
            peck_pose,
            ball_pose,
            body_centre,
            ball,
            radius,
            head_tilt: defaults.facing.head_tilt,
            shrink: defaults.shrink,
            effects: defaults.effects,
            points: Points {
                centre,
                rest_beak: centre,
                strike_beak: centre,
            },
            model,
            gpu,
        })
    }

    pub fn configure(&mut self, settings: &Settings) {
        self.rig.turn_rate = settings.facing.turn_rate;
        self.rig.body_tilt = settings.facing.body_tilt;
        self.head_tilt = settings.facing.head_tilt;
        self.shrink = settings.shrink;
        self.effects = settings.effects.clone();
    }

    /// Forget the animation in progress, so the next frame starts from scratch.
    pub fn restart(&mut self) {
        let (turn_rate, body_tilt) = (self.rig.turn_rate, self.rig.body_tilt);
        self.rig = Default::default();
        self.rig.turn_rate = turn_rate;
        self.rig.body_tilt = body_tilt;
        self.clip = None;
        self.state = None;
        self.previous_state_time = None;
        self.time = 0.0;
        self.blend_from = None;
        self.last_pose = None;
        self.size = 1.0;
    }

    /// Half the size of the model in canvas pixels at scale 1.
    pub fn radius(&self) -> f32 {
        self.radius
    }

    pub fn points(&self) -> Points {
        self.points
    }

    /// Tip the head towards what the model looks at.
    fn tilt_head(&self, pose: &mut [asset::Trs], degrees: f32) {
        if let Some(head) = self.head {
            anim::rotate_bone(&self.model.nodes, pose, head, [degrees, 0.0, 0.0]);
        }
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
        let placed = self.rig.update(frame, spec.map(|(_, root)| root), dt);
        let flipped = self.rig.flipped();
        // The rig works in screen space; a flipped image needs the facing-right values.
        let mut root = if flipped { placed.mirrored() } else { placed };
        root.ty += setup.offset_y;

        let curl = frame.ball.map_or(0.0, |ball| ball.curl.clamp(0.0, 1.0));
        // How far down (positive) or up the pet looks.
        let aimed = self.rig.aim().map_or(0.0, f32::sin);
        let tilt = if matches!(frame.state, State::Sleep | State::LieDown | State::SpinFall) {
            0.0
        } else {
            aimed
        };
        let mut pose = pose;
        self.tilt_head(&mut pose, tilt * self.head_tilt);
        if curl > 0.0 {
            pose = anim::blend(&pose, &self.ball_pose, curl);
        }
        let world = anim::world_matrices(&self.model.nodes, &pose);
        let (mut points, mut indices) = mesh_points(&self.model, &world)?;
        let mut model_transform = root_transform(&self.model, root);
        if let Some(ball) = frame.ball {
            let amount = curl * self.model.setup.ball.roundness;
            (points, indices) = ball::round(&points, &indices, self.ball, amount);
            // Roll about the ball's own middle, held where the body was.
            let centre = self.ball.centre;
            model_transform = model_transform
                * Mat4::from_translation((self.body_centre - centre) * curl + centre)
                * Mat4::from_rotation_x(ball.angle)
                * Mat4::from_translation(-centre);
        }

        // Shrink about the middle of the body, or of the canvas when nothing is looked at.
        let target = if frame.state.shrinks() {
            self.shrink.size
        } else {
            1.0
        };
        self.size = anim::ease_size(self.size, target, dt, self.shrink.seconds);
        let middle = Vec2::splat(CANVAS as f32 / 2.0);
        let stable = view_projection(
            &self.model,
            root_transform(
                &self.model,
                root::Root {
                    yaw: root.yaw,
                    ty: self.model.setup.offset_y,
                    ..Default::default()
                },
            ),
        );
        let fixed = match self.rig.aim() {
            Some(_) => canvas_point(stable, self.body_centre),
            None => middle,
        };
        let fixed_ndc = Vec3::new(fixed.x / middle.x - 1.0, 1.0 - fixed.y / middle.y, 0.0);
        let shrunk = Mat4::from_translation(fixed_ndc * (1.0 - self.size))
            * Mat4::from_scale(Vec3::new(self.size, self.size, 1.0));
        let full_size = view_projection(&self.model, model_transform);
        let view_projection = shrunk * full_size;
        let normal_transform = Mat3::from_mat4(model_transform).inverse().transpose();
        let vertices: Vec<_> = points
            .iter()
            .map(|point| gpu::Vertex {
                position: view_projection.project_point3(point.position).to_array(),
                normal: (normal_transform * point.normal)
                    .normalize_or_zero()
                    .to_array(),
                uv: point.uv,
            })
            .collect();
        let mut pixmap = self
            .gpu
            .render(&vertices, &indices, size)
            .with_context(|| format!("rendering model clip '{}'", self.model.clips[clip].name))?;
        if flipped {
            flip(&mut pixmap);
        }

        // Screen position, after shrinking and any mirroring.
        let mirror = |point: Vec2| {
            if flipped {
                Vec2::new(CANVAS as f32 - point.x, point.y)
            } else {
                point
            }
        };
        let [beak, eye_l, eye_r, head_top] = self.model.setup.anchors;
        // Where the beak is in `pose` with the body posed by `body`.
        let beak_in = |pose: &[asset::Trs], body: root::Root, look: f32| {
            let mut pose = pose.to_vec();
            self.tilt_head(&mut pose, look * self.head_tilt);
            let world = anim::world_matrices(&self.model.nodes, &pose);
            let matrix = self::view_projection(&self.model, root_transform(&self.model, body));
            beak.map_or(fixed, |beak| project(matrix, &world, beak).into())
        };
        let screen = |point: Vec2| mirror(fixed + (point - fixed) * self.size).into();
        let rest = root::Root {
            yaw: root.yaw,
            pitch: tilt * self.rig.body_tilt,
            ty: self.model.setup.offset_y,
            ..Default::default()
        };
        // The click's own lean and growth are part of where the beak ends up.
        let mut peck = root::authored(
            State::PawLeft,
            PECK_PEAK,
            self.model
                .setup
                .states
                .get(State::PawLeft.as_str())
                .map(|(_, root)| root),
        );
        peck.yaw = root.yaw;
        peck.pitch += aimed * self.rig.body_tilt;
        peck.ty += self.model.setup.offset_y;
        let strike_beak = beak_in(&self.peck_pose, peck, aimed);
        self.points = Points {
            centre: screen(fixed),
            rest_beak: screen(beak_in(&self.rest_pose, rest, tilt)),
            strike_beak: screen(strike_beak),
        };

        let facing_left = match self.rig.aim() {
            Some(_) => flipped,
            None => frame.pose.facing.cos() < 0.0,
        };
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
        let centre = mirror(fixed);
        let shrink = Transform::from_row(
            self.size,
            0.0,
            0.0,
            self.size,
            centre.x * pixels * (1.0 - self.size),
            centre.y * pixels * (1.0 - self.size),
        );
        if self.effects.get(frame.state.as_str()) == Some(&false) {
            return Ok(pixmap);
        }
        let mut layout = self.model.setup.effects.clone();
        if frame.strike.is_some() {
            layout.impact = strike_beak.into();
        }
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
                layout: &layout,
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

/// Where models added by the user live: `models` beside the config file.
pub fn user_models_directory() -> Result<PathBuf> {
    Ok(crate::config::path()?
        .parent()
        .context("the config file has no directory")?
        .join("models"))
}

/// Directories searched for models, first match wins. `MODCURSOR_MODELS_DIR` is exclusive.
pub fn model_directories() -> Result<Vec<PathBuf>> {
    if let Some(directory) = std::env::var_os("MODCURSOR_MODELS_DIR") {
        return Ok(vec![directory.into()]);
    }
    let exe = std::env::current_exe().context("locating modcursor executable")?;
    let exe_dir = exe
        .parent()
        .context("modcursor executable has no parent directory")?;
    Ok(user_models_directory()
        .into_iter()
        .chain([
            exe_dir.join("../share/modcursor/models"),
            // The layout of the Windows package.
            exe_dir.join("models"),
        ])
        .collect())
}

fn model_directory(id: &str) -> Result<PathBuf> {
    resolve_model_directory(id, &model_directories()?)
}

fn resolve_model_directory(id: &str, directories: &[PathBuf]) -> Result<PathBuf> {
    directories
        .iter()
        .map(|directory| directory.join(id))
        .find(|path| path.is_dir())
        .with_context(|| {
            let searched: Vec<_> = directories
                .iter()
                .map(|directory| directory.join(id).display().to_string())
                .collect();
            format!(
                "model directory not found (searched {}); MODCURSOR_MODELS_DIR, when set, is used exclusively",
                searched.join(", ")
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{asset, ModelRenderer};
    use modcursor_core::{brain::Pose, Frame, State, CANVAS};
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
            aim: None,
            strike: None,
            ball: None,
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
    fn a_left_click_reports_where_the_beak_will_be() {
        let mut renderer = renderer();
        use std::f32::consts::{FRAC_PI_4, PI};
        // The diagonals lean the body up or down, which moves the beak too.
        for aim in [0.0, PI, FRAC_PI_4, 3.0 * FRAC_PI_4] {
            let mut rest = frame(State::Idle, 0.0);
            rest.aim = Some(aim);
            // Shrunk at rest, then still growing back while the head comes down.
            for _ in 0..30 {
                renderer.render(&rest, 1.0, 0.05).unwrap();
            }
            let mut peck = frame(State::PawLeft, 0.0);
            peck.aim = Some(aim);
            let images: Vec<_> = (0..=8)
                .map(|step| {
                    peck.pose.state_time = step as f32 * 0.02;
                    renderer.render(&peck, 1.0, 0.02).unwrap()
                })
                .collect();
            let (x, y) = renderer.points().strike_beak;
            let beak_near = (-3..=3).any(|dx| {
                (-3..=3).any(|dy| {
                    let at = images[8].pixel((x as i32 + dx) as u32, (y as i32 + dy) as u32);
                    // The orange of the beak, not the red comb or the pale impact star.
                    at.is_some_and(|p| {
                        p.alpha() == 255 && p.red() > 150 && p.green() > 110 && p.blue() < 90
                    })
                })
            });
            assert!(beak_near, "no beak at {x},{y} (aim {aim})");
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
    use std::path::PathBuf;

    #[test]
    fn a_missing_model_names_every_directory_searched() {
        let directories = ["/definitely/missing/a", "/definitely/missing/b"].map(PathBuf::from);
        let error = resolve_model_directory("voxel-chicken", &directories)
            .unwrap_err()
            .to_string();
        assert!(error.contains("/definitely/missing/a/voxel-chicken"));
        assert!(error.contains("/definitely/missing/b/voxel-chicken"));
    }
}
