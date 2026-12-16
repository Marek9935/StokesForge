//! The list of the graphs of an Office document (#578): File ▸ Open (or a drop)
//! of a `.docx`, `.pptx`, `.odt` or `.odp` that holds several graphs.
//!
//! A `Choice` window (a pick among rows, `[Cancel] [Open]`, no field to fill
//! in), Large (S-F11). One row per graph: its box, its thumbnail, drawn from
//! the data, its name, then dimmed the slide and the number of copies. Several
//! rows can be ticked and open together into one project (#623): the rows
//! answer like the Project Manager (a click ticks that row alone, Ctrl+click
//! toggles one, Shift+click ticks a range), the box toggles a row (a backup for
//! people who do not know the shortcuts), Space toggles the focused row, ↑ and
//! ↓ move the focus, Enter opens the ticked rows and Esc cancels. A
//! double-click opens that row alone, whatever the ticks. Check All and Check
//! None sit in the footer. Open stays greyed, with its reason, while nothing is
//! ticked. A graph that cannot be read is greyed with its reason, its box
//! disabled. The list comes from `AppState::document_graphs`; the window
//! decides nothing. Reference twin: the tree of `origin_import.rs` (boxes,
//! Check All) and `stale_export.rs` (nature).

use eframe::egui;

use super::dialogs::{
    modal_dialog_with, DialogFooter, DialogNature, DialogOutcome, PlainSize, SizeClass,
};
use super::list_row::{list_row_text, list_row_text_color, paint_focus_outline, paint_row_look};
use stokesforge_app_state::state::{Action, AppState, DocumentGraphsView, DocumentRowView};
use stokesforge_app_state::tr;

/// Height of a row: the thumbnail box and its margins.
const ROW_HEIGHT: f32 = 76.0;
/// The thumbnail box, in points (the PNG holds twice the pixels).
const THUMB: egui::Vec2 = egui::vec2(96.0, 64.0);
/// Margin around the thumbnail and gap before the text.
const MARGIN: f32 = 6.0;
/// Width the box takes at the left of a row.
const BOX_WIDTH: f32 = 22.0;

/// The textures of the thumbnails of the document showing, kept in the egui
/// memory under the serial of its opening.
#[derive(Clone, Default)]
struct Thumbnails {
    serial: u64,
    textures: Vec<Option<egui::TextureHandle>>,
}

fn thumbnails_id() -> egui::Id {
    egui::Id::new("stokesforge_document_graphs_thumbnails")
}

