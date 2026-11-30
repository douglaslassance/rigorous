//! The CLI commands.

use crate::animation::{self, Clip};
use crate::cache;
use crate::check::{self, Category};
use crate::classify;
use crate::conventions;
use crate::edit;
use crate::glb::{Cleanup, Glb};
use crate::names;
use crate::pose;
use crate::project::{self, Project};
use crate::retarget::{self, Mapping, Rig};
use crate::scene::{Scene, Transform};
use crate::skeleton::{self, Skeleton};
use crate::systems::{self, System};
use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Report progress on stdout without failing when the reader has gone away, so the file still gets written.
macro_rules! say {
    ($($argument:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($argument)*);
    }};
}

/// What happens to the animations the destination already has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Mode {
    /// Remove them, so the result only has the source's animations
    #[default]
    Replace,
    /// Keep them, and skip source animations whose name is taken
    Add,
    /// Keep them, and overwrite the ones a source animation shares a name with
    Update,
}

pub struct RetargetOptions<'a> {
    pub poses: &'a [String],
    pub facings: &'a [String],
    pub mode: Mode,
    pub output: Option<&'a Path>,
    pub model: &'a str,
}

pub fn retarget(
    source_path: &Path,
    destination_path: &Path,
    options: &RetargetOptions,
) -> Result<()> {
    let poses = per_file(options.poses);
    let (source_pose, destination_pose) = (
        poses.map(|(source, _)| source),
        poses.map(|(_, destination)| destination),
    );
    let (source_facing, destination_facing) = per_file(options.facings).unwrap_or(("+z", "+z"));
    let (source_facing, destination_facing) = (
        retarget::parse_facing(source_facing)?,
        retarget::parse_facing(destination_facing)?,
    );
    let facing = retarget::facing_rotation(source_facing, destination_facing);

    let source = Glb::read(source_path)?;
    let mut destination = Glb::read(destination_path)?;
    let source_scene = Scene::new(&source.json)?;
    let destination_scene = Scene::new(&destination.json)?;
    let source_skeleton = skeleton_of(&source, &source_scene, source_path)?;
    let destination_skeleton = skeleton_of(&destination, &destination_scene, destination_path)?;

    let source_systems = systems_for(&source_scene, &source_skeleton, options.model, source_path)?;
    let destination_systems = systems_for(
        &destination_scene,
        &destination_skeleton,
        options.model,
        destination_path,
    )?;

    let source_clips = animation::read_clips(&source)?;
    let destination_clips = animation::read_clips(&destination)?;
    let source_reference = reference_pose(
        &Posing {
            glb: &source,
            scene: &source_scene,
            skeleton: &source_skeleton,
            systems: &source_systems,
            clips: &source_clips,
            facing: source_facing,
        },
        source_pose,
        source_path,
    )?;
    let destination_reference = reference_pose(
        &Posing {
            glb: &destination,
            scene: &destination_scene,
            skeleton: &destination_skeleton,
            systems: &destination_systems,
            clips: &destination_clips,
            facing: destination_facing,
        },
        destination_pose,
        destination_path,
    )?;

    let source_rig = Rig::new(&source_scene, &source_reference);
    let destination_rig = Rig::new(&destination_scene, &destination_reference);
    let source_side = Side {
        scene: &source_scene,
        skeleton: &source_skeleton,
        systems: &source_systems,
        rig: &source_rig,
    };
    let destination_side = Side {
        scene: &destination_scene,
        skeleton: &destination_skeleton,
        systems: &destination_systems,
        rig: &destination_rig,
    };
    let (mut mapping, scale) = build_mapping(&source_side, &destination_side)?;
    let (project, _) = Project::for_file(destination_path)?;
    let mut followers = Vec::new();
    for &joint in &destination_skeleton.joints {
        let name = &destination_scene.names[joint];
        if project.keeps(name)
            && let Some(source_node) = source_skeleton.find(&source_scene, name)
        {
            mapping.followers.push((source_node, joint));
            followers.push(name.as_str());
        }
    }
    let by_name = match followers.as_slice() {
        [] => String::new(),
        names => format!(" and {} by name", names.join(", ")),
    };
    say!(
        "Mapped {} bones{by_name}, scale {scale:.3}",
        mapping.rotations.len()
    );

    let mut changed = false;
    let existing = animation::clip_names(&destination);
    let mut removals: Vec<String> = match options.mode {
        Mode::Replace => existing
            .iter()
            .filter(|name| Some(name.as_str()) != destination_pose)
            .cloned()
            .collect(),
        Mode::Add | Mode::Update => Vec::new(),
    };
    let mut additions = Vec::new();
    for clip in &source_clips {
        if Some(clip.name.as_str()) == source_pose {
            continue;
        }
        if Some(clip.name.as_str()) == destination_pose {
            say!(
                "Skipped '{}' (it is the destination reference pose)",
                clip.name
            );
            continue;
        }
        let channels =
            retarget::retarget(clip, &source_rig, &destination_rig, &mapping, facing, scale);
        if channels.is_empty() {
            say!(
                "Skipped '{}' (no channel maps onto the destination)",
                clip.name
            );
            continue;
        }
        let replaced = match options.mode {
            Mode::Replace => false,
            Mode::Add | Mode::Update => {
                let exists = existing.contains(&clip.name);
                if exists && options.mode == Mode::Add {
                    say!(
                        "Skipped '{}' (already exists, use --mode update to overwrite it)",
                        clip.name
                    );
                    continue;
                }
                if exists {
                    removals.push(clip.name.clone());
                }
                exists
            }
        };
        additions.push((&clip.name, channels, replaced));
    }
    if options.mode == Mode::Replace {
        for name in &removals {
            say!("Removed '{name}'");
        }
    }
    changed |= remove(&mut destination, &removals)?;
    for (name, channels, replaced) in &additions {
        animation::add_clip(&mut destination, name, channels)?;
        say!("{} '{name}'", if *replaced { "Replaced" } else { "Added" });
        changed = true;
    }
    finish(&mut destination, destination_path, options.output, changed)
}

