//! Typst export path — task R8.4, and the export counterpart of
//! invariant 8.5.
//!
//! Compiled permanently since issue #29 (no more `typst` feature),
//! like `stokesforge-render-egui/tests/typst.rs`.

use stokesforge_core::resolve::resolve_spec;
use stokesforge_core::Project;
use stokesforge_plot::{PanelSpec, Panels, PlotSpec};
use stokesforge_render::{FontChoice, TextMeasurer};
use stokesforge_render_svg::{render_to_string, render_to_string_with_typst};

fn spec_with_label(label: &str) -> PlotSpec {
    let mut panel = PanelSpec::at(0, 0);
    panel.left.label = label.to_owned();
    panel.bottom.label = "t (s)".to_owned();
    PlotSpec::empty("").with_panels(Panels::new(vec![panel]))
}

/// **The export counterpart of the most important test of the phase**: the
/// document produced with Typst enabled contains an inlined `typst-svg`
/// fragment for the formula label, and no more witness — proof that
/// `splice` did its job, not just that `estimate_text_size` changed
/// value.
#[test]
fn the_typst_document_contains_an_inline_fragment_with_no_residual_witness() {
    let project = Project::new("Typst export").expect("project");
    let spec = spec_with_label("$lambda$ (nm)");
    let plot = resolve_spec(project.tree(), &spec);
    let measurer = TextMeasurer::default();
    let choice = FontChoice::default();

    let without_typst =
        render_to_string(&plot, (400, 300), &measurer).expect("export without Typst failed");
    let with_typst = render_to_string_with_typst(
        &plot,
        (400, 300),
        &measurer,
        &choice,
        stokesforge_render_svg::SvgTextMode::Outlines,
    )
    .expect("export with Typst failed");

    // The document remains a valid, non-empty SVG, in both cases.
    assert!(without_typst.trim_start().starts_with("<svg"));
    assert!(with_typst.trim_start().starts_with("<svg"));

    // The inlined Typst fragment is present: a **nested** `<svg>`, in
    // addition to the root tag that `SVGBackend` writes anyway in
    // both documents (hence the comparison by count, not by mere
    // presence).
    let count = |document: &str| document.matches("<svg").count();
    assert_eq!(
        count(&without_typst),
        1,
        "unexpected document without Typst"
    );
    assert!(
        count(&with_typst) >= 2,
        "no nested <svg> found in the Typst document:\n{with_typst}"
    );

    // No witness remains in the final document — `splice` replaced
    // all the witness rectangles it placed.
    assert!(
        !with_typst.contains("fill=\"#010203\""),
        "a Typst witness was not substituted:\n{with_typst}"
    );

    // The two documents are not identical: the plotted geometry
    // differs (width of the left tick area, measured by
    // Typst rather than by the `epaint` heuristic).
    assert_ne!(without_typst, with_typst);
}

/// The path without Typst is not affected by the existence of the feature:
/// [`render_to_string`] returns the same result as a call that would ignore
/// any formula label (no regression of the default path).
#[test]
fn render_to_string_ignores_the_formula_syntax_without_the_typst_call() {
    let project = Project::new("Typst export").expect("project");
    let spec = spec_with_label("$lambda$ (nm)");
    let plot = resolve_spec(project.tree(), &spec);
    let measurer = TextMeasurer::default();

    let document = render_to_string(&plot, (400, 300), &measurer).expect("export failed");
    assert!(
        document.contains("$lambda$"),
        "the source text must stay literal"
    );
    assert_eq!(
        document.matches("<svg").count(),
        1,
        "no nested <svg> must appear without the Typst call"
    );
}

