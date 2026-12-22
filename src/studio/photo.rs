//! Import still HEIF/AVIF photos through the platform codecs.
use crate::Result;
use image::RgbaImage;
use libloading::Library;
use std::ffi::c_void;

pub fn is_photo(bytes: &[u8], ext: &str) -> bool {
    if matches!(
        ext,
        "heif" | "heic" | "avif" | "hif" | "avifs" | "heifs" | "heics"
    ) {
        return true;
    }
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let size = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    bytes[8..size.min(bytes.len()).clamp(8, 256)]
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .any(|(i, b)| {
            i != 1
                && matches!(
                    b,
                    b"avif" | b"avis" | b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
                )
        })
}

fn target(w: i32, h: i32) -> Result<(u32, u32)> {
    if w <= 0 || h <= 0 || w > 65535 || h > 65535 || w as i64 * h as i64 > 128_000_000 {
        return Err("Invalid or oversized photo".into());
    }
    let scale = 1f64
        .min(4096. / w.max(h) as f64)
        .min((12_000_000. / w as f64 / h as f64).sqrt());
    Ok((
        ((w as f64 * scale) as u32).max(1),
        ((h as f64 * scale) as u32).max(1),
    ))
}

type Handle = *mut c_void;
struct Resource(Handle, unsafe extern "C" fn(Handle));
impl Drop for Resource {
    fn drop(&mut self) {
        // SAFETY: a successful constructor transfers one reference and its
        // matching release function. The library remains loaded until drop.
        unsafe { (self.1)(self.0) }
    }
}
macro_rules! symbol {
    ($lib:ident,$name:ident,($($arg:ty),*) $(->$ret:ty)?) => {
        *$lib.get::<unsafe extern "C" fn($($arg),*) $(->$ret)?>(concat!(stringify!($name),"\0").as_bytes())
            .map_err(|_|"Photo codec unavailable")?
    };
}
#[cfg(target_os = "android")]
pub fn decode(data: &[u8]) -> Result<RgbaImage> {
    // SAFETY: public NDK imagedecoder.h signatures, dynamically resolved to keep
    // Android < 11 launchable. Both input and decoder outlive decodeImage.
    unsafe {
        let lib =
            Library::new("libjnigraphics.so").map_err(|_| "Android image decoder unavailable")?;
        let delete = symbol!(lib, AImageDecoder_delete, (Handle));
        let create = symbol!(lib,AImageDecoder_createFromBuffer,(*const u8,usize,*mut Handle)->i32);
        let mut raw = std::ptr::null_mut();
        if create(data.as_ptr(), data.len(), &mut raw) != 0 || raw.is_null() {
            return Err("Damaged photo or HEIF/AVIF unsupported on this device".into());
        }
        let decoder = Resource(raw, delete);
        let header = symbol!(lib,AImageDecoder_getHeaderInfo,(Handle)->Handle)(decoder.0);
        let w = symbol!(lib,AImageDecoderHeaderInfo_getWidth,(Handle)->i32)(header);
        let h = symbol!(lib,AImageDecoderHeaderInfo_getHeight,(Handle)->i32)(header);
        let (width, height) = target(w, h)?;
        // ANDROID_BITMAP_FORMAT_RGBA_8888, ADATASPACE_SRGB.
        if symbol!(lib,AImageDecoder_setAndroidBitmapFormat,(Handle,i32)->i32)(raw, 1) != 0
            || symbol!(lib,AImageDecoder_setDataSpace,(Handle,i32)->i32)(raw, 142671872) != 0
            || symbol!(lib,AImageDecoder_setTargetSize,(Handle,i32,i32)->i32)(
                raw,
                width as i32,
                height as i32,
            ) != 0
        {
            return Err("Cannot prepare this photo".into());
        }
        // Some decoders cannot resize straight alpha. In that case convert the
        // premultiplied output once here, before the project's PNG encoding.
        let straight =
            symbol!(lib,AImageDecoder_setUnpremultipliedRequired,(Handle,bool)->i32)(raw, true)
                == 0;
        let mut img = RgbaImage::new(width, height);
        let stride = width as usize * 4;
        if symbol!(lib,AImageDecoder_decodeImage,(Handle,*mut u8,usize,usize)->i32)(
            raw,
            img.as_mut_ptr(),
            stride,
            img.len(),
        ) != 0
        {
            return Err("Could not decode HEIF/AVIF pixels".into());
        }
        if !straight {
            for pixel in img.pixels_mut() {
                let a = pixel[3] as u16;
                if a > 0 && a < 255 {
                    for c in &mut pixel.0[..3] {
                        *c = ((*c as u16 * 255 + a / 2) / a).min(255) as u8
                    }
                }
            }
        }
        Ok(img)
    }
}

