use super::*;
use rfd::FileDialog;

pub(super) fn access(s: &Settings, p: Palette) -> El {
    let c = &s.draft;
    let mut shortcuts = card(p, "shortcut-card")
        .padding(16.)
        .gap(8.)
        .child(field(
            p,
            "Show the panel",
            input(
                p,
                "global-hotkey",
                "Global hotkey",
                "No hotkey",
                &s.hotkey,
                |s| &mut s.hotkey,
            ),
        ))
        .child(subtle(
            p,
            "Type a shortcut such as Ctrl+Alt+Space. Leave blank to disable it.",
        ));
    if !c.show_floating_orb && s.hotkey.text.trim().is_empty() {
        shortcuts = shortcuts.child(
            text("With the orb and hotkey off, use the tray icon to open the panel.")
                .font(type_::BODY)
                .color(p.amber)
                .wrap(),
        );
    }
    col()
        .gap(12.)
        .child(shortcuts)
        .child(heading(p, "Visibility"))
        .child(
            card(p, "visibility")
                .child(toggle(
                    p,
                    "orb",
                    "Show floating orb",
                    c.show_floating_orb,
                    |s| s.draft.show_floating_orb = !s.draft.show_floating_orb,
                ))
                .child(toggle(
                    p,
                    "taskbar",
                    "Show in taskbar",
                    c.show_in_taskbar,
                    |s| s.draft.show_in_taskbar = !s.draft.show_in_taskbar,
                ))
                .child(toggle(
                    p,
                    "auto-close",
                    "Close panel after running an action",
                    c.close_panel_after_action,
                    |s| s.draft.close_panel_after_action = !s.draft.close_panel_after_action,
                )),
        )
        .child(heading(p, "Startup"))
        .child(
            card(p, "startup")
                .child(toggle(
                    p,
                    "login",
                    "Start with Windows",
                    c.start_with_windows,
                    |s| s.draft.start_with_windows = !s.draft.start_with_windows,
                ))
                .child(toggle(
                    p,
                    "hidden",
                    "Start hidden in the tray",
                    c.start_hidden,
                    |s| s.draft.start_hidden = !s.draft.start_hidden,
                )),
        )
}

fn choice(p: Palette, theme: Theme, active: bool) -> El {
    let t = palette(&theme);
    let label = if theme == Theme::Dark {
        "Dark"
    } else {
        "Light"
    };
    let bar = |color: Color, w| el().h(5.).w(w).radius(2.5).fill(color);
    interactive(p, label, label)
        .role("radio")
        .checked(active)
        .grow(1.)
        .h(76.)
        .gap(16.)
        .px(14.)
        .fill(if active { p.active } else { p.surface })
        .border(
            if active { 2. } else { 1. },
            if active { p.accent } else { p.border },
        )
        .child(
            col()
                .w(72.)
                .h(48.)
                .padding(8.)
                .gap(5.)
                .fill(t.bg)
                .border(1., t.border)
                .radius(6.)
                .child(bar(t.accent, 50.))
                .child(bar(t.muted, 34.))
                .child(bar(t.border, 45.)),
        )
        .child(heading(p, label))
        .on_press(move |s: &mut Settings, tx: &mut Tx| {
            tx.instant();
            tx.set_color_scheme(if theme == Theme::Dark {
                rune::ColorScheme::Dark
            } else {
                rune::ColorScheme::Light
            });
            s.status = None;
            s.draft.theme = theme;
        })
}

