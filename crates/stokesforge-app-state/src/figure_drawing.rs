//! The LibreOffice drawing of a copied figure (#576, #577): a flat ODF drawing
//! that holds one frame. Impress and Draw keep byte for byte what a pasted
//! drawing carries: the StokesForge OLE object (#610, `draw:object-ole`, which
//! **must come first**: measured, with the picture first the object is lost),
//! then its plain preview picture.

use stokesforge_persistence::graph_payload::{base64_encode, GraphPayloadError};
use stokesforge_persistence::ole_object;

/// A drawing holding the object that carries `payload` (an envelope of
/// `graph_payload`) shown as `preview` (the bytes of a file of type `mime`,
/// without payload), `size` being the size of the figure in points.
pub fn drawing_document(
    payload: &[u8],
    mime: &str,
    preview: &[u8],
    size: (u32, u32),
) -> Result<Vec<u8>, GraphPayloadError> {
    let object = ole_object::write(payload)?;
    let (width, height) = size;
    Ok(format!(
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
            r#"<draw:object-ole><office:binary-data>{object}</office:binary-data></draw:object-ole>"#,
            r#"<draw:image draw:mime-type="{mime}">"#,
            r#"<office:binary-data>{preview}</office:binary-data>"#,
            r#"</draw:image></draw:frame>"#,
            r#"</draw:page></office:drawing></office:body></office:document>"#,
        ),
        width = width,
        height = height,
        mime = mime,
        object = base64_encode(&object),
        preview = base64_encode(preview),
    )
    .into_bytes())
}
