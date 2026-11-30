//! Whether a rig follows the skeleton spec, judged from its bone names and rest pose alone.

use crate::glb::{Glb, as_usize};
use crate::names::{self, BoneName, Kind, Spec, System, Word};
use crate::project::Project;
use crate::scene::{Scene, rotation_of};
use crate::skeleton::Skeleton;
use crate::systems::Side;
use anyhow::Result;
use glam::{Mat4, Vec3};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// Degrees a bone's +Y may stray from the direction to its child.
const AXIS_TOLERANCE: f32 = 10.0;
/// Fraction of the skeleton's height a position may stray past a boundary.
const POSITION_TOLERANCE: f32 = 0.01;
const SCALE_TOLERANCE: f32 = 1e-3;
/// How many position tolerances the soles' center may stray from the origin.
const STANCE_TOLERANCE: f32 = 2.0;
/// Fraction of the mesh's height above its lowest point that counts as the soles.
const SOLE_HEIGHT: f32 = 0.02;

/// Where the posed mesh meets the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stance {
    /// Height of the lowest vertex.
    pub floor: f32,
    /// Average of the vertices near that height.
    pub center: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    Name,
    Duplicate,
    Armature,
    Required,
    Side,
    Order,
    Root,
    Pelvis,
    Axis,
    Scale,
    Origin,
}

/// What `check --naming`, `--hierarchy` and `--orientation` narrow a check to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum)]
pub enum Category {
    Naming,
    Hierarchy,
    /// The rest pose, so scale and where the pelvis and the character stand too.
    Orientation,
}

impl Rule {
    pub fn label(self) -> &'static str {
        match self {
            Rule::Name => "name",
            Rule::Duplicate => "duplicate",
            Rule::Armature => "armature",
            Rule::Required => "required",
            Rule::Side => "side",
            Rule::Order => "order",
            Rule::Root => "root",
            Rule::Pelvis => "pelvis",
            Rule::Axis => "axis",
            Rule::Scale => "scale",
            Rule::Origin => "origin",
        }
    }

    pub fn category(self) -> Category {
        match self {
            Rule::Name | Rule::Duplicate | Rule::Side | Rule::Order => Category::Naming,
            Rule::Armature | Rule::Required | Rule::Root => Category::Hierarchy,
            Rule::Pelvis | Rule::Axis | Rule::Scale | Rule::Origin => Category::Orientation,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub rule: Rule,
    pub message: String,
}

/// A system's number and the joint it hangs from.
type Instance = (u32, usize);

struct Rig<'a> {
    scene: &'a Scene,
    skeleton: &'a Skeleton,
    project: &'a Project,
    positions: Vec<Vec3>,
    ups: Vec<Vec3>,
    tolerance: f32,
    bones: BTreeMap<usize, BoneName>,
    /// Every bone the project doesn't keep has a spec name.
    named: bool,
    /// The pelvis, or the top bone without one, which stands over the origin and sets the midline.
    center: Option<usize>,
    stance: Option<Stance>,
}

