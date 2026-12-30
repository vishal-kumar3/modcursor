use super::asset::{Influence, Keys, Model, Node, Skin, Trs};
use super::root::Curve;
use catcursor_core::State;
use glam::{EulerRot, Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

/// A state's animation beyond "play one clip": a sequence of clip pieces and bone offsets.
#[derive(Clone, Debug)]
pub struct StateAnim {
    pub segments: Vec<Segment>,
    /// Sorted so that parents come before their children.
    pub bones: Vec<BoneOffset>,
}

#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub clip: usize,
    pub from: f32,
    pub to: f32,
    /// Freeze the clip at this time.
    pub hold_at: Option<f32>,
    pub reverse: bool,
    /// Seconds this piece lasts.
    pub duration: f32,
}

/// Model-space rotation (degrees about X, Y, Z) added about a bone's own pivot.
#[derive(Clone, Debug)]
pub struct BoneOffset {
    pub node: usize,
    pub rotation: [Option<Curve>; 3],
}

impl StateAnim {
    fn duration(&self) -> f32 {
        self.segments.iter().map(|segment| segment.duration).sum()
    }

    /// Clip and clip time `time` seconds into the sequence.
    pub fn locate(&self, time: f32, looping: bool) -> (usize, f32) {
        let mut left = clip_time(time, self.duration(), looping);
        let mut segment = &self.segments[0];
        for next in &self.segments {
            segment = next;
            if left <= next.duration {
                break;
            }
            left -= next.duration;
        }
        let clip_time = segment.hold_at.unwrap_or_else(|| {
            let mut progress = (left / segment.duration).clamp(0.0, 1.0);
            if segment.reverse {
                progress = 1.0 - progress;
            }
            segment.from + (segment.to - segment.from) * progress
        });
        (segment.clip, clip_time)
    }

    /// Apply the bone offsets to a sampled pose; children inherit them.
    pub fn offset_bones(&self, nodes: &[Node], pose: &mut [Trs], time: f32, looping: bool) {
        let time = if looping {
            clip_time(time, self.duration(), true)
        } else {
            time
        };
        for bone in &self.bones {
            let [x, y, z] = bone
                .rotation
                .each_ref()
                .map(|curve| curve.as_ref().map_or(0.0, |curve| curve.value(time)));
            let offset = Quat::from_euler(
                EulerRot::ZYX,
                z.to_radians(),
                y.to_radians(),
                x.to_radians(),
            );
            let mut parent = Quat::IDENTITY;
            let mut next = nodes[bone.node].parent;
            while let Some(index) = next {
                parent = pose[index].r * parent;
                next = nodes[index].parent;
            }
            pose[bone.node].r =
                (parent.inverse() * offset * parent * pose[bone.node].r).normalize();
        }
    }
}

pub fn smooth_angle(current: f32, target: f32, dt: f32, rate: f32) -> f32 {
    if !current.is_finite() || !target.is_finite() {
        return current;
    }
    let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
    let rate = if rate.is_finite() { rate.max(0.0) } else { 0.0 };
    let delta = (target - current + PI).rem_euclid(TAU) - PI;
    current + delta * (1.0 - (-rate * dt).exp())
}

/// Model size while resting, typing or right-clicking.
const SHRUNK_SIZE: f32 = 0.7;
/// Covers 95 % of a size change in 0.4 s.
const SIZE_RATE: f32 = 7.5;

/// The model size one frame later, easing towards the size `state` calls for.
pub fn ease_size(current: f32, state: State, dt: f32) -> f32 {
    let target = if state.shrinks() { SHRUNK_SIZE } else { 1.0 };
    let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
    current + (target - current) * (1.0 - (-SIZE_RATE * dt).exp())
}

pub fn restarted(
    previous_state: Option<State>,
    state: State,
    previous_state_time: Option<f32>,
    state_time: f32,
) -> bool {
    previous_state == Some(state)
        && previous_state_time.is_some_and(|previous| {
            previous.is_finite() && state_time.is_finite() && state_time < previous
        })
}

pub fn smoothstep(amount: f32) -> f32 {
    let amount = amount.clamp(0.0, 1.0);
    amount * amount * (3.0 - 2.0 * amount)
}

pub fn clip_time(time: f32, duration: f32, looping: bool) -> f32 {
    if !time.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    if looping {
        time.rem_euclid(duration)
    } else {
        time.clamp(0.0, duration)
    }
}

