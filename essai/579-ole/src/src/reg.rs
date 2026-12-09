//! HKCU registration, 64-bit and 32-bit views. Uninstall removes exactly what install writes.
use sfole::*;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HMODULE, MAX_PATH};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::*;

fn exe_path() -> String {
    let mut buf = [0u16; MAX_PATH as usize * 2];
    let n = unsafe { GetModuleFileNameW(None::<HMODULE>, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

pub fn install() -> Result<String, String> {
    let exe = exe_path();
    let base = format!("Software\\Classes\\CLSID\\{CLSID_STR}");
    let clsid_entries: Vec<(String, String)> = vec![
        (String::new(), USER_TYPE.into()),
        ("LocalServer32".into(), format!("\"{exe}\"")),
        ("InprocHandler32".into(), "ole32.dll".into()),
        ("ProgID".into(), PROGID.into()),
        ("VersionIndependentProgID".into(), PROGID_VI.into()),
        ("verb\\0".into(), "&Edit,0,2".into()),
        ("MiscStatus".into(), "0".into()),
        ("MiscStatus\\1".into(), "528".into()),
        ("DataFormats\\GetSet\\0".into(), "14,1,64,1".into()),
        ("AuxUserType\\2".into(), USER_TYPE.into()),
        ("AuxUserType\\3".into(), "StokesForge".into()),
        ("DefaultIcon".into(), format!("{exe},0")),
    ];
    let mut failures = Vec::new();
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        for (sub, val) in &clsid_entries {
            let path = if sub.is_empty() { base.clone() } else { format!("{base}\\{sub}") };
            if !reg_set_str(&path, None, val, view) {
                failures.push(format!("{path} (view {})", view.0));
            }
        }
    }
    let progid_entries: Vec<(String, String)> = vec![
        (format!("Software\\Classes\\{PROGID}"), USER_TYPE.into()),
        (format!("Software\\Classes\\{PROGID}\\CLSID"), CLSID_STR.into()),
        (format!("Software\\Classes\\{PROGID_VI}"), USER_TYPE.into()),
        (format!("Software\\Classes\\{PROGID_VI}\\CLSID"), CLSID_STR.into()),
        (format!("Software\\Classes\\{PROGID_VI}\\CurVer"), PROGID.into()),
    ];
    for (path, val) in &progid_entries {
        if !reg_set_str(path, None, val, REG_SAM_FLAGS(0)) {
            failures.push(path.clone());
        }
    }
    if failures.is_empty() {
        Ok(format!("Enregistré pour {exe}"))
    } else {
        Err(format!("Échec d'écriture : {}", failures.join(", ")))
    }
}

pub fn uninstall() -> Result<String, String> {
    unsafe {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let mut hk = HKEY::default();
            let p = wide("Software\\Classes\\CLSID");
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(p.as_ptr()), None, KEY_ALL_ACCESS | view, &mut hk).0 == 0 {
                let c = wide(CLSID_STR);
                let _ = RegDeleteTreeW(hk, PCWSTR(c.as_ptr()));
                let _ = RegCloseKey(hk);
            }
        }
        for p in [format!("Software\\Classes\\{PROGID}"), format!("Software\\Classes\\{PROGID_VI}")] {
            let w = wide(&p);
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(w.as_ptr()));
        }
    }
    Ok("Désinstallé".into())
}
