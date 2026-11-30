//! Bone names under the skeleton spec, `{system}{index}_{part}.{side}`, read and written.

use crate::systems::Side;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Spine,
    Head,
    Arm,
    Leg,
    /// Any other system, a chain of segments such as a tail.
    Chain(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Segment {
    Upper,
    Lower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Pelvis,
    /// A spine or chain segment, counted from its root.
    Segment(u32),
    Head,
    Neck(u32),
    Jaw,
    /// An eye, numbered when its side can't tell it apart.
    Eye(Option<u32>),
    Shoulder,
    Limb(Segment),
    Hand,
    Foot,
    Ball,
    Thumb(u32),
    /// Digit then segment.
    Finger(u32, u32),
    Toe(u32, u32),
    Twist(Segment, u32),
}

/// One system instance, such as `arm1_l` or `head0`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct System {
    pub kind: Kind,
    pub index: u32,
    pub side: Option<Side>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoneName {
    pub kind: Kind,
    pub index: u32,
    /// The side at the end of the name, which is the eye's own on a midline head.
    pub side: Option<Side>,
    pub part: Part,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spec {
    Root,
    Bone(BoneName),
}

const RESERVED: &[&str] = &[
    "spine", "head", "arm", "leg", "root", "pelvis", "neck", "jaw", "eye", "shoulder", "upper",
    "lower", "hand", "foot", "ball", "thumb", "finger", "toe", "twist",
];

impl BoneName {
    pub fn system(&self) -> System {
        let side = match self.part {
            Part::Eye(None) => None,
            _ => self.side,
        };
        System {
            kind: self.kind.clone(),
            index: self.index,
            side,
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(match self {
            Kind::Spine => "spine",
            Kind::Head => "head",
            Kind::Arm => "arm",
            Kind::Leg => "leg",
            Kind::Chain(label) => label,
        })
    }
}

impl fmt::Display for Segment {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(match self {
            Segment::Upper => "upper",
            Segment::Lower => "lower",
        })
    }
}

impl fmt::Display for System {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}{}", self.kind, self.index)?;
        match self.side {
            Some(side) => write!(formatter, "_{}", suffix(side)),
            None => Ok(()),
        }
    }
}

impl fmt::Display for BoneName {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}{}", self.kind, self.index)?;
        match self.part {
            Part::Head => {}
            Part::Pelvis => formatter.write_str("_pelvis")?,
            Part::Segment(segment) => write!(formatter, "_{segment}")?,
            Part::Neck(segment) => write!(formatter, "_neck_{segment}")?,
            Part::Jaw => formatter.write_str("_jaw")?,
            Part::Eye(None) => formatter.write_str("_eye")?,
            Part::Eye(Some(ordinal)) => write!(formatter, "_eye{ordinal}")?,
            Part::Shoulder => formatter.write_str("_shoulder")?,
            Part::Limb(segment) => write!(formatter, "_{segment}")?,
            Part::Hand => formatter.write_str("_hand")?,
            Part::Foot => formatter.write_str("_foot")?,
            Part::Ball => formatter.write_str("_ball")?,
            Part::Thumb(segment) => write!(formatter, "_thumb_{segment}")?,
            Part::Finger(digit, segment) => write!(formatter, "_finger{digit}_{segment}")?,
            Part::Toe(digit, segment) => write!(formatter, "_toe{digit}_{segment}")?,
            Part::Twist(segment, ordinal) => write!(formatter, "_{segment}_twist{ordinal}")?,
        }
        match self.side {
            Some(side) => write!(formatter, "_{}", suffix(side)),
            None => Ok(()),
        }
    }
}