/// Issue #34: a graph with Typst text exports to SVG, PDF and PNG. The PDF and
/// the PNG are derived from the SVG by `usvg`, which rejected the document as long as the
/// Typst fragment used `xlink:href` without declaring the prefix — the
/// defect this test would have seen. And the figure's text is no longer raw
/// `<text>`: no `$` remains in it, it is in Typst outlines.
#[test]
fn a_typst_graph_exports_to_svg_pdf_and_png() {
    use stokesforge_render_svg::{export_bytes, ExportFormat};
    let project = Project::new("Typst export").expect("project");
    let mut spec = spec_with_label("$lambda$ (nm)");
    spec.title = "Spectrum $Delta H$".to_owned();
    let plot = resolve_spec(project.tree(), &spec);
    let measurer = TextMeasurer::default();
    let choice = FontChoice::default();
    let export = |format| {
        export_bytes(&plot, (480, 360), &measurer, &choice, format)
            .unwrap_or_else(|error| panic!("export {format:?}: {error}"))
    };

    let svg = String::from_utf8(export(ExportFormat::Svg {
        text: stokesforge_render_svg::SvgTextMode::Text,
    }))
    .expect("SVG in UTF-8");
    for (start, _) in svg.match_indices("<text") {
        let end = svg[start..]
            .find("</text>")
            .map_or(svg.len(), |i| start + i);
        assert!(
            !svg[start..end].contains('$'),
            "raw dollar text in the export: {}",
            &svg[start..end]
        );
    }
    assert!(svg.contains("xmlns:xlink"), "xlink prefix not declared");

    let pdf = export(ExportFormat::Pdf);
    assert!(pdf.starts_with(b"%PDF"), "not a PDF");
    // The witness: the same graph without Typst gives another PDF.
    let raw = stokesforge_render_svg::render_to_pdf(&plot, (480, 360), &measurer).expect("raw PDF");
    assert_ne!(pdf, raw, "the PDF owes nothing to Typst");

    let png = export(ExportFormat::Png { scale: 2.0 });
    assert!(png.starts_with(b"\x89PNG"), "not a PNG");
    // Width in the IHDR header (bytes 16 to 19, big-endian).
    let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    assert_eq!(width, 960, "PNG not at scale 2");
}

/// #149: the grouped export gives, format by format, the same bytes as
/// the isolated export — it only avoids composing the figure three times.
/// Witnesses: the requested order is the returned order (an SVG is not a PNG), and
/// an empty list returns nothing.
#[test]
fn the_grouped_export_returns_the_same_bytes_as_the_isolated_export() {
    use stokesforge_render_svg::{export_bytes, export_bytes_many, ExportFormat};
    let project = Project::new("Grouped export").expect("project");
    let mut spec = spec_with_label("$lambda$ (nm)");
    spec.title = "Spectrum $Delta H$".to_owned();
    let plot = resolve_spec(project.tree(), &spec);
    let measurer = TextMeasurer::default();
    let choice = FontChoice::default();
    let formats = [
        ExportFormat::Png { scale: 1.0 },
        ExportFormat::Svg {
            text: stokesforge_render_svg::SvgTextMode::Text,
        },
        ExportFormat::Pdf,
    ];
    let grouped = export_bytes_many(&plot, (480, 360), &measurer, &choice, &formats)
        .expect("drawing")
        .into_iter()
        .map(|bytes| bytes.expect("conversion"))
        .collect::<Vec<_>>();
    assert_eq!(grouped.len(), 3);
    assert!(grouped[0].starts_with(b"\x89PNG"), "first: PNG");
    assert!(grouped[1].starts_with(b"<?xml") || grouped[1].starts_with(b"<svg"));
    assert!(grouped[2].starts_with(b"%PDF"), "third: PDF");
    for (format, bytes) in formats.iter().zip(&grouped) {
        let isolated =
            export_bytes(&plot, (480, 360), &measurer, &choice, *format).expect("export");
        assert_eq!(
            &isolated, bytes,
            "{format:?} differs from the isolated export"
        );
    }
    let empty = export_bytes_many(&plot, (480, 360), &measurer, &choice, &[]).expect("drawing");
    assert!(empty.is_empty());
}