pub fn advance_clip_time(current: f32, dt: f32, speed: f32, restart: bool) -> f32 {
    let current = if restart || !current.is_finite() {
        0.0
    } else {
        current.max(0.0)
    };
    let dt = if dt.is_finite() {
        dt.clamp(0.0, 0.1)
    } else {
        0.0
    };
    let speed = if speed.is_finite() {
        speed.max(0.0)
    } else {
        0.0
    };
    current + dt * speed
}

pub fn is_looping(state: State, clip_name: &str) -> bool {
    clip_name == "Flap"
        || matches!(
            state,
            State::Idle | State::Walk | State::Run | State::Sleep | State::Drag | State::Load
        )
        || state.as_str() == "typing"
}

pub fn blend_duration(state: State) -> f32 {
    match state {
        State::PawLeft | State::PawRight | State::PawBoth | State::ScrollUp | State::ScrollDown => {
            0.06
        }
        // Entry into the tuck, which the looping sleep clip does not contain.
        State::Sleep => 0.6,
        _ => 0.18,
    }
}

pub fn sample(model: &Model, clip_index: usize, time: f32, looping: bool) -> Vec<Trs> {
    let clip = &model.clips[clip_index];
    let t = clip_time(time, clip.duration, looping);
    let mut pose: Vec<_> = model.nodes.iter().map(|node| node.rest).collect();
    for channel in &clip.channels {
        match &channel.keys {
            Keys::Translation(keys) => {
                pose[channel.node].t = sample_vec3(&channel.times, keys, t);
            }
            Keys::Rotation(keys) => {
                pose[channel.node].r = sample_quat(&channel.times, keys, t);
            }
            Keys::Scale(keys) => {
                pose[channel.node].s = sample_vec3(&channel.times, keys, t);
            }
        }
    }
    pose
}

pub fn blend(from: &[Trs], to: &[Trs], amount: f32) -> Vec<Trs> {
    debug_assert_eq!(from.len(), to.len());
    let k = amount.clamp(0.0, 1.0);
    from.iter()
        .zip(to)
        .map(|(from, to)| Trs {
            t: from.t.lerp(to.t, k),
            r: from.r.slerp(to.r, k).normalize(),
            s: from.s.lerp(to.s, k),
        })
        .collect()
}

pub fn world_matrices(nodes: &[Node], local: &[Trs]) -> Vec<Mat4> {
    debug_assert_eq!(nodes.len(), local.len());
    let mut result = vec![None; nodes.len()];
    let mut visiting = vec![false; nodes.len()];
    for index in 0..nodes.len() {
        compute_world(index, nodes, local, &mut result, &mut visiting);
    }
    result.into_iter().map(Option::unwrap).collect()
}

/// Mesh-space to scene-space matrix per joint; the skinned node's own transform is ignored.
pub fn joint_matrices(skin: &Skin, world: &[Mat4]) -> Vec<Mat4> {
    skin.joints
        .iter()
        .zip(&skin.inverse_bind)
        .map(|(&joint, inverse_bind)| world[joint] * *inverse_bind)
        .collect()
}

pub fn skin_matrix(joints: &[Mat4], influence: &Influence) -> Mat4 {
    influence
        .joints
        .iter()
        .zip(influence.weights)
        .fold(Mat4::ZERO, |sum, (&joint, weight)| {
            sum + joints[usize::from(joint)] * weight
        })
}

fn sample_vec3(times: &[f32], values: &[Vec3], time: f32) -> Vec3 {
    let (a, b, amount) = sample_interval(times, time);
    values[a].lerp(values[b], amount)
}

fn sample_quat(times: &[f32], values: &[Quat], time: f32) -> Quat {
    let (a, b, amount) = sample_interval(times, time);
    values[a].slerp(values[b], amount).normalize()
}

fn sample_interval(times: &[f32], time: f32) -> (usize, usize, f32) {
    if time <= times[0] {
        return (0, 0, 0.0);
    }
    let last = times.len() - 1;
    if time >= times[last] {
        return (last, last, 0.0);
    }
    let upper = times.partition_point(|key| *key <= time);
    let lower = upper - 1;
    let amount = (time - times[lower]) / (times[upper] - times[lower]);
    (lower, upper, amount)
}

