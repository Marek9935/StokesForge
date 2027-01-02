//! Text and object format bars, and the contextual toolbar: what they show
//! ([`StokesForgeApp::format_target`], [`StokesForgeApp::text_format_state`],
//! [`StokesForgeApp::object_format_state`], [`StokesForgeApp::tools_context`])
//! and what they do ([`StokesForgeApp::run_toolbar_request`]).
//!
//! The buttons themselves live in `crate::toolbar`; the Typst markup of a
//! passage in `stokesforge_app_state::text_format`; here, the link between the
//! two and the selection of the graph view (floating or detached). The font,
//! and for a title or the legend the size and the color, are fields of the
//! zone ([`StokesForgeApp::format_zone`], #77/#78/#90), never a
//! `#text(font: …)` tag in the content.
//!
//! Moved out of `app.rs` as is (#122).

use eframe::egui;
use stokesforge_core::NodeId;
use stokesforge_render_egui::{GraphView, TextTarget};

use crate::toolbar::ToolbarRequest;
use stokesforge_app_state::state::{active_graph, Action, ActiveTabKind, LinkedTextEdit};

use super::graph_text_edit::{
    annotation_editor, annotation_editor_id, field_selection, is_editing_text, post_face_warning,
    post_pending_format, post_pending_zone_font, take_face_warning, text_editor, text_editor_id,
    update_annotation_editor, TextEditTarget,
};
use super::tab::active_tab_kind;
use super::tab::Tab;
use super::StokesForgeApp;

/// The field of a canvas text editor, for the font list to give the focus
/// back to (`None` in a detached window, #554).
fn edit_field_of(editor: egui::Id, detached: bool) -> Option<egui::Id> {
    (!detached).then(|| editor.with("field"))
}

/// The range B and I read and act on (#587): the selection of the field being
/// edited (`field`), else the whole text of the selected zone. Unlike
/// [`edit_field_of`] this is the field in a detached window too: its selection
/// is kept in the shared context like any other.
fn style_range(ctx: &egui::Context, field: Option<egui::Id>, text: &str) -> std::ops::Range<usize> {
    let length = text.chars().count();
    match field {
        Some(field) => field_selection(ctx, field, length),
        None => 0..length,
    }
}

/// The titles, tick numbers and legends of a selection of several, the lead first (#732);
/// empty for one or none.
fn linked_set(view: &GraphView) -> Vec<stokesforge_plot::TextTarget> {
    let lead = view.selected_text();
    let mut set: Vec<_> = view
        .selected_object_set()
        .into_iter()
        .filter_map(|object| match object {
            stokesforge_render_egui::ObjectRef::Text(text) => Some(text),
            _ => None,
        })
        .collect();
    set.sort_by_key(|text| Some(*text) != lead);
    if set.len() > 1 {
        set
    } else {
        Vec::new()
    }
}

/// The free texts of the selection, the lead first (#705).
fn annotation_set(view: &GraphView) -> Vec<stokesforge_plot::AnnotationRef> {
    let lead = view.selected_annotation();
    let mut all: Vec<_> = view
        .selected_object_set()
        .into_iter()
        .filter_map(|object| match object {
            stokesforge_render_egui::ObjectRef::Annotation(a) => Some(a),
            _ => None,
        })
        .collect();
    all.sort_by_key(|a| Some(*a) != lead);
    all
}

/// The shapes the object bar acts on: the selected ones, `lead` first (#705).
fn shape_set(
    view: &GraphView,
    lead: stokesforge_plot::ShapeRef,
) -> Vec<stokesforge_plot::ShapeRef> {
    let mut all: Vec<_> = view
        .selected_object_set()
        .into_iter()
        .filter_map(|object| match object {
            stokesforge_render_egui::ObjectRef::Shape(shape) => Some(shape),
            _ => None,
        })
        .collect();
    if !all.contains(&lead) {
        all.push(lead);
    }
    all.sort_by_key(|shape| *shape != lead);
    all
}

/// The value every member shares, `None` when they differ (#756).
fn common<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

/// The settings of a free text as the format bar shows them, B and I read on
/// `range` of its text.
fn annotation_style(
    ctx: &egui::Context,
    spec: &stokesforge_plot::PlotSpec,
    annotation: &stokesforge_plot::AnnotationSpec,
    field: Option<egui::Id>,
) -> crate::toolbar::TextFormatState {
    crate::toolbar::TextFormatState {
        family: Some(
            annotation
                .resolved_family(spec.graph_text())
                .unwrap_or(stokesforge_render_egui::FontSet::default().sans_family_name())
                .into(),
        ),
        size: Some(annotation.resolved_size(spec.graph_text())),
        color: Some(annotation.color.clone()),
        auto_family: annotation.font.trim().is_empty(),
        auto_size: annotation.follows_graph_size,
        align: Some(annotation.align),
        ..Default::default()
    }
    .with_markup(&annotation.text)
    .with_styles(&annotation.text, style_range(ctx, field, &annotation.text))
}

/// Whether `target` holds bold and italic as fields of its font (#756), for
/// want of a text of its own; a title writes them in its markup.
fn has_style_flags(target: TextTarget) -> bool {
    matches!(
        target,
        TextTarget::Legend { .. } | TextTarget::ColorBar { .. } | TextTarget::TickLabels { .. }
    )
}

/// The bold (italic) flag of `font`, for `format` Bold (Italic).
fn style_flag(
    font: &stokesforge_plot::TextFont,
    format: &stokesforge_app_state::text_format::TextFormat,
) -> bool {
    match format {
        stokesforge_app_state::text_format::TextFormat::Bold => font.is_bold(),
        _ => font.is_italic(),
    }
}

/// Writes [`style_flag`].
fn set_style_flag(
    font: &mut stokesforge_plot::TextFont,
    format: &stokesforge_app_state::text_format::TextFormat,
    on: bool,
) {
    match format {
        stokesforge_app_state::text_format::TextFormat::Bold => font.bold = Some(on),
        _ => font.italic = Some(on),
    }
}

/// The settings of the title, legend or colour bar `target` as the format bar
/// shows them: `text` is its markup (empty for one without a text of its own),
/// B and I read on the selection of `field`, else on all of it — on the flags
/// shown, for a legend or colour bar outside editing.
fn zone_style(
    ctx: &egui::Context,
    spec: &stokesforge_plot::PlotSpec,
    target: TextTarget,
    text: &str,
    field: Option<egui::Id>,
) -> Option<crate::toolbar::TextFormatState> {
    // The stored font decides what is Auto; the shown one (the colour bar
    // follows the legend field by field, #614) what is drawn.
    let font = target.font(spec)?;
    let shown = target.shown_font(spec)?;
    use stokesforge_plot::TextRole;
    let role = match target {
        TextTarget::Title => TextRole::Title,
        TextTarget::PanelTitle { .. } => TextRole::PanelTitle,
        TextTarget::AxisTitle { .. } => TextRole::AxisTitle,
        TextTarget::Legend { .. } | TextTarget::TickLabels { .. } => TextRole::Label,
        // The bar's title, which the toolbar edits (#614).
        TextTarget::ColorBar { .. } => TextRole::AxisTitle,
    };
    // The size an Auto text starts from: the graph's base (#634).
    let default_size = spec.graph_text().base_size(role);
    let mut state = crate::toolbar::TextFormatState {
        family: Some(
            shown
                .resolved_family(spec.graph_text())
                .unwrap_or(stokesforge_render_egui::FontSet::default().sans_family_name())
                .into(),
        ),
        // The size actually drawn: the graph text scale included (#545),
        // so "Auto (N)" shows the real N.
        size: Some(shown.resolved_size(spec.graph_text(), default_size)),
        color: target.color(spec),
        auto_family: font.family().is_none(),
        auto_size: font.size.is_none(),
        // Tick numbers are laid out by their axis (#756).
        align: (!matches!(target, TextTarget::TickLabels { .. })).then_some(font.align),
        axis_color: matches!(target, TextTarget::TickLabels { .. }),
        ..Default::default()
    }
    .with_markup(text)
    .with_styles(text, style_range(ctx, field, text));
    if field.is_none() && has_style_flags(target) {
        (state.bold, state.italic) = (shown.is_bold(), shown.is_italic());
    }
    Some(state)
}

impl StokesForgeApp {
    /// What the contextual bar shows for the foreground window.
    pub(super) fn tools_context(&self, active_tab: Option<Tab>) -> crate::toolbar::ToolsContext {
        use crate::toolbar::ToolsContext;
        match active_tab_kind(active_tab) {
            ActiveTabKind::Graph(graph) => ToolsContext::Graph {
                graph,
                tool: self
                    .read_graph_view(graph, GraphView::tool)
                    .unwrap_or_default(),
                layout_mode: self
                    .read_graph_view(graph, GraphView::layout_mode)
                    .unwrap_or(false),
            },
            ActiveTabKind::Book(book) => {
                let sheet = self.state.selected_sheet_in(book);
                let columns = sheet
                    .and_then(|sheet| {
                        self.state
                            .selection(sheet)
                            .map(|selection| selection.columns(self.state.tree(), sheet))
                    })
                    .unwrap_or_default();
                ToolsContext::Book {
                    book,
                    sheet,
                    columns,
                }
            }
            _ => ToolsContext::None,
        }
    }

    /// What the format bar acts on: a field being edited in place, otherwise a
    /// selected free text, otherwise nothing (issue #63).
    pub(super) fn format_target(
        &self,
        ctx: &egui::Context,
        active_tab: Option<Tab>,
    ) -> crate::toolbar::FormatTarget {
        use crate::toolbar::FormatTarget;
        let Some(graph) = active_graph(active_tab_kind(active_tab)) else {
            return FormatTarget::None;
        };
        self.read_graph_view(graph, |view| {
            if is_editing_text(ctx, view) {
                FormatTarget::Field
            } else if view.selected_annotation().is_some() {
                FormatTarget::Block
            } else if view.selected_text().is_some() {
                FormatTarget::Zone
            } else {
                FormatTarget::None
            }
        })
        .unwrap_or(FormatTarget::None)
    }

    /// Reads the settings of the targeted zone and the defaults of the shared
    /// pipeline. The draft being edited takes precedence over the model, in a
    /// detached window too. Several selected texts show what they share
    /// (#756).
    pub(super) fn text_format_state(
        &self,
        ctx: &egui::Context,
        active_tab: Option<Tab>,
    ) -> crate::toolbar::TextFormatState {
        use crate::toolbar::TextFormatState;
        let Some(graph) = active_graph(active_tab_kind(active_tab)) else {
            return TextFormatState::default();
        };
        let Some(spec) = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
        else {
            return TextFormatState::default();
        };
        // The editor of a detached graph lives in another viewport: its field
        // is never asked for the focus from the root.
        let detached = self.detached_graphs.contains_key(&graph);
        let state = self
            .read_graph_view(graph, |view| {
                let annotation_editor = annotation_editor(ctx, view);
                let annotation = annotation_editor
                    .as_ref()
                    .map(|editor| &editor.draft)
                    .or_else(|| {
                        view.selected_annotation()
                            .and_then(|target| target.get(&spec))
                    });
                if let Some(annotation) = annotation {
                    let set = annotation_set(view);
                    if annotation_editor.is_none() && set.len() > 1 {
                        let members: Vec<_> = set
                            .iter()
                            .filter_map(|target| target.get(&spec))
                            .map(|member| {
                                (annotation_style(ctx, &spec, member, None), true, true, true)
                            })
                            .collect();
                        let source = egui::Id::new((graph, &set));
                        return Some(TextFormatState::merged(&members, source));
                    }
                    let field = annotation_editor
                        .as_ref()
                        .map(|_| annotation_editor_id(view).with("field"));
                    return Some(TextFormatState {
                        source: Some(egui::Id::new((
                            graph,
                            annotation_editor
                                .as_ref()
                                .map(|e| e.target)
                                .or_else(|| view.selected_annotation()),
                            annotation_editor.is_some(),
                        ))),
                        edit_field: annotation_editor
                            .as_ref()
                            .and_then(|_| edit_field_of(annotation_editor_id(view), detached)),
                        ..annotation_style(ctx, &spec, annotation, field)
                    });
                }
                let editor = text_editor(ctx, view);
                let target = editor
                    .as_ref()
                    .map(|editor| match editor.target {
                        TextEditTarget::Title(target) => Some(target),
                        TextEditTarget::LegendEntry { legend, .. } => {
                            Some(TextTarget::Legend { panel: legend })
                        }
                        // A group name has no font of its own.
                        TextEditTarget::GroupName(_) => None,
                    })
                    .unwrap_or_else(|| view.selected_text())?;
                let set = linked_set(view);
                if editor.is_none() && set.len() > 1 {
                    let members: Vec<_> = set
                        .iter()
                        .filter_map(|member| {
                            let text = member.text(&spec);
                            let style = zone_style(
                                ctx,
                                &spec,
                                *member,
                                text.as_deref().unwrap_or_default(),
                                None,
                            )?;
                            // The colour bar takes no colour of its own.
                            let colored = !matches!(member, TextTarget::ColorBar { .. });
                            // An empty title is still aligned by the click.
                            let aligns = text.is_some();
                            let styles = has_style_flags(*member)
                                || text.is_some_and(|text| !text.is_empty());
                            Some((style, aligns, styles, colored))
                        })
                        .collect();
                    let source = egui::Id::new((graph, &set));
                    return Some(TextFormatState::merged(&members, source));
                }
                let text = editor
                    .as_ref()
                    .map(|editor| editor.buffer.clone())
                    .or_else(|| target.text(&spec))
                    .unwrap_or_default();
                let field = editor.as_ref().map(|_| text_editor_id(view).with("field"));
                Some(TextFormatState {
                    source: Some(egui::Id::new((
                        graph,
                        target,
                        editor.as_ref().map(|editor| editor.target),
                    ))),
                    edit_field: editor
                        .as_ref()
                        .and_then(|_| edit_field_of(text_editor_id(view), detached)),
                    ..zone_style(ctx, &spec, target, &text, field)?
                })
            })
            .flatten();
        state.unwrap_or_default()
    }

    /// The selected graphic object of the foreground graph, with its address
    /// (issue #64).
    fn selected_object(
        &self,
        active_tab: Option<Tab>,
    ) -> Option<(
        NodeId,
        stokesforge_render_egui::ShapeRef,
        stokesforge_render_egui::ShapeSpec,
    )> {
        let graph = active_graph(active_tab_kind(active_tab))?;
        let target = self
            .read_graph_view(graph, GraphView::selected_shape)
            .flatten()?;
        let shape = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
            .and_then(|spec| target.get(&spec).cloned())?;
        Some((graph, target, shape))
    }

