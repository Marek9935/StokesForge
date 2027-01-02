//! `pyst.set_graph` (#331, batch 2, S4): settings of an existing graph through
//! the Graph Properties keys, in a single undoable write.
use crate::common;
use std::path::Path;
use std::sync::Arc;

use stokesforge_core::{Column, NodeId, NodeKind, Project};
use stokesforge_plot::{AxisScale, LegendPosition, PlotSpec};
use stokesforge_script::ScriptOutcome;
use stokesforge_session::{Session, SessionHandle};

struct Bench {
    engine: Arc<common::HostEngine>,
    session: SessionHandle,
    _actor: Session,
}

fn bench(_python: &Path) -> Bench {
    let mut project = Project::new("Graph").unwrap();
    project.add_workbook(project.root(), Some("Book1")).unwrap();
    let sheet = project.resolve_path("[Book1]Sheet1").unwrap();
    project
        .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
        .unwrap();
    project
        .add_column(sheet, None, Some("B"), Column::from_f64(&[4.0, 5.0, 6.0]))
        .unwrap();
    // Far above B: a curve that goes beyond the ranges written for it (#529).
    project
        .add_column(
            sheet,
            None,
            Some("T"),
            Column::from_f64(&[40.0, 50.0, 60.0]),
        )
        .unwrap();
    let actor = Session::spawn(project, None).unwrap();
    let session = actor.handle();
    let engine = Arc::new(common::host_engine(session.clone()));
    Bench {
        engine,
        session,
        _actor: actor,
    }
}

fn run(bench: &Bench, source: &str) -> ScriptOutcome {
    let outcome = bench.engine.run(source).unwrap();
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    outcome
}

/// Creates the graph `g` (a plot of B against A) in a separate script.
const GRAPH: &str = "a = pyst.resolve('[Book1]Sheet1!A')\nb = pyst.resolve('[Book1]Sheet1!B')\ng = pyst.plot(b, a, name='G')\n";

fn graph_spec(bench: &Bench) -> PlotSpec {
    let snapshot = bench.session.snapshot().unwrap();
    let id: NodeId = snapshot.tree.resolve("[G]").unwrap();
    match snapshot.tree.node(id).unwrap().kind() {
        NodeKind::Graph { spec, .. } => spec.clone(),
        other => panic!("{other:?}"),
    }
}

fn refused(bench: &Bench, body: &str) -> String {
    let source = format!(
        "g = pyst.resolve('[G]')\ntry:\n    {body}\nexcept pyst.InvalidValueError as error:\n    caught = str(error)\nelse:\n    raise AssertionError('no InvalidValueError')\nprint(caught)"
    );
    run(bench, &source).stdout.trim().to_owned()
}

/// #550: `text_color` and `axes_color` write only the graph-level fields, a
/// part with its own colour keeps it. Witness: writing the local fields too
/// overwrites the left axis title.
#[test]
fn set_graph_text_and_axes_colors_are_graph_level_only() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, y_title='Y')",
    );
    let mut own = graph_spec(&b);
    own.panels.get_mut(0).unwrap().left.title_color = "#FF0000".to_owned();
    let id = b.session.snapshot().unwrap().tree.resolve("[G]").unwrap();
    b.session
        .execute(stokesforge_commands::Command::SetPlotSpec {
            graph: id,
            spec: own,
        })
        .unwrap();
    run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, text_color='#123456', axes_color='#654321')",
    );
    let spec = graph_spec(&b);
    assert_eq!(spec.text_color, "#123456");
    assert_eq!(spec.axes_color, "#654321");
    assert_eq!(spec.panels[0].left.title_color, "#FF0000");
    assert_eq!(spec.panels[0].bottom.title_color, "");
    assert_eq!(spec.panels[0].bottom.tick_color, "");
    assert_eq!(spec.title_color, "");
}

#[test]
fn set_graph_sets_the_graph_and_the_panel() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, title='T', title_visible=True, stale_warning=False, decimal_comma=True,\n\
             background='#102030', title_color='#FF0000', panel_title='P',\n\
             x_title='Time (s)', y_title='Signal (V)',\n\
             x_scale='log', y_scale='linear', x_from=1, x_to=100,\n\
             y_from=10, y_to=0, x_grid=False, y_grid=True, y_inverted=True,\n\
             x_visible=True, y_visible=True,\n\
             legend_visible=False, legend_position='bottom_left')",
    );
    let spec = graph_spec(&b);
    assert_eq!(spec.title, "T");
    assert!(spec.title_visible);
    assert!(!spec.stale_warning);
    assert!(spec.decimal_comma);
    assert_eq!(spec.background, "#102030");
    assert_eq!(spec.title_color, "#FF0000");
    let panel = &spec.panels[0];
    assert_eq!(panel.title, "P");
    assert_eq!(panel.bottom.label, "Time (s)");
    assert_eq!(panel.left.label, "Signal (V)");
    assert_eq!(panel.bottom.scale, AxisScale::Log);
    assert_eq!(panel.left.scale, AxisScale::Linear);
    assert!(!panel.bottom.auto_range);
    assert_eq!(
        (panel.bottom.range_min, panel.bottom.range_max),
        (Some(1.0), Some(100.0))
    );
    assert_eq!(
        (panel.left.range_min, panel.left.range_max),
        (Some(10.0), Some(0.0))
    );
    assert!(!panel.bottom.grid);
    assert!(panel.left.grid);
    assert!(panel.left.inverted);
    assert!(!panel.legend.visible);
    assert_eq!(panel.legend.position, LegendPosition::BottomLeft);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), legend_position='top_left')",
    );
    assert_eq!(
        graph_spec(&b).panels[0].legend.position,
        LegendPosition::TopLeft
    );
}

/// #775: a legend key given with `axis='right'` goes to the plot's legend, and
/// `legend_curves` sets « List curves of ». Witness: `legend_curves` not
/// applied.
#[test]
fn set_graph_legend_keys_go_to_the_plot_legend() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let mut spec = graph_spec(&b);
    let axis = stokesforge_plot::PanelSpec::overlay_on(
        &spec.panels[0],
        stokesforge_plot::OverlaySpec::new(false, true),
    );
    let mut panels = spec.panels.to_vec();
    panels.push(axis);
    spec = spec.with_panels(stokesforge_plot::Panels::new(panels));
    store(&b, spec);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), axis='right', legend_position='bottom_left',\n\
             legend_curves='figure')",
    );
    let spec = graph_spec(&b);
    assert_eq!(spec.panels[0].legend.position, LegendPosition::BottomLeft);
    assert!(spec.panels[0].legend.whole_figure);
    assert_eq!(spec.panels[1].legend.position, LegendPosition::default());
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), legend_curves='plot')",
    );
    assert!(graph_spec(&b).figure_legend().is_none());
    let message = refused(&b, "pyst.set_graph(g, legend_curves='all')");
    assert!(message.contains("legend_curves"), "{message}");
}

