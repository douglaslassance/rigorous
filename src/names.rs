//! Bone names under the skeleton spec, the path from a system down to a bone, read and written.

use crate::systems::Side;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Spine,
    Head,
    Arm,
    Leg,
    /// Any other system, a chain of joints such as a tail.
    Chain(String),
}

/// A part of a system, any of which can repeat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Word {
    Pelvis,
    /// A chain's bone, left out after a part whose chain has only one.
    Joint,
    Neck,
    Jaw,
    Eye,
    Shoulder,
    Upper,
    Lower,
    Twist,
    Hand,
    Thumb,
    Finger,
    Foot,
    Ball,
    Toe,
}

const WORDS: [(Word, &str); 15] = [
    (Word::Pelvis, "Pelvis"),
    (Word::Joint, "Joint"),
    (Word::Neck, "Neck"),
    (Word::Jaw, "Jaw"),
    (Word::Eye, "Eye"),
    (Word::Shoulder, "Shoulder"),
    (Word::Upper, "Upper"),
    (Word::Lower, "Lower"),
    (Word::Twist, "Twist"),
    (Word::Hand, "Hand"),
    (Word::Thumb, "Thumb"),
    (Word::Finger, "Finger"),
    (Word::Foot, "Foot"),
    (Word::Ball, "Ball"),
    (Word::Toe, "Toe"),
];

/// The fingers after the thumb, in the order the spec numbers them.
pub const FINGERS: [&str; 4] = ["index", "middle", "ring", "pinky"];

/// One system instance, such as `Arm2_L` or `Head`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct System {
    pub kind: Kind,
    pub number: u32,
    pub side: Option<Side>,
}

/// A bone's path from its system, every number 1 where the name leaves it out.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BoneName {
    pub kind: Kind,
    pub number: u32,
    pub parts: Vec<(Word, u32)>,
    /// The side at the end of the name, which is the eye's own on a midline head.
    pub side: Option<Side>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spec {
    Root,
    Bone(BoneName),
}

/// The bones whose numbers count together at one place in their names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Siblings {
    kind: Kind,
    /// Absent when systems are counted.
    part: Option<Counted>,
}

/// A counted part, by its system's number and side and the path above it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Counted {
    number: u32,
    side: Option<Side>,
    above: Vec<(Word, u32)>,
    word: Word,
}

impl BoneName {
    pub fn is(&self, kind: &Kind, words: &[Word]) -> bool {
        self.kind == *kind
            && self
                .parts
                .iter()
                .map(|&(word, _)| word)
                .eq(words.iter().copied())
    }

    /// Whether the side is the part's own, as an eye's is on a midline head.
    fn has_own_side(&self) -> bool {
        self.is(&Kind::Head, &[Word::Eye])
    }

    /// The bone's system, a midline head for an eye, which `systems_of` corrects when the rig has none.
    pub fn system(&self) -> System {
        System {
            kind: self.kind.clone(),
            number: self.number,
            side: if self.has_own_side() { None } else { self.side },
        }
    }

    /// The bone's system if its side were the system's.
    fn sided_system(&self) -> System {
        System {
            kind: self.kind.clone(),
            number: self.number,
            side: self.side,
        }
    }

    /// How many numbered words the name has, the system's included.
    fn len(&self) -> usize {
        self.parts.len() + 1
    }

    fn number_at(&self, position: usize) -> u32 {
        match position {
            0 => self.number,
            _ => self.parts[position - 1].1,
        }
    }

    fn word_at(&self, position: usize) -> String {
        match position {
            0 => self.kind.to_string(),
            _ => self.parts[position - 1].0.to_string(),
        }
    }

    pub fn siblings(&self, position: usize) -> Siblings {
        Siblings {
            kind: self.kind.clone(),
            part: (position > 0).then(|| Counted {
                number: self.number,
                side: self.side,
                above: self.parts[..position - 1].to_vec(),
                word: self.parts[position - 1].0,
            }),
        }
    }