    /// What the object format bar shows: what the selected curves or shapes
    /// share (#756).
    pub(super) fn object_format_state(
        &self,
        active_tab: Option<Tab>,
    ) -> Option<crate::toolbar::ObjectFormatState> {
        let graph = active_graph(active_tab_kind(active_tab))?;
        if let Some(target) = self.selected_series(graph) {
            let spec = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)?;
            let lead = spec.series_at(target)?;
            let set = self
                .read_graph_view(graph, GraphView::selected_series_set)
                .unwrap_or_default();
            let lines = || set.iter().filter_map(|member| spec.series_at(*member));
            return Some(crate::toolbar::ObjectFormatState {
                target: egui::Id::new((graph, target, &set)),
                closed: false,
                line_color: common(lines().map(|s| &s.line.color))
                    .cloned()
                    .or_else(|| (set.len() < 2).then(|| lead.line.color.clone())),
                fill_color: Some(String::new()),
                line_width: common(lines().map(|s| s.line.width))
                    .or_else(|| (set.len() < 2).then_some(lead.line.width)),
            });
        }
        let (_, target, shape) = self.selected_object(active_tab)?;
        let spec = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)?;
        let set = self.read_graph_view(graph, |view| shape_set(view, target))?;
        let shapes = || set.iter().filter_map(|member| member.get(&spec));
        // Only a closed shape takes a fill: the others are not compared.
        let fills = || shapes().filter(|s| s.kind.is_closed());
        Some(crate::toolbar::ObjectFormatState {
            target: egui::Id::new((graph, &set)),
            closed: shape.kind.is_closed(),
            line_color: common(shapes().map(|s| &s.line_color)).cloned(),
            fill_color: if fills().next().is_some() {
                common(fills().map(|s| &s.fill_color)).cloned()
            } else {
                Some(shape.fill_color)
            },
            line_width: common(shapes().map(|s| s.line_width)),
        })
    }

    /// Sets the selected object: a single undoable action, like a move
    /// (`ObjectFormat::apply` says whether something changed).
    fn format_object(
        &mut self,
        format: &stokesforge_app_state::object_format::ObjectFormat,
        active_tab: Option<Tab>,
        actions: &mut Vec<Action>,
    ) {
        if let Some(graph) = active_graph(active_tab_kind(active_tab)) {
            if let Some(lead) = self.selected_series(graph) {
                // Every selected curve takes the format, in one history
                // entry (#756).
                let mut targets = self
                    .read_graph_view(graph, GraphView::selected_series_set)
                    .unwrap_or_default();
                if !targets.contains(&lead) {
                    targets.push(lead);
                }
                if let Some(mut spec) =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                {
                    let mut changed = false;
                    for target in targets {
                        changed |= spec
                            .series_at_mut(target)
                            .is_some_and(|series| format.apply_series(series));
                    }
                    if changed {
                        actions.push(Action::SetPlotSpec { graph, spec });
                    }
                }
                return;
            }
        }
        let Some((graph, lead, _)) = self.selected_object(active_tab) else {
            return;
        };
        // Every selected shape takes the format, the lead first, in one
        // history entry (#705).
        let targets = self
            .read_graph_view(graph, |view| shape_set(view, lead))
            .unwrap_or_else(|| vec![lead]);
        let Some(spec) = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
        else {
            return;
        };
        let mut changed: Vec<_> = targets
            .into_iter()
            .filter_map(|target| {
                let mut shape = target.get(&spec).cloned()?;
                format.apply(&mut shape).then(|| (target, Box::new(shape)))
            })
            .collect();
        match changed.len() {
            0 => {}
            1 => {
                let (target, shape) = changed.remove(0);
                actions.push(Action::SetShape {
                    graph,
                    target,
                    shape,
                });
            }
            _ => actions.push(Action::SetFreeObjects {
                graph,
                annotations: Vec::new(),
                shapes: changed,
            }),
        }
    }

    /// Sets the font (or size) of the targeted text **zone**, without touching
    /// its content. Returns `true` if the request was handled; `false` lets
    /// [`StokesForgeApp::format_text`] place tags (the size of a passage of the
    /// field being edited, the color, bold…).
    ///
    /// - a free text being edited: the editor's draft
    ///   (`apply_pending_zone_font` (`graph_text_edit.rs`));
    /// - a title or a legend name being edited: the title, or the legend,
    ///   directly;
    /// - a selected title, axis title or legend: same, font and size;
    /// - a selected free text: its font;
    /// - the color of a selected title, axis title or legend: that of the
    ///   whole zone (#90); while editing, a passage (tag).
    fn format_zone(
        &mut self,
        ctx: &egui::Context,
        format: &stokesforge_app_state::text_format::TextFormat,
        active_tab: Option<Tab>,
        actions: &mut Vec<Action>,
    ) -> bool {
        use stokesforge_app_state::text_format::TextFormat;
        let Some(graph) = active_graph(active_tab_kind(active_tab)) else {
            return false;
        };
        let Some((annotation_editing, title_editing, selected_text, selected_annotation)) = self
            .read_graph_view(graph, |view| {
                (
                    annotation_editor(ctx, view).is_some(),
                    text_editor(ctx, view),
                    view.selected_text(),
                    view.selected_annotation(),
                )
            })
        else {
            return false;
        };
        // Which title zone? (`None`: no title targeted)
        let zone = match (&title_editing, selected_text) {
            (Some(editor), _) => Some(match editor.target {
                TextEditTarget::Title(target) => target,
                TextEditTarget::LegendEntry { legend, .. } => {
                    stokesforge_render_egui::TextTarget::Legend { panel: legend }
                }
                TextEditTarget::GroupName(_) => return false,
            }),
            (None, selected) if !annotation_editing => selected,
            _ => None,
        };
        // Several titles and legends selected: all of them, in one action.
        if title_editing.is_none() && !annotation_editing {
            let set = self.read_graph_view(graph, linked_set).unwrap_or_default();
            if set.len() > 1 {
                return self.format_linked_set(ctx, format, graph, &set, actions);
            }
        }
        if matches!(format, TextFormat::AutoSize) {
            if annotation_editing {
                self.read_graph_view(graph, |view| {
                    update_annotation_editor(ctx, view, |editor| {
                        editor.draft.size = stokesforge_plot::AnnotationSpec::DEFAULT_SIZE;
                        editor.draft.follows_graph_size = true;
                    });
                });
                return true;
            }
            if let Some(target) = zone {
                return self.set_zone_font(graph, target, actions, |font| font.size = None);
            }
        }
        // Alignment (#244) is a field of the box: the draft of a free text
        // being edited, otherwise the zone of a title (edited or selected),
        // otherwise the selected free text.
        if let TextFormat::Align(align) = *format {
            if annotation_editing {
                self.read_graph_view(graph, |view| {
                    update_annotation_editor(ctx, view, |editor| editor.draft.align = align);
                });
                return true;
            }
            if let Some(target) = zone {
                if matches!(target, TextTarget::TickLabels { .. }) {
                    return true;
                }
                return self.set_zone_font(graph, target, actions, |font| font.align = align);
            }
            if selected_annotation.is_some() {
                let targets = self.selected_annotations(graph);
                self.edit_selected_annotations(graph, &targets, actions, |a| a.align = align);
                return true;
            }
            return false;
        }
        if let TextFormat::Font(name) = format {
            let name = name.trim().to_owned();
            if annotation_editing {
                post_pending_zone_font(ctx, name);
                return true;
            }
            if let Some(target) = zone {
                return self.set_zone_font(graph, target, actions, |font| font.family = name);
            }
            if selected_annotation.is_some() {
                let targets = self.selected_annotations(graph);
                self.edit_selected_annotations(graph, &targets, actions, |a| a.font = name.clone());
                return true;
            }
            return false;
        }
        // Bold and italic of a selected title outside editing (#243): the tags
        // wrap the whole text, as for a free text; a text already fully
        // wrapped is unwrapped. The legend and the colour bar have no text of
        // their own: their font takes a flag, the opposite of the one shown.
        if let (TextFormat::Bold | TextFormat::Italic, Some(target), None, false) =
            (format, zone, &title_editing, annotation_editing)
        {
            if has_style_flags(target) {
                let Some(shown) =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                        .and_then(|spec| target.shown_font(&spec))
                else {
                    return true;
                };
                let on = !style_flag(&shown, format);
                if on {
                    if let Some(spec) =
                        stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                    {
                        self.warn_if_flag_face_missing(ctx, &spec, target, format);
                    }
                }
                return self.set_zone_font(graph, target, actions, |font| {
                    set_style_flag(font, format, on)
                });
            }
            if let Some(text) =
                stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                    .and_then(|spec| target.text(&spec))
            {
                let length = text.chars().count();
                let family = self.text_format_state(ctx, active_tab).family;
                let family = family.as_deref();
                self.warn_if_face_missing(ctx, family, &text, 0..length, format, true);
                actions.push(Action::SetTextContent {
                    graph,
                    target,
                    text: stokesforge_app_state::text_format::apply(&text, 0..length, format).text,
                });
            }
            return true;
        }
        // The color: that of the zone of a selected title; in a field being
        // edited it stays a tag on the highlighted passage (#90).
        if let (TextFormat::Color(color), Some(target), None, false) =
            (format, zone, &title_editing, annotation_editing)
        {
            actions.push(Action::SetTextColor {
                graph,
                target,
                color: color.clone(),
            });
            return true;
        }
        // The size: that of the zone of a selected title; in a field being
        // edited it stays a tag on the highlighted passage.
        if let (TextFormat::Size(size), Some(target), None, false) =
            (format, zone, &title_editing, annotation_editing)
        {
            if size.is_finite() && *size > 0.0 {
                let size = *size;
                return self.set_zone_font(graph, target, actions, |font| font.size = Some(size));
            }
        }
        false
    }

    /// [`Self::format_zone`] over a set of titles and legends (#732), the lead
    /// first: each member takes what it can (the legend and the colour bar have
    /// no text to align, the colour bar no colour), in one action. `false` for a format a title does not take either.
    fn format_linked_set(
        &mut self,
        ctx: &egui::Context,
        format: &stokesforge_app_state::text_format::TextFormat,
        graph: NodeId,
        set: &[stokesforge_plot::TextTarget],
        actions: &mut Vec<Action>,
    ) -> bool {
        use stokesforge_app_state::text_format::{apply, is_applied, TextFormat};
        let Some(spec) = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
        else {
            return true;
        };
        let fonts = |edit: &dyn Fn(&mut stokesforge_plot::TextFont)| {
            set.iter()
                .filter_map(|target| {
                    let mut font = target.font(&spec)?;
                    edit(&mut font);
                    Some(LinkedTextEdit::Font(*target, font))
                })
                .collect::<Vec<_>>()
        };
        let edits = match format {
            TextFormat::AutoSize => fonts(&|font| font.size = None),
            TextFormat::Size(size) if size.is_finite() && *size > 0.0 => {
                fonts(&|font| font.size = Some(*size))
            }
            TextFormat::Font(name) => fonts(&|font| font.family = name.trim().to_owned()),
            TextFormat::Align(align) => fonts(&|font| font.align = *align)
                .into_iter()
                .filter(|edit| {
                    matches!(edit, LinkedTextEdit::Font(target, _) if target.text(&spec).is_some())
                })
                .collect(),
            TextFormat::Color(color) => set
                .iter()
                .map(|target| LinkedTextEdit::Color(*target, color.clone()))
                .collect(),
            TextFormat::Bold | TextFormat::Italic => {
                // Each member with its text (`None`: a flag of its font) and
                // whether it has the style.
                let mut members: Vec<_> = set
                    .iter()
                    .filter_map(|target| {
                        if has_style_flags(*target) {
                            let shown = target.shown_font(&spec)?;
                            return Some((*target, None, style_flag(&shown, format)));
                        }
                        // An empty title has nothing to embolden, and would
                        // keep the set from ever being all bold.
                        let text = target.text(&spec).filter(|text| !text.is_empty())?;
                        let applied = is_applied(&text, format);
                        Some((*target, Some(text), applied))
                    })
                    .collect();
                if members.is_empty() {
                    return true;
                }
                // Put on every member until all have it, then taken off
                // every one (#756).
                let applied = members.iter().all(|(.., has)| *has);
                members.retain(|(.., has)| *has == applied);
                // The first member taking the style whose family lacks it says so.
                let title_warned = members
                    .iter()
                    .filter_map(|(target, text, _)| Some((target, text.as_deref()?)))
                    .any(|(target, text)| {
                        let family = zone_style(ctx, &spec, *target, text, None)
                            .and_then(|style| style.family);
                        let length = text.chars().count();
                        let family = family.as_deref();
                        self.warn_if_face_missing(ctx, family, text, 0..length, format, true)
                    });
                if !title_warned && !applied {
                    members
                        .iter()
                        .filter(|(_, text, _)| text.is_none())
                        .any(|(target, ..)| {
                            self.warn_if_flag_face_missing(ctx, &spec, *target, format)
                        });
                }
                // The legend before the colour bar, which follows it
                // (`TextTarget::set_font`).
                members.sort_by_key(|(target, ..)| matches!(target, TextTarget::ColorBar { .. }));
                members
                    .into_iter()
                    .filter_map(|(target, text, _)| match text {
                        Some(text) => {
                            let length = text.chars().count();
                            let text = apply(&text, 0..length, format).text;
                            Some(LinkedTextEdit::Content(target, text))
                        }
                        None => {
                            let mut font = target.font(&spec)?;
                            set_style_flag(&mut font, format, !applied);
                            Some(LinkedTextEdit::Font(target, font))
                        }
                    })
                    .collect()
            }
            _ => return false,
        };
        if !edits.is_empty() {
            actions.push(Action::SetLinkedTexts { graph, edits });
        }
        true
    }

    /// Sets the font or size of the title zone `target`: reads the current
    /// font from the model, changes it with `edit`, and pushes **one**
    /// undoable action. Always `true` (the request is handled even if the
    /// graph no longer has this text).
    fn set_zone_font(
        &self,
        graph: NodeId,
        target: stokesforge_render_egui::TextTarget,
        actions: &mut Vec<Action>,
        edit: impl FnOnce(&mut stokesforge_plot::TextFont),
    ) -> bool {
        if let Some(mut font) =
            stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                .and_then(|spec| target.font(&spec))
        {
            edit(&mut font);
            actions.push(Action::SetTextFont {
                graph,
                target,
                font,
            });
        }
        true
    }

    /// The text and the field id of the text being edited in place on graph
    /// `graph` (a title or legend name, or a free text), if any.
    fn editing_field(&self, ctx: &egui::Context, graph: NodeId) -> Option<(String, egui::Id)> {
        self.read_graph_view(graph, |view| {
            let annotation = annotation_editor_id(view);
            if let Some(editor) = annotation_editor(ctx, view) {
                return Some((editor.draft.text, annotation.with("field")));
            }
            let title = text_editor_id(view);
            text_editor(ctx, view).map(|editor| (editor.buffer, title.with("field")))
        })
        .flatten()
    }

    /// Says, in orange, that a click on Bold or Italic asks for a face the
    /// `family` of the text does not have (#584, S-M4 / S-R18: done, but not as
    /// asked). `true` when it said so. Decided at the click, on the text as it will be: `format`
    /// applied to `range` of `text`, then the style of the result at the
    /// selection it leaves. Nothing when the click removes the style, when the
    /// family is not known (a hand-typed `#text(font:)`) or has the face.
    fn warn_if_face_missing(
        &mut self,
        ctx: &egui::Context,
        family: Option<&str>,
        text: &str,
        range: std::ops::Range<usize>,
        format: &stokesforge_app_state::text_format::TextFormat,
        deferred: bool,
    ) -> bool {
        use stokesforge_app_state::face_gaps::note_for;
        use stokesforge_app_state::text_format::{apply, styles_at, styles_in, TextFormat};
        if !matches!(format, TextFormat::Bold | TextFormat::Italic) {
            return false;
        }
        let Some(family) = family else {
            return false;
        };
        // The click removes the style (the button shows pressed): nothing to
        // say. Read from the state, not from the length of the result: a split
        // makes the text longer (#587).
        let (bold, italic) = styles_at(text, range.clone());
        if match format {
            TextFormat::Bold => bold,
            _ => italic,
        } {
            return false;
        }
        let done = apply(text, range, format);
        let asked = |&(bold, italic): &(bool, bool)| match format {
            TextFormat::Bold => bold,
            _ => italic,
        };
        let note = styles_in(&done.text, done.selection)
            .into_iter()
            .filter(asked)
            .find_map(|(bold, italic)| note_for(family, bold, italic));
        let Some(note) = note else {
            return false;
        };
        let text = note.message();
        if deferred {
            // The command of the click comes next and says its own plain line
            // (`Edit Graph`), which would replace this orange one: it is said
            // once the command is done (`say_pending_face_warning`).
            post_face_warning(ctx, text);
        } else {
            self.state.warn(text);
        }
        true
    }

    /// [`Self::warn_if_face_missing`] for the legend or colour bar `target`,
    /// whose flag of `format` the click puts on: its font as it will be, with
    /// the markup of the legend names on top. `true` when it said so.
    fn warn_if_flag_face_missing(
        &self,
        ctx: &egui::Context,
        spec: &stokesforge_plot::PlotSpec,
        target: TextTarget,
        format: &stokesforge_app_state::text_format::TextFormat,
    ) -> bool {
        use stokesforge_app_state::face_gaps::note_for;
        use stokesforge_app_state::text_format::styles_in;
        let Some(mut font) = target.shown_font(spec) else {
            return false;
        };
        set_style_flag(&mut font, format, true);
        let family = font
            .resolved_family(spec.graph_text())
            .unwrap_or(stokesforge_render_egui::FontSet::default().sans_family_name());
        let (bold, italic) = (font.is_bold(), font.is_italic());
        let names = match target {
            TextTarget::Legend { panel } => spec
                .listed_layers(panel)
                .into_iter()
                .filter_map(|layer| spec.panels.get(layer))
                .flat_map(|p| &p.series)
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        let note = note_for(family, bold, italic).or_else(|| {
            names
                .into_iter()
                .filter(|s| !stokesforge_render_egui::formula::local_text_overrides(&s.name).font)
                .flat_map(|s| styles_in(&s.name, 0..s.name.chars().count()))
                .find_map(|(b, i)| note_for(family, b || bold, i || italic))
        });
        let Some(note) = note else {
            return false;
        };
        // Said after the command of the click, like the titles'.
        post_face_warning(ctx, note.message());
        true
    }

    /// Says the orange message a click on B or I left for after its command
    /// (see `warn_if_face_missing`), if there is one.
    pub(super) fn say_pending_face_warning(&mut self, ctx: &egui::Context) {
        if let Some(text) = take_face_warning(ctx) {
            self.state.warn(text);
        }
    }

    /// Formats the targeted text: in the field being edited (the field places
    /// the tags at its next paint, see `apply_pending_format`
    /// (`graph_text_edit.rs`)), or on the whole selected free text — a single
    /// undoable action.
    fn format_text(
        &mut self,
        ctx: &egui::Context,
        format: stokesforge_app_state::text_format::TextFormat,
        active_tab: Option<Tab>,
        actions: &mut Vec<Action>,
    ) {
        use stokesforge_app_state::text_format::{apply, is_applied, TextFormat};
        // The font is an attribute of the zone, never a tag (issue #78); the
        // size too for a title or the legend (issue #77).
        if self.format_zone(ctx, &format, active_tab, actions) {
            return;
        }
        match self.format_target(ctx, active_tab) {
            crate::toolbar::FormatTarget::None | crate::toolbar::FormatTarget::Zone => {}
            crate::toolbar::FormatTarget::Field => {
                if let Some(graph) = active_graph(active_tab_kind(active_tab)) {
                    if let Some((text, field)) = self.editing_field(ctx, graph) {
                        let length = text.chars().count();
                        let selection = field_selection(ctx, field, length);
                        let family = self.text_format_state(ctx, active_tab).family;
                        let family = family.as_deref();
                        self.warn_if_face_missing(ctx, family, &text, selection, &format, false);
                    }
                }
                post_pending_format(ctx, format);
            }
            crate::toolbar::FormatTarget::Block => {
                let Some(graph) = active_graph(active_tab_kind(active_tab)) else {
                    return;
                };
                let targets = self.selected_annotations(graph);
                if targets.is_empty() {
                    return;
                }
                let Some(spec) =
                    stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
                else {
                    return;
                };
                let annotations: Vec<_> = targets
                    .iter()
                    .filter_map(|target| target.get(&spec))
                    .collect();
                let texts: Vec<&str> = annotations.iter().map(|a| a.text.as_str()).collect();
                // Bold and Italic are taken off only when every text has them
                // (#756); the other toggles follow the lead (#705). A text
                // already in the state asked for is left alone.
                let applied = match format {
                    TextFormat::Bold | TextFormat::Italic => {
                        texts.iter().all(|text| is_applied(text, &format))
                    }
                    _ => texts.first().is_some_and(|text| is_applied(text, &format)),
                };
                if !matches!(
                    format,
                    TextFormat::Color(_) | TextFormat::Size(_) | TextFormat::AutoSize
                ) {
                    annotations
                        .iter()
                        .filter(|a| is_applied(&a.text, &format) == applied)
                        .any(|a| {
                            let family = annotation_style(ctx, &spec, a, None).family;
                            let family = family.as_deref();
                            let length = a.text.chars().count();
                            self.warn_if_face_missing(
                                ctx,
                                family,
                                &a.text,
                                0..length,
                                &format,
                                true,
                            )
                        });
                }
                // Color and size of a free text are model fields; the other
                // formats wrap the whole text. Every selected text is edited,
                // in one action (#705).
                self.edit_selected_annotations(graph, &targets, actions, |annotation| {
                    match &format {
                        TextFormat::Color(color) => annotation.color = color.clone(),
                        TextFormat::Size(size) => {
                            annotation.size = *size;
                            // Set by hand: no longer follows the graph (#545).
                            annotation.follows_graph_size = false;
                        }
                        TextFormat::AutoSize => {
                            annotation.size = stokesforge_plot::AnnotationSpec::DEFAULT_SIZE;
                            annotation.follows_graph_size = true;
                        }
                        _ => {
                            let length = annotation.text.chars().count();
                            if is_applied(&annotation.text, &format) == applied {
                                annotation.text = apply(&annotation.text, 0..length, &format).text;
                            }
                        }
                    }
                });
            }
        }
    }

    /// The selected free texts, the lead first (#705).
    fn selected_annotations(&self, graph: NodeId) -> Vec<stokesforge_plot::AnnotationRef> {
        self.read_graph_view(graph, annotation_set)
            .unwrap_or_default()
    }

    /// Edits every free text of `targets` with `edit` in ONE action: a single
    /// `SetAnnotation` for one text, `SetFreeObjects` for several (#705).
    fn edit_selected_annotations(
        &self,
        graph: NodeId,
        targets: &[stokesforge_plot::AnnotationRef],
        actions: &mut Vec<Action>,
        mut edit: impl FnMut(&mut stokesforge_plot::AnnotationSpec),
    ) {
        let Some(spec) = stokesforge_core::compose::current_plot_spec(self.state.tree(), graph)
        else {
            return;
        };
        let mut edited: Vec<_> = targets
            .iter()
            .filter_map(|target| {
                let mut annotation = target.get(&spec).cloned()?;
                edit(&mut annotation);
                Some((*target, Box::new(annotation)))
            })
            .collect();
        match edited.len() {
            0 => {}
            1 => {
                let (target, annotation) = edited.remove(0);
                actions.push(Action::SetAnnotation {
                    graph,
                    target,
                    annotation,
                });
            }
            _ => actions.push(Action::SetFreeObjects {
                graph,
                annotations: edited,
                shapes: Vec::new(),
            }),
        }
    }

    /// Runs what a toolbar button asked for: the same paths as the matching
    /// menu entries, never a second write.
    pub(super) fn run_toolbar_request(
        &mut self,
        ctx: &egui::Context,
        request: ToolbarRequest,
        active_tab: Option<Tab>,
        actions: &mut Vec<Action>,
    ) {
        match request {
            ToolbarRequest::Action(action) => actions.push(*action),
            ToolbarRequest::SetGraphTool(tool) => {
                if let Some(graph) = active_graph(active_tab_kind(active_tab)) {
                    self.with_graph_view(graph, |view| view.set_tool(tool));
                }
            }
            ToolbarRequest::TogglePageLayoutMode => {
                if let Some(graph) = active_graph(active_tab_kind(active_tab)) {
                    self.toggle_layout_mode(graph, None);
                }
            }
            ToolbarRequest::ResetZoom => {
                if let Some(graph) = active_graph(active_tab_kind(active_tab)) {
                    self.with_graph_view(graph, GraphView::reset_view);
                }
            }
            ToolbarRequest::FormatText(format) => {
                self.format_text(ctx, format, active_tab, actions);
            }
            ToolbarRequest::FormatObject(format) => {
                self.format_object(&format, active_tab, actions);
            }
            ToolbarRequest::Import => self.open_import_dialog(),
            ToolbarRequest::Open => self.choose_open_path(actions),
            ToolbarRequest::SaveAs => self.choose_save_path(actions),
            ToolbarRequest::ExportGraph => {
                if let Some(graph) = active_graph(active_tab_kind(active_tab)) {
                    self.request_graph_export(graph, actions);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::graph_text_edit::{
        close_annotation_editor, open_annotation_editor, open_text_editor, set_annotation_editor,
        type_in_text_editor, AnnotationEditor,
    };
    use super::super::graph_window::graph_drop_target;
    use super::super::graph_window::tests::plotted_graph;
    use super::super::object_manager_ui::{selected_manager_target, ObjectManagerRequest};
    use super::super::project_manager::tests::{click_at, find_text_center};
    use super::*;
    use crate::toolbar::{BarEnv, FormatTarget, ToolbarId, ToolsContext};
    use stokesforge_app_state::object_format::ObjectFormat;
    use stokesforge_app_state::state::AppState;
    use stokesforge_app_state::text_format::{apply, TextFormat};
    use stokesforge_core::Project;
    use stokesforge_plot::{
        AnnotationRef, AnnotationSpec, AxisSide, PanelSpec, PlotSpec, SeriesRef, SeriesSpec,
        ShapeKind, ShapeRef, ShapeSpec, TextFont,
    };
    use stokesforge_render_egui::GraphTool;
    use stokesforge_session::Session;
    use stokesforge_widgets::theme;

    /// The free text of the graph from [`setup`].
    const FREE_TEXT: AnnotationRef = AnnotationRef { panel: 0, index: 0 };

    /// The actions of a format request, without sending them.
    fn request_format(
        app: &mut StokesForgeApp,
        ctx: &egui::Context,
        graph: NodeId,
        format: TextFormat,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        app.format_text(ctx, format, Some(Tab::Graph(graph)), &mut actions);
        actions
    }

    fn pending_format(ctx: &egui::Context) -> Option<TextFormat> {
        super::super::graph_text_edit::peek_pending_format(ctx).flatten()
    }

    fn pending_font(ctx: &egui::Context) -> Option<String> {
        super::super::graph_text_edit::peek_pending_zone_font(ctx).flatten()
    }

    /// Opens the title's in-place editor, like a double-click: the graph is
    /// painted first, so the title has a box on screen.
    fn edit_the_title(app: &mut StokesForgeApp, ctx: &egui::Context, graph: NodeId) {
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        graph_drop_target(
                            ui,
                            &app.state,
                            &mut Vec::new(),
                            &mut app.graph_views,
                            graph,
                            true,
                        );
                    });
                },
            );
            output.textures_delta.clear();
        }
        let tree = app.state.tree().clone();
        app.with_graph_view(graph, |view| {
            open_text_editor(ctx, view, &tree, graph, TextTarget::Title)
        });
        assert_eq!(
            app.format_target(ctx, Some(Tab::Graph(graph))),
            FormatTarget::Field,
            "the title editor must be open"
        );
    }

    /// #97: the bar's fields show the format of the targeted zone.
    #[test]
    fn the_bar_shows_the_font_and_size_of_the_selected_title() {
        use eframe::App as _;
        let (session, graph) = plotted_graph();
        let mut state = AppState::new(session.handle(), String::new()).unwrap();
        state.dispatch(Action::SetTextFont {
            graph,
            target: TextTarget::Title,
            font: stokesforge_plot::TextFont {
                family: "Fira Sans".into(),
                size: Some(28.0),
                ..Default::default()
            },
        });
        let mut app = StokesForgeApp::new(state);
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.open_tab(Tab::Graph(graph));
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &spec)
        });
        let ctx = egui::Context::default();
        ctx.set_fonts(stokesforge_render_egui::font_definitions());
        theme::install(&ctx);
        egui_extras::install_image_loaders(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = egui::FullOutput::default();
        for _ in 0..3 {
            output.textures_delta.clear();
            output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, 900.0),
                    )),
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
        }
        output.textures_delta.clear();
        find_text_center(&output.shapes, "Fira Sans");
        find_text_center(&output.shapes, "28");
        session.shutdown().unwrap();
    }

    /// #614: with the colour bar selected, the bar shows what is drawn (its own
    /// size, else the legend's, else the size of the axis titles) and
    /// « Auto » only while its own field is empty. Witness: showing the stored
    /// size alone, or flagging Auto from the shown one, fails.
    #[test]
    fn the_bar_shows_the_shown_font_of_the_selected_color_bar() {
        let (session, graph) = plotted_graph();
        let mut state = AppState::new(session.handle(), String::new()).unwrap();
        let mut spec = stokesforge_core::compose::current_plot_spec(state.tree(), graph).unwrap();
        spec.panels.get_mut(0).unwrap().color_bar = Some(stokesforge_plot::ColorBarSpec {
            segments: vec![stokesforge_plot::ColorBarSegment::new(1)],
            ..Default::default()
        });
        spec.panels.get_mut(0).unwrap().legend.font.size = Some(20.0);
        state.dispatch(Action::SetPlotSpec { graph, spec });
        let mut app = StokesForgeApp::new(state);
        app.open_tab(Tab::Graph(graph));
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        let target = TextTarget::ColorBar { panel: 0 };
        app.with_graph_view(graph, |view| view.select_text(Some(target), &spec));
        let ctx = egui::Context::default();
        let shown = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
        assert_eq!(shown.size, Some(20.0), "follows the legend");
        assert!(shown.auto_size);
        app.state.dispatch(Action::SetTextFont {
            graph,
            target,
            font: stokesforge_plot::TextFont {
                size: Some(30.0),
                ..Default::default()
            },
        });
        let shown = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
        assert_eq!(shown.size, Some(30.0));
        assert!(!shown.auto_size);
        session.shutdown().unwrap();
    }

    /// #99: the same choice in the picker acts on two successive zones.
    #[test]
    fn the_same_color_applies_to_two_successive_zones_through_the_bar() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let ctx = egui::Context::default();
        theme::install(&ctx);
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        egui_extras::install_image_loaders(&ctx);
        let paint = |app: &mut StokesForgeApp, ctx: &egui::Context, events| {
            let env = BarEnv {
                text_format: app.format_target(ctx, Some(Tab::Graph(graph))),
                text_style: app.text_format_state(ctx, Some(Tab::Graph(graph))),
                ..Default::default()
            };
            let mut requests = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        crate::toolbar::bar_contents(ui, ToolbarId::Text, &env, &mut requests)
                    });
                },
            );
            output.textures_delta.clear();
            let mut actions = Vec::new();
            for request in requests {
                app.run_toolbar_request(ctx, request, Some(Tab::Graph(graph)), &mut actions);
            }
            for action in actions {
                app.state.dispatch(action);
            }
            output
        };
        let swatch = |output: &egui::FullOutput, palette: bool| {
            output
                .shapes
                .iter()
                .find_map(|painted| match &painted.shape {
                    egui::Shape::Rect(rect)
                        if if palette {
                            rect.fill == egui::Color32::from_rgb(0x8b, 0x1a, 0x1a)
                                && rect.rect.width() > 12.0
                        } else {
                            (rect.rect.width() - 12.0).abs() < 0.01 && rect.fill.a() > 0
                        } =>
                    {
                        Some(rect.rect.center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("swatch painted (palette={palette})"))
        };
        for target in [
            TextTarget::Title,
            TextTarget::AxisTitle {
                panel: 0,
                side: stokesforge_plot::AxisSide::Bottom,
            },
        ] {
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            app.with_graph_view(graph, |view| view.select_text(Some(target), &spec));
            paint(&mut app, &ctx, Vec::new());
            paint(&mut app, &ctx, Vec::new());
            let output = paint(&mut app, &ctx, Vec::new());
            let button = swatch(&output, false);
            click_at(&ctx, button, egui::Modifiers::NONE, |ctx, events| {
                paint(&mut app, ctx, events)
            });
            paint(&mut app, &ctx, Vec::new());
            let output = paint(&mut app, &ctx, Vec::new());
            let red = swatch(&output, true);
            click_at(&ctx, red, egui::Modifiers::NONE, |ctx, events| {
                paint(&mut app, ctx, events)
            });
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            assert_eq!(
                target.color(&spec).as_deref(),
                Some("#8b1a1a"),
                "the zone {target:?} gets the red"
            );
        }
        session.shutdown().unwrap();
    }

    /// On a set of titles and legends led by the legend (#732), Bold reaches
    /// the titles by markup and the legend by its flag, and Size reaches all
    /// three, each in one action; the Bold button shows pressed. Witnesses: one
    /// action per target; the legend left out (no flag).
    #[test]
    fn a_format_on_a_set_of_titles_is_one_action() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = setup();
        let mut spec =
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        spec.panels.get_mut(0).unwrap().title = "Layer".into();
        app.state.dispatch(Action::SetPlotSpec { graph, spec });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        let legend = TextTarget::Legend { panel: 0 };
        let titles = [TextTarget::Title, TextTarget::PanelTitle { panel: 0 }];
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                ObjectRef::Text(legend),
                &titles.map(ObjectRef::Text),
                None,
                &spec,
            )
        });
        let now = |app: &StokesForgeApp| {
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
        };

        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        assert_eq!(actions.len(), 1, "{actions:?}");
        for action in actions {
            app.state.dispatch(action);
        }
        for title in titles {
            let text = title.text(&now(&app)).unwrap();
            assert!(text.contains("#strong"), "{title:?}: {text}");
        }
        assert!(legend.font(&now(&app)).unwrap().is_bold());
        let tab = Some(Tab::Graph(graph));
        assert!(app.text_format_state(&ctx, tab).bold, "shown pressed");

        let actions = request_format(&mut app, &ctx, graph, TextFormat::Size(31.0));
        assert_eq!(actions.len(), 1, "{actions:?}");
        for action in actions {
            app.state.dispatch(action);
        }
        for target in titles.into_iter().chain([legend]) {
            assert_eq!(
                target.font(&now(&app)).unwrap().size,
                Some(31.0),
                "{target:?}"
            );
        }
        session.shutdown().unwrap();
    }

    /// [`setup`] with a layer title under the graph title `text`, and the set of
    /// both titles and the legend selected, the graph title leading.
    fn set_of_titles(text: &str) -> (Session, StokesForgeApp, NodeId, egui::Context) {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = setup();
        let mut spec =
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        spec.title = text.into();
        spec.panels.get_mut(0).unwrap().title = "Layer".into();
        app.state.dispatch(Action::SetPlotSpec { graph, spec });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                ObjectRef::Text(TextTarget::Title),
                &[
                    ObjectRef::Text(TextTarget::PanelTitle { panel: 0 }),
                    ObjectRef::Text(TextTarget::Legend { panel: 0 }),
                ],
                None,
                &spec,
            )
        });
        (session, app, graph, ctx)
    }

    /// Bold on a set where only the lead title is bold puts the other one in
    /// bold, B unpressed until then; a second click takes it off both (#756).
    /// Witness: the lead's state deciding: the first click un-bolds the lead.
    #[test]
    fn bold_on_a_mixed_set_of_titles_bolds_all_then_removes_all() {
        let (session, mut app, graph, ctx) = set_of_titles("#strong[Title]");
        let layer = TextTarget::PanelTitle { panel: 0 };
        // With an axis title left empty in the set.
        let empty = TextTarget::AxisTitle {
            panel: 0,
            side: AxisSide::Bottom,
        };
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        assert_eq!(empty.text(&spec).as_deref(), Some(""));
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Text(TextTarget::Title),
                &[
                    stokesforge_render_egui::ObjectRef::Text(layer),
                    stokesforge_render_egui::ObjectRef::Text(empty),
                ],
                None,
                &spec,
            )
        });
        for (pressed, edits) in [
            (
                false,
                vec![LinkedTextEdit::Content(layer, "#strong[Layer]".into())],
            ),
            (
                true,
                vec![
                    LinkedTextEdit::Content(TextTarget::Title, "Title".into()),
                    LinkedTextEdit::Content(layer, "Layer".into()),
                ],
            ),
        ] {
            let state = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
            assert_eq!(state.bold, pressed);
            let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
            assert_eq!(actions, vec![Action::SetLinkedTexts { graph, edits }]);
            for action in actions {
                app.state.dispatch(action);
            }
        }
        session.shutdown().unwrap();
    }

    /// Gives the graph of `app` a colour bar.
    fn add_color_bar(app: &mut StokesForgeApp, graph: NodeId) {
        let mut spec =
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        spec.panels.get_mut(0).unwrap().color_bar = Some(stokesforge_plot::ColorBarSpec {
            segments: vec![stokesforge_plot::ColorBarSegment::new(1)],
            ..Default::default()
        });
        app.state.dispatch(Action::SetPlotSpec { graph, spec });
    }

    /// B and I on a selected legend, then on a selected colour bar, set the
    /// flag of the font in one action and show pressed; a bar that follows a
    /// bold legend is pressed and can be switched off alone (#756). Witnesses:
    /// the flag taken for markup (no action); the stored font read for the
    /// pressed state (the following bar stays up).
    #[test]
    fn bold_and_italic_on_a_selected_legend_and_colour_bar() {
        let (session, mut app, graph, ctx) = setup();
        add_color_bar(&mut app, graph);
        let legend = TextTarget::Legend { panel: 0 };
        let bar = TextTarget::ColorBar { panel: 0 };
        let tab = Some(Tab::Graph(graph));
        let now = |app: &StokesForgeApp| {
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
        };
        let click = |app: &mut StokesForgeApp, format: TextFormat| {
            let actions = request_format(app, &ctx, graph, format);
            assert!(
                matches!(actions.as_slice(), [Action::SetTextFont { .. }]),
                "{actions:?}"
            );
            for action in actions {
                app.state.dispatch(action);
            }
        };
        let select = |app: &mut StokesForgeApp, target| {
            let spec = now(app);
            app.with_graph_view(graph, |view| view.select_text(Some(target), &spec));
        };
        let pressed = |app: &StokesForgeApp| {
            let state = app.text_format_state(&ctx, tab);
            (state.bold, state.italic)
        };

        select(&mut app, legend);
        assert_eq!(pressed(&app), (false, false));
        click(&mut app, TextFormat::Bold);
        click(&mut app, TextFormat::Italic);
        assert_eq!(pressed(&app), (true, true));

        select(&mut app, bar);
        assert_eq!(pressed(&app), (true, true), "the bar follows");
        click(&mut app, TextFormat::Bold);
        assert_eq!(pressed(&app), (false, true));
        assert_eq!(bar.font(&now(&app)).unwrap().bold, Some(false));
        assert!(legend.font(&now(&app)).unwrap().is_bold());

        select(&mut app, legend);
        click(&mut app, TextFormat::Italic);
        assert_eq!(pressed(&app), (true, false));
        assert_eq!(legend.font(&now(&app)).unwrap().italic, None);
        session.shutdown().unwrap();
    }

    /// A title, the legend and the colour bar selected, only the legend bold:
    /// one click puts all in bold, the next takes it off all, one action each,
    /// the legend written before the bar so that the bar keeps no flag and
    /// follows again (#756). Witness: the bar first (it keeps `Some(false)`).
    #[test]
    fn bold_on_a_set_with_legend_and_colour_bar() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = setup();
        add_color_bar(&mut app, graph);
        let legend = TextTarget::Legend { panel: 0 };
        let bar = TextTarget::ColorBar { panel: 0 };
        for (target, bold) in [(legend, true), (bar, false)] {
            app.state.dispatch(Action::SetTextFont {
                graph,
                target,
                font: TextFont {
                    bold: Some(bold),
                    ..Default::default()
                },
            });
        }
        let now = |app: &StokesForgeApp| {
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
        };
        let spec = now(&app);
        // The bar leads: it still has to be written last.
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                ObjectRef::Text(bar),
                &[ObjectRef::Text(TextTarget::Title), ObjectRef::Text(legend)],
                None,
                &spec,
            )
        });
        for on in [true, false] {
            let state = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
            assert_eq!(state.bold, !on);
            let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
            assert_eq!(actions.len(), 1, "{actions:?}");
            for action in actions {
                app.state.dispatch(action);
            }
            let spec = now(&app);
            for target in [legend, bar] {
                let shown = target.shown_font(&spec).unwrap();
                assert_eq!(shown.is_bold(), on, "{target:?}");
            }
            assert_eq!(spec.title.contains("#strong"), on);
        }
        assert_eq!(bar.font(&now(&app)).unwrap().bold, None, "follows again");
        session.shutdown().unwrap();
    }

    /// Align reaches the titles of a set, not the legend, which has no text;
    /// Color reaches all three; one action each (#732). Witness: the
    /// `text(&spec).is_some()` filter removed: the legend is aligned too.
    #[test]
    fn align_and_color_on_a_set_of_titles_reach_what_can_take_them() {
        let (session, mut app, graph, ctx) = set_of_titles("Title");
        let titles = [TextTarget::Title, TextTarget::PanelTitle { panel: 0 }];
        let legend = TextTarget::Legend { panel: 0 };
        let targets = |actions: Vec<Action>| match actions.as_slice() {
            [Action::SetLinkedTexts { edits, .. }] => edits
                .iter()
                .map(|edit| match edit {
                    LinkedTextEdit::Font(target, _) | LinkedTextEdit::Color(target, _) => *target,
                    other => panic!("{other:?}"),
                })
                .collect::<Vec<_>>(),
            other => panic!("one action expected: {other:?}"),
        };
        let align = TextFormat::Align(stokesforge_plot::TextAlign::Right);
        assert_eq!(
            targets(request_format(&mut app, &ctx, graph, align)),
            titles.to_vec()
        );
        let color = TextFormat::Color("#FF0000".into());
        assert_eq!(
            targets(request_format(&mut app, &ctx, graph, color)),
            vec![titles[0], titles[1], legend]
        );
        session.shutdown().unwrap();
    }

    /// #756: the title, the legend and the numbers of X and Y take one size and
    /// one bold in one history entry each; the set of different sizes shows an
    /// empty box; a colour set from the bar reaches the numbers, not the line;
    /// Align is ignored for them. Witnesses: the numbers left out of
    /// `has_style_flags` (no bold); `set_color` writing `tick_color`.
    #[test]
    fn a_format_reaches_the_tick_numbers_of_a_set_in_one_entry() {
        use stokesforge_render_egui::ObjectRef;
        let (session, mut app, graph, ctx) = setup();
        let numbers = |side| TextTarget::TickLabels { panel: 0, side };
        let (x, y) = (numbers(AxisSide::Bottom), numbers(AxisSide::Left));
        let legend = TextTarget::Legend { panel: 0 };
        let targets = [TextTarget::Title, legend, x, y];
        let now = |app: &StokesForgeApp| {
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
        };
        // The title differs from the others: an empty size box.
        app.state.dispatch(Action::SetTextFont {
            graph,
            target: x,
            font: TextFont {
                size: Some(9.0),
                ..Default::default()
            },
        });
        let spec = now(&app);
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                ObjectRef::Text(x),
                &[TextTarget::Title, legend, y].map(ObjectRef::Text),
                None,
                &spec,
            )
        });
        let tab = Some(Tab::Graph(graph));
        assert_eq!(app.text_format_state(&ctx, tab).size, None, "mixed");
        let apply = |app: &mut StokesForgeApp, format: TextFormat| {
            let actions = request_format(app, &ctx, graph, format);
            assert_eq!(actions.len(), 1, "{actions:?}");
            for action in actions {
                app.state.dispatch(action);
            }
        };
        let sizes = |app: &StokesForgeApp| targets.map(|t| t.font(&now(app)).unwrap().size);
        apply(&mut app, TextFormat::Size(20.0));
        assert_eq!(sizes(&app), [Some(20.0); 4]);
        assert_eq!(app.text_format_state(&ctx, tab).size, Some(20.0));
        app.state.dispatch(Action::Undo);
        assert_eq!(sizes(&app), [None, None, Some(9.0), None], "one entry");
        let auto_color = |app: &StokesForgeApp| app.text_format_state(&ctx, tab).auto_color_label();
        assert_eq!(
            auto_color(&app),
            tr!("plot-color-auto-graph"),
            "with a title"
        );
        apply(&mut app, TextFormat::Bold);
        assert!(x.font(&now(&app)).unwrap().is_bold() && y.font(&now(&app)).unwrap().is_bold());
        apply(&mut app, TextFormat::Color("#ff0000".into()));
        let left = &now(&app).panels[0].left;
        assert_eq!(left.tick_label_color, "#ff0000");
        assert_eq!(left.tick_color, "", "the line keeps its colour");

        app.with_graph_view(graph, |view| view.select_text(Some(x), &spec));
        assert_eq!(app.text_format_state(&ctx, tab).align, None);
        assert_eq!(auto_color(&app), tr!("plot-color-auto-axis"));
        let align = TextFormat::Align(stokesforge_plot::TextAlign::Right);
        assert!(request_format(&mut app, &ctx, graph, align).is_empty());
        apply(&mut app, TextFormat::Italic);
        assert!(x.font(&now(&app)).unwrap().is_italic());
        assert!(app.text_format_state(&ctx, tab).italic);
        session.shutdown().unwrap();
    }

    fn setup() -> (Session, StokesForgeApp, NodeId, egui::Context) {
        let mut project = Project::new("Formats").unwrap();
        let mut spec = PlotSpec::empty("Title");
        spec.panels
            .get_mut(0)
            .unwrap()
            .annotations
            .push(AnnotationSpec::new("Text", 0.0, 0.0));
        let graph = project.add_graph(project.root(), None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        (
            session,
            StokesForgeApp::new(state),
            graph,
            egui::Context::default(),
        )
    }

    // — The font list of the bar against the editor of the canvas (#554). —

    /// A point just inside the start of the painted `text`, where a shorter
    /// hint of the same field is painted too.
    fn text_start(shapes: &[egui::epaint::ClippedShape], text: &str) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => {
                    let rect = shape.galley.rect.translate(shape.pos.to_vec2());
                    Some(rect.left_center() + egui::vec2(2.0, 0.0))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {text:?} was painted"))
    }

    /// The non-empty texts painted over `pos`.
    fn texts_at(shapes: &[egui::epaint::ClippedShape], pos: egui::Pos2) -> Vec<String> {
        shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Text(text) if !text.galley.job.text.is_empty() => {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    rect.contains(pos).then(|| text.galley.job.text.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// The whole application painted frame by frame, with real events.
    struct Screen {
        ctx: egui::Context,
        frame: eframe::Frame,
        output: egui::FullOutput,
        time: f64,
    }

    impl Screen {
        fn new() -> Self {
            let ctx = egui::Context::default();
            ctx.set_fonts(stokesforge_render_egui::font_definitions());
            theme::install(&ctx);
            egui_extras::install_image_loaders(&ctx);
            Self {
                ctx,
                frame: eframe::Frame::_new_kittest(),
                output: egui::FullOutput::default(),
                time: 0.0,
            }
        }

        fn paint(&mut self, app: &mut StokesForgeApp, events: Vec<egui::Event>) {
            use eframe::App as _;
            self.time += 0.1;
            let time = self.time;
            let frame = &mut self.frame;
            self.output = self.ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, 900.0),
                    )),
                    events,
                    time: Some(time),
                    focused: true,
                    ..Default::default()
                },
                |ui| app.ui(ui, frame),
            );
            self.output.textures_delta.clear();
        }

        fn settle(&mut self, app: &mut StokesForgeApp) {
            for _ in 0..3 {
                self.paint(app, Vec::new());
            }
        }

        fn click(&mut self, app: &mut StokesForgeApp, pos: egui::Pos2) {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.paint(app, vec![egui::Event::PointerMoved(pos)]);
            self.paint(app, vec![button(true)]);
            self.paint(app, vec![button(false)]);
            self.settle(app);
        }

        fn press(&mut self, app: &mut StokesForgeApp, key: egui::Key) {
            self.paint(
                app,
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            self.settle(app);
        }

        fn type_text(&mut self, app: &mut StokesForgeApp, text: &str) {
            self.paint(app, vec![egui::Event::Text(text.to_owned())]);
            self.settle(app);
        }

        /// Clicks the font field of the bar, which shows « Graph font ».
        fn click_font_field(&mut self, app: &mut StokesForgeApp) {
            let pos = find_text_center(&self.output.shapes, &tr!("format-font-default"));
            self.click(app, pos);
        }

        /// Clicks the lowest painted text equal to `name` (the row of the open
        /// font list: the field above shows the typed draft, not the name).
        fn click_row(&mut self, app: &mut StokesForgeApp, name: &str) {
            let pos = self
                .output
                .shapes
                .iter()
                .filter_map(|painted| match &painted.shape {
                    egui::Shape::Text(shape) if shape.galley.job.text == name => {
                        Some(shape.pos + shape.galley.rect.center().to_vec2())
                    }
                    _ => None,
                })
                .max_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap_or_else(|| panic!("no row {name:?}"));
            self.click(app, pos);
        }

        fn has_focus(&self, id: egui::Id) -> bool {
            self.ctx.memory(|memory| memory.has_focus(id))
        }

        fn selection(&self, id: egui::Id) -> Option<(usize, usize)> {
            let state = egui::TextEdit::load_state(&self.ctx, id)?;
            let [low, high] = state.cursor.char_range()?.sorted_cursors();
            Some((low.index.0, high.index.0))
        }
    }

    use stokesforge_app_state::tr;

    fn escape_key() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn first_embedded_font() -> String {
        stokesforge_render_egui::available_families()
            .iter()
            .find(|family| family.embedded)
            .map(|family| family.name.clone())
            .expect("an embedded font")
    }

    /// An application showing the graph of [`setup`], its free text being
    /// edited with its first two characters selected. Returns the field id of
    /// the editor.
    fn editing_the_free_text() -> (Session, StokesForgeApp, NodeId, Screen, egui::Id) {
        let (session, mut app, graph, _) = setup();
        let mut screen = Screen::new();
        app.open_tab(Tab::Graph(graph));
        screen.settle(&mut app);
        let tree = app.state.tree().clone();
        let ctx = screen.ctx.clone();
        let field = app
            .with_graph_view(graph, |view| {
                open_annotation_editor(&ctx, view, &tree, graph, FREE_TEXT);
                annotation_editor_id(view).with("field")
            })
            .expect("the graph view");
        screen.settle(&mut app);
        assert_eq!(
            app.format_target(&ctx, Some(Tab::Graph(graph))),
            FormatTarget::Field,
            "the editor of the free text is open"
        );
        // Select "Te" of "Text".
        let mut state = egui::TextEdit::load_state(&ctx, field).expect("editor field");
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(2),
            )));
        state.store(&ctx, field);
        screen.settle(&mut app);
        assert_eq!(screen.selection(field), Some((0, 2)));
        (session, app, graph, screen, field)
    }

    fn annotation_draft(
        ctx: &egui::Context,
        app: &StokesForgeApp,
        graph: NodeId,
    ) -> Option<String> {
        app.read_graph_view(graph, |view| annotation_editor(ctx, view))
            .flatten()
            .map(|editor| editor.draft.text)
    }

    /// #554: a font typed and picked in the bar leaves the editor of the
    /// canvas open, its text intact and its selection back (a Bold then wraps
    /// the same passage). Witness: without the hand-back the editor loses the
    /// focus and egui shrinks its selection, so Bold wraps nothing.
    #[test]
    fn a_font_picked_in_the_bar_gives_the_editor_its_focus_and_selection_back() {
        let (session, mut app, graph, mut screen, field) = editing_the_free_text();
        let wanted = first_embedded_font();
        screen.click_font_field(&mut app);
        assert!(!screen.has_focus(field), "the bar field took the focus");
        screen.type_text(&mut app, &wanted);
        screen.press(&mut app, egui::Key::Enter);
        let ctx = screen.ctx.clone();
        assert_eq!(
            annotation_draft(&ctx, &app, graph).as_deref(),
            Some("Text"),
            "the editor is still open, its text intact"
        );
        assert!(screen.has_focus(field), "focus is back in the editor");
        assert_eq!(
            screen.selection(field),
            Some((0, 2)),
            "\"Te\" selected again"
        );
        let mut actions = Vec::new();
        app.format_text(
            &ctx,
            TextFormat::Bold,
            Some(Tab::Graph(graph)),
            &mut actions,
        );
        screen.settle(&mut app);
        let expected = apply("Text", 0..2, &TextFormat::Bold).text;
        assert_eq!(annotation_draft(&ctx, &app, graph), Some(expected));
        session.shutdown().unwrap();
    }

    /// #554: the Escape of the font list closes the list and gives the old name
    /// back; it never cancels the text being edited on the canvas. Witness: an
    /// Escape left unconsumed by the bar reaches the editor, which closes.
    #[test]
    fn escape_in_the_font_list_does_not_cancel_the_edited_text() {
        let (session, mut app, graph, mut screen, field) = editing_the_free_text();
        screen.click_font_field(&mut app);
        screen.type_text(&mut app, "zz");
        screen.press(&mut app, egui::Key::Escape);
        let ctx = screen.ctx.clone();
        assert_eq!(
            annotation_draft(&ctx, &app, graph).as_deref(),
            Some("Text"),
            "one Escape: the editor is still open"
        );
        assert!(screen.has_focus(field), "focus and selection are back");
        assert_eq!(screen.selection(field), Some((0, 2)));
        // The old name is back in the bar and no list is open.
        find_text_center(&screen.output.shapes, &tr!("format-font-default"));
        session.shutdown().unwrap();
    }

    /// #554: a font picked by a CLICK on a row (the press takes the focus away
    /// from the editor, and egui lets go of the vanished row) gives the editor
    /// its focus and selection back, so that typing goes on in the text.
    /// Witness: a hand-back read within 0 passes (instead of 3) loses the
    /// focus to nothing, and the typed letter lands in no field.
    #[test]
    fn a_font_picked_by_a_click_on_a_row_gives_the_editor_its_focus_back() {
        let (session, mut app, graph, mut screen, field) = editing_the_free_text();
        let wanted = first_embedded_font();
        screen.click_font_field(&mut app);
        screen.type_text(&mut app, &wanted);
        screen.click_row(&mut app, &wanted);
        assert!(screen.has_focus(field), "focus is back in the editor");
        assert_eq!(screen.selection(field), Some((0, 2)));
        screen.type_text(&mut app, "Z");
        let ctx = screen.ctx.clone();
        assert_eq!(
            annotation_draft(&ctx, &app, graph).as_deref(),
            Some("Zxt"),
            "the letter replaced the selection in the text"
        );
        session.shutdown().unwrap();
    }

    /// #554: the hand-back is asked only by a pick or an Escape, and expires: Tab
    /// or a click elsewhere ask nothing, and an ask nobody took (editor closed
    /// meanwhile) never reaches a field painted later. Witnesses: the request
    /// also posted on a click elsewhere or Tab (the closing `Leave`); an ask that
    /// never expires is still there after many passes.
    #[test]
    fn the_hand_back_is_asked_by_a_pick_or_escape_only_and_expires() {
        for route in ["Tab", "click elsewhere", "Escape"] {
            let (session, mut app, _graph, mut screen, field) = editing_the_free_text();
            let ctx = screen.ctx.clone();
            screen.click_font_field(&mut app);
            screen.type_text(&mut app, "zz");
            match route {
                "Tab" => screen.paint(
                    &mut app,
                    vec![egui::Event::Key {
                        key: egui::Key::Tab,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                ),
                "Escape" => screen.paint(&mut app, vec![escape_key()]),
                _ => {
                    let pos = egui::pos2(700.0, 300.0);
                    let button = |pressed| egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    };
                    screen.paint(&mut app, vec![egui::Event::PointerMoved(pos)]);
                    screen.paint(&mut app, vec![button(true)]);
                }
            }
            let asked = crate::toolbar::return_focus_asked(&ctx, field);
            assert_eq!(asked, route == "Escape", "{route}");
            for _ in 0..8 {
                screen.paint(&mut app, Vec::new());
            }
            assert!(
                !crate::toolbar::return_focus_asked(&ctx, field),
                "{route}: nothing asked, or the ask expired"
            );
            session.shutdown().unwrap();
        }
    }

    /// #707: the request of the font field is kept in the very pass of the pick,
    /// so the editor painted after the bar in that same pass reads it without
    /// waiting. Witness: the request posted when the `ToolbarRequest` is handled
    /// (after the pass) is not stamped with the pass of the pick.
    #[test]
    fn the_request_of_a_pick_is_readable_in_the_pass_of_the_pick() {
        let (session, mut app, _graph, mut screen, field) = editing_the_free_text();
        let wanted = first_embedded_font();
        screen.click_font_field(&mut app);
        screen.type_text(&mut app, &wanted);
        assert!(!crate::toolbar::return_focus_asked(&screen.ctx, field));
        screen.paint(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        // No settling pass: the editor, painted after the bar in the very pass
        // of the pick, already took the request and asked for the focus.
        assert!(
            screen.has_focus(field),
            "the editor read the request in the pass of the pick"
        );
        assert!(crate::toolbar::return_focus_asked(&screen.ctx, field));
        session.shutdown().unwrap();
    }

    /// #554: the tooltip of the Font field shows while the list is closed and is
    /// absent while it is open (it would hide the first rows). Witness: a tooltip
    /// kept over the open list is painted there.
    #[test]
    fn the_font_tooltip_is_hidden_while_the_list_is_open() {
        let (session, mut app, _graph, mut screen, _field) = editing_the_free_text();
        let hint = tr!("format-font", "hint");
        let field = find_text_center(&screen.output.shapes, &tr!("format-font-default"));
        // Closed: hovering long enough shows it.
        screen.paint(&mut app, vec![egui::Event::PointerMoved(field)]);
        for _ in 0..20 {
            screen.paint(&mut app, Vec::new());
        }
        find_text_center(&screen.output.shapes, &hint);
        // Open (typed): the pointer rests on the field, no tooltip.
        screen.click_font_field(&mut app);
        screen.type_text(&mut app, "zz");
        screen.paint(
            &mut app,
            vec![egui::Event::PointerMoved(field + egui::vec2(2.0, 0.0))],
        );
        for _ in 0..20 {
            screen.paint(&mut app, Vec::new());
        }
        let painted = screen.output.shapes.iter().any(|painted| {
            matches!(&painted.shape,
                egui::Shape::Text(shape) if shape.galley.job.text.contains(&hint))
        });
        assert!(!painted, "no tooltip over the open list");
        session.shutdown().unwrap();
    }

    /// #554: the title being edited keeps its editor and its selection after a
    /// pick in the bar, like the free text.
    #[test]
    fn a_font_picked_in_the_bar_gives_the_title_editor_its_selection_back() {
        let (session, mut app, graph, _) = setup();
        let mut screen = Screen::new();
        app.open_tab(Tab::Graph(graph));
        screen.settle(&mut app);
        let tree = app.state.tree().clone();
        let ctx = screen.ctx.clone();
        let field = app
            .with_graph_view(graph, |view| {
                open_text_editor(&ctx, view, &tree, graph, TextTarget::Title);
                text_editor_id(view).with("field")
            })
            .expect("the graph view");
        screen.settle(&mut app);
        assert_eq!(
            app.format_target(&ctx, Some(Tab::Graph(graph))),
            FormatTarget::Field
        );
        let mut state = egui::TextEdit::load_state(&ctx, field).expect("editor field");
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(1),
                egui::text::CCursor::new(3),
            )));
        state.store(&ctx, field);
        screen.settle(&mut app);
        screen.click_font_field(&mut app);
        screen.type_text(&mut app, &first_embedded_font());
        screen.press(&mut app, egui::Key::Enter);
        assert_eq!(
            app.format_target(&ctx, Some(Tab::Graph(graph))),
            FormatTarget::Field,
            "the title editor is still open"
        );
        assert!(screen.has_focus(field));
        assert_eq!(screen.selection(field), Some((1, 3)));
        session.shutdown().unwrap();
    }

    /// #554: with a free text selected on the graph, a Delete typed in the font
    /// field edits the field, never the text of the graph, even right after a
    /// pick by a click on a row. Witness: a field that loses the focus after
    /// the pick lets the Delete reach the graph, which deletes the text.
    #[test]
    fn delete_typed_in_the_font_field_never_reaches_the_selected_text() {
        let (session, mut app, graph, _) = setup();
        let mut screen = Screen::new();
        app.open_tab(Tab::Graph(graph));
        screen.settle(&mut app);
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| view.select_annotation(Some(FREE_TEXT), &spec));
        screen.settle(&mut app);
        screen.click_font_field(&mut app);
        let wanted = first_embedded_font();
        screen.type_text(&mut app, &wanted);
        // Pick by clicking the row.
        let row = find_text_center(&screen.output.shapes, &wanted);
        let row = screen
            .output
            .shapes
            .iter()
            .filter_map(|painted| match &painted.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == wanted => {
                    Some(shape.pos + shape.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or(row);
        screen.click(&mut app, row);
        screen.press(&mut app, egui::Key::Delete);
        screen.press(&mut app, egui::Key::Delete);
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        assert_eq!(
            spec.panels[0].annotations.len(),
            1,
            "the free text of the graph is kept"
        );
        session.shutdown().unwrap();
    }

    #[test]
    fn inherited_and_auto_sizes_follow_the_floating_and_detached_selection() {
        for detached in [false, true] {
            let (session, mut app, graph, ctx) = setup();
            if detached {
                app.detach_tab(Tab::Graph(graph));
            }
            for (target, size) in [
                (TextTarget::Title, stokesforge_render_egui::TITLE_SIZE),
                (
                    TextTarget::PanelTitle { panel: 0 },
                    stokesforge_render_egui::PANEL_TITLE_SIZE,
                ),
                (
                    TextTarget::AxisTitle {
                        panel: 0,
                        side: AxisSide::Bottom,
                    },
                    stokesforge_render_egui::AXIS_DESC_SIZE,
                ),
                (
                    TextTarget::Legend { panel: 0 },
                    stokesforge_render_egui::LABEL_SIZE,
                ),
            ] {
                let spec =
                    stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
                app.with_graph_view(graph, |view| view.select_text(Some(target), &spec));
                let inherited = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
                assert_eq!(inherited.size, Some(size));
                assert_eq!(
                    inherited.family.as_deref(),
                    Some(stokesforge_render_egui::FontSet::default().sans_family_name())
                );
                assert!(inherited.auto_size && inherited.auto_family);
                // #545: « Auto (N) » shows the size drawn, the graph text scale
                // included, and the graph font. Witness: the role constant.
                let mut scaled = spec.clone();
                scaled.text_scale = Some(1.5);
                scaled.text_font = "Libertinus Sans".into();
                app.state.dispatch(Action::SetPlotSpec {
                    graph,
                    spec: scaled,
                });
                let spec =
                    stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
                app.with_graph_view(graph, |view| view.select_text(Some(target), &spec));
                let follows = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
                assert_eq!(follows.size, Some(size * 1.5));
                assert_eq!(follows.family.as_deref(), Some("Libertinus Sans"));
                assert!(follows.auto_size && follows.auto_family);
                app.state.dispatch(Action::Undo);
                app.state.dispatch(Action::SetTextFont {
                    graph,
                    target,
                    font: TextFont {
                        family: "Fira Sans".into(),
                        size: Some(28.0),
                        ..Default::default()
                    },
                });
                let explicit = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
                assert_eq!(explicit.size, Some(28.0));
                assert_eq!(explicit.family.as_deref(), Some("Fira Sans"));
                assert!(!explicit.auto_size && !explicit.auto_family);
                let mut actions = Vec::new();
                app.format_text(
                    &ctx,
                    TextFormat::AutoSize,
                    Some(Tab::Graph(graph)),
                    &mut actions,
                );
                assert_eq!(actions.len(), 1);
                app.state.dispatch(actions.pop().unwrap());
                let reset = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
                assert_eq!(reset.size, Some(size));
                assert!(reset.auto_size);
                assert_eq!(
                    reset.family, explicit.family,
                    "Auto does not change the font"
                );
                app.state.dispatch(Action::Undo);
                assert_eq!(
                    app.text_format_state(&ctx, Some(Tab::Graph(graph))),
                    explicit
                );
                app.state.dispatch(Action::Undo);
            }
            session.shutdown().unwrap();
        }
    }

    #[test]
    fn the_bar_reads_the_draft_and_auto_restores_the_size_of_the_free_text() {
        let (session, mut app, graph, ctx) = setup();
        let target = AnnotationRef { panel: 0, index: 0 };
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        let mut draft = target.get(&spec).unwrap().clone();
        draft.font = "Libertinus Sans".into();
        draft.size = 36.0;
        draft.follows_graph_size = false;
        app.with_graph_view(graph, |view| {
            view.select_annotation(Some(target), &spec);
            set_annotation_editor(
                &ctx,
                view,
                AnnotationEditor {
                    target,
                    draft,
                    original: target.get(&spec).cloned(),
                    focus: false,
                    anchor: None,
                },
            );
        })
        .unwrap();
        let style = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
        assert_eq!(style.family.as_deref(), Some("Libertinus Sans"));
        assert_eq!(style.size, Some(36.0));
        assert_eq!(style.color.as_deref(), Some(""));
        let mut actions = Vec::new();
        app.format_text(
            &ctx,
            TextFormat::AutoSize,
            Some(Tab::Graph(graph)),
            &mut actions,
        );
        assert!(
            actions.is_empty(),
            "only the draft changes before validation"
        );
        assert_eq!(
            app.text_format_state(&ctx, Some(Tab::Graph(graph))).size,
            Some(AnnotationSpec::DEFAULT_SIZE)
        );
        app.read_graph_view(graph, |view| close_annotation_editor(&ctx, view))
            .unwrap();
        assert!(
            app.text_format_state(&ctx, Some(Tab::Graph(graph)))
                .auto_family
        );
        session.shutdown().unwrap();
    }

    /// The bar's alignment buttons (#244) set `align`: on the selected free
    /// text (box field), on a selected title (field of its zone), each in a
    /// single action.
    #[test]
    fn alignment_is_set_on_the_box_or_the_zone() {
        use stokesforge_plot::TextAlign;
        let (session, mut app, graph, ctx) = setup();
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| view.select_annotation(Some(FREE_TEXT), &spec));
        match request_format(&mut app, &ctx, graph, TextFormat::Align(TextAlign::Right)).as_slice()
        {
            [Action::SetAnnotation { annotation, .. }] => {
                assert_eq!(annotation.align, TextAlign::Right);
                assert_eq!(annotation.text, "Text", "no tag");
            }
            other => panic!("one SetAnnotation expected, not {other:?}"),
        }
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &spec)
        });
        match request_format(&mut app, &ctx, graph, TextFormat::Align(TextAlign::Left)).as_slice() {
            [Action::SetTextFont { font, .. }] => assert_eq!(font.align, TextAlign::Left),
            other => panic!("one SetTextFont expected, not {other:?}"),
        }
        // The button of the current alignment stays pressed: the state reads it.
        assert_eq!(
            app.text_format_state(&ctx, Some(Tab::Graph(graph))).align,
            Some(TextAlign::Center)
        );
        app.with_graph_view(graph, |view| view.select_annotation(Some(FREE_TEXT), &spec));
        assert_eq!(
            app.text_format_state(&ctx, Some(Tab::Graph(graph))).align,
            Some(TextAlign::Center)
        );
        session.shutdown().unwrap();
    }

    /// The font of the title zone, set through the model like the bar's font
    /// list does.
    fn set_title_family(app: &mut StokesForgeApp, graph: NodeId, family: &str) {
        app.state.dispatch(Action::SetTextFont {
            graph,
            target: TextTarget::Title,
            font: TextFont {
                family: family.into(),
                ..Default::default()
            },
        });
    }

    /// Dispatches what a format click asked for, then says the orange message
    /// it left, as the application does.
    fn dispatch_then_say(app: &mut StokesForgeApp, ctx: &egui::Context, actions: Vec<Action>) {
        for action in actions {
            app.state.dispatch(action);
        }
        app.say_pending_face_warning(ctx);
    }

    /// The orange message about a missing face, if the status line says it.
    fn face_warning(app: &StokesForgeApp) -> Option<String> {
        app.state
            .status()
            .filter(|message| message.level == stokesforge_app_state::state::StatusLevel::Warning)
            .map(|message| message.text.clone())
    }

    /// #584: a click on B that leaves a selected title asking for a face its
    /// family lacks (Libertinus Sans has no Bold Italic) is said in orange;
    /// the same click in Fira Sans, which has it, is not; a click that removes
    /// the style says nothing.
    #[test]
    fn a_missing_face_is_said_in_orange_on_a_selected_title() {
        for (family, warned) in [("Libertinus Sans", true), ("Fira Sans", false)] {
            let (session, mut app, graph, ctx) = setup();
            set_title_family(&mut app, graph, family);
            app.state.dispatch(Action::SetTextContent {
                graph,
                target: TextTarget::Title,
                text: "#emph[x]".into(),
            });
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            app.with_graph_view(graph, |view| {
                view.select_text(Some(TextTarget::Title), &spec)
            });
            let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
            dispatch_then_say(&mut app, &ctx, actions);
            match (warned, face_warning(&app)) {
                (true, Some(text)) => assert!(text.contains(family), "{text}"),
                (false, None) => {}
                (warned, other) => panic!("{family}: warned {warned}, status {other:?}"),
            }
            session.shutdown().unwrap();
        }
        // Removing the style never warns, even in a family that lacks a face.
        let (session, mut app, graph, ctx) = setup();
        set_title_family(&mut app, graph, "Libertinus Sans");
        app.state.dispatch(Action::SetTextContent {
            graph,
            target: TextTarget::Title,
            text: "#emph[#strong[Title]]".into(),
        });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &spec)
        });
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Italic);
        dispatch_then_say(&mut app, &ctx, actions);
        assert_eq!(face_warning(&app), None);
        session.shutdown().unwrap();
    }

    /// #584 S2: a pick in the Font list of the bar for a selected title that
    /// has bold italic runs says the missing face of the new family, and a
    /// family that has it says nothing. Witness: no check after the dispatch
    /// loses the Libertinus Sans warning.
    #[test]
    fn a_font_pick_under_bold_italic_text_is_said_in_orange() {
        for (family, warned) in [("Libertinus Sans", true), ("Fira Sans", false)] {
            let (session, mut app, graph, ctx) = setup();
            // The other family first, so the gap (or its absence) is the pick's.
            set_title_family(
                &mut app,
                graph,
                if warned {
                    "Fira Sans"
                } else {
                    "Libertinus Sans"
                },
            );
            app.state.dispatch(Action::SetTextContent {
                graph,
                target: TextTarget::Title,
                text: "#strong[#emph[x]]".into(),
            });
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            app.with_graph_view(graph, |view| {
                view.select_text(Some(TextTarget::Title), &spec)
            });
            let actions = request_format(&mut app, &ctx, graph, TextFormat::Font(family.into()));
            dispatch_then_say(&mut app, &ctx, actions);
            match (warned, face_warning(&app)) {
                (true, Some(text)) => assert!(text.contains(family), "{text}"),
                (false, None) => {}
                (warned, other) => panic!("{family}: warned {warned}, status {other:?}"),
            }
            session.shutdown().unwrap();
        }
    }

    /// #584: in a title being edited, the check reads the selection the field
    /// kept, before the field applies the tags.
    #[test]
    fn a_missing_face_is_said_in_orange_in_a_field_being_edited() {
        // (selection, warned): the letters inside the italic, or outside it.
        for (selection, warned) in [((6, 9), true), ((11, 14), false)] {
            let (session, mut app, graph, ctx) = setup();
            set_title_family(&mut app, graph, "Libertinus Sans");
            edit_the_title(&mut app, &ctx, graph);
            let editor_id = app.read_graph_view(graph, text_editor_id).unwrap();
            app.read_graph_view(graph, |view| {
                type_in_text_editor(&ctx, view, "#emph[abc] def")
            })
            .unwrap();
            let field = editor_id.with("field");
            let mut state = egui::TextEdit::load_state(&ctx, field).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(selection.0),
                    egui::text::CCursor::new(selection.1),
                )));
            state.store(&ctx, field);
            request_format(&mut app, &ctx, graph, TextFormat::Bold);
            match (warned, face_warning(&app)) {
                (true, Some(text)) => assert!(text.contains("Libertinus Sans"), "{text}"),
                (false, None) => {}
                (warned, other) => panic!("{selection:?}: warned {warned}, status {other:?}"),
            }
            session.shutdown().unwrap();
        }
    }

    /// A selected title outside editing (#243): B / I wrap all its text in a
    /// single action; a half-wrapped box is wrapped entirely, a fully wrapped
    /// box is unwrapped.
    #[test]
    fn bold_and_italic_wrap_a_whole_selected_title() {
        let (session, mut app, graph, ctx) = setup();
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &spec)
        });
        let text_of = |actions: Vec<Action>| match actions.as_slice() {
            [Action::SetTextContent { text, .. }] => text.clone(),
            other => panic!("a single SetTextContent expected, not {other:?}"),
        };
        assert_eq!(
            text_of(request_format(&mut app, &ctx, graph, TextFormat::Bold)),
            "#strong[Title]"
        );
        assert_eq!(
            text_of(request_format(&mut app, &ctx, graph, TextFormat::Italic)),
            "#emph[Title]"
        );
        let mut set_title_text = |text: &str| {
            app.state.dispatch(Action::SetTextContent {
                graph,
                target: TextTarget::Title,
                text: text.into(),
            });
            text_of(request_format(&mut app, &ctx, graph, TextFormat::Bold))
        };
        // Two bold passages and a plain one in between: all bold, once (#587).
        assert_eq!(set_title_text("#strong[a] b"), "#strong[a b]");
        assert_eq!(set_title_text("#strong[Title]"), "Title");
        session.shutdown().unwrap();
    }

    /// The bold and italic of a selected title, as the bar reads them (#587).
    fn title_style(app: &StokesForgeApp, ctx: &egui::Context, graph: NodeId) -> (bool, bool) {
        let state = app.text_format_state(ctx, Some(Tab::Graph(graph)));
        (state.bold, state.italic)
    }

    fn select_title_with(app: &mut StokesForgeApp, graph: NodeId, text: &str) {
        app.state.dispatch(Action::SetTextContent {
            graph,
            target: TextTarget::Title,
            text: text.into(),
        });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &spec)
        });
    }

    /// #587: a selected title that is entirely bold shows B pressed; one click
    /// takes the bold off in a single command, and a second click on the
    /// result puts it back. Witness: `text_format_state` without the styles
    /// leaves `bold` false.
    #[test]
    fn a_selected_title_shows_bold_and_one_click_toggles_it() {
        let (session, mut app, graph, ctx) = setup();
        select_title_with(&mut app, graph, "#strong[Title]");
        assert_eq!(title_style(&app, &ctx, graph), (true, false));
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        assert_eq!(actions.len(), 1, "one click, one command: {actions:?}");
        for action in actions {
            app.state.dispatch(action);
        }
        assert_eq!(title_style(&app, &ctx, graph), (false, false));
        app.state.dispatch(Action::Undo);
        assert_eq!(title_style(&app, &ctx, graph), (true, false));
        // Partly bold: not pressed; bold + italic are independent.
        select_title_with(&mut app, graph, "#strong[A] B");
        assert_eq!(title_style(&app, &ctx, graph), (false, false));
        select_title_with(&mut app, graph, "#strong[#emph[Title]]");
        assert_eq!(title_style(&app, &ctx, graph), (true, true));
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        assert!(matches!(
            actions.as_slice(),
            [Action::SetTextContent { text, .. }] if text == "#emph[Title]"
        ));
        session.shutdown().unwrap();
    }

    /// #587: a hand-typed `*x*` shows B pressed and a click removes it.
    #[test]
    fn hand_typed_markup_shows_pressed_and_is_removed() {
        let (session, mut app, graph, ctx) = setup();
        select_title_with(&mut app, graph, "*Title*");
        assert_eq!(title_style(&app, &ctx, graph), (true, false));
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        assert!(matches!(
            actions.as_slice(),
            [Action::SetTextContent { text, .. }] if text == "Title"
        ));
        session.shutdown().unwrap();
    }

    /// #587: a selected free text reads and toggles like a title.
    #[test]
    fn a_selected_free_text_shows_bold_too() {
        let (session, mut app, graph, ctx) = setup();
        let mut annotation = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph)
            .unwrap()
            .panels[0]
            .annotations[0]
            .clone();
        annotation.text = "#strong[Text]".into();
        app.state.dispatch(Action::SetAnnotation {
            graph,
            target: FREE_TEXT,
            annotation: Box::new(annotation),
        });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| view.select_annotation(Some(FREE_TEXT), &spec));
        assert!(app.text_format_state(&ctx, Some(Tab::Graph(graph))).bold);
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        assert!(matches!(
            actions.as_slice(),
            [Action::SetAnnotation { annotation, .. }] if annotation.text == "Text"
        ));
        session.shutdown().unwrap();
    }

    /// Several free texts selected: Bold, a colour or an alignment applies to all
    /// of them in ONE action, the bar showing the state of the lead (#705).
    /// Witness: the format applied to the lead alone (the `targets` of
    /// `edit_selected_annotations` cut to one): a single `SetAnnotation`.
    #[test]
    fn a_format_click_applies_to_every_selected_free_text_in_one_entry() {
        let (session, mut app, graph, ctx) = setup();
        let mut second = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph)
            .unwrap()
            .panels[0]
            .annotations[0]
            .clone();
        second.text = "Other".into();
        let other = AnnotationRef { panel: 0, index: 1 };
        app.state.dispatch(Action::SetAnnotation {
            graph,
            target: other,
            annotation: Box::new(second),
        });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Annotation(other),
                &[stokesforge_render_egui::ObjectRef::Annotation(FREE_TEXT)],
                None,
                &spec,
            )
        });
        for (format, check) in [
            (
                TextFormat::Bold,
                (|a: &AnnotationSpec| a.text.contains("#strong")) as fn(&AnnotationSpec) -> bool,
            ),
            (TextFormat::Color("#ff0000".into()), |a| {
                a.color == "#ff0000"
            }),
            (TextFormat::Align(stokesforge_plot::TextAlign::Right), |a| {
                a.align == stokesforge_plot::TextAlign::Right
            }),
        ] {
            let actions = request_format(&mut app, &ctx, graph, format);
            let [Action::SetFreeObjects {
                annotations,
                shapes,
                ..
            }] = actions.as_slice()
            else {
                panic!("one SetFreeObjects expected, not {actions:?}");
            };
            assert!(shapes.is_empty());
            assert_eq!(annotations.len(), 2);
            assert!(annotations.iter().all(|(_, a)| check(a)));
            app.state.dispatch(actions.into_iter().next().unwrap());
            let now =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            assert!(now.panels[0].annotations.iter().all(check));
            app.state.dispatch(Action::Undo);
            let back =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            assert!(!back.panels[0].annotations.iter().any(check), "one Undo");
        }
        session.shutdown().unwrap();
    }

    /// Several free texts in mixed states, the lead bold or not: one click on
    /// Bold bolds both, a second one takes it off both (#756). Witnesses: the
    /// lead's state deciding (lead bold: the click un-bolds it); `apply`
    /// toggled text by text.
    #[test]
    fn bold_on_mixed_free_texts_bolds_all_then_removes_all() {
        for (lead_text, other_text) in [("#strong[Lead]", "Other"), ("Lead", "#strong[Other]")] {
            let (session, mut app, graph, ctx) = setup();
            let mut second = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph)
                .unwrap()
                .panels[0]
                .annotations[0]
                .clone();
            second.text = lead_text.into();
            let lead = AnnotationRef { panel: 0, index: 1 };
            app.state.dispatch(Action::SetAnnotation {
                graph,
                target: lead,
                annotation: Box::new(second),
            });
            let mut first = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph)
                .unwrap()
                .panels[0]
                .annotations[0]
                .clone();
            first.text = other_text.into();
            app.state.dispatch(Action::SetAnnotation {
                graph,
                target: FREE_TEXT,
                annotation: Box::new(first),
            });
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            app.with_graph_view(graph, |view| {
                view.select_object_set(
                    stokesforge_render_egui::ObjectRef::Annotation(lead),
                    &[stokesforge_render_egui::ObjectRef::Annotation(FREE_TEXT)],
                    None,
                    &spec,
                )
            });
            for bold_after in [true, false] {
                let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
                for action in actions {
                    app.state.dispatch(action);
                }
                let now =
                    stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
                for annotation in &now.panels[0].annotations[..2] {
                    assert_eq!(
                        annotation.text.contains("#strong"),
                        bold_after,
                        "{:?}",
                        annotation.text
                    );
                }
            }
            session.shutdown().unwrap();
        }
    }

    /// #587: in a field being edited the state follows the field's selection:
    /// the letters inside the italic show I pressed, those outside do not.
    #[test]
    fn the_state_of_an_edited_field_follows_its_selection() {
        for (selection, italic) in [((6, 9), true), ((11, 14), false), ((0, 14), false)] {
            let (session, mut app, graph, ctx) = setup();
            edit_the_title(&mut app, &ctx, graph);
            let editor_id = app.read_graph_view(graph, text_editor_id).unwrap();
            app.read_graph_view(graph, |view| {
                type_in_text_editor(&ctx, view, "#emph[abc] def")
            })
            .unwrap();
            let field = editor_id.with("field");
            let mut state = egui::TextEdit::load_state(&ctx, field).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(selection.0),
                    egui::text::CCursor::new(selection.1),
                )));
            state.store(&ctx, field);
            assert_eq!(
                title_style(&app, &ctx, graph),
                (false, italic),
                "{selection:?}"
            );
            session.shutdown().unwrap();
        }
    }

    /// #587: the bar of a detached window is painted by the root; the state it
    /// reads for a selected title is the same.
    #[test]
    fn a_detached_graph_shows_the_same_state() {
        let (session, mut app, graph, ctx) = setup();
        select_title_with(&mut app, graph, "#strong[Title]");
        app.detach_tab(Tab::Graph(graph));
        assert!(!app.graph_views.contains_key(&graph));
        assert_eq!(title_style(&app, &ctx, graph), (true, false));
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        assert!(matches!(
            actions.as_slice(),
            [Action::SetTextContent { text, .. }] if text == "Title"
        ));
        session.shutdown().unwrap();
    }

    /// #587: taking a style off, even by a split that lengthens the text,
    /// never says the missing-face message (the old test compared lengths).
    #[test]
    fn a_split_that_removes_bold_says_nothing_about_faces() {
        let (session, mut app, graph, ctx) = setup();
        set_title_family(&mut app, graph, "Libertinus Sans");
        select_title_with(&mut app, graph, "#strong[#emph[Title]]");
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &spec)
        });
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        dispatch_then_say(&mut app, &ctx, actions);
        assert_eq!(face_warning(&app), None);
        // Editing: a word out of a bold-italic passage, a split.
        edit_the_title(&mut app, &ctx, graph);
        let editor_id = app.read_graph_view(graph, text_editor_id).unwrap();
        app.read_graph_view(graph, |view| {
            type_in_text_editor(&ctx, view, "#strong[#emph[abc def]]")
        })
        .unwrap();
        let field = editor_id.with("field");
        let mut state = egui::TextEdit::load_state(&ctx, field).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(14),
                egui::text::CCursor::new(17),
            )));
        state.store(&ctx, field);
        request_format(&mut app, &ctx, graph, TextFormat::Bold);
        assert_eq!(face_warning(&app), None);
        session.shutdown().unwrap();
    }

    #[test]
    fn local_formats_show_a_neutral_state() {
        let (session, mut app, graph, ctx) = setup();
        app.state.dispatch(Action::SetTextContent {
            graph,
            target: TextTarget::Title,
            text: "Title #text(size: 28pt, font: \"Fira Sans\", fill: red)[local]".into(),
        });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &spec)
        });
        let style = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
        assert!(style.family.is_none() && style.size.is_none());
        assert!(style.color.is_none());
        assert!(!style.auto_family && !style.auto_size);
        session.shutdown().unwrap();
    }

    #[test]
    fn the_selection_and_the_format_reach_the_same_detached_view() {
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut panel = PanelSpec::default();
        panel.series.push(SeriesSpec::new(NodeId::from_raw(100)));
        let spec = PlotSpec::empty("Objects").with_panels(panel);
        let graph = project.add_graph(root, None, spec.clone()).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let target = SeriesRef::new(0, 0);
        app.with_graph_view(graph, |view| view.select_series(Some(target), &spec));
        app.detach_tab(Tab::Graph(graph));
        assert!(!app.graph_views.contains_key(&graph));
        assert_eq!(app.selected_series(graph), Some(target));
        let ctx = egui::Context::default();
        app.detached_graphs.get_mut(&graph).unwrap().focused = true;
        let mut output = ctx.run_ui(
            egui::RawInput {
                focused: false,
                ..Default::default()
            },
            |_| {
                assert_eq!(app.active_content_tab(&ctx), Some(Tab::Graph(graph)));
            },
        );
        output.textures_delta.clear();
        // Going back into the panel keeps the graph's native target.
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {
            assert_eq!(app.active_content_tab(&ctx), Some(Tab::Graph(graph)));
        });
        output.textures_delta.clear();
        let mut actions = Vec::new();
        app.format_object(
            &stokesforge_app_state::object_format::ObjectFormat::LineWidth(4.0),
            Some(Tab::Graph(graph)),
            &mut actions,
        );
        assert_eq!(actions.len(), 1);
        app.state.dispatch(actions.pop().unwrap());
        assert_eq!(
            app.object_format_state(Some(Tab::Graph(graph)))
                .unwrap()
                .line_width,
            Some(4.0)
        );
        app.state.dispatch(Action::Undo);
        assert_eq!(
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap(),
            spec
        );
        app.reattach_tab(Tab::Graph(graph));
        assert_eq!(app.selected_series(graph), Some(target));
        assert_eq!(app.graph_views[&graph].selected_series(), Some(target));
    }

    #[test]
    fn hidden_objects_and_the_format_follow_the_detached_view() {
        use stokesforge_app_state::object_manager::VisibilityTarget as T;
        use stokesforge_plot::{
            AnnotationRef, AnnotationSpec, ShapeKind, ShapeRef, ShapeSpec, TextTarget,
        };
        let mut project = Project::new("Objects").unwrap();
        let root = project.root();
        let mut spec = PlotSpec::empty("Title");
        spec.title_visible = false;
        let panel = spec.panels.get_mut(0).unwrap();
        panel
            .annotations
            .push(AnnotationSpec::new("Text", 0.0, 0.0));
        panel.annotations[0].visible = false;
        panel
            .shapes
            .push(ShapeSpec::new(ShapeKind::Rectangle, 0.0, 0.0, 1.0, 1.0));
        panel.shapes[0].visible = false;
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        app.detach_tab(Tab::Graph(graph));
        let ctx = egui::Context::default();
        let text = AnnotationRef { panel: 0, index: 0 };
        let shape = ShapeRef { panel: 0, index: 0 };
        let mut actions = Vec::new();
        for target in [
            T::Annotation(text),
            T::Shape(shape),
            T::Text(TextTarget::Title),
        ] {
            app.run_object_manager_request(
                &ctx,
                graph,
                ObjectManagerRequest::Select(target),
                &mut actions,
            );
            assert_eq!(
                app.read_graph_view(graph, selected_manager_target)
                    .flatten(),
                Some(target)
            );
            assert!(
                !app.graph_views.contains_key(&graph),
                "no second view created"
            );
        }
        assert_eq!(
            app.format_target(&ctx, Some(Tab::Graph(graph))),
            crate::toolbar::FormatTarget::Zone
        );
        app.format_text(
            &ctx,
            stokesforge_app_state::text_format::TextFormat::Size(28.0),
            Some(Tab::Graph(graph)),
            &mut actions,
        );
        assert!(matches!(
            actions.pop(),
            Some(Action::SetTextFont {
                target: TextTarget::Title,
                ..
            })
        ));
        app.run_object_manager_request(
            &ctx,
            graph,
            ObjectManagerRequest::Select(T::Shape(shape)),
            &mut actions,
        );
        assert!(app.object_format_state(Some(Tab::Graph(graph))).is_some());
        app.run_object_manager_request(
            &ctx,
            graph,
            ObjectManagerRequest::Select(T::Annotation(text)),
            &mut actions,
        );
        assert_eq!(
            app.format_target(&ctx, Some(Tab::Graph(graph))),
            crate::toolbar::FormatTarget::Block
        );
        app.reattach_tab(Tab::Graph(graph));
        assert_eq!(
            selected_manager_target(&app.graph_views[&graph]),
            Some(T::Annotation(text))
        );
        assert!(actions.is_empty(), "selection sends no command");
    }

    /// A selected free text (no editor open): bold and italic are tags placed
    /// on **all** its text by `text_format::apply`, color and size are model
    /// fields; each request is a single undoable action.
    #[test]
    fn bold_italic_color_and_size_of_a_selected_free_text() {
        let (session, mut app, graph, ctx) = setup();
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| view.select_annotation(Some(FREE_TEXT), &spec));
        assert_eq!(
            app.format_target(&ctx, Some(Tab::Graph(graph))),
            FormatTarget::Block
        );
        let annotation = |actions: Vec<Action>| match actions.as_slice() {
            [Action::SetAnnotation {
                graph: g,
                target,
                annotation,
            }] if *g == graph && *target == FREE_TEXT => (**annotation).clone(),
            other => panic!("a single SetAnnotation expected, not {other:?}"),
        };
        for format in [TextFormat::Bold, TextFormat::Italic] {
            let placed = annotation(request_format(&mut app, &ctx, graph, format.clone()));
            assert_eq!(placed.text, apply("Text", 0..4, &format).text);
            assert_ne!(placed.text, "Text", "{format:?} places a tag");
        }
        let colored = annotation(request_format(
            &mut app,
            &ctx,
            graph,
            TextFormat::Color("#8b1a1a".into()),
        ));
        assert_eq!(
            (colored.color.as_str(), colored.text.as_str()),
            ("#8b1a1a", "Text")
        );
        let enlarged = annotation(request_format(
            &mut app,
            &ctx,
            graph,
            TextFormat::Size(30.0),
        ));
        assert_eq!((enlarged.size, enlarged.text.as_str()), (30.0, "Text"));
        assert_eq!(pending_format(&ctx), None, "nothing is waiting for a field");
        session.shutdown().unwrap();
    }

    /// A field being edited (#63): the bar sends nothing, it deposits the
    /// format so the field places the tag on the highlighted passage at its
    /// next paint (`apply_pending_format`) — color and size included, which
    /// target the whole zone only outside editing (#90).
    #[test]
    fn in_a_field_being_edited_the_format_waits_for_the_next_paint() {
        let (session, mut app, graph, ctx) = setup();
        edit_the_title(&mut app, &ctx, graph);
        for format in [
            TextFormat::Bold,
            TextFormat::Italic,
            TextFormat::Color("#8b1a1a".into()),
            TextFormat::Size(30.0),
        ] {
            assert!(
                request_format(&mut app, &ctx, graph, format.clone()).is_empty(),
                "{format:?} sends nothing before the field is validated"
            );
            assert_eq!(pending_format(&ctx), Some(format));
        }
        session.shutdown().unwrap();
    }

    /// Outside editing, color and size of a selected title go to the whole
    /// zone (#77, #90); an invalid size sends nothing.
    #[test]
    fn the_color_and_size_of_a_selected_title_go_to_the_zone() {
        let (session, mut app, graph, ctx) = setup();
        let target = TextTarget::AxisTitle {
            panel: 0,
            side: AxisSide::Bottom,
        };
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| view.select_text(Some(target), &spec));
        assert_eq!(
            request_format(&mut app, &ctx, graph, TextFormat::Color("#8b1a1a".into())),
            vec![Action::SetTextColor {
                graph,
                target,
                color: "#8b1a1a".into(),
            }]
        );
        match request_format(&mut app, &ctx, graph, TextFormat::Size(30.0)).as_slice() {
            [Action::SetTextFont {
                target: t, font, ..
            }] => {
                assert_eq!(*t, target);
                assert_eq!(font.size, Some(30.0));
            }
            other => panic!("a single SetTextFont expected, not {other:?}"),
        }
        for invalid in [0.0, -4.0, f64::NAN] {
            assert!(request_format(&mut app, &ctx, graph, TextFormat::Size(invalid)).is_empty());
        }
        assert_eq!(pending_format(&ctx), None);
        session.shutdown().unwrap();
    }

    /// #771: while a right-axis curve is renamed, the bar shows the font of the
    /// legend that shows its line, and a font picked goes to it, not to the
    /// hidden one of its axis layer. Witness: the curve's layer.
    #[test]
    fn the_font_picked_while_renaming_a_right_axis_curve_goes_to_the_drawn_legend() {
        use stokesforge_plot::{OverlaySpec, Panels};
        let mut project = Project::new("Graph").unwrap();
        let root = project.root();
        let (x, y) = stokesforge_ui_testkit::xy_columns(&mut project);
        let mut base = PanelSpec::at(0, 0);
        base.series.push(SeriesSpec::new_xy(x, y));
        let mut right = PanelSpec::overlay_on(&base, OverlaySpec::new(false, true));
        right.series.push(SeriesSpec::new_xy(x, y));
        base.legend.font.size = Some(20.0);
        right.legend.font.size = Some(30.0);
        let spec = PlotSpec::empty("Figure").with_panels(Panels::new(vec![base, right]));
        let graph = project.add_graph(root, None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        app.open_tab(Tab::Graph(graph));
        let ctx = egui::Context::default();
        // Paints the graph and leaves its title editor open, then moves to the
        // line of the right curve.
        edit_the_title(&mut app, &ctx, graph);
        let tree = app.state.tree().clone();
        app.with_graph_view(graph, |view| {
            super::super::graph_text_edit::open_series_name_editor(
                &ctx,
                view,
                &tree,
                graph,
                SeriesRef::new(1, 0),
            )
        });
        let shown = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
        assert_eq!(shown.size, Some(20.0));
        match request_format(&mut app, &ctx, graph, TextFormat::Font("Fira Sans".into())).as_slice()
        {
            [Action::SetTextFont { target, .. }] => {
                assert_eq!(*target, TextTarget::Legend { panel: 0 });
            }
            other => panic!("a single SetTextFont expected, not {other:?}"),
        }
        session.shutdown().unwrap();
    }

    /// The font is a field of the zone (#78), never a `#text(font: …)` tag in
    /// the content: selected or edited title, selected or edited free text.
    #[test]
    fn the_font_is_a_zone_field_never_a_tag() {
        let font_format = || TextFormat::Font("  Fira Sans ".into());
        let without_tag = |actions: &[Action]| {
            assert!(
                !format!("{actions:?}").contains("#text(font"),
                "no font tag in {actions:?}"
            );
        };
        let title_action = |actions: Vec<Action>| match actions.as_slice() {
            [Action::SetTextFont { target, font, .. }] => {
                assert_eq!(*target, TextTarget::Title);
                assert_eq!(font.family, "Fira Sans");
            }
            other => panic!("a single SetTextFont expected, not {other:?}"),
        };

        // Selected title.
        let (session, mut app, graph, ctx) = setup();
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &spec)
        });
        let actions = request_format(&mut app, &ctx, graph, font_format());
        without_tag(&actions);
        title_action(actions);

        // Selected free text: its `font` field, text unchanged.
        app.with_graph_view(graph, |view| view.select_annotation(Some(FREE_TEXT), &spec));
        let actions = request_format(&mut app, &ctx, graph, font_format());
        without_tag(&actions);
        match actions.as_slice() {
            [Action::SetAnnotation { annotation, .. }] => {
                assert_eq!(annotation.font, "Fira Sans");
                assert_eq!(annotation.text, "Text");
            }
            other => panic!("a single SetAnnotation expected, not {other:?}"),
        }

        // Free text being edited: the draft will receive the font.
        app.with_graph_view(graph, |view| {
            set_annotation_editor(
                &ctx,
                view,
                AnnotationEditor {
                    target: FREE_TEXT,
                    draft: FREE_TEXT.get(&spec).unwrap().clone(),
                    original: FREE_TEXT.get(&spec).cloned(),
                    focus: false,
                    anchor: None,
                },
            );
        })
        .unwrap();
        assert!(request_format(&mut app, &ctx, graph, font_format()).is_empty());
        assert_eq!(pending_font(&ctx).as_deref(), Some("Fira Sans"));
        assert_eq!(pending_format(&ctx), None, "no tag pending");
        session.shutdown().unwrap();

        // Title being edited: the zone directly, nothing pending.
        let (session, mut app, graph, ctx) = setup();
        edit_the_title(&mut app, &ctx, graph);
        let actions = request_format(&mut app, &ctx, graph, font_format());
        without_tag(&actions);
        title_action(actions);
        assert_eq!(pending_format(&ctx), None, "no tag pending");
        session.shutdown().unwrap();
    }

    /// The contextual bar follows the foreground window, and the tool chosen
    /// by a button is that of the graph view, floating or detached.
    #[test]
    fn the_toolbar_follows_the_active_window_and_its_tool() {
        let (session, graph) = plotted_graph();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let ctx = egui::Context::default();
        assert!(matches!(app.tools_context(None), ToolsContext::None));

        for detached in [false, true] {
            if detached {
                app.detach_tab(Tab::Graph(graph));
            }
            let mut actions = Vec::new();
            app.run_toolbar_request(
                &ctx,
                ToolbarRequest::SetGraphTool(GraphTool::Pointer),
                Some(Tab::Graph(graph)),
                &mut actions,
            );
            assert!(matches!(
                app.tools_context(Some(Tab::Graph(graph))),
                ToolsContext::Graph { graph: g, tool: GraphTool::Pointer, .. } if g == graph
            ));
            app.run_toolbar_request(
                &ctx,
                ToolbarRequest::SetGraphTool(GraphTool::Text),
                Some(Tab::Graph(graph)),
                &mut actions,
            );
            assert!(matches!(
                app.tools_context(Some(Tab::Graph(graph))),
                ToolsContext::Graph {
                    tool: GraphTool::Text,
                    ..
                }
            ));
            assert!(actions.is_empty(), "choosing a tool is not a command");
            assert_eq!(
                app.read_graph_view(graph, GraphView::tool),
                Some(GraphTool::Text),
                "detached = {detached}"
            );
        }

        // Workbook: the displayed sheet and its selected columns.
        let book = app.state.books()[0].0;
        let sheet = app.state.selected_sheet_in(book).unwrap();
        let column = app.state.visible_columns(sheet)[1].0;
        let ToolsContext::Book { columns, .. } = app.tools_context(Some(Tab::Book(book))) else {
            panic!("workbook context expected");
        };
        assert!(columns.is_empty());
        app.state.select_column(sheet, column);
        match app.tools_context(Some(Tab::Book(book))) {
            ToolsContext::Book {
                book: b,
                sheet: s,
                columns,
            } => assert_eq!((b, s, columns), (book, Some(sheet), vec![column])),
            other => panic!("workbook context expected, not {other:?}"),
        }

        // A button that carries an action pushes it as is.
        let mut actions = Vec::new();
        app.run_toolbar_request(
            &ctx,
            ToolbarRequest::Action(Box::new(Action::AddWorkbook)),
            None,
            &mut actions,
        );
        assert_eq!(actions, vec![Action::AddWorkbook]);
        session.shutdown().unwrap();
    }

    /// The object format targets the selected graphic object: a single action,
    /// and nothing without a selection.
    #[test]
    fn the_object_format_targets_the_selected_object() {
        let mut project = Project::new("Objects").unwrap();
        let mut spec = PlotSpec::empty("Objects");
        spec.panels.get_mut(0).unwrap().shapes.push(ShapeSpec::new(
            ShapeKind::Rectangle,
            0.0,
            0.0,
            1.0,
            1.0,
        ));
        let graph = project.add_graph(project.root(), None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let tab = Some(Tab::Graph(graph));
        let mut actions = Vec::new();
        app.format_object(&ObjectFormat::LineWidth(3.0), tab, &mut actions);
        assert!(actions.is_empty(), "without a selection, nothing");
        assert!(app.object_format_state(tab).is_none());

        let target = ShapeRef { panel: 0, index: 0 };
        app.with_graph_view(graph, |view| view.select_shape(Some(target)));
        let state = app.object_format_state(tab).unwrap();
        assert!(state.closed, "a rectangle can be filled");
        app.format_object(&ObjectFormat::LineWidth(3.0), tab, &mut actions);
        match actions.as_slice() {
            [Action::SetShape {
                graph: g,
                target: t,
                shape,
            }] => {
                assert_eq!((*g, *t), (graph, target));
                assert_eq!(shape.line_width, 3.0);
            }
            other => panic!("a single SetShape expected, not {other:?}"),
        }
        session.shutdown().unwrap();
    }

    /// With several shapes selected the line and fill formats apply to all of
    /// them, in one history entry, like the text bar for texts (#705). Witness:
    /// `format_object` acting on the lead alone: a single `SetShape`.
    #[test]
    fn the_object_format_applies_to_every_selected_shape_in_one_entry() {
        let mut project = Project::new("Objects").unwrap();
        let mut spec = PlotSpec::empty("Objects");
        for i in 0..2 {
            spec.panels.get_mut(0).unwrap().shapes.push(ShapeSpec::new(
                ShapeKind::Rectangle,
                f64::from(i),
                0.0,
                f64::from(i) + 1.0,
                1.0,
            ));
        }
        let graph = project.add_graph(project.root(), None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let tab = Some(Tab::Graph(graph));
        let (first, second) = (
            ShapeRef { panel: 0, index: 0 },
            ShapeRef { panel: 0, index: 1 },
        );
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Shape(second),
                &[stokesforge_render_egui::ObjectRef::Shape(first)],
                None,
                &spec,
            )
        });
        let mut actions = Vec::new();
        app.format_object(&ObjectFormat::LineWidth(3.0), tab, &mut actions);
        let [Action::SetFreeObjects {
            annotations,
            shapes,
            ..
        }] = actions.as_slice()
        else {
            panic!("one SetFreeObjects expected, not {actions:?}");
        };
        assert!(annotations.is_empty());
        assert_eq!(shapes.len(), 2);
        assert!(shapes.iter().all(|(_, shape)| shape.line_width == 3.0));
        assert_eq!(shapes[0].0, second, "the lead first");
        app.state.dispatch(actions.into_iter().next().unwrap());
        let now = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        assert!(now.panels[0].shapes.iter().all(|s| s.line_width == 3.0));
        app.state.dispatch(Action::Undo);
        let back = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        assert!(back.panels[0].shapes.iter().all(|s| s.line_width != 3.0));
        session.shutdown().unwrap();
    }

    // — Different values across the selection (#756). —

    /// Titles and legend that differ in font read as mixed, Auto against the
    /// same explicit value included, and equal values are shown; the draft key
    /// of the set is not the lead's. Witnesses: the state read from the lead
    /// alone; Auto compared by its drawn value only.
    #[test]
    fn differing_fonts_of_a_set_read_as_mixed_and_equal_values_as_themselves() {
        let (session, mut app, graph, ctx) = set_of_titles("Title");
        let tab = Some(Tab::Graph(graph));
        let targets = [
            TextTarget::Title,
            TextTarget::PanelTitle { panel: 0 },
            TextTarget::Legend { panel: 0 },
        ];
        let set_font = |app: &mut StokesForgeApp, target, family: &str| {
            app.state.dispatch(Action::SetTextFont {
                graph,
                target,
                font: TextFont {
                    family: family.into(),
                    size: Some(20.0),
                    ..Default::default()
                },
            });
        };
        for target in targets {
            set_font(&mut app, target, "Libertinus Sans");
        }
        let equal = app.text_format_state(&ctx, tab);
        assert_eq!(equal.family.as_deref(), Some("Libertinus Sans"));
        assert_eq!(equal.size, Some(20.0));
        assert!(!equal.mixed_family && !equal.mixed_size && !equal.mixed_color);
        assert_eq!(equal.align, Some(stokesforge_plot::TextAlign::Center));

        set_font(&mut app, targets[1], "");
        let mixed = app.text_format_state(&ctx, tab);
        assert!(mixed.mixed_family && !mixed.auto_family);
        assert_eq!(mixed.family, None);
        assert_eq!((mixed.mixed_size, mixed.size), (false, Some(20.0)));

        // Auto against the very font Auto draws.
        let drawn = stokesforge_render_egui::FontSet::default().sans_family_name();
        for target in targets {
            set_font(&mut app, target, drawn);
        }
        set_font(&mut app, targets[2], "");
        assert!(app.text_format_state(&ctx, tab).mixed_family);

        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        let set_source = app.text_format_state(&ctx, tab).source;
        app.with_graph_view(graph, |view| view.select_text(Some(targets[0]), &spec));
        assert_ne!(app.text_format_state(&ctx, tab).source, set_source);
        session.shutdown().unwrap();
    }

    /// Titles whose size, font and colour are all local `#text` markup have no
    /// value to show: mixed, not equal. Witness: `None == None` read as common.
    #[test]
    fn titles_set_in_markup_read_as_mixed() {
        let markup = "#text(size: 30pt, font: \"Fira Sans\", fill: red)[x]";
        let (session, mut app, graph, ctx) = set_of_titles(markup);
        let targets = [TextTarget::Title, TextTarget::PanelTitle { panel: 0 }];
        app.state.dispatch(Action::SetTextContent {
            graph,
            target: targets[1],
            text: markup.into(),
        });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Text(targets[0]),
                &[stokesforge_render_egui::ObjectRef::Text(targets[1])],
                None,
                &spec,
            )
        });
        let state = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
        assert!(state.mixed_size && state.mixed_family && state.mixed_color);
        session.shutdown().unwrap();
    }

    /// The click aligns an empty title too, so its alignment counts. Witness:
    /// only the non-empty texts compared.
    #[test]
    fn an_empty_title_counts_in_the_alignment_of_a_set() {
        let (session, mut app, graph, ctx) = set_of_titles("Title");
        let empty = TextTarget::AxisTitle {
            panel: 0,
            side: AxisSide::Bottom,
        };
        app.state.dispatch(Action::SetTextFont {
            graph,
            target: empty,
            font: TextFont {
                align: stokesforge_plot::TextAlign::Right,
                ..Default::default()
            },
        });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Text(TextTarget::Title),
                &[stokesforge_render_egui::ObjectRef::Text(empty)],
                None,
                &spec,
            )
        });
        let state = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
        assert_eq!(state.align, None);
        session.shutdown().unwrap();
    }

    /// Bold italic on a set of titles, then of free texts, led by a family that
    /// has the face: the other member's family is the one said. Witness: every
    /// text checked with the lead's family.
    #[test]
    fn a_missing_face_is_checked_with_the_family_of_each_member() {
        let (session, mut app, graph, ctx) = set_of_titles("#emph[x]");
        let layer = TextTarget::PanelTitle { panel: 0 };
        set_title_family(&mut app, graph, "Fira Sans");
        app.state.dispatch(Action::SetTextContent {
            graph,
            target: layer,
            text: "#emph[y]".into(),
        });
        app.state.dispatch(Action::SetTextFont {
            graph,
            target: layer,
            font: TextFont {
                family: "Libertinus Sans".into(),
                ..Default::default()
            },
        });
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        dispatch_then_say(&mut app, &ctx, actions);
        let said = face_warning(&app).expect("a warning");
        assert!(said.contains("Libertinus Sans"), "{said}");
        session.shutdown().unwrap();

        let (session, mut app, graph, ctx) = setup();
        let other = AnnotationRef { panel: 0, index: 1 };
        for (target, family) in [(FREE_TEXT, "Fira Sans"), (other, "Libertinus Sans")] {
            let mut annotation = AnnotationSpec::new("#emph[x]", 1.0, 1.0);
            annotation.font = family.into();
            app.state.dispatch(Action::SetAnnotation {
                graph,
                target,
                annotation: Box::new(annotation),
            });
        }
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Annotation(FREE_TEXT),
                &[stokesforge_render_egui::ObjectRef::Annotation(other)],
                None,
                &spec,
            )
        });
        let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
        dispatch_then_say(&mut app, &ctx, actions);
        let said = face_warning(&app).expect("a warning");
        assert!(said.contains("Libertinus Sans"), "{said}");
        session.shutdown().unwrap();
    }

    /// A title whose size is set in its markup shows an empty size field: a
    /// wheel notch over it changes nothing (#756). Witness: the field not
    /// marked stepless: the notch picks the smallest size of the list.
    #[test]
    fn a_wheel_notch_on_a_size_set_in_the_markup_changes_nothing() {
        let (session, mut app, graph, _) = setup();
        app.state.dispatch(Action::SetTextContent {
            graph,
            target: TextTarget::Title,
            text: "#text(size: 28pt)[Title]".into(),
        });
        let now = |app: &StokesForgeApp| {
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
        };
        let before = now(&app);
        let mut screen = Screen::new();
        app.open_tab(Tab::Graph(graph));
        screen.settle(&mut app);
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &before)
        });
        screen.settle(&mut app);
        let field = find_text_center(&screen.output.shapes, &tr!("format-size"));
        screen.paint(&mut app, vec![egui::Event::PointerMoved(field)]);
        screen.paint(
            &mut app,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        screen.settle(&mut app);
        assert_eq!(now(&app), before);
        session.shutdown().unwrap();
    }

    /// B on an italic legend (alone, then with the colour bar) in a family
    /// without Bold Italic is said at the click even when a title already has
    /// that gap (#756, S-M4). Witness: the after-command diff alone, silent.
    #[test]
    fn a_missing_face_of_a_legend_is_said_although_a_title_already_lacks_it() {
        use stokesforge_render_egui::ObjectRef;
        let legend = TextTarget::Legend { panel: 0 };
        let bar = TextTarget::ColorBar { panel: 0 };
        for set in [false, true] {
            let (session, mut app, graph, ctx) = setup();
            add_color_bar(&mut app, graph);
            set_title_family(&mut app, graph, "Libertinus Sans");
            app.state.dispatch(Action::SetTextContent {
                graph,
                target: TextTarget::Title,
                text: "#strong[#emph[x]]".into(),
            });
            app.state.dispatch(Action::SetTextFont {
                graph,
                target: legend,
                font: TextFont {
                    family: "Libertinus Sans".into(),
                    italic: Some(true),
                    ..Default::default()
                },
            });
            let spec =
                stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
            app.with_graph_view(graph, |view| {
                if set {
                    view.select_object_set(
                        ObjectRef::Text(bar),
                        &[ObjectRef::Text(legend)],
                        None,
                        &spec,
                    );
                } else {
                    view.select_text(Some(legend), &spec);
                }
            });
            let actions = request_format(&mut app, &ctx, graph, TextFormat::Bold);
            dispatch_then_say(&mut app, &ctx, actions);
            let said = face_warning(&app).expect("a warning");
            assert!(said.contains("Libertinus Sans"), "set {set}: {said}");
            session.shutdown().unwrap();
        }
    }

    /// Color, alignment, bold and italic of a set: a differing one lights no
    /// align button and leaves B unpressed. Witness: the lead's values.
    #[test]
    fn differing_free_texts_show_no_alignment_bold_or_color() {
        let (session, mut app, graph, ctx) = setup();
        let mut second = AnnotationSpec::new("#strong[Other]", 1.0, 1.0);
        second.color = "#ff0000".into();
        second.align = stokesforge_plot::TextAlign::Right;
        let other = AnnotationRef { panel: 0, index: 1 };
        app.state.dispatch(Action::SetAnnotation {
            graph,
            target: other,
            annotation: Box::new(second),
        });
        let spec = stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap();
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Annotation(other),
                &[stokesforge_render_egui::ObjectRef::Annotation(FREE_TEXT)],
                None,
                &spec,
            )
        });
        let state = app.text_format_state(&ctx, Some(Tab::Graph(graph)));
        assert!(state.mixed_color && state.color.is_none());
        assert_eq!(
            (state.align, state.bold, state.italic),
            (None, false, false)
        );
        assert!(!state.mixed_family && !state.mixed_size);
        session.shutdown().unwrap();
    }

    /// The font and size fields of titles that differ are empty; leaving the
    /// size one, Enter on it and the wheel over it change nothing; a typed 14
    /// is one action for all. Witnesses: a word or hint in a mixed field, an
    /// emptied field read as Auto, the wheel stepping from nothing, the lead's
    /// size shown.
    #[test]
    fn a_mixed_size_field_changes_nothing_until_a_value_is_typed() {
        let (session, mut app, graph, _) = set_of_titles("Title");
        app.state.dispatch(Action::SetTextFont {
            graph,
            target: TextTarget::Title,
            font: TextFont {
                family: "Libertinus Serif".into(),
                size: Some(37.0),
                ..Default::default()
            },
        });
        let now = |app: &StokesForgeApp| {
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
        };
        let before = now(&app);
        let mut screen = Screen::new();
        app.open_tab(Tab::Graph(graph));
        screen.settle(&mut app);
        // Where the fields are, read on the title alone: a mixed field has
        // nothing to find it by.
        app.with_graph_view(graph, |view| {
            view.select_text(Some(TextTarget::Title), &before)
        });
        screen.settle(&mut app);
        let field = text_start(&screen.output.shapes, "37");
        let font = text_start(&screen.output.shapes, "Libertinus Serif");
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Text(TextTarget::Title),
                &[
                    stokesforge_render_egui::ObjectRef::Text(TextTarget::PanelTitle { panel: 0 }),
                    stokesforge_render_egui::ObjectRef::Text(TextTarget::Legend { panel: 0 }),
                ],
                None,
                &before,
            )
        });
        screen.settle(&mut app);
        assert_eq!(texts_at(&screen.output.shapes, field), [""; 0], "size");
        assert_eq!(texts_at(&screen.output.shapes, font), [""; 0], "font");
        screen.paint(&mut app, vec![egui::Event::PointerMoved(field)]);
        screen.paint(
            &mut app,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        screen.settle(&mut app);
        assert_eq!(now(&app), before, "wheel");
        for key in [egui::Key::Tab, egui::Key::Enter, egui::Key::ArrowUp] {
            screen.click(&mut app, field);
            screen.press(&mut app, key);
            assert_eq!(now(&app), before, "{key:?}");
        }

        screen.click(&mut app, field);
        screen.type_text(&mut app, "14");
        screen.press(&mut app, egui::Key::Enter);
        let spec = now(&app);
        for target in [
            TextTarget::Title,
            TextTarget::PanelTitle { panel: 0 },
            TextTarget::Legend { panel: 0 },
        ] {
            assert_eq!(target.font(&spec).unwrap().size, Some(14.0), "{target:?}");
        }
        app.state.dispatch(Action::Undo);
        assert_eq!(now(&app), before, "one Undo");
        session.shutdown().unwrap();
    }

    /// Shapes of different widths and line colours read as mixed in the object
    /// bar, a shared fill as itself. Witness: the lead's values.
    #[test]
    fn differing_shapes_read_as_mixed_in_the_object_bar() {
        let mut project = Project::new("Objects").unwrap();
        let mut spec = PlotSpec::empty("Objects");
        for i in 0..2 {
            let mut shape = ShapeSpec::new(
                ShapeKind::Rectangle,
                f64::from(i),
                0.0,
                f64::from(i) + 1.0,
                1.0,
            );
            shape.line_width = f64::from(i) + 1.0;
            shape.line_color = ["#000000", "#ff0000"][i as usize].into();
            shape.fill_color = "#00ff00".into();
            spec.panels.get_mut(0).unwrap().shapes.push(shape);
        }
        let graph = project
            .add_graph(project.root(), None, spec.clone())
            .unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let tab = Some(Tab::Graph(graph));
        app.with_graph_view(graph, |view| {
            view.select_object_set(
                stokesforge_render_egui::ObjectRef::Shape(ShapeRef { panel: 0, index: 0 }),
                &[stokesforge_render_egui::ObjectRef::Shape(ShapeRef {
                    panel: 0,
                    index: 1,
                })],
                None,
                &spec,
            )
        });
        let mixed = app.object_format_state(tab).unwrap();
        assert_eq!((mixed.line_width, mixed.line_color), (None, None));
        assert_eq!(mixed.fill_color.as_deref(), Some("#00ff00"));
        app.with_graph_view(graph, |view| {
            view.select_shape(Some(ShapeRef { panel: 0, index: 1 }))
        });
        let one = app.object_format_state(tab).unwrap();
        assert_eq!(one.line_width, Some(2.0));
        assert_ne!(one.target, mixed.target, "the draft key follows the set");
        session.shutdown().unwrap();
    }

    /// A width typed in the empty field of several curves that differ reaches all of
    /// them and no other, in one history entry; so does a colour. Witness: the
    /// format applied to the lead alone.
    #[test]
    fn a_format_on_several_curves_reaches_all_in_one_step() {
        let mut project = Project::new("Curves").unwrap();
        let mut panel = PanelSpec::default();
        for i in 0..3 {
            let mut series = SeriesSpec::new(NodeId::from_raw(100 + i));
            series.line.width = 7.5 + i as f64;
            panel.series.push(series);
        }
        let spec = PlotSpec::empty("Curves").with_panels(panel);
        let graph = project.add_graph(project.root(), None, spec).unwrap();
        let session = Session::spawn(project, None).unwrap();
        let state = AppState::new(session.handle(), String::new()).unwrap();
        let mut app = StokesForgeApp::new(state);
        let now = |app: &StokesForgeApp| {
            stokesforge_core::compose::current_plot_spec(app.state.tree(), graph).unwrap()
        };
        let before = now(&app);
        let mut screen = Screen::new();
        app.open_tab(Tab::Graph(graph));
        screen.settle(&mut app);
        // Where the width field is, read on the lead alone: a mixed field has
        // nothing to find it by.
        app.with_graph_view(graph, |view| {
            view.select_series_set(SeriesRef::new(0, 0), &[], None, &before)
        });
        screen.settle(&mut app);
        let field = text_start(&screen.output.shapes, "7.5");
        app.with_graph_view(graph, |view| {
            view.select_series_set(SeriesRef::new(0, 0), &[SeriesRef::new(0, 1)], None, &before)
        });
        screen.settle(&mut app);

        assert_eq!(texts_at(&screen.output.shapes, field), [""; 0], "width");
        screen.click(&mut app, field);
        screen.type_text(&mut app, "5");
        screen.press(&mut app, egui::Key::Enter);
        let widths = |spec: &PlotSpec| -> Vec<f64> {
            spec.panels[0].series.iter().map(|s| s.line.width).collect()
        };
        assert_eq!(widths(&now(&app)), [5.0, 5.0, 9.5]);
        app.state.dispatch(Action::Undo);
        assert_eq!(now(&app), before, "one Undo");

        let mut actions = Vec::new();
        app.format_object(
            &stokesforge_app_state::object_format::ObjectFormat::LineColor("#ff0000".into()),
            Some(Tab::Graph(graph)),
            &mut actions,
        );
        assert_eq!(actions.len(), 1, "{actions:?}");
        app.state.dispatch(actions.pop().unwrap());
        let colors: Vec<_> = now(&app).panels[0]
            .series
            .iter()
            .map(|s| s.line.color == "#ff0000")
            .collect();
        assert_eq!(colors, [true, true, false]);
        session.shutdown().unwrap();
    }
}
