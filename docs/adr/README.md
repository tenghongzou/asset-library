# 架構決策紀錄（ADR）

| 編號 | 標題 | 狀態 |
|---|---|---|
| [0001](./0001-rust-sqlite-web-ui.md) | Rust 單一執行檔 + SQLite + 網頁介面 | Accepted |
| [0002](./0002-index-in-place.md) | 檔案留在原處，只建索引，不改動原檔 | Accepted |
| [0003](./0003-database-as-work-queue.md) | 資料庫就是待辦清單，中斷後自動接續 | Accepted |
| [0004](./0004-cjk-bigram-search.md) | 中文搜尋用二字切分 + FTS5 | Accepted |
| [0005](./0005-fingerprint-move-detection.md) | 以內容指紋認回改名或搬移的檔案 | Accepted |
| [0006](./0006-storage-trait-and-offline.md) | 檔案存取走 `Storage` 介面；連不上不等於遺失 | Accepted |
| [0007](./0007-disk-friendly-scheduling.md) | 依磁碟種類限制同時讀取數，背景低優先權 | Accepted |
| [0008](./0008-loopback-only-until-login.md) | 加上登入之前只綁本機，並預留多使用者 | Accepted |
| [0009](./0009-media-extraction.md) | 預覽：Rust 套件優先，ffmpeg 補足，優先取內嵌預覽 | Accepted |
| [0010](./0010-tauri-desktop-in-process.md) | 桌面版用 Tauri 2，後端在同一個程式內執行 | Accepted |
| [0011](./0011-drag-out-by-id-copy-only.md) | 拖出檔案：網頁只給 id，固定為複製 | Accepted |
| [0012](./0012-interface-and-icons.md) | 介面原則；小圖示用 Lucide，App 圖示自製 | Accepted |

格式：背景 → 選項 → 決策 → 理由 → 後果。沒有認真比較過其他做法時省略「選項」。新 ADR 取代舊 ADR 時，舊者標記 Superseded 並互相連結。