pub fn classify(path: &Path, force: bool, model: &str) -> Result<()> {
    let glb = Glb::read(path)?;
    let scene = Scene::new(&glb.json)?;
    let skeleton = skeleton_of(&glb, &scene, path)?;
    let bones = skeleton.bones_with_parents(&scene);
    let directory = cache::directory().context("no cache directory on this system")?;
    if !force && let Some(systems) = cache::load_from(&directory, &bones) {
        say!(
            "{} (cached, pass --force to classify again)",
            systems::summary(&systems)
        );
        say!("{}", cache::path_in(&directory, &bones).display());
        return Ok(());
    }
    classify_and_cache(&bones, model, path)?;
    say!("{}", cache::path_in(&directory, &bones).display());
    Ok(())
}

/// Report every way the files break the spec, narrowed to `categories` when any are given.
pub fn check(paths: &[std::path::PathBuf], categories: &[Category]) -> Result<bool> {
    let mut passed = true;
    for path in paths {
        let glb = Glb::read(path)?;
        let scene = Scene::new(&glb.json)?;
        skeleton_of(&glb, &scene, path)?;
        let (project, _) = Project::for_file(path)?;
        passed &= report(&glb, path, &project, categories, false)?;
    }
    Ok(passed)
}

/// Print what the file still breaks, true when nothing.
fn report(
    glb: &Glb,
    path: &Path,
    project: &Project,
    categories: &[Category],
    fixed: bool,
) -> Result<bool> {
    let scene = Scene::new(&glb.json)?;
    let skeleton = Skeleton::new(glb, &scene);
    let stance = check::stance(glb, &scene)?;
    let findings: Vec<_> = check::check(&scene, &skeleton, project, stance)
        .into_iter()
        .filter(|finding| categories.is_empty() || categories.contains(&finding.rule.category()))
        .collect();
    if findings.is_empty() {
        say!("{} follows {}", path.display(), project::SPEC);
        return Ok(true);
    }
    let count = findings.len();
    say!(
        "{}{}: {count} problem{}",
        path.display(),
        if fixed { " still has" } else { "" },
        if count == 1 { "" } else { "s" }
    );
    for finding in &findings {
        say!("  {:<10} {}", finding.rule.label(), finding.message);
    }
    if fixed
        && findings
            .iter()
            .any(|finding| finding.rule.category() == Category::Orientation)
    {
        say!("fix cannot repair orientation yet");
    }
    Ok(false)
}

