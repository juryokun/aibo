//! タスク（01-tasks）

use crate::{invalid, Core, Error, Result, TimerTarget};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{params, Row};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum StartType {
    /// 着手可能日
    #[default]
    After,
    /// 実施日
    On,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: i64,
    pub project_id: i64,
    pub title: String,
    /// 予定工数。0 は未入力
    pub est_min: i64,
    /// 記録した工数の合計
    pub spent_min: i64,
    /// 3高 2中 1低
    pub importance: i64,
    pub due: Option<NaiveDate>,
    pub start_date: Option<NaiveDate>,
    pub start_type: StartType,
    pub pinned: bool,
    pub done_date: Option<NaiveDate>,
    pub held: bool,
    pub hold_reason: String,
    pub resume_date: Option<NaiveDate>,
    pub memo: String,
    pub ticket: String,
}

impl Task {
    pub fn is_done(&self) -> bool {
        self.done_date.is_some()
    }

    /// 予定工数から記録した分を引いた、これから割り当てる工数
    pub fn remain_min(&self) -> i64 {
        (self.est_min - self.spent_min).max(0)
    }

    /// 再開予定日が今日以前なら保留中ではない
    pub fn is_held(&self, today: NaiveDate) -> bool {
        self.held && !self.resume_date.is_some_and(|d| d <= today)
    }
}

#[derive(Debug, Clone)]
pub struct NewTask {
    pub project_id: i64,
    pub title: String,
    /// None は未入力
    pub est_min: Option<i64>,
    pub importance: i64,
    pub due: Option<NaiveDate>,
}

/// None の項目は変えない。日付の `Some(None)` は消去。
#[derive(Debug, Clone, Default)]
pub struct TaskPatch {
    pub project_id: Option<i64>,
    pub title: Option<String>,
    pub est_min: Option<i64>,
    pub importance: Option<i64>,
    pub due: Option<Option<NaiveDate>>,
    pub start_date: Option<Option<NaiveDate>>,
    pub start_type: Option<StartType>,
    pub pinned: Option<bool>,
    pub done_date: Option<NaiveDate>,
    pub hold_reason: Option<String>,
    pub resume_date: Option<Option<NaiveDate>>,
    pub memo: Option<String>,
    pub ticket: Option<String>,
}

const COLUMNS: &str =
    "id, project_id, title, est_min, \
     (SELECT COALESCE(SUM(minutes), 0) FROM entries WHERE task_id = tasks.id), importance, due, start_date, start_type, \
                       pinned, done_date, held, hold_reason, resume_date, memo, ticket";

fn from_row(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        est_min: r.get(3)?,
        spent_min: r.get(4)?,
        importance: r.get(5)?,
        due: r.get(6)?,
        start_date: r.get(7)?,
        start_type: if r.get::<_, String>(8)? == "on" {
            StartType::On
        } else {
            StartType::After
        },
        pinned: r.get(9)?,
        done_date: r.get(10)?,
        held: r.get(11)?,
        hold_reason: r.get(12)?,
        resume_date: r.get(13)?,
        memo: r.get(14)?,
        ticket: r.get(15)?,
    })
}

impl Core {
    /// 登録順
    pub fn tasks(&self) -> Result<Vec<Task>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {COLUMNS} FROM tasks ORDER BY id"))?;
        let rows = stmt.query_map([], from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn task(&self, id: i64) -> Result<Task> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {COLUMNS} FROM tasks WHERE id = ?1"))?;
        let mut rows = stmt.query_map([id], from_row)?;
        Ok(rows.next().ok_or(Error::NotFound)??)
    }

