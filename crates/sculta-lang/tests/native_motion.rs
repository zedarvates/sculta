use sculta_core::{gltf_passthrough::parse_glb, Scene};
use sculta_lang::{eval_script, Dialect};
use serde_json::Value;

fn glb(text: &str) -> Result<(Value, Vec<u8>), String> {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, text)?;
    parse_glb(&s.export_scene_glb_bytes(true).map_err(|e| e.to_string())?)
}
fn values(d: &Value, b: &[u8], i: &Value) -> Vec<f32> {
    let a = &d["accessors"][i.as_u64().expect("accessor index") as usize];
    let v = &d["bufferViews"][a["bufferView"].as_u64().expect("buffer view index") as usize];
    let start = v["byteOffset"].as_u64().expect("view offset") as usize;
    let end = start + v["byteLength"].as_u64().expect("view length") as usize;
    b[start..end]
        .chunks_exact(4)
        .map(|p| f32::from_le_bytes(p.try_into().expect("four-byte float")))
        .collect()
}
const RIG: &str = r#"
scene(fps=24,frame_start=0,frame_end=24)
part=box(2,1,1)
armature("Arm",bones=[("Base","",(0,0,0)),("Elbow","Base",(1,0,0))])
skin("part","Arm",axis="x",range=(0,1))
action("Reach")
"#;
const CLIPS: &str = r#"
scene(fps=24,frame_start=0,frame_end=24)
part=box(2,1,1)
fcurve("A","part","location",keys=[(0,0,0,0),(12,2,0,0)],interp="linear")
fcurve("B","part","location",keys=[(0,0,0,0),(24,6,0,0)],interp="linear")
"#;
#[test]
fn two_bone_ik_and_pole() {
    for sign in [-1, 1] {
        let (d,b)=glb(&format!(r#"{RIG}ik("Reach","Base","Elbow",plane="xy",tip=(1,0),bend={sign},keys=[(0,2,0),(24,1,1)])"#)).unwrap();
        let a = &d["animations"][0];
        let mut angles = vec![];
        for c in a["channels"].as_array().unwrap() {
            let s = &a["samplers"][c["sampler"].as_u64().unwrap() as usize];
            let q = values(&d, &b, &s["output"]);
            angles.push(
                q.chunks_exact(4)
                    .map(|v| 2. * v[1].atan2(v[3]))
                    .collect::<Vec<_>>(),
            );
        }
        assert_eq!(angles.len(), 2);
        assert_eq!(angles[1][24].signum(), sign as f32);
        assert!(angles.iter().all(|track| track.len() == 25));
        for (f, (&a, &delta)) in angles[0].iter().zip(&angles[1]).enumerate() {
            let b = a + delta;
            assert!((a.cos() + b.cos() - 2. + f as f32 / 24.).abs() < 1e-5);
            assert!((a.sin() + b.sin() - f as f32 / 24.).abs() < 1e-5);
        }
    }
}
#[test]
fn nla_time_remap_limit_and_morph() {
    let (d, b) = glb(&format!(
        r#"{CLIPS}
shape_key("part","Bend",axis="x",delta=(0,0.2,0))
morph_curve("A","part",keys=[(0,0),(12,1)])
morph_curve("B","part",keys=[(0,1),(24,0)])
nla("Mix","A","B",keys=[(0,0),(24,1)])
limit("Mix","part","location",axis="x",min=-1,max=3)"#
    ))
    .unwrap();
    let a = &d["animations"][2];
    let x = values(&d, &b, &a["samplers"][0]["output"]);
    let m = values(&d, &b, &a["samplers"][1]["output"]);
    assert_eq!(x[36], 2.);
    assert_eq!(x[72], 3.);
    assert_eq!(m[12], 0.5);
    assert_eq!(
        values(&d, &b, &d["animations"][1]["samplers"][0]["output"])[3],
        6.
    );
}
#[test]
fn yz_hinge_and_unreachable_intermediate_target() {
    let rig = RIG.replace("Elbow\",\"Base\",(1,0,0)", "Elbow\",\"Base\",(0,1,0)");
    let (d, b) = glb(&format!(
        r#"{rig}ik("Reach","Base","Elbow",plane="yz",tip=(1,0),bend=1,keys=[(0,2,0),(24,1,1)])"#
    ))
    .unwrap();
    let child = values(&d, &b, &d["animations"][0]["samplers"][1]["output"]);
    assert!((child[24 * 4] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5);
    // Both endpoints are reachable. The midpoint lies inside the inner radius.
    let err = glb(&format!(
        r#"{rig}ik("Reach","Base","Elbow",plane="yz",tip=(0.5,0),keys=[(0,1,0),(2,-1,0)])"#
    ))
    .unwrap_err();
    assert!(err.contains("frame 1"), "{err}");
}

#[test]
fn chained_blends_respect_previous_limits_and_frame_origin() {
    let (d, b) = glb(r#"
scene(fps=24,frame_start=1,frame_end=25)
part=box(1,1,1)
fcurve("A","part","scale",keys=[(1,1,1,1),(25,1,1,1)])
fcurve("B","part","scale",keys=[(1,1,1,1),(25,5,1,1)])
nla("Mix","A","B",keys=[(1,0),(25,1)])
limit("Mix","part","scale",axis="x",min=1,max=2)
nla("Final","Mix","B",keys=[(1,0.5),(25,0.5)])
"#)
    .unwrap();
    let s = &d["animations"][3]["samplers"][0];
    let times = values(&d, &b, &s["input"]);
    assert_eq!((times[0], times[24]), (0., 1.));
    assert_eq!(values(&d, &b, &s["output"])[72], 3.5);
}

#[test]
fn invalid_requests_are_not_exported() {
    for bad in [
        r#"ik("Reach","Base","Elbow",tip=(1,0),keys=[(0,1,0),(24,3,0)])"#,
        r#"ik("Reach","Base","Elbow",tip=(0,0),keys=[(0,1,0),(24,1,0)])"#,
        r#"ik("Reach","Elbow","Base",tip=(1,0),keys=[(0,1,0),(24,1,0)])"#,
        r#"limit("Reach","Elbow","location",axis="z",min=1,max=-1)"#,
        r#"nla("Mix","Reach","Missing",keys=[(0,0),(10,1)])"#,
        r#"nla("Mix","Reach","Reach",keys=[(0,0),(10,2)])"#,
        r#"nla("Mix","Reach","Reach",keys=[(0,0),(100000,1)])"#,
    ] {
        assert!(glb(&format!("{RIG}{bad}")).is_err());
    }
}
#[test]
fn rollback_motion() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, CLIPS).unwrap();
    let original = s.export_scene_glb_bytes(true).unwrap();
    s.checkpoint("original");
    eval_script(
        &mut s,
        Dialect::Pipe,
        r#"nla("Mix","A","B",keys=[(0,0),(24,1)])"#,
    )
    .unwrap();
    assert_ne!(s.export_scene_glb_bytes(true).unwrap(), original);
    s.rollback("original").unwrap();
    assert_eq!(s.export_scene_glb_bytes(true).unwrap(), original);
}
