//! 設定画面（プロジェクト、定例、ルール、稼働条件、休日・勤務の例外）

use super::{
    date_of, duration, duration_value, frame, id_arg, label_date, merge, str_arg, text, Res,
};
use aibo_core::format::format_duration;
use aibo_core::{Core, Cycle, DayType, Project, ProjectInput, RecurrenceInput, Rule};
use chrono::{Datelike, Months, NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

fn rule_label(key: &str) -> &str {
    match key {
        "pin" => "ピン留めを最優先",
        "urgent" => "期限が近いもの（N営業日以内）を優先",
        "imp" => "重要度が高い順",
        "due" => "期限が早い順",
        "proj" => "プロジェクトの優先順",
        "wip" => "着手済みを優先",
        "small" => "残工数が小さい順",
        other => other,
    }
}

fn day_type(s: &str) -> DayType {
    match s {
        "half" => DayType::Half,
        "hourly" => DayType::Hourly,
        "work" => DayType::Work,
        _ => DayType::Off,
    }
}

fn type_key(t: DayType) -> &'static str {
    match t {
        DayType::Off => "off",
        DayType::Half => "half",
        DayType::Hourly => "hourly",
        DayType::Work => "work",
    }
}

fn input_of(p: &Project) -> ProjectInput {
    ProjectInput {
        name: p.name.clone(),
        code: p.code.clone(),
        color: p.color.clone(),
    }
}

/// `from` は null なら先月1日、空文字なら指定なし。`to` は空文字で指定なし。
fn view(core: &Core, args: &Value, now: NaiveDateTime) -> Res<Value> {
    let today = now.date();
    let projects = core.projects().map_err(text)?;
    let settings = core.settings().map_err(text)?;

    let recent = today
        .with_day(1)
        .and_then(|d| d.checked_sub_months(Months::new(1)))
        .unwrap_or(today);
    let bound = |key: &str, default: Option<NaiveDate>| -> Res<Option<NaiveDate>> {
        match args[key].as_str() {
            None => Ok(default),
            Some("") => Ok(None),
            Some(s) => date_of(s).map(Some),
        }
    };
    let from = bound("from", Some(recent))?;
    let to = bound("to", None)?;

    let all = core.exceptions().map_err(text)?;
    let exceptions: Vec<Value> = all
        .iter()
        .filter(|x| from.is_none_or(|f| x.date >= f) && to.is_none_or(|t| x.date <= t))
        .map(|x| {
            json!({
                "date": x.date.to_string(),
                "label": format!("{}/{}", x.date.year(), label_date(x.date)),
                "type": type_key(x.day_type),
                "leave": (x.day_type == DayType::Hourly)
                    .then(|| format_duration((settings.work_min - x.work_min).max(0))),
                "hours": format_duration(x.work_min),
            })
        })
        .collect();

    let rules: Vec<Value> = core
        .rules()
        .map_err(text)?
        .iter()
        .map(|r| json!({"key": r.key, "label": rule_label(&r.key), "enabled": r.enabled}))
        .collect();

    let recurrences: Vec<Value> = core
        .recurrences()
        .map_err(text)?
        .iter()
        .map(|r| {
            let (cycle, arg) = match r.cycle {
                Cycle::Daily => ("daily", 0),
                Cycle::Weekly(_) => ("weekly", 0),
                Cycle::Monthly(n) => ("monthly", n),
            };
            json!({
                "id": r.id,
                "name": r.name,
                "projectId": r.project_id,
                "minutes": format_duration(r.minutes),
                "cycle": cycle,
                "arg": arg,
                "weekdays": r.cycle.weekdays(),
            })
        })
        .collect();

    let row = |p: &Project| json!({"id": p.id, "name": p.name, "code": p.code, "color": p.color});
    let (first, last) = (
        NaiveDate::from_ymd_opt(1, 1, 1),
        NaiveDate::from_ymd_opt(9999, 12, 31),
    );
    let entries = core
        .entries_between(first.unwrap_or(today), last.unwrap_or(today))
        .map_err(text)?;
    let archived: Vec<Value> = core
        .listed_archived_projects(today)
        .map_err(text)?
        .iter()
        .map(|p| {
            let mut value = row(p);
            let actual: i64 = entries
                .iter()
                .filter(|e| e.project_id == p.id)
                .map(|e| e.minutes)
                .sum();
            value["actual"] = json!(format_duration(actual));
            value
        })
        .collect();

    let shown = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();
    let screen = json!({
        "rules": rules,
        "work": format_duration(settings.work_min),
        "urgentDays": settings.urgent_days,
        "from": shown(from),
        "to": shown(to),
        "exceptions": exceptions,
        "exceptionTotal": all.len(),
        "recurrences": recurrences,
        "active": projects.iter().filter(|p| p.active).map(row).collect::<Vec<_>>(),
        "archived": archived,
    });
    Ok(merge(frame(core, &projects, now)?, screen))
}

