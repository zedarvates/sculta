//! Native Sculta-Pipe deformation data. Mesh weights and deltas use exported
//! vertex order (including normal/UV splits). Bind space is world space.
use crate::{
    gltf_passthrough::{encode_glb, parse_glb},
    Action, SceneTimeline,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, String>;
type Point = [f64; 3];

#[derive(Debug, Clone)]
pub struct Bone {
    pub name: String,
    pub parent: String,
    pub head: Option<Point>,
}

#[derive(Debug, Clone)]
pub enum RigOp {
    Motion(crate::motion::Motion),
    Armature(String, Vec<Bone>),
    Group(String, String, Vec<f64>),
    Skin(String, String, Option<(String, f64, f64)>),
    Shape(String, String, Vec<Point>, Option<String>, f64),
    Curve(String, String, Vec<Vec<f64>>),
}

fn axis(s: &str, yup: bool) -> Result<(usize, f64)> {
    let sign = if s.starts_with('-') { -1. } else { 1. };
    match (s.strip_prefix('-').unwrap_or(s), yup) {
        ("x", _) => Ok((0, sign)),
        ("y", false) => Ok((1, sign)),
        ("z", false) => Ok((2, sign)),
        ("y", true) => Ok((2, -sign)),
        ("z", true) => Ok((1, sign)),
        _ => Err("axis must be x/y/z or -x/-y/-z".into()),
    }
}

impl RigOp {
    pub fn validate(&self) -> Result<()> {
        let unit = |x: &f64| (0.0..=1.0).contains(x);
        let id = |s: &String| !s.trim().is_empty() && s.len() <= 128;
        let good = match self {
            Self::Motion(op) => return op.validate(),
            Self::Armature(n, b) => {
                id(n)
                    && !b.is_empty()
                    && b.len() <= 65535
                    && b.iter()
                        .all(|v| id(&v.name) && v.head.iter().flatten().all(|x| x.is_finite()))
            }
            Self::Group(p, n, w) => id(p) && id(n) && !w.is_empty() && w.iter().all(unit),
            Self::Skin(p, n, a) => {
                id(p)
                    && id(n)
                    && match a {
                        Some((s, l, h)) => axis(s, false).is_ok() && unit(l) && unit(h) && l < h,
                        None => true,
                    }
            }
            Self::Shape(p, n, d, a, v) => {
                id(p)
                    && id(n)
                    && unit(v)
                    && !d.is_empty()
                    && d.iter().flatten().all(|x| x.is_finite())
                    && match a {
                        Some(s) => d.len() == 1 && axis(s, false).is_ok(),
                        None => true,
                    }
            }
            Self::Curve(n, p, rows) => {
                id(p)
                    && id(n)
                    && !rows.is_empty()
                    && rows
                        .iter()
                        .all(|r| r.len() > 1 && r[0].is_finite() && r[1..].iter().all(unit))
                    && rows.windows(2).all(|r| r[0][0] < r[1][0])
            }
        };
        if good {
            Ok(())
        } else {
            Err("invalid rig arguments, weights, axis or key order".into())
        }
    }
}

fn index(v: &Value) -> Result<usize> {
    v.as_u64()
        .map(|n| n as usize)
        .ok_or("missing GLB index".into())
}
fn list(v: &mut Value) -> Result<&mut Vec<Value>> {
    if v.is_null() {
        *v = json!([])
    }
    v.as_array_mut().ok_or("expected GLB array".into())
}
fn node(doc: &Value, name: &str) -> Result<usize> {
    let mut ids = doc["nodes"]
        .as_array()
        .ok_or("nodes")?
        .iter()
        .enumerate()
        .filter(|(_, n)| n["name"] == name);
    let (i, _) = ids.next().ok_or_else(|| format!("unknown node {name}"))?;
    if ids.next().is_some() {
        return Err(format!("ambiguous node {name}"));
    }
    Ok(i)
}
fn world(doc: &Value, parents: &BTreeMap<usize, usize>, mut i: usize) -> Result<Point> {
    let mut out = [0.; 3];
    for _ in 0..=parents.len() {
        let n = &doc["nodes"][i];
        if ["matrix", "rotation", "scale"]
            .iter()
            .any(|k| n.get(*k).is_some())
        {
            return Err("rig requires translation-only rest transforms".into());
        }
        for (j, v) in out.iter_mut().enumerate() {
            *v += n["translation"][j].as_f64().unwrap_or(0.);
        }
        match parents.get(&i) {
            Some(&p) => i = p,
            None => return Ok(out),
        }
    }
    Err("cyclic skeleton".into())
}
fn read3(d: &Value, b: &[u8], id: usize) -> Result<Vec<Point>> {
    let a = &d["accessors"][id];
    let v = &d["bufferViews"][index(&a["bufferView"])?];
    if a["type"] != "VEC3" || a["componentType"] != 5126 || v.get("byteStride").is_some() {
        return Err("rig requires float VEC3".into());
    }
    let start =
        (v["byteOffset"].as_u64().unwrap_or(0) + a["byteOffset"].as_u64().unwrap_or(0)) as usize;
    let end = start + index(&a["count"])? * 12;
    Ok(b.get(start..end)
        .ok_or("short GLB buffer")?
        .chunks_exact(12)
        .map(|p| {
            std::array::from_fn(|j| {
                f32::from_le_bytes(p[4 * j..4 * j + 4].try_into().expect("four bytes")) as f64
            })
        })
        .collect())
}
fn append<const N: usize>(
    d: &mut Value,
    b: &mut Vec<u8>,
    rows: &[[f64; N]],
    joints: bool,
    bounds: bool,
) -> Result<usize> {
    let start = b.len();
    let mut lo = [f32::INFINITY; N];
    let mut hi = [f32::NEG_INFINITY; N];
    for row in rows {
        for (j, &v) in row.iter().enumerate() {
            let x = v as f32;
            if !x.is_finite() {
                return Err("non-finite rig value".into());
            }
            if joints {
                b.extend((v as u16).to_le_bytes())
            } else {
                b.extend(x.to_le_bytes())
            }
            lo[j] = lo[j].min(x);
            hi[j] = hi[j].max(x);
        }
    }
    let views = list(&mut d["bufferViews"])?;
    let vi = views.len();
    views.push(json!({"buffer":0,"byteOffset":start,"byteLength":b.len()-start}));
    if matches!(N, 3 | 4) {
        views[vi]["target"] = json!(34962);
    }
    let ty = match N {
        1 => "SCALAR",
        3 => "VEC3",
        4 => "VEC4",
        16 => "MAT4",
        _ => return Err("rig width".into()),
    };
    let mut a = json!({"bufferView":vi,"type":ty,"componentType":if joints{5123}else{5126},"count":rows.len()});
    if bounds {
        a["min"] = json!(&lo[..]);
        a["max"] = json!(&hi[..])
    }
    let accessors = list(&mut d["accessors"])?;
    accessors.push(a);
    Ok(accessors.len() - 1)
}

fn span(points: &[Point], k: usize, sign: f64) -> Result<(Vec<f64>, f64)> {
    let xs: Vec<_> = points.iter().map(|v| v[k] * sign).collect();
    let min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let len = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max) - min;
    if len <= 1e-12 {
        return Err("zero length deformation axis".into());
    }
    Ok((xs.iter().map(|x| (x - min) / len).collect(), len))
}

