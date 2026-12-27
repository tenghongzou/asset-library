use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use rusqlite::types::Value as Sql;
use rusqlite::{OptionalExtension, Transaction, params, params_from_iter};
use serde::Deserialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::assets::{self, Filter, LOCAL_USER};
use crate::server::App;
use crate::storage::open_source;
use crate::{kinds, media, now_ms, sys, worker};

type Ctx = State<Arc<App>>;
type Reply<T = Json<Value>> = Result<T, Error>;

pub enum Error {
    User(StatusCode, String),
    Internal(anyhow::Error),
}

impl<E: Into<anyhow::Error>> From<E> for Error {
    fn from(e: E) -> Self {
        let e = e.into();
        match e.downcast::<UserError>() {
            Ok(UserError(s, m)) => Error::User(s, m),
            Err(e) => Error::Internal(e),
        }
    }
}

/// 在資料庫交易內回報使用者看得懂的錯誤（交易會還原）。
#[derive(Debug)]
struct UserError(StatusCode, String);
impl std::fmt::Display for UserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}
impl std::error::Error for UserError {}

fn bad(m: impl Into<String>) -> anyhow::Error {
    UserError(StatusCode::BAD_REQUEST, m.into()).into()
}
fn missing() -> anyhow::Error {
    UserError(StatusCode::NOT_FOUND, "找不到這筆資料".into()).into()
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (s, m) = match self {
            Error::User(s, m) => (s, m),
            Error::Internal(e) => {
                tracing::error!(error = format!("{e:#}"), "請求處理失敗");
                (StatusCode::INTERNAL_SERVER_ERROR, "伺服器發生錯誤，詳情請看日誌".into())
            }
        };
        (s, Json(json!({ "error": m }))).into_response()
    }
}

/// SQLite 與檔案操作都是同步的，移到阻塞執行緒池。
async fn blocking<T: Send + 'static>(
    app: &Arc<App>,
    f: impl FnOnce(&App) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, Error> {
    let app = app.clone();
    Ok(tokio::task::spawn_blocking(move || f(&app)).await??)
}

pub fn router(app: Arc<App>) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/status", get(status))
        .route("/facets", get(facets))
        .route("/fs", get(browse))
        .route("/sources", get(list_sources).post(add_source))
        .route("/sources/{id}", patch(rename_source).delete(delete_source))
        .route("/sources/{id}/scan", post(scan_source))
        .route("/sources/{id}/folders", get(folders))
        .route("/assets", get(list))
        .route("/assets/ids", get(list_ids))
        .route("/assets/batch", post(batch))
        .route("/assets/tags", post(tags_of))
        .route("/assets/forget", post(forget))
        .route("/assets/retry", post(retry))
        .route("/assets/{id}", get(detail))
        .route("/assets/{id}/file", get(file))
        .route("/assets/{id}/preview", get(preview))
        .route("/assets/{id}/open", post(open))
        .route("/assets/{id}/reveal", post(reveal))
        .route("/thumbs/{print}", get(thumb))
        .route("/tags/{id}", patch(rename_tag).delete(delete_tag))
        .route("/collections", post(add_collection))
        .route("/collections/{id}", patch(rename_collection).delete(delete_collection))
        .fallback(|| async { Error::from(missing()) });
    Router::new().nest("/api", api).fallback(page).layer(middleware::from_fn(guard)).with_state(app)
}

