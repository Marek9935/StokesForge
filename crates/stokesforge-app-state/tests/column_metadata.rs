//! The metadata of a column (#565): a full-column copy carries it, a paste
//! replaces the target's in the same single Undo entry, and the free note is
//! one undoable entry.

use stokesforge_app_state::i18n::{self, Language};
use stokesforge_app_state::state::{Action, AppState};
use stokesforge_core::{Column, ColumnMeta, ColumnRole, ImportSource, MetaLine, NodeId, Project};
use stokesforge_session::Session;

struct Setup {
    _language: i18n::LanguageGuard,
    _session: Session,
    state: AppState,
    sheet: NodeId,
    cols: Vec<NodeId>,
}

fn line(key: &str, value: &str) -> MetaLine {
    MetaLine {
        key: key.to_string(),
        value: value.to_string(),
    }
}

/// Column A carries every kind of metadata; column B has its own, different
/// ones, and a note.
fn setup(dir: &std::path::Path) -> Setup {
    let language = i18n::test_language(Language::English);
    let mut project = Project::new("P").unwrap();
    let book = project.add_workbook(project.root(), Some("Book")).unwrap();
    let sheet = project.tree().children(book).unwrap()[0];
    let metas = [
        ColumnMeta {
            role: ColumnRole::X,
            display_format: "0.00".to_string(),
            file_metadata: vec![line("XUNITS", "NANOMETERS")],
            original_header: vec![line("Long Name", "Wavelength"), line("Units", "nm")],
            note: "note of A".to_string(),
            import_source: Some(ImportSource {
                path: "a.csv".to_string(),
                recipe_json: String::new(),
                column: 0,
                block: 0,
            }),
            ..ColumnMeta::default()
        },
        ColumnMeta {
            role: ColumnRole::Y,
            file_metadata: vec![line("OLD", "kept in undo")],
            original_header: vec![line("Units", "old")],
            note: "note of B".to_string(),
            ..ColumnMeta::default()
        },
    ];
    let cols: Vec<NodeId> = [("A", [1.0, 2.0, 3.0]), ("B", [10.0, 20.0, 30.0])]
        .iter()
        .zip(metas)
        .map(|((name, values), meta)| {
            let mut column = Column::from_f64(values);
            column.set_meta(meta);
            project.add_column(sheet, None, Some(name), column).unwrap()
        })
        .collect();
    let session = Session::spawn(project, None).unwrap();
    let state = AppState::new_with_preferences(
        session.handle(),
        dir.join("p.stf").display().to_string(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    let mut s = Setup {
        _language: language,
        _session: session,
        state,
        sheet,
        cols,
    };
    while s.state.can_undo() {
        s.state.dispatch(Action::Undo);
    }
    s
}

/// Ctrl+Shift+C of A, Ctrl+V on the first data cell of B: B takes the role,
/// the format, the file metadata and the original header of A, keeps its own
/// note, does not take the import source; one Undo gives B back as it was.
#[test]
fn a_full_column_paste_replaces_the_target_metadata_in_one_undo() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    let b_before = s.state.column_meta(s.cols[1]);
    s.state.select_column(s.sheet, s.cols[0]);
    let text = s.state.copy_full_columns(s.sheet).expect("copied");
    s.state.select_cell(s.sheet, s.cols[1], 0);
    s.state.dispatch(Action::Paste {
        sheet: s.sheet,
        text,
    });

    let a = s.state.column_meta(s.cols[0]);
    let b = s.state.column_meta(s.cols[1]);
    assert_eq!(b.role, ColumnRole::X);
    assert_eq!(b.display_format, "0.00");
    assert_eq!(b.file_metadata, a.file_metadata);
    assert_eq!(b.original_header, a.original_header);
    assert_eq!(b.note, "note of B", "the free note stays the target's");
    assert!(b.import_source.is_none(), "the source file is not copied");
    assert_eq!(s.state.column_meta(s.cols[0]), a, "the source is untouched");

    s.state.dispatch(Action::Undo);
    assert!(!s.state.can_undo(), "metadata and values: one entry");
    assert_eq!(s.state.column_meta(s.cols[1]), b_before);
}

/// The note is written by `SetColumnNote`, one undoable entry; the same text
/// writes nothing.
#[test]
fn editing_the_note_is_one_undoable_entry() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = setup(dir.path());
    s.state.dispatch(Action::SetColumnNote {
        column: s.cols[0],
        note: "note of A".to_string(),
    });
    assert!(!s.state.can_undo(), "an unchanged note writes nothing");

    s.state.dispatch(Action::SetColumnNote {
        column: s.cols[0],
        note: "new text".to_string(),
    });
    let meta = s.state.column_meta(s.cols[0]);
    assert_eq!(meta.note, "new text");
    assert_eq!(
        meta.original_header.len(),
        2,
        "the original header is not touched"
    );
    s.state.dispatch(Action::Undo);
    assert_eq!(s.state.column_meta(s.cols[0]).note, "note of A");
    assert!(!s.state.can_undo());
}
