use super::*;
use rune::PayloadHoverPhase;

impl Settings {
    pub(super) fn delete(&mut self, item: Item) {
        self.status = None;
        match item {
            Item::Action(i) => {
                self.draft.actions.remove(i);
            }
            Item::Shell(i) => {
                let id = &self.draft.shells[i].id;
                if id == "cmd" {
                    self.error("Keep the default shell.");
                } else if self
                    .draft
                    .actions
                    .iter()
                    .any(|a| a.kind == Kind::Shell && &a.shell == id)
                {
                    self.error("Change the actions using this shell first.");
                } else {
                    self.draft.shells.remove(i);
                }
            }
            Item::Section(i) => {
                if self.draft.sections.len() == 1 {
                    self.error("Keep at least one section.");
                } else if self
                    .draft
                    .actions
                    .iter()
                    .any(|a| a.section == self.draft.sections[i])
                {
                    self.error("Move actions out of this section first.");
                } else {
                    self.draft.sections.remove(i);
                }
            }
        }
    }

    pub(super) fn move_item(&mut self, from: Item, to: Item) {
        self.drop_target = None;
        self.status = None;
        match (from, to) {
            (Item::Action(i), Item::Action(j)) if i != j => {
                let mut a = self.draft.actions.remove(i);
                let section = if i < j { j - 1 } else { j };
                a.section.clone_from(&self.draft.actions[section].section);
                self.draft.actions.insert(j, a);
            }
            (Item::Section(i), Item::Section(j)) => {
                let name = self.draft.sections.remove(i);
                self.draft.sections.insert(j, name);
            }
            (Item::Action(i), Item::Section(j)) => {
                self.draft.actions[i]
                    .section
                    .clone_from(&self.draft.sections[j]);
            }
            _ => {}
        }
    }

    pub(super) fn duplicate(&mut self, i: usize) {
        let mut copy = self.draft.actions[i].clone();
        copy.id = model::new_id();
        copy.hotkey.clear();
        copy.name.push_str(" copy");
        self.draft.actions.insert(i + 1, copy);
        self.success("Action duplicated");
    }
}

fn target(s: &Settings, p: Palette, item: Item, key: &str) -> El {
    let c = if s.drop_target == Some(item) {
        p.accent
    } else {
        Color::TRANSPARENT
    };
    row()
        .key(key)
        .center_y()
        .radius(6.)
        .border(1., c)
        .on_payload_hover(move |s: &mut Settings, h, _| {
            if h.phase() == PayloadHoverPhase::Leave {
                if s.drop_target == Some(item) {
                    s.drop_target = None;
                }
            } else {
                s.drop_target = Some(item);
            }
        })
        .on_payload_drop_as(move |s: &mut Settings, from: &Item, _, _| s.move_item(*from, item))
}

fn drag(p: Palette, item: Item, name: &str) -> El {
    el().key("drag")
        .size(32., 36.)
        .center()
        .drag_payload(item)
        .drag_preview_label(name)
        .help("Drag to reorder")
        .child(icon(&icons::GRIP, 19.).color(p.muted))
}

fn delete(p: Palette, item: Item) -> El {
    tool(
        p,
        "delete",
        "Delete",
        &icons::DELETE,
        p.muted,
        move |s, _| s.confirm = Some(Confirm::Delete(item)),
    )
    .hover_fill(p.danger.alpha(0.16))
}

fn edit(p: Palette, item: Item, name: &str, detail: &str, symbol: &'static Icon) -> El {
    interactive(p, "edit", &format!("Edit {name}"))
        .grow(1.)
        .h(44.)
        .gap(10.)
        .px(6.)
        .on_press(move |s: &mut Settings, tx: &mut Tx| s.edit(item, tx))
        .child(icon(symbol, 18.).color(p.muted))
        .child(
            col()
                .grow(1.)
                .gap(1.)
                .min_w(0.)
                .child(heading(p, name).truncate().help_when_truncated(name))
                .child(
                    text(detail)
                        .font(type_::LABEL)
                        .color(p.muted)
                        .truncate()
                        .help_when_truncated(detail),
                ),
        )
}