/// Issues #77 and #78: the font and size set on a text zone
/// change the export — the axis title composed in Fira Sans 28 is not the one
/// composed in the graph's font, and the other zones do not change font.
#[test]
fn a_text_zones_font_changes_the_export() {
    let project = Project::new("Font per zone").expect("project");
    let mut spec = spec_with_label("Absorbance");
    let plot = resolve_spec(project.tree(), &spec);
    let measurer = TextMeasurer::default();
    let choice = FontChoice::default();
    let export = |plot: &stokesforge_core::resolve::ResolvedPlot<'_>| -> String {
        render_to_string_with_typst(
            plot,
            (500, 400),
            &measurer,
            &choice,
            stokesforge_render_svg::SvgTextMode::Outlines,
        )
        .expect("export")
    };
    let default = export(&plot);

    let font = stokesforge_plot::TextFont {
        family: "Fira Sans".to_owned(),
        size: Some(28.0),
        ..Default::default()
    };
    spec.title_font = font.clone();
    spec.title = "Title".to_owned();
    let mut panels = spec.panels.iter().cloned().collect::<Vec<_>>();
    panels[0].left.title_font = font;
    let spec = spec.with_panels(Panels::new(panels));
    let plot = resolve_spec(project.tree(), &spec);
    let set = export(&plot);
    assert_ne!(default, set, "the font and size changed nothing");
    if let Ok(path) = std::env::var("STOKESFORGE_TEST_SVG_OUT") {
        std::fs::write(path, &set).expect("writing the export");
    }
}

// ── #162: Typst text stays SVG text ──────────────────────────────────────

/// A graph with a title, axis titles, legend, formula and fraction.
fn rich_spec() -> PlotSpec {
    let mut panel = PanelSpec::at(0, 0);
    panel.left.label = "$lambda_\"max\"$ (nm)".to_owned();
    panel.bottom.label = "Time $a/b$".to_owned();
    let mut spec = PlotSpec::empty("").with_panels(Panels::new(vec![panel]));
    spec.title = "Spectrum alpha".to_owned();
    spec
}

fn svg_mode(spec: &PlotSpec, mode: stokesforge_render_svg::SvgTextMode) -> String {
    let project = Project::new("Text").expect("project");
    let plot = resolve_spec(project.tree(), spec);
    render_to_string_with_typst(
        &plot,
        (480, 360),
        &TextMeasurer::default(),
        &FontChoice::default(),
        mode,
    )
    .expect("export")
}

/// The contents of a document's `<text>` elements, concatenated.
fn texts(svg: &str) -> String {
    let mut out = String::new();
    for (start, _) in svg.match_indices("<text") {
        let Some(open_end) = svg[start..].find('>') else {
            continue;
        };
        let end = svg[start..]
            .find("</text>")
            .map_or(svg.len(), |i| start + i);
        out.push_str(&svg[start + open_end + 1..end]);
        out.push('\n');
    }
    out
}

#[test]
fn typst_text_comes_out_as_svg_text_and_the_geometry_does_not_move() {
    use stokesforge_render_svg::SvgTextMode::{Outlines, Text};
    let spec = rich_spec();
    let text = svg_mode(&spec, Text);
    let outlines = svg_mode(&spec, Outlines);

    let content = texts(&text);
    for expected in ["Spectrum", "alpha", "Time", "nm"] {
        assert!(
            content.contains(expected) || content.contains(&expected.chars().collect::<String>()),
            "{expected:?} missing from the <text>s:\n{content}"
        );
    }
    // The `lambda` formula comes out as the Unicode character (or, failing
    // that, as an outline), never as the `lambda` source.
    assert!(!content.contains("lambda"), "raw Typst source: {content}");
    // A named family with a generic fallback, never an `@font-face`.
    assert!(text.contains("font-family=\"'Noto Sans', sans-serif\""));
    assert!(!text.contains("@font-face"));

    // Outlines mode writes no text, ticks included.
    assert!(
        !outlines.contains("<text"),
        "a <text> remains in outlines mode:\n{outlines}"
    );
    // Same window, same frame: the figure does not move from one mode to the other.
    let frame = |svg: &str| svg.lines().next().map(str::to_owned);
    assert_eq!(frame(&text), frame(&outlines));
}