/// 沒有登入機制，所以必須擋下其他網站對本機服務的請求：
/// Host 檢查防 DNS rebinding，Sec-Fetch-Site 與自訂標頭防跨站請求。
async fn guard(req: Request, next: Next) -> Response {
    let h = req.headers();
    let text = |k: &str| h.get(k).and_then(|v| v.to_str().ok());
    let host = text("host").unwrap_or_default();
    let host = host.rsplit_once(':').map_or(host, |(h, _)| h);
    let local = matches!(host, "127.0.0.1" | "localhost" | "[::1]");
    let api = req.uri().path().starts_with("/api/");
    let same_site = matches!(text("sec-fetch-site"), None | Some("same-origin" | "none"));
    let safe = matches!(*req.method(), Method::GET | Method::HEAD);
    if !local || (api && !same_site) || (!safe && text("x-asset-library").is_none()) {
        return Error::User(StatusCode::FORBIDDEN, "拒絕來自其他網站的請求".into()).into_response();
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    h.entry(header::CONTENT_SECURITY_POLICY).or_insert(HeaderValue::from_static(
        "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self'; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'",
    ));
    res
}

#[derive(rust_embed::RustEmbed)]
#[folder = "web/dist"]
struct Web;

async fn page(req: Request) -> Response {
    let path = req.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match Web::get(path) {
        Some(f) => {
            let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            ([(header::CONTENT_TYPE, mime.as_ref()), (header::CACHE_CONTROL, cache)], f.data).into_response()
        }
        None => (StatusCode::NOT_FOUND, "找不到頁面").into_response(),
    }
}

async fn health(State(app): Ctx) -> Reply {
    blocking(&app, |a| {
        a.db.read(|c| Ok(c.query_row("SELECT count(*) FROM sources", [], |r| r.get::<_, i64>(0))?))?;
        Ok(Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION"), "ffmpeg": a.ffmpeg.get().cloned().flatten() })))
    })
    .await
}

async fn status(State(app): Ctx) -> Reply {
    blocking(&app, |a| {
        let pending: i64 = a.db.read(|c| {
            Ok(c.query_row("SELECT count(*) FROM assets WHERE thumb_state = 0 AND status = 'active'", [], |r| r.get(0))?)
        })?;
        Ok(Json(json!({ "pending": pending, "scans": a.scans.list(), "ffmpeg": a.ffmpeg.get().is_some_and(Option::is_some) })))
    })
    .await
}

async fn facets(State(app): Ctx) -> Reply {
    blocking(&app, |a| {
        a.db.read(|c| {
            let rows = |sql: &str, keys: &[&str]| -> anyhow::Result<Vec<Value>> { query_json(c, sql, vec![], keys) };
            Ok(Json(json!({
                "kinds": rows("SELECT kind, count(*) FROM assets WHERE status = 'active' GROUP BY kind", &["kind", "count"])?,
                "tags": rows("SELECT t.id, t.name, (SELECT count(*) FROM asset_tags x JOIN assets a ON a.id = x.asset_id WHERE x.tag_id = t.id AND a.status = 'active') FROM tags t ORDER BY 3 DESC, t.name", &["id", "name", "count"])?,
                "collections": rows("SELECT k.id, k.name, (SELECT count(*) FROM collection_items x JOIN assets a ON a.id = x.asset_id WHERE x.collection_id = k.id AND a.status = 'active') FROM collections k ORDER BY k.name", &["id", "name", "count"])?,
                "missing": c.query_row("SELECT count(*) FROM assets WHERE status = 'missing'", [], |r| r.get::<_, i64>(0))?,
                "failed": c.query_row("SELECT count(*) FROM assets WHERE status = 'active' AND thumb_state = 3", [], |r| r.get::<_, i64>(0))?,
            })))
        })
    })
    .await
}

fn query_json(c: &rusqlite::Connection, sql: &str, args: Vec<Sql>, keys: &[&str]) -> anyhow::Result<Vec<Value>> {
    let mut st = c.prepare_cached(sql)?;
    let rows = st.query_map(params_from_iter(args), |r| {
        let mut m = serde_json::Map::with_capacity(keys.len());
        for (i, k) in keys.iter().enumerate() {
            let v = match r.get::<_, Sql>(i)? {
                Sql::Null | Sql::Blob(_) => Value::Null,
                Sql::Integer(n) => n.into(),
                Sql::Real(f) => f.into(),
                Sql::Text(s) => s.into(),
            };
            m.insert((*k).to_owned(), v);
        }
        Ok(Value::Object(m))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// ---------- 來源 ----------

#[derive(Deserialize)]
struct PathQuery {
    #[serde(default)]
    path: String,
}

/// 新增來源時用的資料夾瀏覽。
async fn browse(State(app): Ctx, Query(q): Query<PathQuery>) -> Reply {
    blocking(&app, move |_| {
        if q.path.trim().is_empty() {
            let v: Vec<Value> = sys::drives().into_iter().map(|d| json!({ "name": d, "path": d })).collect();
            return Ok(Json(json!({ "path": "", "parent": null, "dirs": v })));
        }
        let dir = PathBuf::from(q.path.trim());
        let items = std::fs::read_dir(&dir).map_err(|_| bad("無法開啟這個資料夾"))?;
        let mut v: Vec<(String, String)> = items
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path().into_os_string().into_string().ok()?)))
            .filter(|(n, _)| !n.starts_with('$') && !n.starts_with('.') && n != "System Volume Information")
            .collect();
        v.sort_by_cached_key(|(n, _)| crate::text::sort_key(n));
        let dirs: Vec<Value> = v.into_iter().map(|(n, p)| json!({ "name": n, "path": p })).collect();
        let parent = dir.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Json(json!({ "path": dir.to_string_lossy(), "parent": parent, "dirs": dirs })))
    })
    .await
}

async fn list_sources(State(app): Ctx) -> Reply {
    blocking(&app, |a| {
        a.db.read(|c| {
            Ok(Json(Value::Array(query_json(
                c,
                "SELECT s.id, s.name, s.kind, s.root, s.online, s.last_scan_at, s.last_error,
                        (SELECT count(*) FROM assets a WHERE a.source_id = s.id AND a.status = 'active')
                 FROM sources s ORDER BY s.name",
                vec![],
                &["id", "name", "kind", "root", "online", "last_scan_at", "last_error", "count"],
            )?)))
        })
    })
    .await
}

#[derive(Deserialize)]
struct NewSource {
    path: String,
    #[serde(default)]
    name: String,
}

fn fold(p: &FsPath) -> PathBuf {
    if cfg!(windows) { PathBuf::from(p.to_string_lossy().to_lowercase()) } else { p.to_owned() }
}

async fn add_source(State(app): Ctx, Json(b): Json<NewSource>) -> Reply {
    blocking(&app, move |a| {
        let raw = PathBuf::from(b.path.trim().trim_matches('"'));
        if !raw.is_absolute() {
            return Err(bad("請輸入完整路徑，例如 D:\\素材"));
        }
        // components() 會去掉多餘的分隔符號
        let root: PathBuf = std::path::absolute(&raw)?.components().collect();
        if root.is_file() {
            return Err(bad("只能加入資料夾，請改用檔案所在的資料夾"));
        }
        if !root.is_dir() {
            return Err(bad("找不到這個資料夾"));
        }
        let text = root.to_str().ok_or_else(|| bad("資料夾名稱含有無法辨識的字元"))?.to_owned();
        let name = match b.name.trim() {
            "" => root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| text.clone()),
            n => n.to_owned(),
        };
        let id = a.db.write(|c| {
            let roots: Vec<String> =
                c.prepare("SELECT root FROM sources")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let new = fold(&root);
            for r in roots {
                let old = fold(FsPath::new(&r));
                if new.starts_with(&old) || old.starts_with(&new) {
                    return Err(bad(format!("與既有來源重疊：{r}")));
                }
            }
            c.execute("INSERT INTO sources (name, root, created_at) VALUES (?1, ?2, ?3)", params![name, text, now_ms()])?;
            Ok(c.last_insert_rowid())
        })?;
        a.scan(id);
        Ok(Json(json!({ "id": id })))
    })
    .await
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

impl Name {
    fn clean(&self) -> anyhow::Result<&str> {
        clean_name(&self.name)
    }
}

fn clean_name(s: &str) -> anyhow::Result<&str> {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 80 || s.chars().any(char::is_control) {
        return Err(bad("名稱需為 1 到 80 個字"));
    }
    Ok(s)
}

fn changed(n: usize) -> anyhow::Result<Json<Value>> {
    if n == 0 { Err(missing()) } else { Ok(Json(json!({ "ok": true }))) }
}

async fn rename_source(State(app): Ctx, Path(id): Path<i64>, Json(b): Json<Name>) -> Reply {
    blocking(&app, move |a| {
        a.db.write(|c| changed(c.execute("UPDATE sources SET name = ?2 WHERE id = ?1", params![id, b.clean()?])?))
    })
    .await
}

/// 只移除索引，不碰原始檔案。
async fn delete_source(State(app): Ctx, Path(id): Path<i64>) -> Reply {
    blocking(&app, move |a| {
        let r = a.db.write(|c| changed(c.execute("DELETE FROM sources WHERE id = ?1", [id])?))?;
        a.rewatch(id);
        Ok(r)
    })
    .await
}

async fn scan_source(State(app): Ctx, Path(id): Path<i64>) -> Reply {
    app.scan(id);
    Ok(Json(json!({ "ok": true })))
}

async fn folders(State(app): Ctx, Path(id): Path<i64>) -> Reply {
    blocking(&app, move |a| {
        a.db.read(|c| {
            let mut st = c.prepare_cached("SELECT rel_path FROM assets WHERE source_id = ?1 AND status = 'active'")?;
            let mut m = std::collections::BTreeMap::<String, i64>::new();
            for rel in st.query_map([id], |r| r.get::<_, String>(0))? {
                let rel = rel?;
                // 每一層上層資料夾都累計，數字與點選後的結果一致
                for (i, _) in rel.match_indices('/') {
                    *m.entry(rel[..i].to_owned()).or_default() += 1;
                }
            }
            let v: Vec<Value> = m.into_iter().map(|(p, n)| json!({ "path": p, "count": n })).collect();
            Ok(Json(Value::Array(v)))
        })
    })
    .await
}

// ---------- 素材 ----------

#[derive(Deserialize)]
struct Paging {
    #[serde(default)]
    offset: i64,
    #[serde(default)]
    limit: Option<i64>,
}

const ITEM: &str = "a.id, a.name, a.ext, a.kind, a.fingerprint, a.thumb_state, a.width, a.height, a.duration_ms, a.rating, a.size, a.dated_at";
const ITEM_KEYS: &[&str] =
    &["id", "name", "ext", "kind", "print", "thumb", "width", "height", "duration", "rating", "size", "dated_at"];

async fn list(State(app): Ctx, Query(f): Query<Filter>, Query(p): Query<Paging>) -> Reply {
    blocking(&app, move |a| {
        a.db.read(|c| {
            let (w, args) = f.sql();
            let total: i64 = c
                .prepare_cached(&format!("SELECT count(*) FROM assets a WHERE {w}"))?
                .query_row(params_from_iter(args.clone()), |r| r.get(0))?;
            let mut args = args;
            args.extend([Sql::from(p.limit.unwrap_or(200).clamp(1, 500)), p.offset.max(0).into()]);
            // 先只排序 id 再取整列，深頁碼不必搬動大欄位
            let sql = format!(
                "SELECT {ITEM} FROM (SELECT a.id AS k FROM assets a WHERE {w} ORDER BY {o} LIMIT ? OFFSET ?) p
                 JOIN assets a ON a.id = p.k ORDER BY {o}",
                o = f.order()
            );
            Ok(Json(json!({ "total": total, "items": query_json(c, &sql, args, ITEM_KEYS)? })))
        })
    })
    .await
}

async fn list_ids(State(app): Ctx, Query(f): Query<Filter>) -> Reply {
    blocking(&app, move |a| {
        a.db.read(|c| {
            let (w, args) = f.sql();
            let ids: Vec<i64> = c
                .prepare_cached(&format!("SELECT a.id FROM assets a WHERE {w} ORDER BY {}", f.order()))?
                .query_map(params_from_iter(args), |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(Json(json!(ids)))
        })
    })
    .await
}

struct Located {
    path: PathBuf,
    kind: String,
    ext: String,
    print: Option<String>,
    size: i64,
}

/// 素材原檔的位置與縮圖檔（桌面程式拖出檔案時使用）。
pub fn original(a: &App, id: i64) -> anyhow::Result<(PathBuf, Option<PathBuf>)> {
    let at = locate(a, id)?;
    let thumb = at.print.filter(|p| valid_print(p)).map(|p| a.cfg.thumb(&p));
    Ok((at.path, thumb))
}

fn locate(a: &App, id: i64) -> anyhow::Result<Located> {
    let row = a.db.read(|c| {
        Ok(c.query_row(
            "SELECT s.kind, s.root, a.rel_path, a.kind, a.ext, a.fingerprint, a.size
             FROM assets a JOIN sources s ON s.id = a.source_id WHERE a.id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                    r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?,
                ))
            },
        )
        .optional()?)
    })?;
    let (sk, root, rel, kind, ext, print, size) = row.ok_or_else(missing)?;
    let path = open_source(&sk, &root, &a.cfg.data_dir)?.local_path(&rel)?;
    Ok(Located { path, kind, ext, print, size })
}

