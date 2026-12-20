//! Phase 1 GLB rig passthrough helpers.
//!
//! Sculta imports triangle geometry and rebuilds its own mesh buffers. Until full
//! skeleton/morph/animation authoring exists, a GLB that already contains skins,
//! JOINTS_0/WEIGHTS_0, morph targets or animations is preserved as a source document.
//! Scene export returns that source unchanged when imported parts are untouched, and can
//! append newly authored static Sculta parts through a controlled glTF merge.
//!
//! Limits: editing an imported rigged/animated part itself is refused with an explicit
//! error so the tool never silently drops rig data.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

use crate::import::{active_scene_index, implicit_roots};
use crate::mesh::PolyMesh;

pub const RIG_PASSTHROUGH_ERROR: &str = "rigged GLB passthrough";

#[derive(Debug, Clone)]
pub struct RigSource {
    pub bytes: Vec<u8>,
    pub yup: bool,
    /// Imported part names mapped to a serialized mesh fingerprint at import time.
    pub parts: BTreeMap<String, u64>,
    /// Group assignments and ancestor pivots live outside PolyMesh.
    pub groups: BTreeMap<String, String>,
    pub pivots: BTreeMap<String, crate::mesh::Pivot>,
}

pub fn mesh_stamp(mesh: &PolyMesh) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    if let Ok(bytes) = serde_json::to_vec(mesh) {
        for b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x1000_0000_01b3);
        }
    }
    h
}

pub fn parse_glb(glb: &[u8]) -> Result<(Value, Vec<u8>), String> {
    if glb.len() < 20 || &glb[0..4] != b"glTF" {
        return Err("not a binary glTF file".into());
    }
    let version = u32::from_le_bytes([glb[4], glb[5], glb[6], glb[7]]);
    if version != 2 {
        return Err(format!("unsupported GLB version {version}"));
    }
    let total = u32::from_le_bytes([glb[8], glb[9], glb[10], glb[11]]) as usize;
    let end_total = total.min(glb.len());
    let mut off = 12usize;
    let mut root: Option<Value> = None;
    let mut bin = Vec::new();
    while off + 8 <= end_total {
        let clen =
            u32::from_le_bytes([glb[off], glb[off + 1], glb[off + 2], glb[off + 3]]) as usize;
        let ctype = u32::from_le_bytes([glb[off + 4], glb[off + 5], glb[off + 6], glb[off + 7]]);
        off += 8;
        let end = off.checked_add(clen).ok_or("GLB chunk length overflow")?;
        if end > glb.len() {
            return Err("truncated GLB chunk".into());
        }
        if ctype == 0x4E4F_534A {
            root =
                Some(serde_json::from_slice(&glb[off..end]).map_err(|e| format!("GLB JSON: {e}"))?);
        } else if ctype == 0x004E_4942 {
            bin = glb[off..end].to_vec();
        }
        off = end;
    }
    let root = root.ok_or("GLB missing JSON chunk")?;
    Ok((root, bin))
}

