//! 從檔案取出縮圖與中繼資料。每種格式失敗時都只影響該檔案。

mod design;
mod ffmpeg;
mod font;
mod photo;

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use image::{DynamicImage, imageops::FilterType};
use serde_json::{Map, Value};

use crate::kinds;
use crate::storage::Storage;

pub use ffmpeg::Tools;

/// 小於這個大小的檔案一次讀進記憶體，指紋與解碼共用，不必讀兩次磁碟。
const IN_MEMORY: u64 = 200 << 20;
/// 超過這個大小只取樣計算指紋（大型影片整份讀完太久）。
const FULL_HASH: u64 = 32 << 20;
const SAMPLE: usize = 1 << 20;

#[derive(Default)]
pub struct Extracted {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<i64>,
    pub taken_at: Option<i64>,
    pub meta: Map<String, Value>,
    /// None 表示此格式不支援預覽。
    pub image: Option<DynamicImage>,
}

impl Extracted {
    fn put(&mut self, key: &str, v: impl Into<Value>) {
        self.meta.insert(key.into(), v.into());
    }
}

pub struct Loaded {
    pub fingerprint: String,
    pub bytes: Option<Vec<u8>>,
}

/// 讀取檔案並計算指紋。小檔用完整內容；大檔取頭、中、尾各 1 MiB 加上長度。
/// 取樣指紋足以認回搬移過的檔案，但要刪除「重複檔」前必須再完整比對。
pub fn load(storage: &dyn Storage, rel: &str, size: u64, want_bytes: bool) -> Result<Loaded> {
    let mut f = storage.open(rel).context("無法開啟檔案")?;
    if size <= IN_MEMORY && (want_bytes || size <= FULL_HASH) {
        let mut buf = Vec::with_capacity(size as usize);
        // 檔案可能在讀取時變大，設上限避免吃光記憶體
        f.take(IN_MEMORY + 1).read_to_end(&mut buf)?;
        let fingerprint = if buf.len() as u64 <= FULL_HASH {
            full_print(&buf)
        } else {
            sampled_print(&mut std::io::Cursor::new(&buf), buf.len() as u64)?
        };
        return Ok(Loaded { fingerprint, bytes: want_bytes.then_some(buf) });
    }
    Ok(Loaded { fingerprint: sampled_print(&mut f, size)?, bytes: None })
}

fn full_print(buf: &[u8]) -> String {
    blake3::hash(buf).to_hex()[..40].to_owned()
}

fn sampled_print(f: &mut (impl Read + Seek), size: u64) -> Result<String> {
    let mut h = blake3::Hasher::new();
    h.update(b"sampled");
    h.update(&size.to_le_bytes());
    let mut buf = vec![0u8; SAMPLE];
    for pos in [0, size / 2, size.saturating_sub(SAMPLE as u64)] {
        f.seek(SeekFrom::Start(pos))?;
        f.read_exact(&mut buf)?;
        h.update(&buf);
    }
    Ok(h.finalize().to_hex()[..40].to_owned())
}

pub fn wants_bytes(kind: &str, ext: &str) -> bool {
    match kind {
        "image" => true,
        "font" => matches!(ext, "ttf" | "otf" | "ttc"),
        "design" => matches!(ext, "ai" | "eps"),
        _ => false,
    }
}

pub fn extract(
    tools: &Tools,
    path: &Path,
    kind: &str,
    ext: &str,
    bytes: Option<&[u8]>,
) -> Result<Extracted> {
    if bytes.is_some_and(<[u8]>::is_empty) {
        return Err(anyhow!("檔案是空的"));
    }
    match kind {
        "image" => {
            let b = bytes.ok_or_else(|| anyhow!("圖片超過 200 MB，不產生預覽"))?;
            if ext == "svg" {
                photo::svg(b)
            } else if kinds::RAW.contains(&ext) {
                photo::raw(b)
            } else {
                photo::raster(tools, path, ext, b)
            }
        }
        "video" => ffmpeg::video(tools, path),
        "audio" => ffmpeg::audio(tools, path),
        "design" => match ext {
            "psd" | "psb" => design::psd(tools, path),
            "pdf" => design::pdf(path),
            "ai" | "eps" => design::ai(path, bytes),
            _ => Ok(Extracted::default()),
        },
        "font" => match bytes {
            Some(b) => font::sample(b),
            None => Ok(Extracted::default()),
        },
        _ => Ok(Extracted::default()),
    }
}

/// 縮到長邊不超過 `max` 並編碼成 WebP（保留透明度）。
pub fn encode_webp(img: &DynamicImage, max: u32) -> Result<Vec<u8>> {
    let small = if img.width().max(img.height()) > max {
        // 先用快速的區塊平均縮到兩倍大，再用較好的濾鏡，品質與速度兼顧
        let pre = if img.width().max(img.height()) > max * 4 { img.thumbnail(max * 2, max * 2) } else { img.clone() };
        pre.resize(max, max, FilterType::CatmullRom)
    } else {
        img.clone()
    };
    let out = if small.color().has_alpha() {
        let px = small.to_rgba8();
        webp::Encoder::from_rgba(&px, px.width(), px.height()).encode(80.0).to_vec()
    } else {
        let px = small.to_rgb8();
        webp::Encoder::from_rgb(&px, px.width(), px.height()).encode(80.0).to_vec()
    };
    if out.is_empty() {
        return Err(anyhow!("縮圖編碼失敗"));
    }
    Ok(out)
}