pub fn check(
    scene: &Scene,
    skeleton: &Skeleton,
    project: &Project,
    stance: Option<Stance>,
) -> Vec<Finding> {
    let world = scene.world_matrices(&scene.defaults);
    let positions: Vec<Vec3> = world.iter().map(|m| m.w_axis.truncate()).collect();
    let ups = world.iter().map(|&m| rotation_of(m) * Vec3::Y).collect();
    let heights = skeleton
        .joints
        .iter()
        .filter(|&&joint| !project.keeps(&scene.names[joint]))
        .map(|&joint| positions[joint].y);
    let (low, high) = heights.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), y| {
        (low.min(y), high.max(y))
    });
    let mut bones = BTreeMap::new();
    let mut roots = Vec::new();
    let mut unnamed: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for &joint in &skeleton.joints {
        let name = &scene.names[joint];
        if project.keeps(name) {
            continue;
        }
        match names::parse(name) {
            Ok(Spec::Bone(bone)) => {
                bones.insert(joint, bone);
            }
            Ok(Spec::Root) => roots.push(joint),
            Err(reason) => unnamed.entry(reason).or_default().push(name),
        }
    }
    let mut findings: Vec<Finding> = unnamed
        .iter()
        .map(|(reason, names)| Finding {
            rule: Rule::Name,
            message: match names.as_slice() {
                [name] => format!("{name} breaks the spec, {reason}"),
                names => format!(
                    "{} bones break the spec, {reason}: {}",
                    names.len(),
                    names.join(", ")
                ),
            },
        })
        .collect();
    let center = bones
        .iter()
        .find(|(_, bone)| bone.is(&Kind::Spine, &[Word::Pelvis]))
        .map(|(&joint, _)| joint)
        .or_else(|| {
            skeleton
                .joints
                .iter()
                .copied()
                .find(|&joint| !project.keeps(&scene.names[joint]))
        });
    let rig = Rig {
        scene,
        skeleton,
        project,
        positions,
        ups,
        tolerance: ((high - low) * POSITION_TOLERANCE).max(1e-4),
        bones,
        named: unnamed.is_empty(),
        center,
        stance,
    };
    findings.extend(rig.duplicates());
    findings.extend(rig.armature());
    findings.extend(rig.required());
    findings.extend(rig.roots(&roots));
    findings.extend(rig.sides());
    findings.extend(rig.order());
    findings.extend(rig.pelvis());
    findings.extend(rig.axes());
    findings.extend(rig.scales());
    findings.extend(rig.origin());
    findings.sort();
    findings.dedup();
    findings
}

