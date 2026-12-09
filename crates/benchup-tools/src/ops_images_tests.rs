//! Tests for add_image (`ops_images.rs`).
use super::*;
use serde_json::{Value, json};

fn run(model: &mut Model, name: &str, args: Value) -> ToolOutcome {
    execute(model, &Call::new("t", name, args), &mut ToolEnv::default())
}
/// A 40 x 20 pixel PNG in a temporary folder.
fn picture(dir: &std::path::Path, file: &str) -> String {
    let path = dir.join(file);
    image::RgbImage::from_pixel(40, 20, image::Rgb([200, 120, 40])).save(&path).unwrap();
    path.to_string_lossy().into_owned()
}
fn bounds(model: &Model, id: u64) -> ([f64; 3], [f64; 3]) {
    let (lo, hi) = model.selection_bounds(&BTreeSet::from([id])).unwrap();
    let r = |v: DVec3| [scene::mm(v.x), scene::mm(v.y), scene::mm(v.z)];
    (r(lo), r(hi))
}
fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn front_view_picture_stands_in_the_xz_plane_with_its_aspect_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(dir.path(), "side.png");
    let mut model = Model::default();
    let outcome = run(&mut model, "add_image", json!({"path": path, "view": "front", "origin_mm": [100, 0, 50], "width_mm": 400}));
    assert!(outcome.ok, "{}", outcome.result);
    let id = outcome.result["created"][0].as_u64().unwrap();
    assert_eq!(outcome.result["height_mm"], json!(200.));
    assert_eq!(outcome.result["pixels"], json!([40, 20]));
    let (lo, hi) = bounds(&model, id);
    assert!(near(lo, [100., 0., 50.]) && near(hi, [500., 0., 250.]), "{lo:?} {hi:?}");
    assert_eq!(model.objects[&id].name, "side.png");
    let (face, image) = model.reference_images.iter().next().unwrap();
    let points = image.points(&model).unwrap();
    let normal = (points[1] - points[0]).cross(points[3] - points[0]).normalize();
    assert!(normal.distance(-DVec3::Y) < 1e-9, "front view faces -y, got {normal:?}");
    assert!(model.faces.contains_key(face));
}

#[test]
fn views_face_the_viewer() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(dir.path(), "p.png");
    for (view, normal) in [("back", DVec3::Y), ("left", -DVec3::X), ("right", DVec3::X), ("top", DVec3::Z), ("bottom", -DVec3::Z)] {
        let mut model = Model::default();
        let outcome = run(&mut model, "add_image", json!({"path": path, "view": view, "origin_mm": [0, 0, 0], "height_mm": 100}));
        assert!(outcome.ok, "{view}: {}", outcome.result);
        let image = model.reference_images.values().next().unwrap();
        let p = image.points(&model).unwrap();
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize();
        assert!(n.distance(normal) < 1e-9, "{view}: {n:?}");
    }
}

#[test]
fn width_and_height_together_stretch_the_picture_to_the_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(dir.path(), "p.png");
    let mut model = Model::default();
    let outcome = run(&mut model, "add_image", json!({"path": path, "view": "top", "origin_mm": [0, 0, 0], "width_mm": 300, "height_mm": 300, "opacity": 0.5}));
    assert!(outcome.ok, "{}", outcome.result);
    let image = model.reference_images.values().next().unwrap();
    assert_eq!(image.settings.fit, benchup_core::ImageFit::Stretch);
    assert_eq!(image.settings.opacity, 0.5);
}

#[test]
fn bad_input_is_refused_without_changing_the_model() {
    let dir = tempfile::tempdir().unwrap();
    let path = picture(dir.path(), "p.png");
    let junk = dir.path().join("notes.txt");
    std::fs::write(&junk, "not a picture").unwrap();
    for args in [
        json!({"path": path, "view": "front", "origin_mm": [0, 0, 0]}),
        json!({"path": path, "view": "front", "origin_mm": [0, 0, 0], "width_mm": 0}),
        json!({"path": dir.path().join("missing.png"), "view": "front", "origin_mm": [0, 0, 0], "width_mm": 10}),
        json!({"path": junk, "view": "front", "origin_mm": [0, 0, 0], "width_mm": 10}),
        json!({"path": path, "view": "front", "origin_mm": [0, 0, 0], "width_mm": 10, "opacity": 3}),
    ] {
        let mut model = Model::default();
        let before = model.clone();
        let outcome = run(&mut model, "add_image", args.clone());
        assert!(!outcome.ok, "{args} unexpectedly succeeded");
        assert_eq!(model, before);
    }
}