pub struct FixOptions<'a> {
    pub categories: &'a [Category],
    pub output: Option<&'a Path>,
    pub model: &'a str,
}

/// Repair what the file breaks in the spec, narrowed to `categories` when any are given.
pub fn fix(path: &Path, options: &FixOptions) -> Result<bool> {
    let wants = |category| options.categories.is_empty() || options.categories.contains(&category);
    let mut glb = Glb::read(path)?;
    let scene = Scene::new(&glb.json)?;
    let skeleton = skeleton_of(&glb, &scene, path)?;
    let (project, _) = Project::for_file(path)?;
    let unnamed: Vec<usize> = skeleton
        .joints
        .iter()
        .copied()
        .filter(|&joint| !project.keeps(&scene.names[joint]))
        .filter(|&joint| names::parse(&scene.names[joint]).is_err())
        .collect();
    let mut renames: BTreeMap<String, String> = BTreeMap::new();
    let mut helpers = Vec::new();
    let mut reading = None;
    if !unnamed.is_empty() {
        let (source, systems, known_helpers) =
            read_rig(&scene, &skeleton, &project, options.model, path)?;
        say!("Read {} as {source}", path.display());
        let spec = names::spec_names(&systems).map_err(anyhow::Error::msg)?;
        for &joint in &unnamed {
            let name = &scene.names[joint];
            match spec.get(name) {
                Some(new) => {
                    renames.insert(name.clone(), new.clone());
                }
                None => helpers.push(joint),
            }
        }
        reading = Some((systems, known_helpers));
    }
    rewrite(&scene, &skeleton, &project, &mut renames)?;
    let mut changed = false;
    if wants(Category::Naming) && !renames.is_empty() {
        let by_node: BTreeMap<usize, String> = skeleton
            .joints
            .iter()
            .filter_map(|&joint| Some((joint, renames.get(&scene.names[joint])?.clone())))
            .collect();
        edit::rename(&mut glb, &by_node);
        say!("Renamed {} bones", by_node.len());
        changed = true;
    }
    if wants(Category::Hierarchy) {
        let known_helpers = reading
            .as_ref()
            .map(|(_, helpers)| helpers.as_slice())
            .unwrap_or(&[]);
        let weights = edit::skin_weights(&glb)?;
        let dropping: BTreeSet<usize> = helpers.iter().copied().collect();
        let mut heirs = BTreeMap::new();
        for &helper in &helpers {
            let name = &scene.names[helper];
            let weighted = weights.get(&helper).is_some_and(|&weight| weight > 0.0);
            if weighted && !known_helpers.contains(name) {
                say!(
                    "Kept {name}, which carries skin weights but plays no part the rig was read with. List it under keep in {} or classify the rig again.",
                    project::FILE_NAME
                );
                continue;
            }
            let mut heir = skeleton.joint_parent(&scene, helper);
            while let Some(joint) = heir.filter(|joint| dropping.contains(joint)) {
                heir = skeleton.joint_parent(&scene, joint);
            }
            match heir {
                Some(heir) => {
                    heirs.insert(helper, heir);
                }
                None => say!("Kept {name}, which has no bone above it to take its weights"),
            }
        }
        if !heirs.is_empty() {
            if let Cleanup::Skipped(extension) = edit::drop_joints(&mut glb, &heirs)? {
                eprintln!(
                    "warning: the dropped bones' data stays in the file because it uses {extension}"
                );
            }
            let dropped: Vec<&str> = heirs
                .keys()
                .map(|&joint| scene.names[joint].as_str())
                .collect();
            say!("Dropped {}", dropped.join(", "));
            changed = true;
        }
        let scene = Scene::new(&glb.json)?;
        let skeleton = Skeleton::new(&glb, &scene);
        let tops: Vec<usize> = skeleton
            .joints
            .iter()
            .copied()
            .filter(|&joint| skeleton.joint_parent(&scene, joint).is_none())
            .collect();
        let under_armature = tops.iter().all(|&top| {
            scene.parents[top].is_some_and(|parent| {
                scene.parents[parent].is_none() && scene.names[parent] == project.armature
            })
        });
        if !under_armature {
            edit::armature(&mut glb, &tops, &project.armature)?;
            say!("Put the skeleton under one node named {}", project.armature);
            changed = true;
        }
        if add_required(&mut glb, &project)? {
            changed = true;
        }
    }
    let destination = options.output.unwrap_or(path);
    if changed || options.output.is_some() {
        glb.write(destination)?;
        say!("Wrote {}", destination.display());
    } else {
        say!("Nothing to fix");
    }
    if changed && let Some((systems, _)) = reading {
        let scene = Scene::new(&glb.json)?;
        let bones = Skeleton::new(&glb, &scene).bones_with_parents(&scene);
        let names: Vec<String> = bones.iter().map(|(name, _)| name.clone()).collect();
        let applied = if wants(Category::Naming) {
            renames
        } else {
            BTreeMap::new()
        };
        let renamed = systems::renamed(&systems, &applied, &names);
        if !renamed.is_empty()
            && let Err(error) = cache::store(&bones, &renamed)
        {
            eprintln!("warning: cannot cache the fixed rig's classification ({error:#})");
        }
    }
    report(&glb, destination, &project, options.categories, true)
}

