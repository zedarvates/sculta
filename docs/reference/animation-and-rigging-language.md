# Sculta animation and model language — Blender-inspired

Sculta takes Blender's user-facing vocabulary and data model as the reference for modeling and animation, while keeping Sculta-Pipe's declarative syntax (function calls, lists, tuples, no Python blocks) and Sculta's conventions (Z-up, degrees for rotations).

## 1. Concept mapping

| Blender concept | Sculta language | glTF 2.0 export |
| --- | --- | --- |
| Scene frame rate and range | scene(fps=24, frame_start=1, frame_end=48) or scene(fps=30, frame_range=(0, 30)) | Animation times = (frame - origin) / fps |
| Object / mesh | hero = box(1, 1, 1) | named node + mesh |
| Modifier stack | pipe ops: bevel, subsurf, solidify, array/pattern, mirror, boolean | applied geometry |
| Material | pipe op mat(...) | PBR material |
| Action | action("Idle", loop=true) | glTF animation with extras.loop |
| F-Curve channel | keyframe(action, target, "location"|"rotation_euler"|"scale", frame, value=(x,y,z), interp=...) | animation channel + sampler |
| Keyframes / handles | interp: "constant" (STEP), "linear" (LINEAR), "bezier" (baked smooth) | glTF channels |
| Collection / parent | group("path") and inst(...) | named parent nodes / instances |
| Shape keys | planned: shape_key(part, name, deltas=..., value=...) and keyframe on key_blocks["name"].value | morph targets + weights animation |
| Armature and bones | planned: armature("rig", bones=[...]) and bone(...) / pose_bone(...) | skeleton nodes + skin |
| Vertex groups / skin weights | planned: vertex_group(part, bone, weights=...) / skin(part, "rig") | JOINTS_0 / WEIGHTS_0 + skin |
| NLA / multiple clips | multiple action(...) calls, one glTF animation per action | multiple animations |
| Constraints / drivers | planned (bake to keyframes on export) | baked animation only; glTF does not carry constraints |
| Cameras and lights | not supported by Sculta core; use a downstream renderer | not exported |

Rotations in rotation_euler are in degrees for consistency with Sculta's rot(rx, ry, rz). Blender's Python API uses radians; UI values are degrees. Conversion uses XYZ Euler order in Sculta Z-up, then the glTF Y-up basis change.

## 2. Implemented in v0.4.8-dev (Phase 1 + Phase 2a)

### Timeline

~~~sculta
scene(fps=24, frame_start=1, frame_end=48)
~~~

- fps must be in (0, 240].
- frame_end must be greater than frame_start. Both bounds must have magnitude below 2^53 so consecutive integer frames remain distinct.
- scene(...) is a scene-wide setting, like Blender's render output frame rate/range.

### Actions and keyframes

~~~sculta
scene(fps=24, frame_start=1, frame_end=25)
hero = box(1, 1, 1)

action("Idle", loop=true)
keyframe("Idle", "hero", "location", frame=1, value=(0, 0, 0), interp="linear")
keyframe("Idle", "hero", "location", frame=25, value=(0, 0, 2), interp="linear")
keyframe("Idle", "hero", "rotation_euler", frame=1, value=(0, 0, 0), interp="bezier")
keyframe("Idle", "hero", "rotation_euler", frame=13, value=(0, 0, 180))
keyframe("Idle", "hero", "rotation_euler", frame=25, value=(0, 0, 360))
~~~

Bulk F-Curve form:

~~~sculta
action("Jump")
fcurve("Jump", "hero", "location", keys=[(0, 0,0,0), (15, 0,0,3), (30, 0,0,0)], interp="bezier")
fcurve("Jump", "hero", "scale", keys=[(0, 1,1,1), (15, 2,2,2), (30, 1,1,1)], interp="constant")
~~~

Semantics:

- target is the exported node/part name (a mesh part or group node). Missing targets produce a clear export error; nothing is silently dropped.
- location is a translation delta from the part/node base transform, in model units (scaled to metres in glTF).
- rotation_euler is an XYZ Euler triple in degrees, converted to a unit glTF quaternion around the node origin and composed with any base rotation.
- scale multiplies the part/node base scale.
- A key controls the segment that follows it. The last key never changes the preceding segment. Constant curves use STEP. Linear curves use LINEAR and keep the authored key times. Large Euler turns get extra samples before quaternion conversion so they retain their direction and revolutions.
- Bezier and mixed curves use LINEAR with samples at authored keys and scene frames. Ranges longer than 4,000 frames use a coarser integer stride. Export rejects rotations requiring more than 4,000 additional samples per curve, non-finite float32 values and times that cease to increase after float32 conversion.
- loop=true writes extras.loop=true on the glTF animation so game engines/importers can mark or replay it as looping. glTF itself has no loop flag.
- Multiple actions are exported as multiple named glTF animations.
- Actions are authored in the scene and require a scene export (CLI --scene or MCP/DSL export(..., scene: true)); single-part export intentionally ignores them.

### Playback in Blender

