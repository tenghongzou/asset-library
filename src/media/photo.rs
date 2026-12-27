use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Result, anyhow, bail};
use chrono::{Local, NaiveDateTime, TimeZone};
use exif::{In, Tag, Value as Ev};
use image::metadata::Orientation;
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use resvg::{tiny_skia, usvg};

use super::{Extracted, Tools, ffmpeg};

fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_alloc = Some(1 << 30);
    l
}

fn decode(bytes: &[u8], ext: &str) -> Result<DynamicImage> {
    let mut r = ImageReader::new(Cursor::new(bytes));
    if let Some(f) = ImageFormat::from_extension(ext) {
        r.set_format(f); // TGA 沒有檔頭標記，只能靠副檔名
    }
    let mut r = r.with_guessed_format()?;
    r.limits(limits());
    Ok(r.decode()?)
}

/// HDR/EXR 是線性光，直接轉 8 位元會太暗。
fn tone(img: DynamicImage) -> DynamicImage {
    let curve = |v: f32| {
        let v = v.max(0.0);
        let v = v / (1.0 + v * 0.25);
        v.powf(1.0 / 2.2)
    };
    match img {
        DynamicImage::ImageRgb32F(mut b) => {
            b.pixels_mut().for_each(|p| p.0 = p.0.map(curve));
            DynamicImage::ImageRgb8(DynamicImage::ImageRgb32F(b).to_rgb8())
        }
        DynamicImage::ImageRgba32F(mut b) => {
            b.pixels_mut().for_each(|p| {
                let a = p.0[3];
                p.0 = p.0.map(curve);
                p.0[3] = a;
            });
            DynamicImage::ImageRgba8(DynamicImage::ImageRgba32F(b).to_rgba8())
        }
        other => other,
    }
}

pub fn raster(tools: &Tools, path: &Path, ext: &str, bytes: &[u8]) -> Result<Extracted> {
    let mut out = Extracted::default();
    let orientation = read_exif(bytes, &mut out);
    let img = match decode(bytes, ext) {
        Ok(mut img) => {
            img.apply_orientation(orientation);
            tone(img)
        }
        // HEIC、AVIF、JXL、DDS 等由 ffmpeg 嘗試；它會自行處理旋轉
        Err(first) => ffmpeg::still(tools, path).map_err(|e| anyhow!("{first}；ffmpeg：{e}"))?,
    };
    out.width = Some(img.width());
    out.height = Some(img.height());
    out.image = Some(img);
    Ok(out)
}

pub fn raw(bytes: &[u8]) -> Result<Extracted> {
    let mut out = Extracted::default();
    let orientation = read_exif(bytes, &mut out);
    let at = largest_jpeg(bytes).ok_or_else(|| anyhow!("RAW 檔內沒有可用的預覽圖"))?;
    let mut img = decode(&bytes[at..], "jpg")?;
    img.apply_orientation(orientation);
    out.width = Some(img.width());
    out.height = Some(img.height());
    out.put("preview", "RAW 內嵌預覽");
    out.image = Some(img);
    Ok(out)
}

/// 找出內嵌 JPEG 中最大的一張。只接受一般 JPEG（SOF0～2）；
/// RAW 感光資料可能是無損 JPEG（SOF3），無法直接顯示。
fn largest_jpeg(b: &[u8]) -> Option<usize> {
    let mut best: Option<(u32, usize)> = None;
    let mut i = 0;
    while i + 4 < b.len() {
        if b[i] == 0xFF && b[i + 1] == 0xD8 && b[i + 2] == 0xFF {
            if let Some(area) = jpeg_area(&b[i..]) {
                if best.is_none_or(|(a, _)| area > a) {
                    best = Some((area, i));
                }
            }
        }
        i += 1;
    }
    best.map(|(_, at)| at)
}

