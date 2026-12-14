use std::{
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
    },
    core::w,
};

fn command(path: &Path) -> Result<Vec<u16>, String> {
    let path: Vec<_> = path.as_os_str().encode_wide().collect();
    let command: Vec<_> = [34].into_iter().chain(path).chain([34, 0]).collect();
    if command.len() > 260 {
        return Err(
            "The program path is too long for Windows sign-in. Move ReLauncher to a shorter path."
                .into(),
        );
    }
    Ok(command)
}

// Called only after an explicit change to the startup checkbox. Launching the
// application or cross-testing another build never rewrites an existing entry.
pub(super) fn set_enabled(enabled: bool) -> Result<(), String> {
    let data = if enabled {
        command(&std::env::current_exe().map_err(|e| e.to_string())?)?
    } else {
        Vec::new()
    };
    let run = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("ReLauncher");
    let error = |code| format!("Cannot change launch at sign-in · Windows error {code}.");
    // SAFETY: HKCU only. name and data are terminated UTF-16. The opened
    // key is closed before returning, including when a write fails.
    unsafe {
        let mut key = null_mut();
        let opened = if enabled {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                run,
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut key,
                null_mut(),
            )
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, run, 0, KEY_SET_VALUE, &mut key)
        };
        if !enabled && opened == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if opened != ERROR_SUCCESS {
            return Err(error(opened));
        }
        let result = if enabled {
            RegSetValueExW(
                key,
                name,
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(key, name)
        };
        RegCloseKey(key);
        if result == ERROR_SUCCESS || (!enabled && result == ERROR_FILE_NOT_FOUND) {
            Ok(())
        } else {
            Err(error(result))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_entry_quotes_path_and_terminates_utf16() {
        let path = Path::new("Example Folder").join("Launcher Ω.exe");
        let value = String::from_utf16(&command(&path).unwrap()).unwrap();
        assert_eq!(value, format!("\"{}\"\0", path.display()));
        assert!(command(Path::new(&"a".repeat(300))).is_err());
    }
}