    pub fn add_task(&mut self, new: &NewTask) -> Result<i64> {
        let title = new.title.trim();
        if title.is_empty() {
            return invalid("タスク名を入力してください");
        }
        if new.est_min.is_some_and(|m| m <= 0) {
            return invalid("工数は0より大きくしてください");
        }
        self.conn.execute(
            "INSERT INTO tasks(project_id, title, est_min, importance, due) VALUES (?1,?2,?3,?4,?5)",
            params![new.project_id, title, new.est_min.unwrap_or(0), new.importance.clamp(1, 3), new.due],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 追加して計測を始める。どちらかが失敗したら何も残さない。
    pub fn add_task_and_start(&mut self, new: &NewTask, now: NaiveDateTime) -> Result<i64> {
        self.atomic(|core| {
            let id = core.add_task(new)?;
            core.start_timer(TimerTarget::Task(id), now)?;
            Ok(id)
        })
    }

    /// プロジェクトを変えると、実績と計測中タイマーも移す。空のタスク名は無視する。
    pub fn update_task(&mut self, id: i64, patch: &TaskPatch) -> Result<()> {
        let mut t = self.task(id)?;
        let p = patch.clone();
        let moved = p.project_id.filter(|&new| new != t.project_id);
        if p.est_min.is_some_and(|m| m < 0) {
            return invalid("工数は0以上にしてください");
        }
        if let Some(title) = p.title.filter(|s| !s.trim().is_empty()) {
            t.title = title.trim().to_string();
        }
        t.project_id = p.project_id.unwrap_or(t.project_id);
        t.est_min = p.est_min.unwrap_or(t.est_min);
        t.importance = p.importance.map_or(t.importance, |i| i.clamp(1, 3));
        t.due = p.due.unwrap_or(t.due);
        t.start_date = p.start_date.unwrap_or(t.start_date);
        t.start_type = p.start_type.unwrap_or(t.start_type);
        t.pinned = p.pinned.unwrap_or(t.pinned);
        if t.done_date.is_some() {
            t.done_date = p.done_date.or(t.done_date);
        }
        t.hold_reason = p.hold_reason.unwrap_or(t.hold_reason);
        t.resume_date = p.resume_date.unwrap_or(t.resume_date);
        t.memo = p.memo.unwrap_or(t.memo);
        t.ticket = p.ticket.unwrap_or(t.ticket);
        self.atomic(|core| {
            core.conn.execute(
                "UPDATE tasks SET project_id=?2, title=?3, est_min=?4, importance=?5, due=?6,
                 start_date=?7, start_type=?8, pinned=?9, done_date=?10, hold_reason=?11, resume_date=?12,
                 memo=?13, ticket=?14 WHERE id=?1",
                params![
                    id,
                    t.project_id,
                    t.title,
                    t.est_min,
                    t.importance,
                    t.due,
                    t.start_date,
                    if t.start_type == StartType::On { "on" } else { "after" },
                    t.pinned,
                    t.done_date,
                    t.hold_reason,
                    t.resume_date,
                    t.memo,
                    t.ticket
                ],
            )?;
            if let Some(project) = moved {
                core.conn.execute("UPDATE entries SET project_id=?1 WHERE task_id=?2", params![project, id])?;
                core.conn.execute("UPDATE timer SET project_id=?1 WHERE task_id=?2", params![project, id])?;
            }
            Ok(())
        })
    }

    fn stop_timer_of(&mut self, task_id: i64, now: NaiveDateTime) -> Result<()> {
        if self.timer()?.is_some_and(|t| t.task_id == Some(task_id)) {
            self.stop_timer(now)?;
        }
        Ok(())
    }

    pub fn complete_task(&mut self, id: i64, now: NaiveDateTime) -> Result<()> {
        self.task(id)?;
        self.atomic(|core| {
            core.stop_timer_of(id, now)?;
            core.conn.execute(
                "UPDATE tasks SET done_date=?1 WHERE id=?2",
                params![now.date(), id],
            )?;
            Ok(())
        })
    }

    pub fn reopen_task(&mut self, id: i64) -> Result<()> {
        self.conn
            .execute("UPDATE tasks SET done_date=NULL WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn hold_task(&mut self, id: i64, now: NaiveDateTime) -> Result<()> {
        self.task(id)?;
        self.atomic(|core| {
            core.stop_timer_of(id, now)?;
            core.conn.execute(
                "UPDATE tasks SET held=1, hold_reason='', resume_date=NULL WHERE id=?1",
                [id],
            )?;
            Ok(())
        })
    }

    pub fn release_task(&mut self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE tasks SET held=0, resume_date=NULL WHERE id=?1",
            [id],
        )?;
        Ok(())
    }

    /// 実績はタスク名をメモにして残す
    pub fn delete_task(&mut self, id: i64, now: NaiveDateTime) -> Result<()> {
        let title = self.task(id)?.title;
        self.atomic(|core| {
            core.stop_timer_of(id, now)?;
            core.conn.execute(
                "UPDATE entries SET task_id=NULL,
                 memo = CASE WHEN memo='' THEN ?1 ELSE ?1 || '：' || memo END WHERE task_id=?2",
                params![title, id],
            )?;
            core.conn.execute("DELETE FROM tasks WHERE id=?1", [id])?;
            Ok(())
        })
    }
}