    fn write(&self, numbered: impl Fn(usize) -> bool) -> String {
        let mut words = Vec::with_capacity(self.len() + 1);
        for position in 0..self.len() {
            let number = self.number_at(position);
            let word = self.word_at(position);
            let alone = number == 1 && !numbered(position);
            if alone && position > 1 && self.parts[position - 1].0 == Word::Joint {
                continue;
            }
            words.push(if alone {
                word
            } else {
                format!("{word}{number}")
            });
        }
        if let Some(side) = self.side {
            words.push(suffix(side).to_owned());
        }
        words.join("_")
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(match self {
            Kind::Spine => "Spine",
            Kind::Head => "Head",
            Kind::Arm => "Arm",
            Kind::Leg => "Leg",
            Kind::Chain(label) => label,
        })
    }
}

impl fmt::Display for Word {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        let (_, text) = WORDS
            .iter()
            .find(|(word, _)| word == self)
            .unwrap_or(&WORDS[0]);
        formatter.write_str(text)
    }
}

/// Always numbered, since it labels one system among others.
impl fmt::Display for System {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}{}", self.kind, self.number)?;
        match self.side {
            Some(side) => write!(formatter, "_{}", suffix(side)),
            None => Ok(()),
        }
    }
}

/// The name as it reads when nothing shares it, every 1 and a lone Joint left out.
impl fmt::Display for BoneName {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(&self.write(|_| false))
    }
}

/// The numbers in use at each place where bones count together.
pub fn numbering(bones: &[BoneName]) -> BTreeMap<Siblings, BTreeSet<u32>> {
    let mut numbers: BTreeMap<Siblings, BTreeSet<u32>> = BTreeMap::new();
    for bone in bones {
        for position in 0..bone.len() {
            numbers
                .entry(bone.siblings(position))
                .or_default()
                .insert(bone.number_at(position));
        }
    }
    numbers
}

/// Each bone's name as the spec writes it, with a number or a Joint only where siblings share its word.
pub fn canonical(bones: &[BoneName]) -> Vec<String> {
    let numbers = numbering(bones);
    bones
        .iter()
        .map(|bone| bone.write(|position| numbers[&bone.siblings(position)].len() > 1))
        .collect()
}

/// Where siblings skip a number, as the bone past the gap, its counted word and the number it skips.
pub fn gaps(bones: &[BoneName]) -> Vec<(usize, String, u32)> {
    let numbers = numbering(bones);
    let mut gaps = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, bone) in bones.iter().enumerate() {
        for position in 0..bone.len() {
            let siblings = bone.siblings(position);
            let used = &numbers[&siblings];
            let Some(missing) = (1..).find(|number| !used.contains(number)) else {
                continue;
            };
            let next = used.range(missing..).next().copied();
            if next == Some(bone.number_at(position)) && seen.insert(siblings) {
                gaps.push((index, bone.word_at(position), missing));
            }
        }
    }
    gaps
}

/// Each bone's system, an eye going to the midline head of its number when the rig has one.
pub fn systems_of(bones: &[&BoneName]) -> Vec<System> {
    let midline: BTreeSet<System> = bones
        .iter()
        .filter(|bone| !bone.has_own_side())
        .map(|bone| bone.system())
        .collect();
    bones
        .iter()
        .map(|bone| {
            let system = bone.system();
            if bone.has_own_side() && bone.side.is_some() && !midline.contains(&system) {
                bone.sided_system()
            } else {
                system
            }
        })
        .collect()
}

