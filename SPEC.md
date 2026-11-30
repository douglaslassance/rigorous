# Skeleton spec

Version `rigorous/1`, draft.

A skeleton follows this spec when each bone's name says which part of the body it is. Any tool can then read the rig from its names alone, without classifying it again. A character is a set of systems, a spine, a head, an arm, a tail, with as many of each as it has, so four arms, two heads or three fingers fit the same rules as a plain humanoid.

## Systems

| Type | Bones | Notes |
|---|---|---|
| `spine` | `pelvis`, segments | The pelvis parents the legs. A second spine, like a centaur's torso, has no pelvis. |
| `head` | the head, `neck` segments, `jaw`, `eye` | Named after the head itself, its neck included. |
| `arm` | `shoulder`, `upper`, `lower`, `hand`, `thumb`, `finger`, `twist` | The shoulder is optional. |
| `leg` | `upper`, `lower`, `foot`, `ball`, `toe`, `twist` | The ball, the toe base, is optional. |
| any other word | segments | A chain, like `tail`, `ear`, `wing` or `tentacle`. |

`spine`, `head`, `arm` and `leg` are reserved, as are the part names in the table.

## Names

```
name    = system { "_" part } [ "_" side ]
system  = type index          spine0, arm1, tail0
part    = role [ ordinal ]    upper, finger2, eye
        | segment             0, 1, 2
side    = "l" | "r"
```

- Names are lowercase ASCII letters and digits joined by `_`, with no dots. The side ends the name, where Blender looks for it, so Symmetrize, X-axis mirror and pasting a flipped pose all work.
- `l` and `r` are the character's own left and right. Left is +X in both Blender and glTF.
- A bone on the midline has no side.
- The index is always written, even 0, so adding a second arm never renames the first.
- Instances of a type on the same side are numbered from the top down, then front to back. `arm0` is the upper pair of arms and `arm1` the lower pair, `leg0` the front legs of a quadruped and `leg1` its hind legs. A midline head is `head0`, and heads on either side of it are `head0_l` and `head0_r`.
- Segments count from the root of their chain, starting at 0.
- Digits belong to their hand or foot, eyes and the jaw to their head, and twist bones to the limb segment they twist. Their names start with their owner's, as in `arm1_finger0_2_l` or `leg0_upper_twist0_l`.
- The thumb is `thumb`. Other fingers are `finger0` onward from the thumb side, so a human index finger is `finger0`. Toes are `toe0` onward from the big toe. Digit segments start at the bone nearest the wrist or ankle.
- A part with its own side takes it when its system is on the midline, as in `head0_eye_l`. A sided system can't give its parts another side, so they are numbered from the inside out instead, and `head0_eye0_l` is the inner eye of the left head.

## Examples

A Meshy humanoid, which `fix` renames like this.

| Meshy | Spec |
|---|---|
| `Hips` | `spine0_pelvis` |
| `Spine02`, `Spine01`, `Spine` | `spine0_0`, `spine0_1`, `spine0_2` |
| `neck`, `Head` | `head0_neck_0`, `head0` |
| `head_end` | dropped |
| `headfront` | dropped, its weights moved to `head0` |
| `LeftShoulder`, `LeftArm`, `LeftForeArm`, `LeftHand` | `arm0_shoulder_l`, `arm0_upper_l`, `arm0_lower_l`, `arm0_hand_l` |
| `LeftUpLeg`, `LeftLeg`, `LeftFoot`, `LeftToeBase` | `leg0_upper_l`, `leg0_lower_l`, `leg0_foot_l`, `leg0_ball_l` |

A character with two heads, four arms, three fingers on each hand and a tail. Its right side mirrors the left.

```
spine0_pelvis   spine0_0   spine0_1   spine0_2
head0_neck_0_l  head0_l    head0_jaw_l    head0_eye0_l   head0_eye1_l
arm0_shoulder_l arm0_upper_l arm0_lower_l arm0_hand_l
arm0_thumb_0_l  arm0_thumb_1_l
arm0_finger0_0_l arm0_finger0_1_l arm0_finger1_0_l arm0_finger1_1_l
arm1_shoulder_l arm1_upper_l arm1_lower_l arm1_hand_l
arm1_thumb_0_l  arm1_thumb_1_l
arm1_finger0_0_l arm1_finger0_1_l arm1_finger1_0_l arm1_finger1_1_l
leg0_upper_l    leg0_lower_l leg0_foot_l  leg0_ball_l
tail0_0         tail0_1    tail0_2    tail0_3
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

- `root` is optional. It sits on the floor on the midline, at the top of the skeleton, for root motion.
- Bones matching the project's `keep` patterns, like the game's `hitbox*`, keep their names. A sided one still ends in `_l` or `_r`.
- Any other bone is a helper. `fix` drops it and moves its weights to its nearest kept ancestor.
- The scene node above the skeleton is named by the project's `armature`, `Armature` by default. Bevy binds a clip to a bone through every name from the scene root down, so it has to be the same on every character that shares clips.

## Description

`classify` writes a rig's systems as JSON and `fix` reads them. Values are the rig's current bone names, so the same description works before and after a fix.

```json
{
  "spec": "rigorous/1",
  "systems": [
    {"type": "spine", "index": 0, "side": null, "parent": null,
     "bones": {"pelvis": "Hips", "segments": ["Spine02", "Spine01", "Spine"]}},
    {"type": "head", "index": 0, "side": null, "parent": "Spine",
     "bones": {"head": "Head", "neck": ["neck"], "jaw": null, "eyes": []}},
    {"type": "arm", "index": 0, "side": "L", "parent": "Spine",
     "bones": {"shoulder": "LeftShoulder", "upper": "LeftArm", "lower": "LeftForeArm", "hand": "LeftHand",
               "thumb": [], "fingers": [], "twist": {"upper": [], "lower": []}}},
    {"type": "leg", "index": 0, "side": "L", "parent": "Hips",
     "bones": {"upper": "LeftUpLeg", "lower": "LeftLeg", "foot": "LeftFoot", "ball": "LeftToeBase",
               "toes": [], "twist": {"upper": [], "lower": []}}},
    {"type": "tail", "index": 0, "side": null, "parent": "Hips", "bones": {"segments": []}}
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
```

## Other conventions

rigorous keeps a table for each convention it knows, meshyrig, Mixamo, Unity humanoid and VRM, Unreal's mannequin, Rigify and mGear. `fix` maps a rig in a known convention by its table, and anything else through classification. The same tables write a rig out in another convention, limited to what that convention can hold. VRM, for example, gets `spine0`, `head0`, `arm0`, `leg0`, the thumbs and four fingers, and every other bone stays a plain node.

## Retargeting between rigs

- Systems pair by type, side and index.
- A system the source lacks follows the source's index 0 on the same side, so `arm1_l` moves with `arm0_l`, and an extra head moves with `head0`.
- Thumbs pair with thumbs. Fingers and toes spread across the source's the way chains of different lengths already do.
- A chain with no match, like a tail on a source without one, keeps its rest pose.

## Decisions to confirm

- The pelvis is never inverted.
- Indices start at 0 and are always written.
- Which way positive X bends a hinge, and how roll is set around it.
- Limbs with three segments, like digitigrade legs, are not covered yet.
- How twist bones retarget.