fn compute_world(
    index: usize,
    nodes: &[Node],
    local: &[Trs],
    result: &mut [Option<Mat4>],
    visiting: &mut [bool],
) -> Mat4 {
    if let Some(world) = result[index] {
        return world;
    }
    assert!(
        !visiting[index],
        "model node '{}' hierarchy contains a cycle",
        nodes[index].name
    );
    visiting[index] = true;
    let transform =
        Mat4::from_scale_rotation_translation(local[index].s, local[index].r, local[index].t);
    let world = if let Some(parent) = nodes[index].parent {
        compute_world(parent, nodes, local, result, visiting) * transform
    } else {
        transform
    };
    visiting[index] = false;
    result[index] = Some(world);
    world
}

#[cfg(test)]
mod tests {
    use super::{
        advance_clip_time, blend, clip_time, ease_size, is_looping, joint_matrices, restarted,
        sample, skin_matrix, smooth_angle, smoothstep, world_matrices, BoneOffset, Segment,
        StateAnim,
    };
    use crate::model::asset::{Channel, Clip, Influence, Keys, Model, Node, Skin, Trs};
    use crate::model::root::Curve;
    use catcursor_core::State;
    use glam::{Mat4, Quat, Vec3};
    use std::collections::HashMap;
    use std::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn size_eases_down_when_resting_and_back_up_when_moving() {
        // 0.4 s at 60 fps; returns the size reached after checking it never overshoots.
        let run = |from: f32, state: State| {
            (0..24).fold(from, |size, _| {
                let next = ease_size(size, state, 1.0 / 60.0);
                assert!((next - size) * (1.0 - 2.0 * f32::from(state.shrinks())) >= 0.0);
                next
            })
        };
        for state in [State::Idle, State::PawRight] {
            let size = run(1.0, state);
            assert!((0.7..0.72).contains(&size), "{state:?} {size}");
        }
        for state in [State::Walk, State::Run] {
            let size = run(0.7, state);
            assert!((0.98..=1.0).contains(&size), "{state:?} {size}");
        }
    }

    fn trs(t: Vec3, r: Quat, s: Vec3) -> Trs {
        Trs { t, r, s }
    }

    fn model(clip: Clip) -> Model {
        Model {
            nodes: vec![Node {
                name: "root".into(),
                parent: None,
                rest: trs(Vec3::new(1.0, 0.0, 0.0), Quat::IDENTITY, Vec3::ONE),
                mesh: None,
                skin: None,
            }],
            meshes: vec![],
            skins: vec![],
            clips: vec![clip],
            texture: crate::model::asset::Texture {
                width: 1,
                height: 1,
                rgba: vec![0, 0, 0, 255],
            },
            scale: 1.0,
            state_clips: HashMap::new(),
            setup: Default::default(),
        }
    }

    #[test]
    fn segments_play_in_order_reversed_or_frozen() {
        let segment = |clip, from, to, duration| Segment {
            clip,
            from,
            to,
            hold_at: None,
            reverse: false,
            duration,
        };
        let anim = StateAnim {
            segments: vec![
                Segment {
                    reverse: true,
                    ..segment(0, 0.0, 1.0, 0.5)
                },
                segment(1, 0.2, 0.4, 1.0),
                Segment {
                    hold_at: Some(0.7),
                    ..segment(2, 0.0, 1.0, 1.0)
                },
            ],
            bones: vec![],
        };
        assert_eq!(anim.locate(0.125, false), (0, 0.75));
        assert_eq!(anim.locate(1.0, false).0, 1);
        assert!((anim.locate(1.0, false).1 - 0.3).abs() < 1e-6);
        assert_eq!(anim.locate(9.0, false), (2, 0.7));
        assert_eq!(anim.locate(2.625, true), (0, 0.75));
    }

