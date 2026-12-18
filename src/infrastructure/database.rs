use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{bail, Context, Result};
use chrono::{Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::import::{CategoryImportQuestion, ImportQuestion};
use crate::domain::question::{Question, QuestionOption};
use crate::domain::result::Evaluation;
use crate::domain::{Category, PackageSummary};

#[derive(Debug, Clone, Copy, Default)]
pub struct AnswerState {
    pub selected_option_id: Option<i64>,
    pub marked_for_review: bool,
}

pub struct Database {
    pub connection: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Arc<Self>> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let connection = Connection::open(path).context("Cannot open SQLite database")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )?;
        let initial_applied = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version=1)",
            [],
            |row| row.get::<_, bool>(0),
        )?;
        if !initial_applied {
            connection.execute_batch(include_str!("../../migrations/001_initial.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations(version, applied_at) VALUES (1, ?)",
                [Utc::now().to_rfc3339()],
            )?;
        }
        Ok(Arc::new(Self {
            connection: Mutex::new(connection),
        }))
    }

    pub fn package_list(&self) -> Result<Vec<PackageSummary>> {
        let db = self.connection.lock().unwrap();
        let mut stmt = db.prepare(
            "SELECT p.id, p.name, p.description, p.created_at,
                    COALESCE(SUM(CASE WHEN q.category='TWK' THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN q.category='TIU' THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN q.category='TKP' THEN 1 ELSE 0 END),0)
             FROM packages p LEFT JOIN questions q ON q.package_id=p.id
             GROUP BY p.id ORDER BY p.updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PackageSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                created_at: row.get(3)?,
                twk: row.get(4)?,
                tiu: row.get(5)?,
                tkp: row.get(6)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn create_package(&self, name: &str, description: &str) -> Result<i64> {
        if name.trim().is_empty() {
            bail!("Nama paket tidak boleh kosong");
        }
        let db = self.connection.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        db.execute(
            "INSERT INTO packages(name, description, created_at, updated_at) VALUES (?, ?, ?, ?)",
            params![name.trim(), description.trim(), now, now],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn update_package(&self, id: i64, name: &str, description: &str) -> Result<()> {
        if name.trim().is_empty() {
            bail!("Nama paket tidak boleh kosong");
        }
        let db = self.connection.lock().unwrap();
        db.execute(
            "UPDATE packages SET name=?, description=?, updated_at=? WHERE id=?",
            params![name.trim(), description.trim(), Utc::now().to_rfc3339(), id],
        )?;
        Ok(())
    }

    pub fn delete_package(&self, id: i64) -> Result<()> {
        let db = self.connection.lock().unwrap();
        db.execute("DELETE FROM packages WHERE id=?", params![id])?;
        Ok(())
    }

    pub fn import_category_questions(
        &self,
        package_id: i64,
        expected_category: &str,
        questions: Vec<CategoryImportQuestion>,
    ) -> Result<usize> {
        let category = Category::from_str(expected_category)
            .ok_or_else(|| anyhow::anyhow!("Kategori import tidak valid: {expected_category}"))?;
        if questions.is_empty() {
            bail!("File JSON tidak berisi soal");
        }
        for (index, question) in questions.iter().enumerate() {
            if let Some(actual) = question.category.as_deref() {
                if actual != expected_category {
                    bail!(
                        "Soal {} memiliki kategori {}, padahal file ini diimpor sebagai {}",
                        index + 1,
                        actual,
                        expected_category
                    );
                }
            }
        }
        let questions: Vec<ImportQuestion> = questions
            .into_iter()
            .map(|question| question.into_question(expected_category))
            .collect();
        validate_questions(&questions)?;
        let count_to_add = questions.len() as i64;
        let limit = match category {
            Category::TWK => 30,
            Category::TIU => 35,
            Category::TKP => 45,
        };

        let mut db = self.connection.lock().unwrap();
        let tx = db.transaction()?;
        let package_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM packages WHERE id=?)",
            params![package_id],
            |row| row.get(0),
        )?;
        if !package_exists {
            bail!("Paket soal tidak ditemukan");
        }
        let existing_count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM questions WHERE package_id=? AND category=?",
            params![package_id, expected_category],
            |row| row.get(0),
        )?;
        if existing_count + count_to_add > limit {
            bail!(
                "Jumlah {} melebihi batas {} soal. Saat ini {} soal, tersedia {} slot.",
                expected_category,
                limit,
                existing_count,
                limit - existing_count
            );
        }
        let mut position: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM questions WHERE package_id=?",
            params![package_id],
            |row| row.get(0),
        )?;
        for question in &questions {
            tx.execute(
                "INSERT INTO questions(package_id, category, prompt, explanation, position)
                 VALUES (?, ?, ?, ?, ?)",
                params![
                    package_id,
                    question.category,
                    question.prompt,
                    question.explanation,
                    position
                ],
            )?;
            position += 1;
            let question_id = tx.last_insert_rowid();
            for (option_index, option) in question.options.iter().enumerate() {
                tx.execute(
                    "INSERT INTO options(question_id, label, text, is_correct, tkp_score, position)
                     VALUES (?, ?, ?, ?, ?, ?)",
                    params![
                        question_id,
                        option.label,
                        option.text,
                        option.is_correct as i64,
                        option.tkp_score,
                        option_index
                    ],
                )?;
            }
        }
        tx.execute(
            "UPDATE packages SET updated_at=? WHERE id=?",
            params![Utc::now().to_rfc3339(), package_id],
        )?;
        tx.commit()?;
        Ok(count_to_add as usize)
    }

    pub fn start_simulation(&self, package_id: i64) -> Result<i64> {
        let db = self.connection.lock().unwrap();
        let running_count: i64 = db.query_row(
            "SELECT COUNT(*) FROM simulations WHERE status='RUNNING'",
            [],
            |row| row.get(0),
        )?;
        if running_count > 0 {
            bail!("Selesaikan simulasi yang sedang berjalan terlebih dahulu");
        }
        let counts: (i64, i64, i64) = db.query_row(
            "SELECT
                COALESCE(SUM(CASE WHEN category='TWK' THEN 1 ELSE 0 END),0),
                COALESCE(SUM(CASE WHEN category='TIU' THEN 1 ELSE 0 END),0),
                COALESCE(SUM(CASE WHEN category='TKP' THEN 1 ELSE 0 END),0)
             FROM questions WHERE package_id=?",
            params![package_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        if counts != (30, 35, 45) {
            bail!("Paket belum lengkap: TWK 30, TIU 35, TKP 45");
        }
        let now = Utc::now();
        let duration = 100 * 60;
        db.execute(
            "INSERT INTO simulations(package_id, status, started_at, ends_at, duration_seconds)
             VALUES (?, 'RUNNING', ?, ?, ?)",
            params![
                package_id,
                now.to_rfc3339(),
                (now + Duration::seconds(duration)).to_rfc3339(),
                duration
            ],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn resume_running(&self) -> Result<Option<(i64, i64)>> {
        let db = self.connection.lock().unwrap();
        db.query_row(
            "SELECT id, package_id FROM simulations WHERE status='RUNNING' ORDER BY started_at DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional().map_err(Into::into)
    }

    pub fn get_simulation_end(&self, simulation_id: i64) -> Result<String> {
        let db = self.connection.lock().unwrap();
        db.query_row(
            "SELECT ends_at FROM simulations WHERE id=?",
            params![simulation_id],
            |row| row.get(0),
        )
        .map_err(Into::into)
    }

    pub fn simulation_status(&self, simulation_id: i64) -> Result<String> {
        let db = self.connection.lock().unwrap();
        db.query_row(
            "SELECT status FROM simulations WHERE id=?",
            params![simulation_id],
            |row| row.get(0),
        )
        .map_err(Into::into)
    }

    pub fn questions_for_package(&self, package_id: i64) -> Result<Vec<Question>> {
        let db = self.connection.lock().unwrap();
        let mut stmt = db.prepare(
            "SELECT id, category, prompt FROM questions
             WHERE package_id=? ORDER BY position",
        )?;
        let question_rows = stmt.query_map(params![package_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut questions = Vec::new();
        for row in question_rows {
            let (id, category, prompt) = row?;
            let mut option_stmt = db.prepare(
                "SELECT id, label, text FROM options
                 WHERE question_id=? ORDER BY position",
            )?;
            let options = option_stmt
                .query_map(params![id], |option| {
                    Ok(QuestionOption {
                        id: option.get(0)?,
                        label: option.get(1)?,
                        text: option.get(2)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            questions.push(Question {
                id,
                category,
                prompt,
                options,
            });
        }
        Ok(questions)
    }

    pub fn save_answer(
        &self,
        simulation_id: i64,
        question_id: i64,
        option_id: Option<i64>,
    ) -> Result<()> {
        let db = self.connection.lock().unwrap();
        self.validate_answer_target(&db, simulation_id, question_id, option_id)?;
        db.execute(
            "INSERT INTO answers(simulation_id, question_id, selected_option_id, marked_for_review, answered_at)
             VALUES (?, ?, ?, 0, ?)
             ON CONFLICT(simulation_id, question_id) DO UPDATE SET
               selected_option_id=excluded.selected_option_id,
               answered_at=excluded.answered_at",
            params![simulation_id, question_id, option_id, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn toggle_review(&self, simulation_id: i64, question_id: i64) -> Result<bool> {
        let db = self.connection.lock().unwrap();
        self.validate_answer_target(&db, simulation_id, question_id, None)?;
        db.execute(
            "INSERT INTO answers(simulation_id, question_id, marked_for_review, answered_at)
             VALUES (?, ?, 1, NULL)
             ON CONFLICT(simulation_id, question_id) DO UPDATE SET
               marked_for_review=CASE marked_for_review WHEN 1 THEN 0 ELSE 1 END",
            params![simulation_id, question_id],
        )?;
        db.query_row(
            "SELECT marked_for_review FROM answers WHERE simulation_id=? AND question_id=?",
            params![simulation_id, question_id],
            |row| Ok(row.get::<_, i64>(0)? != 0),
        )
        .map_err(Into::into)
    }

    fn validate_answer_target(
        &self,
        db: &Connection,
        simulation_id: i64,
        question_id: i64,
        option_id: Option<i64>,
    ) -> Result<()> {
        let target: Option<String> = db
            .query_row(
                "SELECT s.ends_at FROM simulations s
                 JOIN questions q ON q.package_id=s.package_id
                 WHERE s.id=? AND s.status='RUNNING' AND q.id=?
                   AND (? IS NULL OR EXISTS(
                     SELECT 1 FROM options o WHERE o.id=? AND o.question_id=q.id
                   ))",
                params![simulation_id, question_id, option_id, option_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(ends_at) = target else {
            bail!("Soal atau opsi tidak valid untuk simulasi yang sedang berjalan");
        };
        let deadline = chrono::DateTime::parse_from_rfc3339(&ends_at)
            .context("Waktu akhir simulasi tidak valid")?;
        if deadline.with_timezone(&Utc) <= Utc::now() {
            bail!("Waktu simulasi telah habis");
        }
        Ok(())
    }

    pub fn answer_states(&self, simulation_id: i64) -> Result<HashMap<i64, AnswerState>> {
        let db = self.connection.lock().unwrap();
        let mut stmt = db.prepare(
            "SELECT question_id, selected_option_id, marked_for_review
             FROM answers WHERE simulation_id=?",
        )?;
        let rows = stmt.query_map(params![simulation_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                AnswerState {
                    selected_option_id: row.get(1)?,
                    marked_for_review: row.get::<_, i64>(2)? != 0,
                },
            ))
        })?;
        rows.collect::<rusqlite::Result<HashMap<_, _>>>()
            .map_err(Into::into)
    }

    pub fn submit_simulation(&self, simulation_id: i64, expired: bool) -> Result<Evaluation> {
        let mut db = self.connection.lock().unwrap();
        let tx = db.transaction()?;
        let status: String = tx.query_row(
            "SELECT status FROM simulations WHERE id=?",
            params![simulation_id],
            |row| row.get(0),
        )?;
        if status != "RUNNING" {
            bail!("Simulasi sudah diselesaikan");
        }
        let package_id: i64 = tx.query_row(
            "SELECT package_id FROM simulations WHERE id=?",
            params![simulation_id],
            |row| row.get(0),
        )?;
        let ends_at: String = tx.query_row(
            "SELECT ends_at FROM simulations WHERE id=?",
            params![simulation_id],
            |row| row.get(0),
        )?;
        let deadline = chrono::DateTime::parse_from_rfc3339(&ends_at)
            .context("Waktu akhir simulasi tidak valid")?;
        let expired = expired || deadline.with_timezone(&Utc) <= Utc::now();
        let mut evaluation = Evaluation::default();
        let mut stmt = tx.prepare(
            "SELECT q.category, o.is_correct, o.tkp_score, a.selected_option_id
             FROM questions q
             LEFT JOIN answers a ON a.question_id=q.id AND a.simulation_id=?
             LEFT JOIN options o ON o.id=a.selected_option_id
             WHERE q.package_id=?",
        )?;
        let rows = stmt.query_map(params![simulation_id, package_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        })?;
        for row in rows {
            let (category, is_correct, tkp_score, selected) = row?;
            if selected.is_none() {
                evaluation.unanswered_count += 1;
            } else if category == "TKP" {
                evaluation.tkp_score += tkp_score.unwrap_or(0);
            } else if is_correct == Some(1) {
                evaluation.correct_count += 1;
                if category == "TWK" {
                    evaluation.twk_score += 5;
                }
                if category == "TIU" {
                    evaluation.tiu_score += 5;
                }
            } else {
                evaluation.wrong_count += 1;
            }
        }
        drop(stmt);
        evaluation.total_score = evaluation.twk_score + evaluation.tiu_score + evaluation.tkp_score;
        let new_status = if expired { "EXPIRED" } else { "SUBMITTED" };
        tx.execute(
            "UPDATE simulations SET status=?, submitted_at=? WHERE id=?",
            params![new_status, Utc::now().to_rfc3339(), simulation_id],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO simulation_results
             (simulation_id, twk_score, tiu_score, tkp_score, total_score, correct_count, wrong_count, unanswered_count)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![simulation_id, evaluation.twk_score, evaluation.tiu_score,
                evaluation.tkp_score, evaluation.total_score, evaluation.correct_count,
                evaluation.wrong_count, evaluation.unanswered_count],
        )?;
        tx.commit()?;
        Ok(evaluation)
    }

    pub fn get_result(&self, simulation_id: i64) -> Result<Evaluation> {
        let db = self.connection.lock().unwrap();
        db.query_row(
            "SELECT twk_score, tiu_score, tkp_score, total_score, correct_count, wrong_count, unanswered_count
             FROM simulation_results WHERE simulation_id=?",
            params![simulation_id],
            |row| Ok(Evaluation {
                twk_score: row.get(0)?,
                tiu_score: row.get(1)?,
                tkp_score: row.get(2)?,
                total_score: row.get(3)?,
                correct_count: row.get(4)?,
                wrong_count: row.get(5)?,
                unanswered_count: row.get(6)?,
            }),
        ).map_err(Into::into)
    }

    pub fn history(&self) -> Result<Vec<(i64, i64, String, String, i64, String)>> {
        let db = self.connection.lock().unwrap();
        let mut stmt = db.prepare(
            "SELECT s.id, s.package_id, p.name, s.status, r.total_score, s.submitted_at
             FROM simulations s JOIN packages p ON p.id=s.package_id
             JOIN simulation_results r ON r.simulation_id=s.id
             ORDER BY s.submitted_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get(4)?,
                row.get::<_, String>(5)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn review_question_statuses(&self, simulation_id: i64) -> Result<Vec<i32>> {
        let db = self.connection.lock().unwrap();
        let mut stmt = db.prepare(
            "SELECT CASE
                        WHEN selected.id IS NULL THEN 0
                        WHEN q.category='TKP' THEN CASE
                            WHEN selected.tkp_score=(
                                SELECT MAX(best.tkp_score)
                                FROM options best WHERE best.question_id=q.id
                            ) THEN 1 ELSE 2 END
                        WHEN selected.is_correct=1 THEN 1
                        ELSE 2
                    END
             FROM simulations s
             JOIN questions q ON q.package_id=s.package_id
             LEFT JOIN answers a ON a.simulation_id=s.id AND a.question_id=q.id
             LEFT JOIN options selected ON selected.id=a.selected_option_id
             WHERE s.id=?
             ORDER BY q.position",
        )?;
        let rows = stmt.query_map(params![simulation_id], |row| row.get(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn review_question_text(
        &self,
        simulation_id: i64,
        question_index: usize,
    ) -> Result<Option<String>> {
        let db = self.connection.lock().unwrap();
        let mut stmt = db.prepare(
            "SELECT q.position, q.category, q.prompt, q.explanation,
                    selected.label, selected.text, selected.tkp_score,
                    correct.label, correct.text, COALESCE(a.marked_for_review, 0)
             FROM simulations s
             JOIN questions q ON q.package_id=s.package_id
             LEFT JOIN answers a ON a.simulation_id=s.id AND a.question_id=q.id
             LEFT JOIN options selected ON selected.id=a.selected_option_id
             LEFT JOIN options correct ON correct.question_id=q.id AND (
                 correct.is_correct=1 OR (
                     q.category='TKP' AND correct.tkp_score=(
                         SELECT MAX(best.tkp_score) FROM options best WHERE best.question_id=q.id
                     )
                 )
             )
             WHERE s.id=?
             ORDER BY q.position
             LIMIT 1 OFFSET ?",
        )?;
        let question = stmt
            .query_row(params![simulation_id, question_index as i64], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            })
            .optional()?;

        Ok(question.map(
            |(
                position,
                category,
                prompt,
                explanation,
                selected_label,
                selected_text,
                selected_score,
                correct_label,
                correct_text,
                marked_for_review,
            )| {
                format!(
                    "{}. [{}] {}{}\n\nJawaban Anda:\n{}\n\nJawaban benar:\n{}\n\nPembahasan:\n{}",
                    position + 1,
                    category,
                    prompt,
                    if marked_for_review != 0 {
                        " [Ditandai]"
                    } else {
                        ""
                    },
                    selected_label
                        .zip(selected_text)
                        .map(|(label, text)| {
                            let score = selected_score
                                .map(|score| format!(" (skor {score})"))
                                .unwrap_or_default();
                            format!("{label}. {text}{score}")
                        })
                        .unwrap_or_else(|| "Belum dijawab".to_owned()),
                    correct_label
                        .zip(correct_text)
                        .map(|(label, text)| format!("{label}. {text}"))
                        .unwrap_or_else(|| "Lihat bobot opsi TKP".to_owned()),
                    if explanation.trim().is_empty() {
                        "Tidak tersedia"
                    } else {
                        &explanation
                    }
                )
            },
        ))
    }
}

pub fn validate_questions(questions: &[ImportQuestion]) -> Result<()> {
    for (question_index, question) in questions.iter().enumerate() {
        let category = Category::from_str(&question.category).ok_or_else(|| {
            anyhow::anyhow!(
                "Soal {}: kategori '{}' tidak valid",
                question_index + 1,
                question.category
            )
        })?;
        if question.prompt.trim().is_empty() {
            bail!("Soal {}: prompt tidak boleh kosong", question_index + 1);
        }
        if question.options.is_empty() || question.options.len() > 5 {
            bail!("Soal {}: jumlah opsi harus 1 sampai 5", question_index + 1);
        }

        let mut labels = std::collections::HashSet::new();
        if category == Category::TWK || category == Category::TIU {
            let correct = question
                .options
                .iter()
                .filter(|option| option.is_correct)
                .count();
            if correct != 1 {
                bail!(
                    "Soal {}: TWK/TIU harus memiliki tepat satu jawaban benar",
                    question_index + 1
                );
            }
            if question
                .options
                .iter()
                .any(|option| option.tkp_score.is_some())
            {
                bail!(
                    "Soal {}: TWK/TIU tidak boleh menggunakan tkp_score",
                    question_index + 1
                );
            }
        } else {
            let mut scores = std::collections::HashSet::new();
            for option in &question.options {
                if option.is_correct {
                    bail!(
                        "Soal {}: TKP menggunakan tkp_score, bukan is_correct",
                        question_index + 1
                    );
                }
                match option.tkp_score {
                    Some(score) if (1..=5).contains(&score) && scores.insert(score) => {}
                    _ => bail!(
                        "Soal {}: bobot TKP harus unik dan bernilai 1 sampai 5",
                        question_index + 1
                    ),
                }
            }
        }

        for option in &question.options {
            if option.label.trim().is_empty() || option.text.trim().is_empty() {
                bail!(
                    "Soal {}: label dan text opsi tidak boleh kosong",
                    question_index + 1
                );
            }
            if !labels.insert(option.label.trim().to_uppercase()) {
                bail!("Soal {}: label opsi duplikat", question_index + 1);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::import::{CategoryImportFile, CategoryImportQuestion, ImportOption};

    fn category_questions(category: &str, count: usize) -> Vec<CategoryImportQuestion> {
        (0..count)
            .map(|index| {
                let options = if category == "TKP" {
                    vec![
                        ImportOption {
                            label: "A".into(),
                            text: "Skor tertinggi".into(),
                            is_correct: false,
                            tkp_score: Some(5),
                        },
                        ImportOption {
                            label: "B".into(),
                            text: "Skor terendah".into(),
                            is_correct: false,
                            tkp_score: Some(1),
                        },
                    ]
                } else {
                    vec![
                        ImportOption {
                            label: "A".into(),
                            text: "Benar".into(),
                            is_correct: true,
                            tkp_score: None,
                        },
                        ImportOption {
                            label: "B".into(),
                            text: "Salah".into(),
                            is_correct: false,
                            tkp_score: None,
                        },
                    ]
                };
                CategoryImportQuestion {
                    category: None,
                    prompt: format!("Pertanyaan {category} {index}"),
                    explanation: "Penjelasan".into(),
                    options,
                }
            })
            .collect()
    }

    fn add_complete_package(database: &Database) -> i64 {
        let package_id = database.create_package("Paket uji", "").unwrap();
        for (category, count) in [("TWK", 30), ("TIU", 35), ("TKP", 45)] {
            database
                .import_category_questions(
                    package_id,
                    category,
                    category_questions(category, count),
                )
                .unwrap();
        }
        package_id
    }

    #[test]
    fn import_validation_rejects_multiple_correct_answers() {
        let mut questions = category_questions("TWK", 1)
            .into_iter()
            .map(|question| question.into_question("TWK"))
            .collect::<Vec<_>>();
        questions[0].options[1].is_correct = true;
        assert!(validate_questions(&questions)
            .unwrap_err()
            .to_string()
            .contains("tepat satu"));
    }

    #[test]
    fn incomplete_package_cannot_start_simulation() {
        let database = Database::open(Path::new(":memory:")).unwrap();
        let package_id = database.create_package("Belum lengkap", "").unwrap();
        assert!(database
            .start_simulation(package_id)
            .unwrap_err()
            .to_string()
            .contains("belum lengkap"));
    }

    #[test]
    fn simulation_evaluates_categories_and_unanswered_questions() {
        let database = Database::open(Path::new(":memory:")).unwrap();
        let package_id = add_complete_package(&database);
        let simulation_id = database.start_simulation(package_id).unwrap();
        let questions = database.questions_for_package(package_id).unwrap();
        for question in questions.iter().take(2) {
            database
                .save_answer(simulation_id, question.id, Some(question.options[0].id))
                .unwrap();
        }

        let tkp = questions
            .iter()
            .find(|question| question.category == "TKP")
            .unwrap();
        database
            .save_answer(simulation_id, tkp.id, Some(tkp.options[0].id))
            .unwrap();
        let marked_question = &questions[4];
        assert!(database
            .toggle_review(simulation_id, marked_question.id)
            .unwrap());
        assert!(
            database.answer_states(simulation_id).unwrap()[&marked_question.id].marked_for_review
        );

        let result = database.submit_simulation(simulation_id, false).unwrap();
        assert_eq!(result.total_score, 15);
        assert_eq!(result.correct_count, 2);
        assert_eq!(result.unanswered_count, 107);
        assert!(database.submit_simulation(simulation_id, false).is_err());
        let review = database
            .review_question_text(simulation_id, 0)
            .unwrap()
            .unwrap();
        assert!(review.contains("Pertanyaan TWK 0"));
        assert!(review.contains("Jawaban Anda:\nA. Benar"));
        assert!(review.contains("Jawaban benar:\nA. Benar"));
        assert!(review.contains("Pembahasan:\nPenjelasan"));
        assert!(database
            .review_question_text(simulation_id, 4)
            .unwrap()
            .unwrap()
            .contains("[Ditandai]"));
    }

    #[test]
    fn review_pagination_fetches_selected_question_and_marks_answer_status() {
        let database = Database::open(Path::new(":memory:")).unwrap();
        let package_id = add_complete_package(&database);
        let simulation_id = database.start_simulation(package_id).unwrap();
        let questions = database.questions_for_package(package_id).unwrap();
        database
            .save_answer(
                simulation_id,
                questions[0].id,
                Some(questions[0].options[1].id),
            )
            .unwrap();

        let statuses = database.review_question_statuses(simulation_id).unwrap();
        assert_eq!(statuses.len(), 110);
        assert_eq!(statuses[0], 2);
        assert_eq!(statuses[1], 0);

        let review = database
            .review_question_text(simulation_id, 0)
            .unwrap()
            .unwrap();
        assert!(review.contains("Jawaban Anda:\nB. Salah"));
        assert!(review.contains("Jawaban benar:\nA. Benar"));
        assert!(database
            .review_question_text(simulation_id, 110)
            .unwrap()
            .is_none());
    }

    #[test]
    fn category_import_appends_to_package_and_enforces_category_limit_atomically() {
        let database = Database::open(Path::new(":memory:")).unwrap();
        let package_id = database.create_package("Paket parsial", "").unwrap();
        let json = r#"[
            {
                "prompt": "Pertanyaan TWK",
                "options": [
                    {"label": "A", "text": "Benar", "is_correct": true},
                    {"label": "B", "text": "Salah", "is_correct": false}
                ]
            }
        ]"#;
        let questions = serde_json::from_str::<CategoryImportFile>(json)
            .unwrap()
            .into_questions();
        assert_eq!(
            database
                .import_category_questions(package_id, "TWK", questions)
                .unwrap(),
            1
        );

        let oversized: Vec<_> = (0..30)
            .map(|_| CategoryImportQuestion {
                category: None,
                prompt: "Pertanyaan TWK".into(),
                explanation: String::new(),
                options: vec![
                    ImportOption {
                        label: "A".into(),
                        text: "Benar".into(),
                        is_correct: true,
                        tkp_score: None,
                    },
                    ImportOption {
                        label: "B".into(),
                        text: "Salah".into(),
                        is_correct: false,
                        tkp_score: None,
                    },
                ],
            })
            .collect();
        assert!(database
            .import_category_questions(package_id, "TWK", oversized)
            .unwrap_err()
            .to_string()
            .contains("melebihi batas"));
        let package = database.package_list().unwrap().remove(0);
        assert_eq!(package.twk, 1);
        assert_eq!(package.tiu, 0);
        assert_eq!(package.tkp, 0);
    }

    #[test]
    fn category_import_rejects_mismatched_category() {
        let database = Database::open(Path::new(":memory:")).unwrap();
        let package_id = database.create_package("Paket parsial", "").unwrap();
        let questions = vec![CategoryImportQuestion {
            category: Some("TIU".into()),
            prompt: "Pertanyaan".into(),
            explanation: String::new(),
            options: vec![
                ImportOption {
                    label: "A".into(),
                    text: "Benar".into(),
                    is_correct: true,
                    tkp_score: None,
                },
                ImportOption {
                    label: "B".into(),
                    text: "Salah".into(),
                    is_correct: false,
                    tkp_score: None,
                },
            ],
        }];
        assert!(database
            .import_category_questions(package_id, "TWK", questions)
            .unwrap_err()
            .to_string()
            .contains("padahal file ini diimpor sebagai TWK"));
        assert_eq!(database.package_list().unwrap()[0].total(), 0);
    }

    #[test]
    fn question_validation_rejects_duplicate_labels_and_tkp_scores() {
        let mut duplicate_labels = category_questions("TWK", 1)
            .into_iter()
            .map(|question| question.into_question("TWK"))
            .collect::<Vec<_>>();
        duplicate_labels[0].options[1].label = "a".into();
        assert!(validate_questions(&duplicate_labels)
            .unwrap_err()
            .to_string()
            .contains("label opsi duplikat"));

        let mut duplicate_tkp_scores = category_questions("TKP", 1)
            .into_iter()
            .map(|question| question.into_question("TKP"))
            .collect::<Vec<_>>();
        duplicate_tkp_scores[0].options[1].tkp_score = Some(5);
        assert!(validate_questions(&duplicate_tkp_scores)
            .unwrap_err()
            .to_string()
            .contains("bobot TKP"));
    }

    #[test]
    fn submission_after_deadline_is_marked_expired() {
        let database = Database::open(Path::new(":memory:")).unwrap();
        let package_id = add_complete_package(&database);
        let simulation_id = database.start_simulation(package_id).unwrap();
        database
            .connection
            .lock()
            .unwrap()
            .execute(
                "UPDATE simulations SET ends_at=? WHERE id=?",
                params![
                    (Utc::now() - Duration::seconds(1)).to_rfc3339(),
                    simulation_id
                ],
            )
            .unwrap();

        let question = database
            .questions_for_package(package_id)
            .unwrap()
            .remove(0);
        assert!(database
            .save_answer(simulation_id, question.id, Some(question.options[0].id))
            .unwrap_err()
            .to_string()
            .contains("habis"));
        assert!(database
            .toggle_review(simulation_id, question.id)
            .unwrap_err()
            .to_string()
            .contains("habis"));
        database.submit_simulation(simulation_id, false).unwrap();
        assert_eq!(
            database.simulation_status(simulation_id).unwrap(),
            "EXPIRED"
        );
    }
}
