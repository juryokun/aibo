//! 一括編集の下書き（07-bulk-edit）。適用するまで、タスクと計算には影響しない。

use crate::{invalid, Core, Error, NewTask, Result, Schedule, StartType, Task, TaskPatch};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// 「項目がない（変更なし）」と「null（消去）」を区別する
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// 既存タスクへの変更。None は変更なし、日付の `Some(None)` は消去。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Change {
    pub title: Option<String>,
    pub project_id: Option<i64>,
    pub importance: Option<i64>,
    #[serde(deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub due: Option<Option<NaiveDate>>,
    #[serde(deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub start_date: Option<Option<NaiveDate>>,
    pub start_type: Option<StartType>,
    pub est_min: Option<i64>,
    pub remain_min: Option<i64>,
    pub pinned: Option<bool>,
    pub held: Option<bool>,
    pub done: Option<bool>,
    pub done_date: Option<NaiveDate>,
}

impl Change {
    /// 下書きを反映したタスク
    pub fn applied_to(&self, task: &Task, today: NaiveDate) -> Task {
        let mut t = task.clone();
        if let Some(v) = &self.title {
            t.title = v.clone();
        }
        t.project_id = self.project_id.unwrap_or(t.project_id);
        t.importance = self.importance.unwrap_or(t.importance);
        t.due = self.due.unwrap_or(t.due);
        t.start_date = self.start_date.unwrap_or(t.start_date);
        t.start_type = self.start_type.unwrap_or(t.start_type);
        t.est_min = self.est_min.unwrap_or(t.est_min);
        t.remain_min = self.remain_min.unwrap_or(t.remain_min);
        t.pinned = self.pinned.unwrap_or(t.pinned);
        if let Some(held) = self.held {
            t.held = held;
            t.hold_reason.clear();
            t.resume_date = None;
        }
        match self.done {
            Some(true) => t.done_date = Some(self.done_date.unwrap_or(today)),
            Some(false) => t.done_date = None,
            None => t.done_date = t.done_date.map(|d| self.done_date.unwrap_or(d)),
        }
        t
    }
}

/// 追加する行。id は負の数。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Added {
    pub id: i64,
    pub title: String,
    pub project_id: i64,
    pub importance: i64,
    pub due: Option<NaiveDate>,
    pub start_date: Option<NaiveDate>,
    pub start_type: StartType,
    pub est_min: i64,
    pub remain_min: i64,
    pub pinned: bool,
    pub held: bool,
}