/// #507: the legend box keys set the spec (lengths in points) and the bounds
/// refuse what the model could not draw, leaving the graph untouched.
/// Witness: a key not applied, or a bound that lets a zero column through.
#[test]
fn set_graph_sets_the_legend_box_and_refuses_out_of_range_values() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), legend_frame=False, legend_frame_color='#112233',\n\
             legend_frame_width=2.5, legend_background='#ffee0080', legend_columns=3,\n\
             legend_row_gap=7, legend_column_gap=20.5, legend_swatch_length=41)",
    );
    let legend = &graph_spec(&b).panels[0].legend;
    assert!(!legend.frame);
    assert_eq!(legend.frame_color, "#112233");
    assert_eq!(legend.frame_width, Some(2.5));
    assert_eq!(legend.background, "#ffee0080");
    assert_eq!(legend.columns, 3);
    assert_eq!(legend.row_gap, Some(7.0));
    assert_eq!(legend.column_gap, Some(20.5));
    assert_eq!(legend.swatch_length, Some(41.0));
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), legend_frame_color='', legend_background='')",
    );
    let legend = &graph_spec(&b).panels[0].legend;
    assert!(legend.frame_color.is_empty() && legend.background.is_empty());

    let before = graph_spec(&b);
    for body in [
        "pyst.set_graph(g, legend_columns=0)",
        "pyst.set_graph(g, legend_columns=-2)",
        "pyst.set_graph(g, legend_columns=2.5)",
        "pyst.set_graph(g, legend_row_gap=-1)",
        "pyst.set_graph(g, legend_column_gap=float('nan'))",
        "pyst.set_graph(g, legend_column_gap=float('inf'))",
        "pyst.set_graph(g, legend_swatch_length=1)",
        "pyst.set_graph(g, legend_frame_width=0)",
        "pyst.set_graph(g, legend_frame='yes')",
        "pyst.set_graph(g, legend_background='red')",
    ] {
        refused(&b, body);
    }
    assert_eq!(graph_spec(&b), before);
}

/// #545: `text_font` and `text_scale` (percent) set the graph defaults in one
/// history entry, `None` and `''` clear them, a scale outside 25 to 400 and a
/// non-number are refused without any write, and the scale does not touch a
/// font size set by hand (it is a graph setting only).
#[test]
fn set_graph_sets_the_graph_font_and_text_scale() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), text_font='Libertinus Sans', text_scale=150)",
    );
    let spec = graph_spec(&b);
    assert_eq!(spec.text_font, "Libertinus Sans");
    assert_eq!(spec.text_scale, Some(1.5));
    assert_eq!(spec.graph_text().size(None, 24.0), 36.0);
    // A hand-set title size stays what it is: the call wrote only the graph.
    assert_eq!(spec.title_font.size, None);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), text_font='', text_scale=None)",
    );
    let spec = graph_spec(&b);
    assert_eq!((spec.text_font.as_str(), spec.text_scale), ("", None));
    let before = graph_spec(&b);
    for body in [
        "pyst.set_graph(g, text_scale=24)",
        "pyst.set_graph(g, text_scale=401)",
        "pyst.set_graph(g, text_scale=-100)",
        "pyst.set_graph(g, text_scale=float('nan'))",
        "pyst.set_graph(g, text_scale='big')",
        "pyst.set_graph(g, text_font=3)",
    ] {
        refused(&b, body);
    }
    assert_eq!(graph_spec(&b), before);
    // The unknown-key message lists the new keys.
    assert!(refused(&b, "pyst.set_graph(g, text_size=3)").contains("text_scale"));
}

#[test]
fn set_graph_leaves_absent_keys_alone_and_targets_the_right_axis() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), title='T', x_title='X')",
    );
    let before = graph_spec(&b);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), axis='right', y_title='Right', y_scale='log')",
    );
    let after = graph_spec(&b);
    assert_eq!(after.title, "T");
    assert_eq!(after.panels[0].bottom.label, "X");
    assert_eq!(after.panels[1].left.label, "Right");
    assert_eq!(after.panels[1].left.scale, AxisScale::Log);
    assert_eq!(after.panels[0].left, before.panels[0].left);
}

/// #665: `x_reference_lines` / `y_reference_lines` replace the list of the axis
/// (Y follows `axis`), `[]` clears it, and the write is one undoable entry.
/// Witness: `y_reference_lines` written on the left axis whatever `axis`.
#[test]
fn set_graph_sets_the_reference_lines_of_the_axis_asked_for() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let values = |axis: &stokesforge_plot::AxisSpec| {
        axis.reference_lines
            .iter()
            .map(|line| line.value)
            .collect::<Vec<_>>()
    };
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), axis='right', y_reference_lines=[0])",
    );
    let spec = graph_spec(&b);
    let panel = &spec.panels[0];
    assert_eq!(values(&spec.panels[1].left), vec![0.0]);
    assert!(panel.left.reference_lines.is_empty());
    assert!(panel.bottom.reference_lines.is_empty());
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_reference_lines=[1.5, -2], y_reference_lines=[10])",
    );
    let spec = graph_spec(&b);
    let panel = &spec.panels[0];
    assert_eq!(values(&panel.bottom), vec![1.5, -2.0]);
    assert_eq!(values(&panel.left), vec![10.0]);
    assert_eq!(
        values(&spec.panels[1].left),
        vec![0.0],
        "the other side keeps its list"
    );
    // A list replaces; an empty one clears.
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_reference_lines=[3])",
    );
    assert_eq!(values(&graph_spec(&b).panels[0].bottom), vec![3.0]);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_reference_lines=[], y_reference_lines=[])",
    );
    let panel = &graph_spec(&b).panels[0];
    assert!(panel.bottom.reference_lines.is_empty() && panel.left.reference_lines.is_empty());
    let after_clear = graph_spec(&b);
    // One undoable entry per call.
    run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, x_reference_lines=[7], y_reference_lines=[8])\n\
         assert pyst.undo() is True\n",
    );
    assert_eq!(graph_spec(&b), after_clear);
}

/// #686: an item is a number or a dict with a colour and a dash, mixed in one
/// list. Witness: the dict's style not written.
#[test]
fn set_graph_takes_a_colour_and_a_dash_per_reference_line() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_reference_lines=[1, \
         {'value': 2, 'color': '#cc0000', 'line_style': 'dash'}, \
         {'value': 3, 'line_style': 'dot'}])",
    );
    let lines: Vec<(f64, String, stokesforge_plot::LineStyle)> = graph_spec(&b).panels[0]
        .bottom
        .reference_lines
        .iter()
        .map(|line| (line.value, line.color.clone(), line.style))
        .collect();
    use stokesforge_plot::LineStyle::{Dash, Dot, Solid};
    assert_eq!(
        lines,
        vec![
            (1.0, String::new(), Solid),
            (2.0, "#cc0000".to_string(), Dash),
            (3.0, String::new(), Dot),
        ]
    );
}

/// #689: `x_tick_label_digits` / `y_tick_label_digits` write the axis field
/// (Y follows `axis`), in one undoable entry. Witness: Y written on the left
/// axis whatever `axis`. The bad values are in the refusal test below.
#[test]
fn set_graph_sets_the_tick_label_digits_of_the_axis_asked_for() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), axis='right', y_tick_label_digits=4)",
    );
    let spec = graph_spec(&b);
    assert_eq!(spec.panels[1].left.tick_label_digits, 4);
    assert_eq!(spec.panels[0].left.tick_label_digits, 2);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_tick_label_digits=10)",
    );
    assert_eq!(graph_spec(&b).panels[0].bottom.tick_label_digits, 10);
    run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, x_tick_label_digits=3)\n\
         assert pyst.undo() is True\n",
    );
    assert_eq!(graph_spec(&b).panels[0].bottom.tick_label_digits, 10);
}

