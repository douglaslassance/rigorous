//! Reference poses a rig is read in: the pose its meshes were bound in, or a T-pose built from its systems.

use crate::glb::{Glb, as_usize};
use crate::scene::{Scene, Transform, rotation_of};
use crate::systems::{Side, System};
use anyhow::Result;
use glam::{Mat4, Quat, Vec3};
use serde_json::Value;
use std::collections::HashMap;

/// Each joint where its skin's inverse bind matrices put it, anchored at the skin's top joint since they omit the mesh's own transform.
pub fn bind_pose(glb: &Glb, scene: &Scene) -> Result<Vec<Transform>> {
    let rest = scene.world_matrices(&scene.defaults);
    let rank: HashMap<usize, usize> = scene
        .order
        .iter()
        .enumerate()
        .map(|(rank, &node)| (node, rank))
        .collect();
    let mut bound: HashMap<usize, Mat4> = HashMap::new();
    for skin in glb.array("skins") {
        let Some(accessor) = as_usize(skin.get("inverseBindMatrices")) else {
            continue;
        };
        let matrices = glb.read_accessor(accessor)?.values;
        let inverse_binds: Vec<(usize, Mat4)> = skin
            .get("joints")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|joint| as_usize(Some(joint)))
            .zip(matrices.chunks_exact(16).map(Mat4::from_cols_slice))
            .filter(|&(joint, matrix)| {
                joint < scene.names.len() && matrix.determinant().abs() > f32::EPSILON
            })
            .collect();
        let Some(&(top, top_inverse_bind)) = inverse_binds
            .iter()
            .min_by_key(|(joint, _)| rank.get(joint).copied().unwrap_or(usize::MAX))
        else {
            continue;
        };
        let anchor = rest[top] * top_inverse_bind;
        for (joint, inverse_bind) in inverse_binds {
            bound
                .entry(joint)
                .or_insert_with(|| anchor * inverse_bind.inverse());
        }
    }
    let mut locals = scene.defaults.clone();
    let mut world = vec![Mat4::IDENTITY; scene.names.len()];
    for &node in &scene.order {
        let parent = scene.parents[node].map_or(Mat4::IDENTITY, |parent| world[parent]);
        match bound.get(&node) {
            Some(&matrix) => {
                locals[node] = Transform::from_matrix(parent.inverse() * matrix);
                world[node] = matrix;
            }
            None => world[node] = parent * locals[node].matrix(),
        }
    }
    Ok(locals)
}

