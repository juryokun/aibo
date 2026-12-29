//! 画面から呼ぶ操作。入力の解釈と表示用の整形はここで行い、判断は aibo-core に任せる。

use aibo_core::format::{format_duration, parse_duration, DURATION_ERROR};
use aibo_core::{
    Core, DayType, DueStatus, EntryPatch, Error, GroupKey, ManualEntry, NewTask, Project, Schedule,
    StartType, StartWarning, Summary, Task, TaskPatch, TimerTarget,
};
use chrono::{Datelike, Months, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde_json::{json, Value};

mod bulk;
mod settings;

type Res<T> = Result<T, String>;

fn text(e: Error) -> String {
    e.to_string()
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Res<&'a str> {
    args[key]
        .as_str()
        .ok_or_else(|| format!("引数がありません: {key}"))
}

fn id_arg(args: &Value, key: &str) -> Res<i64> {
    args[key]
        .as_i64()
        .ok_or_else(|| format!("引数がありません: {key}"))
}

fn date_of(s: &str) -> Res<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| "日付の指定が不正です".to_string())
}

fn duration(args: &Value, key: &str) -> Res<i64> {
    parse_duration(str_arg(args, key)?).ok_or_else(|| DURATION_ERROR.to_string())
}

/// `value` に入る工数の入力欄
fn duration_value(args: &Value) -> Res<i64> {
    duration(args, "value")
}

/// 予定工数。空欄は None
fn estimate(args: &Value, key: &str) -> Res<Option<i64>> {
    if str_arg(args, key)?.trim().is_empty() {
        return Ok(None);
    }
    duration(args, key).map(Some)
}

/// 予定工数の表示。未入力は空欄
fn show_estimate(minutes: i64) -> String {
    if minutes == 0 {
        String::new()
    } else {
        format_duration(minutes)
    }
}

/// 空欄は None
fn clock(args: &Value, key: &str) -> Res<Option<i64>> {
    let s = str_arg(args, key)?;
    if s.is_empty() {
        return Ok(None);
    }
    let t =
        NaiveTime::parse_from_str(s, "%H:%M").map_err(|_| "時刻の指定が不正です".to_string())?;
    Ok(Some(i64::from(t.hour() * 60 + t.minute())))
}

fn hhmm(minutes: i64) -> String {
    format!("{:02}:{:02}", (minutes / 60) % 24, minutes % 60)
}

/// `12/23(水)`
fn label_date(d: NaiveDate) -> String {
    let week =
        ["月", "火", "水", "木", "金", "土", "日"][d.weekday().num_days_from_monday() as usize];
    format!("{}/{}({week})", d.month(), d.day())
}

fn group_key(args: &Value) -> Res<GroupKey> {
    let key = &args["key"];
    match key["taskId"].as_i64() {
        Some(id) => Ok(GroupKey::Task(id)),
        None => Ok(GroupKey::Other {
            project_id: id_arg(key, "projectId")?,
            memo: str_arg(key, "memo")?.to_string(),
        }),
    }
}

fn project_json(projects: &[Project], id: i64) -> Value {
    projects.iter().find(|p| p.id == id).map_or(
        json!({"name": "?", "color": "#999999"}),
        |p| json!({"name": p.name, "color": p.color}),
    )
}

fn summary_json(core: &Core, projects: &[Project], g: &Summary) -> Res<Value> {
    let (title, key) = match &g.key {
        GroupKey::Task(id) => (core.task(*id).map_err(text)?.title, json!({"taskId": id})),
        GroupKey::Other { project_id, memo } => (
            if memo.is_empty() {
                "（内容なし）".into()
            } else {
                memo.clone()
            },
            json!({"projectId": project_id, "memo": memo}),
        ),
    };
    let records = g
        .records
        .iter()
        .map(|e| {
            Ok(json!({
                "id": e.id,
                "start": e.start.map(hhmm),
                "end": e.end.map(hhmm),
                "nextDay": e.crosses_midnight(),
            }))
        })
        .collect::<Res<Vec<_>>>()?;
    let adjust = signed(g.adjust);
    Ok(json!({
        "key": key,
        "title": title,
        "project": project_json(projects, g.project_id),
        "records": records,
        "total": format_duration(g.total()),
        "adjust": adjust,
    }))
}

/// 終了見込みの状態（02-scheduling の表）
fn status_json(schedule: &Schedule, t: &Task) -> Vec<Value> {
    let (message, tone) = match schedule.due_status(t) {
        DueStatus::NoEstimate => ("工数未入力".to_string(), "sub"),
        DueStatus::Finished => ("予定工数に到達".into(), "ok"),
        DueStatus::NotComputable => ("算出不可".into(), "bad"),
        DueStatus::NoDue => ("期限なし".into(), "sub"),
        DueStatus::Late(n) => (format!("遅延 +{n}営業日"), "bad"),
        DueStatus::OnDueDate => ("期限当日".into(), "warn"),
        DueStatus::Spare(n) => (format!("余裕 {n}日"), "ok"),
    };
    let mut list = vec![json!({"text": message, "tone": tone})];
    if let Some(warning) = schedule.start_warning(t) {
        let message = match warning {
            StartWarning::Missed => "実施日超過",
            StartWarning::DoesNotFit => "実施日に入りきらない",
        };
        list.push(json!({"text": message, "tone": "bad"}));
    }
    list
}

/// このタスクの日ごとの実績（新しい順）
fn task_days(core: &Core, id: i64) -> Res<Vec<Value>> {
    let mut dates: Vec<NaiveDate> = core
        .entries_of_task(id)
        .map_err(text)?
        .iter()
        .map(|e| e.date)
        .collect();
    dates.sort_unstable();
    dates.dedup();
    let mut days = Vec::new();
    for date in dates.into_iter().rev() {
        let groups = core.day_summary(date).map_err(text)?;
        let Some(g) = groups.iter().find(|g| g.key == GroupKey::Task(id)) else {
            continue;
        };
        let records = g
            .records
            .iter()
            .map(|e| {
                Ok(json!({
                    "id": e.id,
                    "start": e.start.map(hhmm),
                    "end": e.end.map(hhmm),
                    "nextDay": e.crosses_midnight(),
                    "duration": format_duration(e.minutes),
                    "memo": e.memo,
                }))
            })
            .collect::<Res<Vec<_>>>()?;
        days.push(json!({
            "date": date.to_string(),
            "label": label_date(date),
            "total": format_duration(g.total()),
            "adjust": signed(g.adjust),
            "records": records,
        }));
    }
    Ok(days)
}

