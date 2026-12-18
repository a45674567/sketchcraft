//! Lifecycle is serialized on one Android HandlerThread per attached viewport.
//! No native handles are exposed to the web layer.
use crate::{gpu, Result};
use jni::{
    objects::{JClass, JObject, JString},
    sys::{jint, jstring},
    JNIEnv,
};
use raw_window_handle::{AndroidNdkWindowHandle, RawWindowHandle};
use std::{
    cell::RefCell,
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    ptr::NonNull,
};

#[link(name = "android")]
extern "C" {
    fn ANativeWindow_fromSurface(
        env: *mut jni::sys::JNIEnv,
        surface: jni::sys::jobject,
    ) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
}
struct Window(NonNull<c_void>);
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: exactly one matching reference was acquired by fromSurface.
        unsafe { ANativeWindow_release(self.0.as_ptr()) }
    }
}
struct Display {
    surface: wgpu::Surface<'static>,
    renderer: gpu::Renderer,
    config: wgpu::SurfaceConfiguration,
    // Rust drops fields in declaration order. Keep the window alive past surface destruction.
    _window: Window,
}
impl Display {
    fn attach(env: &JNIEnv, surface: JObject, w: u32, h: u32) -> Result<Self> {
        if w == 0 || h == 0 || w > 8192 || h > 8192 {
            return Err("Invalid native view size".into());
        }
        // SAFETY: the JNI argument is a live android.view.Surface, retained by the Java host
        // until native teardown. The NDK obtains an independent reference here.
        let handle =
            unsafe { ANativeWindow_fromSurface(env.get_native_interface(), surface.as_raw()) };
        let window = Window(NonNull::new(handle).ok_or("No native window")?);
        let instance = gpu::instance();
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_window_handle: RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(window.0)),
            raw_display_handle: None,
        };
        // SAFETY: the returned surface cannot escape this module or outlive its Window.
        let surface =
            unsafe { instance.create_surface_unsafe(target) }.map_err(|e| e.to_string())?;
        let adapter = gpu::adapter(&instance, Some(&surface))?;
        let mut config = surface
            .get_default_config(&adapter, w, h)
            .ok_or("Vulkan presentation unavailable")?;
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
            .ok_or("Unsupported surface format")?;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1;
        let renderer = gpu::Renderer::new(&adapter, config.format, w, h)?;
        surface.configure(&renderer.device, &config);
        Ok(Self {
            surface,
            renderer,
            config,
            _window: window,
        })
    }
    fn paint(&mut self, text: &str, w: u32, h: u32) -> Result<()> {
        if w == 0 || h == 0 || w > 8192 || h > 8192 {
            return Err("Invalid resize".into());
        }
        if (w, h) != (self.config.width, self.config.height) {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.renderer.device, &self.config);
        }
        use wgpu::CurrentSurfaceTexture::*;
        for _ in 0..2 {
            match self.surface.get_current_texture() {
                Success(frame) | Suboptimal(frame) => {
                    let view = frame.texture.create_view(&Default::default());
                    self.renderer.render(&view, text)?;
                    self.renderer.queue.present(frame);
                    return Ok(());
                }
                Outdated => self.surface.configure(&self.renderer.device, &self.config),
                Timeout | Occluded => return Err("retry".into()),
                _ => return Err("Vulkan surface lost".into()),
            }
        }
        Err("retry".into())
    }
}
thread_local! {static DISPLAY:RefCell<Option<Display>>=const {RefCell::new(None)};}
fn dispatch(env: &mut JNIEnv, f: impl FnOnce(&mut JNIEnv) -> Result<()>) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| f(env)));
    let msg = match result {
        Ok(Ok(())) => return std::ptr::null_mut(),
        Ok(Err(e)) => e,
        Err(_) => "Native renderer failed".into(),
    };
    env.new_string(msg)
        .map(|s| s.into_raw())
        .unwrap_or_default()
}
#[no_mangle]
pub extern "system" fn Java_org_sketchcraft_GpuView_attach(
    mut env: JNIEnv,
    _: JClass,
    surface: JObject,
    w: jint,
    h: jint,
) -> jstring {
    dispatch(&mut env, |env| {
        let display = Display::attach(env, surface, w as u32, h as u32)?;
        DISPLAY.with(|d| d.replace(Some(display)));
        Ok(())
    })
}
#[no_mangle]
pub extern "system" fn Java_org_sketchcraft_GpuView_drawFrame(
    mut env: JNIEnv,
    _: JClass,
    frame: JString,
    w: jint,
    h: jint,
) -> jstring {
    dispatch(&mut env, |env| {
        let text: String = env.get_string(&frame).map_err(|e| e.to_string())?.into();
        DISPLAY.with(|d| {
            d.borrow_mut()
                .as_mut()
                .ok_or("No surface")?
                .paint(&text, w as u32, h as u32)
        })
    })
}
#[no_mangle]
pub extern "system" fn Java_org_sketchcraft_GpuView_detach(_: JNIEnv, _: JClass) {
    let _ = catch_unwind(|| {
        DISPLAY.with(|d| {
            d.take();
        })
    });
}