/// The ticks carry the graph's family, like the Typst texts.
#[test]
fn the_ticks_carry_the_graphs_font() {
    use stokesforge_render::{FontChoice, FontSet};
    use stokesforge_render_svg::SvgTextMode::Text;
    let project = Project::new("Font").expect("project");
    let spec = rich_spec();
    let plot = resolve_spec(project.tree(), &spec);
    for set in FontSet::ALL {
        let svg = render_to_string_with_typst(
            &plot,
            (480, 360),
            &TextMeasurer::with_font_choice(1.0, &FontChoice::Embedded(set)),
            &FontChoice::Embedded(set),
            Text,
        )
        .expect("export");
        assert!(
            !svg.contains("font-family=\"sans-serif\""),
            "generic tick with {set:?}"
        );
        // Plotters escapes the attribute's apostrophes.
        let family = format!(
            "font-family=\"&apos;{}&apos;, sans-serif\"",
            set.sans_family_name()
        );
        assert!(svg.contains(&family), "{family} missing with {set:?}");
    }
}

/// A glyph with no Unicode character (stretched delimiter of a large
/// fraction) goes back to an outline: a `<path>` with a glyph transformation.
#[test]
fn a_stretched_delimiter_goes_back_to_an_outline() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let mut spec = rich_spec();
    spec.title = "$ lr(( a/b )) $".to_owned();
    let svg = svg_mode(&spec, Text);
    assert!(
        svg.contains("<path transform=\"translate("),
        "no outline glyph for a stretched delimiter:\n{svg}"
    );
}

/// The PDF derived from text mode contains real, extractable text.
#[test]
fn the_pdf_contains_extractable_text() {
    use stokesforge_render_svg::{export_bytes, ExportFormat};
    let project = Project::new("PDF").expect("project");
    let spec = rich_spec();
    let plot = resolve_spec(project.tree(), &spec);
    let pdf = export_bytes(
        &plot,
        (480, 360),
        &TextMeasurer::default(),
        &FontChoice::default(),
        ExportFormat::Pdf,
    )
    .expect("PDF");
    let document = lopdf::Document::load_mem(&pdf).expect("readable PDF");
    let page = *document.get_pages().keys().next().expect("one page");
    let extracted: String = document
        .extract_text(&[page])
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    assert!(
        extracted.contains("Time") && extracted.contains("Spectrum"),
        "PDF text not extractable: {extracted:?}"
    );
}

// ── #545: the graph font and text scale ──────────────────────────────────

/// The opening tag of the `<text>` element whose content is `content`
/// (Plotters writes it on its own line, Typst right after the tag).
fn text_tag<'a>(svg: &'a str, content: &str) -> Option<&'a str> {
    let end = svg
        .find(&format!("\n{content}\n</text>"))
        .or_else(|| svg.find(&format!("{content}</text>")))?;
    let start = svg[..end].rfind("<text")?;
    Some(&svg[start..end])
}

/// One attribute of `tag`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let from = tag.find(&format!("{name}=\""))? + name.len() + 2;
    Some(&tag[from..from + tag[from..].find('"')?])
}

/// The `font-family` of the `<text>` element whose content is `content`.
fn family_of(svg: &str, content: &str) -> Option<String> {
    attribute(text_tag(svg, content)?, "font-family").map(str::to_owned)
}

/// Witnesses: the graph family ignored (title stays Noto), a local family
/// overridden by the graph's, the ticks' family hard-coded to Noto.
#[test]
fn the_graph_font_reaches_every_text_and_a_local_family_wins() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let mut spec = rich_spec();
    spec.text_font = "Libertinus Sans".into();
    let svg = svg_mode(&spec, Text);
    for content in ["Spectrumalpha", "Time", "0.3"] {
        let family = family_of(&svg, content).unwrap_or_else(|| panic!("{content} missing"));
        assert!(family.contains("Libertinus Sans"), "{content}: {family}");
    }
    spec.title_font.family = "Fira Sans".into();
    let svg = svg_mode(&spec, Text);
    assert!(family_of(&svg, "Spectrumalpha")
        .unwrap()
        .contains("Fira Sans"));
    assert!(family_of(&svg, "Time").unwrap().contains("Libertinus Sans"));
    // No graph font: the default family, as before.
    let svg = svg_mode(&rich_spec(), Text);
    assert!(family_of(&svg, "0.3").unwrap().contains("Noto Sans"));
}

