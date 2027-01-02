//! The Legend page.

use super::curve_fields::legend_position_label;
use super::fields::{auto_value_row, font_row, formula_help_hidden_in_body, TextBasis};
use super::LABEL_WIDTH;
use stokesforge_app_state::figure_texts::legend_text_from_label;
use stokesforge_app_state::quantities;
use stokesforge_app_state::state::AppState;
use stokesforge_app_state::tr;
use stokesforge_core::NodeId;
use stokesforge_plot::LegendPosition;
use stokesforge_shared_pieces::legend_template::legend_template_field;
use stokesforge_widgets::color_picker::{ColorUsage, PickerEnv};
use stokesforge_widgets::form::{choice, form_fixed, ChoiceOption, Form};
use stokesforge_widgets::number_field::{
    auto_number_field, auto_number_field_effective, format_value, number_field,
};
use stokesforge_widgets::target_page::Plain;

/// Edits a [`stokesforge_plot::LegendSpec`]: visibility, place, text, font,
/// frame, background and layout (#507). Returns `true` if the draft must be
/// committed — see the head doc of `plot_settings_window`.
///
/// `whole_figure` is the « List curves of » choice (#775), `None` when the
/// figure holds a single plot: the caller writes it, it can move the choice
/// off another legend.
///
/// `row_columns` lists the columns a row series of the panel can read
/// (#499); empty when the panel has no row series.
///
/// The controls mirror what the application already has: the font, size and
/// text color of the format toolbar, the width and the Auto color of the axis
/// ticks, the Auto background of a layer (#398).
pub(super) fn legend_editor(
    ui: &mut egui::Ui,
    legend: &mut stokesforge_plot::LegendSpec,
    whole_figure: Option<&mut bool>,
    row_columns: &[(NodeId, String)],
    scale: TextBasis,
    env: &mut PickerEnv,
) -> bool {
    form_fixed(ui, LABEL_WIDTH, |form| {
        let mut commit = form.checkbox(&mut legend.visible, tr!("plot-legend-show"), None);
        commit |= legend_position_row(form, legend, "plot_config_legend_position");
        if let Some(whole) = whole_figure {
            commit |= form.row(tr!("plot-legend-curves"), |ui| {
                choice(
                    ui,
                    "plot_config_legend_curves",
                    whole,
                    &[
                        ChoiceOption::new(false, tr!("plot-legend-curves-plot")),
                        ChoiceOption::new(true, tr!("plot-legend-curves-figure")),
                    ],
                )
            });
        }
        commit |= legend_text_editor(form, &mut legend.text, row_columns);
        commit |= legend_font_section(form, legend, scale, env);
        commit |= legend_frame_section(form, legend, env);
        commit |= legend_layout_section(form, legend);
        commit
    })
}

/// Position: a dragged legend (its offset wins over the corner) shows
/// « Dragged »; choosing any corner, even the one it names, drops the offset.
pub(super) fn legend_position_row(
    form: &mut Form<'_>,
    legend: &mut stokesforge_plot::LegendSpec,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    let dragged = legend.is_dragged();
    let mut shown = (!dragged).then_some(legend.position);
    let mut options: Vec<ChoiceOption<Option<LegendPosition>>> = [
        LegendPosition::TopLeft,
        LegendPosition::TopRight,
        LegendPosition::BottomLeft,
        LegendPosition::BottomRight,
    ]
    .map(|place| ChoiceOption::new(Some(place), legend_position_label(place)))
    .into();
    if dragged {
        options.insert(
            0,
            ChoiceOption::new(None, tr!("plot-legend-position-dragged")),
        );
    }
    let picked = form.row(tr!("plot-legend-position"), |ui| {
        choice(ui, id_salt, &mut shown, &options)
    });
    if let (true, Some(place)) = (picked, shown) {
        legend.set_position(place);
        return true;
    }
    false
}