/// Paints the window while a document's graphs are listed, and pushes the
/// answer.
pub(super) fn document_graphs_window(
    ctx: &egui::Context,
    state: &AppState,
    actions: &mut Vec<Action>,
) {
    // A question about unsaved work (or a failure) waits: one dialog at a time.
    let view = if state.blocking_dialog() {
        None
    } else {
        state.document_graphs()
    };
    let Some(view) = view else {
        if !state.document_graphs_open() {
            ctx.data_mut(|data| data.remove::<Thumbnails>(thumbnails_id()));
        }
        return;
    };
    let textures = thumbnail_textures(ctx, &view);
    let selectable: Vec<usize> = view
        .rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| row.unreadable.is_none().then_some(index))
        .collect();
    if let Some(step) = read_step(ctx) {
        if let Some(next) = super::list_row::neighbour(&selectable, view.focus, step) {
            actions.push(Action::FocusDocumentGraph(next));
        }
    }
    if ctx.input_mut(|input| input.consume_shortcut(&super::shortcuts::KEY_SPACE)) {
        if let Some(focus) = view.focus {
            actions.push(Action::ToggleDocumentGraph(focus));
        }
    }
    let accept_label = tr!("document-graphs-open");
    let accept_hint = tr!("document-graphs-open", "hint");
    let reason = if view.any_readable {
        tr!("document-graphs-none-ticked")
    } else {
        tr!("document-graphs-none-selectable")
    };
    let mut requested = Vec::new();
    let mut footer_requested = Vec::new();
    let outcome = modal_dialog_with(
        ctx,
        egui::Id::new("stokesforge_document_graphs"),
        &tr!("document-graphs-title"),
        DialogNature::Choice(PlainSize::Class(SizeClass::Large)),
        DialogFooter::gated(&accept_label, &accept_hint, view.ticked > 0, &reason),
        |ui| {
            if ui
                .button(tr!("document-graphs-check-all"))
                .on_hover_text(tr!("document-graphs-check-all", "hint"))
                .clicked()
            {
                footer_requested.push(Action::CheckAllDocumentGraphs(true));
            }
            if ui
                .button(tr!("document-graphs-check-none"))
                .on_hover_text(tr!("document-graphs-check-none", "hint"))
                .clicked()
            {
                footer_requested.push(Action::CheckAllDocumentGraphs(false));
            }
        },
        |ui| {
            ui.label(tr!(
                "document-graphs-message",
                file = view.file_name.as_str(),
                count = i64::try_from(view.rows.len()).unwrap_or(i64::MAX)
            ));
            ui.add_space(crate::theme::SPACE_ITEM);
            crate::theme::page_scroll_area()
                .id_salt("stokesforge_document_graphs_list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (index, row) in view.rows.iter().enumerate() {
                        let texture = textures.get(index).and_then(Option::as_ref);
                        paint_row(
                            ui,
                            index,
                            row,
                            view.focus == Some(index),
                            texture,
                            &mut requested,
                        );
                    }
                });
        },
    );
    actions.extend(footer_requested);
    actions.extend(requested);
    match outcome {
        DialogOutcome::Open => {}
        DialogOutcome::Accept => {
            if view.ticked > 0 {
                actions.push(Action::OpenDocumentGraphs);
            }
        }
        DialogOutcome::Cancel => actions.push(Action::CloseDocumentGraphs),
    }
}

/// ↑ (-1) or ↓ (+1), consumed; the Shift and Alt variants do nothing here.
fn read_step(ctx: &egui::Context) -> Option<i32> {
    use super::shortcuts::{
        KEY_ALT_ARROW_DOWN, KEY_ARROW_DOWN, KEY_ARROW_UP, KEY_SHIFT_ARROW_DOWN, KEY_SHIFT_ARROW_UP,
    };
    ctx.input_mut(|input| {
        let swallowed = [
            input.consume_shortcut(&KEY_SHIFT_ARROW_UP),
            input.consume_shortcut(&KEY_SHIFT_ARROW_DOWN),
            input.consume_shortcut(&KEY_ALT_ARROW_DOWN),
        ]
        .contains(&true);
        if swallowed {
            None
        } else if input.consume_shortcut(&KEY_ARROW_UP) {
            Some(-1)
        } else if input.consume_shortcut(&KEY_ARROW_DOWN) {
            Some(1)
        } else {
            None
        }
    })
}

/// The texture of each thumbnail, made at the first paint of an opening.
fn thumbnail_textures(
    ctx: &egui::Context,
    view: &DocumentGraphsView<'_>,
) -> Vec<Option<egui::TextureHandle>> {
    let kept = ctx.data(|data| data.get_temp::<Thumbnails>(thumbnails_id()));
    if let Some(kept) = kept.filter(|kept| kept.serial == view.serial) {
        return kept.textures;
    }
    let textures: Vec<Option<egui::TextureHandle>> = view
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let image = decode_png(row.thumbnail?)?;
            Some(ctx.load_texture(
                format!("document-graph-{}-{index}", view.serial),
                image,
                egui::TextureOptions::LINEAR,
            ))
        })
        .collect();
    ctx.data_mut(|data| {
        data.insert_temp(
            thumbnails_id(),
            Thumbnails {
                serial: view.serial,
                textures: textures.clone(),
            },
        );
    });
    textures
}

fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let icon = eframe::icon_data::from_png_bytes(bytes).ok()?;
    let size = [icon.width as usize, icon.height as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba))
}

