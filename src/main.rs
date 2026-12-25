mod application;
mod domain;
mod infrastructure;
mod ui;

use std::rc::Rc;
use std::sync::{mpsc, Arc, Mutex};

use chrono::{DateTime, Local};
use slint::{ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::domain::import::CategoryImportFile;
use crate::domain::question::{Question, QuestionOption};
use crate::domain::PackageSummary;
use crate::infrastructure::database::Database;

slint::include_modules!();

struct AppState {
    packages: Vec<PackageSummary>,
    selected_package: Option<i64>,
    active_simulation: Option<i64>,
    questions: Vec<Question>,
    selected_question: usize,
    review_simulation_id: Option<i64>,
    review_question_count: usize,
    selected_review_question: usize,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            packages: Vec::new(),
            selected_package: None,
            active_simulation: None,
            questions: Vec::new(),
            selected_question: 0,
            review_simulation_id: None,
            review_question_count: 0,
            selected_review_question: 0,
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

fn int_model(values: Vec<i32>) -> ModelRc<i32> {
    ModelRc::from(Rc::new(VecModel::from(values)))
}

fn navigator_models(
    mut items: Vec<String>,
    mut statuses: Vec<i32>,
) -> (Vec<String>, Vec<i32>, Vec<String>) {
    let row_count = items.len().div_ceil(4);
    items.resize(row_count * 4, String::new());
    statuses.resize(row_count * 4, 0);
    (items, statuses, vec![String::new(); row_count])
}

fn set_review_session(
    window: &MainWindow,
    database: &Database,
    state: &mut AppState,
    simulation_id: i64,
) -> anyhow::Result<()> {
    let statuses = database.review_question_statuses(simulation_id)?;
    if statuses.is_empty() {
        anyhow::bail!("Tidak ada soal untuk ditampilkan pada hasil simulasi ini");
    }

    let question_count = statuses.len();
    let (questions, statuses, rows) = navigator_models(
        (1..=question_count)
            .map(|number| number.to_string())
            .collect(),
        statuses,
    );
    state.review_simulation_id = Some(simulation_id);
    state.review_question_count = question_count;
    state.selected_review_question = 0;
    window.set_review_navigator_list(string_model(questions));
    window.set_review_navigator_status(int_model(statuses));
    window.set_review_navigator_rows(string_model(rows));
    window.set_review_question_count(question_count as i32);
    window.set_selected_review_question(0);
    load_review_question(window, database, state)
}

fn load_review_question(
    window: &MainWindow,
    database: &Database,
    state: &AppState,
) -> anyhow::Result<()> {
    let simulation_id = state
        .review_simulation_id
        .ok_or_else(|| anyhow::anyhow!("Hasil simulasi belum dipilih"))?;
    let text = database
        .review_question_text(simulation_id, state.selected_review_question)?
        .ok_or_else(|| anyhow::anyhow!("Soal evaluasi tidak ditemukan"))?;

    window.set_review_progress_text(SharedString::from(format!(
        "Soal {} dari {}",
        state.selected_review_question + 1,
        state.review_question_count
    )));
    window.set_review_question_text(SharedString::from(text));
    window.set_selected_review_question(state.selected_review_question as i32);
    Ok(())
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

fn update_package_detail(window: &MainWindow, state: &AppState) {
    if let Some(package) = state
        .packages
        .iter()
        .find(|package| Some(package.id) == state.selected_package)
    {
        window.set_twk_remaining((30 - package.twk).max(0) as i32);
        window.set_tiu_remaining((35 - package.tiu).max(0) as i32);
        window.set_tkp_remaining((45 - package.tkp).max(0) as i32);
        window.set_detail_text(SharedString::from(format!(
            "{}\n{}\nTWK: {} / 30 (sisa {})  |  TIU: {} / 35 (sisa {})  |  TKP: {} / 45 (sisa {})\nTotal: {} / 110\nDibuat: {}",
            package.name,
            package.description,
            package.twk,
            30 - package.twk,
            package.tiu,
            35 - package.tiu,
            package.tkp,
            45 - package.tkp,
            package.total(),
            format_datetime(&package.created_at)
        )));
    }
}

fn build_category_prompt(category: &str, question_count: usize) -> Option<String> {
    let (category_name, topic_guidance, answer_guidance) = match category {
        "TWK" => (
            "Tes Wawasan Kebangsaan (TWK)",
            "Cakup wawasan kebangsaan yang relevan dengan kisi-kisi resmi terbaru, seperti Pancasila, UUD 1945, Bhinneka Tunggal Ika, NKRI, nasionalisme, integritas, bela negara, dan tata negara.",
            "Setiap soal wajib mempunyai tepat 5 opsi A-E dan tepat satu opsi dengan is_correct true. Empat opsi lain is_correct false. Jangan mengisi tkp_score.",
        ),
        "TIU" => (
            "Tes Intelegensia Umum (TIU)",
            "Cakup kemampuan verbal, numerik, dan logika sesuai pola/kisi-kisi resmi terbaru. Jika soal memerlukan gambar, diagram, grafik, tabel, atau pola visual, gambarkan bentuknya secara nyata dengan sketsa ASCII dari karakter teks dan angka seperti |, /, -, +, <, >, ^, v, *, =, dan digit; jangan meminta atau menyertakan gambar maupun lampiran. Untuk pola gambar, jangan mengganti bentuk dengan placeholder seperti \"Gambar 1\", \"Gambar 2\", dan seterusnya atau matriks 3x3 yang hanya berisi label; lukiskan bentuk yang dimaksud langsung dengan karakter teks, termasuk tiap bentuk pada posisi matriks bila memang diperlukan. Gunakan escape JSON \\n untuk sketsa multi-baris agar susunannya tetap jelas. Pastikan semua informasi yang diperlukan untuk menjawab soal terlihat dalam sketsa teks.",
            "Setiap soal wajib mempunyai tepat 5 opsi A-E dan tepat satu opsi dengan is_correct true. Empat opsi lain is_correct false. Jangan mengisi tkp_score.",
        ),
        "TKP" => (
            "Tes Karakteristik Pribadi (TKP)",
            "Buat skenario kerja yang realistis dan orisinal untuk pelayanan publik, integritas, profesionalisme, kerja sama, adaptasi, dan pengambilan keputusan. Buat kelima pilihan sama-sama masuk akal, profesional, dan mirip tingkat kelayakannya agar pilihan terbaik tidak mudah ditebak. Bedakan pilihan melalui nuansa prioritas, urutan tindakan, komunikasi, atau pertimbangan dampak; jangan membuat satu opsi jelas ideal dan opsi lain jelas buruk, ekstrem, tidak etis, atau tidak relevan. Setiap opsi harus menggambarkan tindakan konkret yang berbeda, dan pembahasan menjelaskan secara cermat perbedaan efektivitasnya tanpa membuat skenario ambigu.",
            "Setiap soal wajib mempunyai tepat 5 opsi A-E, masing-masing memakai tkp_score integer unik 1, 2, 3, 4, dan 5. Berikan skor berdasarkan efektivitas relatif dari lima tindakan yang sama-sama wajar; skor 5 adalah yang paling efektif dan skor 1 yang relatif paling kurang efektif, tetapi jangan membuat perbedaan kualitas terlalu mencolok atau urutan skornya mudah ditebak dari redaksi. Jangan memakai is_correct.",
        ),
        _ => return None,
    };

    let template = r#"Bertindaklah sebagai peneliti dan penyusun soal latihan CPNS SKD.

RISET INTERNET WAJIB SEBELUM MENULIS:
1. Gunakan kemampuan browsing/search internet sekarang; jangan hanya mengandalkan ingatan.
2. Pastikan dan tuliskan tanggal hari ini berdasarkan tanggal saat prompt ini dikerjakan.
3. Cari pengumuman resmi terbaru untuk menentukan seleksi CPNS terdekat yang akan atau telah dijadwalkan setelah tanggal tersebut. Verifikasi kapan pendaftaran/seleksi terdekat berlangsung; bedakan jadwal resmi yang sudah diumumkan dari perkiraan atau rencana yang belum ditetapkan.
4. Cari kisi-kisi, aturan, dan materi resmi untuk seleksi CPNS terdekat tersebut. Jika belum ada pengumuman untuk periode terdekat, gunakan kisi-kisi resmi terbaru yang tersedia dan nyatakan dengan jelas periode yang dirujuk serta keterbatasannya.
5. Utamakan sumber primer terbaru, seperti BKN (bkn.go.id), Kementerian PANRB (menpan.go.id), serta JDIH/peraturan resmi pemerintah. Gunakan sumber sekunder hanya sebagai pelengkap, bukan dasar klaim.
6. Jangan mengarang tanggal, jadwal, kisi-kisi, aturan, atau menyatakan soal ini sebagai soal resmi.
7. Buat soal latihan yang BARU dan orisinal berdasarkan kompetensi serta pola umum yang terverifikasi. Jangan menyalin soal ujian resmi, bocoran, atau materi berhak cipta.

KATEGORI: {{CATEGORY}}
JUMLAH WAJIB: tepat {{COUNT}} soal. Buat soal yang bermutu, beragam, tidak duplikat, jelas, memiliki satu jawaban terbaik bila kategorinya TWK/TIU, serta dilengkapi pembahasan yang menjelaskan alasan jawabannya.

TARGET TANTANGAN:
- Naikkan tingkat kesulitan dan beban kognitif pengerjaan sekitar 50% dibanding soal latihan CPNS standar.
- Buat soal lebih menantang secara wajar, misalnya dengan penalaran beberapa tahap, penerapan konsep pada konteks baru, atau skenario yang perlu dianalisis cermat.
- Jangan menambah kesulitan dengan soal bertele-tele, informasi tidak relevan, ambiguitas, jebakan tidak adil, atau materi di luar kisi-kisi. Soal harus tetap jelas, dapat dijawab, dan sesuai kategori.

PANDUAN MATERI:
{{TOPIC}}

PANDUAN OPSI DAN EVALUASI:
{{ANSWERS}}
Setiap soal harus memiliki field prompt (string), explanation (string), dan options (array). Sertakan referensi sumber resmi yang benar-benar dibuka, berupa nama sumber dan URL, secara ringkas di dalam explanation setiap soal. Jangan membuat field category, id, atau field lain.

OUTPUT:
- Keluarkan HANYA JSON valid berupa array soal, tanpa Markdown/code fence, pembuka, atau catatan di luar JSON agar bisa langsung diimpor ke aplikasi.
- Struktur tepat:
[
  {
    "prompt": "Teks soal",
    "explanation": "Pembahasan dan alasan evaluasi. Referensi: nama sumber - https://alamat-resmi",
    "options": [
      {"label": "A", "text": "Teks opsi", "is_correct": true},
      {"label": "B", "text": "Teks opsi", "is_correct": false},
      {"label": "C", "text": "Teks opsi", "is_correct": false},
      {"label": "D", "text": "Teks opsi", "is_correct": false},
      {"label": "E", "text": "Teks opsi", "is_correct": false}
    ]
  }
]
- Untuk TKP, ganti is_correct dengan tkp_score integer sesuai panduan TKP di atas.
- Pastikan JSON dapat diparse, tanda kutip/karakter khusus di-escape dengan benar, jumlah soal tepat, label opsi unik, dan aturan kategori dipatuhi."#;

    Some(
        template
            .replace("{{CATEGORY}}", category_name)
            .replace("{{COUNT}}", &question_count.to_string())
            .replace("{{TOPIC}}", topic_guidance)
            .replace("{{ANSWERS}}", answer_guidance),
    )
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
    let (markers, labels, texts) =
        simulation_option_display(&question.options, current_answer.selected_option_id);
    window.set_option_marker_list(string_model(markers));
    window.set_option_label_list(string_model(labels));
    window.set_option_text_list(string_model(texts));

    let mut navigator_statuses = Vec::with_capacity(state.questions.len());
    let navigator = state
        .questions
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let answer = answers.get(&item.id).copied().unwrap_or_default();
            navigator_statuses.push(
                match (
                    answer.selected_option_id.is_some(),
                    answer.marked_for_review,
                ) {
                    (false, false) => 0,
                    (true, false) => 1,
                    (false, true) => 2,
                    (true, true) => 3,
                },
            );
            (index + 1).to_string()
        })
        .collect();
    let (navigator, navigator_statuses, navigator_rows) =
        navigator_models(navigator, navigator_statuses);
    window.set_navigator_list(string_model(navigator));
    window.set_navigator_status(int_model(navigator_statuses));
    window.set_navigator_rows(string_model(navigator_rows));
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
            let status = match database.simulation_status(simulation_id) {
                Ok(status) if status == "EXPIRED" || expired => {
                    "Otomatis dikumpulkan (waktu habis)"
                }
                Ok(_) => "Dikumpulkan manual",
                Err(error) => {
                    window.set_status_text(SharedString::from(format!(
                        "Gagal membaca status simulasi: {error}"
                    )));
                    "Status tidak diketahui"
                }
            };
            window.set_result_text(SharedString::from(format!(
                "Status: {}\nSkor total: {} | TWK: {} | TIU: {} | TKP: {}\nBenar: {} | Salah: {} | Kosong: {}",
                status,
                result.total_score,
                result.twk_score,
                result.tiu_score,
                result.tkp_score,
                result.correct_count,
                result.wrong_count,
                result.unanswered_count
            )));
            match set_review_session(window, database, state, simulation_id) {
                Ok(()) => {}
                Err(error) => window.set_status_text(SharedString::from(format!(
                    "Gagal memuat evaluasi soal: {error}"
                ))),
            }
        }
        Err(error) => window.set_status_text(SharedString::from(format!(
            "Gagal mengumpulkan simulasi: {error}"
        ))),
    }
}