impl Rig<'_> {
    fn name(&self, joint: usize) -> &str {
        &self.scene.names[joint]
    }

    fn midline(&self) -> f32 {
        self.center.map_or(0.0, |center| self.positions[center].x)
    }

    fn duplicates(&self) -> Vec<Finding> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for &joint in &self.skeleton.joints {
            *counts.entry(self.name(joint)).or_default() += 1;
        }
        counts
            .into_iter()
            .filter(|&(_, count)| count > 1)
            .map(|(name, count)| Finding {
                rule: Rule::Duplicate,
                message: format!("{count} bones are named {name}"),
            })
            .collect()
    }

    /// Each top joint hangs under exactly one node, named as the project says.
    fn armature(&self) -> Vec<Finding> {
        let wanted = &self.project.armature;
        let mut findings = Vec::new();
        for &joint in &self.skeleton.joints {
            if self.skeleton.joint_parent(self.scene, joint).is_some() {
                continue;
            }
            let mut path = Vec::new();
            let mut current = self.scene.parents[joint];
            while let Some(node) = current {
                path.push(self.name(node));
                current = self.scene.parents[node];
            }
            path.reverse();
            let message = match path.as_slice() {
                [only] if only == wanted => continue,
                [] => {
                    format!("the skeleton hangs under no node, the spec wants one named {wanted}")
                }
                path => format!(
                    "the skeleton hangs under {}, the spec wants one node named {wanted}",
                    path.join("/")
                ),
            };
            findings.push(Finding {
                rule: Rule::Armature,
                message,
            });
        }
        findings
    }

    fn required(&self) -> Vec<Finding> {
        self.project
            .require
            .iter()
            .filter(|name| {
                !self
                    .skeleton
                    .joints
                    .iter()
                    .any(|&joint| self.name(joint).eq_ignore_ascii_case(name))
            })
            .map(|name| Finding {
                rule: Rule::Required,
                message: format!("the rig has no {name} bone, which the project requires"),
            })
            .collect()
    }

    fn roots(&self, roots: &[usize]) -> Vec<Finding> {
        let mut findings = Vec::new();
        for &root in roots {
            if self.skeleton.joint_parent(self.scene, root).is_some() {
                findings.push(Finding {
                    rule: Rule::Root,
                    message: "root has a parent bone, it belongs at the top of the skeleton".into(),
                });
            }
            if (self.positions[root].x - self.midline()).abs() > self.tolerance {
                findings.push(Finding {
                    rule: Rule::Root,
                    message: "root sits off the midline".into(),
                });
            }
        }
        findings
    }

    /// Left is +X of the midline for a character facing +Z.
    fn sides(&self) -> Vec<Finding> {
        self.bones
            .iter()
            .filter_map(|(&joint, bone)| {
                let x = self.positions[joint].x - self.midline();
                let wrong = match bone.side? {
                    Side::L => x < -self.tolerance,
                    Side::R => x > self.tolerance,
                };
                wrong.then(|| Finding {
                    rule: Rule::Side,
                    message: format!(
                        "{} sits on the character's {}, its side is the other one",
                        self.name(joint),
                        if x < 0.0 { "right" } else { "left" }
                    ),
                })
            })
            .collect()
    }

    /// The bone of each system that hangs from outside it.
    fn system_roots(&self) -> BTreeMap<System, usize> {
        let mut roots: BTreeMap<System, (usize, usize)> = BTreeMap::new();
        let bones: Vec<&BoneName> = self.bones.values().collect();
        for (&joint, system) in self.bones.keys().zip(names::systems_of(&bones)) {
            let depth = self.depth(joint);
            let entry = roots.entry(system).or_insert((joint, depth));
            if depth < entry.1 {
                *entry = (joint, depth);
            }
        }
        roots
            .into_iter()
            .map(|(system, (joint, _))| (system, joint))
            .collect()
    }

    fn depth(&self, joint: usize) -> usize {
        let mut depth = 0;
        let mut current = self.skeleton.joint_parent(self.scene, joint);
        while let Some(parent) = current {
            depth += 1;
            current = self.skeleton.joint_parent(self.scene, parent);
        }
        depth
    }

    /// Numbers count from 1 without gaps and only beside siblings, systems top down, then front to back.
    fn order(&self) -> Vec<Finding> {
        let joints: Vec<usize> = self.bones.keys().copied().collect();
        let bones: Vec<BoneName> = self.bones.values().cloned().collect();
        let mut findings: Vec<Finding> = names::gaps(&bones)
            .into_iter()
            .map(|(index, word, missing)| Finding {
                rule: Rule::Order,
                message: format!(
                    "{} counts {word}s with no {word}{missing}",
                    self.name(joints[index])
                ),
            })
            .collect();
        for (&joint, written) in joints.iter().zip(names::canonical(&bones)) {
            let name = self.name(joint);
            if name != written {
                findings.push(Finding {
                    rule: Rule::Order,
                    message: format!(
                        "{name} is written {written}, numbered only beside siblings of its name"
                    ),
                });
            }
        }
        let mut groups: BTreeMap<(Kind, Option<Side>), Vec<Instance>> = BTreeMap::new();
        for (system, joint) in self.system_roots() {
            groups
                .entry((system.kind.clone(), system.side))
                .or_default()
                .push((system.number, joint));
        }
        for ((kind, side), mut instances) in groups {
            instances.sort();
            let label = |number: u32| {
                System {
                    kind: kind.clone(),
                    number,
                    side,
                }
                .to_string()
            };
            for pair in instances.windows(2) {
                let (above, below) = (self.positions[pair[0].1], self.positions[pair[1].1]);
                let level = (above.y - below.y).abs() <= self.tolerance;
                let ordered = if level {
                    above.z >= below.z - self.tolerance
                } else {
                    above.y > below.y
                };
                if !ordered {
                    findings.push(Finding {
                        rule: Rule::Order,
                        message: format!(
                            "{} sits {} {}, so their numbers are swapped",
                            label(pair[0].0),
                            if level { "behind" } else { "below" },
                            label(pair[1].0)
                        ),
                    });
                }
            }
        }
        findings
    }

    fn find(&self, wanted: &BoneName) -> Option<usize> {
        self.bones
            .iter()
            .find(|(_, bone)| *bone == wanted)
            .map(|(&joint, _)| joint)
    }

    /// The pelvis points up its spine and sits between the hip sockets and the first segment.
    fn pelvis(&self) -> Vec<Finding> {
        let hips = self
            .bones
            .iter()
            .filter(|(_, bone)| bone.is(&Kind::Leg, &[Word::Upper]))
            .map(|(&joint, _)| self.positions[joint].y)
            .reduce(f32::min);
        let mut findings = Vec::new();
        let pelvises = self
            .bones
            .values()
            .filter(|bone| bone.is(&Kind::Spine, &[Word::Pelvis]));
        if !self.named && pelvises.count() == 0 {
            findings.push(Finding {
                rule: Rule::Pelvis,
                message: "no bone is named Spine_Pelvis yet, so the pelvis can't be judged".into(),
            });
        }
        for (&joint, bone) in &self.bones {
            if !bone.is(&Kind::Spine, &[Word::Pelvis]) {
                continue;
            }
            let name = self.name(joint);
            let pivot = self.positions[joint];
            let first = self.find(&BoneName {
                parts: vec![(Word::Joint, 1)],
                ..bone.clone()
            });
            let spine = first
                .map(|first| (self.positions[first] - pivot).normalize_or(Vec3::Y))
                .unwrap_or(Vec3::Y);
            let up = self.ups[joint];
            if up.dot(spine) <= 0.0 {
                findings.push(Finding {
                    rule: Rule::Pelvis,
                    message: format!("{name} points down to the legs, an inverted pelvis"),
                });
            } else if degrees(up, spine) > AXIS_TOLERANCE {
                findings.push(Finding {
                    rule: Rule::Pelvis,
                    message: format!("{name}'s +Y is {:.0}° off the spine", degrees(up, spine)),
                });
            }
            if let Some(hips) = hips
                && pivot.y < hips - self.tolerance
            {
                findings.push(Finding {
                    rule: Rule::Pelvis,
                    message: format!("{name} sits below the hip sockets"),
                });
            }
            if let Some(first) = first
                && pivot.y > self.positions[first].y + self.tolerance
            {
                findings.push(Finding {
                    rule: Rule::Pelvis,
                    message: format!("{name} sits above {}", self.name(first)),
                });
            }
        }
        findings
    }

    /// Each bone's +Y points to its only child, or carries on from its parent when it has none.
    fn axes(&self) -> Vec<Finding> {
        let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
        for &joint in &self.skeleton.joints {
            if self.project.keeps(self.name(joint)) {
                continue;
            }
            if let Some(parent) = self.skeleton.joint_parent(self.scene, joint) {
                children.entry(parent).or_default().push(joint);
            }
        }
        let mut findings = Vec::new();
        for &joint in &self.skeleton.joints {
            let pelvis = self
                .bones
                .get(&joint)
                .is_some_and(|bone| bone.is(&Kind::Spine, &[Word::Pelvis]));
            if pelvis || self.project.keeps(self.name(joint)) {
                continue;
            }
            let Some(&[child]) = children.get(&joint).map(Vec::as_slice) else {
                continue;
            };
            let direction = self.positions[child] - self.positions[joint];
            if direction.length() < 1e-6 {
                continue;
            }
            let angle = degrees(self.ups[joint], direction);
            if angle > AXIS_TOLERANCE {
                findings.push(Finding {
                    rule: Rule::Axis,
                    message: format!(
                        "{}'s +Y is {angle:.0}° off its child {}",
                        self.name(joint),
                        self.name(child)
                    ),
                });
            }
        }
        findings
    }

    /// The soles sit on the floor at y 0, centered on the origin.
    fn origin(&self) -> Vec<Finding> {
        let Some(stance) = self.stance else {
            return Vec::new();
        };
        let mut findings = Vec::new();
        let distance = Vec3::new(stance.center.x, 0.0, stance.center.z).length();
        if distance > self.tolerance * STANCE_TOLERANCE {
            findings.push(Finding {
                rule: Rule::Origin,
                message: format!(
                    "the character stands {distance:.2} m off the origin, its soles centered at x {:.3}, z {:.3}",
                    stance.center.x, stance.center.z
                ),
            });
        }
        if stance.floor.abs() > self.tolerance {
            findings.push(Finding {
                rule: Rule::Origin,
                message: format!(
                    "the character's lowest point is {:.2} m {} the floor",
                    stance.floor.abs(),
                    if stance.floor > 0.0 { "above" } else { "below" }
                ),
            });
        }
        findings
    }

    fn scales(&self) -> Vec<Finding> {
        self.skeleton
            .joints
            .iter()
            .filter(|&&joint| {
                !self.scene.defaults[joint]
                    .scale
                    .abs_diff_eq(Vec3::ONE, SCALE_TOLERANCE)
            })
            .map(|&joint| {
                let scale = self.scene.defaults[joint].scale;
                Finding {
                    rule: Rule::Scale,
                    message: format!(
                        "{} has a scale of ({:.3}, {:.3}, {:.3}), the spec wants 1",
                        self.name(joint),
                        scale.x,
                        scale.y,
                        scale.z
                    ),
                }
            })
            .collect()
    }
}

