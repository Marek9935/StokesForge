//! Reading and writing the streams of the object's `IStorage`.
//!
//! The persistent state of an object is two streams: `Native` (the envelope,
//! opaque here, only checked to start with `SFGP`) and `Preview` (the bytes of
//! an enhanced metafile, ours; absent in an object made elsewhere). Any other
//! stream of a storage is left alone: nothing here lists or removes them.

use std::ffi::c_void;

use windows::core::{Error, Result, PCWSTR};
use windows::Win32::Foundation::{
    E_UNEXPECTED, STG_E_FILENOTFOUND, STG_E_INVALIDHEADER, STG_E_WRITEFAULT,
};
use windows::Win32::System::Com::StructuredStorage::{
    IStorage, WriteClassStg, WriteFmtUserTypeStg,
};
use windows::Win32::System::Com::{
    IStream, STATFLAG_NONAME, STATSTG, STGM_CREATE, STGM_READ, STGM_SHARE_EXCLUSIVE, STGM_WRITE,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;

use crate::ids::{ENVELOPE_MAGIC, NATIVE_STREAM, PREVIEW_STREAM, PROG_ID, USER_TYPE};
use crate::link::MAX_ENVELOPE_BYTES;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The clipboard format registered under the ProgID, the one `WriteFmtUserTypeStg` records.
pub fn own_format() -> u16 {
    let name = wide(PROG_ID);
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) as u16 }
}

fn err(code: windows::core::HRESULT) -> Error {
    Error::from_hresult(code)
}

/// Everything in a stream, at most `limit` bytes.
unsafe fn read_all(stream: &IStream, limit: u64) -> Result<Vec<u8>> {
    let mut stat = STATSTG::default();
    stream.Stat(&mut stat, STATFLAG_NONAME)?;
    if stat.cbSize > limit {
        return Err(err(STG_E_INVALIDHEADER));
    }
    let size = stat.cbSize as usize;
    let mut bytes = vec![0u8; size];
    let mut done = 0usize;
    while done < size {
        let mut got = 0u32;
        let want = (size - done).min(1 << 30) as u32;
        stream
            .Read(
                bytes.as_mut_ptr().add(done) as *mut c_void,
                want,
                Some(&mut got),
            )
            .ok()?;
        if got == 0 {
            break;
        }
        done += got as usize;
    }
    bytes.truncate(done);
    Ok(bytes)
}

/// A root stream, `Ok(None)` when it does not exist.
pub unsafe fn read_stream(storage: &IStorage, name: &str, limit: u64) -> Result<Option<Vec<u8>>> {
    let wide_name = wide(name);
    match storage.OpenStream(
        PCWSTR(wide_name.as_ptr()),
        None,
        STGM_READ | STGM_SHARE_EXCLUSIVE,
        0,
    ) {
        Ok(stream) => read_all(&stream, limit).map(Some),
        Err(e) if e.code() == STG_E_FILENOTFOUND => Ok(None),
        Err(e) => Err(e),
    }
}

pub unsafe fn write_stream(storage: &IStorage, name: &str, data: &[u8]) -> Result<()> {
    let wide_name = wide(name);
    let stream = storage.CreateStream(
        PCWSTR(wide_name.as_ptr()),
        STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE,
        0,
        0,
    )?;
    let mut done = 0usize;
    while done < data.len() {
        let chunk = (data.len() - done).min(1 << 30) as u32;
        let mut written = 0u32;
        stream
            .Write(
                data.as_ptr().add(done) as *const c_void,
                chunk,
                Some(&mut written),
            )
            .ok()?;
        if written == 0 {
            return Err(err(STG_E_WRITEFAULT));
        }
        done += written as usize;
    }
    Ok(())
}

/// Removes a root stream; one that is not there is not an error.
unsafe fn remove_stream(storage: &IStorage, name: &str) -> Result<()> {
    let wide_name = wide(name);
    match storage.DestroyElement(PCWSTR(wide_name.as_ptr())) {
        Err(e) if e.code() == STG_E_FILENOTFOUND => Ok(()),
        other => other,
    }
}

/// What a storage holds of an object: the envelope (checked to start with `SFGP`) and the preview.
pub struct Stored {
    pub envelope: Vec<u8>,
    pub preview: Option<Vec<u8>>,
}

pub unsafe fn load(storage: &IStorage) -> Result<Stored> {
    let envelope = read_stream(storage, NATIVE_STREAM, MAX_ENVELOPE_BYTES)?
        .ok_or_else(|| err(STG_E_FILENOTFOUND))?;
    if !envelope.starts_with(ENVELOPE_MAGIC) {
        return Err(err(STG_E_INVALIDHEADER));
    }
    // A preview that cannot be read is not a reason to lose the object.
    let preview = read_stream(storage, PREVIEW_STREAM, MAX_ENVELOPE_BYTES)
        .ok()
        .flatten();
    Ok(Stored { envelope, preview })
}

/// Class, user type, `Native`, and `Preview` (removed when there is none).
pub unsafe fn save(storage: &IStorage, envelope: &[u8], preview: Option<&[u8]>) -> Result<()> {
    if envelope.is_empty() {
        return Err(err(E_UNEXPECTED));
    }
    write_stream(storage, NATIVE_STREAM, envelope)?;
    match preview {
        Some(bytes) => write_stream(storage, PREVIEW_STREAM, bytes)?,
        None => remove_stream(storage, PREVIEW_STREAM)?,
    }
    let clsid = windows::core::GUID::from_u128(crate::ids::CLSID);
    WriteClassStg(storage, &clsid)?;
    let user_type = wide(USER_TYPE);
    WriteFmtUserTypeStg(storage, own_format(), PCWSTR(user_type.as_ptr()))?;
    Ok(())
}
