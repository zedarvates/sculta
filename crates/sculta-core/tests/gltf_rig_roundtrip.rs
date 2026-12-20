use sculta_core::gltf_passthrough::{
    encode_glb, has_rig_features, parse_glb, RIG_PASSTHROUGH_ERROR,
};
use sculta_core::math::Vec3;
use sculta_core::primitives::make_box;
use sculta_core::Scene;
use serde_json::{json, Value};

fn push_f32(bin: &mut Vec<u8>, vals: &[f32], target: Option<u32>, bvs: &mut Vec<Value>) -> usize {
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let off = bin.len();
    for v in vals {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let mut bv = json!({"buffer": 0, "byteOffset": off, "byteLength": vals.len() * 4});
    if let Some(t) = target {
        bv["target"] = json!(t);
    }
    let idx = bvs.len();
    bvs.push(bv);
    idx
}

fn push_u16(bin: &mut Vec<u8>, vals: &[u16], target: Option<u32>, bvs: &mut Vec<Value>) -> usize {
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let off = bin.len();
    for v in vals {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let mut bv = json!({"buffer": 0, "byteOffset": off, "byteLength": vals.len() * 2});
    if let Some(t) = target {
        bv["target"] = json!(t);
    }
    let idx = bvs.len();
    bvs.push(bv);
    idx
}

fn rigged_fixture() -> Vec<u8> {
    let mut bin = Vec::new();
    let mut bvs: Vec<Value> = Vec::new();
    let positions = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let normals = [0.0f32, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    let joints = [0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let weights = [
        1.0f32, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
    ];
    let indices = [0u16, 1, 2];
    let morph = [0.0f32, 0.1, 0.0, 0.0, 0.1, 0.0, 0.0, 0.1, 0.0];
    let ibm = [
        1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0,
        0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let times = [0.0f32, 1.0];
    let rots = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

    let bv_pos = push_f32(&mut bin, &positions, Some(34962), &mut bvs);
    let bv_nrm = push_f32(&mut bin, &normals, Some(34962), &mut bvs);
    let bv_joints = push_u16(&mut bin, &joints, Some(34962), &mut bvs);
    let bv_weights = push_f32(&mut bin, &weights, Some(34962), &mut bvs);
    let bv_idx = push_u16(&mut bin, &indices, Some(34963), &mut bvs);
    let bv_morph = push_f32(&mut bin, &morph, Some(34962), &mut bvs);
    let bv_ibm = push_f32(&mut bin, &ibm, None, &mut bvs);
    let bv_time = push_f32(&mut bin, &times, None, &mut bvs);
    let bv_rot = push_f32(&mut bin, &rots, None, &mut bvs);

    let accessors = json!([
        {"bufferView": bv_pos, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 0.0]},
        {"bufferView": bv_nrm, "componentType": 5126, "count": 3, "type": "VEC3"},
        {"bufferView": bv_joints, "componentType": 5123, "count": 3, "type": "VEC4"},
        {"bufferView": bv_weights, "componentType": 5126, "count": 3, "type": "VEC4"},
        {"bufferView": bv_idx, "componentType": 5123, "count": 3, "type": "SCALAR"},
        {"bufferView": bv_morph, "componentType": 5126, "count": 3, "type": "VEC3"},
        {"bufferView": bv_ibm, "componentType": 5126, "count": 2, "type": "MAT4"},
        {"bufferView": bv_time, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0.0], "max": [1.0]},
        {"bufferView": bv_rot, "componentType": 5126, "count": 2, "type": "VEC4"}
    ]);
    let root = json!({
        "asset": {"version": "2.0", "generator": "blender-test"},
        "scene": 0,
        "scenes": [{"nodes": [0, 1]}],
        "nodes": [
            {"name": "hero", "mesh": 0, "skin": 0},
            {"name": "root", "children": [2]},
            {"name": "tip", "translation": [0.0, 1.0, 0.0]}
        ],
        "meshes": [{
            "name": "hero",
            "weights": [0.0],
            "primitives": [{
                "attributes": {"POSITION": 0, "NORMAL": 1, "JOINTS_0": 2, "WEIGHTS_0": 3},
                "indices": 4,
                "mode": 4,
                "targets": [{"POSITION": 5}]
            }]
        }],
        "skins": [{"name": "rig", "joints": [1, 2], "inverseBindMatrices": 6, "skeleton": 1}],
        "animations": [{
            "name": "idle",
            "channels": [{"sampler": 0, "target": {"node": 2, "path": "rotation"}}],
            "samplers": [{"input": 7, "output": 8, "interpolation": "LINEAR"}]
        }],
        "accessors": accessors,
        "bufferViews": bvs,
        "buffers": [{"byteLength": bin.len()}]
    });
    encode_glb(&root, &bin).expect("fixture glb")
}

#[test]
fn rigged_glb_roundtrips_and_appends_static_sculta_parts() {
    let fixture = rigged_fixture();
    let (root, _) = parse_glb(&fixture).unwrap();
    assert!(has_rig_features(&root));

    let mut scene = Scene::new();
    scene.insert_asset("hero_rig.glb", fixture.clone());
    let names = scene
        .import_glb_scene("hero_rig.glb", None, false)
        .expect("import rigged glb");
    assert!(names.iter().any(|n| n == "hero"));

    // Untouched scene export returns the exact source GLB (skeleton + skin + morph + animation).
    let exact = scene
        .export_scene_glb_bytes(true)
        .expect("passthrough export");
    assert_eq!(exact, fixture);

    // Appending a new static Sculta part keeps the rigged source intact.
    scene
        .add_box("crate", 0.5, 0.5, 0.5, Vec3::ZERO)
        .expect("box");
    let merged = scene.export_scene_glb_bytes(true).expect("merged export");
    let (root, bin) = parse_glb(&merged).unwrap();
    assert_eq!(root["skins"].as_array().unwrap().len(), 1);
    assert_eq!(root["animations"].as_array().unwrap().len(), 1);
    let meshes = root["meshes"].as_array().unwrap();
    assert_eq!(meshes.len(), 2, "hero + crate expected");
    let hero = meshes.iter().find(|m| m["name"] == "hero").unwrap();
    let prim = &hero["primitives"][0];
    assert!(prim["attributes"].get("JOINTS_0").is_some());
    assert!(prim["attributes"].get("WEIGHTS_0").is_some());
    assert_eq!(prim["targets"].as_array().unwrap().len(), 1);
    let crate_mesh = meshes.iter().find(|m| m["name"] == "crate").unwrap();
    assert!(crate_mesh["primitives"][0]["attributes"]["POSITION"].is_number());
    assert!(root["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["name"] == "crate"));
    for bv in root["bufferViews"].as_array().unwrap() {
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = bv["byteLength"].as_u64().unwrap() as usize;
        assert!(off + len <= bin.len(), "bufferView out of bounds");
    }
    let parts =
        sculta_core::import::read_glb_parts_with_groups(&merged, None).expect("re-import merged");
    assert!(
        parts.len() >= 2,
        "parts={:?}",
        parts.iter().map(|p| p.0.clone()).collect::<Vec<_>>()
    );
}

#[test]
fn modified_or_incompatible_rigged_scene_fails_with_clear_error() {
    let fixture = rigged_fixture();
    let mut scene = Scene::new();
    scene.insert_asset("hero_rig.glb", fixture);
    scene.import_glb_scene("hero_rig.glb", None, false).unwrap();

    let err = scene.export_scene_glb_bytes(false).unwrap_err().to_string();
    assert!(
        err.contains(RIG_PASSTHROUGH_ERROR),
        "unexpected error: {err}"
    );

    scene
        .set_part("hero".to_string(), make_box(1.0, 1.0, 1.0, 1))
        .unwrap();
    let err = scene.export_scene_glb_bytes(true).unwrap_err().to_string();
    assert!(
        err.contains(RIG_PASSTHROUGH_ERROR),
        "unexpected error: {err}"
    );
    assert!(
        err.contains("hero"),
        "error should name modified part: {err}"
    );
}

#[test]
fn static_parts_are_attached_to_the_active_scene() {
    let (mut doc, bin) = parse_glb(&rigged_fixture()).expect("fixture");
    doc["scene"] = json!(1);
    doc["scenes"] = json!([{"nodes":[0]}, {"nodes":[0,1]}]);
    let mut scene = Scene::new();
    scene.insert_asset("rig.glb", encode_glb(&doc, &bin).expect("two scenes"));
    scene.import_glb_scene("rig.glb", None, false).expect("rig");
    scene
        .add_box("crate", 1.0, 1.0, 1.0, Vec3::ZERO)
        .expect("box");
    let merged = scene.export_scene_glb_bytes(true).expect("merged");
    let (root, _) = parse_glb(&merged).expect("glb");
    assert_eq!(root["scene"], 1);
    assert_eq!(root["scenes"][0], doc["scenes"][0]);
    assert!(sculta_core::import::read_glb_parts(&merged, None)
        .expect("reload")
        .iter()
        .any(|(name, _)| name == "crate"));
}

#[test]
fn merge_preserves_implicit_roots_when_the_source_has_no_scene_list() {
    let (mut doc, bin) = parse_glb(&rigged_fixture()).expect("fixture");
    let obj = doc.as_object_mut().expect("object");
    obj.remove("scene");
    obj.remove("scenes");
    let mut scene = Scene::new();
    scene.insert_asset("rig.glb", encode_glb(&doc, &bin).expect("implicit roots"));
    scene
        .import_glb_scene("rig.glb", None, false)
        .expect("import");
    scene
        .add_box("crate", 1.0, 1.0, 1.0, Vec3::ZERO)
        .expect("box");
    let (root, _) = parse_glb(&scene.export_scene_glb_bytes(true).expect("merged")).expect("glb");
    assert_eq!(root["scenes"][0]["nodes"], json!([0, 1, 3]));
    assert_eq!(root["nodes"][1]["children"], json!([2]));
}

#[test]
fn rig_import_rejects_an_axis_override_before_changing_the_scene() {
    let mut scene = Scene::new();
    scene.insert_asset("rig.glb", rigged_fixture());
    let err = scene
        .import_glb_scene("rig.glb", Some(false), false)
        .expect_err("wrong axes");
    assert!(err.to_string().contains(RIG_PASSTHROUGH_ERROR));
    assert!(scene.part_names().is_empty());
    scene
        .import_glb_scene("rig.glb", Some(true), false)
        .expect("matching axes");
}

#[test]
fn passthrough_detects_regrouping_and_ancestor_pivot_edits() {
    let (mut doc, bin) = parse_glb(&rigged_fixture()).expect("fixture");
    doc["nodes"]
        .as_array_mut()
        .expect("nodes")
        .push(json!({"name":"body","children":[0]}));
    doc["scenes"][0]["nodes"] = json!([3, 1]);
    let bytes = encode_glb(&doc, &bin).expect("group");
    let mut scene = Scene::new();
    scene.insert_asset("rig.glb", bytes.clone());
    scene.import_glb_scene("rig.glb", None, false).expect("rig");
    assert_eq!(scene.part_group("hero"), Some("body"));
    scene.checkpoint("original");
    scene.set_part_group("hero", "other").expect("regroup");
    assert!(scene
        .export_scene_glb_bytes(true)
        .expect_err("regroup")
        .to_string()
        .contains(RIG_PASSTHROUGH_ERROR));
    scene.rollback("original").expect("restore");
    assert_eq!(scene.export_scene_glb_bytes(true).expect("source"), bytes);
    scene
        .set_group_pivot("body", sculta_core::Pivot::Center)
        .expect("pivot");
    assert!(scene
        .export_scene_glb_bytes(true)
        .expect_err("pivot")
        .to_string()
        .contains(RIG_PASSTHROUGH_ERROR));
}