pub(super) fn display(s: &Settings, p: Palette) -> El {
    let c = &s.draft;
    let mut body = col()
        .gap(12.)
        .child(heading(p, "Theme"))
        .child(
            row()
                .gap(12.)
                .child(choice(p, Theme::Dark, c.theme == Theme::Dark))
                .child(choice(p, Theme::Light, c.theme == Theme::Light)),
        )
        .child(heading(p, "Panel"))
        .child(
            card(p, "panel")
                .gap(8.)
                .child(
                    field(
                        p,
                        "Display",
                        select(
                            p,
                            "monitor",
                            "Panel display",
                            s.monitors.clone(),
                            c.monitor,
                            |s, i| s.draft.monitor = i,
                        ),
                    )
                    .padding(8.),
                )
                .child(toggle(p, "motion", "Show animations", c.animations, |s| {
                    s.draft.animations = !s.draft.animations
                })),
        );
    if c.monitor >= s.monitors.len() {
        body = body.child(subtle(
            p,
            "The selected display is unavailable. The panel will open on the primary display.",
        ));
    }
    body = body.child(heading(p, "Floating orb"));
    if c.show_floating_orb {
        body.child(
            card(p, "orb-options").padding(16.).child(
                row()
                    .gap(12.)
                    .child(
                        field(
                            p,
                            "Size",
                            select(
                                p,
                                "diameter",
                                "Orb size",
                                (32..=96).map(|v| format!("{v} px")).collect(),
                                (c.orb_size - 32) as usize,
                                |s, i| s.draft.orb_size = i as u32 + 32,
                            ),
                        )
                        .grow(1.),
                    )
                    .child(
                        field(
                            p,
                            "Opacity",
                            select(
                                p,
                                "opacity",
                                "Orb opacity",
                                (30..=100).rev().map(|v| format!("{v}%")).collect(),
                                (100 - c.orb_opacity) as usize,
                                |s, i| s.draft.orb_opacity = 100 - i as u8,
                            ),
                        )
                        .grow(1.),
                    ),
            ),
        )
    } else {
        body.child(subtle(
            p,
            "Turn on the floating orb in Access to change its size and opacity.",
        ))
    }
}

pub(super) fn safety(s: &Settings, p: Palette) -> El {
    let elevated = s.panel.is_some() && launch::elevated();
    let label = if elevated {
        "Elevated session active"
    } else {
        "No elevated session"
    };
    let explanation = concat!(
        "Approve the first administrator action with your current Windows account. ",
        "Later actions can reuse this permission until you revoke it, ",
        "save settings or quit ReLauncher."
    );
    let mut session = card(p, "session")
        .padding(16.)
        .gap(10.)
        .child(
            text(label)
                .font(type_::TITLE)
                .color(if elevated { p.amber } else { p.text }),
        )
        .child(subtle(p, explanation));
    if elevated {
        session = session.child(
            button(p, "revoke", "Revoke session", false, |s, _| {
                launch::revoke();
                s.success("Elevated session revoked");
            })
            .self_start(),
        );
    }
    let confirm = toggle(
        p,
        "confirm-admin",
        "Confirm before running administrator actions",
        s.draft.confirm_admin,
        |s| s.draft.confirm_admin = !s.draft.confirm_admin,
    );
    col()
        .gap(12.)
        .child(card(p, "admin-policy").child(confirm))
        .child(subtle(
            p,
            "Individual actions can still require confirmation.",
        ))
        .child(heading(p, "Administrator access"))
        .child(session)
}

fn link(p: Palette, key: &str, label: &str, url: String) -> El {
    button(p, key, label, false, move |s, tx| {
        if s.panel.is_none() {
            s.error("Browser links are disabled in sandbox mode.")
        } else if tx.open_url(&url).is_err() {
            s.error("Could not open your browser.")
        }
    })
}

