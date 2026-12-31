//! Graph payload (#576): the data a copied figure carries inside its SVG
//! bytes, to be read back years later. Written into SVG only since #688; a PNG
//! written by an older version is still read. Pure bytes: no file, no
//! clipboard, no interface.
//!
//! ```text
//! envelope  "SFGP" | PAYLOAD_VERSION u32 LE | a complete .stf
//! SVG       <metadata id="stokesforge-graph-payload">base64(envelope)</metadata>
//! PNG       iTXt chunk "StokesForge Graph", text = base64(envelope), before IEND
//! ```
//!
//! The `.stf` inside is a small project holding only the nodes the caller
//! chose (see [`build`]). Format and version rules: `docs/persistence.md`,
//! « Graph payload (#576) ».

use std::path::Path;

use serde::Serialize;
use stokesforge_core::{
    same_name_ignoring_case, CopyInsertion, CoreError, NodeCopy, NodeId, Project, Tree,
};
use stokesforge_plot::PlotSpec;

use crate::clipboard::MAX_OBJECT_CLIPBOARD_BYTES;
use crate::schema::MAGIC;
use crate::{file_body, read_stf, LoadReport, PersistenceError, ViewTables, DEFAULT_MAX_CELLS};

/// Version of the envelope. It goes up when the envelope changes; the `.stf`
/// inside keeps its own format version.
pub const PAYLOAD_VERSION: u32 = 1;

pub(crate) const ENVELOPE_MAGIC: &[u8; 4] = b"SFGP";
const HEADER_BYTES: usize = 8;
const ROOT_NAME: &str = "Project";
/// Stands for the path in the errors of the content.
const SOURCE: &str = "graph payload";
const SVG_OPEN: &[u8] = b"<metadata id=\"stokesforge-graph-payload\">";
const SVG_CLOSE: &[u8] = b"</metadata>";
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const PNG_KEYWORD: &[u8] = b"StokesForge Graph\0";

