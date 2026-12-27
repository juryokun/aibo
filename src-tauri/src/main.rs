mod api;

use aibo_core::Core;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;

#[tauri::command]
fn call(state: tauri::State<'_, Mutex<Core>>, name: String, args: Value) -> Result<Value, String> {
    if std::env::var_os("AIBO_TRACE").is_some() && name != "version" {
        eprintln!("call {name}");
    }
    let mut core = state
        .lock()
        .map_err(|_| "内部エラーが起きました。再起動してください".to_string())?;
    api::handle(&mut core, &name, &args, chrono::Local::now().naive_local())
}

fn database_path() -> PathBuf {
    if let Some(path) = std::env::var_os("AIBO_DB") {
        return path.into();
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join("Library/Application Support/aibo/aibo.db")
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
        .run(tauri::generate_context!())
        .expect("起動に失敗しました");
}