pub(super) fn help(s: &Settings, p: Palette) -> El {
    use crate::updates::{self, State};
    let status = match &s.update {
        State::Idle => "No check yet this session.".into(),
        State::Checking => "Checking for updates...".into(),
        State::Current => "You are up to date.".into(),
        State::Unavailable => "Unable to check for updates. Try again later.".into(),
        State::Available(v) => {
            format!("Version {v} is available. Quit ReLauncher before installing.")
        }
    };
    let mut actions = row()
        .gap(8.)
        .child(button(p, "check-now", "Check now", true, |s, _| {
            if let Some(panel) = &s.panel {
                panel.update(|s, _| s.check_updates())
            } else {
                s.error("Update checks are disabled in sandbox mode.")
            }
        }));
    if let State::Available(v) = &s.update {
        actions = actions.child(link(
            p,
            "download",
            "Download installer",
            updates::download(v),
        ))
    }
    let detail = concat!(
        "Checks read version information from relauncher.reflect.ba. ",
        "Downloads open in your browser. You choose when to install."
    );
    col()
        .gap(12.)
        .child(
            card(p, "version")
                .padding(16.)
                .gap(10.)
                .child(heading(
                    p,
                    concat!("ReLauncher ", env!("CARGO_PKG_VERSION")),
                ))
                .child(subtle(p, &status))
                .child(actions),
        )
        .child(card(p, "updates").child(toggle(
            p,
            "auto-update",
            "Check for updates at startup",
            s.draft.check_for_updates,
            |s| s.draft.check_for_updates = !s.draft.check_for_updates,
        )))
        .child(subtle(p, detail))
        .child(heading(p, "Resources"))
        .child(
            row()
                .gap(8.)
                .child(link(
                    p,
                    "guides",
                    "User guides",
                    "https://relauncher.reflect.ba/guides/".into(),
                ))
                .child(link(
                    p,
                    "repository",
                    "GitHub",
                    "https://github.com/markosole/ReLauncher".into(),
                )),
        )
}

pub(super) fn data(p: Palette) -> El {
    let transfer = concat!(
        "Import a JSON file for review or export your current draft, including unsaved edits. ",
        "Keep exported files private. They may contain commands, paths and environment values."
    );
    let reset = concat!(
        "Replace your actions, sections, shells and preferences with the original defaults. ",
        "Export a backup first if you want to keep them."
    );
    col()
        .gap(12.)
        .child(heading(p, "Configuration"))
        .child(
            card(p, "transfer")
                .padding(16.)
                .gap(12.)
                .child(subtle(p, transfer))
                .child(
                    row()
                        .gap(8.)
                        .child(button(p, "import", "Import JSON…", false, import))
                        .child(button(p, "export", "Export JSON…", false, export)),
                ),
        )
        .child(heading(p, "Restore defaults"))
        .child(
            card(p, "reset-card")
                .padding(16.)
                .gap(12.)
                .child(subtle(p, reset))
                .child(
                    interactive(p, "reset", "Reset to defaults")
                        .self_start()
                        .px(12.)
                        .border(1., p.danger.alpha(0.6))
                        .child(
                            text("Reset to defaults…")
                                .font(type_::LABEL)
                                .color(p.danger),
                        )
                        .on_press(|s: &mut Settings| s.confirm = Some(Confirm::Reset)),
                ),
        )
}

fn dialog() -> FileDialog {
    FileDialog::new()
        .set_title("ReLauncher configuration")
        .add_filter("JSON", &["json"])
}

fn import(s: &mut Settings, _: &mut Tx) {
    if s.panel.is_none() {
        s.error("File access is disabled in the sandbox.");
        return;
    }
    if let Some(path) = dialog().pick_file() {
        match Config::load(&path) {
            Ok(c) => s.confirm = Some(Confirm::Import(Box::new(c))),
            Err(e) => s.error(e),
        }
    }
}

fn export(s: &mut Settings, _: &mut Tx) {
    if s.panel.is_none() {
        s.error("File access is disabled in the sandbox.");
        return;
    }
    let config = match s.validate() {
        Ok(c) => c,
        Err(e) => {
            s.error(e);
            return;
        }
    };
    if let Some(path) = dialog().set_file_name("ReLauncher.json").save_file() {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            s.error("Choose a file with a .json extension.");
            return;
        }
        // Never bypass Apply by exporting directly over the running configuration.
        if let Some(dir) = std::env::var_os("APPDATA")
            && let Ok(live) = std::path::PathBuf::from(dir)
                .join("ReLauncher")
                .canonicalize()
            && let Some(parent) = path.parent()
            && parent.canonicalize().is_ok_and(|folder| folder == live)
        {
            s.error("Choose a backup folder outside the live configuration directory.");
            return;
        }
        match config.save(&path) {
            Ok(()) => s.success("Configuration exported"),
            Err(e) => s.error(e),
        }
    }
}
