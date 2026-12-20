//! The trial kit of the hit rectangle (#646): one figure without a background
//! colour, written as the variants to paste or insert in Word and PowerPoint.
//!
//! ```sh
//! cargo run -p stokesforge-render-svg --release --example hit_area_kit -- <folder>
//! ```
//!
//! The folder gets `svg-none.svg`, `svg-alpha0.svg`, `svg-alpha1.svg`,
//! `emf-none.emf`, `emf-nullbrush.emf`, `figure.png` and a `README.txt`.
//! The product writes `emf-nullbrush.emf` only; `svg-alpha1.svg` (alpha 1/255) is
//! the one SVG Office selects anywhere, declined as a visible change, and
//! `svg-alpha0.svg` shows that Office ignores a fully transparent fill (trial 646-1).

use stokesforge_core::resolve::resolve_spec;
use stokesforge_render::{sample, FigureTexts, FontChoice, TextMeasurer};
use stokesforge_render_svg::{
    add_hit_area, document_to_emf, export_bytes, export_bytes_with_options, figure_size,
    render_to_string_with_typst_and_texts, ExportFormat, ExportOptions, SvgTextMode,
};

const README: &str = "\
Hit rectangle trial kit (#646). One figure with no background colour.
Insert each file in Word and PowerPoint, then click inside the figure, away from any line.

svg-none.svg        today's SVG: nothing behind the figure.
svg-alpha0.svg      full-size rectangle, fill-opacity 0 (Office does not select by it).
svg-alpha1.svg      same rectangle at 1/255 opacity (selectable; not written by the product).
emf-none.emf        today's EMF: nothing behind the figure.
emf-nullbrush.emf   frame filled with the stock null brush and pen (what the product writes for EMF).
figure.png          the PNG of the same figure: fully transparent, unchanged.
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: hit_area_kit <folder>")?,
    );
    std::fs::create_dir_all(&folder)?;
    let sample = sample::realistic()?;
    let mut spec = sample.spec.clone();
    spec.background = "#ffffff00".to_owned();
    let plot = resolve_spec(sample.project.tree(), &spec);
    let measurer = TextMeasurer::default();
    let choice = FontChoice::default();
    let texts = FigureTexts::default();
    let size = figure_size(&spec, &measurer, &choice);
    let document = render_to_string_with_typst_and_texts(
        &plot,
        size,
        &measurer,
        &choice,
        SvgTextMode::Text,
        &texts,
    )?;
    std::fs::write(folder.join("svg-none.svg"), &document)?;
    std::fs::write(
        folder.join("svg-alpha0.svg"),
        add_hit_area(&document, size, 0.0),
    )?;
    std::fs::write(
        folder.join("svg-alpha1.svg"),
        add_hit_area(&document, size, 1.0 / 255.0),
    )?;
    let outlines = render_to_string_with_typst_and_texts(
        &plot,
        size,
        &measurer,
        &choice,
        SvgTextMode::Outlines,
        &texts,
    )?;
    std::fs::write(folder.join("emf-none.emf"), document_to_emf(&outlines)?)?;
    let with_hit_area = export_bytes_with_options(
        &plot,
        size,
        &measurer,
        &choice,
        ExportFormat::Emf,
        &texts,
        ExportOptions { hit_area: true },
    )?;
    std::fs::write(folder.join("emf-nullbrush.emf"), with_hit_area)?;
    let png = export_bytes(
        &plot,
        size,
        &measurer,
        &choice,
        ExportFormat::Png { scale: 2.0 },
    )?;
    std::fs::write(folder.join("figure.png"), png)?;
    std::fs::write(folder.join("README.txt"), README)?;
    println!(
        "kit written to {} ({}x{})",
        folder.display(),
        size.0,
        size.1
    );
    Ok(())
}
