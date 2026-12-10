//! Windows: an OLE object on the clipboard (#579, lot L4).
//!
//! Word, PowerPoint, Excel and LibreOffice paste an embedded object when the
//! clipboard offers `Embed Source` (the object's storage), `Object Descriptor`
//! and a picture; LibreOffice also asks for its own `Star Embed Source (XML)`
//! and `Star Object Descriptor (XML)`. Measured in the real Office (note
//! 4442277852 of #579): that list, and **neither SVG nor PNG**, pastes the
//! object in the five applications.
//!
//! The object is the compound file of the caller (`application/x-ole-storage`),
//! to which the picture is added as a stream whose name the caller gives (the
//! suites may start the server of the object only to draw it: it then reads the
//! picture from its storage). The class is read from the root storage, the user
//! type from its `CompObj`, the size from the frame of the picture.
//!
//! One `IDataObject` offers the six formats, in the order of the measure;
//! `OleSetClipboard` then `OleFlushClipboard` at once: the copy outlives the
//! application and a busy application cannot block a paste.
//!
//! Every COM object is `Agile = false`: the object lives on the thread that
//! offers, and an agile one would get its calls on another thread
//! (`stokesforge-ole/src/object.rs` explains the measure).

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

use windows::core::{implement, Error, Ref, Result, BOOL, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    DATA_S_SAMEFORMATETC, DV_E_DVASPECT, DV_E_FORMATETC, DV_E_TYMED, E_FAIL, E_INVALIDARG,
    E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, E_UNEXPECTED, HGLOBAL, OLE_E_ADVISENOTSUPPORTED, S_OK,
};
use windows::Win32::Graphics::Gdi::{
    DeleteEnhMetaFile, DeleteMetaFile, GetDC, GetWinMetaFileBits, ReleaseDC, SetEnhMetaFileBits,
    SetMetaFileBitsEx, MM_ANISOTROPIC,
};
use windows::Win32::System::Com::StructuredStorage::{
    CreateILockBytesOnHGlobal, ILockBytes, IStorage, ReadClassStg, ReadFmtUserTypeStg,
    StgCreateDocfile, StgCreateDocfileOnILockBytes, StgOpenStorageOnILockBytes,
};
use windows::Win32::System::Com::{
    CoTaskMemFree, IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA,
    DATADIR_GET, DVASPECT_CONTENT, FORMATETC, STATFLAG_NONAME, STATSTG, STGMEDIUM, STGMEDIUM_0,
    STGM_CREATE, STGM_DELETEONRELEASE, STGM_READ, STGM_READWRITE, STGM_SHARE_EXCLUSIVE, STGM_WRITE,
    TYMED, TYMED_ENHMF, TYMED_HGLOBAL, TYMED_ISTORAGE, TYMED_MFPICT,
};
use windows::Win32::System::DataExchange::{RegisterClipboardFormatW, METAFILEPICT};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{OleFlushClipboard, OleInitialize, OleSetClipboard};
use windows::Win32::UI::Shell::SHCreateStdEnumFmtEtc;

use crate::object_data::{
    emf_extent, object_descriptor, star_object_descriptor, user_type_of_comp_obj,
};
use crate::{mime, ClipboardError, Representation};

const CF_METAFILEPICT: u16 = 3;
const CF_ENHMETAFILE: u16 = 14;
/// `CLIPBRD_E_CANT_OPEN`: the clipboard is briefly open in another process.
const CLIPBRD_E_CANT_OPEN: HRESULT = HRESULT(0x8004_01D0_u32 as i32);
/// A few attempts, as the other Windows offers do.
const ATTEMPTS: u32 = 10;
const ATTEMPT_PAUSE: Duration = Duration::from_millis(30);

/// Largest object or picture taken (the clipboard of the caller is capped
/// well below; this only keeps a wrong call from allocating without limit).
const MAX_BYTES: usize = 1 << 30;

fn fail(code: HRESULT) -> Error {
    Error::from_hresult(code)
}

/// A COM entry point: a panic becomes `E_UNEXPECTED` instead of crossing the boundary.
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(fail(E_UNEXPECTED)))
}

