//! Edits that reshape a rig: renaming nodes, dropping joints and putting the skeleton under its armature.

use crate::glb::{Cleanup, Glb, as_usize};
use crate::scene::{Scene, Transform};
use anyhow::{Context, Result, bail};
use glam::Mat4;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Influences a vertex keeps, the four of one `JOINTS_0` and `WEIGHTS_0` pair.
const INFLUENCES: usize = 4;

pub fn rename(glb: &mut Glb, names: &BTreeMap<usize, String>) {
    let nodes = glb.array_mut("nodes");
    for (&node, name) in names {
        if let Some(node) = nodes.get_mut(node) {
            node["name"] = json!(name);
        }
    }
}

/// Total skin weight each node carries across every skinned mesh.
pub fn skin_weights(glb: &Glb) -> Result<HashMap<usize, f32>> {
    let mut totals = HashMap::new();
    for node in glb.array("nodes") {
        let (Some(skin), Some(mesh)) = (
            as_usize(node.get("skin")).and_then(|skin| glb.array("skins").get(skin)),
            as_usize(node.get("mesh")).and_then(|mesh| glb.array("meshes").get(mesh)),
        ) else {
            continue;
        };
        let joints = indices(skin.get("joints"));
        for primitive in mesh
            .get("primitives")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let attribute =
                |name: &str| as_usize(primitive.pointer(&format!("/attributes/{name}")));
            let (Some(slots), Some(weights)) = (attribute("JOINTS_0"), attribute("WEIGHTS_0"))
            else {
                continue;
            };
            let slots = glb.read_accessor(slots)?.values;
            let weights = glb.read_accessor(weights)?.values;
            for (&slot, &weight) in slots.iter().zip(&weights) {
                if let Some(&joint) = joints.get(slot as usize) {
                    *totals.entry(joint).or_default() += weight;
                }
            }
        }
    }
    Ok(totals)
}

/// Drop joints, handing each one's skin weights to the joint `targets` gives it, along with its animation channels.
pub fn drop_joints(glb: &mut Glb, targets: &BTreeMap<usize, usize>) -> Result<Cleanup> {
    let dropped: BTreeSet<usize> = targets.keys().copied().collect();
    let mut candidates = unskin(glb, targets)?;
    candidates.extend(drop_channels(glb, &dropped));
    remove_nodes(glb, &dropped)?;
    glb.remove_unused_accessors(&candidates)
}

/// Leave the skeleton under exactly one node named `name`, folding any node above that one into it.
pub fn armature(glb: &mut Glb, tops: &[usize], name: &str) -> Result<()> {
    let scene = Scene::new(&glb.json)?;
    let chains: BTreeSet<Vec<usize>> = tops
        .iter()
        .map(|&top| {
            let mut chain = Vec::new();
            let mut current = scene.parents[top];
            while let Some(node) = current {
                chain.push(node);
                current = scene.parents[node];
            }
            chain.reverse();
            chain
        })
        .collect();
    let mut chains = chains.into_iter();
    let (Some(chain), None) = (chains.next(), chains.next()) else {
        bail!("the skeleton's top bones hang under different nodes");
    };
    match chain.split_last() {
        Some((&armature, wrappers)) => {
            glb.array_mut("nodes")[armature]["name"] = json!(name);
            remove_nodes(glb, &wrappers.iter().copied().collect())
        }
        None => {
            let armature = glb.array("nodes").len();
            glb.array_mut("nodes")
                .push(json!({"name": name, "children": tops}));
            for scene in glb.array_mut("scenes") {
                let Some(roots) = scene.get_mut("nodes").and_then(Value::as_array_mut) else {
                    continue;
                };
                let is_top = |root: &Value| as_usize(Some(root)).is_some_and(|r| tops.contains(&r));
                if roots.iter().any(is_top) {
                    roots.retain(|root| !is_top(root));
                    roots.push(json!(armature));
                }
            }
            Ok(())
        }
    }
}

