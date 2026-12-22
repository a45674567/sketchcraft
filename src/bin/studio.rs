//! Linux host for testing the same Rust editor that runs under NativeActivity.
#[cfg(target_os = "linux")]
mod desktop {
    use sketchcraft::studio::{
        display::Display,
        editor::{Contact, Editor, Panel, Phase},
        files,
    };
    use std::{
        path::PathBuf,
        sync::Arc,
        time::{Duration, Instant},
    };
    use vello_gpu::kurbo::Point;
    use winit::{
        application::ApplicationHandler,
        event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
        keyboard::{Key, NamedKey},
        window::{Window, WindowId},
    };
    struct Studio {
        window: Option<Arc<Window>>,
        display: Option<Display>,
        editor: Editor,
        start: Instant,
        point: Point,
        down: bool,
        erase: bool,
    }
    impl Studio {
        fn send(&mut self, phase: Phase) {
            let p = self.point;
            self.editor.contact(Contact {
                phase,
                finger: false,
                id: 0,
                barrel: self.erase,
                sample: [
                    p.x,
                    p.y,
                    1.,
                    0.,
                    0.,
                    self.start.elapsed().as_secs_f64() * 1000.,
                ],
            })
        }
    }
    impl ApplicationHandler for Studio {
        fn resumed(&mut self, el: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let window = Arc::new(
                el.create_window(
                    Window::default_attributes()
                        .with_title("SketchCraft Rust")
                        .with_inner_size(winit::dpi::LogicalSize::new(1280., 800.)),
                )
                .expect("Window"),
            );
            let s = window.inner_size();
            self.display =
                Some(Display::new(window.clone(), s.width, s.height).expect("Vulkan display"));
            self.window = Some(window);
        }
        fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
            let Some(window) = self.window.clone() else {
                return;
            };
            let scale = window.scale_factor();
            let e = &mut self.editor;
            e.time = self.start.elapsed().as_secs_f64();
            match event {
                WindowEvent::CloseRequested => {
                    e.save();
                    el.exit();
                    return;
                }
                WindowEvent::RedrawRequested => {
                    let s = window.inner_size();
                    if let Some(d) = self.display.as_mut() {
                        match d.draw(e, s.width, s.height, scale as f32) {
                            Ok(true) => window.request_redraw(),
                            Ok(false) => (),
                            Err(why) => eprintln!("{why}"),
                        }
                    }
                    return;
                }
                WindowEvent::CursorMoved { position, .. } => {
                    self.point = Point::new(position.x / scale, position.y / scale);
                    self.send(if self.down { Phase::Move } else { Phase::Hover })
                }
                WindowEvent::CursorLeft { .. } => self.send(Phase::Leave),
                WindowEvent::MouseInput { state, button, .. } => {
                    self.down = state == ElementState::Pressed;
                    self.erase = button == MouseButton::Right;
                    self.send(if self.down { Phase::Down } else { Phase::Up });
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let y = match delta {
                        MouseScrollDelta::LineDelta(_, v) => v * 28.,
                        MouseScrollDelta::PixelDelta(p) => p.y as f32,
                    };
                    if e.panel == Panel::None && e.stage.contains(self.point) {
                        e.anchor(
                            self.point,
                            e.camera().inverse() * self.point,
                            e.zoom * (y as f64 * 0.004).exp(),
                            e.angle,
                        )
                    } else {
                        e.events.push(egui::Event::MouseWheel {
                            phase: egui::TouchPhase::Move,
                            source: egui::MouseWheelSource::Wheel,
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0., y),
                            modifiers: Default::default(),
                        })
                    }
                }
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed =>
                {
                    match event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            e.cancel();
                            e.panel = Panel::None
                        }
                        Key::Named(NamedKey::Backspace) => {
                            e.next_name.pop();
                        }
                        Key::Character(c) if e.panel == Panel::New => {
                            e.events.push(egui::Event::Text(c.to_string()))
                        }
                        Key::Character(c) if e.panel == Panel::None => match c.as_str() {
                            "z" => e.undo(false),
                            "y" => e.undo(true),
                            "0" => e.fit(),
                            "b" => e.tool("ink"),
                            "n" => e.tool("curve"),
                            "v" => e.tool("select"),
                            "e" => e.tool("erase"),
                            "q" => e.panel = Panel::Quick,
                            _ => (),
                        },
                        _ => (),
                    }
                }
                WindowEvent::DroppedFile(path) => match files::open(&path) {
                    Ok(doc) => e.replace(doc),
                    Err(err) => e.status = err,
                },
                WindowEvent::Focused(false) => {
                    e.interrupt();
                    self.down = false;
                    e.save()
                }
                WindowEvent::Resized(_) => (),
                _ => return,
            }
            window.request_redraw();
        }
        fn about_to_wait(&mut self, el: &ActiveEventLoop) {
            if self.editor.tick(self.start.elapsed().as_secs_f64()) {
                if let Some(w) = &self.window {
                    w.request_redraw()
                }
            }
            if self.editor.dirty && self.editor.time >= self.editor.dirty_at {
                self.editor.save();
                if let Some(w) = &self.window {
                    w.request_redraw()
                }
            }
            el.set_control_flow(if self.editor.timed() {
                ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(32))
            } else if self.editor.dirty {
                ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(150))
            } else {
                ControlFlow::Wait
            });
        }
    }
    pub fn run() {
        let path = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("Drawings"));
        std::fs::create_dir_all(&path).expect("Drawing directory");
        let mut studio = Studio {
            window: None,
            display: None,
            editor: Editor::new(path),
            start: Instant::now(),
            point: Point::ZERO,
            down: false,
            erase: false,
        };
        EventLoop::new().unwrap().run_app(&mut studio).unwrap()
    }
}
fn main() {
    #[cfg(target_os = "linux")]
    desktop::run();
    #[cfg(not(target_os = "linux"))]
    eprintln!("The desktop host requires Linux. For Android, use scripts/android.sh.");
}
