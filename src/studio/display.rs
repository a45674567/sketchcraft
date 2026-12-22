use super::editor::Editor;
use crate::{gpu, Result};

/// Artwork and controls share the same device, swapchain and frame.
pub struct Composite {
    pub gpu: gpu::Renderer,
    context: egui::Context,
    overlay: egui_wgpu::Renderer,
    render_issue: Option<String>,
}
impl Composite {
    pub fn new(
        adapter: &wgpu::Adapter,
        format: wgpu::TextureFormat,
        w: u32,
        h: u32,
    ) -> Result<Self> {
        let gpu = gpu::Renderer::new(adapter, format, w, h)?;
        let overlay = egui_wgpu::Renderer::new(&gpu.device, format, Default::default());
        Ok(Self {
            gpu,
            context: egui::Context::default(),
            overlay,
            render_issue: None,
        })
    }
    pub fn render(
        &mut self,
        editor: &mut Editor,
        target: &wgpu::TextureView,
        scale: f32,
    ) -> Result<bool> {
        let [w, h] = [target.texture().width(), target.texture().height()];
        let size = egui::vec2(w as f32, h as f32) / scale;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(editor.time),
            events: std::mem::take(&mut editor.events),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scale);
        let mut output = self.context.run_ui(input, |ui| {
            editor.ui(ui);
            if let Some(reason) = &self.render_issue {
                let center = editor.stage.center();
                ui.painter().text(
                    egui::pos2(center.x as f32, center.y as f32),
                    egui::Align2::CENTER_CENTER,
                    format!(
                        "Cannot display drawing ({}).\nUndo or hide a layer to continue.",
                        reason
                    ),
                    egui::FontId::proportional(16.),
                    egui::Color32::WHITE,
                );
            }
        });
        let again = self.context.has_requested_repaint();
        let jobs = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        let frame = editor.frame([size.x as f64, size.y as f64], &self.gpu);
        let device = &self.gpu.device;
        let queue = &self.gpu.queue;
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                self.overlay.update_texture(device, queue, *id, delta)
            }
        }
        // Keep the controls usable when a document exceeds the GPU cache budget.
        // Recreating the device would lose the UI and fail again on the same frame.
        let issue = self.gpu.render_frame(target, frame).err();
        let changed = self.render_issue != issue;
        self.render_issue = issue;
        let device = &self.gpu.device;
        let queue = &self.gpu.queue;
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [w, h],
            pixels_per_point: output.pixels_per_point,
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let buffers = self
            .overlay
            .update_buffers(device, queue, &mut encoder, &jobs, &screen);
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("SketchCraft controls"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: if self.render_issue.is_some() {
                                wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                            } else {
                                wgpu::LoadOp::Load
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            self.overlay.render(&mut pass, &jobs, &screen);
        }
        queue.submit(buffers.into_iter().chain([encoder.finish()]));
        for id in &output.textures_delta.free {
            self.overlay.free_texture(id)
        }
        output.textures_delta.clear();
        Ok(again || changed)
    }
}
pub struct Display {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    composite: Composite,
    #[cfg(target_os = "android")]
    _window: android_activity::ndk::native_window::NativeWindow,
}
impl Display {
    pub fn new(
        #[cfg(target_os = "android")] window: android_activity::ndk::native_window::NativeWindow,
        #[cfg(target_os = "linux")] window: std::sync::Arc<winit::window::Window>,
        w: u32,
        h: u32,
    ) -> Result<Self> {
        let instance = gpu::instance();
        #[cfg(target_os = "android")]
        let surface = {
            use raw_window_handle::{AndroidNdkWindowHandle, RawWindowHandle};
            let handle = AndroidNdkWindowHandle::new(window.ptr().cast());
            // SAFETY: the owned NDK reference is released after the surface, before
            // returning from the TerminateWindow callback on this same activity thread.
            unsafe {
                instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_window_handle: RawWindowHandle::AndroidNdk(handle),
                    raw_display_handle: None,
                })
            }
            .map_err(|e| e.to_string())?
        };
        #[cfg(target_os = "linux")]
        let surface = instance.create_surface(window).map_err(|e| e.to_string())?;
        let adapter = gpu::adapter(&instance, Some(&surface))?;
        let mut config = surface
            .get_default_config(&adapter, w, h)
            .ok_or("No Vulkan swapchain")?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
                )
            })
            .ok_or("Unsupported Vulkan format")?;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1;
        let composite = Composite::new(&adapter, config.format, w, h)?;
        surface.configure(&composite.gpu.device, &config);
        Ok(Self {
            surface,
            config,
            composite,
            #[cfg(target_os = "android")]
            _window: window,
        })
    }
    pub fn draw(&mut self, editor: &mut Editor, w: u32, h: u32, scale: f32) -> Result<bool> {
        if w == 0 || h == 0 {
            return Ok(false);
        }
        if w != self.config.width || h != self.config.height {
            self.config.width = w;
            self.config.height = h;
            self.surface
                .configure(&self.composite.gpu.device, &self.config)
        }
        use wgpu::CurrentSurfaceTexture::*;
        match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => {
                let view = frame.texture.create_view(&Default::default());
                let again = self.composite.render(editor, &view, scale)?;
                self.composite.gpu.queue.present(frame);
                #[cfg(target_os = "android")]
                if let Some(issue) = &self.composite.render_issue {
                    return Err(issue.clone());
                }
                Ok(again)
            }
            Outdated => {
                self.surface
                    .configure(&self.composite.gpu.device, &self.config);
                Ok(true)
            }
            Timeout => Ok(true),
            Occluded => Ok(false),
            _ => Err("Surface lost".into()),
        }
    }
}
