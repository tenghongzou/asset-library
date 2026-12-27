//! 素材資料列的新增、狀態變更、搬移認回與查詢。

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::Deserialize;

use crate::storage::Entry;
use crate::{kinds, now_ms, text};

/// 登入功能完成前，所有操作都屬於這個使用者。
pub const LOCAL_USER: i64 = 1;

/// 登錄或更新一個檔案。不是素材的檔案回傳 None。
pub fn upsert(c: &Connection, source: i64, e: &Entry) -> Result<Option<i64>> {
    let name = e.rel.rsplit('/').next().unwrap_or(&e.rel);
    let ext = kinds::ext_of(name);
    let Some(kind) = kinds::kind_of(&ext) else { return Ok(None) };
    let found = c
        .prepare_cached(
            "SELECT id, size, mtime, status, thumb_state FROM assets WHERE source_id = ?1 AND rel_path = ?2",
        )?
        .query_row(params![source, e.rel], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?))
        })
        .optional()?;
    let fresh = if e.cloud_only { 4 } else { 0 };
    match found {
        Some((id, size, mtime, status, state)) => {
            let changed = size != e.size as i64 || mtime != e.mtime || (state == 4) != e.cloud_only;
            if changed && !(e.cloud_only && state == 1) {
                c.prepare_cached(
                    "UPDATE assets SET size = ?2, mtime = ?3, fingerprint = NULL, thumb_state = ?4, error = NULL,
                         dated_at = CASE WHEN dated_at = mtime THEN ?3 ELSE dated_at END,
                         status = 'active', missing_since = NULL WHERE id = ?1",
                )?
                .execute(params![id, e.size as i64, e.mtime, fresh])?;
            } else if status != "active" {
                c.execute("UPDATE assets SET status = 'active', missing_since = NULL WHERE id = ?1", [id])?;
            }
            Ok(Some(id))
        }
        None => {
            c.prepare_cached(
                "INSERT INTO assets (source_id, rel_path, name, name_key, ext, kind, size, mtime, dated_at, thumb_state, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10)",
            )?
            .execute(params![source, e.rel, name, text::sort_key(name), ext, kind, e.size as i64, e.mtime, fresh, now_ms()])?;
            let id = c.last_insert_rowid();
            reindex(c, id)?;
            Ok(Some(id))
        }
    }
}

/// 重建一筆素材的全文索引。名稱、路徑、標籤、備註、作者任一變更後都要呼叫。
pub fn reindex(c: &Connection, id: i64) -> Result<()> {
    let body: Option<String> = c
        .prepare_cached(
            "SELECT a.rel_path || char(10) || a.note || char(10) || a.author || char(10) || coalesce(
                 (SELECT group_concat(t.name, char(10)) FROM asset_tags x JOIN tags t ON t.id = x.tag_id WHERE x.asset_id = a.id), '')
             FROM assets a WHERE a.id = ?1",
        )?
        .query_row([id], |r| r.get(0))
        .optional()?;
    c.prepare_cached("DELETE FROM asset_fts WHERE rowid = ?1")?.execute([id])?;
    if let Some(b) = body {
        c.prepare_cached("INSERT INTO asset_fts (rowid, body) VALUES (?1, ?2)")?
            .execute(params![id, text::index_text(&b)])?;
    }
    Ok(())
}

/// 字串前綴範圍：`dir` 底下的路徑介於 "dir/" 與 "dir0" 之間（0 是 / 的下一個字元）。
fn under(dir: &str) -> (String, String) {
    (format!("{dir}/"), format!("{dir}0"))
}