/// 設定画面の操作でなければ None
pub fn handle(core: &mut Core, name: &str, args: &Value, now: NaiveDateTime) -> Option<Res<Value>> {
    const NAMES: [&str; 17] = [
        "settings",
        "save_rules",
        "set_work",
        "set_urgent",
        "add_exception",
        "set_exception_type",
        "set_exception_hours",
        "delete_exception",
        "add_recurrence",
        "update_recurrence",
        "delete_recurrence",
        "add_project",
        "update_project",
        "move_project_up",
        "archive_project",
        "restore_project",
        "delete_project",
    ];
    NAMES.contains(&name).then(|| run(core, name, args, now))
}

fn run(core: &mut Core, name: &str, args: &Value, now: NaiveDateTime) -> Res<Value> {
    match name {
        "settings" => return view(core, args, now),
        "save_rules" => {
            let rules = args["rules"]
                .as_array()
                .ok_or("引数がありません: rules")?
                .iter()
                .map(|r| {
                    Ok(Rule {
                        key: str_arg(r, "key")?.to_string(),
                        enabled: r["enabled"].as_bool().ok_or("指定が不正です")?,
                    })
                })
                .collect::<Res<Vec<_>>>()?;
            core.save_rules(&rules).map_err(text)?;
        }
        "set_work" | "set_urgent" => {
            let mut settings = core.settings().map_err(text)?;
            if name == "set_work" {
                settings.work_min = duration_value(args)?;
            } else {
                settings.urgent_days = str_arg(args, "value")?
                    .trim()
                    .parse()
                    .map_err(|_| "営業日数は0以上の整数で入力してください")?;
            }
            core.save_settings(&settings).map_err(text)?;
        }
        "add_exception" => {
            let from = date_of(str_arg(args, "from")?)?;
            let to = match str_arg(args, "to")? {
                "" => from,
                s => date_of(s)?,
            };
            let input = match str_arg(args, "value")? {
                "" => None,
                _ => Some(duration_value(args)?),
            };
            core.set_exceptions(from, to, day_type(str_arg(args, "type")?), input)
                .map_err(text)?;
        }
        "set_exception_type" => {
            let date = date_of(str_arg(args, "date")?)?;
            core.set_exception_type(date, day_type(str_arg(args, "type")?))
                .map_err(text)?;
        }
        "set_exception_hours" => {
            let date = date_of(str_arg(args, "date")?)?;
            let input = duration_value(args)?;
            let minutes = if str_arg(args, "kind")? == "leave" {
                core.settings().map_err(text)?.work_min - input
            } else {
                input
            };
            core.set_exception_minutes(date, minutes).map_err(text)?;
        }
        "delete_exception" => core
            .delete_exception(date_of(str_arg(args, "date")?)?)
            .map_err(text)?,
        "add_recurrence" => {
            let projects = core.projects().map_err(text)?;
            let buffer = core.settings().map_err(text)?.buffer_project_id;
            let project = projects
                .iter()
                .find(|p| p.active && Some(p.id) == buffer)
                .or_else(|| projects.iter().find(|p| p.active))
                .ok_or("使用中のプロジェクトがありません")?;
            let input = RecurrenceInput {
                name: "新しい定例".into(),
                project_id: project.id,
                minutes: 30,
                cycle: Cycle::weekly(&[1]),
            };
            core.save_recurrence(None, &input).map_err(text)?;
        }
        "update_recurrence" => {
            let r = core.recurrence(id_arg(args, "id")?).map_err(text)?;
            let mut input = RecurrenceInput {
                name: r.name,
                project_id: r.project_id,
                minutes: r.minutes,
                cycle: r.cycle,
            };
            let value = str_arg(args, "value")?;
            let number = || {
                value
                    .parse::<u32>()
                    .map_err(|_| "数値を入力してください".to_string())
            };
            match str_arg(args, "field")? {
                "name" => input.name = value.to_string(),
                "projectId" => input.project_id = i64::from(number()?),
                "minutes" => input.minutes = duration(args, "value")?,
                // 繰り返しを変えると、曜日は月曜、日は1になる
                "cycle" => {
                    input.cycle = match value {
                        "daily" => Cycle::Daily,
                        "weekly" => Cycle::weekly(&[1]),
                        _ => Cycle::Monthly(1),
                    }
                }
                // 押した曜日の指定を入れ替える
                "weekday" => {
                    let day = number()?;
                    if let (Cycle::Weekly(mask), 1..=5) = (input.cycle, day) {
                        input.cycle = Cycle::Weekly(mask ^ (1 << (day - 1)));
                    }
                }
                "arg" => {
                    input.cycle = match input.cycle {
                        Cycle::Monthly(_) => Cycle::Monthly(number()?),
                        other => other,
                    }
                }
                other => return Err(format!("不明な項目です: {other}")),
            }
            core.save_recurrence(Some(r.id), &input).map_err(text)?;
        }
        "delete_recurrence" => core.delete_recurrence(id_arg(args, "id")?).map_err(text)?,
        "add_project" => {
            let input = ProjectInput {
                name: "新規プロジェクト".into(),
                code: String::new(),
                color: "#d65d0e".into(),
            };
            core.save_project(None, &input).map_err(text)?;
        }
        "update_project" => {
            let project = core.project(id_arg(args, "id")?).map_err(text)?;
            let mut input = input_of(&project);
            let value = str_arg(args, "value")?.to_string();
            match str_arg(args, "field")? {
                "name" => input.name = value,
                "code" => input.code = value,
                "color" => input.color = value,
                other => return Err(format!("不明な項目です: {other}")),
            }
            core.save_project(Some(project.id), &input).map_err(text)?;
        }
        "move_project_up" => core.move_project_up(id_arg(args, "id")?).map_err(text)?,
        "archive_project" => core
            .archive_project(id_arg(args, "id")?, now.date())
            .map_err(text)?,
        "restore_project" => core.restore_project(id_arg(args, "id")?).map_err(text)?,
        "delete_project" => core.delete_project(id_arg(args, "id")?).map_err(text)?,
        _ => return Err(format!("不明な操作です: {name}")),
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::super::handle;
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

    #[test]
    fn projects_add_edit_order_archive() {
        let mut core = core();
        run(&mut core, "add_project", json!({}));
        run(
            &mut core,
            "update_project",
            json!({"id": 2, "field": "name", "value": "開発"}),
        );
        run(&mut core, "move_project_up", json!({"id": 2}));
        let view = run(&mut core, "settings", json!({"from": null, "to": ""}));
        assert_eq!(
            (&view["active"][0]["name"], &view["active"][0]["color"]),
            (&json!("開発"), &json!("#d65d0e"))
        );

        run(&mut core, "archive_project", json!({"id": 2}));
        let view = run(&mut core, "settings", json!({"from": null, "to": ""}));
        assert_eq!(
            (&view["archived"][0]["name"], &view["archived"][0]["actual"]),
            (&json!("開発"), &json!("0h"))
        );
        run(&mut core, "restore_project", json!({"id": 2}));
        run(&mut core, "add_project", json!({}));
        run(&mut core, "delete_project", json!({"id": 3}));
        let view = run(&mut core, "settings", json!({"from": null, "to": ""}));
        assert_eq!(view["active"].as_array().map(Vec::len), Some(2));
        let empty = json!({"id": 2, "field": "name", "value": " "});
        assert!(handle(&mut core, "update_project", &empty, now()).is_err());
    }

    #[test]
    fn recurrences_rules_and_work_time() {
        let mut core = core();
        run(&mut core, "add_recurrence", json!({}));
        let update = |core: &mut Core, field: &str, value: &str| {
            run(
                core,
                "update_recurrence",
                json!({"id": 2, "field": field, "value": value}),
            );
        };
        update(&mut core, "cycle", "weekly");
        update(&mut core, "weekday", "3");
        let view = run(&mut core, "settings", json!({"from": null, "to": ""}));
        assert_eq!(view["recurrences"][1]["weekdays"], json!([1, 3]));
        update(&mut core, "weekday", "1");
        let last = json!({"id": 2, "field": "weekday", "value": "3"});
        assert!(handle(&mut core, "update_recurrence", &last, now()).is_err());

        update(&mut core, "cycle", "monthly");
        update(&mut core, "arg", "26");
        update(&mut core, "minutes", "45");
        let view = run(&mut core, "settings", json!({"from": null, "to": ""}));
        let r = &view["recurrences"][1];
        assert_eq!(
            (&r["cycle"], &r["arg"], &r["minutes"]),
            (&json!("monthly"), &json!(26), &json!("45m"))
        );
        run(&mut core, "delete_recurrence", json!({"id": 2}));

        let mut rules: Vec<Value> = view["rules"].as_array().unwrap().clone();
        rules.swap(0, 1);
        run(&mut core, "save_rules", json!({"rules": rules}));
        run(&mut core, "set_work", json!({"value": "8h"}));
        run(&mut core, "set_urgent", json!({"value": "5"}));
        let view = run(&mut core, "settings", json!({"from": null, "to": ""}));
        assert_eq!(
            (&view["rules"][0]["key"], &view["work"], &view["urgentDays"]),
            (&json!("urgent"), &json!("8h"), &json!(5))
        );
        assert!(handle(&mut core, "set_work", &json!({"value": "0"}), now()).is_err());
    }

    #[test]
    fn exceptions_add_edit_filter() {
        let mut core = core();
        let add = |core: &mut Core, date: &str, kind: &str, value: &str| {
            run(
                core,
                "add_exception",
                json!({"from": date, "to": "", "type": kind, "value": value}),
            );
        };
        add(&mut core, "2026-10-01", "off", "");
        add(&mut core, "2026-12-24", "hourly", "2h");
        let view = run(&mut core, "settings", json!({"from": null, "to": ""}));
        assert_eq!(
            (&view["from"], &view["exceptionTotal"]),
            (&json!("2026-11-01"), &json!(2))
        );
        let row = &view["exceptions"][0];
        assert_eq!(
            (&row["label"], &row["leave"], &row["hours"]),
            (&json!("2026/12/24(木)"), &json!("2h"), &json!("5h30m"))
        );

        run(
            &mut core,
            "set_exception_hours",
            json!({"date": "2026-12-24", "kind": "leave", "value": "1h"}),
        );
        run(
            &mut core,
            "set_exception_type",
            json!({"date": "2026-10-01", "type": "half"}),
        );
        let view = run(&mut core, "settings", json!({"from": "", "to": ""}));
        assert_eq!(
            (
                &view["exceptions"][0]["hours"],
                &view["exceptions"][1]["hours"]
            ),
            (&json!("4h"), &json!("6h30m"))
        );
        run(&mut core, "delete_exception", json!({"date": "2026-10-01"}));
        assert_eq!(
            run(&mut core, "settings", json!({"from": "", "to": ""}))["exceptionTotal"],
            1
        );
    }
}
