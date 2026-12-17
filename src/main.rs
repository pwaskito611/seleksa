mod application;
mod domain;
mod infrastructure;
mod ui;

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Local};
use slint::{ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::domain::import::ImportPackage;
use crate::domain::question::Question;
use crate::domain::PackageSummary;
use crate::infrastructure::database::Database;

slint::include_modules!();

struct AppState {
    packages: Vec<PackageSummary>,
    selected_package: Option<i64>,
    active_simulation: Option<i64>,
    questions: Vec<Question>,
    selected_question: usize,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            packages: Vec::new(),
            selected_package: None,
            active_simulation: None,
            questions: Vec::new(),
            selected_question: 0,
        }
    }
}

fn string_model(values: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::from(Rc::new(VecModel::from(
        values
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    )))
}

fn format_datetime(value: &str) -> String {
    DateTime::parse_from_rfc3339(value)
        .map(|datetime| {
            datetime
                .with_timezone(&Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| value.to_owned())
}

fn refresh_packages(window: &MainWindow, database: &Database, state: &mut AppState) {
    match application::package_service::list(database) {
        Ok(packages) => {
            let values = packages
                .iter()
                .map(|package| {
                    let status = if package.is_complete() {
                        "Lengkap"
                    } else {
                        "Tidak lengkap"
                    };
                    format!(
                        "{}  |  TWK {}  TIU {}  TKP {}  |  {}  |  {}",
                        package.name,
                        package.twk,
                        package.tiu,
                        package.tkp,
                        status,
                        format_datetime(&package.created_at)
                    )
                })
                .collect();
            window.set_package_list(string_model(values));
            state.packages = packages;
            if let Some(selected_id) = state.selected_package {
                if let Some(index) = state
                    .packages
                    .iter()
                    .position(|package| package.id == selected_id)
                {
                    window.set_selected_package(index as i32);
                } else {
                    state.selected_package = None;
                    window.set_selected_package(-1);
                }
            }
            window.set_status_text("Paket siap dikelola.".into());
        }
        Err(error) => {
            window.set_status_text(SharedString::from(format!("Gagal memuat paket: {error}")))
        }
    }
}

fn load_question(window: &MainWindow, database: &Database, state: &mut AppState) {
    let Some(simulation_id) = state.active_simulation else {
        return;
    };
    if state.selected_question >= state.questions.len() {
        state.selected_question = 0;
    }
    let question = &state.questions[state.selected_question];
    window.set_progress_text(SharedString::from(format!(
        "Soal {} dari {} - {}",
        state.selected_question + 1,
        state.questions.len(),
        question.category
    )));
    window.set_question_text(SharedString::from(format!(
        "{}. {}",
        state.selected_question + 1,
        question.prompt
    )));

    let answers = match database.answer_states(simulation_id) {
        Ok(answers) => answers,
        Err(error) => {
            window.set_status_text(SharedString::from(format!(
                "Gagal memuat status jawaban: {error}"
            )));
            return;
        }
    };
    let current_answer = answers.get(&question.id).copied().unwrap_or_default();
    window.set_review_button_text(
        if current_answer.marked_for_review {
            "Hapus tanda"
        } else {
            "Tandai"
        }
        .into(),
    );
    let mut options = Vec::new();
    for option in &question.options {
        let selected = current_answer.selected_option_id == Some(option.id);
        options.push(format!(
            "{} {}. {}",
            if selected { "[x]" } else { "[ ]" },
            option.label,
            option.text
        ));
    }
    window.set_option_list(string_model(options));

    let navigator = state
        .questions
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let answer = answers.get(&item.id).copied().unwrap_or_default();
            let answered = if answer.selected_option_id.is_some() {
                "[x]"
            } else {
                "[ ]"
            };
            let marked = if answer.marked_for_review { " *" } else { "" };
            format!("{} {}{}", index + 1, answered, marked)
        })
        .collect();
    window.set_navigator_list(string_model(navigator));
    window.set_selected_question(state.selected_question as i32);

    match current_answer.selected_option_id {
        Some(option_id) => {
            if let Some(index) = question
                .options
                .iter()
                .position(|option| option.id == option_id)
            {
                window.set_status_text(SharedString::from(format!(
                    "Jawaban tersimpan: {}{}",
                    question.options[index].label,
                    if current_answer.marked_for_review {
                        " | Ditandai untuk ditinjau"
                    } else {
                        ""
                    }
                )));
            }
        }
        None => window.set_status_text(SharedString::from(if current_answer.marked_for_review {
            "Belum dijawab | Ditandai untuk ditinjau"
        } else {
            "Belum ada jawaban untuk soal ini."
        })),
    }
}

