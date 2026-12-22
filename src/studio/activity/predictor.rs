//! NativeActivity supplies an AInputEvent. Rebuild a single-stylus MotionEvent
//! through public Android SDK methods for API 34's MotionPredictor.
use super::Editor;
use android_activity::{
    input::{MotionAction, MotionEvent, ToolType},
    AndroidApp,
};
use jni::{
    errors::Result,
    objects::{GlobalRef, JObject, JValue},
    JNIEnv, JavaVM,
};
use vello_gpu::kurbo::Point;

const PREDICTOR: &str = "android/view/MotionPredictor";
const EVENT: &str = "android/view/MotionEvent";
const PROPS: &str = "android/view/MotionEvent$PointerProperties";
const COORDS: &str = "android/view/MotionEvent$PointerCoords";
// Reuse the Android pointer objects across batches in one stroke.
struct Stroke {
    predictor: GlobalRef,
    props: GlobalRef,
    coords: GlobalRef,
    positions: GlobalRef,
}
#[derive(Default)]
pub(super) struct Predictor {
    active: Option<Stroke>,
    id: Option<i32>,
}
impl Predictor {
    pub(super) fn reset(&mut self) {
        *self = Self::default()
    }
    pub(super) fn update(
        &mut self,
        app: &AndroidApp,
        e: &mut Editor,
        m: &MotionEvent<'_>,
        scale: f32,
        api: i32,
    ) {
        if m.pointer_count() != 1
            || matches!(
                m.action(),
                MotionAction::Cancel | MotionAction::Up | MotionAction::PointerUp
            )
        {
            self.reset();
            return;
        }
        if !matches!(m.action(), MotionAction::Down | MotionAction::Move) {
            return;
        }
        let p = m.pointer_at_index(0);
        let id = p.pointer_id();
        if p.tool_type() != ToolType::Stylus || !e.can_predict(id) {
            self.reset();
            return;
        }
        if m.action() == MotionAction::Down {
            self.reset();
            self.id = Some(id);
        }
        if self.id != Some(id) {
            return;
        }
        if api >= 34 && (m.action() == MotionAction::Down || self.active.is_some()) {
            match self.record(app, m) {
                Ok(candidate) if self.active.is_some() => {
                    e.prediction_source = "Android MotionPredictor";
                    if let Some((x, y, at)) = candidate {
                        e.predict(
                            id,
                            Some((
                                Point::new((x / scale) as f64, (y / scale) as f64),
                                at as f64,
                            )),
                        );
                    }
                    return;
                }
                _ => self.active = None,
            }
        }
        e.prediction_source = "Rust estimate · 8 ms";
        if m.action() == MotionAction::Move {
            e.predict(id, None)
        }
    }
    fn record(&mut self, app: &AndroidApp, m: &MotionEvent<'_>) -> Result<Option<(f32, f32, i64)>> {
        // SAFETY: both borrowed handles are valid on the live application
        // thread. The only reference retained across events is a JNI GlobalRef.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
        let mut env = vm.attach_current_thread()?;
        let result = env.with_local_frame(48, |env| self.record_batch(app, m, env));
        if result.is_err() && env.exception_check()? {
            env.exception_clear()?
        }
        result
    }
    fn record_batch(
        &mut self,
        app: &AndroidApp,
        m: &MotionEvent<'_>,
        env: &mut JNIEnv,
    ) -> Result<Option<(f32, f32, i64)>> {
        let id = m.device_id();
        let source = u32::from(m.source()) as i32;
        let down = m.action() == MotionAction::Down;
        let p = m.pointer_at_index(0);
        if down {
            // SAFETY: the Activity global reference is borrowed only during this call.
            let context = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
            let predictor = env.new_object(
                PREDICTOR,
                "(Landroid/content/Context;)V",
                &[(&context).into()],
            )?;
            if !env
                .call_method(
                    &predictor,
                    "isPredictionAvailable",
                    "(II)Z",
                    &[id.into(), source.into()],
                )?
                .z()?
            {
                return Ok(None);
            }
            let prop = env.new_object(PROPS, "()V", &[])?;
            env.set_field(&prop, "id", "I", p.pointer_id().into())?;
            env.set_field(&prop, "toolType", "I", JValue::Int(2))?; // TOOL_TYPE_STYLUS
            let props = env.new_object_array(1, PROPS, &prop)?;
            let coords = env.new_object(COORDS, "()V", &[])?;
            let positions = env.new_object_array(1, COORDS, &coords)?;
            self.active = Some(Stroke {
                predictor: env.new_global_ref(predictor)?,
                props: env.new_global_ref(props)?,
                coords: env.new_global_ref(coords)?,
                positions: env.new_global_ref(positions)?,
            });
        }
        let Some(Stroke {
            predictor,
            props,
            coords,
            positions,
        }) = self.active.as_ref()
        else {
            return Ok(None);
        };
        let mut samples = p
            .history()
            .map(|h| (h.event_time(), h.x(), h.y(), h.pressure()))
            .chain(std::iter::once((
                m.event_time(),
                p.x(),
                p.y(),
                p.pressure(),
            )));
        let (t, x, y, pressure) = samples.next().unwrap();
        env.set_field(coords, "x", "F", x.into())?;
        env.set_field(coords, "y", "F", y.into())?;
        env.set_field(coords, "pressure", "F", pressure.into())?;
        let event = env
            .call_static_method(
                EVENT,
                "obtain",
                concat!(
                    "(JJII[Landroid/view/MotionEvent$PointerProperties;",
                    "[Landroid/view/MotionEvent$PointerCoords;IIFFIIII)Landroid/view/MotionEvent;"
                ),
                &[
                    (m.down_time() / 1_000_000).into(),
                    (t / 1_000_000).into(),
                    JValue::Int(if down { 0 } else { 2 }),
                    1.into(),
                    props.as_obj().into(),
                    positions.as_obj().into(),
                    0.into(),
                    0.into(),
                    1f32.into(),
                    1f32.into(),
                    id.into(),
                    0.into(),
                    source.into(),
                    0.into(),
                ],
            )?
            .l()?;
        for (t, x, y, pressure) in samples {
            env.call_method(
                &event,
                "addBatch",
                "(JFFFFI)V",
                &[
                    (t / 1_000_000).into(),
                    x.into(),
                    y.into(),
                    pressure.into(),
                    0f32.into(),
                    0.into(),
                ],
            )?;
        }
        env.call_method(
            predictor,
            "record",
            "(Landroid/view/MotionEvent;)V",
            &[(&event).into()],
        )?;
        recycle(env, &event)?;
        if down {
            return Ok(None);
        }
        let now = env
            .call_static_method("android/os/SystemClock", "uptimeMillis", "()J", &[])?
            .j()?;
        let candidate = env
            .call_method(
                predictor,
                "predict",
                "(J)Landroid/view/MotionEvent;",
                &[((now + 8) * 1_000_000).into()],
            )?
            .l()?;
        if candidate.is_null() {
            return Ok(None);
        }
        let point = if env
            .call_method(&candidate, "getPointerCount", "()I", &[])?
            .i()?
            == 1
            && env
                .call_method(&candidate, "getPointerId", "(I)I", &[0.into()])?
                .i()?
                == p.pointer_id()
        {
            Some((
                env.call_method(&candidate, "getX", "()F", &[])?.f()?,
                env.call_method(&candidate, "getY", "()F", &[])?.f()?,
                env.call_method(&candidate, "getEventTime", "()J", &[])?
                    .j()?,
            ))
        } else {
            None
        };
        recycle(env, &candidate)?;
        Ok(point)
    }
}
fn recycle(env: &mut JNIEnv, event: &JObject) -> Result<()> {
    env.call_method(event, "recycle", "()V", &[])?;
    Ok(())
}
