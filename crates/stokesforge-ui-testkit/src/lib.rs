//! Test helpers shared by the UI crates (#128, #669): the UI crates
//! (`stokesforge-app`, `stokesforge-widgets`, the panel crates…) use them in
//! their tests, never in production.
//!
//! Each surface used to write its own copies of these helpers (up to four
//! for `painted`, three for `context`); a fix had to be redone everywhere.
//! They live here once, and the `tests` modules import them by name
//! (`use stokesforge_ui_testkit::{…}`, never `*`: see
//! `no_global_import_outside_tests`, which tolerates the tests but not the
//! vagueness).
//!
//! # Boundary
//!
//! The helpers take and return only `egui` and `stokesforge-core` types, never a
//! type of `stokesforge-widgets`: the widget kit lists this crate as a
//! dev-dependency, so its unit tests link a second copy of the kit, and a kit
//! type crossing this boundary would belong to the wrong copy.
//!
//! What stays in the shell, on purpose: the benches (`app/test_support.rs`),
//! which mount a `StokesForgeApp`; `grid::tests::Bench::image` and
//! `workbook::tests::click`, which drive a bench or a paint closure rather
//! than a bare context; and `menus::tests::context`, which adds the image
//! loaders and AccessKit to the base from here.

pub mod list_gestures;

use stokesforge_core::{Column, NodeId, Project};

/// A context with the application's fonts and theme: the width of tabs,
/// labels and menus depends on them.
pub fn context() -> egui::Context {
    let context = egui::Context::default();
    context.set_fonts(stokesforge_render_egui::font_definitions());
    stokesforge_widgets::theme::install(&context);
    context
}

/// The raw input of a frame of `size` with `events`.
fn raw_input(size: egui::Vec2, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        events,
        ..Default::default()
    }
}

/// A frame of `size` with `events`, where `content` draws; returns the full
/// output, textures dropped. Time advances only 1/60 s per frame: see
/// [`image`] for the surfaces whose animations must run to the end.
pub fn frame_of(
    context: &egui::Context,
    size: egui::Vec2,
    events: Vec<egui::Event>,
    content: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = context.run_ui(raw_input(size, events), content);
    output.textures_delta.clear();
    output
}

/// [`frame_of`] as seen by the viewport `viewport` (a detached window), the frame
/// at the absolute `time` in seconds (`None`: egui's default, 1/60 s after the
/// previous frame of that viewport); a drag that scrolls with time needs real steps.
pub fn frame_in_after(
    context: &egui::Context,
    viewport: egui::ViewportId,
    size: egui::Vec2,
    events: Vec<egui::Event>,
    time: Option<f64>,
    content: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut raw = raw_input(size, events);
    raw.time = time;
    raw.viewport_id = viewport;
    raw.viewports
        .insert(viewport, egui::ViewportInfo::default());
    let mut output = context.run_ui(raw, content);
    output.textures_delta.clear();
    output
}

/// A 1400 × 900 frame with `events`, 0.1 s after the previous one; returns
/// what was painted. Time advances so that animated scrolling runs to the end
/// (the tab strip shows the tab chosen by `scroll_to_rect`, spread over 0.3 s
/// at most).
pub fn image(
    context: &egui::Context,
    events: Vec<egui::Event>,
    content: impl FnMut(&mut egui::Ui),
) -> Vec<egui::epaint::ClippedShape> {
    let mut raw = raw_input(egui::vec2(1400.0, 900.0), events);
    raw.time = Some(context.input(|input| input.time) + 0.1);
    let mut output = context.run_ui(raw, content);
    output.textures_delta.clear();
    output.shapes
}

/// A key pressed, without modifier.
pub fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// A click of `button` at `pos`, spread over three frames (hover, press,
/// release) as egui's click detection requires.
pub fn click(
    context: &egui::Context,
    pos: egui::Pos2,
    button: egui::PointerButton,
    mut content: impl FnMut(&mut egui::Ui),
) {
    image(context, vec![egui::Event::PointerMoved(pos)], &mut content);
    for pressed in [true, false] {
        image(
            context,
            vec![egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::default(),
            }],
            &mut content,
        );
    }
}

/// Was a text containing `needle` painted?
pub fn painted(output: &egui::FullOutput, needle: &str) -> bool {
    output.shapes.iter().any(|painted| {
        matches!(&painted.shape,
            egui::Shape::Text(shape) if shape.galley.job.text.contains(needle))
    })
}

/// A painted text: its content, its effective color and its center.
#[derive(Debug)]
pub struct Text {
    pub text: String,
    pub color: egui::Color32,
    pub center: egui::Pos2,
    /// Written in bold (`theme::bold`): the weight is a font variation, not a
    /// color.
    pub bold: bool,
}

