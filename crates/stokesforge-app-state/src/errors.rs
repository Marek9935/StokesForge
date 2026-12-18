//! The errors of the crates below, put into sentences in the interface language
//! (issue #47, work package #39).
//!
//! # How the roles are split
//!
//! The crates below (`core`, `commands`, `persistence`, `import`, `script`...)
//! return **structured** errors: one variant per cause, its fields as data.
//! Their `Display` (`#[error(...)]`) is in raw **English**: it is what the CLI,
//! the `pyst` scripts and the logs read, and it is never translated — none of
//! these crates depends on Fluent. The application, for its part, maps each
//! variant to an `error-*` key of the catalog (`i18n/en/stokesforge_app.ftl`)
//! and displays the catalog's sentence, in the chosen language.
//!
//! One `error_message` function per family of errors, each in its own submodule:
//! [`model`], [`commands`], [`session`], [`file`], [`import`], [`formula`],
//! [`render`], [`export`], [`io`] and, with the `python` feature, `script`. Every
//! error **shown** to the user goes through one of them, never through
//! `to_string()`.
//!
//! # Adding an error variant
//!
//! The `match` of each function is **exhaustive, without `_`**: a new variant
//! does not compile until it is handled here. Two treatments:
//!
//! - give it an `error-<family>-<cause>` key (text following the glossary and
//!   `docs/ui-texts.md`: what happened, then what to do, without
//!   internal jargon — no *node*, *session*, *macro*, *command*) and use it
//!   through [`crate::tr!`] with its fields as named arguments;
//! - or, failing that, let it fall back to its English `Display` through
//!   [`fallback`]: nothing disappears, but the text is not translated.
//!
//! The test of each family builds **one value of each variant** and fails if one
//! of them is not listed (a `match` without `_` in the test) or if its message
//! is internal jargon.
//!
//! # What stays raw
//!
//! The `detail` fields (a cause described in English by the originating crate:
//! the reason a name was refused, the line of a corrupted file) and the system
//! messages (`std::io::Error`) are taken as is into the sentence: they are in
//! English whatever the interface language. Structuring them further would
//! amount to duplicating the logic of the crates below.

use std::fmt::Display;

/// The raw English text of an error, for a variant with no catalog key.
///
/// Nothing disappears: a cause nobody has put into a sentence yet is displayed
/// through its `Display`, which is readable.
pub fn fallback(error: &dyn Display) -> String {
    error.to_string()
}

/// Errors of the data model (`stokesforge-core`).
pub mod model {
    use stokesforge_core::CoreError;

    use crate::tr;

