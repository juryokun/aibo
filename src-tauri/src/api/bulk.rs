//! 一括編集画面。変更は aibo-core の下書きに持つ。

use super::{
    date_of, done_range, frame, id_arg, merge, project_options, show_estimate, str_arg, text, Res,
};
use aibo_core::format::{parse_duration, Unit, DURATION_ERROR};
use aibo_core::{Core, DraftEdit, NewTask, StartType, Task};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use serde_json::{json, Value};
use std::collections::HashMap;

fn importance_of(label: &str) -> Option<i64> {
    match label {
        "高" => Some(3),
        "中" => Some(2),
        "低" => Some(1),
        _ => None,
    }
}

fn forecast(
    deleted: bool,
    original: Option<&Task>,
    t: &Task,
    plan: &aibo_core::Schedule,
) -> Vec<Value> {
    let one = |text: &str, tone: &str| vec![json!({"text": text, "tone": tone})];
    let was_done = original.is_some_and(Task::is_done);
    if deleted {
        return one("削除予定", "bad");
    }
    match (was_done, t.is_done()) {
        (false, true) => return one("完了予定", "ok"),
        (true, false) => return one("未完了に戻す予定", "warn"),
        (true, true) => return one("完了", "ok"),
        _ => {}
    }
    match plan.plans.get(&t.id) {
        Some(p) => {
            let mut list = Vec::new();
            if let Some(end) = p.end {
                list.push(json!({"text": super::label_date(end), "tone": ""}));
            }
            list.extend(super::status_json(plan, t));
            list
        }
        None => one("保留（再開日未定）", "sub"),
    }
}

