//! The points an axis scale hides (#684): the orange status line that a
//! gesture raising their number says, one helper for every gesture.
//!
//! A scale change, a curve added, a value typed in a sheet that a graph plots,
//! a formula recalculated: each ends in a new snapshot, and the snapshot is
//! the one place that sees them all. The count comes from the renderer
//! ([`crate::frame_sizes::hidden_points`]); nothing here walks the data.
//! Opening a file says nothing (the note under Type in Graph Properties says
//! it); neither does a redraw, a zoom or a pan (none makes a new snapshot that
//! raises the count); nor a gesture that keeps or lowers the count.

use std::collections::BTreeMap;

use stokesforge_core::NodeId;
use stokesforge_plot::{AxisScale, PlotSpec};
use stokesforge_render::HiddenPoints;

use super::AppState;
use crate::tr;

/// What was counted for each graph, and for which revision.
#[derive(Default)]
pub(super) struct Seen {
    revision: Option<stokesforge_session::Revision>,
    graphs: BTreeMap<NodeId, HiddenPoints>,
    /// The counts when the Graph Properties window opened, while it is open:
    /// its commit ends with a plain notice that would hide the orange line.
    window: Option<BTreeMap<NodeId, HiddenPoints>>,
    /// The window said the orange line live: a Cancel must not leave it.
    said_in_window: bool,
}

/// The four axes of a graph, in the order the message names them.
#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
    TopX,
    RightY,
}

impl Axis {
    const ALL: [Axis; 4] = [Axis::X, Axis::Y, Axis::TopX, Axis::RightY];

    fn count(self, hidden: &HiddenPoints) -> usize {
        match self {
            Axis::X => hidden.bottom,
            Axis::Y => hidden.left,
            Axis::TopX => hidden.top,
            Axis::RightY => hidden.right,
        }
    }

    fn name(self) -> String {
        match self {
            Axis::X => tr!("widen-axis-x"),
            Axis::Y => tr!("widen-axis-y"),
            Axis::TopX => tr!("widen-axis-top-x"),
            Axis::RightY => tr!("widen-axis-right-y"),
        }
    }

    /// The scale of this axis in the first layer that gives it one with a
    /// domain.
    fn scale(self, spec: &PlotSpec) -> Option<AxisScale> {
        spec.panels.iter().find_map(|panel| {
            let axis = match self {
                Axis::X => &panel.bottom,
                Axis::Y => &panel.left,
                Axis::TopX => &panel.top,
                Axis::RightY => &panel.right,
            };
            (axis.scale != AxisScale::Linear).then_some(axis.scale)
        })
    }
}

fn scale_name(scale: AxisScale) -> String {
    match scale {
        AxisScale::Linear => tr!("plot-axes-scale-linear"),
        AxisScale::Log => tr!("plot-axes-scale-log10"),
        AxisScale::Ln => tr!("plot-axes-scale-ln"),
        AxisScale::Log2 => tr!("plot-axes-scale-log2"),
        AxisScale::Reciprocal => tr!("plot-axes-scale-reciprocal"),
        AxisScale::OffsetReciprocal => tr!("plot-axes-scale-offset-reciprocal"),
        AxisScale::Probability => tr!("plot-axes-scale-probability"),
        AxisScale::Probit => tr!("plot-axes-scale-probit"),
        AxisScale::Logit => tr!("plot-axes-scale-logit"),
    }
}

/// The sum of a graph's layers.
fn sum(panels: &[HiddenPoints]) -> HiddenPoints {
    panels
        .iter()
        .fold(HiddenPoints::default(), |all, panel| HiddenPoints {
            total: all.total + panel.total,
            bottom: all.bottom + panel.bottom,
            left: all.left + panel.left,
            top: all.top + panel.top,
            right: all.right + panel.right,
            of_bottom: all.of_bottom + panel.of_bottom,
            of_left: all.of_left + panel.of_left,
            of_top: all.of_top + panel.of_top,
            of_right: all.of_right + panel.of_right,
        })
}

