//! The `.rigorous.toml` project file, found in the folder of the file being worked on or above it.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = ".rigorous.toml";
pub const SPEC: &str = "rigorous/1";

#[derive(Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Project {
    pub spec: String,
    /// Name of the scene node the skeleton hangs under.
    pub armature: String,
    /// Patterns of bones that keep their names, where `*` matches any run of characters, ignoring case.
    pub keep: Vec<String>,
    /// Bones every rig carries, which `fix` adds at the armature's origin when one is missing.
    pub require: Vec<String>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            spec: SPEC.to_owned(),
            armature: "Armature".to_owned(),
            keep: Vec::new(),
            require: Vec::new(),
        }
    }
}

impl Project {
    pub fn parse(text: &str) -> Result<Self> {
        let project: Self = toml::from_str(text)?;
        if project.spec != SPEC {
            bail!("spec {} is not supported, only {SPEC} is", project.spec);
        }
        Ok(project)
    }

    /// The project file governing `file`, or the defaults when there is none.
    pub fn for_file(file: &Path) -> Result<(Self, Option<PathBuf>)> {
        let Some(path) = find(file) else {
            return Ok((Self::default(), None));
        };
        let text =
            fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let project = Self::parse(&text).with_context(|| format!("in {}", path.display()))?;
        Ok((project, Some(path)))
    }

    /// Whether a bone keeps its name, as every required bone does.
    pub fn keeps(&self, bone: &str) -> bool {
        self.requires(bone) || self.keep.iter().any(|pattern| glob(pattern, bone))
    }

    pub fn requires(&self, bone: &str) -> bool {
        self.require
            .iter()
            .any(|name| name.eq_ignore_ascii_case(bone))
    }
}

fn find(file: &Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(file).ok()?;
    absolute
        .ancestors()
        .skip(1)
        .map(|directory| directory.join(FILE_NAME))
        .find(|path| path.is_file())
}

fn glob(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut p, mut t) = (0, 0);
    let mut backtrack = None;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == '*' {
            backtrack = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if let Some((star, matched)) = backtrack {
            p = star + 1;
            t = matched + 1;
            backtrack = Some((star, matched + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&character| character == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_with_defaults_for_missing_keys() {
        let project = Project::parse("keep = [\"hitbox*\"]").unwrap();
        assert_eq!(project.armature, "Armature");
        assert_eq!(project.keep, vec!["hitbox*"]);
    }

    #[test]
    fn rejects_unknown_keys_and_specs() {
        assert!(Project::parse("armatur = \"Rig\"").is_err());
        assert!(Project::parse("spec = \"rigorous/2\"").is_err());
    }

    #[test]
    fn keep_patterns_ignore_case() {
        let project = Project::parse("keep = [\"hitbox*\", \"*_socket\"]").unwrap();
        assert!(project.keeps("Hitbox"));
        assert!(project.keeps("hitbox_fist_l"));
        assert!(project.keeps("weapon_socket"));
        assert!(!project.keeps("Hips"));
    }

    #[test]
    fn required_bones_keep_their_names() {
        let project = Project::parse("require = [\"Hitbox\"]").unwrap();
        assert!(project.requires("hitbox"));
        assert!(project.keeps("Hitbox"));
        assert!(!project.keeps("Hitbox_Fist"));
    }

    #[test]
    fn finds_the_nearest_project_file_above() {
        let root = std::env::temp_dir().join(format!("rigorous-project-{}", std::process::id()));
        let nested = root.join("characters/ulrich");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join(FILE_NAME), "armature = \"Rig\"\n").unwrap();
        let (project, path) = Project::for_file(&nested.join("ulrich.glb")).unwrap();
        assert_eq!(project.armature, "Rig");
        assert_eq!(path, Some(root.join(FILE_NAME)));
        fs::remove_dir_all(root).unwrap();
    }
}
