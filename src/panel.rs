use crate::{
    Action, Kind, Panel, launch,
    theme::{Palette, palette},
};
use rune::{
    Color, Curve, Cx, Easing, El, Icon, ScrollSpec, SurfaceFit, TextStyle, Transition, Tx, col, el,
    icon, row, spacer, text, text_input,
};

macro_rules! glyph {
 ($name:ident,$d:literal) => {
 static $name:Icon=Icon{name:concat!("panel-",stringify!($name)),view:24.,
 body:concat!(r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d=""#,$d,r#""/>"#)};
 }
}
glyph!(
    LENS,
    "M17 17L21 21M18 10.5A7.5 7.5 0 1 1 3 10.5A7.5 7.5 0 1 1 18 10.5"
);
glyph!(CROSS, "M5 5L19 19M5 19L19 5");
glyph!(COPY, "M8 8H20V21H8ZM4 16H3V3H15V4");
glyph!(
    PIN,
    "M14 3L21 10M15 4L9 8L4 9L15 20L16 15L20 9M9.5 14.5L3 21"
);
glyph!(ENTER, "M20 5V15H4L9 10M4 15L9 20");
glyph!(
    SLIDERS,
    "M3 7H7M11 7H21M3 17H13M17 17H21M11 7A2 2 0 1 1 7 7A2 2 0 1 1 11 7M17 17A2 2 0 1 1 13 17A2 2 0 1 1 17 17"
);
glyph!(TERMINAL, "M3 4H21V20H3ZM7 9L10 12L7 15M13 15H17");
glyph!(FOLDER, "M2 5H9L11 7H22V20H2ZM2 10H22");
glyph!(FILE, "M5 3H14L19 8V21H5ZM14 3V8H19M9 12H15M9 16H13");
glyph!(
    LINK,
    "M9 15L15 9M12 6L14 4C18 0 24 6 20 10L18 12M6 12L4 14C0 18 6 24 10 20L12 18"
);
glyph!(
    SHIELD,
    "M12 2L21 6V10Q21 17 12 22Q3 17 3 10V6ZM12 8V12M12 16V16.2"
);
glyph!(
    APP,
    "M3 3H10V10H3ZM14 3H21V10H14ZM3 14H10V21H3ZM14 14H21V21H14Z"
);
glyph!(
    SNIP,
    "M3 8V3H8M16 3H21V8M3 16V21H8M16 21H21V16M8 8L16 16M8 16L16 8"
);

const SMALL: TextStyle = TextStyle::new(12., 500.);
const LABEL: TextStyle = TextStyle::new(12., 600.);
const BODY: TextStyle = TextStyle::new(14., 450.);
const HEIGHT: f32 = 39.;

fn score(q: &str, text: &str) -> Option<usize> {
    let s = text.to_lowercase();
    if s == q {
        return Some(0);
    }
    if s.starts_with(q) {
        return Some(1);
    }
    if s.contains(q) {
        return Some(2);
    }
    let mut chars = s.chars();
    let mut spaces = 0;
    for c in q.chars() {
        spaces += chars.position(|x| x == c)?;
    }
    Some(3 + spaces)
}

impl Panel {
    pub(crate) fn items(&self) -> Vec<usize> {
        let query = self.query.text.trim().to_lowercase();
        let mut found = Vec::new();
        for (i, a) in self.config.actions.iter().enumerate() {
            if !a.enabled {
                continue;
            }
            let rank = if query.is_empty() {
                0
            } else {
                let Some(rank) = query
                    .split_whitespace()
                    .map(|q| {
                        score(q, &a.name)
                            .into_iter()
                            .chain(a.tags.iter().filter_map(|v| score(q, v)))
                            .min()
                    })
                    .sum::<Option<usize>>()
                else {
                    continue;
                };
                rank
            };
            let section = if a.pinned {
                0
            } else {
                1 + self
                    .config
                    .sections
                    .iter()
                    .position(|v| v == &a.section)
                    .unwrap_or(self.config.sections.len())
            };
            found.push((rank, section, i));
        }
        found.sort_unstable();
        found.into_iter().map(|(_, _, i)| i).collect()
    }

    fn image(&self, p: Palette, i: usize) -> El {
        if let Some(img) = self
            .icons
            .get(i)
            .and_then(Option::as_ref)
            .filter(|v| v.size().is_some())
        {
            return el()
                .size(20., 20.)
                .pixels_fit(img.pixels(), SurfaceFit::Fit);
        }
        let a = &self.config.actions[i];
        let glyph = match a.kind {
            Kind::Shell => &TERMINAL,
            Kind::Folder => &FOLDER,
            Kind::File | Kind::OpenWith => &FILE,
            Kind::Uri if a.target == "ms-settings:" => &SLIDERS,
            Kind::Uri if a.target == "ms-screenclip:" => &SNIP,
            Kind::Uri => &LINK,
            Kind::Exe if a.target == "explorer.exe" => &FOLDER,
            _ => &APP,
        };
        icon(glyph, 20.).color(p.muted)
    }

    fn entry(&self, p: Palette, i: usize, selected: bool) -> El {
        let a = &self.config.actions[i];
        let mut r = row()
            .key(format!("row-{i}"))
            .w_full()
            .h(HEIGHT)
            .px(10.)
            .gap(10.)
            .center_y()
            .focusable(true)
            .focus_ring(2., -2., p.accent)
            .role("button")
            .label(&a.name)
            .radius(7.)
            .fill(if selected {
                p.active
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(if selected { p.active } else { p.hover })
            .press_fill(p.border)
            .on_press(move |s: &mut Panel, tx: &mut Tx| s.request(i, tx))
            .press_on_return()
            .child(self.image(p, i))
            .child(
                text(&a.name)
                    .font(BODY)
                    .color(p.text)
                    .grow(1.)
                    .truncate()
                    .help_when_truncated(&a.name),
            );
        if self.motion {
            let fast = Curve::tween(0.08, Easing::EASE_OUT);
            r = r.hover_motion(fast, fast);
        }
        if self.config.is_admin(a) {
            r = r.child(
                row()
                    .gap(4.)
                    .center_y()
                    .px(6.)
                    .h(22.)
                    .radius(5.)
                    .fill(p.amber.alpha(0.12))
                    .child(icon(&SHIELD, 14.).color(p.amber))
                    .child(text("Admin").font(LABEL).color(p.amber)),
            );
        }
        if !a.hotkey.is_empty() {
            r = r.child(keycap(&a.hotkey, p))
        }
        if selected {
            r = r.child(icon(&ENTER, 16.).color(p.accent))
        }
        r
    }

    fn confirm(&self, p: Palette, i: usize) -> El {
        let a = &self.config.actions[i];
        let admin = self.config.is_admin(a);
        let c = if admin { p.amber } else { p.accent };
        let title = if admin {
            "Run as administrator?"
        } else {
            "Run this action?"
        };
        let cmd = launch::preview(&self.config, a).unwrap_or_else(|e| e);
        let cancel = button(p, "cancel", "Cancel")
            .px(16.)
            .border(1., p.border)
            .on_press(|s: &mut Panel, tx: &mut Tx| {
                s.confirmation = None;
                tx.focus("search", false)
            })
            .child(text("Cancel").font(BODY).color(p.text));
        let run = button(p, "confirm", "Run")
            .px(18.)
            .fill(c)
            .hover_fill(c.alpha(0.87))
            .press_fill(c.alpha(0.72))
            .on_press(move |s: &mut Panel, tx: &mut Tx| s.run(i, tx))
            .child(text("Run").font(BODY).color(p.on_accent));
        let mut body = col()
            .key("review")
            .w_full()
            .gap(12.)
            .min_h(0.)
            .shrink()
            .scroll(ScrollSpec::default())
            .child(text(&a.name).font(BODY).wrap().color(p.text))
            .child(
                col()
                    .padding(12.)
                    .radius(8.)
                    .fill(p.surface)
                    .child(text(cmd).font(SMALL).wrap().color(p.muted)),
            );
        if admin {
            body=body.child(text("Administrator access stays active until you revoke it in Settings or quit ReLauncher.").font(SMALL.lh(18.)).wrap().color(p.amber));
        }
        col()
            .w_full()
            .h_full()
            .padding(24.)
            .gap(16.)
            .center_y()
            .role("dialog")
            .label(title)
            .child(icon(&SHIELD, 28.).color(c))
            .child(text(title).font(TextStyle::new(17., 600.)).color(p.text))
            .child(body)
            .child(row().gap(8.).child(spacer()).child(cancel).child(run))
    }
}

fn button(p: Palette, key: &str, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(2., 0., p.accent)
        .press_on_return()
        .h(32.)
        .center()
        .gap(6.)
        .radius(6.)
        .hover_fill(p.hover)
        .press_fill(p.active)
}
fn keycap(label: &str, p: Palette) -> El {
    row()
        .center()
        .px(6.)
        .h(21.)
        .border(1., p.border)
        .radius(4.)
        .fill(p.surface)
        .child(
            text(label)
                .font(TextStyle::new(11., 500.))
                .color(p.muted)
                .truncate(),
        )
}
fn header(p: Palette, label: &str, pinned: bool) -> El {
    let mut h = row().h(28.).px(10.).gap(7.).center_y();
    if pinned {
        h = h.child(icon(&PIN, 14.).color(p.accent))
    }
    h.child(
        text(label)
            .font(LABEL)
            .color(if pinned { p.accent } else { p.muted })
            .truncate(),
    )
    .child(el().grow(1.).h(1.).fill(p.border.alpha(0.64)))
}
fn search(s: &Panel, p: Palette) -> El {
    let mut input = row()
        .h(38.)
        .grow(1.)
        .radius(8.)
        .px(10.)
        .gap(10.)
        .center_y()
        .fill(p.surface)
        .border(1., p.border)
        .focus_within_ring(2., 0., p.accent)
        .child(icon(&LENS, 18.).color(p.muted))
        .child(
            text_input(&s.query, TextStyle::new(15., 400.).lh(26.))
                .key("search")
                .label("Search actions")
                .single_line()
                .grow(1.)
                .color(p.text)
                .placeholder("Search actions or tags", p.muted)
                .on_edit(|s: &mut Panel| &mut s.query)
                .on_input_change(|s: &mut Panel, tx: &mut Tx| {
                    s.selected = 0;
                    s.status = None;
                    tx.scroll_to_instant("actions", 0., 0.)
                }),
        );
    if !s.query.text.is_empty() {
        input = input.child(
            button(p, "clear", "Clear search")
                .w(32.)
                .on_press(Panel::reset_query)
                .child(icon(&CROSS, 13.).color(p.muted)),
        );
    }
    row().padding(12.).gap(8.).center_y().child(input).child(
        button(p, "close", "Close panel")
            .w(32.)
            .help("Close panel (Esc)")
            .on_press(Panel::hide)
            .child(icon(&CROSS, 17.).color(p.muted)),
    )
}
fn last_label(s: &Panel) -> Option<String> {
    let (id, stamp) = s.last.as_ref()?;
    let a = s.config.actions.iter().find(|a| &a.id == id)?;
    let mins = crate::now().saturating_sub(*stamp) / 60;
    let when = match mins {
        0 => "now".to_owned(),
        1..60 => format!("{mins}m ago"),
        60..1440 => format!("{}h ago", mins / 60),
        _ => format!("{}d ago", mins / 1440),
    };
    Some(format!("Last · {} · {when}", a.name))
}
pub fn view(s: &Panel, _: &mut Cx<Panel>) -> El {
    let p = palette(&s.config.theme);
    let mut root = col()
        .key("panel")
        .w_full()
        .h_full()
        .fill(p.bg)
        .border(1., p.border)
        .radius(11.)
        .clip_rounded(11.);
    if s.motion {
        root = root
            .transition(Transition::scale(0.985).combined(Transition::opacity()))
            .transition_motion(
                Curve::tween(0.12, Easing::EASE_OUT),
                Curve::tween(0.08, Easing::EASE_OUT),
            );
    }
    if let Some(i) = s.confirmation {
        return root.child(s.confirm(p, i));
    }
    let items = s.items();
    let mut list = col()
        .key("actions")
        .scroll(ScrollSpec::default())
        .grow(1.)
        .min_h(0.)
        .px(10.)
        .pb(6.);
    let searching = !s.query.text.trim().is_empty();
    let mut previous = None;
    for (pos, &i) in items.iter().enumerate() {
        let a: &Action = &s.config.actions[i];
        let label = if searching {
            "Results"
        } else if a.pinned {
            "Pinned"
        } else {
            &a.section
        };
        if previous != Some(label) {
            list = list.child(header(p, label, !searching && a.pinned));
            previous = Some(label)
        }
        list = list.child(s.entry(p, i, pos == s.selected))
    }
    if items.is_empty() {
        list = list.child(
            col()
                .grow(1.)
                .center()
                .gap(10.)
                .child(icon(&LENS, 24.).color(p.muted))
                .child(
                    text(if searching {
                        "No matching actions"
                    } else {
                        "No enabled actions"
                    })
                    .font(BODY)
                    .color(p.text),
                )
                .child(
                    text(if searching {
                        "Try another name or tag."
                    } else {
                        "Add an action in Settings."
                    })
                    .font(SMALL)
                    .color(p.muted),
                ),
        )
    }
    let mut footer = row()
        .center_y()
        .px(12.)
        .h(48.)
        .gap(8.)
        .child(
            button(p, "settings", "Settings")
                .px(6.)
                .help("Settings (Ctrl+,)")
                .on_press(Panel::preferences)
                .child(icon(&SLIDERS, 16.).color(p.muted))
                .child(text("Settings").font(SMALL).color(p.text)),
        )
        .child(spacer());
    if let Some((msg, failed)) = &s.status {
        root = root.child(
            row()
                .px(14.)
                .gap(8.)
                .center_y()
                .fill(p.surface)
                .child(
                    text(msg)
                        .font(SMALL.lh(18.))
                        .color(if *failed { p.danger } else { p.success })
                        .grow(1.)
                        .truncate()
                        .help(msg),
                )
                .child(
                    button(p, "dismiss", "Dismiss message")
                        .w(32.)
                        .on_press(|s: &mut Panel| s.status = None)
                        .child(icon(&CROSS, 14.).color(p.muted)),
                ),
        );
    }
    if s.busy {
        footer = footer.child(text("Launching…").font(SMALL).color(p.muted))
    } else if let Some(last) = last_label(s) {
        footer = footer.child(
            text(&last)
                .font(SMALL)
                .color(p.muted)
                .truncate()
                .help(&last),
        )
    } else if !s.config.hotkey.is_empty() {
        footer = footer.child(keycap(&s.config.hotkey, p))
    }
    if let Some(&i) = items.get(s.selected) {
        footer = footer.child(
            button(p, "copy", "Copy command")
                .w(32.)
                .help("Copy selected command (Ctrl+Shift+C)")
                .on_press(move |s: &mut Panel| s.copy(i))
                .child(icon(&COPY, 16.).color(p.muted)),
        )
    }
    if !s.update_dismissed
        && let crate::updates::State::Available(v) = &s.update
    {
        let url = crate::updates::download(v);
        root = root.child(
            row()
                .fill(p.surface)
                .px(12.)
                .gap(6.)
                .center_y()
                .child(
                    text(format!("ReLauncher {v} available"))
                        .font(SMALL)
                        .color(p.text)
                        .grow(1.)
                        .truncate(),
                )
                .child(
                    button(p, "download-update", "Download update")
                        .px(6.)
                        .on_press(move |s: &mut Panel, tx: &mut Tx| {
                            if s.host.is_some() && tx.open_url(&url).is_err() {
                                s.status = Some(("Could not open your browser.".into(), true))
                            }
                        })
                        .child(text("Download").font(SMALL).color(p.accent)),
                )
                .child(
                    button(p, "dismiss-update", "Dismiss update")
                        .w(32.)
                        .on_press(|s: &mut Panel| s.update_dismissed = true)
                        .child(icon(&CROSS, 14.).color(p.muted)),
                ),
        );
    }
    root.child(search(s, p))
        .child(list)
        .child(el().h(1.).w_full().fill(p.border))
        .child(footer)
}