fn submit_result(
    window: &MainWindow,
    database: &Database,
    state: &mut AppState,
    simulation_id: i64,
    expired: bool,
) {
    match database.submit_simulation(simulation_id, expired) {
        Ok(result) => {
            state.active_simulation = None;
            window.set_page("result".into());
            window.set_result_text(SharedString::from(format!(
                "Skor total: {} | TWK: {} | TIU: {} | TKP: {}\nBenar: {} | Salah: {} | Kosong: {}",
                result.total_score,
                result.twk_score,
                result.tiu_score,
                result.tkp_score,
                result.correct_count,
                result.wrong_count,
                result.unanswered_count
            )));
            let status = match database.simulation_status(simulation_id) {
                Ok(status) if status == "EXPIRED" || expired => {
                    "Status: otomatis dikumpulkan karena waktu habis."
                }
                Ok(_) => "Status: dikumpulkan manual.",
                Err(error) => {
                    window.set_status_text(SharedString::from(format!(
                        "Gagal membaca status simulasi: {error}"
                    )));
                    "Status simulasi tidak diketahui."
                }
            };
            match database.review_text(simulation_id) {
                Ok(review) => {
                    window.set_review_text(SharedString::from(format!("{status}\n\n{review}")))
                }
                Err(error) => {
                    window.set_review_text(SharedString::from(status));
                    window.set_status_text(SharedString::from(format!(
                        "Gagal memuat review: {error}"
                    )));
                }
            }
        }
        Err(error) => window.set_status_text(SharedString::from(format!(
            "Gagal mengumpulkan simulasi: {error}"
        ))),
    }
}

