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

/// `id` of the transparent rectangle [`add_hit_area`] writes. The metafile
/// writer recognises it and draws it with stock null objects.
pub const HIT_AREA_ID: &str = "stokesforge-hit-area";

/// What a caller may ask of an export beyond the format (#646).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExportOptions {
    /// Writes the invisible hit rectangle behind the figure of an SVG or an EMF
    /// when the graph has no background colour (see [`add_hit_area`]). Never
    /// reaches a PNG or a PDF. Off by default; the application and `pyst` ask
    /// for it on every SVG and EMF they write (form 646-1).
    pub hit_area: bool,
}

/// Opacity of the hit rectangle's black fill: 1/255, the least a colour can
/// hold. Measured on Windows (trial 646-1): Word and PowerPoint select an SVG
/// picture by its 1/255 rectangle, never by a fully transparent one. On white
/// it differs from white by less than one level of 255.
pub const HIT_AREA_OPACITY: f32 = 1.0 / 255.0;

/// Whether `format` may carry the hit rectangle.
fn takes_hit_area(format: ExportFormat) -> bool {
    matches!(format, ExportFormat::Svg { .. } | ExportFormat::Emf)
}

/// Splices a full-size rectangle, as the first child of the root `<svg>`,
/// filled with black at `opacity` (0 = invisible): Word and PowerPoint then
/// select a picture by a click anywhere inside it, not only on a drawn line
/// (#646). `size` is the figure's size, the one the document was drawn with.
/// A document without a root `<svg>` is returned unchanged.
pub fn add_hit_area(document: &str, size: (u32, u32), opacity: f32) -> String {
    let Some(start) = document.find("<svg") else {
        return document.to_string();
    };
    let Some(open_end) = document[start..].find('>').map(|i| start + i + 1) else {
        return document.to_string();
    };
    let rect = format!(
        r##"<rect id="{HIT_AREA_ID}" x="0" y="0" width="{}" height="{}" fill="#000000" fill-opacity="{}" stroke="none"/>"##,
        size.0, size.1, opacity
    );
    let mut result = String::with_capacity(document.len() + rect.len());
    result.push_str(&document[..open_end]);
    result.push_str(&rect);
    result.push_str(&document[open_end..]);
    result
}

/// The document of an SVG or EMF export: with the hit rectangle when it is
/// asked for and the graph has no background colour.
fn hit_document(
    plot: &ResolvedPlot<'_>,
    document: &str,
    size: (u32, u32),
    options: ExportOptions,
) -> Option<String> {
    (options.hit_area && stokesforge_render::pipeline::figure_background_is_clear(plot.spec))
        .then(|| add_hit_area(document, size, HIT_AREA_OPACITY))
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
    export_bytes_with_options(
        plot,
        size,
        measurer,
        choice,
        format,
        texts,
        ExportOptions::default(),
    )
}

/// [`export_bytes_with_texts`] with the [`ExportOptions`].
pub fn export_bytes_with_options(
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    format: ExportFormat,
    texts: &FigureTexts,
    options: ExportOptions,
) -> Result<Vec<u8>, ExportError> {
    let document = render_to_string_with_typst_and_texts(
        plot,
        size,
        measurer,
        choice,
        format.text_mode(),
        texts,
    )?;
    let hit = takes_hit_area(format)
        .then(|| hit_document(plot, &document, size, options))
        .flatten();
    convert(hit.as_deref().unwrap_or(&document), format)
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
    export_bytes_many_with_options(
        plot,
        size,
        measurer,
        choice,
        formats,
        texts,
        ExportOptions::default(),
    )
}

/// [`export_bytes_many_with_texts`] with the [`ExportOptions`]. The hit
/// rectangle goes only into the SVG and EMF of the call: a PNG or a PDF of the
/// same call is derived from the document without it.
pub fn export_bytes_many_with_options(
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    formats: &[ExportFormat],
    texts: &FigureTexts,
    options: ExportOptions,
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
    // The same document with the hit rectangle, per text mode, made on demand.
    let mut hit_documents: Vec<(SvgTextMode, Option<String>)> = Vec::new();
    Ok(formats
        .iter()
        .map(|format| {
            let mode = format.text_mode();
            let Some((_, document)) = documents.iter().find(|(known, _)| *known == mode) else {
                return Ok(Vec::new());
            };
            if !takes_hit_area(*format) {
                return convert(document, *format);
            }
            if !hit_documents.iter().any(|(known, _)| *known == mode) {
                hit_documents.push((mode, hit_document(plot, document, size, options)));
            }
            let hit = hit_documents
                .iter()
                .find(|(known, _)| *known == mode)
                .and_then(|(_, hit)| hit.as_deref());
            convert(hit.unwrap_or(document), *format)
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
    export_to_file_with_options(
        path,
        plot,
        size,
        measurer,
        choice,
        format,
        texts,
        ExportOptions::default(),
    )
}

/// [`export_to_file_with_texts`] with the [`ExportOptions`] of the caller
/// (`pyst.export_graph` asks for the hit rectangle, #646).
#[allow(clippy::too_many_arguments)]
pub fn export_to_file_with_options(
    path: impl AsRef<Path>,
    plot: &ResolvedPlot<'_>,
    size: (u32, u32),
    measurer: &TextMeasurer,
    choice: &FontChoice,
    format: ExportFormat,
    texts: &FigureTexts,
    options: ExportOptions,
) -> Result<(), ExportError> {
    let path = path.as_ref();
    let bytes = export_bytes_with_options(plot, size, measurer, choice, format, texts, options)?;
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
