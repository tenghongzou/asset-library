//! 素材庫桌面版：把後端放進同一個程式執行，用 WebView 顯示同一套介面，
//! 再加上瀏覽器做不到的事（拖出檔案、系統匣、全域快速鍵、原生選資料夾）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use anyhow::{Context, Result};
use asset_library::{api, config, server};
use clap::Parser;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

/// 視窗關閉後保留一段時間，馬上再開不用重新載入；之後釋放網頁引擎占用的記憶體。
const KEEP_HIDDEN: Duration = Duration::from_secs(10 * 60);
const MAX_DRAG: usize = 1000;

#[derive(Parser)]
#[command(version, about = "素材庫桌面版")]
struct Cli {
    #[command(flatten)]
    options: config::Options,
    /// 啟動後只留在系統匣，不開視窗
    #[arg(long)]
    hidden: bool,
    /// 叫出或收起視窗的全域快速鍵；空字串代表停用
    #[arg(long, env = "ASSET_LIBRARY_HOTKEY", default_value = "Ctrl+Alt+A")]
    hotkey: String,
}

struct Desktop {
    server: Arc<server::App>,
    /// 每次顯示或隱藏視窗就加一，讓先前排定的釋放動作失效
    generation: AtomicU64,
}

fn state_flags() -> StateFlags {
    StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        tracing::error!(error = format!("{e:#}"), "桌面程式無法啟動");
        alert(&format!("素材庫無法啟動：\n\n{e:#}"));
        std::process::exit(1);
    }
}

fn alert(text: &str) {
    rfd::MessageDialog::new().set_title("素材庫").set_description(text).set_level(rfd::MessageLevel::Error).show();
}

fn run(cli: Cli) -> Result<()> {
    let own_data = cli.options.data_dir.is_some();
    let cfg = config::Config::from_options(cli.options)?;
    let _log = server::init_log(&cfg.data_dir);

    let mut builder = tauri::Builder::default();
    // 指定其他資料目錄時（測試用）允許同時開啟
    if !own_data {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)));
    }
    let app = builder
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(state_flags()).build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![drag_out, pick_folder])
        .setup(move |app| {
            let port = cfg.port;
            let server = start_server(cfg)?;
            app.manage(Desktop { server, generation: AtomicU64::new(0) });
            // 只有本機這個服務的網頁能呼叫桌面功能，而且只開放用得到的幾項
            app.add_capability(
                serde_json::json!({
                    "identifier": "library",
                    "windows": ["main"],
                    "local": false,
                    "remote": { "urls": [format!("http://127.0.0.1:{port}/*")] },
                    "permissions": ["allow-drag-out", "allow-pick-folder", "core:event:allow-listen", "core:event:allow-unlisten"]
                })
                .to_string(),
            )?;
            tray(app.handle(), port)?;
            hotkey(app.handle(), &cli.hotkey);
            if !cli.hidden {
                show(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())?;

    app.run(|_, event| {
        // 視窗都關掉後仍留在系統匣；從選單結束時 code 會有值
        if let RunEvent::ExitRequested { api, code: None, .. } = event {
            api.prevent_exit();
        }
    });
    Ok(())
}

fn start_server(cfg: config::Config) -> Result<Arc<server::App>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("server".into()).spawn(move || {
        let ready = tx.clone();
        if let Err(e) = server::run(cfg, move |app| {
            let _ = ready.send(Ok(app));
        }) {
            let _ = tx.send(Err(e));
        }
    })?;
    rx.recv().context("後端服務沒有啟動")?
}

/// 系統匣圖示依螢幕縮放比例選用，各尺寸有自己的畫法，不靠系統縮小。
fn tray_icon(app: &AppHandle) -> Result<Image<'static>> {
    let scale = app.primary_monitor()?.map_or(1.0, |m| m.scale_factor());
    Ok(Image::from_bytes(match (16.0 * scale) as u32 {
        0..=16 => include_bytes!("../icons/tray-16.png"),
        17..=20 => include_bytes!("../icons/tray-20.png"),
        21..=24 => include_bytes!("../icons/tray-24.png"),
        _ => include_bytes!("../icons/tray-32.png"),
    })?)
}

