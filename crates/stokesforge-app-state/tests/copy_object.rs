//! #579, lot L4: on Windows Copy Graph with Data offers the OLE object and its
//! vector picture only. The switch of the state defaults to `cfg!(windows)`;
//! these tests turn it on (and off) so that Linux sees the Windows list.

use stokesforge_app_state::preferences::{CopyFormat, CopyFormatEntry};
use stokesforge_app_state::state::{Action, AppState, StatusLevel};
use stokesforge_core::{Column, NodeId, Project};
use stokesforge_persistence::graph_payload::{decode, extract};
use stokesforge_persistence::ole_object;
use stokesforge_plot::{PanelSpec, PlotSpec, SeriesSpec};
use stokesforge_render_svg::ExportFormat;
use stokesforge_session::Session;

fn started() -> (Session, AppState, NodeId, PlotSpec) {
    let mut project = Project::new("Demo").unwrap();
    let root = project.root();
    let book = project.add_workbook(root, Some("Book1")).unwrap();
    let sheet = project
        .tree()
        .child_by_name(book, "Sheet1")
        .unwrap()
        .unwrap();
    let x = project
        .add_column(
            sheet,
            None,
            Some("Time"),
            Column::from_f64(&[0.0, 1.0, 2.0]),
        )
        .unwrap();
    let y = project
        .add_column(
            sheet,
            None,
            Some("Signal"),
            Column::from_f64(&[1.0, 4.0, 9.0]),
        )
        .unwrap();
    let mut panel = PanelSpec::at(0, 0);
    panel.series.push(SeriesSpec::new_xy(x, y));
    let spec = PlotSpec::empty("Spectrum").with_panels(panel);
    let graph = project
        .add_graph(root, Some("Graph1"), spec.clone())
        .unwrap();
    let session = Session::spawn(project, None).unwrap();
    let state = AppState::new_with_preferences(
        session.handle(),
        String::new(),
        stokesforge_app_state::preferences::Preferences::load_from(None),
    )
    .unwrap();
    (session, state, graph, spec)
}

fn set_list(list: &[(CopyFormat, bool)]) -> Action {
    Action::SetCopyFormats(
        list.iter()
            .map(|&(format, on)| CopyFormatEntry { format, on })
            .collect(),
    )
}

fn copy_figure(state: &mut AppState, graph: NodeId, spec: &PlotSpec) {
    state.dispatch(Action::CopyGraphFigure {
        graph,
        spec: Box::new(spec.clone()),
    });
}

fn formats(state: &mut AppState) -> Vec<ExportFormat> {
    state
        .take_figure_clipboard()
        .expect("something is ready")
        .into_iter()
        .map(|figure| figure.format)
        .collect()
}

#[test]
fn the_copy_with_data_is_the_object_and_its_picture_only() {
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(true);
    let revision = state.snapshot().revision;
    state.dispatch(Action::CopyGraphWithData {
        graph,
        spec: Box::new(spec),
    });
    let figures = state.take_figure_clipboard().expect("ready");
    // Witness: leave the SVG in the list and this fails.
    assert_eq!(figures.len(), 1, "no SVG, PNG or PDF: {figures:?}");
    assert_eq!(figures[0].format, ExportFormat::Emf);
    let emf = &figures[0].bytes;
    assert_eq!(&emf[40..44], b" EMF", "an enhanced metafile");
    assert!(
        state.take_figure_drawing().is_none(),
        "no LibreOffice drawing"
    );
    let object = state.take_figure_object().expect("the object");
    assert!(state.take_figure_object().is_none(), "picked up once");
    assert_eq!(
        object.preview_stream,
        stokesforge_persistence::ole_object::PREVIEW_STREAM
    );
    // The object decodes to the copied graph.
    let payload = ole_object::read(&object.bytes)
        .expect("readable")
        .expect("a StokesForge object");
    let (project, report) = decode(&payload).expect("decodes");
    assert!(report.is_clean(), "{report:?}");
    let copied = project.resolve_path("[Graph1]").expect("the graph");
    assert!(stokesforge_core::compose::current_plot_spec(project.tree(), copied).is_some());
    assert!(project.resolve_path("[Book1]Sheet1!Signal").is_ok());
    assert_eq!(state.snapshot().revision, revision, "a command was emitted");
    assert_eq!(
        state.status().expect("a message").text,
        stokesforge_app_state::tr!("status-graph-copied-object")
    );
}

