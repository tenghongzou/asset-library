use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use image::DynamicImage;

use super::{Extracted, Tools, ffmpeg};

fn be32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// PSD／PSB：優先用 ffmpeg 解出合併後的完整影像，失敗再用檔案內嵌的小縮圖。
pub fn psd(tools: &Tools, path: &Path) -> Result<Extracted> {
    let mut f = File::open(path)?;
    let mut head = [0u8; 30];
    f.read_exact(&mut head).context("檔案不完整")?;
    if &head[..4] != b"8BPS" {
        bail!("不是有效的 PSD 檔");
    }
    let mut out = Extracted {
        height: be32(&head, 14).map(|v| v as u32),
        width: be32(&head, 18).map(|v| v as u32),
        ..Default::default()
    };
    let mode = match head[25] {
        1 => "灰階",
        2 => "索引色",
        3 => "RGB",
        4 => "CMYK",
        9 => "Lab",
        _ => "其他",
    };
    out.put("color_mode", mode);
    out.put("bit_depth", head[23]);

    let is_psd = head[5] == 1; // 2 是 PSB，ffmpeg 不支援
    let full = if is_psd { ffmpeg::still(tools, path).ok() } else { None };
    out.image = match full {
        Some(i) => Some(i),
        None => {
            let color_len = be32(&head, 26).unwrap_or(0) as i64;
            f.seek(SeekFrom::Current(color_len))?;
            let mut len = [0u8; 4];
            f.read_exact(&mut len)?;
            let len = u32::from_be_bytes(len).min(64 << 20) as u64;
            let mut res = Vec::new();
            f.take(len).read_to_end(&mut res)?;
            out.put("preview", "內嵌縮圖");
            psd_thumbnail(&res)
        }
    };
    if out.image.is_none() {
        out.meta.remove("preview");
    }
    Ok(out)
}

/// 影像資源區塊 1036 是 JPEG 縮圖（前 28 位元組為檔頭）。
fn psd_thumbnail(b: &[u8]) -> Option<DynamicImage> {
    let mut p = 0;
    while b.get(p..p + 4)? == b"8BIM" {
        let id = u16::from_be_bytes([*b.get(p + 4)?, *b.get(p + 5)?]);
        let name = *b.get(p + 6)? as usize + 1;
        let at = p + 6 + name + name % 2;
        let len = be32(b, at)?;
        let data = b.get(at + 4..(at + 4).checked_add(len)?)?;
        if id == 1036 {
            return image::load_from_memory(data.get(28..)?).ok();
        }
        p = at + 4 + len + len % 2;
    }
    None
}

pub fn pdf(path: &Path) -> Result<Extracted> {
    let (img, pages, (w, h)) = render_pdf(path)?;
    let mut out = Extracted { width: Some(w), height: Some(h), image: Some(img), ..Default::default() };
    out.put("pages", pages);
    Ok(out)
}

/// 大多數 .ai 檔同時是 PDF；不是的話取 XMP 裡的縮圖。
pub fn ai(path: &Path, bytes: Option<&[u8]>) -> Result<Extracted> {
    if bytes.is_some_and(|b| b.starts_with(b"%PDF")) {
        if let Ok(e) = pdf(path) {
            return Ok(e);
        }
    }
    let mut out = Extracted::default();
    if let Some(img) = bytes.and_then(xmp_thumbnail) {
        out.put("preview", "內嵌縮圖");
        out.image = Some(img);
    }
    Ok(out)
}

fn xmp_thumbnail(b: &[u8]) -> Option<DynamicImage> {
    let find = |hay: &[u8], n: &[u8]| hay.windows(n.len()).position(|w| w == n);
    let open = b"<xmpGImg:image>";
    let start = find(b, open)? + open.len();
    let rest = &b[start..];
    let raw = &rest[..find(rest, b"</xmpGImg:image>")?];
    // XMP 會用 &#xA; 換行
    let text = String::from_utf8_lossy(raw).replace("&#xA;", "");
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let jpg = base64::engine::general_purpose::STANDARD.decode(clean).ok()?;
    image::load_from_memory(&jpg).ok()
}

/// 使用 Windows 內建的 PDF 引擎，不需要另外安裝軟體。
#[cfg(windows)]
fn render_pdf(path: &Path) -> Result<(DynamicImage, u32, (u32, u32))> {
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    use windows::core::HSTRING;

    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join().map_err(|e| anyhow!("無法開啟 PDF：{e}"))?;
    let pages = doc.PageCount()?;
    if pages == 0 {
        bail!("PDF 沒有頁面");
    }
    let page = doc.GetPage(0)?;
    let size = page.Size()?;
    let opts = PdfPageRenderOptions::new()?;
    let scale = 1600.0 / size.Width.max(size.Height).max(1.0);
    opts.SetDestinationWidth((size.Width * scale).max(1.0) as u32)?;
    opts.SetDestinationHeight((size.Height * scale).max(1.0) as u32)?;
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &opts)?.join()?;
    let len = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(len)?.join()?;
    let mut buf = vec![0u8; len as usize];
    reader.ReadBytes(&mut buf)?;
    Ok((image::load_from_memory(&buf)?, pages, (size.Width as u32, size.Height as u32)))
}

#[cfg(not(windows))]
fn render_pdf(_: &Path) -> Result<(DynamicImage, u32, (u32, u32))> {
    bail!("此平台尚未支援 PDF 預覽")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_psd_resources_are_safe() {
        assert!(psd_thumbnail(b"").is_none());
        assert!(psd_thumbnail(b"8BIM").is_none());
        assert!(psd_thumbnail(b"8BIM\x04\x0c\0\0\xff\xff\xff\xff1234").is_none());
    }

    #[test]
    fn xmp_thumbnail_with_escaped_newlines() {
        let mut jpg = Vec::new();
        DynamicImage::new_rgb8(20, 10)
            .write_to(&mut std::io::Cursor::new(&mut jpg), image::ImageFormat::Jpeg)
            .unwrap();
        let mut b64 = base64::engine::general_purpose::STANDARD.encode(jpg);
        b64.insert_str(40, "&#xA;");
        let doc = format!("%!PS <xmpGImg:image>{b64}</xmpGImg:image>");
        assert_eq!(xmp_thumbnail(doc.as_bytes()).unwrap().width(), 20);
    }
}
