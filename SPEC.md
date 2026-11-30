# Skeleton spec

Version `rigorous/1`, draft.

A skeleton follows this spec when each bone's name says which part of the body it is. Any tool can then read the rig from its names alone, without classifying it again. A character is a set of systems, a spine, a head, an arm, a tail, with as many of each as it has, so four arms, two heads or three fingers fit the same rules as a plain humanoid.

## Systems

| Type | Parts | Notes |
|---|---|---|
| `Spine` | `Pelvis`, `Joint` | The pelvis parents the legs. A second spine, like a centaur's torso, has no pelvis. |
| `Head` | the head itself, `Neck` and its joints, `Jaw`, `Eye` | Named after the head itself, its neck included. |
| `Arm` | `Shoulder`, `Upper`, `Lower`, `Hand`, the hand's `Thumb` and `Finger`, `Twist` | The shoulder is optional. |
| `Leg` | `Upper`, `Lower`, `Foot`, `Ball`, the foot's `Toe`, `Twist` | The ball, the toe base, is optional. A dog or a horse stands on its toes, so the long upright segment below its hock is the `Foot`. |
| any other word | `Joint` | A chain, like `Tail`, `Ear`, `Wing` or `Tentacle`. |

`Spine`, `Head`, `Arm`, `Leg` and `Root` are reserved, as are the part names in the table.

## Names

```
name   = word [ number ] { "_" word [ number ] } [ "_" side ]
word   = an uppercase letter, then lowercase letters
number = 1, 2, 3 and on, with no leading zero
side   = "L" | "R"
```

- A name is the path from the system down to the bone, as in `Arm_Hand_Finger2_Joint3_L`. Its words are capitalized and joined by `_`, with no dots. The side ends the name, where Blender looks for it, so Symmetrize, X-axis mirror and pasting a flipped pose all work.
- `L` and `R` are the character's own left and right. Left is +X in both Blender and glTF. A bone on the midline has no side.
- A word takes a number only when it has siblings of the same name, counted from 1. One pair of arms is `Arm`, two pairs are `Arm1` and `Arm2`. A bare word means the same as the word with `1`, so `Arm_Hand_L` and `Arm1_Hand1_L` are one bone, and `fix` writes the bare form whenever a part is alone.
- Any part can repeat. An arm that forks into two hands has `Arm_Hand1_L` and `Arm_Hand2_L`, and a leg with an extra segment has `Leg_Lower1_L` and `Leg_Lower2_L`. Adding a second of something renames the first, so `Arm_Upper_L` becomes `Arm1_Upper_L`, and that character's clips need exporting again or retargeting.
- Instances of a system are numbered from the top down, then front to back, and a mirrored pair shares its number. `Arm1` is the upper pair of arms and `Arm2` the lower pair, `Leg1` the front legs of a quadruped and `Leg2` its hind legs. A midline head between a pair of heads is `Head1`, and the pair is `Head2_L` and `Head2_R`.
- A chain is made of joints, numbered from its root. `Spine_Joint1` sits on the pelvis, and a tail of one bone is `Tail_Joint`.
- A part whose chain has one bone leaves `Joint` out, as a word does its `1`. A one-bone neck is `Head_Neck` and a one-bone thumb `Arm_Hand_Thumb_L`, the same bones as `Head_Neck_Joint1` and `Arm_Hand_Thumb_Joint1_L`. A whole system keeps it, so a word alone like `Hips` never passes for a chain.
- Digits belong to their hand or foot, eyes and the jaw to their head, and twist bones to the limb segment they twist, as in `Arm_Hand_Finger1_Joint2_L` or `Leg_Upper_Twist_L`.
- The thumb is `Thumb`. Other fingers are numbered from the thumb side, so a human index finger is `Finger1` and the pinky `Finger4`. Toes are numbered from the big toe. Digit joints start at the bone nearest the wrist or ankle.
- Eyes are the only part with a side of their own. A midline head's eyes take it, as in `Head_Eye_L`, and a third eye between them is `Head_Eye`. Each side numbers its eyes from the top down, then front to back. A head with a side keeps its eyes on that side, numbered from the inside out, so the left head's are `Head_Eye1_L` and `Head_Eye2_L`. `Head_Eye_L` belongs to a midline head when the rig has one.

## Examples

A Meshy humanoid, which `fix` renames like this.

| Meshy | Spec |
|---|---|
| `Hips` | `Spine_Pelvis` |
| `Spine02`, `Spine01`, `Spine` | `Spine_Joint1`, `Spine_Joint2`, `Spine_Joint3` |
| `neck`, `Head` | `Head_Neck`, `Head` |
| `head_end` | dropped |
| `headfront` | dropped, its weights moved to `Head` |
| `LeftShoulder`, `LeftArm`, `LeftForeArm`, `LeftHand` | `Arm_Shoulder_L`, `Arm_Upper_L`, `Arm_Lower_L`, `Arm_Hand_L` |
| `LeftUpLeg`, `LeftLeg`, `LeftFoot`, `LeftToeBase` | `Leg_Upper_L`, `Leg_Lower_L`, `Leg_Foot_L`, `Leg_Ball_L` |

A character with two heads, four arms, a thumb and two fingers on each hand, and a tail. Its right side mirrors the left.