fn signed(minutes: i64) -> Option<String> {
    (minutes != 0).then(|| {
        format!(
            "{}{}",
            if minutes > 0 { "+" } else { "" },
            format_duration(minutes)
        )
    })
}

/// タスク詳細パネル。削除されていれば null。
fn detail_view(core: &Core, id: i64, now: NaiveDateTime) -> Res<Value> {
    let today = now.date();
    let t = match core.task(id) {
        Ok(t) => t,
        Err(Error::NotFound) => return Ok(Value::Null),
        Err(e) => return Err(text(e)),
    };
    let schedule = core.schedule(today).map_err(text)?;
    let entries = core.entries_of_task(id).map_err(text)?;
    let actual: i64 = entries.iter().map(|e| e.minutes).sum();
    let adjust: i64 = entries
        .iter()
        .filter(|e| e.is_adjust)
        .map(|e| e.minutes)
        .sum();
    // 予定工数を超えた分
    let over = if t.est_min > 0 {
        (actual - t.est_min).max(0)
    } else {
        0
    };
    let plan = schedule.plans.get(&id).filter(|_| !t.is_done());
    let projects: Vec<Value> = core
        .projects()
        .map_err(text)?
        .into_iter()
        .filter(|p| p.active || p.id == t.project_id)
        .map(|p| json!({"id": p.id, "name": p.name}))
        .collect();
    let date = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();

    Ok(json!({
        "id": t.id,
        "today": today.to_string(),
        "title": t.title,
        "projects": projects,
        "projectId": t.project_id,
        "importance": t.importance,
        "due": date(t.due),
        "startDate": date(t.start_date),
        "startType": if t.start_type == StartType::On { "on" } else { "after" },
        "pinned": t.pinned,
        "done": t.done_date.map(label_date),
        "doneDate": date(t.done_date),
        "held": t.held,
        "holdReason": t.hold_reason,
        "resumeDate": date(t.resume_date),
        "memo": t.memo,
        "ticket": t.ticket,
        "running": core.timer().map_err(text)?.is_some_and(|x| x.task_id == Some(id)),
        "est": show_estimate(t.est_min),
        "actual": format_duration(actual),
        "adjust": signed(adjust),
        "over": (over > 0).then(|| format!("+{}", format_duration(over))),
        "end": plan.and_then(|p| p.end).map(label_date),
        "status": plan.map(|_| status_json(&schedule, &t)),
        "alloc": plan.filter(|p| p.end.is_some()).map(|p| {
            p.alloc.iter().map(|(d, m)| format!("{} {}", label_date(*d), format_duration(*m))).collect::<Vec<_>>()
        }),
        "days": task_days(core, id)?,
    }))
}

/// クエリの値として使えるように、英数字と `-._~` 以外を `%XX` にする
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// メモとタスクを対応させるキー。開発用のビルドはデータベースが別なので、本番と分ける
pub fn memo_key(id: i64) -> String {
    let app = if cfg!(debug_assertions) {
        "aibo-dev"
    } else {
        "aibo"
    };
    format!("{app}:{id}")
}

/// タスクのメモを Suzuri で開く URL。開くのは `main.rs`
fn memo_url(core: &Core, id: i64) -> Res<String> {
    let t = core.task(id).map_err(text)?;
    let project = core
        .projects()
        .map_err(text)?
        .into_iter()
        .find(|p| p.id == t.project_id)
        .map(|p| p.name)
        .unwrap_or_default();
    Ok(format!(
        "suzuri://open?key={}&title={}&project={}",
        encode(&memo_key(id)),
        encode(&t.title),
        encode(&project)
    ))
}

/// 詳細パネルの項目をひとつ変える
fn task_patch(field: &str, args: &Value) -> Res<TaskPatch> {
    let mut p = TaskPatch::default();
    let optional_date = || -> Res<Option<NaiveDate>> {
        let s = str_arg(args, "value")?;
        if s.is_empty() {
            Ok(None)
        } else {
            date_of(s).map(Some)
        }
    };
    let string = || str_arg(args, "value").map(str::to_string);
    match field {
        "title" => p.title = Some(string()?),
        "projectId" => {
            p.project_id = Some(
                string()?
                    .parse()
                    .map_err(|_| "プロジェクトの指定が不正です")?,
            )
        }
        "importance" => {
            p.importance = Some(string()?.parse().map_err(|_| "重要度の指定が不正です")?)
        }
        "est" => p.est_min = Some(estimate(args, "value")?.unwrap_or(0)),
        "due" => p.due = Some(optional_date()?),
        "startDate" => p.start_date = Some(optional_date()?),
        "startType" => {
            p.start_type = Some(if str_arg(args, "value")? == "on" {
                StartType::On
            } else {
                StartType::After
            })
        }
        "pinned" => p.pinned = Some(args["value"].as_bool().ok_or("指定が不正です")?),
        "doneDate" => p.done_date = optional_date()?,
        "holdReason" => p.hold_reason = Some(string()?),
        "resumeDate" => p.resume_date = Some(optional_date()?),
        "memo" => p.memo = Some(string()?),
        "ticket" => p.ticket = Some(string()?.trim().to_string()),
        _ => return Err(format!("不明な項目です: {field}")),
    }
    Ok(p)
}

