fn main() {
    // 列出網頁可以呼叫的指令；實際授權在 main.rs 依連接埠設定
    let app = tauri_build::AppManifest::new().commands(&["drag_out", "pick_folder"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(app)).expect("tauri-build 失敗");
}
