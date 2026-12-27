use super::asset::{Keys, Model, Node, Trs};
use glam::{Mat4, Quat, Vec3};

pub fn sample(model: &Model, clip_index: usize, time: f32) -> Vec<Trs> {
    let clip = &model.clips[clip_index];
    let t = if time.is_finite() {
        time.rem_euclid(clip.duration)
    } else {
        0.0
    };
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
    use super::{blend, sample, world_matrices};
    use crate::model::asset::{Channel, Clip, Keys, Model, Node, Trs};
    use glam::{Mat4, Quat, Vec3};
    use std::collections::HashMap;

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
            }],
            meshes: vec![],
            clips: vec![clip],
            texture: crate::model::asset::Texture {
                width: 1,
                height: 1,
                rgba: vec![0, 0, 0, 255],
            },
            scale: 1.0,
            state_clips: HashMap::new(),
            fallback_states: vec![],
        }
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
        assert_eq!(sample(&model, 0, 1.0)[0].t, Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(sample(&model, 0, 2.5)[0].t, Vec3::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn rotation_interpolation_takes_the_short_path() {
        let start = Quat::IDENTITY;
        let finish = Quat::from_rotation_y(350.0_f32.to_radians());
        let model = model(Clip {
            name: "turn".into(),
            duration: 1.0,
            channels: vec![Channel {
                node: 0,
                times: vec![0.0, 1.0],
                keys: Keys::Rotation(vec![start, finish]),
            }],
        });
        let half = sample(&model, 0, 0.5)[0].r;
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
            },
            Node {
                name: "root".into(),
                parent: None,
                rest: trs(Vec3::new(1.0, 0.0, 0.0), Quat::IDENTITY, Vec3::ONE),
                mesh: None,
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
}
