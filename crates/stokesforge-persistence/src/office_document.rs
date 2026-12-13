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
//! The zip reader is hand written (pure bytes, no I/O): sizes, offsets and CRC
//! come from the central directory, never from the local header (a data
//! descriptor leaves it at zero). Only stored (0) and deflate (8) entries are
//! read. The scan goes on past any entry that cannot be read.
//!
//! A row exists only for an entry **proven ours**: its bytes were read (a bad
//! CRC does not stop the probe) and the probe found our envelope, or a damaged
//! one whose head is ours. A foreign entry that cannot be read (encrypted,
//! ZIP64, other method, over the cap, inflate failure) gives no row: its path
//! goes to [`Scan::unreadable`], so a window can say so when no graph is found.
//! A foreign damaged compound file (a broken Excel object) or damaged picture
//! gives no row either: a probe error counts only when the bytes hold
//! `SFGP` (compound file) or the PNG keyword / SVG metadata id of #576.

use crate::clipboard::MAX_OBJECT_CLIPBOARD_BYTES;
use crate::graph_payload::{crc32, extract, GraphPayloadError};
use crate::ole_object;

/// The central directory entries and the local header sizes.
const EOCD: [u8; 4] = [b'P', b'K', 5, 6];
const CENTRAL: [u8; 4] = [b'P', b'K', 1, 2];
const LOCAL: [u8; 4] = [b'P', b'K', 3, 4];
const EOCD_BYTES: usize = 22;
const CENTRAL_BYTES: usize = 46;
const LOCAL_BYTES: usize = 30;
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
    /// How many entries carry exactly this envelope.
    pub copies: usize,
    /// The envelope (feed it to `graph_payload::decode`), or why the entry
    /// could not be read.
    pub payload: Result<Vec<u8>, GraphPayloadError>,
}

struct Entry<'a> {
    name: String,
    flags: u16,
    method: u16,
    crc: u32,
    compressed: u32,
    size: u32,
    local: u32,
    document: &'a [u8],
}

fn bad<T>(what: &'static str) -> Result<T, GraphPayloadError> {
    Err(GraphPayloadError::Malformed(what))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// The entries of the central directory, in order.
fn directory(document: &[u8]) -> Result<Vec<Entry<'_>>, GraphPayloadError> {
    let from = document.len().saturating_sub(EOCD_BYTES + 0xFFFF);
    let tail = &document[from..];
    let Some(at) = tail
        .windows(4)
        .rposition(|w| w == EOCD)
        .filter(|at| at + EOCD_BYTES <= tail.len())
    else {
        return bad("not a zip file");
    };
    let end = &tail[at..];
    let (Some(count), Some(offset)) = (u16_at(end, 10), u32_at(end, 16)) else {
        return bad("damaged zip directory");
    };
    if count == 0xFFFF || offset == 0xFFFF_FFFF {
        return bad("ZIP64 documents are not supported");
    }
    let mut rest = document
        .get(offset as usize..)
        .ok_or(GraphPayloadError::Malformed("damaged zip directory"))?;
    let mut entries = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        if rest.len() < CENTRAL_BYTES || rest[..4] != CENTRAL {
            return bad("damaged zip directory");
        }
        let (Some(name), Some(extra), Some(comment)) =
            (u16_at(rest, 28), u16_at(rest, 30), u16_at(rest, 32))
        else {
            return bad("damaged zip directory");
        };
        let total = CENTRAL_BYTES + usize::from(name) + usize::from(extra) + usize::from(comment);
        let Some(raw) = rest.get(CENTRAL_BYTES..CENTRAL_BYTES + usize::from(name)) else {
            return bad("damaged zip directory");
        };
        if rest.len() < total {
            return bad("damaged zip directory");
        }
        entries.push(Entry {
            name: String::from_utf8_lossy(raw).into_owned(),
            flags: u16_at(rest, 8).unwrap_or(0),
            method: u16_at(rest, 10).unwrap_or(0),
            crc: u32_at(rest, 16).unwrap_or(0),
            compressed: u32_at(rest, 20).unwrap_or(0),
            size: u32_at(rest, 24).unwrap_or(0),
            local: u32_at(rest, 42).unwrap_or(0),
            document,
        });
        rest = &rest[total..];
    }
    Ok(entries)
}

