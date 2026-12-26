//! French halves of unit tests that used to switch the process language inside the
//! lib test binary (#729): a lib test that switches it is seen by every other lib test
//! reading translated text, so these live in the `language` binary, where each test
//! takes `test_language(Language::French)`. Their English halves stay in `src/`.

use stokesforge_analysis::AnalysisError;
use stokesforge_app_state::errors::{analysis, formula};
use stokesforge_app_state::formula_help::groups;
use stokesforge_app_state::i18n::{self, Language};
use stokesforge_core::FormulaError;

fn wrong_count(
    name: &'static str,
    expected: &'static [usize],
    found: usize,
    suggestion: Option<&'static str>,
) -> String {
    formula::error_message(&FormulaError::WrongArgumentCount {
        name,
        expected,
        found,
        suggestion,
    })
}

/// The singular of the CLDR rule covers 0 as well, which the catalog must not
/// turn into "0 argument". Witness: change the `fr` line of
/// `error-formula-wrong-argument-count`.
#[test]
fn the_function_errors_say_what_to_write_in_french() {
    let _language = i18n::test_language(Language::French);
    assert_eq!(
        wrong_count("pi", &[0], 1, None),
        // lang: fr
        "La fonction pi attend aucun argument (reçu\u{a0}: 1)"
    );
    assert_eq!(
        wrong_count("if", &[3], 2, None),
        // lang: fr
        "La fonction if attend 3 arguments (reçu\u{a0}: 2)"
    );
    assert_eq!(
        wrong_count("f", &[1, 2], 3, None),
        // lang: fr
        "La fonction f attend 1 ou 2 arguments (reçu\u{a0}: 3)"
    );
    assert_eq!(
        wrong_count("f", &[1, 2, 3], 4, None),
        // lang: fr
        "La fonction f attend 1, 2 ou 3 arguments (reçu\u{a0}: 4)"
    );
    assert_eq!(
        wrong_count("abs", &[1], 2, None),
        // lang: fr
        "La fonction abs attend 1 argument (reçu\u{a0}: 2)"
    );
}

#[test]
fn the_fit_range_refusals_have_their_own_sentences_in_french() {
    let _language = i18n::test_language(Language::French);
    // lang: fr
    assert!(analysis::error_message(&AnalysisError::ModelXOutOfRange).contains("modèle"));
    // lang: fr
    assert!(analysis::error_message(&AnalysisError::FittedValueOutOfRange).contains("plage"));
}

#[test]
fn the_family_titles_differ_in_french() {
    let _language = i18n::test_language(Language::English);
    let english: Vec<String> = groups().into_iter().map(|group| group.title).collect();
    i18n::set_language(Language::French);
    let french: Vec<String> = groups().into_iter().map(|group| group.title).collect();
    assert_ne!(english, french);
}