/// #689: `x_tick_label_notation` / `y_tick_label_notation` write the axis
/// field (Y follows `axis`); "engineering" is applied, "sci" is refused and
/// changes nothing. Witness: Y written on the left axis whatever `axis`, and a
/// refused name falling back to Automatic.
#[test]
fn set_graph_sets_the_tick_label_notation_of_the_axis_asked_for() {
    use stokesforge_plot::TickNotation;
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), axis='right', y_tick_label_notation='engineering')",
    );
    let spec = graph_spec(&b);
    assert_eq!(
        spec.panels[1].left.tick_label_notation,
        TickNotation::Engineering
    );
    assert_eq!(
        spec.panels[0].left.tick_label_notation,
        TickNotation::Automatic
    );
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_tick_label_notation='scientific')",
    );
    assert_eq!(
        graph_spec(&b).panels[0].bottom.tick_label_notation,
        TickNotation::Scientific
    );
}

/// #676: `x_tick_label_factor` / `y_tick_label_factor` write
/// the axis fields (Y follows `axis`), the ranges and the reference lines stay
/// data values, and the write is one undoable entry. Witness: the factor
/// applied to `x_from` (the range would be stored times 100) or Y written on
/// the left axis whatever `axis`.
#[test]
fn set_graph_sets_the_tick_label_factor_of_the_axis_asked_for() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), axis='right', y_tick_label_factor=100)",
    );
    let spec = graph_spec(&b);
    assert_eq!(spec.panels[1].left.tick_label_factor, 100.0);
    assert_eq!(spec.panels[0].left.tick_label_factor, 1.0);
    let before = graph_spec(&b);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_tick_label_factor=2.54, \
         x_from=0.25, x_to=0.75, x_reference_lines=[0.5])",
    );
    let panel = graph_spec(&b).panels[0].clone();
    assert_eq!(panel.bottom.tick_label_factor, 2.54);
    assert_eq!(
        (panel.bottom.range_min, panel.bottom.range_max),
        (Some(0.25), Some(0.75)),
        "ranges stay data values"
    );
    assert_eq!(panel.bottom.reference_lines[0].value, 0.5);
    // The factor is kept on a scale that ignores it.
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_scale='log', x_from=1, x_to=10)",
    );
    assert_eq!(graph_spec(&b).panels[0].bottom.tick_label_factor, 2.54);
    // One undoable entry per call.
    run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, x_tick_label_factor=5)\n\
         assert pyst.undo() is True\n",
    );
    assert_eq!(graph_spec(&b).panels[0].bottom.tick_label_factor, 2.54);
    drop(before);
}

/// #657: `x_top_unit` and `x_top_title` write the top axis of the layer (the
/// unit turns the top mirror on), "same" clears the unit, an unknown name is
/// refused with nothing changed, and one call is one undoable entry. Witness:
/// the unit written on the bottom axis, or the mirror left off.
#[test]
fn set_graph_sets_the_derived_unit_of_the_top_axis() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_top_unit='nm_to_wavenumber', \
         x_top_title='Wavenumber / cm-1')",
    );
    let panel = graph_spec(&b).panels[0].clone();
    assert_eq!(
        panel.top.derived,
        Some(stokesforge_plot::AxisDerivation::NmToWavenumber)
    );
    assert!(panel.top.mirror);
    assert_eq!(panel.top.label, "Wavenumber / cm-1");
    assert_eq!(panel.bottom.derived, None);
    let before = graph_spec(&b);
    run(
        &b,
        "import pyst\n\
         try:\n    pyst.set_graph(pyst.resolve('[G]'), x_top_unit='furlongs')\n\
         except pyst.InvalidValueError:\n    pass\n\
         else:\n    raise AssertionError('accepted')\n",
    );
    assert_eq!(graph_spec(&b), before);
    run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, x_top_unit='same')\n\
         assert pyst.undo() is True\n",
    );
    assert_eq!(
        graph_spec(&b).panels[0].top.derived,
        Some(stokesforge_plot::AxisDerivation::NmToWavenumber)
    );
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), x_top_unit='same')");
    assert_eq!(graph_spec(&b).panels[0].top.derived, None);
}

/// #657: `x_top_unit` is refused, with nothing changed, when the bottom scale
/// is neither linear nor log. Witness: the scale check removed.
#[test]
fn set_graph_refuses_a_derived_unit_over_another_bottom_scale() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_scale='reciprocal')",
    );
    let before = graph_spec(&b);
    let message = refused(&b, "pyst.set_graph(g, x_top_unit='nm_to_ev')");
    assert!(message.contains("x_top_unit"), "{message}");
    assert_eq!(graph_spec(&b), before);
}

/// #657: `x_top_unit` is refused, with nothing changed, when an overlaid layer
/// of the cell holds the top side. Witness: the cell check removed.
#[test]
fn set_graph_refuses_a_derived_unit_under_an_overlay_top_axis() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let mut spec = graph_spec(&b);
    let base = spec.panels[0].clone();
    let overlay = stokesforge_plot::PanelSpec::overlay_on(
        &base,
        stokesforge_plot::OverlaySpec::new(true, false),
    );
    let mut panels = spec.panels.to_vec();
    panels.push(overlay);
    spec = spec.with_panels(stokesforge_plot::Panels::new(panels));
    store(&b, spec);
    let before = graph_spec(&b);
    let message = refused(&b, "pyst.set_graph(g, x_top_unit='nm_to_wavenumber')");
    assert!(message.contains("top"), "{message}");
    assert_eq!(graph_spec(&b), before);
}

/// #656: `ln`, `log2` and `log10` (the same scale as `log`) are accepted, in
/// `set_graph`; a range outside the domain of the scale is refused.
/// Witness: the domain check of `update_axis` left on `Log` alone.
#[test]
fn set_graph_accepts_the_ln_log2_and_log10_scales() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    for (name, expected) in [
        ("ln", AxisScale::Ln),
        ("log2", AxisScale::Log2),
        ("log10", AxisScale::Log),
        ("log", AxisScale::Log),
        ("linear", AxisScale::Linear),
        ("reciprocal", AxisScale::Reciprocal),
        ("offset_reciprocal", AxisScale::OffsetReciprocal),
        ("probability", AxisScale::Probability),
        ("probit", AxisScale::Probit),
        ("logit", AxisScale::Logit),
    ] {
        run(
            &b,
            &format!("pyst.set_graph(pyst.resolve('[G]'), x_scale='{name}', y_scale='{name}')"),
        );
        let spec = graph_spec(&b);
        assert_eq!(spec.panels[0].bottom.scale, expected, "{name}");
        assert_eq!(spec.panels[0].left.scale, expected, "{name}");
    }
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_scale='ln', x_from=0.5, x_to=50)",
    );
    assert_eq!(graph_spec(&b).panels[0].bottom.scale, AxisScale::Ln);
}

