# Sculta language scope — complete surface (v0.4.8-dev)

This is the authoritative overview of what the Sculta language exposes today. Status labels: **[implemented]** = executable and tested in v0.4.8-dev; **[planned]** = specified vocabulary for upcoming phases, not yet executable.

The same document is embedded in the binary and printed by sculta spec --all (and MCP inspect topic "all").

## 1. Dialects

| Dialect | CLI selector | Status | Scope |
| --- | --- | --- | --- |
| Sculta-Pipe | --dialect pipe (default) | implemented | Full declarative modeling, scene, import/export, inspection and animation language. |
| Sculta-DSL compact | --dialect compact | implemented | Line-oriented geometry subset: new/add/sub/int, modifiers and state commands. No animation or expression macros. |

The GBNF grammar for constrained decoding is available with sculta spec --gbnf (grammar/sculta_pipe.gbnf).

## 2. Sculta-Pipe syntax and expressions [implemented]

- Statements: name = expr (named part when the value is a mesh, scalar otherwise) or bare expr/op calls.
- Pipelines: expr | op(args) | op(args); a newline followed by | continues the same pipeline.
- Comments: # to end of line. Quoted # stays text. // is floor division (not a comment).
- Literals and structures: numbers, strings, tuples (a, b, c), lists [a, b, ...], nested lists, booleans.
- Variables: scalar variables persist across stateful MCP evals; _-prefixed mesh variables stay local to the script and are excluded from scene.parts and scene exports.
- Macros: def name(p1, p2=default) = expr (nested up to 16 calls, up to 2048 macro calls per eval).
- List comprehensions: [expr for i in range(n)], [expr for i in range(a, b, step)], [expr for x in xs], [expr for (x, z) in pairs] (up to 512 range items, 8192 comprehension steps per eval).
- List operations: list + list (concatenation); piping a mesh list pipes its union; add/cut/union([...]) batch boolean forms.
- String joining: "tile_" + i joins strings and numbers (parenthesize arithmetic).
- Arithmetic: + - * / // % and unary +/- with standard precedence; a zero result is normalized to 0; non-finite results are errors.
- Built-in maths: sqrt, sin, cos, tan, asin, acos, atan, atan2, abs, deg, rad, floor, ceil, round, min, max, clamp, pow, rand, len, sum, pi.
  - min/max accept two or more numbers; bare min/max remain selector keywords (for example align(z, min, 0)).
  - rand(i, seed=0) is a deterministic SplitMix64 value in [0, 1) for whole-number arguments.
  - len(xs) counts list items or Unicode scalar values; sum(xs) adds a numeric list.
- Del/undo/state: del("name") / remove(...), checkpoint("tag"), rollback("tag"), undo().
- Limits: 4096 statements per eval (1024 on sculta-server), parse depth 128, 512 placements per primitive/at list, 512 placed tools per boolean batch.
- Transactional evaluation: any error or strict manifold failure rolls back geometry, scalar variables, units, timeline/actions and history.

### Reactive recipes

Start a fresh Sculta-Pipe session. Evaluate this complete recipe once.

~~~text
reactive(height=1.8, width=2)
top=height+0.25
base=box(width,1,0.2)
column=cyl(0.1,height,z0=0)
roof=box(width,1,0.1,z0=top)
clearance(column,roof)
~~~

In subsequent eval calls on the same scene use one statement per call. Try update(height=2.4), graph(), then update(height=3.6,width=3). Export with scene=true. A separate CLI process starts a fresh scene. Use MCP or the native Scene API for incremental evaluation.

The header takes finite numeric literals. Every output name must be unique. Place dependencies before consumers. Ordered assignments, def macros, named inst calls and clearance or section queries are supported. Use identifiers as references and literal instance names. Use distinct names for local variables and parameters. The scanner follows identifiers conservatively, so shadowed names can cause extra work or a forward-reference error. Avoid state-changing commands, imports and animation declarations in recipes.