/// Where the rest pose meets the ground, skinned meshes posed by their joints, or nothing without a mesh.
pub fn stance(glb: &Glb, scene: &Scene) -> Result<Option<Stance>> {
    let world = scene.world_matrices(&scene.defaults);
    let mut points = Vec::new();
    for (node, value) in glb.array("nodes").iter().enumerate() {
        let Some(mesh) = as_usize(value.get("mesh")).and_then(|mesh| glb.array("meshes").get(mesh))
        else {
            continue;
        };
        let skin = as_usize(value.get("skin")).and_then(|skin| glb.array("skins").get(skin));
        let skinning = skin
            .map(|skin| skin_matrices(glb, skin, &world))
            .transpose()?;
        let primitives = mesh.get("primitives").and_then(Value::as_array);
        for primitive in primitives.into_iter().flatten() {
            let attribute =
                |name: &str| as_usize(primitive.pointer(&format!("/attributes/{name}")));
            let Some(positions) = attribute("POSITION") else {
                continue;
            };
            let positions = glb.read_accessor(positions)?.values;
            match (&skinning, attribute("JOINTS_0"), attribute("WEIGHTS_0")) {
                (Some(matrices), Some(joints), Some(weights)) => {
                    let joints = glb.read_accessor(joints)?.values;
                    let weights = glb.read_accessor(weights)?.values;
                    points.extend(
                        positions
                            .chunks_exact(3)
                            .zip(joints.chunks_exact(4).zip(weights.chunks_exact(4)))
                            .filter_map(|(point, (joints, weights))| {
                                skinned(Vec3::from_slice(point), joints, weights, matrices)
                            }),
                    );
                }
                _ => points.extend(
                    positions
                        .chunks_exact(3)
                        .map(|point| world[node].transform_point3(Vec3::from_slice(point))),
                ),
            }
        }
    }
    let (low, high) = points
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), point| {
            (low.min(point.y), high.max(point.y))
        });
    let soles: Vec<Vec3> = points
        .into_iter()
        .filter(|point| point.y <= low + (high - low) * SOLE_HEIGHT)
        .collect();
    if soles.is_empty() {
        return Ok(None);
    }
    Ok(Some(Stance {
        floor: low,
        center: soles.iter().sum::<Vec3>() / soles.len() as f32,
    }))
}

