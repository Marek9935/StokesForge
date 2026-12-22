//! Office document scan (#578): the StokesForge graphs inside a `.docx`,
//! `.pptx`, `.odt`, `.odp`, `.xlsx`, `.ods` or `.odg` (any zip).
//!
//! The fallback for a machine without the LibreOffice module or the OLE
//! registration (Mac, a document received by mail): the file is opened without
//! any suite. Two carriers are looked for, whatever the entry is called:
//! an OLE object (#610, a compound file whose `Native` stream starts with
//! `SFGP`) and a picture with data (#576, a PNG or SVG carrying the envelope).
//! An object is recognised by its **content only**, never by its CLSID, its
//! ProgID, its entry name or its path: Word rewrites the `.bin`, suites move
//! and rename the entries, and ODF keeps them at the zip root.
//!
//! The zip is read by the `zip` crate (stored and deflate, ZIP64 included, no
//! encryption), over the bytes in memory. An entry is read through
//! `Read::take`, one byte past the cap, after its declared size was checked, so
//! a bomb declared small allocates nothing big. The scan goes on past any
//! entry that cannot be read.
//!
//! A row exists only for an entry **proven ours**: its bytes were read (a bad
//! CRC does not stop the probe: the crate reports it at the end of the read and
//! the bytes already read are kept) and the probe found our envelope, or a
//! damaged one whose head is ours. A foreign entry that cannot be read
//! (encrypted, other method, over the cap, inflate failure) gives no row: its
//! path goes to [`Scan::unreadable`], so a window can say so when no graph is
//! found. A foreign damaged compound file (a broken Excel object) or damaged
//! picture gives no row either: a probe error counts only when the bytes hold
//! `SFGP` (compound file) or the PNG keyword / SVG metadata id of #576.
//!
//! For a presentation, each row also says its slide ([`Found::slide`]): see
//! [`slides`]. It is a best effort, never an error.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::clipboard::MAX_OBJECT_CLIPBOARD_BYTES;
use crate::graph_payload::{extract, GraphPayloadError};
use crate::ole_object;

/// Compound file signature: such an entry goes to [`ole_object::read`].
const COMPOUND: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// Largest entry read, in bytes once inflated: the base64 text of an envelope
/// at the clipboard cap (a PNG carries it as text) with room for the image or
/// the compound file around it. An entry declaring more is `TooLarge` without
/// being inflated.
pub const MAX_ENTRY_BYTES: usize = MAX_OBJECT_CLIPBOARD_BYTES + (4 << 20);

/// What carries the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carrier {
    /// An OLE object (#610).
    Object,
    /// A picture with data (#576).
    Picture,
}

/// The result of [`scan`].
#[derive(Debug)]
pub struct Scan {
    /// The graphs found, or the entries proven ours that are damaged.
    pub found: Vec<Found>,
    /// Paths of the entries that could not be read at all (not proven ours).
    pub unreadable: Vec<String>,
}

/// One graph found, or one entry of ours that is damaged.
#[derive(Debug)]
pub struct Found {
    /// Path of the first entry carrying it, as the zip names it.
    pub entry: String,
    /// What carries it (an object wins over a picture for the same envelope).
    pub carrier: Carrier,
    /// Every picture carrying it is a PNG (written by a version before #688;
    /// StokesForge 2 stops reading them). `false` for an object, an SVG, or
    /// when any copy is not a PNG.
    pub old_png: bool,
    /// How many entries carry exactly this envelope.
    pub copies: usize,
    /// The slide it appears on in a presentation (1-based, in the order of the
    /// presentation; the lowest when several copies sit on several slides).
    /// `None` for anything else, or when it cannot be told.
    pub slide: Option<u32>,
    /// The envelope (feed it to `graph_payload::decode`), or why the entry
    /// could not be read.
    pub payload: Result<Vec<u8>, GraphPayloadError>,
}

fn bad<T>(what: &'static str) -> Result<T, GraphPayloadError> {
    Err(GraphPayloadError::Malformed(what))
}

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

fn open(document: &[u8]) -> Result<Archive<'_>, GraphPayloadError> {
    ZipArchive::new(Cursor::new(document))
        .or_else(|_| bad("not a zip file or damaged zip directory"))
}

/// The paths of the entries, in directory order.
fn names(archive: &Archive<'_>) -> Vec<String> {
    archive
        .file_names_raw()
        .map(|raw| String::from_utf8_lossy(raw).into_owned())
        .collect()
}

