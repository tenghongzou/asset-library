use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;

use crate::media::Tools;

#[derive(Args, Clone, Debug)]
pub struct Options {
    /// 資料庫、縮圖、備份與日誌的位置
    #[arg(long, env = "ASSET_LIBRARY_DATA")]
    pub data_dir: Option<PathBuf>,
    /// 只會綁在 127.0.0.1；加上登入功能之前不開放其他電腦連線
    #[arg(long, env = "ASSET_LIBRARY_PORT", default_value_t = 8097)]
    pub port: u16,
    /// 縮圖與預覽快取上限（GB），超過時刪除最舊的，需要時會重新產生
    #[arg(long, env = "ASSET_LIBRARY_CACHE_GB", default_value_t = 5)]
    pub cache_gb: u64,
    /// 同時處理縮圖的執行緒數
    #[arg(long, env = "ASSET_LIBRARY_WORKERS", default_value_t = 4)]
    pub workers: usize,
    /// ffmpeg 所在資料夾；預設從 PATH 尋找
    #[arg(long, env = "ASSET_LIBRARY_FFMPEG")]
    pub ffmpeg_dir: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub data_dir: PathBuf,
    pub port: u16,
    pub cache_bytes: u64,
    pub workers: usize,
    pub tools: Tools,
}

impl Config {
    pub fn from_options(o: Options) -> Result<Self> {
        let data_dir = match o.data_dir {
            Some(d) => std::path::absolute(d)?,
            None => default_data_dir().context("找不到使用者資料夾，請用 --data-dir 指定")?,
        };
        for sub in ["cache/thumbs", "cache/previews", "backups", "logs"] {
            std::fs::create_dir_all(data_dir.join(sub))
                .with_context(|| format!("無法建立資料目錄 {}", data_dir.display()))?;
        }
        let tool = |name: &str| match &o.ffmpeg_dir {
            Some(d) => d.join(name),
            None => PathBuf::from(name),
        };
        Ok(Self {
            data_dir,
            port: o.port,
            cache_bytes: o.cache_gb.max(1) << 30,
            workers: o.workers.clamp(1, 32),
            tools: Tools { ffmpeg: tool("ffmpeg"), ffprobe: tool("ffprobe") },
        })
    }

    pub fn thumb(&self, print: &str) -> PathBuf {
        self.cached("thumbs", print)
    }

    pub fn preview(&self, print: &str) -> PathBuf {
        self.cached("previews", print)
    }

    fn cached(&self, what: &str, print: &str) -> PathBuf {
        self.data_dir.join("cache").join(what).join(&print[..2]).join(format!("{print}.webp"))
    }
}

fn default_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    Some(base?.join("asset-library"))
}