impl Added {
    pub fn to_task(&self) -> Task {
        Task {
            id: self.id,
            project_id: self.project_id,
            title: self.title.clone(),
            est_min: self.est_min,
            remain_min: self.remain_min,
            importance: self.importance,
            due: self.due,
            start_date: self.start_date,
            start_type: self.start_type,
            pinned: self.pinned,
            done_date: None,
            held: self.held,
            hold_reason: String::new(),
            resume_date: None,
            memo: String::new(),
            url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub changes: BTreeMap<i64, Change>,
    pub added: Vec<Added>,
    pub deleted: BTreeSet<i64>,
}

impl Draft {
    /// 「n件の変更」の n
    pub fn count(&self) -> usize {
        let touched: BTreeSet<&i64> = self.changes.keys().chain(&self.deleted).collect();
        touched.len() + self.added.len()
    }
}

#[derive(Debug, Clone)]
pub enum DraftEdit {
    Title(String),
    Project(i64),
    Importance(i64),
    Due(Option<NaiveDate>),
    StartDate(Option<NaiveDate>),
    StartType(StartType),
    Est(i64),
    Remain(i64),
    Pinned(bool),
    Held(bool),
    Done(bool),
    DoneDate(NaiveDate),
    Delete,
    /// この行の変更と削除予定を取り消す
    Revert,
}

pub struct Preview {
    /// 下書きを反映した見込み
    pub schedule: Schedule,
    /// 期限に間に合わないタスク（適用後）
    pub late: HashSet<i64>,
    /// 期限に間に合わない件数（今の状態）
    pub late_now: usize,
}

fn late_ids(tasks: &[Task], schedule: &Schedule) -> HashSet<i64> {
    tasks
        .iter()
        .filter(|t| !t.is_done() && t.remain_min > 0)
        .filter(|t| {
            let (Some(due), Some(plan)) = (t.due, schedule.plans.get(&t.id)) else {
                return false;
            };
            !plan.end.is_some_and(|end| end <= due)
        })
        .map(|t| t.id)
        .collect()
}

/// 変更後の値が元と同じなら、変更から外す
fn keep<T: PartialEq>(slot: &mut Option<T>, value: T, original: &T) {
    *slot = (value != *original).then_some(value);
}

impl Core {
    pub fn get_draft(&self) -> Result<Draft> {
        let json: Option<String> = self
            .conn
            .query_row("SELECT json FROM draft WHERE id=1", [], |r| r.get(0))
            .optional()?;
        let mut draft: Draft = match json {
            Some(json) => serde_json::from_str(&json)
                .map_err(|e| Error::Invalid(format!("下書きが壊れています: {e}")))?,
            None => return Ok(Draft::default()),
        };
        // ほかの画面やコマンドで消されたタスクの分は捨てる
        let ids: HashSet<i64> = self.tasks()?.iter().map(|t| t.id).collect();
        draft.changes.retain(|id, _| ids.contains(id));
        draft.deleted.retain(|id| ids.contains(id));
        Ok(draft)
    }

    pub fn save_draft(&mut self, draft: &Draft) -> Result<()> {
        if draft.count() == 0 {
            return self.discard_draft();
        }
        let json = serde_json::to_string(draft)
            .map_err(|e| Error::Invalid(format!("下書きを保存できません: {e}")))?;
        self.conn.execute(
            "INSERT OR REPLACE INTO draft(id, json) VALUES (1, ?1)",
            params![json],
        )?;
        Ok(())
    }

    pub fn discard_draft(&mut self) -> Result<()> {
        self.conn.execute("DELETE FROM draft", [])?;
        Ok(())
    }

    /// 下書きを反映したタスク一覧（削除予定は除く）
    pub fn draft_tasks(&self, today: NaiveDate) -> Result<Vec<Task>> {
        let draft = self.get_draft()?;
        let mut tasks: Vec<Task> = self
            .tasks()?
            .iter()
            .filter(|t| !draft.deleted.contains(&t.id))
            .map(|t| {
                draft
                    .changes
                    .get(&t.id)
                    .map_or_else(|| t.clone(), |c| c.applied_to(t, today))
            })
            .collect();
        tasks.extend(draft.added.iter().map(Added::to_task));
        Ok(tasks)
    }

    pub fn preview_draft(&self, today: NaiveDate) -> Result<Preview> {
        let now_tasks = self.tasks()?;
        let late_now = late_ids(&now_tasks, &self.schedule(today)?).len();
        let tasks = self.draft_tasks(today)?;
        let schedule = self.schedule_of(tasks.clone(), today)?;
        let late = late_ids(&tasks, &schedule);
        Ok(Preview {
            late,
            late_now,
            schedule,
        })
    }

    /// まとめて下書きに反映する。ひとつでも誤りがあれば何も変えない。
    pub fn edit_draft(&mut self, edits: &[(i64, DraftEdit)]) -> Result<()> {
        let mut draft = self.get_draft()?;
        for (id, edit) in edits {
            self.edit_one(&mut draft, *id, edit)?;
        }
        self.save_draft(&draft)
    }

    fn check_edit(&self, edit: &DraftEdit, current_project: i64) -> Result<()> {
        match edit {
            DraftEdit::Title(t) if t.trim().is_empty() => invalid("タスク名を入力してください"),
            DraftEdit::Est(m) | DraftEdit::Remain(m) if *m < 0 => {
                invalid("工数は0以上にしてください")
            }
            DraftEdit::Importance(i) if !(1..=3).contains(i) => invalid("重要度の指定が不正です"),
            DraftEdit::Project(p) if *p != current_project && !self.project(*p)?.active => {
                invalid("アーカイブ済みのプロジェクトには移せません")
            }
            _ => Ok(()),
        }
    }

    fn edit_one(&self, draft: &mut Draft, id: i64, edit: &DraftEdit) -> Result<()> {
        if id < 0 {
            let Some(index) = draft.added.iter().position(|a| a.id == id) else {
                return Err(Error::NotFound);
            };
            self.check_edit(edit, draft.added[index].project_id)?;
            if matches!(edit, DraftEdit::Est(0)) {
                return invalid("工数は0より大きくしてください");
            }
            let a = &mut draft.added[index];
            match edit {
                DraftEdit::Title(v) => a.title = v.trim().to_string(),
                DraftEdit::Project(v) => a.project_id = *v,
                DraftEdit::Importance(v) => a.importance = *v,
                DraftEdit::Due(v) => a.due = *v,
                DraftEdit::StartDate(v) => a.start_date = *v,
                DraftEdit::StartType(v) => a.start_type = *v,
                // 残りが予定と同じ間は、残りも追従する
                DraftEdit::Est(v) => {
                    if a.remain_min == a.est_min {
                        a.remain_min = *v;
                    }
                    a.est_min = *v;
                }
                DraftEdit::Remain(v) => a.remain_min = *v,
                DraftEdit::Pinned(v) => a.pinned = *v,
                DraftEdit::Held(v) => a.held = *v,
                DraftEdit::Done(_) | DraftEdit::DoneDate(_) | DraftEdit::Revert => {}
                DraftEdit::Delete => {
                    draft.added.remove(index);
                }
            }
            return Ok(());
        }

        let t = self.task(id)?;
        self.check_edit(edit, t.project_id)?;
        match edit {
            DraftEdit::Delete => {
                draft.deleted.insert(id);
                return Ok(());
            }
            DraftEdit::Revert => {
                draft.deleted.remove(&id);
                draft.changes.remove(&id);
                return Ok(());
            }
            _ => {}
        }
        let mut c = draft.changes.remove(&id).unwrap_or_default();
        match edit {
            DraftEdit::Title(v) => keep(&mut c.title, v.trim().to_string(), &t.title),
            DraftEdit::Project(v) => keep(&mut c.project_id, *v, &t.project_id),
            DraftEdit::Importance(v) => keep(&mut c.importance, *v, &t.importance),
            DraftEdit::Due(v) => keep(&mut c.due, *v, &t.due),
            DraftEdit::StartDate(v) => keep(&mut c.start_date, *v, &t.start_date),
            DraftEdit::StartType(v) => keep(&mut c.start_type, *v, &t.start_type),
            DraftEdit::Est(v) => keep(&mut c.est_min, *v, &t.est_min),
            DraftEdit::Remain(v) => keep(&mut c.remain_min, *v, &t.remain_min),
            DraftEdit::Pinned(v) => keep(&mut c.pinned, *v, &t.pinned),
            DraftEdit::Held(v) => keep(&mut c.held, *v, &t.held),
            DraftEdit::Done(v) => {
                keep(&mut c.done, *v, &t.is_done());
                if !*v {
                    c.done_date = None;
                }
            }
            DraftEdit::DoneDate(v) => c.done_date = (t.done_date != Some(*v)).then_some(*v),
            DraftEdit::Delete | DraftEdit::Revert => {}
        }
        if c != Change::default() {
            draft.changes.insert(id, c);
        }
        Ok(())
    }

    /// 追加する行を下書きに足して、その id（負の数）を返す
    pub fn add_draft_task(&mut self, new: &NewTask) -> Result<i64> {
        let title = new.title.trim();
        if title.is_empty() {
            return invalid("タスク名を入力してください");
        }
        if new.est_min <= 0 {
            return invalid("工数は0より大きくしてください");
        }
        let mut draft = self.get_draft()?;
        let id = draft.added.iter().map(|a| a.id).min().unwrap_or(0).min(0) - 1;
        draft.added.push(Added {
            id,
            title: title.to_string(),
            project_id: new.project_id,
            importance: new.importance.clamp(1, 3),
            due: new.due,
            start_date: None,
            start_type: StartType::After,
            est_min: new.est_min,
            remain_min: new.est_min,
            pinned: false,
            held: false,
        });
        self.save_draft(&draft)?;
        Ok(id)
    }

    /// 全体を1つのトランザクションで反映して、下書きを消す
    pub fn apply_draft(&mut self, now: NaiveDateTime) -> Result<()> {
        let draft = self.get_draft()?;
        self.atomic(|core| {
            for (&id, c) in draft
                .changes
                .iter()
                .filter(|(id, _)| !draft.deleted.contains(id))
            {
                core.update_task(
                    id,
                    &TaskPatch {
                        title: c.title.clone(),
                        project_id: c.project_id,
                        importance: c.importance,
                        due: c.due,
                        start_date: c.start_date,
                        start_type: c.start_type,
                        est_min: c.est_min,
                        remain_min: c.remain_min,
                        pinned: c.pinned,
                        ..Default::default()
                    },
                )?;
                match c.held {
                    Some(true) => core.hold_task(id, now)?,
                    Some(false) => {
                        core.release_task(id)?;
                        core.update_task(
                            id,
                            &TaskPatch {
                                hold_reason: Some(String::new()),
                                ..Default::default()
                            },
                        )?;
                    }
                    None => {}
                }
                match c.done {
                    Some(true) => core.complete_task(id, now)?,
                    Some(false) => core.reopen_task(id)?,
                    None => {}
                }
                if c.done_date.is_some() {
                    core.update_task(
                        id,
                        &TaskPatch {
                            done_date: c.done_date,
                            ..Default::default()
                        },
                    )?;
                }
            }
            for &id in &draft.deleted {
                core.delete_task(id, now)?;
            }
            for a in &draft.added {
                let new = NewTask {
                    project_id: a.project_id,
                    title: a.title.clone(),
                    est_min: a.est_min,
                    importance: a.importance,
                    due: a.due,
                };
                let id = core.add_task(&new)?;
                core.update_task(
                    id,
                    &TaskPatch {
                        remain_min: Some(a.remain_min),
                        start_date: Some(a.start_date),
                        start_type: Some(a.start_type),
                        pinned: Some(a.pinned),
                        ..Default::default()
                    },
                )?;
                if a.held {
                    core.hold_task(id, now)?;
                }
            }
            core.discard_draft()
        })
    }
}