/// Each joint's world matrix times its inverse bind matrix.
fn skin_matrices(glb: &Glb, skin: &Value, world: &[Mat4]) -> Result<Vec<Mat4>> {
    let joints: Vec<usize> = skin
        .get("joints")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|joint| as_usize(Some(joint)))
        .collect();
    let inverse_binds = match as_usize(skin.get("inverseBindMatrices")) {
        Some(accessor) => glb
            .read_accessor(accessor)?
            .values
            .chunks_exact(16)
            .map(Mat4::from_cols_slice)
            .collect(),
        None => vec![Mat4::IDENTITY; joints.len()],
    };
    Ok(joints
        .iter()
        .zip(inverse_binds)
        .map(|(&joint, inverse_bind)| {
            world.get(joint).copied().unwrap_or(Mat4::IDENTITY) * inverse_bind
        })
        .collect())
}

fn skinned(point: Vec3, joints: &[f32], weights: &[f32], matrices: &[Mat4]) -> Option<Vec3> {
    let mut sum = Vec3::ZERO;
    let mut total = 0.0;
    for (&joint, &weight) in joints.iter().zip(weights) {
        let matrix = matrices.get(joint as usize)?;
        sum += matrix.transform_point3(point) * weight;
        total += weight;
    }
    (total > 1e-6).then(|| sum / total)
}

