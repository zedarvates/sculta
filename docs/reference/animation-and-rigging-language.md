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
| Shape keys | shape_key and morph_curve | morph targets + weights animation |
| Armature and bones | armature("rig", bones=[...]) and joint F-curves | skeleton nodes + skin |
| Vertex groups / skin weights | vertex_group(part, bone, weights=...) / skin(part, "rig") | JOINTS_0 / WEIGHTS_0 + skin |
| NLA / multiple clips | action(...) and nla(...) crossfades | multiple animations |
| Constraints / drivers | ik(...) and limit(...) baked on export, drivers pending | baked animation only; glTF does not carry constraints |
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

## 3. Native armatures, vertex groups and shape keys

Run `sculta eval --strict --scene --no-fs example.sculta` first. Check WT=ok NM=0 B=0 and repeat with `--out example.glb`. MCP uses `eval` with `strict: true`, `scene: true` and a GLB output. Binding validation runs on export. PNG previews show the rest pose.

~~~sculta
scene(fps=24,frame_start=0,frame_end=24)
part=box(1,1,2)
armature("Rig",bones=[("Base","",(0,0,-1)),("Tip","Base",(0,0,0))])
skin("part","Rig",axis="z",range=(0,1))
shape_key("part","Curl",axis="z",delta=(0.2,0,0))
action("Wave",loop=true)
fcurve("Wave","Tip","rotation_euler",keys=[(0,0,0,0),(12,30,0,0),(24,0,0,0)],interp="linear")
morph_curve("Wave","part",keys=[(0,0),(12,1),(24,0)])
~~~

- Declare bones in parent-first order as `(name,parent,head)`. A single root has an empty parent. The head is the joint pivot in absolute Sculta coordinates. Omit the head to reuse an existing group with the same name and hierarchy. Names must resolve uniquely. Animate the bone by its node name using ordinary keyframes and F-curves. The bind pose uses translations only. Inverse bind matrices are exported in metres. A skinned mesh is lifted to a scene root with its positions in bind space. Animate the skeleton instead of the bound mesh.
- For the first two bones of an armature, `skin` accepts a smoothstep ramp over a normalized extent. Supported signed axes are x, y, z, -x, -y, -z. For explicit weights, first declare `vertex_group("part","Base",weights=[...])` for each influencing bone, then `skin("part",armature="Rig")`. Give one number in [0,1] per **exported vertex**, including UV and normal splits. Use the POSITION accessor of an unchanged rigid export to determine the count and order. The exporter normalizes positive weights and rejects empty vertices and more than four influences.
- `shape_key("part","Curl",deltas=[(dx,dy,dz),...],value=0)` uses that same order, in model units. Alternatively use a single transverse delta and a signed axis for a quadratic bend with normal deltas. The base mesh is implicit. Each morph curve starts each tuple with a frame, followed by one weight in [0,1] per target in declaration order. Frames must increase. Curves use linear interpolation and share the action time origin. For a morph-only clip the origin is frame_start.
- Use unique, single-primitive meshes. Import passthrough remains a separate mode. Retargeting, corrective drivers and bone roll are outside this implementation. See `crates/sculta-lang/tests/native_rig.rs` for the executable examples.

### Animation mixing, inverse kinematics and limits

The following excerpt uses Astror’s existing Hover and Flight actions, with frame_start=0 and 24 fps. See [the complete scene](../../examples/compact-benchmarks/astror.sculta) and [executable tests](../../crates/sculta-lang/tests/native_motion.rs).

~~~text
nla("Glide","Hover","Flight",keys=[(0,0),(12,0.3),(24,0.8),(36,0.55),(48,0)],loop=true)
ik("Glide","Wing_R","Tip_R",plane="xz",tip=(0.96,0),bend=-1,keys=[(0,1.69,0.11),(12,1.45,0.78),(24,1.62,0.02),(36,1.47,-0.68),(48,1.69,0.11)])
limit("Glide","Tail","rotation_euler",axis="x",min=-8,max=8)
~~~

