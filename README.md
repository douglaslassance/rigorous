# rigorous

A command line toolkit for rigged GLB characters. It defines a [skeleton spec](SPEC.md) in which each bone's name says what part of the body it is, checks rigs against it, fixes them to it, and retargets animation between any two rigs, whether they follow it or not.

## Install

```bash
brew install douglaslassance/douglaslassance-tap/rigorous
```

Binaries for Linux and Windows are on the [releases page](https://github.com/douglaslassance/rigorous/releases). To build from a clone instead, run `cargo install --path .`.

A rig whose names follow neither the spec nor a convention rigorous knows is classified once, which needs [Ollama](https://ollama.com) running locally with the model pulled.

```bash
ollama pull qwen2.5:32b
```

## Quick start

```bash
rigorous fix character.glb
rigorous check assets/*.glb
rigorous retarget walk.glb character.glb --pose t-pose
```

`fix` renames a fresh rig to the spec, drops its helper bones and adds the bones the project requires. `check` exits with 1 when any file breaks the spec, so it can guard a repository in CI. `retarget` copies every clip of `walk.glb` onto the character.

## Bone names

A name is the path from a system down to the bone, its words capitalized and joined by `_`, the side last.

| Name | Bone |
|---|---|
| `Spine_Pelvis` | The pelvis, which parents the legs |
| `Spine_Joint1`, `Spine_Joint2` | The spine, from the pelvis up |
| `Head_Neck`, `Head` | A neck of one bone, and the head |
| `Arm_Upper_L`, `Arm_Lower_L`, `Arm_Hand_L` | The left arm |
| `Arm_Hand_Finger2_Joint3_L` | The last joint of the left middle finger |
| `Leg_Foot_R`, `Leg_Ball_R` | The right foot and its toe base |
| `Arm1_Upper_L`, `Arm2_Upper_L` | The upper and lower left arms of a four-armed character |
| `Tail_Joint1` | The first joint of a tail, or of any other chain |

A word takes a number only when siblings share it, and a part whose chain has one bone leaves out `Joint`, so a plain humanoid reads without a single digit outside its spine and fingers. [SPEC.md](SPEC.md) has every rule, the rest pose and how control rigs are named.

## Commands

```
rigorous retarget <source> <destination> [--mode replace|add|update] [--pose SOURCE [DESTINATION]] [--facing SOURCE [DESTINATION]] [-o OUTPUT]
rigorous classify <file> [--force]
rigorous info <file>
rigorous check <file>... [--naming] [--hierarchy] [--orientation]
rigorous fix <file> [--naming] [--hierarchy] [--orientation] [-o OUTPUT]
```

Commands that write update the file in place unless `-o` is given. Put options after the file arguments.

- `retarget` retargets every clip of the source onto the destination's rig, which can have different bone names, hierarchy, proportions and bone axes. `--mode` decides what happens to the destination's own animations.
  - `replace` (the default) removes them, so the result only has the source's.
  - `add` keeps them and skips source clips whose name is taken.
  - `update` keeps them and overwrites the ones a source clip shares a name with.
- `classify` maps the rig's bones to anatomical roles, caches the result and prints where the cache file is.
- `info` prints the skeleton, the cached classification and the clips.
- `check` reports where each file breaks the [skeleton spec](SPEC.md) and exits with 1 when any does. `--naming` narrows it to bone names, sides and instance numbers, `--hierarchy` to the armature node, the root bone and the bones the project requires, and `--orientation` to bone axes, the pelvis, scale and where the character stands.
- `fix` repairs what `check` would report, then checks the result. `--naming` renames bones to the spec, and `--hierarchy` drops helper bones, handing their skin weights to the bone above them, leaves the skeleton under one armature node and adds any bone the project requires. A helper that carries weights is only dropped when the rig's convention says it plays no part. `--orientation` is not built yet, so `fix` reports what it leaves.

rigorous never stores its own data, such as bone classifications, in your files.

## Project file

A `.rigorous.toml` in the file's folder or any folder above it sets the project's rules. Command line options win over it.

```toml
spec = "rigorous/1"
armature = "Armature"
keep = ["hitbox*"]
require = ["Hitbox"]
```

- `spec` is the version of the spec the project follows.
- `armature` names the scene node above the skeleton, which has to match on every character that shares clips.
- `keep` lists patterns of bones that keep their names, where `*` matches anything and case is ignored.
- `require` lists bones every rig needs. `check` reports a missing one and `fix` adds it at the armature's origin.

## How retargeting works

### Reference poses

Motion is transferred relative to a reference pose on each rig. Without `--pose`, that is each file's bind pose, read from its skins, which works when both characters were bound in the same stance.

When they weren't (one in a T-pose and the other with its arms down, for example), name a pose with `--pose`. One name applies to both files, as in `--pose t-pose`. Pass two when they differ, as in `--pose TPose t-pose`. A file with a clip of that name is read in that clip's first frame. A file without one is read in a T-pose generated from its classification, with the spine and neck straight up, the arms and fingers straight out, the thumbs halfway forward and the legs straight down. The generated T-pose turns each bone the least it can, so a twist the two rigs disagree on, like which way the palms face, stays. Named reference clips are never retargeted, replaced or overwritten.

### Bone mapping

A rig whose names follow the [spec](SPEC.md) is read from its names alone. A rig in a known convention, so far Meshy's default skeleton, is read from a table. Any other rig is classified into rig systems (spine, arms, legs, head and fingers) with the same prompts and schema as the [yello](https://github.com/playsthetic/yello) Blender extension. Two rigs are then paired role by role. Chains of different lengths, such as a three bone spine onto a two bone spine, are spread end to end.

Classifications are cached on your machine (`~/Library/Caches/rigorous` on macOS, `~/.cache/rigorous` on Linux, or `RIGOROUS_CACHE`), keyed by the skeleton's bone names and hierarchy. Each rig is classified once, and renaming or reparenting a bone classifies it again. Edit a cache file to fix a wrong mapping. `fix` caches the classification of the rig it writes too.

### Retargeting

For every key, each mapped bone's world rotation change from the source reference pose is applied to the target bone's reference pose. Working in world space makes bone axis conventions and armature transforms irrelevant. Hips (and a root bone above them, when both rigs have one) also get their world displacement, scaled by the ratio of hip heights. Other bones keep their own lengths. A bone the destination's project keeps, like a hitbox, follows the source bone of the same name whole, its moves and size scaled by the same ratio.

### Facing

`--facing` gives the direction each character faces in its file, one of `+x`, `-x`, `+z` or `-z`. The default `+z` is the glTF convention. Pass two values when the files disagree, as in `--facing +z -z`.

## Limitations

- Classification covers humanoids only.
- Retargeted clips hold rotations plus hips and root translation. Scale keys and morph target weights are not carried over.
- Removed clips leave their data in the file when it uses an extension whose references rigorous cannot follow.
- Sparse accessors, meshopt compression and external buffers are not supported yet.

## Development

```bash
cargo test
```

The test fixtures in `tests/fixtures` are characters stripped to their nodes, skins and animations, with a `t-pose` clip. Each has a `.classification.json` next to it that the tests load into a private cache, so they never need Ollama. Regenerate a fixture with the following command, add a `t-pose` clip to it in your DCC, then copy the file `rigorous classify` prints next to it.

```bash
python3 -I tests/fixtures/strip.py SOURCE.glb tests/fixtures/NAME.glb
```

### Releasing

Bump `version` in `Cargo.toml`, then push a tag that matches it, like `0.2.0`. The `cd` workflow builds macOS, Linux and Windows binaries, publishes them as a GitHub release, and opens a pull request on the Homebrew tap with the new formula. That last step needs the `HOMEBREW_TAP_TOKEN` and `HOMEBREW_TAP_URL` repository secrets.