/// Scale 150 % grows an Auto text and leaves a hand-set size alone: what is
/// typed is what is drawn (#545, after the trial); 100 % is the export of a
/// graph with no setting, byte for byte.
#[test]
fn the_text_scale_resizes_auto_texts_only() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let size_of = |svg: &str, content: &str| -> f64 {
        let tag = text_tag(svg, content).expect(content);
        attribute(tag, "font-size").expect("size").parse().unwrap()
    };
    let plain = svg_mode(&rich_spec(), Text);
    let mut spec = rich_spec();
    spec.text_scale = Some(1.5);
    let scaled = svg_mode(&spec, Text);
    let ratio = size_of(&scaled, "0.3") / size_of(&plain, "0.3");
    assert!((ratio - 1.5).abs() < 0.02, "tick ratio {ratio}");
    let ratio = size_of(&scaled, "Spectrumalpha") / size_of(&plain, "Spectrumalpha");
    assert!(ratio > 1.3, "title ratio {ratio}");
    spec.title_font.size = Some(10.0);
    let by_hand = svg_mode(&spec, Text);
    let hand = size_of(&by_hand, "Spectrumalpha");
    let alone = {
        let mut spec = rich_spec();
        spec.title_font.size = Some(10.0);
        size_of(&svg_mode(&spec, Text), "Spectrumalpha")
    };
    assert!(
        (hand - alone).abs() < 1e-6,
        "hand-set size scaled: {hand} vs {alone}"
    );
    spec.text_scale = Some(1.0);
    spec.title_font.size = None;
    assert_eq!(svg_mode(&spec, Text), plain);
}

/// A tick label size is per axis (#545): only the left axis numbers change,
/// at exactly the typed size even under a 150 % scale; the bottom ones keep
/// the Auto size times the scale. Witness: the size read from the graph
/// instead of the axis (the bottom numbers change too), or multiplied by the
/// scale (the left ones read 30).
#[test]
fn a_tick_label_size_is_set_per_axis_and_is_absolute() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let sizes_of = |svg: &str| -> Vec<(String, f64)> {
        let mut out = Vec::new();
        for (start, _) in svg.match_indices("<text") {
            let end = svg[start..]
                .find("</text>")
                .map_or(svg.len(), |i| start + i);
            let tag = &svg[start..end];
            let content = tag[tag.find('>').unwrap() + 1..].trim().to_owned();
            if let Some(size) = attribute(tag, "font-size").and_then(|s| s.parse().ok()) {
                out.push((content, size));
            }
        }
        out
    };
    let build = |left: Option<f64>| {
        let mut spec = rich_spec();
        spec.text_scale = Some(1.5);
        spec.panels = Panels::new(vec![{
            let mut panel = spec.panels[0].clone();
            panel.left.auto_range = false;
            panel.left.range_min = Some(0.0);
            panel.left.range_max = Some(1000.0);
            panel.left.tick_label_size = left;
            panel
        }]);
        sizes_of(&svg_mode(&spec, Text))
    };
    let (auto, by_hand) = (build(None), build(Some(20.0)));
    let is_left = |content: &str| content.parse::<f64>().is_ok_and(|v| v >= 100.0);
    let is_bottom = |content: &str| content.parse::<f64>().is_ok_and(|v| v < 1.0 && v > 0.0);
    let left_auto: Vec<_> = auto.iter().filter(|(c, _)| is_left(c)).collect();
    assert!(!left_auto.is_empty(), "{auto:?}");
    // The export scales points to its own unit: k = drawn / typed.
    let k = left_auto[0].1 / 21.0;
    assert!(
        left_auto.iter().all(|(_, s)| (s / k - 21.0).abs() < 0.5),
        "{left_auto:?}"
    );
    let left_hand: Vec<_> = by_hand.iter().filter(|(c, _)| is_left(c)).collect();
    assert!(!left_hand.is_empty());
    assert!(
        left_hand.iter().all(|(_, s)| (s / k - 20.0).abs() < 0.5),
        "{left_hand:?}"
    );
    let bottom = |all: &[(String, f64)]| -> Vec<f64> {
        all.iter()
            .filter(|(c, _)| is_bottom(c))
            .map(|(_, s)| *s)
            .collect()
    };
    assert!(!bottom(&auto).is_empty());
    assert_eq!(bottom(&auto), bottom(&by_hand));
}