/// #656: the offset of an Offset Reciprocal axis is accepted, in `set_graph`
/// and in `plot`, and ranges on one side of the pole or inside (0, 1) pass.
#[test]
fn set_graph_accepts_the_offset_and_ranges_inside_the_domain() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_scale='offset_reciprocal', \
         x_scale_offset=300.5, x_from=-100, x_to=50)",
    );
    let axis = graph_spec(&b).panels[0].bottom.clone();
    assert_eq!(axis.scale, AxisScale::OffsetReciprocal);
    assert_eq!(axis.scale_offset, 300.5);
    assert_eq!((axis.range_min, axis.range_max), (Some(-100.0), Some(50.0)));
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), y_scale='probability', y_from=0.01, y_to=0.99)",
    );
    let axis = graph_spec(&b).panels[0].left.clone();
    assert_eq!(axis.scale, AxisScale::Probability);
    assert_eq!((axis.range_min, axis.range_max), (Some(0.01), Some(0.99)));
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_scale='reciprocal', x_from=1, x_to=10)",
    );
    assert_eq!(graph_spec(&b).panels[0].bottom.scale, AxisScale::Reciprocal);
}

/// #656: a scale picked over a frozen range it cannot show puts the axis back
/// to Auto, as Graph Properties does; a range given in the same call that it
/// cannot show stays refused (see the refusal list below).
/// Witness: `update_axis` without that fallback.
#[test]
fn a_scale_over_an_impossible_frozen_range_goes_back_to_auto() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_from=-5, x_to=50)",
    );
    assert!(!graph_spec(&b).panels[0].bottom.auto_range);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_scale='probability')",
    );
    let axis = graph_spec(&b).panels[0].bottom.clone();
    assert_eq!(axis.scale, AxisScale::Probability);
    assert!(axis.auto_range);
}

#[test]
fn set_graph_is_a_single_undoable_write() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let before = graph_spec(&b);
    // `undo` in the same script: everything `set_graph` set comes back at once.
    run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, title='T', x_title='X', y_scale='log', legend_visible=False)\n\
         assert pyst.undo() is True\n",
    );
    assert_eq!(graph_spec(&b), before);
    // And through a Ctrl+Z of the interface after the run: a single entry.
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), title='T', x_title='X', y_scale='log')",
    );
    assert_eq!(graph_spec(&b).title, "T");
    let snapshot = b.session.snapshot().unwrap();
    assert!(snapshot.history.can_undo);
    b.session.undo().unwrap();
    assert_eq!(graph_spec(&b), before);
}

#[test]
fn set_graph_with_no_effect_writes_nothing() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let history = b.session.snapshot().unwrap().history;
    run(
        &b,
        "g = pyst.resolve('[G]')\npyst.set_graph(g)\npyst.set_graph(g, legend_visible=True)",
    );
    assert_eq!(b.session.snapshot().unwrap().history, history);
}

#[test]
fn set_graph_refuses_without_writing_anything() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let before = graph_spec(&b);
    let history = b.session.snapshot().unwrap().history;
    // The axis unit setting is gone (#506): it is an unknown key now.
    let gone = refused(&b, "pyst.set_graph(g, x_unit='s')");
    assert!(gone.contains("unknown graph option: x_unit"), "{gone}");
    let unknown = refused(&b, "pyst.set_graph(g, title='ok', titel='x')");
    assert!(unknown.contains("unknown graph option: titel"), "{unknown}");
    for body in [
        "pyst.set_graph(g, title=3)",
        "pyst.set_graph(g, x_scale='sqrt')",
        "pyst.set_graph(g, x_from=1)",
        "pyst.set_graph(g, x_from=2, x_to=2)",
        "pyst.set_graph(g, x_from=float('nan'), x_to=3)",
        "pyst.set_graph(g, x_scale='log', x_from=-1, x_to=5)",
        "pyst.set_graph(g, x_scale='ln', x_from=-1, x_to=5)",
        "pyst.set_graph(g, x_scale='log2', x_from=0, x_to=5)",
        "pyst.set_graph(g, x_scale='LN')",
        "pyst.set_graph(g, x_scale='reciprocal', x_from=-1, x_to=5)",
        "pyst.set_graph(g, x_scale='reciprocal', x_from=0, x_to=5)",
        "pyst.set_graph(g, x_scale='offset_reciprocal', x_from=-300, x_to=5)",
        "pyst.set_graph(g, x_scale='probability', x_from=0, x_to=0.5)",
        "pyst.set_graph(g, x_scale='logit', x_from=0.1, x_to=1)",
        "pyst.set_graph(g, x_scale='probit', x_from=-1, x_to=0.5)",
        "pyst.set_graph(g, x_scale_offset=float('nan'))",
        "pyst.set_graph(g, x_scale_offset=float('inf'))",
        "pyst.set_graph(g, x_scale_offset='hot')",
        "pyst.set_graph(g, x_scale='offset_reciprocal', x_scale_offset=300, x_from=-310, x_to=5)",
        "pyst.set_graph(g, x_from=1, x_to=5, x_auto_range=True)",
        "pyst.set_graph(g, x_reference_lines=0)",
        "pyst.set_graph(g, y_reference_lines='0')",
        "pyst.set_graph(g, y_reference_lines=[0, 'a'])",
        "pyst.set_graph(g, y_reference_lines=[True])",
        "pyst.set_graph(g, x_reference_lines=[float('nan')])",
        "pyst.set_graph(g, x_reference_lines=[float('inf')])",
        "pyst.set_graph(g, x_reference_lines=[{'color': '#000000'}])",
        "pyst.set_graph(g, x_reference_lines=[{'value': 1, 'color': 'red'}])",
        "pyst.set_graph(g, x_reference_lines=[{'value': 1, 'line_style': 'none'}])",
        "pyst.set_graph(g, x_reference_lines=[{'value': 1, 'line_style': 'dash_dot'}])",
        "pyst.set_graph(g, x_reference_lines=[{'value': 1, 'width': 2}])",
        "pyst.set_graph(g, x_tick_label_notation='sci')",
        "pyst.set_graph(g, y_tick_label_notation='Scientific')",
        "pyst.set_graph(g, y_tick_label_notation=3)",
        "pyst.set_graph(g, x_tick_label_notation=True)",
        "pyst.set_graph(g, x_tick_label_digits=0)",
        "pyst.set_graph(g, x_tick_label_digits=11)",
        "pyst.set_graph(g, y_tick_label_digits=2.5)",
        "pyst.set_graph(g, y_tick_label_digits='x')",
        "pyst.set_graph(g, y_tick_label_digits=True)",
        "pyst.set_graph(g, x_tick_label_factor=0)",
        "pyst.set_graph(g, x_tick_label_factor=-2)",
        "pyst.set_graph(g, y_tick_label_factor='100')",
        "pyst.set_graph(g, y_tick_label_factor=float('nan'))",
        "pyst.set_graph(g, x_tick_label_factor=float('inf'))",
        "pyst.set_graph(g, legend_visible='yes')",
        "pyst.set_graph(g, legend_position='middle')",
        "pyst.set_graph(g, background='red')",
        "pyst.set_graph(g, axis='top')",
        "pyst.set_graph(g, panel=(3, 3), title='x')",
        "pyst.set_graph(pyst.resolve('[Book1]Sheet1!A'), title='x')",
    ] {
        refused(&b, body);
    }
    assert_eq!(graph_spec(&b), before);
    assert_eq!(b.session.snapshot().unwrap().history, history);
}

