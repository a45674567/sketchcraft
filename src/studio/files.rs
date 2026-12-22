use super::model::*;
use crate::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn add_file(z: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, data: &[u8]) -> Result<()> {
    z.start_file(
        name,
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )
    .map_err(msg)?;
    z.write_all(data).map_err(msg)
}
pub fn entry(z: &mut ZipArchive<Cursor<&[u8]>>, name: &str, limit: u64) -> Result<Vec<u8>> {
    let file = z.by_name(name).map_err(msg)?;
    if file.size() > limit {
        return Err("Archive too large".into());
    }
    let mut bytes = vec![];
    file.take(limit + 1).read_to_end(&mut bytes).map_err(msg)?;
    if bytes.len() as u64 > limit {
        return Err("Archive too large".into());
    }
    Ok(bytes)
}
pub fn pack(doc: &Document) -> Result<Vec<u8>> {
    doc.validate()?;
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    let json = serde_json::to_vec(doc).map_err(msg)?;
    if json.len() > 32_000_000 {
        return Err("32 MB project limit reached".into());
    }
    add_file(
        &mut z,
        "manifest.json",
        br#"{"format":"SketchCraft","version":1}"#,
    )?;
    add_file(&mut z, "document.json", &json)?;
    Ok(z.finish().map_err(msg)?.into_inner())
}
pub fn unpack(bytes: &[u8]) -> Result<Document> {
    let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(msg)?;
    let manifest: serde_json::Value =
        serde_json::from_slice(&entry(&mut z, "manifest.json", 4096)?).map_err(msg)?;
    if manifest["format"] != "SketchCraft" || manifest["version"] != 1 {
        return Err("Unknown project format".into());
    }
    let doc: Document =
        serde_json::from_slice(&entry(&mut z, "document.json", 32_000_000)?).map_err(msg)?;
    doc.validate()?;
    Ok(doc)
}
pub fn encode(img: &image::RgbaImage, format: image::ImageFormat) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    if matches!(format, image::ImageFormat::Jpeg) {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 94)
            .encode_image(&image::DynamicImage::ImageRgba8(img.clone()).to_rgb8())
            .map_err(msg)?;
    } else {
        img.write_to(&mut out, format).map_err(msg)?
    }
    Ok(out.into_inner())
}
pub fn image_mark(img: &image::RgbaImage, x: f64, y: f64) -> Result<Mark> {
    let bytes = encode(img, image::ImageFormat::Png)?;
    png_mark(img, x, y, bytes)
}
fn png_mark(img: &image::RgbaImage, x: f64, y: f64, bytes: Vec<u8>) -> Result<Mark> {
    if bytes.len() > 23_900_000 {
        return Err("Image exceeds project size limit".into());
    }
    serde_json::from_value(json!({"kind":"image","alpha":1,"color":"#000000","box":[x,y,x+img.width() as f64,y+img.height() as f64],"tiles":[[x,y,STANDARD.encode(bytes)]]})).map_err(msg)
}
pub fn decode(data: &[u8], ext: &str) -> Result<image::RgbaImage> {
    if super::photo::is_photo(data, ext) {
        return super::photo::decode(data);
    }
    let mut r = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(msg)?;
    if r.format().is_none() {
        if let Some(fmt) = image::ImageFormat::from_extension(ext) {
            r.set_format(fmt)
        }
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(160_000_000);
    r.limits(limits);
    let img = r.decode().map_err(msg)?;
    if u64::from(img.width()) * u64::from(img.height()) > 16_777_216 {
        return Err("Image exceeds 16 megapixels".into());
    }
    Ok(img.into_rgba8())
}
pub fn open(path: &Path) -> Result<Document> {
    open_page(path, 1)
}
pub fn open_page(path: &Path, page: usize) -> Result<Document> {
    if fs::metadata(path).map_err(msg)?.len() > 64_000_000 {
        return Err("File exceeds 64 MB".into());
    }
    open_bytes(
        path,
        read_limited(fs::File::open(path).map_err(msg)?)?,
        page,
    )
}
// Document providers can return a pipe with no reported length.
pub fn read_limited(input: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    input.take(64_000_001).read_to_end(&mut data).map_err(msg)?;
    if data.len() > 64_000_000 {
        return Err("File exceeds 64 MB".into());
    }
    if data.is_empty() {
        return Err("Empty document".into());
    }
    Ok(data)
}
pub fn open_bytes(path: &Path, data: Vec<u8>, page: usize) -> Result<Document> {
    if data.len() > 64_000_000 {
        return Err("File exceeds 64 MB".into());
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Image");
    use super::{exchange, layered};
    if data.starts_with(b"PK") {
        return layered::archive(name, &data);
    }
    if ext == "dxf" {
        return super::cad::read(name, &data);
    }
    if data.starts_with(b"8BPS") {
        return layered::read_psd(name, &data);
    }
    if data.starts_with(b"%PDF-") {
        return exchange::pdf_page(name, data, page);
    }
    if matches!(ext.as_str(), "svg" | "svgz") {
        return exchange::read_svg(name, &data);
    }
    if super::photo::is_photo(&data, &ext) {
        let img = super::photo::decode(&data)?;
        drop(data);
        let bytes = encode(&img, image::ImageFormat::Png)?;
        // A noisy 12 MP photo may exceed the embedded PNG budget even if
        // its HEIC is small. Only then reduce to fit uncompressed RGBA.
        if bytes.len() > 23_900_000 {
            drop(bytes);
            let scale = (5_600_000. / img.width() as f64 / img.height() as f64)
                .sqrt()
                .min(1.);
            let resized = image::imageops::resize(
                &img,
                ((img.width() as f64 * scale) as u32).max(1),
                ((img.height() as f64 * scale) as u32).max(1),
                image::imageops::FilterType::Triangle,
            );
            return layered::flat(name, resized);
        }
        let mut d = Document::blank(name, img.width(), img.height());
        d.layer(0)
            .items
            .push(std::sync::Arc::new(png_mark(&img, 0., 0., bytes)?));
        d.validate()?;
        return Ok(d);
    }
    layered::flat(name, decode(&data, &ext)?)
}
pub fn output(d: &Document, key: &str) -> Result<Vec<u8>> {
    use super::{exchange, layered, raster};
    if key == "sketchcraft" {
        return pack(d);
    }
    d.validate()?;
    let data = match key {
        "dxf" => super::cad::write(d)?,
        "psd" => layered::psd(d)?,
        "ora" => layered::ora(d)?,
        "pdf" => exchange::pdf(d)?,
        "svg" | "svgz" => exchange::svg(d, key == "svgz")?,
        "transparent" => encode(&raster::render(d, false)?, image::ImageFormat::Png)?,
        _ => encode(
            &raster::render(d, key != "tga")?,
            image::ImageFormat::from_extension(key).ok_or("Unknown format")?,
        )?,
    };
    if data.len() > 64_000_000 {
        return Err("Export exceeds 64 MB".into());
    }
    Ok(data)
}
pub fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let temp = path.with_file_name(format!(
        ".{}.part",
        path.file_name()
            .ok_or("Missing filename")?
            .to_string_lossy()
    ));
    let mut f = fs::File::create(&temp).map_err(msg)?;
    f.write_all(bytes).map_err(msg)?;
    f.sync_all().map_err(msg)?;
    drop(f);
    fs::rename(temp, path).map_err(msg)
}
pub fn export(dir: &Path, name: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
    export_stream(dir, name, ext, bytes)
}
pub(super) fn export_stream(
    dir: &Path,
    name: &str,
    ext: &str,
    mut input: impl Read,
) -> Result<PathBuf> {
    let name = safe_name(name);
    for i in 0..10000 {
        let path = dir.join(if i == 0 {
            format!("{name}.{ext}")
        } else {
            format!("{name} ({i}).{ext}")
        });
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                std::io::copy(&mut input, &mut f)
                    .and_then(|_| f.sync_all())
                    .map_err(msg)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(msg(e)),
        }
    }
    Err("Too many exports with this name".into())
}
pub fn safe_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || " .-_".contains(*c))
        .take(48)
        .collect();
    let name = if name.trim_matches([' ', '.']).is_empty() {
        "Drawing"
    } else {
        name.trim_matches([' ', '.'])
    };
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let d = Document::sample();
        let bytes = pack(&d).unwrap();
        assert_eq!(&bytes[30..43], b"manifest.json");
        let other = unpack(&bytes).unwrap();
        assert_eq!(other.layers.len(), d.layers.len());
        assert_eq!(other.layers[0].items.len(), d.layers[0].items.len());
        let mut bad = bytes;
        bad[47] ^= 1;
        assert!(unpack(&bad).is_err())
    }
    #[test]
    fn legacy_fixture() {
        if let Ok(file) = std::env::var("SKETCHCRAFT_PROJECT") {
            let d = open(Path::new(&file)).unwrap();
            let bytes = pack(&d).unwrap();
            fs::write("build/rust-roundtrip.sketchcraft", bytes).unwrap()
        }
    }
}
