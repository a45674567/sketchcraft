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