impl AppState {
    /// Counts the points every graph of the snapshot hides.
    fn count_hidden_points(&self) -> BTreeMap<NodeId, (HiddenPoints, PlotSpec)> {
        let tree = &self.snapshot.tree;
        let mut counts = BTreeMap::new();
        for (graph, _) in self.graphs() {
            let Some(spec) = self.plot_spec(graph) else {
                continue;
            };
            if let Some(counted) =
                crate::frame_sizes::hidden_points(tree, &spec, self.auto_margins())
            {
                counts.insert(graph, (sum(&counted.panels), spec));
            }
        }
        counts
    }

    /// Takes the counts of a project just opened, saying nothing.
    pub(super) fn seed_hidden_points(&mut self) {
        let counts = self.count_hidden_points();
        self.hidden_seen = Seen {
            revision: Some(self.snapshot.revision),
            graphs: counts
                .into_iter()
                .map(|(id, (hidden, _))| (id, hidden))
                .collect(),
            window: None,
            said_in_window: false,
        };
    }

    /// Called at every new snapshot: a graph whose count of hidden points
    /// **rose** since the last one says it, once, in orange.
    pub(super) fn watch_hidden_points(&mut self) {
        if self.hidden_seen.revision == Some(self.snapshot.revision) {
            return;
        }
        let counts = self.count_hidden_points();
        let seen = std::mem::take(&mut self.hidden_seen.graphs);
        let text = hidden_rise_text(&seen, &counts);
        self.hidden_seen.revision = Some(self.snapshot.revision);
        self.hidden_seen.graphs = counts
            .iter()
            .map(|(id, (hidden, _))| (*id, *hidden))
            .collect();
        if let Some(text) = text {
            self.hidden_seen.said_in_window |= self.hidden_seen.window.is_some();
            self.warn(text);
        }
    }

    /// The Graph Properties window opened: remembers what the graphs hide.
    pub(super) fn hidden_window_opened(&mut self) {
        self.hidden_seen.said_in_window = false;
        self.hidden_seen.window = Some(self.hidden_seen.graphs.clone());
    }

    /// The window was cancelled: nothing to say again.
    /// The orange line said live is about a change that is now undone: a
    /// plain line takes its place.
    pub(super) fn hidden_window_aborted(&mut self) {
        self.hidden_seen.window = None;
        if std::mem::take(&mut self.hidden_seen.said_in_window) {
            self.notice(tr!(
                "history-undone",
                label = tr!("history-macro-graph-properties")
            ));
        }
    }

    /// The window's macro ended (OK): its own plain notice ("Edit Graph
    /// Properties") has replaced the orange line of a change made in the
    /// window, so a rise since it opened is said again (#684, as #405 does).
    pub(super) fn hidden_window_closed(&mut self) {
        let Some(opened) = self.hidden_seen.window.take() else {
            return;
        };
        let counts = self.count_hidden_points();
        if let Some(text) = hidden_rise_text(&opened, &counts) {
            self.warn(text);
        }
    }
}

/// The orange sentence for the graphs whose count rose from `before` to
/// `counts`, `None` when none did.
fn hidden_rise_text(
    before: &BTreeMap<NodeId, HiddenPoints>,
    counts: &BTreeMap<NodeId, (HiddenPoints, PlotSpec)>,
) -> Option<String> {
    let mut total = 0;
    let mut rose = [false; 4];
    let mut specs = Vec::new();
    for (graph, (now, spec)) in counts {
        let was = before.get(graph).copied().unwrap_or_default();
        if now.total > was.total {
            total += now.total;
            for (flag, axis) in rose.iter_mut().zip(Axis::ALL) {
                *flag |= axis.count(now) > axis.count(&was);
            }
            specs.push(spec);
        }
    }
    let axes: Vec<Axis> = Axis::ALL
        .into_iter()
        .zip(rose)
        .filter_map(|(axis, rose)| rose.then_some(axis))
        .collect();
    match (axes.as_slice(), specs.as_slice()) {
        ([], _) | (_, []) => None,
        ([axis], [spec]) => {
            let scale = axis.scale(spec)?;
            Some(tr!(
                "status-points-hidden",
                count = total,
                scale = scale_name(scale),
                axis = axis.name()
            ))
        }
        (axes, _) => Some(tr!(
            "status-points-hidden-axes",
            count = total,
            axes = axes
                .iter()
                .map(|axis| axis.name())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}
