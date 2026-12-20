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
scene(fps=24,frame_start=0,frame_end=12)
p=box(4,1,1)
armature("Arm",bones=[("A","",(0,0,0)),("B","A",(1,0,0)),("C","B",(2,0,0)),("D","C",(3,0,0))])
skin("p","Arm",axis="x",range=(0,1))
action("Aim")
"#;

#[test]
fn forward_kinematics_on_four_links() {
    for pole in ["(0,0,1)", "(0,0,-1)"] {
        let (d,b)=glb(&format!(r#"{RIG}ik("Aim",chain=["A","B","C","D"],tip=(1,0,0),pole={pole},keys=[(0,3.8,0,0),(12,2.7,1.3,1)])"#)).unwrap();
        let a = &d["animations"][0];
        let tracks: Vec<_> = a["samplers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| values(&d, &b, &s["output"]))
            .collect();
        assert_eq!(tracks.len(), 4);
        for f in 0..=12 {
            let mut end = [0.; 3];
            for v in tracks.iter().rev() {
                assert_eq!(v.len(), 52);
                let q = &v[4 * f..];
                end[0] += 1.;
                let cross = |v: [f32; 3]| {
                    [
                        q[1] * v[2] - q[2] * v[1],
                        q[2] * v[0] - q[0] * v[2],
                        q[0] * v[1] - q[1] * v[0],
                    ]
                };
                let t = cross(end);
                let u = cross(t);
                for i in 0..3 {
                    end[i] += 2. * (q[3] * t[i] + u[i])
                }
            }
            let t = f as f32 / 12.;
            for (p, w) in end.iter().zip([3.8 - 1.1 * t, t, -1.3 * t]) {
                assert!((p - w).abs() < 2e-5, "{end:?}")
            }
        }
    }
}

#[test]
fn chain_errors() {
    for args in [
        r#"chain=["A","C"],pole=(0,0,1),tip=(1,0,0)"#,
        r#"chain=["A","B","C"],pole=(0,0,0),tip=(1,0,0)"#,
        r#"chain=["A","B","C"],pole=(1,0,0),tip=(1,0,0)"#,
        r#"chain=["A","B","C"],pole=(0,0,1),tip=(0.1,0,0)"#,
        r#"chain=["A","B","A"],pole=(0,0,1),tip=(1,0,0)"#,
    ] {
        assert!(glb(&format!(
            r#"{RIG}ik("Aim",{args},keys=[(0,2.5,0,0),(12,2,1,0)])"#
        ))
        .is_err())
    }
}
const MIX: &str = r#"
scene(fps=24,frame_start=0,frame_end=12)
p=box(1,1,1)
shape_key("p","Curl",axis="x",delta=(0,0.2,0))
fcurve("A","p","location",keys=[(0,0,0,0),(3,3,0,0)],interp="linear")
fcurve("B","p","location",keys=[(0,0,0,0),(6,6,0,0)],interp="linear")
fcurve("C","p","location",keys=[(0,0,0,0),(12,12,0,0)],interp="linear")
morph_curve("A","p",keys=[(0,0),(3,0)])
morph_curve("B","p",keys=[(0,0),(6,1)])
morph_curve("C","p",keys=[(0,1),(12,1)])
"#;
#[test]
fn three_layers_remap_normalize_and_keep_sources() {
    let (d, b) = glb(&format!(
        r#"{MIX}nla("N",layers=["A","B","C"],keys=[(0,0,0,1),(12,1,1,1)],loop=true)"#
    ))
    .unwrap();
    assert_eq!(d["animations"].as_array().unwrap().len(), 4);
    let s = &d["animations"][3]["samplers"];
    let v = values(&d, &b, &s[0]["output"]);
    let m = values(&d, &b, &s[1]["output"]);
    assert_eq!((v[18], v[36]), (4.125, 7.));
    assert_eq!((m[0], m[6]), (1., 0.625));
    assert!((m[12] - 2. / 3.).abs() < 1e-6);
}
#[test]
fn layer_errors() {
    for keys in [
        "[(0,0,0,0),(12,1,1,1)]",
        "[(0,0,1),(12,1,0)]",
        "[(0,0,0,1),(12,0,-1,1)]",
    ] {
        assert!(glb(&format!(
            r#"{MIX}nla("N",layers=["A","B","C"],keys={keys})"#
        ))
        .is_err());
    }
}