#[test]
fn a_plain_copy_is_the_same_with_the_switch_on_or_off() {
    let (_session, mut state, graph, spec) = started();
    // With data unticked: Ctrl+C is the plain copy (#661).
    state.dispatch(set_list(&[
        (CopyFormat::Data, false),
        (CopyFormat::Svg, true),
        (CopyFormat::Png, true),
        (CopyFormat::Pdf, true),
    ]));
    let mut lists = Vec::new();
    for on in [false, true] {
        state.set_copy_object_only(on);
        state.dispatch(Action::CopyGraphFigure {
            graph,
            spec: Box::new(spec.clone()),
        });
        assert!(
            state.take_figure_object().is_none(),
            "plain copy: no object"
        );
        assert!(state.take_figure_drawing().is_none());
        let figures = state.take_figure_clipboard().expect("ready");
        assert_eq!(extract(&figures[0].bytes).unwrap(), None, "no data inside");
        lists.push(figures);
    }
    assert_eq!(lists[0], lists[1]);
    assert_eq!(
        lists[0].iter().map(|f| f.format).collect::<Vec<_>>().len(),
        3,
        "SVG, PNG, PDF"
    );
}

#[test]
fn with_the_switch_off_the_list_is_today_s() {
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(false);
    state.dispatch(Action::CopyGraphWithData {
        graph,
        spec: Box::new(spec),
    });
    assert!(state.take_figure_object().is_none());
    assert!(
        state.take_figure_drawing().is_some(),
        "the LibreOffice drawing"
    );
    let list = formats(&mut state);
    assert!(matches!(list[0], ExportFormat::Svg { .. }));
    assert!(matches!(list[1], ExportFormat::Png { .. }));
    assert_eq!(list[2], ExportFormat::Pdf);
    assert_eq!(list.len(), 3);
}

/// A payload over the cap: the copy fails with the usual sentence and nothing
/// is offered, never an object without its data.
#[test]
fn data_over_the_cap_offer_nothing() {
    use stokesforge_persistence::graph_payload::GraphPayloadError;
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(true);
    state.set_graph_data_limit(64);
    state.dispatch(Action::CopyGraphWithData {
        graph,
        spec: Box::new(spec),
    });
    assert!(state.take_figure_clipboard().is_none(), "no picture alone");
    assert!(state.take_figure_object().is_none(), "no object alone");
    assert!(state.take_figure_drawing().is_none());
    let status = state.status().expect("a message");
    assert_eq!(
        status.level,
        stokesforge_app_state::state::StatusLevel::Error,
        "{status:?}"
    );
    assert_eq!(
        status.text,
        stokesforge_app_state::errors::graph_payload::error_message(&GraphPayloadError::TooLarge {
            limit: 64
        })
    );
}

/// Either half failing leaves nothing offered, and the earlier copy does not
/// survive it (witness: keep the object when the picture failed -> red).
#[test]
fn a_half_that_fails_offers_nothing() {
    use stokesforge_persistence::graph_payload::GraphPayloadError;
    use stokesforge_render_svg::{EmfError, ExportError};
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(true);
    let copy = |state: &mut AppState| {
        state.dispatch(Action::CopyGraphWithData {
            graph,
            spec: Box::new(spec.clone()),
        });
    };
    let too_large = || ExportError::Emf(EmfError::TooLarge { limit: 33_554_432 });
    copy(&mut state);
    state.keep_object_copy(Ok(vec![1, 2, 3]), Err(too_large()));
    assert!(
        state.take_figure_clipboard().is_none(),
        "the old copy is gone"
    );
    assert!(state.take_figure_object().is_none(), "no object alone");
    assert_eq!(
        state.status().expect("a message").text,
        stokesforge_app_state::errors::export::error_message(&too_large())
    );
    copy(&mut state);
    state.keep_object_copy(Err(GraphPayloadError::Malformed("test")), Ok(vec![9; 100]));
    assert!(state.take_figure_clipboard().is_none(), "no picture alone");
    assert!(state.take_figure_object().is_none());
}