fn main() -> anyhow::Result<()> {
    let data_dir = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("Direktori data aplikasi tidak tersedia"))?
        .join("seleksa");
    let database = Database::open(&data_dir.join("seleksa.sqlite"))?;
    let state = Arc::new(Mutex::new(AppState::default()));
    let window = MainWindow::new()?;
    refresh_packages(&window, &database, &mut state.lock().unwrap());

    let weak = window.as_weak();
    let database_refresh = database.clone();
    let state_refresh = state.clone();
    window.on_refresh_packages({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                refresh_packages(
                    &window,
                    &database_refresh,
                    &mut state_refresh.lock().unwrap(),
                );
            }
        }
    });

    let weak = window.as_weak();
    let database_create = database.clone();
    let state_create = state.clone();
    window.on_create_package({
        let weak = weak.clone();
        move |name, description| {
            if let Some(window) = weak.upgrade() {
                match application::package_service::create(
                    &database_create,
                    name.as_str(),
                    description.as_str(),
                ) {
                    Ok(_) => {
                        let mut state = state_create.lock().unwrap();
                        state.selected_package = None;
                        window.set_selected_package(-1);
                        window.set_selected_package_name("".into());
                        window.set_selected_package_description("".into());
                        refresh_packages(&window, &database_create, &mut state);
                    }
                    Err(error) => window.set_status_text(SharedString::from(error.to_string())),
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_edit = database.clone();
    let state_edit = state.clone();
    window.on_edit_package({
        let weak = weak.clone();
        move |name, description| {
            if let Some(window) = weak.upgrade() {
                let mut state = state_edit.lock().unwrap();
                if let Some(id) = state.selected_package {
                    match database_edit.update_package(id, name.as_str(), description.as_str()) {
                        Ok(_) => refresh_packages(&window, &database_edit, &mut state),
                        Err(error) => window.set_status_text(SharedString::from(error.to_string())),
                    }
                } else {
                    window.set_status_text("Pilih paket terlebih dahulu.".into());
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_delete = database.clone();
    let state_delete = state.clone();
    window.on_delete_package({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                let mut state = state_delete.lock().unwrap();
                if let Some(id) = state.selected_package {
                    match database_delete.delete_package(id) {
                        Ok(_) => {
                            state.selected_package = None;
                            window.set_selected_package(-1);
                            window.set_selected_package_name("".into());
                            window.set_selected_package_description("".into());
                            refresh_packages(&window, &database_delete, &mut state);
                        }
                        Err(error) => window.set_status_text(SharedString::from(error.to_string())),
                    }
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_import = database.clone();
    let state_import = state.clone();
    window.on_import_json({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                let path = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .set_title("Pilih paket soal JSON")
                    .pick_file();
                if let Some(path) = path {
                    match std::fs::read_to_string(&path)
                        .map_err(anyhow::Error::from)
                        .and_then(|text| {
                            serde_json::from_str::<ImportPackage>(&text).map_err(Into::into)
                        })
                        .and_then(|package| database_import.import_package(&package))
                    {
                        Ok(_) => {
                            refresh_packages(
                                &window,
                                &database_import,
                                &mut state_import.lock().unwrap(),
                            );
                            window.set_status_text("Import JSON berhasil.".into());
                        }
                        Err(error) => window
                            .set_status_text(SharedString::from(format!("Import gagal: {error}"))),
                    }
                }
            }
        }
    });

    let weak = window.as_weak();
    let state_select = state.clone();
    window.on_select_package({
        let weak = weak.clone();
        move |index| {
            if let Some(window) = weak.upgrade() {
                let mut state = state_select.lock().unwrap();
                if let Some(package) = state.packages.get(index as usize).cloned() {
                    state.selected_package = Some(package.id);
                    window.set_selected_package_name(package.name.clone().into());
                    window.set_selected_package_description(package.description.clone().into());
                    window.set_status_text(SharedString::from(format!(
                        "Dipilih: {} - {} soal",
                        package.name,
                        package.total()
                    )));
                    window.set_selected_package(index);
                }
            }
        }
    });

    let weak = window.as_weak();
    let state_detail = state.clone();
    window.on_open_detail({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                let state = state_detail.lock().unwrap();
                if let Some(package) = state.packages.iter().find(|item| Some(item.id) == state.selected_package) {
                    window.set_detail_text(SharedString::from(format!(
                        "{}\n{}\nTWK: {} / 30  |  TIU: {} / 35  |  TKP: {} / 45\nTotal: {} / 110\nDibuat: {}",
                        package.name,
                        package.description,
                        package.twk,
                        package.tiu,
                        package.tkp,
                        package.total(),
                        format_datetime(&package.created_at)
                    )));
                    window.set_page("detail".into());
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_start = database.clone();
    let state_start = state.clone();
    window.on_start_simulation({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                let mut state = state_start.lock().unwrap();
                if let Some(package_id) = state.selected_package {
                    match database_start.questions_for_package(package_id) {
                        Ok(questions) => match database_start.start_simulation(package_id) {
                            Ok(simulation_id) => {
                                state.active_simulation = Some(simulation_id);
                                state.questions = questions;
                                state.selected_question = 0;
                                window.set_page("simulation".into());
                                load_question(&window, &database_start, &mut state);
                            }
                            Err(error) => {
                                window.set_status_text(SharedString::from(error.to_string()))
                            }
                        },
                        Err(error) => window.set_status_text(SharedString::from(error.to_string())),
                    }
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_answer = database.clone();
    let state_answer = state.clone();
    window.on_select_question({
        let weak = weak.clone();
        move |index| {
            if let Some(window) = weak.upgrade() {
                let mut state = state_answer.lock().unwrap();
                state.selected_question =
                    (index as usize).min(state.questions.len().saturating_sub(1));
                load_question(&window, &database_answer, &mut state);
            }
        }
    });

    let weak = window.as_weak();
    let database_choose = database.clone();
    let state_choose = state.clone();
    window.on_choose_option({
        let weak = weak.clone();
        move |index| {
            if let Some(window) = weak.upgrade() {
                let mut state = state_choose.lock().unwrap();
                let target = state
                    .questions
                    .get(state.selected_question)
                    .and_then(|question| {
                        question
                            .options
                            .get(index as usize)
                            .map(|option| (question.id, option.id))
                    });
                if let (Some(simulation_id), Some((question_id, option_id))) =
                    (state.active_simulation, target)
                {
                    match database_choose.save_answer(simulation_id, question_id, Some(option_id)) {
                        Ok(_) => load_question(&window, &database_choose, &mut state),
                        Err(error) => window.set_status_text(SharedString::from(error.to_string())),
                    }
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_review = database.clone();
    let state_review = state.clone();
    window.on_toggle_review({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                let mut state = state_review.lock().unwrap();
                let question_id = state
                    .questions
                    .get(state.selected_question)
                    .map(|question| question.id);
                if let (Some(simulation_id), Some(question_id)) =
                    (state.active_simulation, question_id)
                {
                    match database_review.toggle_review(simulation_id, question_id) {
                        Ok(_) => load_question(&window, &database_review, &mut state),
                        Err(error) => window.set_status_text(SharedString::from(error.to_string())),
                    }
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_submit = database.clone();
    let state_submit = state.clone();
    window.on_submit_simulation({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                let mut state = state_submit.lock().unwrap();
                if let Some(simulation_id) = state.active_simulation {
                    submit_result(&window, &database_submit, &mut state, simulation_id, false);
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_history = database.clone();
    window.on_open_history({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                match database_history.history() {
                    Ok(history) => {
                        let values = history
                            .iter()
                            .map(|(_, _, name, status, score, submitted_at)| {
                                format!(
                                    "{} | {} | skor {} | {}",
                                    name,
                                    status,
                                    score,
                                    format_datetime(submitted_at)
                                )
                            })
                            .collect();
                        window.set_history_list(string_model(values));
                    }
                    Err(error) => window.set_status_text(SharedString::from(error.to_string())),
                }
            }
        }
    });

    let weak = window.as_weak();
    let database_history_result = database.clone();
    window.on_open_history_result({
        let weak = weak.clone();
        move |index| {
            if let Some(window) = weak.upgrade() {
                match database_history_result.history() {
                    Ok(history) => {
                        if let Some((simulation_id, _, name, status, _, _)) = history.get(index as usize) {
                            match database_history_result.get_result(*simulation_id) {
                                Ok(result) => {
                            window.set_page("result".into());
                            window.set_result_text(SharedString::from(format!(
                                "{}\nStatus: {}\nSkor total: {} | TWK: {} | TIU: {} | TKP: {}\nBenar: {} | Salah: {} | Kosong: {}",
                                name, status, result.total_score, result.twk_score, result.tiu_score,
                                result.tkp_score, result.correct_count, result.wrong_count,
                                result.unanswered_count
                            )));
                                    match database_history_result.review_text(*simulation_id) {
                                        Ok(review) => window.set_review_text(SharedString::from(format!(
                                            "Hasil lama dibuka dalam mode read-only.\n\n{review}"
                                        ))),
                                        Err(error) => window.set_status_text(SharedString::from(format!(
                                            "Gagal memuat review: {error}"
                                        ))),
                                    }
                                }
                                Err(error) => window.set_status_text(SharedString::from(format!(
                                    "Gagal memuat hasil simulasi: {error}"
                                ))),
                            }
                        }
                    }
                    Err(error) => window.set_status_text(SharedString::from(format!(
                        "Gagal memuat riwayat: {error}"
                    ))),
                }
            }
        }
    });

    let weak = window.as_weak();
    window.on_back({
        let weak = weak.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                window.set_page("packages".into());
            }
        }
    });

    match database.resume_running() {
        Ok(Some((simulation_id, package_id))) => {
            let resume_result = database
                .get_simulation_end(simulation_id)
                .and_then(|end_text| {
                    let end = DateTime::parse_from_rfc3339(&end_text)?;
                    if end.with_timezone(&chrono::Utc) <= chrono::Utc::now() {
                        database.submit_simulation(simulation_id, true)?;
                        return Ok(None);
                    }
                    Ok(Some(database.questions_for_package(package_id)?))
                });
            match resume_result {
                Ok(Some(questions)) => {
                    let mut state = state.lock().unwrap();
                    state.active_simulation = Some(simulation_id);
                    state.questions = questions;
                    state.selected_question = 0;
                    window.set_page("simulation".into());
                    load_question(&window, &database, &mut state);
                }
                Ok(None) => {
                    window.set_status_text("Simulasi sebelumnya otomatis dikumpulkan.".into())
                }
                Err(error) => window.set_status_text(SharedString::from(format!(
                    "Gagal melanjutkan simulasi sebelumnya: {error}"
                ))),
            }
        }
        Ok(None) => {}
        Err(error) => window.set_status_text(SharedString::from(format!(
            "Gagal mencari simulasi berjalan: {error}"
        ))),
    }

    let timer_database = database.clone();
    let timer_state = state.clone();
    let timer = Timer::default();
    timer.start(
        TimerMode::Repeated,
        std::time::Duration::from_secs(1),
        move || {
            if let Some(window) = weak.upgrade() {
                let mut state = timer_state.lock().unwrap();
                if let Some(simulation_id) = state.active_simulation {
                    match timer_database.get_simulation_end(simulation_id) {
                        Ok(end_text) => match DateTime::parse_from_rfc3339(&end_text) {
                            Ok(end) => {
                                let remaining =
                                    end.with_timezone(&chrono::Utc) - chrono::Utc::now();
                                let seconds = remaining.num_seconds();
                                if seconds <= 0 {
                                    submit_result(
                                        &window,
                                        &timer_database,
                                        &mut state,
                                        simulation_id,
                                        true,
                                    );
                                } else {
                                    window.set_timer_text(SharedString::from(format!(
                                        "{:02}:{:02}:{:02}",
                                        seconds / 3600,
                                        (seconds % 3600) / 60,
                                        seconds % 60
                                    )));
                                }
                            }
                            Err(error) => window.set_status_text(SharedString::from(format!(
                                "Waktu akhir simulasi tidak valid: {error}"
                            ))),
                        },
                        Err(error) => window.set_status_text(SharedString::from(format!(
                            "Gagal membaca waktu simulasi: {error}"
                        ))),
                    }
                }
            }
        },
    );

    window.run()?;
    Ok(())
}
