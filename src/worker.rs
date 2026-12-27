//! 縮圖與指紋的背景處理。待辦清單就是 `thumb_state = 0` 的資料列，程式中斷後會自動接續。

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use rusqlite::params;

use crate::media::{self, Extracted};
use crate::server::App;
use crate::storage::{Storage, open_source};
use crate::{assets, scan, sys};

pub const THUMB_EDGE: u32 = 480;

#[derive(Clone)]
struct Job {
    id: i64,
    source: i64,
    rel: String,
    kind: String,
    ext: String,
    size: i64,
    mtime: i64,
    root: (String, String),
}

#[derive(Default)]
struct Queue {
    ready: VecDeque<Job>,
    active: HashSet<i64>,
}

#[derive(Default)]
pub struct Workers {
    queue: Mutex<Queue>,
    signal: Condvar,
    slots: Mutex<HashMap<String, Arc<Slots>>>,
}

struct Slots {
    free: Mutex<usize>,
    signal: Condvar,
}

struct Permit<'a>(&'a Slots);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Slots {
    fn take(&self) -> Permit<'_> {
        let mut n = lock(&self.free);
        while *n == 0 {
            n = self.signal.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n -= 1;
        Permit(self)
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        *lock(&self.0.free) += 1;
        self.0.signal.notify_one();
    }
}

impl Workers {
    pub fn wake(&self) {
        self.signal.notify_all();
    }

    fn slots(&self, st: &dyn Storage) -> Arc<Slots> {
        lock(&self.slots)
            .entry(st.io_group())
            .or_insert_with(|| {
                let n = st.io_slots();
                tracing::info!(disk = st.io_group(), slots = n, "磁碟同時讀取數");
                Arc::new(Slots { free: Mutex::new(n), signal: Condvar::new() })
            })
            .clone()
    }

    fn next(&self, app: &App) -> Job {
        let mut q = lock(&self.queue);
        loop {
            if let Some(j) = q.ready.pop_front() {
                q.active.insert(j.id);
                return j;
            }
            match pending(app) {
                Ok(v) => q.ready = v.into_iter().filter(|j| !q.active.contains(&j.id)).collect(),
                Err(e) => tracing::error!(error = format!("{e:#}"), "讀取待處理清單失敗"),
            }
            if q.ready.is_empty() {
                q = self.signal.wait_timeout(q, Duration::from_secs(30)).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
    }

    fn done(&self, id: i64) {
        lock(&self.queue).active.remove(&id);
    }
}

fn pending(app: &App) -> Result<Vec<Job>> {
    app.db.read(|c| {
        let v = c
            .prepare_cached(
                "SELECT a.id, a.source_id, a.rel_path, a.kind, a.ext, a.size, a.mtime, s.kind, s.root
                 FROM assets a JOIN sources s ON s.id = a.source_id
                 WHERE a.thumb_state = 0 AND a.status = 'active' AND s.online = 1 ORDER BY a.id LIMIT 200",
            )?
            .query_map([], |r| {
                Ok(Job {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    rel: r.get(2)?,
                    kind: r.get(3)?,
                    ext: r.get(4)?,
                    size: r.get(5)?,
                    mtime: r.get(6)?,
                    root: (r.get(7)?, r.get(8)?),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    })
}

pub fn run(app: Arc<App>) {
    sys::background_thread();
    loop {
        let job = app.workers.next(&app);
        if let Err(e) = handle(&app, &job) {
            tracing::error!(id = job.id, path = job.rel, error = format!("{e:#}"), "寫入處理結果失敗");
            std::thread::sleep(Duration::from_secs(1));
        }
        app.workers.done(job.id);
    }
}

struct Output {
    print: Option<String>,
    result: Result<Extracted>,
}

fn handle(app: &App, job: &Job) -> Result<()> {
    let st = open_source(&job.root.0, &job.root.1, &app.cfg.data_dir)?;
    let mut print = None;
    // 損壞的檔案可能讓解碼套件 panic，不能因此拖垮整個程式
    let result = catch_unwind(AssertUnwindSafe(|| process(app, st.as_ref(), job, &mut print)))
        .unwrap_or_else(|_| Err(anyhow!("解碼程式發生錯誤，檔案可能已損壞")));
    if result.is_err() && !st.online() {
        return scan::set_error(app, job.source, false, Some("目前無法連線，已保留既有紀錄"));
    }
    save(app, job, Output { print, result })
}

fn process(app: &App, st: &dyn Storage, job: &Job, print: &mut Option<String>) -> Result<Extracted> {
    let slots = app.workers.slots(st);
    let permit = slots.take();
    let loaded = media::load(st, &job.rel, job.size as u64, media::wants_bytes(&job.kind, &job.ext))?;
    *print = Some(loaded.fingerprint.clone());
    // 內容已在記憶體時，先讓出磁碟再解碼
    let _permit = if loaded.bytes.is_some() { drop(permit); None } else { Some(permit) };
    let path = st.local_path(&job.rel)?;
    let out = media::extract(&app.cfg.tools, &path, &job.kind, &job.ext, loaded.bytes.as_deref())?;
    if let Some(img) = &out.image {
        write_file(&app.cfg.thumb(&loaded.fingerprint), &media::encode_webp(img, THUMB_EDGE)?)?;
    }
    Ok(out)
}

pub fn write_file(dest: &Path, data: &[u8]) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    std::fs::create_dir_all(dest.parent().context("路徑無效")?)?;
    let tmp = dest.with_extension(format!("tmp{}", N.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, dest).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

fn save(app: &App, job: &Job, out: Output) -> Result<()> {
    let (state, error, ex) = match out.result {
        Ok(ex) => (if ex.image.is_some() { 1 } else { 2 }, None, ex),
        Err(e) => {
            let msg: String = format!("{e:#}").chars().take(500).collect();
            tracing::warn!(id = job.id, path = job.rel, error = msg, "無法產生預覽");
            (3, Some(msg), Extracted::default())
        }
    };
    app.db.write(|c| {
        // 處理期間檔案若又變動，size/mtime 會不同，這次的結果就作廢
        let n = c
            .prepare_cached(
                "UPDATE assets SET fingerprint = ?2, thumb_state = ?3, error = ?4, width = ?5, height = ?6, duration_ms = ?7,
                     dated_at = coalesce(?8, mtime), meta = ?9
                 WHERE id = ?1 AND size = ?10 AND mtime = ?11 AND source_id = ?12 AND rel_path = ?13",
            )?
            .execute(params![
                job.id, out.print, state, error, ex.width, ex.height, ex.duration_ms, ex.taken_at,
                serde_json::Value::Object(ex.meta).to_string(), job.size, job.mtime, job.source, job.rel
            ])?;
        if n > 0 {
            if let Some(p) = &out.print {
                assets::reconcile(c, p)?;
            }
        }
        Ok(())
    })
}
