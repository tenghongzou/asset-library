use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use image::DynamicImage;
use serde_json::Value;

use super::Extracted;
use crate::sys;

const TIMEOUT: Duration = Duration::from_secs(90);
const MAX_OUTPUT: u64 = 256 << 20;

#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

impl Tools {
    pub fn version(&self) -> Option<String> {
        let out = run(Command::new(&self.ffmpeg).arg("-version")).ok()?;
        String::from_utf8_lossy(&out).lines().next().map(str::to_owned)
    }
}

/// 執行外部程式並收集輸出，逾時就結束它。
fn run(cmd: &mut Command) -> Result<Vec<u8>> {
    let mut child = sys::quiet(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("無法啟動 ffmpeg／ffprobe")?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    // 兩個管線都要持續讀取，否則輸出塞滿時子程序會卡住
    let out = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = stdout.take(MAX_OUTPUT).read_to_end(&mut v);
        v
    });
    let err = std::thread::spawn(move || {
        let mut v = Vec::new();
        let mut stderr = stderr;
        let _ = stderr.by_ref().take(16 << 10).read_to_end(&mut v);
        let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        v
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            bail!("處理超過 {} 秒，已中止", TIMEOUT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    if !status.success() {
        let msg = String::from_utf8_lossy(&err);
        let line = msg.lines().last().unwrap_or("未知錯誤").trim().to_owned();
        bail!("{line}");
    }
    Ok(out)
}

/// 加上 file: 前綴，避免特殊檔名被當成 ffmpeg 的其他協定。
fn input(path: &Path) -> std::ffi::OsString {
    let mut s = std::ffi::OsString::from("file:");
    s.push(path);
    s
}

fn frame(tools: &Tools, path: &Path, seek: Option<f64>, filter: &[&str]) -> Result<DynamicImage> {
    let mut c = Command::new(&tools.ffmpeg);
    c.args(["-v", "error", "-nostdin"]);
    if let Some(s) = seek {
        c.args(["-ss", &format!("{s:.3}")]);
    }
    c.arg("-i").arg(input(path));
    c.args(filter);
    c.args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "pipe:1"]);
    let out = run(&mut c)?;
    if out.is_empty() {
        bail!("沒有取得畫面");
    }
    Ok(image::load_from_memory(&out)?)
}

pub fn still(tools: &Tools, path: &Path) -> Result<DynamicImage> {
    frame(tools, path, None, &[])
}

struct Probe {
    json: Value,
}

impl Probe {
    fn new(tools: &Tools, path: &Path) -> Result<Self> {
        let out = run(Command::new(&tools.ffprobe)
            .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
            .arg(input(path)))?;
        Ok(Self { json: serde_json::from_slice(&out)? })
    }

    fn stream(&self, kind: &str) -> Option<&Value> {
        self.json["streams"].as_array()?.iter().find(|s| {
            s["codec_type"] == kind && s["disposition"]["attached_pic"].as_i64() != Some(1)
        })
    }

    fn seconds(&self) -> Option<f64> {
        self.json["format"]["duration"].as_str()?.parse().ok()
    }

    fn common(&self, out: &mut Extracted) {
        out.duration_ms = self.seconds().map(|s| (s * 1000.0) as i64);
        let tags = &self.json["format"]["tags"];
        let tag = |k: &str| tags.as_object()?.iter().find(|(n, _)| n.eq_ignore_ascii_case(k))?.1.as_str();
        out.taken_at = tag("creation_time")
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.timestamp_millis())
            .filter(|t| *t > 0);
        for k in ["title", "artist", "album"] {
            if let Some(v) = tag(k) {
                out.put(k, v);
            }
        }
        if let Some(a) = self.stream("audio") {
            if let Some(v) = a["codec_name"].as_str() {
                out.put("audio_codec", v);
            }
            if let Some(v) = a["sample_rate"].as_str().and_then(|s| s.parse::<i64>().ok()) {
                out.put("sample_rate", v);
            }
            if let Some(v) = a["channels"].as_i64() {
                out.put("channels", v);
            }
        }
        if let Some(v) = self.json["format"]["bit_rate"].as_str().and_then(|s| s.parse::<i64>().ok()) {
            out.put("bitrate", v);
        }
    }
}

pub fn video(tools: &Tools, path: &Path) -> Result<Extracted> {
    let p = Probe::new(tools, path)?;
    let mut out = Extracted::default();
    p.common(&mut out);
    let v = p.stream("video").ok_or_else(|| anyhow!("檔案內沒有影像軌"))?;
    let (mut w, mut h) = (v["width"].as_u64().map(|x| x as u32), v["height"].as_u64().map(|x| x as u32));
    let rotation = v["side_data_list"]
        .as_array()
        .and_then(|l| l.iter().find_map(|d| d["rotation"].as_f64()))
        .unwrap_or(0.0);
    if (rotation.abs() - 90.0).abs() < 1.0 || (rotation.abs() - 270.0).abs() < 1.0 {
        std::mem::swap(&mut w, &mut h);
    }
    (out.width, out.height) = (w, h);
    if let Some(c) = v["codec_name"].as_str() {
        out.put("video_codec", c);
    }
    if let Some((n, d)) = v["avg_frame_rate"].as_str().and_then(|s| s.split_once('/')) {
        if let (Ok(n), Ok(d)) = (n.parse::<f64>(), d.parse::<f64>()) {
            if d > 0.0 {
                out.put("fps", (n / d * 100.0).round() / 100.0);
            }
        }
    }
    // 開頭常是黑畫面，取 10% 處；取不到再退回第一格
    let filter = ["-map", "0:v:0", "-vf", "scale='min(1280,iw)':-2"];
    let at = p.seconds().map(|s| (s * 0.1).min(60.0)).filter(|s| *s > 0.0);
    let img = frame(tools, path, at, &filter).or_else(|_| frame(tools, path, None, &filter))?;
    out.image = Some(img);
    Ok(out)
}

pub fn audio(tools: &Tools, path: &Path) -> Result<Extracted> {
    let p = Probe::new(tools, path)?;
    let mut out = Extracted::default();
    p.common(&mut out);
    if p.stream("audio").is_none() {
        bail!("檔案內沒有音軌");
    }
    // 只畫前十分鐘的波形，避免長錄音整份解碼
    let img = frame(
        tools,
        path,
        None,
        &[
            "-filter_complex",
            "[0:a:0]atrim=0:600,aformat=channel_layouts=mono,showwavespic=s=960x540:colors=#5fa8a0:scale=sqrt[w]",
            "-map",
            "[w]",
        ],
    )?;
    out.image = Some(img);
    Ok(out)
}
