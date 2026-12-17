# Seleksa

Desktop CPNS tryout application built with Rust, Slint, and SQLite. Data is
stored locally in the operating system's application-data directory.

The app supports package management, validated JSON import, timed simulations,
automatic submission, TWK/TIU/TKP scoring, answer explanations, and simulation
history. Packages must contain 30 TWK, 35 TIU, and 45 TKP questions to start a
simulation.

## Run

```sh
cargo run --locked
```

Cargo builds are limited to two concurrent jobs through `.cargo/config.toml`.

Run the local tests with:

```sh
cargo test --locked
```

## Import format

Import one package per JSON file:

```json
{
  "name": "Paket SKD",
  "description": "Paket latihan",
  "questions": [
    {
      "category": "TWK",
      "prompt": "Isi pertanyaan",
      "explanation": "Pembahasan",
      "options": [
        { "label": "A", "text": "Pilihan benar", "is_correct": true },
        { "label": "B", "text": "Pilihan lain", "is_correct": false }
      ]
    },
    {
      "category": "TKP",
      "prompt": "Isi pertanyaan TKP",
      "explanation": "Pertimbangan respons",
      "options": [
        { "label": "A", "text": "Respons pertama", "tkp_score": 5 },
        { "label": "B", "text": "Respons kedua", "tkp_score": 4 }
      ]
    }
  ]
}
```

TWK and TIU questions require exactly one `is_correct: true` option.
TKP options require unique `tkp_score` values from 1 to 5. A package can be
imported while incomplete; simulations require 30 TWK, 35 TIU, and 45 TKP
questions.