/// The spec name of every bone the systems classify, keyed by its current name.
pub fn spec_names(systems: &[crate::systems::System]) -> Result<BTreeMap<String, String>, String> {
    use crate::systems::System as Classified;
    use Word::*;
    let mut bones: Vec<(String, BoneName)> = Vec::new();
    let mut add = |bone: &str, kind: Kind, side: Option<Side>, parts: &[(Word, u32)]| {
        bones.push((
            bone.to_owned(),
            BoneName {
                kind,
                number: 1,
                parts: parts.to_vec(),
                side,
            },
        ));
    };
    let mut fingers: BTreeMap<Side, Vec<(usize, &[String])>> = BTreeMap::new();
    for system in systems {
        match system {
            Classified::Spine { pelvis, vertebrae } => {
                if let Some(pelvis) = pelvis {
                    add(pelvis, Kind::Spine, None, &[(Pelvis, 1)]);
                }
                for (joint, bone) in (1..).zip(vertebrae) {
                    add(bone, Kind::Spine, None, &[(Joint, joint)]);
                }
            }
            Classified::Head { neck, head, .. } => {
                if let Some(neck) = neck {
                    add(neck, Kind::Head, None, &[(Neck, 1), (Joint, 1)]);
                }
                add(head, Kind::Head, None, &[]);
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
                    add(shoulder, Kind::Arm, side, &[(Shoulder, 1)]);
                }
                add(upper_arm, Kind::Arm, side, &[(Upper, 1)]);
                add(forearm, Kind::Arm, side, &[(Lower, 1)]);
                add(hand, Kind::Arm, side, &[(Hand, 1)]);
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
                add(upper_leg, Kind::Leg, side, &[(Upper, 1)]);
                add(lower_leg, Kind::Leg, side, &[(Lower, 1)]);
                add(foot, Kind::Leg, side, &[(Foot, 1)]);
                if let Some(toe) = toe {
                    add(toe, Kind::Leg, side, &[(Ball, 1)]);
                }
            }
            Classified::Finger {
                name, side, chain, ..
            } if name == "thumb" => {
                for (joint, bone) in (1..).zip(chain) {
                    add(
                        bone,
                        Kind::Arm,
                        Some(*side),
                        &[(Hand, 1), (Thumb, 1), (Joint, joint)],
                    );
                }
            }
            Classified::Finger {
                name, side, chain, ..
            } => {
                let digit = FINGERS
                    .iter()
                    .position(|finger| finger == name)
                    .ok_or_else(|| format!("{name} is not a finger the spec can number"))?;
                fingers
                    .entry(*side)
                    .or_default()
                    .push((digit, chain.as_slice()));
            }
        }
    }
    for (side, mut digits) in fingers {
        digits.sort_by_key(|&(digit, _)| digit);
        for (finger, (_, chain)) in (1..).zip(digits) {
            for (joint, bone) in (1..).zip(chain) {
                add(
                    bone,
                    Kind::Arm,
                    Some(side),
                    &[(Hand, 1), (Finger, finger), (Joint, joint)],
                );
            }
        }
    }
    let written = canonical(
        &bones
            .iter()
            .map(|(_, bone)| bone.clone())
            .collect::<Vec<_>>(),
    );
    let mut names = BTreeMap::new();
    for ((bone, _), name) in bones.into_iter().zip(written) {
        if names.values().any(|existing| *existing == name) {
            return Err(format!("two bones would both be named {name}"));
        }
        names.insert(bone, name);
    }
    Ok(names)
}

fn suffix(side: Side) -> &'static str {
    match side {
        Side::L => "L",
        Side::R => "R",
    }
}