fn degrees(a: Vec3, b: Vec3) -> f32 {
    a.angle_between(b).to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// `(name, parent, translation, rotation)`, the parent indexing this same list.
    type Node<'a> = (&'a str, Option<usize>, [f32; 3], [f32; 4]);

    /// A scene whose joints all belong to one skin under an `Armature` node.
    fn rig(nodes: &[Node]) -> (Scene, Skeleton) {
        let mut json_nodes: Vec<Value> = vec![json!({"name": "Armature", "children": []})];
        for (name, _, translation, rotation) in nodes {
            json_nodes
                .push(json!({"name": name, "translation": translation, "rotation": rotation}));
        }
        for (index, (_, parent, _, _)) in nodes.iter().enumerate() {
            let parent = parent.map(|parent| parent + 1).unwrap_or(0);
            let children = json_nodes[parent]
                .as_object_mut()
                .unwrap()
                .entry("children")
                .or_insert(json!([]));
            children.as_array_mut().unwrap().push(json!(index + 1));
        }
        let joints: Vec<usize> = (1..=nodes.len()).collect();
        let document = json!({"nodes": json_nodes, "skins": [{"joints": joints}]});
        let glb = crate::glb::Glb {
            json: document.clone(),
            bin: Vec::new(),
        };
        let scene = Scene::new(&document).unwrap();
        let skeleton = Skeleton::new(&glb, &scene);
        (scene, skeleton)
    }

    const UP: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    /// Turns +Y to point down.
    const DOWN: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

    fn stance(floor: f32, [x, z]: [f32; 2]) -> Stance {
        Stance {
            floor,
            center: Vec3::new(x, floor, z),
        }
    }

    fn rules_of(findings: &[Finding]) -> Vec<Rule> {
        findings.iter().map(|finding| finding.rule).collect()
    }

    #[test]
    fn a_conforming_spine_and_legs_pass() {
        let (scene, skeleton) = rig(&[
            ("Spine_Pelvis", None, [0.0, 1.0, 0.0], UP),
            ("Spine_Joint1", Some(0), [0.0, 0.1, 0.0], UP),
            ("Spine_Joint2", Some(1), [0.0, 0.2, 0.0], UP),
            ("Leg_Upper_L", Some(0), [0.1, -0.05, 0.0], DOWN),
            ("Leg_Lower_L", Some(3), [0.0, 0.4, 0.0], UP),
            ("Leg_Upper_R", Some(0), [-0.1, -0.05, 0.0], DOWN),
            ("Leg_Lower_R", Some(5), [0.0, 0.4, 0.0], UP),
        ]);
        let findings = check(&scene, &skeleton, &Project::default(), None);
        assert_eq!(findings, Vec::new());
    }

    #[test]
    fn a_rig_away_from_the_origin_keeps_its_sides_but_is_reported() {
        let (scene, skeleton) = rig(&[
            ("Spine_Pelvis", None, [-0.4, 1.0, 0.0], UP),
            ("Leg_Upper_L", Some(0), [0.1, -0.05, 0.0], DOWN),
            ("Leg_Upper_R", Some(0), [-0.1, -0.05, 0.0], DOWN),
        ]);
        let findings = check(
            &scene,
            &skeleton,
            &Project::default(),
            Some(stance(0.0, [-0.4, 0.0])),
        );
        assert_eq!(rules_of(&findings), vec![Rule::Origin]);
        assert!(findings[0].message.contains("0.40 m off the origin"));
    }

    #[test]
    fn reports_feet_off_the_floor() {
        let (scene, skeleton) = rig(&[("Spine_Pelvis", None, [0.0, 1.0, 0.0], UP)]);
        let findings = check(
            &scene,
            &skeleton,
            &Project::default(),
            Some(stance(0.05, [0.0, 0.0])),
        );
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("0.05 m above the floor"));
    }

    #[test]
    fn reports_names_sides_and_an_inverted_pelvis() {
        let (scene, skeleton) = rig(&[
            ("Spine_Pelvis", None, [0.0, 1.0, 0.0], DOWN),
            ("Spine_Joint", Some(0), [0.0, -0.1, 0.0], DOWN),
            ("Leg_Upper_L", Some(0), [-0.1, 0.05, 0.0], UP),
            ("Hitbox", None, [0.0, 0.0, 0.0], UP),
            ("headfront", Some(1), [0.0, 0.0, 0.1], UP),
        ]);
        let findings = check(&scene, &skeleton, &Project::default(), None);
        let rules = rules_of(&findings);
        assert!(rules.contains(&Rule::Name));
        assert!(rules.contains(&Rule::Side));
        assert!(
            findings
                .iter()
                .any(|finding| finding.message.contains("inverted pelvis"))
        );
        let project = Project::parse("keep = [\"hitbox*\", \"headfront\"]").unwrap();
        let kept = check(&scene, &skeleton, &project, None);
        assert!(!rules_of(&kept).contains(&Rule::Name));
    }

    #[test]
    fn reports_swapped_missing_and_misnumbered_instances() {
        let (scene, skeleton) = rig(&[
            ("Spine_Pelvis", None, [0.0, 1.0, 0.0], UP),
            ("Arm2_Upper_L", Some(0), [0.2, 0.5, 0.0], UP),
            ("Arm1_Upper_L", Some(0), [0.2, 0.2, 0.0], UP),
            ("Arm4_Upper_R", Some(0), [-0.2, 0.5, 0.0], UP),
            ("Leg1_Upper_L", Some(0), [0.1, -0.05, 0.0], DOWN),
        ]);
        let messages: Vec<String> = check(&scene, &skeleton, &Project::default(), None)
            .into_iter()
            .filter(|finding| finding.rule == Rule::Order)
            .map(|finding| finding.message)
            .collect();
        assert!(
            messages.contains(&"Arm1_L sits below Arm2_L, so their numbers are swapped".into())
        );
        assert!(messages.contains(&"Arm4_Upper_R counts Arms with no Arm3".into()));
        assert!(
            messages.contains(
                &"Leg1_Upper_L is written Leg_Upper_L, numbered only beside siblings of its name"
                    .into()
            )
        );
        assert_eq!(messages.len(), 3);
    }

    #[test]
    fn reports_a_missing_required_bone() {
        let (scene, skeleton) = rig(&[("Spine_Pelvis", None, [0.0, 1.0, 0.0], UP)]);
        let project = Project::parse("require = [\"Hitbox\"]").unwrap();
        let findings = check(&scene, &skeleton, &project, None);
        assert_eq!(rules_of(&findings), vec![Rule::Required]);
        let (scene, skeleton) = rig(&[
            ("Spine_Pelvis", None, [0.0, 1.0, 0.0], UP),
            ("Hitbox", None, [0.0, 0.0, 0.0], UP),
        ]);
        assert_eq!(check(&scene, &skeleton, &project, None), Vec::new());
    }

    #[test]
    fn kept_bones_leave_the_tolerances_alone() {
        let nodes = [
            ("Spine_Pelvis", None, [0.0, 1.0, 0.0], UP),
            ("Spine_Joint", Some(0), [0.0, 1.0, 0.0], UP),
        ];
        let (scene, skeleton) = rig(&nodes);
        let lone = check(
            &scene,
            &skeleton,
            &Project::default(),
            Some(stance(0.0, [0.05, 0.0])),
        );
        let (scene, skeleton) = rig(&[nodes[0], nodes[1], ("Hitbox", None, [0.0, -1.0, 0.0], UP)]);
        let project = Project::parse("require = [\"Hitbox\"]").unwrap();
        let kept = check(&scene, &skeleton, &project, Some(stance(0.0, [0.05, 0.0])));
        assert_eq!(rules_of(&lone), vec![Rule::Origin]);
        assert_eq!(rules_of(&kept), vec![Rule::Origin]);
    }

    #[test]
    fn reports_a_missing_or_misnamed_armature() {
        let (mut scene, skeleton) = rig(&[("Spine_Pelvis", None, [0.0, 1.0, 0.0], UP)]);
        assert_eq!(
            check(&scene, &skeleton, &Project::default(), None),
            Vec::new()
        );
        scene.names[0] = "RootNode".into();
        let findings = check(&scene, &skeleton, &Project::default(), None);
        assert_eq!(rules_of(&findings), vec![Rule::Armature]);
    }
}