fn tray(app: &AppHandle, port: u16) -> Result<()> {
    let open = MenuItem::with_id(app, "open", "開啟素材庫", true, None::<&str>)?;
    let browser = MenuItem::with_id(app, "browser", "用瀏覽器開啟", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "結束", true, None::<&str>)?;
    TrayIconBuilder::with_id("main")
        .icon(tray_icon(app)?)
        .tooltip("素材庫")
        .menu(&Menu::with_items(app, &[&open, &browser, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, e| match e.id().as_ref() {
            "open" => show(app),
            "browser" => {
                let _ = opener::open(format!("http://127.0.0.1:{port}"));
            }
            "quit" => {
                let _ = app.save_window_state(state_flags());
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn hotkey(app: &AppHandle, keys: &str) {
    if keys.trim().is_empty() {
        return;
    }
    let done = app.global_shortcut().on_shortcut(keys, |app, _, e| {
        if e.state != ShortcutState::Pressed {
            return;
        }
        match app.get_webview_window("main") {
            Some(w) if w.is_focused().unwrap_or(false) => hide(&w),
            _ => show(app),
        }
    });
    if let Err(e) = done {
        tracing::warn!(keys, error = %e, "無法註冊快速鍵，可能已被其他程式使用");
    }
}

fn show(app: &AppHandle) {
    let app = app.clone();
    // Windows 上不能在事件處理函式裡直接建立視窗（會卡死），所以另開執行緒
    std::thread::spawn(move || {
        app.state::<Desktop>().generation.fetch_add(1, Ordering::SeqCst);
        let out = match app.get_webview_window("main") {
            Some(w) => w.unminimize().and_then(|_| w.show()).and_then(|_| w.set_focus()).map_err(Into::into),
            None => open_window(&app),
        };
        if let Err(e) = out {
            tracing::error!(error = format!("{e:#}"), "無法開啟視窗");
        }
    });
}

fn hide(w: &WebviewWindow) {
    let app = w.app_handle().clone();
    let _ = w.eval("document.querySelectorAll('video,audio').forEach((m) => m.pause())");
    let _ = app.save_window_state(state_flags());
    let _ = w.hide();
    let mine = app.state::<Desktop>().generation.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(KEEP_HIDDEN);
        if app.state::<Desktop>().generation.load(Ordering::SeqCst) == mine {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.destroy();
            }
        }
    });
}

fn open_window(app: &AppHandle) -> Result<()> {
    let port = app.state::<Desktop>().server.cfg.port;
    let w = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(format!("http://127.0.0.1:{port}/").parse()?))
        .title("素材庫")
        .inner_size(1360.0, 860.0)
        .min_inner_size(820.0, 520.0)
        .background_color(tauri::window::Color(29, 31, 33, 255))
        .zoom_hotkeys_enabled(true) // Ctrl 加減號或滾輪縮放介面
        .visible(false) // 載入完成才顯示，避免閃白
        .on_page_load(|w, p| {
            if p.event() == PageLoadEvent::Finished {
                let _ = w.show().and_then(|_| w.set_focus());
            }
        })
        .on_navigation(move |u| u.host_str() == Some("127.0.0.1") && u.port() == Some(port))
        .on_new_window(|url, _| {
            // 素材的來源網址用預設瀏覽器開
            if matches!(url.scheme(), "http" | "https") {
                let _ = opener::open(url.as_str());
            }
            NewWindowResponse::Deny
        })
        .build()?;
    let me = w.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            hide(&me);
        }
    });
    Ok(())
}

/// 把素材原檔拖到其他程式。網頁只能給 id，不能指定任意路徑。
/// 拖曳固定為「複製」，目標程式不能把原檔搬走。放開滑鼠後才會返回。
#[tauri::command]
async fn drag_out(window: WebviewWindow, state: State<'_, Desktop>, ids: Vec<i64>) -> Result<(), String> {
    if ids.len() > MAX_DRAG {
        return Err(format!("一次最多拖出 {MAX_DRAG} 個檔案"));
    }
    let server = state.server.clone();
    let (paths, icon) = tauri::async_runtime::spawn_blocking(move || collect(&server, &ids))
        .await
        .map_err(|e| e.to_string())?;
    if paths.is_empty() {
        return Err("找不到這些素材的檔案".into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let w = window.clone();
    window
        .run_on_main_thread(move || {
            let count = paths.len();
            let done = move |result, _| tracing::info!(count, ?result, "拖出檔案");
            let out = drag::start_drag(&w, drag::DragItem::Files(paths), drag::Image::Raw(icon), done, drag::Options::default());
            let _ = tx.send(out.map_err(|e| format!("無法拖出檔案：{e}")));
        })
        .map_err(|e| e.to_string())?;
    rx.await.map_err(|e| e.to_string())?
}

fn collect(server: &server::App, ids: &[i64]) -> (Vec<PathBuf>, Vec<u8>) {
    let found: Vec<_> = ids.iter().filter_map(|id| api::original(server, *id).ok()).filter(|(p, _)| p.is_file()).collect();
    let icon = found.iter().find_map(|(_, t)| drag_icon(t.as_ref()?).ok());
    let icon = icon.unwrap_or_else(|| include_bytes!("../icons/icon.png").to_vec());
    (found.into_iter().map(|(p, _)| p).collect(), icon)
}

fn drag_icon(thumb: &PathBuf) -> Result<Vec<u8>> {
    let img = image::load_from_memory(&std::fs::read(thumb)?)?.thumbnail(112, 112);
    let mut out = std::io::Cursor::new(Vec::new());
    img.to_rgba8().write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

#[tauri::command]
async fn pick_folder(window: WebviewWindow) -> Option<String> {
    let picked = rfd::AsyncFileDialog::new().set_title("選擇放素材的資料夾").set_parent(&window).pick_folder().await?;
    Some(picked.path().to_string_lossy().into_owned())
}