Scene GLB export bakes operations in declaration order. The player reads ordinary animation channels. Edit the source to change constraints. Keep at least two strictly increasing integer keys for nla and ik, starting at frame_start and spanning at most 10,000 frames. Validation of the resulting pose and references happens at export.

- **nla** creates a new action. Both sources must have matching targets and channels, including morph curves. Each source runs once over the requested duration, even when source lengths differ. Weight 0 selects the first, 1 selects the second. Interpolation blends local position, Euler angles in degrees, scale and morph weights component by component. Use continuous Euler values across angle wraps. Chain calls to mix more actions. Set matching endpoints yourself for a seamless loop.
- **ik** replaces both rotation tracks in that action. Use an immediate parent and child with fixed segment lengths in xy, xz or yz. The child pivot defines segment one. The two components of tip give the offset from the child pivot to the endpoint at rest. Each key supplies (frame,u,v) in model units relative to the base pivot in its parent axes. The bend sign (+1 or -1) selects a solution. Unreachable or degenerate targets fail export.
- **limit** clamps one axis (x, y or z) of an existing local location, rotation_euler or scale track. A later limit on an IK joint may move the endpoint away from the requested target. All three operations sample integer frames with linear output. Between samples, playback interpolation can differ from a continuous solver.

### Spatial chains and multiple NLA layers

The [five-action Astror scene](../../examples/compact-benchmarks/astror.sculta) adds a wrist to each wing. This example assumes frame_start=0 and the armature and clips in that scene.

~~~text
nla("Bank",layers=["Hover","Flight","Strike"],keys=[(0,0.8,0.2,0),(12,0.3,0.55,0.15),(24,0.15,0.4,0.45),(36,0.25,0.65,0.1),(48,0.8,0.2,0)],loop=true)
ik("Bank",chain=["Wing_R","Tip_R","Wrist_R"],tip=(0.62,0,0),pole=(0,-0.2,1),keys=[(0,1.66,0,0.11),(12,1.46,0.29,0.69),(24,1.54,0.38,0.07),(36,1.51,-0.25,-0.46),(48,1.66,0,0.11)])
~~~

- **layers** lists 2 to 16 distinct actions with matching transform and shape tracks. Each key supplies one influence per action, from 0 to 1 with a positive sum. Influences are interpolated then normalized per frame. The duration maps each layer over its complete time range. The result is a single blended clip. Use continuous Euler values for turns. Additive layers, bone masks and arbitrary strip offsets are outside this mode.
- **chain** lists 2 to 64 consecutive bones from root to last joint. The rest offset from the last pivot to the endpoint is tip. Each target is (frame,x,y,z) in model units relative to the root pivot in parent axes. The nonzero pole direction selects the bend side. The plane through the target and pole changes as the target moves. Avoid parallel target and pole vectors. The solver preserves link lengths and rejects unreachable positions, zero reach, singular folds and animated changes of length. It replaces the listed rotation tracks with local XYZ Euler samples, exported as quaternions. There is no separate twist or end-orientation goal.
- Use explicit vertex groups to distribute skin weights across additional joints. The automatic ramp uses the first two. Astror attaches the outer plumes to each wrist. See [the four-link forward check and three-source blend tests](../../crates/sculta-lang/tests/native_spatial.rs).

## 4. Validation target

A Blender- or 3DGen Studio-authored asset should be usable in two directions:

1. Import / transport: load_scene() + scene export keeps skeletons, weights, morphs and animations (Phase 1, done).
2. Authoring: author the same concepts in Sculta-Pipe (timeline, actions, joints, skin weights and shape keys), export GLB, and verify in Godot/Blender that nodes, skins, morph targets and animation clips match.

Reference tests: crates/sculta-lang/tests/animation_actions.rs and crates/sculta-core/tests/gltf_rig_roundtrip.rs.