fn simulation_option_display(
    options: &[QuestionOption],
    selected_option_id: Option<i64>,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut markers = Vec::with_capacity(options.len());
    let mut labels = Vec::with_capacity(options.len());
    let mut texts = Vec::with_capacity(options.len());

    for option in options {
        markers.push(if selected_option_id == Some(option.id) {
            "[x]".to_string()
        } else {
            "[ ]".to_string()
        });
        labels.push(format!("{}.", option.label));
        texts.push(option.text.clone());
    }

    (markers, labels, texts)
}

fn main() -> anyhow::Result<()> {
    let data_dir = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("Direktori data aplikasi tidak tersedia"))?
        .join("seleksa");
    let database = Database::open(&data_dir.join("seleksa.sqlite"))?;
    let state = Arc::new(Mutex::new(AppState::default()));
    let window = MainWindow::new()?;
    refresh_packages(&window, &database, &mut state.lock().unwrap());

    let update_browser = window.as_weak();
    window.on_open_update_page(move || {
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg(application::update_service::LATEST_RELEASE_PAGE)
            .spawn()
        {
            if let Some(window) = update_browser.upgrade() {
                window.set_status_text(SharedString::from(format!(
                    "Gagal membuka halaman rilis: {error}"
                )));
            }
        }
    });

    let (update_sender, update_receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let result = application::update_service::check_for_update(env!("CARGO_PKG_VERSION"))
            .map_err(|error| error.to_string());
        let _ = update_sender.send(result);
    });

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
    window.on_import_category({
        let weak = weak.clone();
        move |category| {
            if let Some(window) = weak.upgrade() {
                let package_id = state_import.lock().unwrap().selected_package;
                let Some(package_id) = package_id else {
                    window.set_status_text("Pilih paket terlebih dahulu.".into());
                    return;
                };
                let path = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .set_title(format!("Pilih JSON soal {}", category))
                    .pick_file();
                if let Some(path) = path {
                    match std::fs::read_to_string(&path)
                        .map_err(anyhow::Error::from)
                        .and_then(|text| {
                            serde_json::from_str::<CategoryImportFile>(&text).map_err(Into::into)
                        })
                        .and_then(|file| {
                            database_import.import_category_questions(
                                package_id,
                                category.as_str(),
                                file.into_questions(),
                            )
                        }) {
                        Ok(imported_count) => {
                            let mut state = state_import.lock().unwrap();
                            refresh_packages(&window, &database_import, &mut state);
                            update_package_detail(&window, &state);
                            window.set_status_text(SharedString::from(format!(
                                "Import {category} berhasil: {imported_count} soal ditambahkan."
                            )));
                        }
                        Err(error) => window.set_status_text(SharedString::from(format!(
                            "Import {category} gagal: {error}"
                        ))),
                    }
                }
            }
        }
    });

    let prompt_state = state.clone();
    window.on_show_category_prompt({
        let weak = weak.clone();
        move |category| {
            if let Some(window) = weak.upgrade() {
                let remaining = {
                    let state = prompt_state.lock().unwrap();
                    state
                        .packages
                        .iter()
                        .find(|package| Some(package.id) == state.selected_package)
                        .map(|package| match category.as_str() {
                            "TWK" => 30_i64 - package.twk,
                            "TIU" => 35_i64 - package.tiu,
                            "TKP" => 45_i64 - package.tkp,
                            _ => 0,
                        })
                };
                let Some(remaining) = remaining else {
                    window.set_status_text("Pilih paket terlebih dahulu.".into());
                    return;
                };
                if remaining <= 0 {
                    window.set_status_text(SharedString::from(format!(
                        "Kuota soal {category} sudah terpenuhi."
                    )));
                    return;
                }
                let Some(prompt) = build_category_prompt(category.as_str(), remaining as usize)
                else {
                    window.set_status_text("Kategori prompt tidak dikenal.".into());
                    return;
                };
                window.set_prompt_category(category.clone().into());
                window.set_prompt_text(prompt.into());
                window.set_confirm_kind("prompt".into());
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
                if state.selected_package.is_some() {
                    update_package_detail(&window, &state);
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
    let state_history_result = state.clone();
    window.on_open_history_result({
        let weak = weak.clone();
        move |index| {
            if let Some(window) = weak.upgrade() {
                match database_history_result.history() {
                    Ok(history) => {
                        if let Some((simulation_id, _, name, status, _, _)) =
                            history.get(index as usize)
                        {
                            match database_history_result.get_result(*simulation_id) {
                                Ok(result) => {
                                    window.set_result_text(SharedString::from(format!(
                                        "{}\nStatus: {}\nSkor total: {} | TWK: {} | TIU: {} | TKP: {}\nBenar: {} | Salah: {} | Kosong: {}",
                                        name, status, result.total_score, result.twk_score, result.tiu_score,
                                        result.tkp_score, result.correct_count, result.wrong_count,
                                        result.unanswered_count
                                    )));
                                    let mut state = state_history_result.lock().unwrap();
                                    match set_review_session(
                                        &window,
                                        &database_history_result,
                                        &mut state,
                                        *simulation_id,
                                    ) {
                                        Ok(()) => window.set_page("result".into()),
                                        Err(error) => window.set_status_text(SharedString::from(
                                            format!("Gagal memuat evaluasi soal: {error}"),
                                        )),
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
    let database_review_select = database.clone();
    let state_review_select = state.clone();
    window.on_select_review_question({
        let weak = weak.clone();
        move |index| {
            if let Some(window) = weak.upgrade() {
                let Ok(index) = usize::try_from(index) else {
                    return;
                };
                let mut state = state_review_select.lock().unwrap();
                if index >= state.review_question_count {
                    return;
                }
                state.selected_review_question = index;
                if let Err(error) = load_review_question(&window, &database_review_select, &state) {
                    window.set_status_text(SharedString::from(format!(
                        "Gagal memuat evaluasi soal: {error}"
                    )));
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
    let mut update_check_pending = true;
    timer.start(
        TimerMode::Repeated,
        std::time::Duration::from_secs(1),
        move || {
            if let Some(window) = weak.upgrade() {
                if update_check_pending {
                    match update_receiver.try_recv() {
                        Ok(Ok(Some(update))) => {
                            window.set_update_version(update.version.into());
                            update_check_pending = false;
                        }
                        Ok(Ok(None)) => update_check_pending = false,
                        Ok(Err(error)) => {
                            window.set_status_text(SharedString::from(format!(
                                "Gagal memeriksa pembaruan: {error}"
                            )));
                            update_check_pending = false;
                        }
                        Err(mpsc::TryRecvError::Disconnected) => {
                            window.set_status_text(
                                "Pemeriksaan pembaruan berhenti tanpa hasil.".into(),
                            );
                            update_check_pending = false;
                        }
                        Err(mpsc::TryRecvError::Empty) => {}
                    }
                }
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

#[cfg(test)]
mod prompt_tests {
    use super::{build_category_prompt, navigator_models, simulation_option_display};
    use crate::domain::question::QuestionOption;

    #[test]
    fn prompts_require_web_research_and_match_category_import_counts() {
        let twk = build_category_prompt("TWK", 7).unwrap();
        assert!(twk.contains("Gunakan kemampuan browsing/search internet sekarang"));
        assert!(twk.contains("tanggal hari ini"));
        assert!(twk.contains("seleksi CPNS terdekat"));
        assert!(twk.contains("kisi-kisi resmi terbaru"));
        assert!(!twk.contains("Februari 2027"));
        assert!(twk.contains("tepat 7 soal"));
        assert!(twk.contains("tingkat kesulitan dan beban kognitif pengerjaan sekitar 50%"));

        let tiu = build_category_prompt("TIU", 12).unwrap();
        assert!(tiu.contains("gambarkan bentuknya secara nyata dengan sketsa ASCII"));
        assert!(tiu.contains(r#"placeholder seperti "Gambar 1", "Gambar 2""#));
        assert!(tiu.contains("escape JSON \\n"));
        assert!(tiu.contains("jangan meminta atau menyertakan gambar maupun lampiran"));
        assert!(tiu.contains("tepat 12 soal"));
        assert!(tiu.contains("tingkat kesulitan dan beban kognitif pengerjaan sekitar 50%"));

        let tkp = build_category_prompt("TKP", 4).unwrap();
        assert!(tkp.contains("kelima pilihan sama-sama masuk akal, profesional"));
        assert!(tkp.contains("jangan membuat satu opsi jelas ideal dan opsi lain jelas buruk"));
        assert!(tkp.contains("tkp_score integer unik 1, 2, 3, 4, dan 5"));
        assert!(tkp.contains("tepat 4 soal"));
        assert!(tkp.contains("tingkat kesulitan dan beban kognitif pengerjaan sekitar 50%"));
        assert!(build_category_prompt("UNKNOWN", 1).is_none());
    }

    #[test]
    fn navigator_items_are_grouped_into_four_column_rows() {
        let (items, statuses, rows) = navigator_models(
            (1..=5).map(|n| n.to_string()).collect(),
            vec![0, 1, 2, 3, 0],
        );

        assert_eq!(rows.len(), 2);
        assert_eq!(items.len(), 8);
        assert_eq!(items[0], "1");
        assert_eq!(items[4], "5");
        assert_eq!(items[5], "");
        assert_eq!(statuses.len(), 8);
        assert_eq!(statuses[3], 3);
        assert_eq!(statuses[5], 0);
    }

    #[test]
    fn simulation_options_keep_markers_labels_and_multiline_text_separate() {
        let options = vec![QuestionOption {
            id: 7,
            label: "long-imported-option-label".into(),
            text: "first line\n  /\\\n /__\\".into(),
        }];

        let (markers, labels, texts) = simulation_option_display(&options, Some(7));

        assert_eq!(markers, ["[x]"]);
        assert_eq!(labels, ["long-imported-option-label."]);
        assert_eq!(texts, ["first line\n  /\\\n /__\\"]);
    }
}