/// Why a payload could not be built, embedded or read.
#[derive(Debug, thiserror::Error)]
pub enum GraphPayloadError {
    /// The envelope was written by a newer version. A newer `.stf` inside a
    /// known envelope is [`Content`](Self::Content).
    #[error("graph payload of a newer version (envelope {found}, reader supports {supported})")]
    NewerVersion {
        /// Version found.
        found: u32,
        /// Highest version this reader knows.
        supported: u32,
    },
    /// The payload does not fit under the cap, counted on its base64 text.
    #[error("graph payload exceeds {limit} bytes")]
    TooLarge {
        /// Cap in force, in bytes of base64 text.
        limit: usize,
    },
    /// Damaged image, base64 or envelope.
    #[error("malformed graph payload: {0}")]
    Malformed(&'static str),
    /// The chosen nodes could not be copied into a project.
    #[error("graph payload cannot be built: {0}")]
    Build(#[from] CoreError),
    /// The project inside could not be written or read.
    #[error("graph payload content: {0}")]
    Content(#[from] PersistenceError),
}

/// Envelope bytes holding the nodes `ids` of `project` (the graph and the
/// books it reads, chosen by the caller; none nested in another). They are
/// inserted at the root of a new project, with their formulas, calculations
/// and linked transposed sheets whose ends are all among them. A column a
/// graph reads outside `ids` travels frozen in a hidden workbook. Project
/// themes, saved colors and view tables are not carried.
pub fn build(project: &Project, ids: &[NodeId]) -> Result<Vec<u8>, GraphPayloadError> {
    build_with_limit(project, ids, MAX_OBJECT_CLIPBOARD_BYTES)
}

/// [`build`] with an explicit cap, in bytes of the base64 text.
pub fn build_with_limit(
    project: &Project,
    ids: &[NodeId],
    limit: usize,
) -> Result<Vec<u8>, GraphPayloadError> {
    build_from(project.tree(), ids, None, false, limit)
}

/// The payload of a copied figure: `graph` with `shown` as its spec (the
/// framing of the image) and every workbook it reads or depends on
/// ([`Tree::books_read_by_graph`]).
pub fn build_graph(
    tree: &Tree,
    graph: NodeId,
    shown: &PlotSpec,
    limit: usize,
) -> Result<Vec<u8>, GraphPayloadError> {
    let mut ids = vec![graph];
    ids.extend(tree.books_read_by_graph(graph));
    build_from(tree, &ids, Some((graph, shown)), true, limit)
}

/// The payload of a whole project, as it is (#577): the "edit this object"
/// mode sends back everything its window holds, added graphs, workbooks,
/// folders, project themes and saved colors included. Nothing is selected or
/// reframed; the caller names the figure's graph apart.
pub fn build_project(
    tree: &std::sync::Arc<Tree>,
    document_graph: NodeId,
    limit: usize,
) -> Result<Vec<u8>, GraphPayloadError> {
    let project = Project::from_tree(std::sync::Arc::clone(tree), 0);
    let mut out = Bounded {
        bytes: Vec::new(),
        limit: envelope_limit(limit),
        full: false,
    };
    let written = write_envelope(&project, &mut out, Some(document_graph));
    if out.full {
        return Err(GraphPayloadError::TooLarge { limit });
    }
    written?;
    Ok(out.bytes)
}

fn build_from(
    tree: &Tree,
    ids: &[NodeId],
    shown: Option<(NodeId, &PlotSpec)>,
    mark_graph: bool,
    limit: usize,
) -> Result<Vec<u8>, GraphPayloadError> {
    if ids.is_empty() {
        return Err(GraphPayloadError::Malformed("no node to carry"));
    }
    let mut carried = Project::new(ROOT_NAME)?;
    let parent = carried.root();
    let mut items: Vec<CopyInsertion> = Vec::with_capacity(ids.len());
    for mut copy in NodeCopy::capture_all(tree, ids)? {
        if let Some((graph, spec)) = shown {
            copy = copy.with_graph_spec(graph, spec.clone());
        }
        let name = free_name(copy.root().name(), &items);
        items.push(CopyInsertion {
            parent,
            // External: nothing may keep an identifier of the source project,
            // which would name an unrelated node here.
            copy: copy.into_external(),
            name,
        });
    }
    carried.insert_copies(&items)?;

    let mut out = Bounded {
        bytes: Vec::new(),
        limit: envelope_limit(limit),
        full: false,
    };
    // The graph the image shows is the first node carried (`build_graph`): the
    // document that holds the object reopens that one (#577).
    let marked = if mark_graph {
        items.first().and_then(|first| {
            carried
                .tree()
                .child_by_name(parent, &first.name)
                .ok()
                .flatten()
        })
    } else {
        None
    };
    let written = write_envelope(&carried, &mut out, marked);
    if out.full {
        return Err(GraphPayloadError::TooLarge { limit });
    }
    written?;
    Ok(out.bytes)
}

/// Two chosen nodes of different folders may share a name; at the root of the
/// carried project they cannot.
fn free_name(name: &str, taken: &[CopyInsertion]) -> String {
    let mut candidate = name.to_string();
    let mut number = 1;
    while taken
        .iter()
        .any(|item| same_name_ignoring_case(&item.name, &candidate))
    {
        number += 1;
        candidate = format!("{} {number}", name.chars().take(230).collect::<String>());
    }
    candidate
}

fn write_envelope(
    project: &Project,
    out: &mut Bounded,
    document_graph: Option<NodeId>,
) -> Result<(), GraphPayloadError> {
    use std::io::Write;
    let io = |source| PersistenceError::Io {
        path: SOURCE.into(),
        source,
    };
    out.write_all(ENVELOPE_MAGIC).map_err(io)?;
    out.write_all(&PAYLOAD_VERSION.to_le_bytes()).map_err(io)?;
    out.write_all(MAGIC).map_err(io)?;
    let body = file_body(project, &ViewTables::default(), 0, document_graph);
    out.write_all(&body.format_version().to_le_bytes())
        .map_err(io)?;
    body.serialize(&mut rmp_serde::Serializer::new(out).with_struct_map())
        .map_err(|source| io(std::io::Error::other(source)))?;
    Ok(())
}

/// Reads envelope bytes (from [`extract`]) back into a project, with the
/// report of what the reading had to drop.
pub fn decode(payload: &[u8]) -> Result<(Project, LoadReport), GraphPayloadError> {
    decode_named(payload, Path::new(SOURCE))
}

/// [`decode`] with the file the payload came from, named by the errors of the
/// content.
pub fn decode_named(
    payload: &[u8],
    source: &Path,
) -> Result<(Project, LoadReport), GraphPayloadError> {
    let (project, report, _) = decode_marked(payload, source)?;
    Ok((project, report))
}

/// [`decode_named`], and the graph the payload marks as the one a document
/// shows, as the file says it (`None` when it says nothing).
fn decode_marked(
    payload: &[u8],
    source: &Path,
) -> Result<(Project, LoadReport, Option<NodeId>), GraphPayloadError> {
    if payload.len() > envelope_limit(MAX_OBJECT_CLIPBOARD_BYTES) {
        return Err(GraphPayloadError::TooLarge {
            limit: MAX_OBJECT_CLIPBOARD_BYTES,
        });
    }
    let Some((header, content)) = payload.split_first_chunk::<HEADER_BYTES>() else {
        return Err(GraphPayloadError::Malformed("truncated envelope"));
    };
    if &header[..4] != ENVELOPE_MAGIC {
        return Err(GraphPayloadError::Malformed("not a graph payload"));
    }
    let version = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    if version == 0 {
        return Err(GraphPayloadError::Malformed("envelope version 0"));
    }
    if version > PAYLOAD_VERSION {
        return Err(GraphPayloadError::NewerVersion {
            found: version,
            supported: PAYLOAD_VERSION,
        });
    }
    let (project, _view, report, _counter, marked) = read_stf(content, source, DEFAULT_MAX_CELLS)?;
    Ok((project, report, marked))
}

/// THE reading of the graph a document of another program shows, shared by
/// File ▸ Open of an image, the "edit this object" mode and the Office
/// integrations (#577, #578, #579): the graph the payload marks
/// (`document_graph`, written by Copy Graph with Data, Include data and the
/// updates of the mode) if it names a graph, else the first graph in project
/// order. `None` when the payload holds no graph. The fallback serves reading
/// only: a graph the user deleted is not replaced by another one when updating.
pub fn decode_document(
    payload: &[u8],
    source: &Path,
) -> Result<(Project, LoadReport, Option<NodeId>), GraphPayloadError> {
    let (project, report, marked) = decode_marked(payload, source)?;
    let tree = project.tree();
    let is_graph = |id: &NodeId| {
        tree.node(*id)
            .is_some_and(|node| matches!(node.kind(), stokesforge_core::NodeKind::Graph { .. }))
    };
    let graph = marked
        .filter(is_graph)
        .or_else(|| tree.walk_all().into_iter().find(is_graph));
    Ok((project, report, graph))
}

/// `svg` with `payload` in a `<metadata>` element, first child of the root.
pub fn embed_svg(svg: &[u8], payload: &[u8]) -> Result<Vec<u8>, GraphPayloadError> {
    let at = svg_root_end(svg).ok_or(GraphPayloadError::Malformed("no <svg> root element"))?;
    let text = base64_encode(payload);
    Ok([&svg[..at], SVG_OPEN, text.as_bytes(), SVG_CLOSE, &svg[at..]].concat())
}

/// `png` with `payload` in one `iTXt` chunk before `IEND`; a payload already
/// there is replaced. The other chunks are untouched.
///
/// No writer since #688: it builds an old-version PNG for the reading tests.
/// Removed for 2.0.0.
#[doc(hidden)]
pub fn embed_png(png: &[u8], payload: &[u8]) -> Result<Vec<u8>, GraphPayloadError> {
    let mut rest = png
        .strip_prefix(PNG_SIGNATURE)
        .ok_or(GraphPayloadError::Malformed("not a PNG"))?;
    let text = base64_encode(payload);
    // Keyword, uncompressed (flag, method), empty language and translation.
    let data = [PNG_KEYWORD, &[0, 0, 0, 0], text.as_bytes()].concat();
    let length = u32::try_from(data.len()).map_err(|_| GraphPayloadError::TooLarge {
        limit: MAX_OBJECT_CLIPBOARD_BYTES,
    })?;
    let mut out = Vec::with_capacity(png.len() + data.len() + 12);
    out.extend_from_slice(PNG_SIGNATURE);
    loop {
        let chunk = next_chunk(&mut rest)?;
        if chunk.kind == b"IEND" {
            let start = out.len() + 4;
            out.extend_from_slice(&length.to_be_bytes());
            out.extend_from_slice(b"iTXt");
            out.extend_from_slice(&data);
            let crc = crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
            out.extend_from_slice(chunk.whole);
            out.extend_from_slice(rest);
            return Ok(out);
        }
        if !chunk.is_payload() {
            out.extend_from_slice(chunk.whole);
        }
    }
}

/// The envelope bytes carried by an SVG or PNG file, `None` when the file
/// carries none (or is neither).
pub fn extract(file: &[u8]) -> Result<Option<Vec<u8>>, GraphPayloadError> {
    // Reading only since #688 (no writer); dropped for 2.0.0, see the test
    // `png_reading_is_removed_for_2_0_0` of tests/graph_payload.rs.
    if let Some(mut rest) = file.strip_prefix(PNG_SIGNATURE) {
        loop {
            let chunk = next_chunk(&mut rest)?;
            if chunk.kind == b"IEND" {
                return Ok(None);
            }
            if !chunk.is_payload() {
                continue;
            }
            if crc32(&chunk.whole[4..chunk.whole.len() - 4]).to_be_bytes() != chunk.crc {
                return Err(GraphPayloadError::Malformed("wrong PNG chunk CRC"));
            }
            return itxt_text(&chunk.data[PNG_KEYWORD.len()..])
                .and_then(base64_decode)
                .map(Some);
        }
    }
    if svg_root_end(file).is_none() {
        return Ok(None);
    }
    let Some(start) = find(file, SVG_OPEN) else {
        return Ok(None);
    };
    let text = &file[start + SVG_OPEN.len()..];
    let end =
        find(text, SVG_CLOSE).ok_or(GraphPayloadError::Malformed("truncated SVG metadata"))?;
    base64_decode(&text[..end]).map(Some)
}

/// Largest envelope whose base64 text fits in `limit` bytes.
pub(crate) fn envelope_limit(limit: usize) -> usize {
    limit / 4 * 3
}

/// The serializer stops at the cap before building a huge payload.
struct Bounded {
    bytes: Vec<u8>,
    limit: usize,
    full: bool,
}

impl std::io::Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
            self.full = true;
            return Err(std::io::Error::other("graph payload over the cap"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct Chunk<'a> {
    /// Length, type, data and CRC.
    whole: &'a [u8],
    kind: &'a [u8],
    data: &'a [u8],
    crc: [u8; 4],
}

impl Chunk<'_> {
    fn is_payload(&self) -> bool {
        self.kind == b"iTXt" && self.data.starts_with(PNG_KEYWORD)
    }
}

/// Takes the next PNG chunk off `rest`; a length beyond the file is an error.
fn next_chunk<'a>(rest: &mut &'a [u8]) -> Result<Chunk<'a>, GraphPayloadError> {
    let truncated = GraphPayloadError::Malformed("truncated PNG");
    let bytes: &'a [u8] = rest;
    let Some(length) = bytes.first_chunk::<4>() else {
        return Err(truncated);
    };
    let Some(size) = usize::try_from(u32::from_be_bytes(*length))
        .ok()
        .and_then(|length| length.checked_add(12))
        .filter(|size| *size <= bytes.len())
    else {
        return Err(truncated);
    };
    let (whole, after) = bytes.split_at(size);
    let Some(crc) = whole.last_chunk::<4>() else {
        return Err(truncated);
    };
    *rest = after;
    Ok(Chunk {
        whole,
        kind: &whole[4..8],
        data: &whole[8..size - 4],
        crc: *crc,
    })
}

/// The text of an `iTXt` chunk, from what follows its keyword.
fn itxt_text(data: &[u8]) -> Result<&[u8], GraphPayloadError> {
    let bad = || GraphPayloadError::Malformed("invalid PNG text chunk");
    // Uncompressed only: this crate writes nothing else.
    let mut rest = data.strip_prefix(&[0, 0]).ok_or_else(bad)?;
    for _ in 0..2 {
        let end = rest.iter().position(|b| *b == 0).ok_or_else(bad)?;
        rest = &rest[end + 1..];
    }
    Ok(rest)
}

/// Index just after the `>` of the root `<svg …>` start tag, past the XML
/// declaration, comments and doctype.
fn svg_root_end(svg: &[u8]) -> Option<usize> {
    let mut at = if svg.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    };
    loop {
        at += svg
            .get(at..)?
            .iter()
            .position(|b| !b.is_ascii_whitespace())?;
        let rest = &svg[at..];
        let close: &[u8] = if rest.starts_with(b"<?") {
            b"?>"
        } else if rest.starts_with(b"<!--") {
            b"-->"
        } else if rest.starts_with(b"<!") {
            b">"
        } else {
            break;
        };
        at += find(rest, close)? + close.len();
    }
    let after_name = svg[at..].strip_prefix(b"<svg")?;
    let first = *after_name.first()?;
    if !(first.is_ascii_whitespace() || first == b'>') {
        return None;
    }
    let mut quote = None;
    let mut previous = 0;
    for (i, &byte) in after_name.iter().enumerate() {
        match quote {
            Some(q) if byte == q => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            // A self-closing root has no inside to put the payload in.
            None if byte == b'>' => return (previous != b'/').then_some(at + 4 + i + 1),
            None => {}
        }
        previous = byte;
    }
    None
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard padded base64.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let byte = |i: usize| u32::from(group.get(i).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for i in 0..4 {
            if i <= group.len() {
                text.push(char::from(BASE64[(bits >> (18 - 6 * i)) as usize & 63]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// Standard padded base64; ASCII white space is skipped (an editor may wrap
/// the text of an SVG element).
pub fn base64_decode(text: &[u8]) -> Result<Vec<u8>, GraphPayloadError> {
    let bad = || GraphPayloadError::Malformed("invalid base64");
    let too_large = || GraphPayloadError::TooLarge {
        limit: MAX_OBJECT_CLIPBOARD_BYTES,
    };
    let mut out = Vec::with_capacity(text.len().min(MAX_OBJECT_CLIPBOARD_BYTES) / 4 * 3);
    let (mut bits, mut digits, mut padding) = (0u32, 0usize, 0usize);
    for &byte in text.iter().filter(|b| !b.is_ascii_whitespace()) {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => 0,
            _ => return Err(bad()),
        };
        if byte == b'=' {
            padding += 1;
        } else if padding > 0 {
            return Err(bad());
        }
        bits = bits << 6 | u32::from(value);
        digits += 1;
        if digits % 4 == 0 {
            if padding > 2 {
                return Err(bad());
            }
            let group = bits.to_be_bytes();
            out.extend_from_slice(&group[1..4 - padding]);
            bits = 0;
            if out.len() > envelope_limit(MAX_OBJECT_CLIPBOARD_BYTES) {
                return Err(too_large());
            }
        }
    }
    if digits % 4 != 0 {
        return Err(bad());
    }
    Ok(out)
}

/// CRC-32 of the PNG specification (reflected `0xEDB88320`).
pub fn crc32(bytes: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|n| {
        (0..8).fold(n as u32, |c, _| {
            if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            }
        })
    });
    !bytes.iter().fold(!0u32, |crc, &byte| {
        table[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_crc32_match_the_published_vectors() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64_encode(bytes.as_bytes()), text);
            assert_eq!(base64_decode(text.as_bytes()).unwrap(), bytes.as_bytes());
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(base64_decode(base64_encode(&all).as_bytes()).unwrap(), all);
        assert_eq!(base64_decode(b"Zm9v\n YmFy").unwrap(), b"foobar");
        for bad in ["Zg=", "Zg", "Z===", "Zg==Zm9v", "Zm9*", "===="] {
            assert!(base64_decode(bad.as_bytes()).is_err(), "{bad}");
        }
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    }
}
