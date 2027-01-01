//! Image optimization on upload. Sizes, quality and format come from the organization's settings.
use anyhow::{Result, anyhow};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType, metadata::Orientation};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Profile { pub max_width: u32, pub max_height: u32, pub quality: u8, pub format: String }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Settings { pub enabled: bool, pub web: Profile, pub scan: Profile, pub strip_metadata: bool, pub keep_original: bool }

impl Default for Settings {
    /// Web: 1920 px covers a full-width photo on ordinary screens; WebP at 82 looks the same as the source at a
    /// fraction of the size. Scans keep more pixels so that small print and the machine-readable zone stay sharp.
    fn default() -> Self {
        Self { enabled: true, web: Profile { max_width: 1920, max_height: 1920, quality: 82, format: "webp".into() }, scan: Profile { max_width: 2560, max_height: 2560, quality: 88, format: "webp".into() }, strip_metadata: true, keep_original: false }
    }
}
impl Settings {
    pub fn problem(&self) -> Option<(&'static str, &'static str)> {
        for p in [&self.web, &self.scan] {
            if !(200..=8000).contains(&p.max_width) || !(200..=8000).contains(&p.max_height) { return Some(("maxWidth", "Use a size from 200 to 8000 pixels")); }
            if !(40..=100).contains(&p.quality) { return Some(("quality", "Use a quality from 40 to 100")); }
            if !["webp", "jpeg", "original"].contains(&p.format.as_str()) { return Some(("format", "Choose WebP, JPEG or the original format")); }
        }
        None
    }
}
pub struct Optimized { pub bytes: Vec<u8>, pub mime: &'static str, pub width: u32, pub height: u32, pub changed: bool }

pub fn is_image(mime: &str) -> bool { ["image/jpeg", "image/png", "image/webp", "image/tiff", "image/bmp"].contains(&mime) }

/// Decoding limits stop an image that is small on disk but enormous in memory.
pub fn decode(bytes: &[u8]) -> Result<(DynamicImage, Orientation, ImageFormat)> {
    let mut r = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(400 * 1024 * 1024);
    r.limits(limits);
    let format = r.format().ok_or_else(|| anyhow!("unknown image format"))?;
    let mut d = r.into_decoder()?;
    let o = d.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((DynamicImage::from_decoder(d)?, o, format))
}
fn has_metadata(bytes: &[u8]) -> bool { exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).is_ok() }

