use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;

pub(crate) const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Shell,
    Exe,
    Shortcut,
    File,
    Folder,
    Uri,
    OpenWith,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shell {
    pub id: String,
    pub name: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub run_as_admin: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub name: String,
    pub section: String,
    #[serde(rename = "type", alias = "kind")]
    pub kind: Kind,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub program: String,
    #[serde(default = "cmd")]
    pub shell: String,
    #[serde(default)]
    pub working_directory: String,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub hotkey: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub run_as_admin: bool,
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub close_panel_after_run: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    pub sections: Vec<String>,
    pub actions: Vec<Action>,
    pub shells: Vec<Shell>,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default = "yes")]
    pub show_floating_orb: bool,
    #[serde(default)]
    pub show_in_taskbar: bool,
    #[serde(default)]
    pub start_hidden: bool,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default)]
    pub close_panel_after_action: bool,
    #[serde(default = "yes")]
    pub confirm_admin: bool,
    #[serde(default = "yes")]
    pub check_for_updates: bool,
    #[serde(default = "yes")]
    pub animations: bool,
    #[serde(default)]
    pub monitor: usize,
    #[serde(default = "default_orb")]
    pub orb_size: u32,
    #[serde(default = "default_opacity")]
    pub orb_opacity: u8,
}

fn cmd() -> String {
    "cmd".into()
}
fn yes() -> bool {
    true
}
fn default_hotkey() -> String {
    "Ctrl+Alt+Space".into()
}
fn default_orb() -> u32 {
    52
}
fn default_opacity() -> u8 {
    100
}

/// Local catalog identifier, never used as a credential.
pub fn new_id() -> String {
    format!("{:016x}", RandomState::new().hash_one(()))
}

impl Default for Action {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: String::new(),
            section: String::new(),
            kind: Kind::Shell,
            target: String::new(),
            args: vec![],
            program: String::new(),
            shell: cmd(),
            working_directory: String::new(),
            env: BTreeMap::new(),
            icon: String::new(),
            hotkey: String::new(),
            tags: vec![],
            pinned: false,
            enabled: true,
            run_as_admin: false,
            confirm: false,
            close_panel_after_run: None,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        let action =
            |id: &str, name: &str, section: &str, kind: Kind, target: &str, tags: &[&str]| Action {
                id: id.into(),
                name: name.into(),
                section: section.into(),
                kind,
                target: target.into(),
                tags: tags.iter().map(|t| t.to_string()).collect(),
                ..Default::default()
            };
        Self {
            schema_version: 1,
            sections: vec!["Tools".into(), "Windows".into()],
            actions: vec![
                Action {
                    pinned: true,
                    ..action(
                        "cmd",
                        "Command Prompt",
                        "Tools",
                        Kind::Shell,
                        "",
                        &["terminal", "cmd", "shell"],
                    )
                },
                Action {
                    pinned: true,
                    ..action(
                        "explorer",
                        "File Explorer",
                        "Windows",
                        Kind::Exe,
                        "explorer.exe",
                        &["files", "folders"],
                    )
                },
                Action {
                    shell: "powershell".into(),
                    ..action(
                        "powershell",
                        "PowerShell",
                        "Tools",
                        Kind::Shell,
                        "",
                        &["ps", "terminal", "shell"],
                    )
                },
                action(
                    "notepad",
                    "Notepad",
                    "Tools",
                    Kind::Exe,
                    "notepad.exe",
                    &["text", "editor"],
                ),
                action(
                    "calculator",
                    "Calculator",
                    "Tools",
                    Kind::Exe,
                    "calc.exe",
                    &["math"],
                ),
                action(
                    "snip",
                    "Snipping Tool",
                    "Tools",
                    Kind::Uri,
                    "ms-screenclip:",
                    &["screenshot", "capture"],
                ),
                action(
                    "settings",
                    "Windows Settings",
                    "Windows",
                    Kind::Uri,
                    "ms-settings:",
                    &["preferences"],
                ),
                action(
                    "tasks",
                    "Task Manager",
                    "Windows",
                    Kind::Exe,
                    "taskmgr.exe",
                    &["processes"],
                ),
                Action {
                    run_as_admin: true,
                    confirm: true,
                    ..action(
                        "cmd-admin",
                        "Command Prompt",
                        "Windows",
                        Kind::Shell,
                        "",
                        &["cmd", "admin", "elevated"],
                    )
                },
            ],
            shells: vec![
                Shell {
                    id: cmd(),
                    name: "Command Prompt".into(),
                    program: "cmd.exe".into(),
                    args: vec!["/D".into(), "/K".into(), "{command}".into()],
                    ..Default::default()
                },
                Shell {
                    id: "powershell".into(),
                    name: "Windows PowerShell".into(),
                    program: "powershell.exe".into(),
                    args: vec!["-NoExit".into(), "-Command".into(), "{command}".into()],
                    ..Default::default()
                },
            ],
            theme: Theme::Dark,
            hotkey: default_hotkey(),
            show_floating_orb: true,
            show_in_taskbar: false,
            start_hidden: false,
            start_with_windows: false,
            close_panel_after_action: false,
            confirm_admin: true,
            check_for_updates: true,
            animations: true,
            monitor: 0,
            orb_size: default_orb(),
            orb_opacity: default_opacity(),
        }
    }
}

fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.trim() == s && !s.chars().any(char::is_control)
}

fn unique<'a>(items: impl Iterator<Item = &'a str>, what: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    for s in items {
        if !valid_name(s) {
            return Err(format!("{what} cannot be blank, padded or multiline."));
        }
        if !seen.insert(s.to_lowercase()) {
            return Err(format!("Duplicate {what} “{s}”."));
        }
    }
    Ok(())
}

pub(crate) fn expand(value: &str) -> Result<String, String> {
    if value.contains('\0') {
        return Err("Paths cannot contain NUL characters.".into());
    }
    if !value.contains('%') {
        return Ok(value.into());
    }
    let input: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let mut out = vec![0u16; 32768];
    // Both buffers live through the call and input is terminated.
    let count =
        unsafe { ExpandEnvironmentStringsW(input.as_ptr(), out.as_mut_ptr(), out.len() as u32) }
            as usize;
    if count == 0 || count > out.len() {
        return Err("Cannot expand path. Check its length and variables.".into());
    }
    String::from_utf16(&out[..count - 1]).map_err(|_| "Invalid Unicode in expanded path.".into())
}

fn check_path(path: &str, program: bool) -> Result<(), String> {
    let expanded = expand(path)?;
    if !valid_name(&expanded) || expanded.contains(['"', '*', '?', '<', '>', '|']) {
        return Err("Enter a path without quotes or wildcards.".into());
    }
    let p = Path::new(&expanded);
    let bare = !expanded.contains(['\\', '/', ':']) && !matches!(expanded.as_str(), "." | "..");
    if !(p.is_absolute() || (program && bare)) {
        return Err("Use an absolute path, optionally with %VARIABLES%.".into());
    }
    if program
        && p.extension()
            .is_some_and(|s| !s.eq_ignore_ascii_case("exe") && !s.eq_ignore_ascii_case("com"))
    {
        return Err("Choose an executable. Run scripts through a shell preset.".into());
    }
    Ok(())
}

fn validate_args(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a.contains('\0')) {
        Err("Arguments cannot contain NUL characters.".into())
    } else {
        Ok(())
    }
}

