<img src="brand/icon.svg" alt="" width="72">

# 素材庫

在自己的電腦上瀏覽、搜尋與整理圖片、影片、音訊、設計檔、字型與 3D 檔。檔案留在原資料夾，程式只建立索引，**不會搬移、改名或刪除原始檔案**。

![素材庫主畫面：左側是資料夾、收藏集與標籤，中間是縮圖牆，右側是詳細資料](docs/images/main.webp)

- 縮圖牆、大圖檢視、影音播放
- 標籤、收藏集、評分、備註、作者、來源網址與授權資訊
- 中文、英文、檔名與路徑搜尋，一個字就能查
- 檔案改名或搬走後自動認回，標籤與評分不會遺失
- 把素材直接拖到其他程式

以 Rust（axum）、SQLite、Svelte 與 Tauri 2 寫成，安裝後是單一執行檔。為什麼這樣設計，見[架構決策紀錄](docs/adr/README.md)。

## 下載

到 [Releases](https://github.com/tenghongzou/asset-library/releases/latest) 下載 `asset-library-<版本>-windows-x64.zip`，解壓縮後執行 `asset-library-desktop.exe`，不需要安裝。

- 需要 Windows 10 或 11（64 位元）與 WebView2，Windows 11 已內建。
- 影片、音訊與部分圖片的預覽需要 [ffmpeg](https://ffmpeg.org)，可以用 `winget install Gyan.FFmpeg` 安裝。沒有它也能執行。
- 執行檔沒有程式碼簽章，第一次執行時 Windows 可能會跳出警告。可以用 `.sha256` 檔核對下載內容，或自行建置。

## 自行建置與安裝

需要 Rust 1.99、Node.js 24，以及在 `PATH` 裡的 ffmpeg（測試會用到）。這是開發時使用的版本，較舊的沒有測過。

```powershell
git clone https://github.com/tenghongzou/asset-library.git
cd asset-library
.\scripts\deploy.ps1             # 建置、測試、安裝、登入時自動啟動
.\scripts\deploy.ps1 -Rollback   # 退回前一版
.\scripts\deploy.ps1 -Uninstall  # 停止並取消自動啟動，保留資料
```

更新時若新版無法啟動，會自動退回前一版。`-Rollback` 會連同資料庫一起還原，**上次更新之後加的標籤、評分與備註會消失**。

## 使用

從開始功能表開啟「素材庫」，加入放素材的資料夾即可。也可以用瀏覽器開 <http://127.0.0.1:8097>，桌面版多了這些功能：

- 把素材（可多選）拖到其他程式，固定為複製，不會搬走原檔
- 把資料夾拖進視窗，加入為來源
- `Ctrl+Alt+A` 叫出或收起視窗
- 按 X 只會縮到系統匣並繼續監看資料夾，要從系統匣圖示的選單才會結束

![多選三張照片後的右鍵選單，上方列出目前的篩選條件](docs/images/organize.webp)

在素材、資料夾、收藏集或標籤上按右鍵可以看到更多操作。工具列的鍵盤圖示會列出所有快速鍵，常用的有：空白鍵放大檢視、`1`–`5` 評分、`Ctrl+F` 搜尋。整批評分後可以按「復原」。桌面版可用 `Ctrl` 加滾輪縮放介面。

### 支援格式

| 類型 | 有預覽 | 只登錄，沒有預覽 |
|---|---|---|
| 圖片 | jpg png webp gif bmp tiff avif heic jxl ico tga hdr exr qoi dds svg；相機 RAW（arw cr2 cr3 nef dng raf orf rw2 等，取內嵌預覽圖） | 超過 200 MB 的圖片 |
| 影片 | mp4 mov mkv webm avi m4v mts wmv flv mpg mxf 等 | |
| 音訊 | mp3 wav flac aac m4a ogg opus aiff wma | |
| 設計檔 | psd psb pdf ai eps | indd xd fig sketch afdesign clip kra xcf procreate aep prproj 等 |
| 字型 | ttf otf ttc | woff woff2 |
| 3D | | obj fbx gltf glb blend stl usd max c4d 等 |

完整清單在 `src/kinds.rs`，不在清單內的檔案不會登錄。部分圖片格式能不能預覽，取決於安裝的 ffmpeg。

### 設定

用環境變數或命令列參數，完整說明見 `--help`。

| 環境變數 | 預設 | 用途 |
|---|---|---|
| `ASSET_LIBRARY_DATA` | `%LOCALAPPDATA%\asset-library` | 資料目錄 |
| `ASSET_LIBRARY_PORT` | `8097` | 本機連接埠 |
| `ASSET_LIBRARY_CACHE_GB` | `5` | 縮圖與大圖預覽的快取上限 |
| `ASSET_LIBRARY_WORKERS` | `4` | 處理縮圖的執行緒數 |
| `ASSET_LIBRARY_FFMPEG` | 從 `PATH` 尋找 | ffmpeg 所在資料夾 |
| `ASSET_LIBRARY_HOTKEY` | `Ctrl+Alt+A` | 桌面版快速鍵，設成空字串停用 |

`deploy.ps1` 固定使用預設的資料目錄與連接埠；改了這兩項就不能用它更新。

### 資料位置

都在資料目錄底下：

| 位置 | 內容 |
|---|---|
| `library.db` | 索引、標籤、收藏集、評分、備註 |
| `backups\` | 每日備份，保留 7 份；`before-update` 是上次更新前的資料庫 |
| `cache\` | 縮圖與大圖預覽，可以整個刪掉，需要時會重新產生 |
| `logs\` | 日誌，保留 14 天 |

要還原每日備份，先從系統匣結束程式，刪除 `library.db`、`library.db-wal`、`library.db-shm`，再把備份檔複製成 `library.db`。

## 架構

```mermaid
flowchart TB
    files[("素材資料夾")]
    subgraph app["asset-library-desktop.exe"]
        scan["監看與掃描"]
        work["背景處理：指紋、縮圖"]
        db[("SQLite 與縮圖快取")]
        api["API（只綁 127.0.0.1）"]
        ui["視窗與介面（Tauri、Svelte）"]
    end
    other["其他程式"]
    files -->|只讀取| scan
    files -->|只讀取| work
    scan --> db
    work <--> db
    db <--> api
    api <-->|HTTP| ui
    ui -->|拖出，固定複製| other
```

| 位置 | 內容 |
|---|---|
| `src/` | 後端函式庫，以及不含視窗的 `asset-library` 執行檔 |
| `src/media/` | 各類格式的縮圖與中繼資料 |
| `desktop/` | 桌面版外殼（Tauri） |
| `web/` | 前端，建置後內嵌進執行檔 |
| `brand/` | App 圖示的原始檔（SVG） |
| `migrations/` | 資料表 |
| `tests/e2e.py` | 端到端測試 |
| `docs/adr/` | 架構決策紀錄 |

啟動時、每 6 小時，以及資料夾有變動時會掃描。隱藏資料夾、`node_modules`、Python 環境，以及含 `.nomedia` 或 `CACHEDIR.TAG` 的資料夾會略過。

## 安全

沒有登入功能，因此只接受本機連線，並擋下其他網站發出的請求。**加上登入之前，不要用反向代理或通道對外開放**，否則任何人都能讀到你的素材。詳見 [ADR-0008](docs/adr/0008-loopback-only-until-login.md)。

## 目前的限制

- 尚未支援 SFTP、S3 等遠端來源。已掛載的網路磁碟與 `\\主機\分享` 走同一套檔案存取，可以加入，但沒有實測過。
- 只在 Windows 上測試過。
- 拖出素材只用測試視窗驗證過，拖到檔案總管、Photoshop 與剪輯軟體尚未實測。
- RAW、PSD 與 AI 的預覽只用自製的測試檔驗證過，沒有用相機或 Adobe 軟體產生的檔案測試。
- 沒有重複檔清理。超過 32 MB 的檔案指紋是取樣計算的，不能單憑指紋刪除檔案。

## 授權

本專案採用 [GNU AGPL-3.0](LICENSE)（`AGPL-3.0-only`）。你可以自由使用、修改與散布；散布修改版，或透過網路提供修改版給他人使用時，必須以相同授權提供完整原始碼。

介面圖示使用 [Lucide](https://lucide.dev)（ISC 授權），授權文字在 `web/public/licenses.txt`，並隨程式提供。

## 開發

```powershell
cd web; npm ci; npm run build; cd ..         # 前端要先建置，才會內嵌進執行檔
cargo run                                    # 只有後端
cargo run -p asset-library-desktop           # 桌面版
cd web; npm run dev                          # 前端開發伺服器（/api 轉送到 8097）
cargo test                                   # 單元測試
cargo build --release; python tests\e2e.py   # 端到端測試（需要 ffmpeg，使用暫存資料）
```

要產生發行用的壓縮檔，執行 `.\scripts\package.ps1`（需要 Python），結果在 `dist\`。

執行前先從系統匣結束已安裝的版本，否則連接埠會衝突；或加上 `--port` 與 `--data-dir` 另開一份。

- **App 圖示**：改 `brand/*.svg` 後執行 `cargo run --example icons`，產物要一起提交。小圖示加在 `web/src/Icon.svelte`。
- **資料表變更**：新增 `migrations/000N_*.sql` 並加進 `src/db.rs` 的 `MIGRATIONS`，不要改既有檔案。
- **重大設計變更**：新增一份 ADR，並把被取代的那份標成 Superseded。