pub(super) fn actions(s: &Settings, p: Palette) -> El {
    let c = &s.draft;
    let mut list = col().gap(16.).child(subtle(
        p,
        "Select an action to edit it. Drag the handle to reorder or move it between sections.",
    ));
    for (j, section) in c.sections.iter().enumerate() {
        let mut group = card(p, &format!("group-{j}"));
        let mut count = 0;
        for (i, a) in c
            .actions
            .iter()
            .enumerate()
            .filter(|(_, a)| &a.section == section)
        {
            let item = Item::Action(i);
            let symbol = match a.kind {
                Kind::Shell => &icons::SHELLS,
                Kind::Exe => &icons::PLAY,
                Kind::Uri => &icons::LINK,
                Kind::File | Kind::OpenWith => &icons::FILE,
                Kind::Folder => &icons::SECTIONS,
                Kind::Shortcut => &icons::SHORTCUT,
            };
            let detail = if !a.hotkey.is_empty() {
                &a.hotkey
            } else if a.kind == Kind::Shell && a.target.is_empty() {
                c.shells
                    .iter()
                    .find(|sh| sh.id == a.shell)
                    .map_or("Shell", |sh| sh.program.as_str())
            } else {
                a.target.as_str()
            };
            let mut line = target(s, p, item, &format!("action-{i}"))
                .gap(2.)
                .child(drag(p, item, &a.name))
                .child(
                    edit(p, item, &a.name, detail, symbol).opacity(if a.enabled {
                        1.
                    } else {
                        0.6
                    }),
                );
            if c.is_admin(a) {
                line = line.child(
                    text("Admin")
                        .font(type_::SECTION)
                        .color(p.amber)
                        .px(5.)
                        .py(3.)
                        .fill(p.amber.alpha(0.1))
                        .radius(4.),
                );
            }
            let pin = if a.pinned {
                "Unpin action"
            } else {
                "Pin action"
            };
            let enabled = if a.enabled {
                "Disable action"
            } else {
                "Enable action"
            };
            line = line
                .child(
                    tool(
                        p,
                        "pin",
                        pin,
                        &icons::PIN,
                        if a.pinned { p.accent } else { p.muted },
                        move |s, _| {
                            s.draft.actions[i].pinned = !s.draft.actions[i].pinned;
                            s.status = None;
                        },
                    )
                    .role("switch")
                    .checked(a.pinned),
                )
                .child(tool(
                    p,
                    "duplicate",
                    "Duplicate action",
                    &icons::COPY,
                    p.muted,
                    move |s, _| s.duplicate(i),
                ))
                .child(delete(p, item))
                .child(
                    interactive(p, "enabled", enabled)
                        .role("switch")
                        .checked(a.enabled)
                        .px(6.)
                        .help(enabled)
                        .on_press(move |s: &mut Settings| {
                            s.draft.actions[i].enabled = !s.draft.actions[i].enabled;
                            s.status = None;
                        })
                        .child(switch(p, a.enabled)),
                );
            if count != 0 {
                group = group.child(rule(1., p.border));
            }
            group = group.child(line);
            count += 1;
        }
        if count == 0 {
            group = group.child(
                subtle(
                    p,
                    "No actions yet. Drag an action to the section name above.",
                )
                .padding(8.),
            );
        }
        list = list.child(
            col()
                .gap(4.)
                .child(
                    target(s, p, Item::Section(j), &format!("group-title-{j}"))
                        .h(32.)
                        .gap(8.)
                        .child(heading(p, section).truncate().help_when_truncated(section))
                        .child(text(count.to_string()).font(type_::LABEL).color(p.muted))
                        .child(el().grow(1.))
                        .child(tool(
                            p,
                            "add-here",
                            "Add action to this section",
                            &icons::PLUS,
                            p.muted,
                            move |s, tx| s.new_action(j, tx),
                        )),
                )
                .child(group),
        );
    }
    list
}

pub(super) fn sections(s: &Settings, p: Palette) -> El {
    let mut list = card(p, "sections");
    let c = &s.draft;
    for (i, name) in c.sections.iter().enumerate() {
        let item = Item::Section(i);
        let count = c.actions.iter().filter(|a| &a.section == name).count();
        let mut line = target(s, p, item, &format!("section-{i}"))
            .child(drag(p, item, name))
            .child(edit(
                p,
                item,
                name,
                &format!("{count} {}", if count == 1 { "action" } else { "actions" }),
                &icons::SECTIONS,
            ));
        if i > 0 {
            line = line.child(tool(
                p,
                "up",
                "Move up",
                &icons::UP,
                p.muted,
                move |s, _| s.move_item(item, Item::Section(i - 1)),
            ));
        }
        if i + 1 < c.sections.len() {
            line = line.child(tool(
                p,
                "down",
                "Move down",
                &icons::DOWN,
                p.muted,
                move |s, _| s.move_item(item, Item::Section(i + 1)),
            ));
        }
        list = list.child(line.child(delete(p, item)));
    }
    col()
        .gap(12.)
        .child(subtle(
            p,
            "Select a section to rename it. Drag to change the order in the panel.",
        ))
        .child(list)
}

pub(super) fn shells(s: &Settings, p: Palette) -> El {
    let mut list = card(p, "shells");
    for (i, shell) in s.draft.shells.iter().enumerate() {
        let item = Item::Shell(i);
        let mut line = row()
            .key(format!("shell-{i}"))
            .center_y()
            .gap(8.)
            .px(4.)
            .child(edit(p, item, &shell.name, &shell.program, &icons::SHELLS));
        if shell.run_as_admin {
            line = line.child(text("Admin").font(type_::LABEL).color(p.amber));
        }
        if shell.id == "cmd" {
            line = line.child(text("Default").font(type_::LABEL).color(p.accent));
        } else {
            line = line.child(delete(p, item));
        }
        list = list.child(line);
    }
    col().gap(12.).child(subtle(p,"Select a shell to edit its program and arguments. Changes apply to every action using that shell.")).child(list)
}