    /// The sentence of a [`CoreError`].
    pub fn error_message(error: &CoreError) -> String {
        match error {
            CoreError::InvalidName(detail) => {
                tr!("error-model-invalid-name", detail = detail.as_str())
            }
            CoreError::DuplicateName(detail) => {
                tr!("error-model-duplicate-name", detail = detail.as_str())
            }
            CoreError::Path(detail) => tr!("error-model-invalid-path", detail = detail.as_str()),
            CoreError::Structure(detail) => {
                tr!("error-model-invalid-structure", detail = detail.as_str())
            }
            CoreError::UnknownNode(_) => tr!("error-model-unknown-object"),
            CoreError::IndexOutOfBounds(detail) => {
                tr!("error-model-index-out-of-bounds", detail = detail.as_str())
            }
            CoreError::TypeMismatch(detail) => {
                tr!("error-model-incompatible-values", detail = detail.as_str())
            }
            CoreError::IdentifiersExhausted => tr!("error-model-ids-exhausted"),
            CoreError::ConcurrentModification { .. } => tr!("error-model-concurrent-edit"),
            CoreError::FormulaColumnReadOnly { .. } => {
                tr!("error-model-formula-column-read-only")
            }
            CoreError::CalculatedColumnReadOnly { .. } => {
                tr!("error-model-calculated-column-read-only")
            }
            CoreError::TransposeNoXPrime { letter, name } => tr!(
                "error-model-transpose-no-x-prime",
                letter = letter.as_str(),
                name = name.as_str()
            ),
            CoreError::TransposeNotNumeric { letter, name } => tr!(
                "error-model-transpose-not-numeric",
                letter = letter.as_str(),
                name = name.as_str()
            ),
            CoreError::TransposeSourceReadsIt {
                letter,
                source_sheet,
                transposed,
            } => tr!(
                "error-model-transpose-source-reads-it",
                letter = letter.as_str(),
                source = source_sheet.as_str(),
                sheet = transposed.as_str()
            ),
            CoreError::CalculationReadsFollowingSheet {
                transposed,
                source_sheet,
            } => tr!(
                "error-model-calculation-reads-following-sheet",
                source = source_sheet.as_str(),
                sheet = transposed.as_str()
            ),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use stokesforge_core::NodeId;

        /// One value of each variant; the `match` without `_` forces adding one for
        /// each new variant.
        fn every_variant() -> Vec<CoreError> {
            let samples = vec![
                CoreError::InvalidName("the name is empty".into()),
                CoreError::DuplicateName("Sheet1 in Book1".into()),
                CoreError::Path("empty path".into()),
                CoreError::Structure("a folder cannot hold a column".into()),
                CoreError::UnknownNode(NodeId::from_raw(7)),
                CoreError::IndexOutOfBounds("row 5".into()),
                CoreError::TypeMismatch("text expected".into()),
                CoreError::IdentifiersExhausted,
                CoreError::ConcurrentModification {
                    column: NodeId::from_raw(7),
                    expected: 1,
                    found: 2,
                },
                CoreError::FormulaColumnReadOnly {
                    column: NodeId::from_raw(7),
                },
                CoreError::CalculatedColumnReadOnly {
                    column: NodeId::from_raw(7),
                    calculation: NodeId::from_raw(8),
                },
                CoreError::TransposeNoXPrime {
                    letter: "D".into(),
                    name: "Temps".into(),
                },
                CoreError::TransposeNotNumeric {
                    letter: "B".into(),
                    name: "Notes".into(),
                },
                CoreError::TransposeSourceReadsIt {
                    letter: "C".into(),
                    source_sheet: "Sheet1".into(),
                    transposed: "Sheet1ᵀ".into(),
                },
                CoreError::CalculationReadsFollowingSheet {
                    transposed: "Sheet1ᵀ".into(),
                    source_sheet: "Sheet1".into(),
                },
            ];
            let mut seen = [false; 15];
            for sample in &samples {
                let index = match sample {
                    CoreError::InvalidName(_) => 0,
                    CoreError::DuplicateName(_) => 1,
                    CoreError::Path(_) => 2,
                    CoreError::Structure(_) => 3,
                    CoreError::UnknownNode(_) => 4,
                    CoreError::IndexOutOfBounds(_) => 5,
                    CoreError::TypeMismatch(_) => 6,
                    CoreError::IdentifiersExhausted => 7,
                    CoreError::ConcurrentModification { .. } => 8,
                    CoreError::FormulaColumnReadOnly { .. } => 9,
                    CoreError::CalculatedColumnReadOnly { .. } => 10,
                    CoreError::TransposeNoXPrime { .. } => 11,
                    CoreError::TransposeNotNumeric { .. } => 12,
                    CoreError::TransposeSourceReadsIt { .. } => 13,
                    CoreError::CalculationReadsFollowingSheet { .. } => 14,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }

        #[test]
        fn the_fields_enter_the_sentence() {
            // These sentences are compared in English: the language does not depend on the
            // environment (`STOKESFORGE_LANG`, preferences) of whoever runs the test.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            assert_eq!(
                error_message(&CoreError::DuplicateName("Sheet1 in Book1".into())),
                "Name already used: Sheet1 in Book1"
            );
            assert_eq!(
                error_message(&CoreError::UnknownNode(NodeId::from_raw(7))),
                "This object no longer exists in the project"
            );
            assert_eq!(
                error_message(&CoreError::TransposeNoXPrime {
                    letter: "D".into(),
                    name: "Temps".into()
                }),
                "Column D (Temps) has no x' value. Set one to analyze a row"
            );
        }
    }
}

/// Errors of the command bus (`stokesforge-commands`).
pub mod commands {
    use stokesforge_commands::CommandError;

    use crate::tr;

    /// The sentence of a [`CommandError`].
    pub fn error_message(error: &CommandError) -> String {
        match error {
            CommandError::Core(error) => super::model::error_message(error),
            CommandError::NotInMacro => tr!("error-command-no-group"),
            CommandError::MacroOpen(_) => tr!("error-command-busy"),
            CommandError::StackNotEmpty => tr!("error-command-limit-not-empty"),
            CommandError::MacroTooDeep(limit) => {
                tr!("error-command-group-too-deep", limit = (*limit as i64))
            }
            CommandError::ForeignMacro(_) => tr!("error-command-foreign-group"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use stokesforge_core::CoreError;

        fn every_variant() -> Vec<CommandError> {
            let samples = vec![
                CommandError::Core(CoreError::IdentifiersExhausted),
                CommandError::NotInMacro,
                CommandError::MacroOpen("undo"),
                CommandError::StackNotEmpty,
                CommandError::MacroTooDeep(64),
                CommandError::ForeignMacro("undo"),
            ];
            let mut seen = [false; 6];
            for sample in &samples {
                let index = match sample {
                    CommandError::Core(_) => 0,
                    CommandError::NotInMacro => 1,
                    CommandError::MacroOpen(_) => 2,
                    CommandError::StackNotEmpty => 3,
                    CommandError::MacroTooDeep(_) => 4,
                    CommandError::ForeignMacro(_) => 5,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }

        #[test]
        fn a_model_error_keeps_its_sentence() {
            // These sentences are compared in English: the language does not depend on the
            // environment (`STOKESFORGE_LANG`, preferences) of whoever runs the test.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let core = CoreError::IdentifiersExhausted;
            assert_eq!(
                error_message(&CommandError::Core(core.clone())),
                super::super::model::error_message(&core)
            );
            assert_eq!(
                error_message(&CommandError::MacroTooDeep(64)),
                "Grouped actions are nested too deeply (limit: 64)"
            );
        }
    }
}

/// Errors of the session (`stokesforge-session`): those of the bus and of the
/// file, passed on without rewriting.
pub mod session {
    use stokesforge_session::SessionError;

    use crate::tr;

    /// The sentence of a [`SessionError`].
    pub fn error_message(error: &SessionError) -> String {
        match error {
            SessionError::Command(error) => super::commands::error_message(error),
            SessionError::Persistence(error) => super::file::error_message(error),
            SessionError::Disconnected => tr!("error-session-closed"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use stokesforge_commands::CommandError;

        fn every_variant() -> Vec<SessionError> {
            let samples = vec![
                SessionError::Command(CommandError::StackNotEmpty),
                SessionError::Persistence(
                    stokesforge_persistence::PersistenceError::NotAStokesForgeFile {
                        path: "/data/a.txt".into(),
                    },
                ),
                SessionError::Disconnected,
            ];
            let mut seen = [false; 3];
            for sample in &samples {
                let index = match sample {
                    SessionError::Command(_) => 0,
                    SessionError::Persistence(_) => 1,
                    SessionError::Disconnected => 2,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }
    }
}

/// Errors of the write of an extension's result (#616, `stokesforge-session`).
pub mod extension {
    use stokesforge_extensions::client::DeclareError;
    use stokesforge_extensions::launch::LaunchError;
    use stokesforge_extensions::ui::{DescribeError, InvalidReason};
    use stokesforge_session::{ExtensionWriteError, NotWritableReason};

    use crate::tr;

    /// The sentence of an [`ExtensionWriteError`].
    pub fn error_message(error: &ExtensionWriteError) -> String {
        match error {
            ExtensionWriteError::StaleEpoch => tr!("error-extension-stale-epoch"),
            ExtensionWriteError::StaleRead { .. } => tr!("error-extension-stale-read"),
            ExtensionWriteError::Busy => tr!("error-extension-busy"),
            ExtensionWriteError::Unseen { .. } => tr!("error-extension-unseen"),
            ExtensionWriteError::NotWritable { reason, .. } => match reason {
                NotWritableReason::Mixed => tr!("error-extension-mixed-column"),
                NotWritableReason::Formula => tr!("error-extension-formula-column"),
                NotWritableReason::AnalysisOutput => tr!("error-extension-analysis-column"),
                NotWritableReason::NotAColumn => tr!("error-extension-not-a-column"),
            },
            ExtensionWriteError::NotASheet { .. } => tr!("error-extension-not-a-sheet"),
            ExtensionWriteError::Shortening { len, new_len, .. } => tr!(
                "error-extension-shortening",
                len = i64::try_from(*len).unwrap_or(i64::MAX),
                new_len = i64::try_from(*new_len).unwrap_or(i64::MAX)
            ),
            ExtensionWriteError::NonFinite => tr!("error-extension-non-finite"),
            ExtensionWriteError::Panicked => tr!("error-extension-panicked"),
            ExtensionWriteError::FollowUpRefused { .. } => tr!("error-extension-panicked"),
            ExtensionWriteError::Session(error) => super::session::error_message(error),
        }
    }

    /// The sentence of a [`LaunchError`] (the process could not start).
    pub fn launch_message(error: &LaunchError) -> String {
        match error {
            LaunchError::Log { source, .. } => {
                tr!(
                    "error-extension-log",
                    cause = super::io::error_message(source)
                )
            }
            LaunchError::Spawn { source, .. } => tr!(
                "error-extension-launch",
                cause = super::io::error_message(source)
            ),
        }
    }

    /// The sentence of a [`DescribeError`] (the panel the extension declared is
    /// refused).
    pub fn describe_message(error: &DescribeError) -> String {
        match error {
            DescribeError::NewerVersion { .. } => tr!("error-extension-ui-newer"),
            DescribeError::UnknownWidget { kind, index } => tr!(
                "error-extension-ui-unknown-widget",
                kind = kind.as_str(),
                position = i64::try_from(index + 1).unwrap_or(i64::MAX)
            ),
            DescribeError::Invalid { what, reason } => tr!(
                "error-extension-ui-invalid",
                what = what.as_str(),
                reason = reason_message(reason)
            ),
        }
    }

    fn reason_message(reason: &InvalidReason) -> String {
        match reason {
            InvalidReason::Malformed(detail) => {
                tr!("error-extension-ui-malformed", detail = detail.as_str())
            }
            InvalidReason::DuplicateId(id) => {
                tr!("error-extension-ui-duplicate-id", id = id.as_str())
            }
            InvalidReason::EmptyId => tr!("error-extension-ui-empty-id"),
            InvalidReason::EmptyLabel => tr!("error-extension-ui-empty-label"),
            InvalidReason::EmptyRange => tr!("error-extension-ui-empty-range"),
            InvalidReason::NotFinite => tr!("error-extension-ui-not-finite"),
            InvalidReason::BadStep => tr!("error-extension-ui-bad-step"),
            InvalidReason::DefaultOutOfBounds => tr!("error-extension-ui-default-out"),
            InvalidReason::EmptyOptions => tr!("error-extension-ui-empty-options"),
            InvalidReason::DuplicateOption(option) => {
                tr!(
                    "error-extension-ui-duplicate-option",
                    option = option.as_str()
                )
            }
        }
    }

    /// What kind of failure a tool reported (the `kind` of the wire).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum ToolFailureKind {
        /// The tool raised an exception.
        ToolError,
        /// The tool was run on a column the process does not hold.
        UnknownSlot,
        /// The tool does not exist in the file.
        UnknownTool,
        /// The process panicked while running the tool.
        Panic,
        /// This build cannot run extensions.
        Unsupported,
        /// The protocol of the extension is not the application's.
        ProtocolMismatch,
        /// Any other kind: its raw name.
        Other(String),
    }

    impl ToolFailureKind {
        /// Reads the `kind` of a wire error.
        pub fn parse(kind: &str) -> Self {
            match kind {
                "tool_error" => Self::ToolError,
                "unknown_slot" => Self::UnknownSlot,
                "unknown_tool" => Self::UnknownTool,
                "panic" => Self::Panic,
                "unsupported" => Self::Unsupported,
                "protocol_mismatch" => Self::ProtocolMismatch,
                other => Self::Other(other.to_string()),
            }
        }
    }

    /// The sentence of a tool failure. The detail (a traceback) stays in the
    /// log file of the extension.
    pub fn tool_message(kind: &ToolFailureKind) -> String {
        match kind {
            ToolFailureKind::ToolError => tr!("error-extension-tool"),
            ToolFailureKind::UnknownSlot => tr!("error-extension-tool-data"),
            ToolFailureKind::UnknownTool => tr!("error-extension-tool-missing"),
            ToolFailureKind::Panic => tr!("error-extension-tool-panic"),
            ToolFailureKind::Unsupported => tr!("error-extension-unsupported"),
            ToolFailureKind::ProtocolMismatch => tr!("error-extension-protocol"),
            ToolFailureKind::Other(kind) => tr!("error-extension-tool-other", kind = kind.as_str()),
        }
    }

    /// The sentence of a result that does not match what the tool declared.
    pub fn declare_message(error: &DeclareError) -> String {
        match error {
            DeclareError::UnknownOutput { name } => {
                tr!("error-extension-output-unknown", name = name.as_str())
            }
            DeclareError::MissingOutput { name } => {
                tr!("error-extension-output-missing", name = name.as_str())
            }
            DeclareError::BadNote { setting } => {
                tr!("error-extension-note", setting = setting.as_str())
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use stokesforge_core::NodeId;
        use stokesforge_session::SessionError;

        #[test]
        fn every_panel_refusal_has_its_sentence_and_no_jargon() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let reasons = [
                InvalidReason::Malformed("x".into()),
                InvalidReason::DuplicateId("a".into()),
                InvalidReason::EmptyId,
                InvalidReason::EmptyLabel,
                InvalidReason::EmptyRange,
                InvalidReason::NotFinite,
                InvalidReason::BadStep,
                InvalidReason::DefaultOutOfBounds,
                InvalidReason::EmptyOptions,
                InvalidReason::DuplicateOption("o".into()),
            ];
            let mut errors = vec![
                DescribeError::NewerVersion {
                    found: 2,
                    supported: 1,
                },
                DescribeError::UnknownWidget {
                    kind: "knob".into(),
                    index: 2,
                },
            ];
            errors.extend(reasons.into_iter().map(|reason| DescribeError::Invalid {
                what: "widgets[1]".into(),
                reason,
            }));
            for error in errors {
                crate::errors::tests_support::check(&error, &describe_message(&error));
            }
        }

        #[test]
        fn every_start_failure_tool_failure_and_mismatch_has_its_sentence() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let io = || std::io::Error::from(std::io::ErrorKind::NotFound);
            let launch = [
                LaunchError::Log {
                    path: "l".into(),
                    source: io(),
                },
                LaunchError::Spawn {
                    program: "p".into(),
                    source: io(),
                },
            ];
            for error in &launch {
                crate::errors::tests_support::check(error, &launch_message(error));
            }
            for kind in [
                "tool_error",
                "unknown_slot",
                "unknown_tool",
                "panic",
                "unsupported",
                "protocol_mismatch",
                "something_new",
            ] {
                let parsed = ToolFailureKind::parse(kind);
                crate::errors::tests_support::check(&kind, &tool_message(&parsed));
            }
            let declared = [
                DeclareError::UnknownOutput { name: "a".into() },
                DeclareError::MissingOutput { name: "a".into() },
                DeclareError::BadNote {
                    setting: "w".into(),
                },
            ];
            for error in &declared {
                crate::errors::tests_support::check(error, &declare_message(error));
            }
        }

        fn every_variant() -> Vec<ExtensionWriteError> {
            let column = NodeId::from_raw(7);
            let mut samples = vec![
                ExtensionWriteError::StaleEpoch,
                ExtensionWriteError::StaleRead { column },
                ExtensionWriteError::Busy,
                ExtensionWriteError::Unseen { column },
                ExtensionWriteError::NotASheet { node: column },
                ExtensionWriteError::Shortening {
                    column,
                    len: 10,
                    new_len: 4,
                },
                ExtensionWriteError::NonFinite,
                ExtensionWriteError::Panicked,
                ExtensionWriteError::FollowUpRefused {
                    command: "AddColumn".into(),
                },
                ExtensionWriteError::Session(SessionError::Disconnected),
            ];
            for reason in [
                NotWritableReason::Mixed,
                NotWritableReason::Formula,
                NotWritableReason::AnalysisOutput,
                NotWritableReason::NotAColumn,
            ] {
                samples.push(ExtensionWriteError::NotWritable { column, reason });
            }
            let mut seen = [false; 11];
            for sample in &samples {
                let index = match sample {
                    ExtensionWriteError::StaleEpoch => 0,
                    ExtensionWriteError::StaleRead { .. } => 1,
                    ExtensionWriteError::Busy => 2,
                    ExtensionWriteError::Unseen { .. } => 3,
                    ExtensionWriteError::NotWritable { .. } => 4,
                    ExtensionWriteError::NotASheet { .. } => 5,
                    ExtensionWriteError::Shortening { .. } => 6,
                    ExtensionWriteError::NonFinite => 7,
                    ExtensionWriteError::Panicked => 8,
                    ExtensionWriteError::Session(_) => 9,
                    ExtensionWriteError::FollowUpRefused { .. } => 10,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }

        #[test]
        fn the_row_counts_enter_the_shortening_sentence() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let error = ExtensionWriteError::Shortening {
                column: NodeId::from_raw(7),
                len: 10,
                new_len: 4,
            };
            assert_eq!(
                error_message(&error),
                "The result has 4 rows, fewer than the 10 of the column it replaces"
            );
        }
    }
}

/// Errors of the data a figure carries (#576, `stokesforge-persistence`).
pub mod graph_payload {
    use stokesforge_persistence::graph_payload::GraphPayloadError;

    use crate::tr;

    /// The sentence of a [`GraphPayloadError`].
    pub fn error_message(error: &GraphPayloadError) -> String {
        match error {
            GraphPayloadError::NewerVersion { .. } => tr!("error-graph-data-newer"),
            GraphPayloadError::TooLarge { limit } => tr!(
                "error-graph-data-too-large",
                limit = i64::try_from(limit >> 20).unwrap_or(i64::MAX)
            ),
            GraphPayloadError::Malformed(detail) => {
                tr!("error-graph-data-damaged", detail = detail.to_string())
            }
            GraphPayloadError::Build(source) => super::model::error_message(source),
            GraphPayloadError::Content(source) => super::file::error_message(source),
        }
    }

    /// The sentence of a [`GraphPayloadError`] met while opening the image
    /// `path`: it names the user's file.
    pub fn open_message(error: &GraphPayloadError, path: &std::path::Path) -> String {
        let path = path.display().to_string();
        match error {
            GraphPayloadError::NewerVersion { .. } => tr!("error-figure-newer", path = path),
            GraphPayloadError::TooLarge { limit } => tr!(
                "error-figure-too-large",
                path = path,
                limit = i64::try_from(limit >> 20).unwrap_or(i64::MAX)
            ),
            GraphPayloadError::Malformed(detail) => tr!(
                "error-figure-damaged",
                path = path,
                detail = detail.to_string()
            ),
            // The image is there; what is inside is not a project.
            GraphPayloadError::Content(
                stokesforge_persistence::PersistenceError::NotAStokesForgeFile { .. },
            ) => tr!(
                "error-figure-damaged",
                path = path,
                detail = "unreadable content"
            ),
            GraphPayloadError::Build(source) => super::model::error_message(source),
            GraphPayloadError::Content(source) => super::file::error_message(source),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in [
                GraphPayloadError::NewerVersion {
                    found: 2,
                    supported: 1,
                },
                GraphPayloadError::TooLarge { limit: 64 << 20 },
                GraphPayloadError::Malformed("truncated envelope"),
                GraphPayloadError::Build(stokesforge_core::CoreError::IdentifiersExhausted),
                GraphPayloadError::Content(
                    stokesforge_persistence::PersistenceError::NotAStokesForgeFile {
                        path: "Figure.svg".into(),
                    },
                ),
            ] {
                crate::errors::tests_support::check(&error, &error_message(&error));
                let opening = open_message(&error, std::path::Path::new("Figure.svg"));
                crate::errors::tests_support::check(&error, &opening);
            }
        }
    }
}

/// Read and write errors of a `.stf` file (`stokesforge-persistence`).
pub mod file {
    use stokesforge_persistence::PersistenceError;

    use crate::tr;

    /// The sentence of a [`PersistenceError`].
    pub fn error_message(error: &PersistenceError) -> String {
        match error {
            PersistenceError::Io { path, source } => tr!(
                "error-file-io",
                path = path.display().to_string(),
                detail = source.to_string()
            ),
            PersistenceError::TooLarge { path, size, limit } => {
                // In MB, rounded up for the size: "513 MB" for a limit of 512, never "512 MB,
                // limit 512 MB".
                let size_mb = i64::try_from(size.div_ceil(1 << 20)).unwrap_or(i64::MAX);
                let limit_mb = i64::try_from(*limit >> 20).unwrap_or(i64::MAX);
                tr!(
                    "error-file-too-large",
                    path = path.display().to_string(),
                    size = size_mb,
                    limit = limit_mb
                )
            }
            PersistenceError::TooManyCells { path, cells, limit } => tr!(
                "error-file-too-many-cells",
                path = path.display().to_string(),
                cells = i64::try_from(cells.div_ceil(1_000_000)).unwrap_or(i64::MAX),
                limit = i64::try_from(limit / 1_000_000).unwrap_or(i64::MAX)
            ),
            PersistenceError::NotAStokesForgeFile { path } => {
                tr!(
                    "error-file-not-stokesforge",
                    path = path.display().to_string()
                )
            }
            PersistenceError::UnsupportedVersion {
                path,
                found,
                supported,
            } => tr!(
                "error-file-too-new",
                path = path.display().to_string(),
                found = i64::from(*found),
                supported = i64::from(*supported)
            ),
            PersistenceError::Corrupt { path, detail } => tr!(
                "error-file-corrupt",
                path = path.display().to_string(),
                detail = detail.as_str()
            ),
            PersistenceError::InvalidModel { path, source } => tr!(
                "error-file-invalid-project",
                path = path.display().to_string(),
                detail = super::model::error_message(source)
            ),
            PersistenceError::UnknownVariant { path, detail } => tr!(
                "error-file-unknown-feature",
                path = path.display().to_string(),
                detail = detail.as_str()
            ),
            PersistenceError::ConcurrentModification { path, .. } => {
                tr!("error-file-changed", path = path.display().to_string())
            }
            PersistenceError::UnreadableTarget { path, detail } => tr!(
                "error-file-unreadable-target",
                path = path.display().to_string(),
                detail = detail.as_str()
            ),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use stokesforge_core::CoreError;

        fn every_variant() -> Vec<PersistenceError> {
            let path = || std::path::PathBuf::from("/data/run.stf");
            let samples = vec![
                PersistenceError::Io {
                    path: path(),
                    source: std::io::Error::other("disk full"),
                },
                PersistenceError::NotAStokesForgeFile { path: path() },
                PersistenceError::UnsupportedVersion {
                    path: path(),
                    found: 9,
                    supported: 2,
                },
                PersistenceError::Corrupt {
                    path: path(),
                    detail: "header truncated".into(),
                },
                PersistenceError::InvalidModel {
                    path: path(),
                    source: CoreError::IdentifiersExhausted,
                },
                PersistenceError::UnknownVariant {
                    path: path(),
                    detail: "unknown variant `Polar`".into(),
                },
                PersistenceError::ConcurrentModification {
                    path: path(),
                    expected: 1,
                    found: 2,
                },
                PersistenceError::UnreadableTarget {
                    path: path(),
                    detail: "header truncated".into(),
                },
                PersistenceError::TooLarge {
                    path: path(),
                    size: 600 << 20,
                    limit: 512 << 20,
                },
                PersistenceError::TooManyCells {
                    path: path(),
                    cells: 2_000_000_000,
                    limit: 1_000_000_000,
                },
            ];
            let mut seen = [false; 10];
            for sample in &samples {
                let index = match sample {
                    PersistenceError::Io { .. } => 0,
                    PersistenceError::NotAStokesForgeFile { .. } => 1,
                    PersistenceError::UnsupportedVersion { .. } => 2,
                    PersistenceError::Corrupt { .. } => 3,
                    PersistenceError::InvalidModel { .. } => 4,
                    PersistenceError::UnknownVariant { .. } => 5,
                    PersistenceError::ConcurrentModification { .. } => 6,
                    PersistenceError::UnreadableTarget { .. } => 7,
                    PersistenceError::TooLarge { .. } => 8,
                    PersistenceError::TooManyCells { .. } => 9,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }

        #[test]
        fn the_fields_enter_the_sentence() {
            // These sentences are compared in English: the language does not depend on the
            // environment (`STOKESFORGE_LANG`, preferences) of whoever runs the test.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            assert_eq!(
                error_message(&PersistenceError::NotAStokesForgeFile {
                    path: "/data/run.stf".into()
                }),
                "/data/run.stf is not a StokesForge file"
            );
            assert_eq!(
                error_message(&PersistenceError::UnsupportedVersion {
                    path: "/data/run.stf".into(),
                    found: 9,
                    supported: 2
                }),
                "/data/run.stf was saved by a newer version of StokesForge (file format 9, this version reads up to 2): update StokesForge to open it"
            );
        }
    }
}

/// Parse errors of an instrument file (`stokesforge-import`,
/// `stokesforge-importer`).
pub mod import {
    use stokesforge_import::{ChooseError, ImportError, SaveIssue};
    use stokesforge_importer::{ImportFailure, ImportFailureCause};

    use crate::state::ImportReadError;

    use crate::tr;

    /// The sentence of an [`ImportError`].
    pub fn error_message(error: &ImportError) -> String {
        match error {
            ImportError::NotText => tr!("error-import-binary"),
            ImportError::Empty => tr!("error-import-empty"),
            ImportError::NoDataRows => tr!("error-import-no-data"),
            ImportError::WhitespaceWithSpaceThousands => tr!("error-import-whitespace-thousands"),
        }
    }

    /// The sentence of a [`ChooseError`]: why no recipe could be chosen for a file.
    pub fn choose_message(error: &ChooseError) -> String {
        match error {
            ChooseError::UnknownTemplate { name } => {
                tr!("error-choose-unknown-template", name = name.as_str())
            }
            ChooseError::Unreadable { message } => {
                tr!("error-choose-unreadable", detail = super::fallback(message))
            }
            ChooseError::Binary => tr!("error-import-binary"),
            ChooseError::Empty => tr!("error-import-empty"),
            ChooseError::NoNumbers => tr!("error-choose-no-numbers"),
            ChooseError::Nmr => tr!("error-choose-nmr"),
        }
    }

    /// The sentence of a [`SaveIssue`]: why a template cannot be saved.
    pub fn save_issue_message(issue: SaveIssue) -> String {
        match issue {
            SaveIssue::NoName => tr!("error-template-name-required"),
            SaveIssue::NoCondition => tr!("error-template-save-no-condition"),
        }
    }

    /// The sentence of an [`ImportReadError`] of the import window.
    pub fn read_message(error: &ImportReadError) -> String {
        match error {
            ImportReadError::NoImport => tr!("error-import-not-open"),
            ImportReadError::Read { path, error } => tr!(
                "error-import-file",
                path = path.display().to_string(),
                detail = super::io::error_message(error)
            ),
            ImportReadError::Parse(error) => error_message(error),
        }
    }

    /// The sentence of an [`ImportFailure`]: the file, then what happened.
    pub fn failure_message(failure: &ImportFailure) -> String {
        let detail = match &failure.cause {
            ImportFailureCause::Read(message) => super::fallback(message),
            ImportFailureCause::Parse(error) => error_message(error),
            ImportFailureCause::Origin(error) => super::origin::error_message(error),
        };
        tr!(
            "error-import-file",
            path = failure.path.display().to_string(),
            detail = detail
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn every_variant() -> Vec<ImportError> {
            let samples = vec![
                ImportError::NotText,
                ImportError::Empty,
                ImportError::NoDataRows,
                ImportError::WhitespaceWithSpaceThousands,
            ];
            let mut seen = [false; 4];
            for sample in &samples {
                let index = match sample {
                    ImportError::NotText => 0,
                    ImportError::Empty => 1,
                    ImportError::NoDataRows => 2,
                    ImportError::WhitespaceWithSpaceThousands => 3,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }

        #[test]
        fn a_refused_choice_and_a_refused_save_have_their_sentence() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let every_choose = [
                ChooseError::UnknownTemplate { name: "T".into() },
                ChooseError::Unreadable {
                    message: "denied".into(),
                },
                ChooseError::Binary,
                ChooseError::Empty,
                ChooseError::NoNumbers,
                ChooseError::Nmr,
            ];
            for error in &every_choose {
                crate::errors::tests_support::check(error, &choose_message(error));
            }
            assert_eq!(
                choose_message(&ChooseError::Nmr),
                "This file holds NMR data, which StokesForge does not read"
            );
            for issue in [SaveIssue::NoName, SaveIssue::NoCondition] {
                let text = save_issue_message(issue);
                assert!(!text.is_empty() && !text.contains("NoCondition"), "{text}");
            }
        }

        #[test]
        fn a_failed_file_names_the_file_and_the_cause() {
            // These sentences are compared in English: the language does not depend on the
            // environment (`STOKESFORGE_LANG`, preferences) of whoever runs the test.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let failure = ImportFailure {
                path: "/data/a.csv".into(),
                cause: ImportFailureCause::Parse(ImportError::Empty),
            };
            assert_eq!(failure_message(&failure), "/data/a.csv: The file is empty");
            let failure = ImportFailure {
                path: "/data/a.csv".into(),
                cause: ImportFailureCause::Read("No such file or directory".into()),
            };
            assert_eq!(
                failure_message(&failure),
                "/data/a.csv: No such file or directory"
            );
        }
    }
}

/// Errors of an Origin project file (`stokesforge-import::origin`). Offsets
/// and sizes of the raw `Display` are not shown to the user.
pub mod origin {
    use stokesforge_import::origin::OriginError;

    use crate::tr;

    /// The sentence of an [`OriginError`].
    pub fn error_message(error: &OriginError) -> String {
        match error {
            OriginError::NotOrigin => tr!("error-import-origin-not-origin"),
            OriginError::OpjuUnsupported { .. } => tr!("error-import-origin-opju-unsupported"),
            OriginError::TooManyCells { .. } => tr!("error-import-origin-too-many-cells"),
            OriginError::TooMuchText { .. } => tr!("error-import-origin-too-much-text"),
            OriginError::UnsupportedVersion { .. } => tr!("error-import-origin-version"),
            OriginError::Truncated { .. } => tr!("error-import-origin-truncated"),
            OriginError::BadDelimiter { .. } => tr!("error-import-origin-bad-structure"),
            OriginError::SizeOutOfRange { .. } => tr!("error-import-origin-item-too-large"),
            OriginError::TooDeep => tr!("error-import-origin-too-deep"),
            OriginError::ShortRecord { .. } => tr!("error-import-origin-short-item"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn every_variant() -> Vec<OriginError> {
            let samples = vec![
                OriginError::NotOrigin,
                OriginError::OpjuUnsupported {
                    offset: 16,
                    what: "a block",
                },
                OriginError::TooManyCells { limit: 5 },
                OriginError::TooMuchText { limit: 5 },
                OriginError::UnsupportedVersion { version: 1.0 },
                OriginError::Truncated { offset: 16 },
                OriginError::BadDelimiter { offset: 16 },
                OriginError::SizeOutOfRange {
                    offset: 16,
                    size: 99,
                },
                OriginError::TooDeep,
                OriginError::ShortRecord { what: "a header" },
            ];
            let mut seen = [false; 10];
            for sample in &samples {
                let index = match sample {
                    OriginError::NotOrigin => 0,
                    OriginError::OpjuUnsupported { .. } => 1,
                    OriginError::TooManyCells { .. } => 2,
                    OriginError::TooMuchText { .. } => 3,
                    OriginError::UnsupportedVersion { .. } => 4,
                    OriginError::Truncated { .. } => 5,
                    OriginError::BadDelimiter { .. } => 6,
                    OriginError::SizeOutOfRange { .. } => 7,
                    OriginError::TooDeep => 8,
                    OriginError::ShortRecord { .. } => 9,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }

        #[test]
        fn offsets_are_not_shown_and_each_variant_has_its_own_sentence() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let sentences: Vec<String> = every_variant().iter().map(error_message).collect();
            for sentence in &sentences {
                assert!(!sentence.contains("0x") && !sentence.contains("offset"));
            }
            let mut sorted = sentences.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(
                sorted.len(),
                sentences.len(),
                "two variants share a sentence"
            );
        }
    }
}

/// Errors of a calculated-column formula (`stokesforge-core::formula`).
/// A number typed by hand that an `f64` cannot hold (#429): shared by the
/// formula literals and the data cells.
pub mod number {
    use stokesforge_core::number_format::NumberOutOfRange;

    use crate::tr;

    /// The sentence of a [`NumberOutOfRange`].
    pub fn error_message(error: &NumberOutOfRange) -> String {
        let number = shorten_number(&error.text);
        if error.too_large {
            tr!("error-number-too-large", number = number.as_str())
        } else {
            tr!("error-number-too-small", number = number.as_str())
        }
    }

    /// A pasted block refused as a whole because of one number (#429).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PasteOutOfRange {
        /// The first value beyond the range, in reading order.
        pub number: NumberOutOfRange,
        /// Its destination row as the grid shows it (1-based).
        pub row: usize,
    }

    impl std::fmt::Display for PasteOutOfRange {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "nothing was pasted: {} (row {})", self.number, self.row)
        }
    }

    impl std::error::Error for PasteOutOfRange {}

    /// The sentence of a [`PasteOutOfRange`].
    pub fn paste_error_message(error: &PasteOutOfRange) -> String {
        let number = shorten_number(&error.number.text);
        if error.number.too_large {
            tr!(
                "error-paste-number-too-large",
                number = number.as_str(),
                row = error.row
            )
        } else {
            tr!(
                "error-paste-number-too-small",
                number = number.as_str(),
                row = error.row
            )
        }
    }

    /// A literal longer than 20 characters (a 400-digit number) is cut to its
    /// first 12 characters followed by an ellipsis.
    fn shorten_number(text: &str) -> String {
        if text.chars().count() > 20 {
            let head: String = text.chars().take(12).collect();
            format!("{head}\u{2026}")
        } else {
            text.to_string()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn samples() -> [NumberOutOfRange; 2] {
            [
                NumberOutOfRange {
                    text: "1e400".into(),
                    too_large: true,
                },
                NumberOutOfRange {
                    text: "1e-400".into(),
                    too_large: false,
                },
            ]
        }

        #[test]
        fn each_side_has_its_sentence_and_no_jargon() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            for error in samples() {
                let message = error_message(&error);
                crate::errors::tests_support::check(&error, &message);
                assert!(message.contains(&error.text), "{message}");
            }
            assert!(error_message(&samples()[0]).contains("too large"));
            assert!(error_message(&samples()[1]).contains("too small"));
        }

        #[test]
        fn a_refused_paste_names_the_number_and_the_row() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            for number in samples() {
                let error = PasteOutOfRange { number, row: 7 };
                let message = paste_error_message(&error);
                crate::errors::tests_support::check(&error, &message);
                assert!(message.starts_with("Nothing was pasted."), "{message}");
                assert!(message.contains("(row 7)"), "{message}");
                assert!(message.contains(&error.number.text), "{message}");
            }
        }
    }
}

pub mod formula {
    use stokesforge_core::FormulaError;

    use crate::tr;

    /// The sentence of a [`FormulaError`].
    pub fn error_message(error: &FormulaError) -> String {
        match error {
            // No detail: the raw parser text is for the CLI and `pyst` (#433).
            FormulaError::Parse(_) => tr!("error-formula-syntax"),
            FormulaError::UnknownColumn(letter) => {
                tr!("error-formula-unknown-column", letter = letter.as_str())
            }
            FormulaError::SelfReference(letter) => {
                tr!("error-formula-self-reference", letter = letter.as_str())
            }
            FormulaError::DeletedColumn => tr!("error-formula-deleted-column"),
            FormulaError::Cycle => tr!("error-formula-cycle"),
            FormulaError::ReadsFollowingSheet { transposed, source } => tr!(
                "error-formula-reads-following-sheet",
                source = source.as_str(),
                sheet = transposed.as_str()
            ),
            FormulaError::TooDeep => tr!("error-formula-too-deep"),
            FormulaError::UnknownFunction { name, suggestion } => match suggestion {
                Some(nearest) => tr!(
                    "error-formula-unknown-function-suggestion",
                    name = name.as_str(),
                    suggestion = nearest.as_str()
                ),
                None => tr!("error-formula-unknown-function", name = name.as_str()),
            },
            FormulaError::WrongArgumentCount {
                name,
                expected,
                found,
                suggestion,
            } => {
                // Numbers only: the catalog picks the sentence (and its "or")
                // by the number of accepted counts, in each language. Up to
                // three counts are spelled out (`second` is the one after the
                // first); no function accepts more.
                let count = expected.len() as i64;
                let first = expected.first().copied().unwrap_or(0) as i64;
                let second = expected.get(1).copied().unwrap_or(0) as i64;
                let last = expected.last().copied().unwrap_or(0) as i64;
                let found = *found as i64;
                let name: &str = name;
                match *suggestion {
                    Some(other) => tr!(
                        "error-formula-wrong-argument-count-suggestion",
                        name = name,
                        count = count,
                        first = first,
                        second = second,
                        last = last,
                        found = found,
                        suggestion = other
                    ),
                    None => tr!(
                        "error-formula-wrong-argument-count",
                        name = name,
                        count = count,
                        first = first,
                        second = second,
                        last = last,
                        found = found
                    ),
                }
            }
            FormulaError::NotAFunction(letter) => {
                tr!("error-formula-not-a-function", letter = letter.as_str())
            }
            FormulaError::PiNeedsParentheses => tr!("error-formula-pi-needs-parentheses"),
            FormulaError::ColumnExpected { name } => {
                let name: &str = name;
                tr!("error-formula-column-expected", name = name)
            }
            FormulaError::NoPairedX => tr!("error-formula-no-paired-x"),
            FormulaError::NoPoint => tr!("error-formula-no-point"),
            FormulaError::NumberOutOfRange { text, too_large } => {
                super::number::error_message(&stokesforge_core::number_format::NumberOutOfRange {
                    text: text.clone(),
                    too_large: *too_large,
                })
            }
            FormulaError::UnknownSheet(name) => {
                tr!("error-formula-unknown-sheet", name = name.as_str())
            }
            FormulaError::UnknownWorkbook(name) => {
                tr!("error-formula-unknown-workbook", name = name.as_str())
            }
            FormulaError::WorkbookWithoutSheet(name) => {
                tr!("error-formula-workbook-without-sheet", name = name.as_str())
            }
            FormulaError::AmbiguousWorkbook(name) => {
                tr!("error-formula-ambiguous-workbook", name = name.as_str())
            }
            FormulaError::AmbiguousName(name) => {
                tr!("error-formula-ambiguous-name", name = name.as_str())
            }
            FormulaError::UnknownColumnIn { sheet, column } => tr!(
                "error-formula-unknown-column-in",
                sheet = sheet.as_str(),
                column = column.as_str()
            ),
            FormulaError::RemoteXColumn => tr!("error-formula-remote-x"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn every_variant() -> Vec<FormulaError> {
            let samples = vec![
                FormulaError::Parse("incomplete expression".into()),
                FormulaError::UnknownColumn("C".into()),
                FormulaError::SelfReference("A".into()),
                FormulaError::DeletedColumn,
                FormulaError::Cycle,
                FormulaError::TooDeep,
                FormulaError::UnknownFunction {
                    name: "foo".into(),
                    suggestion: None,
                },
                FormulaError::UnknownFunction {
                    name: "sqr".into(),
                    suggestion: Some("sqrt".into()),
                },
                FormulaError::WrongArgumentCount {
                    name: "exp",
                    expected: &[1],
                    found: 2,
                    suggestion: None,
                },
                FormulaError::WrongArgumentCount {
                    name: "log",
                    expected: &[1],
                    found: 2,
                    suggestion: Some("logx"),
                },
                FormulaError::NotAFunction("A".into()),
                FormulaError::PiNeedsParentheses,
                FormulaError::ColumnExpected { name: "max" },
                FormulaError::NoPairedX,
                FormulaError::NoPoint,
                FormulaError::NumberOutOfRange {
                    text: "1e400".into(),
                    too_large: true,
                },
                FormulaError::NumberOutOfRange {
                    text: "1e-400".into(),
                    too_large: false,
                },
                FormulaError::UnknownSheet("Sheet9".into()),
                FormulaError::UnknownWorkbook("Book9".into()),
                FormulaError::WorkbookWithoutSheet("Book2".into()),
                FormulaError::AmbiguousWorkbook("Book2".into()),
                FormulaError::AmbiguousName("Blanc".into()),
                FormulaError::UnknownColumnIn {
                    sheet: "Sheet3".into(),
                    column: "Z".into(),
                },
                FormulaError::RemoteXColumn,
                FormulaError::ReadsFollowingSheet {
                    transposed: "Sheet1ᵀ".into(),
                    source: "Sheet1".into(),
                },
            ];
            let mut seen = [false; 22];
            let mut ranges = [false; 2];
            let mut suggested = [false; 2];
            for sample in &samples {
                let index = match sample {
                    FormulaError::Parse(_) => 0,
                    FormulaError::UnknownColumn(_) => 1,
                    FormulaError::SelfReference(_) => 2,
                    FormulaError::DeletedColumn => 3,
                    FormulaError::Cycle => 4,
                    FormulaError::TooDeep => 5,
                    FormulaError::UnknownFunction { suggestion, .. } => {
                        suggested[0] |= suggestion.is_some();
                        6
                    }
                    FormulaError::WrongArgumentCount { suggestion, .. } => {
                        suggested[1] |= suggestion.is_some();
                        7
                    }
                    FormulaError::NotAFunction(_) => 8,
                    FormulaError::PiNeedsParentheses => 9,
                    FormulaError::ColumnExpected { .. } => 10,
                    FormulaError::NoPairedX => 11,
                    FormulaError::NoPoint => 12,
                    FormulaError::NumberOutOfRange { too_large, .. } => {
                        ranges[usize::from(*too_large)] = true;
                        13
                    }
                    FormulaError::UnknownSheet(_) => 14,
                    FormulaError::UnknownWorkbook(_) => 15,
                    FormulaError::WorkbookWithoutSheet(_) => 16,
                    FormulaError::AmbiguousWorkbook(_) => 17,
                    FormulaError::AmbiguousName(_) => 18,
                    FormulaError::UnknownColumnIn { .. } => 19,
                    FormulaError::RemoteXColumn => 20,
                    FormulaError::ReadsFollowingSheet { .. } => 21,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            assert!(suggested.iter().all(|&s| s), "a suggestion has no example");
            assert!(ranges.iter().all(|&s| s), "a range side has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }

        #[test]
        fn a_syntax_error_sentence_holds_no_parser_detail() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let message = error_message(&FormulaError::Parse("unexpected token Plus".into()));
            assert!(
                !message.contains("Plus") && !message.contains("token"),
                "{message}"
            );
            assert_eq!(
                message,
                "The formula is incomplete or not valid. Check the operators and the parentheses"
            );
        }

        #[test]
        fn a_long_number_is_shortened_in_the_sentence() {
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let long = format!("1{}", "0".repeat(400));
            let message = error_message(&FormulaError::NumberOutOfRange {
                text: long,
                too_large: true,
            });
            assert!(
                message.starts_with("The number 100000000000\u{2026} is too large"),
                "{message}"
            );
            let twenty = "9".repeat(20);
            let message = error_message(&FormulaError::NumberOutOfRange {
                text: twenty.clone(),
                too_large: true,
            });
            assert!(message.contains(&twenty), "{message}");
        }

        #[test]
        fn the_deleted_column_says_what_to_replace() {
            // Compared in English: the language does not depend on the environment.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            assert_eq!(
                error_message(&FormulaError::DeletedColumn),
                "Column deleted. Replace #REF with a column letter"
            );
            // The `Display` of the crate below stays raw English.
            assert_eq!(
                FormulaError::DeletedColumn.to_string(),
                "the formula reads a column that no longer exists in the worksheet"
            );
            // The French catalog carries the same key.
            let fr = include_str!("../i18n/fr/stokesforge_app.ftl");
            assert!(fr.contains(
                // lang: fr
                "error-formula-deleted-column = Colonne supprimée. Remplacer #REF par une lettre de colonne"
            ));
        }

        fn wrong_count(
            name: &'static str,
            expected: &'static [usize],
            found: usize,
            suggestion: Option<&'static str>,
        ) -> String {
            error_message(&FormulaError::WrongArgumentCount {
                name,
                expected,
                found,
                suggestion,
            })
        }

        #[test]
        fn the_function_errors_say_what_to_write() {
            // Compared in English: the language does not depend on the environment.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            assert_eq!(
                error_message(&FormulaError::UnknownFunction {
                    name: "foo".into(),
                    suggestion: None
                }),
                "Unknown function foo. Check its spelling"
            );
            assert_eq!(
                error_message(&FormulaError::UnknownFunction {
                    name: "sqr".into(),
                    suggestion: Some("sqrt".into())
                }),
                "Unknown function sqr. Did you mean sqrt?"
            );
            assert_eq!(
                wrong_count("if", &[3], 2, None),
                "Function if takes 3 arguments (found 2)"
            );
            assert_eq!(
                wrong_count("pi", &[0], 1, None),
                "Function pi takes no arguments (found 1)"
            );
            assert_eq!(
                wrong_count("abs", &[1], 2, None),
                "Function abs takes 1 argument (found 2)"
            );
            assert_eq!(
                wrong_count("f", &[1, 2], 3, None),
                "Function f takes 1 or 2 arguments (found 3)"
            );
            assert_eq!(
                wrong_count("f", &[1, 2, 3], 4, None),
                "Function f takes 1, 2 or 3 arguments (found 4)"
            );
            assert_eq!(
                wrong_count("log", &[1], 2, Some("logx")),
                "Function log takes 1 argument (found 2). Use logx instead"
            );
            // The same sentences in French: the singular of the CLDR rule
            // covers 0 as well, which the catalog must not turn into "0 argument".
            crate::i18n::set_language(crate::i18n::Language::French);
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
            crate::i18n::set_language(crate::i18n::Language::English);
            assert_eq!(
                error_message(&FormulaError::NotAFunction("A".into())),
                "A is a column, not a function. To multiply, write A*(...)"
            );
            assert_eq!(
                error_message(&FormulaError::PiNeedsParentheses),
                "For the number π, write pi() (a lone pi would be column PI)"
            );
            // The French catalog carries the same keys.
            let fr = include_str!("../i18n/fr/stokesforge_app.ftl");
            for key in [
                "error-formula-unknown-function",
                "error-formula-unknown-function-suggestion",
                "error-formula-wrong-argument-count",
                "error-formula-wrong-argument-count-suggestion",
                "error-formula-not-a-function",
                "error-formula-pi-needs-parentheses",
            ] {
                assert!(fr.contains(&format!("{key} = ")), "{key}");
            }
        }

        #[test]
        fn the_too_deep_formula_error_is_put_into_a_sentence() {
            use stokesforge_core::{ColumnFormula, FormulaPart, NodeId};
            let formula = ColumnFormula::from_parts(vec![
                FormulaPart::Text("(".repeat(101)),
                FormulaPart::Column(NodeId::from_raw(1)),
                FormulaPart::Text(")".repeat(101)),
            ]);
            let error = formula.compile().unwrap_err();
            assert_eq!(error, FormulaError::TooDeep);
            // Compared in English: the language does not depend on the environment.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            assert_eq!(
                error_message(&error),
                "The formula is nested too deeply. Simplify it (fewer nested parentheses or chained terms)"
            );
            // The `Display` of the crate below stays raw English.
            assert_eq!(error.to_string(), "formula nested too deeply");
            // The French catalog carries the same key.
            let fr = include_str!("../i18n/fr/stokesforge_app.ftl");
            assert!(fr.contains(
                // lang: fr
                "error-formula-too-deep = La formule est trop imbriquée. La simplifier (moins de parenthèses imbriquées ou de termes enchaînés)"
            ));
        }
    }
}

/// Errors of an analysis computation (`stokesforge-analysis`, #181).
pub mod analysis {
    use stokesforge_analysis::expr::{ExprError, ExprErrorKind};
    use stokesforge_analysis::AnalysisError;

    use crate::tr;

    /// A count for Fluent, which does not convert `usize`.
    fn number(count: usize) -> i64 {
        i64::try_from(count).unwrap_or(i64::MAX)
    }

    /// The sentence of an [`AnalysisError`].
    pub fn error_message(error: &AnalysisError) -> String {
        match error {
            AnalysisError::NotEnoughPoints { found, needed } => tr!(
                "error-analysis-not-enough-points",
                found = number(*found),
                needed = number(*needed)
            ),
            AnalysisError::DuplicateX => tr!("error-analysis-duplicate-x"),
            AnalysisError::BadExpression(detail) => {
                tr!(
                    "error-analysis-bad-expression",
                    detail = expr_message(detail)
                )
            }
            AnalysisError::NoFreeParameter => tr!("error-analysis-no-free-parameter"),
            AnalysisError::EmptyBounds { name, min, max } => tr!(
                "error-analysis-empty-bounds",
                name = name.as_str(),
                min = min.to_string(),
                max = max.to_string()
            ),
            AnalysisError::NonFiniteModel => tr!("error-analysis-non-finite-model"),
            AnalysisError::ModelNotEvaluable => tr!("error-analysis-model-not-evaluable"),
            AnalysisError::SingularSystem => tr!("error-analysis-singular-system"),
            AnalysisError::NotConverged { iterations } => tr!(
                "error-analysis-not-converged",
                iterations = number(*iterations)
            ),
            AnalysisError::NotEnoughAnchors { found, needed } => tr!(
                "error-analysis-not-enough-anchors",
                found = number(*found),
                needed = number(*needed)
            ),
            AnalysisError::ZonesTooSmall {
                found,
                needed,
                degree,
            } => tr!(
                "error-analysis-zones-too-small",
                found = number(*found),
                needed = number(*needed),
                degree = i64::from(*degree)
            ),
            AnalysisError::DuplicateAnchor => tr!("error-analysis-duplicate-anchor"),
            AnalysisError::SplineOutOfRange => tr!("error-analysis-spline-out-of-range"),
            AnalysisError::EmptyReference => tr!("error-analysis-empty-reference"),
            AnalysisError::EmptyResponse => tr!("error-analysis-empty-response"),
            AnalysisError::EmptyRange => tr!("error-analysis-empty-range"),
            // The name is an internal key of the computation crate: each one the user can
            // trigger has its sentence.
            AnalysisError::InvalidParameter { name } => match name.as_str() {
                "peaks" => tr!("error-analysis-no-peak"),
                "sigma" => tr!("error-analysis-bad-sigma"),
                "signal" => tr!("error-analysis-bad-signal"),
                "components" => tr!("error-analysis-bad-components"),
                "degree" => tr!("error-analysis-bad-degree"),
                "iterations" => tr!("error-analysis-bad-iterations"),
                "noise" => tr!("error-analysis-bad-noise"),
                "max_peaks" => tr!("error-analysis-bad-max-peaks"),
                other => tr!("error-analysis-invalid-parameter", name = other),
            },
            AnalysisError::LengthMismatch => tr!("error-analysis-length-mismatch"),
            AnalysisError::CustomModelYTooLarge => tr!("error-analysis-custom-model-y-too-large"),
            AnalysisError::BaselineOutOfRange => tr!("error-analysis-baseline-out-of-range"),
            AnalysisError::ModelXOutOfRange => tr!("error-analysis-model-x-out-of-range"),
            AnalysisError::FittedValueOutOfRange => {
                tr!("error-analysis-fitted-value-out-of-range")
            }
            AnalysisError::OutputUnwritable => tr!("error-analysis-output-unwritable"),
        }
    }

    /// The sentence of a model-expression read error, with its position.
    pub fn expr_message(error: &ExprError) -> String {
        let position = number(error.position);
        match &error.kind {
            ExprErrorKind::Empty => tr!("error-analysis-expr-empty"),
            ExprErrorKind::UnexpectedChar(symbol) => tr!(
                "error-analysis-expr-unexpected-char",
                symbol = symbol.to_string(),
                position = position
            ),
            ExprErrorKind::UnexpectedEnd => {
                tr!("error-analysis-expr-unexpected-end", position = position)
            }
            ExprErrorKind::UnexpectedToken => {
                tr!("error-analysis-expr-unexpected-token", position = position)
            }
            ExprErrorKind::UnbalancedParenthesis => {
                tr!("error-analysis-expr-unbalanced", position = position)
            }
            ExprErrorKind::BadNumber => tr!("error-analysis-expr-bad-number", position = position),
            ExprErrorKind::NumberOutOfRange { text, too_large } => {
                // The sentence of the number gives no position (#438), as for
                // the formulas.
                super::number::error_message(&stokesforge_core::number_format::NumberOutOfRange {
                    text: text.clone(),
                    too_large: *too_large,
                })
            }
            ExprErrorKind::TooDeep => tr!("error-analysis-expr-too-deep", position = position),
            ExprErrorKind::UnknownFunction(name) => tr!(
                "error-analysis-expr-unknown-function",
                name = name.as_str(),
                position = position
            ),
            ExprErrorKind::WrongArgumentCount {
                name,
                expected,
                found,
            } => tr!(
                "error-analysis-expr-wrong-arguments",
                name = name.as_str(),
                expected = number(*expected),
                found = number(*found),
                position = position
            ),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            let samples = [
                AnalysisError::NotEnoughPoints {
                    found: 2,
                    needed: 3,
                },
                AnalysisError::DuplicateX,
                AnalysisError::BadExpression(
                    stokesforge_analysis::expr::Expr::parse("a*").unwrap_err(),
                ),
                AnalysisError::NoFreeParameter,
                AnalysisError::EmptyBounds {
                    name: "tau".into(),
                    min: 2.0,
                    max: 1.0,
                },
                AnalysisError::NonFiniteModel,
                AnalysisError::ModelNotEvaluable,
                AnalysisError::SingularSystem,
                AnalysisError::NotConverged { iterations: 100 },
                AnalysisError::NotEnoughAnchors {
                    found: 1,
                    needed: 2,
                },
                AnalysisError::ZonesTooSmall {
                    found: 1,
                    needed: 4,
                    degree: 3,
                },
                AnalysisError::DuplicateAnchor,
                AnalysisError::SplineOutOfRange,
                AnalysisError::EmptyReference,
                AnalysisError::EmptyResponse,
                AnalysisError::EmptyRange,
                AnalysisError::InvalidParameter {
                    name: "peaks".into(),
                },
                AnalysisError::LengthMismatch,
                AnalysisError::CustomModelYTooLarge,
                AnalysisError::BaselineOutOfRange,
                AnalysisError::ModelXOutOfRange,
                AnalysisError::FittedValueOutOfRange,
                AnalysisError::OutputUnwritable,
            ];
            // A `match` without `_`: a variant with no example does not compile.
            {
                let _language = crate::i18n::test_language(crate::i18n::Language::English);
                let text = error_message(&AnalysisError::BaselineOutOfRange);
                assert!(text.contains("baseline"), "{text}");
                assert!(!text.contains("deconvolved"), "{text}");
            }
            for sample in &samples {
                match sample {
                    AnalysisError::NotEnoughPoints { .. }
                    | AnalysisError::DuplicateX
                    | AnalysisError::BadExpression(_)
                    | AnalysisError::NoFreeParameter
                    | AnalysisError::EmptyBounds { .. }
                    | AnalysisError::NonFiniteModel
                    | AnalysisError::ModelNotEvaluable
                    | AnalysisError::SingularSystem
                    | AnalysisError::NotConverged { .. }
                    | AnalysisError::NotEnoughAnchors { .. }
                    | AnalysisError::ZonesTooSmall { .. }
                    | AnalysisError::DuplicateAnchor
                    | AnalysisError::SplineOutOfRange
                    | AnalysisError::EmptyReference
                    | AnalysisError::EmptyResponse
                    | AnalysisError::EmptyRange
                    | AnalysisError::InvalidParameter { .. }
                    | AnalysisError::LengthMismatch
                    | AnalysisError::CustomModelYTooLarge
                    | AnalysisError::BaselineOutOfRange
                    | AnalysisError::ModelXOutOfRange
                    | AnalysisError::FittedValueOutOfRange
                    | AnalysisError::OutputUnwritable => {}
                }
                crate::errors::tests_support::check(sample, &error_message(sample));
            }
            assert_eq!(samples.len(), 23);
        }

        /// #599: the two refusals of a fit on an extreme X have their own
        /// sentences, not the deconvolution one of `InvalidParameter("signal")`.
        #[test]
        fn the_fit_range_refusals_have_their_own_sentences() {
            {
                let _language = crate::i18n::test_language(crate::i18n::Language::English);
                assert_eq!(
                    error_message(&AnalysisError::ModelXOutOfRange),
                    "X values are too large or too small for this model. Rescale X first"
                );
                assert_eq!(
                    error_message(&AnalysisError::FittedValueOutOfRange),
                    "A fitted value is beyond the range of numbers. Rescale X or Y first"
                );
                let deconvolution = error_message(&AnalysisError::InvalidParameter {
                    name: "signal".into(),
                });
                assert!(deconvolution.starts_with("This signal cannot be deconvolved"));
            }
            let _language = crate::i18n::test_language(crate::i18n::Language::French);
            assert!(error_message(&AnalysisError::ModelXOutOfRange).contains("modèle"));
            assert!(error_message(&AnalysisError::FittedValueOutOfRange).contains("plage"));
        }

        /// #438: a number literal beyond the f64 range of a model has the
        /// sentence of the formulas (no position), long literals shortened.
        #[test]
        fn a_model_number_out_of_range_has_the_number_sentences() {
            use stokesforge_analysis::expr::Expr;
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            let huge = "9".repeat(400);
            let cases = [
                (
                    "x+1e400",
                    "The number 1e400 is too large. The largest is about 1.8e308",
                ),
                (
                    "1e-400",
                    "The number 1e-400 is too small to be stored. The smallest is about 4.9e-324; write 0 for zero",
                ),
                (
                    huge.as_str(),
                    "The number 999999999999\u{2026} is too large. The largest is about 1.8e308",
                ),
            ];
            for (src, sentence) in cases {
                let error = Expr::out_of_range_literal(src).unwrap();
                assert_eq!(expr_message(&error), sentence, "{src}");
            }
            // Wrapped as the form does: the prefix of the model issues stays.
            let error = Expr::out_of_range_literal("1e400").unwrap();
            assert_eq!(
                crate::analysis::issue_message(&crate::analysis::Issue::BadModel(Some(error))),
                "The model is invalid: The number 1e400 is too large. The largest is about 1.8e308"
            );
        }

        #[test]
        fn the_expression_depth_error_is_put_into_a_sentence_with_its_position() {
            use stokesforge_analysis::expr::{Expr, ExprErrorKind};
            let formula = "(".repeat(101) + "1" + &")".repeat(101);
            let error = Expr::parse(&formula).unwrap_err();
            assert_eq!(error.kind, ExprErrorKind::TooDeep);
            assert_eq!(error.position, 101);
            // Compared in English: the language does not depend on the environment.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            assert_eq!(
                expr_message(&error),
                "Expression nested too deeply (position 101)"
            );
            // Wrapped in the analysis error, the sentence keeps the detail.
            assert_eq!(
                error_message(&AnalysisError::BadExpression(error)),
                "The model expression is invalid: Expression nested too deeply (position 101)"
            );
            // The French catalog carries the same key and the same field.
            let fr = include_str!("../i18n/fr/stokesforge_app.ftl");
            assert!(fr.contains(
                "error-analysis-expr-too-deep = Expression trop imbriquée (position { $position })"
            ));
        }
    }
}

/// Display errors of a graph (`stokesforge-render`, #255).
pub mod render {
    use stokesforge_render::RenderError;

    use crate::tr;

    /// The sentence of a [`RenderError`].
    pub fn error_message(error: &RenderError) -> String {
        match error {
            RenderError::UnknownNode(_) => tr!("error-render-unknown-graph"),
            RenderError::NotAGraph(_) => tr!("error-render-not-a-graph"),
            RenderError::Drawing(detail) => tr!("error-export-drawing", detail = detail.as_str()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use stokesforge_core::NodeId;

        fn every_variant() -> Vec<RenderError> {
            let samples = vec![
                RenderError::UnknownNode(NodeId::from_raw(3)),
                RenderError::NotAGraph(NodeId::from_raw(3)),
                RenderError::Drawing("backend refused".into()),
            ];
            let mut seen = [false; 3];
            for sample in &samples {
                let index = match sample {
                    RenderError::UnknownNode(_) => 0,
                    RenderError::NotAGraph(_) => 1,
                    RenderError::Drawing(_) => 2,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in every_variant() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }
    }
}

/// Errors exporting a graph to SVG, PDF or PNG (`stokesforge-render-svg`).
pub mod export {
    use stokesforge_render_svg::export::ExportError;
    use stokesforge_render_svg::pdf::PdfError;
    use stokesforge_render_svg::png::PngError;
    use stokesforge_render_svg::{EmfError, SvgError};

    use crate::tr;

    fn write_failed(path: &str, source: &std::io::Error) -> String {
        tr!(
            "error-export-write",
            path = path,
            detail = source.to_string()
        )
    }

    /// The sentence of a [`SvgError`].
    pub fn svg_error_message(error: &SvgError) -> String {
        match error {
            SvgError::Drawing(detail) => tr!("error-export-drawing", detail = detail.as_str()),
            SvgError::Write { path, source } => write_failed(path, source),
            SvgError::Typst(detail) => tr!("error-export-fonts", detail = detail.as_str()),
        }
    }

    /// The sentence of a [`PdfError`].
    pub fn pdf_error_message(error: &PdfError) -> String {
        match error {
            PdfError::Svg(error) => svg_error_message(error),
            PdfError::Parse(detail) => tr!("error-export-reread", detail = detail.as_str()),
            PdfError::Conversion(detail) => tr!("error-export-pdf", detail = detail.as_str()),
            PdfError::Write { path, source } => write_failed(path, source),
        }
    }

    /// The sentence of a [`PngError`].
    pub fn png_error_message(error: &PngError) -> String {
        match error {
            PngError::Svg(error) => svg_error_message(error),
            PngError::Parse(detail) => tr!("error-export-reread", detail = detail.as_str()),
            PngError::InvalidScale(scale) => {
                tr!("error-export-png-scale", scale = f64::from(*scale))
            }
            PngError::InvalidSize { width, height } => tr!(
                "error-export-png-size",
                width = i64::from(*width),
                height = i64::from(*height)
            ),
            PngError::Encode(detail) => tr!("error-export-png-encode", detail = detail.as_str()),
            PngError::Write { path, source } => write_failed(path, source),
        }
    }

    /// The sentence of an [`EmfError`].
    pub fn emf_error_message(error: &EmfError) -> String {
        match error {
            EmfError::Parse(detail) => tr!("error-export-reread", detail = detail.as_str()),
            EmfError::InvalidSize => tr!("error-export-emf-size"),
            EmfError::TooLarge { limit } => {
                tr!("error-export-emf-too-large", limit = (*limit as i64))
            }
        }
    }

    /// The sentence of an [`ExportError`].
    pub fn error_message(error: &ExportError) -> String {
        match error {
            ExportError::Svg(error) => svg_error_message(error),
            ExportError::Pdf(error) => pdf_error_message(error),
            ExportError::Png(error) => png_error_message(error),
            ExportError::Emf(error) => emf_error_message(error),
            ExportError::Write { path, source } => write_failed(path, source),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn io() -> std::io::Error {
            std::io::Error::other("disk full")
        }

        fn svg_variants() -> Vec<SvgError> {
            let samples = vec![
                SvgError::Drawing("backend refused".into()),
                SvgError::Write {
                    path: "/out/fig.svg".into(),
                    source: io(),
                },
                SvgError::Typst("font not found".into()),
            ];
            let mut seen = [false; 3];
            for sample in &samples {
                let index = match sample {
                    SvgError::Drawing(_) => 0,
                    SvgError::Write { .. } => 1,
                    SvgError::Typst(_) => 2,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        fn pdf_variants() -> Vec<PdfError> {
            let samples = vec![
                PdfError::Svg(SvgError::Drawing("backend refused".into())),
                PdfError::Parse("bad svg".into()),
                PdfError::Conversion("bad document".into()),
                PdfError::Write {
                    path: "/out/fig.pdf".into(),
                    source: io(),
                },
            ];
            let mut seen = [false; 4];
            for sample in &samples {
                let index = match sample {
                    PdfError::Svg(_) => 0,
                    PdfError::Parse(_) => 1,
                    PdfError::Conversion(_) => 2,
                    PdfError::Write { .. } => 3,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        fn png_variants() -> Vec<PngError> {
            let samples = vec![
                PngError::Svg(SvgError::Drawing("backend refused".into())),
                PngError::Parse("bad svg".into()),
                PngError::InvalidScale(0.0),
                PngError::InvalidSize {
                    width: 0,
                    height: 40,
                },
                PngError::Encode("bad raster".into()),
                PngError::Write {
                    path: "/out/fig.png".into(),
                    source: io(),
                },
            ];
            let mut seen = [false; 6];
            for sample in &samples {
                let index = match sample {
                    PngError::Svg(_) => 0,
                    PngError::Parse(_) => 1,
                    PngError::InvalidScale(_) => 2,
                    PngError::InvalidSize { .. } => 3,
                    PngError::Encode(_) => 4,
                    PngError::Write { .. } => 5,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        fn emf_variants() -> Vec<EmfError> {
            let samples = vec![
                EmfError::Parse("bad svg".into()),
                EmfError::InvalidSize,
                EmfError::TooLarge { limit: 33_554_432 },
            ];
            let mut seen = [false; 3];
            for sample in &samples {
                let index = match sample {
                    EmfError::Parse(_) => 0,
                    EmfError::InvalidSize => 1,
                    EmfError::TooLarge { .. } => 2,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        fn export_variants() -> Vec<ExportError> {
            let samples = vec![
                ExportError::Svg(SvgError::Drawing("backend refused".into())),
                ExportError::Pdf(PdfError::Parse("bad svg".into())),
                ExportError::Png(PngError::Encode("bad raster".into())),
                ExportError::Emf(EmfError::InvalidSize),
                ExportError::Write {
                    path: "/out/fig.svg".into(),
                    source: io(),
                },
            ];
            let mut seen = [false; 5];
            for sample in &samples {
                let index = match sample {
                    ExportError::Svg(_) => 0,
                    ExportError::Pdf(_) => 1,
                    ExportError::Png(_) => 2,
                    ExportError::Emf(_) => 3,
                    ExportError::Write { .. } => 4,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in svg_variants() {
                crate::errors::tests_support::check(&error, &svg_error_message(&error));
            }
            for error in pdf_variants() {
                crate::errors::tests_support::check(&error, &pdf_error_message(&error));
            }
            for error in png_variants() {
                crate::errors::tests_support::check(&error, &png_error_message(&error));
            }
            for error in emf_variants() {
                crate::errors::tests_support::check(&error, &emf_error_message(&error));
            }
            for error in export_variants() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }

        #[test]
        fn the_fields_enter_the_sentence() {
            // These sentences are compared in English: the language does not depend on the
            // environment (`STOKESFORGE_LANG`, preferences) of whoever runs the test.
            let _language = crate::i18n::test_language(crate::i18n::Language::English);
            assert_eq!(
                error_message(&ExportError::Write {
                    path: "/out/fig.svg".into(),
                    source: io(),
                }),
                "Could not write /out/fig.svg: disk full"
            );
            assert_eq!(
                emf_error_message(&EmfError::TooLarge { limit: 33_554_432 }),
                "The vector picture of the graph is too large (more than 33554432 bytes)"
            );
            assert_eq!(
                png_error_message(&PngError::InvalidSize {
                    width: 0,
                    height: 40
                }),
                "The PNG size is invalid (0×40 px). Increase the resolution"
            );
        }
    }
}

/// Errors of the script engine (`stokesforge-script`, `stokesforge-python`),
/// only with the `python` feature that pulls them into the application.
#[cfg(feature = "python")]
pub mod script {
    use stokesforge_python::interpreter::PythonError;
    use stokesforge_script::ScriptError;

    use crate::tr;

    /// The sentence of a [`PythonError`].
    pub fn python_error_message(error: &PythonError) -> String {
        match error {
            PythonError::HomeNotFound(path) => {
                tr!("error-python-home", path = path.display().to_string())
            }
            PythonError::InitFailed(detail) => tr!("error-python-init", detail = detail.as_str()),
            PythonError::Python(trace) => tr!("error-python-trace", trace = trace.as_str()),
        }
    }

    /// The sentence of a [`stokesforge_script::host::ScriptError`], the error of the
    /// out-of-process engine (#639). The match is exhaustive: a new variant does
    /// not compile until it has its sentence.
    pub fn process_error_message(error: &stokesforge_script::host::ScriptError) -> String {
        use stokesforge_extensions::launch::LaunchError;
        use stokesforge_script::host::ScriptError as Process;
        match error {
            Process::Thread(source) => {
                tr!("error-script-thread", detail = source.to_string())
            }
            Process::Install(source) => tr!(
                "error-script-runner-files",
                cause = crate::errors::io::error_message(source)
            ),
            Process::Launch(LaunchError::Log { source, .. }) => tr!(
                "error-script-log",
                cause = crate::errors::io::error_message(source)
            ),
            Process::Launch(LaunchError::Spawn { source, .. }) => tr!(
                "error-script-launch",
                cause = crate::errors::io::error_message(source)
            ),
            Process::Startup(detail) => tr!("error-script-startup", detail = detail.as_str()),
            Process::ProcessEnded(_) => tr!("error-script-process-ended"),
            Process::ReadFile { path, source } => tr!(
                "error-script-read-file",
                path = path.display().to_string(),
                cause = crate::errors::io::error_message(source)
            ),
            Process::Busy => tr!("error-script-busy"),
            Process::Stopped => tr!("error-script-stopped"),
        }
    }

    /// The sentence of a [`ScriptError`].
    pub fn error_message(error: &ScriptError) -> String {
        match error {
            ScriptError::Thread(source) => {
                tr!("error-script-thread", detail = source.to_string())
            }
            ScriptError::Interpreter(error) => python_error_message(error),
            ScriptError::Install(detail) => tr!("error-script-install", detail = detail.as_str()),
            ScriptError::ReadFile { path, source } => tr!(
                "error-script-read-file",
                path = path.display().to_string(),
                cause = crate::errors::io::error_message(source)
            ),
            ScriptError::Busy => tr!("error-script-busy"),
            ScriptError::Stopped => tr!("error-script-stopped"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn python_variants() -> Vec<PythonError> {
            let samples = vec![
                PythonError::HomeNotFound("/opt/python".into()),
                PythonError::InitFailed("bad config".into()),
                PythonError::Python("Traceback (most recent call last)".into()),
            ];
            let mut seen = [false; 3];
            for sample in &samples {
                let index = match sample {
                    PythonError::HomeNotFound(_) => 0,
                    PythonError::InitFailed(_) => 1,
                    PythonError::Python(_) => 2,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        fn script_variants() -> Vec<ScriptError> {
            let samples = vec![
                ScriptError::Thread(std::io::Error::other("out of threads")),
                ScriptError::Interpreter(PythonError::InitFailed("bad config".into())),
                ScriptError::Install("pyst missing".into()),
                ScriptError::ReadFile {
                    path: "/scripts/run.py".into(),
                    source: std::io::Error::from(std::io::ErrorKind::NotFound),
                },
                ScriptError::Busy,
                ScriptError::Stopped,
            ];
            let mut seen = [false; 6];
            for sample in &samples {
                let index = match sample {
                    ScriptError::Thread(_) => 0,
                    ScriptError::Interpreter(_) => 1,
                    ScriptError::Install(_) => 2,
                    ScriptError::ReadFile { .. } => 3,
                    ScriptError::Busy => 4,
                    ScriptError::Stopped => 5,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        fn process_variants() -> Vec<stokesforge_script::host::ScriptError> {
            use stokesforge_extensions::launch::LaunchError;
            use stokesforge_script::host::ScriptError as Process;
            let samples = vec![
                Process::Thread(std::io::Error::other("out of threads")),
                Process::Install(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
                Process::Launch(LaunchError::Log {
                    path: "/logs/script.log".into(),
                    source: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
                }),
                Process::Launch(LaunchError::Spawn {
                    program: "/opt/python3".into(),
                    source: std::io::Error::from(std::io::ErrorKind::NotFound),
                }),
                Process::Startup("it ended before it greeted the application".into()),
                Process::ProcessEnded("it ended (signal: 9)".into()),
                Process::ReadFile {
                    path: "/scripts/run.py".into(),
                    source: std::io::Error::from(std::io::ErrorKind::NotFound),
                },
                Process::Busy,
                Process::Stopped,
            ];
            let mut seen = [false; 9];
            for sample in &samples {
                let index = match sample {
                    Process::Thread(_) => 0,
                    Process::Install(_) => 1,
                    Process::Launch(LaunchError::Log { .. }) => 2,
                    Process::Launch(LaunchError::Spawn { .. }) => 3,
                    Process::Startup(_) => 4,
                    Process::ProcessEnded(_) => 5,
                    Process::ReadFile { .. } => 6,
                    Process::Busy => 7,
                    Process::Stopped => 8,
                };
                seen[index] = true;
            }
            assert!(seen.iter().all(|&s| s), "a variant has no example");
            samples
        }

        #[test]
        fn every_process_variant_has_its_sentence_and_no_jargon() {
            for error in process_variants() {
                crate::errors::tests_support::check(&error, &process_error_message(&error));
            }
        }

        #[test]
        fn every_variant_has_its_sentence_and_no_jargon() {
            for error in python_variants() {
                crate::errors::tests_support::check(&error, &python_error_message(&error));
            }
            for error in script_variants() {
                crate::errors::tests_support::check(&error, &error_message(&error));
            }
        }
    }
}

/// File-system errors (`std::io::Error`).
///
/// No family below translates them: the application puts them into sentences
/// here, by their `ErrorKind`. Intended exception to the rule "`match` without
/// `_`": `ErrorKind` is `#[non_exhaustive]`, the `error-io-other` fallback covers
/// any kind not listed (and takes the system's raw text from it).
pub mod io {
    use std::io::ErrorKind;

    use crate::tr;

    /// The cause of a [`std::io::Error`], as a short noun or verb phrase, meant to
    /// complete a context sentence (`{ $cause }`).
    pub fn error_message(error: &std::io::Error) -> String {
        match error.kind() {
            ErrorKind::NotFound => tr!("error-io-not-found"),
            ErrorKind::PermissionDenied => tr!("error-io-permission-denied"),
            ErrorKind::AlreadyExists => tr!("error-io-already-exists"),
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => tr!("error-io-storage-full"),
            ErrorKind::ReadOnlyFilesystem => tr!("error-io-read-only"),
            ErrorKind::InvalidData => tr!("error-io-invalid-data"),
            ErrorKind::InvalidInput => tr!("error-io-invalid-input"),
            ErrorKind::Interrupted => tr!("error-io-interrupted"),
            ErrorKind::UnexpectedEof => tr!("error-io-unexpected-eof"),
            ErrorKind::IsADirectory => tr!("error-io-is-directory"),
            ErrorKind::NotADirectory => tr!("error-io-not-directory"),
            ErrorKind::TimedOut => tr!("error-io-timed-out"),
            // `ErrorKind` is `#[non_exhaustive]`: an exhaustive `match` is impossible, the
            // fallback takes the system's raw text.
            _ => tr!("error-io-other", detail = error.to_string()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::errors::tests_support::check;

        #[test]
        fn every_listed_kind_has_its_sentence_and_the_fallback_takes_the_system_text() {
            let kinds = [
                ErrorKind::NotFound,
                ErrorKind::PermissionDenied,
                ErrorKind::AlreadyExists,
                ErrorKind::StorageFull,
                ErrorKind::QuotaExceeded,
                ErrorKind::ReadOnlyFilesystem,
                ErrorKind::InvalidData,
                ErrorKind::InvalidInput,
                ErrorKind::Interrupted,
                ErrorKind::UnexpectedEof,
                ErrorKind::IsADirectory,
                ErrorKind::NotADirectory,
                ErrorKind::TimedOut,
            ];
            let mut sentences = std::collections::HashSet::new();
            for kind in kinds {
                let io_error = std::io::Error::from(kind);
                let sentence = error_message(&io_error);
                check(&io_error, &sentence);
                assert!(!sentence.contains("error-io"), "unresolved key: {sentence}");
                sentences.insert(sentence);
            }
            // Only two kinds share a sentence (disk full / quota).
            assert_eq!(sentences.len(), kinds.len() - 1);
            let other_error = std::io::Error::other("Device on fire");
            let sentence = error_message(&other_error);
            check(&other_error, &sentence);
            assert!(sentence.contains("Device on fire"), "{sentence}");
        }
    }
}

/// Errors of the Script Settings text (`stokesforge_core::script_settings`,
/// #548). The parser's reason is a `detail`, taken as is in English.
pub mod settings {
    use stokesforge_core::script_settings::{EditError, ParseError};

    use crate::tr;

    /// "Line 12: ..." for a text that is not exact TOML.
    pub fn parse_error_message(error: &ParseError) -> String {
        tr!(
            "error-settings-syntax",
            line = error.line,
            // The parser may answer on several lines: one line for the status bar.
            detail = error
                .message
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        )
    }

    /// The sentence of an [`EditError`].
    pub fn error_message(error: &EditError) -> String {
        match error {
            EditError::Parse(parse) => parse_error_message(parse),
            EditError::TooLarge(_) => tr!("error-settings-too-large"),
            EditError::NotFound(key) => tr!("error-settings-not-found", key = key.as_str()),
            EditError::TypeMismatch {
                key,
                expected,
                found,
            } => tr!(
                "error-settings-type-mismatch",
                key = key.as_str(),
                expected = expected.to_string(),
                found = found.to_string()
            ),
            EditError::NotAnArray(key) => tr!("error-settings-not-a-list", key = key.as_str()),
            EditError::NoSuchElement(key) => tr!("error-settings-no-element", key = key.as_str()),
            EditError::EmptyArray(key) => tr!("error-settings-empty-list", key = key.as_str()),
            EditError::BadDate(key) => tr!("error-settings-bad-date", key = key.as_str()),
            EditError::Unsupported(key) => tr!("error-settings-unsupported", key = key.as_str()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::errors::tests_support::check;

        #[test]
        fn every_variant_has_its_sentence() {
            let parse = ParseError {
                line: 3,
                column: 5,
                message: "invalid string".to_string(),
            };
            let errors = [
                EditError::Parse(parse),
                EditError::TooLarge(5_000_000),
                EditError::NotFound("fit.model".into()),
                EditError::TypeMismatch {
                    key: "fit.model".into(),
                    expected: "string",
                    found: "integer",
                },
                EditError::NotAnArray("fit.model".into()),
                EditError::NoSuchElement("fit.centres".into()),
                EditError::EmptyArray("fit.exclude".into()),
                EditError::BadDate("measured".into()),
                EditError::Unsupported("fit.mixed".into()),
            ];
            for error in &errors {
                // A new variant must be listed here: no `_` arm.
                match error {
                    EditError::Parse(_)
                    | EditError::TooLarge(_)
                    | EditError::NotFound(_)
                    | EditError::TypeMismatch { .. }
                    | EditError::NotAnArray(_)
                    | EditError::NoSuchElement(_)
                    | EditError::EmptyArray(_)
                    | EditError::BadDate(_)
                    | EditError::Unsupported(_) => {}
                }
                let sentence = error_message(error);
                check(error, &sentence);
                assert!(!sentence.contains("error-settings"), "{sentence}");
            }
            let line = error_message(&errors[0]);
            assert!(
                line.contains('3') && line.contains("invalid string"),
                "{line}"
            );
        }
    }
}

/// Why the library of themes refused a change (#541).
pub mod theme {
    use crate::tr;
    use crate::user_themes::UserThemeError;

    /// The sentence of a refused theme change.
    pub fn error_message(error: &UserThemeError) -> String {
        match error {
            UserThemeError::ReadOnly => tr!("error-theme-read-only"),
            UserThemeError::EmptyName => tr!("error-theme-empty-name"),
            UserThemeError::DuplicateName => tr!("error-theme-duplicate-name"),
            UserThemeError::Full => tr!("error-theme-full"),
            UserThemeError::Unknown => tr!("error-theme-unknown"),
            UserThemeError::Io(err) => tr!(
                "error-theme-not-saved",
                cause = crate::errors::io::error_message(err)
            ),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::errors::tests_support::check;

        #[test]
        fn every_variant_has_its_sentence() {
            let errors = [
                UserThemeError::ReadOnly,
                UserThemeError::EmptyName,
                UserThemeError::DuplicateName,
                UserThemeError::Full,
                UserThemeError::Unknown,
                UserThemeError::Io(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
            ];
            for error in errors {
                let sentence = error_message(&error);
                check(&error, &sentence);
                assert!(!sentence.contains("error-theme"), "unresolved: {sentence}");
            }
        }
    }
}

/// Why a job of the LibreOffice module failed (#577).
pub mod office {
    use crate::state::office_module::{OfficeCause, OfficeFailure, OfficeJob};
    use crate::tr;

    /// The sentence of a failed job.
    pub fn error_message(error: &OfficeFailure) -> String {
        let cause = match &error.cause {
            OfficeCause::TimedOut => tr!("error-office-timed-out"),
            OfficeCause::Output(text) => text.clone(),
            OfficeCause::Io { kind, .. } => {
                crate::errors::io::error_message(&std::io::Error::from(*kind))
            }
        };
        match error.job {
            OfficeJob::Install => tr!("error-office-install", cause = cause),
            OfficeJob::Remove => tr!("error-office-remove", cause = cause),
            OfficeJob::Look => tr!("error-office-look", cause = cause),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::errors::tests_support::check;

        #[test]
        fn every_job_and_cause_has_its_sentence() {
            let causes = [
                OfficeCause::TimedOut,
                OfficeCause::Output("Error while adding".to_owned()),
                OfficeCause::Io {
                    kind: std::io::ErrorKind::PermissionDenied,
                    detail: "denied".to_owned(),
                },
            ];
            for job in [OfficeJob::Look, OfficeJob::Install, OfficeJob::Remove] {
                for cause in &causes {
                    let error = OfficeFailure {
                        job,
                        cause: cause.clone(),
                    };
                    let sentence = error_message(&error);
                    check(&error, &sentence);
                    assert!(!sentence.contains("error-office"), "unresolved: {sentence}");
                }
            }
        }
    }
}

/// The check common to the tests of each family.
#[cfg(any(test, feature = "test-support"))]
pub mod tests_support {
    use std::fmt::Display;

    /// Internal jargon words that an error sentence does not use
    /// (`docs/ui-texts.md`, R9). The `detail`s of the examples contain none:
    /// a forbidden word can only come from the catalog.
    const JARGON: &[&str] = &[
        "node", "session", "tree", "macro", "command", "handle", "snapshot", "please", "sorry",
    ];

    /// `message` is the catalog sentence of `error`: not empty, without jargon,
    /// without a final period or exclamation mark (a `!` inside is the sheet
    /// separator of a formula reference, `Sheet1!B`), in Sentence case. It may
    /// coincide with the English `Display` ("X is not a StokesForge file"): what
    /// guarantees that the variant is mapped is the exhaustive `match`.
    ///
    pub fn check(error: &dyn Display, message: &str) {
        let raw = error.to_string();
        assert!(!message.trim().is_empty(), "empty message for {raw:?}");
        let lower = message.to_lowercase();
        for word in JARGON {
            assert!(
                !lower.contains(word),
                "internal jargon \"{word}\" in {message:?}"
            );
        }
        assert!(
            !message.ends_with('.') && !message.ends_with('!'),
            "final punctuation in {message:?}"
        );
        let first = message.chars().next();
        assert!(
            first.is_some_and(|c| !c.is_lowercase()),
            "no initial capital in {message:?}"
        );
    }
}
