//! `pyst.graph_size`: reads the size of a graph (#399).
//!
//! One snapshot, the layout the screen and the exports read
//! (`stokesforge_render_svg::figure_layout`, same measurer and font choice as
//! `bridge::fix_frames`, invariant 4). It never writes and never opens the
//! script's undoable group: a legacy graph (nothing stored) is read as it is
//! drawn and stays legacy. All the lengths are in the `unit` asked for
//! (centimetres by default, never the Preferences unit); the stored sizes are
//! points. The total image size (`width`, `height`) is read-only.
//!
//! [`read_sizes`] is plain Rust and serves the out-of-process runner
//! (`host/ops/surface.rs`, #639).

use stokesforge_core::NodeId;
use stokesforge_plot::{LayerPlacement, LengthUnit};
use stokesforge_session::SessionHandle;

use crate::bridge::{self, HostError};

/// The `unit=` keyword of `graph_size` and `set_graph`.
pub(crate) fn parse_length_unit(unit: &str) -> Result<LengthUnit, HostError> {
    LengthUnit::from_symbol(unit)
        .ok_or_else(|| HostError::InvalidValue("unknown unit: use cm, mm, pt or in".into()))
}

/// What the layout says, in points; plain Rust data.
pub(crate) struct Sizes {
    pub(crate) size: (f64, f64),
    pub(crate) widths: Vec<f64>,
    pub(crate) heights: Vec<f64>,
    pub(crate) left: Option<f64>,
    pub(crate) top: Option<f64>,
    pub(crate) fixed: bool,
    /// Free placement (#411): the stored frame of each cell, in stacking order.
    pub(crate) layers: Option<Vec<Layer>>,
}

/// One cell of a free graph: its `(row, column)` and stored frame, in points.
pub(crate) struct Layer {
    pub(crate) panel: (usize, usize),
    pub(crate) frame: [f64; 4],
}

/// Reads the layout of a graph (one snapshot, never writes).
pub(crate) fn read_sizes(
    session: &SessionHandle,
    id: NodeId,
    epoch: u64,
) -> Result<Sizes, HostError> {
    let snapshot = session.snapshot().map_err(HostError::from_session)?;
    let spec = bridge::graph_spec(&snapshot, id, epoch)?;
    // #501: sized on the text drawn, variables bound.
    let spec = stokesforge_render_svg::bind_spec(
        &snapshot.tree,
        &spec,
        &stokesforge_render_svg::FigureTexts::default(),
    );
    let measurer = stokesforge_render_svg::SvgTextMeasurer::default();
    let choice = stokesforge_render_svg::FontChoice::default();
    let layout = stokesforge_render_svg::figure_layout(&spec, &measurer, &choice)
        .map_err(|error| HostError::InvalidValue(error.to_string()))?;
    // A free graph (#398) has no grid column or row, and the figure's
    // Left / Top are not used: only the image size is reported.
    let free = spec.layer_placement == LayerPlacement::Free;
    Ok(Sizes {
        size: (f64::from(layout.size.0), f64::from(layout.size.1)),
        widths: layout.frame_widths.clone(),
        heights: layout.frame_heights.clone(),
        left: spec
            .figure_left
            .filter(|_| !free)
            .map(|left| left.max(f64::from(layout.min_left))),
        top: spec
            .figure_top
            .filter(|_| !free)
            .map(|top| top.max(f64::from(layout.min_top))),
        fixed: spec.fixed_figure,
        layers: free.then(|| {
            let bases = spec.cell_bases();
            spec.panels
                .iter()
                .enumerate()
                .filter(|(index, _)| bases.get(*index) == Some(index))
                .map(|(_, panel)| {
                    let frame = panel.sanitized_free_frame();
                    Layer {
                        panel: (panel.row, panel.column),
                        frame: [frame.left, frame.top, frame.width, frame.height],
                    }
                })
                .collect()
        }),
    })
}
