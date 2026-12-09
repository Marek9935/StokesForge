//! The LibreOffice drawing of a copied figure (#576): a flat ODF drawing that
//! holds one picture. Impress and Draw re-encode a pasted `image/png` or
//! `image/svg+xml`, but keep byte for byte the picture of a pasted drawing,
//! hence the data it carries.

use stokesforge_persistence::graph_payload::base64_encode;

/// A drawing holding `image` (the bytes of a file of type `mime`), `size`
/// being the size of the figure in points.
pub fn drawing_document(mime: &str, image: &[u8], size: (u32, u32)) -> Vec<u8> {
    let (width, height) = size;
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            "\n",
            r#"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0""#,
            r#" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0""#,
            r#" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#,
            r#" office:version="1.3""#,
            r#" office:mimetype="application/vnd.oasis.opendocument.graphics">"#,
            r#"<office:body><office:drawing><draw:page draw:name="page1">"#,
            r#"<draw:frame svg:x="2cm" svg:y="2cm" svg:width="{width}pt" svg:height="{height}pt">"#,
            r#"<draw:image draw:mime-type="{mime}">"#,
            r#"<office:binary-data>{data}</office:binary-data>"#,
            r#"</draw:image></draw:frame>"#,
            r#"</draw:page></office:drawing></office:body></office:document>"#,
        ),
        width = width,
        height = height,
        mime = mime,
        data = base64_encode(image),
    )
    .into_bytes()
}
