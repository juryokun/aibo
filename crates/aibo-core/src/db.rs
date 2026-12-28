use crate::Result;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Core {
    pub(crate) conn: Connection,
}

/// 既定の保存先。開発用のビルド（`cargo run`、`cargo build`）は本番と別のフォルダを使う
pub fn default_database_path(home: impl AsRef<Path>) -> PathBuf {
    let folder = if cfg!(debug_assertions) {
        "aibo-dev"
    } else {
        "aibo"
    };
    home.as_ref()
        .join("Library/Application Support")
        .join(folder)
        .join("aibo.db")
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS projects(id INTEGER PRIMARY KEY, name TEXT NOT NULL, code TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL, position INTEGER NOT NULL, active INTEGER NOT NULL DEFAULT 1,
  archived_date TEXT);
CREATE TABLE IF NOT EXISTS tasks(id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER NOT NULL REFERENCES projects,
  title TEXT NOT NULL, est_min INTEGER NOT NULL,
  importance INTEGER NOT NULL DEFAULT 2,
  due TEXT, start_date TEXT, start_type TEXT NOT NULL DEFAULT 'after',
  pinned INTEGER NOT NULL DEFAULT 0, done_date TEXT,
  held INTEGER NOT NULL DEFAULT 0, hold_reason TEXT NOT NULL DEFAULT '', resume_date TEXT,
  memo TEXT NOT NULL DEFAULT '', ticket TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS entries(id INTEGER PRIMARY KEY AUTOINCREMENT, date TEXT NOT NULL,
  project_id INTEGER NOT NULL REFERENCES projects, task_id INTEGER REFERENCES tasks, recur_id INTEGER,
  minutes INTEGER NOT NULL, start_time TEXT, end_time TEXT,
  memo TEXT NOT NULL DEFAULT '', is_adjust INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS entries_date ON entries(date);
CREATE INDEX IF NOT EXISTS entries_task ON entries(task_id);
CREATE TABLE IF NOT EXISTS recurrences(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
  project_id INTEGER NOT NULL REFERENCES projects, minutes INTEGER NOT NULL, cycle TEXT NOT NULL,
  arg INTEGER NOT NULL DEFAULT 1);
CREATE TABLE IF NOT EXISTS day_exceptions(date TEXT PRIMARY KEY, type TEXT NOT NULL, work_min INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS rules(key TEXT PRIMARY KEY, position INTEGER NOT NULL, enabled INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS timer(id INTEGER PRIMARY KEY CHECK(id=1), project_id INTEGER NOT NULL, task_id INTEGER,
  recur_id INTEGER, memo TEXT NOT NULL DEFAULT '', started_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS draft(id INTEGER PRIMARY KEY CHECK(id=1), json TEXT NOT NULL);
";

/// 以前の版で作ったデータベースを今の形にする
fn migrate(conn: &Connection) -> Result<()> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let has = |table: &str, column: &str| -> Result<bool> {
        Ok(tx.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info(?1) WHERE name = ?2",
            [table, column],
            |r| r.get(0),
        )?)
    };
    // 残り工数は予定と実績から計算する
    if has("tasks", "remain_min")? {
        tx.execute_batch("ALTER TABLE tasks DROP COLUMN remain_min")?;
    }
    // URL の欄はチケット番号に変えた。入っていた値は残す
    if has("tasks", "url")? {
        tx.execute_batch("ALTER TABLE tasks RENAME COLUMN url TO ticket")?;
    }
    if !has("projects", "archived_date")? {
        tx.execute_batch("ALTER TABLE projects ADD COLUMN archived_date TEXT")?;
    }
    // アーカイブした日が分からないもの（以前の版でアーカイブした分）は、今日アーカイブしたことにする
    tx.execute_batch(
        "UPDATE projects SET archived_date = date('now', 'localtime')
         WHERE active = 0 AND archived_date IS NULL",
    )?;
    tx.commit()?;
    Ok(())
}

impl Core {
    /// ファイルを開く。新規なら初期データ（バッファ）も入れる。
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        let mut core = Self::init(conn)?;
        core.seed_initial()?;
        Ok(core)
    }

    /// ルールと設定だけを持つ空のデータベース（テスト用）
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        let rules = [
            ("pin", 1),
            ("urgent", 1),
            ("imp", 1),
            ("due", 1),
            ("proj", 1),
            ("wip", 0),
            ("small", 0),
        ];
        for (position, (key, enabled)) in rules.iter().enumerate() {
            conn.execute(
                "INSERT OR IGNORE INTO rules(key, position, enabled) VALUES (?1, ?2, ?3)",
                params![key, position as i64, enabled],
            )?;
        }
        for (key, value) in [("work_min", "450"), ("urgent_days", "3")] {
            conn.execute(
                "INSERT OR IGNORE INTO settings(key, value) VALUES (?1, ?2)",
                params![key, value],
            )?;
        }
        Ok(Self { conn })
    }

    /// プロジェクトがひとつもなければ、バッファと定例「割込み対応」を作る。
    pub fn seed_initial(&mut self) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0))?;
        if count == 0 {
            tx.execute(
                "INSERT INTO projects(name, code, color, position) VALUES ('バッファ', '', '#d79921', 1)",
                [],
            )?;
            let id = tx.last_insert_rowid();
            tx.execute(
                "INSERT OR REPLACE INTO settings(key, value) VALUES ('buffer_project_id', ?1)",
                [id.to_string()],
            )?;
            tx.execute(
                "INSERT INTO recurrences(name, project_id, minutes, cycle, arg) VALUES ('割込み対応', ?1, 30, 'daily', 1)",
                [id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// 他の接続（aibo コマンド）が書き込むと値が変わる
    pub fn data_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    /// 複数の書き込みをまとめて、失敗したら戻す
    pub(crate) fn atomic<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.conn.execute_batch("SAVEPOINT op")?;
        match f(self) {
            Ok(value) => {
                self.conn.execute_batch("RELEASE op")?;
                Ok(value)
            }
            Err(error) => {
                self.conn.execute_batch("ROLLBACK TO op; RELEASE op")?;
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_column_becomes_ticket_keeping_values() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tasks(id INTEGER PRIMARY KEY, url TEXT NOT NULL DEFAULT '');
             INSERT INTO tasks(id, url) VALUES (1, 'ABC-123');
             CREATE TABLE projects(id INTEGER PRIMARY KEY, active INTEGER NOT NULL);",
        )
        .unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let ticket: String = conn
            .query_row("SELECT ticket FROM tasks WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ticket, "ABC-123");
    }

    #[test]
    fn archived_projects_without_date_are_dated_today() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tasks(id INTEGER PRIMARY KEY);
             CREATE TABLE projects(id INTEGER PRIMARY KEY, active INTEGER NOT NULL);
             INSERT INTO projects(id, active) VALUES (1, 0), (2, 1);",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let dated = |id: i64| -> bool {
            conn.query_row(
                "SELECT archived_date IS date('now', 'localtime') FROM projects WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert!(dated(1));
        assert!(!dated(2));
        // 一度入れた日付は、開き直しても変えない
        conn.execute_batch("UPDATE projects SET archived_date = '2026-01-01' WHERE id = 1")
            .unwrap();
        migrate(&conn).unwrap();
        let kept: String = conn
            .query_row("SELECT archived_date FROM projects WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(kept, "2026-01-01");
    }
}
