//! Android platform glue. Android owns the Activity, Rust owns the event loop.
use super::{
    display::Display,
    editor::{Contact, Editor, Panel, Phase},
};
use android_activity::{input::*, AndroidApp, InputStatus, MainEvent, PollEvent};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

// Android/media/<package> can be reached from Files without broad storage access.
fn media(app: &AndroidApp) -> jni::errors::Result<PathBuf> {
    use jni::objects::{JObject, JObjectArray, JString};
    // SAFETY: the VM and Activity global reference belong to the live AndroidApp.
    // This local wrapper is only borrowed during this call and never deletes it.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;
    env.with_local_frame(12, |e| {
        let array = JObjectArray::from(
            e.call_method(&activity, "getExternalMediaDirs", "()[Ljava/io/File;", &[])?
                .l()?,
        );
        if e.get_array_length(&array)? == 0 {
            return Err(jni::errors::Error::NullPtr("media directory"));
        }
        let file = e.get_object_array_element(&array, 0)?;
        let path = JString::from(
            e.call_method(file, "getAbsolutePath", "()Ljava/lang/String;", &[])?
                .l()?,
        );
        let text: String = e.get_string(&path)?.into();
        Ok(PathBuf::from(text))
    })
}
mod documents;
mod predictor;
use predictor::Predictor;
fn input(app: &AndroidApp, editor: &mut Editor, scale: f32, predictor: &mut Predictor, api: i32) {
    let Ok(mut events) = app.input_events_iter() else {
        return;
    };
    while events.next(|event| match event {
        InputEvent::MotionEvent(m) => {
            let action = m.action();
            if action == MotionAction::Cancel {
                editor.interrupt();
                predictor.reset();
                return InputStatus::Handled;
            }
            for p in m.pointers() {
                let phase = match action {
                    MotionAction::Down | MotionAction::PointerDown
                        if p.pointer_index() == m.pointer_index() =>
                    {
                        Phase::Down
                    }
                    MotionAction::Up | MotionAction::PointerUp
                        if p.pointer_index() == m.pointer_index() =>
                    {
                        Phase::Up
                    }
                    MotionAction::Move => Phase::Move,

                    MotionAction::HoverEnter
                    | MotionAction::HoverMove
                    | MotionAction::ButtonPress
                    | MotionAction::ButtonRelease => Phase::Hover,
                    MotionAction::HoverExit => Phase::Leave,
                    _ => continue,
                };
                let finger = match p.tool_type() {
                    ToolType::Finger => true,
                    ToolType::Palm => continue,
                    _ => false,
                };
                let barrel =
                    m.button_state().stylus_primary() || m.button_state().stylus_secondary();
                let mut send =
                    |phase: Phase, x: f32, y: f32, pressure: f32, tilt: f32, angle: f32, t: i64| {
                        let degrees = tilt.to_degrees();
                        editor.input(
                            Contact {
                                phase,
                                finger,
                                id: p.pointer_id() + if finger { 100 } else { 0 },
                                barrel,
                                sample: [
                                    (x / scale) as f64,
                                    (y / scale) as f64,
                                    pressure as f64,
                                    (degrees * angle.sin()) as f64,
                                    (-degrees * angle.cos()) as f64,
                                    t as f64 / 1e6,
                                ],
                            },
                            p.tool_type() == ToolType::Eraser,
                        )
                    };
                if !finger && phase == Phase::Move {
                    for h in p.history() {
                        send(
                            phase,
                            h.x(),
                            h.y(),
                            h.pressure(),
                            h.axis_value(Axis::Tilt),
                            h.orientation(),
                            h.event_time(),
                        )
                    }
                }
                send(
                    phase,
                    p.x(),
                    p.y(),
                    p.pressure(),
                    p.axis_value(Axis::Tilt),
                    p.orientation(),
                    m.event_time(),
                );
            }
            predictor.update(app, editor, m, scale, api);
            InputStatus::Handled
        }
        InputEvent::KeyEvent(k) if k.key_code() == Keycode::Back && editor.panel != Panel::None => {
            if k.action() == KeyAction::Up {
                editor.cancel();
                editor.panel = Panel::None
            }
            InputStatus::Handled
        }
        _ => InputStatus::Unhandled,
    }) {}
}
#[no_mangle]
fn android_main(app: AndroidApp) {
    let dir = media(&app)
        .ok()
        .or_else(|| app.external_data_path())
        .or_else(|| app.internal_data_path())
        .expect("App data directory");
    let _ = std::fs::create_dir_all(&dir);
    let mut editor = Editor::new(dir);
    let start = Instant::now();
    let mut predictor = Predictor::default();
    let api = app.config().sdk_version();
    let mut display = None;
    let mut active = false;
    let mut running = true;
    let mut redraw = true;
    while running {
        let mut init = false;
        let scale = app.config().density().unwrap_or(160).clamp(120, 640) as f32 / 160.;
        let timeout = if active && redraw {
            Some(Duration::from_millis(1))
        } else if active && editor.timed() {
            Some(Duration::from_millis(32))
        } else if active && editor.dirty {
            Some(Duration::from_millis(125))
        } else {
            None
        };
        app.poll_events(timeout, |event| {
            if let PollEvent::Main(event) = event {
                redraw = true;
                match event {
                    MainEvent::InitWindow { .. } => init = true,
                    MainEvent::TerminateWindow { .. } => {
                        display = None;
                        init = false;
                        predictor.reset();
                        editor.interrupt()
                    }
                    MainEvent::Resume { .. } | MainEvent::GainedFocus => active = true,
                    MainEvent::Pause | MainEvent::LostFocus | MainEvent::Stop => {
                        active = false;
                        predictor.reset();
                        editor.interrupt();
                        editor.save()
                    }
                    MainEvent::SaveState { .. } => editor.save(),
                    MainEvent::Destroy => {
                        running = false;
                        display = None;
                        init = false;
                        editor.save()
                    }
                    MainEvent::LowMemory => {
                        editor.history.clear();
                        editor.redo.clear()
                    }
                    MainEvent::InputAvailable => {
                        editor.time = start.elapsed().as_secs_f64();
                        input(&app, &mut editor, scale, &mut predictor, api)
                    }
                    _ => (),
                }
            }
        });
        redraw |= editor.tick(start.elapsed().as_secs_f64());
        redraw |= editor.autosave();
        if active && running {
            redraw |= documents::poll(&app, &mut editor);
        }
        if !active || !running || !redraw {
            continue;
        }
        let Some(window) = app.native_window() else {
            redraw = false;
            continue;
        };
        let (w, h) = (window.width().max(0) as u32, window.height().max(0) as u32);
        if w == 0 || h == 0 {
            redraw = false;
            continue;
        }
        if init || display.is_none() {
            match Display::new(window, w, h) {
                Ok(d) => display = Some(d),
                Err(e) => {
                    eprintln!("Vulkan initialization failed: {e}");
                    redraw = false;
                    continue;
                }
            }
        }
        if let Some(d) = &mut display {
            match d.draw(&mut editor, w, h, scale) {
                Ok(again) => redraw = again,
                Err(e) => {
                    eprintln!("Presentation failed: {e}");
                    display = None;
                    redraw = false
                }
            }
        }
    }
}
