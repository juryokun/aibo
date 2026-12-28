//! docs/features/ の受け入れテスト。関数名の先頭がテストID。

use aibo_core::format::{format_duration, parse_duration};
use aibo_core::*;
use chrono::{Duration, NaiveDate, NaiveDateTime};

fn d(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(if month >= 11 { 2026 } else { 2027 }, month, day).unwrap()
}

fn at(month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    d(month, day).and_hms_opt(hour, minute, 0).unwrap()
}

fn today() -> NaiveDate {
    d(12, 23)
}

fn now() -> NaiveDateTime {
    at(12, 23, 9, 0)
}

/// 共通テストデータ F0
struct F0 {
    core: Core,
    a: i64,
    b: i64,
}

fn f0() -> F0 {
    let mut core = Core::open_in_memory().unwrap();
    let mut project = |name: &str| {
        core.save_project(
            None,
            &ProjectInput {
                name: name.into(),
                code: String::new(),
                color: "#000000".into(),
            },
        )
        .unwrap()
    };
    let (a, b) = (project("A"), project("B"));
    F0 { core, a, b }
}

impl F0 {
    fn task_in(&mut self, project_id: i64, title: &str, minutes: i64) -> i64 {
        self.core
            .add_task(&NewTask {
                project_id,
                title: title.into(),
                est_min: Some(minutes),
                importance: 2,
                due: None,
            })
            .unwrap()
    }

    fn task(&mut self, title: &str, minutes: i64) -> i64 {
        self.task_in(self.a, title, minutes)
    }

    fn patch(&mut self, id: i64, patch: TaskPatch) {
        self.core.update_task(id, &patch).unwrap();
    }

    fn daily(&mut self, minutes: i64) -> i64 {
        let input = RecurrenceInput {
            name: "定例".into(),
            project_id: self.a,
            minutes,
            cycle: Cycle::Daily,
        };
        self.core.save_recurrence(None, &input).unwrap()
    }

    fn log(&mut self, task: i64, date: NaiveDate, minutes: i64) -> i64 {
        let input = ManualEntry {
            minutes: Some(minutes),
            ..Default::default()
        };
        self.core
            .add_manual_entry(task, date, &input, now())
            .unwrap()
    }

    fn remain(&self, id: i64) -> i64 {
        self.core.task(id).unwrap().remain_min()
    }

    fn alloc(&self, id: i64) -> Vec<(NaiveDate, i64)> {
        self.core.schedule(today()).unwrap().plans[&id]
            .alloc
            .clone()
            .into_iter()
            .collect()
    }

    fn end(&self, id: i64) -> Option<NaiveDate> {
        self.core.schedule(today()).unwrap().plans[&id].end
    }

    fn order(&self) -> Vec<i64> {
        self.core.schedule(today()).unwrap().order
    }
}

fn due(date: NaiveDate) -> TaskPatch {
    TaskPatch {
        due: Some(Some(date)),
        ..Default::default()
    }
}

fn importance(value: i64) -> TaskPatch {
    TaskPatch {
        importance: Some(value),
        ..Default::default()
    }
}

fn start(date: NaiveDate, start_type: StartType) -> TaskPatch {
    TaskPatch {
        start_date: Some(Some(date)),
        start_type: Some(start_type),
        ..Default::default()
    }
}

#[test]
fn fmt_01_to_05_parse() {
    for s in ["1h30m", "1h30", "1.5h", "1:30", "１時間30分"] {
        assert_eq!(parse_duration(s), Some(90), "{s}");
    }
    assert_eq!(parse_duration("45m"), Some(45));
    assert_eq!(parse_duration("2"), Some(120));
    assert_eq!(parse_duration("9"), Some(540));
    assert_eq!(parse_duration("10"), Some(10));
    assert_eq!(parse_duration("90"), Some(90));
    for s in ["abc", "1:75", "", "h", "1h2h", "-1"] {
        assert_eq!(parse_duration(s), None, "{s}");
    }
}

#[test]
fn fmt_06_display() {
    let shown: Vec<String> = [150, 60, 45, 0].into_iter().map(format_duration).collect();
    assert_eq!(shown, ["2h30m", "1h", "45m", "0h"]);
}