fn jpeg_area(b: &[u8]) -> Option<u32> {
    let mut p = 2;
    while p + 9 < b.len() {
        if b[p] != 0xFF {
            return None;
        }
        let marker = b[p + 1];
        match marker {
            0xFF => {
                p += 1;
                continue;
            }
            0xC0..=0xC2 => {
                let h = u16::from_be_bytes([b[p + 5], b[p + 6]]) as u32;
                let w = u16::from_be_bytes([b[p + 7], b[p + 8]]) as u32;
                return (b[p + 4] == 8 && w > 0 && h > 0).then_some(w * h);
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xD8..=0xDA => return None,
            _ => p += 2 + u16::from_be_bytes([b[p + 2], b[p + 3]]) as usize,
        }
    }
    None
}

fn read_exif(bytes: &[u8], out: &mut Extracted) -> Orientation {
    let none = Orientation::NoTransforms;
    let Ok(ex) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) else { return none };
    let text = |tag: Tag| -> Option<String> {
        match &ex.get_field(tag, In::PRIMARY)?.value {
            Ev::Ascii(v) => {
                let s = String::from_utf8_lossy(v.first()?);
                let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
                (!s.is_empty()).then(|| s.to_owned())
            }
            _ => None,
        }
    };
    let shown = |tag: Tag| -> Option<String> {
        let f = ex.get_field(tag, In::PRIMARY)?;
        Some(f.display_value().with_unit(&ex).to_string())
    };
    if let Some(t) = text(Tag::DateTimeOriginal) {
        out.taken_at = NaiveDateTime::parse_from_str(&t, "%Y:%m:%d %H:%M:%S")
            .ok()
            .and_then(|d| Local.from_local_datetime(&d).earliest())
            .map(|d| d.timestamp_millis());
    }
    for (key, v) in [
        ("camera", text(Tag::Model)),
        ("lens", text(Tag::LensModel)),
        ("aperture", shown(Tag::FNumber)),
        ("shutter", shown(Tag::ExposureTime)),
        ("iso", shown(Tag::PhotographicSensitivity)),
        ("focal", shown(Tag::FocalLength)),
    ] {
        if let Some(v) = v {
            out.put(key, v);
        }
    }
    ex.get_field(Tag::Orientation, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .and_then(|v| Orientation::from_exif(v as u8))
        .unwrap_or(none)
}

/// 第一次遇到 SVG 文字時才載入系統字型。
fn fonts() -> &'static usvg::FontdbResolver {
    static DB: OnceLock<usvg::FontdbResolver> = OnceLock::new();
    DB.get_or_init(|| {
        usvg::FontdbResolver::new(|| {
            let mut db = usvg::fontdb::Database::new();
            db.load_system_fonts();
            db
        })
    })
}

pub fn svg(bytes: &[u8]) -> Result<Extracted> {
    let mut res = usvg::Resolvers { font: fonts(), ..Default::default() };
    // SVG 可以引用外部檔案；素材來源不一定可信，一律不載入
    res.image_href.resolve_string = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default(), &res)?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if !(w > 0.0 && h > 0.0) {
        bail!("SVG 沒有有效尺寸");
    }
    let scale = 2048.0 / w.max(h);
    let (pw, ph) = (((w * scale) as u32).max(1), ((h * scale) as u32).max(1));
    let mut pm = tiny_skia::Pixmap::new(pw, ph).ok_or_else(|| anyhow!("SVG 尺寸無效"))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pm.as_mut());
    let raw = pm.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    let img = image::RgbaImage::from_raw(pw, ph, raw.collect()).ok_or_else(|| anyhow!("SVG 轉換失敗"))?;
    Ok(Extracted {
        width: Some(w.round() as u32),
        height: Some(h.round() as u32),
        image: Some(img.into()),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let mut v = Vec::new();
        DynamicImage::new_rgb8(w, h).write_to(&mut Cursor::new(&mut v), ImageFormat::Jpeg).unwrap();
        v
    }

    #[test]
    fn raw_uses_largest_embedded_jpeg() {
        let mut b = vec![0u8; 100];
        b.extend(jpeg(16, 12));
        b.extend([0xFF, 0xD8, 0xFF, 0xC3, 0, 17, 8, 0xFF, 0xFF, 0xFF, 0xFF, 0]); // 無損 JPEG，要跳過
        b.extend(jpeg(640, 480));
        b.extend([7u8; 50]);
        let e = raw(&b).unwrap();
        assert_eq!((e.width, e.height), (Some(640), Some(480)));
        assert!(raw(&[0u8; 64]).is_err());
    }

    #[test]
    fn svg_renders_with_original_size() {
        let e = svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="100" height="50" fill="red"/></svg>"#).unwrap();
        assert_eq!((e.width, e.height), (Some(100), Some(50)));
        assert_eq!(e.image.unwrap().to_rgba8().get_pixel(500, 500).0, [255, 0, 0, 255]);
    }
}