    #[test]
    fn bone_offsets_rotate_in_model_space_and_are_inherited() {
        let node = |name: &str, parent, t, r| Node {
            name: name.into(),
            parent,
            rest: trs(t, r, Vec3::ONE),
            mesh: None,
            skin: None,
        };
        let nodes = [
            node("root", None, Vec3::ZERO, Quat::from_rotation_y(FRAC_PI_2)),
            node("neck", Some(0), Vec3::ZERO, Quat::from_rotation_z(0.7)),
            node("head", Some(1), Vec3::new(0.0, 1.0, 0.0), Quat::IDENTITY),
        ];
        let rest: Vec<_> = nodes.iter().map(|node| node.rest).collect();
        let anim = StateAnim {
            segments: vec![],
            bones: vec![BoneOffset {
                node: 1,
                rotation: [Some(Curve::Constant(90.0)), None, None],
            }],
        };
        let mut pose = rest.clone();
        anim.offset_bones(&nodes, &mut pose, 0.0, false);
        let tip = |pose| world_matrices(&nodes, pose)[2].transform_point3(Vec3::ZERO);
        let turned = Quat::from_rotation_x(FRAC_PI_2) * tip(&rest);
        assert!(tip(&pose).abs_diff_eq(turned, 1e-5), "{}", tip(&pose));
    }

    #[test]
    fn angle_interpolation_uses_short_path_and_elapsed_time() {
        let once = smooth_angle(3.0, -3.0, 0.1, 4.0);
        let twice = smooth_angle(smooth_angle(3.0, -3.0, 0.05, 4.0), -3.0, 0.05, 4.0);
        assert!((once - twice).abs() < 1e-6);
        assert!(once > 3.0, "shortest path should cross PI, got {once}");
        assert!(smooth_angle(0.0, PI, 0.0, 12.0).abs() < 1e-6);
    }

    #[test]
    fn one_shot_clip_time_holds_last_key_while_loops_wrap() {
        assert_eq!(clip_time(3.0, 2.0, false), 2.0);
        assert_eq!(clip_time(3.0, 2.0, true), 1.0);
        let model = model(Clip {
            name: "one-shot".into(),
            duration: 2.0,
            channels: vec![Channel {
                node: 0,
                times: vec![0.0, 2.0],
                keys: Keys::Translation(vec![Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0)]),
            }],
        });
        let last = sample(&model, 0, 3.0, false)[0].t;
        assert_eq!(last, Vec3::new(4.0, 0.0, 0.0));
        assert_eq!(sample(&model, 0, 10.0, false)[0].t, last);
        assert_eq!(sample(&model, 0, 2.5, true)[0].t, Vec3::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn loop_modes_match_the_clip_contract() {
        for state in [
            State::Idle,
            State::Walk,
            State::Run,
            State::Drag,
            State::Sleep,
            State::Load,
            State::Typing,
        ] {
            assert!(is_looping(state, ""), "{state:?} should loop");
        }
        for state in [
            State::Sit,
            State::LieDown,
            State::Wake,
            State::PawLeft,
            State::PawRight,
            State::PawBoth,
            State::Stretch,
            State::Meow,
            State::Roll,
            State::Hiss,
            State::Confuse,
            State::ScrollUp,
            State::ScrollDown,
            State::Volume,
            State::SpinFall,
            State::PurrTurn,
        ] {
            assert!(!is_looping(state, ""), "{state:?} should play once");
        }
        assert!(is_looping(State::PawBoth, "Flap"));
    }

    #[test]
    fn same_state_restarts_only_when_state_time_decreases() {
        assert!(restarted(Some(State::Meow), State::Meow, Some(0.42), 0.0));
        assert!(!restarted(Some(State::Meow), State::Meow, Some(0.2), 0.3));
        assert!(!restarted(Some(State::Idle), State::Meow, Some(0.42), 0.0));
        assert!(!restarted(
            Some(State::Meow),
            State::Meow,
            Some(f32::NAN),
            0.0
        ));
        assert!((advance_clip_time(0.42, 0.016, 1.0, true) - 0.016).abs() < 1e-6);
        assert!((advance_clip_time(0.42, 0.016, 1.0, false) - 0.436).abs() < 1e-6);
    }

    #[test]
    fn smoothstep_has_flat_endpoints() {
        assert_eq!(smoothstep(0.0), 0.0);
        assert_eq!(smoothstep(1.0), 1.0);
        assert_eq!(smoothstep(0.5), 0.5);
    }

    #[test]
    fn body_rotation_eases_back_and_reactions_use_short_crossfades() {
        let eased = smooth_angle(1.0, 0.0, 0.016, 9.0);
        assert!(eased > 0.0 && eased < 1.0);
        assert_eq!(super::blend_duration(State::PawLeft), 0.06);
        assert_eq!(super::blend_duration(State::ScrollDown), 0.06);
        assert_eq!(super::blend_duration(State::Meow), 0.18);
    }

    #[test]
    fn samples_linear_keys_and_preserves_untargeted_rest_pose() {
        let model = model(Clip {
            name: "move".into(),
            duration: 2.0,
            channels: vec![Channel {
                node: 0,
                times: vec![0.0, 2.0],
                keys: Keys::Translation(vec![Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0)]),
            }],
        });
        assert_eq!(sample(&model, 0, 1.0, false)[0].t, Vec3::new(2.0, 0.0, 0.0));
    }

