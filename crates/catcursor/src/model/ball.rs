//! Curling a model into a ball: the manifest tucks its bones in, then the mesh is rounded off.
//! Positions are in model units.

use super::anim;
use super::asset::{Node, Trs};
use glam::Vec3;

/// Pieces each triangle edge is cut into, so that large flat faces can bend.
const STEPS: u32 = 5;

#[derive(Clone, Debug)]
pub struct Tuck {
    pub node: usize,
    /// Degrees about the model's x, y and z axes.
    pub rotation: [f32; 3],
    pub shift: Vec3,
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub struct Setup {
    /// Parents come before their children.
    pub tucks: Vec<Tuck>,
    /// How far the surface is pulled onto a sphere, 0 to 1.
    pub roundness: f32,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            tucks: Vec::new(),
            roundness: 0.75,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct Sphere {
    pub centre: Vec3,
    pub radius: f32,
}

/// The rest pose with the bones tucked in.
pub fn pose(nodes: &[Node], setup: &Setup) -> Vec<Trs> {
    let mut pose: Vec<_> = nodes.iter().map(|node| node.rest).collect();
    for tuck in &setup.tucks {
        anim::rotate_bone(nodes, &mut pose, tuck.node, tuck.rotation);
        let shift = match nodes[tuck.node].parent {
            Some(parent) => anim::world_matrices(nodes, &pose)[parent]
                .inverse()
                .transform_vector3(tuck.shift),
            None => tuck.shift,
        };
        pose[tuck.node].t += shift;
        pose[tuck.node].s *= tuck.scale;
    }
    pose
}

/// Smallest and largest coordinates of the points.
pub fn bounds(points: &[Point]) -> (Vec3, Vec3) {
    points.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(low, high), point| (low.min(point.position), high.max(point.position)),
    )
}

/// Cut up the triangles and pull them `amount` of the way onto the sphere.
pub fn round(
    points: &[Point],
    indices: &[u32],
    sphere: Sphere,
    amount: f32,
) -> (Vec<Point>, Vec<u32>) {
    let mut out = Vec::new();
    let mut triangles = Vec::new();
    for triangle in indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| points[triangle[i] as usize]);
        let first = out.len() as u32;
        for i in 0..=STEPS {
            for j in 0..=STEPS - i {
                let (u, v) = (i as f32 / STEPS as f32, j as f32 / STEPS as f32);
                let mix = |a: Vec3, b: Vec3, c: Vec3| a + (b - a) * u + (c - a) * v;
                let position = mix(a.position, b.position, c.position);
                let normal = mix(a.normal, b.normal, c.normal);
                let outwards = (position - sphere.centre).normalize_or_zero();
                let onto = sphere.centre + outwards * sphere.radius;
                out.push(Point {
                    position: position.lerp(onto, amount),
                    normal: normal.lerp(outwards, amount).normalize_or_zero(),
                    uv: [0, 1].map(|k| a.uv[k] + (b.uv[k] - a.uv[k]) * u + (c.uv[k] - a.uv[k]) * v),
                });
            }
        }
        // Row `i` starts after the `STEPS + 1 - k` points of each earlier row `k`.
        let row = |i: u32| first + i * (STEPS + 1) - i * i.saturating_sub(1) / 2;
        for i in 0..STEPS {
            for j in 0..STEPS - i {
                triangles.extend([row(i) + j, row(i + 1) + j, row(i) + j + 1]);
                if j + 1 < STEPS - i {
                    triangles.extend([row(i + 1) + j, row(i + 1) + j + 1, row(i) + j + 1]);
                }
            }
        }
    }
    (out, triangles)
}

#[cfg(test)]
mod tests {
    use super::{round, Point, Sphere};
    use glam::Vec3;

    #[test]
    fn a_flat_face_bends_onto_the_sphere_and_keeps_its_triangles_whole() {
        let corner = |x: f32, y: f32| Point {
            position: Vec3::new(x, y, 1.0),
            normal: Vec3::Z,
            uv: [0.0, 0.0],
        };
        let points = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(0.0, 1.0)];
        let sphere = Sphere {
            centre: Vec3::ZERO,
            radius: 2.0,
        };
        let (out, indices) = round(&points, &[0, 1, 2], sphere, 1.0);
        assert_eq!(indices.len(), 25 * 3);
        assert!(out.iter().all(|p| (p.position.length() - 2.0).abs() < 1e-5));
        let mut used = vec![false; out.len()];
        for &index in &indices {
            used[index as usize] = true;
        }
        assert!(used.iter().all(|used| *used));
    }
}