pub(crate) fn export(
    bytes: &[u8],
    ops: &[RigOp],
    actions: &[Action],
    timeline: SceneTimeline,
    yup: bool,
    unit: crate::units::Unit,
) -> Result<Vec<u8>> {
    use RigOp::*;
    let m = unit.meters_per_unit();
    let coords = |[x, y, z]: Point| {
        if yup {
            [x * m, z * m, -y * m]
        } else {
            [x * m, y * m, z * m]
        }
    };
    let (mut d, mut b) = parse_glb(bytes)?;
    let scene = index(&d["scene"])?;
    let mut parents = BTreeMap::new();
    for (i, n) in d["nodes"].as_array().ok_or("nodes")?.iter().enumerate() {
        for child in n["children"].as_array().into_iter().flatten() {
            parents.insert(index(child)?, i);
        }
    }
    let mut rigs = BTreeMap::new();
    let mut bone_names = BTreeSet::new();
    for op in ops {
        if let Armature(label, bones) = op {
            let mut ids = BTreeMap::new();
            let mut joints = Vec::new();
            let mut inv = Vec::new();
            for bone in bones {
                let parent = if bone.parent.is_empty() {
                    None
                } else {
                    Some(
                        *ids.get(&bone.parent)
                            .ok_or("bone parent must precede child")?,
                    )
                };
                if !bone_names.insert(&bone.name) || parent.is_none() && !joints.is_empty() {
                    return Err("duplicate bone or multiple roots".into());
                }
                let i = if let Some(head) = bone.head {
                    if d["nodes"]
                        .as_array()
                        .ok_or("nodes")?
                        .iter()
                        .any(|n| n["name"] == bone.name)
                    {
                        return Err("bone name already in scene".into());
                    }
                    let mut pos = coords(head);
                    if let Some(p) = parent {
                        for (v, t) in pos.iter_mut().zip(world(&d, &parents, p)?) {
                            *v -= t
                        }
                    }
                    let nodes = list(&mut d["nodes"])?;
                    let i = nodes.len();
                    nodes.push(json!({"name":bone.name,"translation":pos}));
                    if let Some(p) = parent {
                        list(&mut d["nodes"][p]["children"])?.push(json!(i));
                        parents.insert(i, p);
                    } else {
                        list(&mut d["scenes"][scene]["nodes"])?.push(json!(i));
                    }
                    i
                } else {
                    let i = node(&d, &bone.name)?;
                    if d["nodes"][i].get("mesh").is_some()
                        || parent.is_some() && parents.get(&i).copied() != parent
                    {
                        return Err("expected matching group hierarchy".into());
                    }
                    i
                };
                ids.insert(bone.name.clone(), i);
                joints.push(i);
                let [x, y, z] = world(&d, &parents, i)?;
                inv.push([
                    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., -x, -y, -z, 1.,
                ]);
            }
            let mat = append(&mut d, &mut b, &inv, false, false)?;
            let skins = list(&mut d["skins"])?;
            let id = skins.len();
            skins.push(json!({"name":label,"joints":joints,"skeleton":joints[0],"inverseBindMatrices":mat}));
            if rigs.insert(label, (id, bones)).is_some() {
                return Err("duplicate armature".into());
            }
        }
    }
    let mut bound = BTreeSet::new();
    let mut groups = BTreeMap::new();
    for op in ops {
        if let Group(p, n, w) = op {
            if groups.insert((p, n), w).is_some() {
                return Err("duplicate vertex_group".into());
            }
        }
    }
    for op in ops {
        let part = match op {
            Skin(p, ..) | Shape(p, ..) => p,
            _ => continue,
        };
        let idx = node(&d, part)?;
        let mesh = index(&d["nodes"][idx]["mesh"])?;
        if d["nodes"]
            .as_array()
            .ok_or("nodes")?
            .iter()
            .filter(|n| n["mesh"] == mesh)
            .count()
            != 1
            || d["meshes"][mesh]["primitives"].as_array().map(Vec::len) != Some(1)
        {
            return Err("rig needs a unique single-primitive mesh".into());
        }
        let attrs = &d["meshes"][mesh]["primitives"][0]["attributes"];
        let pi = index(&attrs["POSITION"])?;
        let points = read3(&d, &b, pi)?;
        if let Skin(_, rig, ramp) = op {
            let (skin, bones) = rigs.get(rig).ok_or("unknown armature")?;
            if !bound.insert(part)
                || actions
                    .iter()
                    .flat_map(|a| &a.curves)
                    .any(|c| &c.target == part)
            {
                return Err(
                    "duplicate skin or animated mesh transform; animate bones instead".into(),
                );
            }
            let mut weights = vec![[0.; 4]; points.len()];
            let mut joints = weights.clone();
            if let Some((s, lo, hi)) = ramp {
                // Ramps span the first two joints. Further links may drive rigid children.
                if bones.len() < 2 {
                    return Err("skin ramp requires at least two joints".into());
                }
                let (k, sign) = axis(s, yup)?;
                for (i, x) in span(&points, k, sign)?.0.iter().enumerate() {
                    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
                    let w = t * t * (3. - 2. * t);
                    weights[i] = [1. - w, w, 0., 0.];
                    if w > 0. {
                        joints[i][1] = 1.;
                    }
                }
            } else {
                for (j, bone) in bones.iter().enumerate() {
                    if let Some(values) = groups.remove(&(part, &bone.name)) {
                        if values.len() != points.len() {
                            return Err(format!(
                                "vertex_group expects {} exported vertices",
                                points.len()
                            ));
                        }
                        for (i, &w) in values.iter().enumerate() {
                            if w > 0. {
                                let slot = weights[i]
                                    .iter()
                                    .position(|v| *v == 0.)
                                    .ok_or("more than four bone influences")?;
                                weights[i][slot] = w;
                                joints[i][slot] = j as f64;
                            }
                        }
                    }
                }
                for row in &mut weights {
                    let sum = row.iter().sum::<f64>();
                    if sum == 0. {
                        return Err("unweighted vertex".into());
                    }
                    for v in row {
                        *v /= sum
                    }
                }
            }
            let pos = world(&d, &parents, idx)?;
            let world_points: Vec<Point> = points
                .iter()
                .map(|p| std::array::from_fn(|j| p[j] + pos[j]))
                .collect();
            // Replace the POSITION block in place. Sculta writes packed float triples.
            let view = index(&d["accessors"][pi]["bufferView"])?;
            let offset = d["bufferViews"][view]["byteOffset"].as_u64().unwrap_or(0) as usize;
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for (i, p) in world_points.iter().enumerate() {
                for k in 0..3 {
                    let x = p[k] as f32;
                    let start = offset + i * 12 + k * 4;
                    b[start..start + 4].copy_from_slice(&x.to_le_bytes());
                    min[k] = min[k].min(x);
                    max[k] = max[k].max(x);
                }
            }
            d["accessors"][pi]["min"] = json!(min);
            d["accessors"][pi]["max"] = json!(max);
            if let Some(p) = parents.get(&idx) {
                list(&mut d["nodes"][*p]["children"])?.retain(|v| v != idx);
                if d["nodes"][*p]["children"] == json!([]) {
                    d["nodes"][*p]
                        .as_object_mut()
                        .ok_or("parent")?
                        .remove("children");
                }
                list(&mut d["scenes"][scene]["nodes"])?.push(json!(idx));
            }
            d["nodes"][idx]
                .as_object_mut()
                .ok_or("node")?
                .remove("translation");
            d["nodes"][idx]["skin"] = json!(skin);
            let j = append(&mut d, &mut b, &joints, true, false)?;
            let w = append(&mut d, &mut b, &weights, false, false)?;
            let a = &mut d["meshes"][mesh]["primitives"][0]["attributes"];
            a["JOINTS_0"] = json!(j);
            a["WEIGHTS_0"] = json!(w);
        } else if let Shape(_, label, deltas, ramp, value) = op {
            let mut target = json!({});
            let dp = if let Some(s) = ramp {
                let (k, sign) = axis(s, yup)?;
                let (us, len) = span(&points, k, sign)?;
                let delta = coords(deltas[0]);
                if delta[k] != 0. {
                    return Err("bend displacement must be transverse".into());
                }
                let normals = read3(&d, &b, index(&attrs["NORMAL"])?)?;
                let mut dn = Vec::<Point>::new();
                for (n, u) in normals.iter().zip(&us) {
                    let mut next = *n;
                    next[k] -=
                        2. * u * sign * n.iter().zip(delta).map(|(x, y)| x * y).sum::<f64>() / len;
                    let mag = next.iter().map(|v| v * v).sum::<f64>().sqrt();
                    dn.push(std::array::from_fn(|j| next[j] / mag - n[j]));
                }
                target["NORMAL"] = json!(append(&mut d, &mut b, &dn, false, false)?);
                us.iter()
                    .map(|u| delta.map(|v| v * u * u))
                    .collect::<Vec<_>>()
            } else {
                if deltas.len() != points.len() {
                    return Err(format!(
                        "shape_key expects {} exported deltas",
                        points.len()
                    ));
                }
                deltas.iter().copied().map(coords).collect()
            };
            target["POSITION"] = json!(append(&mut d, &mut b, &dp, false, true)?);
            let obj = &mut d["meshes"][mesh];
            let names = list(&mut obj["extras"]["targetNames"])?;
            if names.iter().any(|n| n == label) {
                return Err("duplicate shape_key".into());
            }
            names.push(json!(label));
            list(&mut obj["weights"])?.push(json!(value));
            list(&mut obj["primitives"][0]["targets"])?.push(target);
        }
    }
    if !groups.is_empty() {
        return Err("unused vertex_group".into());
    }

    let (baked, extra) = crate::motion::bake(actions, ops, timeline, |base, child| {
        let parent = node(&d, base)?;
        let joint = node(&d, child)?;
        if parents.get(&joint) != Some(&parent) || !rigs.values().any(|(_,bones)|bones.iter().any(|b| b.name==child && b.parent==base)) {
            return Err("ik requires adjacent armature joints".into());
        }
        let a = world(&d, &parents, parent)?;
        let b = world(&d, &parents, joint)?;
        let [x,y,z] = std::array::from_fn(|i| (b[i]-a[i])/m);
        Ok(if yup { [x,-z,y] } else { [x,y,z] })
    })?;
    let actions = baked.as_slice();
    // Transform animation can now target newly created bones. Morph-only clips
    // are written below without synthesizing a dummy transform track.
    let mut transforms = Vec::new();
    for a in actions {
        if !a.curves.is_empty() {
            transforms.push(a.clone());
        } else if !ops.iter().chain(&extra).any(|op| matches!(op,Curve(n,..) if n==&a.name)) {
            return Err("empty action".into());
        }
    }
    d["buffers"][0]["byteLength"] = json!(b.len());
    if !transforms.is_empty() {
        let animated = crate::animation::inject_actions_into_glb(
            &encode_glb(&d, &b)?,
            timeline,
            &transforms,
            yup,
            unit,
        )?;
        (d, b) = parse_glb(&animated)?;
    }
    let mut seen = BTreeSet::new();
    for op in ops.iter().chain(&extra) {
        if let Curve(clip, part, keys) = op {
            if !seen.insert((clip, part)) {
                return Err("duplicate morph_curve".into());
            }
            let a = actions
                .iter()
                .find(|a| &a.name == clip)
                .ok_or("declare action before morph_curve")?;
            let i = node(&d, part)?;
            let mesh = index(&d["nodes"][i]["mesh"])?;
            let n = d["meshes"][mesh]["weights"]
                .as_array()
                .ok_or("missing shape keys")?
                .len();
            if keys.iter().any(|r| r.len() != n + 1) {
                return Err("morph_curve needs one weight per shape_key".into());
            }
            let animations = list(&mut d["animations"])?;
            let j = if let Some(j) = animations.iter().position(|v| v["name"] == clip.as_str()) {
                j
            } else {
                animations.push(json!({"name":clip,"samplers":[],"channels":[],"extras":{"loop":a.looped,"sculta_origin_frame":timeline.frame_start}}));
                animations.len() - 1
            };
            let origin = d["animations"][j]["extras"]["sculta_origin_frame"]
                .as_f64()
                .ok_or("clip origin")?;
            let times: Vec<_> = keys
                .iter()
                .map(|r| [(r[0] - origin) / timeline.fps])
                .collect();
            if times[0][0] < 0. || times.windows(2).any(|p| p[0][0] as f32 >= p[1][0] as f32) {
                return Err("invalid morph_curve times".into());
            }
            let vals: Vec<_> = keys
                .iter()
                .flat_map(|r| r[1..].iter().map(|x| [*x]))
                .collect();
            let input = append(&mut d, &mut b, &times, false, true)?;
            let output = append(&mut d, &mut b, &vals, false, false)?;
            let anim = &mut d["animations"][j];
            let samplers = list(&mut anim["samplers"])?;
            let si = samplers.len();
            samplers.push(json!({"input":input,"output":output,"interpolation":"LINEAR"}));
            list(&mut anim["channels"])?
                .push(json!({"sampler":si,"target":{"node":i,"path":"weights"}}));
        }
    }
    d["buffers"][0]["byteLength"] = json!(b.len());
    encode_glb(&d, &b)
}
