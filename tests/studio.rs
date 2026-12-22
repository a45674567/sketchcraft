#![cfg(all(feature = "studio", target_os = "linux"))]
use sketchcraft::{
    gpu,
    studio::{
        display::Composite,
        editor::{Contact, Editor, Phase},
        files,
        model::Document,
        raster,
    },
};
use std::path::PathBuf;
include!("readback.inc");

fn editor() -> Editor {
    let mut e = Editor::new(PathBuf::from("build/test-studio"));
    e.replace(Document::blank("Ink", 400, 300));
    e.stage = vello_gpu::kurbo::Rect::new(0., 0., 400., 300.);
    e.fit_next = false;
    e
}
fn contact(e: &mut Editor, phase: Phase, id: i32, x: f64, y: f64, ms: f64) {
    e.contact(Contact {
        phase,
        id,
        barrel: false,
        finger: id > 0,
        sample: [x, y, 0.85, 21., -14., ms],
    })
}
#[test]
fn stylus_touch_and_history() {
    let mut e = editor();
    contact(&mut e, Phase::Down, 0, 10., 20., 0.);
    contact(&mut e, Phase::Move, 0, 50., 60., 10.);
    contact(&mut e, Phase::Down, 1, 40., 150., 11.);
    contact(&mut e, Phase::Up, 1, 40., 150., 12.);
    contact(&mut e, Phase::Up, 0, 100., 100., 25.);
    assert_eq!(e.state.current().items.len(), 1);
    let m = &e.state.current().items[0];
    assert_eq!(m.points[1], [50., 60., 0.85, 21., -14., 10.]);
    let img = raster::render(&e.state.doc, false).unwrap();
    assert!(img.get_pixel(50, 60)[3] > 100);
    contact(&mut e, Phase::Leave, 0, 0., 0., 27.);
    for fingers in [2, 3, 4] {
        for id in 1..=fingers {
            contact(&mut e, Phase::Down, id, 50. * id as f64, 40., 32.)
        }
        for id in 1..=fingers {
            contact(&mut e, Phase::Up, id, 50. * id as f64, 40., 80.)
        }
        assert_eq!(e.state.current().items.len(), usize::from(fingers > 2))
    }
    assert!(!e.panels);
    contact(&mut e, Phase::Down, 0, 10., 20., 100.);
    contact(&mut e, Phase::Cancel, 0, 60., 60., 105.);
    assert_eq!(e.state.current().items.len(), 1);
}
#[test]
fn curves_and_formats() {
    let mut e = editor();
    e.tool("curve");
    for x in [40., 120., 200.] {
        contact(&mut e, Phase::Down, 0, x, 60., 0.);
        contact(&mut e, Phase::Up, 0, x, 90., 20.);
    }
    e.close_curve();
    assert!(e.state.selection().unwrap().closed);
    contact(&mut e, Phase::Down, 0, 120., 90., 0.);
    contact(&mut e, Phase::Up, 0, 150., 140., 50.);
    assert_eq!(e.state.selection().unwrap().nodes[1].a, [90., -20.]);
    let d = files::unpack(&files::pack(&e.state.doc).unwrap()).unwrap();
    let img = raster::render(&d, true).unwrap();
    for fmt in ["png", "jpeg", "gif", "webp", "bmp", "tga", "tiff"] {
        let bytes = files::encode(&img, image::ImageFormat::from_extension(fmt).unwrap()).unwrap();
        assert_eq!(files::decode(&bytes, fmt).unwrap().dimensions(), (400, 300));
    }
}
#[test]
#[ignore = "requires a Vulkan driver"]
fn native_frame() {
    let instance = gpu::instance();
    let adapter = gpu::adapter(&instance, None).unwrap();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut display = Composite::new(&adapter, format, 1280, 800).unwrap();
    let target = display.gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 1280,
            height: 800,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let mut editor = Editor::new("build/native-shot".into());
    for _ in 0..3 {
        editor.time += 0.03;
        display.render(&mut editor, &view, 1.).unwrap();
    }
    let pixels = read(&display.gpu, &target);
    assert!(pixels.chunks_exact(4).any(|p| p == [14, 124, 113, 255]));
    image::save_buffer(
        "build/studio-rust.png",
        &pixels,
        1280,
        800,
        image::ColorType::Rgba8,
    )
    .unwrap();
    for (i, phase) in [Phase::Down, Phase::Move, Phase::Up]
        .into_iter()
        .enumerate()
    {
        contact(
            &mut editor,
            phase,
            0,
            300. + i as f64 * 90.,
            250.,
            i as f64 * 8.,
        );
        display.render(&mut editor, &view, 1.).unwrap();
    }
    assert!(pixels != read(&display.gpu, &target));
    // A real tap routed to the header must open Export without drawing.
    for phase in [Phase::Down, Phase::Up] {
        contact(&mut editor, phase, 0, 1250., 26., 30.);
        display.render(&mut editor, &view, 1.).unwrap();
    }
    assert_eq!(editor.panel, sketchcraft::studio::editor::Panel::Export);
    editor.panel = sketchcraft::studio::editor::Panel::Brush;
    editor.workspace.device_theme = false;
    editor.dark = true;
    for _ in 0..3 {
        editor.time += 0.12;
        display.render(&mut editor, &view, 1.).unwrap();
    }
    image::save_buffer(
        "build/studio-brush.png",
        &read(&display.gpu, &target),
        1280,
        800,
        image::ColorType::Rgba8,
    )
    .unwrap();
    // Test the actual hover and wheel paths through the same overlay as Android.
    editor.panel = Panel::None;
    side(&mut editor, Phase::Hover, 480., 385., true);
    side(&mut editor, Phase::Hover, 480., 385., false);
    assert_eq!(editor.panel, Panel::Quick);
    for name in ["wheel", "snap", "pen"] {
        for _ in 0..3 {
            editor.time += 0.12;
            display.render(&mut editor, &view, 1.).unwrap();
        }
        image::save_buffer(
            format!("build/studio-{name}.png"),
            &read(&display.gpu, &target),
            1280,
            800,
            image::ColorType::Rgba8,
        )
        .unwrap();
        if name == "wheel" {
            for phase in [Phase::Down, Phase::Up] {
                contact(&mut editor, phase, 0, 421., 326., 50.);
            }
            assert_eq!(editor.panel, Panel::Snap);
        } else {
            editor.panel = Panel::Pen;
        }
    }
    // A constrained window still needs a usable header at tablet density.
    editor.panel = sketchcraft::studio::editor::Panel::None;
    for _ in 0..3 {
        editor.time += 0.12;
        display.render(&mut editor, &view, 2.).unwrap();
    }
    assert!(editor.stage.width() > 500. && editor.stage.width() < 640.);
    for phase in [Phase::Down, Phase::Up] {
        contact(&mut editor, phase, 0, 613., 26., 55.);
        display.render(&mut editor, &view, 2.).unwrap();
    }
    assert_eq!(editor.panel, sketchcraft::studio::editor::Panel::Export);
}
#[test]
fn layered_vector_and_pdf() {
    use sketchcraft::studio::model::{Layer, Mark};
    use std::sync::Arc;
    let mut d = Document::blank("Study", 127, 83);
    d.paper = "#fcf7dc".into();
    d.layer(0).name = "Ink & 水".into();
    let m = Mark::stroke(
        "line",
        vec![[8., 10., 1., 0., 0., 0.], [60., 70., 1., 0., 0., 5.]],
        "#fb2520",
        20.,
        1.,
        0.,
        0.,
    )
    .unwrap();
    d.layer(0).items.push(Arc::new(m));
    let mut l = Layer::new("Hidden");
    l.off = true;
    l.opacity = 0.6;
    l.blend = "multiply".into();
    d.layers.insert(0, Arc::new(l));
    std::fs::create_dir_all("build").unwrap();
    for fmt in ["svg", "svgz", "pdf", "ora", "psd"] {
        let bytes = files::output(&d, fmt).unwrap();
        let file = PathBuf::from(format!("build/rust-study.{fmt}"));
        std::fs::write(&file, bytes).unwrap();
        let other = files::open(&file).unwrap_or_else(|e| panic!("{fmt}: {e}"));
        assert_eq!((other.width, other.height), (127, 83));
        if fmt.starts_with("svg") {
            assert_eq!(other.layers[0].items.last().unwrap().kind, "curve")
        }
        if matches!(fmt, "ora" | "psd") {
            assert_eq!(other.layers.len(), 2, "{fmt}");
            assert_eq!(other.layers[1].name, "Ink & 水");
            assert_eq!(other.paper, d.paper);
            assert!(other.layers[0].off);
            assert_eq!(other.layers[0].blend, "multiply");
        }
        let pixel = raster::render(&other, true).unwrap().get_pixel(25, 30).0;
        assert!(pixel[0] > 220 && pixel[1] < 80, "{fmt}: {pixel:?}");
    }
}
#[test]
fn external_fixtures() {
    if std::env::var_os("EXTERNAL").is_none() {
        return;
    }
    for name in [
        "external.pdf",
        "external.kra",
        "external.ora",
        "external.tif",
        "external.tga",
        "roundtrip-psd.psd",
        "roundtrip-ora.ora",
        "roundtrip.svgz",
    ] {
        let d = files::open_page(&PathBuf::from("build").join(name), 2)
            .unwrap_or_else(|e| panic!("{name} {e}"));
        let image = raster::render(&d, false).unwrap();
        if name.ends_with("pdf") {
            assert_eq!(image.get_pixel(30, 30).0, [0, 0, 255, 255])
        }
        if name.ends_with("psd") {
            assert_eq!(d.layers.len(), 3);
            assert_eq!(d.layers[1].name, "Ink & 水")
        }
    }
}
#[test]
fn cad() {
    use sketchcraft::studio::cad;
    let mut d = editor();
    d.tool("line");
    contact(&mut d, Phase::Down, 0, 10., 15., 0.);
    contact(&mut d, Phase::Up, 0, 60., 55., 25.);
    let data = cad::write(&d.state.doc).unwrap();
    let copy = cad::read("Line", &data).unwrap();
    assert_eq!(copy.layers[0].items[0].nodes[1].p, [66., 56.]);
    if std::env::var_os("EXTERNAL").is_some() {
        let external = files::open(std::path::Path::new("build/external.dxf")).unwrap();
        assert_eq!(external.layers[0].items.len(), 3);
    }
}
fn stroke(e: &mut Editor, kind: &'static str, pts: &[(f64, f64)]) {
    e.tool(kind);
    for (i, (x, y)) in pts.iter().enumerate() {
        contact(
            e,
            if i == 0 {
                Phase::Down
            } else if i == pts.len() - 1 {
                Phase::Up
            } else {
                Phase::Move
            },
            0,
            *x,
            *y,
            i as f64 * 12.,
        );
    }
}
#[test]
fn masks_smudge_and_lasso() {
    let mut e = editor();
    e.width = 28.;
    stroke(&mut e, "paint", &[(60., 60.), (140., 60.)]);
    let before = raster::render(&e.state.doc, false).unwrap();
    assert!(before.get_pixel(110, 60)[3] > 100);
    stroke(&mut e, "maskHide", &[(110., 45.), (110., 75.)]);
    assert_eq!(
        raster::render(&e.state.doc, false)
            .unwrap()
            .get_pixel(110, 60)[3],
        0
    );
    stroke(&mut e, "maskRestore", &[(110., 45.), (110., 75.)]);
    assert!(
        raster::render(&e.state.doc, false)
            .unwrap()
            .get_pixel(110, 60)[3]
            > 100
    );
    e.undo(false);
    e.undo(false);
    stroke(&mut e, "smudge", &[(110., 60.), (110., 110.)]);
    assert_ne!(
        raster::render(&e.state.doc, false)
            .unwrap()
            .get_pixel(110, 80)[3],
        0
    );
    e.undo(false);
    stroke(
        &mut e,
        "lasso",
        &[
            (35., 30.),
            (175., 30.),
            (175., 100.),
            (35., 100.),
            (35., 30.),
        ],
    );
    assert_eq!(e.state.current().items.len(), 3, "{}", e.status);
    assert_eq!(
        raster::render(&e.state.doc, false).unwrap().as_raw(),
        before.as_raw()
    );
    e.undo(false);
    assert_eq!(e.state.current().items.len(), 1);
    let d = files::unpack(&files::pack(&e.state.doc).unwrap()).unwrap();
    assert_eq!(d.layers[0].items[0].extra["brushName"], "Round");
}
#[test]
fn hold_recognition_and_wheel() {
    let mut e = editor();
    contact(&mut e, Phase::Down, 0, 10., 10., 0.);
    for (x, y) in [(200., 10.), (200., 200.), (10., 200.), (10., 10.)] {
        contact(&mut e, Phase::Move, 0, x, y, 30.)
    }
    assert!(e.tick(0.6));
    contact(&mut e, Phase::Up, 0, 10., 10., 601.);
    let m = e.state.selection().unwrap();
    assert_eq!(m.kind, "rect");
    assert!(m.bounds[2] >= 200.);
    contact(&mut e, Phase::Down, 0, 130., 140., 650.);
    assert!(e.tick(1.2));
    assert_eq!(e.panel, sketchcraft::studio::editor::Panel::Quick);
    contact(&mut e, Phase::Up, 0, 130., 140., 1300.);
    assert_eq!(e.state.current().items.len(), 1)
}
#[test]
fn layer_locks_and_settings_recovery() {
    let root = PathBuf::from(format!("build/saved-native-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut e = Editor::new(root.clone());
    e.stage = vello_gpu::kurbo::Rect::new(0., 0., 400., 300.);
    e.replace(Document::blank("Tablet", 400, 300));
    e.dark = true;
    e.pen.button = SideButton::Pan;
    e.pen.prediction = false;
    e.snap.show = true;
    e.snap.angle = 30;
    e.snap.radius = 12;
    e.width = 30.;
    e.change(|s| s.edit().locked = true);
    stroke(&mut e, "ink", &[(35., 40.), (120., 50.)]);
    assert!(e.state.current().items.is_empty());
    e.undo(false);
    stroke(&mut e, "ellipse", &[(10., 20.), (180., 110.)]);
    let mut m = e.state.selection().unwrap().clone();
    m.convert_shape().unwrap();
    m.split(0).unwrap();
    e.update(m);
    e.save();
    let copy = Editor::new(root);
    assert_eq!(copy.status, "Recovered");
    assert_eq!(copy.state.current().items[0].nodes.len(), 5);
    assert_eq!(copy.width, 30.);
    assert_eq!(copy.snap.angle, 30);
    assert!(copy.snap.show && !copy.snap.grid);
    assert_eq!(copy.snap.radius, 12);
    assert!(copy.pen.button == SideButton::Pan && !copy.pen.prediction);
    assert!(copy.dark)
}
#[test]
fn pen_view_is_anchored_and_temporary() {
    let mut e = editor();
    e.tool("pencil");
    e.navigate_once();
    contact(&mut e, Phase::Down, 0, 100., 180., 0.);
    contact(&mut e, Phase::Move, 0, 130., 70., 10.);
    contact(&mut e, Phase::Up, 0, 160., 35., 20.);
    let p = vello_gpu::kurbo::Point::new(100., 180.);
    assert!((e.camera() * p).distance(p) < 1e-8);
    assert!(e.zoom > 2. && e.angle > 0.3);
    assert_eq!(e.tool, "pencil");
    assert!(e.state.current().items.is_empty());
    contact(&mut e, Phase::Down, 0, 80., 65., 25.);
    contact(&mut e, Phase::Up, 0, 160., 75., 30.);
    assert_eq!(e.state.current().items[0].kind, "pencil");
}

#[test]
fn damaged_recovery_is_preserved() {
    let dir = PathBuf::from(format!("build/damaged-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".recovery.sketchcraft");
    std::fs::write(&path, b"broken").unwrap();
    let mut e = Editor::new(dir.clone());
    assert!(e.status.starts_with("Recovery failed"));
    e.replace(Document::blank("New", 400, 300));
    e.save();
    assert_eq!(
        std::fs::read(dir.join("Recovery backup.sketchcraft")).unwrap(),
        b"broken"
    );
    assert_eq!(files::open(&path).unwrap().name, "New");
}

use sketchcraft::studio::editor::{Panel, SideButton};
use vello_gpu::kurbo::Point;

fn side(e: &mut Editor, phase: Phase, x: f64, y: f64, pressed: bool) {
    e.contact(Contact {
        phase,
        id: 0,
        finger: false,
        barrel: pressed,
        sample: [x, y, 0.8, 0., 0., 50.],
    });
}
fn fingers(e: &mut Editor, n: i32, phase: Phase, x: f64, y: f64, ms: f64) {
    for id in 1..=n {
        contact(e, phase, id, 40. * id as f64 + x, y, ms);
    }
}

#[test]
fn predicted_tails_expire_and_never_enter_projects() {
    let mut e = editor();
    e.zoom = 2.;
    contact(&mut e, Phase::Down, 0, 20., 50., 0.);
    contact(&mut e, Phase::Move, 0, 40., 50., 10.);
    e.predict(0, None);
    let p = e.prediction().unwrap();
    assert_eq!((p[0], p[1], p[5]), (28., 25., 18.));
    assert!(e.tick(0.034));
    assert!(e.prediction().is_none());
    for (x, t) in [(56., 10.), (56., 43.), (101., 18.), (f64::NAN, 19.)] {
        e.predict(0, Some((Point::new(x, 50.), t)));
        assert!(e.prediction().is_none());
    }
    e.predict(0, Some((Point::new(58., 50.), 18.)));
    assert_eq!(e.prediction().unwrap()[0], 29.);
    contact(&mut e, Phase::Move, 0, 50., 55., 19.);
    assert!(e.prediction().is_none());
    e.predict(0, Some((Point::new(65., 55.), 26.)));
    contact(&mut e, Phase::Up, 0, 60., 60., 25.);
    assert!(e.prediction().is_none());
    let d = files::unpack(&files::pack(&e.state.doc).unwrap()).unwrap();
    assert_eq!(
        d.layers[0].items[0]
            .points
            .iter()
            .map(|p| p[5])
            .collect::<Vec<_>>(),
        vec![0., 10., 19., 25.]
    );
    e.pen.prediction = false;
    contact(&mut e, Phase::Down, 0, 40., 50., 30.);
    contact(&mut e, Phase::Move, 0, 50., 50., 38.);
    e.predict(0, None);
    assert!(e.prediction().is_none());
}

#[test]
fn grid_angle_equal_and_transformed_targets() {
    let mut e = editor();
    e.snap.grid = true;
    e.snap.step = 20;
    e.snap.angle = 45;
    stroke(&mut e, "line", &[(120., 20.), (22., 95.)]);
    assert_eq!(e.state.selection().unwrap().points[1][..2], [20., 120.]);
    e.snap.grid = false;
    e.snap.angle = 0;
    stroke(&mut e, "ellipse", &[(160., 40.), (260., 145.)]);
    assert_eq!(e.state.selection().unwrap().points[1][..2], [265., 145.]);
    let mut ellipse = e.state.selection().unwrap().clone();
    ellipse.x = 30.;
    e.update(ellipse);
    stroke(&mut e, "line", &[(191., 94.), (241., 41.)]);
    let pts = &e.state.selection().unwrap().points;
    assert_eq!(pts[0][..2], [190., 92.5]);
    assert_eq!(pts[1][..2], [242.5, 40.]);
    e.undo(false);
    e.zoom = 2.;
    stroke(&mut e, "line", &[(390., 185.), (150., 150.)]);
    assert_eq!(e.state.selection().unwrap().points[0][..2], [195., 92.5]);
    e.undo(false);
    e.undo(false);
    e.zoom = 1.;
    stroke(&mut e, "curve", &[(191., 94.), (191., 94.)]);
    assert_eq!(
        e.first[0].p,
        [191., 94.],
        "old targets must be evicted on undo"
    );
}

#[test]
fn shape_hold_can_revert_to_freehand() {
    let mut e = editor();
    contact(&mut e, Phase::Down, 0, 15., 20., 0.);
    contact(&mut e, Phase::Move, 0, 90., 20., 10.);
    contact(&mut e, Phase::Move, 0, 160., 20., 20.);
    assert!(e.tick(0.6));
    contact(&mut e, Phase::Move, 0, 175., 65., 620.);
    contact(&mut e, Phase::Up, 0, 178., 90., 630.);
    let m = e.state.selection().unwrap();
    assert_eq!(m.kind, "ink");
    assert_eq!(m.points.len(), 5);
}

#[test]
fn hover_and_wheel_gestures() {
    let mut e = editor();
    side(&mut e, Phase::Hover, 200., 120., true);
    assert_eq!(e.panel, Panel::None);
    side(&mut e, Phase::Hover, 200., 120., false);
    assert_eq!(e.panel, Panel::Quick);
    contact(&mut e, Phase::Down, 0, 200., 120., 0.);
    contact(&mut e, Phase::Move, 0, 260., 125., 10.);
    assert_eq!(e.width, 8.);
    contact(&mut e, Phase::Up, 0, 260., 125., 20.);
    assert_eq!(e.width, 38.);
    contact(&mut e, Phase::Down, 0, 10., 18., 30.);
    contact(&mut e, Phase::Move, 0, 11., 19., 40.);
    assert!(e.tick(0.6));
    contact(&mut e, Phase::Up, 0, 73., 20., 630.);
    assert_eq!(e.tool, "paint");
    assert_eq!(e.panel, Panel::None);
    assert!(e.state.current().items.is_empty());
    e.pen.button = SideButton::Pan;
    side(&mut e, Phase::Down, 20., 20., true);
    side(&mut e, Phase::Up, 70., 25., false);
    assert_eq!(e.offset.x, 50.);
    assert_eq!(e.tool, "paint");
    e.pen.button = SideButton::Actions;
    side(&mut e, Phase::Down, 70., 25., true);
    assert_eq!(e.panel, Panel::Actions);
}

#[test]
fn hover_only_allows_guarded_navigation() {
    let mut e = editor();
    e.pen.hover_pan = true;
    side(&mut e, Phase::Hover, 80., 80., false);
    fingers(&mut e, 1, Phase::Down, 0., 100., 0.);
    fingers(&mut e, 1, Phase::Move, 60., 100., 5.);
    assert_eq!(e.offset.x, 0.);
    fingers(&mut e, 1, Phase::Up, 60., 100., 10.);
    fingers(&mut e, 2, Phase::Down, 0., 100., 20.);
    fingers(&mut e, 2, Phase::Up, 0., 100., 25.);
    assert_eq!(e.state.doc.name, "Ink");
    fingers(&mut e, 2, Phase::Down, 0., 100., 30.);
    contact(&mut e, Phase::Move, 2, 120., 100., 40.);
    fingers(&mut e, 2, Phase::Up, 0., 100., 50.);
    assert_eq!(e.zoom, 2.);
    fingers(&mut e, 3, Phase::Down, 0., 100., 55.);
    fingers(&mut e, 3, Phase::Move, 0., 195., 60.);
    fingers(&mut e, 3, Phase::Up, 0., 195., 65.);
    assert_eq!(e.panel, Panel::None);
}

#[test]
fn picker_drag_uses_release_color_without_panning() {
    let mut e = editor();
    e.color = [200, 30, 50];
    stroke(&mut e, "ink", &[(120., 100.), (220., 100.)]);
    contact(&mut e, Phase::Leave, 0, 120., 100., 0.);
    e.color = [15, 80, 40];
    contact(&mut e, Phase::Down, 1, 30., 40., 10.);
    assert!(e.tick(0.5));
    contact(&mut e, Phase::Move, 1, 80., 110., 520.);
    assert_eq!(e.color, [15, 80, 40]);
    contact(&mut e, Phase::Up, 1, 150., 100., 540.);
    assert_eq!(e.color, [200, 30, 50]);
    assert_eq!(e.offset.x, 0.);
    e.pen.button = SideButton::Picker;
    e.tool("pencil");
    side(&mut e, Phase::Down, 150., 100., true);
    side(&mut e, Phase::Up, 15., 10., true);
    assert_eq!(e.color, [255; 3]);
    assert_eq!(e.tool, "pencil");
}

#[test]
fn three_fingers_clipboard_and_scrub() {
    let mut e = editor();
    stroke(&mut e, "ink", &[(15., 20.), (100., 24.)]);
    stroke(&mut e, "maskHide", &[(65., 15.), (65., 30.)]);
    contact(&mut e, Phase::Leave, 0, 10., 10., 0.);
    fingers(&mut e, 3, Phase::Down, 0., 40., 0.);
    fingers(&mut e, 3, Phase::Move, 0., 120., 40.);
    fingers(&mut e, 3, Phase::Up, 0., 120., 60.);
    assert_eq!(e.panel, Panel::Clipboard);
    e.change(|s| s.edit().opacity = 0.65);
    e.copy_content(true, false);
    assert!(e.state.current().items.is_empty());
    e.paste_layer();
    assert_eq!(e.state.current().opacity, 0.65);
    assert_eq!(e.state.current().items.len(), 2);
    fingers(&mut e, 3, Phase::Down, 0., 80., 70.);
    for dx in [130., 0., 130.] {
        contact(&mut e, Phase::Move, 1, 40. + dx, 80., 80.)
    }
    fingers(&mut e, 3, Phase::Up, 0., 80., 90.);
    assert_eq!(e.state.current().items.len(), 2);
    fingers(&mut e, 3, Phase::Down, 0., 80., 100.);
    for dx in [50., 0., 50.] {
        fingers(&mut e, 3, Phase::Move, dx, 80., 110.)
    }
    fingers(&mut e, 3, Phase::Up, 50., 80., 140.);
    assert_eq!(e.state.current().items.len(), 1);
    assert!(e.state.current().items[0].mask());
    fingers(&mut e, 2, Phase::Down, 0., 80., 155.);
    fingers(&mut e, 2, Phase::Up, 0., 80., 165.);
    assert_eq!(e.state.current().items.len(), 2);
    e.state.selected = Some(0);
    e.copy_content(true, true);
    e.paste_layer();
    assert_eq!(e.state.current().items.len(), 1);
    assert_eq!(e.state.current().items[0].kind, "ink");
}

#[test]
fn gesture_switch_and_ink_handoff() {
    let mut e = editor();
    e.pen.gestures = false;
    e.finger_ink = true;
    fingers(&mut e, 4, Phase::Down, 0., 40., 0.);
    fingers(&mut e, 4, Phase::Up, 0., 40., 20.);
    assert!(e.panels);
    assert!(e.state.current().items.is_empty());
    fingers(&mut e, 2, Phase::Down, 0., 40., 30.);
    assert!(!e.tick(0.6));
    fingers(&mut e, 2, Phase::Up, 0., 40., 100.);
    assert_eq!(e.state.doc.name, "Alpine Lake");
}

#[test]
#[ignore = "requires libheif with HEVC and AV1 decoders"]
fn heif_avif_import_place_and_roundtrip() {
    for suffix in ["heic", "avif"] {
        let source = PathBuf::from(format!("tests/fixtures/bands.{suffix}"));
        let data = std::fs::read(&source).unwrap();
        let doc =
            files::open_bytes(std::path::Path::new("Provider file"), data.clone(), 1).unwrap();
        assert_eq!((doc.width, doc.height), (64, 32));
        let saved = files::unpack(&files::pack(&doc).unwrap()).unwrap();
        let pixels = raster::render(&saved, false).unwrap();
        assert!(pixels.get_pixel(5, 10)[0] > 190 && pixels.get_pixel(5, 10)[2] < 55);
        assert!(pixels.get_pixel(58, 10)[2] > 190 && pixels.get_pixel(58, 10)[0] < 55);
        let mut e = editor();
        e.place_image(files::open(&source).unwrap()).unwrap();
        assert_eq!(e.state.current().items[0].kind, "image");
        let original = e.state.current().items[0].clone();
        contact(&mut e, Phase::Down, 0, 200., 150., 0.);
        contact(&mut e, Phase::Move, 0, 225., 160., 10.);
        assert!(e.preview.is_none());
        assert_eq!(e.state.current().items[0].x, original.x);
        contact(&mut e, Phase::Up, 0, 230., 165., 20.);
        assert_eq!(e.state.current().items[0].x, original.x + 30.);
        e.undo(false);
        assert_eq!(e.state.current().items[0].x, original.x);
        e.undo(false);
        assert!(e.state.current().items.is_empty());
        assert!(files::open_bytes(&source, data[..16].to_vec(), 1).is_err());
    }
}

#[test]
fn autosave_then_pause_keeps_later_edits() {
    let dir = PathBuf::from(format!("build/async-recovery-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut e = Editor::new(dir.clone());
    e.replace(Document::blank("First", 80, 100));
    assert!(!e.autosave());
    e.time = 1.;
    assert!(e.autosave());
    assert!(!e.dirty && e.timed());
    e.change(|s| s.doc.name = "Latest".into());
    assert!(e.dirty);
    e.save();
    assert!(!e.dirty && !e.timed());
    assert_eq!(Editor::new(dir.clone()).state.doc.name, "Latest");
    std::fs::remove_dir_all(dir).unwrap()
}

#[test]
fn late_import_preserves_edits_and_placing_can_be_undone() {
    fn wait(e: &mut Editor) {
        let start = std::time::Instant::now();
        while !e.poll_transfer() {
            assert!(
                e.transferring() && start.elapsed().as_secs() < 10,
                "{}",
                e.status
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    let mut e = editor();
    let path = PathBuf::from(format!(
        "build/async-open-{}.sketchcraft",
        std::process::id()
    ));
    let mut doc = Document::blank("Source", 100, 50);
    doc.layers.push(doc.layers[0].clone());
    files::save(&path, &files::pack(&doc).unwrap()).unwrap();
    e.open_local(path.clone());
    e.change(|s| s.doc.name = "Keep".into());
    wait(&mut e);
    assert_eq!(e.state.doc.name, "Keep");
    assert!(e.status.contains("changed"));
    e.place = true;
    e.open_local(path.clone());
    wait(&mut e);
    assert_eq!(e.state.doc.name, "Keep");
    assert_eq!(e.state.current().items[0].kind, "image");
    e.undo(false);
    assert!(e.state.current().items.is_empty());
    e.open_local(path.clone());
    wait(&mut e);
    assert_eq!(e.state.doc.name, "Source");
    assert_eq!(e.state.doc.layers.len(), 2);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn document_and_layer_edits_keep_marks_and_history() {
    let mut e = editor();
    stroke(&mut e, "line", &[(20., 50.), (380., 50.)]);
    let original = e.state.selection().unwrap().id;
    e.set_artboard("New name", [64, 80], "#ff8800", true)
        .unwrap();
    assert_eq!(e.state.current().items[0].id, original);
    assert!(e.set_artboard("bad", [0, 80], "#000000", false).is_err());
    e.rename_layer("Notes").unwrap();
    e.duplicate_layer();
    assert_eq!(e.state.current().name, "Notes copy");
    assert_ne!(e.state.current().items[0].id, original);
    let doc = files::unpack(&files::pack(&e.state.doc).unwrap()).unwrap();
    assert_eq!(doc.name, "New name");
    assert_eq!(doc.paper, "#ff8800");
    assert!(doc.grain);
    assert_eq!(doc.layers[1].items[0].points[1][0], 380.);
    for _ in 0..3 {
        e.undo(false)
    }
    assert_eq!(e.state.doc.name, "Ink");
    assert_eq!(e.state.doc.width, 400);
}
#[test]
fn topmost_visible_selection_and_masks() {
    let mut e = editor();
    let p = vello_gpu::kurbo::Point::new(100., 70.);
    stroke(&mut e, "line", &[(20., 70.), (180., 70.)]);
    e.duplicate_layer();
    e.width = 35.;
    stroke(&mut e, "maskHide", &[(90., 70.), (115., 70.)]);
    e.tool("select");
    e.select_at(p);
    assert_eq!(e.state.layer, 1);
    assert!(e.state.selection().is_some());
    e.state.layer = 0;
    e.clear_layer(false);
    assert!(e.state.current().items.iter().all(|m| m.mask()));
    e.undo(false);
    e.clear_layer(true);
    assert_eq!(e.state.current().items.len(), 1);
    e.select_at(p);
    assert_eq!(e.state.layer, 0);
    e.width = 33.;
    stroke(&mut e, "erase", &[(90., 70.), (115., 70.)]);
    e.select_at(p);
    assert_eq!(e.state.layer, 1);
    e.undo(false);
    e.change(|s| s.doc.layer(0).locked = true);
    e.select_at(p);
    assert_eq!(e.state.layer, 1);
    let transparent = image::RgbaImage::new(32, 32);
    let mark = files::image_mark(&transparent, 88., 56.).unwrap();
    assert!(!mark.hit(p, 1.));
}
#[test]
fn style_changes_preserve_curve_and_pencil_geometry() {
    let mut e = editor();
    stroke(&mut e, "pencil", &[(30., 30.), (100., 70.)]);
    e.tool("select");
    let m = e.state.selection().unwrap().clone();
    e.width = 24.;
    e.apply_color([15, 200, 25]);
    e.apply_style().unwrap();
    let after = e.state.selection().unwrap();
    assert_eq!(after.color, "#0fc819");
    assert_eq!(after.width, Some(24.));
    assert_eq!(after.seed, m.seed);
    assert_eq!(after.points, m.points);
    assert_ne!(after.d, m.d);
    stroke(&mut e, "line", &[(30., 30.), (100., 70.)]);
    let mut curve = e.state.selection().unwrap().clone();
    curve.convert_shape().unwrap();
    e.update(curve);
    e.width = 10.;
    e.apply_style().unwrap();
    e.state.doc.validate().unwrap();
    assert_eq!(e.state.selection().unwrap().width, Some(10.));
}
#[test]
fn named_brush_and_palette_persistence() {
    let dir = PathBuf::from(format!("build/settings4-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut e = Editor::new(dir.clone());
    for r in 1..=20 {
        e.apply_color([r, 20, 30]);
        e.workspace.save_color(e.color)
    }
    e.workspace.save_color([19, 20, 30]);
    e.workspace.left_handed = true;
    e.workspace.hide_tools = true;
    e.library.save_copy("Graphite", 18., &dir).unwrap();
    assert!(e.library.save_copy("graphite", 18., &dir).is_err());
    e.save();
    let mut other = Editor::new(dir.clone());
    assert!(other.workspace.left_handed && other.workspace.hide_tools);
    assert_eq!(other.workspace.recent.len(), 8);
    assert_eq!(other.workspace.palette.len(), 14);
    assert_eq!(other.workspace.palette[0], [19, 20, 30]);
    assert!(other.library.save_copy("Graphite", 18., &dir).is_err());
    e.library.delete_current(&dir).unwrap();
    Editor::new(dir.clone())
        .library
        .save_copy("Graphite", 18., &dir)
        .unwrap();
    std::fs::remove_dir_all(dir).unwrap()
}
#[test]
fn keyboard_and_large_paper_sampling() {
    let mut e = editor();
    e.set_artboard("Large", [8192, 8192], "#3782af", false)
        .unwrap();
    assert!(e.shortcut("i", false, false));
    contact(&mut e, Phase::Down, 0, 70., 90., 10.);
    contact(&mut e, Phase::Up, 0, 155., 110., 30.);
    assert_eq!(e.color, [55, 130, 175]);
    assert!(e.shortcut("r", false, false));
    stroke(&mut e, "rect", &[(30., 30.), (100., 70.)]);
    e.shortcut("z", true, false);
    assert!(e.state.current().items.is_empty());
    e.shortcut("z", true, true);
    assert_eq!(e.state.current().items.len(), 1);
    e.shortcut("tab", false, false);
    assert!(!e.panels);
    e.shortcut("space", false, false);
    let before = e.offset;
    contact(&mut e, Phase::Down, 0, 70., 90., 40.);
    contact(&mut e, Phase::Up, 0, 120., 160., 50.);
    assert_ne!(before, e.offset);
    assert_eq!(e.state.current().items.len(), 1);
}
#[test]
fn compatibility_display_renders_and_accepts_input() {
    use sketchcraft::studio::software::Software;
    let mut e = editor();
    let mut cpu = Software::default();
    e.fit_next = true;
    let render = |cpu: &mut Software, e: &mut Editor| {
        e.time += 0.1;
        cpu.render(e, 960, 600, 1.).unwrap().0
    };
    render(&mut cpu, &mut e);
    let before = render(&mut cpu, &mut e);
    assert!(before
        .data()
        .chunks_exact(4)
        .any(|c| c == [14, 124, 113, 255]));
    contact(&mut e, Phase::Down, 0, 300., 250., 20.);
    contact(&mut e, Phase::Move, 0, 480., 250., 30.);
    let live = render(&mut cpu, &mut e);
    assert_ne!(before.pixel(360, 250), live.pixel(360, 250));
    contact(&mut e, Phase::Up, 0, 500., 250., 40.);
    let after = render(&mut cpu, &mut e);
    assert_ne!(before.pixel(360, 250), after.pixel(360, 250));
    e.panel = Panel::Color;
    for _ in 0..2 {
        render(&mut cpu, &mut e);
    }
    render(&mut cpu, &mut e)
        .save_png("build/studio-cpu.png")
        .unwrap();
}

#[test]
fn continue_transformed_curve_with_live_preview() {
    let mut e = editor();
    e.tool("curve");
    for x in [40., 120.] {
        contact(&mut e, Phase::Down, 0, x, 50., 0.);
        contact(&mut e, Phase::Up, 0, x, 50., 10.);
    }
    e.tool("select");
    let mut mark = e.state.selection().unwrap().clone();
    mark.scale = 1.5;
    mark.x = 25.;
    let first = mark.transform() * vello_gpu::kurbo::Point::new(40., 50.);
    e.update(mark);
    e.extend_curve();
    contact(&mut e, Phase::Down, 0, 300., 170., 15.);
    contact(&mut e, Phase::Move, 0, 308., 180., 20.);
    assert_eq!(e.preview.as_ref().unwrap().nodes.len(), 3);
    assert_eq!(e.state.selection().unwrap().nodes.len(), 2);
    contact(&mut e, Phase::Up, 0, 308., 180., 25.);
    let curve = e.state.selection().unwrap();
    assert_eq!(curve.nodes.len(), 3);
    let world = |p: [f64; 2]| curve.transform() * vello_gpu::kurbo::Point::new(p[0], p[1]);
    assert!(world(curve.nodes[0].p).distance(first) < 0.001);
    assert!(world(curve.nodes[2].p).distance(vello_gpu::kurbo::Point::new(300., 170.)) < 0.001);
    e.undo(false);
    assert_eq!(e.first.len(), 2);
    e.undo(true);
    assert_eq!(e.first.len(), 3);
    e.close_curve();
    assert!(e.state.selection().unwrap().closed);
    e.state.doc.validate().unwrap();
}

#[test]
fn left_handed_panels_and_brush_preview() {
    use sketchcraft::studio::software::Software;
    let mut e = editor();
    e.fit_next = true;
    let mut cpu = Software::default();
    e.workspace.left_handed = true;
    e.panel = Panel::Studio;
    for _ in 0..3 {
        e.time += 0.1;
        cpu.render(&mut e, 1000, 760, 1.).unwrap();
    }
    assert!(e.stage.x0 > 200.);
    let camera = e.camera();
    cpu.render(&mut e, 1000, 760, 1.)
        .unwrap()
        .0
        .save_png("build/studio-preset.png")
        .unwrap();
    e.panel = Panel::None;
    e.workspace.hide_inspector = true;
    for _ in 0..2 {
        e.time += 0.1;
        cpu.render(&mut e, 1000, 760, 1.).unwrap();
    }
    assert!(e.stage.x0 < 20. && e.stage.x1 < 960.);
    assert_eq!(e.camera(), camera);
}
