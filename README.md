# rigorous

A command line toolkit for rigging GLB characters. It currently covers animation retargeting.

## Install

```bash
brew install douglaslassance/douglaslassance-tap/rigorous
```

Binaries for Linux and Windows are on the [releases page](https://github.com/douglaslassance/rigorous/releases). To build from a clone instead, run `cargo install --path .`.

Classifying a rig the first time needs [Ollama](https://ollama.com) running locally with the model pulled.

```bash
ollama pull qwen2.5:32b
```

## Commands

```
rigorous retarget <source> <destination> [--mode replace|add|update] [--pose SOURCE [DESTINATION]] [--facing SOURCE [DESTINATION]] [-o OUTPUT]
rigorous classify <file> [--force]
rigorous info <file>
```

Commands that write update the file in place unless `-o` is given. Put options after the file arguments.

- `retarget` retargets every clip of the source onto the destination's rig, which can have different bone names, hierarchy, proportions and bone axes. `--mode` decides what happens to the destination's own animations.
  - `replace` (the default) removes them, so the result only has the source's.
  - `add` keeps them and skips source clips whose name is taken.
  - `update` keeps them and overwrites the ones a source clip shares a name with.
- `classify` maps the rig's bones to anatomical roles, caches the result and prints where the cache file is.
- `info` prints the skeleton, the cached classification and the clips.

rigorous never stores its own data, such as bone classifications, in your files.

## How retargeting works

### Reference poses

Motion is transferred relative to a reference pose on each rig. Without `--pose`, that is each file's default pose (the nodes' rest transforms), which works when both characters rest in the same stance.

When they don't (one in a T-pose and the other in an A-pose, for example), give each file a clip that shows its character in a shared stance and name it with `--pose`. One name applies to both files, as in `--pose t-pose`. Pass two when they differ, as in `--pose TPose t-pose`. Named reference clips are never retargeted, replaced or overwritten.

### Bone mapping

Bones are classified into rig systems (spine, arms, legs, head and fingers) with the same prompts and schema as the [yello](https://github.com/playsthetic/yello) Blender extension. Two rigs are then paired role by role. Chains of different lengths, such as a three bone spine onto a two bone spine, are spread end to end.

Classifications are cached on your machine (`~/Library/Caches/rigorous` on macOS, `~/.cache/rigorous` on Linux, or `RIGOROUS_CACHE`), keyed by the skeleton's bone names and hierarchy. Each rig is classified once, and renaming or reparenting a bone classifies it again. Edit a cache file to fix a wrong mapping.

### Retargeting

For every key, each mapped bone's world rotation change from the source reference pose is applied to the target bone's reference pose. Working in world space makes bone axis conventions and armature transforms irrelevant. Hips (and a root bone above them, when both rigs have one) also get their world displacement, scaled by the ratio of hip heights. Other bones keep their own lengths.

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