/// Rename every spec bone to the way the spec writes it among its siblings, after `renames`.
fn rewrite(
    scene: &Scene,
    skeleton: &Skeleton,
    project: &Project,
    renames: &mut BTreeMap<String, String>,
) -> Result<()> {
    let mut current = Vec::new();
    let mut bones = Vec::new();
    for &joint in &skeleton.joints {
        let name = &scene.names[joint];
        let renamed = renames.get(name).unwrap_or(name);
        if project.keeps(name) {
            continue;
        }
        if let Ok(names::Spec::Bone(bone)) = names::parse(renamed) {
            current.push(name.clone());
            bones.push(bone);
        }
    }
    let written = names::canonical(&bones);
    let mut taken = BTreeSet::new();
    for (name, written) in current.into_iter().zip(written) {
        if !taken.insert(written.clone()) {
            bail!("two bones would both be named {written}");
        }
        if *renames.get(&name).unwrap_or(&name) != written {
            renames.insert(name, written);
        }
    }
    Ok(())
}

/// Add each bone the project requires and the rig lacks, saying whether any was missing.
fn add_required(glb: &mut Glb, project: &Project) -> Result<bool> {
    let scene = Scene::new(&glb.json)?;
    let skeleton = Skeleton::new(glb, &scene);
    let missing: Vec<&String> = project
        .require
        .iter()
        .filter(|name| {
            !skeleton
                .joints
                .iter()
                .any(|&joint| scene.names[joint].eq_ignore_ascii_case(name))
        })
        .collect();
    let armature = skeleton
        .joints
        .iter()
        .find(|&&joint| skeleton.joint_parent(&scene, joint).is_none())
        .and_then(|&top| scene.parents[top]);
    let (false, Some(armature)) = (missing.is_empty(), armature) else {
        return Ok(false);
    };
    let mut candidates = BTreeSet::new();
    for name in &missing {
        candidates.extend(edit::add_joint(glb, armature, name)?);
    }
    if let Cleanup::Skipped(extension) = glb.remove_unused_accessors(&candidates)? {
        eprintln!(
            "warning: the replaced bind matrices stay in the file because it uses {extension}"
        );
    }
    let names: Vec<&str> = missing.iter().map(|name| name.as_str()).collect();
    say!("Added {}", names.join(", "));
    Ok(true)
}