#[test]
fn sch_01_fills_by_priority() {
    let mut f = f0();
    let t1 = f.task("T1", 600);
    let t2 = f.task("T2", 300);
    f.patch(t1, importance(3));
    assert_eq!(f.alloc(t1), [(d(12, 23), 450), (d(12, 24), 150)]);
    assert_eq!(f.alloc(t2), [(d(12, 24), 300)]);
    assert_eq!((f.end(t1), f.end(t2)), (Some(d(12, 24)), Some(d(12, 24))));
}

#[test]
fn sch_02_recurrence_takes_capacity() {
    let mut f = f0();
    let t1 = f.task("T1", 600);
    let t2 = f.task("T2", 300);
    f.patch(t1, importance(3));
    f.daily(30);
    assert_eq!(f.alloc(t1), [(d(12, 23), 420), (d(12, 24), 180)]);
    assert_eq!(f.end(t2), Some(d(12, 25)));
}

#[test]
fn sch_03_skips_weekend() {
    let mut f = f0();
    let t = f.task("T", 25 * 60);
    assert_eq!(f.end(t), Some(d(12, 28)));
}

#[test]
fn sch_04_exceptions() {
    let mut f = f0();
    let t = f.task("T", 720);
    f.core
        .set_exceptions(d(12, 24), d(12, 24), DayType::Off, None)
        .unwrap();
    f.core
        .set_exceptions(d(12, 25), d(12, 25), DayType::Half, None)
        .unwrap();
    assert_eq!(
        f.alloc(t),
        [(d(12, 23), 450), (d(12, 25), 240), (d(12, 28), 30)]
    );
}

#[test]
fn sch_05_subtracts_logged_today() {
    let mut f = f0();
    let t = f.task("T", 720);
    f.log(t, today(), 120);
    assert_eq!(f.alloc(t), [(d(12, 23), 330), (d(12, 24), 270)]);
}

#[test]
fn sch_06_reserves_on_date() {
    let mut f = f0();
    let t1 = f.task("T1", 600);
    let t2 = f.task("T2", 240);
    f.patch(t1, importance(3));
    f.patch(t2, importance(1));
    f.patch(t2, start(d(12, 24), StartType::On));
    assert_eq!(f.alloc(t2), [(d(12, 24), 240)]);
    assert_eq!(f.alloc(t1), [(d(12, 23), 450), (d(12, 24), 150)]);
}

#[test]
fn sch_07_and_08_start_and_resume() {
    let mut f = f0();
    let t = f.task("T", 240);
    f.patch(t, start(d(12, 24), StartType::After));
    assert_eq!(f.alloc(t), [(d(12, 24), 240)]);

    let mut f = f0();
    let t = f.task("T", 240);
    f.core.hold_task(t, now()).unwrap();
    f.patch(
        t,
        TaskPatch {
            resume_date: Some(Some(d(12, 28))),
            ..Default::default()
        },
    );
    assert_eq!(f.alloc(t), [(d(12, 28), 240)]);
}

#[test]
fn sch_09_and_10_due_status() {
    let mut f = f0();
    let t = f.task("T", 240);
    f.patch(t, due(d(12, 28)));
    let s = f.core.schedule(today()).unwrap();
    assert_eq!(s.due_status(&f.core.task(t).unwrap()), DueStatus::Spare(3));

    let mut f = f0();
    let t = f.task("T", 20 * 60);
    f.patch(t, due(d(12, 23)));
    let s = f.core.schedule(today()).unwrap();
    assert_eq!(s.plans[&t].end, Some(d(12, 25)));
    assert_eq!(s.due_status(&f.core.task(t).unwrap()), DueStatus::Late(2));
}

#[test]
fn sch_11_and_12_order() {
    let mut f = f0();
    let t1 = f.task("T1", 60);
    let t2 = f.task("T2", 60);
    f.patch(
        t1,
        TaskPatch {
            due: Some(Some(d(12, 28))),
            importance: Some(3),
            ..Default::default()
        },
    );
    f.patch(t2, due(d(12, 25)));
    assert_eq!(f.order(), [t2, t1]);

    let mut f = f0();
    let t1 = f.task("T1", 60);
    let t2 = f.task("T2", 60);
    f.patch(t2, due(d(1, 15)));
    assert_eq!(f.order(), [t2, t1]);
}

