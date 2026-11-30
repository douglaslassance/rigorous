//! Rigs from known generators, read from their bone names without a model.

use crate::systems::{Side, System};

pub struct Reading {
    pub convention: &'static str,
    pub systems: Vec<System>,
    /// Bones the generator adds that play no part, safe to drop even when they carry a little weight.
    pub helpers: Vec<String>,
}

/// The convention every bone in `bones` belongs to, if any.
pub fn recognize(bones: &[String]) -> Option<Reading> {
    meshyrig(bones)
}

/// Meshy's default skeleton without fingers.
fn meshyrig(bones: &[String]) -> Option<Reading> {
    const SPINE: [&str; 6] = ["Hips", "Spine02", "Spine01", "Spine", "neck", "Head"];
    const HELPERS: [&str; 2] = ["head_end", "headfront"];
    const LIMB: [&str; 8] = [
        "Shoulder", "Arm", "ForeArm", "Hand", "UpLeg", "Leg", "Foot", "ToeBase",
    ];
    let sides = [(Side::L, "Left"), (Side::R, "Right")];
    let required: Vec<String> = SPINE
        .iter()
        .map(|name| name.to_string())
        .chain(
            sides
                .iter()
                .flat_map(|(_, word)| LIMB.map(|part| format!("{word}{part}"))),
        )
        .collect();
    let has = |name: &str| bones.iter().any(|bone| bone == name);
    let known = |bone: &String| required.contains(bone) || HELPERS.contains(&bone.as_str());
    if !required.iter().all(|name| has(name)) || !bones.iter().all(known) {
        return None;
    }
    let mut systems = vec![
        System::Spine {
            pelvis: Some("Hips".into()),
            vertebrae: vec!["Spine02".into(), "Spine01".into(), "Spine".into()],
        },
        System::Head {
            parent: Some("Spine".into()),
            neck: Some("neck".into()),
            head: "Head".into(),
        },
    ];
    for (side, word) in sides {
        let bone = |part: &str| format!("{word}{part}");
        systems.push(System::Arm {
            side,
            parent: Some("Spine".into()),
            shoulder: Some(bone("Shoulder")),
            upper_arm: bone("Arm"),
            forearm: bone("ForeArm"),
            hand: bone("Hand"),
        });
        systems.push(System::Leg {
            side,
            parent: Some("Hips".into()),
            upper_leg: bone("UpLeg"),
            lower_leg: bone("Leg"),
            foot: bone("Foot"),
            toe: Some(bone("ToeBase")),
        });
    }
    Some(Reading {
        convention: "meshyrig",
        systems,
        helpers: HELPERS
            .iter()
            .filter(|name| has(name))
            .map(|name| name.to_string())
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meshy() -> Vec<String> {
        let mut bones: Vec<String> = [
            "Hips",
            "Spine02",
            "Spine01",
            "Spine",
            "neck",
            "Head",
            "head_end",
            "headfront",
        ]
        .map(String::from)
        .to_vec();
        for side in ["Left", "Right"] {
            for part in [
                "Shoulder", "Arm", "ForeArm", "Hand", "UpLeg", "Leg", "Foot", "ToeBase",
            ] {
                bones.push(format!("{side}{part}"));
            }
        }
        bones
    }

    #[test]
    fn reads_meshys_default_skeleton() {
        let reading = recognize(&meshy()).unwrap();
        assert_eq!(reading.convention, "meshyrig");
        assert_eq!(reading.systems.len(), 6);
        assert_eq!(reading.helpers, vec!["head_end", "headfront"]);
    }

    #[test]
    fn leaves_rigs_with_unknown_bones_to_classification() {
        let mut bones = meshy();
        bones.push("LeftHandThumb1".into());
        assert!(recognize(&bones).is_none());
        assert!(recognize(&bones[..5]).is_none());
    }
}
