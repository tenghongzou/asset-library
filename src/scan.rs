//! 掃描：單一執行緒依序處理，避免多個來源同時搶同一顆硬碟。

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::server::App;
use crate::storage::{Entry, Stat, Storage, open_source};
use crate::{assets, now_ms, sys};

const BATCH: usize = 500;

#[derive(Debug)]
pub enum Job {
    Full(i64),
    Paths(i64, Vec<String>),
}

#[derive(Default)]
pub struct ScanState {
    inner: Mutex<HashMap<i64, Progress>>,
}

#[derive(Clone, Copy, Serialize, Default)]
pub struct Progress {
    pub source_id: i64,
    pub running: bool,
    pub files: usize,
}

impl ScanState {
    fn with<T>(&self, f: impl FnOnce(&mut HashMap<i64, Progress>) -> T) -> T {
        f(&mut self.inner.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// 已在排隊的來源不重複加入。
    pub fn enqueue(&self, id: i64) -> bool {
        self.with(|m| match m.get(&id) {
            Some(p) if !p.running => false,
            _ => {
                m.entry(id).or_insert(Progress { source_id: id, ..Default::default() });
                true
            }
        })
    }

    pub fn list(&self) -> Vec<Progress> {
        self.with(|m| m.values().copied().collect())
    }
}

pub fn run(app: Arc<App>, jobs: Receiver<Job>) {
    sys::background_thread();
    for job in jobs {
        let result = match &job {
            Job::Full(id) => {
                app.scans.with(|m| m.insert(*id, Progress { source_id: *id, running: true, files: 0 }));
                let r = full(&app, *id);
                app.scans.with(|m| m.remove(id));
                r
            }
            Job::Paths(id, rels) => changed(&app, *id, rels),
        };
        if let Err(e) = result {
            tracing::error!(?job, error = format!("{e:#}"), "掃描失敗");
            if let Job::Full(id) = job {
                let _ = set_error(&app, id, true, Some(&format!("{e:#}")));
            }
        }
        app.wake_workers();
    }
}

fn storage(app: &App, id: i64) -> Result<Option<Box<dyn Storage>>> {
    let row: Option<(String, String)> = app.db.read(|c| {
        Ok(c.query_row("SELECT kind, root FROM sources WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    })?;
    row.map(|(k, r)| open_source(&k, &r, &app.cfg.data_dir)).transpose()
}

pub fn set_error(app: &App, id: i64, online: bool, error: Option<&str>) -> Result<()> {
    app.db.write(|c| {
        c.execute("UPDATE sources SET online = ?2, last_error = ?3 WHERE id = ?1", params![id, online, error])?;
        Ok(())
    })
}

fn full(app: &App, id: i64) -> Result<()> {
    let Some(st) = storage(app, id)? else { return Ok(()) };
    if !st.online() {
        tracing::warn!(source = id, "來源目前無法連線，保留既有紀錄");
        return set_error(app, id, false, Some("目前無法連線，已保留既有紀錄"));
    }
    let start = std::time::Instant::now();
    let (seen, report) = walk(app, id, st.as_ref(), "")?;
    // 磁碟掛載異常時資料夾可能看起來是空的，不能因此把整個來源標成遺失
    let known: i64 = app.db.read(|c| {
        Ok(c.query_row("SELECT count(*) FROM assets WHERE source_id = ?1 AND status = 'active'", [id], |r| r.get(0))?)
    })?;
    if seen.is_empty() && known > 0 {
        return set_error(app, id, true, Some("這次掃描沒有找到任何素材，為避免誤判，未更動既有紀錄"));
    }
    let gone = app.db.write(|c| {
        let gone = assets::mark_missing(c, id, "", &seen, &report.unreadable)?;
        let note = (!report.unreadable.is_empty()).then(|| format!("有 {} 個位置無法讀取", report.unreadable.len()));
        c.execute(
            "UPDATE sources SET online = 1, last_scan_at = ?2, last_error = ?3 WHERE id = ?1",
            params![id, now_ms(), note],
        )?;
        Ok(gone)
    })?;
    tracing::info!(source = id, files = seen.len(), gone, ms = start.elapsed().as_millis() as u64, "掃描完成");
    app.db.optimize()?;
    app.rewatch(id);
    Ok(())
}

fn walk(app: &App, id: i64, st: &dyn Storage, prefix: &str) -> Result<(HashSet<i64>, crate::storage::WalkReport)> {
    let mut seen = HashSet::new();
    let mut batch: Vec<Entry> = Vec::with_capacity(BATCH);
    let mut flush = |batch: &mut Vec<Entry>| -> Result<bool> {
        let ids = app.db.write(|c| {
            let alive: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM sources WHERE id = ?1)", [id], |r| r.get(0))?;
            if !alive {
                return Ok(None); // 掃描途中來源被移除
            }
            batch.iter().filter_map(|e| assets::upsert(c, id, e).transpose()).collect::<Result<Vec<_>>>().map(Some)
        })?;
        batch.clear();
        let Some(ids) = ids else { return Ok(false) };
        seen.extend(ids);
        app.scans.with(|m| {
            if let Some(p) = m.get_mut(&id) {
                p.files = seen.len();
            }
        });
        app.wake_workers();
        Ok(true)
    };
    let report = st.walk(prefix, &mut |e| {
        if crate::kinds::kind_of(&crate::kinds::ext_of(&e.rel)).is_none() {
            return Ok(true);
        }
        batch.push(e);
        if batch.len() >= BATCH { flush(&mut batch) } else { Ok(true) }
    })?;
    if !batch.is_empty() {
        flush(&mut batch)?;
    }
    Ok((seen, report))
}

/// 監看程式回報的變動路徑。
fn changed(app: &App, id: i64, rels: &[String]) -> Result<()> {
    let Some(st) = storage(app, id)? else { return Ok(()) };
    if !st.online() {
        return set_error(app, id, false, Some("目前無法連線，已保留既有紀錄"));
    }
    for rel in rels {
        match st.stat(rel).with_context(|| rel.clone())? {
            Stat::File(e) => {
                app.db.write(|c| assets::upsert(c, id, &e))?;
            }
            Stat::Dir if rel.is_empty() => {}
            Stat::Dir => {
                let (seen, report) = walk(app, id, st.as_ref(), rel)?;
                app.db.write(|c| assets::mark_missing(c, id, rel, &seen, &report.unreadable))?;
            }
            Stat::NotFound => {
                app.db.write(|c| assets::mark_missing(c, id, rel, &HashSet::new(), &[]))?;
            }
            Stat::Ignored => {}
        }
    }
    Ok(())
}