/// The rig's systems, the convention or classification they come from, and the generator's own helper bones.
fn read_rig(
    scene: &Scene,
    skeleton: &Skeleton,
    project: &Project,
    model: &str,
    path: &Path,
) -> Result<(String, Vec<System>, Vec<String>)> {
    let bones = skeleton.bones_with_parents(scene);
    let free: Vec<String> = bones
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| !project.keeps(name))
        .collect();
    let convention = conventions::recognize(&free);
    let helpers = convention
        .as_ref()
        .map(|reading| reading.helpers.clone())
        .unwrap_or_default();
    if let Some(systems) = cache::load(&bones) {
        return Ok(("its cached classification".into(), systems, helpers));
    }
    if let Some(reading) = convention {
        return Ok((reading.convention.into(), reading.systems, helpers));
    }
    let systems = classify_and_cache(&bones, model, path)?;
    Ok((format!("a classification by {model}"), systems, helpers))
}

pub fn info(path: &Path) -> Result<()> {
    let glb = Glb::read(path)?;
    let scene = Scene::new(&glb.json)?;
    let skeleton = Skeleton::new(&glb, &scene);
    say!("{} joints", skeleton.joints.len());
    say!(
        "{}",
        skeleton::format_hierarchy(&skeleton.bones_with_parents(&scene))
    );
    let bones = skeleton.bones_with_parents(&scene);
    match systems::from_spec_names(&bones) {
        Some(systems) => say!(
            "\nNamed by {} as {}",
            project::SPEC,
            systems::summary(&systems)
        ),
        None => match cache::load(&bones) {
            Some(systems) => say!("\nClassified as {}", systems::summary(&systems)),
            None => say!("\nNot classified"),
        },
    }
    let clips = animation::read_clips(&glb)?;
    say!("\n{} clips", clips.len());
    for clip in &clips {
        let times = clip.times();
        let duration = times
            .last()
            .zip(times.first())
            .map(|(last, first)| last - first)
            .unwrap_or(0.0);
        say!(
            "  {} ({duration:.2}s, {} keys, {} channels)",
            clip.name,
            times.len(),
            clip.channels.len()
        );
    }
    Ok(())
}

struct Side<'a> {
    scene: &'a Scene,
    skeleton: &'a Skeleton,
    systems: &'a [System],
    rig: &'a Rig<'a>,
}

impl Side<'_> {
    fn find(&self, name: &str) -> Option<usize> {
        self.skeleton.find(self.scene, name)
    }

    fn pelvis(&self) -> Option<usize> {
        self.systems.iter().find_map(|system| match system {
            System::Spine {
                pelvis: Some(pelvis),
                ..
            } => self.find(pelvis),
            _ => None,
        })
    }

    fn feet(&self) -> Vec<usize> {
        systems::roles(self.systems)
            .into_iter()
            .filter(|(role, _)| role.ends_with(".foot") || role.ends_with(".toe"))
            .flat_map(|(_, bones)| bones)
            .filter_map(|bone| self.find(&bone))
            .collect()
    }
}

fn build_mapping(source: &Side, destination: &Side) -> Result<(Mapping, f32)> {
    let mut mapping = Mapping::default();
    for (source_bone, destination_bone) in systems::pair(source.systems, destination.systems) {
        match (
            source.find(&source_bone),
            destination.find(&destination_bone),
        ) {
            (Some(source_node), Some(destination_node)) => {
                mapping.rotations.push((source_node, destination_node))
            }
            _ => eprintln!(
                "warning: cannot find the bones of pair {source_bone} -> {destination_bone}"
            ),
        }
    }
    let (Some(source_pelvis), Some(destination_pelvis)) = (source.pelvis(), destination.pelvis())
    else {
        bail!("both rigs need a classified pelvis to retarget");
    };
    mapping
        .translations
        .push((source_pelvis, destination_pelvis));
    let source_root = source.skeleton.root_above(source.scene, source_pelvis);
    let destination_root = destination
        .skeleton
        .root_above(destination.scene, destination_pelvis);
    if let (Some(source_root), Some(destination_root)) = (source_root, destination_root) {
        mapping.rotations.push((source_root, destination_root));
        mapping.translations.push((source_root, destination_root));
    }
    let source_height = source.rig.hip_height(source_pelvis, &source.feet());
    let destination_height = destination
        .rig
        .hip_height(destination_pelvis, &destination.feet());
    let scale = if source_height > 1e-6 && destination_height > 1e-6 {
        destination_height / source_height
    } else {
        1.0
    };
    Ok((mapping, scale))
}

