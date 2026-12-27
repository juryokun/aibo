//! aibo コマンド（docs/features/09-cli.md）

use aibo_core::format::{format_duration, parse_duration, Unit, DURATION_ERROR};
use aibo_core::{Core, Error, NewTask, Project, Timer};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str =
    "使い方: aibo add <名称> [-p <プロジェクト>] [--est <時間>] [--due <日付>] [--start] / aibo stop / aibo status";
const DEFAULT_EST: i64 = 30;

enum Failure {
    /// 入力の誤り（終了コード2）
    Usage(String),
    /// それ以外（終了コード1）
    System(String),
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        match e {
            Error::Invalid(message) => Failure::Usage(message),
            other => Failure::System(format!("データベースの操作に失敗しました: {other}")),
        }
    }
}

fn usage<T>(message: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::Usage(message.into()))
}

#[derive(Debug, Default)]
struct Add {
    title: String,
    project: Option<String>,
    est: Option<String>,
    due: Option<String>,
    start: bool,
}

#[derive(Debug)]
enum Command {
    Add(Add),
    Stop,
    Status,
    Help,
}

fn parse(args: &[String]) -> Result<Command, Failure> {
    let Some((name, rest)) = args.split_first() else {
        return usage(USAGE);
    };
    match name.as_str() {
        "add" => parse_add(rest).map(Command::Add),
        "stop" if rest.is_empty() => Ok(Command::Stop),
        "status" if rest.is_empty() => Ok(Command::Status),
        "help" | "-h" | "--help" => Ok(Command::Help),
        _ => usage(USAGE),
    }
}

fn parse_add(args: &[String]) -> Result<Add, Failure> {
    let mut add = Add::default();
    let mut words: Vec<&str> = Vec::new();
    let mut options_done = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if options_done || !arg.starts_with('-') {
            words.push(arg);
            continue;
        }
        let mut value = || match iter.next() {
            Some(v) => Ok(v.clone()),
            None => usage(format!("{arg} の値がありません")),
        };
        // 空の値は指定なしとして扱う（Raycast の省略した引数）
        let given = |v: String| Some(v).filter(|v| !v.trim().is_empty());
        match arg.as_str() {
            "--" => options_done = true,
            "--start" => add.start = true,
            "-p" | "--project" => add.project = given(value()?),
            "--est" => add.est = given(value()?),
            "--due" => add.due = given(value()?),
            _ => return usage(format!("分からないオプションです: {arg}。{USAGE}")),
        }
    }
    add.title = words.join(" ").trim().to_string();
    if add.title.is_empty() {
        return usage("タスク名を指定してください");
    }
    Ok(add)
}

/// 名称の完全一致 → コードの完全一致 → 名称の前方一致（1件だけ）。使用中のみ。
fn find_project<'a>(projects: &'a [Project], query: &str) -> Result<&'a Project, Failure> {
    let active: Vec<&Project> = projects.iter().filter(|p| p.active).collect();
    if let Some(p) = active
        .iter()
        .find(|p| p.name == query)
        .or_else(|| active.iter().find(|p| p.code == query))
    {
        return Ok(p);
    }
    let prefixed: Vec<&&Project> = active
        .iter()
        .filter(|p| p.name.starts_with(query))
        .collect();
    if let [only] = prefixed[..] {
        return Ok(only);
    }
    let candidates: Vec<&str> = if prefixed.is_empty() {
        active.iter().map(|p| p.name.as_str()).collect()
    } else {
        prefixed.iter().map(|p| p.name.as_str()).collect()
    };
    usage(format!(
        "プロジェクト「{query}」を特定できません。候補: {}",
        candidates.join("、")
    ))
}

/// `YYYY-MM-DD` か `M/D`。`M/D` は今日以降で最も近い日。
fn parse_due(text: &str, today: NaiveDate) -> Result<NaiveDate, Failure> {
    let date = match text.split_once('/') {
        Some((month, day)) => month.parse().ok().zip(day.parse().ok()).and_then(|(m, d)| {
            (today.year()..=today.year() + 8)
                .filter_map(|y| NaiveDate::from_ymd_opt(y, m, d))
                .find(|date| *date >= today)
        }),
        None => NaiveDate::parse_from_str(text, "%Y-%m-%d").ok(),
    };
    match date {
        Some(date) => Ok(date),
        None => usage(format!(
            "日付「{text}」は YYYY-MM-DD か M/D で指定してください"
        )),
    }
}