#[test]
fn tim_01_and_02_remain_follows_records() {
    let mut f = f0();
    let t = f.task("T", 240);
    let e = f.log(t, today(), 90);
    assert_eq!(f.remain(t), 150);
    f.core.delete_entry(e).unwrap();
    assert_eq!(f.remain(t), 240);
}

#[test]
fn tim_03_and_04_times() {
    let mut f = f0();
    let t = f.task("T", 240);
    let input = ManualEntry {
        from: Some(540),
        minutes: Some(90),
        ..Default::default()
    };
    let e = f.core.add_manual_entry(t, today(), &input, now()).unwrap();
    assert_eq!(f.core.entry(e).unwrap().end, Some(630));
    let bad = EntryPatch {
        end: Some(Some(480)),
        ..Default::default()
    };
    assert!(f.core.update_entry(e, &bad).is_err());
    assert_eq!(f.core.entry(e).unwrap().end, Some(630));
}

#[test]
fn tim_05_to_07_adjusted_total() {
    let mut f = f0();
    let t = f.task("T", 240);
    f.log(t, today(), 30);
    let key = GroupKey::Task(t);
    let summary = |f: &F0| f.core.day_summary(today()).unwrap().remove(0);

    f.core.set_day_total(today(), &key, 60).unwrap();
    assert_eq!((summary(&f).adjust, f.remain(t)), (30, 180));
    f.log(t, today(), 15);
    assert_eq!((summary(&f).total(), f.remain(t)), (75, 165));
    f.core.reset_day_total(today(), &key).unwrap();
    assert_eq!((summary(&f).total(), f.remain(t)), (45, 195));
}

#[test]
fn tim_08_delete_shrinks_adjustment() {
    let mut f = f0();
    let t = f.task("T", 240);
    let e = f.log(t, today(), 30);
    f.core
        .set_day_total(today(), &GroupKey::Task(t), 15)
        .unwrap();
    f.core.delete_entry(e).unwrap();
    assert!(f.core.day_summary(today()).unwrap().is_empty());
    assert_eq!(f.remain(t), 240);
}

#[test]
fn tim_09_and_10_timer() {
    let mut f = f0();
    let t1 = f.task("T1", 240);
    let t2 = f.task("T2", 240);
    f.core.start_timer(TimerTarget::Task(t1), now()).unwrap();
    f.core
        .start_timer(TimerTarget::Task(t2), now() + Duration::minutes(10))
        .unwrap();
    assert_eq!(f.core.entries_of_task(t1).unwrap().len(), 1);
    assert_eq!(f.core.timer().unwrap().unwrap().task_id, Some(t2));

    let e = f
        .core
        .stop_timer(now() + Duration::minutes(10) + Duration::seconds(20))
        .unwrap()
        .unwrap();
    assert_eq!(f.core.entry(e).unwrap().minutes, 1);
}

#[test]
fn tim_11_today_list() {
    let mut f = f0();
    let t1 = f.task("T1", 600);
    f.task("T2", 240);
    f.patch(t1, importance(3));
    let ids: Vec<i64> = f
        .core
        .today_list(today())
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, [t1]);
}

