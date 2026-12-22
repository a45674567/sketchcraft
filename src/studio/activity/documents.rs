//! Storage Access Framework. Only Android's activity-result callback lives in
//! FileActivity. Rust owns intents, returned grants, streams and file conversion.
use super::super::{
    editor::Editor,
    transfers::{Finished, Selection, Transfer},
};
use android_activity::AndroidApp;
use jni::{
    errors::{Error, Result},
    objects::{GlobalRef, JObject, JString},
    JNIEnv, JavaVM,
};
use std::path::Path;

const INTENT: &str = "android/content/Intent";
const CHUNK: usize = 64 * 1024;
fn mime(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tiff" => "image/tiff",
        "tga" => "image/x-tga",
        "pdf" => "application/pdf",
        "svg" => "image/svg+xml",
        "svgz" => "image/svg+xml-compressed",
        "dxf" => "image/vnd.dxf",
        "ora" => "image/openraster",
        "psd" => "image/vnd.adobe.photoshop",
        _ => "application/octet-stream",
    }
}
fn launch(env: &mut JNIEnv, activity: &JObject, request: &Selection) -> Result<()> {
    let (action, kind) = match request {
        Selection::Open(_) => ("android.intent.action.OPEN_DOCUMENT", "*/*"),
        Selection::Save { ext, .. } => ("android.intent.action.CREATE_DOCUMENT", mime(ext)),
    };
    let action = env.new_string(action)?;
    let intent = env.new_object(INTENT, "(Ljava/lang/String;)V", &[(&action).into()])?;
    for (key, arg) in [
        ("addCategory", "android.intent.category.OPENABLE"),
        ("setType", kind),
    ] {
        let value = env.new_string(arg)?;
        env.call_method(
            &intent,
            key,
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[(&value).into()],
        )?;
    }
    if let Selection::Save { filename, .. } = request {
        let key = env.new_string("android.intent.extra.TITLE")?;
        let title = env.new_string(filename)?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[(&key).into(), (&title).into()],
        )?;
    }
    env.call_method(
        activity,
        "choose",
        "(Landroid/content/Intent;)V",
        &[(&intent).into()],
    )?;
    Ok(())
}

struct Grant {
    vm: JavaVM,
    resolver: GlobalRef,
    uri: GlobalRef,
}
enum Outcome {
    Waiting,
    Cancelled,
    Unavailable,
    Selected(Grant),
}
fn check(app: &AndroidApp, start: Option<&Selection>) -> Result<Outcome> {
    // SAFETY: AndroidApp owns valid references during the native event loop.
    // Only managed global references escape the local frame to the worker.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread()?;
    let result = env.with_local_frame(32, |env| {
        if let Some(request) = start {
            launch(env, &activity, request)?;
            return Ok(Outcome::Waiting);
        }
        match env.get_field(&activity, "outcome", "I")?.i()? {
            0 => Ok(Outcome::Waiting),
            2 => Ok(Outcome::Cancelled),
            1 => {
                let uri = env
                    .get_field(&activity, "selected", "Landroid/net/Uri;")?
                    .l()?;
                let scheme = env
                    .call_method(&uri, "getScheme", "()Ljava/lang/String;", &[])?
                    .l()?;
                if string(env, scheme)? != "content" {
                    return Ok(Outcome::Unavailable);
                }
                let resolver = env
                    .call_method(
                        &activity,
                        "getContentResolver",
                        "()Landroid/content/ContentResolver;",
                        &[],
                    )?
                    .l()?;
                Ok(Outcome::Selected(Grant {
                    vm: env.get_java_vm()?,
                    resolver: env.new_global_ref(resolver)?,
                    uri: env.new_global_ref(uri)?,
                }))
            }
            _ => Ok(Outcome::Unavailable),
        }
    });
    if result.is_err() {
        env.exception_clear()?
    }
    result
}

pub(super) fn poll(app: &AndroidApp, e: &mut Editor) -> bool {
    if !matches!(e.transfer, Transfer::Launch(_) | Transfer::Waiting(_)) {
        return false;
    }
    let (req, start) = match std::mem::take(&mut e.transfer) {
        Transfer::Launch(req) => (req, true),
        Transfer::Waiting(req) => (req, false),
        _ => unreachable!(),
    };
    match check(app, start.then_some(&req)) {
        Ok(Outcome::Waiting) => {
            e.transfer = Transfer::Waiting(req);
            return start;
        }
        Ok(Outcome::Cancelled) => e.status = "File selection cancelled".into(),
        Ok(Outcome::Selected(grant)) => {
            let status = if matches!(req, Selection::Open(_)) {
                "Opening file…"
            } else {
                "Saving file…"
            };
            e.run_transfer(status, move || grant.transfer(req))
        }
        _ => e.status = "Android Files unavailable. Use the drawing folder.".into(),
    }
    true
}