/// #529: a graph made by `pyst.plot` has its automatic ranges written once
/// (default margins: 0 / 0 / 1 / 5 %), and `x_auto_range=True` computes the
/// range again once and writes it; the axis does not track the data after it.
#[test]
fn plot_and_x_auto_range_write_the_computed_range_once() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let panel = graph_spec(&b).panels[0].clone();
    assert!(
        !panel.bottom.auto_range && !panel.left.auto_range,
        "frozen at creation"
    );
    assert_eq!(
        (panel.bottom.range_min, panel.bottom.range_max),
        (Some(1.0), Some(3.0))
    );
    let (low, high) = (panel.left.range_min.unwrap(), panel.left.range_max.unwrap());
    // 4..6 with 1 % below and 5 % above.
    assert!(
        (low - 3.98).abs() < 1e-9 && (high - 6.1).abs() < 1e-9,
        "{low} {high}"
    );
    assert!(panel.right.auto_range, "no data on the right axis");

    run(&b, "pyst.set_graph(pyst.resolve('[G]'), x_from=1, x_to=2)");
    assert_eq!(graph_spec(&b).panels[0].bottom.range_max, Some(2.0));
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), x_auto_range=True)");
    let bottom = graph_spec(&b).panels[0].bottom.clone();
    assert!(!bottom.auto_range, "computed once, not tracking");
    assert_eq!((bottom.range_min, bottom.range_max), (Some(1.0), Some(3.0)));
}

#[test]
fn each_key_announced_by_the_error_is_really_accepted() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let message = refused(&b, "pyst.set_graph(g, nope=1)");
    let list = message
        .split("(accepted: ")
        .nth(1)
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{message}"));
    let keys: Vec<&str> = list.split(", ").collect();
    assert!(keys.len() >= 20, "{keys:?}");
    for key in keys {
        // An object of a type that no key accepts: the refusal concerns the
        // value, never "unknown graph option".
        let source = format!(
            "g = pyst.resolve('[G]')\ntry:\n    pyst.set_graph(g, {key}=object())\nexcept pyst.InvalidValueError as error:\n    print(str(error))"
        );
        let out = run(&b, &source).stdout;
        assert!(
            !out.is_empty() && !out.contains("unknown graph option"),
            "{key}: {out}"
        );
    }
}

/// #344: the direction is read from the order of the bounds. `x_inverted=True`
/// on increasing bounds swaps them; `x_from > x_to` gives an inverted axis;
/// the `pyst` keys themselves do not change.
#[test]
fn set_graph_orients_the_axes_from_the_order_of_the_bounds() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), x_from=1, x_to=5, y_from=7, y_to=2)",
    );
    let panel = &graph_spec(&b).panels[0];
    assert!(!panel.bottom.inverted);
    assert!(panel.left.inverted, "y_from=7 > y_to=2: inverted axis");
    assert_eq!(
        (panel.left.range_min, panel.left.range_max),
        (Some(7.0), Some(2.0))
    );
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), x_inverted=True)");
    let panel = &graph_spec(&b).panels[0];
    assert!(panel.bottom.inverted);
    assert_eq!(
        (panel.bottom.range_min, panel.bottom.range_max),
        (Some(5.0), Some(1.0)),
        "(1, 5) becomes (5, 1)"
    );
}

// --- Sizes (#399) ----------------------------------------------------------------------

const CM: f64 = 72.0 / 2.54;

fn layout_of(spec: &PlotSpec) -> stokesforge_render::pipeline::FigureLayout {
    stokesforge_render_svg::figure_layout(
        spec,
        &stokesforge_render_svg::SvgTextMeasurer::default(),
        &stokesforge_render_svg::FontChoice::default(),
    )
    .expect("layout")
}

/// Stores `spec` as the graph `[G]` without going through a script.
fn store(bench: &Bench, spec: PlotSpec) {
    let id = bench
        .session
        .snapshot()
        .unwrap()
        .tree
        .resolve("[G]")
        .unwrap();
    bench
        .session
        .execute(stokesforge_commands::Command::SetPlotSpec { graph: id, spec })
        .unwrap();
}

/// The graph `[G]` laid out on a grid of one row and two columns.
fn grid_1x2(python: &Path) -> Bench {
    let b = bench(python);
    run(&b, GRAPH);
    let mut spec = graph_spec(&b);
    stokesforge_core::compose::insert_cell(
        &mut spec,
        0,
        stokesforge_core::compose::CellSide::Right,
    )
    .expect("a second column");
    store(&b, spec);
    b
}

/// The graph `[G]` as an old file stores it: no plot area, a title.
fn legacy_graph(python: &Path) -> Bench {
    let b = bench(python);
    run(&b, GRAPH);
    let mut spec = graph_spec(&b);
    spec.title = "Old".to_owned();
    spec.frame_widths.clear();
    spec.frame_heights.clear();
    store(&b, spec);
    b
}

fn history_len(bench: &Bench) -> usize {
    // The history keeps no counter: undo to the bottom, then redo it all.
    let mut depth = 0;
    while bench.session.snapshot().unwrap().history.can_undo {
        bench.session.undo().unwrap();
        depth += 1;
    }
    for _ in 0..depth {
        bench.session.redo().unwrap();
    }
    depth
}

fn near(value: f64, expected: f64) {
    assert!((value - expected).abs() < 1e-9, "{value} != {expected}");
}

#[test]
fn the_size_keys_set_the_plot_area_of_the_column_and_the_row_of_the_panel() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    let before = graph_spec(&b);
    assert_eq!(before.frame_widths.len(), 2);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), panel=(0, 1), plot_width=6, plot_height=4)",
    );
    let after = graph_spec(&b);
    near(after.frame_widths[1], 6.0 * CM);
    near(after.frame_widths[0], before.frame_widths[0]);
    near(after.frame_heights[0], 4.0 * CM);
}

#[test]
fn the_unit_keyword_converts_and_defaults_to_centimetres() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    for call in [
        "plot_width=72, unit='pt'",
        "plot_width=1, unit='in'",
        "plot_width=25.4, unit='mm'",
        "plot_width=2.54",
    ] {
        // Move away from 72 pt first so that each call really writes.
        run(
            &b,
            "pyst.set_graph(pyst.resolve('[G]'), plot_width=10, unit='cm')",
        );
        run(&b, &format!("pyst.set_graph(pyst.resolve('[G]'), {call})"));
        near(graph_spec(&b).frame_widths[0], 72.0);
    }
}

#[test]
fn graph_size_reads_in_the_unit_asked_for() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let history = history_len(&b);
    let out = run(
        &b,
        "g = pyst.resolve('[G]')\n\
         pyst.set_graph(g, plot_width=6, plot_height=4)\n\
         s = pyst.graph_size(g, unit='mm')\n\
         print(repr(s['plot_widths'][0]), repr(s['plot_heights'][0]), repr(s['width']), repr(s['height']))\n",
    );
    let numbers: Vec<f64> = out
        .stdout
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    near(numbers[0], 60.0);
    near(numbers[1], 40.0);
    let size = layout_of(&graph_spec(&b)).size;
    near(numbers[2], f64::from(size.0) * 25.4 / 72.0);
    near(numbers[3], f64::from(size.1) * 25.4 / 72.0);
    assert_eq!(history_len(&b), history + 1);
}

