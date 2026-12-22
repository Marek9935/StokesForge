//! The draft of the **Export Graph** window (#576): the format, and whether the
//! file carries the graph and its data. The system file picker that follows
//! cannot hold a box of the application, so both are chosen before it.

use stokesforge_core::NodeId;
use stokesforge_plot::PlotSpec;

/// A file format of the export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    /// Vector image.
    Svg,
    /// Bitmap image: cannot carry data since #688.
    Png,
    /// Document: cannot carry data.
    Pdf,
}

impl ExportKind {
    /// Every format, in the order the window offers them.
    pub const ALL: [Self; 3] = [Self::Svg, Self::Png, Self::Pdf];

    /// The extension of the files of this format.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
            Self::Pdf => "pdf",
        }
    }

    /// The name of the format.
    pub fn name(self) -> &'static str {
        match self {
            Self::Svg => "SVG",
            Self::Png => "PNG",
            Self::Pdf => "PDF",
        }
    }

    /// Can a file of this format carry the data of the graph? Only an SVG does
    /// (#688): a program that re-saves a picture may drop the data of a PNG.
    pub fn carries_data(self) -> bool {
        match self {
            Self::Svg => true,
            Self::Png | Self::Pdf => false,
        }
    }
}

/// What the open window holds.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportGraphWindow {
    /// The exported graph.
    pub graph: NodeId,
    /// Its spec as the view shows it, zoom included.
    pub spec: Box<PlotSpec>,
    /// The chosen format.
    pub kind: ExportKind,
    /// The box `Include data`: off at each opening.
    pub include_data: bool,
}

impl ExportGraphWindow {
    /// The window as it opens.
    pub fn new(graph: NodeId, spec: Box<PlotSpec>) -> Self {
        Self {
            graph,
            spec,
            kind: ExportKind::Svg,
            include_data: false,
        }
    }

    /// The graph whose data the file carries: none with the box off or a
    /// format that cannot carry them (the box then stays as it was).
    pub fn data(&self) -> Option<NodeId> {
        (self.include_data && self.kind.carries_data()).then_some(self.graph)
    }
}
