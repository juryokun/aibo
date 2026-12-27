//! 定例（04-recurring）

use crate::calendar::{Calendar, DayType};
use crate::{invalid, Core, Error, Result};
use chrono::{Datelike, NaiveDate};
use rusqlite::params;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cycle {
    Daily,
    /// 曜日の組。下の桁から月〜金の5ビット（`Cycle::weekly` で作る）
    Weekly(u32),
    /// 毎月の日
    Monthly(u32),
}

/// 月〜金すべて
const ALL_WEEKDAYS: u32 = 0b11111;

impl Cycle {
    /// 曜日（1=月 .. 5=金）を指定した毎週。範囲外の曜日は無視する
    pub fn weekly(days: &[u32]) -> Self {
        Self::Weekly(
            days.iter()
                .filter(|&&d| (1..=5).contains(&d))
                .fold(0, |mask, &d| mask | 1 << (d - 1)),
        )
    }

    /// 毎週の曜日（1=月 .. 5=金）。毎週でなければ空
    pub fn weekdays(self) -> Vec<u32> {
        match self {
            Self::Weekly(mask) => (1..=5).filter(|d| mask & (1 << (d - 1)) != 0).collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurrenceInput {
    pub name: String,
    pub project_id: i64,
    pub minutes: i64,
    pub cycle: Cycle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recurrence {
    pub id: i64,
    pub name: String,
    pub project_id: i64,
    pub minutes: i64,
    pub cycle: Cycle,
}

impl Recurrence {
    fn occurs_on(&self, date: NaiveDate) -> bool {
        match self.cycle {
            Cycle::Daily => true,
            Cycle::Weekly(_) => self
                .cycle
                .weekdays()
                .contains(&date.weekday().number_from_monday()),
            Cycle::Monthly(n) => date.day() == n,
        }
    }
}

/// 休みの日と休出の日には発生しない
pub(crate) fn occurring<'a>(
    all: &'a [Recurrence],
    calendar: &Calendar,
    date: NaiveDate,
) -> Vec<&'a Recurrence> {
    if calendar.is_off(date) || calendar.day_type(date) == Some(DayType::Work) {
        return Vec::new();
    }
    all.iter().filter(|r| r.occurs_on(date)).collect()
}

impl Core {
    pub fn recurrences(&self) -> Result<Vec<Recurrence>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, project_id, minutes, cycle, arg FROM recurrences ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            let arg: u32 = r.get(5)?;
            let cycle = match r.get::<_, String>(4)?.as_str() {
                "weekdays" => Cycle::Weekly(arg),
                // 以前の版は曜日ひとつを番号で持つ
                "weekly" => Cycle::weekly(&[arg]),
                "monthly" => Cycle::Monthly(arg),
                _ => Cycle::Daily,
            };
            Ok(Recurrence {
                id: r.get(0)?,
                name: r.get(1)?,
                project_id: r.get(2)?,
                minutes: r.get(3)?,
                cycle,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn recurrence(&self, id: i64) -> Result<Recurrence> {
        self.recurrences()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or(Error::NotFound)
    }

    pub fn recurrences_on(&self, date: NaiveDate) -> Result<Vec<Recurrence>> {
        let all = self.recurrences()?;
        let calendar = self.calendar()?;
        Ok(occurring(&all, &calendar, date)
            .into_iter()
            .cloned()
            .collect())
    }

    /// id がなければ追加する
    pub fn save_recurrence(&mut self, id: Option<i64>, input: &RecurrenceInput) -> Result<i64> {
        let name = input.name.trim();
        if name.is_empty() {
            return invalid("名称を入力してください");
        }
        if input.minutes < 1 {
            return invalid("時間は1分以上にしてください");
        }
        let (cycle, arg) = match input.cycle {
            Cycle::Daily => ("daily", 1),
            Cycle::Weekly(mask) if (1..=ALL_WEEKDAYS).contains(&mask) => ("weekdays", mask),
            Cycle::Weekly(0) => return invalid("曜日は1つ以上選んでください"),
            Cycle::Monthly(n) if (1..=31).contains(&n) => ("monthly", n),
            _ => return invalid("曜日・日の指定が範囲外です"),
        };
        match id {
            Some(id) => {
                let changed = self.conn.execute(
                    "UPDATE recurrences SET name=?1, project_id=?2, minutes=?3, cycle=?4, arg=?5 WHERE id=?6",
                    params![name, input.project_id, input.minutes, cycle, arg, id],
                )?;
                if changed == 0 {
                    return Err(Error::NotFound);
                }
                Ok(id)
            }
            None => {
                self.conn.execute(
                    "INSERT INTO recurrences(name, project_id, minutes, cycle, arg) VALUES (?1,?2,?3,?4,?5)",
                    params![name, input.project_id, input.minutes, cycle, arg],
                )?;
                Ok(self.conn.last_insert_rowid())
            }
        }
    }

    /// 実績は残る
    pub fn delete_recurrence(&mut self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM recurrences WHERE id = ?1", [id])?;
        Ok(())
    }
}
