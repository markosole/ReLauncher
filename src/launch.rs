//! One launch plan for execution and command previews. No command interpreter
//! participates except when the user explicitly selects a shell.
mod session;
use crate::model::{Action, Config, Kind, expand, format_args, quote};
pub use session::{elevated, helper_mode, revoke};
use std::collections::BTreeMap;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::{
        Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
        Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        SystemInformation::{GetSystemDirectoryW, GetWindowsDirectoryW},
        Threading::{CREATE_NEW_CONSOLE, GetExitCodeProcess, INFINITE, WaitForSingleObject},
    },
    UI::{
        Shell::{
            SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
            ShellExecuteExW,
        },
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};

#[derive(Debug)]
struct Plan {
    kind: Kind,
    admin: bool,
    program: String,
    args: Vec<String>,
    // CMD consumes text after /C or /K verbatim, not C runtime argv.
    cmd_tail: Option<String>,
    cwd: String,
    env: BTreeMap<String, String>,
}

fn windows_dir(system: bool) -> Result<PathBuf, String> {
    let mut buf = vec![0u16; 32768];
    let len = unsafe {
        if system {
            GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32)
        } else {
            GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32)
        }
    } as usize;
    if len == 0 || len >= buf.len() {
        return Err("Cannot find Windows system folders.".into());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn registered_app(name: &str, admin: bool) -> Option<PathBuf> {
    let key = wide(&format!(
        r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}"
    ));
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if admin && hive == HKEY_CURRENT_USER {
            continue;
        }
        let mut buf = vec![0u16; 32768];
        let mut bytes = (buf.len() * 2) as u32;
        // Only a terminated string value is accepted.
        if unsafe {
            RegGetValueW(
                hive,
                key.as_ptr(),
                null(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut bytes,
            )
        } == 0
            && bytes >= 2
            && bytes as usize <= 2 * buf.len()
        {
            let value = String::from_utf16_lossy(&buf[..bytes as usize / 2 - 1]);
            let p = PathBuf::from(value.trim_matches('"'));
            if p.is_absolute() && p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub(crate) fn program_path(s: &str, admin: bool) -> Result<String, String> {
    let expanded = expand(s)?;
    if Path::new(&expanded).is_absolute() {
        return Ok(expanded);
    }
    let mut name = expanded;
    if Path::new(&name).extension().is_none() {
        name.push_str(".exe");
    }
    // Avoid the app folder/current directory search done by CreateProcess.
    let system = windows_dir(true)?;
    let mut paths = vec![system.join(&name), windows_dir(false)?.join(&name)];
    if name.eq_ignore_ascii_case("powershell.exe") {
        paths.insert(0, system.join(r"WindowsPowerShell\v1.0\powershell.exe"));
    }
    // Admin commands must name a trusted executable explicitly if not installed
    // system-wide. Never search a medium-integrity user's PATH as administrator.
    if !admin && let Some(path) = std::env::var_os("PATH") {
        paths.extend(
            std::env::split_paths(&path)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(&name)),
        );
    }
    let path = paths
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| registered_app(&name, admin))
        .ok_or_else(|| format!("Cannot find {name}. Choose the full executable path."))?;
    path.into_os_string()
        .into_string()
        .map_err(|_| "Invalid program path.".into())
}

impl Plan {
    fn new(cfg: &Config, a: &Action) -> Result<Self, String> {
        cfg.validate_action(a)?;
        let admin = cfg.is_admin(a);
        let mut plan = Plan {
            kind: a.kind,
            admin,
            program: String::new(),
            args: a.args.clone(),
            cmd_tail: None,
            cwd: expand(&a.working_directory)?,
            env: a.env.clone(),
        };
        plan.program = match a.kind {
            Kind::Shell => {
                let shell = cfg
                    .shells
                    .iter()
                    .find(|s| s.id == a.shell)
                    .ok_or("Shell preset is missing.")?;
                let program = program_path(&shell.program, admin)?;
                let cmd = Path::new(&program)
                    .file_name()
                    .is_some_and(|s| s.eq_ignore_ascii_case("cmd.exe"));
                let has_token = shell.args.iter().any(|s| s == "{command}");
                if !has_token || !a.target.is_empty() {
                    for (i, s) in shell.args.iter().enumerate() {
                        if s != "{command}" {
                            plan.args.push(s.clone());
                        } else if !cmd {
                            plan.args.push(a.target.clone());
                        } else {
                            if i + 1 != shell.args.len()
                                || !plan.args.last().is_some_and(|s| {
                                    s.eq_ignore_ascii_case("/C") || s.eq_ignore_ascii_case("/K")
                                })
                            {
                                return Err("Place {command} after /C or /K at the end of the CMD template.".into());
                            }
                            if !plan.args.iter().any(|s| s.eq_ignore_ascii_case("/S")) {
                                plan.args.insert(0, "/S".into());
                            }
                            plan.cmd_tail = Some(format!("\"{}\"", a.target));
                        }
                    }
                }
                if cmd && !plan.args.iter().any(|s| s.eq_ignore_ascii_case("/D")) {
                    plan.args.insert(0, "/D".into());
                }
                program
            }
            Kind::OpenWith => {
                plan.args.push(expand(&a.target)?);
                program_path(&a.program, admin)?
            }
            Kind::Exe => program_path(&a.target, admin)?,
            Kind::Uri => a.target.clone(),
            _ => expand(&a.target)?,
        };
        Ok(plan)
    }

    fn line(&self) -> String {
        let mut line = quote(&self.program);
        if !self.args.is_empty() {
            line.push(' ');
            line.push_str(&format_args(&self.args));
        }
        if let Some(tail) = &self.cmd_tail {
            line.push(' ');
            line.push_str(tail);
        }
        line
    }

    fn start(self) -> Result<Option<OwnedHandle>, String> {
        if !self.cwd.is_empty() && !Path::new(&self.cwd).is_dir() {
            return Err("Working directory is missing or inaccessible.".into());
        }
        match self.kind {
            Kind::Shell | Kind::Exe | Kind::OpenWith => {
                if !Path::new(&self.program).is_file() {
                    return Err("Executable is missing or inaccessible.".into());
                }
                if self.kind == Kind::OpenWith
                    && !self.args.last().is_some_and(|s| Path::new(s).exists())
                {
                    return Err("File is missing or inaccessible.".into());
                }
                let mut cmd = Command::new(self.program);
                if self.kind == Kind::Shell {
                    cmd.creation_flags(CREATE_NEW_CONSOLE);
                }
                if !self.cwd.is_empty() {
                    cmd.current_dir(self.cwd);
                }
                cmd.args(self.args).envs(self.env);
                if let Some(tail) = self.cmd_tail {
                    cmd.raw_arg(tail);
                }
                cmd.spawn()
                    .map(|child| Some(child.into()))
                    .map_err(|e| e.to_string())
            }
            _ => {
                let target = Path::new(&self.program);
                if (self.kind == Kind::Folder && !target.is_dir())
                    || (matches!(self.kind, Kind::File | Kind::Shortcut) && !target.is_file())
                {
                    return Err("Target is missing or inaccessible.".into());
                }
                shell_open(
                    &self.program,
                    &format_args(&self.args),
                    &self.cwd,
                    self.admin,
                )
            }
        }
    }
}

// Shell associations and UAC can use COM. Balance initialization only when
// this thread owns a matching successful CoInitializeEx call.
fn shell_open(
    target: &str,
    args: &str,
    cwd: &str,
    runas: bool,
) -> Result<Option<OwnedHandle>, String> {
    let target = wide(target);
    let params = wide(args);
    let dir = wide(cwd);
    let verb = wide("runas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpVerb: if runas { verb.as_ptr() } else { null() },
        lpFile: target.as_ptr(),
        lpParameters: if args.is_empty() {
            null()
        } else {
            params.as_ptr()
        },
        lpDirectory: if cwd.is_empty() { null() } else { dir.as_ptr() },
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // String buffers and the structure remain alive through this synchronous
    // call. ShellExecuteEx returns a caller-owned process handle, if any.
    unsafe {
        let com = CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let result = if ShellExecuteExW(&mut info) == 0 {
            Err(io::Error::last_os_error().to_string())
        } else if info.hProcess.is_null() {
            Ok(None)
        } else {
            Ok(Some(OwnedHandle::from_raw_handle(info.hProcess)))
        };
        if com >= 0 {
            CoUninitialize();
        }
        result
    }
}

pub fn preview(cfg: &Config, a: &Action) -> Result<String, String> {
    Plan::new(cfg, a).map(|p| p.line())
}

/// Call on a worker. Completion means Windows accepted the launch. A newly
/// created process can still report a non-zero exit code asynchronously.
pub fn run(
    cfg: &Config,
    a: &Action,
    on_failure: impl FnOnce(String) + Send + 'static,
) -> Result<(), String> {
    if !a.enabled {
        return Err("Action is disabled.".into());
    }
    let child = if cfg.is_admin(a) {
        session::dispatch(cfg, a)?
    } else {
        Plan::new(cfg, a)?.start()?
    };
    if let Some(child) = child {
        let name = a.name.clone();
        let _ = std::thread::Builder::new()
            .name("action-exit".into())
            .spawn(move || {
                let mut code = 0;
                // Keep the process handle owned by this watcher until it exits.
                let ok = unsafe {
                    WaitForSingleObject(child.as_raw_handle(), INFINITE) == WAIT_OBJECT_0
                        && GetExitCodeProcess(child.as_raw_handle(), &mut code) != 0
                };
                if ok && code != 0 && code != 0xC000013A {
                    on_failure(format!("{name} · exit code {code}"));
                }
            });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn shell_preview_resolves_preset_and_keeps_command_together() {
        let cfg = Config::default();
        let mut a = cfg.actions[0].clone();
        let plain = preview(&cfg, &a).unwrap();
        assert!(plain.to_lowercase().contains("cmd.exe"));
        assert!(!plain.contains("/K"));
        a.target = r#"echo "Project Atlas" && echo done"#.into();
        let cmd = Plan::new(&cfg, &a).unwrap();
        assert_eq!(cmd.args, ["/S", "/D", "/K"]);
        assert_eq!(
            cmd.cmd_tail.as_deref(),
            Some(r#""echo "Project Atlas" && echo done""#)
        );
        a.shell = "powershell".into();
        a.target = "Write-Output 'Project Atlas'".into();
        let ps = Plan::new(&cfg, &a).unwrap();
        assert_eq!(ps.args, ["-NoExit", "-Command", &a.target]);
        assert!(ps.cmd_tail.is_none());
    }

    #[test]
    fn batch_guide_preserves_directory_and_quoted_argument() {
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        let dir = tempfile::Builder::new()
            .prefix("Demo Tools ")
            .tempdir()
            .unwrap();
        std::fs::write(
            dir.path().join("hello.bat"),
            b"@echo off\r\necho Hello, %~1!\r\n",
        )
        .unwrap();
        let mut cfg = Config::default();
        cfg.shells[0].args[1] = "/C".into();
        cfg.actions[0].target = r#"call "hello.bat" "Project Atlas""#.into();
        cfg.actions[0].working_directory = dir.path().to_string_lossy().to_string();
        let plan = Plan::new(&cfg, &cfg.actions[0]).unwrap();
        let output = Command::new(plan.program)
            .creation_flags(CREATE_NO_WINDOW)
            .current_dir(plan.cwd)
            .args(plan.args)
            .raw_arg(plan.cmd_tail.unwrap())
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "Hello, Project Atlas!"
        );
    }

    #[test]
    fn hidden_cmd_receives_exact_synthetic_text() {
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        let mut cfg = Config::default();
        cfg.shells[0].args[1] = "/C".into();
        cfg.actions[0].target = r#"echo "Project Atlas""#.into();
        let plan = Plan::new(&cfg, &cfg.actions[0]).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let output = Command::new(plan.program)
            .creation_flags(CREATE_NO_WINDOW)
            .current_dir(dir.path())
            .args(plan.args)
            .raw_arg(plan.cmd_tail.unwrap())
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            r#""Project Atlas""#
        );
    }

    #[test]
    fn file_and_uri_previews_are_data_and_open_with_appends_path() {
        let cfg = Config::default();
        let mut a = Action {
            kind: Kind::File,
            section: "Tools".into(),
            target: r"%TEMP%\Project Atlas.txt".into(),
            ..Default::default()
        };
        let path = expand(&a.target).unwrap();
        assert_eq!(preview(&cfg, &a).unwrap(), quote(&path));
        a.kind = Kind::OpenWith;
        a.program = "notepad.exe".into();
        a.args = vec!["/p".into()];
        let plan = Plan::new(&cfg, &a).unwrap();
        assert_eq!(plan.args, ["/p", &path]);
        a.kind = Kind::Uri;
        a.args.clear();
        a.target = "https://example.org/?x=1&y=two%20words".into();
        assert_eq!(preview(&cfg, &a).unwrap(), a.target);
    }

    #[test]
    fn reject_disabled_and_missing_targets_before_dispatch() {
        let cfg = Config::default();
        let mut a = cfg.actions[0].clone();
        a.enabled = false;
        assert!(run(&cfg, &a, |_| {}).is_err());
        a.enabled = true;
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.exe").to_string_lossy().to_string();
        a.working_directory = missing.clone();
        assert!(run(&cfg, &a, |_| {}).is_err());
        a.working_directory.clear();
        a.kind = Kind::Exe;
        a.target = missing;
        assert!(run(&cfg, &a, |_| {}).is_err());
    }

    // The test executable runs only this fixture when spawned by the next test.
    #[test]
    fn synthetic_child() {
        if std::env::var("RELAUNCHER_TEST_CHILD").as_deref() == Ok("exit test") {
            std::process::exit(19);
        }
    }

    #[test]
    fn real_child_nonzero_exit_reaches_callback() {
        let cfg = Config::default();
        let dir = tempfile::tempdir().unwrap();
        let a = Action {
            name: "Test tool".into(),
            section: "Tools".into(),
            kind: Kind::Exe,
            target: std::env::current_exe()
                .unwrap()
                .to_string_lossy()
                .to_string(),
            working_directory: dir.path().to_string_lossy().to_string(),
            args: vec![
                "--exact".into(),
                "launch::tests::synthetic_child".into(),
                "--quiet".into(),
            ],
            env: BTreeMap::from([("RELAUNCHER_TEST_CHILD".into(), "exit test".into())]),
            ..Default::default()
        };
        let (tx, rx) = std::sync::mpsc::channel();
        run(&cfg, &a, move |e| tx.send(e).unwrap()).unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(8)).unwrap(),
            "Test tool · exit code 19"
        );
    }
}
