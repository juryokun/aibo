//! 勤務日と例外日（05-calendar）

use crate::{invalid, Core, Result};
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rusqlite::{params, OptionalExtension};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayType {
    Off,
    Half,
    Hourly,
    Work,
}

impl DayType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Half => "half",
            Self::Hourly => "hourly",
            Self::Work => "work",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "half" => Self::Half,
            "hourly" => Self::Hourly,
            "work" => Self::Work,
            _ => Self::Off,
        }
    }

    /// 区分と入力値（時間休は休む時間、休出は働く時間）から勤務時間を出す
    fn work_minutes(self, input: Option<i64>, standard: i64) -> i64 {
        match self {
            Self::Off => 0,
            Self::Half => 240,
            Self::Hourly => (standard - input.unwrap_or(60)).max(0),
            Self::Work => input.unwrap_or(standard).min(1440),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayException {
    pub date: NaiveDate,
    pub day_type: DayType,
    pub work_min: i64,
}

pub struct Calendar {
    standard: i64,
    exceptions: HashMap<NaiveDate, DayException>,
}

fn is_weekend(date: NaiveDate) -> bool {
    matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
}

impl Calendar {
    pub fn work_minutes(&self, date: NaiveDate) -> i64 {
        match self.exceptions.get(&date) {
            Some(x) => x.work_min,
            None if is_weekend(date) => 0,
            None => self.standard,
        }
    }

    pub fn is_off(&self, date: NaiveDate) -> bool {
        self.work_minutes(date) <= 0
    }

    pub fn day_type(&self, date: NaiveDate) -> Option<DayType> {
        self.exceptions.get(&date).map(|x| x.day_type)
    }

    /// `after` の翌日から `until` までの勤務日数
    pub fn workdays_between(&self, after: NaiveDate, until: NaiveDate) -> i64 {
        after
            .iter_days()
            .skip(1)
            .take(3660)
            .take_while(|d| *d <= until)
            .filter(|d| !self.is_off(*d))
            .count() as i64
    }
}

impl Core {
    pub fn calendar(&self) -> Result<Calendar> {
        let exceptions = self
            .exceptions()?
            .into_iter()
            .map(|x| (x.date, x))
            .collect();
        Ok(Calendar {
            standard: self.settings()?.work_min,
            exceptions,
        })
    }

    pub fn work_minutes(&self, date: NaiveDate) -> Result<i64> {
        Ok(self.calendar()?.work_minutes(date))
    }

    /// 日付順
    pub fn exceptions(&self) -> Result<Vec<DayException>> {
        let mut stmt = self
            .conn
            .prepare("SELECT date, type, work_min FROM day_exceptions ORDER BY date")?;
        let rows = stmt.query_map([], |r| {
            Ok(DayException {
                date: r.get(0)?,
                day_type: DayType::parse(&r.get::<_, String>(1)?),
                work_min: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn put_exception(&self, date: NaiveDate, day_type: DayType, work_min: i64) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO day_exceptions(date, type, work_min) VALUES (?1, ?2, ?3)",
            params![date, day_type.as_str(), work_min],
        )?;
        Ok(())
    }

    /// 期間で登録する。休出以外は土日を飛ばす。
    pub fn set_exceptions(
        &mut self,
        from: NaiveDate,
        to: NaiveDate,
        day_type: DayType,
        input: Option<i64>,
    ) -> Result<()> {
        if to < from || to > from + Duration::days(62) {
            return invalid("終了日は開始日以降、2か月以内にしてください");
        }
        let minutes = day_type.work_minutes(input, self.settings()?.work_min);
        self.atomic(|core| {
            for date in from.iter_days().take_while(|d| *d <= to) {
                if from != to && day_type != DayType::Work && is_weekend(date) {
                    continue;
                }
                core.put_exception(date, day_type, minutes)?;
            }
            Ok(())
        })
    }

    /// 区分を変える。勤務時間は既定に戻る。
    pub fn set_exception_type(&mut self, date: NaiveDate, day_type: DayType) -> Result<()> {
        self.require_exception(date)?;
        self.put_exception(
            date,
            day_type,
            day_type.work_minutes(None, self.settings()?.work_min),
        )
    }

    pub fn set_exception_minutes(&mut self, date: NaiveDate, work_min: i64) -> Result<()> {
        let day_type = self.require_exception(date)?;
        self.put_exception(date, day_type, work_min.clamp(0, 1440))
    }

    fn require_exception(&self, date: NaiveDate) -> Result<DayType> {
        let found: Option<String> = self
            .conn
            .query_row(
                "SELECT type FROM day_exceptions WHERE date = ?1",
                [date],
                |r| r.get(0),
            )
            .optional()?;
        found
            .map(|s| DayType::parse(&s))
            .ok_or(crate::Error::NotFound)
    }

    pub fn delete_exception(&mut self, date: NaiveDate) -> Result<()> {
        self.conn
            .execute("DELETE FROM day_exceptions WHERE date = ?1", [date])?;
        Ok(())
    }
}