/// どの画面でも使うもの（日付、使用中のプロジェクト、計測中）
fn frame(core: &Core, projects: &[Project], now: NaiveDateTime) -> Res<Value> {
    let today = now.date();
    let running = match core.timer().map_err(text)? {
        Some(t) => Some(json!({
            "title": match t.task_id { Some(id) => core.task(id).map_err(text)?.title, None => t.memo.clone() },
            "project": project_json(projects, t.project_id),
            "startTime": t.started_at.format("%H:%M").to_string(),
            "elapsed": (now - t.started_at).num_seconds().max(0),
            "forgotten": (now - t.started_at).num_hours() >= 4 || t.started_at.date() != today,
        })),
        None => None,
    };
    Ok(json!({
        "today": today.to_string(),
        "todayLabel": label_date(today),
        "projects": projects.iter().filter(|p| p.active).map(|p| json!({"id": p.id, "name": p.name})).collect::<Vec<_>>(),
        "running": running,
        "draftCount": core.get_draft().map_err(text)?.count(),
    }))
}

fn merge(mut base: Value, extra: Value) -> Value {
    if let (Some(base), Value::Object(extra)) = (base.as_object_mut(), extra) {
        base.extend(extra);
    }
    base
}

/// 順番の番号に使う並び（保留中を除いた全体のルール順）
fn ranked(core: &Core, today: NaiveDate) -> Res<Vec<Task>> {
    Ok(core
        .ordered_tasks(today)
        .map_err(text)?
        .into_iter()
        .filter(|t| !t.is_held(today))
        .collect())
}

fn actual_of(core: &Core, id: i64) -> Res<i64> {
    Ok(core
        .entries_of_task(id)
        .map_err(text)?
        .iter()
        .map(|e| e.minutes)
        .sum())
}

/// 一覧に出す日付の文言。過ぎた着手可能日は出さない。
fn start_text(t: &Task, today: NaiveDate) -> Option<String> {
    let date = t.start_date?;
    match t.start_type {
        StartType::On => Some(format!("{}実施", label_date(date))),
        StartType::After => (date > today).then(|| format!("{}から着手可", label_date(date))),
    }
}

fn project_options(projects: &[Project], all: &[Task]) -> Vec<Value> {
    projects
        .iter()
        .filter(|p| p.active || all.iter().any(|t| t.project_id == p.id))
        .map(|p| {
            let name = if p.active {
                p.name.clone()
            } else {
                format!("{}（アーカイブ）", p.name)
            };
            json!({"id": p.id, "name": name})
        })
        .collect()
}

/// 完了日の範囲。null なら今月1日〜今日、空文字なら指定なし。
fn done_range(args: &Value, today: NaiveDate) -> Res<(Option<NaiveDate>, Option<NaiveDate>)> {
    let bound = |key: &str, default: NaiveDate| -> Res<Option<NaiveDate>> {
        match args[key].as_str() {
            None => Ok(Some(default)),
            Some("") => Ok(None),
            Some(s) => date_of(s).map(Some),
        }
    };
    Ok((
        bound("from", today.with_day(1).unwrap_or(today))?,
        bound("to", today)?,
    ))
}

/// タスク一覧画面。`from` `to` は null なら今月1日〜今日、空文字なら指定なし。
fn tasks_view(core: &Core, args: &Value, now: NaiveDateTime) -> Res<Value> {
    let today = now.date();
    let projects = core.projects().map_err(text)?;
    let all = core.tasks().map_err(text)?;
    let filter = args["projectId"].as_i64();
    let done = args["state"] == "done";
    let in_project = |t: &Task| filter.is_none_or(|id| t.project_id == id);
    let options = project_options(&projects, &all);

    let (from, to) = done_range(args, today)?;
    let shown = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();

    let extra = if done {
        let mut rows: Vec<&Task> = all
            .iter()
            .filter(|t| {
                t.done_date
                    .is_some_and(|d| from.is_none_or(|f| d >= f) && to.is_none_or(|e| d <= e))
                    && in_project(t)
            })
            .collect();
        rows.sort_by_key(|t| std::cmp::Reverse(t.done_date));
        let mut actual_total = 0;
        let list = rows
            .iter()
            .map(|t| {
                let actual = actual_of(core, t.id)?;
                actual_total += actual;
                Ok(json!({
                    "id": t.id,
                    "title": t.title,
                    "project": project_json(&projects, t.project_id),
                    "doneDate": t.done_date.map(label_date),
                    "due": t.due.map(label_date),
                    "overdue": t.due.zip(t.done_date).is_some_and(|(due, done)| done > due),
                    "est": show_estimate(t.est_min),
                    "actual": format_duration(actual),
                }))
            })
            .collect::<Res<Vec<_>>>()?;
        json!({
            "rows": list,
            "estTotal": format_duration(rows.iter().map(|t| t.est_min).sum()),
            "actualTotal": format_duration(actual_total),
        })
    } else {
        let schedule = core.schedule(today).map_err(text)?;
        let end = |t: &Task| {
            schedule
                .plans
                .get(&t.id)
                .and_then(|p| p.end)
                .map(label_date)
        };
        let mut rows = Vec::new();
        for (index, t) in ranked(core, today)?.iter().enumerate() {
            if !in_project(t) {
                continue;
            }
            rows.push(json!({
                "id": t.id,
                "rank": index + 1,
                "title": t.title,
                "pinned": t.pinned,
                "project": project_json(&projects, t.project_id),
                "importance": (["", "低", "中", "高"].get(t.importance as usize)),
                "start": start_text(t, today),
                "due": t.due.map(label_date),
                "end": end(t),
                "status": status_json(&schedule, t),
                "est": show_estimate(t.est_min),
                "actual": format_duration(actual_of(core, t.id)?),
            }));
        }
        let held: Vec<Value> = all
            .iter()
            .filter(|t| !t.is_done() && t.is_held(today) && in_project(t))
            .map(|t| {
                json!({
                    "id": t.id,
                    "title": t.title,
                    "reason": t.hold_reason,
                    "resume": t.resume_date.map(label_date),
                    "due": t.due.map(label_date),
                    "end": end(t),
                    // 再開予定日がなければ計算しない
                    "status": t.resume_date.map(|_| status_json(&schedule, t)),
                })
            })
            .collect();
        json!({"rows": rows, "held": held})
    };

    let filters = json!({
        "state": if done { "done" } else { "open" },
        "projectId": filter,
        "from": shown(from),
        "to": shown(to),
        "options": options,
    });
    Ok(merge(merge(frame(core, &projects, now)?, extra), filters))
}

