//! 優先順位と終了見込み（02-scheduling）

use crate::calendar::Calendar;
use crate::recurrence::{occurring, Recurrence};
use crate::{Core, GroupKey, Result, StartType, Task};
use chrono::NaiveDate;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

const HORIZON_DAYS: usize = 730;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// 日ごとの割当（分）
    pub alloc: BTreeMap<NaiveDate, i64>,
    /// 終了見込み。期間内に収まらなければ None
    pub end: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueStatus {
    /// 予定工数が未入力
    NoEstimate,
    /// 予定工数まで記録した
    Finished,
    NotComputable,
    NoDue,
    /// 遅れる勤務日数
    Late(i64),
    OnDueDate,
    /// 余裕の勤務日数
    Spare(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartWarning {
    /// 実施日超過
    Missed,
    /// 実施日に入りきらない
    DoesNotFit,
}

pub struct Schedule {
    /// 対象タスクの優先順
    pub order: Vec<i64>,
    pub plans: HashMap<i64, Plan>,
    today: NaiveDate,
    calendar: Calendar,
}

/// 実施日の確保が必要か
fn must_start(t: &Task, today: NaiveDate, spent: i64) -> bool {
    t.start_type == StartType::On && t.start_date.is_some_and(|d| d >= today || spent == 0)
}

impl Schedule {
    pub fn due_status(&self, t: &Task) -> DueStatus {
        if t.est_min == 0 {
            return DueStatus::NoEstimate;
        }
        if t.remain_min() <= 0 {
            return DueStatus::Finished;
        }
        let Some(end) = self.plans.get(&t.id).and_then(|p| p.end) else {
            return DueStatus::NotComputable;
        };
        let Some(due) = t.due else {
            return DueStatus::NoDue;
        };
        match end.cmp(&due) {
            Ordering::Greater => DueStatus::Late(self.calendar.workdays_between(due, end)),
            Ordering::Equal => DueStatus::OnDueDate,
            Ordering::Less => match self.calendar.workdays_between(end, due) {
                0 => DueStatus::OnDueDate,
                n => DueStatus::Spare(n),
            },
        }
    }

    pub fn start_warning(&self, t: &Task) -> Option<StartWarning> {
        let finished = t.est_min > 0 && t.remain_min() <= 0;
        if !must_start(t, self.today, t.spent_min) || finished {
            return None;
        }
        let start = t.start_date?;
        if start < self.today {
            return Some(StartWarning::Missed);
        }
        // 予定工数が未入力なら、入りきるかは判定しない
        let fits = t.est_min == 0
            || self
                .plans
                .get(&t.id)
                .is_some_and(|p| p.alloc.contains_key(&start));
        (!fits).then_some(StartWarning::DoesNotFit)
    }

    /// 実施日が今日以前
    pub fn starts_today(&self, t: &Task) -> bool {
        must_start(t, self.today, t.spent_min) && t.start_date.is_some_and(|d| d <= self.today)
    }
}

impl Core {
    /// 対象タスクをルール順に並べる
    pub fn ordered_tasks(&self, today: NaiveDate) -> Result<Vec<Task>> {
        self.order(self.tasks()?, today)
    }

    fn order(&self, all: Vec<Task>, today: NaiveDate) -> Result<Vec<Task>> {
        let rules: Vec<String> = self
            .rules()?
            .into_iter()
            .filter(|r| r.enabled)
            .map(|r| r.key)
            .collect();
        let calendar = self.calendar()?;
        let urgent_days = self.settings()?.urgent_days;
        let positions: HashMap<i64, i64> = self
            .projects()?
            .into_iter()
            .map(|p| (p.id, p.position))
            .collect();

        let urgent = |t: &Task| {
            t.due.is_some_and(|due| {
                let count = today
                    .iter_days()
                    .take(1000)
                    .take_while(|d| *d <= due)
                    .filter(|d| !calendar.is_off(*d))
                    .count() as i64;
                count <= urgent_days
            })
        };
        let started = |t: &Task| t.spent_min > 0;
        // 予定工数が未入力のものは後ろ
        let size = |t: &Task| (t.est_min == 0, t.remain_min());
        let far = NaiveDate::MAX;

        let mut list: Vec<Task> = all
            .into_iter()
            .filter(|t| !t.is_done() && !(t.is_held(today) && t.resume_date.is_none()))
            .collect();
        list.sort_by(|a, b| {
            rules
                .iter()
                .map(|key| match key.as_str() {
                    "pin" => b.pinned.cmp(&a.pinned),
                    "urgent" => urgent(b).cmp(&urgent(a)),
                    "imp" => b.importance.cmp(&a.importance),
                    "due" => a.due.unwrap_or(far).cmp(&b.due.unwrap_or(far)),
                    "proj" => positions
                        .get(&a.project_id)
                        .cmp(&positions.get(&b.project_id)),
                    "wip" => started(b).cmp(&started(a)),
                    "small" => size(a).cmp(&size(b)),
                    _ => Ordering::Equal,
                })
                .find(|o| *o != Ordering::Equal)
                .unwrap_or_else(|| a.id.cmp(&b.id))
        });
        Ok(list)
    }

    pub fn schedule(&self, today: NaiveDate) -> Result<Schedule> {
        self.schedule_of(self.tasks()?, today)
    }

    /// 与えたタスク一覧で計算する（一括編集の下書きの確認にも使う）
    pub(crate) fn schedule_of(&self, tasks: Vec<Task>, today: NaiveDate) -> Result<Schedule> {
        let order = self.order(tasks, today)?;
        let calendar = self.calendar()?;
        let recurrences: Vec<Recurrence> = self.recurrences()?;

        let capacity = |date: NaiveDate| -> i64 {
            let fixed: i64 = occurring(&recurrences, &calendar, date)
                .iter()
                .map(|r| r.minutes)
                .sum();
            (calendar.work_minutes(date) - fixed).max(0)
        };
        let mut used: HashMap<NaiveDate, i64> = HashMap::new();
        let logged: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(minutes), 0) FROM entries WHERE date = ?1 AND task_id IS NOT NULL",
            [today],
            |r| r.get(0),
        )?;
        used.insert(today, logged);

        // 実施日の先取り
        let mut reserved: HashMap<i64, (NaiveDate, i64)> = HashMap::new();
        for t in &order {
            if t.remain_min() <= 0 || !must_start(t, today, t.spent_min) {
                continue;
            }
            let Some(start) = t.start_date else { continue };
            let date = start.max(today);
            if calendar.is_off(date)
                || (t.is_held(today) && t.resume_date.is_some_and(|r| r > date))
            {
                continue;
            }
            let minutes =
                (capacity(date) - used.get(&date).copied().unwrap_or(0)).min(t.remain_min());
            if minutes > 0 {
                *used.entry(date).or_default() += minutes;
                reserved.insert(t.id, (date, minutes));
            }
        }

        let mut plans = HashMap::new();
        for t in &order {
            let mut plan = Plan::default();
            let mut rest = t.remain_min();
            let from = [
                Some(today),
                t.start_date,
                t.resume_date.filter(|_| t.is_held(today)),
            ]
            .into_iter()
            .flatten()
            .max()
            .unwrap_or(today);
            let mut first = from;
            let mut last = None;
            if let Some(&(date, minutes)) = reserved.get(&t.id) {
                rest -= minutes;
                plan.alloc.insert(date, minutes);
                last = Some(date);
                first = date.succ_opt().unwrap_or(date);
            }
            for date in first.iter_days().take(HORIZON_DAYS) {
                if rest <= 0 {
                    break;
                }
                let free = capacity(date) - used.get(&date).copied().unwrap_or(0);
                if calendar.is_off(date) || free <= 0 {
                    continue;
                }
                let minutes = free.min(rest);
                *used.entry(date).or_default() += minutes;
                rest -= minutes;
                plan.alloc.insert(date, minutes);
                last = last.max(Some(date));
            }
            plan.end = if rest > 0 { None } else { last };
            plans.insert(t.id, plan);
        }
        Ok(Schedule {
            order: order.iter().map(|t| t.id).collect(),
            plans,
            today,
            calendar,
        })
    }

    /// 今日の画面の「今日やること」
    pub fn today_list(&self, today: NaiveDate) -> Result<Vec<Task>> {
        let schedule = self.schedule(today)?;
        let running = self.timer()?.and_then(|t| t.task_id);
        let mut list: Vec<Task> = self
            .ordered_tasks(today)?
            .into_iter()
            .filter(|t| {
                let allocated = schedule
                    .plans
                    .get(&t.id)
                    .is_some_and(|p| p.alloc.contains_key(&today));
                (!t.is_held(today) && (allocated || schedule.starts_today(t)))
                    || running == Some(t.id)
            })
            .collect();
        list.sort_by_key(|t| !schedule.starts_today(t));

        // 今日の実績があるタスクは、予定がなくなっても（完了・保留でも）一番下に残す
        let mut kept = Vec::new();
        for g in self.day_summary(today)? {
            let GroupKey::Task(id) = g.key else { continue };
            if g.total() > 0 && !list.iter().any(|t| t.id == id) {
                kept.push(self.task(id)?);
            }
        }
        // 残した行の中では、保留、完了の順に下へ
        kept.sort_by_key(|t| (t.is_done(), t.is_held(today)));
        list.extend(kept);
        Ok(list)
    }
}
