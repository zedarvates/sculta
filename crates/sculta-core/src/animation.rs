//! Blender-inspired timeline, actions and F-curves exported as glTF animations.
//!
//! Sculta language maps Blender concepts onto existing scene nodes:
//! - scene(fps, frame_start, frame_end) -> timeline
//! - action("Idle", loop=true) -> named animation clip
//! - keyframe(action, target, path, frame, value, interp) with path:
//!   location | rotation_euler | scale (rotation_euler in degrees, like Sculta rot())
//! - fcurve(...) bulk equivalent using keys=[(frame, x, y, z), ...]
//!
//! Export bakes Bezier/mixed curves per frame and writes LINEAR glTF samplers;
//! constant curves keep their key times, and large Euler turns get intermediate samples.

use crate::gltf_passthrough::{encode_glb, parse_glb};
use crate::instancing::Trs;
use crate::units::Unit;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneTimeline {
    pub fps: f64,
    pub frame_start: f64,
    pub frame_end: f64,
}

impl Default for SceneTimeline {
    fn default() -> Self {
        Self {
            fps: 24.0,
            frame_start: 1.0,
            frame_end: 250.0,
        }
    }
}

impl SceneTimeline {
    pub(crate) fn validate(self) -> Result<(), String> {
        if !self.fps.is_finite() || self.fps <= 0.0 || self.fps > 240.0 {
            return Err(format!(
                "fps must be finite in 0 < fps <= 240, got {}",
                self.fps
            ));
        }
        // Adjacent integers cease to be distinguishable at 2^53.
        if ![self.frame_start, self.frame_end]
            .iter()
            .all(|f| f.abs() < (1_u64 << 53) as f64)
        {
            return Err(
                "frame_start and frame_end must be finite with magnitude below 2^53".into(),
            );
        }
        if self.frame_end <= self.frame_start {
            return Err(format!(
                "frame_end ({}) must be greater than frame_start ({})",
                self.frame_end, self.frame_start
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimPath {
    Location,
    RotationEuler,
    Scale,
}

impl AnimPath {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "location" | "loc" | "translation" => Ok(Self::Location),
            "rotation_euler" | "rotation" | "rot" | "rotation_xyz" => Ok(Self::RotationEuler),
            "scale" => Ok(Self::Scale),
            other => Err(format!(
                "unknown animation path '{other}' (expected location, rotation_euler, scale)"
            )),
        }
    }

    pub fn gltf_path(self) -> &'static str {
        match self {
            Self::Location => "translation",
            Self::RotationEuler => "rotation",
            Self::Scale => "scale",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    Constant,
    Linear,
    Bezier,
}

impl Interpolation {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "constant" | "step" | "stepped" => Ok(Self::Constant),
            "linear" => Ok(Self::Linear),
            "bezier" | "smooth" => Ok(Self::Bezier),
            other => Err(format!(
                "unknown interpolation '{other}' (expected constant, linear, bezier)"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Keyframe {
    pub frame: f64,
    pub value: [f64; 3],
    pub interp: Interpolation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FCurve {
    pub target: String,
    pub path: AnimPath,
    pub keys: Vec<Keyframe>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub name: String,
    pub looped: bool,
    pub curves: Vec<FCurve>,
}

pub(crate) fn eval_curve(keys: &[Keyframe], frame: f64) -> [f64; 3] {
    if keys.is_empty() {
        return [0.0, 0.0, 0.0];
    }
    if frame <= keys[0].frame {
        return keys[0].value;
    }
    let last = &keys[keys.len() - 1];
    if frame >= last.frame {
        return last.value;
    }
    let i = keys.partition_point(|key| key.frame <= frame) - 1;
    let a = &keys[i];
    let b = &keys[i + 1];
    let span = (b.frame - a.frame).max(1e-12);
    let raw = ((frame - a.frame) / span).clamp(0.0, 1.0);
    let t = match a.interp {
        Interpolation::Constant => return a.value,
        Interpolation::Linear => raw,
        Interpolation::Bezier => raw * raw * (3.0 - 2.0 * raw),
    };
    [
        a.value[0] + (b.value[0] - a.value[0]) * t,
        a.value[1] + (b.value[1] - a.value[1]) * t,
        a.value[2] + (b.value[2] - a.value[2]) * t,
    ]
}

fn mat_mul3(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

fn mat_transpose3(a: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [
        [a[0][0], a[1][0], a[2][0]],
        [a[0][1], a[1][1], a[2][1]],
        [a[0][2], a[1][2], a[2][2]],
    ]
}

fn euler_deg_to_matrix_zup(deg: [f64; 3]) -> [[f64; 3]; 3] {
    let (rx, ry, rz) = (
        deg[0].to_radians(),
        deg[1].to_radians(),
        deg[2].to_radians(),
    );
    let (sx, cx) = libm::sincos(rx);
    let (sy, cy) = libm::sincos(ry);
    let (sz, cz) = libm::sincos(rz);
    let mx = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let my = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let mz = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    mat_mul3(mz, mat_mul3(my, mx))
}

fn mat_to_quat(m: [[f64; 3]; 3]) -> [f64; 4] {
    let trace = m[0][0] + m[1][1] + m[2][2];
    let (x, y, z, w) = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        (
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
            0.25 * s,
        )
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        (
            0.25 * s,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[2][1] - m[1][2]) / s,
        )
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        (
            (m[0][1] + m[1][0]) / s,
            0.25 * s,
            (m[1][2] + m[2][1]) / s,
            (m[0][2] - m[2][0]) / s,
        )
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        (
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            0.25 * s,
            (m[1][0] - m[0][1]) / s,
        )
    };
    [x, y, z, w]
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let (ax, ay, az, aw) = (a[0], a[1], a[2], a[3]);
    let (bx, by, bz, bw) = (b[0], b[1], b[2], b[3]);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

fn normalize_quat(q: [f64; 4]) -> [f64; 4] {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if n <= 1e-12 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
    }
}

fn euler_deg_to_quat_gltf(deg: [f64; 3], yup: bool) -> [f64; 4] {
    let m = euler_deg_to_matrix_zup(deg);
    if !yup {
        return normalize_quat(mat_to_quat(m));
    }
    // Z-up (x, y, z) -> glTF Y-up (x, z, -y): M = [[1,0,0],[0,0,1],[0,-1,0]]
    let basis = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
    let converted = mat_mul3(basis, mat_mul3(m, mat_transpose3(basis)));
    normalize_quat(mat_to_quat(converted))
}

fn base_trs(node: &Value) -> Result<Trs, String> {
    if node.get("matrix").is_some() {
        return Err("animated node with matrix transform is not supported; use TRS".into());
    }
    let read3 = |key: &str, default: [f64; 3]| -> [f64; 3] {
        node.get(key)
            .and_then(Value::as_array)
            .filter(|a| a.len() == 3)
            .map(|a| {
                [
                    a[0].as_f64().unwrap_or(default[0]),
                    a[1].as_f64().unwrap_or(default[1]),
                    a[2].as_f64().unwrap_or(default[2]),
                ]
            })
            .unwrap_or(default)
    };
    let translation = read3("translation", [0.0, 0.0, 0.0]);
    let scale = read3("scale", [1.0, 1.0, 1.0]);
    let rotation = node
        .get("rotation")
        .and_then(Value::as_array)
        .filter(|a| a.len() == 4)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(0.0),
                a[1].as_f64().unwrap_or(0.0),
                a[2].as_f64().unwrap_or(0.0),
                a[3].as_f64().unwrap_or(1.0),
            ]
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    Ok(Trs {
        translation,
        rotation,
        scale,
    })
}

const MAX_BAKE_STEPS: usize = 4000;

fn frame_list(curve: &FCurve, timeline: SceneTimeline) -> Result<(Vec<f64>, &'static str), String> {
    let keys = &curve.keys;
    // Interpolation belongs to the outgoing segment. The last key has none.
    let outgoing = &keys[..(keys.len() - 1).max(1)];
    let mut frames: Vec<_> = keys.iter().map(|k| k.frame).collect();
    if outgoing.iter().all(|k| k.interp == Interpolation::Constant) {
        return Ok((frames, "STEP"));
    }
    if !outgoing.iter().all(|k| k.interp == Interpolation::Linear) {
        frames.extend([timeline.frame_start, timeline.frame_end]);
        let span = timeline.frame_end - timeline.frame_start;
        let step = (span / MAX_BAKE_STEPS as f64).ceil().max(1.0);
        for i in 0..=MAX_BAKE_STEPS {
            let frame = timeline.frame_start.ceil() + i as f64 * step;
            if frame > timeline.frame_end {
                break;
            }
            frames.push(frame);
        }
        frames.sort_by(f64::total_cmp);
        frames.dedup();
    }
    if curve.path == AnimPath::RotationEuler {
        // glTF interpolates quaternions on the short arc. Subdivide long Euler
        // segments before conversion, even if an entire turn fits in one frame.
        let mut extra = Vec::new();
        for pair in keys.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.interp == Interpolation::Constant {
                continue;
            }
            let degrees: f64 = a
                .value
                .iter()
                .zip(b.value)
                .map(|(x, y)| (x - y).abs())
                .sum();
            let steps = (degrees / 90.0).ceil() as usize;
            if steps <= 1 {
                continue;
            }
            // A baked curve may already have enough samples in this interval.
            if a.interp == Interpolation::Bezier {
                let i = frames.partition_point(|&f| f < a.frame);
                let j = frames.partition_point(|&f| f <= b.frame);
                let max_gap = (b.frame - a.frame) / steps as f64;
                if frames[i..j].windows(2).all(|p| p[1] - p[0] <= max_gap) {
                    continue;
                }
            }
            if steps - 1 > MAX_BAKE_STEPS - extra.len() {
                return Err("rotation exceeds the angular sampling budget".into());
            }
            for i in 1..steps {
                let f = a.frame + (b.frame - a.frame) * (i as f64 / steps as f64);
                if !(a.frame < f && f < b.frame) {
                    return Err("rotation sample is outside the representable frame range".into());
                }
                extra.push(f);
            }
        }
        if !extra.is_empty() {
            frames.extend(extra);
            frames.sort_by(f64::total_cmp);
            frames.dedup();
        }
    }
    Ok((frames, "LINEAR"))
}

fn push_accessor(
    accessors: &mut Vec<Value>,
    bviews: &mut Vec<Value>,
    bin: &mut Vec<u8>,
    data: &[f32],
    dims: usize,
    ty: &str,
    bounds: Option<(f32, f32)>,
) -> usize {
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let off = bin.len();
    for v in data {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let bv = bviews.len();
    bviews.push(json!({"buffer": 0, "byteOffset": off, "byteLength": data.len() * 4}));
    let count = data.len() / dims;
    let mut acc = json!({"bufferView": bv, "componentType": 5126, "count": count, "type": ty});
    if let Some((lo, hi)) = bounds {
        acc["min"] = json!([lo]);
        acc["max"] = json!([hi]);
    }
    let idx = accessors.len();
    accessors.push(acc);
    idx
}

/// Append authored Blender-inspired actions to a binary glTF and return new GLB bytes.
pub fn inject_actions_into_glb(
    glb: &[u8],
    timeline: SceneTimeline,
    actions: &[Action],
    yup: bool,
    unit: Unit,
) -> Result<Vec<u8>, String> {
    if actions.is_empty() {
        return Ok(glb.to_vec());
    }
    timeline.validate()?;
    let (mut root, mut bin) = parse_glb(glb)?;
    let nodes = root
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut name_to_nodes: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, node) in nodes.iter().enumerate() {
        if let Some(name) = node.get("name").and_then(Value::as_str) {
            name_to_nodes.entry(name.to_string()).or_default().push(i);
        }
    }
    let mut accessors = root
        .get("accessors")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut bviews = root
        .get("bufferViews")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut animations = root
        .get("animations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let k = unit.meters_per_unit();

    for action in actions {
        if action.curves.is_empty() {
            return Err(format!(
                "action '{}': aucune courbe/keyframe definie",
                action.name
            ));
        }
        let mut by_target: BTreeMap<&str, Vec<&FCurve>> = BTreeMap::new();
        for curve in &action.curves {
            if curve.keys.is_empty() {
                return Err(format!(
                    "action '{}' target '{}': courbe sans keyframe",
                    action.name, curve.target
                ));
            }
            if curve
                .keys
                .iter()
                .any(|k| !k.frame.is_finite() || k.value.iter().any(|v| !v.is_finite()))
                || curve.keys.windows(2).any(|p| p[1].frame <= p[0].frame)
            {
                return Err(format!(
                    "target '{}': expected finite, ordered keyframes",
                    curve.target
                ));
            }
            by_target
                .entry(curve.target.as_str())
                .or_default()
                .push(curve);
        }
        let mut samplers: Vec<Value> = Vec::new();
        let mut channels: Vec<Value> = Vec::new();
        // All channels in an action share the same time origin.
        let origin_frame = action
            .curves
            .iter()
            .map(|curve| curve.keys[0].frame)
            .fold(timeline.frame_start, f64::min);
        for (target, curves) in by_target {
            let idxs = name_to_nodes.get(target).ok_or_else(|| {
                format!(
                    "action '{}': target '{}' introuvable dans les noeuds exportes",
                    action.name, target
                )
            })?;
            if idxs.len() != 1 {
                return Err(format!(
                    "action '{}': target '{}' ambigu ({} noeuds de meme nom)",
                    action.name,
                    target,
                    idxs.len()
                ));
            }
            let node_idx = idxs[0];
            let Trs {
                translation: base_t,
                rotation: base_r,
                scale: base_s,
            } = base_trs(&nodes[node_idx])
                .map_err(|e| format!("action '{}' target '{}': {e}", action.name, target))?;
            for path in [AnimPath::Location, AnimPath::RotationEuler, AnimPath::Scale] {
                let Some(curve) = curves.iter().find(|c| c.path == path) else {
                    continue;
                };
                let (frames, interp) = frame_list(curve, timeline)
                    .map_err(|e| format!("action '{}' target '{}': {e}", action.name, target))?;
                let mut times: Vec<f32> = Vec::with_capacity(frames.len());
                for &f in &frames {
                    let t = ((f - origin_frame) / timeline.fps) as f32;
                    if !t.is_finite() || t < 0.0 || times.last().is_some_and(|&prev| t <= prev) {
                        return Err(format!(
                            "action '{}' target '{}': times must be finite and strictly increasing as f32 (frame {f})",
                            action.name, target
                        ));
                    }
                    times.push(t);
                }
                let (output, dims, ty): (Vec<f32>, usize, &str) = match path {
                    AnimPath::Location => {
                        let mut out = Vec::with_capacity(frames.len() * 3);
                        for &f in &frames {
                            let v = eval_curve(&curve.keys, f);
                            let mapped = if yup {
                                [v[0] * k, v[2] * k, -v[1] * k]
                            } else {
                                [v[0] * k, v[1] * k, v[2] * k]
                            };
                            out.extend_from_slice(&[
                                (base_t[0] + mapped[0]) as f32,
                                (base_t[1] + mapped[1]) as f32,
                                (base_t[2] + mapped[2]) as f32,
                            ]);
                        }
                        (out, 3, "VEC3")
                    }
                    AnimPath::RotationEuler => {
                        let mut out = Vec::with_capacity(frames.len() * 4);
                        let mut previous: Option<[f64; 4]> = None;
                        for &f in &frames {
                            let v = eval_curve(&curve.keys, f);
                            let q = quat_mul(base_r, euler_deg_to_quat_gltf(v, yup));
                            let mut q = normalize_quat(q);
                            if previous.is_some_and(|prev| {
                                prev.iter().zip(q).map(|(a, b)| a * b).sum::<f64>() < 0.0
                            }) {
                                q = q.map(|v| -v);
                            }
                            previous = Some(q);
                            out.extend_from_slice(&[
                                q[0] as f32,
                                q[1] as f32,
                                q[2] as f32,
                                q[3] as f32,
                            ]);
                        }
                        (out, 4, "VEC4")
                    }
                    AnimPath::Scale => {
                        let mut out = Vec::with_capacity(frames.len() * 3);
                        for &f in &frames {
                            let v = eval_curve(&curve.keys, f);
                            let mapped = if yup {
                                [v[0], v[2], v[1]]
                            } else {
                                [v[0], v[1], v[2]]
                            };
                            out.extend_from_slice(&[
                                (base_s[0] * mapped[0]) as f32,
                                (base_s[1] * mapped[1]) as f32,
                                (base_s[2] * mapped[2]) as f32,
                            ]);
                        }
                        (out, 3, "VEC3")
                    }
                };
                if output.iter().any(|v| !v.is_finite()) {
                    return Err(format!(
                        "action '{}' target '{}': {} exceeds the finite f32 range",
                        action.name,
                        target,
                        path.gltf_path()
                    ));
                }
                let (lo, hi) = times
                    .iter()
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &t| {
                        (lo.min(t), hi.max(t))
                    });
                let input_acc = push_accessor(
                    &mut accessors,
                    &mut bviews,
                    &mut bin,
                    &times,
                    1,
                    "SCALAR",
                    Some((lo, hi)),
                );
                let output_acc = push_accessor(
                    &mut accessors,
                    &mut bviews,
                    &mut bin,
                    &output,
                    dims,
                    ty,
                    None,
                );
                let sampler_idx = samplers.len();
                samplers.push(json!({
                    "input": input_acc,
                    "output": output_acc,
                    "interpolation": interp
                }));
                channels.push(json!({
                    "sampler": sampler_idx,
                    "target": {"node": node_idx, "path": path.gltf_path()}
                }));
            }
        }
        if channels.is_empty() {
            return Err(format!(
                "action '{}': aucune courbe ne correspond aux noeuds exportes",
                action.name
            ));
        }
        let mut anim = json!({
            "name": action.name,
            "extras": {"sculta_origin_frame": origin_frame},
            "channels": channels,
            "samplers": samplers
        });
        if action.looped {
            anim["extras"]["loop"] = json!(true);
        }
        animations.push(anim);
    }

    let obj = root
        .as_object_mut()
        .ok_or("GLB JSON root must be an object")?;
    obj.insert("accessors".into(), json!(accessors));
    obj.insert("bufferViews".into(), json!(bviews));
    obj.insert("animations".into(), json!(animations));
    let mut buffers = obj
        .get("buffers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if buffers.is_empty() {
        buffers.push(json!({"byteLength": bin.len()}));
    } else if let Some(b0) = buffers[0].as_object_mut() {
        b0.insert("byteLength".into(), json!(bin.len()));
    }
    obj.insert("buffers".into(), json!(buffers));
    encode_glb(&root, &bin)
}