The scene retains source and current scalar values. Each edit rebuilds the dependency graph from tokens, evaluates affected nodes once and rematerializes their local helpers. Clean scene meshes retain their storage. Instance sets are replaced by name. The recomputed note counts selected public statements and queries, excluding local helpers and definitions. Unchanged parameter values trigger no geometry work. A failed edit rolls back the transaction. Use tx for undo and checkpoints, reset before changing the recipe. Regular scripts retain their existing semantics. See [the bridge](../../examples/compact-benchmarks/bridge.sculta).

## 3. Primitives and inputs [implemented]

Common placement arguments on primitives: at=(x,y,z) or at=[(x,y,z), ...], z0=Z, rot=(rx, ry, rz) in degrees, center=; cylinders accept axis=x|y|z and segs.

| Primitive (aliases) | Signature / role |
| --- | --- |
| box | box(sx, sy, sz, at=, z0=, rot=) — centered unless at/z0 given |
| cyl (cylinder, prism) | cyl(r, h, segs=32, axis=z, at=, z0=, rot=); segs=6 puts vertices at k*60 degrees |
| cone (frustum) | cone(r0, r1, h, segs=32, ...) — frustum or cone when r1=0 |
| sphere | sphere(r, segs=32, rings=) — watertight polyhedral UV sphere |
| icosphere | icosphere(r, subdiv=1) — watertight subdivided icosahedron, subdiv 0..5 |
| torus | torus(R, r, segs=32, rings=) |
| revolve | revolve([(r, z), ...], segs=32) — lathe around Z; repeat first point for a ring |
| arc_tube | arc_tube(center=, rx=, rz=, start=-90, end=90, r=0.08) — XZ elliptical arc tube |
| tube | tube([(x,y,z), ...], r=0.08) — circular tube along polyline or bezier()/nurbs() path |
| extrude2d | extrude2d([(x,y), ...], z0, z1, holes=[[...], ...]) — polygon extrusion with optional holes |
| pipe (hollow_cyl) | pipe(ro, ri, h) — hollow cylinder |
| loft | loft([(z, [(x,y), ...]), ...], t=0, segs=24, thickness/t, align, exact=true|false) — loft between profiles |
| sheet | sheet([[(x,y,z), ...], ...], t=0.02, closed=false, wrap_u=false) — thin periodic surface sheet |
| thread (helix) | thread(r0, r1, pitch, turns) — helical screw thread solid |
| sweep | sweep(profile2d, path3d, scale_end=1.0, twist=0.0, closed=false) — rail sweep with taper/twist |
| text3d (text) | text3d("TEXT", height=0.5, depth=0.1) — extruded vector text |
| gear | gear(z, module=1.0, h=1.0, pressure_angle=20, bore=0) — involute spur gear, tooth 0 on +X |
| bezier | bezier(points, segs=24) -> 3D path list for tube/sweep/deform("curve") |
| nurbs (bspline) | nurbs(points, degree=3, segs=32, weights=) -> clamped Cox-de Boor NURBS path |
| load / import | load("path.glb|obj|stl", yup=, rot=, at=, ...) — import external mesh |
| load_scene | load_scene("path.glb", yup=, frames=) — import named scene parts/groups |
| load_solid | load_solid("path.glb", yup=) — import closed solid |

## 4. Pipe operators [implemented]

Pipe operators apply to a mesh: part = prim(...) | op(...) | op(...). Positional forms and keyword arguments are both accepted; unknown keywords are rejected with suggestions.