impl Entry<'_> {
    /// The bytes of the entry and whether they match the central directory
    /// (length and CRC). `Err` when they cannot be had at all.
    fn read(&self) -> Result<(Vec<u8>, bool), GraphPayloadError> {
        if self.flags & 1 != 0 {
            return bad("encrypted zip entry");
        }
        if self.compressed == 0xFFFF_FFFF || self.size == 0xFFFF_FFFF || self.local == 0xFFFF_FFFF {
            return bad("ZIP64 entries are not supported");
        }
        if self.method != 0 && self.method != 8 {
            return bad("unsupported zip compression method");
        }
        if self.size as usize > MAX_ENTRY_BYTES {
            return Err(GraphPayloadError::TooLarge {
                limit: MAX_OBJECT_CLIPBOARD_BYTES,
            });
        }
        // The local header only tells where the data starts: its own sizes
        // are zero when a data descriptor follows.
        let start = self.local as usize;
        let header = self
            .document
            .get(start..)
            .filter(|h| h.len() >= LOCAL_BYTES && h[..4] == LOCAL)
            .ok_or(GraphPayloadError::Malformed("damaged zip entry"))?;
        let skip = LOCAL_BYTES
            + usize::from(u16_at(header, 26).unwrap_or(0))
            + usize::from(u16_at(header, 28).unwrap_or(0));
        let data = header
            .get(skip..skip + self.compressed as usize)
            .ok_or(GraphPayloadError::Malformed("truncated zip entry"))?;
        let bytes = if self.method == 0 {
            if data.len() != self.size as usize {
                return bad("damaged zip entry");
            }
            data.to_vec()
        } else {
            // The declared size is the limit: a bomb is stopped there.
            miniz_oxide::inflate::decompress_to_vec_with_limit(data, self.size as usize)
                .map_err(|_| GraphPayloadError::Malformed("damaged zip entry"))?
        };
        let sound = bytes.len() == self.size as usize && crc32(&bytes) == self.crc;
        Ok((bytes, sound))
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
/// cannot be read at all is in `unreadable`, with no row. `Err(Malformed)` only when the file is not a zip or its central
/// directory is damaged.
pub fn scan(document: &[u8]) -> Result<Scan, GraphPayloadError> {
    let mut found: Vec<Found> = Vec::new();
    let mut unreadable = Vec::new();
    for entry in directory(document)? {
        if entry.name.ends_with('/') {
            continue;
        }
        let Ok((bytes, sound)) = entry.read() else {
            unreadable.push(entry.name);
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
        let Ok(payload) = result else {
            found.push(Found {
                entry: entry.name,
                carrier,
                copies: 1,
                payload: result,
            });
            continue;
        };
        let same = found
            .iter_mut()
            .find(|r| r.payload.as_ref().is_ok_and(|p| *p == payload));
        if let Some(row) = same {
            row.copies += 1;
            if carrier == Carrier::Object && row.carrier == Carrier::Picture {
                row.carrier = carrier;
            }
        } else {
            found.push(Found {
                entry: entry.name,
                carrier,
                copies: 1,
                payload: Ok(payload),
            });
        }
    }
    Ok(Scan { found, unreadable })
}

/// The paths of the zip entries, in directory order (a later lot maps
/// `ppt/embeddings/oleObject1.bin` to its slide).
pub fn entry_names(document: &[u8]) -> Result<Vec<String>, GraphPayloadError> {
    Ok(directory(document)?.into_iter().map(|e| e.name).collect())
}
