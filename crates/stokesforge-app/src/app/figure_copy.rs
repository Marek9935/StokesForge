//! Copy the figure of the active graph to an external application (Ctrl+C,
//! issue #149).
//!
//! # The gesture
//!
//! Ctrl+C never arrives as an `Event::Key`: `egui-winit` translates it into
//! `Event::Copy` (see `grid.rs`, `grid_clipboard_shortcuts`). The whole
//! figure is copied when, **together**:
//!
//! - a graph window is active, in the foreground — floating (the one that
//!   `active_content_tab` designates) or detached (its viewport receives the
//!   key, so it is the focused one);
//! - no graph object is selected (`selected_manager_target`: series, free
//!   text, shape, title or legend; the Object Manager selection is the
//!   view's): copy-paste of an object is not defined by #149. The gesture is
//!   then consumed and refused with a message that says to press Esc (#791),
//!   unless a modal window is open, which keeps the key;
//! - no input field has focus (`keyboard_focus_outside_grid`): a Ctrl+C in
//!   a field copies its text.
//!
//! The Project Manager removes its own `Event::Copy` when it has focus, and
//! this module runs **before** the panels and the contents (the shortcut is
//! consumed at the context level, like `collect_shortcuts`): a grid visible
//! behind the graph window therefore does not receive the same
//! `Event::Copy` and does not overwrite the figure with cell text.
//!
//! # What this module does not do
//!
//! It neither renders nor offers anything: it pushes an
//! [`Action::CopyGraphFigure`] whose spec is already framed by the view (the
//! displayed zoom, like the export to a file). `AppState` prepares the bytes,
//! and [`StokesForgeApp::offer_figure`] offers them to the system from the
//! root window, the only one that knows its display (`eframe::Frame`). No
//! command, no history entry.

use eframe::egui;
use stokesforge_clipboard::{mime, ClipboardError, Representation};
use stokesforge_core::{NodeId, Tree};
use stokesforge_render_egui::GraphView;
use stokesforge_render_svg::ExportFormat;
use stokesforge_ui_memory::{Key, Slot};

use stokesforge_app_state::state::Action;
use stokesforge_app_state::tr;

use super::object_manager_ui::selected_manager_target;
use super::tab::Tab;
use super::StokesForgeApp;
use stokesforge_grid::grid::keyboard_focus_outside_grid;

/// What the Copy Graph with Data entry does here: a picture that carries its
/// data, or on Windows (#579) an object Word and PowerPoint reopen.
pub(super) fn copy_with_data_hint() -> String {
    if cfg!(windows) {
        tr!("action-copy-graph-with-data", "hint-object")
    } else {
        tr!("action-copy-graph-with-data", "hint")
    }
}

/// True if an `Event::Copy` is waiting in the context input — the cheap read
/// that avoids any work on frames without Ctrl+C.
pub(super) fn copy_event_pending(ctx: &egui::Context) -> bool {
    ctx.input(|input| {
        input
            .events
            .iter()
            .any(|event| matches!(event, egui::Event::Copy))
    })
}

#[derive(Clone, Copy, Default)]
struct Memo {
    pass: u64,
    now: bool,
    before: bool,
}

/// The key of the Shift memo: private to figure copy, per viewport (#709, #719).
struct ShiftMemoKey;
impl Key for ShiftMemoKey {
    type Value = Memo;
}

/// Shift held for a figure copy of this pass: held now **or** at the end of the
/// previous pass of this viewport (#709). It forgives a Shift released a hair
/// before the pass that carries the Copy, the same way in every window (root,
/// with or without a workbook, and detached graphs). Remembered once per pass in
/// a key private to figure copy (not the grid's), so it must be called on every
/// pass of a viewport where figure copy is checked, whether or not a Copy is
/// pending; a second call in the same pass reads the same answer.
pub(super) fn held_figure_copy_shift(ctx: &egui::Context) -> bool {
    let id = egui::Id::new(("figure_copy_shift", ctx.viewport_id()));
    let (pass, now) = (ctx.cumulative_pass_nr(), ctx.input(|i| i.modifiers.shift));
    let stored = Slot::<ShiftMemoKey>::get(ctx, id).unwrap_or_default();
    // Only the pass just before counts.
    let before = if stored.pass == pass {
        stored.before
    } else if stored.pass + 1 == pass {
        stored.now
    } else {
        false
    };
    Slot::<ShiftMemoKey>::set(ctx, id, Memo { pass, now, before });
    now || before
}

/// What Ctrl+C or Ctrl+Shift+C on a figure comes to.
pub(super) enum CopyGesture {
    /// The figure is copied, with its data when Shift was held.
    Copy { with_data: bool },
    /// Something is selected on the graph: nothing is copied, and said (#791).
    Refused,
}

