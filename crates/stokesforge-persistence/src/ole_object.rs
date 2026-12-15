//! OLE object (#610): a graph payload inside a small OLE compound file
//! ([MS-CFB]), the form Word, PowerPoint, LibreOffice and OnlyOffice accept
//! as an embedded object. Pure bytes: no file, no clipboard, no interface.
//!
//! ```text
//! root entry   CLSID = [`CLSID`]
//! \x01CompObj  82 bytes: CLSID, [`USER_TYPE`], [`PROG_ID`]
//! \x01Ole      20 bytes, no link
//! Native       the envelope of `graph_payload`, byte for byte
//! ```
//!
//! [`write`] always emits the same bytes for the same payload (version 3,
//! 512-byte sectors). [`read`] recognises an object by its content only: a
//! stream named `Native` at the root, starting with `SFGP`. The suites rewrite
//! the file (other streams, other layout, version 4 sectors); the CLSID and
//! the other streams are never required. Format rules: `docs/persistence.md`,
//! « OLE object (#610) ».

use crate::clipboard::MAX_OBJECT_CLIPBOARD_BYTES;
use crate::graph_payload::{envelope_limit, GraphPayloadError, ENVELOPE_MAGIC};

/// Class identifier of the object, `5A3F9C10-7B2E-4D18-9E6A-0C5F2B7D1E44`
/// written most significant byte first, as the text form reads. On disk a GUID
/// is mixed-endian: the first three groups little-endian, the last eight bytes
/// as they are, so the file holds `10 9C 3F 5A 2E 7B 18 4D 9E 6A 0C 5F 2B 7D
/// 1E 44`. Frozen by invariant 12.
pub const CLSID: u128 = 0x5A3F_9C10_7B2E_4D18_9E6A_0C5F_2B7D_1E44;
/// Programmatic identifier, in the `\x01CompObj` stream. Frozen.
pub const PROG_ID: &str = "StokesForge.Graph.1";
/// Name the suites show for the object. Frozen.
pub const USER_TYPE: &str = "StokesForge Graph";
/// Stream holding the envelope.
pub const NATIVE_STREAM: &str = "Native";
/// Extra stream holding the picture of the graph (an enhanced metafile) in the
/// objects StokesForge puts on the Windows clipboard and in documents; ours only,
/// absent from what [`write`] emits, ignored by [`read`]. Frozen.
pub const PREVIEW_STREAM: &str = "Preview";

const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const END: u32 = 0xFFFF_FFFE;
const FREE: u32 = 0xFFFF_FFFF;
const FAT_SECTOR: u32 = 0xFFFF_FFFD;
const DIFAT_SECTOR: u32 = 0xFFFF_FFFC;
const MAX_REGULAR: u32 = 0xFFFF_FFFA;
const NO_STREAM: u32 = 0xFFFF_FFFF;
const SECTOR: usize = 512;
const MINI_SECTOR: usize = 64;
const MINI_CUTOFF: usize = 4096;
const HEADER_FAT_SLOTS: usize = 109;
const ENTRY: usize = 128;

/// The compound file holding `payload` (the bytes of
/// [`graph_payload::build`](crate::graph_payload::build)).
pub fn write(payload: &[u8]) -> Result<Vec<u8>, GraphPayloadError> {
    if !payload.starts_with(ENVELOPE_MAGIC) {
        return Err(GraphPayloadError::Malformed("not a graph payload"));
    }
    if payload.len() > envelope_limit(MAX_OBJECT_CLIPBOARD_BYTES) {
        return Err(GraphPayloadError::TooLarge {
            limit: MAX_OBJECT_CLIPBOARD_BYTES,
        });
    }
    Ok(Writer::layout(payload).emit())
}

/// The envelope carried by a compound file, `None` when the file is not a
/// StokesForge object (not a compound file, no `Native` stream at the root, or
/// one that does not start with `SFGP`). The envelope version is not checked
/// here: [`decode`](crate::graph_payload::decode) does.
///
/// `Err(Malformed)` means a damaged **compound file** (a chain, a directory or
/// a count that cannot be followed), not a damaged StokesForge object: the
/// envelope inside is judged by `decode`. A `Native` stream that is ours but
/// larger than the clipboard cap gives `TooLarge`.
pub fn read(file: &[u8]) -> Result<Option<Vec<u8>>, GraphPayloadError> {
    if !file.starts_with(&SIGNATURE) {
        return Ok(None);
    }
    let cfb = Cfb::open(file)?;
    let dir = cfb.directory()?;
    let Some(native) = dir.native()? else {
        return Ok(None);
    };
    cfb.read_native(&dir, native)
}