/// CPU-bound; call it from a blocking thread.
pub fn optimize(bytes: &[u8], mime: &'static str, s: &Settings, p: &Profile) -> Result<Optimized> {
    let (mut img, orientation, source) = decode(bytes)?;
    let turned = orientation != Orientation::NoTransforms;
    img.apply_orientation(orientation);
    let (w, h) = (img.width(), img.height());
    if !s.enabled { return Ok(Optimized { bytes: bytes.to_vec(), mime, width: w, height: h, changed: false }); }
    let shrink = w > p.max_width || h > p.max_height;
    if shrink { img = img.resize(p.max_width, p.max_height, FilterType::Lanczos3); }
    let target = match p.format.as_str() { "webp" => ImageFormat::WebP, "jpeg" => ImageFormat::Jpeg, _ => if matches!(source, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP) { source } else { ImageFormat::WebP } };
    let (out, out_mime): (Vec<u8>, &'static str) = match target {
        ImageFormat::Jpeg => {
            // JPEG has no transparency: put the picture on white instead of letting it turn black.
            let rgba = img.to_rgba8();
            let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
            for (x, y, px) in rgba.enumerate_pixels() { let a = u32::from(px[3]); let m = |c: u8| ((u32::from(c) * a + 255 * (255 - a)) / 255) as u8; rgb.put_pixel(x, y, image::Rgb([m(px[0]), m(px[1]), m(px[2])])); }
            let mut v = Vec::new();
            JpegEncoder::new_with_quality(&mut v, p.quality).encode_image(&rgb)?;
            (v, "image/jpeg")
        }
        ImageFormat::Png => { let mut v = Cursor::new(Vec::new()); img.write_to(&mut v, ImageFormat::Png)?; (v.into_inner(), "image/png") }
        _ => {
            let rgba = img.to_rgba8();
            let (rw, rh) = (rgba.width(), rgba.height());
            (webp::Encoder::from_rgba(&rgba, rw, rh).encode(f32::from(p.quality)).to_vec(), "image/webp")
        }
    };
    // A file that is already smaller is left alone, unless it carries metadata or needs turning.
    if !shrink && !turned && out.len() >= bytes.len() && !(s.strip_metadata && has_metadata(bytes)) { return Ok(Optimized { bytes: bytes.to_vec(), mime, width: w, height: h, changed: false }); }
    Ok(Optimized { bytes: out, mime: out_mime, width: img.width(), height: img.height(), changed: true })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// A photo-like picture: gradients with fine detail, which PNG stores badly.
    pub fn photo(w: u32, h: u32, f: ImageFormat) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, ((x * 7 + y * 13) % 64 + 90) as u8]));
        let mut v = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(img).write_to(&mut v, f).unwrap();
        v.into_inner()
    }
    #[test]
    fn large_photos_shrink_to_the_configured_box() {
        let src = photo(3000, 1500, ImageFormat::Jpeg);
        let s = Settings::default();
        let o = optimize(&src, "image/jpeg", &s, &s.web).unwrap();
        assert_eq!((o.width, o.height, o.mime), (1920, 960, "image/webp"));
        assert!(o.bytes.len() < src.len(), "{} < {}", o.bytes.len(), src.len());
        assert_eq!(decode(&o.bytes).unwrap().2, ImageFormat::WebP);
    }
    #[test]
    fn small_images_are_never_enlarged_and_settings_are_respected() {
        let src = photo(400, 300, ImageFormat::Png);
        let s = Settings { web: Profile { max_width: 1920, max_height: 1920, quality: 70, format: "jpeg".into() }, ..Settings::default() };
        let o = optimize(&src, "image/png", &s, &s.web).unwrap();
        assert_eq!((o.width, o.height, o.mime), (400, 300, "image/jpeg"));
        let off = Settings { enabled: false, ..s.clone() };
        let same = optimize(&src, "image/png", &off, &off.web).unwrap();
        assert!(!same.changed && same.bytes == src);
    }
    #[test]
    fn quality_changes_the_size() {
        let src = photo(1200, 900, ImageFormat::Png);
        let at = |q| { let s = Settings::default(); optimize(&src, "image/png", &s, &Profile { quality: q, ..s.web.clone() }).unwrap().bytes.len() };
        assert!(at(50) < at(95));
    }
    #[test]
    fn location_data_is_removed_and_rotation_is_applied() {
        // A JPEG with an EXIF block: orientation 6 (turn right) and a GPS reference.
        let jpeg = photo(300, 200, ImageFormat::Jpeg);
        let tiff: Vec<u8> = [b"II*\0\x08\0\0\0\x02\0".to_vec(), vec![0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0], vec![0x25, 0x88, 4, 0, 1, 0, 0, 0, 38, 0, 0, 0], vec![0; 4], vec![1, 0, 1, 0, 2, 0, 2, 0, 0, 0, b'N', 0, 0, 0, 0, 0, 0, 0]].concat();
        let seg: Vec<u8> = [b"Exif\0\0".to_vec(), tiff].concat();
        let mut with = jpeg[..2].to_vec();
        with.extend([0xff, 0xe1]); with.extend(((seg.len() + 2) as u16).to_be_bytes()); with.extend(&seg); with.extend(&jpeg[2..]);
        assert!(has_metadata(&with));
        let s = Settings::default();
        let o = optimize(&with, "image/jpeg", &s, &s.web).unwrap();
        assert!(!has_metadata(&o.bytes) && o.changed);
        assert_eq!((o.width, o.height), (200, 300), "turned upright");
    }
    #[test]
    fn oversized_dimensions_are_refused_before_decoding() {
        let mut png = photo(16, 16, ImageFormat::Png);
        png[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        assert!(decode(&png).is_err());
    }
}