const PLAN_WEEKS: u64 = 2;
const PLAN_MAX_WEEKS: u64 = 4;

/// 見込み画面。今日から `weeks` 週間分の割当（1〜4。指定がなければ2）。
/// `projectId` は表示する行だけを絞り込む。割当と順位は全体で計算する。
fn plan_view(core: &Core, args: &Value, now: NaiveDateTime) -> Res<Value> {
    let weeks = args["weeks"]
        .as_u64()
        .unwrap_or(PLAN_WEEKS)
        .clamp(1, PLAN_MAX_WEEKS);
    let today = now.date();
    let projects = core.projects().map_err(text)?;
    let calendar = core.calendar().map_err(text)?;
    let schedule = core.schedule(today).map_err(text)?;
    let filter = args["projectId"].as_i64();
    let options = project_options(&projects, &core.tasks().map_err(text)?);
    let dates: Vec<NaiveDate> = today.iter_days().take(weeks as usize * 7).collect();

    let days: Vec<Value> = dates
        .iter()
        .map(|&d| {
            let mark = match calendar.day_type(d) {
                Some(DayType::Half) => Some("半"),
                Some(DayType::Hourly) => Some("時"),
                Some(DayType::Work) => Some("出"),
                _ => None,
            };
            let month = (d == today || d.day() == 1).then(|| d.month());
            json!({
                "month": month,
                "day": d.day(),
                "week": (["月", "火", "水", "木", "金", "土", "日"][d.weekday().num_days_from_monday() as usize]),
                "off": calendar.is_off(d),
                "mark": mark,
                "title": format!("{} 勤務 {}", label_date(d), format_duration(calendar.work_minutes(d))),
            })
        })
        .collect();

    let mut rank = 0;
    let rows: Vec<Value> = core
        .ordered_tasks(today)
        .map_err(text)?
        .iter()
        .filter_map(|t| {
            let held = t.is_held(today);
            if !held {
                rank += 1;
            }
            if filter.is_some_and(|id| t.project_id != id) {
                return None;
            }
            let plan = schedule.plans.get(&t.id);
            let cells: Vec<Value> = dates
                .iter()
                .map(|d| {
                    json!({
                        "time": plan.and_then(|p| p.alloc.get(d)).map(|&m| format_duration(m)),
                        "due": t.due == Some(*d),
                        "on": t.start_type == StartType::On && t.start_date == Some(*d),
                    })
                })
                .collect();
            Some(json!({
                "id": t.id,
                "rank": (!held).then_some(rank),
                "held": held,
                "title": t.title,
                "project": project_json(&projects, t.project_id),
                "end": plan.and_then(|p| p.end).map(label_date),
                "status": status_json(&schedule, t),
                "cells": cells,
            }))
        })
        .collect();

    let work = core.settings().map_err(text)?.work_min;
    let screen = json!({
        "weeks": weeks,
        "projectId": filter,
        "options": options,
        "days": days,
        "rows": rows,
        "work": format_duration(work),
    });
    Ok(merge(frame(core, &projects, now)?, screen))
}

/// 工数画面の、選んだ日・プロジェクトの内訳
fn breakdown(core: &Core, projects: &[Project], date: NaiveDate, project_id: i64) -> Res<Value> {
    let all = core.day_summary(date).map_err(text)?;
    let groups: Vec<&Summary> = all.iter().filter(|g| g.project_id == project_id).collect();
    let rows = groups
        .iter()
        .map(|g| {
            let mut row = summary_json(core, projects, g)?;
            row["ticket"] = json!(match g.key {
                GroupKey::Task(id) => core.task(id).map_err(text)?.ticket,
                _ => String::new(),
            });
            row["count"] = json!(g.records.len());
            row["recorded"] = json!(format_duration(g.recorded));
            Ok(row)
        })
        .collect::<Res<Vec<_>>>()?;
    let records = core
        .entries_on(date)
        .map_err(text)?
        .into_iter()
        .filter(|e| e.project_id == project_id && !e.is_adjust)
        .map(|e| {
            let content = match e.task_id {
                Some(id) => core.task(id).map_err(text)?.title,
                None => e.memo.clone(),
            };
            Ok(json!({
                "id": e.id,
                "start": e.start.map(hhmm),
                "end": e.end.map(hhmm),
                "nextDay": e.crosses_midnight(),
                "duration": format_duration(e.minutes),
                "content": content,
            }))
        })
        .collect::<Res<Vec<_>>>()?;
    Ok(json!({
        "date": date.to_string(),
        "label": label_date(date),
        "project": project_json(projects, project_id),
        "projectId": project_id,
        "groups": rows,
        "total": format_duration(groups.iter().map(|g| g.total()).sum()),
        "records": records,
    }))
}