/// 把 `prefix` 底下、這次沒看到的檔案標成遺失。`skip` 是讀不到的路徑。
pub fn mark_missing(c: &Connection, source: i64, prefix: &str, seen: &HashSet<i64>, skip: &[String]) -> Result<usize> {
    let mut sql = "SELECT id, rel_path, fingerprint FROM assets WHERE source_id = ?1 AND status = 'active'".to_owned();
    let mut args = vec![Value::from(source)];
    if !prefix.is_empty() {
        let (lo, hi) = under(prefix);
        sql.push_str(" AND ((rel_path > ?2 AND rel_path < ?3) OR rel_path = ?4)");
        args.extend([lo.into(), hi.into(), prefix.to_owned().into()]);
    }
    let gone: Vec<(i64, Option<String>)> = c
        .prepare(&sql)?
        .query_map(params_from_iter(args), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get(2)?)))?
        .filter_map(|r| match r {
            Ok((id, rel, print)) => {
                let blocked = skip.iter().any(|s| {
                    s.is_empty() || rel == *s || rel.strip_prefix(s.as_str()).is_some_and(|t| t.starts_with('/'))
                });
                (!seen.contains(&id) && !blocked).then_some(Ok((id, print)))
            }
            Err(e) => Some(Err(e)),
        })
        .collect::<rusqlite::Result<_>>()?;
    let now = now_ms();
    for (id, _) in &gone {
        c.prepare_cached("UPDATE assets SET status = 'missing', missing_since = ?2 WHERE id = ?1")?
            .execute(params![id, now])?;
    }
    for print in gone.iter().filter_map(|(_, p)| p.as_deref()) {
        reconcile(c, print)?;
    }
    Ok(gone.len())
}

const NO_USER_DATA: &str = "rating = 0 AND note = '' AND author = '' AND origin_url = '' AND license = '' AND license_expires IS NULL
    AND NOT EXISTS (SELECT 1 FROM asset_tags t WHERE t.asset_id = assets.id)
    AND NOT EXISTS (SELECT 1 FROM collection_items i WHERE i.asset_id = assets.id)";

