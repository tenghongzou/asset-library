//! 組裝各元件並啟動服務。

use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use tokio::sync::Semaphore;

use crate::config::Config;
use crate::db::Db;
use crate::scan::{Job, ScanState};
use crate::worker::Workers;
use crate::{api, scan, watch, worker};

const RESCAN_EVERY: Duration = Duration::from_secs(6 * 3600);
const KEEP_BACKUPS: usize = 7;

pub struct App {
    pub cfg: Config,
    pub db: Db,
    pub scans: ScanState,
    pub workers: Workers,
    pub previews: Semaphore,
    scan_tx: Mutex<Sender<Job>>,
    watch_tx: Mutex<Sender<watch::Msg>>,
    pub ffmpeg: OnceLock<Option<String>>,
}

impl App {
    pub fn send_scan(&self, job: Job) {
        let _ = self.scan_tx.lock().unwrap_or_else(|e| e.into_inner()).send(job);
    }

    pub fn scan(&self, id: i64) {
        if self.scans.enqueue(id) {
            self.send_scan(Job::Full(id));
        }
    }

    pub fn wake_workers(&self) {
        self.workers.wake();
    }

    pub fn rewatch(&self, id: i64) {
        let _ = self.watch_tx.lock().unwrap_or_else(|e| e.into_inner()).send(watch::Msg::Ensure(id));
    }

    pub fn scan_all(&self) -> Result<()> {
        let ids: Vec<i64> = self.db.read(|c| {
            Ok(c.prepare("SELECT id FROM sources ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
        })?;
        ids.into_iter().for_each(|id| self.scan(id));
        Ok(())
    }
}

/// 建立 App 並啟動所有背景執行緒。
pub fn start(cfg: Config) -> Result<Arc<App>> {
    let db = Db::open(&cfg.data_dir.join("library.db"))?;
    let (scan_tx, scan_rx) = channel();
    let (watch_tx, watch_rx) = channel();
    let app = Arc::new(App {
        db,
        scans: ScanState::default(),
        workers: Workers::default(),
        previews: Semaphore::new(2),
        scan_tx: Mutex::new(scan_tx),
        watch_tx: Mutex::new(watch_tx.clone()),
        ffmpeg: OnceLock::new(),
        cfg,
    });
    let version = app.cfg.tools.version();
    if version.is_none() {
        tracing::warn!("找不到 ffmpeg，影片、音訊與部分圖片不會有預覽");
    }
    let _ = app.ffmpeg.set(version);

    let spawn = |name: String, f: Box<dyn FnOnce() + Send>| std::thread::Builder::new().name(name).spawn(f);
    let a = app.clone();
    spawn("scan".into(), Box::new(move || scan::run(a, scan_rx)))?;
    let a = app.clone();
    spawn("watch".into(), Box::new(move || watch::run(a, watch_rx, watch_tx)))?;
    for i in 0..app.cfg.workers {
        let a = app.clone();
        spawn(format!("worker-{i}"), Box::new(move || worker::run(a)))?;
    }
    app.scan_all()?;
    let a = app.clone();
    spawn("maintain".into(), Box::new(move || maintain(a)))?;
    Ok(app)
}

fn maintain(app: Arc<App>) {
    crate::sys::background_thread();
    let mut scanned = std::time::Instant::now();
    loop {
        if let Err(e) = daily_backup(&app) {
            tracing::error!(error = format!("{e:#}"), "備份失敗");
        }
        if let Err(e) = trim_cache(&app.cfg.data_dir.join("cache"), app.cfg.cache_bytes) {
            tracing::error!(error = format!("{e:#}"), "清理快取失敗");
        }
        if scanned.elapsed() >= RESCAN_EVERY {
            scanned = std::time::Instant::now();
            if let Err(e) = app.scan_all() {
                tracing::error!(error = format!("{e:#}"), "排定掃描失敗");
            }
        }
        std::thread::sleep(Duration::from_secs(1800));
    }
}

fn daily_backup(app: &App) -> Result<()> {
    let dir = app.cfg.data_dir.join("backups");
    let today = dir.join(format!("library-{}.db", chrono::Local::now().format("%Y%m%d")));
    if today.exists() {
        return Ok(());
    }
    app.db.backup_to(&today)?;
    tracing::info!(file = %today.display(), "已備份資料庫");
    let mut old: Vec<_> = std::fs::read_dir(&dir)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("library-2") && n.ends_with(".db")))
        .collect();
    old.sort();
    for p in old.iter().rev().skip(KEEP_BACKUPS) {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

/// 超過上限時從最舊的刪起，降到九成。被刪的縮圖在需要時會重新產生。
fn trim_cache(dir: &Path, max: u64) -> Result<()> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d)?.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                files.push((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len(), e.path()));
            }
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max {
        return Ok(());
    }
    files.sort_unstable();
    let before = total;
    for (_, len, path) in files {
        if total <= max / 10 * 9 {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= len;
        }
    }
    tracing::info!(before, after = total, "已清理預覽快取");
    Ok(())
}

pub fn serve(cfg: Config) -> Result<()> {
    let _guard = init_log(&cfg.data_dir);
    run(cfg, |_| {})
}

/// 執行到收到 Ctrl+C 為止。可以開始接受連線時呼叫 `ready`，桌面程式用它來得知何時能開視窗。
pub fn run(cfg: Config, ready: impl FnOnce(Arc<App>)) -> Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let out = rt.block_on(async {
        // 先搶到埠再開資料庫，避免同時開兩份程式一起處理同一個庫
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", cfg.port))
            .await
            .with_context(|| format!("埠 {} 已被使用，程式可能已經在執行", cfg.port))?;
        let app = start(cfg)?;
        tracing::info!(url = format!("http://127.0.0.1:{}", app.cfg.port), data = %app.cfg.data_dir.display(), "素材庫已啟動");
        ready(app.clone());
        axum::serve(listener, api::router(app.clone()))
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await?;
        anyhow::Ok(())
    });
    if let Err(e) = &out {
        tracing::error!(error = format!("{e:#}"), "服務結束");
    }
    out
}

pub fn init_log(data: &Path) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    use tracing_subscriber::prelude::*;
    let file = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("asset-library")
        .filename_suffix("log")
        .max_log_files(14)
        .build(data.join("logs"))
        .ok()?;
    let (file, guard) = tracing_appender::non_blocking(file);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,usvg=error,resvg=error".into());
    let clock = tracing_subscriber::fmt::time::ChronoLocal::new("%m-%d %H:%M:%S%.3f".into());
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_timer(clock.clone()).with_ansi(false).with_writer(file))
        .with(tracing_subscriber::fmt::layer().with_timer(clock).with_writer(std::io::stderr))
        .try_init()
        .ok()?;
    Some(guard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_trim_removes_oldest_first() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..10u64 {
            let p = d.path().join(format!("{i}.webp"));
            std::fs::write(&p, [0u8; 100]).unwrap();
            let f = std::fs::File::options().write(true).open(&p).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i)).unwrap();
        }
        trim_cache(d.path(), 1000).unwrap();
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 10);
        trim_cache(d.path(), 500).unwrap();
        assert!(!d.path().join("0.webp").exists());
        assert!(d.path().join("9.webp").exists());
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 4);
    }
}