#[cfg(target_os = "linux")]
pub fn decode(data: &[u8]) -> Result<RgbaImage> {
    #[derive(Clone, Copy)]
    #[repr(C)]
    struct Error {
        code: i32,
        subcode: i32,
        message: *const std::ffi::c_char,
    }
    // SAFETY: libheif 1.x public C ABI. Keep the backing input, context,
    // primary handle and decoded image alive until the RGBA rows are copied.
    unsafe {
        let lib = Library::new("libheif.so.1")
            .map_err(|_| "Install libheif with HEVC and AV1 decoders")?;
        let free = symbol!(lib, heif_context_free, (Handle));
        let release = symbol!(lib, heif_image_handle_release, (Handle));
        let release_image = symbol!(lib, heif_image_release, (Handle));
        let ctx = symbol!(lib,heif_context_alloc,()->Handle)();
        if ctx.is_null() {
            return Err("Cannot allocate photo decoder".into());
        }
        let context = Resource(ctx, free);
        let null = std::ptr::null_mut();
        let read = symbol!(lib,heif_context_read_from_memory_without_copy,(Handle,*const u8,usize,Handle)->Error);
        if read(context.0, data.as_ptr(), data.len(), null).code != 0 {
            return Err("Invalid photo container".into());
        }
        let mut handle = null;
        if symbol!(lib,heif_context_get_primary_image_handle,(Handle,*mut Handle)->Error)(
            ctx,
            &mut handle,
        )
        .code
            != 0
            || handle.is_null()
        {
            return Err("Missing primary photo".into());
        }
        let primary = Resource(handle, release);
        let w = symbol!(lib,heif_image_handle_get_width,(Handle)->i32)(primary.0);
        let h = symbol!(lib,heif_image_handle_get_height,(Handle)->i32)(primary.0);
        let (tw, th) = target(w, h)?;
        if w as i64 * h as i64 > 32_000_000 {
            return Err("Photo exceeds 32 megapixels".into());
        }
        let mut img = null;
        // heif_colorspace_RGB, heif_chroma_interleaved_RGBA, heif_channel_interleaved.
        if symbol!(lib,heif_decode_image,(Handle,*mut Handle,i32,i32,Handle)->Error)(
            handle, &mut img, 1, 11, null,
        )
        .code
            != 0
            || img.is_null()
        {
            return Err("Cannot decode photo. Check HEVC and AV1 codec support.".into());
        }
        let image = Resource(img, release_image);
        let mut stride = 0;
        let pixels = symbol!(lib,heif_image_get_plane_readonly,(Handle,i32,*mut i32)->*const u8)(
            image.0,
            10,
            &mut stride,
        );
        if pixels.is_null()
            || stride < w * 4
            || symbol!(lib,heif_image_get_width,(Handle,i32)->i32)(img, 10) != w
            || symbol!(lib,heif_image_get_height,(Handle,i32)->i32)(img, 10) != h
        {
            return Err("Unexpected photo dimensions".into());
        }
        let mut out = RgbaImage::new(w as u32, h as u32);
        for (row, dest) in out.chunks_exact_mut(w as usize * 4).enumerate() {
            dest.copy_from_slice(std::slice::from_raw_parts(
                pixels.add(row * stride as usize),
                dest.len(),
            ))
        }
        if out.dimensions() == (tw, th) {
            Ok(out)
        } else {
            Ok(image::imageops::resize(
                &out,
                tw,
                th,
                image::imageops::FilterType::Triangle,
            ))
        }
    }
}