/// One value for both files, or one per file.
fn per_file(values: &[String]) -> Option<(&str, &str)> {
    let first = values.first()?.as_str();
    Some((first, values.get(1).map(String::as_str).unwrap_or(first)))
}

fn skeleton_of(glb: &Glb, scene: &Scene, path: &Path) -> Result<Skeleton> {
    let skeleton = Skeleton::new(glb, scene);
    if skeleton.joints.is_empty() {
        bail!("{} has no skeleton", path.display());
    }
    Ok(skeleton)
}

/// What reading a file in a reference pose takes.
struct Posing<'a> {
    glb: &'a Glb,
    scene: &'a Scene,
    skeleton: &'a Skeleton,
    systems: &'a [System],
    clips: &'a [Clip],
    facing: glam::Vec3,
}

/// The bind pose without a label, the labelled clip's first frame, or a T-pose when the file has no such clip.
fn reference_pose(posing: &Posing, label: Option<&str>, path: &Path) -> Result<Vec<Transform>> {
    let bind = pose::bind_pose(posing.glb, posing.scene)?;
    let Some(label) = label else {
        return Ok(bind);
    };
    if let Some(clip) = posing.clips.iter().find(|clip| clip.name == label) {
        return Ok(clip.pose(&posing.scene.defaults, clip.start()));
    }
    say!(
        "{} has no '{label}' clip, so it is read in a generated T-pose",
        path.display()
    );
    Ok(pose::t_pose(
        posing.scene,
        &bind,
        posing.systems,
        |name| posing.skeleton.find(posing.scene, name),
        posing.facing,
    ))
}

/// The cached classification, or a fresh one that gets cached for next time.
fn systems_for(
    scene: &Scene,
    skeleton: &Skeleton,
    model: &str,
    path: &Path,
) -> Result<Vec<System>> {
    let bones = skeleton.bones_with_parents(scene);
    if let Some(systems) = systems::from_spec_names(&bones) {
        return Ok(systems);
    }
    match cache::load(&bones) {
        Some(systems) => Ok(systems),
        None => classify_and_cache(&bones, model, path),
    }
}

fn classify_and_cache(bones: &cache::Bones, model: &str, path: &Path) -> Result<Vec<System>> {
    eprintln!("Classifying the rig in {} with {model}...", path.display());
    let systems = classify::classify(bones, model)?;
    say!(
        "{} classified as {}",
        path.display(),
        systems::summary(&systems)
    );
    if let Err(error) = cache::store(bones, &systems) {
        eprintln!("warning: cannot cache the classification ({error:#})");
    }
    Ok(systems)
}

/// Remove clips and their data, warning when the data has to stay.
fn remove(glb: &mut Glb, names: &[String]) -> Result<bool> {
    if names.is_empty() {
        return Ok(false);
    }
    if let Cleanup::Skipped(extension) = animation::remove_clips(glb, names)? {
        eprintln!("warning: the removed clips' data stays in the file because it uses {extension}");
    }
    Ok(true)
}

fn finish(glb: &mut Glb, destination: &Path, output: Option<&Path>, changed: bool) -> Result<()> {
    if !changed && output.is_none() {
        say!("Nothing to write");
        return Ok(());
    }
    let path = output.unwrap_or(destination);
    glb.write(path)?;
    say!("Wrote {}", path.display());
    Ok(())
}