impl Config {
    pub fn is_admin(&self, action: &Action) -> bool {
        action.run_as_admin
            || (action.kind == Kind::Shell
                && self
                    .shells
                    .iter()
                    .any(|s| s.id == action.shell && s.run_as_admin))
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "Unsupported schema version {}. Expected version 1.",
                self.schema_version
            ));
        }
        if !(32..=96).contains(&self.orb_size) {
            return Err("Orb size must be between 32 and 96 px.".into());
        }
        if !(30..=100).contains(&self.orb_opacity) {
            return Err("Orb opacity must be between 30 and 100%.".into());
        }
        if self.sections.is_empty() {
            return Err("Keep at least one section.".into());
        }
        unique(self.sections.iter().map(String::as_str), "section name")?;
        unique(self.actions.iter().map(|a| a.id.as_str()), "action ID")?;
        unique(self.shells.iter().map(|s| s.id.as_str()), "shell ID")?;
        unique(self.shells.iter().map(|s| s.name.as_str()), "shell name")?;
        if !self.shells.iter().any(|s| s.id == "cmd") {
            return Err("Keep a default shell with ID “cmd”.".into());
        }
        for shell in &self.shells {
            check_path(&shell.program, true).map_err(|e| format!("{} · {e}", shell.name))?;
            validate_args(&shell.args)?;
            if shell.args.iter().filter(|s| *s == "{command}").count() > 1
                || shell
                    .args
                    .iter()
                    .any(|s| s.contains("{command}") && s != "{command}")
            {
                return Err(format!(
                    "{} · Use {{command}} once as a separate argument.",
                    shell.name
                ));
            }
            if Path::new(&expand(&shell.program)?)
                .file_stem()
                .is_some_and(|s| s.eq_ignore_ascii_case("cmd"))
                && let Some(i) = shell.args.iter().position(|s| s == "{command}")
                && (i + 1 != shell.args.len()
                    || i == 0
                    || !matches!(shell.args[i - 1].to_ascii_lowercase().as_str(), "/c" | "/k"))
            {
                return Err(format!(
                    "{} · End the CMD template with /C {{command}} or /K {{command}}.",
                    shell.name
                ));
            }
        }
        for a in &self.actions {
            if !valid_name(&a.name) {
                return Err("Enter a single-line action name without extra spaces.".into());
            }
            self.validate_action(a)
                .map_err(|e| format!("{} · {e}", a.name))?;
        }
        crate::desktop::validate_hotkeys(self)
    }

    pub(crate) fn validate_action(&self, a: &Action) -> Result<(), String> {
        if !self.sections.contains(&a.section) {
            return Err("Choose an existing section.".into());
        }
        if !a.working_directory.is_empty() {
            check_path(&a.working_directory, false)
                .map_err(|e| format!("Working directory · {e}"))?;
        }
        if a.target.contains('\0') || a.icon.contains('\0') {
            return Err("Target and icon cannot contain NUL characters.".into());
        }
        validate_args(&a.args)?;
        if !a.args.is_empty() && !matches!(a.kind, Kind::Exe | Kind::OpenWith | Kind::Shortcut) {
            return Err("Arguments require an executable, shortcut or Open With.".into());
        }
        if !a.env.is_empty() && !matches!(a.kind, Kind::Shell | Kind::Exe | Kind::OpenWith) {
            return Err("Environment variables require a shell or executable.".into());
        }
        let mut keys = HashSet::new();
        for (k, v) in &a.env {
            if !valid_name(k)
                || k.contains('=')
                || v.contains('\0')
                || !keys.insert(k.to_lowercase())
            {
                return Err("Check environment names and remove duplicate keys.".into());
            }
        }
        if a.run_as_admin && matches!(a.kind, Kind::File | Kind::Folder | Kind::Uri) {
            return Err("Elevation requires a shell, executable, Open With or shortcut.".into());
        }
        match a.kind {
            Kind::Shell => {
                let shell = self
                    .shells
                    .iter()
                    .find(|s| s.id == a.shell)
                    .ok_or("Choose an existing shell.")?;
                if !a.target.is_empty() && !shell.args.iter().any(|s| s == "{command}") {
                    return Err("Add {command} to the shell preset to run this command.".into());
                }
            }
            Kind::Uri => {
                let scheme = a.target.split_once(':').map_or("", |(s, _)| s);
                if scheme.len() < 2
                    || !scheme.as_bytes()[0].is_ascii_alphabetic()
                    || !scheme
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
                    || a.target
                        .chars()
                        .any(|c| c.is_control() || c.is_whitespace() || c == '"')
                {
                    return Err("Enter a URI with a protocol, such as https://example.org/.".into());
                }
            }
            Kind::Exe => check_path(&a.target, true)?,
            Kind::OpenWith => {
                check_path(&a.program, true)?;
                check_path(&a.target, false)?;
            }
            Kind::Shortcut => {
                check_path(&a.target, false)?;
                if !a.target.to_ascii_lowercase().ends_with(".lnk") {
                    return Err("Choose a .lnk shortcut.".into());
                }
            }
            Kind::File | Kind::Folder => check_path(&a.target, false)?,
        }
        Ok(())
    }

    /// Reading never creates, repairs or overwrites a malformed catalog.
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut data = Vec::new();
        File::open(path)
            .and_then(|f| f.take((MAX_BYTES + 1) as u64).read_to_end(&mut data))
            .map_err(|e| format!("Cannot read configuration · {e}"))?;
        if data.len() > MAX_BYTES {
            return Err("Configuration exceeds 4 MiB.".into());
        }
        let value: Self =
            serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))
                .map_err(|e| format!("Invalid JSON · {e}"))?;
        value.validate()?;
        Ok(value)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let data = serde_json::to_vec_pretty(&self).map_err(|e| e.to_string())?;
        if data.len() > MAX_BYTES {
            return Err("Configuration exceeds 4 MiB.".into());
        }
        write_atomic(path, &data).map_err(|e| format!("Cannot save configuration · {e}"))
    }
}

pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_file_name(format!(".relauncher-{}.tmp", new_id()));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
    let result = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let src = wide(&tmp);
        let dest = wide(path);
        // A same-volume replacement leaves the old catalog intact on failure.
        if unsafe {
            MoveFileExW(
                src.as_ptr(),
                dest.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

/// A reversible Windows-style argument editor. The first token is an ordinary
/// argument too, since the executable has its own field.
pub fn parse_args(input: &str) -> Result<Vec<String>, String> {
    let mut args = vec![];
    let mut chars = input.chars().peekable();
    while chars.peek().is_some() {
        if matches!(chars.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            chars.next();
            continue;
        }
        let mut arg = String::new();
        let mut quoted = false;
        while chars.peek().is_some() {
            let mut n = 0;
            while chars.peek() == Some(&'\\') {
                chars.next();
                n += 1;
            }
            if chars.peek() == Some(&'"') {
                chars.next();
                arg.extend(std::iter::repeat_n('\\', n / 2));
                if n % 2 == 1 {
                    arg.push('"');
                } else if quoted && chars.peek() == Some(&'"') {
                    chars.next();
                    arg.push('"');
                } else {
                    quoted = !quoted;
                }
            } else {
                arg.extend(std::iter::repeat_n('\\', n));
                match chars.next() {
                    Some(' ' | '\t' | '\r' | '\n') if !quoted => break,
                    Some(c) => arg.push(c),
                    None => break,
                }
            }
        }
        if quoted {
            return Err("Close the double quote in the arguments.".into());
        }
        args.push(arg);
    }
    validate_args(&args)?;
    Ok(args)
}

pub(crate) fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\r', '"']) {
        return arg.into();
    }
    let mut out = String::from("\"");
    let mut n = 0;
    for c in arg.chars() {
        if c == '\\' {
            n += 1;
            continue;
        }
        out.extend(std::iter::repeat_n(
            '\\',
            if c == '"' { n * 2 + 1 } else { n },
        ));
        out.push(c);
        n = 0;
    }
    out.extend(std::iter::repeat_n('\\', n * 2));
    out.push('"');
    out
}

