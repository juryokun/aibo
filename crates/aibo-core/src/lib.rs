//! aibo の業務ロジックとデータ。仕様は docs/features/ を参照。
//! 時間はすべて分の整数。現在日時は呼び出し側が渡す。

mod calendar;
mod db;
pub mod draft;
mod entries;
pub mod format;
mod projects;
mod recurrence;
mod report;
mod schedule;
mod settings;
mod tasks;

pub use calendar::{Calendar, DayException, DayType};
pub use db::{default_database_path, Core};
pub use draft::{Draft, DraftEdit, Preview};
pub use entries::{Entry, EntryPatch, GroupKey, ManualEntry, Summary, Timer, TimerTarget};
pub use projects::{Project, ProjectInput};
pub use recurrence::{Cycle, Recurrence, RecurrenceInput};
pub use report::{MonthReport, ReportRow};
pub use schedule::{DueStatus, Plan, Schedule, StartWarning};
pub use settings::{Rule, Settings};
pub use tasks::{NewTask, StartType, Task, TaskPatch};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 利用者にそのまま見せるメッセージ
    #[error("{0}")]
    Invalid(String),
    #[error("対象が見つかりません")]
    NotFound,
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(message.into()))
}
