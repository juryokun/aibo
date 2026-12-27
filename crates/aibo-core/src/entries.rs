//! 実績とタイマー（03-time）

use crate::{invalid, Core, Error, Result};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use rusqlite::{params, OptionalExtension, Row};

const DAY: i64 = 1440;

/// 開始・終了は 0:00 からの分
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: i64,
    pub date: NaiveDate,
    pub project_id: i64,
    pub task_id: Option<i64>,
    pub recur_id: Option<i64>,
    pub minutes: i64,
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub memo: String,
    pub is_adjust: bool,
}

impl Entry {
    /// 日をまたぐ記録（終了は翌日）
    pub fn crosses_midnight(&self) -> bool {
        self.start.is_some_and(|s| s + self.minutes >= DAY)
    }

    pub fn key(&self) -> GroupKey {
        match self.task_id {
            Some(id) => GroupKey::Task(id),
            None => GroupKey::Other {
                project_id: self.project_id,
                memo: self.memo.clone(),
            },
        }
    }
}

/// 日次サマリの集計単位
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupKey {
    Task(i64),
    Other { project_id: i64, memo: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub key: GroupKey,
    pub project_id: i64,
    /// 記録の合計
    pub recorded: i64,
    /// 手修正
    pub adjust: i64,
    /// 開始時刻順
    pub records: Vec<Entry>,
}

impl Summary {
    pub fn total(&self) -> i64 {
        self.recorded + self.adjust
    }
}

#[derive(Debug, Clone, Default)]
pub struct ManualEntry {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub minutes: Option<i64>,
    pub memo: String,
}

/// 開始・終了の `Some(None)` は消去
#[derive(Debug, Clone, Default)]
pub struct EntryPatch {
    pub start: Option<Option<i64>>,
    pub end: Option<Option<i64>>,
    pub minutes: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerTarget {
    Task(i64),
    Recurrence(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    pub project_id: i64,
    pub task_id: Option<i64>,
    pub recur_id: Option<i64>,
    pub memo: String,
    pub started_at: NaiveDateTime,
}

fn time_text(minutes: i64) -> String {
    let m = minutes.rem_euclid(DAY);
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn time_value(text: Option<String>) -> Option<i64> {
    let t = NaiveTime::parse_from_str(&text?, "%H:%M").ok()?;
    Some(i64::from(t.hour() * 60 + t.minute()))
}

const COLUMNS: &str =
    "id, date, project_id, task_id, recur_id, minutes, start_time, end_time, memo, is_adjust";

fn from_row(r: &Row) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        date: r.get(1)?,
        project_id: r.get(2)?,
        task_id: r.get(3)?,
        recur_id: r.get(4)?,
        minutes: r.get(5)?,
        start: time_value(r.get(6)?),
        end: time_value(r.get(7)?),
        memo: r.get(8)?,
        is_adjust: r.get(9)?,
    })
}

impl Core {
    fn select_entries(&self, filter: &str, values: impl rusqlite::Params) -> Result<Vec<Entry>> {
        let sql = format!("SELECT {COLUMNS} FROM entries WHERE {filter} ORDER BY date, id");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(values, from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn entry(&self, id: i64) -> Result<Entry> {
        self.select_entries("id = ?1", [id])?
            .pop()
            .ok_or(Error::NotFound)
    }

    pub fn entries_on(&self, date: NaiveDate) -> Result<Vec<Entry>> {
        self.select_entries("date = ?1", [date])
    }

    pub fn entries_of_task(&self, task_id: i64) -> Result<Vec<Entry>> {
        self.select_entries("task_id = ?1", [task_id])
    }

    pub fn entries_between(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Entry>> {
        self.select_entries("date BETWEEN ?1 AND ?2", params![from, to])
    }

    /// 残り工数を増減する（0未満にはしない）
    fn shift_remain(&self, task_id: Option<i64>, delta: i64) -> Result<()> {
        if let Some(id) = task_id {
            self.conn.execute(
                "UPDATE tasks SET remain_min = MAX(0, remain_min + ?1) WHERE id = ?2",
                params![delta, id],
            )?;
        }
        Ok(())
    }

    fn insert_entry(&self, e: &Entry) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO entries(date, project_id, task_id, recur_id, minutes, start_time, end_time, memo, is_adjust)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                e.date,
                e.project_id,
                e.task_id,
                e.recur_id,
                e.minutes,
                e.start.map(time_text),
                e.end.map(time_text),
                e.memo,
                e.is_adjust
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 記録を足して、残り工数を減らす
    fn record(&mut self, e: Entry) -> Result<i64> {
        self.atomic(|core| {
            let id = core.insert_entry(&e)?;
            core.shift_remain(e.task_id, -e.minutes)?;
            Ok(id)
        })
    }

    /// タスク詳細の「記録を追加」
    pub fn add_manual_entry(
        &mut self,
        task_id: i64,
        date: NaiveDate,
        input: &ManualEntry,
        now: NaiveDateTime,
    ) -> Result<i64> {
        let task = self.task(task_id)?;
        if date > now.date() {
            return invalid("日付は今日までにしてください");
        }
        let (mut from, mut to) = (input.from, input.to);
        let minutes = match (from, to, input.minutes) {
            (Some(f), Some(t), _) => t - f,
            (Some(f), None, Some(m)) => {
                to = Some(f + m);
                m
            }
            (None, Some(t), Some(m)) => {
                from = Some(t - m);
                m
            }
            (None, None, Some(m)) => m,
            _ => 0,
        };
        if minutes <= 0 {
            return invalid("開始と終了、または工数を入力してください");
        }
        if from.is_some_and(|f| f < 0) || to.is_some_and(|t| t >= DAY) {
            return invalid("日をまたぐ指定はできません");
        }
        self.record(Entry {
            id: 0,
            date,
            project_id: task.project_id,
            task_id: Some(task_id),
            recur_id: None,
            minutes,
            start: from,
            end: to,
            memo: input.memo.clone(),
            is_adjust: false,
        })
    }

    /// 定例の「予定通り」
    pub fn log_recurrence(&mut self, recur_id: i64, date: NaiveDate) -> Result<i64> {
        let r = self.recurrence(recur_id)?;
        if !self
            .select_entries("date = ?1 AND recur_id = ?2", params![date, recur_id])?
            .is_empty()
        {
            return invalid("すでに記録済みです");
        }
        self.record(Entry {
            id: 0,
            date,
            project_id: r.project_id,
            task_id: None,
            recur_id: Some(recur_id),
            minutes: r.minutes,
            start: None,
            end: None,
            memo: r.name,
            is_adjust: false,
        })
    }

    /// 定例欄の実績。記録がなければ None
    pub fn recurrence_actual(&self, recur_id: i64, date: NaiveDate) -> Result<Option<i64>> {
        let logged = self.select_entries("date = ?1 AND recur_id = ?2", params![date, recur_id])?;
        if logged.is_empty() {
            return Ok(None);
        }
        let keys: Vec<GroupKey> = logged.iter().map(Entry::key).collect();
        let adjust: i64 = self
            .entries_on(date)?
            .iter()
            .filter(|e| e.is_adjust && keys.contains(&e.key()))
            .map(|e| e.minutes)
            .sum();
        Ok(Some(logged.iter().map(|e| e.minutes).sum::<i64>() + adjust))
    }

    pub fn update_entry(&mut self, id: i64, patch: &EntryPatch) -> Result<()> {
        let old = self.entry(id)?;
        let mut new = old.clone();
        if let Some(minutes) = patch.minutes {
            if minutes < 0 {
                return invalid("工数は0以上にしてください");
            }
            new.minutes = minutes;
            if let Some(start) = new.start {
                new.end = Some((start + minutes) % DAY);
            }
        } else {
            new.start = patch.start.unwrap_or(old.start);
            new.end = patch.end.unwrap_or(old.end);
            if let (Some(start), Some(end)) = (new.start, new.end) {
                new.minutes = if end > start {
                    end - start
                } else if end < start && old.crosses_midnight() {
                    end + DAY - start
                } else {
                    return invalid("終了は開始より後の時刻にしてください");
                };
            }
        }
        self.atomic(|core| {
            core.conn.execute(
                "UPDATE entries SET minutes=?1, start_time=?2, end_time=?3 WHERE id=?4",
                params![
                    new.minutes,
                    new.start.map(time_text),
                    new.end.map(time_text),
                    id
                ],
            )?;
            core.shift_remain(old.task_id, old.minutes - new.minutes)?;
            core.normalize_adjust(old.date)
        })
    }

    pub fn delete_entry(&mut self, id: i64) -> Result<()> {
        let e = self.entry(id)?;
        self.atomic(|core| {
            core.conn
                .execute("DELETE FROM entries WHERE id = ?1", [id])?;
            core.shift_remain(e.task_id, e.minutes)?;
            core.normalize_adjust(e.date)
        })
    }

    /// 同じ日の他の記録と時間帯が重なるか
    pub fn overlaps(&self, id: i64) -> Result<bool> {
        let e = self.entry(id)?;
        let Some(start) = e.start else {
            return Ok(false);
        };
        Ok(self.entries_on(e.date)?.iter().any(|x| {
            x.id != id
                && !x.is_adjust
                && x.start
                    .is_some_and(|s| start < s + x.minutes && s < start + e.minutes)
        }))
    }

    /// 日次サマリ
    pub fn day_summary(&self, date: NaiveDate) -> Result<Vec<Summary>> {
        let mut groups: Vec<Summary> = Vec::new();
        for e in self.entries_on(date)? {
            let key = e.key();
            let index = match groups.iter().position(|g| g.key == key) {
                Some(i) => i,
                None => {
                    groups.push(Summary {
                        key,
                        project_id: e.project_id,
                        recorded: 0,
                        adjust: 0,
                        records: vec![],
                    });
                    groups.len() - 1
                }
            };
            let group = &mut groups[index];
            if e.is_adjust {
                group.adjust += e.minutes;
            } else {
                group.recorded += e.minutes;
                group.records.push(e);
            }
        }
        for g in &mut groups {
            g.records.sort_by_key(|e| e.start.unwrap_or(DAY));
        }
        Ok(groups)
    }

    /// 手修正の行を `adjust` 分の1件にする
    fn set_adjust(
        &mut self,
        date: NaiveDate,
        key: &GroupKey,
        project_id: i64,
        adjust: i64,
    ) -> Result<()> {
        let old: Vec<Entry> = self
            .entries_on(date)?
            .into_iter()
            .filter(|e| e.is_adjust && e.key() == *key)
            .collect();
        let change = adjust - old.iter().map(|e| e.minutes).sum::<i64>();
        let (task_id, memo) = match key {
            GroupKey::Task(id) => (Some(*id), String::new()),
            GroupKey::Other { memo, .. } => (None, memo.clone()),
        };
        self.shift_remain(task_id, -change)?;
        for e in old {
            self.conn
                .execute("DELETE FROM entries WHERE id = ?1", [e.id])?;
        }
        if adjust != 0 {
            self.insert_entry(&Entry {
                id: 0,
                date,
                project_id,
                task_id,
                recur_id: None,
                minutes: adjust,
                start: None,
                end: None,
                memo,
                is_adjust: true,
            })?;
        }
        Ok(())
    }

    /// 合計が負にならないように手修正を縮める
    fn normalize_adjust(&mut self, date: NaiveDate) -> Result<()> {
        for g in self.day_summary(date)? {
            if g.total() < 0 {
                self.set_adjust(date, &g.key, g.project_id, -g.recorded)?;
            }
        }
        Ok(())
    }

    /// その日の合計を直接指定する
    pub fn set_day_total(&mut self, date: NaiveDate, key: &GroupKey, minutes: i64) -> Result<()> {
        if minutes < 0 {
            return invalid("工数は0以上にしてください");
        }
        let group = self
            .day_summary(date)?
            .into_iter()
            .find(|g| g.key == *key)
            .ok_or(Error::NotFound)?;
        self.atomic(|core| core.set_adjust(date, key, group.project_id, minutes - group.recorded))
    }

    /// 「記録に戻す」
    pub fn reset_day_total(&mut self, date: NaiveDate, key: &GroupKey) -> Result<()> {
        let group = self
            .day_summary(date)?
            .into_iter()
            .find(|g| g.key == *key)
            .ok_or(Error::NotFound)?;
        self.atomic(|core| core.set_adjust(date, key, group.project_id, 0))
    }

    pub fn timer(&self) -> Result<Option<Timer>> {
        Ok(self
            .conn
            .query_row(
                "SELECT project_id, task_id, recur_id, memo, started_at FROM timer WHERE id = 1",
                [],
                |r| {
                    Ok(Timer {
                        project_id: r.get(0)?,
                        task_id: r.get(1)?,
                        recur_id: r.get(2)?,
                        memo: r.get(3)?,
                        started_at: r.get(4)?,
                    })
                },
            )
            .optional()?)
    }

    /// 計測中のものがあれば、記録してから開始する
    pub fn start_timer(&mut self, target: TimerTarget, now: NaiveDateTime) -> Result<()> {
        let (project_id, task_id, recur_id, memo) = match target {
            TimerTarget::Task(id) => (self.task(id)?.project_id, Some(id), None, String::new()),
            TimerTarget::Recurrence(id) => {
                let r = self.recurrence(id)?;
                (r.project_id, None, Some(id), r.name)
            }
        };
        self.atomic(|core| {
            core.stop_timer(now)?;
            core.conn.execute(
                "INSERT INTO timer(id, project_id, task_id, recur_id, memo, started_at) VALUES (1,?1,?2,?3,?4,?5)",
                params![project_id, task_id, recur_id, memo, now],
            )?;
            Ok(())
        })
    }

    /// 停止して記録する。日をまたいでも打ち切らず、開始日に計上する。
    pub fn stop_timer(&mut self, now: NaiveDateTime) -> Result<Option<i64>> {
        let Some(t) = self.timer()? else {
            return Ok(None);
        };
        // 秒は四捨五入し、最低1分
        let minutes = (((now - t.started_at).num_seconds() + 30) / 60).max(1);
        let start = i64::from(t.started_at.hour() * 60 + t.started_at.minute());
        self.atomic(|core| {
            core.conn.execute("DELETE FROM timer", [])?;
            let id = core.record(Entry {
                id: 0,
                date: t.started_at.date(),
                project_id: t.project_id,
                task_id: t.task_id,
                recur_id: t.recur_id,
                minutes,
                start: Some(start),
                end: Some((start + minutes) % DAY),
                memo: t.memo.clone(),
                is_adjust: false,
            })?;
            Ok(Some(id))
        })
    }

    /// 記録せずに破棄する
    pub fn discard_timer(&mut self) -> Result<()> {
        self.conn.execute("DELETE FROM timer", [])?;
        Ok(())
    }

    /// 計測中の開始時刻を直す
    pub fn set_timer_start(&mut self, started_at: NaiveDateTime, now: NaiveDateTime) -> Result<()> {
        if started_at > now {
            return invalid("開始時刻は現在より前にしてください");
        }
        self.conn.execute(
            "UPDATE timer SET started_at = ?1 WHERE id = 1",
            params![started_at],
        )?;
        Ok(())
    }
}
