use super::*;
use rfd::FileDialog;

const KINDS: [(Kind, &str); 7] = [
    (Kind::Shell, "Shell command"),
    (Kind::Exe, "Application"),
    (Kind::Shortcut, "Shortcut"),
    (Kind::File, "File"),
    (Kind::Folder, "Folder"),
    (Kind::Uri, "URI"),
    (Kind::OpenWith, "Open with"),
];

pub(super) struct Editor {
    page: Page,
    index: Option<usize>,
    action: Action,
    pub(super) name: TextEdit,
    program: TextEdit,
    args: TextEdit,
    target: TextEdit,
    tags: TextEdit,
    hotkey: TextEdit,
    cwd: TextEdit,
    image: TextEdit,
    env: TextEdit,
}

impl Editor {
    pub(super) fn new(page: Page, index: Option<usize>, action: Action) -> Self {
        let env = if action.env.is_empty() {
            String::new()
        } else {
            serde_json::to_string(&action.env).unwrap_or_default()
        };
        Self {
            page,
            index,
            name: TextEdit::new(&action.name),
            program: TextEdit::new(&action.program),
            args: TextEdit::new(model::format_args(&action.args)),
            target: TextEdit::new(&action.target),
            tags: TextEdit::new(action.tags.join(", ")),
            hotkey: TextEdit::new(&action.hotkey),
            cwd: TextEdit::new(&action.working_directory),
            image: TextEdit::new(&action.icon),
            env: TextEdit::new(env),
            action,
        }
    }