/// Is this the "copy the figure" gesture? If so, it **removes** the
/// `Event::Copy` so that nobody else handles it, and says whether it copies or
/// is refused by a selection. Shift held ([`held_figure_copy_shift`]) makes it
/// Copy Graph with Data (#661), told apart from Ctrl+C by the Shift
/// (`egui-winit` sends the same `Event::Copy`).
///
/// `view` is the view of the graph that the gesture would target: its selection decides.
pub(super) fn take_figure_copy_gesture(
    ctx: &egui::Context,
    view: &GraphView,
) -> Option<CopyGesture> {
    let selected = selected_manager_target(view).is_some();
    if keyboard_focus_outside_grid(ctx)
        || super::project_manager::owns_keyboard(ctx)
        || (selected && super::dialogs::modal_shown(ctx))
    {
        return None;
    }
    let with_data = held_figure_copy_shift(ctx);
    let taken = ctx.input_mut(|input| {
        let before = input.events.len();
        input
            .events
            .retain(|event| !matches!(event, egui::Event::Copy));
        input.events.len() != before
    });
    taken.then_some(if selected {
        CopyGesture::Refused
    } else {
        CopyGesture::Copy { with_data }
    })
}

/// Pushes [`Action::CopyGraphFigure`] (Ctrl+C) or [`Action::CopyGraphWithData`]
/// (Ctrl+Shift+C) if the gesture is the one for the figure of `graph`, framed
/// by `view`; [`Action::RefuseGraphCopy`] if a selection refuses it.
pub(super) fn request_figure_copy(
    ctx: &egui::Context,
    view: &GraphView,
    tree: &Tree,
    graph: NodeId,
    actions: &mut Vec<Action>,
) {
    // First, so that no early return skips the memo of this pass.
    held_figure_copy_shift(ctx);
    if !copy_event_pending(ctx) {
        return;
    }
    let with_data = match take_figure_copy_gesture(ctx, view) {
        Some(CopyGesture::Copy { with_data }) => with_data,
        Some(CopyGesture::Refused) => {
            actions.push(Action::RefuseGraphCopy);
            return;
        }
        None => return,
    };
    if let Some(spec) = stokesforge_core::compose::current_plot_spec(tree, graph) {
        let spec = Box::new(view.framed_spec(&spec));
        actions.push(if with_data {
            Action::CopyGraphWithData { graph, spec }
        } else {
            Action::CopyGraphFigure { graph, spec }
        });
    }
}

impl StokesForgeApp {
    /// Ctrl+C on the active floating graph (the root receives the key only
    /// if it has focus; a detached graph reads its own in its viewport, see
    /// `window_detach.rs`).
    pub(super) fn request_active_figure_copy(
        &mut self,
        ctx: &egui::Context,
        active_tab: Option<Tab>,
        actions: &mut Vec<Action>,
    ) {
        // Every pass of the root, before any early return (#709).
        held_figure_copy_shift(ctx);
        let Some(tab @ Tab::Graph(graph)) = active_tab else {
            return;
        };
        if self.is_tab_detached(tab) || !copy_event_pending(ctx) {
            return;
        }
        let tree = self.state.snapshot().tree.clone();
        self.with_graph_view(graph, |view| {
            request_figure_copy(ctx, view, &tree, graph, actions)
        });
    }

    /// The "Copy graph" entry of the menus: the same action as Ctrl+C,
    /// with no selection condition (the gesture is explicit), with the framing of
    /// the view of graph `graph`, floating or detached.
    pub(super) fn request_graph_figure_copy(&mut self, graph: NodeId, actions: &mut Vec<Action>) {
        let tree = self.state.snapshot().tree.clone();
        self.with_graph_view(graph, |view| {
            if let Some(spec) = stokesforge_core::compose::current_plot_spec(&tree, graph) {
                actions.push(Action::CopyGraphFigure {
                    graph,
                    spec: Box::new(view.framed_spec(&spec)),
                });
            }
        });
    }

    /// The "Copy Graph with Data" entry (#576): same framing, and the graph
    /// whose data travel with the image.
    pub(super) fn request_graph_copy_with_data(
        &mut self,
        graph: NodeId,
        actions: &mut Vec<Action>,
    ) {
        let tree = self.state.snapshot().tree.clone();
        self.with_graph_view(graph, |view| {
            if let Some(spec) = stokesforge_core::compose::current_plot_spec(&tree, graph) {
                actions.push(Action::CopyGraphWithData {
                    graph,
                    spec: Box::new(view.framed_spec(&spec)),
                });
            }
        });
    }

    /// Captures, once, what offers a figure to the system clipboard, from the
    /// window of the root (the only pass that has the `Frame`). A detached
    /// window's pass has none: it offers through this capture (#475).
    pub(super) fn capture_figure_offer(&mut self, frame: &eframe::Frame) {
        if self.figure_offer_captured {
            return;
        }
        self.figure_offer_captured = true;
        self.figure_offer = stokesforge_clipboard::Offerer::capture(frame)
            .ok()
            .map(|offerer| Box::new(offerer) as Box<dyn FigureOffer>);
    }

