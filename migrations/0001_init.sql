-- 時間一律為 Unix 毫秒
CREATE TABLE users (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);
-- 目前沒有登入功能，所有操作都算在這個使用者上
INSERT INTO users (id, name) VALUES (1, 'local');

CREATE TABLE sources (
    id           INTEGER PRIMARY KEY,
    name         TEXT NOT NULL,
    kind         TEXT NOT NULL DEFAULT 'local',   -- 之後加遠端來源時擴充
    root         TEXT NOT NULL UNIQUE,
    online       INTEGER NOT NULL DEFAULT 1,
    created_at   INTEGER NOT NULL,
    last_scan_at INTEGER,
    last_error   TEXT
);

CREATE TABLE assets (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    source_id       INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    rel_path        TEXT NOT NULL,                -- 一律用 / 分隔
    name            TEXT NOT NULL,
    name_key        TEXT NOT NULL,                -- 自然排序用（img2 排在 img10 前）
    ext             TEXT NOT NULL,
    kind            TEXT NOT NULL,
    size            INTEGER NOT NULL,
    mtime           INTEGER NOT NULL,
    fingerprint     TEXT,
    status          TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'missing')),
    missing_since   INTEGER,
    -- 0 待處理、1 有縮圖、2 不支援預覽、3 處理失敗、4 檔案只在雲端
    thumb_state     INTEGER NOT NULL DEFAULT 0,
    error           TEXT,
    width           INTEGER,
    height          INTEGER,
    duration_ms     INTEGER,
    dated_at        INTEGER NOT NULL,             -- 拍攝時間，沒有就用檔案修改時間
    meta            TEXT NOT NULL DEFAULT '{}',
    rating          INTEGER NOT NULL DEFAULT 0 CHECK (rating BETWEEN 0 AND 5),
    note            TEXT NOT NULL DEFAULT '',
    author          TEXT NOT NULL DEFAULT '',
    origin_url      TEXT NOT NULL DEFAULT '',
    license         TEXT NOT NULL DEFAULT '',
    license_expires TEXT,                         -- YYYY-MM-DD
    added_at        INTEGER NOT NULL,
    UNIQUE (source_id, rel_path)
);
CREATE INDEX assets_added   ON assets (status, added_at, id);
CREATE INDEX assets_dated   ON assets (status, dated_at, id);
CREATE INDEX assets_name    ON assets (status, name_key, id);
CREATE INDEX assets_size    ON assets (status, size, id);
CREATE INDEX assets_rating  ON assets (status, rating, id);
CREATE INDEX assets_kind    ON assets (status, kind, added_at, id);
CREATE INDEX assets_print   ON assets (fingerprint) WHERE fingerprint IS NOT NULL;
CREATE INDEX assets_pending ON assets (id) WHERE thumb_state = 0 AND status = 'active';

CREATE TABLE tags (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE asset_tags (
    asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    tag_id   INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (asset_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX asset_tags_tag ON asset_tags (tag_id, asset_id);

CREATE TABLE collections (
    id         INTEGER PRIMARY KEY,
    owner_id   INTEGER NOT NULL DEFAULT 1 REFERENCES users(id),
    name       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (owner_id, name)
);
CREATE TABLE collection_items (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    asset_id      INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    added_at      INTEGER NOT NULL,
    PRIMARY KEY (collection_id, asset_id)
) WITHOUT ROWID;
CREATE INDEX collection_items_asset ON collection_items (asset_id);

-- 內容由程式先做中文二字切分再寫入，rowid = assets.id
CREATE VIRTUAL TABLE asset_fts USING fts5 (body, tokenize = 'unicode61 remove_diacritics 2');
CREATE TRIGGER assets_fts_delete AFTER DELETE ON assets BEGIN
    DELETE FROM asset_fts WHERE rowid = old.id;
END;