    pub(super) fn title(&self) -> &'static str {
        match (self.page, self.index.is_some()) {
            (Page::Sections, true) => "Rename section",
            (Page::Sections, false) => "New section",
            (Page::Shells, true) => "Edit shell",
            (Page::Shells, false) => "New shell",
            (_, true) => "Edit action",
            (_, false) => "New action",
        }
    }

    fn action(&self) -> Result<Action, String> {
        let mut a = self.action.clone();
        a.name = self.name.text.trim().to_owned();
        a.target = if a.kind == Kind::Shell {
            self.target.text.clone()
        } else {
            self.target.text.trim().into()
        };
        if a.kind != Kind::Shell {
            a.shell = "cmd".into();
        }
        a.program = if a.kind == Kind::OpenWith {
            self.program.text.trim().into()
        } else {
            String::new()
        };
        a.args = if supports_args(a.kind) {
            self.arguments()?
        } else {
            Vec::new()
        };
        if !matches!(a.kind, Kind::Shell | Kind::Exe | Kind::OpenWith)
            || self.env.text.trim().is_empty()
        {
            a.env.clear();
        } else {
            a.env = serde_json::from_str(&self.env.text)
                .map_err(|_| "Environment · Enter a JSON object with text values.")?;
        }
        if !supports_admin(a.kind) {
            a.run_as_admin = false;
        }
        if self.tags.text != a.tags.join(", ") {
            a.tags = self
                .tags
                .text
                .split(',')
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
                .collect();
        }
        a.hotkey = self.hotkey.text.trim().into();
        a.working_directory = self.cwd.text.trim().into();
        a.icon = self.image.text.trim().into();
        Ok(a)
    }

    fn arguments(&self) -> Result<Vec<String>, String> {
        model::parse_args(&self.args.text).map_err(|e| format!("Arguments · {e}"))
    }

    pub(super) fn apply(&self, c: &Config) -> Result<Config, String> {
        let mut next = c.clone();
        let name = self.name.text.trim().to_owned();
        if name.is_empty() {
            return Err("Name · Enter a name.".into());
        }
        match self.page {
            Page::Sections => {
                if let Some(i) = self.index {
                    for a in &mut next.actions {
                        if a.section == next.sections[i] {
                            a.section.clone_from(&name);
                        }
                    }
                    next.sections[i] = name;
                } else {
                    next.sections.push(name);
                }
            }
            Page::Shells => {
                let shell = Shell {
                    id: self.action.id.clone(),
                    name,
                    program: self.program.text.trim().into(),
                    args: self.arguments()?,
                    run_as_admin: self.action.run_as_admin,
                };
                if let Some(i) = self.index {
                    next.shells[i] = shell;
                } else {
                    next.shells.push(shell);
                }
            }
            _ => {
                let a = self.action()?;
                if let Some(i) = self.index {
                    next.actions[i] = a;
                } else {
                    next.actions.push(a);
                }
            }
        }
        next.validate()?;
        Ok(next)
    }

    pub(super) fn view(&self, s: &Settings, p: Palette) -> El {
        let form = col().key("editor").gap(14.).child(field(
            p,
            "Name",
            input(p, "name", "Name", "Display name", &self.name, |s| {
                &mut s.editor().name
            }),
        ));
        match self.page {
            Page::Sections => form.child(subtle(
                p,
                "Renaming a section keeps all of its actions together.",
            )),
            Page::Shells => form
                .child(self.program_field(p))
                .child(field(
                    p,
                    "Argument template",
                    input(
                        p,
                        "args",
                        "Argument template",
                        "-NoExit -Command {command}",
                        &self.args,
                        |s| &mut s.editor().args,
                    ),
                ))
                .child(subtle(
                    p,
                    "Use {command} as its own argument. Quote values with spaces.",
                ))
                .child(toggle(
                    p,
                    "admin",
                    "Run this shell as administrator",
                    self.action.run_as_admin,
                    |s| {
                        let a = &mut s.editor().action;
                        a.run_as_admin = !a.run_as_admin;
                    },
                )),
            _ => self.action_fields(s, p, form),
        }
    }

    fn program_field(&self, p: Palette) -> El {
        browse_field(
            p,
            "Program",
            input(
                p,
                "program",
                "Program",
                "Executable name or full path",
                &self.program,
                |s| &mut s.editor().program,
            ),
            Picker::Program,
        )
    }

    fn action_fields(&self, s: &Settings, p: Palette, form: El) -> El {
        let c = &s.draft;
        let a = &self.action;
        let k = a.kind;
        let kinds = KINDS.iter().map(|(_, label)| label.to_string()).collect();
        let selected = KINDS.iter().position(|x| x.0 == k).unwrap_or(0);
        let section = c.sections.iter().position(|x| *x == a.section).unwrap_or(0);
        let mut form = form.child(
            row()
                .gap(12.)
                .child(
                    field(
                        p,
                        "Type",
                        select(p, "type", "Type", kinds, selected, |s, i| {
                            s.editor().action.kind = KINDS[i].0;
                        }),
                    )
                    .grow(1.),
                )
                .child(
                    field(
                        p,
                        "Section",
                        select(
                            p,
                            "section",
                            "Section",
                            c.sections.clone(),
                            section,
                            |s, i| {
                                let name = s.draft.sections[i].clone();
                                s.editor().action.section = name;
                            },
                        ),
                    )
                    .grow(1.),
                ),
        );
        if k == Kind::Shell {
            let shells = c.shells.iter().map(|sh| sh.name.clone()).collect();
            let id = c.shells.iter().position(|sh| sh.id == a.shell).unwrap_or(0);
            form = form.child(field(
                p,
                "Shell",
                select(p, "shell", "Shell", shells, id, |s, i| {
                    let id = s.draft.shells[i].id.clone();
                    s.editor().action.shell = id;
                }),
            ));
        }
        if k == Kind::OpenWith {
            form = form.child(self.program_field(p));
        }
        let (label, hint) = match k {
            Kind::Shell => ("Command", "Leave blank to open the shell"),
            Kind::Exe => ("Application", "Executable name or full path"),
            Kind::File | Kind::OpenWith => ("File", "Full path to a file"),
            Kind::Folder => ("Folder", "Full path to a folder"),
            Kind::Uri => ("URI", "https://example.org/"),
            Kind::Shortcut => ("Shortcut", "Full path to a .lnk file"),
        };
        let target = input(p, "target", label, hint, &self.target, |s| {
            &mut s.editor().target
        });
        form = form.child(if matches!(k, Kind::Shell | Kind::Uri) {
            field(p, label, target)
        } else {
            browse_field(p, label, target, Picker::Target(k))
        });
        if supports_args(k) {
            form = form.child(field(
                p,
                "Arguments",
                input(
                    p,
                    "args",
                    "Arguments",
                    "Double-quote values containing spaces",
                    &self.args,
                    |s| &mut s.editor().args,
                ),
            ));
        }
        form = form
            .child(browse_field(
                p,
                "Working directory",
                input(
                    p,
                    "cwd",
                    "Working directory",
                    "Default folder",
                    &self.cwd,
                    |s| &mut s.editor().cwd,
                ),
                Picker::Cwd,
            ))
            .child(
                row()
                    .gap(12.)
                    .child(
                        field(
                            p,
                            "Hotkey",
                            input(
                                p,
                                "hotkey",
                                "Action hotkey",
                                "Optional",
                                &self.hotkey,
                                |s| &mut s.editor().hotkey,
                            ),
                        )
                        .grow(1.),
                    )
                    .child(
                        field(
                            p,
                            "Tags",
                            input(p, "tags", "Tags", "Comma-separated", &self.tags, |s| {
                                &mut s.editor().tags
                            }),
                        )
                        .grow(1.),
                    ),
            )
            .child(browse_field(
                p,
                "Icon",
                input(p, "image", "Icon", "Automatic", &self.image, |s| {
                    &mut s.editor().image
                }),
                Picker::Image,
            ));
        if matches!(k, Kind::Shell | Kind::Exe | Kind::OpenWith) {
            form = form.child(field(
                p,
                "Environment variables (JSON)",
                input(
                    p,
                    "env",
                    "Environment variables",
                    r#"{"MODE":"demo"}"#,
                    &self.env,
                    |s| &mut s.editor().env,
                ),
            ));
        }
        let close = match a.close_panel_after_run {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        form = form.child(field(
            p,
            "After launch",
            select(
                p,
                "close",
                "After launch",
                vec![
                    "Use global preference".into(),
                    "Keep panel open".into(),
                    "Close panel".into(),
                ],
                close,
                |s, i| s.editor().action.close_panel_after_run = [None, Some(false), Some(true)][i],
            ),
        ));
        let mut switches = card(p, "behavior")
            .child(toggle(p, "enabled", "Enabled", a.enabled, |s| {
                let a = &mut s.editor().action;
                a.enabled = !a.enabled;
            }))
            .child(toggle(p, "pinned", "Pin to top", a.pinned, |s| {
                let a = &mut s.editor().action;
                a.pinned = !a.pinned;
            }))
            .child(toggle(
                p,
                "confirm",
                "Confirm before running",
                a.confirm,
                |s| {
                    let a = &mut s.editor().action;
                    a.confirm = !a.confirm;
                },
            ));
        if supports_admin(k) {
            if k == Kind::Shell
                && c.shells
                    .iter()
                    .any(|sh| sh.id == a.shell && sh.run_as_admin)
            {
                switches = switches.child(
                    text("This shell always runs as administrator.")
                        .font(type_::BODY)
                        .color(p.amber)
                        .padding(8.)
                        .wrap(),
                );
            } else {
                switches = switches.child(toggle(
                    p,
                    "admin",
                    "Run as administrator",
                    a.run_as_admin,
                    |s| {
                        let a = &mut s.editor().action;
                        a.run_as_admin = !a.run_as_admin;
                    },
                ));
            }
        }
        form.child(switches)
    }
}