/// Read entry `index`, at most `limit` bytes (one more is read to tell that
/// there was more). The bytes, and whether they are sound (the crate checks the
/// CRC and the declared size at the end of the read). `Err` when they cannot
/// be had at all.
fn read_entry(
    archive: &mut Archive<'_>,
    index: usize,
    limit: usize,
) -> Result<(Vec<u8>, bool), GraphPayloadError> {
    let Ok(mut file) = archive.by_index(index) else {
        // Encrypted, a method the build does not read, a damaged header.
        return bad("unreadable zip entry");
    };
    if file.size() > limit as u64 {
        return Err(GraphPayloadError::TooLarge {
            limit: MAX_OBJECT_CLIPBOARD_BYTES,
        });
    }
    let mut bytes = Vec::new();
    let read = (&mut file).take(limit as u64 + 1).read_to_end(&mut bytes);
    if bytes.len() > limit {
        return Err(GraphPayloadError::TooLarge {
            limit: MAX_OBJECT_CLIPBOARD_BYTES,
        });
    }
    match read {
        Ok(_) => Ok((bytes, true)),
        // The crate's end-of-read check: the bytes are all there, only the
        // CRC does not match.
        Err(e)
            if e.kind() == std::io::ErrorKind::InvalidData
                && e.to_string() == "Invalid checksum" =>
        {
            Ok((bytes, false))
        }
        Err(_) => bad("damaged zip entry"),
    }
}

fn holds(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

/// Probe the bytes of an entry: `None` when they are not ours, an error only
/// when something points to our envelope.
fn probe(bytes: &[u8]) -> Option<(Carrier, Result<Vec<u8>, GraphPayloadError>)> {
    let (carrier, result, ours) = if bytes.starts_with(&COMPOUND) {
        (Carrier::Object, ole_object::read(bytes), b"SFGP".as_slice())
    } else {
        (
            Carrier::Picture,
            extract(bytes),
            b"StokesForge Graph".as_slice(),
        )
    };
    match result {
        Ok(None) => None,
        Ok(Some(payload)) => Some((carrier, Ok(payload))),
        Err(error) => {
            let points = holds(bytes, ours) || holds(bytes, b"stokesforge-graph-payload");
            points.then_some((carrier, Err(error)))
        }
    }
}

/// Every graph the document carries, in the order of its central directory.
///
/// Each entry is probed whatever its name: a compound file goes to
/// [`ole_object::read`], anything else to [`extract`]; an entry carrying
/// nothing is dropped. Identical envelopes collapse into one row (the first
/// entry's path, `copies` counted). A row is an entry proven ours; an entry that
/// cannot be read at all is in `unreadable`, with no row. `Err(Malformed)` only
/// when the file is not a zip or its central directory is damaged.
pub fn scan(document: &[u8]) -> Result<Scan, GraphPayloadError> {
    let mut archive = open(document)?;
    let mut found: Vec<Found> = Vec::new();
    // The paths behind each row, to look the slide up once at the end.
    let mut paths: Vec<Vec<String>> = Vec::new();
    let mut unreadable = Vec::new();
    for (index, name) in names(&archive).into_iter().enumerate() {
        let Ok((bytes, sound)) = read_entry(&mut archive, index, MAX_ENTRY_BYTES) else {
            unreadable.push(name);
            continue;
        };
        let Some((carrier, result)) = probe(&bytes) else {
            continue;
        };
        let result = match result {
            Ok(_) if !sound => Err(GraphPayloadError::Malformed(
                "zip entry does not match its CRC",
            )),
            other => other,
        };
        let same = result.as_ref().ok().and_then(|payload| {
            found
                .iter()
                .position(|r| r.payload.as_ref().is_ok_and(|p| p == payload))
        });
        let png = carrier == Carrier::Picture && bytes.starts_with(b"\x89PNG\r\n\x1a\n");
        if let Some(at) = same {
            found[at].copies += 1;
            paths[at].push(name);
            found[at].old_png &= png;
            if carrier == Carrier::Object && found[at].carrier == Carrier::Picture {
                found[at].carrier = carrier;
            }
        } else {
            paths.push(vec![name.clone()]);
            found.push(Found {
                entry: name,
                carrier,
                old_png: png,
                copies: 1,
                slide: None,
                payload: result,
            });
        }
    }
    if !found.is_empty() {
        let slides = slides(&mut archive);
        for (row, paths) in found.iter_mut().zip(&paths) {
            row.slide = paths.iter().filter_map(|p| slides.get(p)).min().copied();
        }
    }
    Ok(Scan { found, unreadable })
}

/// The paths of the zip entries, in directory order.
pub fn entry_names(document: &[u8]) -> Result<Vec<String>, GraphPayloadError> {
    Ok(names(&open(document)?))
}

// ---------------------------------------------------------------- slides ----

/// A small XML text entry, lossy, or `None`.
fn text(archive: &mut Archive<'_>, all: &[String], name: &str) -> Option<String> {
    let index = all.iter().position(|n| n == name)?;
    let (bytes, _) = read_entry(archive, index, MAX_ENTRY_BYTES).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The `name="value"` pairs of a tag (single or double quotes); tolerant.
fn attributes(tag: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let name = rest[..eq]
            .rsplit(|c: char| c.is_whitespace() || c == '<')
            .next()
            .unwrap_or("");
        let after = rest[eq + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            rest = &rest[eq + 1..];
            continue;
        };
        let Some(end) = after[1..].find(quote) else {
            break;
        };
        out.push((name, &after[1..1 + end]));
        rest = &after[end + 2..];
    }
    out
}

fn attribute(tag: &str, wanted: impl Fn(&str) -> bool) -> Option<&str> {
    attributes(tag)
        .into_iter()
        .find(|(name, _)| wanted(name))
        .map(|(_, value)| value)
}

/// The tags `<... ` whose element name satisfies `is`, as the text from the
/// opening `<` to the closing `>`, with the byte offset of each.
fn tags(xml: &str, is: impl Fn(&str) -> bool) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(start) = xml[at..].find('<').map(|i| at + i) {
        let Some(end) = xml[start..].find('>').map(|i| start + i) else {
            break;
        };
        let tag = &xml[start..=end];
        let element = tag[1..]
            .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .next()
            .unwrap_or("");
        if is(element) {
            out.push((start, tag));
        }
        at = end + 1;
    }
    out
}

