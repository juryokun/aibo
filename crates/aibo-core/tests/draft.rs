//! 一括編集の下書き（07-bulk-edit）の受け入れテスト。貼り付け（BLK-05, 06）は src-tauri 側。

use aibo_core::*;
use chrono::{NaiveDate, NaiveDateTime};

fn d(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

fn now() -> NaiveDateTime {
    d(12, 23).and_hms_opt(9, 0, 0).unwrap()
}

/// プロジェクト A, B と、A のタスク T（期限12/24）
fn setup() -> (Core, i64, i64, i64) {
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
    let new = NewTask {
        project_id: a,
        title: "T".into(),
        est_min: Some(120),
        importance: 2,
        due: Some(d(12, 24)),
    };
    let t = core.add_task(&new).unwrap();
    (core, a, b, t)
}

#[test]
fn blk_01_to_03_draft_then_apply() {
    let (mut core, _, _, t) = setup();
    core.edit_draft(&[(t, DraftEdit::Due(Some(d(12, 31))))])
        .unwrap();
    assert_eq!(core.task(t).unwrap().due, Some(d(12, 24)));
    assert_eq!(core.draft_tasks(d(12, 23)).unwrap()[0].due, Some(d(12, 31)));

    core.edit_draft(&[(t, DraftEdit::Due(Some(d(12, 24))))])
        .unwrap();
    assert_eq!(core.get_draft().unwrap().count(), 0);

    core.edit_draft(&[(t, DraftEdit::Due(Some(d(12, 31))))])
        .unwrap();
    core.apply_draft(now()).unwrap();
    assert_eq!(core.task(t).unwrap().due, Some(d(12, 31)));
    assert_eq!(core.get_draft().unwrap().count(), 0);
}

#[test]
fn blk_04_project_moves_records() {
    let (mut core, _, b, t) = setup();
    core.add_manual_entry(
        t,
        d(12, 23),
        &ManualEntry {
            minutes: Some(30),
            ..Default::default()
        },
        now(),
    )
    .unwrap();
    core.edit_draft(&[(t, DraftEdit::Project(b))]).unwrap();
    core.apply_draft(now()).unwrap();
    assert_eq!(core.entries_of_task(t).unwrap()[0].project_id, b);
}

#[test]
fn draft_add_hold_complete_delete() {
    let (mut core, a, _, t) = setup();
    let added = NewTask {
        project_id: a,
        title: "新".into(),
        est_min: Some(120),
        importance: 2,
        due: None,
    };
    let new_id = core.add_draft_task(&added).unwrap();
    core.edit_draft(&[
        (new_id, DraftEdit::Est(60)),
        (new_id, DraftEdit::Held(true)),
        (t, DraftEdit::Done(true)),
    ])
    .unwrap();
    core.edit_draft(&[(t, DraftEdit::DoneDate(d(12, 22)))])
        .unwrap();
    assert_eq!(core.get_draft().unwrap().count(), 2);
    assert_eq!(core.tasks().unwrap().len(), 1);

    core.start_timer(TimerTarget::Task(t), now()).unwrap();
    core.apply_draft(now()).unwrap();
    assert!(core.timer().unwrap().is_none());
    assert_eq!(core.task(t).unwrap().done_date, Some(d(12, 22)));
    let new = core.tasks().unwrap().pop().unwrap();
    assert_eq!((new.est_min, new.remain_min(), new.held), (60, 60, true));

    core.edit_draft(&[(new.id, DraftEdit::Delete)]).unwrap();
    assert_eq!(core.tasks().unwrap().len(), 2);
    core.apply_draft(now()).unwrap();
    assert_eq!(core.tasks().unwrap().len(), 1);
}

#[test]
fn bad_edit_saves_nothing_and_archive_sees_draft() {
    let (mut core, a, b, t) = setup();
    let edits = [
        (t, DraftEdit::Project(b)),
        (t, DraftEdit::Title(" ".into())),
    ];
    assert!(core.edit_draft(&edits).is_err());
    assert_eq!(core.get_draft().unwrap().count(), 0);

    core.edit_draft(&[(t, DraftEdit::Project(b))]).unwrap();
    assert!(core.archive_project(b, d(12, 23)).is_err());
    core.archive_project(a, d(12, 23)).unwrap();
}