/// #661: Ctrl+C with With data ticked keeps SVG, PNG and PDF plain and adds the
/// drawing, whose rank is the rank of With data among the ticked images
/// (witness: embed the data in the SVG, or always report the drawing last).
#[test]
fn the_list_copy_adds_the_drawing_at_the_rank_of_with_data() {
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(false);
    for (list, rank) in [
        (
            [
                (CopyFormat::Data, true),
                (CopyFormat::Svg, true),
                (CopyFormat::Png, true),
                (CopyFormat::Pdf, true),
            ],
            0,
        ),
        (
            [
                (CopyFormat::Svg, true),
                (CopyFormat::Png, true),
                (CopyFormat::Data, true),
                (CopyFormat::Pdf, true),
            ],
            2,
        ),
        (
            [
                (CopyFormat::Svg, false),
                (CopyFormat::Png, true),
                (CopyFormat::Pdf, true),
                (CopyFormat::Data, true),
            ],
            2,
        ),
    ] {
        state.dispatch(set_list(&list));
        copy_figure(&mut state, graph, &spec);
        assert!(state.take_figure_object().is_none());
        assert_eq!(state.figure_drawing_rank(), rank, "{list:?}");
        assert!(state.take_figure_drawing().is_some(), "{list:?}");
        let figures = state.take_figure_clipboard().expect("ready");
        for figure in &figures {
            if matches!(
                figure.format,
                ExportFormat::Svg { .. } | ExportFormat::Png { .. }
            ) {
                assert_eq!(extract(&figure.bytes).unwrap(), None, "plain: {list:?}");
            }
        }
        let status = state.status().expect("a message");
        assert_eq!(status.level, StatusLevel::Info);
        assert!(!status.text.contains("its data as"), "{}", status.text);
    }
    // Copy Graph with Data keeps the drawing after every image.
    state.dispatch(set_list(&[
        (CopyFormat::Data, true),
        (CopyFormat::Svg, true),
        (CopyFormat::Png, true),
        (CopyFormat::Pdf, true),
    ]));
    state.dispatch(Action::CopyGraphWithData {
        graph,
        spec: Box::new(spec.clone()),
    });
    assert_eq!(state.figure_drawing_rank(), 3);
}

/// #661: With data unticked, no drawing, whatever the rest of the list says
/// (witness: ignore the list and always build the drawing).
#[test]
fn the_list_copy_without_with_data_has_no_drawing() {
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(false);
    state.dispatch(set_list(&[
        (CopyFormat::Svg, true),
        (CopyFormat::Data, false),
        (CopyFormat::Png, true),
        (CopyFormat::Pdf, true),
    ]));
    copy_figure(&mut state, graph, &spec);
    assert!(state.take_figure_drawing().is_none());
    assert_eq!(state.take_figure_clipboard().expect("ready").len(), 3);
}

/// #661: data over the cap leave the plain ticked images and an orange message,
/// on Linux and on the Windows object path (witness: return without offering).
#[test]
fn data_over_the_cap_copy_the_plain_images_from_the_list() {
    for object_only in [false, true] {
        let (_session, mut state, graph, spec) = started();
        state.set_copy_object_only(object_only);
        state.set_graph_data_limit(64);
        copy_figure(&mut state, graph, &spec);
        assert!(state.take_figure_object().is_none(), "{object_only}");
        assert!(state.take_figure_drawing().is_none(), "{object_only}");
        let figures = state.take_figure_clipboard().expect("images offered");
        assert_eq!(figures.len(), 3, "{object_only}: SVG, PNG, PDF");
        assert_eq!(extract(&figures[0].bytes).unwrap(), None);
        let status = state.status().expect("a message");
        assert_eq!(status.level, StatusLevel::Warning, "{status:?}");
        let cause = stokesforge_app_state::errors::graph_payload::error_message(
            &stokesforge_persistence::graph_payload::GraphPayloadError::TooLarge { limit: 64 },
        );
        assert_eq!(
            status.text,
            stokesforge_app_state::tr!(
                "status-graph-copied-without-data",
                formats = "SVG, PNG, PDF",
                cause = cause
            )
        );
    }
}

/// #661: on Windows, Ctrl+C with With data ticked is the object and its EMF
/// alone, never the images or the drawing (witness: drop the object-only
/// branch for the list path).
#[test]
fn the_list_copy_on_windows_is_the_object_alone() {
    let (_session, mut state, graph, spec) = started();
    state.set_copy_object_only(true);
    copy_figure(&mut state, graph, &spec);
    let figures = state.take_figure_clipboard().expect("ready");
    assert_eq!(figures.len(), 1);
    assert_eq!(figures[0].format, ExportFormat::Emf);
    assert!(state.take_figure_object().is_some());
    assert!(state.take_figure_drawing().is_none());
    assert_eq!(
        state.status().expect("a message").text,
        stokesforge_app_state::tr!("status-graph-copied-object")
    );
}