pub fn encode_glb(root: &Value, bin: &[u8]) -> Result<Vec<u8>, String> {
    let mut json = serde_json::to_vec(root).map_err(|e| e.to_string())?;
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let mut bin_padded = bin.to_vec();
    while bin_padded.len() % 4 != 0 {
        bin_padded.push(0);
    }
    let total_len = 12 + 8 + json.len() + 8 + bin_padded.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&0x46546C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(&(bin_padded.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&bin_padded);
    Ok(out)
}

pub fn has_rig_features(root: &Value) -> bool {
    if root
        .get("skins")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return true;
    }
    if root
        .get("animations")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return true;
    }
    if root
        .get("nodes")
        .and_then(Value::as_array)
        .is_some_and(|ns| ns.iter().any(|n| n.get("skin").is_some()))
    {
        return true;
    }
    if let Some(meshes) = root.get("meshes").and_then(Value::as_array) {
        for mesh in meshes {
            if let Some(prims) = mesh.get("primitives").and_then(Value::as_array) {
                for prim in prims {
                    if prim
                        .get("targets")
                        .and_then(Value::as_array)
                        .is_some_and(|t| !t.is_empty())
                    {
                        return true;
                    }
                    if let Some(attrs) = prim.get("attributes").and_then(Value::as_object) {
                        if attrs.contains_key("JOINTS_0") || attrs.contains_key("WEIGHTS_0") {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

pub fn source_yup(root: &Value) -> bool {
    if let Some(flag) = root
        .get("asset")
        .and_then(|a| a.get("extras"))
        .and_then(|e| e.get("sculta_yup"))
        .and_then(Value::as_bool)
    {
        return flag;
    }
    let gen = root
        .get("asset")
        .and_then(|a| a.get("generator"))
        .and_then(Value::as_str)
        .unwrap_or("");
    !(gen.starts_with("sculta-core 0.2") || gen.starts_with("sculta-core 0.4"))
}

fn arr(root: &Value, key: &str) -> Vec<Value> {
    root.get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn bump_u64(obj: &mut Map<String, Value>, field: &str, delta: usize) {
    if let Some(v) = obj.get(field).and_then(Value::as_u64) {
        obj.insert(field.to_string(), json!(v as usize + delta));
    }
}

fn remap_texture_info(value: &mut Value, delta: usize) {
    if delta == 0 {
        return;
    }
    if let Some(obj) = value.as_object_mut() {
        bump_u64(obj, "index", delta);
    }
}

fn remap_material(value: &mut Value, tex_delta: usize) {
    if tex_delta == 0 {
        return;
    }
    if let Some(obj) = value.as_object_mut() {
        if let Some(pbr) = obj
            .get_mut("pbrMetallicRoughness")
            .and_then(Value::as_object_mut)
        {
            for key in ["baseColorTexture", "metallicRoughnessTexture"] {
                if let Some(t) = pbr.get_mut(key) {
                    remap_texture_info(t, tex_delta);
                }
            }
        }
        for key in ["normalTexture", "occlusionTexture", "emissiveTexture"] {
            if let Some(t) = obj.get_mut(key) {
                remap_texture_info(t, tex_delta);
            }
        }
    }
}

fn remap_accessor_refs(obj: &mut Map<String, Value>, acc_delta: usize) {
    if acc_delta == 0 {
        return;
    }
    for key in [
        "POSITION",
        "NORMAL",
        "TANGENT",
        "TEXCOORD_0",
        "COLOR_0",
        "JOINTS_0",
        "WEIGHTS_0",
    ] {
        bump_u64(obj, key, acc_delta);
    }
}

/// Merge a static Sculta GLB (extra) into a preserved rigged GLB (base).
/// Keeps every existing base index stable and appends/meshes/nodes with remapped indices.
pub fn merge_glb(base_glb: &[u8], extra_glb: &[u8]) -> Result<Vec<u8>, String> {
    let (mut base, mut bin) = parse_glb(base_glb)?;
    let (extra, ebin) = parse_glb(extra_glb)?;
    if !base.is_object() || !extra.is_object() {
        return Err("GLB JSON root must be an object".into());
    }

    let mut base_bvs = arr(&base, "bufferViews");
    let mut extra_bvs = arr(&extra, "bufferViews");
    let bv_off = base_bvs.len();
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let bin_off = bin.len();
    for bv in &mut extra_bvs {
        if let Some(obj) = bv.as_object_mut() {
            let old = obj.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
            obj.insert("byteOffset".to_string(), json!(bin_off + old));
            obj.insert("buffer".to_string(), json!(0));
        }
    }
    bin.extend_from_slice(&ebin);
    base_bvs.extend(extra_bvs);

    let mut base_accs = arr(&base, "accessors");
    let mut extra_accs = arr(&extra, "accessors");
    let acc_off = base_accs.len();
    for acc in &mut extra_accs {
        if acc.get("sparse").is_some() {
            return Err("sparse accessors are not supported in rigged GLB merge".into());
        }
        if let Some(obj) = acc.as_object_mut() {
            bump_u64(obj, "bufferView", bv_off);
        }
    }
    base_accs.extend(extra_accs);

    let mut base_images = arr(&base, "images");
    let mut extra_images = arr(&extra, "images");
    let img_off = base_images.len();
    for img in &mut extra_images {
        if let Some(obj) = img.as_object_mut() {
            bump_u64(obj, "bufferView", bv_off);
        }
    }
    base_images.extend(extra_images);

    let mut base_samplers = arr(&base, "samplers");
    let mut extra_samplers = arr(&extra, "samplers");
    let smp_off = base_samplers.len();
    base_samplers.append(&mut extra_samplers);

    let mut base_textures = arr(&base, "textures");
    let mut extra_textures = arr(&extra, "textures");
    let tex_off = base_textures.len();
    for tex in &mut extra_textures {
        if let Some(obj) = tex.as_object_mut() {
            bump_u64(obj, "source", img_off);
            bump_u64(obj, "sampler", smp_off);
        }
    }
    base_textures.extend(extra_textures);

    let mut base_mats = arr(&base, "materials");
    let mut extra_mats = arr(&extra, "materials");
    let mat_off = base_mats.len();
    for mat in &mut extra_mats {
        remap_material(mat, tex_off);
    }
    base_mats.extend(extra_mats);

    let mut base_meshes = arr(&base, "meshes");
    let mut extra_meshes = arr(&extra, "meshes");
    let mesh_off = base_meshes.len();
    for mesh in &mut extra_meshes {
        if let Some(prims) = mesh.get_mut("primitives").and_then(Value::as_array_mut) {
            for prim in prims {
                if let Some(obj) = prim.as_object_mut() {
                    if let Some(attrs) = obj.get_mut("attributes").and_then(Value::as_object_mut) {
                        remap_accessor_refs(attrs, acc_off);
                    }
                    bump_u64(obj, "indices", acc_off);
                    bump_u64(obj, "material", mat_off);
                    if let Some(targets) = obj.get_mut("targets").and_then(Value::as_array_mut) {
                        for t in targets {
                            if let Some(tobj) = t.as_object_mut() {
                                remap_accessor_refs(tobj, acc_off);
                            }
                        }
                    }
                }
            }
        }
    }
    base_meshes.extend(extra_meshes);

    let mut base_nodes = arr(&base, "nodes");
    let mut extra_nodes = arr(&extra, "nodes");
    let node_off = base_nodes.len();
    for node in &mut extra_nodes {
        if let Some(obj) = node.as_object_mut() {
            bump_u64(obj, "mesh", mesh_off);
            if let Some(children) = obj.get("children").and_then(Value::as_array).cloned() {
                let remapped: Vec<Value> = children
                    .iter()
                    .map(|c| json!(c.as_u64().unwrap_or(0) as usize + node_off))
                    .collect();
                obj.insert("children".to_string(), json!(remapped));
            }
        }
    }
    let active = active_scene_index(&base).unwrap_or_else(|| {
        base["scenes"] = json!([{"nodes": implicit_roots(&base_nodes)}]);
        0
    });
    base["scene"] = json!(active);
    let roots = base["scenes"][active]
        .as_object_mut()
        .ok_or("invalid active GLB scene")?
        .entry("nodes")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or("invalid GLB root list")?;
    let extra_scene = active_scene_index(&extra).ok_or("missing extra GLB scene")?;
    for root in extra["scenes"][extra_scene]["nodes"]
        .as_array()
        .ok_or("missing extra GLB roots")?
    {
        let index = root
            .as_u64()
            .filter(|&i| i < extra_nodes.len() as u64)
            .ok_or("invalid extra GLB root")?;
        roots.push(json!(node_off + index as usize));
    }
    base_nodes.extend(extra_nodes);

    let mut buffers = arr(&base, "buffers");
    if buffers.is_empty() {
        buffers.push(json!({"byteLength": bin.len()}));
    } else if let Some(b0) = buffers[0].as_object_mut() {
        b0.insert("byteLength".to_string(), json!(bin.len()));
    }
    let mut ext_updates: Vec<(&str, Vec<Value>)> = Vec::new();
    for field in ["extensionsUsed", "extensionsRequired"] {
        let mut all = arr(&base, field);
        for item in arr(&extra, field) {
            if let Some(s) = item.as_str() {
                if !all.iter().any(|x| x.as_str() == Some(s)) {
                    all.push(item);
                }
            }
        }
        if !all.is_empty() {
            ext_updates.push((field, all));
        }
    }

    let base_obj = base
        .as_object_mut()
        .ok_or("GLB JSON root must be an object")?;
    base_obj.insert("bufferViews".to_string(), json!(base_bvs));
    base_obj.insert("accessors".to_string(), json!(base_accs));
    if !base_images.is_empty() {
        base_obj.insert("images".to_string(), json!(base_images));
    }
    if !base_samplers.is_empty() {
        base_obj.insert("samplers".to_string(), json!(base_samplers));
    }
    if !base_textures.is_empty() {
        base_obj.insert("textures".to_string(), json!(base_textures));
    }
    if !base_mats.is_empty() {
        base_obj.insert("materials".to_string(), json!(base_mats));
    }
    base_obj.insert("meshes".to_string(), json!(base_meshes));
    base_obj.insert("nodes".to_string(), json!(base_nodes));
    base_obj.insert("buffers".to_string(), json!(buffers));
    for (field, all) in ext_updates {
        base_obj.insert(field.to_string(), json!(all));
    }
    encode_glb(&base, &bin)
}
