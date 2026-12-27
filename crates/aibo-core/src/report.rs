//! 工数レポート（08-report）

use crate::{invalid, Core, Project, Result};
use chrono::{Datelike, NaiveDate};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct ReportRow {
    pub project: Project,
    pub total: i64,
    pub by_day: BTreeMap<NaiveDate, i64>,
}

#[derive(Debug, Clone)]
pub struct MonthReport {
    /// 表の列：勤務日と、実績がある休みの日
    pub days: Vec<NaiveDate>,
    pub rows: Vec<ReportRow>,
    pub day_totals: BTreeMap<NaiveDate, i64>,
    /// 今日より前で、合計が勤務時間に満たない日
    pub short_days: Vec<NaiveDate>,
    pub total: i64,
}

impl Core {
    pub fn month_report(&self, year: i32, month: u32, today: NaiveDate) -> Result<MonthReport> {
        let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
            return invalid("月の指定が不正です");
        };
        let all: Vec<NaiveDate> = first
            .iter_days()
            .take_while(|d| d.month() == month)
            .collect();
        let last = *all.last().unwrap_or(&first);
        let entries = self.entries_between(first, last)?;
        let calendar = self.calendar()?;

        let mut day_totals = BTreeMap::new();
        for e in &entries {
            *day_totals.entry(e.date).or_insert(0) += e.minutes;
        }
        let days: Vec<NaiveDate> = all
            .iter()
            .copied()
            .filter(|d| !calendar.is_off(*d) || day_totals.contains_key(d))
            .collect();
        let rows: Vec<ReportRow> = self
            .projects()?
            .into_iter()
            .filter_map(|project| {
                let mut by_day = BTreeMap::new();
                for e in entries.iter().filter(|e| e.project_id == project.id) {
                    *by_day.entry(e.date).or_insert(0) += e.minutes;
                }
                let total: i64 = by_day.values().sum();
                (project.active || total != 0).then_some(ReportRow {
                    project,
                    total,
                    by_day,
                })
            })
            .collect();
        let short_days = days
            .iter()
            .copied()
            .filter(|d| {
                *d < today && day_totals.get(d).copied().unwrap_or(0) < calendar.work_minutes(*d)
            })
            .collect();
        let total = day_totals.values().sum();
        Ok(MonthReport {
            days,
            rows,
            day_totals,
            short_days,
            total,
        })
    }
}