/// 認回改名或搬移的檔案：遺失的紀錄若與另一個「還沒整理過」的檔案內容相同，
/// 就把舊紀錄（含標籤、收藏集）移到新路徑，並移除重複的新紀錄。
/// 遺失的若只是後來才加入的副本，而且沒整理過，直接移除即可，不必動到原檔的紀錄。
/// 掃描與指紋計算的先後順序不固定，所以兩邊完成時都會呼叫。
pub fn reconcile(c: &Connection, print: &str) -> Result<()> {
    let lost: Vec<(i64, String)> = c
        .prepare_cached(
            "SELECT id, name FROM assets WHERE fingerprint = ?1 AND status = 'missing' AND size > 0 ORDER BY missing_since DESC",
        )?
        .query_map([print], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (old, name) in lost {
        let target: Option<i64> = c
            .prepare_cached(&format!(
                "SELECT id FROM assets WHERE fingerprint = ?1 AND status = 'active' AND {NO_USER_DATA}
                 ORDER BY name = ?2 DESC, id DESC LIMIT 1"
            ))?
            .query_row(params![print, name], |r| r.get(0))
            .optional()?;
        let Some(new) = target else { continue };
        let plain: bool = c.query_row(&format!("SELECT {NO_USER_DATA} FROM assets WHERE id = ?1"), [old], |r| r.get(0))?;
        if plain && old > new {
            c.execute("DELETE FROM assets WHERE id = ?1", [old])?;
            continue;
        }
        type Moved = (i64, String, String, String, String, String, i64, i64);
        let m: Moved = c.query_row(
            "SELECT source_id, rel_path, name, name_key, ext, kind, mtime, thumb_state FROM assets WHERE id = ?1",
            [new],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
        )?;
        c.execute("DELETE FROM assets WHERE id = ?1", [new])?;
        // 新檔可能還沒產生縮圖；內容相同，舊紀錄的處理結果可以沿用
        c.execute(
            "UPDATE assets SET source_id = ?2, rel_path = ?3, name = ?4, name_key = ?5, ext = ?6, kind = ?7, mtime = ?8,
                 thumb_state = CASE WHEN thumb_state = 1 THEN 1 ELSE ?9 END, status = 'active', missing_since = NULL WHERE id = ?1",
            params![old, m.0, m.1, m.2, m.3, m.4, m.5, m.6, m.7],
        )?;
        reindex(c, old)?;
        tracing::info!(id = old, path = m.1, "認回搬移的檔案");
    }
    Ok(())
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct Filter {
    pub q: String,
    pub kind: String,
    /// 逗號分隔的標籤 id，必須全部符合
    pub tags: String,
    pub collection: Option<i64>,
    pub source: Option<i64>,
    pub folder: String,
    pub ext: String,
    pub rating: Option<i64>,
    /// untagged | missing | failed
    pub view: String,
    pub sort: String,
    pub asc: bool,
}

impl Filter {
    pub fn sql(&self) -> (String, Vec<Value>) {
        let mut w = vec!["a.status = ?".to_owned()];
        let mut args: Vec<Value> = vec![(if self.view == "missing" { "missing" } else { "active" }).to_owned().into()];
        let mut add = |sql: &str, v: Vec<Value>| {
            w.push(sql.to_owned());
            args.extend(v);
        };
        match self.view.as_str() {
            "untagged" => add("NOT EXISTS (SELECT 1 FROM asset_tags t WHERE t.asset_id = a.id)", vec![]),
            "failed" => add("a.thumb_state = 3", vec![]),
            _ => {}
        }
        if !self.q.trim().is_empty() {
            match text::fts_query(&self.q) {
                Some(q) => add("a.id IN (SELECT rowid FROM asset_fts WHERE asset_fts MATCH ?)", vec![q.into()]),
                None => add("0", vec![]), // 只打了符號
            }
        }
        if !self.kind.is_empty() {
            add("a.kind = ?", vec![self.kind.clone().into()]);
        }
        if !self.ext.is_empty() {
            add("a.ext = ?", vec![self.ext.to_lowercase().into()]);
        }
        for t in self.tags.split(',').filter_map(|t| t.trim().parse::<i64>().ok()) {
            add("a.id IN (SELECT asset_id FROM asset_tags WHERE tag_id = ?)", vec![t.into()]);
        }
        if let Some(c) = self.collection {
            add("a.id IN (SELECT asset_id FROM collection_items WHERE collection_id = ?)", vec![c.into()]);
        }
        if let Some(s) = self.source {
            add("a.source_id = ?", vec![s.into()]);
            if !self.folder.is_empty() {
                let (lo, hi) = under(&self.folder);
                add("a.rel_path > ? AND a.rel_path < ?", vec![lo.into(), hi.into()]);
            }
        }
        if let Some(r) = self.rating.filter(|r| *r > 0) {
            add("a.rating >= ?", vec![r.into()]);
        }
        (w.join(" AND "), args)
    }

    pub fn order(&self) -> String {
        let col = match self.sort.as_str() {
            "name" => "a.name_key",
            "date" => "a.dated_at",
            "size" => "a.size",
            "rating" => "a.rating",
            _ => "a.added_at",
        };
        let dir = if self.asc { "ASC" } else { "DESC" };
        format!("{col} {dir}, a.id {dir}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn db() -> (tempfile::TempDir, Db) {
        let d = tempfile::tempdir().unwrap();
        let db = Db::open(&d.path().join("t.db")).unwrap();
        db.write(|c| {
            c.execute("INSERT INTO sources (id, name, root, created_at) VALUES (1, 's', 'X:/', 0)", [])?;
            Ok(())
        })
        .unwrap();
        (d, db)
    }

    fn file(rel: &str) -> Entry {
        Entry { rel: rel.into(), size: 10, mtime: 5, cloud_only: false }
    }

    fn print(c: &Connection, id: i64, p: &str) {
        c.execute("UPDATE assets SET fingerprint = ?2, thumb_state = 1 WHERE id = ?1", params![id, p]).unwrap();
    }

    fn tag(c: &Connection, id: i64, name: &str) {
        c.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [name]).unwrap();
        c.execute("INSERT INTO asset_tags SELECT ?1, id FROM tags WHERE name = ?2", params![id, name]).unwrap();
        reindex(c, id).unwrap();
    }

    fn count(c: &Connection, f: &Filter) -> i64 {
        let (w, a) = f.sql();
        c.query_row(&format!("SELECT count(*) FROM assets a WHERE {w}"), params_from_iter(a), |r| r.get(0)).unwrap()
    }

    #[test]
    fn moved_file_keeps_tags_whichever_step_finishes_first() {
        for hash_first in [true, false] {
            let (_d, db) = db();
            db.write(|c| {
                let old = upsert(c, 1, &file("a/海邊.jpg"))?.unwrap();
                print(c, old, "ff");
                tag(c, old, "夏天");
                let new = upsert(c, 1, &file("b/改名.jpg"))?.unwrap();
                if hash_first {
                    print(c, new, "ff");
                    reconcile(c, "ff")?;
                }
                mark_missing(c, 1, "", &HashSet::from([new]), &[])?;
                if !hash_first {
                    print(c, new, "ff");
                    reconcile(c, "ff")?;
                }
                let rows: Vec<(i64, String, String)> = c
                    .prepare("SELECT id, rel_path, status FROM assets")?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                assert_eq!(rows, [(old, "b/改名.jpg".into(), "active".into())]);
                assert_eq!(count(c, &Filter { q: "改名 夏天".into(), ..Default::default() }), 1);
                assert_eq!(count(c, &Filter { q: "海邊".into(), ..Default::default() }), 0);
                Ok(())
            })
            .unwrap();
        }
    }

    #[test]
    fn organized_duplicate_is_not_overwritten() {
        let (_d, db) = db();
        db.write(|c| {
            let a = upsert(c, 1, &file("a.jpg"))?.unwrap();
            let b = upsert(c, 1, &file("b.jpg"))?.unwrap();
            print(c, a, "ff");
            print(c, b, "ff");
            tag(c, a, "甲");
            tag(c, b, "乙");
            mark_missing(c, 1, "", &HashSet::from([b]), &[])?;
            assert_eq!(count(c, &Filter::default()), 1);
            assert_eq!(count(c, &Filter { view: "missing".into(), ..Default::default() }), 1);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn deleting_plain_copy_keeps_original_record() {
        let (_d, db) = db();
        db.write(|c| {
            let a = upsert(c, 1, &file("a.jpg"))?.unwrap();
            let b = upsert(c, 1, &file("copy.jpg"))?.unwrap();
            print(c, a, "ff");
            print(c, b, "ff");
            mark_missing(c, 1, "", &HashSet::from([a]), &[])?;
            let rows: Vec<i64> =
                c.prepare("SELECT id FROM assets")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            assert_eq!(rows, [a]);
            // 沒整理過的檔案改名後，id 也要維持不變
            let moved = upsert(c, 1, &file("renamed.jpg"))?.unwrap();
            print(c, moved, "ff");
            mark_missing(c, 1, "", &HashSet::from([moved]), &[])?;
            let row: (i64, String) = c.query_row("SELECT id, rel_path FROM assets", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            assert_eq!(row, (a, "renamed.jpg".into()));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn unreadable_folder_and_prefix_limit_missing_marks() {
        let (_d, db) = db();
        db.write(|c| {
            for p in ["a/1.png", "ab/2.png", "c/3.png", "a.png"] {
                upsert(c, 1, &file(p))?;
            }
            assert_eq!(mark_missing(c, 1, "a", &HashSet::new(), &[])?, 1);
            assert_eq!(mark_missing(c, 1, "", &HashSet::new(), &["ab".into()])?, 2);
            assert_eq!(count(c, &Filter::default()), 1);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn changed_file_is_processed_again_and_non_assets_ignored() {
        let (_d, db) = db();
        db.write(|c| {
            let id = upsert(c, 1, &file("a.jpg"))?.unwrap();
            print(c, id, "ff");
            tag(c, id, "x");
            upsert(c, 1, &Entry { mtime: 6, ..file("a.jpg") })?;
            let (p, s): (Option<String>, i64) =
                c.query_row("SELECT fingerprint, thumb_state FROM assets", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            assert_eq!((p, s), (None, 0));
            assert_eq!(count(c, &Filter { tags: "1".into(), ..Default::default() }), 1);
            assert!(upsert(c, 1, &file("main.rs"))?.is_none());
            Ok(())
        })
        .unwrap();
    }
}