fn view(core: &Core, args: &Value, now: NaiveDateTime) -> Res<Value> {
    let today = now.date();
    let projects = core.projects().map_err(text)?;
    let originals = core.tasks().map_err(text)?;
    let draft = core.get_draft().map_err(text)?;
    let preview = core.preview_draft(today).map_err(text)?;
    let done_tab = args["state"] == "done";
    let project = args["projectId"].as_i64();
    let late_only = !done_tab && args["lateOnly"].as_bool().unwrap_or(false);
    let sort = args["sort"].as_str().unwrap_or("");
    let (from, to) = done_range(args, today)?;

    let by_id: HashMap<i64, &Task> = originals.iter().map(|t| (t.id, t)).collect();
    // 削除予定の行も、取り消せるように残す
    let mut all: Vec<Task> = originals
        .iter()
        .map(|t| {
            draft
                .changes
                .get(&t.id)
                .map_or_else(|| t.clone(), |c| c.applied_to(t, today))
        })
        .collect();
    all.extend(draft.added.iter().map(|a| a.to_task()));

    // どちらのタブに出すかは、適用前の状態で決める
    let matches = |t: &Task| {
        let in_tab = match by_id.get(&t.id) {
            Some(o) => match o.done_date {
                Some(d) => done_tab && from.is_none_or(|f| d >= f) && to.is_none_or(|e| d <= e),
                None => !done_tab,
            },
            None => !done_tab,
        };
        in_tab
            && project.is_none_or(|p| t.project_id == p)
            && (!late_only || preview.late.contains(&t.id))
    };

    let rank: HashMap<i64, usize> = core
        .ordered_tasks(today)
        .map_err(text)?
        .iter()
        .enumerate()
        .map(|(i, t)| (t.id, i))
        .collect();
    let position: HashMap<i64, i64> = projects.iter().map(|p| (p.id, p.position)).collect();
    let mut candidates: Vec<&Task> = all.iter().filter(|t| matches(t)).collect();
    candidates.sort_by_key(|t| {
        (
            rank.get(&t.id).copied().unwrap_or(usize::MAX),
            t.id < 0,
            t.id.abs(),
        )
    });
    let far = NaiveDate::MAX;
    match sort {
        "title" => candidates.sort_by(|a, b| a.title.cmp(&b.title)),
        "projectId" => candidates.sort_by_key(|t| position.get(&t.project_id).copied()),
        "importance" => candidates.sort_by_key(|t| -t.importance),
        "due" => candidates.sort_by_key(|t| t.due.unwrap_or(far)),
        "startDate" => candidates.sort_by_key(|t| t.start_date.unwrap_or(far)),
        "est" => candidates.sort_by_key(|t| -t.est_min),
        "pinned" => candidates.sort_by_key(|t| !t.pinned),
        "held" => candidates.sort_by_key(|t| !t.held),
        "doneDate" => candidates.sort_by_key(|t| std::cmp::Reverse(t.done_date)),
        _ if done_tab => candidates.sort_by_key(|t| std::cmp::Reverse(t.done_date)),
        _ => {}
    }

    // 入力中は並びを変えない。前回の並びを保ち、新しい行だけ後ろに足す。
    let shown: Vec<&Task> = match args["keep"].as_array() {
        Some(keep) => {
            let ids: Vec<i64> = keep.iter().filter_map(Value::as_i64).collect();
            let mut rows: Vec<&Task> = ids
                .iter()
                .filter_map(|id| all.iter().find(|t| t.id == *id))
                .collect();
            rows.extend(candidates.into_iter().filter(|t| !ids.contains(&t.id)));
            rows
        }
        None => candidates,
    };

    let date = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();
    let rows: Vec<Value> = shown
        .iter()
        .map(|t| {
            let original = by_id.get(&t.id).copied();
            let changed: Vec<&str> = match (original, draft.changes.get(&t.id)) {
                (Some(o), Some(_)) => [
                    ("title", o.title != t.title),
                    ("projectId", o.project_id != t.project_id),
                    ("importance", o.importance != t.importance),
                    ("due", o.due != t.due),
                    (
                        "startDate",
                        o.start_date != t.start_date || o.start_type != t.start_type,
                    ),
                    ("est", o.est_min != t.est_min),
                    ("pinned", o.pinned != t.pinned),
                    ("held", o.held != t.held),
                    ("doneDate", o.done_date != t.done_date),
                ]
                .iter()
                .filter(|(_, differs)| *differs)
                .map(|(name, _)| *name)
                .collect(),
                _ => Vec::new(),
            };
            let deleted = draft.deleted.contains(&t.id);
            json!({
                "id": t.id,
                "title": t.title,
                "projectId": t.project_id,
                "importance": t.importance,
                "due": date(t.due),
                "startDate": date(t.start_date),
                "startType": if t.start_type == StartType::On { "on" } else { "after" },
                "est": show_estimate(t.est_min),
                "pinned": t.pinned,
                "held": t.held,
                "doneDate": date(t.done_date),
                "isNew": original.is_none(),
                "gone": deleted || (!done_tab && t.is_done()),
                "changed": changed,
                "forecast": forecast(deleted, original, t, &preview.schedule),
            })
        })
        .collect();

    let screen = json!({
        "state": if done_tab { "done" } else { "open" },
        "projectId": project,
        "from": date(from),
        "to": date(to),
        "options": project_options(&projects, &originals),
        "allProjects": projects.iter().map(|p| json!({"id": p.id, "name": p.name, "active": p.active})).collect::<Vec<_>>(),
        "lateOnly": late_only,
        "sort": sort,
        "rows": rows,
        "lateNow": preview.late_now,
        "lateAfter": preview.late.len(),
    });
    Ok(merge(frame(core, &projects, now)?, screen))
}

fn edit_of(field: &str, value: &Value) -> Res<DraftEdit> {
    let string = || value.as_str().ok_or_else(|| "指定が不正です".to_string());
    let flag = || value.as_bool().ok_or_else(|| "指定が不正です".to_string());
    let number = || {
        string()?
            .parse::<i64>()
            .map_err(|_| "指定が不正です".to_string())
    };
    let date = || match string()? {
        "" => Ok(None),
        s => date_of(s).map(Some),
    };
    // 空欄は未入力（0）
    let minutes = || match string()?.trim() {
        "" => Ok(0),
        s => parse_duration(s, Unit::Hours).ok_or_else(|| DURATION_ERROR.to_string()),
    };
    Ok(match field {
        "title" => DraftEdit::Title(string()?.to_string()),
        "projectId" => DraftEdit::Project(number()?),
        "importance" => DraftEdit::Importance(number()?),
        "due" => DraftEdit::Due(date()?),
        "startDate" => DraftEdit::StartDate(date()?),
        "startType" => DraftEdit::StartType(if string()? == "on" {
            StartType::On
        } else {
            StartType::After
        }),
        "est" => DraftEdit::Est(minutes()?),
        "pinned" => DraftEdit::Pinned(flag()?),
        "held" => DraftEdit::Held(flag()?),
        "done" => DraftEdit::Done(flag()?),
        "doneDate" => DraftEdit::DoneDate(date()?.ok_or("完了日を入力してください")?),
        "delete" => DraftEdit::Delete,
        "revert" => DraftEdit::Revert,
        other => return Err(format!("不明な項目です: {other}")),
    })
}