fn backend(context: &str, error: &Error) -> ClipboardError {
    ClipboardError::Backend(format!("{context}: {error}"))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn register(name: &str) -> u16 {
    let name = wide(name);
    // SAFETY: `name` is a zero-terminated UTF-16 string that lives through the call.
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) as u16 }
}

struct Formats {
    embed_source: u16,
    object_descriptor: u16,
    star_embed_source: u16,
    star_object_descriptor: u16,
}

fn formats() -> Formats {
    Formats {
        embed_source: register("Embed Source"),
        object_descriptor: register("Object Descriptor"),
        star_embed_source: register("Star Embed Source (XML)"),
        star_object_descriptor: register("Star Object Descriptor (XML)"),
    }
}

fn format(cf: u16, tymed: TYMED) -> FORMATETC {
    FORMATETC {
        cfFormat: cf,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: tymed.0 as u32,
    }
}

fn medium(tymed: TYMED) -> STGMEDIUM {
    STGMEDIUM {
        tymed: tymed.0 as u32,
        u: STGMEDIUM_0 {
            hGlobal: HGLOBAL::default(),
        },
        pUnkForRelease: std::mem::ManuallyDrop::new(None),
    }
}

unsafe fn hglobal_from(bytes: &[u8]) -> Result<HGLOBAL> {
    let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
    let at = GlobalLock(handle);
    if at.is_null() {
        return Err(fail(E_OUTOFMEMORY));
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
    let _ = GlobalUnlock(handle);
    Ok(handle)
}

/// The compound file `bytes` opened for reading, in memory.
unsafe fn open_storage(bytes: &[u8]) -> Result<IStorage> {
    let lock_bytes = CreateILockBytesOnHGlobal(Some(hglobal_from(bytes)?), true)?;
    StgOpenStorageOnILockBytes(
        &lock_bytes,
        None,
        STGM_READ | STGM_SHARE_EXCLUSIVE,
        None,
        None,
    )
}

/// A root stream of at most `limit` bytes, `None` when it is missing or larger.
unsafe fn read_stream(storage: &IStorage, name: &str, limit: u64) -> Option<Vec<u8>> {
    let name = wide(name);
    let stream = storage
        .OpenStream(
            PCWSTR(name.as_ptr()),
            None,
            STGM_READ | STGM_SHARE_EXCLUSIVE,
            0,
        )
        .ok()?;
    let mut stat = STATSTG::default();
    stream.Stat(&mut stat, STATFLAG_NONAME).ok()?;
    if stat.cbSize > limit {
        return None;
    }
    let mut bytes = vec![0u8; stat.cbSize as usize];
    let mut got = 0u32;
    stream
        .Read(
            bytes.as_mut_ptr() as *mut c_void,
            bytes.len() as u32,
            Some(&mut got),
        )
        .ok()
        .ok()?;
    bytes.truncate(got as usize);
    Some(bytes)
}

/// The object once prepared: the whole compound file (with its picture), its class and its user type.
struct Prepared {
    file: Vec<u8>,
    clsid: GUID,
    user_type: String,
}

/// Reads the class and the user type of the compound file `object`, copies it
/// into a new one and adds `picture` as the stream `stream`.
unsafe fn prepare(object: &[u8], stream: &str, picture: &[u8]) -> Result<Prepared> {
    let source = open_storage(object)?;
    let clsid = ReadClassStg(&source)?;
    if clsid == GUID::zeroed() {
        return Err(fail(E_INVALIDARG));
    }
    // The user type is in the `CompObj` stream. Read from the stream itself:
    // `ReadFmtUserTypeStg` hands back nothing for it under Wine; it stays the fallback.
    let user_type = match read_stream(&source, "\u{1}CompObj", 4096) {
        Some(bytes) => user_type_of_comp_obj(&bytes),
        None => None,
    }
    .or_else(|| {
        let mut name = PWSTR::null();
        let mut cf = 0u16;
        match ReadFmtUserTypeStg(&source, &mut cf, Some(&mut name)) {
            Ok(()) if !name.is_null() => {
                let text = name.to_string().ok();
                CoTaskMemFree(Some(name.0 as *const c_void));
                text
            }
            _ => None,
        }
    })
    .unwrap_or_default();

    let lock_bytes: ILockBytes = CreateILockBytesOnHGlobal(None, true)?;
    let target = StgCreateDocfileOnILockBytes(
        &lock_bytes,
        STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE,
        0,
    )?;
    source.CopyTo(None, None, &target)?;
    let name = wide(stream);
    let preview = target.CreateStream(
        PCWSTR(name.as_ptr()),
        STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE,
        0,
        0,
    )?;
    let mut done = 0usize;
    while done < picture.len() {
        let chunk = (picture.len() - done).min(1 << 30) as u32;
        let mut written = 0u32;
        preview
            .Write(
                picture.as_ptr().add(done) as *const c_void,
                chunk,
                Some(&mut written),
            )
            .ok()?;
        if written == 0 {
            return Err(fail(E_FAIL));
        }
        done += written as usize;
    }
    drop(preview);
    target.Commit(0)?;
    let mut stat = STATSTG::default();
    lock_bytes.Stat(&mut stat, STATFLAG_NONAME.0 as u32)?;
    let size = usize::try_from(stat.cbSize)
        .ok()
        .filter(|size| *size <= MAX_BYTES)
        .ok_or_else(|| fail(E_OUTOFMEMORY))?;
    let mut file = vec![0u8; size];
    let mut read = 0u32;
    lock_bytes.ReadAt(
        0,
        file.as_mut_ptr() as *mut c_void,
        size as u32,
        Some(&mut read),
    )?;
    file.truncate(read as usize);
    Ok(Prepared {
        file,
        clsid,
        user_type,
    })
}

/// The class as 16 bytes, the order of a GUID in memory and on disk.
fn clsid_bytes(clsid: &GUID) -> [u8; 16] {
    let mut out = [0u8; 16];
    out[..4].copy_from_slice(&clsid.data1.to_le_bytes());
    out[4..6].copy_from_slice(&clsid.data2.to_le_bytes());
    out[6..8].copy_from_slice(&clsid.data3.to_le_bytes());
    out[8..].copy_from_slice(&clsid.data4);
    out
}

/// The picture as a classic metafile (for containers that ask `CF_METAFILEPICT`).
unsafe fn metafile_picture(emf: &[u8], extent: (i32, i32)) -> Result<STGMEDIUM> {
    let enhanced = SetEnhMetaFileBits(emf);
    if enhanced.is_invalid() {
        return Err(fail(E_FAIL));
    }
    let reference = GetDC(None);
    let size = GetWinMetaFileBits(enhanced, None, MM_ANISOTROPIC.0, reference);
    let mut bits = vec![0u8; size as usize];
    let written = if size > 0 {
        GetWinMetaFileBits(enhanced, Some(&mut bits), MM_ANISOTROPIC.0, reference)
    } else {
        0
    };
    ReleaseDC(None, reference);
    let _ = DeleteEnhMetaFile(Some(enhanced));
    if written == 0 {
        return Err(fail(E_FAIL));
    }
    let classic = SetMetaFileBitsEx(&bits);
    if classic.is_invalid() {
        return Err(fail(E_FAIL));
    }
    let handle = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<METAFILEPICT>())?;
    let at = GlobalLock(handle) as *mut METAFILEPICT;
    if at.is_null() {
        let _ = DeleteMetaFile(classic);
        return Err(fail(E_OUTOFMEMORY));
    }
    *at = METAFILEPICT {
        mm: MM_ANISOTROPIC.0,
        xExt: extent.0,
        yExt: extent.1,
        hMF: classic,
    };
    let _ = GlobalUnlock(handle);
    let mut out = medium(TYMED_MFPICT);
    out.u.hMetaFilePict = handle.0;
    Ok(out)
}