/// One row: the box, the thumbnail, the name, then the slide and the copies,
/// dimmed. A row that cannot be read is greyed, says why on hover and does not
/// answer (its box is disabled).
fn paint_row(
    ui: &mut egui::Ui,
    index: usize,
    row: &DocumentRowView<'_>,
    focused: bool,
    texture: Option<&egui::TextureHandle>,
    requested: &mut Vec<Action>,
) {
    let readable = row.unreadable.is_none();
    let width = ui.available_width();
    let sense = if readable {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), sense);
    let selected = row.ticked;
    let name = if readable {
        row.name.to_owned()
    } else {
        tr!("document-graphs-damaged")
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, readable, selected, &name)
    });
    paint_row_look(ui, rect, selected, readable && response.hovered());
    if focused || response.has_focus() {
        paint_focus_outline(ui, rect);
    }
    // The box, over the row: it takes its own clicks.
    let box_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + MARGIN + BOX_WIDTH / 2.0, rect.center().y),
        egui::vec2(BOX_WIDTH, BOX_WIDTH),
    );
    let mut ticked = row.ticked;
    // In a child ui: `ui.put` would move the list's cursor back to the box's
    // bottom, and the next row would overlap this one.
    let mut box_ui = ui.new_child(egui::UiBuilder::new().max_rect(box_rect));
    let tick = box_ui
        .add_enabled(readable, egui::Checkbox::without_text(&mut ticked))
        .on_disabled_hover_text(tr!("disabled-document-graph-unreadable"))
        .on_hover_text(tr!("document-graphs-box-hint"));
    if tick.changed() {
        requested.push(Action::ToggleDocumentGraph(index));
    }
    // The thumbnail, centred in its box, over a light frame.
    let frame = egui::Rect::from_min_size(
        rect.min + egui::vec2(MARGIN + BOX_WIDTH + 3.0, (ROW_HEIGHT - THUMB.y) / 2.0),
        THUMB,
    );
    ui.painter().rect_stroke(
        frame,
        0.0,
        ui.visuals().widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );
    if let Some(texture) = texture {
        let fitted = fit(texture.size_vec2(), THUMB);
        let image = egui::Rect::from_center_size(frame.center(), fitted);
        let tint = if readable {
            egui::Color32::WHITE
        } else {
            egui::Color32::WHITE.gamma_multiply(0.4)
        };
        ui.painter().image(
            texture.id(),
            image,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            tint,
        );
    }
    // The text: the name, then the details.
    let text_left = frame.right() + MARGIN * 2.0;
    let color = list_row_text_color(ui, selected, !readable);
    let weak = ui.visuals().weak_text_color();
    let galley = egui::WidgetText::from(list_row_text(&name, selected && readable)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (rect.right() - text_left - MARGIN).max(0.0),
        egui::TextStyle::Body,
    );
    ui.painter()
        .galley(egui::pos2(text_left, rect.top() + 12.0), galley, color);
    let mut details = Vec::new();
    if let Some(number) = row.slide {
        details.push(tr!("document-graphs-slide", number = i64::from(number)));
    }
    if row.copies > 1 {
        details.push(tr!(
            "document-graphs-copies",
            count = i64::try_from(row.copies).unwrap_or(i64::MAX)
        ));
    }
    if let Some(reason) = row.unreadable {
        details.push(reason.to_owned());
    }
    let galley = egui::WidgetText::from(egui::RichText::new(details.join(" · ")).small())
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (rect.right() - text_left - MARGIN).max(0.0),
            egui::TextStyle::Small,
        );
    ui.painter()
        .galley(egui::pos2(text_left, rect.top() + 38.0), galley, weak);
    if let Some(reason) = row.unreadable {
        response.on_hover_text(reason);
        return;
    }
    let modifiers = ui.input(|input| input.modifiers);
    if response.double_clicked() && modifiers.is_none() {
        requested.push(Action::OpenDocumentGraph(index));
    } else if response.clicked() {
        requested.push(if modifiers.shift {
            Action::SelectDocumentGraphRange(index)
        } else if modifiers.command {
            Action::ToggleDocumentGraph(index)
        } else {
            Action::SelectDocumentGraph(index)
        });
    }
}