async fn detail(State(app): Ctx, Path(id): Path<i64>) -> Reply {
    blocking(&app, move |a| {
        let at = locate(a, id)?;
        a.db.read(|c| {
            let keys = [
                "id", "name", "ext", "kind", "print", "thumb", "width", "height", "duration", "rating", "size", "dated_at",
                "rel_path", "mtime", "status", "error", "meta", "note", "author", "origin_url", "license", "license_expires",
                "added_at", "source_name", "copies",
            ];
            let sql = format!(
                "SELECT {ITEM}, a.rel_path, a.mtime, a.status, a.error, a.meta, a.note, a.author, a.origin_url, a.license,
                        a.license_expires, a.added_at, s.name,
                        (SELECT count(*) FROM assets b WHERE b.fingerprint = a.fingerprint AND b.id <> a.id AND b.status = 'active' AND b.size > 0)
                 FROM assets a JOIN sources s ON s.id = a.source_id WHERE a.id = ?1"
            );
            let mut v = query_json(c, &sql, vec![id.into()], &keys)?.pop().ok_or_else(missing)?;
            let meta = v["meta"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| json!({}));
            v["meta"] = meta;
            v["path"] = at.path.to_string_lossy().into();
            v["native"] = kinds::browser_can_show(&at.ext).into();
            v["tags"] = query_json(c, "SELECT t.id, t.name FROM asset_tags x JOIN tags t ON t.id = x.tag_id WHERE x.asset_id = ?1 ORDER BY t.name", vec![id.into()], &["id", "name"])?.into();
            v["collections"] = query_json(c, "SELECT k.id, k.name FROM collection_items x JOIN collections k ON k.id = x.collection_id WHERE x.asset_id = ?1 ORDER BY k.name", vec![id.into()], &["id", "name"])?.into();
            Ok(Json(v))
        })
    })
    .await
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Batch {
    ids: Vec<i64>,
    add_tags: Vec<String>,
    remove_tags: Vec<i64>,
    add_to: Option<i64>,
    remove_from: Option<i64>,
    rating: Option<i64>,
    note: Option<String>,
    author: Option<String>,
    origin_url: Option<String>,
    license: Option<String>,
    /// 空字串代表清除
    license_expires: Option<String>,
}

fn id_list(ids: &[i64]) -> String {
    serde_json::to_string(ids).unwrap_or_else(|_| "[]".into())
}

fn exists(c: &Transaction, table: &str, id: i64) -> anyhow::Result<()> {
    let ok: bool = c.query_row(&format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"), [id], |r| r.get(0))?;
    if ok { Ok(()) } else { Err(missing()) }
}

async fn batch(State(app): Ctx, Json(b): Json<Batch>) -> Reply {
    blocking(&app, move |a| {
        if b.ids.is_empty() {
            return Err(bad("沒有選取素材"));
        }
        if b.rating.is_some_and(|r| !(0..=5).contains(&r)) {
            return Err(bad("評分需為 0 到 5"));
        }
        if let Some(d) = b.license_expires.as_deref().filter(|d| !d.is_empty()) {
            chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| bad("授權到期日格式不正確"))?;
        }
        let ids = id_list(&b.ids);
        a.db.write(|c| {
            for t in &b.add_tags {
                let name = clean_name(t)?;
                c.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [name])?;
                c.execute(
                    "INSERT OR IGNORE INTO asset_tags (asset_id, tag_id)
                     SELECT a.id, t.id FROM json_each(?1) j JOIN assets a ON a.id = j.value JOIN tags t ON t.name = ?2",
                    params![ids, name],
                )?;
            }
            for t in &b.remove_tags {
                c.execute("DELETE FROM asset_tags WHERE tag_id = ?2 AND asset_id IN (SELECT value FROM json_each(?1))", params![ids, t])?;
            }
            if let Some(k) = b.add_to {
                exists(c, "collections", k)?;
                c.execute(
                    "INSERT OR IGNORE INTO collection_items (collection_id, asset_id, added_at)
                     SELECT ?2, a.id, ?3 FROM json_each(?1) j JOIN assets a ON a.id = j.value",
                    params![ids, k, now_ms()],
                )?;
            }
            if let Some(k) = b.remove_from {
                c.execute("DELETE FROM collection_items WHERE collection_id = ?2 AND asset_id IN (SELECT value FROM json_each(?1))", params![ids, k])?;
            }
            // 回傳原本的評分（評分 → 素材），讓介面可以復原
            let mut before = std::collections::BTreeMap::<i64, Vec<i64>>::new();
            if let Some(r) = b.rating {
                let old = c
                    .prepare("SELECT rating, id FROM assets WHERE rating <> ?2 AND id IN (SELECT value FROM json_each(?1))")?
                    .query_map(params![ids, r], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<Vec<(i64, i64)>>>()?;
                old.into_iter().for_each(|(rating, id)| before.entry(rating).or_default().push(id));
                c.execute("UPDATE assets SET rating = ?2 WHERE id IN (SELECT value FROM json_each(?1))", params![ids, r])?;
            }
            for (col, v) in [("note", &b.note), ("author", &b.author), ("origin_url", &b.origin_url), ("license", &b.license)] {
                if let Some(v) = v {
                    c.execute(&format!("UPDATE assets SET {col} = ?2 WHERE id IN (SELECT value FROM json_each(?1))"), params![ids, v.trim()])?;
                }
            }
            if let Some(d) = &b.license_expires {
                c.execute("UPDATE assets SET license_expires = nullif(?2, '') WHERE id IN (SELECT value FROM json_each(?1))", params![ids, d])?;
            }
            if !b.add_tags.is_empty() || !b.remove_tags.is_empty() || b.note.is_some() || b.author.is_some() {
                b.ids.iter().try_for_each(|id| assets::reindex(c, *id))?;
            }
            Ok(Json(json!({ "ok": true, "ratings_before": before })))
        })
    })
    .await
}

#[derive(Deserialize)]
struct Ids {
    ids: Vec<i64>,
}

/// 這些素材用到的標籤，以及各有幾個素材使用。
async fn tags_of(State(app): Ctx, Json(b): Json<Ids>) -> Reply {
    blocking(&app, move |a| {
        a.db.read(|c| {
            Ok(Json(Value::Array(query_json(
                c,
                "SELECT t.id, t.name, count(*) FROM asset_tags x JOIN tags t ON t.id = x.tag_id
                 WHERE x.asset_id IN (SELECT value FROM json_each(?)) GROUP BY t.id ORDER BY 3 DESC, t.name",
                vec![id_list(&b.ids).into()],
                &["id", "name", "count"],
            )?)))
        })
    })
    .await
}

/// 移除「找不到檔案」的紀錄。還存在的檔案不受影響。
async fn forget(State(app): Ctx, Json(b): Json<Ids>) -> Reply {
    blocking(&app, move |a| {
        a.db.write(|c| {
            let n = c.execute(
                "DELETE FROM assets WHERE status = 'missing' AND id IN (SELECT value FROM json_each(?1))",
                [id_list(&b.ids)],
            )?;
            Ok(Json(json!({ "removed": n })))
        })
    })
    .await
}

async fn retry(State(app): Ctx) -> Reply {
    blocking(&app, |a| {
        let n = a.db.write(|c| Ok(c.execute("UPDATE assets SET thumb_state = 0, error = NULL WHERE thumb_state = 3 AND status = 'active'", [])?))?;
        a.wake_workers();
        Ok(Json(json!({ "queued": n })))
    })
    .await
}

async fn send_file(path: &FsPath, req: Request) -> Result<Response, Error> {
    let res = ServeFile::new(path).oneshot(req).await?;
    Ok(res.map(Body::new))
}

async fn file(State(app): Ctx, Path(id): Path<i64>, req: Request) -> Reply<Response> {
    let at = blocking(&app, move |a| locate(a, id)).await?;
    let mut res = send_file(&at.path, req).await?;
    let h = res.headers_mut();
    // SVG 可能含有指令碼，直接開啟時放進沙箱
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
    Ok(res)
}

fn valid_print(p: &str) -> bool {
    p.len() == 40 && p.bytes().all(|b| b.is_ascii_hexdigit())
}

fn immutable(mut res: Response) -> Response {
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    res
}

async fn thumb(State(app): Ctx, Path(print): Path<String>, req: Request) -> Reply<Response> {
    if !valid_print(&print) {
        return Err(missing().into());
    }
    let path = app.cfg.thumb(&print);
    if !tokio::fs::try_exists(&path).await? {
        // 快取被清掉了，排入重新產生
        blocking(&app, move |a| {
            a.db.write(|c| Ok(c.execute("UPDATE assets SET thumb_state = 0 WHERE fingerprint = ?1 AND thumb_state = 1", [print])?))?;
            a.wake_workers();
            Ok(())
        })
        .await?;
        return Err(missing().into());
    }
    Ok(immutable(send_file(&path, req).await?))
}

/// 瀏覽器無法直接顯示的格式（PSD、RAW、TIFF…）轉成大圖。
async fn preview(State(app): Ctx, Path(id): Path<i64>, req: Request) -> Reply<Response> {
    let at = blocking(&app, move |a| locate(a, id)).await?;
    let print = at.print.clone().filter(|p| valid_print(p)).ok_or_else(missing)?;
    let dest = app.cfg.preview(&print);
    if !tokio::fs::try_exists(&dest).await? {
        let _permit = app.previews.acquire().await?;
        let out = dest.clone();
        blocking(&app, move |a| {
            if out.exists() {
                return Ok(());
            }
            let bytes = if media::wants_bytes(&at.kind, &at.ext) && at.size <= 200 << 20 { Some(std::fs::read(&at.path).map_err(|_| bad("無法讀取檔案"))?) } else { None };
            let ex = std::panic::catch_unwind(|| media::extract(&a.cfg.tools, &at.path, &at.kind, &at.ext, bytes.as_deref()))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("解碼失敗")))
                .map_err(|e| bad(format!("無法產生預覽：{e:#}")))?;
            let img = ex.image.ok_or_else(|| bad("這種格式不支援預覽"))?;
            worker::write_file(&out, &media::encode_webp(&img, 2048)?)
        })
        .await?;
    }
    Ok(immutable(send_file(&dest, req).await?))
}

