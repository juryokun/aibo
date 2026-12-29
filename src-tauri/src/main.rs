mod api;

use aibo_core::{default_database_path, Core};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;

#[tauri::command]
fn call(state: tauri::State<'_, Mutex<Core>>, name: String, args: Value) -> Result<Value, String> {
    if std::env::var_os("AIBO_TRACE").is_some() && name != "version" {
        eprintln!("call {name}");
    }
    let mut core = state
        .lock()
        .map_err(|_| "内部エラーが起きました。再起動してください".to_string())?;
    let result = api::handle(&mut core, &name, &args, chrono::Local::now().naive_local())?;
    if name == "open_memo" {
        if let Some(url) = result.as_str() {
            open_url(url)?;
        }
    }
    Ok(result)
}

/// URL を登録しているアプリ（Suzuri）に渡す
fn open_url(url: &str) -> Result<(), String> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg(url)
        .status();
    if status.is_ok_and(|s| s.success()) {
        Ok(())
    } else {
        Err("Suzuri を開けません。/Applications に置いて一度起動してください".into())
    }
}

fn database_path() -> PathBuf {
    if let Some(path) = std::env::var_os("AIBO_DB") {
        return path.into();
    }
    default_database_path(std::env::var_os("HOME").unwrap_or_default())
}

fn main() {
    let path = database_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("保存先を作れません");
    }
    let core = Core::open(&path).expect("データベースを開けません");
    tauri::Builder::default()
        .manage(Mutex::new(core))
        .invoke_handler(tauri::generate_handler![call])
        .setup(|app| {
            // 開発版は本番と取り違えないようにウィンドウ名を変える
            if cfg!(debug_assertions) {
                if let Some(window) = app.get_webview_window("main") {
                    window.set_title("aibo（開発版）")?;
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("起動に失敗しました");
}