fn supports_args(k: Kind) -> bool {
    matches!(k, Kind::Exe | Kind::Shortcut | Kind::OpenWith)
}
fn supports_admin(k: Kind) -> bool {
    k == Kind::Shell || supports_args(k)
}

#[derive(Clone, Copy, Debug)]
enum Picker {
    Program,
    Target(Kind),
    Cwd,
    Image,
}

fn browse_field(p: Palette, label: &str, control: El, picker: Picker) -> El {
    let dialog = button(
        p,
        &format!("browse-{picker:?}"),
        "Browse…",
        false,
        move |s, _| {
            if s.panel.is_none() {
                s.error("File access is disabled in the sandbox.");
                return;
            }
            let dialog = FileDialog::new().set_title(label_for(picker));
            let path = match picker {
                Picker::Cwd | Picker::Target(Kind::Folder) => dialog.pick_folder(),
                Picker::Image => dialog
                    .add_filter("Images", &["png", "jpg", "jpeg", "ico"])
                    .pick_file(),
                Picker::Program | Picker::Target(Kind::Exe) => {
                    dialog.add_filter("Programs", &["exe"]).pick_file()
                }
                Picker::Target(Kind::Shortcut) => match pick_shortcut() {
                    Ok(path) => path,
                    Err(e) => {
                        s.error(e);
                        return;
                    }
                },
                _ => dialog.pick_file(),
            };
            if let Some(path) = path {
                let Some(name) = path.to_str() else {
                    s.error("Choose a path with valid Unicode.");
                    return;
                };
                let editor = s.editor();
                let edit = match picker {
                    Picker::Cwd => &mut editor.cwd,
                    Picker::Image => &mut editor.image,
                    Picker::Program => &mut editor.program,
                    Picker::Target(_) => &mut editor.target,
                };
                *edit = TextEdit::new(name);
                s.status = None;
            }
        },
    );
    field(
        p,
        label,
        row()
            .gap(8.)
            .center_y()
            .child(control.grow(1.))
            .child(dialog),
    )
}