/// Add an unskinned joint named `name` at the origin of the `armature` node to every skin, returning the accessors it replaced.
pub fn add_joint(glb: &mut Glb, armature: usize, name: &str) -> Result<BTreeSet<usize>> {
    let scene = Scene::new(&glb.json)?;
    let world = scene.world_matrices(&scene.defaults)[armature];
    let node = glb.array("nodes").len();
    glb.array_mut("nodes").push(json!({"name": name}));
    let parent = glb.array_mut("nodes")[armature]
        .as_object_mut()
        .context("the armature node is not an object")?;
    parent
        .entry("children")
        .or_insert(json!([]))
        .as_array_mut()
        .context("the armature's children are not a list")?
        .push(json!(node));
    let mut candidates = BTreeSet::new();
    for skin_index in 0..glb.array("skins").len() {
        let skin = glb.array("skins")[skin_index].clone();
        let mut joints = indices(skin.get("joints"));
        joints.push(node);
        if let Some(accessor) = as_usize(skin.get("inverseBindMatrices")) {
            let mut matrices = glb.read_accessor(accessor)?.values;
            matrices.extend(world.inverse().to_cols_array());
            let replacement = glb.append_accessor(&matrices, "MAT4", false)?;
            glb.array_mut("skins")[skin_index]["inverseBindMatrices"] = json!(replacement);
            candidates.insert(accessor);
        }
        glb.array_mut("skins")[skin_index]["joints"] = json!(joints);
    }
    Ok(candidates)
}

/// Remap every vertex of the skinned meshes off the dropped joints, and take them out of their skins.
fn unskin(glb: &mut Glb, targets: &BTreeMap<usize, usize>) -> Result<BTreeSet<usize>> {
    let mut candidates = BTreeSet::new();
    for skin_index in 0..glb.array("skins").len() {
        let skin = glb.array("skins")[skin_index].clone();
        let joints = indices(skin.get("joints"));
        if !joints.iter().any(|joint| targets.contains_key(joint)) {
            continue;
        }
        let kept: Vec<usize> = joints
            .iter()
            .copied()
            .filter(|joint| !targets.contains_key(joint))
            .collect();
        let slot_of: HashMap<usize, usize> = kept
            .iter()
            .enumerate()
            .map(|(slot, &joint)| (joint, slot))
            .collect();
        let remap: Vec<usize> = joints
            .iter()
            .map(|joint| {
                let heir = targets.get(joint).copied().unwrap_or(*joint);
                slot_of.get(&heir).copied().with_context(|| {
                    format!("node {heir} takes over weights but is not in skin {skin_index}")
                })
            })
            .collect::<Result<_>>()?;
        if let Some(accessor) = as_usize(skin.get("inverseBindMatrices")) {
            let matrices = glb.read_accessor(accessor)?.values;
            let rows: Vec<f32> = matrices
                .chunks_exact(16)
                .zip(&joints)
                .filter(|(_, joint)| !targets.contains_key(joint))
                .flat_map(|(matrix, _)| matrix.iter().copied())
                .collect();
            let replacement = glb.append_accessor(&rows, "MAT4", false)?;
            glb.array_mut("skins")[skin_index]["inverseBindMatrices"] = json!(replacement);
            candidates.insert(accessor);
        }
        glb.array_mut("skins")[skin_index]["joints"] = json!(kept);
        let meshes: BTreeSet<usize> = glb
            .array("nodes")
            .iter()
            .filter(|node| as_usize(node.get("skin")) == Some(skin_index))
            .filter_map(|node| as_usize(node.get("mesh")))
            .collect();
        for mesh in meshes {
            let shared = glb.array("nodes").iter().any(|node| {
                as_usize(node.get("mesh")) == Some(mesh)
                    && as_usize(node.get("skin")).is_some_and(|other| other != skin_index)
            });
            if shared {
                bail!("mesh {mesh} is bound to more than one skin, which is not supported yet");
            }
            let primitives = glb.array("meshes")[mesh]
                .get("primitives")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            for primitive in 0..primitives {
                candidates.extend(reweight(glb, mesh, primitive, &remap)?);
            }
        }
    }
    Ok(candidates)
}

