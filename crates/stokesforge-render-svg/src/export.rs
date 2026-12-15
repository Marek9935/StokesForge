//! Export a graph to an SVG, PDF or PNG file — the application's entry
//! point (issue #34).
//!
//! Always **with Typst**: titles, axis titles and legend are composed
//! as on the screen (`render_to_string_with_typst`), then the PDF and the PNG
//! are derived from that SVG (`document_to_pdf`, `document_to_png`), like the
//! rest of this crate. The format is read from the chosen file's extension.
//!
//! This module knows nothing about zoom: the caller passes the `PlotSpec`
//! already framed (`stokesforge_render_egui::GraphView::framed_spec`), to
//! export what is seen without touching the model.

use std::path::Path;

use stokesforge_core::resolve::ResolvedPlot;
use stokesforge_render::text::TextMeasurer;
use stokesforge_render::{FigureTexts, FontChoice};

use crate::{
    document_to_emf, document_to_pdf, document_to_png, render_to_string_with_typst_and_texts,
    EmfError, PdfError, PngError, SvgError, SvgTextMode,
};

/// The format of an export.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExportFormat {
    /// SVG; `text` says whether the text composed by Typst stays SVG text or
    /// comes out as outlines (#162).
    Svg {
        /// Text or outlines.
        text: SvgTextMode,
    },
    /// PDF, derived from the SVG in text mode: the text is selectable.
    Pdf,
    /// PNG, derived from the SVG as outlines (independent of the installed
    /// fonts), enlarged by `scale` (1 = the size of the figure).
    Png {
        /// Factor applied to the figure's size.
        scale: f32,
    },
    /// Windows enhanced metafile, derived from the SVG as outlines: the
    /// vector picture an embedded object shows in Word and PowerPoint (#579).
    /// One SVG unit is one point. Never chosen by an extension: Export Graph
    /// does not offer it.
    Emf,
}

impl ExportFormat {
    /// The format designated by the extension of `path`, case-insensitive; a
    /// PNG is rasterized at `png_scale`, an SVG writes its text according to
    /// `svg_text`. `None` for an unknown or missing extension.
    pub fn from_path(path: &Path, png_scale: f32, svg_text: SvgTextMode) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "svg" => Some(Self::Svg { text: svg_text }),
            "pdf" => Some(Self::Pdf),
            "png" => Some(Self::Png { scale: png_scale }),
            _ => None,
        }
    }
}

/// What can go wrong during an export to a file.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// The SVG drawing itself.
    #[error(transparent)]
    Svg(#[from] SvgError),
    /// The conversion to PDF.
    #[error(transparent)]
    Pdf(#[from] PdfError),
    /// The rasterization to PNG.
    #[error(transparent)]
    Png(#[from] PngError),
    /// The conversion to a Windows metafile.
    #[error(transparent)]
    Emf(#[from] EmfError),
    /// Writing the file.
    #[error("could not write {path}: {source}")]
    Write {
        /// Target path.
        path: String,
        /// System cause.
        source: std::io::Error,
    },
}

impl ExportFormat {
    /// The text mode of the SVG this format is derived from.
    fn text_mode(self) -> SvgTextMode {
        match self {
            Self::Svg { text } => text,
            Self::Pdf => SvgTextMode::Text,
            Self::Png { .. } | Self::Emf => SvgTextMode::Outlines,
        }
    }
}

/// The composed SVG document (Typst included) converted to `format`.
fn convert(document: &str, format: ExportFormat) -> Result<Vec<u8>, ExportError> {
    Ok(match format {
        ExportFormat::Svg { .. } => document.as_bytes().to_vec(),
        ExportFormat::Pdf => document_to_pdf(document)?,
        ExportFormat::Png { scale } => document_to_png(document, scale)?,
        ExportFormat::Emf => document_to_emf(document)?,
    })
}

/// The content of the export file, without writing it.
pub fn export_bytes(
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    format: ExportFormat,
) -> Result<Vec<u8>, ExportError> {
    export_bytes_with_texts(
        plot,
        size,
        measurer,
        choice,
        format,
        &FigureTexts::default(),
    )
}

/// [`export_bytes`] with the texts of the figure in the caller's language.
pub fn export_bytes_with_texts(
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    format: ExportFormat,
    texts: &FigureTexts,
) -> Result<Vec<u8>, ExportError> {
    let document = render_to_string_with_typst_and_texts(
        plot,
        size,
        measurer,
        choice,
        format.text_mode(),
        texts,
    )?;
    convert(&document, format)
}

/// Several formats of the **same** figure (the clipboard, #149), in the
/// order of `formats`. The figure is plotted and composed by Typst only once
/// **per requested text mode**, the conversions being derived from that
/// SVG; each conversion succeeds or fails alone, so that a failed format
/// does not take the others down. `Err` only if the drawing itself fails.
pub fn export_bytes_many(
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    formats: &[ExportFormat],
) -> Result<Vec<Result<Vec<u8>, ExportError>>, ExportError> {
    export_bytes_many_with_texts(
        plot,
        size,
        measurer,
        choice,
        formats,
        &FigureTexts::default(),
    )
}

/// [`export_bytes_many`] with the texts of the figure in the caller's language.
pub fn export_bytes_many_with_texts(
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    formats: &[ExportFormat],
    texts: &FigureTexts,
) -> Result<Vec<Result<Vec<u8>, ExportError>>, ExportError> {
    let mut documents: Vec<(SvgTextMode, String)> = Vec::new();
    for format in formats {
        let mode = format.text_mode();
        if !documents.iter().any(|(known, _)| *known == mode) {
            documents.push((
                mode,
                render_to_string_with_typst_and_texts(plot, size, measurer, choice, mode, texts)?,
            ));
        }
    }
    Ok(formats
        .iter()
        .map(|format| {
            let mode = format.text_mode();
            documents
                .iter()
                .find(|(known, _)| *known == mode)
                .map_or_else(
                    || Ok(Vec::new()),
                    |(_, document)| convert(document, *format),
                )
        })
        .collect())
}

/// Exports the resolved graph to `path`.
pub fn export_to_file(
    path: impl AsRef<Path>,
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    format: ExportFormat,
) -> Result<(), ExportError> {
    export_to_file_with_texts(
        path,
        plot,
        size,
        measurer,
        choice,
        format,
        &FigureTexts::default(),
    )
}

/// [`export_to_file`] with the texts of the figure in the caller's language.
pub fn export_to_file_with_texts(
    path: impl AsRef<Path>,
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    format: ExportFormat,
    texts: &FigureTexts,
) -> Result<(), ExportError> {
    let path = path.as_ref();
    let bytes = export_bytes_with_texts(plot, size, measurer, choice, format, texts)?;
    std::fs::write(path, bytes).map_err(|source| ExportError::Write {
        path: path.display().to_string(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_format_is_read_from_the_extension() {
        let png = |name: &str| ExportFormat::from_path(Path::new(name), 4.0, SvgTextMode::Text);
        assert_eq!(
            png("a.svg"),
            Some(ExportFormat::Svg {
                text: SvgTextMode::Text
            })
        );
        assert_eq!(png("a.PDF"), Some(ExportFormat::Pdf));
        assert_eq!(png("a.png"), Some(ExportFormat::Png { scale: 4.0 }));
        assert_eq!(png("a.jpg"), None);
        // The metafile is made for an embedded object, never offered as a file.
        assert_eq!(png("a.emf"), None);
        assert_eq!(png("no_extension"), None);
    }
}
