//! The `language` integration test binary (#683): these files switch the process-wide
//! language (`i18n::set_language`), so they cannot share a process with the `it` tests.
//! Run one file with `cargo test -p stokesforge-app-state --test language <file>::`.

mod figure_texts_language;
mod language_switch;
mod load_discarded;
mod low_r2_text;
mod raw_data_sheet_fr;
mod texts_french;
