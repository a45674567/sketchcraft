//! Linux host for testing the same Rust editor that runs under NativeActivity.
#[cfg(target_os = "linux")]
mod desktop {
    use sketchcraft::studio::{
        display::Display,
        editor::{Contact, Editor, Panel, Phase},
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
        keyboard::{Key, ModifiersState, NamedKey},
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
        mods: ModifiersState,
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
            self.editor.device_dark = window.theme() == Some(winit::window::Theme::Dark);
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
                WindowEvent::ThemeChanged(theme) => {
                    e.device_dark = theme == winit::window::Theme::Dark
                }
                WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
                WindowEvent::KeyboardInput { event, .. } => {
                    let name = match &event.logical_key {
                        Key::Named(NamedKey::Escape) => "escape",
                        Key::Named(NamedKey::Space) => "space",
                        Key::Named(NamedKey::Tab) => "tab",
                        Key::Named(NamedKey::Enter) => "enter",
                        Key::Named(NamedKey::Delete | NamedKey::Backspace) => "delete",
                        Key::Character(c) => c.as_str(),
                        _ => return,
                    };
                    let cmd = self.mods.control_key() || self.mods.super_key();
                    if event.state == ElementState::Released {
                        if name == "space" {
                            e.space_pan = false
                        }
                    } else if e.panel != Panel::None && name != "escape" {
                        let code = match event.logical_key {
                            Key::Named(NamedKey::Backspace) => Some(egui::Key::Backspace),
                            Key::Named(NamedKey::Delete) => Some(egui::Key::Delete),
                            Key::Named(NamedKey::Enter) => Some(egui::Key::Enter),
                            Key::Named(NamedKey::ArrowLeft) => Some(egui::Key::ArrowLeft),
                            Key::Named(NamedKey::ArrowRight) => Some(egui::Key::ArrowRight),
                            _ if cmd && name == "a" => Some(egui::Key::A),
                            _ => None,
                        };
                        if let Some(key) = code {
                            for pressed in [true, false] {
                                e.events.push(egui::Event::Key {
                                    key,
                                    physical_key: None,
                                    pressed,
                                    repeat: false,
                                    modifiers: egui::Modifiers {
                                        command: cmd,
                                        shift: self.mods.shift_key(),
                                        ..Default::default()
                                    },
                                })
                            }
                        } else if !cmd {
                            if let Some(t) = event.text {
                                e.events.push(egui::Event::Text(t.to_string()))
                            }
                        }
                    } else if !event.repeat {
                        e.shortcut(&name.to_lowercase(), cmd, self.mods.shift_key());
                    }
                }
                WindowEvent::DroppedFile(path) => {
                    e.place = false;
                    e.open_local(path)
                }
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
            if self.editor.autosave() {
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
            mods: Default::default(),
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