```
Spine_Pelvis              Spine_Joint1              Spine_Joint2   Spine_Joint3
Head_Neck_L               Head_L                    Head_Jaw_L     Head_Eye1_L    Head_Eye2_L
Arm1_Shoulder_L           Arm1_Upper_L              Arm1_Lower_L   Arm1_Hand_L
Arm1_Hand_Thumb_Joint1_L  Arm1_Hand_Thumb_Joint2_L
Arm1_Hand_Finger1_Joint1_L  Arm1_Hand_Finger1_Joint2_L  Arm1_Hand_Finger2_Joint1_L  Arm1_Hand_Finger2_Joint2_L
Arm2_Shoulder_L           Arm2_Upper_L              Arm2_Lower_L   Arm2_Hand_L
Arm2_Hand_Thumb_Joint1_L  Arm2_Hand_Thumb_Joint2_L
Arm2_Hand_Finger1_Joint1_L  Arm2_Hand_Finger1_Joint2_L  Arm2_Hand_Finger2_Joint1_L  Arm2_Hand_Finger2_Joint2_L
Leg_Upper_L               Leg_Lower_L               Leg_Foot_L     Leg_Ball_L
Tail_Joint1               Tail_Joint2               Tail_Joint3    Tail_Joint4
```

## Rest pose

- glTF's axes, +Y up and the character facing +Z. Blender's importer turns that into facing -Y.
- The character stands on the origin, its lowest point on the floor at y 0 and its soles centered on x 0, z 0.
- Each bone's local +Y points to its child, the way Blender draws bones. A bone with no child, or with several, may point anywhere, apart from the pelvis.
- Elbows, knees and digit segments bend around their local X.
- The pelvis sits on the midline, no lower than the hip sockets and no higher than the first spine segment, and its +Y points up the spine. An inverted pelvis, pointing down to the legs, breaks the spec. A pivot at the waist for animating belongs to the control rig.
- The stance is free, a T-pose, an A-pose or arms down. `retarget --pose` lines up rigs that rest differently.
- Every joint has a scale of 1.

## Other bones

- `Root` is optional. It sits on the floor on the midline, at the top of the skeleton, for root motion.
- Bones matching the project's `keep` patterns, like the game's `hitbox*`, keep their names. A sided one still ends in `_L` or `_R`.
- Bones the project's `require` lists belong in every rig and keep their names too. `fix` adds a missing one at the armature's origin, a joint of the skin that no vertex follows.
- Any other bone is a helper. `fix` drops it and moves its weights to its nearest kept ancestor.
- The scene node above the skeleton is named by the project's `armature`, `Armature` by default. Bevy binds a clip to a bone through every name from the scene root down, so it has to be the same on every character that shares clips.

## Control rigs

A control rig names each control after the bone it drives, with `Ctrl` before the side, as in `Arm_Hand_Ctrl_L`, and its hidden helpers with `Mch`, as in `Arm_Upper_Mch_L`. A control that drives no single bone is named after its system and what it does, as in `Leg_IK_Ctrl_L` or `Leg_Pole_Ctrl_L`, and the one that moves the whole rig is `Root_Ctrl`. Only the skeleton reaches the game, so these names never meet the spec's checks.

## Description

`classify` writes a rig's systems as JSON and `fix` reads them. Values are the rig's current bone names, so the same description works before and after a fix.

```json
{
  "spec": "rigorous/1",
  "systems": [
    {"type": "spine", "number": 1, "side": null, "parent": null,
     "bones": {"pelvis": "Hips", "segments": ["Spine02", "Spine01", "Spine"]}},
    {"type": "head", "number": 1, "side": null, "parent": "Spine",
     "bones": {"head": "Head", "neck": ["neck"], "jaw": null, "eyes": []}},
    {"type": "arm", "number": 1, "side": "L", "parent": "Spine",
     "bones": {"shoulder": "LeftShoulder", "upper": "LeftArm", "lower": "LeftForeArm", "hand": "LeftHand",
               "thumb": [], "fingers": [], "twist": {"upper": [], "lower": []}}},
    {"type": "leg", "number": 1, "side": "L", "parent": "Hips",
     "bones": {"upper": "LeftUpLeg", "lower": "LeftLeg", "foot": "LeftFoot", "ball": "LeftToeBase",
               "toes": [], "twist": {"upper": [], "lower": []}}},
    {"type": "tail", "number": 1, "side": null, "parent": "Hips", "bones": {"segments": []}}
  ],
  "helpers": ["head_end", "headfront"]
}
```

`parent` is the bone a system's root hangs from. `fingers` and `toes` hold one list of segments per digit, in the order the names number them.

## Project file

rigorous reads `.rigorous.toml` from the folder of the file it works on, or the nearest folder above it. Command line options win over it.

```toml
spec = "rigorous/1"
armature = "Armature"
keep = ["hitbox*"]
require = ["Hitbox"]
```

## Other conventions

rigorous keeps a table for each convention it knows, meshyrig, Mixamo, Unity humanoid and VRM, Unreal's mannequin, Rigify and mGear. `fix` maps a rig in a known convention by its table, and anything else through classification. The same tables write a rig out in another convention, limited to what that convention can hold. VRM, for example, gets one spine, head, pair of arms and pair of legs, the thumbs and four fingers, and every other bone stays a plain node.

## Retargeting between rigs

- Systems pair by type, side and number.
- A system the source lacks follows the source's first on the same side, so `Arm2_L` moves with `Arm1_L`, and an extra head moves with the first.
- Thumbs pair with thumbs. Fingers and toes spread across the source's the way chains of different lengths already do.
- A chain with no match, like a tail on a source without one, keeps its rest pose.

## Decisions to confirm

- The pelvis is never inverted.
- Which way positive X bends a hinge, and how roll is set around it.
- Whether a quadruped's front legs are arms, which gives its shoulder blade a name, or stay legs.
- How twist bones retarget.
