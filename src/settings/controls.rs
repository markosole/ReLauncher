use super::*;

pub(super) fn subtle(p: Palette, label: &str) -> El {
    text(label).font(type_::LABEL.lh(18.)).color(p.muted).wrap()
}

pub(super) fn heading(p: Palette, label: &str) -> El {
    text(label).font(type_::TITLE).color(p.text)
}

pub(super) fn card(p: Palette, key: &str) -> El {
    col()
        .key(key)
        .fill(p.surface)
        .border(1., p.border)
        .radius(9.)
        .padding(8.)
        .gap(4.)
}

pub(super) fn interactive(p: Palette, key: &str, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(2., 0., p.accent)
        .radius(6.)
        .hover_fill(p.hover)
        .press_fill(p.active)
        .h(32.)
        .center_y()
}

pub(super) fn button(
    p: Palette,
    key: &str,
    label: &str,
    primary: bool,
    press: impl Fn(&mut Settings, &mut Tx) + 'static,
) -> El {
    let b = interactive(p, key, label)
        .center()
        .px(12.)
        .gap(6.)
        .on_press(move |s: &mut Settings, tx: &mut Tx| {
            tx.instant();
            press(s, tx);
        });
    let b = if primary {
        b.fill(p.accent)
            .hover_fill(p.accent.alpha(0.9))
            .press_fill(p.accent.alpha(0.8))
    } else {
        b.border(1., p.border).fill(p.surface)
    };
    let ink = if primary { p.on_accent } else { p.text };
    let b = if key == "add" {
        b.child(icon(&icons::PLUS, 15.).color(ink))
    } else {
        b
    };
    b.child(text(label).font(type_::LABEL).color(ink))
}

pub(super) fn tool(
    p: Palette,
    key: &str,
    label: &str,
    symbol: &'static Icon,
    c: Color,
    press: impl Fn(&mut Settings, &mut Tx) + 'static,
) -> El {
    interactive(p, key, label)
        .help(label)
        .w(32.)
        .center()
        .on_press(move |s: &mut Settings, tx: &mut Tx| {
            tx.instant();
            press(s, tx);
        })
        .child(icon(symbol, 16.).color(c))
}

pub(super) fn switch(p: Palette, on: bool) -> El {
    el().size(34., 20.)
        .radius(10.)
        .fill(if on { p.accent } else { p.border })
        .a11y_hidden()
        .child(
            el().size(14., 14.)
                .absolute(if on { 17. } else { 3. }, 3.)
                .radius(7.)
                .fill(if on { p.on_accent } else { p.text }),
        )
}

pub(super) fn toggle(
    p: Palette,
    key: &str,
    label: &str,
    on: bool,
    flip: impl Fn(&mut Settings) + 'static,
) -> El {
    interactive(p, key, label)
        .role("switch")
        .checked(on)
        .px(8.)
        .h(36.)
        .gap(8.)
        .on_press(move |s: &mut Settings, tx: &mut Tx| {
            tx.instant();
            s.status = None;
            flip(s);
        })
        .child(
            text(label)
                .font(type_::BODY)
                .color(p.text)
                .grow(1.)
                .truncate()
                .help_when_truncated(label),
        )
        .child(switch(p, on))
}

pub(super) fn input(
    p: Palette,
    key: &str,
    label: &str,
    hint: &str,
    edit: &TextEdit,
    get: fn(&mut Settings) -> &mut TextEdit,
) -> El {
    row()
        .center_y()
        .px(10.)
        .h(34.)
        .radius(6.)
        .border(1., p.border)
        .fill(p.bg)
        .focus_within_ring(2., 0., p.accent)
        .child(
            text_input(edit, type_::BODY.lh(24.))
                .key(key)
                .label(label)
                .single_line()
                .grow(1.)
                .color(p.text)
                .placeholder(hint, p.muted)
                .on_edit_opt({
                    let persistent = key == "global-hotkey";
                    move |s: &mut Settings| {
                        if persistent || s.editor.is_some() {
                            Some(get(s))
                        } else {
                            None
                        }
                    }
                })
                .on_input_change(|s: &mut Settings, _| s.status = None),
        )
}

pub(super) fn field(p: Palette, label: &str, control: El) -> El {
    col()
        .gap(6.)
        .child(text(label).font(type_::LABEL).color(p.muted))
        .child(control)
}

pub(super) fn select(
    p: Palette,
    key: &'static str,
    label: &str,
    options: Vec<String>,
    selected: usize,
    change: fn(&mut Settings, usize),
) -> El {
    let current = options
        .get(selected)
        .cloned()
        .unwrap_or_else(|| "Unavailable".into());
    interactive(p, key, label)
        .h(34.)
        .px(10.)
        .gap(8.)
        .fill(p.bg)
        .border(1., p.border)
        .child(
            text(current.as_str())
                .font(type_::BODY)
                .color(p.text)
                .truncate()
                .grow(1.)
                .help_when_truncated(current),
        )
        .child(icon(&icons::DOWN, 16.).color(p.muted))
        .on_press(move |_: &mut Settings, tx: &mut Tx| {
            let menu = PopupMenu::picker(
                options
                    .iter()
                    .enumerate()
                    .map(|(i, name)| (i.to_string(), name)),
                &selected.to_string(),
            );
            tx.popup_menu(menu, key, move |s: &mut Settings, choice, tx| {
                tx.instant();
                if let Some(i) = choice.and_then(|id| id.parse().ok()) {
                    s.status = None;
                    change(s, i);
                }
            });
        })
}