/// Font, size and color of the entries: the values of the format toolbar,
/// with its labels and its list (graph font, then embedded, then installed).
fn legend_font_section(
    form: &mut Form<'_>,
    legend: &mut stokesforge_plot::LegendSpec,
    scale: TextBasis,
    env: &mut PickerEnv,
) -> bool {
    form.section(tr!("plot-legend-text-section"));
    let mut commit = form.row(tr!("format-font"), |ui| {
        font_row(ui, "plot_legend_font", &mut legend.font.family)
    });
    let auto_size = scale.auto_size(stokesforge_plot::TextRole::Label);
    commit |= form.row(tr!("plot-text-size"), |ui| {
        auto_number_field_effective(
            ui,
            "plot_legend_font_size",
            &mut legend.font.size,
            &quantities::TEXT_FORMAT_SIZE,
            &tr!(
                "common-value-auto",
                value = format_value(auto_size, quantities::TEXT_FORMAT_SIZE.decimals)
            ),
            Some(auto_size),
        )
        .changed
    });
    commit |= form.color(
        &tr!("format-color"),
        &mut legend.color,
        ColorUsage::Text,
        Some(&tr!("plot-color-auto-graph")),
        env,
    );
    commit
}

/// Show or hide the frame of the legend.
pub(super) fn legend_frame_row(
    form: &mut Form<'_>,
    legend: &mut stokesforge_plot::LegendSpec,
) -> bool {
    form.checkbox(&mut legend.frame, tr!("plot-legend-frame-show"), None)
}

/// Frame (shown, color, thickness) and background of the legend.
fn legend_frame_section(
    form: &mut Form<'_>,
    legend: &mut stokesforge_plot::LegendSpec,
    env: &mut PickerEnv,
) -> bool {
    form.section(tr!("plot-legend-frame-section"));
    let mut commit = legend_frame_row(form, legend);
    let shown = legend.frame;
    commit |= form
        .enabled(shown, |form| {
            form.color(
                &tr!("plot-legend-frame-color"),
                &mut legend.frame_color,
                ColorUsage::Text,
                Some(&tr!("plot-legend-frame-color", "auto")),
                env,
            )
        })
        .inner;
    commit |= auto_value_row(
        form,
        &Plain,
        tr!("plot-legend-frame-width"),
        "plot_legend_frame_width",
        &mut legend.frame_width,
        &quantities::LEGEND_FRAME_WIDTH,
        (shown, tr!("disabled-legend-frame-off")),
    );
    commit |= form.color(
        &tr!("plot-general-background"),
        &mut legend.background,
        ColorUsage::Background,
        Some(&tr!("plot-legend-background-auto")),
        env,
    );
    commit
}

/// Columns, gaps and length of the line sample.
fn legend_layout_section(form: &mut Form<'_>, legend: &mut stokesforge_plot::LegendSpec) -> bool {
    form.section(tr!("plot-legend-layout-section"));
    let mut commit = form.row(tr!("plot-legend-columns"), |ui| {
        number_field(
            ui,
            "plot_legend_columns",
            &mut legend.columns,
            &quantities::LEGEND_COLUMNS,
        )
        .changed
    });
    for (label, id_salt, value) in [
        (
            tr!("plot-legend-row-gap"),
            "plot_legend_row_gap",
            &mut legend.row_gap,
        ),
        (
            tr!("plot-legend-column-gap"),
            "plot_legend_column_gap",
            &mut legend.column_gap,
        ),
    ] {
        commit |= form.row(label, |ui| {
            auto_number_field(
                ui,
                id_salt,
                value,
                &quantities::LEGEND_GAP,
                &tr!("common-auto"),
            )
            .changed
        });
    }
    commit |= form.row(tr!("plot-legend-swatch-length"), |ui| {
        auto_number_field(
            ui,
            "plot_legend_swatch_length",
            &mut legend.swatch_length,
            &quantities::LEGEND_SWATCH_LENGTH,
            &tr!("common-auto"),
        )
        .changed
    });
    commit
}

/// Whose row series the columns of [`legend_row_columns`] are for.
#[derive(Clone, Copy)]
pub(super) enum RowColumnsOf {
    /// The legend of the selected layer: every layer it lists (#775).
    Legend,
    /// The selected layer alone (its colour bar).
    Layer,
}