#[implement(IDataObject, Agile = false)]
struct ObjectData {
    object: Prepared,
    emf: Vec<u8>,
    extent: (i32, i32),
    known: Formats,
    object_descriptor: Vec<u8>,
    star_descriptor: Vec<u8>,
}

impl ObjectData {
    fn format_list(&self) -> Vec<FORMATETC> {
        vec![
            format(self.known.embed_source, TYMED_ISTORAGE),
            format(self.known.object_descriptor, TYMED_HGLOBAL),
            format(CF_ENHMETAFILE, TYMED_ENHMF),
            format(CF_METAFILEPICT, TYMED_MFPICT),
            format(self.known.star_embed_source, TYMED_HGLOBAL),
            format(self.known.star_object_descriptor, TYMED_HGLOBAL),
        ]
    }
}

impl IDataObject_Impl for ObjectData_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> Result<STGMEDIUM> {
        if pformatetcin.is_null() {
            return Err(fail(E_POINTER));
        }
        let wanted = unsafe { *pformatetcin };
        guarded(|| unsafe {
            let known = &self.known;
            let accepts = |t: TYMED| wanted.tymed & (t.0 as u32) != 0;
            if wanted.dwAspect != DVASPECT_CONTENT.0 {
                return Err(fail(DV_E_DVASPECT));
            }
            let cf = wanted.cfFormat;
            match cf {
                CF_ENHMETAFILE => {
                    if !accepts(TYMED_ENHMF) {
                        return Err(fail(DV_E_TYMED));
                    }
                    let handle = SetEnhMetaFileBits(&self.emf);
                    if handle.is_invalid() {
                        return Err(fail(E_FAIL));
                    }
                    let mut out = medium(TYMED_ENHMF);
                    out.u.hEnhMetaFile = handle;
                    Ok(out)
                }
                CF_METAFILEPICT => {
                    if !accepts(TYMED_MFPICT) {
                        return Err(fail(DV_E_TYMED));
                    }
                    metafile_picture(&self.emf, self.extent)
                }
                _ if cf == known.embed_source => {
                    if !accepts(TYMED_ISTORAGE) {
                        return Err(fail(DV_E_TYMED));
                    }
                    let copy = StgCreateDocfile(
                        PCWSTR::null(),
                        STGM_CREATE | STGM_READWRITE | STGM_SHARE_EXCLUSIVE | STGM_DELETEONRELEASE,
                        None,
                    )?;
                    open_storage(&self.object.file)?.CopyTo(None, None, &copy)?;
                    let mut out = medium(TYMED_ISTORAGE);
                    out.u.pstg = std::mem::ManuallyDrop::new(Some(copy));
                    Ok(out)
                }
                _ if cf == known.object_descriptor
                    || cf == known.star_embed_source
                    || cf == known.star_object_descriptor =>
                {
                    if !accepts(TYMED_HGLOBAL) {
                        return Err(fail(DV_E_TYMED));
                    }
                    let bytes: &[u8] = if cf == known.object_descriptor {
                        &self.object_descriptor
                    } else if cf == known.star_embed_source {
                        &self.object.file
                    } else {
                        &self.star_descriptor
                    };
                    let mut out = medium(TYMED_HGLOBAL);
                    out.u.hGlobal = hglobal_from(bytes)?;
                    Ok(out)
                }
                _ => Err(fail(DV_E_FORMATETC)),
            }
        })
    }

    fn GetDataHere(&self, pformatetc: *const FORMATETC, pmedium: *mut STGMEDIUM) -> Result<()> {
        if pformatetc.is_null() || pmedium.is_null() {
            return Err(fail(E_POINTER));
        }
        let wanted = unsafe { *pformatetc };
        guarded(|| unsafe {
            if wanted.cfFormat != self.known.embed_source
                || wanted.tymed & (TYMED_ISTORAGE.0 as u32) == 0
            {
                return Err(fail(DV_E_FORMATETC));
            }
            let target = (*pmedium)
                .u
                .pstg
                .as_ref()
                .ok_or_else(|| fail(E_POINTER))?
                .clone();
            open_storage(&self.object.file)?.CopyTo(None, None, &target)
        })
    }

    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
        if pformatetc.is_null() {
            return E_POINTER;
        }
        let wanted = unsafe { *pformatetc };
        if wanted.dwAspect != DVASPECT_CONTENT.0 {
            return DV_E_DVASPECT;
        }
        match self
            .format_list()
            .iter()
            .find(|f| f.cfFormat == wanted.cfFormat)
        {
            None => DV_E_FORMATETC,
            Some(f) if f.tymed & wanted.tymed == 0 => DV_E_TYMED,
            Some(_) => S_OK,
        }
    }

    fn GetCanonicalFormatEtc(
        &self,
        pformatectin: *const FORMATETC,
        pformatetcout: *mut FORMATETC,
    ) -> HRESULT {
        unsafe {
            if !pformatetcout.is_null() && !pformatectin.is_null() {
                *pformatetcout = *pformatectin;
                (*pformatetcout).ptd = std::ptr::null_mut();
            }
        }
        DATA_S_SAMEFORMATETC
    }

    fn SetData(
        &self,
        _pformatetc: *const FORMATETC,
        _pmedium: *const STGMEDIUM,
        _frelease: BOOL,
    ) -> Result<()> {
        Err(fail(E_NOTIMPL))
    }

    fn EnumFormatEtc(&self, dwdirection: u32) -> Result<IEnumFORMATETC> {
        guarded(|| {
            if dwdirection != DATADIR_GET.0 as u32 {
                return Err(fail(E_NOTIMPL));
            }
            unsafe { SHCreateStdEnumFmtEtc(&self.format_list()) }
        })
    }

    fn DAdvise(
        &self,
        _pformatetc: *const FORMATETC,
        _advf: u32,
        _padvsink: Ref<IAdviseSink>,
    ) -> Result<u32> {
        Err(fail(OLE_E_ADVISENOTSUPPORTED))
    }

    fn DUnadvise(&self, _dwconnection: u32) -> Result<()> {
        Err(fail(OLE_E_ADVISENOTSUPPORTED))
    }

    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        Err(fail(OLE_E_ADVISENOTSUPPORTED))
    }
}