/// 工数画面。`month` は `YYYY-MM`（空は今月）。
fn report_view(core: &Core, args: &Value, now: NaiveDateTime) -> Res<Value> {
    let today = now.date();
    let first = match args["month"].as_str() {
        Some(s) if !s.is_empty() => date_of(&format!("{s}-01"))?,
        _ => today.with_day(1).unwrap_or(today),
    };
    let projects = core.projects().map_err(text)?;
    let report = core
        .month_report(first.year(), first.month(), today)
        .map_err(text)?;

    let days: Vec<Value> = report
        .days
        .iter()
        .map(|d| {
            let total = report.day_totals.get(d).copied().unwrap_or(0);
            json!({
                "date": d.to_string(),
                "day": d.day(),
                "week": (["月", "火", "水", "木", "金", "土", "日"][d.weekday().num_days_from_monday() as usize]),
                "total": (total != 0).then(|| format_duration(total)),
                "short": report.short_days.contains(d),
            })
        })
        .collect();
    let rows: Vec<Value> = report
        .rows
        .iter()
        .map(|r| {
            let cells: Vec<Option<String>> = report
                .days
                .iter()
                .map(|d| {
                    r.by_day
                        .get(d)
                        .filter(|&&m| m != 0)
                        .map(|&m| format_duration(m))
                })
                .collect();
            json!({
                "id": r.project.id,
                "code": r.project.code,
                "project": project_json(&projects, r.project.id),
                "total": format_duration(r.total),
                "cells": cells,
            })
        })
        .collect();

    let selected = match args["cell"].as_object() {
        Some(cell) => {
            let date = date_of(str_arg(&args["cell"], "date")?)?;
            let project_id = cell
                .get("projectId")
                .and_then(Value::as_i64)
                .ok_or("引数がありません: projectId")?;
            Some(breakdown(core, &projects, date, project_id)?)
        }
        None => None,
    };
    let month = |d: Option<NaiveDate>| d.map(|d| d.format("%Y-%m").to_string());
    let screen = json!({
        "month": month(Some(first)),
        "monthLabel": format!("{}年{}月", first.year(), first.month()),
        "prevMonth": month(first.checked_sub_months(Months::new(1))),
        "nextMonth": month(first.checked_add_months(Months::new(1))),
        "days": days,
        "rows": rows,
        "total": format_duration(report.total),
        "selected": selected,
    });
    Ok(merge(frame(core, &projects, now)?, screen))
}

/// 今日の画面に出すもの一式
fn today_view(core: &Core, day: NaiveDate, now: NaiveDateTime) -> Res<Value> {
    let today = now.date();
    let day = day.min(today);
    let projects = core.projects().map_err(text)?;
    let schedule = core.schedule(today).map_err(text)?;
    let ordered = core.ordered_tasks(today).map_err(text)?;
    let timer = core.timer().map_err(text)?;
    let running_task = timer.as_ref().and_then(|t| t.task_id);
    let running_recur = timer.as_ref().and_then(|t| t.recur_id);
    let rank = ranked(core, today)?;

    let list = core
        .today_list(today)
        .map_err(text)?
        .into_iter()
        .map(|t| {
            let starts = !t.is_done() && schedule.starts_today(&t);
            json!({
                "id": t.id,
                "rank": rank.iter().position(|x| x.id == t.id).map(|i| i + 1),
                "title": t.title,
                "project": project_json(&projects, t.project_id),
                "projectId": t.project_id,
                "due": t.due.map(label_date),
                "startNote": starts.then(|| if t.start_date == Some(today) { "本日実施" } else { "実施日超過" }),
                "planned": format_duration(
                    schedule.plans.get(&t.id).and_then(|p| p.alloc.get(&today)).copied().unwrap_or(0),
                ),
                "est": show_estimate(t.est_min),
                "actual": format_duration(t.spent_min),
                "running": running_task == Some(t.id),
                "done": t.is_done(),
                "held": t.is_held(today),
            })
        })
        .collect::<Vec<_>>();

    let need_start: Vec<&str> = ordered
        .iter()
        .filter(|t| schedule.start_warning(t).is_some())
        .map(|t| t.title.as_str())
        .collect();
    let late: Vec<&str> = ordered
        .iter()
        .filter(|t| {
            let end = schedule.plans.get(&t.id).and_then(|p| p.end);
            t.remain_min() > 0 && t.due.is_some_and(|due| !end.is_some_and(|end| end <= due))
        })
        .map(|t| t.title.as_str())
        .collect();

    let recurrences = core
        .recurrences_on(day)
        .map_err(text)?
        .into_iter()
        .map(|r| {
            let actual = core.recurrence_actual(r.id, day).map_err(text)?;
            Ok(json!({
                "id": r.id,
                "name": r.name,
                "project": project_json(&projects, r.project_id),
                "planned": format_duration(r.minutes),
                "actual": actual.map(format_duration),
                "running": running_recur == Some(r.id),
            }))
        })
        .collect::<Res<Vec<_>>>()?;

    let groups = core.day_summary(day).map_err(text)?;
    let total: i64 = groups.iter().map(Summary::total).sum();
    let work = core.work_minutes(day).map_err(text)?;
    let summary = groups
        .iter()
        .map(|g| summary_json(core, &projects, g))
        .collect::<Res<Vec<_>>>()?;

    let screen = json!({
        "day": day.to_string(),
        "dayLabel": label_date(day),
        "isToday": day == today,
        "needStart": need_start,
        "late": late,
        "list": list,
        "recurrences": recurrences,
        "summary": summary,
        "total": format_duration(total),
        "work": format_duration(work),
        "missing": (total < work).then(|| format_duration(work - total)),
    });
    Ok(merge(frame(core, &projects, now)?, screen))
}