// Keep the shortcut itself, including any arguments encoded in it. The
// default shell dialog returns its resolved target instead.
fn pick_shortcut() -> Result<Option<std::path::PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::GetActiveWindow};
    use windows_sys::core::w;
    let mut buffer = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: unsafe { GetActiveWindow() },
        lpstrFilter: w!("Shortcuts\0*.lnk\0"),
        lpstrTitle: w!("Choose shortcut"),
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_FILEMUSTEXIST | OFN_NODEREFERENCELINKS,
        ..Default::default()
    };
    // The UTF-16 output buffer and all terminated inputs outlive the modal call.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        if code != 0 {
            return Err(format!("Cannot open the shortcut picker ({code})."));
        }
        return Ok(None);
    }
    let end = buffer
        .iter()
        .position(|v| *v == 0)
        .ok_or("Shortcut path is too long.")?;
    Ok(Some(std::ffi::OsString::from_wide(&buffer[..end]).into()))
}

fn label_for(picker: Picker) -> &'static str {
    match picker {
        Picker::Cwd | Picker::Target(Kind::Folder) => "Choose folder",
        Picker::Image => "Choose icon",
        Picker::Program | Picker::Target(Kind::Exe) => "Choose program",
        Picker::Target(Kind::Shortcut) => "Choose shortcut",
        _ => "Choose file",
    }
}

impl Settings {
    fn editor(&mut self) -> &mut Editor {
        self.editor.as_mut().expect("editor field is mounted")
    }

    fn start(&mut self, index: Option<usize>, a: Action, tx: &mut Tx) {
        self.editor = Some(Editor::new(self.page, index, a));
        self.status = None;
        tx.instant();
        tx.focus("name", true);
    }

    pub(super) fn new_action(&mut self, j: usize, tx: &mut Tx) {
        let section = self.draft.sections[j].clone();
        self.start(
            None,
            Action {
                section,
                ..Default::default()
            },
            tx,
        );
    }

    pub(super) fn add(&mut self, tx: &mut Tx) {
        if self.page == Page::Actions {
            self.new_action(0, tx);
        } else {
            self.start(None, Action::default(), tx);
        }
    }

    pub(super) fn edit(&mut self, item: Item, tx: &mut Tx) {
        let (i, a) = match item {
            Item::Action(i) => (i, self.draft.actions[i].clone()),
            Item::Section(i) => (
                i,
                Action {
                    name: self.draft.sections[i].clone(),
                    ..Default::default()
                },
            ),
            Item::Shell(i) => {
                let sh = &self.draft.shells[i];
                (
                    i,
                    Action {
                        id: sh.id.clone(),
                        name: sh.name.clone(),
                        program: sh.program.clone(),
                        args: sh.args.clone(),
                        run_as_admin: sh.run_as_admin,
                        ..Default::default()
                    },
                )
            }
        };
        self.start(Some(i), a, tx);
    }

    pub(super) fn finish(&mut self, tx: &mut Tx) {
        match self.editor.as_ref().unwrap().apply(&self.draft) {
            Ok(next) => {
                self.draft = next;
                self.editor = None;
                self.status = None;
            }
            Err(message) => {
                if self.editor().name.text.trim().is_empty() {
                    tx.focus("name", true);
                }
                self.error(message);
            }
        }
    }
}