/// Point one primitive's influences through `remap`, merging the ones that now land on the same joint.
fn reweight(glb: &mut Glb, mesh: usize, primitive: usize, remap: &[usize]) -> Result<Vec<usize>> {
    let attributes = glb.array("meshes")[mesh]["primitives"][primitive]["attributes"].clone();
    if attributes.get("JOINTS_1").is_some() {
        bail!("mesh {mesh} has more than four influences per vertex, which is not supported yet");
    }
    let (Some(slots_accessor), Some(weights_accessor)) = (
        as_usize(attributes.get("JOINTS_0")),
        as_usize(attributes.get("WEIGHTS_0")),
    ) else {
        return Ok(Vec::new());
    };
    let slots = glb.read_accessor(slots_accessor)?.values;
    let weights = glb.read_accessor(weights_accessor)?.values;
    let mut new_slots = Vec::with_capacity(slots.len());
    let mut new_weights = Vec::with_capacity(weights.len());
    for (slots, weights) in slots
        .chunks_exact(INFLUENCES)
        .zip(weights.chunks_exact(INFLUENCES))
    {
        let mut merged: Vec<(usize, f32)> = Vec::with_capacity(INFLUENCES);
        for (&slot, &weight) in slots.iter().zip(weights) {
            if weight <= 0.0 {
                continue;
            }
            let joint = *remap
                .get(slot as usize)
                .with_context(|| format!("mesh {mesh} names joint {slot}, which its skin lacks"))?;
            match merged.iter_mut().find(|(other, _)| *other == joint) {
                Some((_, total)) => *total += weight,
                None => merged.push((joint, weight)),
            }
        }
        merged.sort_by(|a, b| b.1.total_cmp(&a.1));
        merged.resize(INFLUENCES, (0, 0.0));
        for (joint, weight) in merged {
            new_slots.push(u16::try_from(joint).context("a skin has more than 65535 joints")?);
            new_weights.push(weight);
        }
    }
    let slots = glb.append_accessor_u16(&new_slots, "VEC4")?;
    let weights = glb.append_accessor(&new_weights, "VEC4", false)?;
    let attributes = &mut glb.array_mut("meshes")[mesh]["primitives"][primitive]["attributes"];
    attributes["JOINTS_0"] = json!(slots);
    attributes["WEIGHTS_0"] = json!(weights);
    Ok(vec![slots_accessor, weights_accessor])
}

/// Remove the channels that animate these nodes, and the samplers and clips left with nothing.
fn drop_channels(glb: &mut Glb, nodes: &BTreeSet<usize>) -> BTreeSet<usize> {
    let mut candidates = BTreeSet::new();
    let sampler_accessors = |sampler: &Value| {
        ["input", "output"]
            .into_iter()
            .filter_map(|key| as_usize(sampler.get(key)))
            .collect::<Vec<_>>()
    };
    for animation in glb.array_mut("animations").iter_mut() {
        let Some(channels) = animation.get_mut("channels").and_then(Value::as_array_mut) else {
            continue;
        };
        channels.retain(|channel| {
            !as_usize(channel.pointer("/target/node")).is_some_and(|node| nodes.contains(&node))
        });
        let used: BTreeSet<usize> = channels
            .iter()
            .filter_map(|channel| as_usize(channel.get("sampler")))
            .collect();
        let Some(samplers) = animation.get_mut("samplers").and_then(Value::as_array_mut) else {
            continue;
        };
        let mut new_index = vec![None; samplers.len()];
        let (mut index, mut next) = (0, 0);
        samplers.retain(|sampler| {
            let keep = used.contains(&index);
            if keep {
                new_index[index] = Some(next);
                next += 1;
            } else {
                candidates.extend(sampler_accessors(sampler));
            }
            index += 1;
            keep
        });
        for channel in animation["channels"].as_array_mut().into_iter().flatten() {
            if let Some(Some(sampler)) =
                as_usize(channel.get("sampler")).and_then(|old| new_index.get(old).copied())
            {
                channel["sampler"] = json!(sampler);
            }
        }
    }
    glb.array_mut("animations").retain(|animation| {
        animation
            .get("channels")
            .and_then(Value::as_array)
            .is_some_and(|channels| !channels.is_empty())
    });
    candidates
}

