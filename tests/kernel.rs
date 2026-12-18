use serde_json::{json, Value};
use sketchcraft::Kernel;

fn stroke(kind: &str, x: f64, p: f64) -> Value {
    json!({"op":"stroke","kind":kind,"width":16,"smoothing":0,"rgb":[239,90,20],"seed":14,
 "points":[[x-20.,30,p,0,0,0],[x+20.,30,p,20,-20,5]]})
}
#[test]
fn pressure_and_repeatability() {
    let mut k = Kernel::default();
    let a = k.run(&stroke("pencil", 12., 0.4).to_string()).unwrap();
    assert_eq!(a, k.run(&stroke("pencil", 12., 0.4).to_string()).unwrap());
    assert_ne!(a, k.run(&stroke("pencil", 12., 1.).to_string()).unwrap());
}
#[test]
fn snapped_geometry() {
    let cmd = r#"{"op":"shape","kind":"ellipse","rect":[51,49,-22,-90],"grid":25}"#;
    let v = Kernel::default().run(cmd).unwrap();
    assert_eq!(v["box"], json!([-25.0, -100.0, 50.0, 50.0]));
    assert!(v["d"].as_str().unwrap().contains('C'));
}
#[test]
fn sparse_paint_across_origin_and_far_tiles() {
    for x in [0_i64, -256000000000, 256000000000] {
        let image = Kernel::default()
            .run(&stroke("paint", x as f64, 1.).to_string())
            .unwrap();
        let tiles = image["tiles"].as_array().unwrap();
        assert_eq!(tiles.len(), 2);
        for tx in [x - 256, x] {
            assert!(tiles
                .iter()
                .any(|t| t[0] == tx && t[1] == 0 && t[2].as_str().unwrap().starts_with("iVBOR")));
        }
    }
}
#[test]
fn oversized_strokes_rejected() {
    let mut c = stroke("soft", 0., 1.);
    c["points"][1][0] = json!(123456789);
    assert!(Kernel::default().run(&c.to_string()).is_err());
    c["points"] = json!([]);
    assert!(Kernel::default().run(&c.to_string()).is_err());
}
#[test]
fn viewport_culls_100k() {
    let boxes: Vec<_> = (0..100000).map(|x| [x * 10, 0, x * 10 + 5, 5]).collect();
    let mut k = Kernel::default();
    k.run(&json!({"op":"index","boxes":boxes}).to_string())
        .unwrap();
    assert_eq!(
        k.run(r#"{"op":"query","rect":[500,0,508,10]}"#).unwrap(),
        json!([50])
    );
}

#[test]
fn studio_tip_and_texture_are_reproducible() {
    let mut k = Kernel::default();
    let mut cmd = stroke("paint", 50., 1.);
    let original = k.run(&cmd.to_string()).unwrap();
    cmd["tip"] = json!({"hardness":75,"flow":82,"spacing":10,"roundness":52,"angle":30,
        "texture":null,"depth":95,"scale":140,"pressure":true,"transfer":false});
    let smooth = k.run(&cmd.to_string()).unwrap();
    assert_ne!(smooth, original);
    for texture in ["noise", "canvas", "paper", "dots", "wash"] {
        cmd["tip"]["texture"] = json!(texture);
        let first = k.run(&cmd.to_string()).unwrap();
        assert_ne!(first, smooth, "texture {texture}");
        assert_eq!(first, k.run(&cmd.to_string()).unwrap());
    }
    cmd["tip"]["spacing"] = json!(0);
    assert!(k.run(&cmd.to_string()).is_err());
}

#[test]
fn index_patch_replaces_and_appends_atomically() {
    let mut k = Kernel::default();
    k.run(r#"{"op":"index","boxes":[[0,0,10,10],[0,0,10,10]]}"#)
        .unwrap();
    let query = r#"{"op":"query","rect":[1,1,2,2]}"#;
    k.run(r#"{"op":"patch","updates":[[0,[20,20,40,40]],[2,[30,30,50,50]]]}"#)
        .unwrap();
    assert_eq!(k.run(query).unwrap(), json!([1]));
    assert!(k
        .run(r#"{"op":"patch","updates":[[1,[5,5,7,7]],[7,[0,0,1,1]]]}"#)
        .is_err());
    assert_eq!(k.run(query).unwrap(), json!([1]));
    assert_eq!(
        k.run(r#"{"op":"query","rect":[35,35,36,36]}"#)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
