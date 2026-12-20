use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};
use std::sync::Arc;
fn run(s: &mut Scene, t: &str) {
    eval_script(s, Dialect::Pipe, t).expect("evaluate reactive recipe");
}
fn glb(s: &Scene) -> Vec<u8> {
    s.export_scene_glb_bytes(true).expect("export GLB")
}
#[test]
fn bridge() {
    let source = include_str!("../../../examples/compact-benchmarks/bridge.sculta");
    let mut s = Scene::new();
    run(&mut s, source);
    let fixed = Arc::clone(s.get_part("west").expect("west support"));
    let before = glb(&s);
    s.checkpoint("base");
    for h in ["2.4", "3.6", "2.4"] {
        run(&mut s, &format!("update(mast_height={h})"));
        let mut other = Scene::new();
        run(
            &mut other,
            &source.replace("mast_height=1.8", &format!("mast_height={h}")),
        );
        assert_eq!(s.total_instance_count(), 26);
        assert!(Arc::ptr_eq(&fixed, s.get_part("west").unwrap()));
        assert!(glb(&s) == glb(&other));
    }
    let deck = Arc::clone(s.get_part("deck").expect("bridge deck"));
    run(&mut s, "update(mast_height=2.4)");
    assert!(Arc::ptr_eq(&deck, s.get_part("deck").unwrap()));
    run(&mut s, "update(span=12,spacing=1.2)");
    assert_eq!(s.total_instance_count(), 22);
    s.rollback("base").unwrap();
    assert!(before == glb(&s));
    run(&mut s, "update(mast_height=2.4)");
}
#[test]
fn rollback() {
    let mut s = Scene::new();
    run(
        &mut s,
        "reactive(h=1)\na=box(h,1,1)\nb=box(1,1,1/(h-2)+2) | move(3,0,0)",
    );
    let before = glb(&s);
    for bad in [
        "update(h=2)",
        "update(missing=2)",
        "update(h=2,h=3)",
        "a=box(2,2,2)",
    ] {
        assert!(eval_script(&mut s, Dialect::Pipe, bad).is_err());
        assert_eq!(s.get_scalar("h"), Some(1.));
        assert!(before == glb(&s));
    }
    run(&mut s, "update(h=3)");
    s.undo().unwrap();
    assert!(before == glb(&s));
}
#[test]
fn invalid_graph() {
    for bad in ["a=h+b\nb=a+1", "a=h\na=h+1", "a=a+1", "undo()"] {
        let mut s = Scene::new();
        assert!(eval_script(&mut s, Dialect::Pipe, &format!("reactive(h=1)\n{bad}")).is_err());
        assert!(s.reactive_source().is_none() && s.scalars().is_empty());
    }
}
#[test]
fn diamond() {
    let mut s = Scene::new();
    run(
        &mut s,
        "reactive(w=1)\na=w*2\nb=w+3\nc=a+b\npart=box(c,1,1)",
    );
    run(&mut s, "graph()");
    run(&mut s, "update(w=2)");
    assert_eq!(s.get_scalar("c"), Some(9.));
}