/// The tick count is chosen from the room the numbers take, measured at the
/// resolved tick size: larger text, fewer numbers. At 300 % the plot area keeps
/// its size and the numbers are three times as wide, so no more than ten texts
/// are drawn (title and axis title included); measured at the built-in size, 13
/// would be. Witness: the count measured at `LABEL_SIZE`.
#[test]
fn a_larger_text_scale_thins_the_ticks_out() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let texts = |scale: Option<f64>| {
        let mut spec = rich_spec();
        // Stored frames: the plot area keeps its size whatever the bands do,
        // so only the measure of the numbers can change the count.
        spec.frame_widths = vec![300.0];
        spec.frame_heights = vec![200.0];
        spec.text_scale = scale;
        svg_mode(&spec, Text).matches("<text").count()
    };
    let (plain, scaled) = (texts(None), texts(Some(3.0)));
    assert!(scaled < plain, "{scaled} texts at 300 %, {plain} at 100 %");
    assert!(scaled <= 10, "{scaled} texts at 300 %");
}

/// A proportional system family with a regular and a bold face, if the machine
/// has one (#574).
fn system_family_with_bold() -> Option<String> {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    let mut names: Vec<String> = database
        .faces()
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .collect();
    names.sort();
    names.dedup();
    names.into_iter().find(|name| {
        let faces: Vec<_> = database
            .faces()
            .filter(|face| face.families.iter().any(|(family, _)| family == name))
            .collect();
        faces
            .iter()
            .any(|f| f.weight.0 <= 400 && f.style == fontdb::Style::Normal)
            && faces
                .iter()
                .any(|f| f.weight.0 >= 600 && f.style == fontdb::Style::Normal)
    })
}

/// #574: a bold title in an installed system font is written with weight 700
/// in the SVG text, not 400 (only the Regular face used to reach Typst).
#[test]
fn a_bold_title_in_a_system_font_is_exported_bold() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let Some(family) = system_family_with_bold() else {
        eprintln!("no system family with a bold face: test skipped");
        return;
    };
    eprintln!("system family used: {family}");
    let mut spec = rich_spec();
    spec.title = format!("#text(font: \"{family}\")[#strong[Boldtitle]]");
    let svg = svg_mode(&spec, Text);
    let tag = text_tag(&svg, "Boldtitle").expect("title missing");
    assert_eq!(attribute(tag, "font-weight"), Some("700"), "{tag}");
    assert!(
        attribute(tag, "font-family").unwrap().contains(&family),
        "{tag}"
    );
    spec.title = format!("#text(font: \"{family}\")[Plaintitle]");
    let svg = svg_mode(&spec, Text);
    let tag = text_tag(&svg, "Plaintitle").expect("title missing");
    assert_eq!(attribute(tag, "font-weight"), None, "{tag}");
}

/// #584: a bold title in the embedded Fira Sans (the graph font, no
/// `#text(font:)`) is written with weight 700 and the family Fira Sans.
#[test]
fn a_bold_title_in_an_embedded_family_is_exported_bold() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let mut spec = rich_spec();
    spec.text_font = "Fira Sans".to_owned();
    spec.title = "#strong[Boldtitle]".to_owned();
    let svg = svg_mode(&spec, Text);
    let tag = text_tag(&svg, "Boldtitle").expect("title missing");
    assert_eq!(attribute(tag, "font-weight"), Some("700"), "{tag}");
    assert!(
        attribute(tag, "font-family").unwrap().contains("Fira Sans"),
        "{tag}"
    );
}

/// #586: the weight written in Text mode is the one Typst draws: a bold word in
/// the default variable font (file weight 400) is exported as 700.
#[test]
fn a_bold_title_in_the_default_font_is_exported_bold() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let mut spec = rich_spec();
    spec.title = "#strong[Boldtitle]".into();
    let svg = svg_mode(&spec, Text);
    let tag = text_tag(&svg, "Boldtitle").expect("title missing");
    assert_eq!(attribute(tag, "font-weight"), Some("700"), "{tag}");
}