pub fn format_args(args: &[String]) -> String {
    args.iter().map(|s| quote(s)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn documented_catalog_validates() {
        let sample = include_str!("../ACTIONS.md")
            .split_once("```json")
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0;
        let config: Config = serde_json::from_str(sample).unwrap();
        config.validate().unwrap();
        assert_eq!(config.actions.len(), 2);
    }

    #[test]
    fn config_roundtrip_and_invalid_save_preserves_previous() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nested").join("catalog.json");
        let mut cfg = Config::default();
        cfg.save(&file).unwrap();
        assert_eq!(Config::load(&file).unwrap(), cfg);
        cfg.actions[0].name = "Shell — 工具".into();
        cfg.actions[0].close_panel_after_run = Some(true);
        cfg.save(&file).unwrap();
        let valid = fs::read(&file).unwrap();
        assert_eq!(Config::load(&file).unwrap(), cfg);
        cfg.schema_version = 99;
        assert!(cfg.save(&file).is_err());
        assert_eq!(fs::read(&file).unwrap(), valid);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn import_rejects_malformed_oversized_and_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("import.json");
        let mut config = serde_json::to_value(Config::default()).unwrap();
        config["mystery"] = true.into();
        fs::write(&file, serde_json::to_vec(&config).unwrap()).unwrap();
        assert!(Config::load(&file).is_err());
        fs::write(&file, b"{").unwrap();
        assert!(Config::load(&file).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"{");
        fs::write(&file, vec![b' '; MAX_BYTES + 1]).unwrap();
        assert!(Config::load(&file).unwrap_err().contains("4 MiB"));
    }

    #[test]
    fn strict_schema_with_safe_defaults() {
        let cfg: Config = serde_json::from_str(
            r#"{
            "schema_version":1,
            "sections":["Toolbox"],
            "shells":[{"id":"cmd","name":"CMD","program":"cmd.exe"}],
            "actions":[{"id":"tool","name":"Tool","type":"shell","section":"Toolbox"}]
        }"#,
        )
        .unwrap();
        cfg.validate().unwrap();
        assert_eq!(cfg.actions[0].shell, "cmd");
        assert!(cfg.actions[0].enabled && cfg.confirm_admin);
        assert!(!cfg.is_admin(&cfg.actions[0]));
        assert!(!cfg.close_panel_after_action);
    }

    #[test]
    fn reject_invalid_action_and_shell_relations() {
        let mut cfg = Config::default();
        let original = cfg.actions[0].clone();
        for bad in [
            Action {
                id: cfg.actions[1].id.clone(),
                ..original.clone()
            },
            Action {
                section: "Missing".into(),
                ..original.clone()
            },
            Action {
                shell: "Missing".into(),
                ..original.clone()
            },
            Action {
                working_directory: "relative".into(),
                ..original.clone()
            },
            Action {
                env: BTreeMap::from([("BAD=KEY".into(), "data".into())]),
                ..original.clone()
            },
            Action {
                env: BTreeMap::from([("MODE".into(), "a".into()), ("mode".into(), "b".into())]),
                ..original.clone()
            },
            Action {
                kind: Kind::Exe,
                target: "script.cmd".into(),
                ..original.clone()
            },
            Action {
                kind: Kind::Shortcut,
                target: r"%TEMP%\test.txt".into(),
                ..original.clone()
            },
            Action {
                kind: Kind::Uri,
                target: "https://example.org/a b".into(),
                ..original.clone()
            },
            Action {
                kind: Kind::Uri,
                target: "file".into(),
                ..original.clone()
            },
            Action {
                kind: Kind::Uri,
                target: "https://example.org/".into(),
                run_as_admin: true,
                ..original.clone()
            },
        ] {
            cfg.actions[0] = bad;
            assert!(cfg.validate().is_err());
        }
        cfg.actions[0] = original;
        cfg.shells[0].run_as_admin = true;
        assert!(cfg.is_admin(&cfg.actions[0]));
        assert!(!cfg.is_admin(&cfg.actions[1]));
        cfg.shells[0].args.push("{command}".into());
        assert!(cfg.validate().is_err());
        cfg.shells[0].args = vec!["{command}".into(), "/K".into()];
        assert!(cfg.validate().is_err());
        cfg.shells.clear();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn command_argument_editor_roundtrips_quoting() {
        let values = [
            "", "abc", r"one\", "a b\\", "a\tb", r#"a\"b"#, "你好", "\"", "a\nb",
        ];
        for left in values {
            for right in values {
                let args = vec![left.into(), right.into()];
                assert_eq!(parse_args(&format_args(&args)).unwrap(), args);
            }
        }
        assert_eq!(
            parse_args(r#"  --label "Project Atlas" "" "#).unwrap(),
            ["--label", "Project Atlas", ""]
        );
        assert!(parse_args("\"unclosed").is_err());
        assert!(parse_args("a\0b").is_err());
    }
}
