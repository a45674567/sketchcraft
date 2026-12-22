use super::super::{controls::Field, model::rgb};
use super::{AndroidApp, Editor, Panel};
use jni::{
    errors::Result,
    objects::{JObject, JString},
    JavaVM,
};

fn exchange(app: &AndroidApp, start: Option<(&str, &str, bool)>) -> Result<Option<Option<String>>> {
    // SAFETY: AndroidApp owns the VM and activity for this event-loop invocation.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;
    let result = env.with_local_frame(12, |env| {
        if let Some((title, text, numeric)) = start {
            let label = env.new_string(title)?;
            let initial = env.new_string(text)?;
            env.call_method(
                &activity,
                "edit",
                "(Ljava/lang/String;Ljava/lang/String;Z)V",
                &[(&label).into(), (&initial).into(), numeric.into()],
            )?;
            return Ok(None);
        }
        match env.get_field(&activity, "editOutcome", "I")?.i()? {
            0 => Ok(None),
            1 => {
                let value = JString::from(
                    env.get_field(&activity, "value", "Ljava/lang/String;")?
                        .l()?,
                );
                let text: String = env.get_string(&value)?.into();
                Ok(Some(Some(text)))
            }
            2 => Ok(Some(None)),
            _ => Err(jni::errors::Error::NullPtr("text input")),
        }
    });
    if result.is_err() {
        env.exception_clear()?
    }
    result
}
pub(super) fn poll(app: &AndroidApp, e: &mut Editor) -> bool {
    let Some((field, waiting)) = e.drafts.field.take() else {
        return false;
    };
    let data = match field {
        Field::Name => ("Name", e.next_name.clone(), false),
        Field::Hex => (
            "Hex color",
            if e.panel == Panel::Artboard {
                e.drafts.paper.clone()
            } else {
                e.drafts.hex.clone()
            },
            false,
        ),
        Field::Width => ("Width", e.new_size[0].to_string(), true),
        Field::Height => ("Height", e.new_size[1].to_string(), true),
        Field::Page => ("PDF page", e.pdf_page.to_string(), true),
    };
    match exchange(app, (!waiting).then_some((data.0, &data.1, data.2))) {
        Ok(None) => {
            e.drafts.field = Some((field, true));
            return false;
        }
        Ok(Some(None)) => (),
        Err(_) => e.status = "Android text input unavailable".into(),
        Ok(Some(Some(value))) => {
            let value = value.trim();
            match field {
                Field::Name => e.next_name = value.chars().take(100).collect(),
                Field::Hex => {
                    let s = format!("#{}", value.strip_prefix('#').unwrap_or(value));
                    match rgb(&s) {
                        Ok(_) if e.panel == Panel::Artboard => e.drafts.paper = s,
                        Ok(c) => e.mix(c),
                        Err(_) => e.status = "Enter six hex digits".into(),
                    }
                }
                Field::Page => match value.parse() {
                    Ok(n @ 1..=100000) => e.pdf_page = n,
                    _ => e.status = "Invalid page".into(),
                },
                Field::Width | Field::Height => match value.parse() {
                    Ok(n @ 1..=8192) if n >= 16 || e.panel == Panel::Artboard => {
                        e.new_size[usize::from(matches!(field, Field::Height))] = n
                    }
                    _ => e.status = "Use 16 to 8192 pixels".into(),
                },
            }
        }
    }
    true
}