/// #586: a plain title in the default font writes no weight and no style.
#[test]
fn a_plain_title_in_the_default_font_writes_no_weight() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let mut spec = rich_spec();
    spec.title = "Plaintitle".into();
    let svg = svg_mode(&spec, Text);
    let tag = text_tag(&svg, "Plaintitle").expect("title missing");
    assert_eq!(attribute(tag, "font-weight"), None, "{tag}");
    assert_eq!(attribute(tag, "font-style"), None, "{tag}");
}

/// #586: bold italic keeps both (the italic comes from a separate file).
#[test]
fn a_bold_italic_title_in_the_default_font_keeps_weight_and_style() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let mut spec = rich_spec();
    spec.title = "#strong[#emph[Bolditalic]]".into();
    let svg = svg_mode(&spec, Text);
    let tag = text_tag(&svg, "Bolditalic").expect("title missing");
    assert_eq!(attribute(tag, "font-weight"), Some("700"), "{tag}");
    assert_eq!(attribute(tag, "font-style"), Some("italic"), "{tag}");
}

/// #586: an intermediate weight is written as such, not rounded to bold/regular.
#[test]
fn a_light_title_in_the_default_font_is_exported_with_weight_300() {
    use stokesforge_render_svg::SvgTextMode::Text;
    let mut spec = rich_spec();
    spec.title = "#text(weight: \"light\")[Lighttitle]".into();
    let svg = svg_mode(&spec, Text);
    let tag = text_tag(&svg, "Lighttitle").expect("title missing");
    assert_eq!(attribute(tag, "font-weight"), Some("300"), "{tag}");
}

// ── #586: variable-font weight reaches the PDF ───────────────────────────

/// The PDF of a figure whose title is `title` (default font).
fn pdf_with_title(title: &str) -> Vec<u8> {
    use stokesforge_render_svg::{export_bytes, ExportFormat};
    let project = Project::new("PDF weight").expect("project");
    let mut spec = rich_spec();
    spec.title = title.into();
    let plot = resolve_spec(project.tree(), &spec);
    export_bytes(
        &plot,
        (480, 360),
        &TextMeasurer::default(),
        &FontChoice::default(),
        ExportFormat::Pdf,
    )
    .expect("PDF")
}

/// The text fonts of a PDF whose name says Noto Sans (the math font, which is
/// another font, is left out), each as its width per character: the `/W` widths
/// of its CID font read through its `/ToUnicode` map.
fn noto_fonts(pdf: &[u8]) -> Vec<std::collections::HashMap<char, i64>> {
    use lopdf::Object;
    let doc = lopdf::Document::load_mem(pdf).expect("readable PDF");
    let mut fonts = Vec::new();
    for object in doc.objects.values() {
        let Ok(font) = object.as_dict() else { continue };
        if font.get(b"Subtype").ok().and_then(|s| s.as_name().ok()) != Some(b"Type0") {
            continue;
        }
        let name = font
            .get(b"BaseFont")
            .ok()
            .and_then(|n| n.as_name().ok())
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .unwrap_or_default();
        if !name.contains("NotoSans") || name.contains("Math") {
            continue;
        }
        let deref = |object: &Object| doc.dereference(object).expect("reference").1.clone();
        let descendant = match font.get(b"DescendantFonts").expect("descendant") {
            Object::Array(items) => deref(&items[0]),
            other => deref(other),
        };
        let widths = descendant
            .as_dict()
            .and_then(|d| d.get(b"W"))
            .expect("/W")
            .as_array()
            .expect("/W array")
            .clone();
        // `/W`: either `first [w w w]` or `first last w`.
        let mut by_cid = std::collections::HashMap::new();
        let mut at = 0;
        while at < widths.len() {
            let first = widths[at].as_i64().expect("first CID");
            match &widths[at + 1] {
                Object::Array(list) => {
                    for (offset, width) in list.iter().enumerate() {
                        by_cid.insert(first + offset as i64, width.as_i64().expect("width"));
                    }
                    at += 2;
                }
                last => {
                    let last = last.as_i64().expect("last CID");
                    let width = widths[at + 2].as_i64().expect("width");
                    for cid in first..=last {
                        by_cid.insert(cid, width);
                    }
                    at += 3;
                }
            }
        }
        let map = deref(font.get(b"ToUnicode").expect("/ToUnicode"));
        let map = String::from_utf8_lossy(
            &map.as_stream()
                .expect("stream")
                .decompressed_content()
                .expect("decoded"),
        )
        .into_owned();
        let mut by_char = std::collections::HashMap::new();
        for line in map.lines() {
            // `<0001> <0042>`: the CID, then one BMP character.
            let parts: Vec<&str> = line.split_whitespace().collect();
            if let [cid, unicode] = parts[..] {
                let hex = |text: &str| {
                    text.strip_prefix('<')
                        .and_then(|t| t.strip_suffix('>'))
                        .filter(|t| t.len() == 4)
                        .and_then(|t| u32::from_str_radix(t, 16).ok())
                };
                if let (Some(cid), Some(unicode)) = (hex(cid), hex(unicode)) {
                    if let (Some(width), Some(c)) =
                        (by_cid.get(&(cid as i64)), char::from_u32(unicode))
                    {
                        by_char.insert(c, *width);
                    }
                }
            }
        }
        fonts.push(by_char);
    }
    fonts
}