/// The spec name of every bone the systems classify, keyed by its current name.
pub fn spec_names(systems: &[crate::systems::System]) -> Result<BTreeMap<String, String>, String> {
    use crate::systems::System as Classified;
    let mut names = BTreeMap::new();
    let mut add = |bone: &str, kind: Kind, side: Option<Side>, part: Part| -> Result<(), String> {
        let name = BoneName {
            kind,
            index: 0,
            side,
            part,
        }
        .to_string();
        if names.values().any(|existing| *existing == name) {
            return Err(format!("two bones would both be named {name}"));
        }
        names.insert(bone.to_owned(), name);
        Ok(())
    };
    for system in systems {
        match system {
            Classified::Spine { pelvis, vertebrae } => {
                if let Some(pelvis) = pelvis {
                    add(pelvis, Kind::Spine, None, Part::Pelvis)?;
                }
                for (segment, bone) in (0..).zip(vertebrae) {
                    add(bone, Kind::Spine, None, Part::Segment(segment))?;
                }
            }
            Classified::Head { neck, head, .. } => {
                if let Some(neck) = neck {
                    add(neck, Kind::Head, None, Part::Neck(0))?;
                }
                add(head, Kind::Head, None, Part::Head)?;
            }
            Classified::Arm {
                side,
                shoulder,
                upper_arm,
                forearm,
                hand,
                ..
            } => {
                let side = Some(*side);
                if let Some(shoulder) = shoulder {
                    add(shoulder, Kind::Arm, side, Part::Shoulder)?;
                }
                add(upper_arm, Kind::Arm, side, Part::Limb(Segment::Upper))?;
                add(forearm, Kind::Arm, side, Part::Limb(Segment::Lower))?;
                add(hand, Kind::Arm, side, Part::Hand)?;
            }
            Classified::Leg {
                side,
                upper_leg,
                lower_leg,
                foot,
                toe,
                ..
            } => {
                let side = Some(*side);
                add(upper_leg, Kind::Leg, side, Part::Limb(Segment::Upper))?;
                add(lower_leg, Kind::Leg, side, Part::Limb(Segment::Lower))?;
                add(foot, Kind::Leg, side, Part::Foot)?;
                if let Some(toe) = toe {
                    add(toe, Kind::Leg, side, Part::Ball)?;
                }
            }
            Classified::Finger {
                name, side, chain, ..
            } => {
                let digit = match name.as_str() {
                    "thumb" => None,
                    "index" => Some(0),
                    "middle" => Some(1),
                    "ring" => Some(2),
                    "pinky" => Some(3),
                    other => return Err(format!("{other} is not a finger the spec can number")),
                };
                for (segment, bone) in (0..).zip(chain) {
                    let part = match digit {
                        None => Part::Thumb(segment),
                        Some(digit) => Part::Finger(digit, segment),
                    };
                    add(bone, Kind::Arm, Some(*side), part)?;
                }
            }
        }
    }
    Ok(names)
}

fn suffix(side: Side) -> &'static str {
    match side {
        Side::L => "l",
        Side::R => "r",
    }
}

/// Read a bone name, or say why it doesn't follow the spec.
pub fn parse(name: &str) -> Result<Spec, String> {
    if name.contains('.') {
        return Err("a spec name has no dots, its side ends it as _l or _r".into());
    }
    let (body, side) = match name.rsplit_once('_') {
        Some((body, "l")) => (body, Some(Side::L)),
        Some((body, "r")) => (body, Some(Side::R)),
        Some((_, "L" | "R")) => return Err("sides are lowercase, _l or _r".into()),
        _ => (name, None),
    };
    if body == "root" {
        return match side {
            None => Ok(Spec::Root),
            Some(_) => Err("root sits on the midline and has no side".into()),
        };
    }
    let mut tokens = body.split('_');
    let system = tokens.next().unwrap_or_default();
    let (word, index) = numbered(system)
        .and_then(|(word, number)| number.map(|number| (word, number)))
        .ok_or("a name starts with a system and its index, like arm0")?;
    let kind = match word {
        "spine" => Kind::Spine,
        "head" => Kind::Head,
        "arm" => Kind::Arm,
        "leg" => Kind::Leg,
        word if RESERVED.contains(&word) => {
            return Err(format!("{word} is a part name, not a system"));
        }
        word => Kind::Chain(word.to_owned()),
    };
    let parts: Vec<&str> = tokens.collect();
    let part = part(&kind, &parts).ok_or_else(|| {
        format!(
            "{} is not a part of {kind}",
            if parts.is_empty() {
                "nothing".to_owned()
            } else {
                parts.join("_")
            }
        )
    })?;
    match (&kind, part, side) {
        (Kind::Arm | Kind::Leg, _, None) => Err(format!("{kind} bones end in _l or _r")),
        (_, Part::Eye(None), None) => Err("an eye without a number ends in _l or _r".into()),
        _ => Ok(Spec::Bone(BoneName {
            kind,
            index,
            side,
            part,
        })),
    }
}