/// The columns a row series (#166) can read for its text (#499): those of the
/// sheet of the anchor column of the first one of `of`. Empty with no row
/// series.
pub(super) fn legend_row_columns(
    state: &AppState,
    graph: NodeId,
    of: RowColumnsOf,
) -> Vec<(NodeId, String)> {
    let Some(edit) = state.plot_edit().filter(|edit| edit.graph == graph) else {
        return Vec::new();
    };
    let tree = state.tree();
    let layers = match of {
        RowColumnsOf::Legend => edit
            .spec
            .listed_layers(edit.spec.legend_of(edit.selected_panel)),
        RowColumnsOf::Layer => vec![edit.selected_panel],
    };
    let Some(anchor) = layers
        .into_iter()
        .filter_map(|layer| edit.spec.panels.get(layer))
        .flat_map(|panel| &panel.series)
        .find(|series| series.row.is_some())
        .map(|series| series.y)
    else {
        return Vec::new();
    };
    let Some(sheet) = tree.parent(anchor).ok().flatten() else {
        return Vec::new();
    };
    tree.node(sheet)
        .map(|node| node.children().to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| {
            tree.node(id)?.as_column()?;
            Some((
                id,
                stokesforge_app_state::state::column_letter_name(tree, id),
            ))
        })
        .collect()
}

/// The « Text from » setting of a legend (#499): the header row, the custom
/// template and, for a row series, the column read on that row.
fn legend_text_editor(
    form: &mut Form<'_>,
    text: &mut stokesforge_plot::LegendText,
    row_columns: &[(NodeId, String)],
) -> bool {
    use stokesforge_plot::LegendTextFrom;
    let mut options: Vec<ChoiceOption<LegendTextFrom>> = LegendTextFrom::CHOICES
        .iter()
        .map(|from| ChoiceOption::new(from.clone(), legend_text_from_label(from)))
        .collect();
    // A choice written by a newer version stays visible, and selected.
    if let LegendTextFrom::Unknown(_) = text.from {
        options.push(ChoiceOption::new(
            text.from.clone(),
            legend_text_from_label(&text.from),
        ));
    }
    let previous = text.from.clone();
    let mut commit = form.row(tr!("plot-legend-text-from"), |ui| {
        choice(ui, "plot_legend_text_from", &mut text.from, &options)
    });
    if commit && text.from == LegendTextFrom::Custom && previous != LegendTextFrom::Custom {
        // « Custom… » starts from the Typst equivalent of the previous choice
        // (never over what was typed).
        text.from = previous;
        text.choose_custom();
    }
    if text.from == LegendTextFrom::Custom {
        let help_hidden = formula_help_hidden_in_body(form.ui().ctx());
        if let Some(template) =
            legend_template_field(form, "plot_legend_template", &text.template, help_hidden)
        {
            text.template = template;
            commit = true;
        }
    }
    if !row_columns.is_empty() {
        #[derive(Clone, Copy, PartialEq)]
        enum RowText {
            Number,
            Column,
        }
        let mut mode = if text.row_column.is_some() {
            RowText::Column
        } else {
            RowText::Number
        };
        let changed = form.row(tr!("plot-legend-row-text"), |ui| {
            choice(
                ui,
                "plot_legend_row_text",
                &mut mode,
                &[
                    ChoiceOption::new(RowText::Number, tr!("plot-legend-row-number")),
                    ChoiceOption::new(RowText::Column, tr!("plot-legend-row-column-value")),
                ],
            )
        });
        if changed {
            text.row_column = match mode {
                RowText::Number => None,
                RowText::Column => text.row_column.or(row_columns.first().map(|(id, _)| *id)),
            };
            commit = true;
        }
        if let Some(chosen) = text.row_column.as_mut() {
            let selected = row_columns
                .iter()
                .find(|(id, _)| id == chosen)
                .map_or_else(String::new, |(_, name)| name.clone());
            commit |= form.row(tr!("plot-legend-row-column"), |ui| {
                let mut picked = false;
                stokesforge_widgets::form::drop_list(
                    ui,
                    egui::ComboBox::from_id_salt("plot_legend_row_column").selected_text(selected),
                    |ui| {
                        for (id, name) in row_columns {
                            let row = stokesforge_widgets::menu_sections::value_entry(
                                ui, chosen, *id, name,
                            );
                            picked |= row.clicked();
                        }
                    },
                );
                picked
            });
        }
    }
    commit
}