    #[test]
    fn rotation_interpolation_takes_the_short_path() {
        let model = model(Clip {
            name: "turn".into(),
            duration: 1.0,
            channels: vec![Channel {
                node: 0,
                times: vec![0.0, 1.0],
                keys: Keys::Rotation(vec![
                    Quat::IDENTITY,
                    Quat::from_rotation_y(350.0_f32.to_radians()),
                ]),
            }],
        });
        let half = sample(&model, 0, 0.5, false)[0].r;
        assert!(half.dot(Quat::from_rotation_y(-5.0_f32.to_radians())).abs() > 0.999);
    }

    #[test]
    fn blend_reaches_both_endpoints() {
        let from = [trs(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE)];
        let to = [trs(
            Vec3::new(2.0, 4.0, 6.0),
            Quat::from_rotation_x(1.0),
            Vec3::splat(2.0),
        )];
        assert_eq!(blend(&from, &to, 0.0)[0].t, from[0].t);
        assert_eq!(blend(&from, &to, 1.0)[0], to[0]);
    }

    #[test]
    fn child_world_transform_uses_parent_even_when_parent_is_later() {
        let nodes = [
            Node {
                name: "child".into(),
                parent: Some(1),
                rest: trs(Vec3::new(0.0, 2.0, 0.0), Quat::IDENTITY, Vec3::ONE),
                mesh: None,
                skin: None,
            },
            Node {
                name: "root".into(),
                parent: None,
                rest: trs(Vec3::new(1.0, 0.0, 0.0), Quat::IDENTITY, Vec3::ONE),
                mesh: None,
                skin: None,
            },
        ];
        let local: Vec<_> = nodes.iter().map(|node| node.rest).collect();
        let world = world_matrices(&nodes, &local);
        assert_eq!(
            world[0].transform_point3(Vec3::ZERO),
            Vec3::new(1.0, 2.0, 0.0)
        );
        assert_eq!(world[1], Mat4::from_translation(Vec3::X));
    }

    #[test]
    fn joint_matrices_are_identity_in_bind_pose_and_weights_blend_motion() {
        let mut model = model(Clip {
            name: "move".into(),
            duration: 1.0,
            channels: vec![Channel {
                node: 0,
                times: vec![0.0, 1.0],
                keys: Keys::Translation(vec![Vec3::X, Vec3::new(1.0, 2.0, 0.0)]),
            }],
        });
        model.nodes.push(model.nodes[0].clone());
        let bind = Mat4::from_translation(Vec3::X).inverse();
        let skin = Skin {
            joints: vec![0, 1],
            inverse_bind: vec![bind, bind],
        };
        let rest: Vec<_> = model.nodes.iter().map(|node| node.rest).collect();
        for matrix in joint_matrices(&skin, &world_matrices(&model.nodes, &rest)) {
            assert!(matrix.abs_diff_eq(Mat4::IDENTITY, 1e-6));
        }
        let posed = sample(&model, 0, 1.0, false);
        let joints = joint_matrices(&skin, &world_matrices(&model.nodes, &posed));
        let influence = Influence {
            joints: [0, 1, 0, 0],
            weights: [0.25, 0.75, 0.0, 0.0],
        };
        assert!(skin_matrix(&joints, &influence)
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(Vec3::new(0.0, 0.5, 0.0), 1e-6));
    }

    #[test]
    fn blend_clamps_crossfade_amount() {
        let from = [trs(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE)];
        let to = [trs(Vec3::X, Quat::IDENTITY, Vec3::ONE)];
        assert_eq!(blend(&from, &to, -1.0)[0].t, Vec3::ZERO);
        assert_eq!(blend(&from, &to, 2.0)[0].t, Vec3::X);
    }
}