fn part(kind: &Kind, parts: &[&str]) -> Option<Part> {
    let segment = |token: &str| number(token);
    let limb = |token: &str| match token {
        "upper" => Some(Segment::Upper),
        "lower" => Some(Segment::Lower),
        _ => None,
    };
    let ordinal = |token: &str, word: &str| match numbered(token)? {
        (found, Some(number)) if found == word => Some(number),
        _ => None,
    };
    match (kind, parts) {
        (Kind::Spine, ["pelvis"]) => Some(Part::Pelvis),
        (Kind::Spine | Kind::Chain(_), [token]) => segment(token).map(Part::Segment),
        (Kind::Head, []) => Some(Part::Head),
        (Kind::Head, ["neck", token]) => segment(token).map(Part::Neck),
        (Kind::Head, ["jaw"]) => Some(Part::Jaw),
        (Kind::Head, ["eye"]) => Some(Part::Eye(None)),
        (Kind::Head, [token]) => ordinal(token, "eye").map(|number| Part::Eye(Some(number))),
        (Kind::Arm, ["shoulder"]) => Some(Part::Shoulder),
        (Kind::Arm, ["hand"]) => Some(Part::Hand),
        (Kind::Arm, ["thumb", token]) => segment(token).map(Part::Thumb),
        (Kind::Arm, [digit, token]) if digit.starts_with("finger") => {
            Some(Part::Finger(ordinal(digit, "finger")?, segment(token)?))
        }
        (Kind::Leg, ["foot"]) => Some(Part::Foot),
        (Kind::Leg, ["ball"]) => Some(Part::Ball),
        (Kind::Leg, [digit, token]) if digit.starts_with("toe") => {
            Some(Part::Toe(ordinal(digit, "toe")?, segment(token)?))
        }
        (Kind::Arm | Kind::Leg, [token]) => limb(token).map(Part::Limb),
        (Kind::Arm | Kind::Leg, [token, twist]) => {
            Some(Part::Twist(limb(token)?, ordinal(twist, "twist")?))
        }
        _ => None,
    }
}

/// Split `finger2` into its word and number, the number written without leading zeros.
fn numbered(token: &str) -> Option<(&str, Option<u32>)> {
    let digits = token.len() - token.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (word, digits) = token.split_at(token.len() - digits);
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    Some((
        word,
        if digits.is_empty() {
            None
        } else {
            Some(number(digits)?)
        },
    ))
}

fn number(token: &str) -> Option<u32> {
    let canonical = token == "0" || (!token.starts_with('0') && !token.is_empty());
    if canonical && token.chars().all(|c| c.is_ascii_digit()) {
        token.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &[&str] = &[
        "root",
        "spine0_pelvis",
        "spine0_2",
        "head0",
        "head0_neck_0",
        "head0_jaw",
        "head0_eye_l",
        "head0_r",
        "head0_eye1_r",
        "arm0_shoulder_l",
        "arm1_upper_l",
        "arm1_lower_r",
        "arm0_hand_l",
        "arm0_thumb_0_l",
        "arm1_finger2_1_l",
        "arm0_upper_twist0_l",
        "leg0_upper_l",
        "leg1_foot_r",
        "leg0_ball_l",
        "leg0_toe0_1_l",
        "leg0_lower_twist1_r",
        "tail0_3",
        "ear0_2_l",
    ];

    #[test]
    fn every_spec_name_reads_back_as_written() {
        for name in NAMES {
            let spec = parse(name).unwrap_or_else(|error| panic!("{name}: {error}"));
            if let Spec::Bone(bone) = spec {
                assert_eq!(bone.to_string(), *name);
            }
        }
    }

    #[test]
    fn names_a_classified_rig_by_the_spec() {
        use crate::systems::System as Classified;
        let systems = vec![
            Classified::Spine {
                pelvis: Some("Hips".into()),
                vertebrae: vec!["Spine02".into(), "Spine01".into()],
            },
            Classified::Finger {
                name: "middle".into(),
                side: Side::R,
                parent: None,
                chain: vec!["RightHandMiddle1".into()],
            },
        ];
        let names = spec_names(&systems).unwrap();
        assert_eq!(names["Hips"], "spine0_pelvis");
        assert_eq!(names["Spine01"], "spine0_1");
        assert_eq!(names["RightHandMiddle1"], "arm0_finger1_0_r");
    }

    #[test]
    fn rejects_names_outside_the_spec() {
        for name in [
            "Hips",
            "LeftArm",
            "spine01_pelvis",
            "arm0_upper",
            "arm0_forearm_l",
            "arm0_upper.l",
            "arm0_upper.L",
            "arm0_upper_L",
            "head0_eye",
            "upper0_1",
            "root_l",
            "arm0_upper_l.001",
            "spine_0",
            "tail0",
        ] {
            assert!(parse(name).is_err(), "{name} should not parse");
        }
    }

    #[test]
    fn an_eye_on_a_midline_head_belongs_to_the_midline_system() {
        let Ok(Spec::Bone(eye)) = parse("head0_eye_l") else {
            panic!("head0_eye_l should parse");
        };
        assert_eq!(eye.system().to_string(), "head0");
        let Ok(Spec::Bone(eye)) = parse("head0_eye0_l") else {
            panic!("head0_eye0_l should parse");
        };
        assert_eq!(eye.system().to_string(), "head0_l");
    }
}
