//! The Windows side of the LibreOffice module (#612): which `soffice.bin` runs in
//! this session, and where `unopkg.com` is.
//!
//! The decisions are pure functions over lists ([`office_in_session`],
//! [`first_existing`]), tested everywhere; the Win32 calls are declared by hand
//! (as in `stokesforge-extensions`' `child.rs`), so that no crate is added.

#[cfg(any(windows, test))]
use std::path::PathBuf;

/// The program that runs `unopkg` on Windows: `unopkg.com` is the console one,
/// whose output a pipe reads.
#[cfg(any(windows, test))]
pub const UNOPKG_NAME: &str = "unopkg.com";

/// Does the list of `(image name, session)` hold a `soffice.bin` of `session`?
/// The name is compared without regard to case; `soffice.exe` is only the launcher.
#[cfg(any(windows, test))]
pub fn office_in_session(processes: &[(String, u32)], session: u32) -> bool {
    processes
        .iter()
        .any(|(name, other)| *other == session && name.eq_ignore_ascii_case("soffice.bin"))
}

/// The first `folder\name` that is an existing file (a registry key may be stale).
#[cfg(any(windows, test))]
pub fn first_existing(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    folders
        .iter()
        .map(|folder| folder.join(name))
        .find(|candidate| candidate.is_file())
}