fn label(core: &Core, timer: &Timer) -> Result<String, Failure> {
    Ok(match timer.task_id {
        Some(id) => core.task(id)?.title,
        None => timer.memo.clone(),
    })
}

/// 停止して記録し、表示する1行を返す
fn stop(core: &mut Core, now: NaiveDateTime) -> Result<Option<String>, Failure> {
    let Some(timer) = core.timer()? else {
        return Ok(None);
    };
    let name = label(core, &timer)?;
    let Some(entry) = core.stop_timer(now)? else {
        return Ok(None);
    };
    Ok(Some(format!(
        "停止: {name} {}",
        format_duration(core.entry(entry)?.minutes)
    )))
}

fn add(core: &mut Core, add: &Add, now: NaiveDateTime) -> Result<Vec<String>, Failure> {
    let projects = core.projects()?;
    let project = match &add.project {
        Some(query) => find_project(&projects, query)?,
        None => {
            let buffer = core.settings()?.buffer_project_id;
            match projects.iter().find(|p| Some(p.id) == buffer) {
                Some(p) => p,
                None => return usage("バッファのプロジェクトがありません。-p で指定してください"),
            }
        }
    };
    let est_min = match &add.est {
        Some(text) => match parse_duration(text, Unit::Hours) {
            Some(minutes) => minutes,
            None => return usage(DURATION_ERROR),
        },
        None => DEFAULT_EST,
    };
    let due = add
        .due
        .as_deref()
        .map(|text| parse_due(text, now.date()))
        .transpose()?;
    let new = NewTask {
        project_id: project.id,
        title: add.title.clone(),
        est_min: Some(est_min),
        importance: 2,
        due,
    };

    let mut lines = Vec::new();
    let added = format!("追加: {}（{}）", add.title, project.name);
    if add.start {
        // 先に今の計測の内容を控える（停止と開始は core がまとめて行う）
        let running = core.timer()?.map(|t| label(core, &t)).transpose()?;
        core.add_task_and_start(&new, now)?;
        lines.extend(running.map(|name| format!("停止: {name}")));
        lines.push(added);
        lines.push(format!("開始: {}", add.title));
    } else {
        core.add_task(&new)?;
        lines.push(added);
    }
    Ok(lines)
}

fn database_path() -> Result<PathBuf, Failure> {
    if let Some(path) = std::env::var_os("AIBO_DB") {
        return Ok(path.into());
    }
    let home =
        std::env::var_os("HOME").ok_or_else(|| Failure::System("HOME がありません".into()))?;
    Ok(PathBuf::from(home).join("Library/Application Support/aibo/aibo.db"))
}

fn current_time() -> Result<NaiveDateTime, Failure> {
    match std::env::var("AIBO_NOW") {
        Ok(text) => NaiveDateTime::parse_from_str(&text, "%Y-%m-%dT%H:%M")
            .map_err(|_| Failure::Usage("AIBO_NOW は YYYY-MM-DDTHH:MM で指定してください".into())),
        Err(_) => Ok(chrono::Local::now().naive_local()),
    }
}

fn run(args: &[String]) -> Result<Vec<String>, Failure> {
    let command = parse(args)?;
    if matches!(command, Command::Help) {
        return Ok(vec![USAGE.to_string()]);
    }
    let path = database_path()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Failure::System(format!("保存先を作れません: {e}")))?;
    }
    let mut core = Core::open(&path)?;
    let now = current_time()?;
    Ok(match command {
        Command::Add(a) => add(&mut core, &a, now)?,
        Command::Stop => vec![stop(&mut core, now)?.unwrap_or_else(|| "計測していません".into())],
        Command::Status => vec![match core.timer()? {
            Some(t) => {
                let minutes = ((now - t.started_at).num_seconds().max(0) + 30) / 60;
                format!("計測中: {} {}", label(&core, &t)?, format_duration(minutes))
            }
            None => "計測していません".into(),
        }],
        Command::Help => Vec::new(),
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(lines) => {
            lines.iter().for_each(|line| println!("{line}"));
            ExitCode::SUCCESS
        }
        Err(Failure::Usage(message)) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
        Err(Failure::System(message)) => {
            eprintln!("{message}");
            ExitCode::from(1)
        }
    }
}
