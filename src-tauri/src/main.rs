mod api;

use aibo_core::{default_database_path, Core};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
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
    let status = Command::new("/usr/bin/open").arg(url).status();
    if status.is_ok_and(|s| s.success()) {
        Ok(())
    } else {
        Err("Suzuri を開けません。/Applications に置いて一度起動してください".into())
    }
}

const SUZURI: &str = "/Applications/Suzuri.app/Contents/MacOS/suzuri";

/// それぞれのタスクのメモが Suzuri にあるか（`ids` の順）。確認できなければエラー、Suzuri がなければ `None`
#[tauri::command]
async fn memo_exists(ids: Vec<i64>) -> Result<Option<Vec<bool>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // 失敗の理由はどれも同じことが多いので、最初の失敗で打ち切る
        let found = ids
            .iter()
            .map(|&id| {
                suzuri_exists(
                    Path::new(SUZURI),
                    &api::memo_key(id),
                    Duration::from_secs(10),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(found.into_iter().collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// `suzuri exists` を呼ぶ。「ない」と「確認できない」は区別する
fn suzuri_exists(program: &Path, key: &str, limit: Duration) -> Result<Option<bool>, String> {
    if !program.exists() {
        return Ok(None);
    }
    // 理由は画面の説明と、起動した端末に出す
    let failed = |reason: &str| {
        let message = format!("Suzuri のメモを確認できません: {reason}");
        eprintln!("{message}");
        message
    };
    let mut child = Command::new(program)
        .args(["exists", "--key", key])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(&e.to_string()))?;
    // exists に対応していない版はアプリとして起動して終わらないので、待つ時間を区切る
    let started = Instant::now();
    while child
        .try_wait()
        .map_err(|e| failed(&e.to_string()))?
        .is_none()
    {
        if started.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(failed("応答がありません"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child
        .wait_with_output()
        .map_err(|e| failed(&e.to_string()))?;
    match (output.status.code(), output.stdout.trim_ascii()) {
        (Some(0), b"true") => Ok(Some(true)),
        (Some(1), b"false") => Ok(Some(false)),
        _ => Err(failed(String::from_utf8_lossy(&output.stderr).trim())),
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
        .invoke_handler(tauri::generate_handler![call, memo_exists])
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

#[cfg(test)]
mod tests {
    use super::*;

    /// `suzuri` の代わりに、決まった応答をするスクリプトを呼ぶ
    fn check(name: &str, script: &str) -> Result<Option<bool>, String> {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("aibo-suzuri-{}-{name}", std::process::id()));
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let result = suzuri_exists(&path, "aibo:1", Duration::from_secs(2));
        std::fs::remove_file(path).unwrap();
        result
    }

    #[test]
    fn suzuri_exists_reads_exit_code() {
        assert_eq!(check("yes", "echo true"), Ok(Some(true)));
        assert_eq!(check("no", "echo false; exit 1"), Ok(Some(false)));
        assert_eq!(
            check("error", "echo 読めません >&2; exit 2"),
            Err("Suzuri のメモを確認できません: 読めません".to_string())
        );
        assert!(check("silent", "exit 0").is_err());
        assert!(check("hang", "exec sleep 30").is_err());
    }

    #[test]
    fn suzuri_exists_without_suzuri() {
        let path = Path::new("/nonexistent/suzuri");
        assert_eq!(
            suzuri_exists(path, "aibo:1", Duration::from_secs(1)),
            Ok(None)
        );
    }
}
