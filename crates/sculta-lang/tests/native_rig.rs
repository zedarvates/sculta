use sculta_core::{gltf_passthrough::parse_glb, Scene};
use sculta_lang::{eval_script, Dialect};

fn scene(text: &str) -> Scene {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, text).expect("Sculta-Pipe");
    s
}
const BASE: &str = r#"
scene(fps=24,frame_start=0,frame_end=24)
part=box(1,1,2)
armature("Rig",bones=[("Base","",(0,0,-1)),("Tip","Base",(0,0,0))])
"#;

#[test]
fn armature_and_mixed_animation() {
    let s = scene(&format!(
        r#"{BASE}
skin("part",armature="Rig",axis="z",range=(0,1))
shape_key("part","Curl",axis="z",delta=(0.2,0,0))
action("Wave",loop=true)
fcurve("Wave","Tip","rotation_euler",keys=[(0,0,0,0),(24,30,0,0)],interp="linear")
morph_curve("Wave","part",keys=[(0,0),(12,1),(24,0)])"#
    ));
    let (d, _) = parse_glb(&s.export_scene_glb_bytes(true).expect("GLB")).expect("parse");
    assert_eq!(d["skins"][0]["joints"].as_array().expect("joints").len(), 2);
    assert_eq!(
        d["animations"][0]["channels"][1]["target"]["path"],
        "weights"
    );
    assert_eq!(d["nodes"][1]["translation"][1], -1.);
    assert_eq!(d["nodes"][2]["translation"][1], 1.);
}

#[test]
fn explicit_groups_deltas_and_shape_only_clip() {
    let base = scene(BASE);
    let (doc, _) = parse_glb(&base.export_scene_glb_bytes(false).expect("rig")).expect("parse");
    let count = doc["accessors"][0]["count"].as_u64().expect("count");
    let s = scene(&format!(
        r#"{BASE}
vertex_group("part","Base",weights=[0.6 for i in range({count})])
vertex_group("part","Tip",weights=[0.2 for i in range({count})])
skin("part","Rig")
shape_key("part","Move",deltas=[(0.01,0,0) for i in range({count})],value=0.25)
action("Morph")
morph_curve("Morph","part",keys=[(0,0),(24,1)])"#
    ));
    let (doc, bin) = parse_glb(&s.export_scene_glb_bytes(false).expect("skin")).expect("parse");
    let i = doc["meshes"][0]["primitives"][0]["attributes"]["WEIGHTS_0"]
        .as_u64()
        .expect("weights") as usize;
    let view = doc["accessors"][i]["bufferView"].as_u64().expect("view") as usize;
    let offset = doc["bufferViews"][view]["byteOffset"]
        .as_u64()
        .expect("offset") as usize;
    assert_eq!(bin[offset..offset + 4], 0.75f32.to_le_bytes());
    assert_eq!(
        doc["animations"][0]["channels"][0]["target"]["path"],
        "weights"
    );
    assert_eq!(doc["meshes"][0]["weights"][0], 0.25);
}

#[test]
fn rollback_and_invalid_bindings() {
    let mut s = scene("part=box(1,1,1)");
    let before = s.export_scene_glb_bytes(true).expect("base");
    s.checkpoint("base");
    eval_script(&mut s, Dialect::Pipe, r#"skin("part","missing")"#).expect("declare");
    assert!(s.export_scene_glb_bytes(true).is_err());
    s.rollback("base").expect("rollback");
    assert_eq!(before, s.export_scene_glb_bytes(true).expect("restored"));
    for bad in [
        r#"skin("part","Rig",axis="x",range=(1,0))"#,
        r#"morph_curve("A","part",keys=[(2,0),(1,1)])"#,
        r#"shape_key("part","bad",value=2,axis="x",delta=(0,1,0))"#,
    ] {
        assert!(eval_script(&mut s, Dialect::Pipe, bad).is_err());
    }
    for bad in [
        r#"skin("part","Rig")"#,
        r#"armature("bad",bones=[("Root","Unknown",(0,0,0))])"#,
        r#"shape_key("part","bad",deltas=[(0,0,0)])"#,
    ] {
        assert!(scene(&format!("{BASE}\n{bad}"))
            .export_scene_glb_bytes(true)
            .is_err());
    }
}
