use sculta_core::gltf_passthrough::parse_glb;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};
use serde_json::Value;
use std::collections::HashMap;

fn read_accessor(root: &Value, bin: &[u8], idx: usize) -> Vec<f32> {
    let acc = &root["accessors"][idx];
    let bv = &root["bufferViews"][acc["bufferView"].as_u64().expect("bufferView") as usize];
    let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
    let len = bv["byteLength"].as_u64().expect("byteLength") as usize;
    bin[off..off + len]
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

#[test]
fn blend_timeline_survives_without_keys_and_keeps_each_clip_origin() {
    let mut scene = animated_scene("scene(fps=29.97, frame_range=(10, 70))\nbase = box(1,1,1)");
    let expected = serde_json::json!({"fps": 29.97, "frame_start": 10.0, "frame_end": 70.0});
    let glb = scene.export_scene_glb_bytes(true).expect("static scene");
    let (root, _) = parse_glb(&glb).expect("static GLB");
    assert_eq!(root["asset"]["extras"]["sculta_timeline"], expected);
    assert!(root.get("animations").is_none());
    let actions = r#"
action("Short")
fcurve("Short", "base", "location", keys=[(20,0,0,0),(50,0,0,1)], interp="linear")
action("Early", loop=true)
fcurve("Early", "base", "location", keys=[(5,0,0,0),(55,0,0,1)], interp="linear")
"#;
    eval_script(&mut scene, Dialect::Pipe, actions).expect("two actions");
    let glb = scene.export_scene_glb_bytes(true).expect("animated scene");
    let (root, _) = parse_glb(&glb).expect("animated GLB");
    assert_eq!(root["asset"]["extras"]["sculta_timeline"], expected);
    let clips = &root["animations"];
    assert_eq!(clips[0]["extras"]["sculta_origin_frame"], 10.0);
    assert_eq!(clips[1]["extras"]["sculta_origin_frame"], 5.0);
    assert_eq!(clips[1]["extras"]["loop"], true);
}

#[test]
fn blender_like_scene_action_keyframes_export_to_glb() {
    let mut scene = Scene::new();
    let src = r#"
scene(fps=24, frame_start=1, frame_end=25)
hero = box(1, 1, 1)
action("Idle", loop=true)
keyframe("Idle", "hero", "location", frame=1, value=(0,0,0), interp="linear")
keyframe("Idle", "hero", "location", frame=25, value=(0,0,2), interp="linear")
keyframe("Idle", "hero", "rotation_euler", frame=1, value=(0,0,0), interp="bezier")
keyframe("Idle", "hero", "rotation_euler", frame=13, value=(0,0,180))
keyframe("Idle", "hero", "rotation_euler", frame=25, value=(0,0,360))
"#;
    let obs = eval_script(&mut scene, Dialect::Pipe, src).expect("script");
    assert!(obs.ok);
    assert_eq!(scene.timeline().fps, 24.0);
    assert_eq!(scene.timeline().frame_start, 1.0);
    assert_eq!(scene.timeline().frame_end, 25.0);
    assert_eq!(scene.actions().len(), 1);

    let glb = scene
        .export_scene_glb_bytes(true)
        .expect("export scene glb");
    let (root, bin) = parse_glb(&glb).expect("parse glb");
    let anims = root["animations"].as_array().expect("animations");
    assert_eq!(anims.len(), 1);
    assert_eq!(anims[0]["name"], "Idle");
    assert_eq!(anims[0]["extras"]["loop"], true);
    let channels = anims[0]["channels"].as_array().unwrap();
    assert_eq!(channels.len(), 2, "location + rotation channels expected");
    let nodes = root["nodes"].as_array().unwrap();
    let hero_idx = nodes.iter().position(|n| n["name"] == "hero").unwrap();
    let mut by_path: HashMap<&str, usize> = HashMap::new();
    for ch in channels {
        assert_eq!(ch["target"]["node"].as_u64().unwrap() as usize, hero_idx);
        by_path.insert(
            ch["target"]["path"].as_str().unwrap(),
            ch["sampler"].as_u64().unwrap() as usize,
        );
    }
    let samplers = anims[0]["samplers"].as_array().unwrap();
    let loc_s = &samplers[by_path["translation"]];
    let rot_s = &samplers[by_path["rotation"]];
    assert_eq!(loc_s["interpolation"], "LINEAR");
    assert_eq!(rot_s["interpolation"], "LINEAR");

    let loc_in = &root["accessors"][loc_s["input"].as_u64().unwrap() as usize];
    assert_eq!(loc_in["count"], 2);
    assert!((loc_in["min"][0].as_f64().unwrap() - 0.0).abs() < 1e-6);
    assert!((loc_in["max"][0].as_f64().unwrap() - 1.0).abs() < 1e-6);
    let loc_vals = read_accessor(&root, &bin, loc_s["output"].as_u64().unwrap() as usize);
    assert_eq!(loc_vals.len(), 6);
    assert!(loc_vals[..3].iter().all(|v| v.abs() < 1e-5));
    // Z-up (0,0,2) becomes glTF Y-up (0,2,0).
    assert!((loc_vals[3]).abs() < 1e-5);
    assert!((loc_vals[4] - 2.0).abs() < 1e-4);
    assert!((loc_vals[5]).abs() < 1e-5);

    let rot_in = &root["accessors"][rot_s["input"].as_u64().unwrap() as usize];
    assert_eq!(rot_in["count"], 25, "bezier rotation is baked per frame");
    assert!((rot_in["max"][0].as_f64().unwrap() - 1.0).abs() < 1e-6);
    let rot_vals = read_accessor(&root, &bin, rot_s["output"].as_u64().unwrap() as usize);
    assert_eq!(rot_vals.len(), 25 * 4);
    for q in rot_vals.chunks_exact(4) {
        let n = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
        assert!((n - 1.0).abs() < 1e-4, "quaternion must be unit: {n}");
    }
    // Frame 13 (index 12): 180 degrees around Z-up Z -> 180 around glTF Y: [0, +-1, 0, 0].
    let i = 12 * 4;
    assert!(rot_vals[i].abs() < 1e-3);
    assert!((rot_vals[i + 1].abs() - 1.0).abs() < 1e-3);
    assert!(rot_vals[i + 2].abs() < 1e-3);
    assert!(rot_vals[i + 3].abs() < 1e-3);
}

#[test]
fn fcurve_bulk_step_scale_and_clear_error_for_missing_target() {
    let mut scene = Scene::new();
    let src = r#"
scene(fps=30, frame_range=(0, 30))
hero = box(1, 1, 1)
action("Jump")
fcurve("Jump", "hero", "location", keys=[(0, 0,0,0), (15, 0,0,3), (30, 0,0,0)], interp="bezier")
fcurve("Jump", "hero", "scale", keys=[(0, 1,1,1), (15, 2,2,2), (30, 1,1,1)], interp="constant")
"#;
    eval_script(&mut scene, Dialect::Pipe, src).expect("script");
    let glb = scene.export_scene_glb_bytes(true).expect("export");
    let (root, bin) = parse_glb(&glb).unwrap();
    let anim = &root["animations"][0];
    assert_eq!(anim["name"], "Jump");
    // Non-looping clips carry the time origin but no loop flag.
    assert_eq!(anim["extras"], serde_json::json!({"sculta_origin_frame": 0.0}));
    let channels = anim["channels"].as_array().unwrap();
    let samplers = anim["samplers"].as_array().unwrap();
    let mut by_path: HashMap<&str, usize> = HashMap::new();
    for ch in channels {
        by_path.insert(
            ch["target"]["path"].as_str().unwrap(),
            ch["sampler"].as_u64().unwrap() as usize,
        );
    }
    let scale_s = &samplers[by_path["scale"]];
    assert_eq!(scale_s["interpolation"], "STEP");
    let scale_in = &root["accessors"][scale_s["input"].as_u64().unwrap() as usize];
    assert_eq!(scale_in["count"], 3);
    let scale_out = read_accessor(&root, &bin, scale_s["output"].as_u64().unwrap() as usize);
    assert_eq!(scale_out.len(), 9);
    assert!((scale_out[3] - 2.0).abs() < 1e-5, "second scale key");
    // Bezier location is baked, 31 frames from 0..=30.
    let loc_s = &samplers[by_path["translation"]];
    assert_eq!(loc_s["interpolation"], "LINEAR");
    assert_eq!(
        root["accessors"][loc_s["input"].as_u64().unwrap() as usize]["count"],
        31
    );

    let mut missing = Scene::new();
    eval_script(
        &mut missing,
        Dialect::Pipe,
        "scene(fps=24, frame_start=1, frame_end=24)\ndummy = box(1,1,1)\nkeyframe(\"Bad\", \"absent_node\", \"location\", frame=1, value=(0,0,0))",
    )
    .expect("script");
    let err = missing
        .export_scene_glb_bytes(true)
        .unwrap_err()
        .to_string();
    assert!(err.contains("absent_node"), "unexpected error: {err}");
}

fn animated_scene(script: &str) -> Scene {
    let mut scene = Scene::new();
    scene.strict_manifold = true;
    eval_script(&mut scene, Dialect::Pipe, script).expect("animation fixture");
    scene
}

#[test]
fn linear_euler_turns_keep_direction_and_revolutions() {
    for angle in [360_i32, -360, 720] {
        let scene = animated_scene(&format!(
            "hero=box(1,2,3)\nfcurve(\"Spin\",\"hero\",\"rotation_euler\",keys=[(1,0,0,0),(25,0,0,{angle})],interp=\"linear\")"
        ));
        let (root, bin) =
            parse_glb(&scene.export_scene_glb_bytes(true).expect("spin")).expect("glb");
        let sampler = &root["animations"][0]["samplers"][0];
        let times = read_accessor(
            &root,
            &bin,
            sampler["input"].as_u64().expect("time") as usize,
        );
        let values = read_accessor(
            &root,
            &bin,
            sampler["output"].as_u64().expect("rot") as usize,
        );
        assert_eq!(times.first(), Some(&0.0));
        assert_eq!(times.last(), Some(&1.0));
        assert!(times.len() >= (angle.abs() / 90 + 1) as usize);
        for (&time, q) in times.iter().zip(values.chunks_exact(4)) {
            let a = (angle as f32 * time).to_radians() / 2.0;
            assert!((q[1] - a.sin()).abs() < 1e-5 && (q[3] - a.cos()).abs() < 1e-5);
        }
    }
}

#[test]
fn animated_pivot_does_not_depend_on_an_unrelated_mesh() {
    let scene = animated_scene(
        r#"a=box(1,2,3)
           b=box(1,2,3,at=(2,0,0))
           wheel=box(1,2,3,at=(4,0,0))
           fcurve("Turn","wheel","rotation_euler",keys=[(1,0,0,0),(25,0,0,90)],interp="linear")"#,
    );
    let (root, _) = parse_glb(&scene.export_scene_glb_bytes(true).expect("wheel")).expect("glb");
    let nodes = root["nodes"].as_array().expect("nodes");
    let node = |name: &str| {
        nodes
            .iter()
            .find(|n| n["name"] == name)
            .expect("named node")
    };
    assert_eq!(
        node("a")["mesh"],
        node("b")["mesh"],
        "static copies still share"
    );
    assert_ne!(node("wheel")["mesh"], node("a")["mesh"]);
    assert!(node("wheel").get("translation").is_none());
}

#[test]
fn explicit_invalid_fps_and_unrepresentable_frame_ranges_are_rejected() {
    let mut scene = animated_scene("scene(fps=30)");
    for bad in [
        "scene(fps=0)",
        "scene(fps=-5)",
        "scene(fps=241)",
        "scene(frame_start=9007199254740992,frame_end=9007199254740994)",
    ] {
        assert!(
            eval_script(&mut scene, Dialect::Pipe, bad).is_err(),
            "{bad}"
        );
    }
    eval_script(&mut scene, Dialect::Pipe, "scene(frame_end=32)").expect("optional fps");
    assert_eq!(scene.timeline().fps, 30.0);
}

#[test]
fn invalid_float_accessors_fail_before_serialization() {
    for keys in [
        "[(25,1,0,0),(25.000001,2,0,0)]",
        "[(25,1,0,0),(25.0000000001,2,0,0)]",
        "[(1,0,0,0),(2,1e40,0,0)]",
    ] {
        let scene = animated_scene(&format!(
            "hero=box(1,2,3)\nfcurve(\"A\",\"hero\",\"location\",keys={keys},interp=\"linear\")"
        ));
        let err = scene
            .export_scene_glb_bytes(true)
            .expect_err("invalid accessor")
            .to_string();
        assert!(err.contains("hero") && err.contains("f32"), "{err}");
    }
}

#[test]
fn large_bakes_are_bounded_and_excess_turns_are_rejected() {
    let scene = animated_scene(
        r#"scene(frame_start=0,frame_end=1000000000)
           hero=box(1,2,3)
           fcurve("A","hero","scale",keys=[(0,1,1,1),(1000000000,2,2,2)])"#,
    );
    let (root, _) = parse_glb(&scene.export_scene_glb_bytes(true).expect("bounded")).expect("glb");
    let input = root["animations"][0]["samplers"][0]["input"]
        .as_u64()
        .expect("input") as usize;
    assert_eq!(root["accessors"][input]["count"], 4001);
    let scene = animated_scene(
        r#"hero=box(1,2,3)
           fcurve("A","hero","rotation_euler",keys=[(1,0,0,0),(2,0,0,1e30)],interp="linear")"#,
    );
    assert!(scene
        .export_scene_glb_bytes(true)
        .expect_err("rotation limit")
        .to_string()
        .contains("budget"));
}

#[test]
fn last_key_does_not_change_interpolation_of_the_incoming_segment() {
    for (mode, expected) in [("constant", "STEP"), ("linear", "LINEAR")] {
        let scene = animated_scene(&format!(
            r#"hero=box(1,2,3)
               keyframe("A","hero","location",1,(0,0,0),interp="{mode}")
               keyframe("A","hero","location",3,(2,0,0))"#
        ));
        let (root, _) = parse_glb(&scene.export_scene_glb_bytes(true).expect("hold")).expect("glb");
        let sampler = &root["animations"][0]["samplers"][0];
        assert_eq!(sampler["interpolation"], expected);
        assert_eq!(
            root["accessors"][sampler["input"].as_u64().expect("input") as usize]["count"],
            2
        );
    }
}