| Category | Operators and roles |
| --- | --- |
| Booleans | add(b, at=), union(b, at=), cut(b, at=), sub(b, at=), diff(b, at=), intersect(b); at accepts one point or a list |
| Patterns and symmetry | mirror(x|y|z, union=), array(n, step, union=) / pattern_linear(n, step), radial(n, r=, axis=z) / pattern_radial(...) |
| Topology modifiers | bevel(edges, w, segs=1), shell(t, open_top=true), solidify(t, offset=-1.0, open_top=false), extrude(faces, d), inset(faces, amt, depth=0), subsurf(levels=1, crease=false) / subdiv(...) |
| Transforms and placement | move(dx,dy,dz) / translate, rot(rx,ry,rz) / rotate (degrees), scale(sx,sy,sz), align(x|y|z, min|center|max, val), align_z0(z), on(base, gap=0) / place_on |
| Materials and colors | mat(name, color=(r,g,b[,a]), metallic=, roughness=, alpha=, emissive=, emissive_strength=, transmission=, ior=, double_sided=, faces=) / material(...), color(r,g,b[,a], alpha=, faces=) |
| Deformation | deform("bend"|"twist"|"taper", axis=x|y|z, angle=, factor=, subdivs=), deform("curve", path=, axis=), deform("lattice", corners=[8 points]) |
| UV, normals, vertex colors | unwrap(angle=45, margin=0.01) / uv(...), tangents(mode="mikk"|"radial", origin=, axis=), smooth(angle=35, weighted=true), flat(), vcolor(color=, low=, high=, axis=, sun=, shadow=, ambient=, steps=, ao=, faces=, multiply=) / bake_color(...) |
| Mesh processing | remesh(voxel_size=0.0), bisect(normal=(0,0,1), offset=0.0, clear_inner=false), decimate(ratio=0.5, faces=) / lod(...) |
| Scene and export nodes | pivot("origin"|"center"|"base") or pivot((x,y,z)), group("parent/child", pivot=), decal_anchor(name, size=, at=, normal=, up=, mode=) / anchor(...) |

### Selectors [implemented]

- Edge selectors (bevel): vertical, horizontal, top_rim, bottom_rim, outer_rim, sharp, sharp:<deg>, boundary, seam, between(a,b), all.
- Face selectors (extrude, inset, mat, vcolor): top, bottom, front, back, left, right, sides, all.
- Placement selectors: x|y|z, min|center|max, unit direction axes x|y|z.

## 5. Scene statements, queries and instancing [implemented]

- units("m|cm|mm|um|in|ft") / unit(...) — set scene model unit (aliases accepted; see unit table in language-and-formats.md).
- Bare pivot("origin"|"center"|"base") — default export pivot for all parts; bare smooth(angle=35) / flat() — default smoothing for parts that never called smooth/flat.
- group("parent/child", ["a", "b"], pivot=...) or part | group(path) — nested glTF parent nodes; pivot can be "origin", "center", "base" or (x,y,z).
- inst(proto, at=(x,y,z)|[(...)], rot=, scale=, group=, name=) / instance(...) — lightweight shared-Arc mesh instances; each instance becomes a named scene node.
- clearance(a, b) — 3D clearance/overlap/contact report between two parts.
- section(part, z) — planar cross-section loops/area/perimeter at Z.
- features(part) / facts(part) — compiled CAD facts: planes, bores/bosses, symmetry, wall thickness (min/p01/median).
- load(), import(), load_scene(), load_solid() — external mesh/scene loading (see formats).
- checkpoint(tag), rollback(tag), undo(), del(name) / remove(name).
- _local meshes are excluded from scene.parts; del removes named parts and their instances.

## 6. Animation language (Blender-inspired) [implemented, Phase 2a]

| Entry | Form | Meaning |
| --- | --- | --- |
| scene / timeline | scene(fps=24, frame_start=1, frame_end=48) or scene(fps=30, frame_range=(0, 30)) | Scene timeline. fps in (0, 240], frame_end > frame_start. |
| action | action("Idle", loop=true) | Create/get a named animation clip; multiple actions export as multiple glTF animations. extras.loop=true when loop=true. |
| keyframe | keyframe(action, target, "location"|"rotation_euler"|"scale", frame, value=(x,y,z), interp="bezier") | Add/replace one keyframe on an F-curve. Default interp is bezier. |
| fcurve | fcurve(action, target, path, keys=[(frame,x,y,z), ...], interp="bezier") | Bulk-replace an F-curve; keys may also use (frame, (x,y,z)). |

Semantics:

- target is the exported node/part name (not a Sculta expression); group/instance nodes are valid if named/exported. Missing or ambiguous targets produce a clear export error.
- location = translation delta from the node base transform, in model units, scaled to metres on GLB export.
- rotation_euler = XYZ Euler in degrees (Sculta rot() convention), converted to unit glTF quaternion in Y-up space, composed with base rotation. glTF rotation output is VEC4 [x,y,z,w].
- scale = multiplies base scale; glTF output is VEC3.
- Each key controls its outgoing segment. Constant curves use STEP. Linear curves use LINEAR with extra samples for large Euler turns. Bezier and mixed curves use LINEAR with key times and integer frame samples (coarser stride above 4,000 frames). All channels in an action share the time origin min(frame_start, earliest key).
- Timeline bounds must have magnitude below 2^53. Export requires finite float32 values and strictly increasing float32 times. Each curve can add up to 4,000 angular samples to preserve rotations.
- Export requires a scene export (CLI --scene or MCP/DSL export(..., scene: true)); single-part export ignores actions.
- Currently authored actions are refused with a clear error when a rigged GLB passthrough source is active.
- Full Blender mapping and planned phases: docs/reference/animation-and-rigging-language.md.

### GLB rig passthrough (Phase 1) [implemented]

A GLB loaded with load_scene() that contains skins, JOINTS_0/WEIGHTS_0, morph targets or animations keeps its source glTF document:

- untouched imported parts -> exported scene GLB is the exact source bytes;
- new static Sculta parts -> appended to the active scene preserving skeletons, skin weights, morph targets and animations;
- modifying/removing an imported rigged part, changing units/Y-up/pivot or using explicit inst() -> explicit "rigged GLB passthrough" error;
- load() single-mesh import still drops those attributes; single-part export does not carry rig data.

## 7. Sculta-DSL compact subset [implemented]

Line-oriented geometry-only dialect selected with --dialect compact. It has no expressions, macros, materials, queries, animation or scene instances.

~~~text
stmt := 'new' ID prim | ('add'|'sub'|'int') ID (ID|prim) ['@' x y z ...] | mod | tx
prim := box | cyl | cone | sph | ico | tor | rev | arc | tube | ext2
mod  := bev | shl | ext | ins | subdiv | mov | rot | scl | mir | z0
tx   := del | ckpt | rb | undo | units
~~~

Full compact EBNF is printed by sculta spec --dialect compact.

## 8. Progressive specification topics [implemented]

Loaded on demand with sculta spec --topic <name>, GET /spec?topic=<name>, inspect(topic=...) over MCP, or JS/HTTP equivalents:

| Topic | Aliases | Covers |
| --- | --- | --- |
| deform | deform | solidify, deform bend/twist/taper/curve/lattice |
| curves | curves | bezier, nurbs, extrude2d holes, sweep |
| uv | uv, normals | smooth/flat, unwrap, tangents, vcolor, decimate |
| remesh | remesh | remesh, bisect, load, features |
| scene | scene | groups, inst, decal_anchor, pivots, scene export rules |
| animation | animation | timeline/actions/keyframes/fcurves and current rig limitations |
| all | all, scope | This complete language scope document |

## 9. Formats and interfaces [implemented]

- Import: .glb (geometry, PBR factors, base-color/emissive textures, UV0/COLOR_0; load_scene keeps rig passthrough), .obj (v/f), .stl (ASCII/binary).
- Export: .glb (glTF 2.0 Y-up, PBR, UVs, materials, scene hierarchy, authored animations, rig passthrough), .step/.stp AP214, .3mf, .stl, .obj, .svg blueprint, .png studio preview, .blend via optional local Blender bridge.
- Not supported directly: .fbx, cameras and lights in core, .blend import.
- CLI commands: eval, lint, render, draw, inspect, spec, version (help subcommands available). --scene exports/renders all named parts; --strict is the default.
- MCP server tools: eval, inspect, tx, export (stdio JSON-RPC 2.0). inspect supports part, lint, topic (including animation and all).
- JS/TS/WASM and HTTP sculta-server expose the same dialect, spec/topic, and export entry points.

## 10. Native rigging and morph animation

Armature, vertex_group, skin, shape_key and morph_curve author skeletons, normalized weights and morph channels for scene GLB export. Use lowercase operation names. See [native examples and limits](animation-and-rigging-language.md). Use nla for two-action crossfades or 2–16 synchronized layers, ik for two planar bones or 2–64 connected bones with a 3D target and pole and limit for axis bounds. Export bakes the results into ordinary GLB clips. Drivers and collection aliases remain future work.