/// 用系統預設程式開啟。服務只接受本機連線，所以會開在使用者自己的桌面上。
async fn open(State(app): Ctx, Path(id): Path<i64>) -> Reply {
    blocking(&app, move |a| {
        opener::open(locate(a, id)?.path).map_err(|e| bad(format!("無法開啟：{e}")))?;
        Ok(Json(json!({ "ok": true })))
    })
    .await
}

async fn reveal(State(app): Ctx, Path(id): Path<i64>) -> Reply {
    blocking(&app, move |a| {
        opener::reveal(locate(a, id)?.path).map_err(|e| bad(format!("無法開啟檔案總管：{e}")))?;
        Ok(Json(json!({ "ok": true })))
    })
    .await
}

// ---------- 標籤與收藏集 ----------

fn tagged(c: &Transaction, tag: i64) -> anyhow::Result<Vec<i64>> {
    Ok(c.prepare("SELECT asset_id FROM asset_tags WHERE tag_id = ?1")?
        .query_map([tag], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

#[derive(Deserialize)]
struct TagName {
    name: String,
    #[serde(default)]
    merge: bool,
}

/// 改成已存在的名稱時會合併兩個標籤。合併後無法分開，所以要明確帶上 `merge`，否則回應 409。
async fn rename_tag(State(app): Ctx, Path(id): Path<i64>, Json(b): Json<TagName>) -> Reply {
    blocking(&app, move |a| {
        a.db.write(|c| {
            let name = clean_name(&b.name)?;
            exists(c, "tags", id)?;
            let used = tagged(c, id)?;
            let other: Option<i64> =
                c.query_row("SELECT id FROM tags WHERE name = ?1 AND id <> ?2", params![name, id], |r| r.get(0)).optional()?;
            match other {
                Some(_) if !b.merge => {
                    return Err(UserError(StatusCode::CONFLICT, format!("「{name}」已經存在")).into());
                }
                Some(o) => {
                    c.execute("INSERT OR IGNORE INTO asset_tags SELECT asset_id, ?2 FROM asset_tags WHERE tag_id = ?1", params![id, o])?;
                    c.execute("DELETE FROM tags WHERE id = ?1", [id])?;
                }
                None => {
                    c.execute("UPDATE tags SET name = ?2 WHERE id = ?1", params![id, name])?;
                }
            }
            used.iter().try_for_each(|x| assets::reindex(c, *x))?;
            Ok(Json(json!({ "id": other.unwrap_or(id) })))
        })
    })
    .await
}

async fn delete_tag(State(app): Ctx, Path(id): Path<i64>) -> Reply {
    blocking(&app, move |a| {
        a.db.write(|c| {
            let used = tagged(c, id)?;
            let n = c.execute("DELETE FROM tags WHERE id = ?1", [id])?;
            used.iter().try_for_each(|x| assets::reindex(c, *x))?;
            changed(n)
        })
    })
    .await
}

fn unique_collection(c: &Transaction, name: &str, id: i64) -> anyhow::Result<()> {
    let dup: bool = c.query_row(
        "SELECT EXISTS (SELECT 1 FROM collections WHERE owner_id = ?1 AND name = ?2 AND id <> ?3)",
        params![LOCAL_USER, name, id],
        |r| r.get(0),
    )?;
    if dup { Err(bad("已經有同名的收藏集")) } else { Ok(()) }
}

async fn add_collection(State(app): Ctx, Json(b): Json<Name>) -> Reply {
    blocking(&app, move |a| {
        a.db.write(|c| {
            let name = b.clean()?;
            unique_collection(c, name, 0)?;
            c.execute("INSERT INTO collections (owner_id, name, created_at) VALUES (?1, ?2, ?3)", params![LOCAL_USER, name, now_ms()])?;
            Ok(Json(json!({ "id": c.last_insert_rowid() })))
        })
    })
    .await
}

async fn rename_collection(State(app): Ctx, Path(id): Path<i64>, Json(b): Json<Name>) -> Reply {
    blocking(&app, move |a| {
        a.db.write(|c| {
            let name = b.clean()?;
            unique_collection(c, name, id)?;
            changed(c.execute("UPDATE collections SET name = ?2 WHERE id = ?1", params![id, name])?)
        })
    })
    .await
}

async fn delete_collection(State(app): Ctx, Path(id): Path<i64>) -> Reply {
    blocking(&app, move |a| a.db.write(|c| changed(c.execute("DELETE FROM collections WHERE id = ?1", [id])?))).await
}
