//! 素材來源的抽象層。掃描器與處理程序只透過這裡碰檔案。
//!
//! 目前只有 `LocalStorage`（本機磁碟、網路磁碟機、UNC 路徑）。之後加 SFTP、S3 等遠端來源時，
//! 實作 `Storage` 並在 `open_source` 加一個 kind 即可；`local_path` 可以回傳下載後的快取檔。

use std::fs;
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Result, bail};

use crate::sys;

#[derive(Debug, Clone)]
pub struct Entry {
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
    /// OneDrive 等「只在雲端」的檔案；讀取內容會觸發下載，所以不處理。
    pub cloud_only: bool,
}

pub enum Stat {
    File(Entry),
    Dir,
    NotFound,
    Ignored,
}

pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

#[derive(Default, Debug)]
pub struct WalkReport {
    /// 讀不到的資料夾；底下的檔案不可以判定為遺失。
    pub unreadable: Vec<String>,
}

pub trait Storage: Send + Sync {
    /// 來源目前是否連得上。連不上時不可以把檔案標成遺失。
    fn online(&self) -> bool;
    fn stat(&self, rel: &str) -> Result<Stat>;
    /// 走訪 `prefix` 底下所有檔案。callback 回傳 false 時中止。
    fn walk(&self, prefix: &str, on_file: &mut dyn FnMut(Entry) -> Result<bool>) -> Result<WalkReport>;
    fn open(&self, rel: &str) -> Result<Box<dyn ReadSeek>>;
    /// ffmpeg 等外部程式需要真正的檔案路徑。
    fn local_path(&self, rel: &str) -> Result<PathBuf>;
    /// 可監看變動的本機路徑；不支援的來源回傳 None，只靠定期掃描。
    fn watch_root(&self) -> Option<PathBuf>;
    /// 能同時讀幾個檔案。傳統硬碟同時讀多個檔案會因為磁頭來回移動而變慢。
    fn io_slots(&self) -> usize;
    /// 同一顆磁碟的來源共用讀取額度。
    fn io_group(&self) -> String;
}

pub fn open_source(kind: &str, root: &str, exclude: &Path) -> Result<Box<dyn Storage>> {
    match kind {
        "local" => Ok(Box::new(LocalStorage { root: PathBuf::from(root), exclude: exclude.to_owned() })),
        other => bail!("不支援的來源類型：{other}"),
    }
}

pub struct LocalStorage {
    root: PathBuf,
    /// 程式自己的資料目錄，避免把縮圖快取當成素材。
    exclude: PathBuf,
}

fn ignored_dir(name: &str) -> bool {
    name.starts_with('.')
        || name.starts_with('$')
        || matches!(
            name,
            "System Volume Information" | "node_modules" | "__pycache__" | "site-packages" | "__MACOSX"
        )
}

/// 有這些檔案的資料夾是快取或程式環境，不是素材。
fn marks_ignored(name: &str) -> bool {
    matches!(name, "CACHEDIR.TAG" | ".nomedia" | "pyvenv.cfg")
}

fn ignored_file(name: &str) -> bool {
    name.starts_with('.') || name.starts_with("~$")
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() { name.to_owned() } else { format!("{prefix}/{name}") }
}

fn mtime_ms(m: &fs::Metadata) -> i64 {
    match m.modified().map(|t| t.duration_since(UNIX_EPOCH)) {
        Ok(Ok(d)) => d.as_millis() as i64,
        Ok(Err(before)) => -(before.duration().as_millis() as i64),
        Err(_) => 0,
    }
}

impl LocalStorage {
    fn abs(&self, rel: &str) -> PathBuf {
        let mut p = self.root.clone();
        p.extend(rel.split('/').filter(|s| !s.is_empty()));
        p
    }

    fn entry(rel: String, m: &fs::Metadata) -> Entry {
        Entry { rel, size: m.len(), mtime: mtime_ms(m), cloud_only: sys::is_cloud_only(m) }
    }
}

impl Storage for LocalStorage {
    fn online(&self) -> bool {
        fs::read_dir(&self.root).is_ok()
    }

    fn stat(&self, rel: &str) -> Result<Stat> {
        let parts: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
        let Some((name, dirs)) = parts.split_last() else { return Ok(Stat::Dir) };
        let mut dir = self.root.clone();
        for d in dirs {
            dir.push(d);
            if ignored_dir(d) || dir.starts_with(&self.exclude) {
                return Ok(Stat::Ignored);
            }
            if ["CACHEDIR.TAG", ".nomedia", "pyvenv.cfg"].iter().any(|m| dir.join(m).exists()) {
                return Ok(Stat::Ignored);
            }
        }
        let path = dir.join(name);
        let m = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
                return Ok(Stat::NotFound);
            }
            Err(e) => return Err(e.into()),
        };
        if m.file_type().is_symlink() {
            return Ok(Stat::Ignored);
        }
        if m.is_dir() {
            return Ok(if ignored_dir(name) || path.starts_with(&self.exclude) { Stat::Ignored } else { Stat::Dir });
        }
        if ignored_file(name) {
            return Ok(Stat::Ignored);
        }
        Ok(Stat::File(Self::entry(parts.join("/"), &m)))
    }

    fn walk(&self, prefix: &str, on_file: &mut dyn FnMut(Entry) -> Result<bool>) -> Result<WalkReport> {
        let mut report = WalkReport::default();
        let mut stack = vec![prefix.trim_matches('/').to_owned()];
        while let Some(rel) = stack.pop() {
            let dir = self.abs(&rel);
            let items: io::Result<Vec<fs::DirEntry>> = fs::read_dir(&dir).and_then(Iterator::collect);
            let items = match items {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(dir = %dir.display(), error = %e, "無法讀取資料夾");
                    report.unreadable.push(rel);
                    continue;
                }
            };
            if items.iter().any(|e| e.file_name().to_str().is_some_and(marks_ignored)) {
                continue;
            }
            let mut dirs = Vec::new();
            for e in items {
                let os = e.file_name();
                let Some(name) = os.to_str() else {
                    tracing::warn!(path = %e.path().display(), "檔名不是有效的 Unicode，略過");
                    continue;
                };
                let Ok(ft) = e.file_type() else { continue };
                // 捷徑與接合點可能形成迴圈，不跟隨
                if ft.is_symlink() {
                    continue;
                }
                if ft.is_dir() {
                    if !ignored_dir(name) && e.path() != self.exclude {
                        dirs.push(join(&rel, name));
                    }
                } else if ft.is_file() && !ignored_file(name) {
                    let Ok(m) = e.metadata() else {
                        report.unreadable.push(join(&rel, name));
                        continue;
                    };
                    if !on_file(Self::entry(join(&rel, name), &m))? {
                        return Ok(report);
                    }
                }
            }
            dirs.sort_unstable_by(|a, b| b.cmp(a));
            stack.extend(dirs);
        }
        Ok(report)
    }

    fn open(&self, rel: &str) -> Result<Box<dyn ReadSeek>> {
        Ok(Box::new(fs::File::open(self.abs(rel))?))
    }

    fn local_path(&self, rel: &str) -> Result<PathBuf> {
        Ok(self.abs(rel))
    }

    fn watch_root(&self) -> Option<PathBuf> {
        Some(self.root.clone())
    }

    fn io_slots(&self) -> usize {
        match sys::has_seek_penalty(&self.root) {
            Some(false) => 4,
            Some(true) => 1,
            None => 2, // 網路磁碟等無法判斷的情況
        }
    }

    fn io_group(&self) -> String {
        self.root
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .unwrap_or_default()
    }
}
