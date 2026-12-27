use crate::{invalid, Core, Result};
use rusqlite::{params, OptionalExtension};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub work_min: i64,
    pub urgent_days: i64,
    pub report_unit: String,
    pub buffer_project_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub key: String,
    pub enabled: bool,
}

impl Core {
    fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn settings(&self) -> Result<Settings> {
        let number = |key: &str| -> Result<Option<i64>> {
            Ok(self.setting(key)?.and_then(|v| v.parse().ok()))
        };
        Ok(Settings {
            work_min: number("work_min")?.unwrap_or(450),
            urgent_days: number("urgent_days")?.unwrap_or(3),
            report_unit: self.setting("report_unit")?.unwrap_or_else(|| "hm".into()),
            buffer_project_id: number("buffer_project_id")?,
        })
    }

    pub fn save_settings(&mut self, s: &Settings) -> Result<()> {
        if !(1..=1440).contains(&s.work_min) {
            return invalid("勤務時間は0より大きく24h以下にしてください");
        }
        if s.urgent_days < 0 {
            return invalid("営業日数は0以上にしてください");
        }
        self.atomic(|core| {
            let mut values = vec![
                ("work_min", s.work_min.to_string()),
                ("urgent_days", s.urgent_days.to_string()),
                ("report_unit", s.report_unit.clone()),
            ];
            if let Some(id) = s.buffer_project_id {
                values.push(("buffer_project_id", id.to_string()));
            }
            for (key, value) in values {
                core.conn.execute(
                    "INSERT OR REPLACE INTO settings(key, value) VALUES (?1, ?2)",
                    params![key, value],
                )?;
            }
            Ok(())
        })
    }

    /// 判定順
    pub fn rules(&self) -> Result<Vec<Rule>> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, enabled FROM rules ORDER BY position")?;
        let rows = stmt.query_map([], |r| {
            Ok(Rule {
                key: r.get(0)?,
                enabled: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// 渡した順番と有効・無効を保存する
    pub fn save_rules(&mut self, rules: &[Rule]) -> Result<()> {
        self.atomic(|core| {
            for (position, rule) in rules.iter().enumerate() {
                core.conn.execute(
                    "UPDATE rules SET position = ?1, enabled = ?2 WHERE key = ?3",
                    params![position as i64, rule.enabled, rule.key],
                )?;
            }
            Ok(())
        })
    }
}
