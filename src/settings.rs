//! The normal, framed Settings window. All edits stay local until the panel
//! acknowledges a validated save. Imports and resets enter the same draft.
mod catalog;
mod controls;
mod editor;
mod icons;
mod preferences;

use crate::{
    Panel, desktop, launch,
    model::{self, Action, Config, Kind, Shell, Theme},
    theme::{Palette, palette},
};
use controls::*;
use editor::Editor;
use rune::{
    AppHandle, Color, Cx, El, Icon, PopupMenu, ScrollSpec, TextEdit, Tx, col, el, icon, row, rule,
    text, text_input,
    tok::{TextStyle, type_},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Actions,
    Sections,
    Shells,
    Access,
    Display,
    Safety,
    Data,
    Help,
}

const PAGES: [(Page, &str, &Icon); 8] = [
    (Page::Actions, "Actions", &icons::ACTIONS),
    (Page::Sections, "Sections", &icons::SECTIONS),
    (Page::Shells, "Shells", &icons::SHELLS),
    (Page::Access, "Access", &icons::ACCESS),
    (Page::Display, "Appearance", &icons::DISPLAY),
    (Page::Safety, "Safety", &icons::SAFETY),
    (Page::Data, "Data", &icons::DATA),
    (Page::Help, "Help & updates", &icons::HELP),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Item {
    Action(usize),
    Section(usize),
    Shell(usize),
}

enum Confirm {
    Delete(Item),
    Reset,
    Discard,
    Close,
    Import(Box<Config>),
}

pub struct Settings {
    panel: Option<AppHandle<Panel>>,
    pub(crate) update: crate::updates::State,
    original: Config,
    draft: Config,
    page: Page,
    hotkey: TextEdit,
    monitors: Vec<String>,
    editor: Option<Editor>,
    confirm: Option<Confirm>,
    status: Option<Result<String, String>>,
    saving: bool,
    drop_target: Option<Item>,
}

impl Settings {
    pub fn new(config: Config, panel: Option<AppHandle<Panel>>) -> Self {
        Self {
            panel,
            update: crate::updates::State::Idle,
            original: config.clone(),
            hotkey: TextEdit::new(&config.hotkey),
            draft: config,
            monitors: vec![],
            page: Page::Actions,
            editor: None,
            confirm: None,
            status: None,
            saving: false,
            drop_target: None,
        }
    }

    pub fn dirty(&self) -> bool {
        self.editor.is_some()
            || self.saving
            || self.draft != self.original
            || self.hotkey.text != self.original.hotkey
    }

    pub fn try_close(&mut self, _: &mut Tx) -> bool {
        if self.saving {
            return false;
        }
        if self.dirty() {
            self.confirm = Some(Confirm::Close);
            return false;
        }
        true
    }

    pub fn saved(&mut self, result: Result<Config, String>) {
        self.saving = false;
        match result {
            Ok(config) => {
                self.original = config.clone();
                self.replace(config);
                self.success("Changes saved");
            }
            Err(error) => self.error(error),
        }
    }

    fn replace(&mut self, c: Config) {
        self.hotkey = TextEdit::new(&c.hotkey);
        self.draft = c;
        self.editor = None;
        self.status = None;
    }

    fn success(&mut self, message: impl Into<String>) {
        self.status = Some(Ok(message.into()));
    }
    fn error(&mut self, message: impl Into<String>) {
        self.status = Some(Err(message.into()));
    }

    fn validate(&self) -> Result<Config, String> {
        let mut c = self.draft.clone();
        c.hotkey = self.hotkey.text.trim().to_owned();
        c.validate()?;
        Ok(c)
    }

    fn cancel_editor(&mut self, tx: &mut Tx) {
        tx.instant();
        self.editor = None;
        self.status = None;
    }

    fn save(&mut self, tx: &mut Tx) {
        if self.saving || self.editor.is_some() {
            return;
        }
        match self.validate() {
            Ok(config) => {
                if let Some(panel) = &self.panel {
                    self.saving = true;
                    self.status = None;
                    panel.update(move |s, _| s.apply(config));
                } else {
                    self.saved(Ok(config));
                }
            }
            Err(message) => {
                if message.starts_with("Panel hotkey") {
                    self.navigate(Page::Access);
                    tx.focus("global-hotkey", true);
                }
                self.error(message);
            }
        }
    }

    fn navigate(&mut self, page: Page) {
        if self.editor.is_some() {
            return;
        }
        self.page = page;
        self.status = None;
        if page == Page::Display {
            self.monitors = if self.panel.is_some() {
                desktop::monitor_names()
            } else {
                vec!["0 · Primary · 1920 × 1080".into()]
            };
        }
    }

    fn confirm(&mut self, tx: &mut Tx) {
        match self.confirm.take() {
            Some(Confirm::Delete(item)) => self.delete(item),
            Some(Confirm::Reset) => self.replace(Config::default()),
            Some(Confirm::Import(config)) => {
                self.replace(*config);
                self.page = Page::Actions;
                self.success("Imported for review");
            }
            Some(Confirm::Close) => {
                self.replace(self.original.clone());
                tx.close_window();
            }
            Some(Confirm::Discard) => self.replace(self.original.clone()),
            None => {}
        }
        tx.set_color_scheme(if self.draft.theme == Theme::Dark {
            rune::ColorScheme::Dark
        } else {
            rune::ColorScheme::Light
        });
    }
}

fn dialog(p: Palette, confirm: &Confirm) -> El {
    let (title, details, verb) = match confirm {
        Confirm::Delete(item) => {
            let title = match item {
                Item::Action(_) => "Delete this action?",
                Item::Section(_) => "Delete this section?",
                Item::Shell(_) => "Delete this shell?",
            };
            (
                title,
                "You can discard your changes before saving to restore this item.",
                "Delete",
            )
        }
        Confirm::Reset => (
            "Reset to defaults?",
            "Restore the original actions, shells and preferences in this draft. Save to apply the reset.",
            "Reset",
        ),
        Confirm::Discard => (
            "Discard changes?",
            "Restore all settings to the last saved version.",
            "Discard",
        ),
        Confirm::Close => (
            "Close without saving?",
            "All unsaved changes in this window will be lost.",
            "Discard and close",
        ),
        Confirm::Import(_) => (
            "Replace your draft?",
            "Only import trusted files. Review actions, hotkeys and startup settings before saving. Import replaces all unsaved changes.",
            "Import",
        ),
    };
    el().key("scrim")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(Color::BLACK.alpha(0.52))
        .child(
            col()
                .key("confirm")
                .role("dialog")
                .label(title)
                .modal_tx(true, |s: &mut Settings, tx| {
                    tx.instant();
                    s.confirm = None;
                })
                .w(368.)
                .padding(20.)
                .gap(12.)
                .fill(p.surface)
                .radius(10.)
                .border(1., p.border)
                .child(heading(p, title))
                .child(
                    text(details)
                        .font(type_::BODY.lh(20.))
                        .color(p.muted)
                        .wrap(),
                )
                .child(
                    row()
                        .mt(4.)
                        .gap(8.)
                        .child(el().grow(1.))
                        .child(button(p, "cancel-confirm", "Cancel", false, |s, _| {
                            s.confirm = None
                        }))
                        .child(button(p, "accept-confirm", verb, true, Settings::confirm)),
                ),
        )
}

fn sidebar(s: &Settings, p: Palette) -> El {
    static LOGO: std::sync::LazyLock<rune::Pixels> = std::sync::LazyLock::new(|| {
        let (w, h, pixels) =
            rune::image::png_rgba_bytes(include_bytes!("../assets/relauncher.png"))
                .expect("bundled application icon");
        rune::Pixels::from_rgba(w, h, pixels)
    });
    let mut nav = col()
        .key("navigation")
        .w(168.)
        .h_full()
        .padding(12.)
        .gap(4.)
        .fill(p.surface)
        .child(
            row()
                .center_y()
                .gap(8.)
                .ml(7.)
                .mt(8.)
                .mb(12.)
                .child(el().size(24., 24.).pixels_fit(&LOGO, rune::SurfaceFit::Fit))
                .child(
                    text("ReLauncher")
                        .font(TextStyle::new(15., 600.))
                        .color(p.text),
                ),
        );
    for (page, name, symbol) in PAGES {
        if page == Page::Access {
            nav = nav.child(rule(1., p.border).mt(8.).mb(8.));
        }
        let active = page == s.page;
        let mut item = interactive(p, name, name)
            .role("tab")
            .checked(active)
            .gap(10.)
            .h(34.)
            .px(9.)
            .child(icon(symbol, 17.).color(if active { p.accent } else { p.muted }))
            .child(
                text(name)
                    .font(if active { type_::TITLE } else { type_::BODY })
                    .color(p.text),
            );
        if active {
            item = item.fill(p.active);
        }
        if s.editor.is_none() {
            item = item.on_press(move |s: &mut Settings, tx: &mut Tx| {
                tx.instant();
                s.navigate(page)
            });
        } else {
            item = item
                .disabled(true)
                .inert()
                .opacity(if active { 1. } else { 0.55 });
        }
        nav = nav.child(item);
    }
    nav.child(el().grow(1.)).child(
        subtle(p, concat!("Version ", env!("CARGO_PKG_VERSION")))
            .ml(10.)
            .mb(6.),
    )
}

fn footer(s: &Settings, p: Palette) -> El {
    let mut bar = row().key("footer").center_y().px(20.).py(12.).gap(8.);
    let (status, color) = match &s.status {
        Some(Ok(message)) => (message.as_str(), p.success),
        Some(Err(message)) => (message.as_str(), p.danger),
        None if s.saving => ("Saving…", p.muted),
        None if s.editor.is_some() => ("Done updates the draft", p.muted),
        None if s.dirty() => ("Unsaved changes", p.amber),
        None => ("All changes saved", p.muted),
    };
    bar = bar.child(
        text(status)
            .font(type_::LABEL.lh(17.))
            .color(color)
            .wrap()
            .grow(1.)
            .max_h(68.)
            .help(status),
    );
    if s.editor.is_some() {
        bar.child(button(
            p,
            "cancel-editor",
            "Cancel",
            false,
            Settings::cancel_editor,
        ))
        .child(button(p, "done", "Done", true, Settings::finish))
    } else {
        let dirty = s.dirty() && !s.saving;
        if dirty {
            bar = bar.child(button(p, "discard", "Discard", false, |s, _| {
                s.confirm = Some(Confirm::Discard)
            }));
        }
        let mut save = button(p, "save", "Save changes", true, Settings::save);
        if !dirty {
            save = save.disabled(true).opacity(0.5).inert();
        }
        bar.child(save)
    }
}

pub fn view(s: &Settings, cx: &mut Cx<Settings>) -> El {
    cx.reduced_motion(!s.draft.animations || cx.system_reduced_motion());
    let p = palette(&s.draft.theme);
    let mut title = PAGES.iter().find(|x| x.0 == s.page).unwrap().1;
    let (body, add) = if let Some(editor) = &s.editor {
        title = editor.title();
        (editor.view(s, p).on_escape(Settings::cancel_editor), None)
    } else {
        match s.page {
            Page::Actions => (catalog::actions(s, p), Some("New action")),
            Page::Sections => (catalog::sections(s, p), Some("New section")),
            Page::Shells => (catalog::shells(s, p), Some("New shell")),
            Page::Access => (preferences::access(s, p), None),
            Page::Display => (preferences::display(s, p), None),
            Page::Safety => (preferences::safety(s, p), None),
            Page::Data => (preferences::data(p), None),
            Page::Help => (preferences::help(s, p), None),
        }
    };
    let mut header = row().key("header").h(64.).px(24.).center_y().child(
        text(title)
            .font(TextStyle::new(18., 600.))
            .color(p.text)
            .grow(1.),
    );
    if let Some(name) = add {
        header = header.child(button(p, "add", name, true, Settings::add));
    }
    let pane = col()
        .key("pane")
        .grow(1.)
        .min_w(0.)
        .h_full()
        .child(header)
        .child(
            col()
                .key(format!("scroll-{title}"))
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .clip_fade(0., 0., 0., 12.)
                .px(24.)
                .pb(24.)
                .pt(4.)
                .child(body),
        )
        .child(rule(1., p.border))
        .child(footer(s, p));
    let mut root = row()
        .key("settings")
        .role("window")
        .w_full()
        .h_full()
        .fill(p.bg)
        .child(sidebar(s, p))
        .child(el().w(1.).fill(p.border))
        .child(pane);
    if let Some(confirm) = &s.confirm {
        root = root.child(dialog(p, confirm));
    }
    if s.saving {
        root = root.inert();
    }
    root
}

#[cfg(test)]
mod tests;
