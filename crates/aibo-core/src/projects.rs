//! プロジェクト（06-projects）

use crate::{invalid, Core, Error, Result};
use chrono::{Months, NaiveDate};
use rusqlite::params;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub color: String,
    /// 小さいほど優先
    pub position: i64,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct ProjectInput {
    pub name: String,
    pub code: String,
    pub color: String,
}

impl Core {
    /// 優先順
    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, code, color, position, active FROM projects ORDER BY position, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Project {
                id: r.get(0)?,
                name: r.get(1)?,
                code: r.get(2)?,
                color: r.get(3)?,
                position: r.get(4)?,
                active: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn project(&self, id: i64) -> Result<Project> {
        self.projects()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or(Error::NotFound)
    }

    /// 設定画面の一覧に出すアーカイブ済みプロジェクト（優先順）。
    /// アーカイブから1か月以上たち、直近6か月の実績がないもの（過去プロジェクト）は除く
    pub fn listed_archived_projects(&self, today: NaiveDate) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM projects
             WHERE active=0 AND archived_date<=?1
               AND NOT EXISTS (SELECT 1 FROM entries WHERE project_id=projects.id AND date>=?2)",
        )?;
        let past = stmt
            .query_map(
                params![today - Months::new(1), today - Months::new(6)],
                |r| r.get(0),
            )?
            .collect::<std::result::Result<Vec<i64>, _>>()?;
        Ok(self
            .projects()?
            .into_iter()
            .filter(|p| !p.active && !past.contains(&p.id))
            .collect())
    }

    /// id がなければ末尾に追加する
    pub fn save_project(&mut self, id: Option<i64>, input: &ProjectInput) -> Result<i64> {
        let name = input.name.trim();
        if name.is_empty() {
            return invalid("名称を入力してください");
        }
        let color = &input.color;
        if color.len() != 7
            || !color.starts_with('#')
            || !color[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return invalid("色は #rrggbb の形にしてください");
        }
        match id {
            Some(id) => {
                let changed = self.conn.execute(
                    "UPDATE projects SET name=?1, code=?2, color=?3 WHERE id=?4",
                    params![name, input.code, color, id],
                )?;
                if changed == 0 {
                    return Err(Error::NotFound);
                }
                Ok(id)
            }
            None => {
                self.conn.execute(
                    "INSERT INTO projects(name, code, color, position)
                     VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position), 0) + 1 FROM projects))",
                    params![name, input.code, color],
                )?;
                Ok(self.conn.last_insert_rowid())
            }
        }
    }

    /// ひとつ上の使用中プロジェクトと入れ替える
    pub fn move_project_up(&mut self, id: i64) -> Result<()> {
        let target = self.project(id)?;
        let Some(above) = self
            .projects()?
            .into_iter()
            .take_while(|p| p.id != id)
            .filter(|p| p.active)
            .last()
        else {
            return Ok(());
        };
        self.atomic(|core| {
            for (project, position) in [(target.id, above.position), (above.id, target.position)] {
                core.conn.execute(
                    "UPDATE projects SET position=?1 WHERE id=?2",
                    params![position, project],
                )?;
            }
            Ok(())
        })
    }

    pub fn archive_project(&mut self, id: i64, today: NaiveDate) -> Result<()> {
        self.project(id)?;
        let count =
            |sql: &str| -> Result<i64> { Ok(self.conn.query_row(sql, [id], |r| r.get(0))?) };
        // 一括編集の下書きを反映した状態で数える
        let tasks = self
            .draft_tasks(chrono::NaiveDate::default())?
            .iter()
            .filter(|t| t.project_id == id && !t.is_done())
            .count() as i64;
        let recurrences = count("SELECT COUNT(*) FROM recurrences WHERE project_id=?1")?;
        let timer = count("SELECT COUNT(*) FROM timer WHERE project_id=?1")?;
        if tasks + recurrences + timer > 0 {
            let reasons: Vec<String> = [
                (tasks > 0).then(|| format!("未完了タスク {tasks}件")),
                (recurrences > 0).then(|| format!("定例 {recurrences}件")),
                (timer > 0).then(|| "計測中のタイマー".to_string()),
            ]
            .into_iter()
            .flatten()
            .collect();
            return invalid(format!(
                "アーカイブできません：{}があります。完了するか、別のプロジェクトに移してください",
                reasons.join("、")
            ));
        }
        if self
            .projects()?
            .iter()
            .filter(|p| p.active && p.id != id)
            .count()
            == 0
        {
            return invalid("使用中のプロジェクトが1件は必要です");
        }
        if self.settings()?.buffer_project_id == Some(id) {
            return invalid("バッファのプロジェクトはアーカイブできません");
        }
        self.conn.execute(
            "UPDATE projects SET active=0, archived_date=?1 WHERE id=?2",
            params![today, id],
        )?;
        Ok(())
    }

    /// どこからも使われていないプロジェクトを消す。使ったものはアーカイブする
    pub fn delete_project(&mut self, id: i64) -> Result<()> {
        let target = self.project(id)?;
        let count =
            |sql: &str| -> Result<i64> { Ok(self.conn.query_row(sql, [id], |r| r.get(0))?) };
        // 保存済みのタスクと、一括編集の下書きで移してきたタスクの多いほう
        let saved = count("SELECT COUNT(*) FROM tasks WHERE project_id=?1")?;
        let drafted = self
            .draft_tasks(chrono::NaiveDate::default())?
            .iter()
            .filter(|t| t.project_id == id)
            .count() as i64;
        let tasks = saved.max(drafted);
        let entries = count("SELECT COUNT(*) FROM entries WHERE project_id=?1")?;
        let recurrences = count("SELECT COUNT(*) FROM recurrences WHERE project_id=?1")?;
        let timer = count("SELECT COUNT(*) FROM timer WHERE project_id=?1")?;
        let reasons: Vec<String> = [
            (tasks > 0).then(|| format!("タスク {tasks}件")),
            (entries > 0).then(|| format!("実績 {entries}件")),
            (recurrences > 0).then(|| format!("定例 {recurrences}件")),
            (timer > 0).then(|| "計測中のタイマー".to_string()),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !reasons.is_empty() {
            return invalid(format!(
                "削除できません：{}があります。残す場合はアーカイブしてください",
                reasons.join("、")
            ));
        }
        if target.active && self.projects()?.iter().filter(|p| p.active).count() < 2 {
            return invalid("使用中のプロジェクトが1件は必要です");
        }
        if self.settings()?.buffer_project_id == Some(id) {
            return invalid("バッファのプロジェクトは削除できません");
        }
        self.conn
            .execute("DELETE FROM projects WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn restore_project(&mut self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET active=1, archived_date=NULL WHERE id=?1",
            [id],
        )?;
        Ok(())
    }
}