/// #586: a bold word in the default variable font reaches the PDF as a second
/// Noto Sans face (the bold instance), wider than the regular one for each
/// letter, and both words stay selectable text. `svg2pdf` embedded the default
/// instance whatever the weight.
#[test]
fn a_bold_title_in_the_default_font_is_bold_in_the_pdf() {
    let pdf = pdf_with_title("Bold *Bold*");
    let fonts = noto_fonts(&pdf);
    assert_eq!(fonts.len(), 2, "regular and bold instances: {fonts:?}");
    for letter in ['B', 'o', 'l', 'd'] {
        let (a, b) = (fonts[0][&letter], fonts[1][&letter]);
        assert_ne!(a, b, "'{letter}' has the same width in both fonts");
    }
    let wider = |i: usize| {
        ['B', 'o', 'l', 'd']
            .iter()
            .all(|l| fonts[i][l] > fonts[1 - i][l])
    };
    assert!(
        wider(0) || wider(1),
        "one font must be wider than the other for every letter: {fonts:?}"
    );
    let document = lopdf::Document::load_mem(&pdf).expect("readable PDF");
    let page = *document.get_pages().keys().next().expect("one page");
    // `lopdf` yields one line per glyph run: squeeze the whitespace.
    let extracted: String = document
        .extract_text(&[page])
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    assert_eq!(
        extracted.matches("Bold").count(),
        2,
        "both words must be extractable: {extracted:?}"
    );
}

/// #586: a plain title adds no second face: the PDF embeds the one instance.
#[test]
fn a_plain_title_in_the_default_font_embeds_one_noto_face() {
    let fonts = noto_fonts(&pdf_with_title("Plain Plain"));
    assert_eq!(fonts.len(), 1, "one regular instance: {fonts:?}");
}

/// #584 on top of #586: a bold italic word in the embedded Fira Sans reaches
/// the PDF with its own face, not the regular one (Fira Sans is not installed
/// on the test machines, so only the embedded faces can provide it).
#[test]
fn a_bold_italic_fira_word_embeds_the_bold_italic_face_in_the_pdf() {
    let pdf = pdf_with_title("#text(font: \"Fira Sans\")[#strong[#emph[Boldtitle]]]");
    let doc = lopdf::Document::load_mem(&pdf).expect("readable PDF");
    let names: Vec<String> = doc
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .filter_map(|font| font.get(b"BaseFont").ok()?.as_name().ok())
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect();
    assert!(
        names
            .iter()
            .any(|name| name.contains("FiraSans-BoldItalic")),
        "{names:?}"
    );
}