    /// Offers to the system the representations that [`Action::CopyGraphFigure`]
    /// or [`Action::CopyGraphWithData`] has just prepared, from whichever window's pass applied the action. A
    /// refusal replaces the "copied" message with its cause.
    pub(super) fn offer_figure(&mut self) {
        self.offer_table();
        let Some(figures) = self.state.take_figure_clipboard() else {
            return;
        };
        let drawing = self.state.take_figure_drawing();
        // The OLE object (Windows, #579) goes first, then its picture.
        let object = self.state.take_figure_object().map(|object| {
            Representation::new(mime::OLE_OBJECT, object.bytes)
                .with_preview_stream(object.preview_stream)
        });
        // The LibreOffice drawing goes after the images (#576, #661).
        let mut images: Vec<Representation> = figures
            .into_iter()
            .map(|figure| Representation::new(mime_of(figure.format), figure.bytes))
            .collect();
        if let Some(bytes) = drawing {
            images.push(Representation::new(mime::DRAWING, bytes));
        }
        let representations: Vec<Representation> = object.into_iter().chain(images).collect();
        let offered = match &self.figure_offer {
            Some(offer) => offer.offer(&representations),
            None => Err(ClipboardError::Backend(
                "the display was not captured".to_owned(),
            )),
        };
        if let Err(error) = offered {
            self.state
                .figure_clipboard_failed(clipboard_error_message(&error));
        }
    }

    /// Offers the table of a "Copy All" (#564) as text and as HTML, which
    /// Excel and Word paste as a real table. The text is offered first: a
    /// receiver that does not read HTML still gets the cells.
    fn offer_table(&mut self) {
        let Some(table) = self.state.take_table_clipboard() else {
            return;
        };
        let representations = [
            Representation::new(mime::TEXT_PLAIN, table.text.into_bytes()),
            Representation::new(mime::TEXT_HTML, table.html.into_bytes()),
        ];
        let offered = match &self.figure_offer {
            Some(offer) => offer.offer(&representations),
            None => Err(ClipboardError::Backend(
                "the display was not captured".to_owned(),
            )),
        };
        if let Err(error) = offered {
            self.state
                .figure_clipboard_failed(clipboard_error_message(&error));
        }
    }

    /// Replaces the offer to the system clipboard (tests: a fake).
    #[cfg(test)]
    pub(super) fn set_figure_offer(&mut self, offer: Box<dyn FigureOffer>) {
        self.figure_offer = Some(offer);
        self.figure_offer_captured = true;
    }
}

/// Offers representations of a figure to the system clipboard: the capture of
/// the root's display, or a fake in the tests.
pub(super) trait FigureOffer: Send {
    fn offer(&self, representations: &[Representation]) -> Result<(), ClipboardError>;
}

impl FigureOffer for stokesforge_clipboard::Offerer {
    fn offer(&self, representations: &[Representation]) -> Result<(), ClipboardError> {
        stokesforge_clipboard::Offerer::offer(self, representations)
    }
}

/// The MIME type under which the figure of an export format is offered. An
/// exhaustive `match`, without `_`: a new format does not compile until it
/// has its type.
fn mime_of(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Svg { .. } => mime::SVG,
        ExportFormat::Png { .. } => mime::PNG,
        ExportFormat::Pdf => mime::PDF,
        // Only for the clipboard of Windows (#579, lot L4).
        ExportFormat::Emf => mime::EMF,
    }
}