#[test]
fn a_size_key_on_a_legacy_graph_fixes_the_drawn_plot_areas_in_one_entry() {
    let python = python_or_skip!();
    let b = legacy_graph(&python);
    let drawn = layout_of(&graph_spec(&b));
    assert!(!drawn.is_explicit());
    let history = history_len(&b);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), plot_height=5)");
    let spec = graph_spec(&b);
    assert_eq!(spec.frame_widths, drawn.frame_widths);
    assert_eq!(spec.frame_heights.len(), 1);
    near(spec.frame_heights[0], 5.0 * CM);
    assert_eq!(history_len(&b), history + 1);
    b.session.undo().unwrap();
    let undone = graph_spec(&b);
    assert!(undone.frame_widths.is_empty() && undone.frame_heights.is_empty());
}

#[test]
fn a_size_call_that_changes_nothing_leaves_a_legacy_graph_legacy() {
    let python = python_or_skip!();
    let b = legacy_graph(&python);
    let history = b.session.snapshot().unwrap().history;
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), fixed_size=False, plot_left=None)",
    );
    assert_eq!(b.session.snapshot().unwrap().history, history);
    assert!(graph_spec(&b).frame_widths.is_empty());
}

#[test]
fn size_keys_and_other_keys_share_a_single_entry() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let before = graph_spec(&b);
    let history = history_len(&b);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), plot_width=8, plot_left=3, fixed_size=True, title='T')",
    );
    let after = graph_spec(&b);
    assert_eq!(after.title, "T");
    assert!(after.fixed_figure);
    assert_eq!(history_len(&b), history + 1);
    b.session.undo().unwrap();
    assert_eq!(graph_spec(&b), before);
}

#[test]
fn a_refused_size_leaves_the_graph_and_the_history_alone() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let before = graph_spec(&b);
    let history = b.session.snapshot().unwrap().history;
    let message = refused(&b, "pyst.set_graph(g, title='T', plot_width=0.1)");
    assert!(
        message.contains("plot_width must be between 1.27 and 70.56 cm"),
        "{message}"
    );
    for body in [
        "pyst.set_graph(g, plot_width=1000)",
        "pyst.set_graph(g, plot_width=float('nan'))",
        "pyst.set_graph(g, plot_left=-1)",
        "pyst.set_graph(g, plot_left=100)",
        "pyst.set_graph(g, fixed_size=1)",
        "pyst.set_graph(g, plot_width=6, unit='furlong')",
        "pyst.set_graph(g, panel=(0, 5), plot_width=6)",
        "pyst.graph_size(g, unit='furlong')",
    ] {
        refused(&b, body);
    }
    let in_points = refused(&b, "pyst.set_graph(g, plot_width=20, unit='pt')");
    assert!(in_points.contains("between 36 and 2000 pt"), "{in_points}");
    assert_eq!(graph_spec(&b), before);
    assert_eq!(b.session.snapshot().unwrap().history, history);
}

#[test]
fn the_bounds_are_inclusive_to_the_rounding_of_the_conversion() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), plot_width=1.27)");
    near(graph_spec(&b).frame_widths[0], 36.0);
    // 2000 pt written in millimetres lands 2e-13 above the bound.
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), plot_width=705.5555555555555, unit='mm')",
    );
    near(graph_spec(&b).frame_widths[0], 2000.0);
}

#[test]
fn graph_size_of_a_legacy_graph_reads_the_drawn_areas_and_writes_nothing() {
    let python = python_or_skip!();
    let b = legacy_graph(&python);
    let drawn = layout_of(&graph_spec(&b));
    let history = b.session.snapshot().unwrap().history;
    let out = run(
        &b,
        &format!(
            "s = pyst.graph_size(pyst.resolve('[G]'), unit='pt')\n\
             print(s['plot_widths'] == {:?}, s['plot_heights'] == {:?}, s['plot_left'], s['plot_top'], s['fixed_size'])\n",
            drawn.frame_widths, drawn.frame_heights
        ),
    );
    assert_eq!(out.stdout.trim(), "True True None None False");
    assert_eq!(b.session.snapshot().unwrap().history, history);
    assert!(graph_spec(&b).frame_widths.is_empty());
}

#[test]
fn left_below_the_minimum_is_stored_and_read_raised_and_auto_is_none() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), plot_left=0, unit='pt')",
    );
    assert_eq!(graph_spec(&b).figure_left, Some(0.0));
    let min_left = f64::from(layout_of(&graph_spec(&b)).min_left);
    assert!(min_left > 0.0);
    let out = run(
        &b,
        "print(pyst.graph_size(pyst.resolve('[G]'), unit='pt')['plot_left'])",
    );
    near(out.stdout.trim().parse().unwrap(), min_left);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), plot_left=None)");
    assert_eq!(graph_spec(&b).figure_left, None);
    let out = run(
        &b,
        "print(pyst.graph_size(pyst.resolve('[G]'))['plot_left'])",
    );
    assert_eq!(out.stdout.trim(), "None");
}

#[test]
fn fixed_size_is_stored_and_read() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), fixed_size=True)");
    assert!(graph_spec(&b).fixed_figure);
    let out = run(
        &b,
        "print(pyst.graph_size(pyst.resolve('[G]'))['fixed_size'])",
    );
    assert_eq!(out.stdout.trim(), "True");
}

#[test]
fn a_legacy_graph_too_large_to_store_its_areas_refuses_a_size_key() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let mut spec = graph_spec(&b);
    spec.frame_widths.clear();
    spec.frame_heights.clear();
    // 20 x 20 cells of one layer each: beyond the 256 cells the layout stores.
    let template = spec.panels[0].clone();
    let mut panels = Vec::new();
    for row in 0..20 {
        for column in 0..20 {
            let mut panel = template.clone();
            panel.row = row;
            panel.column = column;
            panels.push(panel);
        }
    }
    spec.panels = stokesforge_plot::Panels::new(panels);
    store(&b, spec);
    let history = b.session.snapshot().unwrap().history;
    refused(&b, "pyst.set_graph(g, plot_width=6)");
    assert_eq!(b.session.snapshot().unwrap().history, history);
}

// --- Free layer placement (#398, #411) -------------------------------------------------

/// The graph `[G]` on a 1 x 2 grid with a Left of 150 pt, put in free placement
/// the way the application does (nothing moves), so that the image does not
/// start at the stored origin.
fn free_1x2(python: &Path) -> Bench {
    let b = grid_1x2(python);
    let mut spec = graph_spec(&b);
    spec.frame_widths = vec![300.0, 200.0];
    spec.frame_heights = vec![250.0];
    spec.figure_left = Some(150.0);
    let measurer = stokesforge_render_svg::SvgTextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    assert!(stokesforge_render_svg::set_layer_placement(
        &mut spec,
        true,
        &measurer,
        &choice,
        &stokesforge_render_svg::as_stored,
    ));
    store(&b, spec);
    b
}

fn free_frame(spec: &PlotSpec, panel: usize) -> stokesforge_plot::FreeFrame {
    spec.panels[panel].free_frame.expect("a free frame")
}

fn frame_rects(spec: &PlotSpec) -> Vec<(u32, u32, u32, u32)> {
    let layout = layout_of(spec);
    let mut rects: Vec<_> = if layout.free_cells.is_empty() {
        let grid = &layout;
        spec.panels
            .iter()
            .map(|p| grid.frame_rect(p.row, p.column).expect("frame"))
            .collect()
    } else {
        layout.free_cells.iter().map(|c| c.frame).collect()
    };
    rects.sort();
    rects
}

