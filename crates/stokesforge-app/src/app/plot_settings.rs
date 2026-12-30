//! Graph properties window and the column note window: the modal dialogs
//! around the panel of `stokesforge-graph-properties` (#670).
//! Entry points for `app.rs`: [`plot_settings_window`] and
//! [`column_metadata_window`].
//!
//! The window reads what the graph published (layout, axis bounds), hands it to
//! the body of the panel, and gives back what the app acts on: the row chosen
//! in the Series list and the range written in the Axes page. The body is
//! `plot_settings_contents` of the crate; the tabs, the editors and the texts
//! of the fields live there.

use eframe::egui;
use stokesforge_app_state::state::{Action, AppState, PlotSettingsTab};
use stokesforge_app_state::tr;
use stokesforge_core::NodeId;
use stokesforge_graph_properties::plot_settings::{
    column_metadata_contents, plot_settings_contents, BodyInputs, BodyOutcome,
};
use stokesforge_plot::AxisSide;
use stokesforge_shared_pieces::object_dnd::Live;
use stokesforge_shared_pieces::theme_picker::Drawings;

use super::dialogs::{
    modal_dialog, modal_live_settings, DialogOutcome, InteractiveSize, SizeClass,
};
use stokesforge_ui_memory::{Key, Slot};

/// The last row the Series list chose (`None`: none), to let it through once.
struct LastListSelectionKey;
impl Key for LastListSelectionKey {
    type Value = Option<ListSelection>;
}

/// The note of a column being typed in the metadata window.
struct NoteDraftKey;
impl Key for NoteDraftKey {
    type Value = String;
}

/// The row of the Series list, as a selection of its graph (#510), with the
/// other rows (curves or group headers) selected with it and the anchor of its
/// Shift range (#705).
type ListSelection = (
    NodeId,
    stokesforge_app_state::object_manager::VisibilityTarget,
    Vec<stokesforge_app_state::object_manager::VisibilityTarget>,
    Option<stokesforge_app_state::object_manager::VisibilityTarget>,
);

/// What the window hands back to the app each frame (#670).
#[derive(Default)]
pub(super) struct WindowOutcome {
    /// The row the Series list chose, once per change, to select on its graph (#510).
    pub(super) list_selection: Option<ListSelection>,
    /// The range written in the Axes page this frame (#583).
    pub(super) range_write: Vec<RangeWrite>,
}

/// Lets the row chosen in the Series list through once per change, so the
/// graph selects it as the Object Manager does (#510). `None` (window
/// closed) forgets it: reopening selects the row again. What egui memory keeps
/// here is a **record of what was last sent** to the graph, to send it once per
/// change; it is not the selection, which lives in `PlotEdit::series_click`
/// (#705, never egui memory).
fn dedup_list_selection(
    ctx: &egui::Context,
    selection: Option<ListSelection>,
) -> Option<ListSelection> {
    let last = egui::Id::new("series_list_selection_last");
    if Slot::<LastListSelectionKey>::get(ctx, last).flatten() == selection {
        return None;
    }
    Slot::<LastListSelectionKey>::set(ctx, last, selection.clone());
    selection
}

/// A range written in the Axes page: the graph, the layer and the field of
/// that layer whose zoom the app removes (#583).
pub(super) type RangeWrite = (NodeId, usize, AxisSide);