/// `size` shrunk to fit in `bound`, same ratio, never enlarged past the
/// pixels the box holds twice.
fn fit(size: egui::Vec2, bound: egui::Vec2) -> egui::Vec2 {
    if size.x <= 0.0 || size.y <= 0.0 {
        return bound;
    }
    let scale = (bound.x / size.x).min(bound.y / size.y);
    size * scale
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{context, frame_of, key, painted, text_exact, texts};
    use super::*;
    use std::io::{Cursor, Write};
    use std::path::Path;

    /// The envelope of a graph called `name`.
    fn envelope(name: &str) -> Vec<u8> {
        let mut project = stokesforge_core::Project::new("Source").unwrap();
        let (x, y) = super::super::test_support::xy_columns(&mut project);
        let mut panel = stokesforge_plot::PanelSpec::at(0, 0);
        panel
            .series
            .push(stokesforge_plot::SeriesSpec::new_xy(x, y));
        let spec = stokesforge_plot::PlotSpec::empty(name).with_panels(panel);
        let root = project.root();
        let graph = project.add_graph(root, Some(name), spec).unwrap();
        stokesforge_app_state::state::object_for_tests(project.tree(), graph)
    }

    fn object(name: &str) -> Vec<u8> {
        stokesforge_persistence::ole_object::write(&envelope(name)).unwrap()
    }

    /// A presentation of a damaged graph, Beta (slide 3) and Gamma (twice).
    fn presentation(dir: &Path) -> std::path::PathBuf {
        let cut = envelope("Cut");
        let cut = stokesforge_persistence::ole_object::write(&cut[..cut.len() / 2]).unwrap();
        let rels = |target: &str| {
            format!(
                r#"<Relationships><Relationship Id="rId0" Type="t" Target="{target}"/></Relationships>"#
            )
        };
        let gamma = object("Gamma");
        let entries: Vec<(&str, Vec<u8>)> = vec![
            ("ppt/embeddings/oleObject1.bin", cut),
            ("ppt/embeddings/oleObject2.bin", object("Beta")),
            ("ppt/embeddings/oleObject3.bin", gamma.clone()),
            ("ppt/embeddings/oleObject4.bin", gamma),
            (
                "ppt/slides/_rels/slide3.xml.rels",
                rels("../embeddings/oleObject2.bin").into_bytes(),
            ),
        ];
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in &entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        let path = dir.join("talk.pptx");
        std::fs::write(&path, writer.finish().unwrap().into_inner()).unwrap();
        path
    }

    fn bench(dir: &Path) -> (stokesforge_session::Session, AppState) {
        let session = stokesforge_session::Session::spawn(
            stokesforge_core::Project::new("Empty").unwrap(),
            None,
        )
        .unwrap();
        let mut state = AppState::new_with_preferences(
            session.handle(),
            String::new(),
            stokesforge_app_state::preferences::Preferences::load_from(None),
        )
        .unwrap();
        state.dispatch(Action::OpenProject {
            path: presentation(dir).display().to_string(),
            pending_edits: false,
        });
        (session, state)
    }

    fn paint(
        ctx: &egui::Context,
        state: &AppState,
        events: Vec<egui::Event>,
        actions: &mut Vec<Action>,
    ) -> egui::FullOutput {
        frame_of(ctx, egui::vec2(1200.0, 800.0), events, |ui| {
            document_graphs_window(ui.ctx(), state, actions);
        })
    }

    /// The window paints its sentence, one row per graph with the thumbnail of
    /// the readable ones, the slide and the copies dimmed, the damaged row
    /// with its reason, and `[Cancel] [Open]`. Witness: leave the thumbnails
    /// or the details out.
    #[test]
    fn the_window_paints_its_rows_with_thumbnails_and_details() {
        let dir = tempfile::tempdir().unwrap();
        let (_session, state) = bench(dir.path());
        let ctx = context();
        let mut actions = Vec::new();
        let mut output = egui::FullOutput::default();
        for _ in 0..3 {
            output = paint(&ctx, &state, Vec::new(), &mut actions);
        }
        let shown = texts(&output.shapes);
        text_exact(&shown, "Beta");
        text_exact(&shown, "Gamma");
        text_exact(&shown, &tr!("document-graphs-damaged"));
        text_exact(&shown, &tr!("document-graphs-slide", number = 3));
        text_exact(&shown, &tr!("document-graphs-copies", count = 2));
        for label in [tr!("document-graphs-open"), tr!("dialog-cancel")] {
            assert!(painted(&output, &label), "button {label:?}");
        }
        let pictures = output
            .shapes
            .iter()
            .filter(|shape| {
                matches!(&shape.shape, egui::Shape::Mesh(mesh)
                    if mesh.texture_id != egui::TextureId::default())
            })
            .count();
        assert_eq!(pictures, 2, "a thumbnail for each readable row");
    }

    /// A frame with `events`, then returns what the window asked for.
    fn asked(ctx: &egui::Context, state: &AppState, events: Vec<egui::Event>) -> Vec<Action> {
        let mut actions = Vec::new();
        paint(ctx, state, events, &mut actions);
        actions
    }

    /// A click at `pos` with `modifiers` held, over four frames.
    fn click_with(
        ctx: &egui::Context,
        state: &AppState,
        pos: egui::Pos2,
        modifiers: egui::Modifiers,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut run = |events: Vec<egui::Event>| {
            paint(ctx, state, events, &mut actions);
        };
        run(vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(pos),
        ]);
        for pressed in [true, false] {
            run(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            }]);
        }
        run(vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]);
        actions
    }

    /// The window settled (thumbnails made), with the painted texts.
    fn settled(ctx: &egui::Context, state: &AppState) -> egui::FullOutput {
        let mut actions = Vec::new();
        let mut output = egui::FullOutput::default();
        for _ in 0..3 {
            output = paint(ctx, state, Vec::new(), &mut actions);
        }
        output
    }

    /// Where the box of the row whose name is `name` sits: left of its
    /// thumbnail, at the middle of the row.
    fn box_of(output: &egui::FullOutput, name: &str) -> egui::Pos2 {
        let at = output
            .shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(text) if text.galley.job.text == name => Some(text.pos),
                _ => None,
            })
            .expect("the name is painted");
        egui::pos2(
            at.x - (BOX_WIDTH / 2.0 + 3.0 + THUMB.x + MARGIN * 2.0),
            at.y + 26.0,
        )
    }

    /// A plain click on a row ticks it alone, Ctrl+click toggles it, Shift+click
    /// ticks a range; a damaged row answers nothing. Witness: ignore the
    /// modifiers, or let the damaged row answer.
    #[test]
    fn the_row_clicks_follow_the_project_manager() {
        let dir = tempfile::tempdir().unwrap();
        let (_session, state) = bench(dir.path());
        let ctx = context();
        let shown = texts(&settled(&ctx, &state).shapes);
        let gamma = text_exact(&shown, "Gamma").center;
        let damaged = text_exact(&shown, &tr!("document-graphs-damaged")).center;
        let none = egui::Modifiers::NONE;
        assert_eq!(click_with(&ctx, &state, damaged, none), []);
        assert_eq!(
            click_with(&ctx, &state, gamma, none),
            [Action::SelectDocumentGraph(2)]
        );
        assert_eq!(
            click_with(&ctx, &state, gamma, egui::Modifiers::COMMAND),
            [Action::ToggleDocumentGraph(2)]
        );
        assert_eq!(
            click_with(&ctx, &state, gamma, egui::Modifiers::SHIFT),
            [Action::SelectDocumentGraphRange(2)]
        );
    }

    /// The box toggles its row (a backup for the shortcuts); the box of a
    /// damaged row is disabled. Witness: leave the box out, or enable it for
    /// the damaged row.
    #[test]
    fn the_box_toggles_its_row_and_the_damaged_box_is_inert() {
        let dir = tempfile::tempdir().unwrap();
        let (_session, state) = bench(dir.path());
        let ctx = context();
        let output = settled(&ctx, &state);
        let none = egui::Modifiers::NONE;
        let beta = box_of(&output, "Beta");
        assert_eq!(
            click_with(&ctx, &state, beta, none),
            [Action::ToggleDocumentGraph(1)]
        );
        let damaged = box_of(&output, &tr!("document-graphs-damaged"));
        assert_eq!(click_with(&ctx, &state, damaged, none), []);
    }

    /// Open is greyed while nothing is ticked, even on Enter; ticked, it opens
    /// the ticked rows (button and Enter); Esc cancels; Check All and Check
    /// None are in the footer. Witness: gate on the focus instead of the
    /// ticks.
    #[test]
    fn open_needs_a_tick_and_the_footer_checks_all_or_none() {
        let dir = tempfile::tempdir().unwrap();
        let (_session, mut state) = bench(dir.path());
        let ctx = context();
        let shown = texts(&settled(&ctx, &state).shapes);
        let open = text_exact(&shown, &tr!("document-graphs-open")).center;
        let check_all = text_exact(&shown, &tr!("document-graphs-check-all")).center;
        let check_none = text_exact(&shown, &tr!("document-graphs-check-none")).center;
        let none = egui::Modifiers::NONE;
        assert_eq!(click_with(&ctx, &state, open, none), [], "greyed");
        assert_eq!(asked(&ctx, &state, vec![key(egui::Key::Enter)]), []);
        assert_eq!(
            click_with(&ctx, &state, check_all, none),
            [Action::CheckAllDocumentGraphs(true)]
        );
        assert_eq!(
            click_with(&ctx, &state, check_none, none),
            [Action::CheckAllDocumentGraphs(false)]
        );
        state.dispatch(Action::CheckAllDocumentGraphs(true));
        settled(&ctx, &state);
        assert_eq!(
            click_with(&ctx, &state, open, none),
            [Action::OpenDocumentGraphs]
        );
        assert_eq!(
            asked(&ctx, &state, vec![key(egui::Key::Enter)]),
            [Action::OpenDocumentGraphs]
        );
        assert_eq!(
            asked(&ctx, &state, vec![key(egui::Key::Escape)]),
            [Action::CloseDocumentGraphs]
        );
    }

    /// Space toggles the focused row, ↓ and ↑ move the focus over the readable
    /// rows and tick nothing. Witness: let the arrows tick.
    #[test]
    fn space_toggles_the_focus_and_the_arrows_move_it() {
        let dir = tempfile::tempdir().unwrap();
        let (_session, state) = bench(dir.path());
        let ctx = context();
        settled(&ctx, &state);
        assert_eq!(
            asked(&ctx, &state, vec![key(egui::Key::Space)]),
            [Action::ToggleDocumentGraph(1)],
            "the focus starts on the first readable row"
        );
        assert_eq!(
            asked(&ctx, &state, vec![key(egui::Key::ArrowDown)]),
            [Action::FocusDocumentGraph(2)]
        );
    }

    /// Escape cancels the list.
    #[test]
    fn escape_cancels() {
        let dir = tempfile::tempdir().unwrap();
        let (_session, state) = bench(dir.path());
        let ctx = context();
        settled(&ctx, &state);
        assert_eq!(
            asked(&ctx, &state, vec![key(egui::Key::Escape)]),
            [Action::CloseDocumentGraphs]
        );
    }

    /// Nothing is painted, and the textures are given back, once the list is
    /// closed.
    #[test]
    fn a_closed_list_paints_nothing_and_forgets_its_textures() {
        let dir = tempfile::tempdir().unwrap();
        let (_session, mut state) = bench(dir.path());
        let ctx = context();
        let mut actions = Vec::new();
        paint(&ctx, &state, Vec::new(), &mut actions);
        assert!(ctx
            .data(|data| data.get_temp::<Thumbnails>(thumbnails_id()))
            .is_some());
        state.dispatch(Action::CloseDocumentGraphs);
        let output = paint(&ctx, &state, Vec::new(), &mut actions);
        assert!(texts(&output.shapes).is_empty());
        assert!(ctx
            .data(|data| data.get_temp::<Thumbnails>(thumbnails_id()))
            .is_none());
    }
}
