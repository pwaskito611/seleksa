# Seleksa repository guide

## Project summary

Seleksa is a Linux-first desktop CPNS tryout application written in Rust. It uses:

- Slint for the native UI and `ui/main.slint` for the component declarations.
- SQLite through `rusqlite` for local persistence.
- `anyhow`/`thiserror` for application errors.
- `serde`/`serde_json` for JSON question imports.
- `reqwest` for the GitHub release update check.
- A one-shot release build packaged as an x86_64 AppImage.

The application is local-only; it does not have a server or web backend.

## Build and run

```sh
cargo run --locked
```

Cargo build parallelism is limited to two jobs by `.cargo/config.toml`.

Run the complete test suite:

```sh
cargo test --locked
```

Run a single test by name or name substring:

```sh
cargo test --locked category_import_appends_to_package_and_enforces_category_limit_atomically
cargo test --locked compares_release_tags_against_current_version
cargo test --locked navigator_items_are_grouped_into_four_column_rows
```

Formatting and linting:

```sh
cargo fmt --check
cargo clippy --locked --all-targets
```

Build the release binary:

```sh
cargo build --release --locked
```

Build the Linux AppImage on x86_64 Linux:

```sh
./scripts/build-appimage.sh
```

The script requires `appimagetool` (or `APPIMAGETOOL` pointing to it) and writes `dist/Seleksa-x86_64.AppImage`. The script also performs the release Cargo build.

## Architecture

- `src/main.rs` is the composition root: it opens the database, creates the Slint window, registers Slint callbacks, owns `AppState`, resumes active simulations, polls the timer, and performs the update check.
- `ui/main.slint` declares `MainWindow`, its properties, callbacks, pages, and four-column navigator layouts. `build.rs` compiles this file and `slint::include_modules!()` in `src/main.rs` exposes the generated Rust types.
- `src/domain/` contains domain types and JSON import shapes: categories, package summaries, questions, and evaluation results.
- `src/application/` contains thin application services, currently package operations and GitHub update checking.
- `src/infrastructure/database.rs` owns all SQLite reads/writes, validation, transactions, simulation lifecycle, answer persistence, scoring, history, and result review.
- `migrations/001_initial.sql` is the initial schema. `Database::open` tracks it in `schema_migrations` and embeds the migration with `include_str!`.
- `packaging/` contains the desktop entry and application icon used by the AppImage script.

Database startup is in `dirs::data_local_dir()/seleksa/seleksa.sqlite`. Do not put runtime SQLite files in the repository; they are intentionally ignored.

## Repository-specific conventions

- Slint callback names are declared in `ui/main.slint` and implemented in `src/main.rs` with `window.on_*`. Slint and Rust callback parameters must stay aligned when changing UI interactions.
- Keep UI-facing text and error messages consistent with the existing Indonesian language.
- `AppState` is shared behind `Arc<Mutex<_>>` because callbacks and the timer update it from the Slint event loop. Preserve the database as `Arc<Database>` and avoid moving UI state across threads.
- The database connection is itself stored behind `Mutex<Connection>` and is used through rusqlite transaction APIs. Keep multi-table writes transactional.
- Package imports are category-specific and enforce exact quotas: 30 TWK, 35 TIU, and 45 TKP. A simulation can only start when all three counts match.
- TWK/TIU JSON requires exactly one `is_correct: true` option and rejects `tkp_score`. TKP requires unique integer scores from 1 through 5 and rejects `is_correct: true`.
- Category imports accept either a top-level JSON array or `{ "questions": [...] }`. Optional question `category` values must match the selected import category.
- `questions.position` and `options.position` define display/order semantics. Imports append questions and options in input order.
- Simulations use an RFC 3339 UTC start/end window. The normal duration is 6000 seconds (100 minutes). Submission, deadline expiry, and resume logic must keep status and evaluation consistent.
- Persist timestamps as RFC 3339 strings. Display timestamps locally through `format_datetime`.
- Navigator data for both active simulations and result review is padded and rendered as a four-column grid. Update the corresponding item/status/row model helpers together.
- Tests are inline `#[cfg(test)]` modules in `src/main.rs`, `src/application/update_service.rs`, and `src/infrastructure/database.rs`. Database tests use temporary SQLite databases and cover validation, transaction limits, simulation scoring, resume/deadline behavior, and review pagination.
- Add new schema changes as versioned migrations and update `schema_migrations` handling; do not silently alter `001_initial.sql` for an already-applied database.