fn bad<T>(what: &'static str) -> Result<T, GraphPayloadError> {
    Err(GraphPayloadError::Malformed(what))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

fn words(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    let end = at.checked_add(8)?;
    Some(u64::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

// ---------------------------------------------------------------- writer

struct Writer<'a> {
    payload: &'a [u8],
    comp_obj: Vec<u8>,
    mini: Vec<u8>,
    mini_fat: Vec<u32>,
    /// First mini sector of `\x01CompObj`, `\x01Ole`, `Native` (small ones).
    mini_start: [u32; 3],
    native_big: bool,
    dir_sectors: usize,
    mini_fat_sectors: usize,
    mini_sectors: usize,
    native_sectors: usize,
    fat_sectors: usize,
    difat_sectors: usize,
}

impl<'a> Writer<'a> {
    fn layout(payload: &'a [u8]) -> Self {
        let comp_obj = comp_obj();
        let ole = ole_stream();
        let native_big = payload.len() >= MINI_CUTOFF;
        let mut mini = Vec::new();
        let mut mini_fat: Vec<u32> = Vec::new();
        let mut mini_start = [END; 3];
        let small: [(usize, &[u8]); 3] = [
            (0, &comp_obj),
            (1, &ole),
            (2, if native_big { &[] } else { payload }),
        ];
        for (slot, bytes) in small {
            if bytes.is_empty() {
                continue;
            }
            let count = bytes.len().div_ceil(MINI_SECTOR);
            let first = mini_fat.len();
            mini_start[slot] = first as u32;
            for i in 0..count {
                mini_fat.push(if i + 1 < count {
                    (first + i + 1) as u32
                } else {
                    END
                });
            }
            mini.extend_from_slice(bytes);
            mini.resize(mini.len() + count * MINI_SECTOR - bytes.len(), 0);
        }
        let dir_sectors = 1;
        let mini_fat_sectors = (mini_fat.len() * 4).div_ceil(SECTOR);
        let mini_sectors = mini.len().div_ceil(SECTOR);
        let native_sectors = if native_big {
            payload.len().div_ceil(SECTOR)
        } else {
            0
        };
        let body = dir_sectors + mini_fat_sectors + mini_sectors + native_sectors;
        let mut fat_sectors: usize = 1;
        let difat_sectors = loop {
            let difat = fat_sectors
                .saturating_sub(HEADER_FAT_SLOTS)
                .div_ceil(SECTOR / 4 - 1);
            if fat_sectors * (SECTOR / 4) >= body + fat_sectors + difat {
                break difat;
            }
            fat_sectors += 1;
        };
        Self {
            payload,
            comp_obj,
            mini,
            mini_fat,
            mini_start,
            native_big,
            dir_sectors,
            mini_fat_sectors,
            mini_sectors,
            native_sectors,
            fat_sectors,
            difat_sectors,
        }
    }

    fn emit(&self) -> Vec<u8> {
        let first_dir = self.fat_sectors + self.difat_sectors;
        let first_mini_fat = first_dir + self.dir_sectors;
        let first_mini = first_mini_fat + self.mini_fat_sectors;
        let first_native = first_mini + self.mini_sectors;
        let total = first_native + self.native_sectors;

        let mut fat = vec![FREE; self.fat_sectors * (SECTOR / 4)];
        let chain = |fat: &mut [u32], first: usize, count: usize| {
            for i in 0..count {
                if let Some(slot) = fat.get_mut(first + i) {
                    *slot = if i + 1 < count {
                        (first + i + 1) as u32
                    } else {
                        END
                    };
                }
            }
        };
        for slot in fat.iter_mut().take(self.fat_sectors) {
            *slot = FAT_SECTOR;
        }
        for slot in fat
            .iter_mut()
            .skip(self.fat_sectors)
            .take(self.difat_sectors)
        {
            *slot = DIFAT_SECTOR;
        }
        chain(&mut fat, first_dir, self.dir_sectors);
        chain(&mut fat, first_mini_fat, self.mini_fat_sectors);
        chain(&mut fat, first_mini, self.mini_sectors);
        chain(&mut fat, first_native, self.native_sectors);

        let mut out = Vec::with_capacity(SECTOR * (1 + total));
        out.extend_from_slice(&self.header(first_dir, first_mini_fat));
        for value in &fat {
            out.extend_from_slice(&value.to_le_bytes());
        }
        for k in 0..self.difat_sectors {
            let mut sector = vec![FREE; SECTOR / 4];
            let per = SECTOR / 4 - 1;
            for (j, slot) in sector.iter_mut().take(per).enumerate() {
                let id = HEADER_FAT_SLOTS + k * per + j;
                if id < self.fat_sectors {
                    *slot = id as u32;
                }
            }
            if let Some(last) = sector.last_mut() {
                *last = if k + 1 < self.difat_sectors {
                    (self.fat_sectors + k + 1) as u32
                } else {
                    END
                };
            }
            for value in sector {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        out.extend_from_slice(&self.directory(first_mini, first_native));
        let mini_fat_start = out.len();
        for value in &self.mini_fat {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.resize(mini_fat_start + self.mini_fat_sectors * SECTOR, 0xFF);
        out.extend_from_slice(&self.mini);
        out.resize(out.len() + self.mini_sectors * SECTOR - self.mini.len(), 0);
        if self.native_big {
            out.extend_from_slice(self.payload);
            out.resize(
                out.len() + self.native_sectors * SECTOR - self.payload.len(),
                0,
            );
        }
        out
    }

    fn header(&self, first_dir: usize, first_mini_fat: usize) -> [u8; SECTOR] {
        let mut h = [0u8; SECTOR];
        let mut put = |at: usize, bytes: &[u8]| {
            if let Some(dst) = h.get_mut(at..at + bytes.len()) {
                dst.copy_from_slice(bytes);
            }
        };
        put(0, &SIGNATURE);
        put(24, &0x3Eu16.to_le_bytes());
        put(26, &3u16.to_le_bytes());
        put(28, &0xFFFEu16.to_le_bytes());
        put(30, &9u16.to_le_bytes());
        put(32, &6u16.to_le_bytes());
        put(44, &(self.fat_sectors as u32).to_le_bytes());
        put(48, &(first_dir as u32).to_le_bytes());
        put(56, &(MINI_CUTOFF as u32).to_le_bytes());
        let mf = if self.mini_fat_sectors > 0 {
            first_mini_fat as u32
        } else {
            END
        };
        put(60, &mf.to_le_bytes());
        put(64, &(self.mini_fat_sectors as u32).to_le_bytes());
        let difat = if self.difat_sectors > 0 {
            self.fat_sectors as u32
        } else {
            END
        };
        put(68, &difat.to_le_bytes());
        put(72, &(self.difat_sectors as u32).to_le_bytes());
        for i in 0..HEADER_FAT_SLOTS {
            let id = if i < self.fat_sectors { i as u32 } else { FREE };
            put(76 + 4 * i, &id.to_le_bytes());
        }
        h
    }

    /// Entries: root, `\x01Ole`, `Native`, `\x01CompObj`, the tree balanced on
    /// the order of the format (shorter name first): `Native` on top.
    fn directory(&self, first_mini: usize, first_native: usize) -> [u8; SECTOR] {
        let mut dir = Vec::with_capacity(SECTOR);
        let mini_root = if self.mini_sectors > 0 {
            first_mini as u32
        } else {
            END
        };
        let clsid = clsid_bytes();
        dir.extend(entry(
            "Root Entry",
            5,
            [NO_STREAM, NO_STREAM, 2],
            &clsid,
            mini_root,
            self.mini.len() as u64,
        ));
        dir.extend(entry(
            "\u{1}Ole",
            2,
            [NO_STREAM; 3],
            &[0; 16],
            self.mini_start[1],
            20,
        ));
        let native_start = if self.native_big {
            first_native as u32
        } else {
            self.mini_start[2]
        };
        dir.extend(entry(
            NATIVE_STREAM,
            2,
            [1, 3, NO_STREAM],
            &[0; 16],
            native_start,
            self.payload.len() as u64,
        ));
        dir.extend(entry(
            "\u{1}CompObj",
            2,
            [NO_STREAM; 3],
            &[0; 16],
            self.mini_start[0],
            self.comp_obj.len() as u64,
        ));
        let mut out = [0u8; SECTOR];
        out.copy_from_slice(&dir);
        out
    }
}

/// One 128-byte directory entry; `links` = left, right, child; black.
fn entry(
    name: &str,
    kind: u8,
    links: [u32; 3],
    clsid: &[u8; 16],
    start: u32,
    size: u64,
) -> [u8; ENTRY] {
    let mut e = [0u8; ENTRY];
    let mut units = 0usize;
    for (i, unit) in name.encode_utf16().chain(std::iter::once(0)).enumerate() {
        if let Some(dst) = e.get_mut(2 * i..2 * i + 2) {
            dst.copy_from_slice(&unit.to_le_bytes());
        }
        units = i + 1;
    }
    let mut put = |at: usize, bytes: &[u8]| {
        if let Some(dst) = e.get_mut(at..at + bytes.len()) {
            dst.copy_from_slice(bytes);
        }
    };
    put(64, &((units * 2) as u16).to_le_bytes());
    put(66, &[kind, 1]);
    put(68, &links[0].to_le_bytes());
    put(72, &links[1].to_le_bytes());
    put(76, &links[2].to_le_bytes());
    put(80, clsid);
    put(116, &start.to_le_bytes());
    put(120, &size.to_le_bytes());
    e
}

fn clsid_bytes() -> [u8; 16] {
    let be = CLSID.to_be_bytes();
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        // Reverse the first three groups (4, 2, 2 bytes), keep the rest.
        let from = match i {
            0..=3 => 3 - i,
            4..=5 => 9 - i,
            6..=7 => 13 - i,
            _ => i,
        };
        *byte = be.get(from).copied().unwrap_or(0);
    }
    out
}

fn comp_obj() -> Vec<u8> {
    let text = |s: &str| {
        let mut v = ((s.len() + 1) as u32).to_le_bytes().to_vec();
        v.extend_from_slice(s.as_bytes());
        v.push(0);
        v
    };
    let mut v = vec![
        0x01, 0x00, 0xFE, 0xFF, 0x03, 0x0A, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
    ];
    v.extend_from_slice(&clsid_bytes());
    v.extend(text(USER_TYPE));
    v.extend_from_slice(&0u32.to_le_bytes());
    v.extend(text(PROG_ID));
    v.extend_from_slice(&0u32.to_le_bytes());
    v
}

fn ole_stream() -> Vec<u8> {
    let mut v = 0x0200_0001u32.to_le_bytes().to_vec();
    v.extend_from_slice(&[0; 16]);
    v
}

// ---------------------------------------------------------------- reader

struct Cfb<'a> {
    file: &'a [u8],
    sector: usize,
    sector_count: usize,
    fat: Vec<u32>,
    mini_cutoff: u64,
    mini_fat_start: u32,
    dir_start: u32,
    /// Version 3 stores a 32-bit size: the high half is not trusted.
    mask_sizes: bool,
}

struct Dir {
    entries: Vec<u8>,
}

/// Where a stream lives.
#[derive(Clone, Copy)]
struct Located {
    start: u32,
    size: u64,
}

impl<'a> Cfb<'a> {
    fn open(file: &'a [u8]) -> Result<Self, GraphPayloadError> {
        let word = |at| u32_at(file, at);
        let half = |at: usize| {
            file.get(at..at + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
        };
        let (Some(major), Some(order), Some(shift), Some(mini_shift)) =
            (half(26), half(28), half(30), half(32))
        else {
            return bad("truncated compound file header");
        };
        if !matches!(major, 3 | 4) || order != 0xFFFE {
            return bad("unsupported compound file version");
        }
        if !matches!(shift, 9 | 12) || mini_shift != 6 {
            return bad("unsupported sector size");
        }
        let sector = 1usize << shift;
        if file.len() < sector {
            return bad("truncated compound file header");
        }
        let sector_count = (file.len() - sector).div_ceil(sector);
        let (Some(fat_count), Some(dir_start), Some(cutoff), Some(mini_fat_start)) =
            (word(44), word(48), word(56), word(60))
        else {
            return bad("truncated compound file header");
        };
        let (Some(difat_start), Some(difat_count)) = (word(68), word(72)) else {
            return bad("truncated compound file header");
        };
        let fat_count = fat_count as usize;
        if fat_count > sector_count || difat_count as usize > sector_count {
            return bad("sector count beyond the file");
        }
        let mut cfb = Self {
            file,
            sector,
            sector_count,
            fat: Vec::new(),
            mini_cutoff: u64::from(cutoff),
            mini_fat_start,
            dir_start,
            mask_sizes: shift == 9,
        };
        // FAT sector ids: the header holds 109, DIFAT sectors the rest.
        let mut ids: Vec<u32> = Vec::new();
        for i in 0..HEADER_FAT_SLOTS.min(fat_count) {
            if let Some(id) = word(76 + 4 * i) {
                ids.push(id);
            }
        }
        let mut next = difat_start;
        let mut seen = vec![false; sector_count];
        for _ in 0..difat_count {
            if ids.len() >= fat_count || next == END {
                break;
            }
            let bytes = cfb.sector_bytes(next)?;
            let slot = seen
                .get_mut(next as usize)
                .ok_or(GraphPayloadError::Malformed("sector out of range"))?;
            if std::mem::replace(slot, true) {
                return bad("DIFAT loop");
            }
            let per = sector / 4 - 1;
            for i in 0..per {
                if let Some(id) = u32_at(bytes, 4 * i) {
                    ids.push(id);
                }
            }
            next = u32_at(bytes, per * 4).unwrap_or(END);
        }
        ids.truncate(fat_count);
        let mut fat = Vec::with_capacity(ids.len() * (sector / 4));
        for id in ids {
            let bytes = cfb.sector_bytes(id)?;
            fat.extend(words(bytes));
        }
        cfb.fat = fat;
        Ok(cfb)
    }

    /// The bytes of sector `id`; the last one may be cut short.
    fn sector_bytes(&self, id: u32) -> Result<&'a [u8], GraphPayloadError> {
        let id = id as usize;
        if id >= self.sector_count {
            return bad("sector out of range");
        }
        let start = (id + 1) * self.sector;
        let end = (start + self.sector).min(self.file.len());
        self.file
            .get(start..end)
            .map_or_else(|| bad("sector out of range"), Ok)
    }

    /// Sector ids of the chain from `start`, at most `want` of them; a loop, a
    /// free or reserved link, or a sector beyond the file is `Malformed`.
    fn chain(
        &self,
        start: u32,
        table: &[u32],
        limit: usize,
        want: usize,
    ) -> Result<Vec<u32>, GraphPayloadError> {
        let mut ids = Vec::new();
        let mut seen = vec![false; limit];
        let mut cur = start;
        while cur != END && ids.len() < want {
            if cur > MAX_REGULAR {
                return bad("broken chain");
            }
            let slot = seen
                .get_mut(cur as usize)
                .ok_or(GraphPayloadError::Malformed("sector out of range"))?;
            if std::mem::replace(slot, true) {
                return bad("chain loop");
            }
            ids.push(cur);
            cur = table.get(cur as usize).copied().unwrap_or(FREE);
        }
        Ok(ids)
    }

    /// The bytes of a regular chain, cut at `size` (when it is shorter the
    /// file is damaged).
    fn read_chain(&self, start: u32, size: Option<usize>) -> Result<Vec<u8>, GraphPayloadError> {
        let want = size.map_or(usize::MAX, |s| s.div_ceil(self.sector));
        let ids = self.chain(start, &self.fat, self.sector_count, want)?;
        let mut out = Vec::with_capacity(ids.len() * self.sector);
        for id in ids {
            out.extend_from_slice(self.sector_bytes(id)?);
        }
        if let Some(size) = size {
            if out.len() < size {
                return bad("stream shorter than its size");
            }
            out.truncate(size);
        }
        Ok(out)
    }

    fn directory(&self) -> Result<Dir, GraphPayloadError> {
        let entries = self.read_chain(self.dir_start, None)?;
        Ok(Dir { entries })
    }

    fn size_of(&self, raw: u64) -> u64 {
        if self.mask_sizes {
            raw & 0xFFFF_FFFF
        } else {
            raw
        }
    }

    fn read_native(
        &self,
        dir: &Dir,
        native: Located,
    ) -> Result<Option<Vec<u8>>, GraphPayloadError> {
        let size = self.size_of(native.size);
        if size < ENVELOPE_MAGIC.len() as u64 {
            return Ok(None);
        }
        let mini = size < self.mini_cutoff;
        let mini_stream = if mini {
            Some(self.mini_stream(dir)?)
        } else {
            None
        };
        // Ours? Judged on the first bytes only, before any cap or walk.
        let head = match &mini_stream {
            Some(m) => m
                .stream
                .get((native.start as usize).saturating_mul(MINI_SECTOR)..)
                .filter(|_| native.start <= MAX_REGULAR)
                .map(<[u8]>::to_vec),
            None => Some(self.sector_bytes(native.start)?.to_vec()),
        };
        let Some(head) = head else {
            return bad("sector out of range");
        };
        if head.get(..4) != Some(ENVELOPE_MAGIC.as_slice()) {
            return Ok(None);
        }
        if size > envelope_limit(MAX_OBJECT_CLIPBOARD_BYTES) as u64 {
            return Err(GraphPayloadError::TooLarge {
                limit: MAX_OBJECT_CLIPBOARD_BYTES,
            });
        }
        if size > self.file.len() as u64 {
            return bad("stream larger than the file");
        }
        let size = size as usize;
        match mini_stream {
            None => self.read_chain(native.start, Some(size)).map(Some),
            Some(m) => {
                let want = size.div_ceil(MINI_SECTOR);
                let ids = self.chain(native.start, &m.fat, m.fat.len(), want)?;
                let mut out = Vec::with_capacity(want * MINI_SECTOR);
                for id in ids {
                    let from = id as usize * MINI_SECTOR;
                    let part = m
                        .stream
                        .get(from..(from + MINI_SECTOR).min(m.stream.len()))
                        .filter(|p| !p.is_empty())
                        .ok_or(GraphPayloadError::Malformed("sector out of range"))?;
                    out.extend_from_slice(part);
                }
                if out.len() < size {
                    return bad("stream shorter than its size");
                }
                out.truncate(size);
                Ok(Some(out))
            }
        }
    }

    fn mini_stream(&self, dir: &Dir) -> Result<MiniStream, GraphPayloadError> {
        let Some(root) = dir.entries.get(..ENTRY) else {
            return bad("empty directory");
        };
        let size = self.size_of(u64_at(root, 120).unwrap_or(0));
        let start = u32_at(root, 116).unwrap_or(END);
        if size > self.file.len() as u64 {
            return bad("mini stream larger than the file");
        }
        let stream = self.read_chain(start, Some(size as usize))?;
        let bytes = self.read_chain(self.mini_fat_start, None)?;
        let fat = words(&bytes).collect();
        Ok(MiniStream { stream, fat })
    }
}

struct MiniStream {
    stream: Vec<u8>,
    fat: Vec<u32>,
}

impl Dir {
    fn entry(&self, id: usize) -> Option<&[u8]> {
        let from = id.checked_mul(ENTRY)?;
        self.entries.get(from..from.checked_add(ENTRY)?)
    }

    /// The only stream named `Native` among the entries of the root storage
    /// (sub-storages are not entered). Every sibling is visited, whatever the
    /// order of the names.
    fn native(&self) -> Result<Option<Located>, GraphPayloadError> {
        let count = self.entries.len() / ENTRY;
        let Some(root) = self.entry(0) else {
            return bad("empty directory");
        };
        let mut seen = vec![false; count];
        if let Some(first) = seen.first_mut() {
            *first = true;
        }
        let mut stack = vec![u32_at(root, 76).unwrap_or(NO_STREAM)];
        let mut found: Option<Located> = None;
        while let Some(id) = stack.pop() {
            if id == NO_STREAM {
                continue;
            }
            let slot = seen
                .get_mut(id as usize)
                .ok_or(GraphPayloadError::Malformed("directory entry out of range"))?;
            if std::mem::replace(slot, true) {
                return bad("directory loop");
            }
            let Some(e) = self.entry(id as usize) else {
                return bad("directory entry out of range");
            };
            stack.push(u32_at(e, 68).unwrap_or(NO_STREAM));
            stack.push(u32_at(e, 72).unwrap_or(NO_STREAM));
            if e.get(66) == Some(&2) && is_native(e) {
                if found.is_some() {
                    return bad("two Native streams");
                }
                found = Some(Located {
                    start: u32_at(e, 116).unwrap_or(END),
                    size: u64_at(e, 120).unwrap_or(0),
                });
            }
        }
        Ok(found)
    }
}

fn is_native(entry: &[u8]) -> bool {
    let len = entry
        .get(64..66)
        .map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])));
    if !(2..=64).contains(&len) || len % 2 != 0 {
        return false;
    }
    let units: Vec<u16> = entry
        .get(..len - 2)
        .unwrap_or(&[])
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16(&units).is_ok_and(|name| name.eq_ignore_ascii_case(NATIVE_STREAM))
}