/// `base_dir` (no trailing slash) joined with a relative `target`, `..` and
/// `.` resolved; a leading `/` is the zip root.
fn resolve(base_dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        base_dir.split('/').filter(|p| !p.is_empty()).collect()
    };
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// The entries of a presentation mapped to the slide that uses them (the
/// lowest, 1-based). Empty when the document is not a presentation or nothing
/// can be told: a failure here never fails the scan.
///
/// `.pptx`: each `ppt/slides/_rels/slideK.xml.rels` lists the entries a slide
/// uses. The slide's number is its **order** in `ppt/presentation.xml` (the
/// `sldId` list, resolved through `ppt/_rels/presentation.xml.rels`), not the
/// `K` of its file name; the file number is used only when the presentation
/// does not list its slides. `.odp`: the n-th `draw:page` of `content.xml` is
/// slide n, and the entries it points to (`xlink:href`) are its objects and
/// pictures.
fn slides(archive: &mut Archive<'_>) -> HashMap<String, u32> {
    let all = names(archive);
    let mut map = HashMap::new();
    if all.iter().any(|n| n.starts_with("ppt/slides/_rels/")) {
        pptx_slides(archive, &all, &mut map);
    } else if let Some(content) = text(archive, &all, "content.xml") {
        odp_slides(&content, &mut map);
    }
    map
}

fn note(map: &mut HashMap<String, u32>, path: String, slide: u32) {
    map.entry(path)
        .and_modify(|s| *s = (*s).min(slide))
        .or_insert(slide);
}

fn pptx_slides(archive: &mut Archive<'_>, all: &[String], map: &mut HashMap<String, u32>) {
    // slide path -> its order in the presentation
    let mut order: HashMap<String, u32> = HashMap::new();
    if let (Some(presentation), Some(rels)) = (
        text(archive, all, "ppt/presentation.xml"),
        text(archive, all, "ppt/_rels/presentation.xml.rels"),
    ) {
        let targets: HashMap<&str, &str> = tags(&rels, |e| e.ends_with("Relationship"))
            .into_iter()
            .filter_map(|(_, tag)| {
                let id = attribute(tag, |n| n == "Id")?;
                let target = attribute(tag, |n| n == "Target")?;
                Some((id, target))
            })
            .collect();
        let ids = tags(&presentation, |e| {
            e == "p:sldId" || e.ends_with(":sldId") || e == "sldId"
        })
        .into_iter()
        .filter_map(|(_, tag)| attribute(tag, |n| n == "r:id" || n.ends_with(":id")));
        for (position, id) in ids.enumerate() {
            if let Some(target) = targets.get(id) {
                order
                    .entry(resolve("ppt", target))
                    .or_insert(position as u32 + 1);
            }
        }
    }
    for rels_path in all {
        let Some(file) = rels_path
            .strip_prefix("ppt/slides/_rels/")
            .and_then(|f| f.strip_suffix(".rels"))
        else {
            continue;
        };
        let slide_path = format!("ppt/slides/{file}");
        let number = if order.is_empty() {
            // No usable list: the number in the file name.
            let digits: String = file
                .trim_end_matches(".xml")
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            digits.parse::<u32>().ok()
        } else {
            order.get(&slide_path).copied()
        };
        let (Some(number), Some(rels)) = (number, text(archive, all, rels_path)) else {
            continue;
        };
        for (_, tag) in tags(&rels, |e| e.ends_with("Relationship")) {
            if attribute(tag, |n| n == "TargetMode") == Some("External") {
                continue;
            }
            if let Some(target) = attribute(tag, |n| n == "Target") {
                note(map, resolve("ppt/slides", target), number);
            }
        }
    }
}

fn odp_slides(content: &str, map: &mut HashMap<String, u32>) {
    let pages: Vec<usize> = tags(content, |e| e == "draw:page")
        .into_iter()
        .map(|(at, _)| at)
        .collect();
    for (i, start) in pages.iter().enumerate() {
        let end = pages.get(i + 1).copied().unwrap_or(content.len());
        for (_, tag) in tags(&content[*start..end], |_| true) {
            if let Some(href) = attribute(tag, |n| n == "xlink:href") {
                let path = href.trim_start_matches("./").trim_end_matches('/');
                if !path.is_empty() {
                    note(map, path.to_owned(), i as u32 + 1);
                }
            }
        }
    }
}