/// Read a bone name, or say why it doesn't follow the spec.
pub fn parse(name: &str) -> Result<Spec, String> {
    if name.contains('.') {
        return Err("a spec name has no dots, its side ends it as _L or _R".into());
    }
    let mut tokens: Vec<&str> = name.split('_').collect();
    let side = match tokens.last() {
        Some(&"L") => Some(Side::L),
        Some(&"R") => Some(Side::R),
        Some(&("l" | "r")) => return Err("sides are uppercase, _L or _R".into()),
        _ => None,
    };
    if side.is_some() {
        tokens.pop();
    }
    if tokens == ["Root"] {
        return match side {
            None => Ok(Spec::Root),
            Some(_) => Err("Root sits on the midline and has no side".into()),
        };
    }
    let steps = tokens
        .iter()
        .map(|token| numbered(token))
        .collect::<Result<Vec<_>, _>>()?;
    let ((system, number), rest) = steps.split_first().ok_or("a spec name is never empty")?;
    let kind = match *system {
        "Spine" => Kind::Spine,
        "Head" => Kind::Head,
        "Arm" => Kind::Arm,
        "Leg" => Kind::Leg,
        "Root" => return Err("Root is a bone of its own, not a system".into()),
        word if word_of(word).is_some() => {
            return Err(format!("{word} is a part name, not a system"));
        }
        word => Kind::Chain(word.to_owned()),
    };
    let parts = rest
        .iter()
        .map(|&(text, number)| {
            word_of(text)
                .map(|word| (word, number))
                .ok_or_else(|| format!("{text} is not a part of {kind}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut bone = BoneName {
        kind,
        number: *number,
        parts,
        side,
    };
    let mut words: Vec<Word> = bone.parts.iter().map(|&(word, _)| word).collect();
    if !words.is_empty()
        && !fits(&bone.kind, &words)
        && fits(&bone.kind, &[words.as_slice(), &[Word::Joint]].concat())
    {
        words.push(Word::Joint);
        bone.parts.push((Word::Joint, 1));
    }
    if !fits(&bone.kind, &words) {
        let example = match bone.kind {
            Kind::Spine => "Spine_Joint1".to_owned(),
            Kind::Head => "Head_Neck_Joint1".to_owned(),
            Kind::Arm => "Arm_Hand_Finger1_Joint1_L".to_owned(),
            Kind::Leg => "Leg_Foot_L".to_owned(),
            Kind::Chain(ref label) => format!("{label}_Joint1"),
        };
        let path = rest.iter().map(|(text, _)| *text).collect::<Vec<_>>();
        return Err(match path.as_slice() {
            [] => format!("a {} bone names its part, as in {example}", bone.kind),
            path => format!(
                "{} is not a path in a {}, which reads like {example}",
                path.join("_"),
                bone.kind
            ),
        });
    }
    if matches!(bone.kind, Kind::Arm | Kind::Leg) && side.is_none() {
        return Err(format!("{} bones end in _L or _R", bone.kind));
    }
    Ok(Spec::Bone(bone))
}

fn word_of(text: &str) -> Option<Word> {
    WORDS
        .iter()
        .find(|(_, name)| *name == text)
        .map(|&(word, _)| word)
}

/// The parts each system has, as the words of their paths.
fn fits(kind: &Kind, words: &[Word]) -> bool {
    use Word::*;
    match kind {
        Kind::Spine => matches!(words, [Pelvis] | [Joint]),
        Kind::Head => matches!(words, [] | [Neck, Joint] | [Jaw] | [Eye]),
        Kind::Arm => matches!(
            words,
            [Shoulder]
                | [Upper | Lower]
                | [Upper | Lower, Twist]
                | [Hand]
                | [Hand, Thumb | Finger, Joint]
        ),
        Kind::Leg => matches!(
            words,
            [Upper | Lower] | [Upper | Lower, Twist] | [Foot] | [Ball] | [Foot, Toe, Joint]
        ),
        Kind::Chain(_) => matches!(words, [Joint]),
    }
}

/// Split `Finger2` into its word and number, 1 when none is written.
fn numbered(token: &str) -> Result<(&str, u32), String> {
    let word = token.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &token[word.len()..];
    let mut letters = word.chars();
    let capitalized = letters.next().is_some_and(|c| c.is_ascii_uppercase())
        && letters.all(|c| c.is_ascii_lowercase());
    if token.is_empty() {
        return Err("a spec name joins its words with single underscores".into());
    }
    if !capitalized {
        return Err("each word is a capital then lowercase letters, as in Arm or Finger2".into());
    }
    if digits.is_empty() {
        return Ok((word, 1));
    }
    match digits.parse::<u32>() {
        Ok(number) if number > 0 && !digits.starts_with('0') => Ok((word, number)),
        _ => Err("numbers count from 1, with no leading zero".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &[&str] = &[
        "Root",
        "Spine_Pelvis",
        "Spine_Joint3",
        "Head",
        "Head_Neck",
        "Head_Jaw",
        "Head_Eye_L",
        "Head_Eye",
        "Head2_R",
        "Head_Eye2_R",
        "Arm_Shoulder_L",
        "Arm2_Upper_L",
        "Arm2_Lower_R",
        "Arm_Hand_L",
        "Arm_Hand2_L",
        "Arm_Hand_Thumb_L",
        "Arm2_Hand_Finger3_Joint2_L",
        "Arm_Upper_Twist_L",
        "Leg_Upper_L",
        "Leg2_Foot_R",
        "Leg_Ball_L",
        "Leg_Lower2_L",
        "Leg_Foot_Toe_Joint2_L",
        "Leg_Foot_Toe_R",
        "Leg_Lower_Twist2_R",
        "Tail_Joint4",
        "Ear_Joint3_L",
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
    fn a_bare_word_is_the_first_of_its_name() {
        assert_eq!(parse("Arm_Hand_L"), parse("Arm1_Hand1_L"));
        assert_eq!(parse("Tail_Joint"), parse("Tail1_Joint1"));
    }

    #[test]
    fn a_chain_of_one_is_named_by_its_part() {
        assert_eq!(parse("Head_Neck"), parse("Head_Neck_Joint1"));
        assert_eq!(parse("Leg_Foot_Toe_L"), parse("Leg_Foot_Toe_Joint1_L"));
        assert_eq!(
            parse("Arm_Hand_Finger2_L"),
            parse("Arm_Hand_Finger2_Joint_L")
        );
    }

    #[test]
    fn writes_numbers_only_beside_siblings() {
        let bones: Vec<BoneName> = [
            "Arm1_Upper_L",
            "Arm2_Upper_L",
            "Arm1_Upper_R",
            "Arm1_Hand_Finger_Joint1_R",
            "Arm1_Hand_Finger_Joint2_R",
            "Arm1_Hand_Thumb_Joint1_R",
            "Head1",
            "Head1_Eye1_L",
            "Tail_Joint1",
        ]
        .iter()
        .map(|name| match parse(name) {
            Ok(Spec::Bone(bone)) => bone,
            other => panic!("{name}: {other:?}"),
        })
        .collect();
        assert_eq!(
            canonical(&bones),
            [
                "Arm1_Upper_L",
                "Arm2_Upper_L",
                "Arm1_Upper_R",
                "Arm1_Hand_Finger_Joint1_R",
                "Arm1_Hand_Finger_Joint2_R",
                "Arm1_Hand_Thumb_R",
                "Head",
                "Head_Eye_L",
                "Tail_Joint",
            ]
        );
    }

    #[test]
    fn finds_numbers_siblings_skip() {
        let bones: Vec<BoneName> = ["Arm_Upper_L", "Arm3_Upper_R", "Tail_Joint1", "Tail_Joint3"]
            .iter()
            .map(|name| match parse(name) {
                Ok(Spec::Bone(bone)) => bone,
                other => panic!("{name}: {other:?}"),
            })
            .collect();
        assert_eq!(
            gaps(&bones),
            vec![(1, "Arm".to_owned(), 2), (3, "Joint".to_owned(), 2)]
        );
    }

    #[test]
    fn names_a_classified_rig_by_the_spec() {
        use crate::systems::System as Classified;
        let systems = vec![
            Classified::Spine {
                pelvis: Some("Hips".into()),
                vertebrae: vec!["Spine02".into(), "Spine01".into()],
            },
            Classified::Head {
                parent: None,
                neck: Some("neck".into()),
                head: "Head".into(),
            },
            Classified::Finger {
                name: "middle".into(),
                side: Side::R,
                parent: None,
                chain: vec!["RightHandMiddle1".into()],
            },
            Classified::Finger {
                name: "index".into(),
                side: Side::R,
                parent: None,
                chain: vec!["RightHandIndex1".into(), "RightHandIndex2".into()],
            },
        ];
        let names = spec_names(&systems).unwrap();
        assert_eq!(names["Hips"], "Spine_Pelvis");
        assert_eq!(names["Spine01"], "Spine_Joint2");
        assert_eq!(names["neck"], "Head_Neck");
        assert_eq!(names["Head"], "Head");
        assert_eq!(names["RightHandIndex2"], "Arm_Hand_Finger1_Joint2_R");
        assert_eq!(names["RightHandMiddle1"], "Arm_Hand_Finger2_R");
    }

    #[test]
    fn rejects_names_outside_the_spec() {
        for name in [
            "Hips",
            "LeftArm",
            "spine0_pelvis",
            "Arm0_Upper_L",
            "Arm01_Upper_L",
            "Arm_Upper",
            "Arm_Forearm_L",
            "Arm_Upper.L",
            "Arm_Upper_l",
            "Arm_Finger1_Joint1_L",
            "Upper_Joint1",
            "Root_L",
            "Arm_Upper_L.001",
            "Spine",
            "Spine__Joint1",
            "Tail",
            "Head_Jaw_Joint",
            "Arm_Hand_L_Joint",
        ] {
            assert!(parse(name).is_err(), "{name} should not parse");
        }
    }

    #[test]
    fn an_eye_goes_to_a_midline_head_when_there_is_one() {
        let bone = |name: &str| match parse(name) {
            Ok(Spec::Bone(bone)) => bone,
            other => panic!("{name}: {other:?}"),
        };
        let (head, eye) = (bone("Head"), bone("Head_Eye_L"));
        assert_eq!(systems_of(&[&head, &eye])[1].to_string(), "Head1");
        let head = bone("Head_L");
        assert_eq!(systems_of(&[&head, &eye])[1].to_string(), "Head1_L");
    }
}