/// `unopkg.com`, looked for in the registry, in the usual install folders, then
/// on `PATH`.
#[cfg(windows)]
pub fn find_unopkg() -> Option<PathBuf> {
    const KEY: &str = r"SOFTWARE\LibreOffice\UNO\InstallPath";
    let mut folders: Vec<PathBuf> = Vec::new();
    for root in [sys::HKEY_CURRENT_USER, sys::HKEY_LOCAL_MACHINE] {
        if let Some(path) = sys::registry_default(root, KEY) {
            folders.push(PathBuf::from(path));
        }
    }
    for variable in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(variable) {
            folders.push(
                std::path::Path::new(&base)
                    .join("LibreOffice")
                    .join("program"),
            );
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    first_existing(&folders, UNOPKG_NAME)
}

/// The default value of `HKEY_CURRENT_USER\sub_key`, when it is a string (#611).
#[cfg(windows)]
pub fn current_user_default(sub_key: &str) -> Option<String> {
    sys::registry_default(sys::HKEY_CURRENT_USER, sub_key)
}

/// Is a `soffice.bin` running in the session of this process?
#[cfg(windows)]
pub fn office_running() -> bool {
    let Some(session) = sys::session_of(std::process::id()) else {
        return false;
    };
    office_in_session(&process_list(), session)
}

/// Every process as `(image name, session)`; a process whose session is not
/// readable is left out.
#[cfg(windows)]
pub fn process_list() -> Vec<(String, u32)> {
    sys::processes()
        .into_iter()
        .filter_map(|(name, pid)| Some((name, sys::session_of(pid)?)))
        .collect()
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const TH32CS_SNAPPROCESS: u32 = 0x2;
    const MAX_PATH: usize = 260;
    pub const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    pub const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x2;
    const RRF_RT_REG_EXPAND_SZ: u32 = 0x4;
    const ERROR_SUCCESS: i32 = 0;

    #[repr(C)]
    struct ProcessEntry32W {
        size: u32,
        usage: u32,
        process_id: u32,
        default_heap_id: usize,
        module_id: u32,
        threads: u32,
        parent_process_id: u32,
        priority_class_base: i32,
        flags: u32,
        exe_file: [u16; MAX_PATH],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn ProcessIdToSessionId(process_id: u32, session_id: *mut u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            key: isize,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            value_type: *mut u32,
            data: *mut c_void,
            data_size: *mut u32,
        ) -> i32;
    }

    /// The session of process `pid`, if it can be told.
    pub fn session_of(pid: u32) -> Option<u32> {
        let mut session = 0u32;
        // SAFETY: `session` outlives the call; no pointer is kept.
        (unsafe { ProcessIdToSessionId(pid, &mut session) } != 0).then_some(session)
    }

    /// `(image name, process id)` of every process, from a Toolhelp snapshot.
    pub fn processes() -> Vec<(String, u32)> {
        let mut found = Vec::new();
        // SAFETY: the snapshot handle is checked, closed before returning, and
        // `entry` (with its `size` set, as `Process32FirstW` requires) outlives
        // every call that writes into it.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
                return found;
            }
            let mut entry: ProcessEntry32W = std::mem::zeroed();
            entry.size = std::mem::size_of::<ProcessEntry32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry) != 0;
            while more {
                let length = entry
                    .exe_file
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(MAX_PATH);
                found.push((
                    String::from_utf16_lossy(&entry.exe_file[..length]),
                    entry.process_id,
                ));
                more = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        found
    }

    /// The default value of `root\sub_key`, when it is a string.
    pub fn registry_default(root: isize, sub_key: &str) -> Option<String> {
        let sub_key: Vec<u16> = sub_key.encode_utf16().chain([0]).collect();
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
        let mut bytes = 0u32;
        // SAFETY: `sub_key` is NUL-terminated and outlives the calls; the first
        // call only asks for the size, the second writes at most `bytes` bytes
        // into a buffer of that many bytes.
        unsafe {
            let first = RegGetValueW(
                root,
                sub_key.as_ptr(),
                std::ptr::null(),
                flags,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut bytes,
            );
            if first != ERROR_SUCCESS || bytes == 0 {
                return None;
            }
            let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
            let mut capacity = (buffer.len() * 2) as u32;
            let second = RegGetValueW(
                root,
                sub_key.as_ptr(),
                std::ptr::null(),
                flags,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut capacity,
            );
            if second != ERROR_SUCCESS {
                return None;
            }
            let length = buffer
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(buffer.len());
            let text = String::from_utf16_lossy(&buffer[..length]);
            (!text.is_empty()).then_some(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(name: &str, session: u32) -> (String, u32) {
        (name.to_owned(), session)
    }

    #[test]
    fn only_soffice_bin_of_my_session_counts() {
        let mine = [process("explorer.exe", 1), process("SOFFICE.BIN", 1)];
        assert!(office_in_session(&mine, 1));
        let other_session = [process("soffice.bin", 2)];
        assert!(!office_in_session(&other_session, 1), "another session");
        let launcher = [process("soffice.exe", 1), process("soffice.bin.bak", 1)];
        assert!(!office_in_session(&launcher, 1), "not the real process");
        assert!(!office_in_session(&[], 1));
    }

    #[test]
    fn a_stale_folder_is_skipped_for_the_next_one_that_holds_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let stale = dir.path().join("stale");
        std::fs::create_dir_all(&stale).unwrap();
        let valid = dir.path().join("valid");
        std::fs::create_dir_all(&valid).unwrap();
        std::fs::write(valid.join(UNOPKG_NAME), "").unwrap();
        // A folder named like the program is not the program.
        std::fs::create_dir_all(dir.path().join("folder").join(UNOPKG_NAME)).unwrap();
        let missing = dir.path().join("missing");
        let folders = [
            missing.clone(),
            stale.clone(),
            dir.path().join("folder"),
            valid.clone(),
        ];
        assert_eq!(
            first_existing(&folders, UNOPKG_NAME),
            Some(valid.join(UNOPKG_NAME))
        );
        assert_eq!(first_existing(&[missing, stale], UNOPKG_NAME), None);
        assert_eq!(first_existing(&[], UNOPKG_NAME), None);
    }

    /// The real Toolhelp list holds this test's own program, in its own session.
    #[cfg(windows)]
    #[test]
    fn the_real_process_list_holds_this_test_in_its_session() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        let session = super::sys::session_of(std::process::id()).expect("own session");
        let list = process_list();
        assert!(
            list.iter()
                .any(|(image, other)| image.eq_ignore_ascii_case(&name) && *other == session),
            "{name} in session {session} not found among {} processes",
            list.len()
        );
    }
}