#[test]
fn tim_12_and_13_across_midnight() {
    let mut f = f0();
    let t = f.task("T", 240);
    f.core
        .start_timer(TimerTarget::Task(t), at(12, 23, 23, 0))
        .unwrap();
    let id = f.core.stop_timer(at(12, 24, 1, 0)).unwrap().unwrap();
    let e = f.core.entry(id).unwrap();
    assert_eq!(
        (e.date, e.minutes, e.start, e.end),
        (d(12, 23), 120, Some(1380), Some(60))
    );
    assert!(e.crosses_midnight());
    assert!(f.core.entries_on(d(12, 24)).unwrap().is_empty());
    assert_eq!(f.remain(t), 120);

    f.core
        .update_entry(
            id,
            &EntryPatch {
                end: Some(Some(30)),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!((f.core.entry(id).unwrap().minutes, f.remain(t)), (90, 150));
}

#[test]
fn tsk_01_and_02_add() {
    let mut f = f0();
    let id = f.task("調査", 120);
    let t = f.core.task(id).unwrap();
    assert_eq!(
        (t.est_min, t.remain_min(), t.project_id, t.importance),
        (120, 120, f.a, 2)
    );
    let zero = NewTask {
        project_id: f.a,
        title: "x".into(),
        est_min: Some(0),
        importance: 2,
        due: None,
    };
    assert!(f.core.add_task(&zero).is_err());
    assert_eq!(f.core.tasks().unwrap().len(), 1);
}

#[test]
fn tsk_03_project_change_moves_records() {
    let mut f = f0();
    let t = f.task("T", 240);
    f.log(t, today(), 30);
    f.log(t, d(12, 22), 30);
    f.core.start_timer(TimerTarget::Task(t), now()).unwrap();
    f.patch(
        t,
        TaskPatch {
            project_id: Some(f.b),
            ..Default::default()
        },
    );
    assert!(f
        .core
        .entries_of_task(t)
        .unwrap()
        .iter()
        .all(|e| e.project_id == f.b));
    assert_eq!(f.core.timer().unwrap().unwrap().project_id, f.b);
}

#[test]
fn tsk_04_delete_keeps_records() {
    let mut f = f0();
    let t = f.task("T名", 240);
    f.log(t, today(), 60);
    f.core.delete_task(t, now()).unwrap();
    let e = &f.core.entries_on(today()).unwrap()[0];
    assert_eq!((e.task_id, e.memo.as_str(), e.minutes), (None, "T名", 60));
}

#[test]
fn tsk_05_and_06_hold() {
    let mut f = f0();
    let t = f.task("T", 240);
    f.core.hold_task(t, now()).unwrap();
    assert!(!f.core.schedule(today()).unwrap().plans.contains_key(&t));
    f.patch(
        t,
        TaskPatch {
            resume_date: Some(Some(today())),
            ..Default::default()
        },
    );
    assert!(!f.core.task(t).unwrap().is_held(today()));
    assert_eq!(f.order(), [t]);
}

#[test]
fn tsk_07_complete_stops_timer() {
    let mut f = f0();
    let t = f.task("T", 240);
    f.core.start_timer(TimerTarget::Task(t), now()).unwrap();
    f.core
        .complete_task(t, now() + Duration::minutes(5))
        .unwrap();
    assert!(f.core.timer().unwrap().is_none());
    assert_eq!(f.core.entries_of_task(t).unwrap().len(), 1);
    assert_eq!(f.core.task(t).unwrap().done_date, Some(today()));
}

#[test]
fn rec_01_to_03_occurrence() {
    let mut f = f0();
    let weekly = RecurrenceInput {
        name: "w".into(),
        project_id: f.a,
        minutes: 30,
        cycle: Cycle::weekly(&[3]),
    };
    let id = f.core.save_recurrence(None, &weekly).unwrap();
    let count = |f: &F0, date| f.core.recurrences_on(date).unwrap().len();
    assert_eq!((count(&f, d(12, 23)), count(&f, d(12, 24))), (1, 0));

    let monthly = RecurrenceInput {
        cycle: Cycle::Monthly(26),
        ..weekly
    };
    f.core.save_recurrence(Some(id), &monthly).unwrap();
    assert_eq!((count(&f, d(12, 26)), count(&f, d(12, 28))), (0, 0));

    let mut f = f0();
    f.daily(30);
    f.core
        .set_exceptions(d(12, 24), d(12, 24), DayType::Work, None)
        .unwrap();
    assert_eq!(f.core.recurrences_on(d(12, 24)).unwrap().len(), 0);
}

#[test]
fn rec_08_several_weekdays() {
    let mut f = f0();
    let input = RecurrenceInput {
        name: "w".into(),
        project_id: f.a,
        minutes: 30,
        cycle: Cycle::weekly(&[1, 3]),
    };
    f.core.save_recurrence(None, &input).unwrap();
    let count = |date| f.core.recurrences_on(date).unwrap().len();
    assert_eq!(
        (count(d(12, 23)), count(d(12, 24)), count(d(12, 28))),
        (1, 0, 1)
    );
    assert_eq!(f.core.recurrences().unwrap()[0].cycle.weekdays(), [1, 3]);

    let none = RecurrenceInput {
        cycle: Cycle::weekly(&[]),
        ..input
    };
    assert!(f.core.save_recurrence(None, &none).is_err());
}

#[test]
fn rec_04_half_day_keeps_recurrence() {
    let mut f = f0();
    f.daily(30);
    f.core
        .set_exceptions(d(12, 25), d(12, 25), DayType::Half, None)
        .unwrap();
    let t = f.task("T", 2000);
    let on_25 = f
        .alloc(t)
        .into_iter()
        .find(|(date, _)| *date == d(12, 25))
        .unwrap()
        .1;
    assert_eq!(on_25, 210);
}

#[test]
fn rec_05_to_07_logging() {
    let mut f = f0();
    let r = f.daily(30);
    let id = f.core.log_recurrence(r, today()).unwrap();
    let e = f.core.entry(id).unwrap();
    assert_eq!(
        (e.minutes, e.start, e.end, e.recur_id),
        (30, None, None, Some(r))
    );
    assert!(f.core.log_recurrence(r, today()).is_err());

    f.core.set_day_total(today(), &e.key(), 45).unwrap();
    assert_eq!(f.core.recurrence_actual(r, today()).unwrap(), Some(45));
    f.core.delete_recurrence(r).unwrap();
    assert_eq!(f.core.entry(id).unwrap().minutes, 30);
}

#[test]
fn cal_01_range_skips_weekend() {
    let mut f = f0();
    f.core
        .set_exceptions(d(12, 28), d(1, 4), DayType::Off, None)
        .unwrap();
    let days: Vec<NaiveDate> = f
        .core
        .exceptions()
        .unwrap()
        .iter()
        .map(|x| x.date)
        .collect();
    assert_eq!(
        days,
        [d(12, 28), d(12, 29), d(12, 30), d(12, 31), d(1, 1), d(1, 4)]
    );
}

#[test]
fn cal_02_to_05_types() {
    let mut f = f0();
    f.core
        .set_exceptions(d(12, 24), d(12, 24), DayType::Hourly, Some(120))
        .unwrap();
    assert_eq!(f.core.work_minutes(d(12, 24)).unwrap(), 330);
    f.core
        .set_exceptions(d(12, 26), d(12, 26), DayType::Work, None)
        .unwrap();
    assert_eq!(f.core.work_minutes(d(12, 26)).unwrap(), 450);
    f.core
        .set_exceptions(d(12, 24), d(12, 24), DayType::Half, None)
        .unwrap();
    assert_eq!(
        (
            f.core.exceptions().unwrap().len(),
            f.core.work_minutes(d(12, 24)).unwrap()
        ),
        (2, 240)
    );
    assert!(f
        .core
        .set_exceptions(d(12, 1), d(3, 1), DayType::Off, None)
        .is_err());
    assert_eq!(f.core.exceptions().unwrap().len(), 2);
}

#[test]
fn prj_01_to_04_archive() {
    let mut f = f0();
    let t = f.task_in(f.b, "T", 60);
    let message = f
        .core
        .archive_project(f.b, today())
        .unwrap_err()
        .to_string();
    assert!(message.contains("未完了タスク 1件"), "{message}");

    f.log(t, today(), 30);
    f.core.complete_task(t, now()).unwrap();
    f.core.archive_project(f.b, today()).unwrap();
    assert!(!f.core.project(f.b).unwrap().active);
    let report = f.core.month_report(2026, 12, today()).unwrap();
    assert!(report.rows.iter().any(|r| r.project.id == f.b));
    assert!(f.core.archive_project(f.a, today()).is_err());
    f.core.restore_project(f.b).unwrap();
    assert!(f.core.project(f.b).unwrap().active);
}

/// B に実績を入れて完了し、アーカイブする
fn archived_b(logged: Option<NaiveDate>, archived: NaiveDate) -> F0 {
    let mut f = f0();
    if let Some(date) = logged {
        let t = f.task_in(f.b, "T", 60);
        f.log(t, date, 30);
        f.core.complete_task(t, now()).unwrap();
    }
    f.core.archive_project(f.b, archived).unwrap();
    f
}

fn listed(f: &F0) -> bool {
    let archived = f.core.listed_archived_projects(today()).unwrap();
    archived.iter().any(|p| p.id == f.b)
}

fn y2026(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

#[test]
fn prj_06_past_project_is_not_listed() {
    // ちょうど1か月前のアーカイブ、実績はちょうど6か月前より1日古い
    let f = archived_b(Some(y2026(6, 22)), y2026(11, 23));
    assert!(!listed(&f));
    // データは残る
    assert!(!f.core.project(f.b).unwrap().active);
    assert!(!listed(&archived_b(None, y2026(11, 23))));
}

#[test]
fn prj_07_recently_archived_or_used_is_listed() {
    // アーカイブから1か月たっていない
    assert!(listed(&archived_b(None, y2026(11, 24))));
    // ちょうど6か月前の実績がある
    assert!(listed(&archived_b(Some(y2026(6, 23)), y2026(11, 23))));
    // 使用中はアーカイブ一覧に出ない
    assert!(!listed(&f0()));
}

#[test]
fn prj_08_archiving_again_restarts_the_month() {
    let mut f = archived_b(None, y2026(1, 1));
    f.core.restore_project(f.b).unwrap();
    f.core.archive_project(f.b, today()).unwrap();
    assert!(listed(&f));
}

#[test]
fn rpt_01_to_04_month() {
    let mut f = f0();
    let a = f.task("a", 600);
    let b = f.task_in(f.b, "b", 600);
    f.log(a, d(12, 22), 60);
    f.log(a, d(12, 22), 30);
    f.log(b, d(12, 22), 120);
    f.log(a, d(12, 19), 60); // 土曜
    let report = f.core.month_report(2026, 12, today()).unwrap();
    assert_eq!(report.rows[0].by_day[&d(12, 22)], 90);
    assert_eq!(report.day_totals[&d(12, 22)], 210);
    assert!(report.short_days.contains(&d(12, 22)));
    assert!(report.days.contains(&d(12, 19)) && !report.days.contains(&d(12, 20)));

    f.core
        .set_day_total(d(12, 22), &GroupKey::Task(a), 105)
        .unwrap();
    assert_eq!(
        f.core.month_report(2026, 12, today()).unwrap().rows[0].by_day[&d(12, 22)],
        105
    );
}

#[test]
fn first_open_seeds_buffer_once() {
    let path = std::env::temp_dir().join(format!("aibo-test-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    Core::open(&path).unwrap();
    let core = Core::open(&path).unwrap();
    let projects = core.projects().unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(
        core.settings().unwrap().buffer_project_id,
        Some(projects[0].id)
    );
    assert_eq!(core.recurrences().unwrap().len(), 1);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

#[test]
fn tsk_08_blank_estimate() {
    let mut f = f0();
    let new = NewTask {
        project_id: f.a,
        title: "未定".into(),
        est_min: None,
        importance: 2,
        due: Some(today()),
    };
    let t = f.core.add_task(&new).unwrap();
    f.log(t, today(), 30);
    assert!(f.alloc(t).is_empty());
    let s = f.core.schedule(today()).unwrap();
    assert_eq!(
        s.due_status(&f.core.task(t).unwrap()),
        DueStatus::NoEstimate
    );
}

#[test]
fn tim_14_over_estimate_then_delete() {
    let mut f = f0();
    let t = f.task("T", 60);
    let e = f.log(t, today(), 90);
    f.log(t, today(), 30);
    assert_eq!(f.remain(t), 0);
    f.core.delete_entry(e).unwrap();
    assert_eq!(f.remain(t), 30);
}

#[test]
fn tim_15_logged_today_stays_at_bottom() {
    let mut f = f0();
    let finished = f.task("予定分を記録", 60);
    let done = f.task("完了", 240);
    let held = f.task("保留", 240);
    let open = f.task("未着手", 60);
    for t in [finished, done, held] {
        f.log(t, today(), 60);
    }
    f.core.complete_task(done, now()).unwrap();
    f.core.hold_task(held, now()).unwrap();
    let ids: Vec<i64> = f
        .core
        .today_list(today())
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, [open, finished, held, done]);
}

#[test]
fn prj_05_delete_only_unused_project() {
    let mut f = f0();
    let done = f.task_in(f.b, "T", 60);
    f.core.complete_task(done, now()).unwrap();
    let message = f.core.delete_project(f.b).unwrap_err().to_string();
    assert!(message.contains("タスク 1件"), "{message}");

    f.core.delete_task(done, now()).unwrap();
    f.core.delete_project(f.b).unwrap();
    assert!(f.core.project(f.b).is_err());
    assert!(f.core.delete_project(f.a).is_err());
}
