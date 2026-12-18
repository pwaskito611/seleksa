# Seleksa

Desktop CPNS tryout application built with Rust, Slint, and SQLite. Data is
stored locally in the operating system's application-data directory.

The app supports package management, validated JSON import, timed simulations,
automatic submission, TWK/TIU/TKP scoring, answer explanations, and simulation
history. Packages must contain 30 TWK, 35 TIU, and 45 TKP questions to start a
simulation. Package and simulation-history lists scroll vertically as their
entries grow. During a simulation, question navigation appears on the left in
a four-column grid with vertical scrolling. Tile colors indicate unanswered,
answered, review-marked, and answered-plus-review-marked questions; a blue
border marks the current question. Simulation results show one question at a
time, with a four-column question navigator and previous/next pagination.
Selecting a question loads its answer, the correct answer, and its explanation.
The simulation view hides package/history navigation to keep attention on the
test. The interface uses GNOME HIG-inspired
patterns: a contextual header bar, restrained controls, consistent spacing, and
a clear primary action. Each history entry has a **Detail** button that opens
the question-by-question review, including your answer, the correct answer,
and the explanation.

## Run

```sh
cargo run --locked
```

Cargo builds are limited to two concurrent jobs through `.cargo/config.toml`.

## Linux AppImage

Download the prebuilt x86_64 AppImage for Linux from the
[v1.0.0 release](https://github.com/pwaskito611/seleksa/releases/tag/v1.0.0).
Linux is the only supported operating system. If you use another OS, you will
need to build the application from source; prebuilt packages and support for
other operating systems are not provided.

Install Rust and `appimagetool`, then build the x86_64 AppImage from the
repository root:

```sh
./scripts/build-appimage.sh
```

The generated file is `dist/Seleksa-x86_64.AppImage` and is excluded from Git.
Make it executable and launch it with:

```sh
chmod +x dist/Seleksa-x86_64.AppImage
./dist/Seleksa-x86_64.AppImage
```

Run the local tests with:

```sh
cargo test --locked
```

## Import soal JSON

Buat atau pilih paket, buka halaman **Detail**, lalu klik **Prompt JSON TWK**,
**Prompt JSON TIU**, atau **Prompt JSON TKP** untuk membuka dialog prompt.
Pilih teks prompt lalu tekan **Ctrl+C** (atau klik kanan dan pilih **Copy**).
Tempelkan prompt ke AI yang memiliki browsing internet aktif. Prompt akan
meminta riset sumber resmi terbaru dan jumlah soal yang masih dibutuhkan pada
kategori itu. Salin hasil JSON dari AI, lalu gunakan tombol impor kategori yang
berpasangan dengannya. Setiap file hanya berisi soal untuk satu kategori.
File boleh berupa array langsung atau object dengan field `questions`; field
`category` pada soal opsional karena kategori sudah dipilih dari tombol import.

Prompt secara eksplisit meminta verifikasi informasi CPNS/SKD Februari 2027,
tidak mengarang jadwal jika belum ada pengumuman resmi, mencantumkan referensi
resmi di pembahasan, dan membuat soal latihan orisinal. Prompt TIU melarang soal
berbasis gambar, diagram, grafik, atau visual. Prompt untuk seluruh kategori SKD
juga menargetkan tingkat kesulitan dan beban kognitif pengerjaan sekitar 50%
lebih tinggi daripada soal latihan CPNS standar, tanpa membuat soal ambigu,
bertele-tele, atau di luar kisi-kisi.

```json
[
  {
    "prompt": "Apa dasar negara Indonesia?",
    "explanation": "Pancasila adalah dasar negara Indonesia.",
    "options": [
      { "label": "A", "text": "Pancasila", "is_correct": true },
      { "label": "B", "text": "UUD 1945", "is_correct": false }
    ]
  }
]
```

The same shape is used for TWK and TIU. Each must have exactly one correct
option. For TKP, each option must instead have a unique `tkp_score` from 1 to
5, and must not set `is_correct` to true. Questions need 1-5 non-empty options
with unique labels. Imports append transactionally and cannot exceed 30 TWK,
35 TIU, or 45 TKP questions per package. A package can remain incomplete;
simulation requires all three quotas.

## License

This project is licensed under the MIT License. See [LICENSE](LICENSE).