/// The sentence of a [`ClipboardError`]: the errors of the multi-format offer
/// to the system clipboard (#149), put into sentences here because
/// `stokesforge-clipboard` (and its winit) stays in the application.
pub(super) fn clipboard_error_message(error: &ClipboardError) -> String {
    match error {
        ClipboardError::Empty => tr!("error-clipboard-empty"),
        ClipboardError::Unsupported(display) => {
            tr!("error-clipboard-unsupported", display = display.to_string())
        }
        ClipboardError::Backend(detail) => {
            tr!("error-clipboard-backend", detail = detail.as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::graph_window::{graph_view_contents, tests::plotted_graph};
    use super::*;
    use stokesforge_app_state::errors::tests_support::check;
    use stokesforge_app_state::preferences::{CopyFormat, CopyFormatEntry};
    use stokesforge_app_state::state::AppState;
    use stokesforge_session::Session;
    use stokesforge_ui_testkit::{click, context, frame_in_after, frame_of, image};

    /// Each offered export format has its MIME type, distinct from the others
    /// (witness: two formats sharing a type would be indistinguishable
    /// for the receiving application).
    #[test]
    fn each_figure_format_has_its_mime_type() {
        use stokesforge_render_svg::SvgTextMode;
        let svg = ExportFormat::Svg {
            text: SvgTextMode::Text,
        };
        let png = ExportFormat::Png { scale: 2.0 };
        assert_eq!(mime_of(svg), "image/svg+xml");
        assert_eq!(mime_of(png), "image/png");
        assert_eq!(mime_of(ExportFormat::Pdf), "application/pdf");
        // The PNG scale does not change its type.
        assert_eq!(mime_of(png), mime_of(ExportFormat::Png { scale: 1.0 }));
    }

    #[test]
    fn each_clipboard_error_has_its_sentence() {
        let samples = [
            ClipboardError::Empty,
            ClipboardError::Unsupported("Wayland"),
            ClipboardError::Backend("selection refused".into()),
        ];
        let mut seen = [false; 3];
        for sample in &samples {
            let index = match sample {
                ClipboardError::Empty => 0,
                ClipboardError::Unsupported(_) => 1,
                ClipboardError::Backend(_) => 2,
            };
            seen[index] = true;
            check(sample, &clipboard_error_message(sample));
        }
        assert!(seen.iter().all(|&s| s), "a variant has no sample");
        // The detail and the display are carried over as is into the sentence.
        let phrase = clipboard_error_message(&ClipboardError::Backend("selection refused".into()));
        assert!(phrase.contains("selection refused"), "{phrase}");
        let phrase = clipboard_error_message(&ClipboardError::Unsupported("Wayland"));
        assert!(phrase.contains("Wayland"), "{phrase}");
    }

    /// An application whose graph is in the foreground, and its view already
    /// created (a view is born at the first paint of the window).
    fn bench() -> (Session, StokesForgeApp, NodeId) {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let mut app = StokesForgeApp::new(state);
        app.graph_views.insert(graph, GraphView::new());
        assert_eq!(app.floating_tabs.last(), Some(&Tab::Graph(graph)));
        (session, app, graph)
    }

    /// A frame of 900 × 700 with `events`, textures discarded.
    fn input(ctx: &egui::Context, events: Vec<egui::Event>, content: impl FnMut(&mut egui::Ui)) {
        frame_of(ctx, egui::vec2(900.0, 700.0), events, content);
    }

    /// A frame with `events` where the application reads Ctrl+C for `tab`; returns
    /// the pushed actions and the events that remain for others.
    fn paint_app(
        app: &mut StokesForgeApp,
        ctx: &egui::Context,
        tab: Option<Tab>,
        events: Vec<egui::Event>,
    ) -> (Vec<Action>, Vec<egui::Event>) {
        let mut actions = Vec::new();
        let mut remaining = Vec::new();
        input(ctx, events, |ui| {
            app.request_active_figure_copy(ui.ctx(), tab, &mut actions);
            remaining = ui.input(|input| input.events.clone());
        });
        (actions, remaining)
    }

    fn copy_events() -> Vec<egui::Event> {
        vec![egui::Event::Copy]
    }

    fn is_copy(events: &[egui::Event]) -> bool {
        events.iter().any(|e| matches!(e, egui::Event::Copy))
    }

    /// The intended gesture: active graph, nothing selected, Ctrl+C. A
    /// single action, with the figure framed by the view; the event is removed
    /// so that the grid of a workbook visible behind does not read it.
    #[test]
    fn ctrl_c_on_an_active_graph_with_no_selection_copies_the_figure() {
        let (session, mut app, graph) = bench();
        let ctx = context();
        let tab = Some(Tab::Graph(graph));

        // Witness: without Ctrl+C, nothing goes out.
        let (actions, _) = paint_app(&mut app, &ctx, tab, Vec::new());
        assert!(actions.is_empty(), "{actions:?}");

        let (actions, remaining) = paint_app(&mut app, &ctx, tab, copy_events());
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        let framed = app
            .read_graph_view(graph, |v| v.framed_spec(&spec))
            .unwrap();
        assert_eq!(
            actions,
            vec![Action::CopyGraphFigure {
                graph,
                spec: Box::new(framed)
            }]
        );
        assert!(!is_copy(&remaining), "the event must be consumed");
        session.shutdown().unwrap();
    }

    /// While the Project Manager has the keyboard (#423), Ctrl+C belongs to it:
    /// no figure copy and the event stays for the panel; once the focus is gone
    /// the figure goes out again. Witness: remove `owns_keyboard` from
    /// `take_figure_copy_gesture`.
    #[test]
    fn a_focused_project_manager_keeps_ctrl_c() {
        let (session, mut app, graph) = bench();
        let ctx = context();
        let tab = Some(Tab::Graph(graph));
        super::super::project_manager::set_focus_for_test(&ctx, true);
        let (actions, remaining) = paint_app(&mut app, &ctx, tab, copy_events());
        assert!(actions.is_empty(), "{actions:?}");
        assert!(is_copy(&remaining), "the event stays for the panel");
        super::super::project_manager::set_focus_for_test(&ctx, false);
        let (actions, _) = paint_app(&mut app, &ctx, tab, copy_events());
        assert_eq!(actions.len(), 1, "focus gone: the figure is copied again");
        session.shutdown().unwrap();
    }

    /// A selected object refuses Ctrl+C (copy-paste of graphical objects is not
    /// defined by #149) and says so (#791): one message, the event consumed.
    /// Witness: return `None` instead of `Refused`.
    #[test]
    fn a_selected_object_refuses_ctrl_c_with_a_message() {
        let (session, mut app, graph) = bench();
        let ctx = context();
        let tab = Some(Tab::Graph(graph));
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        let series = stokesforge_plot::SeriesRef::new(0, 0);
        assert!(
            spec.series_at(series).is_some(),
            "witness: the series exists"
        );
        let legend = stokesforge_plot::TextTarget::Legend { panel: 0 };
        for select in [
            (|view, spec, series, _| view.select_series(Some(series), spec)) as Select,
            |view, spec, _, legend| view.select_text(Some(legend), spec),
        ] {
            app.with_graph_view(graph, |view| select(view, &spec, series, legend));
            // Ctrl+C and Ctrl+Shift+C alike.
            for shift in [false, true] {
                let events = [vec![mods(shift)], copy_events()].concat();
                let (actions, remaining) = paint_app(&mut app, &ctx, tab, events);
                assert_eq!(actions, vec![Action::RefuseGraphCopy]);
                assert!(!is_copy(&remaining), "the event must be consumed");
                // The memo of Shift is one pass old only.
                paint_app(&mut app, &ctx, tab, vec![mods(false)]);
                paint_app(&mut app, &ctx, tab, Vec::new());
            }
        }

        // Once deselected, the figure goes out: the selection was indeed
        // what decided.
        app.with_graph_view(graph, |view| view.clear_selection());
        let (actions, _) = paint_app(&mut app, &ctx, tab, copy_events());
        assert!(is_plain(&actions, graph), "{actions:?}");

        app.state.dispatch(Action::RefuseGraphCopy);
        let status = app.state.status().expect("a message");
        assert!(status.text.contains("Esc"), "{}", status.text);
        session.shutdown().unwrap();
    }

    type Select = fn(
        &mut GraphView,
        &stokesforge_plot::PlotSpec,
        stokesforge_plot::SeriesRef,
        stokesforge_plot::TextTarget,
    );

    /// A selection does not turn a Ctrl+C meant for someone else into a
    /// refusal: the Project Manager or an open dialog keeps it. Witnesses: push
    /// the refusal before the focus tests; drop `modal_shown`.
    #[test]
    fn no_refusal_when_the_key_belongs_elsewhere() {
        let (session, mut app, graph) = bench();
        let ctx = context();
        let tab = Some(Tab::Graph(graph));
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_series(Some(stokesforge_plot::SeriesRef::new(0, 0)), &spec)
        });
        super::super::project_manager::set_focus_for_test(&ctx, true);
        let (actions, remaining) = paint_app(&mut app, &ctx, tab, copy_events());
        assert!(actions.is_empty(), "{actions:?}");
        assert!(is_copy(&remaining), "the event stays for the panel");
        super::super::project_manager::set_focus_for_test(&ctx, false);

        let dialog = |app: &mut StokesForgeApp, events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let mut remaining = Vec::new();
            input(&ctx, events, |ui| {
                app.request_active_figure_copy(ui.ctx(), tab, &mut actions);
                remaining = ui.input(|input| input.events.clone());
                super::super::dialogs::modal_read_only(
                    ui.ctx(),
                    egui::Id::new("dialog"),
                    "Dialog",
                    super::super::dialogs::PlainSize::Default,
                    |_| {},
                );
            });
            (actions, remaining)
        };
        dialog(&mut app, Vec::new());
        let (actions, remaining) = dialog(&mut app, copy_events());
        assert!(actions.is_empty(), "{actions:?}");
        assert!(is_copy(&remaining), "the event stays for the dialog");
        session.shutdown().unwrap();
    }

    /// A focused input field keeps Ctrl+C: it copies its text.
    #[test]
    fn an_input_field_keeps_ctrl_c() {
        let (session, mut app, graph) = bench();
        let ctx = context();
        let tab = Some(Tab::Graph(graph));
        let id = egui::Id::new("field");
        let mut text = String::from("abc");
        let mut paint_field = |app: &mut StokesForgeApp, events: Vec<egui::Event>, focus: bool| {
            let mut actions = Vec::new();
            let mut remaining = Vec::new();
            input(&ctx, events, |ui| {
                ui.add(egui::TextEdit::singleline(&mut text).id(id));
                if focus {
                    ui.memory_mut(|memory| memory.request_focus(id));
                }
                app.request_active_figure_copy(ui.ctx(), tab, &mut actions);
                remaining = ui.input(|input| input.events.clone());
            });
            (actions, remaining)
        };
        paint_field(&mut app, Vec::new(), true);
        let (actions, remaining) = paint_field(&mut app, copy_events(), false);
        assert!(actions.is_empty(), "{actions:?}");
        assert!(is_copy(&remaining), "the event must stay with the field");
        session.shutdown().unwrap();
    }

    /// A fake offer that records the types of each offer.
    struct Types(std::sync::Arc<std::sync::Mutex<Vec<Vec<&'static str>>>>);
    impl FigureOffer for Types {
        fn offer(&self, representations: &[Representation]) -> Result<(), ClipboardError> {
            let types = representations.iter().map(|rep| rep.mime).collect();
            self.0.lock().unwrap().push(types);
            Ok(())
        }
    }

    fn set_list(app: &mut StokesForgeApp, list: &[(CopyFormat, bool)]) {
        app.state.dispatch(Action::SetCopyFormats(
            list.iter()
                .map(|&(format, on)| CopyFormatEntry { format, on })
                .collect(),
        ));
    }

    /// Copies `graph` with `make` and returns what the fake offer received.
    fn offered_for(
        app: &mut StokesForgeApp,
        graph: NodeId,
        make: fn(NodeId, Box<stokesforge_plot::PlotSpec>) -> Action,
    ) -> Vec<&'static str> {
        let offered = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        app.set_figure_offer(Box::new(Types(std::sync::Arc::clone(&offered))));
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.state.dispatch(make(graph, Box::new(spec)));
        app.offer_figure();
        let mut all = offered.lock().unwrap();
        assert_eq!(all.len(), 1, "one offer");
        all.pop().unwrap()
    }

    fn plain(graph: NodeId, spec: Box<stokesforge_plot::PlotSpec>) -> Action {
        Action::CopyGraphFigure { graph, spec }
    }

    fn with_data(graph: NodeId, spec: Box<stokesforge_plot::PlotSpec>) -> Action {
        Action::CopyGraphWithData { graph, spec }
    }

    /// #661: Ctrl+C with the object box ticked offers the drawing after the
    /// images, whatever their order; unticked, the images alone; Copy Graph
    /// with Data keeps the drawing last whatever the list says (witness: insert
    /// the drawing first in `offer_figure`).
    #[test]
    fn the_drawing_is_offered_last() {
        let (session, mut app, graph) = bench();
        app.state.set_copy_object_only(false);
        let on = |format| (format, true);
        set_list(
            &mut app,
            &[
                on(CopyFormat::Pdf),
                on(CopyFormat::Svg),
                on(CopyFormat::Png),
                on(CopyFormat::Object),
            ],
        );
        let drawing_last = [mime::PDF, mime::SVG, mime::PNG, mime::DRAWING];
        assert_eq!(offered_for(&mut app, graph, plain), drawing_last);
        assert_eq!(offered_for(&mut app, graph, with_data), drawing_last);
        set_list(
            &mut app,
            &[
                on(CopyFormat::Pdf),
                on(CopyFormat::Svg),
                on(CopyFormat::Png),
                (CopyFormat::Object, false),
            ],
        );
        assert_eq!(
            offered_for(&mut app, graph, plain),
            [mime::PDF, mime::SVG, mime::PNG]
        );
        session.shutdown().unwrap();
    }

    /// #579, #661: with the Windows switch on, the object and its picture are
    /// offered and nothing else, for Copy Graph with Data and for Ctrl+C with
    /// the object box ticked; unticked, Ctrl+C is the three images.
    #[test]
    fn with_the_object_switch_only_the_object_and_its_picture_are_offered() {
        use std::sync::{Arc, Mutex};
        type Offered = Vec<Vec<(&'static str, Option<&'static str>)>>;
        struct Streams(Arc<Mutex<Offered>>);
        impl FigureOffer for Streams {
            fn offer(&self, representations: &[Representation]) -> Result<(), ClipboardError> {
                let types = representations
                    .iter()
                    .map(|rep| (rep.mime, rep.preview_stream))
                    .collect();
                self.0.lock().unwrap().push(types);
                Ok(())
            }
        }
        let (session, mut app, graph) = bench();
        app.state.set_copy_object_only(true);
        let offered = Arc::new(Mutex::new(Vec::new()));
        app.set_figure_offer(Box::new(Streams(Arc::clone(&offered))));
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        let spec = Box::new(spec);
        let copy = |app: &mut StokesForgeApp, action: Action| {
            app.state.dispatch(action);
            app.offer_figure();
        };
        copy(&mut app, with_data(graph, spec.clone()));
        set_list(
            &mut app,
            &[
                (CopyFormat::Object, true),
                (CopyFormat::Svg, true),
                (CopyFormat::Png, true),
                (CopyFormat::Pdf, true),
            ],
        );
        copy(&mut app, plain(graph, spec.clone()));
        set_list(
            &mut app,
            &[
                (CopyFormat::Object, false),
                (CopyFormat::Svg, true),
                (CopyFormat::Png, true),
                (CopyFormat::Pdf, true),
            ],
        );
        copy(&mut app, plain(graph, spec));
        let object = vec![(mime::OLE_OBJECT, Some("Preview")), (mime::EMF, None)];
        let images = vec![(mime::SVG, None), (mime::PNG, None), (mime::PDF, None)];
        assert_eq!(*offered.lock().unwrap(), [object.clone(), object, images]);
        session.shutdown().unwrap();
    }

    /// #661: Ctrl+Shift+C arrives as the same `Event::Copy` with Shift held: on
    /// a graph it is Copy Graph with Data, plain Ctrl+C is Copy Graph (witness:
    /// ignore the Shift).
    #[test]
    fn ctrl_shift_c_on_a_graph_is_copy_graph_with_data() {
        let (session, mut app, graph) = bench();
        let ctx = context();
        let tab = Some(Tab::Graph(graph));
        let frame = |app: &mut StokesForgeApp, shift: bool| {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 700.0),
                )),
                events: [
                    vec![egui::Event::ModifiersChanged(egui::Modifiers {
                        shift,
                        ..egui::Modifiers::COMMAND
                    })],
                    copy_events(),
                ]
                .concat(),
                ..Default::default()
            };
            let mut actions = Vec::new();
            let mut remaining = Vec::new();
            ctx.run_ui(raw, |ui| {
                app.request_active_figure_copy(ui.ctx(), tab, &mut actions);
                remaining = ui.input(|input| input.events.clone());
            })
            .textures_delta
            .clear();
            (actions, remaining)
        };
        let (actions, remaining) = frame(&mut app, true);
        assert!(
            matches!(actions[..], [Action::CopyGraphWithData { graph: g, .. }] if g == graph),
            "{actions:?}"
        );
        assert!(!is_copy(&remaining), "the event must be consumed");
        // A pass without the gesture in between: the memo is one pass old only.
        input(&ctx, Vec::new(), |_| {});
        let (actions, _) = frame(&mut app, false);
        assert!(
            matches!(actions[..], [Action::CopyGraphFigure { graph: g, .. }] if g == graph),
            "{actions:?}"
        );
        session.shutdown().unwrap();
    }

    fn mods(shift: bool) -> egui::Event {
        egui::Event::ModifiersChanged(egui::Modifiers {
            shift,
            ..egui::Modifiers::COMMAND
        })
    }

    fn is_with_data(actions: &[Action], graph: NodeId) -> bool {
        matches!(actions, [Action::CopyGraphWithData { graph: g, .. }] if *g == graph)
    }

    fn is_plain(actions: &[Action], graph: NodeId) -> bool {
        matches!(actions, [Action::CopyGraphFigure { graph: g, .. }] if *g == graph)
    }

    /// #709: Shift released a hair before the pass that carries the Copy is
    /// still Copy Graph with Data (witness: no previous-pass `||` in
    /// `held_figure_copy_shift`).
    #[test]
    fn shift_released_in_the_copy_pass_is_still_copy_graph_with_data() {
        let (session, mut app, graph) = bench();
        let ctx = context();
        let tab = Some(Tab::Graph(graph));
        paint_app(&mut app, &ctx, tab, vec![mods(true)]);
        let (actions, _) = paint_app(
            &mut app,
            &ctx,
            tab,
            [vec![mods(false)], copy_events()].concat(),
        );
        assert!(is_with_data(&actions, graph), "{actions:?}");
        session.shutdown().unwrap();
    }

    /// The same in a detached graph's viewport, through `request_figure_copy`
    /// alone, and the memo is per viewport: the root's pass does not see it
    /// (witness: the memo written only on the root path; a key without the
    /// viewport id).
    #[test]
    fn shift_released_in_the_copy_pass_of_a_detached_graph_is_copy_graph_with_data() {
        let (session, app, graph) = bench();
        let ctx = context();
        let tree = app.state.snapshot().tree.clone();
        let view = GraphView::new();
        let window = egui::ViewportId::from_hash_of("detached graph");
        let run = |viewport: egui::ViewportId, events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            frame_in_after(
                &ctx,
                viewport,
                egui::vec2(900.0, 700.0),
                events,
                None,
                |ui| request_figure_copy(ui.ctx(), &view, &tree, graph, &mut actions),
            );
            actions
        };
        run(window, vec![mods(true)]);
        let actions = run(window, [vec![mods(false)], copy_events()].concat());
        assert!(is_with_data(&actions, graph), "{actions:?}");
        run(window, vec![mods(true)]);
        // `cumulative_pass_nr` is per viewport: three empty root passes make
        // the root's Copy pass number 3, the one right after the window's memo
        // (stamped 2), so a key shared between viewports would be read.
        // They do not read the memo, so they do not overwrite a shared key.
        for _ in 0..3 {
            frame_in_after(
                &ctx,
                egui::ViewportId::ROOT,
                egui::vec2(900.0, 700.0),
                Vec::new(),
                None,
                |_| {},
            );
        }
        let actions = run(
            egui::ViewportId::ROOT,
            [vec![mods(false)], copy_events()].concat(),
        );
        assert!(is_plain(&actions, graph), "{actions:?}");
        session.shutdown().unwrap();
    }

    /// The memo is one pass old only: Shift, then a pass without it, then a
    /// Copy with Ctrl alone is plain (witness: never overwrite the memo when
    /// Shift is false).
    #[test]
    fn a_shift_two_passes_old_does_not_turn_a_copy_into_copy_with_data() {
        let (session, mut app, graph) = bench();
        let ctx = context();
        let tab = Some(Tab::Graph(graph));
        paint_app(&mut app, &ctx, tab, vec![mods(true)]);
        paint_app(&mut app, &ctx, tab, vec![mods(false)]);
        let (actions, _) = paint_app(&mut app, &ctx, tab, copy_events());
        assert!(is_plain(&actions, graph), "{actions:?}");
        session.shutdown().unwrap();
    }

    /// Ctrl+Shift+C belongs to the grid when a workbook is the active tab: the
    /// figure gesture does not take it (and does not consume it).
    #[test]
    fn ctrl_shift_c_in_a_workbook_stays_with_the_grid() {
        let (session, mut app, _graph) = bench();
        let ctx = context();
        let book = app.state.books()[0].0;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            events: [
                vec![egui::Event::ModifiersChanged(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                )],
                copy_events(),
            ]
            .concat(),
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut remaining = Vec::new();
        ctx.run_ui(raw, |ui| {
            app.request_active_figure_copy(ui.ctx(), Some(Tab::Book(book)), &mut actions);
            remaining = ui.input(|input| input.events.clone());
        })
        .textures_delta
        .clear();
        assert!(actions.is_empty(), "{actions:?}");
        assert!(is_copy(&remaining), "the grid still reads it");
        session.shutdown().unwrap();
    }

    /// A workbook in the foreground, or no window: no figure.
    #[test]
    fn only_an_active_graph_copies_its_figure() {
        let (session, mut app, _graph) = bench();
        let ctx = context();
        let book = app.state.books()[0].0;
        let (actions, remaining) = paint_app(&mut app, &ctx, Some(Tab::Book(book)), copy_events());
        assert!(actions.is_empty(), "{actions:?}");
        assert!(is_copy(&remaining));
        let (actions, _) = paint_app(&mut app, &ctx, None, copy_events());
        assert!(actions.is_empty(), "{actions:?}");
        session.shutdown().unwrap();
    }

    /// The targeted figure is the one of the active tab, not of another open
    /// graph: Ctrl+C on the second gives the spec of the second.
    #[test]
    fn the_copied_figure_is_the_one_of_the_active_graph() {
        let (session, mut app, first) = bench();
        app.state.dispatch(Action::AddGraph);
        let second = app.state.graphs().last().unwrap().0;
        assert_ne!(first, second);
        app.graph_views.insert(second, GraphView::new());
        let ctx = context();
        let spec_of = |app: &StokesForgeApp, graph| {
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
        };
        let (actions, _) = paint_app(&mut app, &ctx, Some(Tab::Graph(second)), copy_events());
        assert_eq!(
            actions,
            vec![Action::CopyGraphFigure {
                graph: second,
                spec: Box::new(spec_of(&app, second))
            }]
        );
        assert_ne!(spec_of(&app, first), spec_of(&app, second), "witness");
        session.shutdown().unwrap();
    }

    /// Clicking on the figure leaves no keyboard focus to a widget of the
    /// graph: otherwise Ctrl+C, right after a click on the figure, would be
    /// taken for input and would never copy.
    #[test]
    fn clicking_on_the_figure_does_not_take_keyboard_focus() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), "test.stf".into()).unwrap();
        let ctx = context();
        let mut view = GraphView::new();
        let mut actions = Vec::new();
        let mut paint_graph = |ui: &mut egui::Ui| {
            graph_view_contents(ui, &mut view, state.snapshot(), graph, &mut actions);
        };
        image(&ctx, Vec::new(), &mut paint_graph);
        let center = egui::pos2(400.0, 300.0);
        click(&ctx, center, egui::PointerButton::Primary, &mut paint_graph);
        assert_eq!(ctx.memory(|memory| memory.focused()), None);
        assert!(!keyboard_focus_outside_grid(&ctx));

        // Witness: the test can see a focus when there is one.
        let elsewhere = egui::Id::new("elsewhere");
        let mut field = |ui: &mut egui::Ui| {
            ui.add(egui::TextEdit::singleline(&mut String::new()).id(elsewhere));
            ui.memory_mut(|memory| memory.request_focus(elsewhere));
        };
        image(&ctx, Vec::new(), &mut field);
        image(&ctx, Vec::new(), &mut field);
        assert!(keyboard_focus_outside_grid(&ctx));
        session.shutdown().unwrap();
    }
}