/// Puts `object` and its picture on the clipboard, through OLE, and renders
/// them at once so that the copy outlives the caller.
pub(crate) fn offer(
    object: &Representation,
    representations: &[Representation],
) -> std::result::Result<(), ClipboardError> {
    let picture = representations
        .iter()
        .find(|rep| rep.mime == mime::EMF)
        .ok_or_else(|| {
            ClipboardError::Backend("an OLE object is offered with its picture (EMF)".to_owned())
        })?;
    let stream = object.preview_stream.ok_or_else(|| {
        ClipboardError::Backend(
            "an OLE object is offered with the name of its preview stream".to_owned(),
        )
    })?;
    let extent = emf_extent(&picture.bytes).ok_or_else(|| {
        ClipboardError::Backend("the picture of the object is not an enhanced metafile".to_owned())
    })?;
    if object.bytes.len() > MAX_BYTES || picture.bytes.len() > MAX_BYTES {
        return Err(ClipboardError::Backend(
            "the object is too large for the clipboard".to_owned(),
        ));
    }
    // SAFETY: plain OLE calls on data this function owns; every COM object
    // created here is released before returning or handed to the clipboard.
    unsafe {
        // Already initialised (winit does it for drag and drop): not an error.
        let _ = OleInitialize(None);
        let prepared = prepare(&object.bytes, stream, &picture.bytes)
            .map_err(|error| backend("could not prepare the OLE object", &error))?;
        let clsid = clsid_bytes(&prepared.clsid);
        let data: IDataObject = ObjectData {
            object_descriptor: object_descriptor(clsid, extent, &prepared.user_type, "StokesForge"),
            star_descriptor: star_object_descriptor(clsid, extent, &prepared.user_type, ""),
            object: prepared,
            emf: picture.bytes.to_vec(),
            extent,
            known: formats(),
        }
        .into();
        let mut attempt = 0;
        loop {
            attempt += 1;
            match OleSetClipboard(&data) {
                Ok(()) => break,
                Err(error) if error.code() == CLIPBRD_E_CANT_OPEN && attempt < ATTEMPTS => {
                    std::thread::sleep(ATTEMPT_PAUSE);
                }
                Err(error) => return Err(backend("could not set the clipboard", &error)),
            }
        }
        OleFlushClipboard().map_err(|error| backend("could not render the clipboard", &error))
    }
}
