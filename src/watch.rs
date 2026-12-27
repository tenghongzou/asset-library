//! 監看資料夾變動。事件先累積，安靜兩秒後才交給掃描器，避免檔案寫到一半就處理。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::OptionalExtension;

use crate::scan::Job;
use crate::server::App;
use crate::storage::open_source;

const QUIET: Duration = Duration::from_secs(2);
const MAX_WAIT: Duration = Duration::from_secs(30);
/// 一次變動太多時，直接完整掃描比較快。
const TOO_MANY: usize = 2000;

pub enum Msg {
    /// 確認此來源有在監看（來源已移除則停止監看）
    Ensure(i64),
    Event(i64, notify::Result<notify::Event>),
}

struct Watched {
    root: PathBuf,
    _watcher: RecommendedWatcher,
}

struct Pending {
    rels: HashSet<String>,
    full: bool,
    first: Instant,
    last: Instant,
}

pub fn run(app: Arc<App>, rx: Receiver<Msg>, tx: Sender<Msg>) {
    let mut watched: HashMap<i64, Watched> = HashMap::new();
    let mut pending: HashMap<i64, Pending> = HashMap::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Msg::Ensure(id)) => ensure(&app, id, &mut watched, &tx),
            Ok(Msg::Event(id, ev)) => {
                if let Some(w) = watched.get(&id) {
                    let failed = ev.is_err();
                    collect(id, ev, &w.root, &mut pending);
                    if failed {
                        watched.remove(&id); // 完整掃描成功後會重新監看
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let due: Vec<i64> = pending
            .iter()
            .filter(|(_, p)| p.last.elapsed() >= QUIET || p.first.elapsed() >= MAX_WAIT)
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            let p = pending.remove(&id).unwrap();
            if p.full || p.rels.len() > TOO_MANY {
                app.scan(id);
            } else {
                app.send_scan(Job::Paths(id, p.rels.into_iter().collect()));
            }
        }
    }
}

fn ensure(app: &App, id: i64, watched: &mut HashMap<i64, Watched>, tx: &Sender<Msg>) {
    let row = app.db.read(|c| {
        Ok(c.query_row("SELECT kind, root FROM sources WHERE id = ?1", [id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .optional()?)
    });
    let Ok(Some((kind, root))) = row else {
        watched.remove(&id);
        return;
    };
    if watched.contains_key(&id) {
        return;
    }
    let Some(root) = open_source(&kind, &root, &app.cfg.data_dir).ok().and_then(|s| s.watch_root()) else { return };
    let tx = tx.clone();
    let made = notify::recommended_watcher(move |ev| {
        let _ = tx.send(Msg::Event(id, ev));
    })
    .and_then(|mut w| w.watch(&root, RecursiveMode::Recursive).map(|_| w));
    match made {
        Ok(w) => {
            tracing::info!(source = id, root = %root.display(), "開始監看");
            watched.insert(id, Watched { root, _watcher: w });
        }
        Err(e) => tracing::warn!(source = id, error = %e, "無法監看，只靠定期掃描"),
    }
}

fn collect(id: i64, ev: notify::Result<notify::Event>, root: &std::path::Path, pending: &mut HashMap<i64, Pending>) {
    let now = Instant::now();
    let slot = |pending: &mut HashMap<i64, Pending>, f: &mut dyn FnMut(&mut Pending)| {
        let p = pending.entry(id).or_insert(Pending { rels: HashSet::new(), full: false, first: now, last: now });
        p.last = now;
        f(p);
    };
    let ev = match ev {
        Ok(ev) => ev,
        Err(e) => {
            tracing::warn!(source = id, error = %e, "監看發生錯誤，改做完整掃描");
            return slot(pending, &mut |p| p.full = true);
        }
    };
    if ev.need_rescan() {
        return slot(pending, &mut |p| p.full = true);
    }
    let structural = match ev.kind {
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)) => true,
        EventKind::Modify(_) | EventKind::Any => false,
        _ => return,
    };
    for path in &ev.paths {
        // 子項目變動時，上層資料夾也會收到「修改」事件，不需要整個重掃
        if !structural && path.is_dir() {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else { continue };
        let rel: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect();
        let rel = rel.join("/");
        if !rel.is_empty() {
            slot(pending, &mut |p| {
                p.rels.insert(rel.clone());
            });
        }
    }
}