pub fn handle(core: &mut Core, name: &str, args: &Value, now: NaiveDateTime) -> Res<Value> {
    if let Some(result) = bulk::handle(core, name, args, now) {
        return result;
    }
    if let Some(result) = settings::handle(core, name, args, now) {
        return result;
    }
    let done = Ok(Value::Null);
    match name {
        "version" => return Ok(json!(core.data_version().map_err(text)?)),
        "dev" => return Ok(json!(cfg!(debug_assertions))),
        "today" => {
            let day = match args["day"].as_str() {
                Some(s) if !s.is_empty() => date_of(s)?,
                _ => now.date(),
            };
            return today_view(core, day, now);
        }
        "tasks" => return tasks_view(core, args, now),
        "plan" => return plan_view(core, args, now),
        "report" => return report_view(core, args, now),
        "add_task" => {
            let due = str_arg(args, "due")?;
            let new = NewTask {
                project_id: id_arg(args, "projectId")?,
                title: str_arg(args, "title")?.to_string(),
                est_min: estimate(args, "est")?,
                importance: id_arg(args, "importance")?,
                due: if due.is_empty() {
                    None
                } else {
                    Some(date_of(due)?)
                },
            };
            core.add_task(&new).map_err(text)?;
        }
        "start_task" => core
            .start_timer(TimerTarget::Task(id_arg(args, "id")?), now)
            .map_err(text)?,
        "start_recurrence" => core
            .start_timer(TimerTarget::Recurrence(id_arg(args, "id")?), now)
            .map_err(text)?,
        "stop" => {
            core.stop_timer(now).map_err(text)?;
        }
        "discard" => core.discard_timer().map_err(text)?,
        "set_start" => {
            let Some(timer) = core.timer().map_err(text)? else {
                return done;
            };
            let minutes = clock(args, "time")?.ok_or("開始時刻を入力してください")?;
            let time = NaiveTime::from_hms_opt((minutes / 60) as u32, (minutes % 60) as u32, 0)
                .ok_or("時刻の指定が不正です")?;
            core.set_timer_start(timer.started_at.date().and_time(time), now)
                .map_err(text)?;
        }
        "detail" => return detail_view(core, id_arg(args, "id")?, now),
        "open_memo" => return Ok(json!(memo_url(core, id_arg(args, "id")?)?)),
        "update_task" => {
            let patch = task_patch(str_arg(args, "field")?, args)?;
            core.update_task(id_arg(args, "id")?, &patch)
                .map_err(text)?;
        }
        "reopen" => core.reopen_task(id_arg(args, "id")?).map_err(text)?,
        "hold" => core.hold_task(id_arg(args, "id")?, now).map_err(text)?,
        "release" => core.release_task(id_arg(args, "id")?).map_err(text)?,
        "delete_task" => core.delete_task(id_arg(args, "id")?, now).map_err(text)?,
        "add_entry" => {
            let input = ManualEntry {
                from: clock(args, "from")?,
                to: clock(args, "to")?,
                minutes: if str_arg(args, "value")?.is_empty() {
                    None
                } else {
                    Some(duration(args, "value")?)
                },
                memo: str_arg(args, "memo")?.to_string(),
            };
            core.add_manual_entry(
                id_arg(args, "id")?,
                date_of(str_arg(args, "date")?)?,
                &input,
                now,
            )
            .map_err(text)?;
        }
        "set_minutes" => {
            let patch = EntryPatch {
                minutes: Some(duration(args, "value")?),
                ..Default::default()
            };
            core.update_entry(id_arg(args, "id")?, &patch)
                .map_err(text)?;
        }
        "complete" => core.complete_task(id_arg(args, "id")?, now).map_err(text)?,
        "log_recurrence" => {
            core.log_recurrence(id_arg(args, "id")?, date_of(str_arg(args, "day")?)?)
                .map_err(text)?;
        }
        "set_times" => {
            let patch = EntryPatch {
                start: Some(clock(args, "start")?),
                end: Some(clock(args, "end")?),
                minutes: None,
            };
            core.update_entry(id_arg(args, "id")?, &patch)
                .map_err(text)?;
        }
        "delete_entry" => core.delete_entry(id_arg(args, "id")?).map_err(text)?,
        "set_total" => {
            let minutes = duration(args, "value")?;
            core.set_day_total(date_of(str_arg(args, "day")?)?, &group_key(args)?, minutes)
                .map_err(text)?;
        }
        "reset_total" => core
            .reset_day_total(date_of(str_arg(args, "day")?)?, &group_key(args)?)
            .map_err(text)?,
        _ => return Err(format!("不明な操作です: {name}")),
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 23)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap()
    }

    fn core() -> Core {
        let mut core = Core::open_in_memory().unwrap();
        core.seed_initial().unwrap();
        core
    }

    fn run(core: &mut Core, name: &str, args: Value) -> Value {
        handle(core, name, &args, now()).unwrap()
    }

    fn add(core: &mut Core, title: &str) {
        let args = json!({"projectId": 1, "title": title, "est": "2h", "importance": 2, "due": "2026-12-24"});
        run(core, "add_task", args);
    }

    #[test]
    fn memo_url_of_task() {
        let mut core = core();
        add(&mut core, "a&b 調");
        assert_eq!(
            run(&mut core, "open_memo", json!({"id": 1})),
            "suzuri://open?key=aibo-dev%3A1&title=a%26b%20%E8%AA%BF&project=%E3%83%90%E3%83%83%E3%83%95%E3%82%A1"
        );
    }

    #[test]
    fn today_screen_flow() {
        let mut core = core();
        add(&mut core, "調査");
        let view = run(&mut core, "today", json!({}));
        assert_eq!(view["list"][0]["planned"], "2h");
        assert_eq!(view["recurrences"][0]["name"], "割込み対応");
        assert_eq!(view["missing"], "7h30m");

        let recur = view["recurrences"][0]["id"].clone();
        run(
            &mut core,
            "log_recurrence",
            json!({"id": recur, "day": "2026-12-23"}),
        );
        let view = run(&mut core, "today", json!({}));
        assert_eq!(view["recurrences"][0]["actual"], "30m");

        let key = view["summary"][0]["key"].clone();
        run(
            &mut core,
            "set_total",
            json!({"day": "2026-12-23", "key": key, "value": "45"}),
        );
        let view = run(&mut core, "today", json!({}));
        assert_eq!(
            (&view["total"], &view["summary"][0]["adjust"]),
            (&json!("45m"), &json!("+15m"))
        );
        run(
            &mut core,
            "reset_total",
            json!({"day": "2026-12-23", "key": key}),
        );
        assert_eq!(run(&mut core, "today", json!({}))["total"], "30m");
    }

    #[test]
    fn timer_and_times() {
        let mut core = core();
        add(&mut core, "調査");
        let id = run(&mut core, "today", json!({}))["list"][0]["id"].clone();
        run(&mut core, "start_task", json!({"id": id}));
        run(&mut core, "set_start", json!({"time": "08:00"}));
        let view = run(&mut core, "today", json!({}));
        assert_eq!(view["running"]["elapsed"], 3600);
        run(&mut core, "stop", json!({}));
        let view = run(&mut core, "today", json!({}));
        let record = view["summary"][0]["records"][0].clone();
        assert_eq!(
            (&record["start"], &record["end"]),
            (&json!("08:00"), &json!("09:00"))
        );
        assert_eq!(
            (&view["list"][0]["planned"], &view["list"][0]["actual"]),
            (&json!("1h"), &json!("1h"))
        );

        let bad = json!({"id": record["id"], "start": "08:00", "end": "07:00"});
        assert_eq!(
            handle(&mut core, "set_times", &bad, now()).unwrap_err(),
            "終了は開始より後の時刻にしてください"
        );
    }

    #[test]
    fn bad_input_changes_nothing() {
        let mut core = core();
        let args = json!({"projectId": 1, "title": "x", "est": "abc", "importance": 2, "due": ""});
        assert_eq!(
            handle(&mut core, "add_task", &args, now()).unwrap_err(),
            DURATION_ERROR
        );
        assert!(core.tasks().unwrap().is_empty());
    }

    #[test]
    fn blank_estimate() {
        let mut core = core();
        let args = json!({"projectId": 1, "title": "未定", "est": " ", "importance": 2, "due": "2026-12-23"});
        run(&mut core, "add_task", args);
        let view = run(&mut core, "tasks", json!({"state": "open"}));
        assert_eq!(
            (
                &view["rows"][0]["est"],
                &view["rows"][0]["status"][0]["text"]
            ),
            (&json!(""), &json!("工数未入力"))
        );
        let today = run(&mut core, "today", json!({}));
        assert_eq!((&today["list"], &today["late"]), (&json!([]), &json!([])));

        let edit = |core: &mut Core, value: &str| {
            let args = json!({"id": 1, "field": "est", "value": value});
            run(core, "update_task", args);
            run(core, "detail", json!({"id": 1}))["est"].clone()
        };
        assert_eq!(edit(&mut core, "1h"), "1h");
        assert_eq!(edit(&mut core, ""), "");
    }

    #[test]
    fn change_project_from_today_list() {
        let mut core = core();
        run(&mut core, "add_project", json!({}));
        let due = json!({"projectId": 1, "title": "調査", "est": "1h", "importance": 2, "due": "2026-12-23"});
        run(&mut core, "add_task", due);
        let b = run(&mut core, "today", json!({}))["projects"][1]["id"].clone();
        let args = json!({"id": 1, "field": "projectId", "value": b.to_string()});
        run(&mut core, "update_task", args);
        let view = run(&mut core, "today", json!({}));
        assert_eq!(view["list"][0]["projectId"], b);
    }

    #[test]
    fn detail_panel_flow() {
        let mut core = core();
        add(&mut core, "調査");
        let edit = |core: &mut Core, field: &str, value: Value| {
            run(
                core,
                "update_task",
                json!({"id": 1, "field": field, "value": value}),
            );
        };
        edit(&mut core, "memo", json!("メモ"));
        edit(&mut core, "ticket", json!(" ABC-123 "));
        edit(&mut core, "pinned", json!(true));
        edit(&mut core, "est", json!("3h"));
        let entry = json!({"id": 1, "date": "2026-12-22", "from": "10:00", "to": "", "value": "90", "memo": "下調べ"});
        run(&mut core, "add_entry", entry);
        let view = run(&mut core, "detail", json!({"id": 1}));
        assert_eq!(view["ticket"], "ABC-123");
        assert_eq!(
            (&view["est"], &view["actual"], &view["over"]),
            (&json!("3h"), &json!("1h30m"), &Value::Null)
        );
        assert_eq!(view["days"][0]["records"][0]["end"], "11:30");

        let record = view["days"][0]["records"][0]["id"].clone();
        run(
            &mut core,
            "set_minutes",
            json!({"id": record, "value": "30"}),
        );
        assert_eq!(
            run(&mut core, "detail", json!({"id": 1}))["days"][0]["total"],
            "30m"
        );

        run(&mut core, "hold", json!({"id": 1}));
        let view = run(&mut core, "detail", json!({"id": 1}));
        assert_eq!((&view["held"], &view["end"]), (&json!(true), &Value::Null));
        run(&mut core, "release", json!({"id": 1}));
        run(&mut core, "complete", json!({"id": 1}));
        edit(&mut core, "doneDate", json!("2026-12-22"));
        assert_eq!(
            run(&mut core, "detail", json!({"id": 1}))["doneDate"],
            "2026-12-22"
        );
        run(&mut core, "reopen", json!({"id": 1}));
        run(&mut core, "delete_task", json!({"id": 1}));
        assert_eq!(run(&mut core, "detail", json!({"id": 1})), Value::Null);
    }

    #[test]
    fn task_list_filters() {
        let mut core = core();
        for title in ["一", "二", "三"] {
            add(&mut core, title);
        }
        run(&mut core, "hold", json!({"id": 1}));
        run(&mut core, "complete", json!({"id": 2}));
        let open = run(&mut core, "tasks", json!({"state": "open"}));
        assert_eq!(
            (&open["rows"][0]["title"], &open["rows"][0]["rank"]),
            (&json!("三"), &json!(1))
        );
        assert_eq!(
            (&open["held"][0]["title"], &open["held"][0]["status"]),
            (&json!("一"), &Value::Null)
        );

        let done = run(&mut core, "tasks", json!({"state": "done"}));
        assert_eq!(
            (&done["from"], &done["to"]),
            (&json!("2026-12-01"), &json!("2026-12-23"))
        );
        assert_eq!(
            (&done["rows"][0]["title"], &done["estTotal"]),
            (&json!("二"), &json!("2h"))
        );
        let last = run(
            &mut core,
            "tasks",
            json!({"state": "done", "from": "2026-11-01", "to": "2026-11-30"}),
        );
        assert_eq!(last["rows"], json!([]));
        let every = run(
            &mut core,
            "tasks",
            json!({"state": "done", "from": "", "to": ""}),
        );
        assert_eq!(every["rows"].as_array().map(Vec::len), Some(1));
        let other = run(
            &mut core,
            "tasks",
            json!({"state": "open", "projectId": 99}),
        );
        assert_eq!((&other["rows"], &other["held"]), (&json!([]), &json!([])));
    }

    #[test]
    fn plan_shows_selected_weeks() {
        let mut core = core();
        add(&mut core, "調査");
        let view = run(&mut core, "plan", json!({}));
        assert_eq!(view["days"].as_array().map(Vec::len), Some(14));
        for (weeks, days) in [(1, 7), (2, 14), (3, 21), (4, 28), (0, 7), (9, 28)] {
            let view = run(&mut core, "plan", json!({"weeks": weeks}));
            assert_eq!(view["days"].as_array().map(Vec::len), Some(days), "{weeks}");
            assert_eq!(
                view["rows"][0]["cells"].as_array().map(Vec::len),
                Some(days)
            );
        }
        assert_eq!(
            (&view["days"][0]["month"], &view["days"][0]["week"]),
            (&json!(12), &json!("水"))
        );
        assert_eq!(view["days"][3]["off"], true); // 12/26(土)
        let row = &view["rows"][0];
        assert_eq!(
            (&row["rank"], &row["cells"][0]["time"]),
            (&json!(1), &json!("2h"))
        );
        assert_eq!(row["cells"][1]["due"], true);
    }

    #[test]
    fn plan_filters_by_project() {
        let mut core = core();
        add(&mut core, "調査");
        run(&mut core, "add_project", json!({}));
        let args =
            json!({"projectId": 2, "title": "実装", "est": "8h", "importance": 2, "due": ""});
        run(&mut core, "add_task", args);

        let all = run(&mut core, "plan", json!({"projectId": null}));
        assert_eq!(all["rows"].as_array().map(Vec::len), Some(2));
        assert_eq!(all["options"].as_array().map(Vec::len), Some(2));

        // 順位と割当は、絞り込んでも全体で計算したまま
        let one = run(&mut core, "plan", json!({"projectId": 2}));
        assert_eq!(one["projectId"], 2);
        assert_eq!(one["rows"], json!([all["rows"][1]]));
        assert_eq!(one["rows"][0]["rank"], 2);

        let none = run(&mut core, "plan", json!({"projectId": 99}));
        assert_eq!(none["rows"], json!([]));
    }

    #[test]
    fn report_table_and_breakdown() {
        let mut core = core();
        add(&mut core, "調査");
        let entry =
            json!({"id": 1, "date": "2026-12-22", "from": "", "to": "", "value": "90", "memo": ""});
        run(&mut core, "add_entry", entry);
        let cell = json!({"cell": {"projectId": 1, "date": "2026-12-22"}});
        let view = run(&mut core, "report", cell.clone());
        assert_eq!(
            (&view["month"], &view["prevMonth"], &view["nextMonth"]),
            (&json!("2026-12"), &json!("2026-11"), &json!("2027-01"))
        );
        let column = view["days"]
            .as_array()
            .unwrap()
            .iter()
            .position(|d| d["date"] == "2026-12-22")
            .unwrap();
        assert_eq!(
            (
                &view["rows"][0]["cells"][column],
                &view["days"][column]["short"]
            ),
            (&json!("1h30m"), &json!(true))
        );
        assert_eq!(
            (
                &view["selected"]["groups"][0]["count"],
                &view["selected"]["records"][0]["content"]
            ),
            (&json!(1), &json!("調査"))
        );

        assert_eq!(
            run(&mut core, "report", json!({"month": "2026-11"}))["total"],
            "0h"
        );
    }

    /// 画面確認用のデータを書き出す（AIBO_DUMP を指定したときだけ）
    #[test]
    fn dump_sample_view() {
        let Some(path) = std::env::var_os("AIBO_DUMP") else {
            return;
        };
        let mut core = core();
        add(&mut core, "API設計書のレビュー指摘対応");
        add(&mut core, "認証まわりの実装 <b>&\"");
        run(
            &mut core,
            "log_recurrence",
            json!({"id": 1, "day": "2026-12-23"}),
        );
        run(&mut core, "start_task", json!({"id": 1}));
        run(&mut core, "set_start", json!({"time": "08:00"}));
        run(&mut core, "stop", json!({}));
        run(&mut core, "start_task", json!({"id": 2}));
        run(
            &mut core,
            "update_task",
            json!({"id": 1, "field": "ticket", "value": "ABC-123"}),
        );
        for title in ["<i>保留の件</i>", "完了した件"] {
            add(&mut core, title);
        }
        run(&mut core, "hold", json!({"id": 3}));
        run(&mut core, "complete", json!({"id": 4}));
        run(&mut core, "add_project", json!({}));
        run(&mut core, "add_project", json!({}));
        run(&mut core, "archive_project", json!({"id": 3}));
        run(
            &mut core,
            "add_exception",
            json!({"from": "2026-12-24", "to": "", "type": "hourly", "value": "2h"}),
        );
        let dump = json!({
            "today": run(&mut core, "today", json!({})),
            "detail": run(&mut core, "detail", json!({"id": 1})),
            "open": run(&mut core, "tasks", json!({"state": "open"})),
            "done": run(&mut core, "tasks", json!({"state": "done"})),
            "plan": run(&mut core, "plan", json!({})),
            "report": run(&mut core, "report", json!({})),
            "reportCell": run(&mut core, "report", json!({"cell": {"projectId": 1, "date": "2026-12-23"}})),
            "settings": run(&mut core, "settings", json!({"from": null, "to": ""})),
            "bulk": ({ run(&mut core, "bulk_edit", json!({"edits": [{"id": 1, "field": "due", "value": "2026-12-23"}]})); run(&mut core, "bulk", json!({"state": "open", "keep": null})) }),
        });
        std::fs::write(path, dump.to_string()).unwrap();
    }
}