/// Switching a grid graph to free moves nothing: every frame and the image
/// size are the ones of the grid.
#[test]
fn switching_to_free_keeps_every_frame_and_the_image_size() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), plot_width=7)");
    let before = graph_spec(&b);
    let (rects, size) = (frame_rects(&before), layout_of(&before).size);
    let history = history_len(&b);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), layer_placement='free')",
    );
    let after = graph_spec(&b);
    assert_eq!(
        after.layer_placement,
        stokesforge_plot::LayerPlacement::Free
    );
    assert_eq!(history_len(&b), history + 1);
    assert_eq!(frame_rects(&after), rects);
    assert_eq!(layout_of(&after).size, size);
}

/// The position and size of one layer; the other layer is untouched, and
/// `graph_size` reads the stored numbers back exactly, in the unit asked for.
#[test]
fn a_free_layer_is_positioned_and_sized_alone_and_read_back() {
    let python = python_or_skip!();
    let b = free_1x2(&python);
    let before = graph_spec(&b);
    assert_ne!(layout_of(&before).free_origin, (0.0, 0.0));
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), panel=(0, 1), layer_left=-2, layer_top=1, plot_width=6)",
    );
    let after = graph_spec(&b);
    let frame = free_frame(&after, 1);
    near(frame.left, -2.0 * CM);
    near(frame.top, CM);
    near(frame.width, 6.0 * CM);
    near(frame.height, free_frame(&before, 1).height);
    assert_eq!(free_frame(&after, 0), free_frame(&before, 0));
    let out = run(
        &b,
        "s = pyst.graph_size(pyst.resolve('[G]'))\n\
         assert s['layer_placement'] == 'free'\n\
         assert s['plot_widths'] == [] and s['plot_heights'] == []\n\
         l = s['layers'][1]\n\
         print(l['panel'], l['left'], l['top'], l['width'], len(s['layers']))",
    );
    let line = out.stdout.trim();
    assert!(line.starts_with("(0, 1) "), "{line}");
    let numbers: Vec<f64> = line[7..]
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    near(numbers[0], -2.0);
    near(numbers[1], 1.0);
    near(numbers[2], 6.0);
    assert_eq!(numbers[3], 2.0);
}

/// Refusals leave the graph and the history alone.
#[test]
fn free_placement_refusals_write_nothing() {
    let python = python_or_skip!();
    let b = free_1x2(&python);
    let before = graph_spec(&b);
    let history = history_len(&b);
    for (body, needle) in [
        ("pyst.set_graph(g, layer_left=354)", "between"),
        ("pyst.set_graph(g, layer_top=-354)", "between"),
        ("pyst.set_graph(g, plot_left=3)", "layer_left"),
        ("pyst.set_graph(g, plot_top=None)", "layer_top"),
        (
            "pyst.set_graph(g, layer_placement='diagonal')",
            "grid or free",
        ),
        ("pyst.set_graph(g, title='T', layer_left=999)", "between"),
    ] {
        let message = refused(&b, body);
        assert!(message.contains(needle), "{body}: {message}");
    }
    assert_eq!(graph_spec(&b), before);
    assert_eq!(history_len(&b), history);
    // The bound itself is accepted.
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), layer_left=-10000, layer_top=10000, unit='pt')",
    );
}

#[test]
fn layer_position_keys_on_a_grid_graph_are_refused() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    let before = graph_spec(&b);
    let history = history_len(&b);
    for body in [
        "pyst.set_graph(g, layer_left=1)",
        "pyst.set_graph(g, layer_top=1, title='T')",
    ] {
        let message = refused(&b, body);
        assert!(message.contains("regular grid"), "{body}: {message}");
    }
    assert_eq!(graph_spec(&b), before);
    assert_eq!(history_len(&b), history);
}

/// Free to grid is `compose::set_grid_placement`, one entry, and undo gives
/// the free frames back.
#[test]
fn switching_back_to_the_grid_is_the_core_conversion_in_one_entry() {
    let python = python_or_skip!();
    let b = free_1x2(&python);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), panel=(0, 1), layer_top=50, plot_height=3)",
    );
    let free = graph_spec(&b);
    let mut expected = free.clone();
    assert!(stokesforge_core::compose::set_grid_placement(&mut expected));
    let history = history_len(&b);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), layer_placement='grid')",
    );
    assert_eq!(graph_spec(&b), expected);
    assert_eq!(history_len(&b), history + 1);
    run(&b, "pyst.undo()");
    assert_eq!(graph_spec(&b), free);
}

/// A switch, size keys and a title in one call are one history entry; the
/// switch goes first so the size keys act on its result.
#[test]
fn a_switch_with_size_keys_and_a_title_is_a_single_entry() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    let history = history_len(&b);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), layer_placement='free', panel=(0, 1), layer_left=12, plot_width=5, title='T')",
    );
    assert_eq!(history_len(&b), history + 1);
    let spec = graph_spec(&b);
    assert_eq!(spec.title, "T");
    near(free_frame(&spec, 1).left, 12.0 * CM);
    near(free_frame(&spec, 1).width, 5.0 * CM);
    // Back to the grid with a size in the same call: the new grid cell is used.
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), layer_placement='grid', panel=(0, 1), plot_width=4)",
    );
    assert_eq!(history_len(&b), history + 2);
}

/// Free placement keeps `fixed_size` and a call that changes nothing writes
/// nothing.
#[test]
fn fixed_size_works_in_free_and_a_repeat_writes_nothing() {
    let python = python_or_skip!();
    let b = free_1x2(&python);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), fixed_size=True)");
    assert!(graph_spec(&b).fixed_figure);
    let history = history_len(&b);
    run(
        &b,
        "g = pyst.resolve('[G]')\npyst.set_graph(g, fixed_size=True, layer_placement='free')",
    );
    assert_eq!(history_len(&b), history);
}

/// `graph_size` lists the layers of a free graph in stacking order, with
/// their `(row, column)`, and an empty list on the grid.
#[test]
fn graph_size_lists_the_free_layers_in_stacking_order() {
    let python = python_or_skip!();
    let b = free_1x2(&python);
    let mut spec = graph_spec(&b);
    let mut panels: Vec<_> = spec.panels.iter().cloned().collect();
    panels.swap(0, 1);
    spec.panels = stokesforge_plot::Panels::new(panels);
    store(&b, spec.clone());
    let out = run(
        &b,
        "s = pyst.graph_size(pyst.resolve('[G]'), unit='pt')\n\
         print([l['panel'] for l in s['layers']])\n\
         print([round(l['left'], 3) for l in s['layers']])",
    );
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(lines[0], "[(0, 1), (0, 0)]");
    let expected: Vec<String> = spec
        .panels
        .iter()
        .map(|p| {
            format!(
                "{:?}",
                (p.free_frame.unwrap().left * 1000.0).round() / 1000.0
            )
        })
        .collect();
    assert_eq!(lines[1], format!("[{}]", expected.join(", ")));
    let grid = grid_1x2(&python);
    let out = run(
        &grid,
        "s = pyst.graph_size(pyst.resolve('[G]'))\nprint(s['layer_placement'], s['layers'])",
    );
    assert_eq!(out.stdout.trim(), "grid []");
}