/// 追加先。絞り込み中のプロジェクト、なければ先頭。
fn default_project(core: &Core, args: &Value) -> Res<i64> {
    let projects = core.projects().map_err(text)?;
    let chosen = args["projectId"].as_i64();
    projects
        .iter()
        .find(|p| p.active && Some(p.id) == chosen)
        .or_else(|| projects.iter().find(|p| p.active))
        .map(|p| p.id)
        .ok_or_else(|| "使用中のプロジェクトがありません".to_string())
}

/// タブ区切り: タスク名 / プロジェクト名 / 期限 / 予定工数 / 重要度
fn paste(core: &mut Core, args: &Value) -> Res<Value> {
    let projects = core.projects().map_err(text)?;
    let fallback = default_project(core, args)?;
    let (mut added, mut unread) = (0, 0);
    for line in str_arg(args, "text")?.lines() {
        let mut columns = line.split('\t').map(str::trim);
        let mut next = || columns.next().unwrap_or("");
        let (title, project, due, est, importance) = (next(), next(), next(), next(), next());
        if title.is_empty() {
            continue;
        }
        let project_id = projects
            .iter()
            .find(|p| p.active && p.name == project)
            .map(|p| p.id);
        let due_date = NaiveDate::parse_from_str(&due.replace('/', "-"), "%Y-%m-%d").ok();
        let minutes = parse_duration(est, Unit::Hours).filter(|&m| m > 0);
        let rank = importance_of(importance);
        let bad = (!project.is_empty() && project_id.is_none())
            || (!due.is_empty() && due_date.is_none())
            || (!est.is_empty() && minutes.is_none())
            || (!importance.is_empty() && rank.is_none());
        core.add_draft_task(&NewTask {
            project_id: project_id.unwrap_or(fallback),
            title: title.to_string(),
            // 空欄は未入力、読めない値は既定の 2h
            est_min: minutes.or_else(|| (!est.is_empty()).then_some(120)),
            importance: rank.unwrap_or(2),
            due: due_date,
        })
        .map_err(text)?;
        added += 1;
        unread += usize::from(bad);
    }
    let note = match (added, unread) {
        (0, _) => "貼り付ける行がありません".to_string(),
        (n, 0) => format!("{n}件を下書きに追加しました"),
        (n, bad) => {
            format!("{n}件を下書きに追加しました（{bad}件は読み取れない項目を既定値にしました）")
        }
    };
    Ok(json!(note))
}

fn run(core: &mut Core, name: &str, args: &Value, now: NaiveDateTime) -> Res<Value> {
    match name {
        "bulk" => return view(core, args, now),
        "bulk_edit" => {
            let edits = args["edits"]
                .as_array()
                .ok_or("引数がありません: edits")?
                .iter()
                .map(|e| {
                    Ok((
                        id_arg(e, "id")?,
                        edit_of(str_arg(e, "field")?, &e["value"])?,
                    ))
                })
                .collect::<Res<Vec<_>>>()?;
            core.edit_draft(&edits).map_err(text)?;
        }
        // 期限がある行だけ、n日ずらす
        "bulk_shift" => {
            let days: i64 = str_arg(args, "days")?
                .trim()
                .parse()
                .map_err(|_| "日数は整数で入力してください")?;
            if days.abs() > 3650 {
                return Err("日数が大きすぎます".into());
            }
            let ids: Vec<i64> = args["ids"]
                .as_array()
                .ok_or("引数がありません: ids")?
                .iter()
                .filter_map(Value::as_i64)
                .collect();
            let edits: Vec<(i64, DraftEdit)> = core
                .draft_tasks(now.date())
                .map_err(text)?
                .iter()
                .filter(|t| ids.contains(&t.id))
                .filter_map(|t| {
                    t.due
                        .map(|d| (t.id, DraftEdit::Due(Some(d + Duration::days(days)))))
                })
                .collect();
            core.edit_draft(&edits).map_err(text)?;
        }
        "bulk_add" => {
            let new = NewTask {
                project_id: default_project(core, args)?,
                title: str_arg(args, "title")?.to_string(),
                est_min: Some(120),
                importance: 2,
                due: None,
            };
            core.add_draft_task(&new).map_err(text)?;
        }
        "bulk_paste" => return paste(core, args),
        "bulk_apply" => core.apply_draft(now).map_err(text)?,
        "bulk_discard" => core.discard_draft().map_err(text)?,
        _ => return Err(format!("不明な操作です: {name}")),
    }
    Ok(Value::Null)
}