fn string(env: &mut JNIEnv, s: JObject) -> Result<String> {
    let s = JString::from(s);
    let text: String = env.get_string(&s)?.into();
    Ok(text)
}

impl Grant {
    fn display_name(&self, env: &mut JNIEnv) -> Result<String> {
        let column = env.new_string("_display_name")?;
        let projection = env.new_object_array(1, "java/lang/String", &column)?;
        let null = JObject::null();
        let cursor = env
            .call_method(
                &self.resolver,
                "query",
                concat!(
                    "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;",
                    "[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;"
                ),
                &[
                    self.uri.as_obj().into(),
                    (&projection).into(),
                    (&null).into(),
                    (&null).into(),
                    (&null).into(),
                ],
            )?
            .l()?;
        if cursor.is_null() {
            return Err(Error::NullPtr("document name"));
        }
        let result = (|| {
            if !env.call_method(&cursor, "moveToFirst", "()Z", &[])?.z()? {
                return Err(Error::NullPtr("document name"));
            }
            let s = env
                .call_method(&cursor, "getString", "(I)Ljava/lang/String;", &[0.into()])?
                .l()?;
            string(env, s)
        })();
        close(env, cursor, result)
    }
    fn read(&self, env: &mut JNIEnv) -> Result<(String, Vec<u8>)> {
        let name = self.display_name(env).unwrap_or_else(|_| {
            let _ = env.exception_clear();
            "Imported".to_string()
        });
        let stream = env
            .call_method(
                &self.resolver,
                "openInputStream",
                "(Landroid/net/Uri;)Ljava/io/InputStream;",
                &[self.uri.as_obj().into()],
            )?
            .l()?;
        if stream.is_null() {
            return Err(Error::NullPtr("input stream"));
        }
        let result = (|| {
            let mut data = Vec::new();
            let buf = env.new_byte_array(CHUNK as i32)?;
            loop {
                let n = env
                    .call_method(&stream, "read", "([B)I", &[(&buf).into()])?
                    .i()?;
                if n == -1 {
                    break;
                }
                if !(1..=CHUNK as i32).contains(&n) {
                    return Err(Error::NullPtr("invalid read"));
                }
                data.extend_from_slice(&env.convert_byte_array(&buf)?[..n as usize]);
                if data.len() > 64_000_000 {
                    break;
                }
            }
            Ok((name, data))
        })();
        close(env, stream, result)
    }
    fn write(&self, env: &mut JNIEnv, data: &[u8]) -> Result<()> {
        // CREATE_DOCUMENT grants a fresh, empty document. Use the default
        // write mode so providers that only support streaming can accept it.
        let stream = env
            .call_method(
                &self.resolver,
                "openOutputStream",
                "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                &[self.uri.as_obj().into()],
            )?
            .l()?;
        if stream.is_null() {
            return Err(Error::NullPtr("output stream"));
        }
        let result = (|| {
            for part in data.chunks(CHUNK) {
                let buf = env.auto_local(env.byte_array_from_slice(part)?);
                env.call_method(&stream, "write", "([B)V", &[(&*buf).into()])?;
            }
            env.call_method(&stream, "flush", "()V", &[])?;
            Ok(())
        })();
        close(env, stream, result)
    }
    fn transfer(&self, request: Selection) -> crate::Result<Finished> {
        let mut env = self.vm.attach_current_thread().map_err(|e| e.to_string())?;
        let result = match &request {
            Selection::Open(_) => self.read(&mut env),
            Selection::Save { filename, data, .. } => self
                .write(&mut env, data)
                .map(|_| (filename.clone(), vec![])),
        };
        let (name, data) = result.map_err(|_| {
            let _ = env.exception_clear();
            "Android could not transfer the file. Check storage and provider access.".to_string()
        })?;
        match request {
            Selection::Open(import) => import.decode(Path::new(&name), data),
            Selection::Save { .. } => Ok(Finished::Saved(name)),
        }
    }
}
fn close<T>(env: &mut JNIEnv, obj: JObject, result: Result<T>) -> Result<T> {
    if result.is_err() {
        env.exception_clear()?
    }
    env.call_method(obj, "close", "()V", &[])?;
    result
}
