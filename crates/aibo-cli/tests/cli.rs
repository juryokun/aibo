//! docs/features/09-cli.md の受け入れテスト

use aibo_core::{Core, ProjectInput, Task, TimerTarget};
use chrono::{NaiveDate, NaiveDateTime};
use std::path::PathBuf;
use std::process::Command;

struct Env {
    db: PathBuf,
}

impl Env {
    /// F0 にバッファを加えた状態
    fn new(name: &str) -> Self {
        let db = std::env::temp_dir().join(format!("aibo-cli-{name}-{}.db", std::process::id()));
        let env = Env { db };
        env.remove();
        let mut core = env.core();
        for name in ["A", "B"] {
            let input = ProjectInput {
                name: name.into(),
                code: format!("PJ-{name}"),
                color: "#000000".into(),
            };
            core.save_project(None, &input).unwrap();
        }
        env
    }

    fn core(&self) -> Core {
        Core::open(&self.db).unwrap()
    }

    /// (終了コード, 標準出力, 標準エラー)
    fn run(&self, now: &str, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_aibo"))
            .args(args)
            .env("AIBO_DB", &self.db)
            .env("AIBO_NOW", now)
            .output()
            .unwrap();
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
        (
            out.status.code().unwrap(),
            text(out.stdout),
            text(out.stderr),
        )
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.run("2026-12-23T09:00", args);
        assert_eq!(code, 0, "{err}");
        out
    }

    fn only_task(&self) -> Task {
        let mut tasks = self.core().tasks().unwrap();
        assert_eq!(tasks.len(), 1);
        tasks.remove(0)
    }

    fn project_name(&self, id: i64) -> String {
        self.core().project(id).unwrap().name
    }

    fn remove(&self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.db.display()));
        }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        self.remove();
    }
}

fn at(hour: u32, minute: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 23)
        .unwrap()
        .and_hms_opt(hour, minute, 0)
        .unwrap()
}

#[test]
fn cli_01_add_defaults_to_buffer() {
    let env = Env::new("01");
    assert_eq!(env.ok(&["add", "調査"]), "追加: 調査（バッファ）\n");
    let task = env.only_task();
    assert_eq!((task.est_min, task.remain_min()), (30, 30));
    assert_eq!(env.project_name(task.project_id), "バッファ");
    assert!(env.core().timer().unwrap().is_none());
}

#[test]
fn cli_02_add_and_start_records_previous() {
    let env = Env::new("02");
    env.ok(&["add", "前の作業", "-p", "A"]);
    let previous = env.only_task().id;
    env.core()
        .start_timer(TimerTarget::Task(previous), at(8, 0))
        .unwrap();

    let out = env.ok(&["add", "障害", "--start"]);
    assert_eq!(out, "停止: 前の作業\n追加: 障害（バッファ）\n開始: 障害\n");
    let core = env.core();
    assert_eq!(core.entries_of_task(previous).unwrap()[0].minutes, 60);
    let running = core.timer().unwrap().unwrap().task_id.unwrap();
    assert_eq!(core.task(running).unwrap().title, "障害");

    let (_, out, _) = env.run("2026-12-23T09:25", &["status"]);
    assert_eq!(out, "計測中: 障害 25m\n");
    let (_, out, _) = env.run("2026-12-23T09:30", &["stop"]);
    assert_eq!(out, "停止: 障害 30m\n");
}

#[test]
fn cli_03_unknown_project_adds_nothing() {
    let env = Env::new("03");
    let (code, out, err) = env.run("2026-12-23T09:00", &["add", "x", "-p", "なし", "--start"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("候補: バッファ、A、B"), "{err}");
    assert!(env.core().tasks().unwrap().is_empty());
    assert!(env.core().timer().unwrap().is_none());
}

#[test]
fn cli_04_options() {
    let env = Env::new("04");
    env.ok(&["add", "x", "-p", "B", "--est", "1h", "--due", "1/5"]);
    let task = env.only_task();
    assert_eq!(env.project_name(task.project_id), "B");
    assert_eq!(
        (task.est_min, task.due),
        (60, NaiveDate::from_ymd_opt(2027, 1, 5))
    );
}

#[test]
fn cli_05_stop_without_timer() {
    let env = Env::new("05");
    assert_eq!(env.ok(&["stop"]), "計測していません\n");
    assert_eq!(env.ok(&["status"]), "計測していません\n");
}

#[test]
fn cli_06_project_by_code_and_prefix_and_bad_input() {
    let env = Env::new("06");
    env.ok(&["add", "コード指定", "-p", "PJ-A"]);
    env.ok(&["add", "-p", "バッ", "--", "-始まる名前"]);
    env.ok(&["add", "空の指定は省略扱い", "-p", ""]);
    assert_eq!(env.core().tasks().unwrap().len(), 3);
    for args in [
        &["add"][..],
        &["add", "x", "--est", "0"],
        &["add", "x", "--due", "13/1"],
        &["nope"],
    ] {
        let (code, _, err) = env.run("2026-12-23T09:00", args);
        assert_eq!(code, 2, "{args:?} {err}");
    }
    assert_eq!(env.core().tasks().unwrap().len(), 3);
}