/// `base` with the spine and neck straight up, the arms and fingers straight out, the thumbs halfway forward and the legs straight down.
pub fn t_pose(
    scene: &Scene,
    base: &[Transform],
    systems: &[System],
    find: impl Fn(&str) -> Option<usize>,
    facing: Vec3,
) -> Vec<Transform> {
    let left = Vec3::Y.cross(facing).normalize_or(Vec3::X);
    let out = |side: Side| match side {
        Side::L => left,
        Side::R => -left,
    };
    let mut aims: Vec<(usize, usize, Vec3)> = Vec::new();
    let mut aim = |bone: &str, child: &str, direction: Vec3| {
        if let (Some(bone), Some(child)) = (find(bone), find(child)) {
            aims.push((bone, child, direction));
        }
    };
    let neck_or_head = systems.iter().find_map(|system| match system {
        System::Head { neck, head, .. } => Some(neck.clone().unwrap_or_else(|| head.clone())),
        _ => None,
    });
    for system in systems {
        match system {
            System::Spine { vertebrae, .. } => {
                for pair in vertebrae.windows(2) {
                    aim(&pair[0], &pair[1], Vec3::Y);
                }
                if let (Some(last), Some(above)) = (vertebrae.last(), &neck_or_head) {
                    aim(last, above, Vec3::Y);
                }
            }
            System::Head {
                neck: Some(neck),
                head,
                ..
            } => aim(neck, head, Vec3::Y),
            System::Head { neck: None, .. } => {}
            System::Arm {
                side,
                shoulder,
                upper_arm,
                forearm,
                hand,
                ..
            } => {
                if let Some(shoulder) = shoulder {
                    aim(shoulder, upper_arm, out(*side));
                }
                aim(upper_arm, forearm, out(*side));
                aim(forearm, hand, out(*side));
                let knuckle = ["middle", "index", "ring", "pinky"]
                    .iter()
                    .find_map(|wanted| {
                        systems.iter().find_map(|other| match other {
                            System::Finger {
                                name,
                                side: finger_side,
                                chain,
                                ..
                            } if name == wanted && finger_side == side => chain.first(),
                            _ => None,
                        })
                    });
                if let Some(knuckle) = knuckle {
                    aim(hand, knuckle, out(*side));
                }
            }
            System::Leg {
                upper_leg,
                lower_leg,
                foot,
                ..
            } => {
                aim(upper_leg, lower_leg, Vec3::NEG_Y);
                aim(lower_leg, foot, Vec3::NEG_Y);
            }
            System::Finger {
                name, side, chain, ..
            } => {
                let direction = if name == "thumb" {
                    (out(*side) + facing).normalize()
                } else {
                    out(*side)
                };
                for pair in chain.windows(2) {
                    aim(&pair[0], &pair[1], direction);
                }
            }
        }
    }
    let rank: HashMap<usize, usize> = scene
        .order
        .iter()
        .enumerate()
        .map(|(rank, &node)| (node, rank))
        .collect();
    aims.sort_by_key(|(bone, _, _)| rank.get(bone).copied().unwrap_or(usize::MAX));
    let mut locals = base.to_vec();
    for (bone, child, direction) in aims {
        let world = scene.world_matrices(&locals);
        let from = world[child].w_axis.truncate() - world[bone].w_axis.truncate();
        if from.length_squared() < 1e-12 {
            continue;
        }
        let swing = Quat::from_rotation_arc(from.normalize(), direction);
        let parent =
            scene.parents[bone].map_or(Quat::IDENTITY, |parent| rotation_of(world[parent]));
        locals[bone].rotation = (parent.inverse() * swing * rotation_of(world[bone])).normalize();
    }
    locals
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_hanging_arm_ends_up_straight_out_to_its_side() {
        let document = json!({"nodes": [
            {"name": "spine", "children": [1, 4]},
            {"name": "upper", "translation": [0.2, 0.0, 0.0], "children": [2]},
            {"name": "lower", "translation": [0.0, -0.3, 0.0], "children": [3]},
            {"name": "hand", "translation": [0.0, -0.3, 0.0]},
            {"name": "thigh", "translation": [-0.1, -0.5, 0.1], "children": [5]},
            {"name": "shin", "translation": [0.05, -0.4, 0.0]},
        ]});
        let scene = Scene::new(&document).unwrap();
        let systems = vec![
            System::Arm {
                side: Side::L,
                parent: None,
                shoulder: None,
                upper_arm: "upper".into(),
                forearm: "lower".into(),
                hand: "hand".into(),
            },
            System::Leg {
                side: Side::R,
                parent: None,
                upper_leg: "thigh".into(),
                lower_leg: "shin".into(),
                foot: "missing".into(),
                toe: None,
            },
        ];
        let find = |name: &str| scene.names.iter().position(|other| other == name);
        let posed = t_pose(&scene, &scene.defaults, &systems, find, Vec3::Z);
        let world = scene.world_matrices(&posed);
        let at = |name: &str| world[find(name).unwrap()].w_axis.truncate();
        assert!(
            (at("hand") - at("upper"))
                .normalize()
                .abs_diff_eq(Vec3::X, 1e-5)
        );
        assert!(
            (at("shin") - at("thigh"))
                .normalize()
                .abs_diff_eq(Vec3::NEG_Y, 1e-5)
        );
    }
}