/// Properties window of a graph: a floating dialog (same family
/// as `import_window`), opened by the right-click on a component of the
/// graph or by the "Graph" menu, and organized into thematic tabs
/// ([`PlotSettingsTab`]). It replaces the former fixed panel on the right of
/// the workspace, which took up room permanently as soon as a
/// graph was active.
///
/// Edits the [`stokesforge_plot::PlotSpec`] through a transient draft
/// ([`stokesforge_app_state::state::PlotEdit`]), never directly.
///
/// **History anti-inflation strategy**: each widget updates the
/// draft live (immediate visual feedback), and `commit` — a simple
/// local boolean, set to `true` by any widget that has just finished
/// an interaction — triggers [`AppState::commit_plot_edit`] only
/// once, at the end of the function. Three families of widgets, three
/// ways to finish an interaction:
/// - **text** (titles, labels): `lost_focus()`,
///   like `note_contents`/`cell_widget` — never on each keystroke;
/// - **number** (line width, marker size, axis bounds, building block
///   [`stokesforge_widgets::number_field`]): `NumberResponse::changed` — Enter, leaving the
///   field, arrow, wheel notch or choice in the list;
/// - **checkbox / dropdown menu**: a single discrete event per
///   click, committed right away.
///
/// Closing the window commits whatever still differs from the model
/// ([`AppState::close_plot_settings`]).
///
/// **A single panel, no multi-panel**: only `PlotSpec::panels[0]`
/// is editable here. Editing the first panel amounts, for now, to
/// editing *the* graph.
///
/// Returns what the app acts on: the row chosen in the Series list and the
/// range written in the Axes page (#670).
pub(super) fn plot_settings_window(
    ctx: &egui::Context,
    state: &mut AppState,
    drawings: &mut Option<Drawings>,
    drag: &mut Option<Live>,
) -> WindowOutcome {
    let Some(settings) = state.plot_settings() else {
        dedup_list_selection(ctx, None);
        return WindowOutcome::default();
    };
    // Cloned before borrowing `state` mutably for the draft: a cloned
    // `Arc<Tree>` is a reference counter, not a copy.
    let tree = state.tree().clone();
    let Some(node) = tree.node(settings.graph) else {
        state.cancel_plot_settings();
        return WindowOutcome::default();
    };
    // The series have their own window (#179): same draft, other title,
    // other size, other identity (hence its own place on screen).
    let curves = settings.tab == PlotSettingsTab::Series;
    let (title, id, size) = if curves {
        (
            tr!("curve-window-title", name = node.name()),
            "stokesforge_curve_settings",
            // The series (#179): a list and an editor side by side.
            InteractiveSize::Class(SizeClass::Large),
        )
    } else {
        (
            tr!("plot-window-title", name = node.name()),
            "stokesforge_plot_settings",
            // The window is then freely resizable, including taller
            // than its content (see [`plot_settings_contents`]).
            InteractiveSize::Class(SizeClass::Medium),
        )
    };
    state.begin_plot_edit(settings.graph);
    // The window opens on the active layer of the graph (#398).
    state.init_plot_edit_panel(
        settings.graph,
        super::graph_window::published_active_panel(ctx, settings.graph),
    );
    // What the graph published, read here and handed to the body.
    let published_layout = super::graph_window::published_figure_layout(ctx, settings.graph);
    let bounds = super::graph_window::published_all_axis_bounds(ctx, settings.graph);
    let help_hidden = !state.show_formula_help();
    let graph = settings.graph;
    let mut body = BodyOutcome::default();
    let outcome = modal_dialog(ctx, egui::Id::new(id), &title, size, |ui| {
        body = plot_settings_contents(
            ui,
            state,
            &tree,
            settings,
            BodyInputs {
                layout: published_layout,
                bounds: &bounds,
                formula_help_hidden: help_hidden,
                drawings,
                drag,
            },
        );
    });
    match outcome {
        DialogOutcome::Open => {}
        DialogOutcome::Accept => state.close_plot_settings(),
        DialogOutcome::Cancel => state.cancel_plot_settings(),
    }
    // The row of the Series list is handed back once per change.
    let list_selection = match body.list_target {
        Some(target) => dedup_list_selection(
            ctx,
            Some((graph, target, body.list_others, body.list_anchor)),
        ),
        None => None,
    };
    WindowOutcome {
        list_selection,
        range_write: body
            .range_write
            .into_iter()
            .map(|(layer, field)| (graph, layer, field))
            .collect(),
    }
}
/// The "Note" window of a column (#565, formerly the read-only metadata
/// window of issue #5): the metadata (the original header lines, then the
/// metadata of the original file; key / value rows, sections included), which
/// is never editable but can be selected and copied, then the free note, which
/// is always editable. A window with a field applied live (`LiveSettings`):
/// the note is written, as one undoable entry, when the field loses the focus.
/// The "Use as x'" button of a numeric value still writes it into the x' row
/// of the column (#164).
pub(super) fn column_metadata_window(
    ctx: &egui::Context,
    state: &AppState,
    actions: &mut Vec<Action>,
) {
    let Some(column) = state.column_metadata_view() else {
        return;
    };
    let meta = state.column_meta(column);
    let title = if meta.long_name.is_empty() {
        tr!("workbook-metadata-title")
    } else {
        tr!(
            "workbook-metadata-title-named",
            name = meta.long_name.as_str()
        )
    };
    // The note being typed lives in the egui memory, kept here (not by the
    // body), until the field loses the focus.
    let draft_id = egui::Id::new(("stokesforge_column_note_draft", column.raw()));
    let mut draft: Option<String> = Slot::<NoteDraftKey>::get(ctx, draft_id);
    let outcome = modal_live_settings(
        ctx,
        egui::Id::new("stokesforge_column_metadata"),
        &title,
        InteractiveSize::Class(SizeClass::Medium),
        |ui| column_metadata_contents(ui, state, column, &mut draft, actions),
    );
    if let Some(text) = &draft {
        Slot::<NoteDraftKey>::set(ctx, draft_id, text.clone());
    } else {
        Slot::<NoteDraftKey>::remove(ctx, draft_id);
    }
    if outcome != DialogOutcome::Open {
        // A note still being typed is written when the window closes.
        if let Some(draft) = draft.take() {
            Slot::<NoteDraftKey>::remove(ctx, draft_id);
            actions.push(Action::SetColumnNote {
                column,
                note: draft,
            });
        }
        actions.push(Action::CloseColumnMetadata);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui;
    use stokesforge_app_state::state::AxisSection;
    use stokesforge_core::{Column, ColumnMeta, MetaLine, NodeId, Project};
    use stokesforge_plot::{
        LegendPosition, LineStyle, PanelSpec, PlotSpec, PlotType, RawVariant, SeriesSpec,
        SymbolShape,
    };
    use stokesforge_session::Session;

    use super::{column_metadata_window, plot_settings_window, Drawings, NoteDraftKey};
    use stokesforge_app_state::i18n::{self, pseudo, Language, LANGUAGE_VARIABLE};
    use stokesforge_app_state::state::{
        series_list_label, Action, AppState, PlotAxis, PlotSettingsTab,
    };
    use stokesforge_app_state::tr;
    use stokesforge_graph_properties::plot_settings::PanelBounds;
    use stokesforge_plot::TickDirection;
    use stokesforge_ui_memory::Slot;
    use stokesforge_widgets::number_field::format_value;

    use stokesforge_ui_testkit::{click, image, key, text_exact, texts, xy_columns, Text};

    // -- Tooling ----------------------------------------------------------

    /// What the window handed back since the test last took it (#670): the
    /// frames of a test run in one thread, so the sink is per test.
    #[derive(Default)]
    struct Seen {
        range_writes: Vec<super::RangeWrite>,
        list_selection: Option<super::ListSelection>,
    }

    thread_local! {
        static SEEN: std::cell::RefCell<Seen> = std::cell::RefCell::default();
    }

    /// One frame of the window; its returned outcome goes to the sink.
    fn run_window(ctx: &egui::Context, state: &mut AppState, drawings: &mut Option<Drawings>) {
        let outcome = plot_settings_window(ctx, state, drawings, &mut None);
        SEEN.with(|seen| {
            let mut seen = seen.borrow_mut();
            for &write in &outcome.range_write {
                if !seen.range_writes.contains(&write) {
                    seen.range_writes.push(write);
                }
            }
            if outcome.list_selection.is_some() {
                seen.list_selection = outcome.list_selection;
            }
        });
    }

    /// The ranges the window returned since the last call.
    fn take_range_writes() -> Vec<super::RangeWrite> {
        SEEN.with(|seen| std::mem::take(&mut seen.borrow_mut().range_writes))
    }

    /// The Series list row the window returned since the last call.
    fn take_list_selection() -> Option<super::ListSelection> {
        SEEN.with(|seen| seen.borrow_mut().list_selection.take())
    }

    fn is_painted(texts: &[Text], wanted: &str) -> bool {
        texts.iter().any(|t| t.text == wanted)
    }

    /// The first panel, mutable (`Panels` can only be indexed for reading).
    fn first_panel(spec: &mut PlotSpec) -> &mut PanelSpec {
        spec.panels.get_mut(0).unwrap()
    }

    /// A one-series graph (B as a function of A) in a session, with the
    /// properties window closed. `adjust` tunes the graph before the
    /// session takes it; the fields keep alive what the state depends on.
    struct Harness {
        state: AppState,
        graph: NodeId,
        _session: Session,
    }

    fn harness(adjust: impl FnOnce(&mut PlotSpec)) -> Harness {
        let mut project = Project::new("Properties").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        let mut spec = PlotSpec::default().with_panels(panel);
        adjust(&mut spec);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        Harness {
            state,
            graph,
            _session: session,
        }
    }

    impl Harness {
        /// Opens the properties window on `tab` (and `axis`), like the
        /// right-click or the "Graph" menu.
        fn open(&mut self, tab: PlotSettingsTab, axis: Option<PlotAxis>) {
            self.state.dispatch(Action::OpenPlotSettings {
                graph: self.graph,
                tab,
                axis,
                section: None,
            });
            assert_eq!(self.state.plot_settings().map(|s| s.tab), Some(tab));
        }

        /// The sub-tab of the axis page, like a click on it.
        fn show(&mut self, section: AxisSection) {
            self.state.plot_settings_mut().unwrap().section = section;
        }

        /// The graph as the model holds it (not the draft).
        fn model(&self) -> PlotSpec {
            self.state.plot_spec(self.graph).unwrap()
        }

        /// The window's draft.
        fn draft(&self) -> PlotSpec {
            self.state.plot_edit().unwrap().spec.clone()
        }
    }

    /// Paints the properties window three times (layout settled,
    /// dialog centered) then a fourth with `events`; returns the texts of
    /// the last frame.
    fn paint_window(
        context: &egui::Context,
        state: &mut AppState,
        events: Vec<egui::Event>,
    ) -> Vec<Text> {
        for _ in 0..3 {
            image(context, Vec::new(), |ui| {
                run_window(ui.ctx(), state, &mut None)
            });
        }
        texts(&image(context, events, |ui| {
            run_window(ui.ctx(), state, &mut None)
        }))
    }

    /// Clicks on the text `label` of the window (a single occurrence),
    /// then returns the texts of the next frame.
    fn click_label(context: &egui::Context, state: &mut AppState, label: &str) -> Vec<Text> {
        let painted = paint_window(context, state, Vec::new());
        let pos = text_exact(&painted, label).center;
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        paint_window(context, state, Vec::new())
    }

    /// The page anchors of the window tests: what the layout of the window
    /// decides is read here only.
    fn tree_anchor(painted: &[Text]) -> egui::Pos2 {
        let first = tr!("plot-tab-essentials");
        if painted.iter().any(|t| t.text == first) {
            return text_exact(painted, &first).center;
        }
        // The tree has scrolled to its selected row (#686): its topmost row
        // in view stands for the first one.
        let rows = [
            tr!("plot-target-axis", side = "bottom"),
            tr!("plot-target-axis", side = "left"),
            tr!("plot-target-axis", side = "right"),
            tr!("plot-target-axis", side = "top"),
            tr!("plot-tab-reference-lines", "short"),
        ];
        painted
            .iter()
            .filter(|t| rows.contains(&t.text))
            .map(|t| t.center)
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .expect("a row of the tree")
    }

    fn has_tree(painted: &[Text]) -> bool {
        painted.iter().any(|t| t.text == tr!("plot-tab-essentials"))
    }

    /// Where the top of the axis page is painted, `NAN` when scrolled away.
    fn axis_page_top(painted: &[Text]) -> f32 {
        painted
            .iter()
            .find(|t| t.text == tr!("plot-axes-scale"))
            .map_or(f32::NAN, |t| t.center.y)
    }

    /// The text of the tree row of an axis.
    fn axis_row(axis: PlotAxis) -> String {
        tr!("plot-target-axis", side = axis.key())
    }

    /// Where the `nth` occurrence, top to bottom, of the text `label` is.
    fn nth_pos(painted: &[Text], label: &str, nth: usize) -> egui::Pos2 {
        let mut found: Vec<egui::Pos2> = painted
            .iter()
            .filter(|t| t.text == label)
            .map(|t| t.center)
            .collect();
        found.sort_by(|a, b| a.y.total_cmp(&b.y));
        found[nth]
    }

    fn click_nth(context: &egui::Context, state: &mut AppState, label: &str, nth: usize) {
        let pos = nth_pos(&paint_window(context, state, Vec::new()), label, nth);
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        paint_window(context, state, Vec::new());
    }

    /// [`hover_label`] on the `nth` occurrence of `label`.
    fn hover_nth(
        context: &egui::Context,
        state: &mut AppState,
        label: &str,
        nth: usize,
    ) -> Vec<Text> {
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let pos = nth_pos(&paint_window(context, state, Vec::new()), label, nth);
        paint_window(context, state, vec![egui::Event::PointerMoved(pos)]);
        paint_window(context, state, vec![egui::Event::PointerMoved(pos)])
    }

    /// Where the tree row `label` of `layer` is (the layers follow each other
    /// and repeat the same labels): the tree is scrolled to the end that shows
    /// it, the top for the first layer.
    fn layer_row(
        context: &egui::Context,
        state: &mut AppState,
        layer: usize,
        label: &str,
    ) -> egui::Pos2 {
        let delta = if layer == 0 { 1000.0 } else { -1000.0 };
        scroll_tree(context, state, delta);
        let painted = paint_window(context, state, Vec::new());
        // The rows of the tree are left of its own width.
        let limit = text_exact(&painted, &tr!("dialog-ok")).center.x.min(
            painted
                .iter()
                .find(|t| t.text == tr!("plot-target-axis", side = "bottom"))
                .map_or(f32::INFINITY, |t| t.center.x + 100.0),
        );
        let mut rows: Vec<egui::Pos2> = painted
            .iter()
            .filter(|t| t.text == label && t.center.x < limit)
            .map(|t| t.center)
            .collect();
        rows.sort_by(|a, b| a.y.total_cmp(&b.y));
        // At the end of the tree, the last of the name is that of the layer.
        *if layer == 0 {
            rows.first()
        } else {
            rows.last()
        }
        .unwrap_or_else(|| panic!("no row {label:?} for layer {layer}"))
    }

    /// Clicks the tree row `label` of `layer`, then returns the next frame.
    fn click_node(
        context: &egui::Context,
        state: &mut AppState,
        layer: usize,
        label: &str,
    ) -> Vec<Text> {
        let pos = layer_row(context, state, layer, label);
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        // Back to the top, where the tests read the tree from.
        scroll_tree(context, state, 1000.0);
        paint_window(context, state, Vec::new())
    }

    /// Scrolls the axes page to the bottom (the wheel over the text
    /// `hover`, painted before the scroll); the offset is kept by egui
    /// for the next frames.
    fn scroll_down(context: &egui::Context, state: &mut AppState, hover: &str) -> Vec<Text> {
        let painted = paint_window(context, state, Vec::new());
        // The text itself when it is in view; a point of the page under the tab
        // strip when the page has grown past the window (it is painted, clipped,
        // out of the scroll area, where the wheel does nothing).
        let anchor = tree_anchor(&painted) + egui::vec2(260.0, 160.0);
        let page_bottom = text_exact(&painted, &tr!("dialog-ok")).center.y - 30.0;
        // A row clipped below the window is not painted at all (the page grew,
        // #689): the wheel goes over a point of the page then.
        let pos = match painted.iter().find(|t| t.text == hover) {
            Some(at) if at.center.y < page_bottom => at.center,
            _ => anchor,
        };
        paint_window(
            context,
            state,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    delta: egui::vec2(0.0, -1000.0),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        paint_window(context, state, Vec::new())
    }

    /// The text `wanted` painted on the row of `row`, or on the line it wraps
    /// to just below: "Auto" appears there several times.
    fn in_the_row<'a>(texts: &'a [Text], row: &str, wanted: &str) -> &'a Text {
        let y = text_exact(texts, row).center.y;
        texts
            .iter()
            .filter(|t| t.text == wanted && (-4.0..30.0).contains(&(t.center.y - y)))
            .min_by(|a, b| a.center.y.total_cmp(&b.center.y))
            .unwrap_or_else(|| panic!("{wanted:?} absent from row {row:?}: {texts:?}"))
    }

    // -- The Theme tab (#635) -------------------------------------------------

    /// A click on a tile shows the theme on the draft at once, with its copy
    /// in the file; Cancel gives the graph and the copy back. Witness: the
    /// click only selecting the tile leaves the draft as it was.
    #[test]
    fn a_click_on_a_theme_tile_shows_it_on_the_draft_and_cancel_gives_it_back() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Theme, None);
        let context = stokesforge_ui_testkit::context();
        let before = harness.model();
        // The picker is short beside the tree: Dark is below its first tiles.
        scroll_page(&context, &mut harness, -200.0);
        click_label(&context, &mut harness.state, &tr!("plot-theme-dark"));
        assert_eq!(harness.draft().background, "#1e1e1e");
        assert!(harness.draft().theme.is_some(), "the draft follows Dark");
        assert!(harness
            .state
            .tree()
            .project_themes()
            .iter()
            .any(|theme| theme.name == "Dark"));
        harness.state.cancel_plot_settings();
        assert_eq!(harness.model(), before);
        assert!(harness.state.tree().project_themes().is_empty());
    }

    // -- Each tab, in each language -----------------------------------------

    /// A label specific to each tab: painted on its page, absent from the
    /// others. Chosen not to coincide with any other text of the six pages
    /// ("Axes" is both the tab and a theme color, "Line" is both
    /// a section and a plot type).
    fn own_labels() -> [(PlotSettingsTab, String); 9] {
        [
            (PlotSettingsTab::Graph, tr!("plot-stale-warning")),
            (
                PlotSettingsTab::PlotArea,
                tr!("plot-area-gridlines-vertical"),
            ),
            (PlotSettingsTab::Axes, tr!("plot-axes-scale")),
            (PlotSettingsTab::Series, tr!("plot-series-line-width")),
            (PlotSettingsTab::Size, tr!("plot-size-placement")),
            (
                PlotSettingsTab::ReferenceLines,
                tr!("plot-axes-reference-add"),
            ),
            (PlotSettingsTab::ColorBar, tr!("plot-color-bar-show")),
            (PlotSettingsTab::Legend, tr!("plot-legend-show")),
            (PlotSettingsTab::Theme, tr!("themes-manage")),
        ]
    }

    /// Issue #119 (before/after screenshots): each tab draws without
    /// panicking, shows the common strip of the six tabs, **its own** content
    /// and not that of the others, and changes nothing — neither the model,
    /// nor the draft, nor the history, nor the chosen tab. In the pseudo-locale
    /// (`STOKESFORGE_LANG=en-XA`), every painted text that is not data goes
    /// through the catalog: it is framed by `[[ ]]` (a missing `]]` would
    /// mean a text truncated by the layout).
    ///
    /// The language is the process's: it is
    /// [`each_tab_draws_in_english_and_in_the_pseudo_locale`] that reruns it
    /// in a subprocess with `en` then `en-XA` (the language is a global state:
    /// changing it here would disturb the neighboring tests). It reads the line
    /// "tabs painted in …" to know that the checks ran in the right language.
    #[test]
    #[ignore = "run in a subprocess by each_tab_draws_in_english_and_in_the_pseudo_locale"]
    fn each_tab_draws_without_changing_anything_in_the_process_language() {
        let language = i18n::language();
        let mut checked = 0;
        for tab in PlotSettingsTab::ALL {
            // A Y axis title colored differently from the graph title:
            // the "Theme" tab must not merge them into a single color
            // just by being drawn.
            let mut harness = harness(|spec| {
                spec.set_text_color("#336699");
                first_panel(spec).left.title_color = "#aa0000".into();
                first_panel(spec).left.tick_color = "#00aa00".into();
            });
            let history = harness.state.undo_label();
            harness.open(tab, None);
            let original = harness.model();
            let context = stokesforge_ui_testkit::context();
            let painted = paint_window(&context, &mut harness.state, Vec::new());

            // The tree is beside every page, the Series window excepted.
            if tab != PlotSettingsTab::Series {
                // Theme, last, is below the fold at the default size: on its
                // page the tree has scrolled down to it. So it is for the
                // Color bar in the pseudo-locale, whose longer rows are two
                // lines high (#760): the first row is then out of view.
                let mut rows = vec![
                    PlotSettingsTab::Essentials,
                    PlotSettingsTab::Graph,
                    PlotSettingsTab::Size,
                    PlotSettingsTab::Legend,
                ];
                if tab == PlotSettingsTab::Theme {
                    rows = vec![PlotSettingsTab::Legend, PlotSettingsTab::Theme];
                } else if tab == PlotSettingsTab::ColorBar {
                    rows.push(PlotSettingsTab::ColorBar);
                    if language == Language::PseudoEnglish {
                        rows.retain(|row| *row != PlotSettingsTab::Essentials);
                    }
                }
                for row in rows.into_iter().map(PlotSettingsTab::label) {
                    assert!(is_painted(&painted, &row), "{tab:?}: no row {row:?}");
                }
            }
            for (owner, label) in own_labels() {
                // Essentials shows rows of these two pages (#686), some below
                // the fold.
                if tab == PlotSettingsTab::Essentials
                    && matches!(owner, PlotSettingsTab::Axes | PlotSettingsTab::Legend)
                {
                    continue;
                }
                assert_eq!(
                    is_painted(&painted, &label),
                    owner == tab,
                    "{tab:?}: {label:?} belongs to {owner:?}"
                );
            }
            assert_eq!(harness.model(), original, "{tab:?}: the model changed");
            assert_eq!(harness.draft(), original, "{tab:?}: the draft changed");
            assert_eq!(harness.state.undo_label(), history, "{tab:?}: history");
            let settings = harness.state.plot_settings().expect("window stayed open");
            assert_eq!(settings.tab, tab);

            // Data does not go through the catalog: the series label taken
            // from its columns, numeric values, empty input fields (titles
            // not filled in).
            let tree = harness.state.tree().clone();
            let series = series_list_label(
                &tree,
                &original.panels[0].series[0],
                &original.panels[0].legend.text,
            );
            let is_data =
                |text: &str| text.is_empty() || text == series || text.parse::<f64>().is_ok();
            for item in &painted {
                if language == Language::PseudoEnglish && !is_data(&item.text) {
                    assert!(
                        item.text.starts_with(pseudo::OPEN) && item.text.ends_with(pseudo::CLOSE),
                        "{tab:?}: {:?} did not go through the catalog (or is truncated)",
                        item.text
                    );
                } else {
                    assert!(
                        !item.text.contains(pseudo::OPEN),
                        "{tab:?}: {:?} in the pseudo-locale outside en-XA",
                        item.text
                    );
                }
                checked += 1;
            }
        }
        println!("tabs painted in {}: {checked} texts", language.tag());
    }

    /// Reruns [`each_tab_draws_without_changing_anything_in_the_process_language`]
    /// in a child process per language, with `STOKESFORGE_LANG` set: English,
    /// then the pseudo-locale. The child must succeed **and** say that it
    /// painted in the requested language (witness: a child that ran nothing,
    /// or in another language, would not write it).
    #[test]
    fn each_tab_draws_in_english_and_in_the_pseudo_locale() {
        let executable = std::env::current_exe().unwrap();
        let module = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest);
        let name =
            format!("{module}::each_tab_draws_without_changing_anything_in_the_process_language");
        for language in [Language::English, Language::PseudoEnglish] {
            let output = std::process::Command::new(&executable)
                .args([
                    name.as_str(),
                    "--exact",
                    "--ignored",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(LANGUAGE_VARIABLE, language.tag())
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "{}:\n{stdout}\n{stderr}",
                language.tag()
            );
            assert!(
                stdout.contains(&format!("tabs painted in {}: ", language.tag())),
                "{}: the child did not paint in this language:\n{stdout}",
                language.tag()
            );
        }
    }

    // -- The tab strip and the axes tab -------------------------------------

    /// #686: every row of the tree opens its page, with its layer and its
    /// axis, and writes nothing. Witness: `selected_panel` not assigned on the
    /// pick.
    #[test]
    fn every_tree_row_opens_its_page_layer_and_axis_and_writes_nothing() {
        let mut harness = harness(|spec| {
            let mut second = PanelSpec::at(1, 0);
            second.series = first_panel(spec).series.clone();
            spec.panels.push(second);
        });
        harness.open(PlotSettingsTab::Graph, None);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        let history = harness.state.undo_label();
        let at = |harness: &Harness| {
            let settings = harness.state.plot_settings().unwrap();
            (
                settings.tab,
                harness.state.plot_edit().unwrap().selected_panel,
                settings.axis,
            )
        };
        for layer in [0, 1] {
            // The rows of the second layer are below the window: scroll the
            // tree, where they are then the last of their name.
            if layer == 1 {
                scroll_tree(&context, &mut harness.state, -1000.0);
            }
            let click_row = |harness: &mut Harness, label: &str| {
                let painted = paint_window(&context, &mut harness.state, Vec::new());
                let count = painted.iter().filter(|t| t.text == label).count();
                let nth = if layer == 0 { 0 } else { count - 1 };
                click_nth(&context, &mut harness.state, label, nth);
            };
            let name = tr!("object-manager-layer", index = (layer + 1));
            click_label(&context, &mut harness.state, &name);
            assert_eq!(at(&harness).0, PlotSettingsTab::PlotArea);
            assert_eq!(at(&harness).1, layer);
            for axis in [PlotAxis::Bottom, PlotAxis::Left] {
                click_row(&mut harness, &axis_row(axis));
                assert_eq!(at(&harness), (PlotSettingsTab::Axes, layer, axis));
            }
            for (tab, label) in [
                (
                    PlotSettingsTab::ReferenceLines,
                    tr!("plot-tab-reference-lines", "short"),
                ),
                (PlotSettingsTab::Legend, PlotSettingsTab::Legend.label()),
                (PlotSettingsTab::ColorBar, PlotSettingsTab::ColorBar.label()),
            ] {
                click_row(&mut harness, &label);
                assert_eq!((at(&harness).0, at(&harness).1), (tab, layer));
            }
        }
        for tab in [
            PlotSettingsTab::Theme,
            PlotSettingsTab::Size,
            PlotSettingsTab::Graph,
        ] {
            if tab == PlotSettingsTab::Size {
                scroll_tree(&context, &mut harness.state, 1000.0);
            }
            click_label(&context, &mut harness.state, &tab.label());
            assert_eq!(at(&harness).0, tab);
        }
        assert_eq!(harness.model(), original);
        assert_eq!(harness.state.undo_label(), history);
    }

    /// S-L9: the sub-tabs and the tree stay put while the axis page scrolls,
    /// on a screen too low for the page. Witness: the strip drawn inside the
    /// page's scroll area.
    #[test]
    fn the_sub_tabs_and_the_tree_do_not_scroll_with_the_page() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Labels);
        let context = stokesforge_ui_testkit::context();
        let paint = |harness: &mut Harness, events: Vec<egui::Event>| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 260.0),
                )),
                events,
                ..Default::default()
            };
            input.time = Some(context.input(|input| input.time) + 0.1);
            let mut output = context.run_ui(input, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            output.textures_delta.clear();
            texts(&output.shapes)
        };
        for _ in 0..3 {
            paint(&mut harness, Vec::new());
        }
        let before = paint(&mut harness, Vec::new());
        let row = tr!("plot-axes-show-tick-labels");
        let at = text_exact(&before, &row).center;
        paint(
            &mut harness,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    delta: egui::vec2(0.0, -2000.0),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        for _ in 0..3 {
            paint(&mut harness, Vec::new());
        }
        let after = paint(&mut harness, Vec::new());
        let strip = AxisSection::Scale.label();
        assert_eq!(
            nth_pos(&after, &strip, 0),
            nth_pos(&before, &strip, 0),
            "the sub-tabs moved"
        );
        assert_eq!(tree_anchor(&after), tree_anchor(&before), "the tree moved");
        assert!(
            after
                .iter()
                .find(|t| t.text == row)
                .is_none_or(|t| t.center.y < at.y),
            "the page did not scroll"
        );
    }

    /// #686: the fields column stays put from a sub-tab to another and from a
    /// scale to another. Witness: `form` in place of `form_fixed` on the axis
    /// pages.
    #[test]
    fn the_fields_column_stays_put_across_sub_tabs_and_scales() {
        let mut found = Vec::new();
        for scale in [
            stokesforge_plot::AxisScale::Linear,
            stokesforge_plot::AxisScale::Log,
            stokesforge_plot::AxisScale::OffsetReciprocal,
        ] {
            let mut harness = harness(|spec| {
                first_panel(spec).bottom.scale = scale;
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            let context = fresh_context();
            for section in [
                AxisSection::Axis,
                AxisSection::Scale,
                AxisSection::Ticks,
                AxisSection::Labels,
            ] {
                harness.show(section);
                paint_window(&context, &mut harness.state, Vec::new());
                let left = enabled_text_inputs(&context, &mut harness.state)
                    .iter()
                    .map(|(_, rect)| rect.min.x)
                    .fold(f32::INFINITY, f32::min);
                // A sub-tab may have no field (Ticks of a log scale).
                if left.is_finite() {
                    found.push(left);
                }
            }
        }
        assert!(
            found.iter().all(|x| (x - found[0]).abs() < 8.0),
            "{found:?}"
        );
    }

    /// #686: opening the window gives the focus to a field of the page, not to
    /// the tree, however many layers the tree lists.
    #[test]
    fn opening_with_four_layers_focuses_a_field_of_the_page() {
        let mut harness = harness(|spec| {
            for column in 1..4 {
                let mut layer = PanelSpec::at(0, column);
                layer.series = first_panel(spec).series.clone();
                spec.panels.push(layer);
            }
        });
        harness.open(PlotSettingsTab::Graph, None);
        let context = fresh_context();
        paint_window(&context, &mut harness.state, Vec::new());
        let focused = context
            .memory(|memory| memory.focused())
            .expect("a focused widget");
        assert!(
            enabled_text_inputs(&context, &mut harness.state)
                .iter()
                .any(|(id, _)| *id == focused.accesskit_id()),
            "the focus is not in a field"
        );
    }

    /// #686: ↓ moves the tree to the next row that can be chosen, skipping a
    /// greyed side, and Tab leaves the tree in one step. Witness: the rows made
    /// focusable again.
    #[test]
    fn the_arrows_move_through_the_tree_and_tab_leaves_it() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Right), |_| {});
        let context = stokesforge_ui_testkit::context();
        click_node(&context, &mut harness.state, 1, &axis_row(PlotAxis::Right));
        let tree = context.memory(|memory| memory.focused()).expect("the tree");
        let axis = |harness: &Harness| harness.state.plot_settings().unwrap().axis;
        one_frame(
            &context,
            &mut harness.state,
            vec![key(egui::Key::ArrowDown)],
        );
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(axis(&harness), PlotAxis::Top);
        one_frame(&context, &mut harness.state, vec![key(egui::Key::ArrowUp)]);
        paint_window(&context, &mut harness.state, Vec::new());
        // Bottom and Left of this layer are greyed: ↑ from Right goes past them.
        one_frame(&context, &mut harness.state, vec![key(egui::Key::ArrowUp)]);
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            harness.state.plot_settings().unwrap().tab,
            PlotSettingsTab::PlotArea
        );
        assert_eq!(context.memory(|memory| memory.focused()), Some(tree));
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Tab)]);
        paint_window(&context, &mut harness.state, Vec::new());
        assert_ne!(context.memory(|memory| memory.focused()), Some(tree));
    }

    /// A graph with the ordinary layer 1 and an overlaid layer 2 (#396) whose
    /// axes are `overlay`; the properties show layer `selected`.
    fn open_with_overlay(
        overlay: stokesforge_plot::OverlaySpec,
        selected: usize,
        axis: Option<PlotAxis>,
        adjust: impl FnOnce(&mut PlotSpec),
    ) -> Harness {
        let mut harness = harness(|spec| {
            let base = spec.panels.first().unwrap().clone();
            spec.panels.push(PanelSpec::overlay_on(&base, overlay));
            adjust(spec);
        });
        harness.open(PlotSettingsTab::Axes, axis);
        harness.state.plot_edit_mut().unwrap().selected_panel = selected;
        harness
    }

    /// Hovers the text `label` of the window and returns the texts painted
    /// with the bubble.
    fn hover_label(context: &egui::Context, state: &mut AppState, label: &str) -> Vec<Text> {
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let painted = paint_window(context, state, Vec::new());
        let pos = text_exact(&painted, label).center;
        paint_window(context, state, vec![egui::Event::PointerMoved(pos)]);
        paint_window(context, state, vec![egui::Event::PointerMoved(pos)])
    }

    /// #396: an overlaid layer shows the four tabs; Bottom and Left belong to
    /// the layer it covers, so they are greyed out, say why in their bubble,
    /// and a click on them does not leave the chosen side.
    #[test]
    fn the_tabs_of_an_overlaid_layer_are_four_and_the_covered_sides_are_greyed() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Right), |_| {});
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for axis in [
            PlotAxis::Bottom,
            PlotAxis::Left,
            PlotAxis::Right,
            PlotAxis::Top,
        ] {
            assert!(is_painted(&painted, &axis_row(axis)), "{axis:?}");
        }
        let reason = tr!(
            "disabled-axis-side-base-x",
            layer = 1,
            tab = PlotAxis::Top.label()
        );
        assert!(!is_painted(&painted, &reason), "witness: no bubble yet");
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let pos = layer_row(&context, &mut harness.state, 1, &axis_row(PlotAxis::Bottom));
        paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(pos)],
        );
        let hovered = paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(pos)],
        );
        assert!(is_painted(&hovered, &reason), "{reason:?}");
        click_node(&context, &mut harness.state, 1, &axis_row(PlotAxis::Bottom));
        assert_eq!(
            harness.state.plot_settings().unwrap().axis,
            PlotAxis::Right,
            "a greyed tab does not select"
        );
        click_node(&context, &mut harness.state, 1, &axis_row(PlotAxis::Top));
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Top);
    }

    /// #396: the Bottom tab being greyed on an overlaid layer, the page opens
    /// on the other side of the same axis, the Top tab.
    #[test]
    fn a_greyed_chosen_tab_falls_back_to_the_other_side_of_the_axis() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Left), |_| {});
        let context = stokesforge_ui_testkit::context();
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Right);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Top);
    }

    /// #396: the Top tab of an overlaid layer edits its X axis (the `bottom`
    /// field), never the `top` one; "Show axis" hides it and the layer keeps
    /// its own scale, hence its curves.
    #[test]
    fn the_top_tab_of_an_overlaid_layer_edits_its_x_axis() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        harness.show(AxisSection::Axis);
        let context = stokesforge_ui_testkit::context();
        let before = harness.draft();
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-axis"));
        let after = harness.draft();
        let layer = after.panels.get(1).unwrap();
        assert!(!layer.bottom.visible, "the X axis is hidden");
        assert_eq!(layer.top, before.panels.get(1).unwrap().top);
        assert_eq!(layer.overlay, Some(overlay), "its scale is kept");
        assert_eq!(harness.model(), after, "committed");
    }

    /// #396: "Own scale" is the layer's `x_top`; unticked, the scale fields and
    /// "Show axis" are greyed with the way out in their bubble.
    #[test]
    fn own_scale_unticked_greys_the_scale_fields_and_says_how_to_tick_it() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, &tr!("plot-axes-own-scale"));
        let layer = harness.draft().panels.get(1).unwrap().clone();
        assert_eq!(layer.overlay.map(|o| o.x_top), Some(false));
        assert_eq!(harness.model().panels.get(1), Some(&layer), "committed");
        harness.show(AxisSection::Axis);
        let reason = tr!("disabled-axis-own-scale-off");
        let hovered = hover_label(&context, &mut harness.state, &tr!("plot-axes-show-axis"));
        assert!(is_painted(&hovered, &reason), "{reason:?}");
        // Greyed: a click on Show axis changes nothing.
        let before = harness.draft();
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-axis"));
        assert_eq!(harness.draft(), before);
    }

    /// #782: with no tick mark drawn, the greyed "Tick color" says why.
    /// Witness: a greyed row with no bubble.
    #[test]
    fn the_greyed_tick_color_says_to_show_the_ticks_first() {
        let mut harness = harness(|spec| {
            let panel = spec.panels.get_mut(0).unwrap();
            panel.bottom.ticks = false;
            panel.bottom.minor_ticks = false;
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Ticks);
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, &tr!("common-advanced"));
        let reason = tr!("disabled-ticks-off");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &reason), "witness: no bubble yet");
        let hovered = hover_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-tick-mark-color"),
        );
        assert!(is_painted(&hovered, &reason), "{reason:?}");
    }

    /// #782: an overlaid layer without its own scale draws no grid along that
    /// axis: the box is greyed with the way out, on the axis page and on the
    /// layer page. Witness: a box that ticks and draws nothing.
    #[test]
    fn gridlines_are_greyed_on_an_axis_without_its_own_scale() {
        let overlay = stokesforge_plot::OverlaySpec::new(false, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        harness.show(AxisSection::Ticks);
        let context = stokesforge_ui_testkit::context();
        let reason = tr!("disabled-axis-own-scale-off");
        let label = tr!("plot-axes-show-gridlines");
        let before = harness.draft();
        click_label(&context, &mut harness.state, &label);
        assert_eq!(harness.draft(), before, "greyed on the axis page");
        let hovered = hover_label(&context, &mut harness.state, &label);
        assert!(is_painted(&hovered, &reason), "{reason:?}");

        // The layer page: the horizontal grid, of the Y scale the layer owns,
        // stays live; the vertical one is greyed.
        harness.open(PlotSettingsTab::PlotArea, None);
        let own = tr!("plot-area-gridlines-horizontal");
        let before = harness.draft();
        click_label(&context, &mut harness.state, &own);
        assert_ne!(harness.draft(), before, "its own scale: still live");
        let label = tr!("plot-area-gridlines-vertical");
        let before = harness.draft();
        click_label(&context, &mut harness.state, &label);
        assert_eq!(harness.draft(), before, "greyed on the layer page");
        let hovered = hover_label(&context, &mut harness.state, &label);
        assert!(is_painted(&hovered, &reason), "{reason:?}");
    }

    /// #396: the Top of the ordinary layer is greyed while an overlaid layer
    /// draws its X axis there; hiding that axis gives the tab back.
    #[test]
    fn the_top_of_the_covered_layer_is_greyed_while_an_overlay_draws_there() {
        let overlay = stokesforge_plot::OverlaySpec::new(true, false);
        let mut harness = open_with_overlay(overlay, 0, Some(PlotAxis::Top), |_| {});
        let context = stokesforge_ui_testkit::context();
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            harness.state.plot_settings().unwrap().axis,
            PlotAxis::Bottom,
            "Top is taken: the other side of the axis"
        );
        let reason = tr!(
            "disabled-axis-side-overlay-x",
            layer = 2,
            tab = PlotAxis::Top.label()
        );
        let hovered = hover_nth(&context, &mut harness.state, &axis_row(PlotAxis::Top), 0);
        assert!(is_painted(&hovered, &reason), "{reason:?}");
        // The overlay hides its axis: the Top tab is selectable again.
        harness
            .state
            .plot_edit_mut()
            .unwrap()
            .spec
            .panels
            .get_mut(1)
            .unwrap()
            .bottom
            .visible = false;
        click_node(&context, &mut harness.state, 0, &axis_row(PlotAxis::Top));
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Top);
    }

    /// #665: an active axis lists its reference lines; a mirror axis has no
    /// list. Witness: the section drawn by `mirror_axis_editor`, or missing
    /// from `axis_editor`.
    #[test]
    fn reference_lines_are_on_the_active_axes_and_never_on_a_mirror() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::ReferenceLines, None);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let add = tr!("plot-axes-reference-add");
        // Bottom and Left have their own settings; the mirrors have none.
        assert_eq!(painted.iter().filter(|t| t.text == add).count(), 2);
    }

    /// #665: "Add Line" appends a line at 0 and commits it; Remove takes it
    /// out; both are undoable. Witness: the added value not 0.
    #[test]
    fn add_line_appends_zero_and_remove_takes_it_out() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::ReferenceLines, None);
        let context = stokesforge_ui_testkit::context();
        click_nth(
            &context,
            &mut harness.state,
            &tr!("plot-axes-reference-add"),
            1,
        );
        let lines = |spec: &PlotSpec| {
            spec.panels
                .first()
                .unwrap()
                .left
                .reference_lines
                .iter()
                .map(|line| line.value)
                .collect::<Vec<_>>()
        };
        assert_eq!(lines(&harness.draft()), vec![0.0]);
        assert_eq!(lines(&harness.model()), vec![0.0], "committed");
        assert!(harness
            .model()
            .panels
            .first()
            .unwrap()
            .bottom
            .reference_lines
            .is_empty());
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-reference-remove"),
        );
        assert!(lines(&harness.draft()).is_empty());
        assert!(lines(&harness.model()).is_empty());
        click_nth(
            &context,
            &mut harness.state,
            &tr!("plot-axes-reference-add"),
            1,
        );
        harness.state.close_plot_settings();
        assert_eq!(lines(&harness.model()), vec![0.0]);
        harness.state.dispatch(Action::Undo);
        assert!(lines(&harness.model()).is_empty(), "Ctrl+Z restores");
    }

    /// #686: a dash picked on the second line changes that line only, and one
    /// undo restores it. Witness: the rows sharing one dash.
    #[test]
    fn a_dash_belongs_to_one_reference_line() {
        use stokesforge_plot::LineStyle;
        let mut harness = harness(|spec| {
            first_panel(spec).bottom.reference_lines = vec![
                stokesforge_plot::ReferenceLine::new(10.0),
                stokesforge_plot::ReferenceLine::new(20.0),
            ];
        });
        harness.open(PlotSettingsTab::ReferenceLines, None);
        let context = stokesforge_ui_testkit::context();
        scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        click_nth(
            &context,
            &mut harness.state,
            &tr!("plot-line-style-dashed"),
            1,
        );
        let styles = |spec: &PlotSpec| {
            spec.panels
                .first()
                .unwrap()
                .bottom
                .reference_lines
                .iter()
                .map(|line| line.style)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            styles(&harness.model()),
            vec![LineStyle::Solid, LineStyle::Dash]
        );
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(
            styles(&harness.model()),
            vec![LineStyle::Solid, LineStyle::Solid]
        );
    }

    /// The centres of the filled squares of `side` and `fill`, top to bottom.
    fn squares(
        context: &egui::Context,
        state: &mut AppState,
        side: f32,
        fill: egui::Color32,
    ) -> Vec<egui::Pos2> {
        paint_window(context, state, Vec::new());
        let mut found: Vec<egui::Pos2> = image(context, Vec::new(), |ui| {
            run_window(ui.ctx(), state, &mut None)
        })
        .iter()
        .filter_map(|shape| match &shape.shape {
            // A square centred on a fraction of a point is not exactly `side`.
            egui::Shape::Rect(r)
                if (r.rect.size() - egui::Vec2::splat(side)).length() < 0.01 && r.fill == fill =>
            {
                Some(r.rect.center())
            }
            _ => None,
        })
        .collect();
        found.sort_by(|a, b| a.y.total_cmp(&b.y));
        found
    }

    /// #686: a colour picked on the second line changes that line only, and
    /// one undo restores it. Witness: the line index dropped from the salt of
    /// the colour button.
    #[test]
    fn a_colour_belongs_to_one_reference_line() {
        let mut harness = harness(|spec| {
            first_panel(spec).bottom.reference_lines = vec![
                stokesforge_plot::ReferenceLine::new(10.0),
                stokesforge_plot::ReferenceLine::new(20.0),
            ];
        });
        harness.open(PlotSettingsTab::ReferenceLines, None);
        let context = stokesforge_ui_testkit::context();
        scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let click_at = |state: &mut AppState, pos| {
            click(&context, pos, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), state, &mut None)
            });
        };
        // The automatic buttons: a white square each.
        let buttons = squares(&context, &mut harness.state, 12.0, egui::Color32::WHITE);
        assert_eq!(buttons.len(), 2, "one button per line");
        click_at(&mut harness.state, buttons[1]);
        let hex = stokesforge_plot::CURVE_PALETTES[0].colors[3];
        let [r, g, b, _] = stokesforge_widgets::color_picker::parse_hex(hex).unwrap();
        let swatch = squares(
            &context,
            &mut harness.state,
            18.0,
            egui::Color32::from_rgb(r, g, b),
        );
        click_at(&mut harness.state, swatch[0]);
        paint_window(&context, &mut harness.state, Vec::new());
        let colors = |spec: &PlotSpec| {
            spec.panels
                .first()
                .unwrap()
                .bottom
                .reference_lines
                .iter()
                .map(|line| line.color.to_lowercase())
                .collect::<Vec<_>>()
        };
        let auto = colors(&harness.model())[0].clone();
        assert_eq!(
            colors(&harness.model()),
            vec![auto.clone(), hex.to_lowercase()]
        );
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(colors(&harness.model()), vec![auto.clone(), auto]);
    }

    /// #665: a value the scale cannot place stays in the list, greyed, with
    /// the reason on hover; a value it holds is not. Witness: the greying
    /// dropped, or the row removed with the scale.
    #[test]
    fn a_line_off_the_scale_stays_listed_greyed_with_its_reason() {
        let mut harness = harness(|spec| {
            let bottom = &mut first_panel(spec).bottom;
            bottom.scale = stokesforge_plot::AxisScale::Log;
            bottom.auto_range = false;
            bottom.range_min = Some(1.0);
            bottom.range_max = Some(1000.0);
            bottom.reference_lines = vec![
                stokesforge_plot::ReferenceLine::new(10.0),
                stokesforge_plot::ReferenceLine::new(0.0),
            ];
        });
        harness.open(PlotSettingsTab::ReferenceLines, None);
        let context = stokesforge_ui_testkit::context();
        scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let on = text_exact(&painted, &tr!("plot-axes-reference-line", number = 1));
        let off = text_exact(&painted, &tr!("plot-axes-reference-line", number = 2));
        assert_ne!(on.color, off.color, "the off-scale row is greyed");
        let reason = tr!("disabled-reference-line-off-scale");
        let hovered = hover_label(&context, &mut harness.state, "0");
        assert!(is_painted(&hovered, &reason), "{reason:?}");
        let hovered = hover_label(&context, &mut harness.state, "10");
        assert!(!is_painted(&hovered, &reason), "10 is on the scale");
        assert_eq!(
            harness
                .draft()
                .panels
                .first()
                .unwrap()
                .bottom
                .reference_lines
                .len(),
            2,
            "still listed"
        );
    }

    /// The axes page fills the height of the window: its scroll area is not
    /// squeezed to one row by the row that holds the strip.
    #[test]
    fn the_axes_page_fills_the_height_of_the_window() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Labels);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let scale = text_exact(&painted, &tr!("plot-axes-show-tick-labels"))
            .center
            .y;
        let row = text_exact(&painted, &tr!("plot-axes-label-notation"))
            .center
            .y;
        assert!(row > scale + 80.0, "several rows are laid out");
    }

    /// #545: every text size of a graph is set in Graph Properties, in the tab
    /// where its text is: the graph title size on General, the layer title size
    /// on Plot Area, the axis title and tick label sizes on each Axes side
    /// (none for a mirror, which follows the opposite axis). Each reads
    /// « Auto (N) » with the size drawn, scale included. Witness: a row
    /// missing from its tab, or the hint ignoring the scale.
    #[test]
    fn every_text_size_has_its_row_in_its_tab_and_auto_shows_the_drawn_size() {
        let mut harness = harness(|spec| spec.text_scale = Some(1.5));
        let context = stokesforge_ui_testkit::context();
        let rows = [
            (
                PlotSettingsTab::Graph,
                None,
                tr!("plot-title-size"),
                "36 (auto)",
            ),
            (
                PlotSettingsTab::PlotArea,
                None,
                tr!("plot-layer-title-size"),
                "24 (auto)",
            ),
            (
                PlotSettingsTab::Axes,
                Some(PlotAxis::Left),
                tr!("plot-axes-title-size"),
                "24 (auto)",
            ),
            (
                PlotSettingsTab::Axes,
                Some(PlotAxis::Left),
                tr!("plot-axes-tick-label-size"),
                "21 (auto)",
            ),
            (
                PlotSettingsTab::Legend,
                None,
                tr!("plot-text-size"),
                "21 (auto)",
            ),
        ];
        for (tab, axis, label, hint) in rows {
            harness.open(tab, axis);
            if tab == PlotSettingsTab::Axes {
                harness.show(if label == tr!("plot-axes-title-size") {
                    AxisSection::Axis
                } else {
                    AxisSection::Labels
                });
            }
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(is_painted(&painted, &label), "{tab:?}: row {label:?}");
            let field = in_the_row(&painted, &label, hint);
            assert!(!field.text.is_empty());
        }
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
        harness.show(AxisSection::Labels);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &tr!("plot-axes-tick-label-size")));
    }

    /// #545: a size typed in a field is drawn at exactly that size, even under
    /// a 150 % scale, and the field then shows what was typed.
    #[test]
    fn a_typed_axis_title_size_is_kept_under_a_scale_and_shown_as_typed() {
        let mut harness = harness(|spec| spec.text_scale = Some(1.5));
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Left));
        harness.show(AxisSection::Axis);
        let context = stokesforge_ui_testkit::context();
        type_into(&context, &mut harness, "24 (auto)", "10");
        let model = harness.model();
        let axis = &model.panels[0].left;
        assert_eq!(axis.title_font.size, Some(10.0));
        // Drawn at 10, not 15.
        assert_eq!(
            axis.title_font
                .resolved_size(model.graph_text(), stokesforge_render_egui::AXIS_DESC_SIZE),
            10.0
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let label = tr!("plot-axes-title-size");
        let field = in_the_row(&painted, &label, "10");
        assert_eq!(field.text, "10");
        assert!(!is_painted(&painted, "24 (auto)"));
        assert!(!is_painted(&painted, "15"));
    }

    // -- One question per sub-tab (#776) --------------------------------------

    /// The row labels of the axis pages painted, top to bottom.
    fn axis_rows(painted: &[Text]) -> Vec<String> {
        let known = [
            tr!("plot-axes-show-axis"),
            tr!("plot-axes-color"),
            tr!("plot-axes-title"),
            tr!("plot-title-color"),
            tr!("plot-axes-title-size"),
            tr!("plot-axes-show-mirror"),
            tr!("plot-axes-top-unit"),
            tr!("plot-axes-top-title"),
            tr!("plot-axes-own-scale"),
            tr!("plot-axes-scale"),
            tr!("plot-axes-from"),
            tr!("plot-axes-show-ticks"),
            tr!("plot-axes-tick-direction"),
            tr!("plot-axes-show-minor-ticks"),
            tr!("plot-axes-minor-tick-count"),
            tr!("plot-axes-show-gridlines"),
            tr!("common-advanced"),
            tr!("plot-axes-show-tick-labels"),
            tr!("plot-axes-tick-label-size"),
            tr!("plot-axes-label-every"),
            tr!("plot-axes-label-factor"),
            tr!("plot-axes-label-notation"),
            tr!("plot-axes-label-digits"),
            tr!("plot-axes-decimal-comma"),
        ];
        let mut rows: Vec<&Text> = painted.iter().filter(|t| known.contains(&t.text)).collect();
        rows.sort_by(|a, b| a.center.y.total_cmp(&b.center.y));
        rows.into_iter().map(|t| t.text.clone()).collect()
    }

    /// #776: each sub-tab of the Bottom axis holds exactly its rows, in order.
    /// Witness: the gridlines left in Labels, or drawn after Advanced.
    #[test]
    fn each_sub_tab_of_an_axis_holds_its_rows_in_order() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        let pages = [
            (
                AxisSection::Axis,
                vec![
                    tr!("plot-axes-show-axis"),
                    tr!("plot-axes-color"),
                    tr!("plot-axes-title"),
                    tr!("plot-title-color"),
                    tr!("plot-axes-title-size"),
                ],
            ),
            (
                AxisSection::Scale,
                vec![tr!("plot-axes-scale"), tr!("plot-axes-from")],
            ),
            (
                AxisSection::Ticks,
                vec![
                    tr!("plot-axes-show-ticks"),
                    tr!("plot-axes-tick-direction"),
                    tr!("plot-axes-show-minor-ticks"),
                    tr!("plot-axes-minor-tick-count"),
                    tr!("plot-axes-show-gridlines"),
                    tr!("common-advanced"),
                ],
            ),
            (
                AxisSection::Labels,
                vec![
                    tr!("plot-axes-show-tick-labels"),
                    tr!("plot-axes-tick-label-size"),
                    tr!("plot-axes-label-every"),
                    tr!("plot-axes-label-factor"),
                    tr!("plot-axes-label-notation"),
                    tr!("plot-axes-label-digits"),
                    tr!("plot-axes-decimal-comma"),
                ],
            ),
        ];
        for (section, rows) in pages {
            harness.show(section);
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(axis_rows(&painted), rows, "{section:?}");
        }
    }

    /// #776: Axis color (on Axis) and Show gridlines (on Ticks) write their own
    /// field, one undo step each. Witness: the row bound to another field.
    #[test]
    fn the_moved_rows_commit_their_own_field_in_one_undo_step() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        let original = harness.model();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Axis);
        let click_at = |state: &mut AppState, pos| {
            click(&context, pos, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), state, &mut None)
            });
        };
        // Automatic colors draw a white square: the axis color is the first.
        let buttons = squares(&context, &mut harness.state, 12.0, egui::Color32::WHITE);
        click_at(&mut harness.state, buttons[0]);
        // One of the text inks of the picker.
        let hex = "#8b1a1a";
        let [r, g, b, _] = stokesforge_widgets::color_picker::parse_hex(hex).unwrap();
        let swatch = squares(
            &context,
            &mut harness.state,
            18.0,
            egui::Color32::from_rgb(r, g, b),
        );
        click_at(&mut harness.state, swatch[0]);
        paint_window(&context, &mut harness.state, Vec::new());
        // The first commit of the window also writes the drawn ranges: only the
        // axis is compared, its ranges aside.
        let without_range = |spec: PlotSpec| {
            let mut axis = spec.panels[0].bottom.clone();
            (axis.auto_range, axis.range_min, axis.range_max) = (true, None, None);
            axis
        };
        let written = without_range(harness.model());
        assert_eq!(written.tick_color.to_lowercase(), hex.to_lowercase());
        let mut expected = without_range(original.clone());
        expected.tick_color = written.tick_color.clone();
        assert_eq!(written, expected, "nothing else moved");
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "one undo step");

        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Ticks);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let mut expected = without_range(original.clone());
        expected.grid = !expected.grid;
        assert_eq!(without_range(harness.model()), expected);
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "one undo step");
    }

    /// #776: a mirror side has Axis, Ticks and Labels; "Show mirror axis" and
    /// the note are on Axis, the unit on the Top's Axis only; the decimal comma
    /// stays on Labels. Witness: the box left at the head of every sub-tab.
    #[test]
    fn a_mirror_side_has_three_sub_tabs_and_its_box_on_axis_only() {
        let context = stokesforge_ui_testkit::context();
        for axis in [PlotAxis::Top, PlotAxis::Right] {
            let mut harness = harness(|_| {});
            harness.open(PlotSettingsTab::Axes, Some(axis));
            for section in [AxisSection::Axis, AxisSection::Ticks, AxisSection::Labels] {
                harness.show(section);
                let painted = paint_window(&context, &mut harness.state, Vec::new());
                let on_axis = section == AxisSection::Axis;
                for tab in [AxisSection::Axis, AxisSection::Ticks, AxisSection::Labels] {
                    assert!(is_painted(&painted, &tab.label()), "{axis:?} {tab:?}");
                }
                assert!(!is_painted(&painted, &AxisSection::Scale.label()));
                for (wanted, shown) in [
                    (tr!("plot-axes-show-mirror"), on_axis),
                    (tr!("plot-axes-top-unit"), on_axis && axis == PlotAxis::Top),
                    (
                        tr!("plot-axes-decimal-comma"),
                        section == AxisSection::Labels,
                    ),
                ] {
                    assert_eq!(
                        is_painted(&painted, &wanted),
                        shown,
                        "{axis:?} {section:?} {wanted:?}"
                    );
                }
            }
        }
    }

    /// #776: the box on Axis writes `mirror`, one undo step. Witness: the box
    /// bound to `visible`.
    #[test]
    fn the_mirror_box_on_the_axis_sub_tab_writes_the_mirror() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        let original = harness.model();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Right));
        harness.show(AxisSection::Axis);
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-mirror"));
        let mut expected = original.panels[0].right.clone();
        expected.mirror = !expected.mirror;
        assert_eq!(harness.model().panels[0].right, expected);
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "one undo step");
    }

    /// #776: with the mirror off, every row of Ticks and Labels says where the
    /// box is, and a click does nothing; the mirror off wins over the ticks
    /// off. Witness: the reason dropped from Label every, or the ticks-off
    /// reason first on Tick direction.
    #[test]
    fn a_mirror_off_greys_every_row_with_the_way_to_the_box() {
        let context = stokesforge_ui_testkit::context();
        let reason = tr!("disabled-mirror-off");
        let ticks = [
            (tr!("plot-axes-show-ticks"), tr!("plot-axes-show-ticks")),
            (tr!("plot-axes-tick-direction"), tr!("plot-axes-tick-in")),
            (
                tr!("plot-axes-show-minor-ticks"),
                tr!("plot-axes-show-minor-ticks"),
            ),
            (
                tr!("plot-axes-minor-tick-count"),
                tr!("plot-axes-minor-tick-count", "auto"),
            ),
        ];
        let labels = [
            (
                tr!("plot-axes-show-tick-labels"),
                tr!("plot-axes-show-tick-labels"),
            ),
            (tr!("plot-axes-label-every"), "1".to_string()),
        ];
        for ticks_on in [true, false] {
            let mut harness = harness(move |spec| first_panel(spec).right.ticks = ticks_on);
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Right));
            for (section, rows) in [
                (AxisSection::Ticks, &ticks[..]),
                (AxisSection::Labels, &labels[..]),
            ] {
                harness.show(section);
                for (row, widget) in rows {
                    let painted = paint_window(&context, &mut harness.state, Vec::new());
                    let at = in_the_row(&painted, row, widget).center;
                    context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
                    // Away first: the tooltip of the row above closes.
                    paint_window(
                        &context,
                        &mut harness.state,
                        vec![egui::Event::PointerMoved(egui::Pos2::ZERO)],
                    );
                    paint_window(
                        &context,
                        &mut harness.state,
                        vec![egui::Event::PointerMoved(at)],
                    );
                    let hovered = paint_window(
                        &context,
                        &mut harness.state,
                        vec![egui::Event::PointerMoved(at)],
                    );
                    assert!(is_painted(&hovered, &reason), "{row:?} ({ticks_on})");
                    let before = harness.draft();
                    click(&context, at, egui::PointerButton::Primary, |ui| {
                        run_window(ui.ctx(), &mut harness.state, &mut None)
                    });
                    paint_window(&context, &mut harness.state, Vec::new());
                    assert_eq!(harness.draft(), before, "{row:?}: greyed");
                }
            }
        }
        // Mirror on, labels off: Label every says why.
        let mut harness = harness(|spec| {
            let right = &mut first_panel(spec).right;
            right.mirror = true;
            right.tick_labels = false;
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Right));
        harness.show(AxisSection::Labels);
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let at = in_the_row(&painted, &tr!("plot-axes-label-every"), "1").center;
        paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(at)],
        );
        let hovered = paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(at)],
        );
        assert!(is_painted(&hovered, &tr!("disabled-tick-labels-off")));
    }

    /// #776: the greyed minor tick count says what to fix: the minor ticks,
    /// or the mirror first when it is off too. Witness: the reason of
    /// `minor_ticks_rows` passed to the row unchanged.
    #[test]
    fn a_greyed_minor_tick_count_says_which_box_is_off() {
        let context = stokesforge_ui_testkit::context();
        for (axis, mirror, reason) in [
            (PlotAxis::Bottom, false, tr!("disabled-minor-ticks-off")),
            (PlotAxis::Right, true, tr!("disabled-minor-ticks-off")),
            (PlotAxis::Right, false, tr!("disabled-mirror-off")),
        ] {
            let mut harness = harness(move |spec| {
                let panel = first_panel(spec);
                panel.bottom.minor_ticks = false;
                panel.right.minor_ticks = false;
                panel.right.mirror = mirror;
            });
            harness.open(PlotSettingsTab::Axes, Some(axis));
            harness.show(AxisSection::Ticks);
            context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
            // Away first: the tooltip of the case above closes.
            paint_window(
                &context,
                &mut harness.state,
                vec![egui::Event::PointerMoved(egui::Pos2::ZERO)],
            );
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            let at = in_the_row(
                &painted,
                &tr!("plot-axes-minor-tick-count"),
                &tr!("plot-axes-minor-tick-count", "auto"),
            )
            .center;
            paint_window(
                &context,
                &mut harness.state,
                vec![egui::Event::PointerMoved(at)],
            );
            let hovered = paint_window(
                &context,
                &mut harness.state,
                vec![egui::Event::PointerMoved(at)],
            );
            assert!(is_painted(&hovered, &reason), "{axis:?} mirror {mirror}");
        }
    }

    /// #776: a mirror opened while Scale is the choice shows Axis, and the
    /// choice is kept for the next axis. Witness: the fallback written into
    /// the choice.
    #[test]
    fn a_mirror_shows_axis_instead_of_scale_without_forgetting_scale() {
        let context = stokesforge_ui_testkit::context();
        for mirror in [true, false] {
            let mut harness = harness(move |spec| first_panel(spec).top.mirror = mirror);
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(is_painted(&painted, &tr!("plot-axes-show-mirror")));
            let painted = click_label(&context, &mut harness.state, &axis_row(PlotAxis::Left));
            assert!(is_painted(&painted, &tr!("plot-axes-scale")), "{mirror}");
        }
    }

    /// #776: the sub-tab stays from an ordinary axis to a mirror one.
    /// Witness: the choice reset on a mirror side.
    #[test]
    fn the_axis_sub_tab_stays_from_bottom_to_right() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Axis);
        let painted = click_label(&context, &mut harness.state, &axis_row(PlotAxis::Right));
        assert!(is_painted(&painted, &tr!("plot-axes-show-mirror")));
        assert_eq!(
            harness.state.plot_settings().unwrap().section,
            AxisSection::Axis
        );
    }

    /// #776: the Top and Right of an overlaid layer are ordinary axes, with
    /// four sub-tabs and no mirror box.
    #[test]
    fn an_overlaid_layers_own_axes_have_four_sub_tabs_and_no_mirror_box() {
        let context = stokesforge_ui_testkit::context();
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        for axis in [PlotAxis::Top, PlotAxis::Right] {
            let mut harness = open_with_overlay(overlay, 1, Some(axis), |_| {});
            harness.show(AxisSection::Axis);
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            for tab in [
                AxisSection::Axis,
                AxisSection::Scale,
                AxisSection::Ticks,
                AxisSection::Labels,
            ] {
                assert!(is_painted(&painted, &tab.label()), "{axis:?} {tab:?}");
            }
            assert!(!is_painted(&painted, &tr!("plot-axes-show-mirror")));
        }
    }

    /// #176: a mirror axis offers neither title nor color; its Labels sub-tab
    /// keeps only the tick label rows, the box that shows it being on Axis
    /// (#776).
    #[test]
    fn the_tab_of_a_mirror_axis_offers_only_display() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
        harness.show(AxisSection::Labels);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &tr!("plot-axes-show-mirror")));
        assert!(is_painted(&painted, &tr!("plot-axes-show-tick-labels")));
        assert!(!is_painted(&painted, &tr!("plot-axes-title")));
        assert!(!is_painted(&painted, &tr!("plot-axes-color")));

        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Axis);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-axes-title")));
        assert!(!is_painted(&painted, &tr!("plot-axes-show-mirror")));
    }

    /// #689: a derived top axis offers Notation and Significant digits (its
    /// numbers are its own); a plain top mirror, which repeats the bottom,
    /// does not. Witness: the rows drawn for every top mirror, or left out of
    /// `mirror_axis_editor`.
    #[test]
    fn a_derived_top_axis_offers_its_own_notation_and_digits() {
        let context = stokesforge_ui_testkit::context();
        let rows = |derived: Option<stokesforge_plot::AxisDerivation>| {
            let mut harness = harness(|spec| {
                let top = &mut first_panel(spec).top;
                top.mirror = true;
                top.derived = derived;
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
            harness.show(AxisSection::Labels);
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            (
                is_painted(&painted, &tr!("plot-axes-label-notation")),
                is_painted(&painted, &tr!("plot-axes-label-digits")),
            )
        };
        assert_eq!(
            rows(Some(stokesforge_plot::AxisDerivation::NmToWavenumber)),
            (true, true)
        );
        assert_eq!(rows(None), (false, false));
    }

    /// #657: the Unit list and the title of the derived top axis sit on the
    /// Axis sub-tab of the Top axis of an ordinary layer, the list commits the
    /// preset, and an overlaid layer's own Top tab has neither. Witness: the
    /// rows drawn for every axis, or left out of `mirror_axis_editor`.
    #[test]
    fn the_top_axis_of_an_ordinary_layer_offers_a_derived_unit() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| first_panel(spec).top.mirror = true);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
        harness.show(AxisSection::Axis);
        let painted = scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(is_painted(&painted, &tr!("plot-axes-top-unit")));
        assert!(is_painted(&painted, &tr!("plot-axes-top-title")));
        // The list opens on its current entry, then the preset is picked.
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-top-unit-same"),
        );
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-top-unit-nm-to-wavenumber"),
        );
        assert_eq!(
            harness.model().panels[0].top.derived,
            Some(stokesforge_plot::AxisDerivation::NmToWavenumber)
        );
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-top-unit-nm-to-wavenumber"),
        );
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-top-unit-same"),
        );
        assert_eq!(harness.model().panels[0].top.derived, None);

        // An overlaid layer's own Top tab: an axis of its own, no derived unit.
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        let painted = scroll_down(&context, &mut harness.state, &tr!("plot-axes-scale"));
        assert!(!is_painted(&painted, &tr!("plot-axes-top-unit")));
        assert!(!is_painted(&painted, &tr!("plot-axes-top-title")));
    }

    /// #657: the top axis title is greyed while no unit is chosen (it is only
    /// drawn with one), and editable once a unit is set. Witness: the field
    /// enabled whatever the unit.
    #[test]
    fn the_top_axis_title_is_greyed_until_a_unit_is_chosen() {
        let run = |derived: Option<stokesforge_plot::AxisDerivation>| {
            let context = stokesforge_ui_testkit::context();
            let mut harness = harness(move |spec| {
                let top = &mut first_panel(spec).top;
                top.mirror = true;
                top.label = "WN".into();
                top.derived = derived;
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
            harness.show(AxisSection::Axis);
            let _ = scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
            type_into(&context, &mut harness, "WN", "X");
            harness.model().panels[0].top.label.clone()
        };
        assert_eq!(run(None), "WN", "greyed: nothing typed");
        assert_eq!(run(Some(stokesforge_plot::AxisDerivation::NmToEv)), "WXN");
    }

    /// #344: the page of an axis no longer has "Reverse axis" or "Auto range"
    /// (the direction is read from the From / To order, the Auto button gives back to the data),
    /// nor "Closed Frame"; it has a "Ticks" section whose
    /// "Advanced" block is closed, then opened on click (and closed again).
    #[test]
    fn an_axis_page_has_its_ticks_and_a_folded_advanced_block() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Ticks);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for removed in ["Reverse axis", "Auto range", "Closed Frame"] {
            assert!(
                !is_painted(&painted, removed),
                "{removed:?} no longer exists"
            );
        }
        let painted = scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        assert!(is_painted(&painted, &tr!("plot-axes-show-ticks")));
        assert!(is_painted(&painted, &tr!("plot-axes-show-minor-ticks")));
        assert!(is_painted(&painted, &tr!("common-advanced")));
        let advanced_labels = [
            tr!("plot-axes-tick-length"),
            tr!("plot-axes-minor-tick-length"),
            tr!("plot-axes-tick-width"),
            tr!("plot-axes-tick-mark-color"),
        ];
        for label in &advanced_labels {
            assert!(!is_painted(&painted, label), "{label:?}: closed by default");
        }
        let click_advanced = |harness: &mut Harness| {
            let pos = text_exact(
                &scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks")),
                &tr!("common-advanced"),
            )
            .center;
            click(&context, pos, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            scroll_down(&context, &mut harness.state, &tr!("plot-axes-show-ticks"))
        };
        let painted = click_advanced(&mut harness);
        for label in &advanced_labels {
            assert!(is_painted(&painted, label), "{label:?}: opened on click");
        }
        assert_eq!(harness.model(), harness.draft(), "opening changes nothing");
        let painted = click_advanced(&mut harness);
        assert!(
            !is_painted(&painted, &advanced_labels[0]),
            "second click: closed again"
        );
    }

    /// #344: the "Advanced" block opens exactly once on a click on the
    /// arrow or in the space between the arrow and the title (a single
    /// clickable area: an arrow that toggled by itself, in addition to the title,
    /// would open it then close it in the same pass).
    #[test]
    fn a_click_on_the_advanced_block_arrow_opens_it_once() {
        for offset in [10.0, 2.0] {
            let mut harness = harness(|_| {});
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            harness.show(AxisSection::Ticks);
            let context = stokesforge_ui_testkit::context();
            let title = text_exact(
                &scroll_down(
                    &context,
                    &mut harness.state,
                    &tr!("plot-axes-show-gridlines"),
                ),
                &tr!("common-advanced"),
            )
            .center;
            let width = context.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(
                        tr!("common-advanced"),
                        egui::FontId::proportional(14.0),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
            });
            // Left of the title's edge: the arrow, then the space that separates them.
            let point = egui::pos2(title.x - width / 2.0 - offset, title.y);
            click(&context, point, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            let painted = scroll_down(
                &context,
                &mut harness.state,
                &tr!("plot-axes-show-gridlines"),
            );
            assert!(
                is_painted(&painted, &tr!("plot-axes-tick-length")),
                "opened at {offset} px from the title"
            );
        }
    }

    /// Publishes the bounds that the draw would have kept for the bottom axis.
    fn publish_bottom_bounds(context: &egui::Context, harness: &Harness, bounds: (f64, f64)) {
        super::super::graph_window::set_published_axis_bounds(
            context,
            harness.graph,
            vec![PanelBounds {
                index: 0,
                bottom: Some(bounds),
                ..Default::default()
            }],
        );
    }

    /// Types `typed` into the numeric field that displays `value`, commits on
    /// Enter.
    fn type_into(context: &egui::Context, harness: &mut Harness, value: &str, typed: &str) {
        focus_field(context, &mut harness.state, value);
        one_frame(
            context,
            &mut harness.state,
            vec![egui::Event::Text(typed.into())],
        );
        one_frame(context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(context, &mut harness.state, Vec::new());
    }

    /// How a typed field is left without Enter.
    #[derive(Clone, Copy, Debug)]
    enum Leave {
        Tab,
        EmptyArea,
    }

    /// Types `typed` into the numeric field that displays `value`, then leaves
    /// it as `leave` says (#655), and lets two more frames pass. With
    /// `redo`, the frame that leaves is drawn twice (egui's `request_discard`:
    /// a form whose labels column changes width, the first focus walk of a
    /// dialog), as the real window often does.
    fn type_and_leave(
        context: &egui::Context,
        harness: &mut Harness,
        value: &str,
        typed: &str,
        leave: Leave,
        redo: bool,
    ) {
        let draw = |ui: &mut egui::Ui, state: &mut AppState| {
            run_window(ui.ctx(), state, &mut None);
            if redo && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("test: a second pass");
            }
        };
        focus_field(context, &mut harness.state, value);
        one_frame(
            context,
            &mut harness.state,
            vec![egui::Event::Text(typed.into())],
        );
        match leave {
            Leave::Tab => {
                image(context, vec![key(egui::Key::Tab)], |ui| {
                    draw(ui, &mut harness.state)
                });
            }
            Leave::EmptyArea => {
                let painted = paint_window(context, &mut harness.state, Vec::new());
                // Under the From row, in the labels column: holds no field.
                let at =
                    text_exact(&painted, &tr!("plot-axes-from")).center + egui::vec2(-20.0, 60.0);
                click(context, at, egui::PointerButton::Primary, |ui| {
                    draw(ui, &mut harness.state)
                });
            }
        }
        one_frame(context, &mut harness.state, Vec::new());
        one_frame(context, &mut harness.state, Vec::new());
    }

    /// #426: the plot area rows moved into the Advanced block of
    /// General (closed by default): opens it with a click on its title.
    fn open_advanced(context: &egui::Context, harness: &mut Harness) {
        scroll_page(context, harness, -1000.0);
        let painted = paint_window(context, &mut harness.state, Vec::new());
        let pos = text_exact(&painted, &tr!("common-advanced")).center;
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        scroll_page(context, harness, -1000.0);
    }

    /// Scrolls the General page back to its top (the Size section).
    fn scroll_to_top(context: &egui::Context, harness: &mut Harness) {
        scroll_page(context, harness, 1000.0);
    }

    /// The wheel over the page of General (below its tab strip: the bottom
    /// row of the window holds OK and Cancel).
    fn scroll_tree(context: &egui::Context, state: &mut AppState, delta: f32) {
        let painted = paint_window(context, state, Vec::new());
        // The last axis row in view gives the column of the tree.
        let rows = [
            PlotAxis::Bottom,
            PlotAxis::Left,
            PlotAxis::Right,
            PlotAxis::Top,
        ]
        .map(axis_row);
        let pos = egui::pos2(
            painted
                .iter()
                .find(|t| rows.contains(&t.text))
                .unwrap()
                .center
                .x,
            text_exact(&painted, &tr!("dialog-ok")).center.y - 120.0,
        );
        paint_window(
            context,
            state,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    delta: egui::vec2(0.0, delta),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        for _ in 0..3 {
            paint_window(context, state, Vec::new());
        }
    }

    fn scroll_page(context: &egui::Context, harness: &mut Harness, delta: f32) {
        let painted = paint_window(context, &mut harness.state, Vec::new());
        let pos = tree_anchor(&painted) + egui::vec2(260.0, 80.0);
        paint_window(
            context,
            &mut harness.state,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    delta: egui::vec2(0.0, delta),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
    }

    /// #426: General › Size shows the Figure size first, then the Layer
    /// placement; the plot area rows are absent until the Advanced block opens,
    /// and "When axes are added" sits below them. Witness: the rows back in Size.
    #[test]
    fn the_figure_size_comes_first_and_the_plot_area_waits_in_advanced() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
        });
        harness.open(PlotSettingsTab::Size, None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let width = tr!("plot-size-width", unit = "cm");
        let height = tr!("plot-size-height", unit = "cm");
        assert!(
            !is_painted(&painted, &width),
            "plot area width before Advanced"
        );
        assert!(
            !is_painted(&painted, &height),
            "plot area height before Advanced"
        );
        assert!(!is_painted(&painted, &tr!("plot-figure-size")));
        let y = |painted: &[Text], label: String| text_exact(painted, &label).center.y;
        let (section, total) = (
            y(&painted, tr!("plot-size")),
            y(&painted, tr!("plot-size-total", unit = "cm")),
        );
        let placement = y(&painted, tr!("plot-size-placement"));
        let advanced = y(&painted, tr!("common-advanced"));
        assert!(
            section < total && total < placement && placement < advanced,
            "order: {section} {total} {placement} {advanced}"
        );
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let (width_y, height_y, when_y) = (
            y(&painted, width),
            y(&painted, height),
            y(&painted, tr!("plot-figure-size")),
        );
        assert!(
            width_y < height_y && height_y < when_y,
            "Advanced order: {width_y} {height_y} {when_y}"
        );
    }

    /// #394: General › Size shows the plot area width, its height and the size
    /// of the graph in the unit of the Preferences (centimetres: a 392 x 284 pt
    /// plot area is 13.83 x 10.02, the 480 x 360 pt graph it makes with its two
    /// axes 16.93 x 12.7), and typing a width stores points and leaves the height alone, in
    /// the one step of the window.
    #[test]
    fn the_size_fields_show_the_unit_and_store_points() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
        });
        harness.open(PlotSettingsTab::Size, None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size"),
            tr!("plot-size-total", unit = "cm"),
            "16.93".to_owned(),
            "12.7".to_owned(),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        // #426: the plot area fields live in Advanced.
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size-width", unit = "cm"),
            tr!("plot-size-height", unit = "cm"),
            "13.8289".to_owned(),
            "10.0189".to_owned(),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        let history = harness.state.undo_label();

        type_into(&context, &mut harness, "13.8289", "10");
        let model = harness.model();
        assert!(
            (model.frame_widths[0] - 283.464_566_9).abs() < 1e-6,
            "{model:?}"
        );
        assert_eq!(model.frame_heights, [284.0]);
        // The window is one history entry, closed with it.
        harness.state.close_plot_settings();
        assert_ne!(harness.state.undo_label(), history, "an undoable entry");
    }

    /// #394: editing one size of a graph from an old file (no stored frame)
    /// first gives it the frames it is drawn with, so the other axis keeps its
    /// size.
    #[test]
    fn editing_a_size_of_a_legacy_graph_keeps_the_other_axis() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Size, None);
        assert!(harness.model().frame_widths.is_empty());
        open_advanced(&context, &mut harness);
        type_into(&context, &mut harness, "10.0189", "5");
        let model = harness.model();
        assert_eq!(model.frame_widths, [392.0], "drawn width stored as it was");
        assert!(
            (model.frame_heights[0] - 141.732_283).abs() < 1e-5,
            "{model:?}"
        );
    }

    // -- The font list (#554) ------------------------------------------------

    /// The first font shipped with the application: always listed, first of
    /// its group, whatever the machine.
    fn first_embedded_font() -> String {
        stokesforge_render_egui::available_families()
            .iter()
            .find(|family| family.embedded)
            .map(|family| family.name.clone())
            .expect("an embedded font")
    }

    type FontReader = fn(&PlotSpec) -> String;

    /// The two Properties pages that carry a font list, each with the way to
    /// read the font from the draft.
    fn font_pages() -> [(PlotSettingsTab, FontReader); 2] {
        [
            (PlotSettingsTab::Graph, |spec| spec.text_font.clone()),
            (PlotSettingsTab::Legend, |spec| {
                spec.panels[0].legend.font.family.clone()
            }),
        ]
    }

    /// #554: typing a name and Enter picks it; neither the Enter nor the
    /// Escape of the list closes Graph Properties, in General and in Legend.
    /// Witness: an Enter or an Escape left unconsumed closes the window.
    #[test]
    fn the_font_list_keeps_graph_properties_open_on_enter_and_escape() {
        let wanted = first_embedded_font();
        for (tab, read) in font_pages() {
            let mut harness = harness(|_| {});
            harness.open(tab, None);
            let context = stokesforge_ui_testkit::context();
            let default = tr!("format-font-default");
            focus_field(&context, &mut harness.state, &default);
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text(wanted.clone())],
            );
            one_frame(&context, &mut harness.state, Vec::new());
            // Escape: the list closes, the old name is back, the window stays.
            one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
            one_frame(&context, &mut harness.state, Vec::new());
            assert!(harness.state.plot_settings().is_some(), "{tab:?}: Esc");
            assert_eq!(read(&harness.draft()), "", "{tab:?}: nothing picked");
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(is_painted(&painted, &default), "{tab:?}: old name back");

            // Enter picks the first match; the window stays open.
            focus_field(&context, &mut harness.state, &default);
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text(wanted.clone())],
            );
            one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
            one_frame(&context, &mut harness.state, Vec::new());
            assert!(harness.state.plot_settings().is_some(), "{tab:?}: Enter");
            assert_eq!(read(&harness.draft()), wanted, "{tab:?}: picked");
        }
    }

    /// #554: a font pick is one history entry, in General and in Legend
    /// (the window is one entry, closed with it).
    #[test]
    fn a_font_pick_is_one_history_entry() {
        let wanted = first_embedded_font();
        for (tab, read) in font_pages() {
            let mut harness = harness(|_| {});
            harness.open(tab, None);
            let context = stokesforge_ui_testkit::context();
            focus_field(&context, &mut harness.state, &tr!("format-font-default"));
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text(wanted.clone())],
            );
            one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
            one_frame(&context, &mut harness.state, Vec::new());
            harness.state.close_plot_settings();
            assert_eq!(read(&harness.model()), wanted, "{tab:?}");
            harness.state.dispatch(Action::Undo);
            assert_eq!(read(&harness.model()), "", "{tab:?}: one Undo");
            assert!(harness.state.undo_label().is_none(), "{tab:?}: one entry");
        }
    }

    // -- Graph size: the total width and height (#407) ---------------------

    /// The size of the image of `spec` as the Graph size fields read it.
    fn image_size(spec: &PlotSpec) -> (f64, f64) {
        let size = stokesforge_app_state::frame_sizes::figure_layout(spec)
            .expect("layout")
            .size;
        (f64::from(size.0), f64::from(size.1))
    }

    /// `value` rounded to the decimals the unit shows (the rule of the field,
    /// written out here so that the test does not read the panel's own helper).
    fn round_to_unit(value: f64, unit: stokesforge_app_state::length_unit::LengthUnit) -> f64 {
        let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
        (value * scale).round() / scale
    }

    /// The smallest size, in the unit's decimals, that is not below `points`.
    fn round_up_in_unit(points: f64, unit: stokesforge_app_state::length_unit::LengthUnit) -> f64 {
        let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
        (unit.from_points(points) * scale - 1e-9).ceil() / scale
    }

    /// What a Graph size field shows for `points`, in centimetres.
    fn total_text(points: f64) -> String {
        let unit = stokesforge_app_state::length_unit::LengthUnit::Cm;
        format_value(
            round_to_unit(unit.from_points(points), unit),
            unit.decimals(),
        )
    }

    /// A graph with one 392 x 284 pt plot area: a 480 x 360 pt image.
    fn sized_harness() -> Harness {
        harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
        })
    }

    /// The smallest width the axes allow, from the fit itself.
    fn minimum_width(spec: &PlotSpec) -> f64 {
        let mut probe = spec.clone();
        stokesforge_app_state::frame_sizes::set_total_in_draft(
            stokesforge_core::Project::new("t").unwrap().tree(),
            &mut probe,
            stokesforge_render::pipeline::SizeAxis::Width,
            1.0,
            None,
        )
        .expect("a fit")
        .range
        .0
    }

    /// Clicks the lock beside the Graph size fields (the icon on their row).
    fn click_lock(context: &egui::Context, harness: &mut Harness) {
        egui_extras::install_image_loaders(context);
        let width = total_text(480.0);
        for _ in 0..8 {
            paint_window(context, &mut harness.state, Vec::new());
        }
        let row = text_exact(
            &paint_window(context, &mut harness.state, Vec::new()),
            &width,
        )
        .center
        .y;
        let output = image(context, Vec::new(), |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        // The row ends with the lock, then the "?" of its reminder.
        let lock = super::super::window_chrome::tests::find_icon_centers(&output)
            .into_iter()
            .filter(|center| (-8.0..40.0).contains(&(center.y - row)))
            .rev()
            .nth(1)
            .expect("the lock icon on the Graph size row");
        // The test window is narrow: the icon is half clipped, press its visible part.
        let lock = egui::pos2(lock.x - 4.0, lock.y);
        click(context, lock, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        paint_window(context, &mut harness.state, Vec::new());
    }

    /// #407: a width typed in Graph size resizes the plot areas in the same
    /// draft (the frame field follows) and is one step of undo. Witness: two
    /// commits per typed value (a second Ctrl+Z needed), or a frame field that
    /// keeps its old value.
    #[test]
    fn typing_a_graph_width_resizes_the_plot_areas_in_one_undo_step() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Size, None);
        let original = harness.model();
        type_into(&context, &mut harness, &total_text(480.0), "20");
        let model = harness.model();
        let (width, height) = image_size(&model);
        assert!((width - 566.929).abs() <= 1.0, "20 cm, got {width}");
        assert_eq!(height, 360.0, "the height is not linked");
        assert!(model.frame_widths[0] > 392.0);
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &cm(model.frame_widths[0])),
            "the plot area field follows"
        );
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "one undo step");
    }

    /// #545: « Reset Parts to Graph Settings » puts a hand-set tick label size,
    /// axis title size, legend font and free text size back to Auto, keeps the
    /// graph Font, Text scale and the series colours, and is one undo step.
    /// Witness: a field the reset forgets, a graph setting it clears, a button
    /// greyed when only a size is set, or a second Ctrl+Z needed.
    #[test]
    fn the_reset_button_puts_sizes_and_fonts_back_to_auto_in_one_undo_step() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.text_font = "Fira Sans".into();
            spec.text_scale = Some(1.5);
            let panel = first_panel(spec);
            panel.left.title_font.size = Some(22.0);
            panel.bottom.tick_label_size = Some(9.0);
            panel.legend.font.family = "Libertinus Serif".into();
            panel
                .annotations
                .push(stokesforge_plot::AnnotationSpec::new("t", 0.0, 0.0));
            panel.annotations[0].size = 40.0;
            panel.annotations[0].follows_graph_size = false;
        });
        let original = harness.model();
        assert_eq!(original.parts_with_own_text_color(), 0, "sizes only");
        harness.open(PlotSettingsTab::Graph, None);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-general-reset-parts"),
        );
        harness.state.close_plot_settings();
        let model = harness.model();
        let panel = &model.panels.as_slice()[0];
        assert_eq!(panel.left.title_font.size, None);
        assert_eq!(panel.bottom.tick_label_size, None);
        assert_eq!(panel.legend.font.family, "");
        assert!(panel.annotations[0].follows_graph_size);
        assert_eq!(model.text_font, "Fira Sans");
        assert_eq!(model.text_scale, Some(1.5));
        assert_eq!(
            panel.series[0].line.color,
            original.panels.as_slice()[0].series[0].line.color
        );
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "one undo step");
    }

    /// #407: a width below what the axes need is brought back to that minimum
    /// and the field says why; the minimum, shown rounded up, typed back is
    /// accepted without a bubble. Witness: the plain `field-clamped-min`
    /// bubble, or a minimum rounded down (orange on its own value).
    #[test]
    fn a_graph_width_below_the_minimum_is_raised_with_its_reason() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Size, None);
        let minimum = minimum_width(&harness.model());
        let unit = stokesforge_app_state::length_unit::LengthUnit::Cm;
        let shown_minimum = format_value(round_up_in_unit(minimum, unit), unit.decimals());
        let reason = tr!(
            "plot-size-total-raised",
            minimum = shown_minimum.clone(),
            unit = "cm"
        );
        type_into(&context, &mut harness, &total_text(480.0), "0.5");
        let raised = image_size(&harness.model()).0;
        assert!((raised - minimum).abs() <= 1.5, "{raised} vs {minimum}");
        // The field reads the minimum the bubble names, not the nearer rounding.
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &shown_minimum),
            "field shows {shown_minimum}: {painted:?}"
        );
        let hovered = hover_label(&context, &mut harness.state, &shown_minimum);
        assert!(
            is_painted(&hovered, &reason),
            "{reason:?} not in {hovered:?}"
        );

        // The minimum as displayed, typed from a wider graph: no bubble.
        let mut again = sized_harness();
        again.open(PlotSettingsTab::Size, None);
        type_into(&context, &mut again, &total_text(480.0), &shown_minimum);
        let hovered = hover_label(&context, &mut again.state, &shown_minimum);
        assert!(!is_painted(&hovered, &reason), "typed back: no bubble");
    }

    /// The centers of the orange frames ("brought back") of one frame of the
    /// window.
    fn orange_frames(context: &egui::Context, state: &mut AppState) -> Vec<egui::Pos2> {
        // The kit's colour of a brought-back value, which it does not publish.
        let orange = egui::Color32::from_rgb(220, 120, 0);
        image(context, Vec::new(), |ui| {
            run_window(ui.ctx(), state, &mut None)
        })
        .iter()
        .filter_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect) if rect.stroke.color == orange => Some(rect.rect.center()),
            _ => None,
        })
        .collect()
    }

    /// #407: a width above what the figure allows, though the field accepts it,
    /// is brought back to that maximum and the field says why. Witness: only
    /// the minimum answered in `typed_total_issue`.
    #[test]
    fn a_graph_width_above_the_maximum_is_lowered_with_its_reason() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Size, None);
        let unit = stokesforge_app_state::length_unit::LengthUnit::Cm;
        let target = unit.to_points(100.0);
        assert!(target < stokesforge_plot::MAX_FIGURE_EXTENT);
        let fit = stokesforge_app_state::frame_sizes::set_total_in_draft(
            stokesforge_core::Project::new("t").unwrap().tree(),
            &mut harness.model(),
            stokesforge_render::pipeline::SizeAxis::Width,
            target,
            None,
        )
        .expect("a fit");
        assert!(fit.raised && fit.range.1 < target, "{fit:?}");
        let scale = 10f64.powi(i32::try_from(unit.decimals()).unwrap_or(0));
        let shown_maximum = format_value(
            (unit.from_points(fit.range.1) * scale + 1e-9).floor() / scale,
            unit.decimals(),
        );
        let reason = tr!(
            "plot-size-total-lowered",
            maximum = shown_maximum.clone(),
            unit = "cm"
        );
        type_into(&context, &mut harness, &total_text(480.0), "100");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &shown_maximum),
            "field shows {shown_maximum}: {painted:?}"
        );
        let hovered = hover_label(&context, &mut harness.state, &shown_maximum);
        assert!(
            is_painted(&hovered, &reason),
            "{reason:?} not in {hovered:?}"
        );
    }

    /// #407: with the lock closed, a width whose ratio asks for a height below
    /// what the axes need turns the **height** field orange, with its sentence.
    /// Witness: no issue for the other field in `type_total`.
    #[test]
    fn a_height_raised_by_the_lock_is_flagged_on_the_height_field() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![20.0];
        });
        harness.open(PlotSettingsTab::Size, None);
        click_lock(&context, &mut harness);
        let ratio = harness
            .state
            .size_lock(harness.graph)
            .expect("closed")
            .ratio;
        let unit = stokesforge_app_state::length_unit::LengthUnit::Cm;
        let fit = stokesforge_app_state::frame_sizes::set_total_in_draft(
            stokesforge_core::Project::new("t").unwrap().tree(),
            &mut harness.model(),
            stokesforge_render::pipeline::SizeAxis::Width,
            unit.to_points(5.0),
            Some(ratio),
        )
        .expect("a fit");
        let ((low, _), raised) = fit.other.expect("a locked fit");
        assert!(!fit.raised && raised, "only the height is raised: {fit:?}");
        let shown_minimum = format_value(round_up_in_unit(low, unit), unit.decimals());
        let reason = tr!(
            "plot-size-total-raised",
            minimum = shown_minimum.clone(),
            unit = "cm"
        );
        type_into(&context, &mut harness, &total_text(480.0), "5");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let height = text_exact(&painted, &shown_minimum).center;
        let frames = orange_frames(&context, &mut harness.state);
        assert_eq!(frames.len(), 1, "{frames:?}");
        let off = frames[0] - height;
        assert!(
            off.y.abs() < 4.0 && off.x.abs() < 40.0,
            "frame {:?}, height field {height:?}",
            frames[0]
        );
        let hovered = hover_label(&context, &mut harness.state, &shown_minimum);
        assert!(
            is_painted(&hovered, &reason),
            "{reason:?} not in {hovered:?}"
        );
    }

    /// #755: the note on the Figure size field leaves with Escape, with the next
    /// accepted value, and by itself after its two seconds. Witnesses:
    /// `note_over` not read in `total_row`, or the deadline not read in
    /// `active_note`.
    #[test]
    fn the_note_of_a_figure_size_leaves_on_escape_on_commit_and_in_time() {
        #[derive(Debug)]
        enum End {
            Escape,
            Commit,
            Time,
        }
        let unit = stokesforge_app_state::length_unit::LengthUnit::Cm;
        for end in [End::Escape, End::Commit, End::Time] {
            let context = stokesforge_ui_testkit::context();
            let mut harness = sized_harness();
            harness.open(PlotSettingsTab::Size, None);
            let minimum = minimum_width(&harness.model());
            let shown = format_value(round_up_in_unit(minimum, unit), unit.decimals());
            type_into(&context, &mut harness, &total_text(480.0), "0.5");
            let orange = orange_frames(&context, &mut harness.state);
            assert_eq!(orange.len(), 1, "{end:?}: {orange:?}");
            match end {
                End::Escape => {
                    focus_field(&context, &mut harness.state, &shown);
                    one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
                }
                End::Commit => type_into(&context, &mut harness, &shown, "10"),
                End::Time => {
                    for _ in 0..150 {
                        one_frame(&context, &mut harness.state, Vec::new());
                    }
                }
            }
            let orange = orange_frames(&context, &mut harness.state);
            assert!(orange.is_empty(), "{end:?}: {orange:?}");
        }
    }

    /// #755: a width above what the field itself accepts is brought back twice,
    /// by the field then by the figure: the bubble gives the figure's maximum,
    /// which the field shows. Witness: the lent note after the remembered state
    /// in `edit_text_with_arrow`.
    #[test]
    fn a_width_above_the_bound_of_the_field_says_the_maximum_of_the_figure() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Size, None);
        type_into(&context, &mut harness, &total_text(480.0), "100000");
        let unit = stokesforge_app_state::length_unit::LengthUnit::Cm;
        let shown = total_text(image_size(&harness.model()).0);
        let reason = tr!(
            "plot-size-total-lowered",
            maximum = shown.clone(),
            unit = unit.symbol()
        );
        let hovered = hover_label(&context, &mut harness.state, &shown);
        assert!(
            is_painted(&hovered, &reason),
            "{reason:?} not in {hovered:?}"
        );
    }

    /// #407: a size typed and reached reads back as typed (the field shows the
    /// extent frames and bands add up to, not the whole-point size), with the
    /// lock open or closed and in a free graph. Witness: showing the rounded
    /// `size` (10 cm reads 9.98).
    #[test]
    fn a_total_typed_and_reached_reads_back_as_typed() {
        let context = stokesforge_ui_testkit::context();
        for locked in [false, true] {
            let mut harness = sized_harness();
            harness.open(PlotSettingsTab::Size, None);
            if locked {
                click_lock(&context, &mut harness);
            }
            type_into(&context, &mut harness, &total_text(480.0), "10");
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(is_painted(&painted, "10"), "locked={locked}: {painted:?}");
        }
        let mut free = harness(|spec| two_layers(spec, true));
        free.open(PlotSettingsTab::Size, None);
        let (width, _) = image_size(&free.model());
        type_into(&context, &mut free, &total_text(width), "25");
        let painted = paint_window(&context, &mut free.state, Vec::new());
        assert!(is_painted(&painted, "25"), "free: {painted:?}");
        free.state.close_plot_settings();
    }

    /// #407, #426: the lock is session state of the graph, not of the window:
    /// closing it changes no spec, it survives closing and reopening the
    /// window (the strip of the Page Layout Mode shares it) and a second click
    /// opens it. Witness: the lock stored in the spec or kept in the draft.
    #[test]
    fn the_lock_changes_no_spec_and_belongs_to_the_graph() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        let graph = harness.graph;
        harness.open(PlotSettingsTab::Size, None);
        let original = harness.model();
        assert!(harness.state.size_lock(graph).is_none());
        click_lock(&context, &mut harness);
        let lock = harness.state.size_lock(graph);
        assert!(
            lock.is_some_and(|lock| (lock.ratio - 0.75).abs() < 1e-9),
            "{lock:?}"
        );
        assert_eq!(harness.draft(), original);
        assert_eq!(harness.model(), original);
        harness.state.close_plot_settings();
        harness.open(PlotSettingsTab::Size, None);
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.state.size_lock(graph), lock, "the graph keeps it");
        click_lock(&context, &mut harness);
        assert!(harness.state.size_lock(graph).is_none(), "open again");
        assert_eq!(harness.model(), original);
    }

    /// #407: with the lock closed, a width typed gives the height the ratio the
    /// image had when the lock was closed. Witness: the ratio ignored (the
    /// height stays 360).
    #[test]
    fn with_the_lock_closed_the_height_follows_the_width() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Size, None);
        click_lock(&context, &mut harness);
        type_into(&context, &mut harness, &total_text(480.0), "20");
        let (width, height) = image_size(&harness.model());
        assert!((width - 566.929).abs() <= 1.0);
        assert!((height - width * 0.75).abs() <= 1.0, "{width} x {height}");
    }

    /// #407: a frame field changed while the lock is closed takes the ratio
    /// again from the image. Witness: the ratio not re-captured (the height
    /// follows the old 0.75).
    #[test]
    fn a_frame_field_changed_under_the_lock_takes_the_ratio_again() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Size, None);
        click_lock(&context, &mut harness);
        open_advanced(&context, &mut harness);
        type_into(&context, &mut harness, "10.0189", "5");
        scroll_to_top(&context, &mut harness);
        let (w0, h0) = image_size(&harness.model());
        let ratio = h0 / w0;
        assert!(
            (ratio - 0.75).abs() > 0.1,
            "the frame field changed the image"
        );
        type_into(&context, &mut harness, &total_text(w0), "20");
        let (width, height) = image_size(&harness.model());
        assert!((width - 566.929).abs() <= 1.0);
        assert!(
            (height - width * ratio).abs() <= 1.5,
            "{width} x {height}, new ratio {ratio}"
        );
    }

    /// #407: a raise under the lock does not move the ratio: the next value
    /// typed keeps the captured one. Witness: the ratio taken at each typing
    /// (the height follows the raised image's ratio).
    #[test]
    fn a_raise_under_the_lock_does_not_make_the_ratio_drift() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = sized_harness();
        harness.open(PlotSettingsTab::Size, None);
        click_lock(&context, &mut harness);
        type_into(&context, &mut harness, &total_text(480.0), "0.5");
        let (w1, h1) = image_size(&harness.model());
        assert!(
            (h1 / w1 - 0.75).abs() > 0.02,
            "the raise must bend the ratio for this test to prove anything: {w1} x {h1}"
        );
        let shown = total_text(
            stokesforge_app_state::frame_sizes::figure_extent(
                stokesforge_core::Project::new("t").unwrap().tree(),
                &harness.model(),
            )
            .unwrap()
            .0,
        );
        type_into(&context, &mut harness, &shown, "20");
        let (width, height) = image_size(&harness.model());
        assert!((width - 566.929).abs() <= 1.0);
        assert!((height - width * 0.75).abs() <= 1.5, "{width} x {height}");
    }

    /// #407: in a free graph the plot areas and their positions scale together
    /// about the corner of the layers. Witness: the sizes scaled but not the
    /// positions (the gap between the layers unchanged).
    #[test]
    fn typing_a_graph_width_scales_a_free_graph() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| two_layers(spec, true));
        harness.open(PlotSettingsTab::Size, None);
        let before = harness.model();
        let frame = |spec: &PlotSpec, index: usize| spec.panels[index].free_frame.unwrap();
        let (width, _) = image_size(&before);
        type_into(&context, &mut harness, &total_text(width), "30");
        let after = harness.model();
        let (new_width, _) = image_size(&after);
        assert!((new_width - 850.394).abs() <= 1.0, "30 cm, got {new_width}");
        let scale = frame(&after, 0).width / frame(&before, 0).width;
        assert!(scale > 1.0);
        let second = frame(&after, 1).width / frame(&before, 1).width;
        assert!((scale - second).abs() < 1e-6, "same scale for each layer");
        let gap = |spec: &PlotSpec| frame(spec, 1).left - frame(spec, 0).left;
        assert!(
            (gap(&after) / gap(&before) - scale).abs() < 1e-6,
            "positions scale"
        );
        assert_eq!(frame(&after, 0).height, frame(&before, 0).height);
        harness.state.close_plot_settings();
    }

    /// #405: the figure size lives in the Advanced block of General, closed by
    /// default (S-L8); opening it changes nothing, and choosing Fixed commits
    /// the draft in one entry, a graph from an old file being given its frames
    /// in the same edit.
    #[test]
    fn the_figure_size_choice_is_in_a_folded_advanced_block_and_commits_the_draft() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Size, None);
        assert!(harness.model().frame_widths.is_empty(), "an old graph");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("common-advanced")));
        for hidden in [
            tr!("plot-figure-size"),
            tr!("plot-figure-size-grows"),
            tr!("plot-figure-size-fixed"),
        ] {
            assert!(!is_painted(&painted, &hidden), "{hidden:?}: closed");
        }
        let painted = scroll_down(&context, &mut harness.state, &tr!("plot-size"));
        let pos = text_exact(&painted, &tr!("common-advanced")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        // The page is taller than the window: "Size" is already scrolled out.
        scroll_page(&context, &mut harness, -1000.0);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-figure-size")));
        assert!(is_painted(&painted, &tr!("plot-figure-size-grows")));
        assert_eq!(harness.model(), harness.draft(), "opening changes nothing");
        assert!(!harness.model().fixed_figure);

        let history = harness.state.undo_label();
        let pos = text_exact(&painted, &tr!("plot-figure-size-fixed")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let model = harness.model();
        assert!(model.fixed_figure, "committed with the click");
        assert_eq!(model.frame_widths, [392.0], "the old graph's frames fixed");
        harness.state.close_plot_settings();
        assert_ne!(harness.state.undo_label(), history, "an undoable entry");
    }

    /// #405: General › Size has Left and Top next to the plot area size; they
    /// store points, a value below what the axes need is raised to it, and Auto
    /// is what the field shows when empty.
    #[test]
    fn left_and_top_store_points_and_are_raised_to_the_minimum() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
            spec.figure_top = Some(200.0);
        });
        harness.open(PlotSettingsTab::Size, None);
        open_advanced(&context, &mut harness);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size-left", unit = "cm"),
            tr!("plot-size-top", unit = "cm"),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        assert_eq!(harness.model().figure_left, None, "Auto by default");

        // 5 cm = 141.7 pt, above the 76 pt of the left axis.
        type_into(&context, &mut harness, &tr!("common-auto"), "5");
        let model = harness.model();
        let left = model.figure_left.expect("stored");
        assert!((left - 141.732_283).abs() < 1e-5, "{model:?}");
        // 1 cm = 28 pt is below the 76 pt the axis needs: raised to it.
        type_into(&context, &mut harness, "5", "1");
        let left = harness.model().figure_left.expect("stored");
        assert!((left - 76.0).abs() < 0.01, "{left}");
    }

    /// #398: the window opens on the active layer of the graph, on every tab,
    /// and keeps the user's choice afterwards.
    #[test]
    fn the_window_opens_on_the_active_layer() {
        let context = stokesforge_ui_testkit::context();
        for tab in [PlotSettingsTab::Graph, PlotSettingsTab::Legend] {
            let mut harness = harness(|spec| {
                let first = first_panel(spec).clone();
                *spec = spec.clone().with_panels(stokesforge_plot::Panels::new([
                    first,
                    PanelSpec::at(0, 1),
                    PanelSpec::at(0, 2),
                ]));
            });
            let graph = harness.graph;
            super::super::graph_window::set_published_active_panel(&context, graph, 2);
            harness.open(tab, None);
            paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(harness.state.plot_edit().unwrap().selected_panel, 2);
            harness.state.plot_edit_mut().unwrap().selected_panel = 1;
            paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(harness.state.plot_edit().unwrap().selected_panel, 1);
        }
    }

    /// A graph of two layers side by side: 300 x 250 pt and 220 x 250 pt plot
    /// areas on the grid, or in free placement shifted far from the stored
    /// origin (so a raw stored coordinate and a distance from the image edge
    /// differ).
    fn two_layers(spec: &mut PlotSpec, free: bool) {
        let first = first_panel(spec).clone();
        *spec = spec
            .clone()
            .with_panels(stokesforge_plot::Panels::new([first, PanelSpec::at(0, 1)]));
        spec.frame_widths = vec![300.0, 220.0];
        spec.frame_heights = vec![250.0];
        if free {
            assert!(stokesforge_app_state::frame_sizes::set_placement_in_draft(
                stokesforge_core::Project::new("t").unwrap().tree(),
                spec,
                true
            ));
            for index in 0..2 {
                let panel = spec.panels.get_mut(index).unwrap();
                let frame = panel.free_frame.as_mut().unwrap();
                frame.left += 1000.0;
                frame.top += 700.0;
            }
        }
    }

    /// A length in points as a number field of the window shows it in
    /// centimetres: six significant digits, trailing zeros dropped.
    fn cm(points: f64) -> String {
        let value = stokesforge_plot::LengthUnit::Cm.from_points(points);
        let decimals = if value.abs() < 1.0 {
            6
        } else {
            (5 - value.abs().log10().floor() as i32).max(0) as usize
        };
        let text = format!("{value:.decimals$}");
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text
        }
    }

    /// #398: switching General > Size to Free moves nothing (every plot area and
    /// the image keep their place and size), switching back applies the grid
    /// rules.
    #[test]
    fn the_placement_choice_switches_without_moving_anything_and_back_to_the_grid() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| two_layers(spec, false));
        harness.open(PlotSettingsTab::Size, None);
        let grid =
            stokesforge_app_state::frame_sizes::figure_layout(&harness.model()).expect("layout");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size-placement"),
            tr!("plot-size-placement-grid"),
            tr!("plot-size-placement-free"),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-size-placement-free"),
        );
        let free = harness.model();
        assert_eq!(free.layer_placement, stokesforge_plot::LayerPlacement::Free);
        let layout = stokesforge_app_state::frame_sizes::figure_layout(&free).expect("layout");
        assert_eq!(layout.size, grid.size, "the image does not change");
        for cell in &layout.free_cells {
            assert_eq!(
                Some(cell.frame),
                grid.frame_rect(cell.row, cell.column),
                "plot area of ({}, {})",
                cell.row,
                cell.column
            );
        }

        // The four fields are on each layer's Plot area page.
        let layer = tr!("object-manager-layer", index = 1);
        click_label(&context, &mut harness.state, &layer);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-size-position-left", unit = "cm"),
            tr!("plot-size-position-top", unit = "cm"),
            tr!("plot-size-width", unit = "cm"),
            tr!("plot-size-height", unit = "cm"),
        ] {
            assert!(is_painted(&painted, &label), "{label:?} not painted");
        }
        assert!(
            !is_painted(&painted, &tr!("plot-size-column-width", n = 1, unit = "cm")),
            "no grid field in Free"
        );

        click_label(&context, &mut harness.state, &PlotSettingsTab::Size.label());
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-size-placement-grid"),
        );
        let back = harness.model();
        assert_eq!(back.layer_placement, stokesforge_plot::LayerPlacement::Grid);
        assert_eq!(back.frame_widths, [300.0, 220.0]);
        assert_eq!(back.frame_heights, [250.0]);
        assert_eq!((back.panels[1].row, back.panels[1].column), (0, 1));
        harness.state.close_plot_settings();
    }

    /// #398: the four fields belong to the layer chosen in the list and store
    /// points from the unit of the Preferences. Left is the stored page
    /// coordinate, read back as typed, and the other layer keeps its numbers.
    #[test]
    fn the_free_fields_are_those_of_the_selected_layer_in_the_unit_of_the_preferences() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| two_layers(spec, true));
        harness.open(PlotSettingsTab::PlotArea, None);
        harness.state.plot_edit_mut().unwrap().selected_panel = 1;
        let draft = harness.draft();
        let raw = draft.panels[1].free_frame.unwrap().left;
        assert!(raw > 1000.0, "the layer sits far from the origin");
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &cm(220.0)), "width of layer 2");
        assert!(
            !is_painted(&painted, &cm(300.0)),
            "not the width of layer 1"
        );
        assert!(
            is_painted(&painted, &cm(raw)),
            "Left is the stored position"
        );

        // 5 cm typed in Width, 25 cm in Left: stored in points on layer 2 only.
        type_into(&context, &mut harness, &cm(220.0), "5");
        type_into(&context, &mut harness, &cm(raw), "25");
        let model = harness.model();
        let frame = |index: usize| model.panels[index].free_frame.unwrap();
        assert!((frame(1).width - 141.732_283).abs() < 1e-5);
        assert!(
            (frame(1).left - 708.661_417).abs() < 1e-5,
            "{}",
            frame(1).left
        );
        assert_eq!(
            frame(0),
            draft.panels[0].free_frame.unwrap(),
            "layer 1 untouched"
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, "25"), "read back as typed");
        harness.state.close_plot_settings();
    }

    /// #344: under Auto, From and To show the computed bounds; typing in one
    /// freezes both (the other is taken from the computation), in **one** history
    /// entry, and the direction follows the order: From > To inverts the axis.
    #[test]
    fn typing_a_bound_under_auto_freezes_both_and_the_direction_follows_the_order() {
        let context = stokesforge_ui_testkit::context();
        for (value, typed, bounds, inverted) in [
            ("5", "3", (3.0, 20.0), false),
            ("20", "1", (5.0, 1.0), true),
            ("5", "30", (30.0, 20.0), true),
        ] {
            let mut harness = harness(|_| {});
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (5.0, 20.0));
            let original = harness.model();
            assert!(original.panels[0].bottom.auto_range);
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert!(
                is_painted(&painted, "5") && is_painted(&painted, "20"),
                "{painted:?}"
            );

            type_into(&context, &mut harness, value, typed);
            let axis = harness.model().panels[0].bottom.clone();
            assert!(!axis.auto_range, "{value}->{typed}: the input freezes");
            assert_eq!(
                (axis.range_min, axis.range_max),
                (Some(bounds.0), Some(bounds.1)),
                "{value}->{typed}"
            );
            assert_eq!(axis.inverted, inverted, "{value}->{typed}: direction");
            harness.state.close_plot_settings();
            harness.state.dispatch(Action::Undo);
            assert_eq!(harness.model(), original, "a single history entry");
        }
    }

    /// #655: on a log axis a bound at or under 0 is refused (nothing is
    /// committed, the field keeps the typed text); on a linear axis it is kept.
    #[test]
    fn a_log_axis_refuses_a_bound_under_zero_and_a_linear_one_keeps_it() {
        let context = stokesforge_ui_testkit::context();
        for (scale, typed) in [
            (stokesforge_plot::AxisScale::Log, "-5"),
            (stokesforge_plot::AxisScale::Log, "0"),
            (stokesforge_plot::AxisScale::Ln, "0"),
            (stokesforge_plot::AxisScale::Log2, "-5"),
            (stokesforge_plot::AxisScale::Linear, "-5"),
        ] {
            let log = scale != stokesforge_plot::AxisScale::Linear;
            let mut harness = harness(|spec| {
                let axis = &mut first_panel(spec).bottom;
                axis.scale = scale;
                axis.auto_range = false;
                axis.range_min = Some(5.0);
                axis.range_max = Some(20.0);
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (5.0, 20.0));
            type_and_leave(&context, &mut harness, "5", typed, Leave::Tab, false);
            let case = format!("{scale:?} typed={typed}");
            let axis = harness.model().panels[0].bottom.clone();
            if log {
                assert_eq!(axis.range_min, Some(5.0), "{case}: model unchanged");
                assert_eq!(
                    harness.draft().panels[0].bottom.range_min,
                    Some(5.0),
                    "{case}: draft unchanged"
                );
                // Enter keeps the refused text in the field, as any refusal.
                harness.state.close_plot_settings();
                let context = stokesforge_ui_testkit::context();
                harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
                publish_bottom_bounds(&context, &harness, (5.0, 20.0));
                type_into(&context, &mut harness, "5", typed);
                assert_eq!(
                    harness.model().panels[0].bottom.range_min,
                    Some(5.0),
                    "{case}: Enter commits nothing"
                );
                let painted = paint_window(&context, &mut harness.state, Vec::new());
                assert!(is_painted(&painted, typed), "{case}: the typed text stays");
            } else {
                assert_eq!(axis.range_min, Some(-5.0), "{case}: committed");
            }
            harness.state.close_plot_settings();
        }
    }

    /// Opens the Scale list of the Axes page and picks the option `label`.
    fn pick_scale(context: &egui::Context, harness: &mut Harness, current: &str, label: &str) {
        click_label(context, &mut harness.state, current);
        click_label(context, &mut harness.state, label);
    }

    /// #656: the Scale row is a list of nine options (S-C1), in this order.
    #[test]
    fn the_scale_list_offers_the_nine_scales_of_origin() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        click_label(&context, &mut harness.state, &tr!("plot-axes-scale-linear"));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        for label in [
            tr!("plot-axes-scale-log10"),
            tr!("plot-axes-scale-ln"),
            tr!("plot-axes-scale-log2"),
            tr!("plot-axes-scale-reciprocal"),
            tr!("plot-axes-scale-offset-reciprocal"),
            tr!("plot-axes-scale-probability"),
            tr!("plot-axes-scale-probit"),
            tr!("plot-axes-scale-logit"),
        ] {
            assert!(is_painted(&painted, &label), "{label} is offered");
        }
        // Nine options: a list from four on (S-C1, tested in `stokesforge-widgets`;
        // the count itself is asserted in `stokesforge-graph-properties`).
        harness.state.close_plot_settings();
    }

    /// #656: the Offset row belongs to Offset Reciprocal alone: shown there,
    /// absent (not greyed) on every other scale.
    /// Witness: the row drawn whatever the scale.
    #[test]
    fn the_offset_row_is_shown_only_on_offset_reciprocal() {
        let context = stokesforge_ui_testkit::context();
        for scale in stokesforge_plot::AxisScale::ALL {
            let mut harness = harness(|spec| first_panel(spec).bottom.scale = scale);
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(
                is_painted(&painted, &tr!("plot-axes-scale-offset")),
                scale == stokesforge_plot::AxisScale::OffsetReciprocal,
                "{scale:?}"
            );
            harness.state.close_plot_settings();
        }
    }

    /// #656: on a Reciprocal axis a range From -1 To 5 crosses 0: the field
    /// just left is refused (nothing committed, the typed text stays), while a
    /// bound on the same side of 0 is kept.
    /// Witness: the bound check removed from the From / To fields.
    /// (The range starts at 3: the digits row shows a 2 of its own, #689.)
    #[test]
    fn a_range_across_zero_on_a_reciprocal_axis_refuses_the_field_just_left() {
        let context = stokesforge_ui_testkit::context();
        for (typed, committed) in [("-1", false), ("1", true)] {
            let mut harness = harness(|spec| {
                let axis = &mut first_panel(spec).bottom;
                axis.scale = stokesforge_plot::AxisScale::Reciprocal;
                axis.auto_range = false;
                axis.range_min = Some(3.0);
                axis.range_max = Some(5.0);
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (3.0, 5.0));
            type_and_leave(&context, &mut harness, "3", typed, Leave::Tab, false);
            let axis = harness.model().panels[0].bottom.clone();
            let case = format!("typed {typed}");
            if committed {
                assert_eq!(axis.range_min, Some(1.0), "{case}");
            } else {
                assert_eq!(axis.range_min, Some(3.0), "{case}: model unchanged");
                assert_eq!(
                    harness.draft().panels[0].bottom.range_min,
                    Some(3.0),
                    "{case}: draft unchanged"
                );
                // Enter keeps the refused text in the field, as any refusal.
                harness.state.close_plot_settings();
                let context = stokesforge_ui_testkit::context();
                harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
                publish_bottom_bounds(&context, &harness, (3.0, 5.0));
                type_into(&context, &mut harness, "3", typed);
                assert_eq!(
                    harness.model().panels[0].bottom.range_min,
                    Some(3.0),
                    "{case}: Enter commits nothing"
                );
                let painted = paint_window(&context, &mut harness.state, Vec::new());
                assert!(is_painted(&painted, typed), "{case}: the typed text stays");
            }
            harness.state.close_plot_settings();
        }
    }

    /// #676 (F2): with a factor on the tick labels, From and To show the data
    /// times the factor and a typed number is divided back; only the touched
    /// field is written. Witness: the field showing or storing data values.
    #[test]
    fn from_and_to_are_shown_and_typed_in_displayed_numbers() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let axis = &mut first_panel(spec).bottom;
            axis.auto_range = false;
            axis.range_min = Some(0.2);
            axis.range_max = Some(0.8);
            axis.tick_label_factor = 100.0;
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (0.2, 0.8));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, "20") && is_painted(&painted, "80"));
        type_into(&context, &mut harness, "20", "50");
        let axis = harness.model().panels[0].bottom.clone();
        assert_eq!(axis.range_min, Some(0.5));
        assert_eq!(axis.range_max, Some(0.8), "the other bound is left alone");
        assert_eq!(axis.tick_label_factor, 100.0);
    }

    /// #676: changing the factor never rewrites the stored range; 0 and the
    /// negatives are refused. Witness: the factor field committing 0.
    #[test]
    fn the_factor_row_keeps_the_range_and_refuses_zero() {
        let spec_of = |spec: &mut PlotSpec| {
            let axis = &mut first_panel(spec).bottom;
            axis.auto_range = false;
            axis.range_min = Some(0.2);
            axis.range_max = Some(0.8);
            axis.tick_label_factor = 100.0;
        };
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(spec_of);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Labels);
        publish_bottom_bounds(&context, &harness, (0.2, 0.8));
        type_into(&context, &mut harness, "100", "10");
        let axis = harness.model().panels[0].bottom.clone();
        assert_eq!(axis.tick_label_factor, 10.0);
        assert_eq!((axis.range_min, axis.range_max), (Some(0.2), Some(0.8)));
        // A fresh window: the refused text of a field stays in its memory.
        let context = stokesforge_ui_testkit::context();
        let mut harness = self::harness(spec_of);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Labels);
        publish_bottom_bounds(&context, &harness, (0.2, 0.8));
        type_into(&context, &mut harness, "100", "0");
        assert_eq!(harness.model().panels[0].bottom.tick_label_factor, 100.0);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("field-refused-above-zero")));
    }

    /// #676 (F5): the factor row is greyed on a scale that writes powers or
    /// probits: nothing typed there changes it. Witness: the row enabled.
    #[test]
    fn the_factor_row_is_greyed_on_a_logarithmic_scale() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let axis = &mut first_panel(spec).bottom;
            axis.scale = stokesforge_plot::AxisScale::Log;
            axis.tick_label_factor = 100.0;
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Labels);
        publish_bottom_bounds(&context, &harness, (1.0, 1000.0));
        type_into(&context, &mut harness, "100", "5");
        assert_eq!(harness.model().panels[0].bottom.tick_label_factor, 100.0);
        // The same field is live on Linear.
        let context = stokesforge_ui_testkit::context();
        let mut harness = self::harness(|spec| {
            first_panel(spec).bottom.tick_label_factor = 40.0;
        });
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Labels);
        publish_bottom_bounds(&context, &harness, (0.0, 2.0));
        type_into(&context, &mut harness, "40", "5");
        assert_eq!(harness.model().panels[0].bottom.tick_label_factor, 5.0);
    }

    /// #689: the "Significant digits" row writes the axis field when the
    /// notation reads it, and is greyed in Automatic and with the tick labels
    /// off. Witness: the row enabled in Automatic.
    #[test]
    fn the_digits_row_writes_the_axis_and_is_greyed_without_a_notation() {
        use stokesforge_plot::TickNotation;
        let typed = |notation: TickNotation, labels: bool| {
            let context = stokesforge_ui_testkit::context();
            let mut harness = harness(|spec| {
                let axis = &mut first_panel(spec).bottom;
                axis.tick_label_digits = 5;
                axis.tick_label_notation = notation;
                axis.tick_labels = labels;
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            harness.show(AxisSection::Labels);
            publish_bottom_bounds(&context, &harness, (0.0, 2.0));
            scroll_down(&context, &mut harness.state, &tr!("plot-axes-label-digits"));
            type_into(&context, &mut harness, "5", "7");
            harness.model().panels[0].bottom.tick_label_digits
        };
        assert_eq!(typed(TickNotation::Scientific, true), 7);
        assert_eq!(typed(TickNotation::Engineering, true), 7);
        assert_eq!(typed(TickNotation::Automatic, true), 5);
        assert_eq!(typed(TickNotation::Decimal, true), 5);
        assert_eq!(typed(TickNotation::Scientific, false), 5);
    }

    /// #689: the Notation list offers the four notations in the order of the
    /// model and writes the axis field. Witness: the list writing another field.
    #[test]
    fn the_notation_list_offers_four_notations_and_writes_the_axis() {
        use stokesforge_plot::TickNotation;
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Labels);
        publish_bottom_bounds(&context, &harness, (0.0, 2.0));
        // A list of four: the current option opens it, then the pick.
        let opened = click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-notation-automatic"),
        );
        assert!(
            is_painted(&opened, &tr!("plot-axes-notation-engineering")),
            "the four notations are offered"
        );
        // Each label, picked in turn from the one before, writes its own
        // notation: this checks the order and the values of the list.
        let picks = [
            (
                tr!("plot-axes-notation-automatic"),
                tr!("plot-axes-notation-decimal"),
                TickNotation::Decimal,
            ),
            (
                tr!("plot-axes-notation-decimal"),
                tr!("plot-axes-notation-scientific"),
                TickNotation::Scientific,
            ),
            (
                tr!("plot-axes-notation-scientific"),
                tr!("plot-axes-notation-engineering"),
                TickNotation::Engineering,
            ),
            (
                tr!("plot-axes-notation-engineering"),
                tr!("plot-axes-notation-automatic"),
                TickNotation::Automatic,
            ),
        ];
        for (index, (current, label, expected)) in picks.iter().enumerate() {
            if index > 0 {
                click_label(&context, &mut harness.state, current);
            }
            click_label(&context, &mut harness.state, label);
            assert_eq!(
                harness.model().panels[0].bottom.tick_label_notation,
                *expected,
                "picking {label}"
            );
        }
    }

    /// #676: a reference line is shown and typed in displayed numbers; the file
    /// keeps the data value.
    #[test]
    fn a_reference_line_is_shown_and_typed_in_displayed_numbers() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let axis = &mut first_panel(spec).left;
            axis.tick_label_factor = 100.0;
            axis.reference_lines = vec![stokesforge_plot::ReferenceLine::new(0.5)];
        });
        harness.open(PlotSettingsTab::ReferenceLines, None);
        scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, "50"), "shown times the factor");
        type_into(&context, &mut harness, "50", "25");
        let lines = harness.model().panels[0].left.reference_lines.clone();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].value, 0.25);
    }

    /// #684 (generalising #655 and #656): every pick in the Type list puts the
    /// axis back on Auto, whether the typed range could be drawn on the new
    /// scale or not; one Ctrl+Z restores the scale and the typed range.
    /// Witness: `set_scale` keeping a range its domain can show.
    #[test]
    fn picking_any_scale_puts_the_axis_back_to_auto() {
        use stokesforge_plot::AxisScale;
        let context = stokesforge_ui_testkit::context();
        let cases: [(AxisScale, (f64, f64), bool); 8] = [
            (AxisScale::Reciprocal, (-1.0, 5.0), true),
            (AxisScale::Reciprocal, (1.0, 5.0), true),
            (AxisScale::OffsetReciprocal, (-300.0, 100.0), true),
            (AxisScale::OffsetReciprocal, (-100.0, 100.0), true),
            (AxisScale::Probability, (-1.0, 5.0), true),
            (AxisScale::Probit, (0.1, 1.0), true),
            (AxisScale::Logit, (0.0, 0.5), true),
            (AxisScale::Logit, (0.1, 0.9), true),
        ];
        for (scale, (low, high), back_to_auto) in cases {
            let label = match scale {
                AxisScale::Reciprocal => tr!("plot-axes-scale-reciprocal"),
                AxisScale::OffsetReciprocal => tr!("plot-axes-scale-offset-reciprocal"),
                AxisScale::Probability => tr!("plot-axes-scale-probability"),
                AxisScale::Probit => tr!("plot-axes-scale-probit"),
                AxisScale::Logit => tr!("plot-axes-scale-logit"),
                other => panic!("not a case of this test: {other:?}"),
            };
            let mut harness = harness(|spec| {
                let axis = &mut first_panel(spec).bottom;
                axis.auto_range = false;
                axis.range_min = Some(low);
                axis.range_max = Some(high);
            });
            harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
            publish_bottom_bounds(&context, &harness, (0.2, 0.8));
            pick_scale(
                &context,
                &mut harness,
                &tr!("plot-axes-scale-linear"),
                &label,
            );
            let axis = harness.draft().panels[0].bottom.clone();
            let case = format!("{scale:?} {low}..{high}");
            assert_eq!(axis.scale, scale, "{case}");
            if back_to_auto {
                // Back to Auto, then frozen with the computed range as the Auto
                // button does (#529): never the typed one.
                assert!(
                    axis.auto_range || (axis.range_min, axis.range_max) != (Some(low), Some(high)),
                    "{case}: back to Auto"
                );
            } else {
                assert_eq!(
                    (axis.range_min, axis.range_max),
                    (Some(low), Some(high)),
                    "{case}"
                );
            }
            harness.state.close_plot_settings();
            harness.state.dispatch(Action::Undo);
            let undone = harness.model().panels[0].bottom.clone();
            assert_eq!(undone.scale, AxisScale::Linear, "{case}: one entry");
            assert_eq!(undone.range_min, Some(low), "{case}: one entry");
        }
    }

    /// #655, #656, #684: picking a logarithmic scale puts the axis back on
    /// Auto, a range above 0 included. The same for Log10, Ln and Log2.
    /// Witness: `set_scale` testing the domain of `Log` alone.
    #[test]
    fn picking_a_log_scale_puts_the_axis_back_to_auto() {
        let context = stokesforge_ui_testkit::context();
        for scale in [
            stokesforge_plot::AxisScale::Log,
            stokesforge_plot::AxisScale::Ln,
            stokesforge_plot::AxisScale::Log2,
        ] {
            let label = match scale {
                stokesforge_plot::AxisScale::Log => tr!("plot-axes-scale-log10"),
                stokesforge_plot::AxisScale::Ln => tr!("plot-axes-scale-ln"),
                _ => tr!("plot-axes-scale-log2"),
            };
            for (low, high, back_to_auto) in
                [(-10.0, 100.0, true), (0.0, 100.0, true), (2.0, 50.0, true)]
            {
                let mut harness = harness(|spec| {
                    let axis = &mut first_panel(spec).bottom;
                    axis.auto_range = false;
                    axis.range_min = Some(low);
                    axis.range_max = Some(high);
                });
                harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
                // The data bounds the Auto range shows once the scale is picked.
                publish_bottom_bounds(&context, &harness, (1.0, 100.0));
                pick_scale(
                    &context,
                    &mut harness,
                    &tr!("plot-axes-scale-linear"),
                    &label,
                );
                let axis = harness.draft().panels[0].bottom.clone();
                let case = format!("{scale:?} {low}..{high}");
                assert_eq!(axis.scale, scale, "{case}");
                // Back to Auto, the range is the computed one, frozen as the Auto
                // button does (#529): above 0. Kept, it is the typed one.
                if back_to_auto {
                    assert!(
                        axis.range_min.is_some_and(|bound| bound > 0.0),
                        "{case}: computed bounds, got {:?}",
                        axis.range_min
                    );
                } else {
                    assert_eq!(
                        (axis.range_min, axis.range_max),
                        (Some(low), Some(high)),
                        "{case}: kept"
                    );
                }
                harness.state.close_plot_settings();
                harness.state.dispatch(Action::Undo);
                let undone = harness.model().panels[0].bottom.clone();
                assert_eq!(
                    undone.scale,
                    stokesforge_plot::AxisScale::Linear,
                    "{case}: one entry"
                );
                assert_eq!(undone.range_min, Some(low), "{case}: one entry");
            }
        }
    }

    /// #684: Probit then back to Linear on x = 0.5, 2, 20 frames the data again
    /// (the Linear frame holds 2 and 20), not the 0.01..0.99 that Probit froze;
    /// one Ctrl+Z undoes the pick. Witness: `set_scale` keeping a frozen range
    /// that is valid on the new scale.
    #[test]
    fn probit_then_linear_frames_the_data_again() {
        use stokesforge_plot::AxisScale;
        let context = stokesforge_ui_testkit::context();
        let mut project = Project::new("Properties").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, None).unwrap();
        let sheet = project.add_worksheet(book, None).unwrap();
        let x = project
            .add_column(sheet, None, None, Column::from_f64(&[0.5, 2.0, 20.0]))
            .unwrap();
        let y = project
            .add_column(sheet, None, None, Column::from_f64(&[1.0, 2.0, 3.0]))
            .unwrap();
        let mut panel = PanelSpec::at(0, 0);
        panel.series.push(SeriesSpec::new_xy(x, y));
        let graph = project
            .add_graph(root, None, PlotSpec::default().with_panels(panel))
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut harness = Harness {
            state,
            graph,
            _session: session,
        };
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        pick_scale(
            &context,
            &mut harness,
            &tr!("plot-axes-scale-linear"),
            &tr!("plot-axes-scale-probit"),
        );
        let probit = harness.model().panels[0].bottom.clone();
        assert_eq!(probit.scale, AxisScale::Probit);
        assert!(
            probit.range_max.is_some_and(|high| high < 1.0),
            "{probit:?}"
        );
        pick_scale(
            &context,
            &mut harness,
            &tr!("plot-axes-scale-probit"),
            &tr!("plot-axes-scale-linear"),
        );
        harness.state.close_plot_settings();
        let linear = harness.model().panels[0].bottom.clone();
        assert_eq!(linear.scale, AxisScale::Linear);
        let (low, high) = (
            linear.range_min.expect("framed"),
            linear.range_max.expect("framed"),
        );
        assert!(low <= 2.0 && high >= 20.0, "{low}..{high}");
        harness.state.dispatch(Action::Undo);
        assert_eq!(
            harness.model().panels[0].bottom.scale,
            AxisScale::Linear,
            "one entry for the whole window"
        );
    }

    /// #529: the Auto button computes the range of the data once, with the
    /// user's margins, and writes it as From / To (it no longer switches the
    /// tracking back on); it **keeps the direction**, in one history entry, and
    /// a second click that computes the same range adds none.
    #[test]
    fn the_auto_button_writes_the_computed_range_once_keeping_the_direction() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let axis = &mut first_panel(spec).bottom;
            axis.auto_range = false;
            axis.inverted = true;
            axis.range_min = Some(20.0);
            axis.range_max = Some(5.0);
        });
        let original = harness.model();
        // The preference reaches the computation: 10 % on the left.
        harness
            .state
            .dispatch(Action::SetAutoMargins(stokesforge_render::AutoMargins {
                left: 10.0,
                right: 0.0,
                bottom: 1.0,
                top: 5.0,
            }));
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let button = |harness: &mut Harness| {
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            in_the_row(
                &painted,
                &tr!("plot-axes-from"),
                &tr!("plot-axes-from-auto"),
            )
            .center
        };
        let at = button(&mut harness);
        click(&context, at, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let axis = harness.model().panels[0].bottom.clone();
        assert!(!axis.auto_range, "written, not tracking");
        assert!(axis.inverted, "the direction is kept");
        // Data 0..1, inverted axis: the stored bounds follow the direction and
        // `Left` (10 %) is the left edge of the frame, here the high bound.
        let (from, to) = (axis.range_min.unwrap(), axis.range_max.unwrap());
        assert!(from > to, "display order: {from} {to}");
        assert!((from - 1.1).abs() < 1e-9 && to.abs() < 1e-9, "{from} {to}");
        // Same range computed again: no new entry.
        let at = button(&mut harness);
        click(&context, at, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single history entry");
    }

    /// Clicks the Auto button of the From / To row of the open page.
    fn click_auto(context: &egui::Context, harness: &mut Harness) {
        let painted = paint_window(context, &mut harness.state, Vec::new());
        let at = in_the_row(
            &painted,
            &tr!("plot-axes-from"),
            &tr!("plot-axes-from-auto"),
        )
        .center;
        click(context, at, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
    }

    /// #583: a typed From / To is published as a range written on that field
    /// of that layer, for the app to drop its zoom.
    #[test]
    fn a_typed_bound_publishes_a_range_write_on_its_axis() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        publish_bottom_bounds(&context, &harness, (5.0, 20.0));
        paint_window(&context, &mut harness.state, Vec::new());
        assert!(take_range_writes().is_empty(), "nothing typed yet");
        type_into(&context, &mut harness, "5", "3");
        assert_eq!(
            take_range_writes(),
            vec![(harness.graph, 0, stokesforge_plot::AxisSide::Bottom)]
        );
        harness.state.close_plot_settings();
    }

    /// #655: leaving a typed From / To field (Tab, click on an empty area) keeps
    /// the value exactly as Enter and OK do, on a log axis under Auto and on a
    /// linear frozen one; the field still shows it afterwards.
    /// Witness: the draft resync of `begin_plot_edit` (`state.rs`).
    #[test]
    fn leaving_a_typed_bound_keeps_it() {
        let context = stokesforge_ui_testkit::context();
        for (leave, redo) in [
            (Leave::Tab, false),
            (Leave::EmptyArea, false),
            (Leave::Tab, true),
            (Leave::EmptyArea, true),
        ] {
            for (log, frozen) in [(true, false), (false, false), (false, true), (true, true)] {
                let mut harness = harness(|spec| {
                    let axis = &mut first_panel(spec).bottom;
                    axis.scale = if log {
                        stokesforge_plot::AxisScale::Log
                    } else {
                        stokesforge_plot::AxisScale::Linear
                    };
                    if frozen {
                        axis.auto_range = false;
                        axis.range_min = Some(5.0);
                        axis.range_max = Some(20.0);
                    }
                });
                harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
                publish_bottom_bounds(&context, &harness, (5.0, 20.0));
                let case = format!("{leave:?} redo={redo} log={log} frozen={frozen}");
                type_and_leave(&context, &mut harness, "5", "0.1", leave, redo);
                assert_eq!(
                    harness.model().panels[0].bottom.range_min,
                    Some(0.1),
                    "{case}: model"
                );
                assert_eq!(
                    harness.draft().panels[0].bottom.range_min,
                    Some(0.1),
                    "{case}: draft"
                );
                let painted = paint_window(&context, &mut harness.state, Vec::new());
                assert!(is_painted(&painted, "0.1"), "{case}: field shows 0.1");
                harness.state.close_plot_settings();
            }
        }
    }

    /// #583: the Auto button publishes too, even when the range it writes is
    /// the one already stored (no history entry, but the zoom goes).
    #[test]
    fn the_auto_button_publishes_even_when_nothing_changes() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        click_auto(&context, &mut harness);
        assert_eq!(take_range_writes().len(), 1, "first click");
        let before = harness.model();
        click_auto(&context, &mut harness);
        assert_eq!(harness.model(), before, "witness: nothing changed");
        assert_eq!(
            take_range_writes(),
            vec![(harness.graph, 0, stokesforge_plot::AxisSide::Bottom)]
        );
        harness.state.close_plot_settings();
    }

    /// #583: any other setting of the page keeps the zoom.
    #[test]
    fn another_axis_setting_publishes_no_range_write() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Axis);
        let before = harness.model();
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-axis"));
        assert_ne!(harness.model(), before, "witness: the setting committed");
        assert!(take_range_writes().is_empty());
        harness.state.close_plot_settings();
    }

    /// #583: on the Top page of an overlaid layer with its own scale, the range
    /// is that layer's bottom one, whose zoom is the one to drop.
    #[test]
    fn the_range_of_an_overlaid_layers_top_page_is_its_own_bottom() {
        let context = stokesforge_ui_testkit::context();
        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
        let mut harness = open_with_overlay(overlay, 1, Some(PlotAxis::Top), |_| {});
        click_auto(&context, &mut harness);
        assert_eq!(
            take_range_writes(),
            vec![(harness.graph, 1, stokesforge_plot::AxisSide::Bottom)]
        );
        harness.state.close_plot_settings();
    }

    /// #344: the "Advanced" settings (length of tick marks, width) are written
    /// into the axis; emptying a field makes it Auto; they are specific to the
    /// chosen axis.
    #[test]
    fn advanced_tick_settings_are_written_per_axis() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        harness.show(AxisSection::Ticks);
        let open = scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let pos = text_exact(&open, &tr!("common-advanced")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let painted = scroll_down(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-gridlines"),
        );
        let field = in_the_row(&painted, &tr!("plot-axes-tick-length"), &tr!("common-auto")).center;
        click(&context, field, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("9".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(&context, &mut harness.state, Vec::new());
        let first_panel = &harness.model().panels[0];
        assert_eq!(first_panel.bottom.tick_length, Some(9.0));
        assert_eq!(
            first_panel.left.tick_length, None,
            "specific to the bottom axis"
        );
        assert_eq!(first_panel.bottom.minor_tick_length, None);
        assert_eq!(first_panel.bottom.tick_width, None);
    }

    /// #344: ticks and their direction are set per axis, mirrors included;
    /// a mirror turned off or ticks turned off gray out the direction choice.
    #[test]
    fn ticks_and_their_direction_are_set_per_axis() {
        let context = stokesforge_ui_testkit::context();
        // The top mirror, short page: all the controls are painted.
        let mut harness = harness(|spec| first_panel(spec).top.mirror = true);
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Top));
        harness.show(AxisSection::Ticks);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-axes-show-ticks")));
        assert!(is_painted(&painted, &tr!("plot-axes-tick-direction")));
        click_label(&context, &mut harness.state, &tr!("plot-axes-tick-in"));
        assert_eq!(
            harness.model().panels[0].top.tick_direction,
            TickDirection::In
        );
        click_label(&context, &mut harness.state, &tr!("plot-axes-tick-both"));
        assert_eq!(
            harness.model().panels[0].top.tick_direction,
            TickDirection::Both
        );
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(!harness.model().panels[0].top.ticks);
        click_label(&context, &mut harness.state, &tr!("plot-axes-tick-in"));
        assert_eq!(
            harness.model().panels[0].top.tick_direction,
            TickDirection::Both,
            "ticks off: the direction choice is grayed out"
        );
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(harness.model().panels[0].top.ticks);
        click_label(&context, &mut harness.state, &tr!("plot-axes-tick-in"));
        assert_eq!(
            harness.model().panels[0].top.tick_direction,
            TickDirection::In
        );

        // Minor ticks: on by default, independent of the major tick marks.
        assert!(is_painted(&painted, &tr!("plot-axes-show-minor-ticks")));
        assert!(harness.model().panels[0].top.minor_ticks);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-minor-ticks"),
        );
        assert!(!harness.model().panels[0].top.minor_ticks);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-minor-ticks"),
        );
        assert!(harness.model().panels[0].top.minor_ticks);
        click_label(&context, &mut harness.state, &tr!("plot-axes-show-ticks"));
        assert!(!harness.model().panels[0].top.ticks);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-axes-show-minor-ticks"),
        );
        assert!(
            !harness.model().panels[0].top.minor_ticks,
            "without major tick marks, the minor ticks can still be set"
        );
    }

    /// #124: the page picks the draft's layer; the first layer
    /// serves as a witness that must stay unchanged after the click on the grid.
    #[test]
    fn the_layer_page_commits_only_the_chosen_layer() {
        let mut harness = harness(|spec| {
            first_panel(spec).bottom.grid = false;
            let mut second = PanelSpec::at(0, 1);
            second.title = "Chosen layer".into();
            second.bottom.grid = false;
            spec.panels.push(second);
        });
        harness.open(PlotSettingsTab::PlotArea, None);
        harness.state.plot_edit_mut().unwrap().selected_panel = usize::MAX;
        let original = harness.model();
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, "Chosen layer"));
        assert_eq!(harness.state.plot_edit().unwrap().selected_panel, 1);
        assert_eq!(
            harness.model(),
            original,
            "the choice alone commits nothing"
        );

        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-area-gridlines-vertical"),
        );
        let after = harness.model();
        // The edit freezes the Auto axes that have data (#529): the ranges
        // are the only thing layer 1 gains.
        let mut expected = original.panels[0].clone();
        expected.bottom = after.panels[0].bottom.clone();
        expected.left = after.panels[0].left.clone();
        // ... and the bars' width (#634).
        for (e, a) in expected.series.iter_mut().zip(&after.panels[0].series) {
            e.bar_width = a.bar_width;
            e.bar_width_auto = a.bar_width_auto;
        }
        assert!(!expected.bottom.auto_range && !expected.left.auto_range);
        assert_eq!(after.panels[0], expected);
        assert!(
            after.panels[1].bottom.grid,
            "the click committed the chosen layer"
        );
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "the commit stays undoable");
    }

    /// #169: the chosen axis is the active tab of a `tab_strip` (bold
    /// and accent), the chosen series a bold list row, and the
    /// "Line" / "Symbol" sections bold titles — no longer selectable
    /// buttons nor ordinary labels preceded by a rule.
    /// Witnesses: the unchosen axis and series stay in normal weight.
    #[test]
    fn the_chosen_axis_is_a_tab_and_the_chosen_series_a_list_row() {
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            panel.series[0].name = "First".into();
            // The Symbol section exists only for a type that draws symbols.
            panel.series[0].plot_type = PlotType::LineScatter;
            let mut second = panel.series[0].clone();
            second.name = "Second".into();
            panel.series.push(second);
        });
        let context = stokesforge_ui_testkit::context();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Left));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let left = text_exact(&painted, &axis_row(PlotAxis::Left));
        assert!(left.bold, "the chosen axis is bold");
        let bottom = text_exact(&painted, &axis_row(PlotAxis::Bottom));
        assert!(!bottom.bold, "witness: the unchosen axis");

        harness.open(PlotSettingsTab::Series, None);
        harness.state.plot_edit_mut().unwrap().selected_series = 1;
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let spec = harness.draft();
        let tree = harness.state.tree();
        let label = |index: usize| {
            series_list_label(
                tree,
                &spec.panels[0].series[index],
                &spec.panels[0].legend.text,
            )
        };
        let rows = |index: usize| -> Vec<&Text> {
            painted.iter().filter(|t| t.text == label(index)).collect()
        };
        assert!(
            rows(1).iter().any(|t| t.bold),
            "the chosen series is a bold row: {:?}",
            rows(1)
        );
        assert!(
            rows(0).iter().all(|t| !t.bold),
            "witness: the unchosen series"
        );
        for section in [
            tr!("plot-series-line-section"),
            tr!("plot-series-symbol-section"),
        ] {
            assert!(
                painted.iter().any(|t| t.text == section && t.bold),
                "{section}: a bold section title"
            );
        }
    }

    /// #124: the early return on an empty list must leave the
    /// dialog open; a non-empty list bounds the selection without writing
    /// the graph, then its editor changes only the chosen series.
    #[test]
    fn the_series_page_bounds_the_selection_and_keeps_the_empty_case() {
        let mut empty = harness(|spec| first_panel(spec).series.clear());
        empty.open(PlotSettingsTab::Series, None);
        empty.state.plot_edit_mut().unwrap().selected_series = usize::MAX;
        let original = empty.model();
        let painted = paint_window(
            &stokesforge_ui_testkit::context(),
            &mut empty.state,
            Vec::new(),
        );
        assert!(is_painted(&painted, &tr!("plot-series-empty")));
        assert!(!is_painted(&painted, &tr!("plot-series-show")));
        assert_eq!(empty.model(), original);
        assert!(empty.state.plot_settings().is_some());
        assert_eq!(empty.state.plot_edit().unwrap().selected_series, usize::MAX);

        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            panel.series[0].name = "First".into();
            let mut second = panel.series[0].clone();
            second.name = "Second".into();
            panel.series.push(second);
        });
        harness.open(PlotSettingsTab::Series, None);
        harness.state.plot_edit_mut().unwrap().selected_series = usize::MAX;
        let original = harness.model();
        let context = stokesforge_ui_testkit::context();
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.state.plot_edit().unwrap().selected_series, 1);
        assert_eq!(harness.model(), original);
        click_label(
            &context,
            &mut harness.state,
            &tr!("plot-series-show-in-legend"),
        );
        let after = harness.model();
        assert_eq!(after.panels[0].series[0], original.panels[0].series[0]);
        assert!(!after.panels[0].series[1].show_in_legend);
        assert_eq!(after.panels[0].series[1].name, "Second");
    }

    /// #510: the page chosen in the Series list is handed to the app once per
    /// change, as the graph selection (the group, then a curve), and closing
    /// the window forgets it so that reopening selects again. Witness: drop
    /// the `publish_list_selection` call after `curve_settings_page`.
    #[test]
    fn the_series_list_choice_becomes_the_selection_of_the_graph() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model]);
        });
        let context = stokesforge_ui_testkit::context();
        let graph = harness.graph;
        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 0;
            edit.selected_group = Some(1);
        }
        paint_window(&context, &mut harness.state, Vec::new());
        let group = stokesforge_plot::SeriesGroupRef { panel: 0, group: 1 };
        assert_eq!(
            take_list_selection(),
            Some((
                graph,
                T::SeriesGroup(group),
                Vec::new(),
                Some(T::SeriesGroup(group))
            ))
        );
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(take_list_selection(), None, "once per change");
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 1;
            edit.selected_group = None;
        }
        paint_window(&context, &mut harness.state, Vec::new());
        let curve = stokesforge_plot::SeriesRef { panel: 0, index: 1 };
        assert_eq!(
            take_list_selection(),
            Some((graph, T::Series(curve), Vec::new(), Some(T::Series(curve))))
        );
        harness.state.close_plot_settings();
        paint_window(&context, &mut harness.state, Vec::new());
        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 1;
            edit.selected_group = None;
        }
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            take_list_selection(),
            Some((graph, T::Series(curve), Vec::new(), Some(T::Series(curve)))),
            "reopening selects the row again"
        );
    }

    /// #705: the curves selected together in the Series list reach the graph
    /// as one set: the lead and the ranks of the others. Witness: `list_others`
    /// left empty in the body.
    #[test]
    fn the_series_list_set_reaches_the_graph() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model.clone(), model]);
        });
        let context = stokesforge_ui_testkit::context();
        let graph = harness.graph;
        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 2;
            edit.selected_group = None;
            edit.series_click.selection = [0, 2].into_iter().collect();
            edit.series_click.anchor = Some(0);
        }
        paint_window(&context, &mut harness.state, Vec::new());
        let lead = stokesforge_plot::SeriesRef { panel: 0, index: 2 };
        assert_eq!(
            take_list_selection(),
            Some((
                graph,
                T::Series(lead),
                vec![T::Series(stokesforge_plot::SeriesRef {
                    panel: 0,
                    index: 0
                })],
                Some(T::Series(stokesforge_plot::SeriesRef {
                    panel: 0,
                    index: 0
                }))
            ))
        );
    }

    /// #705: the Series list hands its others over in the order they were
    /// added, not in list order, so that the figure gives the lead to the curve
    /// added last. Witness: the sort of `list_others` by `added` removed: the
    /// ranks come back as [0, 2].
    #[test]
    fn the_series_list_hands_its_set_over_in_the_order_of_addition() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model.clone(), model]);
        });
        let context = stokesforge_ui_testkit::context();
        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 1;
            edit.selected_group = None;
            edit.series_click.selection = [0, 1, 2].into_iter().collect();
            edit.series_click.anchor = Some(1);
            edit.series_click.added = vec![2, 0, 1];
        }
        paint_window(&context, &mut harness.state, Vec::new());
        let (_, _, others, _) = take_list_selection().expect("handed over");
        let rank = |index| T::Series(stokesforge_plot::SeriesRef { panel: 0, index });
        assert_eq!(others, vec![rank(2), rank(0)]);
    }

    /// #177–#179: the series have their window — the graph's strip no longer
    /// offers them — whose group page (#510) shows the group of the chosen
    /// header; choosing a color gradient spreads it at once over its own
    /// series only (no "Apply" button, #213), down to the model. A curve page
    /// has no gradient.
    #[test]
    fn the_series_window_sets_a_group_and_applies_a_color_gradient_to_it() {
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model.clone()]);
            panel.push_series_batch(vec![model]);
        });
        let context = stokesforge_ui_testkit::context();

        harness.open(PlotSettingsTab::Graph, None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &PlotSettingsTab::Series.label()));

        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 0;
            edit.selected_group = Some(1);
        }
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &PlotSettingsTab::Graph.label()));
        assert!(is_painted(&painted, &tr!("curve-group-name-field")));
        assert!(
            !is_painted(&painted, &tr!("plot-series-plot-type")),
            "the type is a curve's: not on the group page"
        );
        let original = harness.model();

        // #213: a new group has no color gradient — the list is empty (no
        // gradient name painted), nothing is colored — and, since the group is
        // set as a whole, the individual color is not offered.
        assert!(harness.model().panels[0].group_gradients.is_empty());
        assert!(!is_painted(&painted, &tr!("curve-gradient-blue-red")));
        assert!(!is_painted(&painted, &tr!("plot-series-line-color")));
        assert!(!is_painted(&painted, &tr!("plot-series-symbol-color")));

        // The list has no text to click while it is empty: click it
        // to the left of the Delete button that follows it.
        let open = |context: &egui::Context, state: &mut AppState| {
            let painted = paint_window(context, state, Vec::new());
            let pos = text_exact(&painted, &tr!("curve-gradient-delete")).center;
            click(
                context,
                pos - egui::vec2(70.0, 0.0),
                egui::PointerButton::Primary,
                |ui| run_window(ui.ctx(), state, &mut None),
            );
        };
        open(&context, &mut harness.state);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &tr!("curve-gradient-blue-red")),
            "the list opens on its color gradients"
        );
        assert_eq!(harness.model(), original, "opening the list colors nothing");
        click_label(
            &context,
            &mut harness.state,
            &tr!("curve-gradient-black-red"),
        );
        let after = harness.model();
        let colors: Vec<&str> = after.panels[0]
            .series
            .iter()
            .map(|s| s.line.color.as_str())
            .collect();
        assert_eq!(colors[..2], ["#000000", "#ff0000"]);
        assert_eq!(
            after.panels[0].series[2], original.panels[0].series[2],
            "the series of another group is untouched"
        );
        assert_eq!(
            after.panels[0].group_gradient(1).map(<[String]>::len),
            Some(2),
            "the group keeps its color gradient"
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, &tr!("curve-gradient-black-red")),
            "the list shows the group's color gradient"
        );

        // #213: the color swatch of an entry is clicked like its name.
        open(&context, &mut harness.state);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let name = text_exact(&painted, &tr!("curve-gradient-black-blue")).center;
        click(
            &context,
            name - egui::vec2(80.0, 0.0),
            egui::PointerButton::Primary,
            |ui| run_window(ui.ctx(), &mut harness.state, &mut None),
        );
        let colors: Vec<String> = harness.model().panels[0]
            .series
            .iter()
            .map(|s| s.line.color.clone())
            .collect();
        assert_eq!(colors[..2], ["#000000", "#0000ff"], "click on the swatch");

        // The page of a member: the individual color comes back, no gradient.
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_group = None;
            edit.selected_series = 1;
        }
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-series-line-color")));
        assert!(!is_painted(&painted, &tr!("curve-colors-section")));

        // A series outside any group has no gradient to set, but its color.
        harness.state.plot_edit_mut().unwrap().selected_series = 2;
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &tr!("curve-colors-section")));
        assert!(is_painted(&painted, &tr!("plot-series-line-color")));
    }

    /// #124: checks the return of the graph page up to the common
    /// commit, in addition to the local test of `formula_field`. A keystroke must
    /// only change the draft, then a click elsewhere in the page
    /// must reach the model without closing the dialog.
    #[test]
    fn the_graph_title_commits_after_focus_loss() {
        let mut harness = harness(|spec| spec.title = "Initial title".into());
        harness.open(PlotSettingsTab::Graph, None);
        let original = harness.model();
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, "Initial title");
        image(&context, vec![egui::Event::Text("Z".into())], |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None);
        });
        let typed = harness.draft().title;
        assert!(typed.contains('Z'), "the keystroke reached the draft");
        assert_eq!(harness.model(), original, "no commit while typing");
        click_label(&context, &mut harness.state, &tr!("plot-title-color"));
        assert_eq!(harness.model().title, typed);
        assert!(
            harness.state.plot_settings().is_some(),
            "the commit comes from the open page"
        );
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original);
    }

    // -- When the draft is committed ----------------------------------------

    /// Clicks in the numeric field that displays `value` (focus, whole text
    /// selected), then returns the field's center for the rest of the gesture.
    fn focus_field(context: &egui::Context, state: &mut AppState, value: &str) -> egui::Pos2 {
        let painted = paint_window(context, state, Vec::new());
        // The window may have opened on this field: a click in it would only
        // place the cursor, not select the value.
        if let Some(id) = context.memory(|memory| memory.focused()) {
            context.memory_mut(|memory| memory.surrender_focus(id));
        }
        let center = text_exact(&painted, value).center;
        click(context, center, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        center
    }

    fn one_frame(context: &egui::Context, state: &mut AppState, events: Vec<egui::Event>) {
        image(context, events, |ui| run_window(ui.ctx(), state, &mut None));
    }

    /// A typed number commits the draft only on Enter (S-N3) — as long as the
    /// field is open, neither the draft nor the model moves; on Enter,
    /// the model takes the draft. Line width (series) and minimum
    /// bound (axis).
    #[test]
    fn a_typed_number_is_committed_only_on_enter() {
        struct Case {
            tab: PlotSettingsTab,
            axis: Option<PlotAxis>,
            value: &'static str,
            typed: &'static str,
            expected: f64,
            read: fn(&PlotSpec) -> f64,
        }
        let cases = [
            Case {
                tab: PlotSettingsTab::Series,
                axis: None,
                value: "2.5",
                typed: "3.5",
                expected: 3.5,
                read: |s| s.panels[0].series[0].line.width,
            },
            Case {
                tab: PlotSettingsTab::Axes,
                axis: Some(PlotAxis::Left),
                value: "-3.5",
                typed: "-1",
                expected: -1.0,
                read: |s| s.panels[0].left.range_min.unwrap(),
            },
        ];
        for Case {
            tab,
            axis,
            value,
            typed,
            expected,
            read,
        } in cases
        {
            let mut harness = harness(|spec| {
                first_panel(spec).series[0].line.width = 2.5;
                let left = &mut first_panel(spec).left;
                left.auto_range = false;
                left.range_min = Some(-3.5);
                left.range_max = Some(12.5);
            });
            harness.open(tab, axis);
            let before = read(&harness.model());
            assert_eq!(Ok(before), value.parse(), "{tab:?}: the displayed value");
            let context = stokesforge_ui_testkit::context();
            focus_field(&context, &mut harness.state, value);
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text(typed.into())],
            );
            one_frame(&context, &mut harness.state, Vec::new());
            assert_eq!(
                read(&harness.draft()),
                before,
                "{tab:?}: committed on keystroke"
            );
            assert_eq!(read(&harness.model()), before, "{tab:?}: model touched");

            one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
            assert_eq!(read(&harness.draft()), expected, "{tab:?}: Enter");
            assert_eq!(read(&harness.model()), expected, "{tab:?}: model");
        }
    }

    /// Wheel over the list field: one notch = the neighboring proposed value
    /// (2.5 → 3 → 4, then 4 at the ends); three notches in a row make
    /// **one** history entry, a single Undo gives back the previous value.
    #[test]
    fn wheel_notches_make_only_one_history_entry() {
        let mut harness = harness(|spec| first_panel(spec).series[0].line.width = 2.5);
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        focus_field(&context, &mut harness.state, "2.5");
        let notch = || {
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        for _ in 0..3 {
            one_frame(&context, &mut harness.state, notch());
        }
        one_frame(&context, &mut harness.state, Vec::new());
        let width = |spec: &PlotSpec| spec.panels[0].series[0].line.width;
        assert_eq!(width(&harness.draft()), 4.0);
        harness.state.close_plot_settings();
        assert_eq!(width(&harness.model()), 4.0);
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single Undo");
    }

    // -- A draft belongs to the target it was typed for (#498) --------------

    /// A graph whose Bottom and Left axes are fixed, with distinct bounds.
    fn two_fixed_axes() -> Harness {
        harness(|spec| {
            let panel = first_panel(spec);
            panel.bottom.auto_range = false;
            panel.bottom.range_min = Some(-3.5);
            panel.bottom.range_max = Some(12.5);
            panel.left.auto_range = false;
            panel.left.range_min = Some(7.25);
            panel.left.range_max = Some(20.5);
        })
    }

    /// Bottom From typed without Enter, then a click on the Left tab: the
    /// number is applied to Bottom (one undo step), Left is untouched and is
    /// the page that opens. Witness: `*chosen_axis = axis` before the page.
    #[test]
    fn a_number_typed_on_one_axis_is_applied_there_when_another_axis_is_clicked() {
        let mut harness = two_fixed_axes();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        focus_field(&context, &mut harness.state, "-3.5");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("550".into())],
        );
        click_node(&context, &mut harness.state, 0, &axis_row(PlotAxis::Left));
        let panel = |spec: &PlotSpec| spec.panels[0].clone();
        let after = panel(&harness.model());
        assert_eq!(
            after.bottom.range_min,
            Some(550.0),
            "Bottom took the number"
        );
        assert_eq!(after.left, panel(&original).left, "Left is untouched");
        assert_eq!(harness.state.plot_settings().unwrap().axis, PlotAxis::Left);
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(
            harness.model().panels[0].bottom,
            panel(&original).bottom,
            "one undo step gives Bottom back"
        );
    }

    /// An unreadable draft and a click on another axis: the switch is
    /// cancelled, the field stays open with its text and the red rule.
    /// Witness: drop the cancel (`Pick::refused`).
    #[test]
    fn an_unreadable_draft_blocks_the_switch_to_another_axis() {
        let mut harness = two_fixed_axes();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        focus_field(&context, &mut harness.state, "-3.5");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("abc".into())],
        );
        click_node(&context, &mut harness.state, 0, &axis_row(PlotAxis::Left));
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            harness.state.plot_settings().unwrap().axis,
            PlotAxis::Bottom,
            "still on Bottom"
        );
        assert_eq!(harness.model(), original, "nothing changed");
        assert!(
            is_painted(&painted, "abc"),
            "the draft is still shown: {painted:?}"
        );
        assert!(
            context.memory(|memory| memory.focused()).is_some(),
            "the field has the focus back"
        );
    }

    /// The same for the main tabs: Bottom From typed, a click on Legend.
    /// Witness: `chosen_tab` applied before the page.
    #[test]
    fn a_number_typed_on_the_axes_page_is_applied_when_another_main_tab_is_clicked() {
        let mut harness = two_fixed_axes();
        harness.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        let context = stokesforge_ui_testkit::context();
        focus_field(&context, &mut harness.state, "-3.5");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("550".into())],
        );
        click_label(
            &context,
            &mut harness.state,
            &PlotSettingsTab::Legend.label(),
        );
        assert_eq!(harness.model().panels[0].bottom.range_min, Some(550.0));
        assert_eq!(
            harness.state.plot_settings().unwrap().tab,
            PlotSettingsTab::Legend
        );
    }

    /// The layer combo is a target pick outside any target page (#521):
    /// a number typed in the Legend page of layer 1 (no Enter), then layer 2
    /// picked in the combo. Layer 2 must stay untouched; the typed number is
    /// committed into layer 1 (opening the combo takes the focus away from the
    /// field), never lost silently or written into layer 2. No gap found.
    #[test]
    fn a_number_typed_for_one_layer_never_reaches_another_when_the_layer_is_picked() {
        let mut harness = harness(|spec| {
            two_layers(spec, false);
            first_panel(spec).legend.frame_width = Some(1.75);
        });
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        focus_field(&context, &mut harness.state, "1.75");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("12".into())],
        );
        let layer_1 = tr!("object-manager-layer", index = 1);
        let layer_2 = tr!("object-manager-layer", index = 2);
        click_label(&context, &mut harness.state, &layer_1);
        click_label(&context, &mut harness.state, &layer_2);
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(
            harness.state.plot_edit().unwrap().selected_panel,
            1,
            "the combo switched to layer 2"
        );
        let model = harness.model();
        assert_eq!(model.panels[1], original.panels[1], "layer 2 is untouched");
        let draft = harness.draft();
        assert_eq!(draft.panels[1], original.panels[1], "layer 2 draft");
        assert_eq!(
            draft.panels[0].legend.frame_width,
            Some(12.0),
            "the combo click commits the typed number into layer 1"
        );
        assert_eq!(model.panels[0].legend.frame_width, Some(12.0));
    }

    // -- Bins and bar width (#359) -----------------------------------------

    /// The graph of the tests below: one series of type `plot_type`.
    fn typed_harness(plot_type: PlotType) -> Harness {
        let mut harness = harness(|spec| first_panel(spec).series[0].plot_type = plot_type);
        harness.open(PlotSettingsTab::Series, None);
        harness
    }

    /// The "Auto (...)" text of the bar width, if painted.
    fn auto_width_text(painted: &[Text]) -> Option<&Text> {
        painted.iter().find(|t| t.text.ends_with(" (auto)"))
    }

    /// Types `typed` in the field showing `value`, then Enter.
    fn type_in(harness: &mut Harness, context: &egui::Context, value: &str, typed: &str) {
        focus_field(context, &mut harness.state, value);
        one_frame(
            context,
            &mut harness.state,
            vec![egui::Event::Text(typed.into())],
        );
        one_frame(context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(context, &mut harness.state, Vec::new());
    }

    /// The Symbol section (#547) is painted exactly when the type draws
    /// symbols, and its "Symbol every" row is greyed with Shape None.
    #[test]
    fn the_symbol_section_follows_the_plot_type() {
        let context = stokesforge_ui_testkit::context();
        let section = tr!("plot-series-symbol-section");
        let every = tr!("plot-series-symbol-every");
        for plot_type in [
            PlotType::Line,
            PlotType::Scatter,
            PlotType::LineScatter,
            PlotType::Bar,
            PlotType::Histogram,
            PlotType::ErrorBar,
        ] {
            let mut harness = typed_harness(plot_type.clone());
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            let shown = plot_type.draws_symbols();
            assert_eq!(is_painted(&painted, &section), shown, "{plot_type:?}");
            assert_eq!(is_painted(&painted, &every), shown, "{plot_type:?}: every");
        }
    }

    /// Bins (Histogram only) and Width (Bar only): a Line series has neither.
    #[test]
    fn bins_and_width_follow_the_plot_type() {
        let context = stokesforge_ui_testkit::context();
        let bins = tr!("plot-series-bins");
        let width = tr!("plot-series-bar-width");
        for (plot_type, has_bins, has_width) in [
            (PlotType::Line, false, false),
            (PlotType::Bar, false, true),
            (PlotType::Histogram, true, false),
        ] {
            let mut harness = typed_harness(plot_type.clone());
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(is_painted(&painted, &bins), has_bins, "{plot_type:?}: Bins");
            assert_eq!(
                is_painted(&painted, &width),
                has_width,
                "{plot_type:?}: Width"
            );
        }
    }

    /// Drawing the series page of a Bar or Histogram series writes nothing:
    /// neither Width (still Auto, `None`) nor Bins, in the draft, the model or
    /// the history. (The "Series" tab is not in `PlotSettingsTab::ALL`: the
    /// test of the tabs does not draw it.)
    #[test]
    fn the_bins_and_width_fields_write_nothing_when_only_drawn() {
        for plot_type in [PlotType::Bar, PlotType::Histogram] {
            let mut harness = typed_harness(plot_type.clone());
            let history = harness.state.undo_label();
            let original = harness.model();
            let context = stokesforge_ui_testkit::context();
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            if plot_type == PlotType::Bar {
                assert!(auto_width_text(&painted).is_some(), "Auto (...) painted");
            }
            assert_eq!(harness.draft(), original, "{plot_type:?}: draft");
            assert_eq!(harness.model(), original, "{plot_type:?}: model");
            assert_eq!(
                harness.state.undo_label(),
                history,
                "{plot_type:?}: history"
            );
        }
    }

    /// Typing 25 + Enter sets the bins in the draft and the model, in a single
    /// history entry.
    #[test]
    fn typed_bins_reach_the_model_in_one_history_entry() {
        let mut harness = typed_harness(PlotType::Histogram);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        let default = original.panels[0].series[0]
            .histogram_bins
            .get()
            .to_string();
        type_in(&mut harness, &context, &default, "25");
        let bins = |spec: &PlotSpec| spec.panels[0].series[0].histogram_bins.get();
        assert_eq!(bins(&harness.draft()), 25);
        assert_eq!(bins(&harness.model()), 25);
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single Undo");
    }

    /// 2.5 is refused (red frame, nothing written); 0 and 65537 are clamped
    /// to the bounds (orange frame).
    #[test]
    fn bins_refuse_a_fraction_and_clamp_to_the_bounds() {
        let frames = |context: &egui::Context, harness: &mut Harness, color| {
            let shapes = image(context, Vec::new(), |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            shapes
                .iter()
                .filter(|p| matches!(&p.shape, egui::Shape::Rect(r) if r.stroke.color == color))
                .count()
        };
        // A fresh context per case: the field keeps its text in it.
        let context = stokesforge_ui_testkit::context();
        let mut harness = typed_harness(PlotType::Histogram);
        let original = harness.model();
        let default = original.panels[0].series[0]
            .histogram_bins
            .get()
            .to_string();
        type_in(&mut harness, &context, &default, "2.5");
        assert_eq!(harness.model(), original, "2.5 writes nothing");
        assert_eq!(
            frames(
                &context,
                &mut harness,
                stokesforge_widgets::theme::field_refused_color()
            ),
            1
        );

        let context = stokesforge_ui_testkit::context();
        let mut harness = typed_harness(PlotType::Histogram);
        type_in(&mut harness, &context, &default, "0");
        let bins = |harness: &Harness| harness.model().panels[0].series[0].histogram_bins.get();
        assert_eq!(bins(&harness), 1);
        assert_eq!(
            frames(
                &context,
                &mut harness,
                stokesforge_widgets::theme::field_refused_color()
            ),
            0,
            "a clamp is not a refusal (its orange frame is tested in `field_state`)"
        );

        let context = stokesforge_ui_testkit::context();
        let mut harness = typed_harness(PlotType::Histogram);
        type_in(&mut harness, &context, &default, "65537");
        assert_eq!(bins(&harness), stokesforge_plot::MAX_HISTOGRAM_BINS);
        assert_eq!(
            frames(
                &context,
                &mut harness,
                stokesforge_widgets::theme::field_refused_color()
            ),
            0,
            "a clamp is not a refusal (its orange frame is tested in `field_state`)"
        );
    }

    /// Width: starts Auto (`None`, gray "Auto (...)"), a typed value fixes it,
    /// `auto` and an emptied field give it back; one history entry each.
    #[test]
    fn the_bar_width_goes_from_auto_to_a_value_and_back() {
        let mut harness = typed_harness(PlotType::Bar);
        let context = stokesforge_ui_testkit::context();
        let width = |spec: &PlotSpec| spec.panels[0].series[0].bar_width;
        assert_eq!(width(&harness.model()), None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let auto = auto_width_text(&painted).expect("Auto (...) painted");

        // Auto -> 0.5.
        focus_field(&context, &mut harness.state, &auto.text);
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("0.5".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
        assert_eq!(width(&harness.draft()), Some(0.5));
        assert_eq!(width(&harness.model()), Some(0.5));

        // The word `auto` -> Auto.
        type_in(&mut harness, &context, "0.5", "auto");
        // Auto is written back as the derived width at once (#634): never 0.5.
        assert!(width(&harness.model()).is_some_and(|w| w != 0.5), "`auto`");

        // Two commits (Auto is written back as the derived width, so no
        // « Auto (...) » is left to type over, #634): two Undo give the start
        // back.
        harness.state.close_plot_settings();
        for _ in 0..2 {
            harness.state.dispatch(Action::Undo);
        }
        assert_eq!(width(&harness.model()), None);
        assert!(harness.state.undo_label().is_none(), "history exhausted");
    }

    /// #510 D2: on the group page Bins reach every member (all Histogram) and
    /// Width every member (all Bar); a mixed group shows neither row there.
    /// Witness: « any member » instead of « all members » shows the row of a
    /// mixed group.
    #[test]
    fn bins_and_width_are_copied_to_the_members_of_a_uniform_group() {
        let make = |kind: PlotType, mixed: bool| {
            harness(move |spec| {
                let panel = first_panel(spec);
                let mut model = panel.series[0].clone();
                panel.series.clear();
                let mut series = Vec::new();
                for _ in 0..3 {
                    model.plot_type = kind.clone();
                    series.push(model.clone());
                }
                if mixed {
                    series[2].plot_type = PlotType::Line;
                }
                panel.push_series_batch(series);
            })
        };
        let group_page = |harness: &mut Harness| {
            harness.open(PlotSettingsTab::Series, None);
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 0;
            edit.selected_group = Some(1);
        };
        let context = stokesforge_ui_testkit::context();

        let mut histogram = make(PlotType::Histogram, false);
        group_page(&mut histogram);
        let default = histogram.model().panels[0].series[1]
            .histogram_bins
            .get()
            .to_string();
        type_in(&mut histogram, &context, &default, "25");
        let after = histogram.model();
        for member in &after.panels[0].series {
            assert_eq!(member.histogram_bins.get(), 25);
        }

        let mut bar = make(PlotType::Bar, false);
        group_page(&mut bar);
        let painted = paint_window(&context, &mut bar.state, Vec::new());
        let auto = auto_width_text(&painted).expect("Auto (...)").text.clone();
        type_in(&mut bar, &context, &auto, "0.5");
        for member in &bar.model().panels[0].series {
            assert_eq!(member.bar_width, Some(0.5));
        }

        for kind in [PlotType::Histogram, PlotType::Bar] {
            let mut mixed = make(kind, true);
            group_page(&mut mixed);
            let painted = paint_window(&context, &mut mixed.state, Vec::new());
            assert!(!is_painted(&painted, &tr!("plot-series-bins")));
            assert!(!is_painted(&painted, &tr!("plot-series-bar-width")));
            assert!(is_painted(&painted, &tr!("plot-series-axis")), "axis stays");
        }
    }

    // -- Y axis of a series (#358, #769) -----------------------------------

    use stokesforge_core::compose::{is_right_axis_layer, AxisTarget};

    /// Clicking "Right" moves the series to a new right axis layer, in one
    /// history entry: a single Undo gives back the exact graph. The page stays
    /// on the moved curve.
    #[test]
    fn choosing_the_right_axis_moves_the_curve_in_one_history_entry() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        let count = original.panels.len();
        click_label(&context, &mut harness.state, &tr!("plot-axis-right"));
        let after = harness.model();
        assert_eq!(after.panels.len(), count + 1);
        let layer = &after.panels[count];
        assert!(is_right_axis_layer(layer));
        assert_eq!(layer.series, original.panels[0].series[..1]);
        assert!(after.panels[0].series.is_empty());
        let edit = harness.state.plot_edit().unwrap();
        assert_eq!((edit.selected_panel, edit.selected_series), (count, 0));
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single Undo");
    }

    /// Going back to "Left" brings the curve back; the emptied right axis layer
    /// stays with its title and range.
    #[test]
    fn going_back_to_left_keeps_the_right_axis_layer_as_it_was() {
        let mut harness = harness(|spec| {
            stokesforge_core::compose::move_series_to_side(spec, 0, 0, AxisTarget::NewRight)
                .unwrap();
            let axis = &mut spec.panels.get_mut(1).unwrap().left;
            axis.label = "Right title".into();
            axis.auto_range = false;
            (axis.range_min, axis.range_max) = (Some(-1.0), Some(7.0));
        });
        harness.open(PlotSettingsTab::Series, None);
        harness.state.plot_edit_mut().unwrap().selected_panel = 1;
        let context = stokesforge_ui_testkit::context();
        let before = harness.model();
        click_label(&context, &mut harness.state, &tr!("plot-axis-left"));
        let after = harness.model();
        assert_eq!(after.panels.len(), 2);
        assert_eq!(after.panels[0].series, before.panels[1].series);
        assert!(after.panels[1].series.is_empty());
        assert_eq!(after.panels[1].left, before.panels[1].left);
        assert_eq!(harness.state.plot_edit().unwrap().selected_panel, 0);
    }

    /// A graph already written by a command (its ranges frozen, as any graph
    /// on screen) with what `adjust` puts on its one curve, plus its window.
    fn side_harness(adjust: impl FnOnce(&mut PanelSpec)) -> (Harness, egui::Context, PlotSpec) {
        let mut harness = harness(|spec| adjust(first_panel(spec)));
        let spec = harness.model();
        let graph = harness.graph;
        harness.state.dispatch(Action::SetPlotSpec { graph, spec });
        let original = harness.model();
        harness.open(PlotSettingsTab::Series, None);
        (harness, stokesforge_ui_testkit::context(), original)
    }

    /// Three curves drawing three different data, in a named group or alone.
    fn three_curves(panel: &mut PanelSpec, grouped: bool) {
        let a = panel.series[0].clone();
        let mut b = a.clone();
        b.y = a.x.expect("an X column");
        let mut c = a.clone();
        c.x = None;
        panel.series.clear();
        if grouped {
            panel.push_series_batch(vec![a, b, c]);
            panel.group_names.insert(1, "Trio".into());
        } else {
            panel.series.extend([a, b, c]);
        }
    }

    fn select(harness: &mut Harness, layer: usize, rank: usize, group: Option<u32>) {
        let edit = harness.state.plot_edit_mut().expect("draft");
        (edit.selected_panel, edit.selected_series) = (layer, rank);
        edit.selected_group = group;
        edit.series_click = Default::default();
        edit.group_click = Default::default();
    }

    fn choose(harness: &mut Harness, context: &egui::Context, side: &str) {
        click_label(context, &mut harness.state, side);
    }

    /// OK, then the graph is `expected`; with `entries` false, no history entry
    /// was added to the one of the setup.
    fn confirm(harness: &mut Harness, expected: &PlotSpec, entries: bool) {
        harness.state.close_plot_settings();
        assert_eq!(&harness.model(), expected);
        if !entries {
            harness.state.dispatch(Action::Undo);
            assert_eq!(harness.state.undo_label(), None, "no entry added");
        }
    }

    /// #769: Right then Left before OK leaves nothing: a curve alone, a grouped
    /// curve, a whole group with its gradient, a closed frame.
    #[test]
    fn going_right_and_back_before_ok_leaves_nothing() {
        type Setup = fn(&mut PanelSpec);
        let cases: [(&str, Setup, usize, Option<u32>); 5] = [
            ("alone", |_| {}, 0, None),
            ("grouped curve", |p| three_curves(p, true), 1, None),
            (
                "group",
                |p| {
                    three_curves(p, true);
                    assert!(p.set_group_gradient(1, &["#000000", "#ff0000"]));
                },
                0,
                Some(1),
            ),
            (
                // Only the draft as it was keeps its number: a move gives a new one.
                "group before another",
                |p| {
                    three_curves(p, true);
                    let two = p.series[..2].to_vec();
                    p.push_series_batch(two);
                },
                0,
                Some(1),
            ),
            (
                "closed frame",
                |p| (p.top.mirror, p.right.mirror) = (true, true),
                0,
                None,
            ),
        ];
        for (name, setup, rank, group) in cases {
            let (mut harness, context, original) = side_harness(setup);
            select(&mut harness, 0, rank, group);
            choose(&mut harness, &context, &tr!("plot-axis-right"));
            assert_eq!(harness.model().panels.len(), 2, "{name}: moved");
            choose(&mut harness, &context, &tr!("plot-axis-left"));
            assert_eq!(harness.model(), original, "{name}: before OK");
            let edit = harness.state.plot_edit().expect("draft");
            assert_eq!(
                (
                    edit.selected_panel,
                    edit.selected_series,
                    edit.selected_group
                ),
                (0, rank, group),
                "{name}: the page follows back"
            );
            confirm(&mut harness, &original, false);
        }
    }

    /// #769: another edit in between: the way back keeps it and nothing else:
    /// no layer, the curve at its rank and in its group, the mirror back.
    #[test]
    fn going_back_after_another_edit_keeps_only_that_edit() {
        for grouped in [false, true] {
            let (mut harness, context, original) = side_harness(|p| {
                three_curves(p, grouped);
                (p.top.mirror, p.right.mirror) = (true, true);
            });
            select(&mut harness, 0, 1, None);
            choose(&mut harness, &context, &tr!("plot-axis-right"));
            let edit = harness.state.plot_edit_mut().expect("draft");
            let layer = edit.spec.panels.get_mut(1).expect("right layer");
            layer.series[0].line.width = 7.0;
            layer.left.label = "Typed, then dropped".into();
            harness.state.commit_plot_edit();
            choose(&mut harness, &context, &tr!("plot-axis-left"));
            let mut expected = original.clone();
            first_panel(&mut expected).series[1].line.width = 7.0;
            assert_eq!(harness.model(), expected, "grouped: {grouped}");
            assert_eq!(harness.state.plot_edit().unwrap().selected_series, 1);
            confirm(&mut harness, &expected, true);
        }
    }

    /// #769: two curves sent right and brought back, the first one first.
    #[test]
    fn two_curves_brought_back_in_the_other_order_leave_nothing() {
        let (mut harness, context, original) = side_harness(|p| three_curves(p, false));
        select(&mut harness, 0, 0, None);
        choose(&mut harness, &context, &tr!("plot-axis-right"));
        select(&mut harness, 0, 0, None);
        choose(&mut harness, &context, &tr!("plot-axis-right"));
        assert_eq!(harness.model().panels[1].series.len(), 2);
        for _ in 0..2 {
            select(&mut harness, 1, 0, None);
            choose(&mut harness, &context, &tr!("plot-axis-left"));
        }
        assert_eq!(harness.model(), original);
        confirm(&mut harness, &original, false);
    }

    /// #769: once OK validated the move, going back keeps the emptied layer; a
    /// layer that was there when the window opened is kept too.
    #[test]
    fn a_layer_that_was_there_at_opening_stays() {
        let (mut harness, context, _) = side_harness(|_| {});
        choose(&mut harness, &context, &tr!("plot-axis-right"));
        harness.state.close_plot_settings();
        let validated = harness.model();
        // Reopened on the curve of the layer: Left.
        harness.open(PlotSettingsTab::Series, None);
        select(&mut harness, 1, 0, None);
        choose(&mut harness, &context, &tr!("plot-axis-left"));
        harness.state.close_plot_settings();
        assert_eq!(harness.model().panels.len(), 2, "the layer stays");
        assert!(harness.model().panels[1].series.is_empty());

        // And Right then Left into that layer, which was already there.
        harness.open(PlotSettingsTab::Series, None);
        select(&mut harness, 0, 0, None);
        choose(&mut harness, &context, &tr!("plot-axis-right"));
        assert_eq!(harness.model().panels[1], validated.panels[1]);
        choose(&mut harness, &context, &tr!("plot-axis-left"));
        assert_eq!(harness.model().panels.len(), 2);
    }

    /// An overlaid layer with its own X axis: the field is painted, grayed out,
    /// with its reason; a click on "Right" changes nothing.
    #[test]
    fn the_axis_field_is_disabled_with_its_reason_on_an_overlaid_layer() {
        let mut harness = harness(|spec| {
            let base = first_panel(spec).clone();
            let mut layer =
                PanelSpec::overlay_on(&base, stokesforge_plot::OverlaySpec::new(true, true));
            layer.series.push(base.series[0].clone());
            spec.panels = stokesforge_plot::Panels::new(vec![base, layer]);
        });
        harness.open(PlotSettingsTab::Series, None);
        harness.state.plot_edit_mut().unwrap().selected_panel = 1;
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        assert_disabled_with(&context, &mut harness, &tr!("plot-series-axis", "disabled"));
        click_label(&context, &mut harness.state, &tr!("plot-axis-right"));
        assert_eq!(harness.model(), original, "nothing changes");
    }

    /// Hovering "Right" shows `reason`, which is not painted without it.
    fn assert_disabled_with(context: &egui::Context, harness: &mut Harness, reason: &str) {
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let painted = paint_window(context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-series-axis")));
        assert!(
            !is_painted(&painted, reason),
            "witness: without hovering, no explanation"
        );
        let pos = text_exact(&painted, &tr!("plot-axis-right")).center;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen = texts(&image(
                context,
                vec![egui::Event::PointerMoved(pos)],
                |ui| run_window(ui.ctx(), &mut harness.state, &mut None),
            ));
        }
        assert!(is_painted(&seen, reason), "hovering says why");
    }

    /// Four layers on top, none a right axis layer: "Right" is grayed, and says
    /// why.
    #[test]
    fn right_is_disabled_when_the_cell_takes_no_more_layer() {
        let mut harness = harness(|spec| {
            for _ in 0..stokesforge_core::compose::MAX_OVERLAYS {
                stokesforge_core::compose::push_overlay(
                    spec,
                    0,
                    stokesforge_plot::OverlaySpec::new(true, false),
                )
                .unwrap();
            }
        });
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        assert_disabled_with(&context, &mut harness, &tr!("plot-series-axis-full"));
        click_label(&context, &mut harness.state, &tr!("plot-axis-right"));
        assert_eq!(harness.model(), original);
    }

    /// Several right axis layers: one entry per layer, with its number.
    #[test]
    fn several_right_axes_are_listed_by_layer_number() {
        let mut harness = harness(|spec| {
            for _ in 0..2 {
                stokesforge_core::compose::push_overlay(
                    spec,
                    0,
                    stokesforge_plot::OverlaySpec::new(false, true),
                )
                .unwrap();
            }
        });
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let second = tr!("plot-axis-right-layer", n = "3".to_string());
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(
            &painted,
            &tr!("plot-axis-right-layer", n = "2".to_string())
        ));
        assert!(!is_painted(&painted, &tr!("plot-axis-right")));
        click_label(&context, &mut harness.state, &second);
        let after = harness.model();
        assert!(after.panels[1].series.is_empty());
        assert_eq!(after.panels[2].series.len(), 1);
        assert_eq!(harness.state.plot_edit().unwrap().selected_panel, 2);
    }

    /// One curve of a group sent to the right leaves its group and moves alone.
    #[test]
    fn a_grouped_curve_moves_alone() {
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model.clone(), model]);
        });
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, &tr!("plot-axis-right"));
        let after = harness.model();
        assert_eq!(after.panels[0].series.len(), 2);
        assert!(after.panels[0].series.iter().all(|s| s.group == Some(1)));
        assert_eq!(after.panels[1].series.len(), 1);
        assert_eq!(after.panels[1].series[0].group, None);
    }

    /// #510 D1: on the group page the choice moves the whole group, which stays
    /// a group and keeps the page. Witness: the first member moved alone.
    #[test]
    fn the_group_page_moves_the_whole_group() {
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            panel.push_series_batch(vec![model.clone(), model.clone(), model]);
            panel.group_names.insert(1, "Trio".into());
        });
        harness.open(PlotSettingsTab::Series, None);
        {
            let edit = harness.state.plot_edit_mut().unwrap();
            edit.selected_series = 0;
            edit.selected_group = Some(1);
        }
        let context = stokesforge_ui_testkit::context();
        click_label(&context, &mut harness.state, &tr!("plot-axis-right"));
        let after = harness.model();
        assert!(after.panels[0].series.is_empty());
        assert_eq!(after.panels[1].group_members(1).len(), 3);
        assert_eq!(after.panels[1].group_label(1), Some("Trio"));
        let edit = harness.state.plot_edit().unwrap();
        assert_eq!((edit.selected_panel, edit.selected_group), (1, Some(1)));
    }

    /// S-F7: the first Escape gives the field its value back (the dialog stays open),
    /// the next one is the dialog's Cancel.
    #[test]
    fn escape_gives_back_the_value_then_cancels_the_dialog() {
        let mut harness = harness(|spec| first_panel(spec).series[0].line.width = 2.5);
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        focus_field(&context, &mut harness.state, "2.5");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("9".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
        one_frame(&context, &mut harness.state, Vec::new());
        assert!(
            harness.state.plot_settings().is_some(),
            "first Escape: the dialog stays"
        );
        assert_eq!(harness.draft().panels[0].series[0].line.width, 2.5);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(
            is_painted(&painted, "2.5"),
            "the value is given back to the field"
        );

        one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
        assert!(
            harness.state.plot_settings().is_none(),
            "second Escape: Cancel"
        );
    }

    /// A graph whose legend text is a custom template `#ln`, on its Legend tab.
    fn custom_template_harness() -> Harness {
        let mut harness = harness(|spec| {
            let text = &mut first_panel(spec).legend.text;
            text.from = stokesforge_plot::LegendTextFrom::Custom;
            text.template = "#ln".to_owned();
        });
        harness.open(PlotSettingsTab::Legend, None);
        harness
    }

    /// #502, S-F7: Escape in the Legend tab's template field gives the old
    /// template back and the dialog stays open. Witness: a field that keeps
    /// what was typed (plain text edit) leaves `zzz` in the draft.
    #[test]
    fn escape_gives_back_the_legend_template() {
        let mut harness = custom_template_harness();
        let context = stokesforge_ui_testkit::context();
        focus_field(&context, &mut harness.state, "#ln");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("zzz".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
        one_frame(&context, &mut harness.state, Vec::new());
        assert!(harness.state.plot_settings().is_some(), "dialog stays open");
        assert_eq!(harness.draft().panels[0].legend.text.template, "#ln");
    }

    /// #502, S-N3: Enter in the template field commits it and does not close
    /// Graph Properties. Witness: an Enter that is not consumed closes it.
    #[test]
    fn enter_in_the_legend_template_commits_and_keeps_the_window_open() {
        let mut harness = custom_template_harness();
        let context = stokesforge_ui_testkit::context();
        focus_field(&context, &mut harness.state, "#ln");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("zzz".into())],
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(&context, &mut harness.state, Vec::new());
        assert!(harness.state.plot_settings().is_some(), "dialog stays open");
        assert!(harness.draft().panels[0]
            .legend
            .text
            .template
            .contains("zzz"));
    }

    /// #502, S-T3: a template that cannot be read says why once the field is
    /// left, not while typing. Witness: dropping the issue on the field.
    #[test]
    fn a_broken_legend_template_is_red_once_left() {
        let mut harness = custom_template_harness();
        let context = stokesforge_ui_testkit::context();
        let center = focus_field(&context, &mut harness.state, "#ln");
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("#(".into())],
        );
        let message =
            stokesforge_render::variables::diagnose_text("#(").expect("the template is broken");
        let hovered = paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(center)],
        );
        assert!(
            hovered.iter().all(|t| !t.text.contains(&message)),
            "no red bubble from the draft while typing"
        );
        click_label(&context, &mut harness.state, &tr!("plot-legend-text-from"));
        paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(center)],
        );
        let painted = paint_window(
            &context,
            &mut harness.state,
            vec![egui::Event::PointerMoved(center)],
        );
        assert!(
            painted.iter().any(|t| t.text.contains(&message)),
            "the bubble says why: {message}"
        );
        assert!(harness.draft().panels[0]
            .legend
            .text
            .template
            .contains("#("));
    }

    /// Enter in a Graph Properties number field (S-N3): commits the field into
    /// the model, the window stays open; a second Enter with no field focused
    /// is the dialog's OK and keeps the change.
    #[test]
    fn enter_in_a_number_field_commits_and_keeps_the_window_open() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            spec.frame_widths = vec![392.0];
            spec.frame_heights = vec![284.0];
        });
        harness.open(PlotSettingsTab::Size, None);
        open_advanced(&context, &mut harness);
        type_into(&context, &mut harness, "13.8289", "10");
        assert!(harness.state.plot_settings().is_some(), "(b) window open");
        assert!(
            (harness.model().frame_widths[0] - 283.46).abs() < 0.01,
            "(a, c)"
        );
        one_frame(&context, &mut harness.state, vec![key(egui::Key::Enter)]);
        one_frame(&context, &mut harness.state, Vec::new());
        // Pre-existing (dialogs.rs, not touched by #398): Enter with no field
        // focused is the dialog's OK; the change is kept, not lost.
        assert!(harness.state.plot_settings().is_none());
        assert!((harness.model().frame_widths[0] - 283.46).abs() < 0.01);
    }

    /// Hovering is enough (#235): without focus, a notch on the list field goes to
    /// the next proposed value.
    #[test]
    fn the_wheel_on_hover_without_focus_follows_the_list() {
        let mut harness = harness(|spec| first_panel(spec).series[0].line.width = 2.5);
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        let center = text_exact(&painted, "2.5").center;
        one_frame(
            &context,
            &mut harness.state,
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, 1.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        one_frame(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.draft().panels[0].series[0].line.width, 3.0);
    }

    /// Doc of [`plot_settings_window`]: a checkbox commits right
    /// away, on click.
    #[test]
    fn a_checkbox_commits_on_click() {
        let mut harness = harness(|_| {});
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        let before = harness.model().panels[0].legend.visible;
        paint_window(&context, &mut harness.state, Vec::new());
        assert_eq!(harness.model().panels[0].legend.visible, before);
        click_label(&context, &mut harness.state, &tr!("plot-legend-show"));
        assert_eq!(harness.model().panels[0].legend.visible, !before);
    }

    /// A graph whose first layer has `groups` series groups of two series
    /// each (the columns have no x', no comment).
    fn grouped(groups: u32) -> Harness {
        harness(|spec| {
            let panel = first_panel(spec);
            let template = panel.series[0].clone();
            panel.series.clear();
            for group in 1..=groups {
                for _ in 0..2 {
                    let mut series = template.clone();
                    series.group = Some(group);
                    panel.series.push(series);
                }
            }
        })
    }

    /// A layer of `grouped(2)` whose bar carries the groups `on_bar`.
    fn with_bar(on_bar: &[u32]) -> Harness {
        use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
        let mut harness = grouped(2);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            visible: true,
            segments: on_bar.iter().map(|g| ColorBarSegment::new(*g)).collect(),
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness
    }

    /// Room taken by the bar's Font and Font size rows (#614), which pushed
    /// the section up: every scroll that looks at the Groups block adds it.
    const BAR_TEXT_ROWS: f32 = 70.0;

    /// The texts of the Legend tab scrolled `up` points above its bottom, on
    /// a layer of `grouped(2)` with `on_bar` ticked. The window is short: at
    /// the bottom the Look block is in view, 100 points up the Groups table
    /// (the Look block then leaves).
    fn bar_page(on_bar: &[u32], up: f32) -> (egui::Context, Harness, Vec<Text>) {
        let context = stokesforge_ui_testkit::context();
        let mut harness = with_bar(on_bar);
        harness.open(PlotSettingsTab::ColorBar, None);
        scroll_page(&context, &mut harness, -1000.0);
        if up > 0.0 {
            scroll_page(&context, &mut harness, up + BAR_TEXT_ROWS);
        }
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        (context, harness, painted)
    }

    /// #510: a layer of two groups whose bar carries `ranges` (group, from,
    /// to), drawn or not, chained or not; the Legend tab scrolled to the bar.
    fn preview_page(shown: bool, chain: bool, ranges: &[(u32, f64, f64)]) -> Vec<Text> {
        preview_page_ticks(
            shown,
            chain,
            stokesforge_plot::ColorBarTicks::default(),
            ranges,
        )
    }

    /// [`preview_page`] with the bar's « Ticks » setting.
    fn preview_page_ticks(
        shown: bool,
        chain: bool,
        ticks: stokesforge_plot::ColorBarTicks,
        ranges: &[(u32, f64, f64)],
    ) -> Vec<Text> {
        use stokesforge_plot::{ColorBarSegment, ColorBarSpec};
        let context = stokesforge_ui_testkit::context();
        let mut harness = grouped(2);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            visible: shown,
            chain,
            ticks,
            segments: ranges
                .iter()
                .map(|&(group, from, to)| ColorBarSegment {
                    from: Some(from),
                    to: Some(to),
                    ..ColorBarSegment::new(group)
                })
                .collect(),
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::ColorBar, None);
        paint_window(&context, &mut harness.state, Vec::new())
    }

    /// The topmost text `wanted` (the preview sits above the range fields,
    /// which show the same numbers).
    fn topmost(texts: &[Text], wanted: &str) -> Option<egui::Pos2> {
        texts
            .iter()
            .filter(|t| t.text == wanted)
            .map(|t| t.center)
            .min_by(|a, b| a.y.total_cmp(&b.y))
    }

    /// #510: the preview of the bar sits under « Show color bar », only with
    /// a shown bar and a group on it. Witness: drawn anyway (the end values
    /// are painted by the preview alone when the fields are greyed or absent).
    #[test]
    fn the_color_bar_preview_needs_a_shown_bar_with_a_group() {
        let ranges = [(1, 10.0, 40.0), (2, 50.0, 60.0)];
        let painted = preview_page(true, false, &ranges);
        // Preview value labels sit above the group table's first row.
        let groups_title = text_exact(&painted, &tr!("plot-color-bar-groups-section")).center;
        assert!(topmost(&painted, "40").is_some_and(|p| p.y < groups_title.y));
        // Without the preview the table starts higher: nothing above it.
        let above_table = |painted: &[Text]| {
            let title = text_exact(painted, &tr!("plot-color-bar-groups-section")).center;
            topmost(painted, "40").is_some_and(|p| p.y < title.y)
        };
        assert!(!above_table(&preview_page(false, false, &ranges)));
        assert!(!above_table(&preview_page(true, false, &[])));
    }

    /// #510: two groups on the bar, unchained: two segments, the first three
    /// times wider, the labels 10, 40, 50, 60. Witness: equal widths put 40
    /// at the middle of the strip.
    #[test]
    fn the_color_bar_preview_sizes_segments_by_their_ranges() {
        let painted = preview_page(true, false, &[(1, 10.0, 40.0), (2, 50.0, 60.0)]);
        let at = |text: &str| topmost(&painted, text).unwrap().x;
        let (first, second) = (at("40") - at("10"), at("60") - at("50"));
        assert!(first > 2.0 * second, "{first} against {second}");
        assert!(at("40") < at("50"));
    }

    /// #510: chained, the segments follow each other on one scale: 10-40
    /// then 50-100 is drawn 10-40 then 40-90, the break carrying one label
    /// and the end 90, a number no field holds. Witness: chain ignored
    /// paints 50 and 100 instead of 90.
    #[test]
    fn the_color_bar_preview_follows_the_chain() {
        let ranges = [(1, 10.0, 40.0), (2, 50.0, 100.0)];
        let chained = preview_page(true, true, &ranges);
        assert!(topmost(&chained, "90").is_some());
        let unchained = preview_page(true, false, &ranges);
        assert!(topmost(&unchained, "90").is_none());
        assert!(topmost(&unchained, "100").is_some());
    }

    /// #510 trial (510-9): the preview draws the ticks the bar draws, so with
    /// « Automatic » it shows the intermediate graduations of 0-100, and with
    /// « Ends and breaks » only 0 and 100. Witness: the preview forcing the
    /// ends and breaks whatever the setting.
    #[test]
    fn the_color_bar_preview_draws_the_ticks_of_the_bar() {
        use stokesforge_plot::ColorBarTicks;
        let inner = |painted: &[Text]| {
            ["20", "25", "40", "50", "60", "75", "80"]
                .iter()
                .any(|value| topmost(painted, value).is_some())
        };
        let auto = preview_page_ticks(true, false, ColorBarTicks::Auto, &[(1, 0.0, 100.0)]);
        assert!(inner(&auto), "automatic ticks are previewed");
        let ends = preview_page_ticks(true, false, ColorBarTicks::Breaks, &[(1, 0.0, 100.0)]);
        assert!(!inner(&ends), "ends and breaks only");
    }

    /// The segments of the draft bar, as group numbers.
    fn draft_bar_groups(harness: &Harness) -> Vec<u32> {
        let mut spec = harness.draft();
        first_panel(&mut spec)
            .color_bar
            .as_ref()
            .map(|bar| bar.segments.iter().map(|s| s.group).collect())
            .unwrap_or_default()
    }

    /// Types `text` into the field under `pos`, then leaves it: Enter for a
    /// number field, a click on `elsewhere` for a text field (whose Enter is
    /// also the dialog's OK).
    fn type_at(
        context: &egui::Context,
        harness: &mut Harness,
        pos: egui::Pos2,
        text: &str,
        elsewhere: Option<egui::Pos2>,
    ) {
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        one_frame(
            context,
            &mut harness.state,
            vec![egui::Event::Text(text.into())],
        );
        match elsewhere {
            None => one_frame(context, &mut harness.state, vec![key(egui::Key::Enter)]),
            Some(away) => click(context, away, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            }),
        }
        one_frame(context, &mut harness.state, Vec::new());
    }

    /// The « Auto » hints of the range fields of the Groups table (the ones
    /// on the row of a group), top to bottom then left to right.
    fn range_hints(painted: &[Text]) -> Vec<egui::Pos2> {
        let auto = tr!("common-auto");
        let mut hints: Vec<egui::Pos2> = painted
            .iter()
            .filter(|t| t.text == auto)
            .map(|t| t.center)
            .filter(|at| {
                painted
                    .iter()
                    .any(|t| t.text.starts_with("Group ") && (t.center.y - at.y).abs() < 6.0)
            })
            .collect();
        hints.sort_by(|a, b| {
            (a.y.round() as i32, a.x.round() as i32).cmp(&(b.y.round() as i32, b.x.round() as i32))
        });
        hints
    }

    /// #510: the Groups table ticks a group onto the bar (the group gets a
    /// gradient in the same edit) and off again. Witness: a tick handler that
    /// skips `put_group_on_bar` leaves no segment, no gradient.
    #[test]
    fn ticking_a_group_in_the_table_puts_it_on_the_bar_and_takes_it_off() {
        let (context, mut harness, _) = bar_page(&[], 100.0);
        assert!(draft_bar_groups(&harness).is_empty());
        click_label(&context, &mut harness.state, "Group 1");
        assert_eq!(draft_bar_groups(&harness), [1]);
        let mut spec = harness.draft();
        assert!(
            first_panel(&mut spec).group_gradient(1).is_some(),
            "a gradient is given in the same edit"
        );
        click_label(&context, &mut harness.state, "Group 1");
        assert!(draft_bar_groups(&harness).is_empty());
    }

    /// #510: a From typed on a ticked row reaches its segment; the range of
    /// an unticked row is disabled (a click there takes no typing). Witness:
    /// the range enabled on unticked rows paints the typed text.
    #[test]
    fn the_range_of_a_ticked_row_is_typed_and_that_of_an_unticked_row_is_disabled() {
        let (context, mut harness, painted) = bar_page(&[1], 100.0);
        let hints = range_hints(&painted);
        assert_eq!(hints.len(), 4, "From and to of two rows");
        // Row 2 is not on the bar: typing there goes nowhere.
        click(&context, hints[2], egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        one_frame(
            &context,
            &mut harness.state,
            vec![egui::Event::Text("7".into())],
        );
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, "7"), "disabled: no typing");
        // Row 1 is: the value reaches the segment of group 1.
        type_at(&context, &mut harness, hints[0], "3", None);
        let mut spec = harness.draft();
        let bar = first_panel(&mut spec).color_bar.clone().unwrap();
        assert_eq!(bar.segments.len(), 1);
        assert_eq!(bar.segments[0].from, Some(3.0));
        assert_eq!(bar.segments[0].to, None);
    }

    /// #510: the Breaks block exists with two groups on the bar or more:
    /// one row named by its two neighbours, its label kept by the left
    /// group, and the chain box inside it. Absent with 0 or 1 group.
    /// Witnesses: the block shown with one group, or the label written to
    /// the right group, fails.
    #[test]
    fn the_breaks_block_is_for_two_groups_on_the_bar() {
        let heading = tr!("plot-color-bar-breaks-section");
        let named = tr!(
            "plot-color-bar-break-between",
            left = "Group 1",
            right = "Group 2"
        );
        for on_bar in [&[][..], &[1][..]] {
            let (_, _, painted) = bar_page(on_bar, 100.0);
            assert!(!is_painted(&painted, &heading), "{on_bar:?}");
            assert!(!is_painted(&painted, &tr!("plot-color-bar-chain")));
            assert!(!is_painted(&painted, &tr!("plot-color-bar-group-break")));
        }
        let (context, mut harness, painted) = bar_page(&[1, 2], 100.0);
        assert!(is_painted(&painted, &heading));
        assert!(is_painted(&painted, &named), "named by its neighbours");
        assert!(is_painted(&painted, &tr!("plot-color-bar-chain")));
        let label = text_exact(&painted, &tr!("plot-color-bar-group-break")).center;
        let away = text_exact(&painted, &tr!("plot-color-bar-breaks-section")).center;
        type_at(
            &context,
            &mut harness,
            label + egui::vec2(120.0, 0.0),
            "k",
            Some(away),
        );
        let mut spec = harness.draft();
        let bar = first_panel(&mut spec).color_bar.clone().unwrap();
        assert_eq!(bar.segments[0].label, "k", "kept by the left group");
        assert_eq!(bar.segments[1].label, "");
    }

    /// #510: the four blocks follow one another: Groups, Breaks (when
    /// shown), Value, Look. Witness: two blocks swapped fails.
    #[test]
    fn the_sub_headings_of_the_color_bar_follow_one_another() {
        let order = |painted: &[Text], keys: &[&String]| {
            let ys: Vec<f32> = keys
                .iter()
                .map(|key| text_exact(painted, key).center.y)
                .collect();
            assert!(
                ys.windows(2).all(|pair| pair[0] < pair[1]),
                "{keys:?} {ys:?}"
            );
        };
        let groups = &tr!("plot-color-bar-groups-section");
        let breaks = &tr!("plot-color-bar-breaks-section");
        let value = &tr!("plot-color-bar-value-section");
        let look = &tr!("plot-color-bar-look-section");
        let (_, _, painted) = bar_page(&[1, 2], 100.0);
        order(&painted, &[groups, breaks, value]);
        // At the bottom the Font and Size rows push Breaks out of view.
        let (_, _, painted) = bar_page(&[1, 2], 0.0);
        order(&painted, &[value, look]);
        // Without a second group the block is gone, the others keep order.
        let (_, _, painted) = bar_page(&[1], 100.0);
        order(&painted, &[groups, value]);
        let (_, _, painted) = bar_page(&[1], 0.0);
        order(&painted, &[value, look]);
    }

    /// #614: a size typed in the Color bar section is the bar's own, the
    /// legend keeps its size, and the empty field reads the legend's size.
    /// Witness: a row writing the legend font changes the legend's 18.
    #[test]
    fn a_typed_color_bar_size_writes_the_bar_font_only() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness(|spec| {
            let panel = first_panel(spec);
            panel.legend.font.size = Some(18.0);
            panel.color_bar = Some(stokesforge_plot::ColorBarSpec {
                visible: true,
                segments: vec![stokesforge_plot::ColorBarSegment::new(1)],
                ..Default::default()
            });
        });
        harness.open(PlotSettingsTab::ColorBar, None);
        scroll_page(&context, &mut harness, -1000.0);
        type_into(&context, &mut harness, "18 (auto)", "30");
        let model = harness.model();
        let panel = &model.panels[0];
        assert_eq!(panel.color_bar.as_ref().unwrap().font.size, Some(30.0));
        assert_eq!(panel.legend.font.size, Some(18.0));
    }

    /// #510: no group in the layer: one dimmed line says so.
    #[test]
    fn a_layer_without_groups_says_so_in_the_color_bar_section() {
        let context = stokesforge_ui_testkit::context();
        let mut harness = harness_without_groups_on_a_bar();
        harness.open(PlotSettingsTab::ColorBar, None);
        scroll_page(&context, &mut harness, -1000.0);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(
            &painted,
            &tr!("plot-color-bar-no-series-groups")
        ));
        assert!(!is_painted(&painted, &tr!("plot-color-bar-breaks-section")));
    }

    /// A layer with a visible bar and no series group.
    fn harness_without_groups_on_a_bar() -> Harness {
        let mut harness = harness(|spec| {
            first_panel(spec).color_bar = Some(stokesforge_plot::ColorBarSpec {
                visible: true,
                ..Default::default()
            });
        });
        harness.open(PlotSettingsTab::Legend, None);
        harness
    }

    /// #499: the curves left without a value are reported, in the plural the
    /// language asks for. Witness: counting nothing hides the line.
    #[test]
    fn the_color_bar_tab_counts_the_curves_without_a_value() {
        let context = stokesforge_ui_testkit::context();
        let line = tr!("plot-color-bar-no-value", count = 2);
        for (on_bar, reported) in [(true, true), (false, false)] {
            let mut harness = grouped(1);
            let mut spec = harness.model();
            first_panel(&mut spec).color_bar = Some(stokesforge_plot::ColorBarSpec {
                segments: if on_bar {
                    vec![stokesforge_plot::ColorBarSegment::new(1)]
                } else {
                    Vec::new()
                },
                ..Default::default()
            });
            harness.state.dispatch(Action::SetPlotSpec {
                graph: harness.graph,
                spec,
            });
            harness.open(PlotSettingsTab::ColorBar, None);
            scroll_page(&context, &mut harness, -1000.0);
            let painted = paint_window(&context, &mut harness.state, Vec::new());
            assert_eq!(is_painted(&painted, &line), reported, "{line}");
        }
        assert_ne!(
            tr!("plot-color-bar-no-value", count = 1),
            line,
            "the singular reads differently"
        );
    }

    /// #499: below the frame the bar is horizontal and the Orientation choice
    /// is greyed; in a corner it is free. Witness: a choice that stays enabled
    /// below lets the click through.
    #[test]
    fn the_color_bar_orientation_is_greyed_when_the_place_forces_it() {
        use stokesforge_plot::{ColorBarOrientation, ColorBarPosition, ColorBarSpec};
        let context = stokesforge_ui_testkit::context();
        for (position, free) in [
            (ColorBarPosition::Below, false),
            (ColorBarPosition::TopLeft, true),
        ] {
            let mut harness = grouped(1);
            let mut spec = harness.model();
            first_panel(&mut spec).color_bar = Some(ColorBarSpec {
                // No group block: the Orientation row stays in the window.
                segments: Vec::new(),
                position: position.clone(),
                ..ColorBarSpec::default()
            });
            harness.state.dispatch(Action::SetPlotSpec {
                graph: harness.graph,
                spec,
            });
            harness.open(PlotSettingsTab::ColorBar, None);
            scroll_page(&context, &mut harness, -1000.0);
            click_label(
                &context,
                &mut harness.state,
                &tr!("plot-color-bar-orientation-vertical"),
            );
            let orientation = harness.model().panels[0]
                .color_bar
                .as_ref()
                .unwrap()
                .orientation
                .clone();
            assert_eq!(
                orientation == ColorBarOrientation::Vertical,
                free,
                "{position:?}"
            );
        }
    }

    /// #499: choosing a Position after the bar was dragged takes effect (the
    /// dragged anchor is dropped). Witness: keeping the anchor leaves the bar
    /// where it was dragged.
    #[test]
    fn choosing_a_color_bar_position_drops_the_dragged_anchor() {
        use stokesforge_plot::{ColorBarPosition, ColorBarSpec, TextAnchor};
        let mut harness = grouped(1);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            segments: Vec::new(),
            position: ColorBarPosition::Below,
            anchor: Some(TextAnchor::new(1.0, 2.0)),
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::ColorBar, None);
        let context = stokesforge_ui_testkit::context();
        scroll_page(&context, &mut harness, -1000.0);
        let (painted, _) = open_list(
            &context,
            &mut harness.state,
            &tr!("plot-color-bar-position-dragged"),
        );
        let pos = text_exact(&painted, &tr!("plot-legend-top-left")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let model = harness.model();
        let bar = model.panels[0].color_bar.as_ref().unwrap();
        assert_eq!(bar.position, ColorBarPosition::TopLeft);
        assert!(bar.anchor.is_none());
    }

    /// #507: choosing a Position after the legend was dragged takes effect
    /// (the list shows « Dragged », and the anchor is dropped). Witness: a tab
    /// that sets the corner without `set_position` leaves the anchor, which
    /// wins, so the legend stays where it was dragged.
    #[test]
    fn choosing_a_legend_position_drops_the_dragged_anchor() {
        use stokesforge_plot::{LegendOffset, TextAnchor};
        let mut harness = grouped(1);
        let mut spec = harness.model();
        first_panel(&mut spec).legend.legacy_anchor = Some(TextAnchor::new(0.3, 0.4));
        first_panel(&mut spec).legend.offset = Some(LegendOffset {
            corner: LegendPosition::TopRight,
            x: 5.0,
            y: 6.0,
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        let (painted, _) = open_list(
            &context,
            &mut harness.state,
            &tr!("plot-legend-position-dragged"),
        );
        let pos = text_exact(&painted, &tr!("plot-legend-bottom-left")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let legend = harness.model().panels[0].legend.clone();
        assert_eq!(legend.position, LegendPosition::BottomLeft);
        // The dragged place is gone, both kinds (#663).
        assert_eq!(legend.legacy_anchor, None);
        assert_eq!(legend.offset, None);
    }

    /// #507: the « Show frame » box of the Legend tab reaches the spec.
    /// Witness: a box bound to nothing leaves the frame on.
    #[test]
    fn unticking_show_frame_hides_the_legend_frame() {
        let mut harness = grouped(1);
        assert!(harness.model().panels[0].legend.frame);
        harness.open(PlotSettingsTab::Legend, None);
        let context = stokesforge_ui_testkit::context();
        let painted = click_label(&context, &mut harness.state, &tr!("plot-legend-frame-show"));
        assert!(is_painted(&painted, &tr!("plot-legend-frame-width")));
        harness.state.close_plot_settings();
        assert!(!harness.model().panels[0].legend.frame);
    }

    /// #499: a dragged bar shows « Dragged » in Position, and choosing the
    /// place it already names (Below the frame) brings it back. Witness: the
    /// list showed « Below the frame » and picking it changed nothing.
    #[test]
    fn choosing_the_same_color_bar_position_after_a_drag_brings_it_back() {
        use stokesforge_plot::{ColorBarPosition, ColorBarSpec, TextAnchor};
        let mut harness = grouped(1);
        let mut spec = harness.model();
        first_panel(&mut spec).color_bar = Some(ColorBarSpec {
            segments: Vec::new(),
            position: ColorBarPosition::Below,
            anchor: Some(TextAnchor::new(1.0, 2.0)),
            ..ColorBarSpec::default()
        });
        harness.state.dispatch(Action::SetPlotSpec {
            graph: harness.graph,
            spec,
        });
        harness.open(PlotSettingsTab::ColorBar, None);
        let context = stokesforge_ui_testkit::context();
        scroll_page(&context, &mut harness, -1000.0);
        let (painted, _) = open_list(
            &context,
            &mut harness.state,
            &tr!("plot-color-bar-position-dragged"),
        );
        let pos = text_exact(&painted, &tr!("plot-color-bar-position-below")).center;
        click(&context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), &mut harness.state, &mut None)
        });
        let model = harness.model();
        let bar = model.panels[0].color_bar.as_ref().unwrap();
        assert_eq!(bar.position, ColorBarPosition::Below);
        assert!(bar.anchor.is_none());
    }

    // -- The series tab -------------------------------------------------------

    /// Opens the dropdown list whose displayed text is `displayed`, in
    /// the open tab; returns the texts painted with the list open and the position
    /// of the closed button.
    fn open_list(
        context: &egui::Context,
        state: &mut AppState,
        displayed: &str,
    ) -> (Vec<Text>, egui::Pos2) {
        let painted = paint_window(context, state, Vec::new());
        let button = text_exact(&painted, displayed).center;
        click(context, button, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        (paint_window(context, state, Vec::new()), button)
    }

    /// Each dropdown list of the properties offers **all** its
    /// known variants (the unknown type never, see [`series_curve_editor`]), and
    /// a choice in it is committed right away.
    #[test]
    fn each_dropdown_list_offers_all_its_variants() {
        type Reader = fn(&PlotSpec) -> String;
        let cases: [(PlotSettingsTab, String, Vec<String>, String, Reader); 4] = [
            (
                PlotSettingsTab::Series,
                plot_type_label(&PlotType::Scatter),
                known_types().iter().map(plot_type_label).collect(),
                plot_type_label(&PlotType::Bar),
                |s| format!("{:?}", s.panels[0].series[0].plot_type),
            ),
            (
                PlotSettingsTab::Series,
                line_style_label(LineStyle::Solid),
                styles().into_iter().map(line_style_label).collect(),
                line_style_label(LineStyle::Dash),
                |s| format!("{:?}", s.panels[0].series[0].line.style),
            ),
            (
                PlotSettingsTab::Series,
                symbol_shape_label(SymbolShape::Circle),
                symbol_shapes()
                    .into_iter()
                    .map(symbol_shape_label)
                    .collect(),
                symbol_shape_label(SymbolShape::Diamond),
                |s| format!("{:?}", s.panels[0].series[0].symbol.shape),
            ),
            (
                PlotSettingsTab::Legend,
                legend_position_label(LegendPosition::TopRight),
                positions().into_iter().map(legend_position_label).collect(),
                legend_position_label(LegendPosition::BottomLeft),
                |s| format!("{:?}", s.panels[0].legend.position),
            ),
        ];
        let expected_values = ["Bar", "Dash", "Diamond", "BottomLeft"];
        for ((tab, displayed, offered, choice, read), expected) in
            cases.into_iter().zip(expected_values)
        {
            let mut harness = harness(|spec| {
                let panel = first_panel(spec);
                panel.series[0].plot_type = PlotType::Scatter;
                panel.series[0].line.style = LineStyle::Solid;
                panel.series[0].symbol.shape = SymbolShape::Circle;
                panel.legend.position = LegendPosition::TopRight;
            });
            harness.open(tab, None);
            let context = stokesforge_ui_testkit::context();
            let (painted, button) = open_list(&context, &mut harness.state, &displayed);
            for offer in &offered {
                assert!(
                    painted
                        .iter()
                        .any(|t| &t.text == offer && t.center != button),
                    "{displayed:?}: {offer:?} absent from the open list"
                );
            }
            assert!(!is_painted(&painted, &plot_type_label(&unknown())));
            assert_ne!(read(&harness.model()), expected, "witness: not chosen yet");
            let pos = text_exact(&painted, &choice).center;
            click(&context, pos, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            assert_eq!(
                read(&harness.model()),
                expected,
                "{displayed:?}: choice committed"
            );
        }
    }

    /// C5 (`guide-de-correction-robustesse.md` §F3): a series of an unknown
    /// type (newer version) shows it read-only, without a dropdown
    /// list — nothing knows how to rebuild it —, and the rest of the series
    /// stays editable.
    #[test]
    fn an_unknown_plot_type_is_shown_read_only() {
        let mut harness = harness(|spec| first_panel(spec).series[0].plot_type = unknown());
        harness.open(PlotSettingsTab::Series, None);
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-series-type-unknown")));
        assert!(!is_painted(&painted, &plot_type_label(&unknown())));
        // No type list: no known type label is painted
        // (except "Line", which is also the title of the line section).
        let section = tr!("plot-series-line-section");
        for known in known_types() {
            let label = plot_type_label(&known);
            if label != section {
                assert!(!is_painted(&painted, &label), "{known:?}");
            }
        }
        assert!(is_painted(&painted, &tr!("plot-series-show-in-legend")));
        let painted = click_label(
            &context,
            &mut harness.state,
            &tr!("plot-series-show-in-legend"),
        );
        assert!(
            !harness.model().panels[0].series[0].show_in_legend,
            "still editable"
        );
        assert_eq!(harness.model().panels[0].series[0].plot_type, unknown());
        assert!(is_painted(&painted, &tr!("plot-series-type-unknown")));
    }

    /// Does the bubble of a "?" icon on the row of the axis title carry the
    /// formula syntax reminder? The pointer is moved along the row.
    fn memo_on_the_axis_title_row(harness: &mut Harness, context: &egui::Context) -> bool {
        let painted = paint_window(context, &mut harness.state, Vec::new());
        let at = text_exact(&painted, &tr!("plot-axes-title")).center;
        let memo = tr!("plot-math-memo-header");
        (0..150).any(|step| {
            let pointer = egui::pos2(at.x + 8.0 * step as f32, at.y);
            paint_window(
                context,
                &mut harness.state,
                vec![egui::Event::PointerMoved(pointer)],
            );
            let painted = paint_window(
                context,
                &mut harness.state,
                vec![egui::Event::PointerMoved(pointer)],
            );
            is_painted(&painted, &memo)
        })
    }

    /// The window hands the preference to the fields it paints: the icon of a
    /// formula field loses its reminder once the preference is off. Witness:
    /// handing the body `false` whatever the preference leaves the reminder in
    /// the second case.
    #[test]
    fn the_window_hands_the_formula_help_preference_to_its_fields() {
        let context = stokesforge_ui_testkit::context();
        egui_extras::install_image_loaders(&context);
        stokesforge_widgets::theme::install(&context);
        context.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        let mut h = harness(|_| {});
        h.open(PlotSettingsTab::Axes, Some(PlotAxis::Bottom));
        h.show(AxisSection::Axis);
        paint_window(&context, &mut h.state, Vec::new());
        assert!(
            memo_on_the_axis_title_row(&mut h, &context),
            "shown: the reminder"
        );
        h.state.dispatch(Action::SetShowFormulaHelp(false));
        paint_window(&context, &mut h.state, Vec::new());
        assert!(
            !memo_on_the_axis_title_row(&mut h, &context),
            "hidden: no reminder"
        );
    }

    // -- The choice labels ----------------------------------------------------

    // The labels the lists show, written out by their catalog keys: the window
    // tests below read what is painted against these keys, not against the
    // panel's own label functions (which live in `stokesforge-graph-properties`,
    // where `the_choices_of_one_list_have_distinct_labels` holds them to account).

    fn plot_type_label(plot_type: &PlotType) -> String {
        match plot_type {
            PlotType::Scatter => tr!("plot-type-scatter"),
            PlotType::Line => tr!("plot-type-line"),
            PlotType::LineScatter => tr!("plot-type-line-symbol"),
            PlotType::Bar => tr!("plot-type-bar"),
            PlotType::Histogram => tr!("plot-type-histogram"),
            PlotType::ErrorBar => tr!("plot-type-error-bars"),
            PlotType::Unknown(_) => tr!("plot-type-unknown"),
        }
    }

    fn line_style_label(style: LineStyle) -> String {
        match style {
            LineStyle::None => tr!("plot-line-style-none"),
            LineStyle::Solid => tr!("plot-line-style-solid"),
            LineStyle::Dash => tr!("plot-line-style-dashed"),
            LineStyle::Dot => tr!("plot-line-style-dotted"),
            LineStyle::DashDot => tr!("plot-line-style-dash-dot"),
        }
    }

    fn symbol_shape_label(shape: SymbolShape) -> String {
        match shape {
            SymbolShape::None => tr!("plot-symbol-none"),
            SymbolShape::Circle => tr!("plot-symbol-circle"),
            SymbolShape::Square => tr!("plot-symbol-square"),
            SymbolShape::Triangle => tr!("plot-symbol-triangle"),
            SymbolShape::Diamond => tr!("plot-symbol-diamond"),
            SymbolShape::Plus => tr!("plot-symbol-plus"),
            SymbolShape::Cross => tr!("plot-symbol-cross"),
        }
    }

    fn legend_position_label(position: LegendPosition) -> String {
        match position {
            LegendPosition::TopLeft => tr!("plot-legend-top-left"),
            LegendPosition::TopRight => tr!("plot-legend-top-right"),
            LegendPosition::BottomLeft => tr!("plot-legend-bottom-left"),
            LegendPosition::BottomRight => tr!("plot-legend-bottom-right"),
        }
    }

    fn unknown() -> PlotType {
        PlotType::Unknown(RawVariant {
            name: "Violin".into(),
            payload: Vec::new(),
        })
    }

    /// The plot types offered by the list: all, except the unknown. The
    /// `match` without `_` forces coming back here when a variant is added.
    fn known_types() -> Vec<PlotType> {
        let all = [
            PlotType::Scatter,
            PlotType::Line,
            PlotType::LineScatter,
            PlotType::Bar,
            PlotType::Histogram,
            PlotType::ErrorBar,
        ];
        for plot_type in all.iter().cloned().chain([unknown()]) {
            match plot_type {
                PlotType::Scatter
                | PlotType::Line
                | PlotType::LineScatter
                | PlotType::Bar
                | PlotType::Histogram
                | PlotType::ErrorBar
                | PlotType::Unknown(_) => {}
            }
        }
        all.to_vec()
    }

    fn styles() -> [LineStyle; 5] {
        let all = [
            LineStyle::None,
            LineStyle::Solid,
            LineStyle::Dash,
            LineStyle::Dot,
            LineStyle::DashDot,
        ];
        for style in all {
            match style {
                LineStyle::None
                | LineStyle::Solid
                | LineStyle::Dash
                | LineStyle::Dot
                | LineStyle::DashDot => {}
            }
        }
        all
    }

    fn symbol_shapes() -> [SymbolShape; 7] {
        let all = [
            SymbolShape::None,
            SymbolShape::Circle,
            SymbolShape::Square,
            SymbolShape::Triangle,
            SymbolShape::Diamond,
            SymbolShape::Plus,
            SymbolShape::Cross,
        ];
        for shape in all {
            match shape {
                SymbolShape::None
                | SymbolShape::Circle
                | SymbolShape::Square
                | SymbolShape::Triangle
                | SymbolShape::Diamond
                | SymbolShape::Plus
                | SymbolShape::Cross => {}
            }
        }
        all
    }

    fn positions() -> [LegendPosition; 4] {
        let all = [
            LegendPosition::TopLeft,
            LegendPosition::TopRight,
            LegendPosition::BottomLeft,
            LegendPosition::BottomRight,
        ];
        for position in all {
            match position {
                LegendPosition::TopLeft
                | LegendPosition::TopRight
                | LegendPosition::BottomLeft
                | LegendPosition::BottomRight => {}
            }
        }
        all
    }

    // -- The metadata of a column -------------------------------------------

    /// A column with file metadata: a section, two key / value
    /// rows, a row without a key.
    fn harness_with_metadata(long_name: &str) -> (Session, AppState, NodeId) {
        let mut project = Project::new("Metadata").unwrap();
        let root = project.root();
        let book = project.add_empty_workbook(root, None).unwrap();
        let sheet = project.add_worksheet(book, None).unwrap();
        let column = project
            .add_column(sheet, None, None, Column::from_f64(&[1.0]))
            .unwrap();
        let line = |key: &str, value: &str| MetaLine {
            key: key.into(),
            value: value.into(),
        };
        project
            .set_column_meta(
                column,
                ColumnMeta {
                    long_name: long_name.into(),
                    original_header: vec![line("Original units", "nm")],
                    note: "my free note".into(),
                    file_metadata: vec![
                        line("[Measurement]", ""),
                        line("XUNITS", "NANOMETERS"),
                        line("", "free text line"),
                        line("NPOINTS", "3"),
                    ],
                    ..Default::default()
                },
            )
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        (session, state, column)
    }

    fn paint_metadata(
        context: &egui::Context,
        state: &AppState,
        actions: &mut Vec<Action>,
        events: Vec<egui::Event>,
    ) -> Vec<Text> {
        for _ in 0..3 {
            image(context, Vec::new(), |ui| {
                column_metadata_window(ui.ctx(), state, actions)
            });
        }
        texts(&image(context, events, |ui| {
            column_metadata_window(ui.ctx(), state, actions)
        }))
    }

    /// Issue #5, #565: the Note window shows the key / value rows, the
    /// section in bold and the row without a key, under a title that names
    /// the column, then the Note field. Open, it asks for nothing; Escape
    /// closes it, without anything else (Enter belongs to the multi-line note,
    /// so it does not close). Closed, it paints nothing.
    #[test]
    fn the_metadata_window_shows_the_rows_and_closes() {
        let context = stokesforge_ui_testkit::context();
        for end_key in [egui::Key::Escape] {
            let (_session, mut state, column) = harness_with_metadata("Absorbance");
            let mut actions = Vec::new();
            let painted = paint_metadata(&context, &state, &mut actions, Vec::new());
            assert!(
                !is_painted(&painted, "XUNITS"),
                "closed, nothing is painted"
            );

            state.dispatch(Action::ViewColumnMetadata { column });
            let painted = paint_metadata(&context, &state, &mut actions, Vec::new());
            let title = tr!("workbook-metadata-title-named", name = "Absorbance");
            assert!(is_painted(&painted, &title), "title absent");
            // The metadata is one selectable text block (#565): its rows
            // are checked inside that block, the note is its own field.
            let block = painted
                .iter()
                .find(|t| t.text.contains("XUNITS"))
                .expect("the metadata block")
                .text
                .clone();
            for text in [
                "Original units  nm",
                "[Measurement]",
                "XUNITS",
                "NANOMETERS",
                "free text line",
                "NPOINTS",
            ] {
                assert!(block.contains(text), "{text:?} absent from {block:?}");
            }
            text_exact(&painted, "my free note");
            assert!(actions.is_empty(), "open, it asks for nothing");
            // #164: only a keyed numeric value (NPOINTS) offers the
            // "Use as x'" button; the NANOMETERS text does not.
            assert_eq!(
                painted
                    .iter()
                    .filter(|t| t.text.starts_with(&tr!("workbook-metadata-use-as-x-prime")))
                    .count(),
                1,
                "a single button: the numeric value"
            );

            // The first Escape leaves the focused Note field (its text is
            // handed over, unchanged here); the second closes the window.
            paint_metadata(&context, &state, &mut actions, vec![key(end_key)]);
            actions.clear();
            paint_metadata(&context, &state, &mut actions, vec![key(end_key)]);
            assert_eq!(
                actions.last(),
                Some(&Action::CloseColumnMetadata),
                "{end_key:?}"
            );
            // Whatever else the frame hands over is the unchanged note.
            assert!(
                actions[..actions.len() - 1].iter().all(|action| matches!(
                    action,
                    Action::SetColumnNote { note, .. } if note == "my free note"
                )),
                "{actions:?}"
            );
        }

        // Without a long name, the generic title.
        let (_session, mut state, column) = harness_with_metadata("");
        state.dispatch(Action::ViewColumnMetadata { column });
        let painted = paint_metadata(
            &stokesforge_ui_testkit::context(),
            &state,
            &mut Vec::new(),
            Vec::new(),
        );
        assert!(is_painted(&painted, &tr!("workbook-metadata-title")));
    }

    /// #670: a note still being typed when the window closes is written, then
    /// the window closes; the window keeps nothing of it afterwards. The
    /// draft sits in the window's own memory, lent to the body.
    #[test]
    fn closing_the_note_window_writes_the_note_being_typed() {
        let context = stokesforge_ui_testkit::context();
        let (_session, mut state, column) = harness_with_metadata("Absorbance");
        let mut actions = Vec::new();
        state.dispatch(Action::ViewColumnMetadata { column });
        paint_metadata(&context, &state, &mut actions, Vec::new());
        // The first Escape leaves the focused Note field.
        paint_metadata(&context, &state, &mut actions, vec![key(egui::Key::Escape)]);
        let draft_id = egui::Id::new(("stokesforge_column_note_draft", column.raw()));
        Slot::<NoteDraftKey>::set(&context, draft_id, "typed note".to_string());
        actions.clear();
        paint_metadata(&context, &state, &mut actions, vec![key(egui::Key::Escape)]);
        assert_eq!(
            actions,
            vec![
                Action::SetColumnNote {
                    column,
                    note: "typed note".into()
                },
                Action::CloseColumnMetadata
            ]
        );
        assert_eq!(
            Slot::<NoteDraftKey>::get(&context, draft_id),
            None,
            "nothing left in memory"
        );
    }

    // -- Error columns of a series (#360) ----------------------------------

    /// Like [`harness`], with a third column "C" in the sheet of the series;
    /// `adjust` receives the series and that column.
    fn error_harness(adjust: impl FnOnce(&mut SeriesSpec, NodeId)) -> (Harness, NodeId) {
        let mut project = Project::new("Properties").unwrap();
        let root = project.root();
        let (x, y) = xy_columns(&mut project);
        let sheet = project.tree().node(y).and_then(|n| n.parent()).unwrap();
        let extra = project
            .add_column(sheet, None, Some("C"), Column::from_f64(&[0.5, 0.5]))
            .unwrap();
        let mut panel = PanelSpec::at(0, 0);
        let mut series = SeriesSpec::new_xy(x, y);
        adjust(&mut series, extra);
        panel.series.push(series);
        let spec = PlotSpec::default().with_panels(panel);
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), "test.stf".to_string()).unwrap();
        let mut harness = Harness {
            state,
            graph,
            _session: session,
        };
        harness.open(PlotSettingsTab::Series, None);
        (harness, extra)
    }

    /// Clicks the painted text `label` just below the row `row` (the "Y error"
    /// row comes before the "X error" row, both offer the same columns, and
    /// "None" also names the group and the line style).
    fn click_below(context: &egui::Context, state: &mut AppState, row: &str, label: &str) {
        // A first click on the row label takes the focus away from the name
        // field (its `lost_focus` would commit the draft by itself and hide a
        // missing commit of the field under test).
        let painted = paint_window(context, state, Vec::new());
        click(
            context,
            text_exact(&painted, row).center,
            egui::PointerButton::Primary,
            |ui| run_window(ui.ctx(), state, &mut None),
        );
        let painted = paint_window(context, state, Vec::new());
        let top = text_exact(&painted, row).center.y;
        let pos = painted
            .iter()
            .filter(|t| t.text == label && t.center.y >= top - 1.0)
            .min_by(|a, b| a.center.y.total_cmp(&b.center.y))
            .unwrap_or_else(|| panic!("{label} not painted below {row}"))
            .center;
        click(context, pos, egui::PointerButton::Primary, |ui| {
            run_window(ui.ctx(), state, &mut None)
        });
        paint_window(context, state, Vec::new());
    }

    /// Choosing a column in "Y error" sets it, in one history entry.
    #[test]
    fn choosing_a_y_error_column_sets_it_in_one_history_entry() {
        let (mut harness, extra) = error_harness(|_, _| {});
        let context = stokesforge_ui_testkit::context();
        let original = harness.model();
        assert_eq!(original.panels[0].series[0].y_error, None);
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(is_painted(&painted, &tr!("plot-series-y-error")));
        assert!(is_painted(&painted, &tr!("plot-series-x-error")));
        click_below(
            &context,
            &mut harness.state,
            &tr!("plot-series-y-error"),
            "C",
        );
        let after = harness.model();
        assert_eq!(after.panels[0].series[0].y_error, Some(extra));
        assert_eq!(after.panels[0].series[0].x_error, None);
        harness.state.close_plot_settings();
        harness.state.dispatch(Action::Undo);
        assert_eq!(harness.model(), original, "a single Undo");
    }

    /// "None" removes the error column.
    #[test]
    fn choosing_none_removes_the_y_error_column() {
        let (mut harness, _) = error_harness(|series, extra| series.y_error = Some(extra));
        let context = stokesforge_ui_testkit::context();
        assert!(harness.model().panels[0].series[0].y_error.is_some());
        click_below(
            &context,
            &mut harness.state,
            &tr!("plot-series-y-error"),
            &tr!("plot-series-error-none"),
        );
        assert_eq!(harness.model().panels[0].series[0].y_error, None);
    }

    /// A "row" series (#166) has no error column: the rows are not painted.
    #[test]
    fn a_row_series_has_no_error_fields() {
        let (mut harness, _) = error_harness(|series, _| series.row = Some(0));
        let context = stokesforge_ui_testkit::context();
        let painted = paint_window(&context, &mut harness.state, Vec::new());
        assert!(!is_painted(&painted, &tr!("plot-series-y-error")));
        assert!(!is_painted(&painted, &tr!("plot-series-x-error")));
    }

    // -- Target pick sweep (#706) ------------------------------------------

    /// The enabled text inputs the last frame exposes to AccessKit, top to
    /// bottom then left to right.
    fn enabled_text_inputs(
        context: &egui::Context,
        state: &mut AppState,
    ) -> Vec<(egui::accesskit::NodeId, egui::Rect)> {
        let output = stokesforge_ui_testkit::frame_of(
            context,
            egui::vec2(1400.0, 900.0),
            Vec::new(),
            |ui| run_window(ui.ctx(), state, &mut None),
        );
        let update = output
            .platform_output
            .accesskit_update
            .expect("accesskit enabled");
        let mut found: Vec<_> = update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == egui::accesskit::Role::TextInput)
            .filter(|(_, node)| !node.is_disabled())
            .filter_map(|(id, node)| {
                let b = node.bounds()?;
                Some((
                    *id,
                    egui::Rect::from_min_max(
                        egui::pos2(b.x0 as f32, b.y0 as f32),
                        egui::pos2(b.x1 as f32, b.y1 as f32),
                    ),
                ))
            })
            .collect();
        found.sort_by(|a, b| {
            (a.1.min.y, a.1.min.x)
                .partial_cmp(&(b.1.min.y, b.1.min.x))
                .unwrap()
        });
        found
    }

    /// A target the sweep picks after typing an unreadable value.
    #[derive(Clone, Copy, Debug)]
    enum Picked {
        Axis(PlotAxis),
        Tab(PlotSettingsTab),
        /// The nth row of the Series list.
        Series(usize),
        Group(u32),
        /// A sub-tab of the axis page.
        Section(AxisSection),
    }

    /// What the window shows as its target: tab, axis, series row, group.
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Selection {
        tab: PlotSettingsTab,
        axis: PlotAxis,
        series: usize,
        group: Option<u32>,
        section: AxisSection,
    }

    fn selection(harness: &Harness) -> Selection {
        let settings = harness.state.plot_settings().expect("window open");
        let edit = harness.state.plot_edit().expect("draft");
        Selection {
            tab: settings.tab,
            axis: settings.axis,
            series: edit.selected_series,
            group: edit.selected_group,
            section: settings.section,
        }
    }

    fn plain(series: &stokesforge_plot::SeriesSpec) -> stokesforge_plot::SeriesSpec {
        let mut series = series.clone();
        series.bar_width = None;
        series.bar_width_auto = false;
        series
    }

    /// The part of the graph a target owns, as text: what the other target's
    /// pick must leave exactly as it was.
    fn part_of(spec: &PlotSpec, panel: usize, pick: Picked) -> String {
        let layer = &spec.panels[panel];
        match pick {
            Picked::Axis(axis) => match (&layer.overlay, axis) {
                (Some(overlay), PlotAxis::Top) => format!("{:?} {}", layer.bottom, overlay.x_top),
                (Some(overlay), PlotAxis::Right) => {
                    format!("{:?} {}", layer.left, overlay.y_right)
                }
                _ => format!("{:?}", layer.axis(axis.side())),
            },
            Picked::Tab(_) => format!("{:?}", layer.legend),
            // Nothing of the graph is theirs: they must never apply.
            Picked::Section(_) => String::new(),
            // The Bar width shown as automatic is stored when the page is
            // drawn: it is not what was typed.
            Picked::Series(index) => format!("{:?}", plain(&layer.series[index])),
            Picked::Group(group) => {
                let members = layer.group_members(group);
                format!(
                    "{:?} {:?}",
                    layer.group_label(group),
                    members
                        .iter()
                        .map(|m| plain(&layer.series[*m]))
                        .collect::<Vec<_>>()
                )
            }
        }
    }

    /// The part of the graph the page `selection` shows owns: what a value
    /// typed on that page can be committed into.
    fn own_part(spec: &PlotSpec, panel: usize, selection: Selection) -> String {
        let target = match (selection.tab, selection.group) {
            (PlotSettingsTab::Series, Some(group)) => Picked::Group(group),
            (PlotSettingsTab::Series, None) => Picked::Series(selection.series),
            _ => Picked::Axis(selection.axis),
        };
        part_of(spec, panel, target)
    }

    impl Picked {
        /// Clicks the pick source where the window paints it.
        fn click(self, context: &egui::Context, harness: &mut Harness) {
            let label = match self {
                Picked::Axis(axis) => axis_row(axis),
                Picked::Tab(tab) => tab.label(),
                Picked::Group(group) => tr!("curve-group-name", number = group),
                Picked::Series(_) => String::new(),
                Picked::Section(section) => section.label(),
            };
            let mut painted = paint_window(context, &mut harness.state, Vec::new());
            // The first rows of a tree scrolled to the selected one (#686).
            if matches!(self, Picked::Tab(_)) && !painted.iter().any(|t| t.text == label) {
                scroll_tree(context, &mut harness.state, 1000.0);
                painted = paint_window(context, &mut harness.state, Vec::new());
            }
            // The Series list is the column on the left of the window.
            let at = match self {
                Picked::Series(nth) => {
                    let edit = harness.state.plot_edit().unwrap();
                    let panel = &edit.spec.panels[edit.selected_panel];
                    // The label of a renamed series follows the draft.
                    let labels: Vec<String> = panel
                        .series
                        .iter()
                        .map(|series| {
                            series_list_label(harness.state.tree(), series, &panel.legend.text)
                        })
                        .collect();
                    let mut rows: Vec<&Text> = painted
                        .iter()
                        .filter(|t| labels.contains(&t.text) && t.center.x < list_edge(&painted))
                        .collect();
                    rows.sort_by(|a, b| a.center.y.total_cmp(&b.center.y));
                    rows[nth].center
                }
                Picked::Group(_) => {
                    painted
                        .iter()
                        .find(|t| t.text == label && t.center.x < list_edge(&painted))
                        .unwrap_or_else(|| panic!("no group row {label:?}"))
                        .center
                }
                Picked::Axis(_) => {
                    let layer = harness.state.plot_edit().unwrap().selected_panel;
                    layer_row(context, &mut harness.state, layer, &label)
                }
                // The topmost: the sub-tab strip is above the page.
                Picked::Section(_) => nth_pos(&painted, &label, 0),
                _ => text_exact(&painted, &label).center,
            };
            click(context, at, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            if let Picked::Axis(_) = self {
                scroll_tree(context, &mut harness.state, 1000.0);
            }
            paint_window(context, &mut harness.state, Vec::new());
        }

        /// The selection once the pick is applied.
        fn applied(self, before: Selection, harness: &Harness) -> Selection {
            match self {
                Picked::Axis(axis) => Selection { axis, ..before },
                Picked::Tab(tab) => Selection { tab, ..before },
                Picked::Section(section) => Selection { section, ..before },
                Picked::Series(series) => Selection {
                    series,
                    group: None,
                    ..before
                },
                Picked::Group(group) => {
                    let edit = harness.state.plot_edit().unwrap();
                    let first = edit.spec.panels[edit.selected_panel].group_members(group)[0];
                    Selection {
                        series: first,
                        group: Some(group),
                        ..before
                    }
                }
            }
        }
    }

    /// A page of Graph Properties whose draft fields the sweep types into.
    struct Page {
        name: String,
        /// A harness with the window open on the page.
        build: Box<dyn Fn() -> Harness>,
        /// Puts the window back on the page (after an Undo of the sweep).
        reopen: Box<dyn Fn(&mut Harness)>,
        /// The Advanced block of the axis page is opened first.
        advanced: bool,
        /// The page scrolls (axis pages): fields are found scroll step by step.
        scrolls: bool,
        panel: usize,
        picks: Vec<Picked>,
        /// How many fields the page has: the sweep must find them all.
        fields: usize,
    }

    const SCROLL_STEP: f32 = -150.0;

    /// The x where the Series list ends: the page starts at its section title.
    fn list_edge(painted: &[Text]) -> f32 {
        painted
            .iter()
            .filter(|t| t.text == tr!("curve-section") || t.text == tr!("curve-group-section"))
            .map(|t| t.center.x)
            .fold(f32::INFINITY, f32::min)
    }

    /// The band of a scrolling page where a field can be used: under the main
    /// tabs, above the buttons of the window (one row clear of them).
    fn band_of(painted: &[Text]) -> (f32, f32) {
        let row = stokesforge_widgets::list_row::LIST_ROW_HEIGHT;
        let tabs = tree_anchor(painted).y;
        let buttons = text_exact(painted, &tr!("dialog-ok")).center.y;
        (tabs, buttons - row)
    }

    /// Scrolls the axis page by `delta` points (the wheel over a label of the
    /// page, never over a number field: the wheel steps a hovered field).
    fn scroll_axis_page(context: &egui::Context, harness: &mut Harness, delta: f32) {
        let painted = frame_texts(context, &mut harness.state, Vec::new());
        // Over the page, right of its fields: under the OK button, half way
        // between the tabs and the buttons.
        let (top, bottom) = band_of(&painted);
        let anchor = egui::pos2(
            text_exact(&painted, &tr!("dialog-ok")).center.x,
            (top + bottom) / 2.0,
        );
        frame_texts(
            context,
            &mut harness.state,
            vec![
                egui::Event::PointerMoved(anchor),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    delta: egui::vec2(0.0, delta),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        for _ in 0..3 {
            one_frame(context, &mut harness.state, Vec::new());
        }
    }

    /// One frame of the window, what it painted.
    fn frame_texts(
        context: &egui::Context,
        state: &mut AppState,
        events: Vec<egui::Event>,
    ) -> Vec<Text> {
        texts(&image(context, events, |ui| {
            run_window(ui.ctx(), state, &mut None)
        }))
    }

    /// The window of `page`, settled: Advanced open when asked, scrolled to
    /// the top.
    fn prepared(page: &Page, context: &egui::Context) -> Harness {
        let mut harness = (page.build)();
        paint_window(context, &mut harness.state, Vec::new());
        if page.advanced {
            let painted = scroll_down(context, &mut harness.state, &tr!("plot-axes-show-ticks"));
            let pos = text_exact(&painted, &tr!("common-advanced")).center;
            click(context, pos, egui::PointerButton::Primary, |ui| {
                run_window(ui.ctx(), &mut harness.state, &mut None)
            });
            scroll_axis_page(context, &mut harness, 5000.0);
        }
        harness
    }

    /// The fields in the visible band of the page (between the title and the
    /// buttons of the window).
    fn visible_inputs(
        context: &egui::Context,
        harness: &mut Harness,
    ) -> Vec<(egui::accesskit::NodeId, egui::Rect)> {
        let painted = frame_texts(context, &mut harness.state, Vec::new());
        let buttons = text_exact(&painted, &tr!("dialog-ok")).center.y;
        // A page that does not scroll has no tabs to measure from.
        let (top, bottom) = if has_tree(&painted) {
            band_of(&painted)
        } else {
            (f32::MIN, buttons)
        };
        enabled_text_inputs(context, &mut harness.state)
            .into_iter()
            .filter(|(_, rect)| rect.min.y > top && rect.max.y < bottom)
            .collect()
    }

    /// Every field of `page`: the scroll step it is first visible at, and its
    /// node. Leaves the page scrolled to the top.
    fn fields_of(
        page: &Page,
        context: &egui::Context,
        harness: &mut Harness,
    ) -> Vec<(usize, egui::accesskit::NodeId)> {
        let mut seen: Vec<(usize, egui::accesskit::NodeId)> = Vec::new();
        let mut last_top = f32::NAN;
        for step in 0..10 {
            for (id, _) in visible_inputs(context, harness) {
                if !seen.iter().any(|(_, known)| *known == id) {
                    seen.push((step, id));
                }
            }
            if !page.scrolls {
                break;
            }
            let painted = frame_texts(context, &mut harness.state, Vec::new());
            let top = axis_page_top(&painted);
            if step > 0 && top == last_top {
                break;
            }
            last_top = top;
            scroll_axis_page(context, harness, SCROLL_STEP);
        }
        if page.scrolls {
            scroll_axis_page(context, harness, 5000.0);
        }
        seen
    }

    /// Closes the window, undoes what the sweep committed and reopens the
    /// page: the next field starts from the original graph.
    /// `false` when the graph is not back to `original`: the cases after it
    /// would prove nothing.
    fn restore(
        page: &Page,
        context: &egui::Context,
        harness: &mut Harness,
        original: &PlotSpec,
    ) -> bool {
        harness.state.close_plot_settings();
        for _ in 0..8 {
            if harness.model() == *original {
                break;
            }
            harness.state.dispatch(Action::Undo);
        }
        let restored = harness.model() == *original;
        (page.reopen)(harness);
        paint_window(context, &mut harness.state, Vec::new());
        if page.scrolls {
            scroll_axis_page(context, harness, 5000.0);
        }
        restored
    }

    /// Types an unreadable text in every field of `page`, then picks every
    /// other target: returns the number of fields visited and what broke the
    /// rule of #498 (pick dropped and the draft kept, or pick applied and
    /// the old target changed, never the new one).
    fn sweep_page(page: &Page) -> Vec<String> {
        let context = fresh_context();
        let mut harness = prepared(page, &context);
        let fields = fields_of(page, &context, &mut harness);
        let original = harness.model();
        // What merely looking at the new target writes (an automatic width
        // shown is stored): the same pick with nothing typed.
        let mut baselines = Vec::new();
        for pick in &page.picks {
            pick.click(&context, &mut harness);
            baselines.push(part_of(&harness.draft(), page.panel, *pick));
            assert!(
                restore(page, &context, &mut harness, &original),
                "{}: the control pick could not be undone",
                page.name
            );
        }
        let mut failures = Vec::new();
        // A field still open (pick dropped) is closed before the next one:
        // it would keep the page scrolled to itself.
        let mut open_field = false;
        for (index, (_, node)) in fields.iter().enumerate() {
            let mut who = format!("{} field #{index}", page.name);
            if std::mem::take(&mut open_field) {
                one_frame(&context, &mut harness.state, vec![key(egui::Key::Escape)]);
                one_frame(&context, &mut harness.state, Vec::new());
            }
            // Scroll the page until the field is in the visible band.
            let mut found = false;
            for _ in 0..14 {
                let visible = visible_inputs(&context, &mut harness);
                if visible.iter().any(|(id, _)| id == node) {
                    found = true;
                    break;
                }
                let painted = frame_texts(&context, &mut harness.state, Vec::new());
                let below = enabled_text_inputs(&context, &mut harness.state)
                    .iter()
                    .find(|(id, _)| id == node)
                    .is_none_or(|(_, rect)| rect.min.y > band_of(&painted).0);
                scroll_axis_page(
                    &context,
                    &mut harness,
                    if below { SCROLL_STEP } else { -SCROLL_STEP },
                );
            }
            if !found {
                failures.push(format!("{who}: the field cannot be scrolled into view"));
                continue;
            }
            // Focus by AccessKit, then type.
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::AccessKitActionRequest(
                    egui::accesskit::ActionRequest {
                        action: egui::accesskit::Action::Focus,
                        target_tree: egui::accesskit::TreeId::ROOT,
                        target_node: *node,
                        data: None,
                    },
                )],
            );
            one_frame(&context, &mut harness.state, Vec::new());
            let focused = context.memory(|memory| memory.focused());
            if focused.map(|id| id.accesskit_id()) != Some(*node) {
                failures.push(format!("{who}: focus not given ({focused:?})"));
                continue;
            }
            one_frame(
                &context,
                &mut harness.state,
                vec![egui::Event::Text("abc".into())],
            );
            one_frame(&context, &mut harness.state, Vec::new());
            for (picked, baseline) in page.picks.iter().zip(&baselines) {
                who = format!("{} field #{index} pick {picked:?}", page.name);
                let before = selection(&harness);
                let typed_draft = harness.draft();
                picked.click(&context, &mut harness);
                let painted = frame_texts(&context, &mut harness.state, Vec::new());
                let after = selection(&harness);
                let model = harness.model();
                if after == before {
                    // (a) pick dropped: nothing moved, the text stays, the
                    // field keeps the focus: the next pick meets the same.
                    let kept = painted.iter().any(|t| t.text.contains("abc"));
                    let held = context
                        .memory(|memory| memory.focused())
                        .map(|id| id.accesskit_id())
                        == Some(*node);
                    if model != original || harness.draft() != typed_draft || !kept || !held {
                        failures.push(format!(
                            "{who}: pick dropped but model changed {}, draft changed {}, text kept {kept}, focus held {held}",
                            model != original,
                            harness.draft() != typed_draft
                        ));
                        break;
                    }
                    open_field = true;
                    continue;
                }
                // (b) pick applied. "abc" is unreadable for a number field, so
                // only a text field (a formula, a name) may let the pick
                // through, and only by writing "abc" into the target the page
                // belongs to; the target picked is untouched. A pick applied
                // with nothing written there is the lost draft of #498 (c): a
                // write made by merely showing the new target does not count.
                let expected = picked.applied(before, &harness);
                if after != expected {
                    failures.push(format!("{who}: moved to {after:?}, expected {expected:?}"));
                } else if own_part(&model, page.panel, before)
                    == own_part(&original, page.panel, before)
                {
                    failures.push(format!("{who}: pick applied and nothing committed (#498)"));
                } else if part_of(&harness.draft(), page.panel, *picked) != *baseline {
                    failures.push(format!(
                        "{who}: the new target was written:\n  {}\n  {}",
                        baseline,
                        part_of(&harness.draft(), page.panel, *picked)
                    ));
                }
                if !restore(page, &context, &mut harness, &original) {
                    failures.push(format!("{who}: the graph could not be restored, stopping"));
                    return failures;
                }
                break;
            }
        }
        if fields.len() != page.fields {
            failures.push(format!(
                "{}: {} fields found, {} expected",
                page.name,
                fields.len(),
                page.fields
            ));
        }
        failures
    }

    fn fresh_context() -> egui::Context {
        let context = stokesforge_ui_testkit::context();
        context.enable_accesskit();
        context
    }

    fn reopen_axes(harness: &mut Harness, overlaid: bool, axis: PlotAxis, section: AxisSection) {
        harness.open(PlotSettingsTab::Axes, Some(axis));
        harness.show(section);
        if overlaid {
            harness.state.plot_edit_mut().unwrap().selected_panel = 1;
        }
    }

    /// The page of each sub-tab of the axis `axis`; `fields` in the order
    /// Axis, Scale, Ticks, Labels (`None`: no such sub-tab, or no field to
    /// sweep on it).
    fn axes_pages(
        name: &'static str,
        adjust: fn(&mut PlotSpec),
        overlaid: bool,
        axis: PlotAxis,
        pick: PlotAxis,
        fields: [Option<usize>; 4],
    ) -> Vec<Page> {
        [
            AxisSection::Axis,
            AxisSection::Scale,
            AxisSection::Ticks,
            AxisSection::Labels,
        ]
        .into_iter()
        .zip(fields)
        .filter_map(|(section, fields)| Some((section, fields?)))
        .map(|(section, fields)| Page {
            name: format!("axes {name} {axis:?} {section:?}"),
            build: Box::new(move || {
                let mut harness = harness(|spec| {
                    adjust(spec);
                    if overlaid {
                        let base = spec.panels.first().unwrap().clone();
                        let overlay = stokesforge_plot::OverlaySpec::new(true, true);
                        spec.panels.push(PanelSpec::overlay_on(&base, overlay));
                    }
                });
                reopen_axes(&mut harness, overlaid, axis, section);
                harness
            }),
            reopen: Box::new(move |harness| reopen_axes(harness, overlaid, axis, section)),
            advanced: section == AxisSection::Ticks,
            scrolls: true,
            panel: usize::from(overlaid),
            picks: vec![Picked::Axis(pick), Picked::Tab(PlotSettingsTab::Graph)],
            fields,
        })
        .collect()
    }

    fn fixed_ranges(spec: &mut PlotSpec) {
        let panel = first_panel(spec);
        panel.bottom.auto_range = false;
        panel.bottom.range_min = Some(-3.5);
        panel.bottom.range_max = Some(12.5);
        panel.left.auto_range = false;
        panel.left.range_min = Some(7.25);
        panel.left.range_max = Some(20.5);
    }

    /// Sweeps every page: each must have exactly the fields it declares (an
    /// empty or short enumeration cannot pass) and break no rule.
    fn assert_clean(pages: &[Page]) {
        let mut failures = Vec::new();
        for page in pages {
            let broken = sweep_page(page);
            failures.extend(broken);
        }
        assert!(
            failures.is_empty(),
            "{} failures:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// #498, #706: on every axis page and every scale, an unreadable number
    /// typed in any field, then another axis or another main tab clicked: the
    /// pick is dropped with the draft kept, or applied with the old axis
    /// taking the value, never the new one and never silently lost.
    /// Witness: one field of `axis_editor` drawn through the free
    /// `number_field_checked` instead of `page.number_field_checked`, or
    /// `pick.note()` dropped where the axis list reports its click.
    #[test]
    fn an_unreadable_draft_never_leaks_through_a_pick_on_the_axis_pages() {
        let linear: fn(&mut PlotSpec) = |spec| {
            fixed_ranges(spec);
            first_panel(spec).bottom.reference_lines =
                vec![stokesforge_plot::ReferenceLine::new(10.0)];
        };
        let log: fn(&mut PlotSpec) = |spec| {
            fixed_ranges(spec);
            let panel = first_panel(spec);
            panel.bottom.scale = stokesforge_plot::AxisScale::Log;
            panel.bottom.range_min = Some(1.0);
            panel.bottom.range_max = Some(1000.0);
        };
        let reciprocal: fn(&mut PlotSpec) = |spec| {
            fixed_ranges(spec);
            first_panel(spec).bottom.scale = stokesforge_plot::AxisScale::OffsetReciprocal;
        };
        let mirrors: fn(&mut PlotSpec) = |spec| {
            let panel = first_panel(spec);
            panel.top.mirror = true;
            panel.right.mirror = true;
        };
        let pages: Vec<Page> = [
            axes_pages(
                "linear",
                linear,
                false,
                PlotAxis::Bottom,
                PlotAxis::Left,
                [Some(2), Some(2), Some(4), Some(3)],
            ),
            axes_pages(
                "linear",
                linear,
                false,
                PlotAxis::Left,
                PlotAxis::Bottom,
                [Some(2), Some(2), Some(4), Some(3)],
            ),
            axes_pages(
                "log",
                log,
                false,
                PlotAxis::Bottom,
                PlotAxis::Left,
                [Some(2), Some(2), Some(3), Some(2)],
            ),
            axes_pages(
                "reciprocal",
                reciprocal,
                false,
                PlotAxis::Bottom,
                PlotAxis::Left,
                [Some(2), Some(3), Some(3), Some(3)],
            ),
            axes_pages(
                "mirror",
                mirrors,
                false,
                PlotAxis::Top,
                PlotAxis::Right,
                [None, None, Some(4), Some(1)],
            ),
            axes_pages(
                "mirror",
                mirrors,
                false,
                PlotAxis::Right,
                PlotAxis::Top,
                [None, None, Some(4), Some(1)],
            ),
            axes_pages(
                "own scale",
                fixed_ranges,
                true,
                PlotAxis::Top,
                PlotAxis::Right,
                [Some(2), Some(2), Some(4), Some(3)],
            ),
            axes_pages(
                "own scale",
                fixed_ranges,
                true,
                PlotAxis::Right,
                PlotAxis::Top,
                [Some(2), Some(2), Some(4), Some(3)],
            ),
        ]
        .into_iter()
        .flatten()
        .chain([Page {
            name: "reference lines".into(),
            build: Box::new(move || {
                let mut harness = harness(linear);
                harness.open(PlotSettingsTab::ReferenceLines, None);
                harness
            }),
            reopen: Box::new(|harness| harness.open(PlotSettingsTab::ReferenceLines, None)),
            advanced: false,
            scrolls: true,
            panel: 0,
            picks: vec![Picked::Tab(PlotSettingsTab::Graph)],
            fields: 1,
        }])
        .collect();
        let mut pages: Vec<Page> = pages;
        // The sub-tab strip and the new-layer menu, on a page of numbers:
        // an unreadable one blocks them.
        pages.extend(axes_pages(
            "strip and new layer",
            linear,
            false,
            PlotAxis::Bottom,
            PlotAxis::Left,
            [None, Some(2), None, None],
        ));
        pages.last_mut().unwrap().picks = vec![Picked::Section(AxisSection::Labels)];
        assert_clean(&pages);
    }

    /// The series window: bar and histogram curves in and out of a group, a
    /// plain line, and both group pages.
    fn series_fixture() -> Harness {
        harness(|spec| {
            let panel = first_panel(spec);
            let model = panel.series[0].clone();
            panel.series.clear();
            let mut bar = model.clone();
            bar.plot_type = PlotType::Bar;
            let mut hist = model.clone();
            hist.plot_type = PlotType::Histogram;
            panel.push_series_batch(vec![bar.clone(), bar.clone()]);
            panel.push_series_batch(vec![hist.clone(), hist.clone()]);
            panel.push_series_batch(vec![bar]);
            panel.push_series_batch(vec![hist]);
            panel.push_series_batch(vec![model]);
        })
    }

    fn reopen_series(harness: &mut Harness, series: usize, group: Option<u32>) {
        harness.open(PlotSettingsTab::Series, None);
        let edit = harness.state.plot_edit_mut().unwrap();
        edit.selected_series = series;
        edit.selected_group = group;
    }

    fn series_page(series: usize, group: Option<u32>, fields: usize) -> Page {
        let (other_series, other_group) = (
            if series == 6 { 4 } else { 6 },
            if group == Some(1) { 2 } else { 1 },
        );
        Page {
            name: format!("series {series} group {group:?}"),
            build: Box::new(move || {
                let mut harness = series_fixture();
                reopen_series(&mut harness, series, group);
                harness
            }),
            reopen: Box::new(move |harness| reopen_series(harness, series, group)),
            advanced: false,
            scrolls: false,
            panel: 0,
            picks: vec![Picked::Series(other_series), Picked::Group(other_group)],
            fields,
        }
    }

    /// #498, #706: the same on the Series window: an unreadable value typed
    /// in a curve page or a group page, then another series row or another
    /// group row clicked. Covers the series/group row case #498 never
    /// tested. Witness: `pick.note()` dropped at the series rows of
    /// `curve_settings.rs`, or a field of `series_curve_editor` drawn through
    /// the free `number_field` instead of its page.
    #[test]
    fn an_unreadable_draft_never_leaks_through_a_pick_on_the_series_pages() {
        let pages = [
            series_page(0, None, 3),
            series_page(2, None, 3),
            series_page(4, None, 3),
            series_page(5, None, 3),
            series_page(6, None, 2),
            series_page(0, Some(1), 3),
            series_page(2, Some(2), 3),
        ];
        assert_clean(&pages);
    }
}