/// 一括編集の操作でなければ None
pub fn handle(core: &mut Core, name: &str, args: &Value, now: NaiveDateTime) -> Option<Res<Value>> {
    (name == "bulk" || name.starts_with("bulk_")).then(|| run(core, name, args, now))
}

#[cfg(test)]
mod tests {
    use super::super::handle;
    use super::*;
    use aibo_core::ProjectInput;

    fn now() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 23)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap()
    }

    /// プロジェクト A(1), B(2)
    fn core() -> Core {
        let mut core = Core::open_in_memory().unwrap();
        for name in ["A", "B"] {
            let input = ProjectInput {
                name: name.into(),
                code: String::new(),
                color: "#000000".into(),
            };
            core.save_project(None, &input).unwrap();
        }
        core
    }

    fn run(core: &mut Core, name: &str, args: Value) -> Value {
        handle(core, name, &args, now()).unwrap()
    }

    fn open(core: &mut Core, keep: Value) -> Value {
        run(
            core,
            "bulk",
            json!({"state": "open", "from": null, "to": null, "keep": keep}),
        )
    }

    #[test]
    fn blk_05_and_06_paste() {
        let mut core = core();
        let note = run(
            &mut core,
            "bulk_paste",
            json!({"text": "資料\tB\t2027/1/15\t3h\t高\n\n"}),
        );
        assert_eq!(note, "1件を下書きに追加しました");
        let note = run(&mut core, "bulk_paste", json!({"text": "資料\t不明"}));
        assert_eq!(
            note,
            "1件を下書きに追加しました（1件は読み取れない項目を既定値にしました）"
        );
        let rows = open(&mut core, Value::Null)["rows"].clone();
        let pick = |i: usize| {
            let r = &rows[i];
            json!([r["projectId"], r["due"], r["est"], r["importance"]])
        };
        assert_eq!(pick(0), json!([2, "2027-01-15", "3h", 3]));
        assert_eq!(pick(1), json!([1, "", "", 2]));
        run(&mut core, "bulk_paste", json!({"text": "空欄\tA"}));
        assert_eq!(open(&mut core, Value::Null)["rows"][2]["est"], "");
        assert!(core.tasks().unwrap().is_empty());
    }

    #[test]
    fn rows_stay_in_place_and_marks_changes() {
        let mut core = core();
        for (title, due) in [("一", "2026-12-28"), ("二", "2026-12-29")] {
            let args =
                json!({"projectId": 1, "title": title, "est": "2h", "importance": 2, "due": due});
            run(&mut core, "add_task", args);
        }
        let view = open(&mut core, Value::Null);
        assert_eq!(
            (&view["rows"][0]["title"], &view["draftCount"]),
            (&json!("一"), &json!(0))
        );

        run(
            &mut core,
            "bulk_edit",
            json!({"edits": [{"id": 2, "field": "due", "value": "2026-12-23"}]}),
        );
        run(
            &mut core,
            "bulk_add",
            json!({"title": "三", "projectId": 2}),
        );
        let view = open(&mut core, json!([1, 2]));
        let titles: Vec<&Value> = view["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| &r["title"])
            .collect();
        assert_eq!(titles, ["一", "二", "三"]);
        assert_eq!(
            (&view["rows"][1]["changed"], &view["draftCount"]),
            (&json!(["due"]), &json!(2))
        );

        run(
            &mut core,
            "bulk_shift",
            json!({"ids": [1, 2, -1], "days": "7"}),
        );
        let view = open(&mut core, Value::Null);
        let dues = [&view["rows"][0]["due"], &view["rows"][1]["due"]];
        assert_eq!(dues, ["2027-01-04", "2026-12-30"]);
        run(&mut core, "bulk_apply", json!({}));
        assert_eq!(core.tasks().unwrap().len(), 3);
        assert_eq!(open(&mut core, Value::Null)["draftCount"], 0);
    }
}