Use `--scene` or `scene: true` for an animated `.blend`. The bridge sets the scene frame rate and inclusive playback range, then saves the file at the first frame. A range of 10–70 with keys at 20 and 50 retains both holds. Blender requires non-negative integer playback bounds within its supported range. The bridge reports an error for unrepresentable bounds.

Scene GLBs record the frame rate and bounds in `asset.extras.sculta_timeline` for animated scenes and non-default timelines. Each authored animation stores its time origin in `extras.sculta_origin_frame`. The Blender bridge uses these values to restore absolute key positions from glTF seconds.

Run `npm run test:blend` from the checkout to export and reopen playback fixtures with Blender. Set `BLENDER_BIN` to the executable if it is outside the search path.

Implementation: crates/sculta-core/src/animation.rs, Scene timeline/action methods in scene.rs, DSL builtins in crates/sculta-lang/src/pipeline.rs, tests in crates/sculta-lang/tests/animation_actions.rs.

### Phase 1 GLB rig passthrough (already shipped)

A GLB with skins, JOINTS_0/WEIGHTS_0, morph targets or animations imported through load_scene() keeps its source document. Untouched imports return byte-identical data. New static parts join the active scene. Import requires metres and matching axes. Export refuses changes to imported groups or their pivots, geometry edits and additional authored actions.

## 3. Planned Blender-inspired extensions (Phase 2/3/4)

These names and shapes are the reference proposal for the next Sculta milestones; they are not yet implemented and currently produce an unknown-op error.

### Shape keys / morph targets (Phase 2)

~~~sculta
shape_key("hero", "Basis")
shape_key("hero", "Smile", deltas=[(dx,dy,dz), ...], value=0.0)
# or from another part with the same topology/vertex count
shape_key("hero", "Smile", from=hero_smile, value=0.0)
keyframe("Talk", "hero", "key_blocks[\"Smile\"].value", frame=1, value=(0, 0, 0))
~~~

- Each shape key exports as a glTF morph target (POSITION and optional NORMAL deltas) and default/driver weights.
- key_blocks["Name"].value is a scalar channel; the generic vector keyframe API can store the value in x and ignore y/z for scalar paths, or a dedicated scalar path form can be added.
- The basis mesh stays in POSITION; targets store per-vertex deltas matching PolyMesh vertex order.

### Armature, bones and vertex groups (Phase 3)

~~~sculta
armature("rig", bones=[
  ("Root", (0, 0, 0), (0, 0, 1), ""),
  ("Spine", (0, 0, 1), (0, 0, 2), "Root"),
  ("Head", (0, 0, 2), (0, 0, 2.4), "Spine"),
])

# Per-vertex weights (verbatim list) or a semantic selector + painted weights
vertex_group("hero", "Spine", weights=[(1.0, 0.0), ...])
vertex_group("hero", "Head", weights=[...])
skin("hero", armature="rig")

action("Walk")
keyframe("Walk", "rig", "pose.bones[\"Spine\"].rotation_euler", frame=1, value=(0, 0, 0))
keyframe("Walk", "rig", "pose.bones[\"Spine\"].rotation_euler", frame=13, value=(15, 0, 0))
keyframe("Walk", "rig", "pose.bones[\"Spine\"].location", frame=13, value=(0, 0, 0.1))
~~~

- armature("rig", ...) emits named skeleton nodes with local head/tail/parent transforms.
- vertex_group maps to skin weights; skin("hero", "rig") emits skin.joints, inverseBindMatrices, JOINTS_0/WEIGHTS_0.
- Bone pose paths use Blender-style pose.bones["Name"].location / rotation_euler / rotation_quaternion / scale. They are sampled into glTF TRS channels targeting the joint nodes.
- A part can be skinned to one armature; influence normalization and 4 influences per vertex are validated on export.
- Alternative route until native skinning is complete: author the armature in Blender, Godot or 3DGen Studio and transport the rigged GLB through Phase 1 passthrough.

### Model-level naming and collections

Existing Sculta pipes already cover Blender-like modifiers (bevel, subsurf, solidify, mirror, array, boolean, decimate, remesh). Future alignment adds:

- collection("props") / group("props/sub") aliases for scene organization (group(path) is already available).
- vertex_group(...) for naming selections reused by both skinning and mask-style modifiers.
- shape_key(...) for morph targets.

### NLA and constraints (later)

- nla(action="Idle", start=1, end=25, repeat=3) to compose clips without baking manually.
- Constraints/drivers are Blender authoring tools; glTF does not carry them, so Sculta should bake them into keyframes at export.

## 4. Validation target

A Blender- or 3DGen Studio-authored asset should be usable in two directions:

1. Import / transport: load_scene() + scene export keeps skeletons, weights, morphs and animations (Phase 1, done).
2. Authoring: author the same concepts in Sculta-Pipe (timeline/action/keyframes now; shape keys and armature/weights next), export GLB, and verify in Godot/Blender that nodes, skins, morph targets and animation clips match.

Reference tests: crates/sculta-lang/tests/animation_actions.rs and crates/sculta-core/tests/gltf_rig_roundtrip.rs.