// --- Total image size (#407) ------------------------------------------------------------

/// The image is whole points: the size lands within half a point.
fn within_half_point(value: u32, expected_points: f64) {
    assert!(
        (f64::from(value) - expected_points).abs() <= 0.5 + 1e-9,
        "{value} pt != {expected_points} pt"
    );
}

#[test]
fn figure_width_sets_the_image_and_keeps_the_ratio_of_the_frames_in_one_entry() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    let before = graph_spec(&b);
    let ratio = before.frame_widths[0] / before.frame_widths[1];
    let history = history_len(&b);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), figure_width=17)");
    let after = graph_spec(&b);
    within_half_point(layout_of(&after).size.0, 17.0 * CM);
    near(after.frame_widths[0] / after.frame_widths[1], ratio);
    assert_eq!(after.frame_heights, before.frame_heights);
    assert_eq!(history_len(&b), history + 1);
    b.session.undo().unwrap();
    assert_eq!(graph_spec(&b).frame_widths, before.frame_widths);
}

#[test]
fn figure_width_and_height_follow_the_unit_keyword() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), figure_width=170, figure_height=100, unit='mm')",
    );
    let size = layout_of(&graph_spec(&b)).size;
    within_half_point(size.0, 17.0 * CM);
    within_half_point(size.1, 10.0 * CM);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), figure_width=400, unit='pt')",
    );
    within_half_point(layout_of(&graph_spec(&b)).size.0, 400.0);
}

/// The total is applied last: the title set in the same call changes the
/// height bands, and the image still has the height asked for. Witness: the
/// figure applied before `title=`.
#[test]
fn the_total_size_is_applied_after_the_title_of_the_same_call() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    run(
        &b,
        "pyst.set_graph(pyst.resolve('[G]'), title='A title', title_visible=True, figure_height=9)",
    );
    let spec = graph_spec(&b);
    let layout = layout_of(&spec);
    assert!(layout.title_band > 0);
    within_half_point(layout.size.1, 9.0 * CM);
}

#[test]
fn figure_width_on_a_legacy_graph_fixes_the_frames_in_the_same_entry() {
    let python = python_or_skip!();
    let b = legacy_graph(&python);
    let history = history_len(&b);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), figure_width=12)");
    let spec = graph_spec(&b);
    assert!(!spec.frame_widths.is_empty() && !spec.frame_heights.is_empty());
    within_half_point(layout_of(&spec).size.0, 12.0 * CM);
    assert_eq!(history_len(&b), history + 1);
}

#[test]
fn figure_width_on_a_free_graph_scales_positions_and_frames_about_the_first_layer() {
    let python = python_or_skip!();
    let b = free_1x2(&python);
    let before = graph_spec(&b);
    run(&b, "pyst.set_graph(pyst.resolve('[G]'), figure_width=20)");
    let after = graph_spec(&b);
    within_half_point(layout_of(&after).size.0, 20.0 * CM);
    let (a0, a1) = (free_frame(&before, 0), free_frame(&before, 1));
    let (b0, b1) = (free_frame(&after, 0), free_frame(&after, 1));
    near(b0.left, a0.left);
    near(b0.top, a0.top);
    let scale = b0.width / a0.width;
    near(b1.width, a1.width * scale);
    near(b1.left - b0.left, (a1.left - a0.left) * scale);
    near(b1.height, a1.height);
}

/// Out of the range the graph allows: refused with that range, nothing
/// written (never brought back). Witness: a silent clamp.
#[test]
fn a_total_size_out_of_range_is_refused_with_the_range_and_writes_nothing() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    let history = b.session.snapshot().unwrap().history;
    let spec = graph_spec(&b);
    let message = refused(&b, "pyst.set_graph(g, title='X', figure_width=1)");
    assert!(
        message.starts_with("figure_width must be between ") && message.ends_with(" cm"),
        "{message}"
    );
    refused(&b, "pyst.set_graph(g, figure_height=1000)");
    refused(&b, "pyst.set_graph(g, figure_width=float('nan'))");
    assert_eq!(graph_spec(&b), spec);
    assert_eq!(b.session.snapshot().unwrap().history, history);
    // The range announced is accepted: the smallest, rounded up, is.
    let low: f64 = message
        .trim_start_matches("figure_width must be between ")
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    run(
        &b,
        &format!("pyst.set_graph(pyst.resolve('[G]'), figure_width={low})"),
    );
}

#[test]
fn the_total_size_cannot_be_combined_with_a_plot_area_size() {
    let python = python_or_skip!();
    let b = grid_1x2(&python);
    let spec = graph_spec(&b);
    for call in [
        "pyst.set_graph(g, figure_width=17, plot_width=6)",
        "pyst.set_graph(g, figure_height=10, plot_width=6)",
        "pyst.set_graph(g, figure_width=17, plot_height=4)",
    ] {
        let message = refused(&b, call);
        assert!(
            message.contains("figure_width and figure_height"),
            "{message}"
        );
    }
    assert_eq!(graph_spec(&b), spec);
}

/// #529: a script that adds a curve to an existing graph never widens its
/// written ranges (only the application's gestures do), and adds no step of
/// its own.
#[test]
fn pyst_adding_a_curve_beyond_the_ranges_leaves_them_alone() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let before = graph_spec(&b).panels[0].clone();
    run(
        &b,
        "t = pyst.resolve('[Book1]Sheet1!T')\na = pyst.resolve('[Book1]Sheet1!A')\ng = pyst.resolve('[G]')\npyst.plot(t, a, graph=g)",
    );
    let after = graph_spec(&b).panels[0].clone();
    assert_eq!(after.series.len(), 2, "the curve is added");
    assert_eq!(after.left, before.left, "the ranges did not move");
    assert_eq!(after.bottom, before.bottom);
    assert_ne!(
        b.session.snapshot().unwrap().history.undo_label,
        Some(stokesforge_commands::HistoryLabel::EditPlotSpec(
            stokesforge_commands::PlotEditKind::WidenRanges
        )),
        "no widening step"
    );
}

/// #684: `set_graph` that makes a scale hide points gives one Python
/// `UserWarning` in English; a scale that keeps every point gives none.
/// Witness: no warning queued (0 instead of 1), or one for every call.
#[test]
fn set_graph_warns_once_when_a_scale_hides_points() {
    let python = python_or_skip!();
    let b = bench(&python);
    run(&b, GRAPH);
    let source = |scale: &str| {
        format!(
            "import warnings\ng = pyst.resolve('[G]')\nwith warnings.catch_warnings(record=True) as caught:\n    warnings.simplefilter('always')\n    pyst.set_graph(g, x_scale='{scale}')\nprint(len(caught), caught[0].message if caught else '')\n"
        )
    };
    // x = 1, 2, 3 are all outside (0, 1).
    let outcome = run(&b, &source("probit"));
    assert!(
        outcome.stdout.trim().starts_with("1 3 points are hidden"),
        "{}",
        outcome.stdout
    );
    // The same call again keeps the count: no new warning.
    let outcome = run(&b, &source("probit"));
    assert_eq!(outcome.stdout.trim(), "0");
    // Every x inside a logarithm's domain: nothing hidden.
    let outcome = run(&b, &source("log"));
    assert_eq!(outcome.stdout.trim(), "0");
}