/// Remove nodes, handing their children to the nearest kept ancestor without moving them.
pub fn remove_nodes(glb: &mut Glb, removed: &BTreeSet<usize>) -> Result<()> {
    if removed.is_empty() {
        return Ok(());
    }
    if glb
        .array("extensionsUsed")
        .iter()
        .any(|extension| extension.as_str() == Some("KHR_animation_pointer"))
    {
        bail!("nodes cannot be removed from files using KHR_animation_pointer yet");
    }
    let scene = Scene::new(&glb.json)?;
    let count = scene.names.len();
    for &node in removed {
        let value = glb
            .array("nodes")
            .get(node)
            .with_context(|| format!("node {node} does not exist"))?;
        if let Some(key) = ["mesh", "camera", "skin"]
            .into_iter()
            .find(|key| value.get(key).is_some())
        {
            bail!("{} holds a {key} and cannot be removed", scene.names[node]);
        }
    }
    let referenced = glb
        .array("skins")
        .iter()
        .flat_map(|skin| indices(skin.get("joints")))
        .chain(glb.array("animations").iter().flat_map(|animation| {
            animation
                .get("channels")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|channel| as_usize(channel.pointer("/target/node")))
        }));
    for node in referenced {
        if removed.contains(&node) {
            bail!("{} is still a joint or animated", scene.names[node]);
        }
    }
    let world = scene.world_matrices(&scene.defaults);
    let kept_ancestor = |node: usize| {
        let mut current = scene.parents[node];
        while let Some(parent) = current {
            if !removed.contains(&parent) {
                return Some(parent);
            }
            current = scene.parents[parent];
        }
        None
    };
    let top_removed = |node: usize| {
        let mut top = node;
        let mut current = scene.parents[node];
        while let Some(parent) = current {
            top = parent;
            current = scene.parents[parent];
        }
        top
    };
    let adopted: BTreeMap<usize, Option<usize>> = (0..count)
        .filter(|node| !removed.contains(node))
        .filter(|&node| scene.parents[node].is_some_and(|parent| removed.contains(&parent)))
        .map(|node| (node, kept_ancestor(node)))
        .collect();
    let new_index = renumber(count, removed);
    let remap = |node: usize| new_index[node].map(|index| json!(index));
    let nodes = glb.array_mut("nodes");
    for (node, value) in nodes.iter_mut().enumerate() {
        if removed.contains(&node) {
            continue;
        }
        let mut children: Vec<usize> = indices(value.get("children"))
            .into_iter()
            .filter(|child| !removed.contains(child))
            .collect();
        children.extend(
            adopted
                .iter()
                .filter(|(_, parent)| **parent == Some(node))
                .map(|(&child, _)| child),
        );
        let object = value.as_object_mut().context("node is not an object")?;
        if children.is_empty() {
            object.remove("children");
        } else {
            object.insert(
                "children".into(),
                Value::Array(children.into_iter().filter_map(remap).collect()),
            );
        }
    }
    for (&child, &parent) in &adopted {
        let parent_world = parent.map_or(Mat4::IDENTITY, |parent| world[parent]);
        let local = Transform::from_matrix(parent_world.inverse() * world[child]);
        let object = nodes[child]
            .as_object_mut()
            .context("node is not an object")?;
        object.remove("matrix");
        object.insert("translation".into(), json!(local.translation.to_array()));
        object.insert("rotation".into(), json!(local.rotation.to_array()));
        object.insert("scale".into(), json!(local.scale.to_array()));
    }
    for scene_value in glb.array_mut("scenes") {
        let Some(roots) = scene_value.get_mut("nodes").and_then(Value::as_array_mut) else {
            continue;
        };
        let old: Vec<usize> = roots
            .iter()
            .filter_map(|root| as_usize(Some(root)))
            .collect();
        let mut new: Vec<usize> = old
            .iter()
            .copied()
            .filter(|root| !removed.contains(root))
            .collect();
        new.extend(
            adopted
                .iter()
                .filter(|(child, parent)| parent.is_none() && old.contains(&top_removed(**child)))
                .map(|(&child, _)| child),
        );
        *roots = new.into_iter().filter_map(remap).collect();
    }
    for skin in glb.array_mut("skins") {
        let joints: Vec<Value> = indices(skin.get("joints"))
            .into_iter()
            .filter_map(remap)
            .collect();
        skin["joints"] = Value::Array(joints);
        if let Some(object) = skin.as_object_mut()
            && let Some(skeleton) = as_usize(object.get("skeleton"))
        {
            match remap(skeleton) {
                Some(index) => object.insert("skeleton".into(), index),
                None => object.remove("skeleton"),
            };
        }
    }
    for animation in glb.array_mut("animations") {
        for channel in animation
            .get_mut("channels")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(index) = as_usize(channel.pointer("/target/node")).and_then(remap) {
                channel["target"]["node"] = index;
            }
        }
    }
    let mut index = 0;
    glb.array_mut("nodes").retain(|_| {
        index += 1;
        !removed.contains(&(index - 1))
    });
    Ok(())
}

fn indices(value: Option<&Value>) -> Vec<usize> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| as_usize(Some(item)))
        .collect()
}

/// New index of every old one, `None` for the removed.
fn renumber(count: usize, removed: &BTreeSet<usize>) -> Vec<Option<usize>> {
    let mut next = 0;
    (0..count)
        .map(|index| {
            (!removed.contains(&index)).then(|| {
                next += 1;
                next - 1
            })
        })
        .collect()
}