/// All the texts painted in `shapes`, with their effective color.
pub fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<Text> {
    shapes
        .iter()
        .filter_map(|painted| match &painted.shape {
            egui::Shape::Text(shape) => {
                let section = shape
                    .galley
                    .job
                    .sections
                    .first()
                    .map_or(egui::Color32::PLACEHOLDER, |s| s.format.color);
                let color =
                    shape
                        .override_text_color
                        .unwrap_or(if section == egui::Color32::PLACEHOLDER {
                            shape.fallback_color
                        } else {
                            section
                        });
                Some(Text {
                    text: shape.galley.job.text.clone(),
                    color,
                    center: shape.pos + shape.galley.rect.center().to_vec2(),
                    bold: shape
                        .galley
                        .job
                        .sections
                        .iter()
                        .any(|s| s.format.coords == stokesforge_widgets::theme::bold_variations()),
                })
            }
            _ => None,
        })
        .collect()
}

/// The painted text exactly equal to `wanted`, if there is exactly one.
pub fn text_exact<'a>(texts: &'a [Text], wanted: &str) -> &'a Text {
    let found: Vec<&Text> = texts.iter().filter(|t| t.text == wanted).collect();
    assert_eq!(
        found.len(),
        1,
        "{wanted:?} must be painted once: {:?}",
        texts.iter().map(|t| &t.text).collect::<Vec<_>>()
    );
    found[0]
}

/// The labels of a list rendered by `label`, all distinct and non-empty: two
/// choices of one drop-down list that display the same can no longer be told
/// apart.
pub fn distinct<T: std::fmt::Debug>(choices: &[T], label: impl Fn(&T) -> String) {
    let labels: Vec<String> = choices.iter().map(&label).collect();
    for (i, a) in labels.iter().enumerate() {
        assert!(!a.trim().is_empty(), "{:?} has no label", choices[i]);
        for (j, b) in labels.iter().enumerate().skip(i + 1) {
            assert_ne!(
                a, b,
                "{:?} and {:?} display the same",
                choices[i], choices[j]
            );
        }
    }
}

/// A workbook with one sheet of two columns `[0, 1]` under the root: returns
/// the nodes of these columns (x, y), enough to plot a curve.
pub fn xy_columns(project: &mut Project) -> (NodeId, NodeId) {
    let root = project.root();
    let book = project.add_empty_workbook(root, None).unwrap();
    let sheet = project.add_worksheet(book, None).unwrap();
    let x = project
        .add_column(sheet, None, None, Column::from_f64(&[0.0, 1.0]))
        .unwrap();
    let y = project
        .add_column(sheet, None, None, Column::from_f64(&[0.0, 1.0]))
        .unwrap();
    (x, y)
}

/// The accent bars of the selected list rows painted in `shapes` (width of
/// `list_row::LIST_ROW_MARK`, 3 pt, in the accent color): one per selected row,
/// as tall as the row, at its left edge. The tests of the surfaces count them
/// instead of reading the row backgrounds, which the kit keeps to itself.
pub fn selected_row_marks(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Rect> {
    let accent = stokesforge_widgets::theme::accent();
    shapes
        .iter()
        .filter_map(|painted| match &painted.shape {
            egui::Shape::Rect(rect) if rect.fill == accent && rect.rect.width() == 3.0 => {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect()
}

/// For each accent bar of [`selected_row_marks`], the shape painted just before
/// it, when it is a rectangle (whatever its fill): the background of the selected
/// row, with its index among `shapes` (to check it is painted under the widgets
/// of the row). The kit paints the background, then the bar, back to back.
pub fn selected_row_backgrounds(shapes: &[egui::epaint::ClippedShape]) -> Vec<(usize, egui::Rect)> {
    let accent = stokesforge_widgets::theme::accent();
    let mut found = Vec::new();
    for (index, painted) in shapes.iter().enumerate().skip(1) {
        let egui::Shape::Rect(bar) = &painted.shape else {
            continue;
        };
        if bar.fill != accent || bar.rect.width() != 3.0 {
            continue;
        }
        if let egui::Shape::Rect(background) = &shapes[index - 1].shape {
            found.push((index - 1, background.rect));
        }
    }
    found
}

/// The page of the caret-in-view tests (#681): a scrolling page of 30 rows
/// with the field `draw` adds at row 16 (away from both ends, where the
/// scroll would clamp and hide a missing follow), the view at the top so the
/// field is below it. `draw` returns the field's response; the field is given
/// the focus, four keys are typed one frame apart, the page settles. Returns
/// the field's rectangle and the view's clip: a field that followed ends with
/// its bottom on the clip's bottom edge, to a few points.
pub fn typed_below_the_view(
    mut draw: impl FnMut(&mut egui::Ui) -> egui::Response,
) -> (egui::Rect, egui::Rect) {
    let context = context();
    let size = egui::vec2(400.0, 300.0);
    let mut seen = (egui::Rect::NOTHING, egui::Rect::NOTHING);
    for frame in 0..60 {
        let events = if (12..16).contains(&frame) {
            vec![egui::Event::Text("Z".to_owned())]
        } else {
            Vec::new()
        };
        let _ = frame_of(&context, size, events, |ui| {
            stokesforge_widgets::theme::page_scroll_area()
                .id_salt("caret_in_view_page")
                .show(ui, |ui| {
                    for row in 0..30 {
                        if row == 16 {
                            let response = draw(ui);
                            if frame == 1 {
                                response.request_focus();
                            }
                            seen = (response.rect, ui.clip_rect());
                        } else {
                            ui.label(format!("row {row}"));
                        }
                    }
                });
        });
    }
    seen
}
