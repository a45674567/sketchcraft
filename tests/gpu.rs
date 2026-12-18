//! Run explicitly on a machine with a Vulkan driver (software Vulkan is fine).
use serde_json::json;
use sketchcraft::gpu;

fn read(gpu: &gpu::Renderer, texture: &wgpu::Texture) -> Vec<u8> {
    let size = texture.size();
    let row = size.width * 4;
    assert_eq!(row % 256, 0);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * size.height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        size,
    );
    gpu.queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    let pixels = buffer.slice(..).get_mapped_range().unwrap().to_vec();
    buffer.unmap();
    pixels
}
#[test]
#[ignore = "requires Vulkan"]
fn composite() {
    let instance = gpu::instance();
    let adapter = gpu::adapter(&instance, None).unwrap();
    eprintln!("Adapter: {:?}", adapter.get_info());
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = gpu::Renderer::new(&adapter, format, 256, 256).unwrap();
    let target = renderer.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 256,
            height: 256,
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
    let pixels = |x: usize, y: usize| {
        let i = (y * 256 + x) * 4;
        i..i + 4
    };
    let brush = sketchcraft::execute(
        r#"{"op":"stroke","kind":"paint","points":[[60,60,1,0,0,0],[95,60,1,0,0,1]],"width":25,"smoothing":0,"seed":7,"rgb":[0,0,255]}"#,
    );
    let brush: serde_json::Value = serde_json::from_str(&brush).unwrap();
    let mut frame = json!({
        "screen":[256,256],"top":0,"board":[200,200],"camera":[1,0,0,1,0,0],"paper":"#ffffff",
        "layers":[{"ids":[2,3],"opacity":1,"blend":"normal"},{"ids":[1],"opacity":1,"blend":"normal"}],
        "add":[
        [1,{"kind":"path","d":"M10 10H190V190H10Z","transform":[1,0,0,1,0,0],"color":"#ff0000","alpha":1}],
        [2,{"kind":"paint","tiles":brush["tiles"],"transform":[1,0,0,1,0,0],"color":"#0000ff","alpha":1}],
        [3,{"kind":"erase","tiles":brush["tiles"],"transform":[1,0,0,1,25,0],"color":"#000000","alpha":1}]]
    });
    renderer.render(&view, &frame.to_string()).unwrap();
    let output = read(&renderer, &target);
    assert_eq!(output[pixels(5, 5)], [255, 255, 255, 255]);
    assert_eq!(output[pixels(60, 60)], [0, 0, 255, 255]);
    assert_eq!(output[pixels(90, 60)], [255, 0, 0, 255]);
    assert_eq!(output[pixels(220, 220)], [241, 242, 238, 255]);
    let mut curves = frame.clone();
    curves["layers"][0]["ids"] = json!([2, 3, 8]);
    curves["add"] = json!([[8,{"kind":"curve","transform":[1,0,0,1,0,0],"alpha":1,"width":8,"color":"#00ff00","d":"M30 150C30 50 130 50 130 150"}]]);
    renderer.render(&view, &curves.to_string()).unwrap();
    let output = read(&renderer, &target);
    assert_eq!(output[pixels(80, 75)], [0, 255, 0, 255]);
    assert_eq!(output[pixels(80, 120)], [255, 0, 0, 255]);
    let mut masked = frame.clone();
    masked["dark"] = json!(true);
    masked["layers"][0]["mask"] = json!([4, 5]);
    masked["add"] = json!([
      [4,{"kind":"maskHide","transform":[1,0,0,1,0,0],"alpha":1,"color":"#000000","d":"M50 40H76V80H50Z"}],
      [5,{"kind":"maskRestore","transform":[1,0,0,1,0,0],"alpha":1,"color":"#000000","d":"M64 40H76V80H64Z"}]
    ]);
    renderer.render(&view, &masked.to_string()).unwrap();
    let output = read(&renderer, &target);
    assert_eq!(output[pixels(220, 220)], [21, 25, 29, 255]);
    assert_eq!(output[pixels(5, 5)], [255, 255, 255, 255]);
    assert_eq!(output[pixels(60, 60)], [255, 0, 0, 255]);
    assert_eq!(output[pixels(68, 60)], [0, 0, 255, 255]);
    masked["add"] = json!([]);
    masked["live"] = json!({"layer":0,"kind":"maskRestore","points":[[60,60,1,0,0,0]],"color":"#000000","alpha":1,"width":10,"seed":3,"smoothing":0});
    renderer.render(&view, &masked.to_string()).unwrap();
    assert_eq!(read(&renderer, &target)[pixels(60, 60)], [0, 0, 255, 255]);
    frame["add"] = json!([]);
    frame["layers"][0]["opacity"] = json!(0.5);
    frame["camera"][4] = json!(10);
    frame["live"] = json!({"layer":1,"kind":"ink","points":[[20,30,1,0,0,0],[80,30,1,0,0,1]],"color":"#00ff00","width":10,"seed":1,"alpha":1,"smoothing":0});
    renderer.render(&view, &frame.to_string()).unwrap();
    let output = read(&renderer, &target);
    assert_eq!(output[pixels(55, 30)], [0, 255, 0, 255]);
    assert!((125..=130).contains(&output[pixels(70, 60)][2]));
    let mut delta = frame.clone();
    delta["live"]["offset"] = json!(2);
    delta["live"]["points"] = json!([]);
    delta["live"]["prediction"] = json!([130, 30, 1, 0, 0, 2]);
    renderer.render(&view, &delta.to_string()).unwrap();
    assert_eq!(read(&renderer, &target)[pixels(120, 30)], [0, 255, 0, 255]);
    delta["live"]["prediction"] = json!(null);
    delta["live"]["points"] = json!([[80, 100, 1, 0, 0, 3]]);
    renderer.render(&view, &delta.to_string()).unwrap();
    let output = read(&renderer, &target);
    assert_eq!(output[pixels(120, 30)], [255, 0, 0, 255]);
    assert_eq!(output[pixels(90, 90)], [0, 255, 0, 255]);
    frame["live"]["kind"] = json!("pencil");
    renderer.render(&view, &frame.to_string()).unwrap();
    let output = read(&renderer, &target);
    assert!((30..80).any(|x| (1..255).contains(&output[pixels(x, 30)][1])));
    renderer.render(&view, &frame.to_string()).unwrap();
    assert_eq!(read(&renderer, &target), output);
    // Simulate leaving the document before loading another viewport starting at ID 1.
    frame["layers"] = json!([]);
    frame["live"] = json!(null);
    renderer.render(&view, &frame.to_string()).unwrap();
    if let Ok(file) = std::env::var("SKETCHCRAFT_FRAME") {
        let input = std::fs::read_to_string(file).unwrap();
        let target = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 2560,
                height: 1600,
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
        renderer.render(&view, &input).unwrap();
        let output = read(&renderer, &target);
        assert_ne!(output[(300 * 2560 + 300) * 4..][..4], [255, 0, 0, 255]);
        assert_ne!(output[(1250 * 2560 + 870) * 4..][..4], [241, 242, 238, 255]);
        let mut png =
            png::Encoder::new(std::fs::File::create("build/gpu.png").unwrap(), 2560, 1600);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()
            .unwrap()
            .write_image_data(&output)
            .unwrap();
    }
}
