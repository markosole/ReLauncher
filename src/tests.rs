use super::*;
use rune::{Env, Runtime};

fn ui() -> Runtime<Panel> {
    let mut rt = app(SIZE).headless_runtime(
        SIZE,
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    rt
}
fn press(rt: &mut Runtime<Panel>, k: Key) {
    rt.key(KeyEvent::from(k));
    rt.frame(0.02);
}
fn click(rt: &mut Runtime<Panel>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

#[test]
fn startup_update_banner_is_dismissible_and_requires_a_newer_version() {
    let mut rt = ui();
    rt.state.check_updates();
    assert_eq!(rt.state.update, updates::State::Idle);
    for status in [
        updates::State::Current,
        updates::State::Unavailable,
        updates::State::Checking,
    ] {
        rt.update(|s, _| s.set_update(status));
        rt.frame(0.02);
        assert!(rt.find("download-update").is_none());
    }
    rt.update(|s, _| s.set_update(updates::State::Available(semver::Version::new(1, 10, 0))));
    rt.frame(0.02);
    assert!(rt.find("download-update").is_some());
    click(&mut rt, "dismiss-update");
    assert!(rt.find("download-update").is_none());
    assert!(matches!(rt.state.update, updates::State::Available(_)));
}

#[test]
fn first_run_roundtrip_and_recovery_preserve_bad_input() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("config.json");
    let original = config_at(tmp.path()).unwrap();
    assert_eq!(Config::load(&file).unwrap(), original);
    fs::write(&file, b"{").unwrap();
    assert!(config_at(tmp.path()).is_err());
    assert_eq!(fs::read(file).unwrap(), b"{");
}

#[test]
fn keyboard_search_tags_and_single_click() {
    let mut rt = ui();
    press(&mut rt, Key::Text("scrsht".into()));
    assert_eq!(rt.state.items(), vec![5]);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.last.as_ref().unwrap().0, "snip");
    assert!(rt.state.visible);
    click(&mut rt, "clear");
    assert!(rt.state.query.text.is_empty());
    click(&mut rt, "row-1");
    assert_eq!(rt.state.last.as_ref().unwrap().0, "explorer");
}

#[test]
fn navigation_wraps_includes_pins_disables_and_resets_on_show() {
    let mut rt = ui();
    rt.state.config.actions[0].enabled = false;
    rt.frame(0.02);
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.selected, 7);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.last.as_ref().unwrap().0, "explorer");
    press(&mut rt, Key::Text("nomatch".into()));
    assert!(rt.state.items().is_empty());
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Escape);
    assert!(!rt.state.visible);
    rt.update(|s, tx| s.event(Event::Show, tx));
    assert!(rt.state.visible && rt.state.query.text.is_empty());
    click(&mut rt, "close");
    assert!(!rt.state.visible);
}

#[test]
fn confirmation_capture_cannot_run_hidden_or_replaced_actions() {
    let mut rt = ui();
    rt.state.config.actions[8].confirm = false;
    rt.update(|s, tx| {
        s.hide();
        s.event(Event::Action("cmd-admin".into()), tx)
    });
    rt.frame(0.01);
    assert!(rt.state.visible);
    assert_eq!(rt.state.confirmation, Some(8));
    rt.update(|s, tx| s.request(1, tx));
    assert!(rt.state.last.is_none());
    press(&mut rt, Key::Escape);
    assert!(rt.state.visible && rt.state.confirmation.is_none());
    rt.update(|s, tx| s.request(8, tx));
    rt.frame(0.01);
    click(&mut rt, "confirm");
    assert_eq!(rt.state.last.as_ref().unwrap().0, "cmd-admin");
    assert!(!launch::elevated());
}

#[test]
fn close_overrides_and_dry_run_never_execute_in_sandbox() {
    let mut rt = ui();
    click(&mut rt, "copy");
    assert!(rt.state.last.is_none());
    assert!(!rt.state.status.as_ref().unwrap().1);
    rt.state.config.close_panel_after_action = true;
    rt.state.config.actions[0].close_panel_after_run = Some(false);
    rt.update(|s, tx| s.request(0, tx));
    assert!(rt.state.visible);
    rt.update(|s, tx| s.request(1, tx));
    assert!(!rt.state.visible);
    rt.update(|s, tx| s.complete(1, tx, Err("fixture unavailable".into())));
    assert!(rt.state.visible && rt.state.status.as_ref().unwrap().1);
}

#[test]
fn unicode_fuzzy_match_and_order() {
    let mut p = Panel::new(Config::default());
    p.config.actions[3].name = "Éditeur".into();
    p.query = TextEdit::new("édt");
    assert!(p.items().contains(&3));
    p.query.clear();
    p.config.actions[3].pinned = true;
    p.config.sections.reverse();
    assert_eq!(p.items(), vec![0, 1, 3, 6, 7, 8, 2, 4, 5]);
}

#[test]
fn both_palettes_work_in_a_short_viewport() {
    for theme in [model::Theme::Light, model::Theme::Dark] {
        let config = Config {
            theme,
            ..Config::default()
        };
        let mut rt = app(SIZE).with_state(Panel::new(config)).headless_runtime(
            (360., 320.),
            Env {
                scale: 1.5,
                system_dark: false,
            },
        );
        rt.frame(0.);
        for _ in 0..7 {
            press(&mut rt, Key::Down)
        }
        for _ in 0..30 {
            rt.frame(0.02);
        }
        let (_, y) = rt.find("row-7").unwrap();
        assert!((60.0..272.0).contains(&y), "row y {y}");
        click(&mut rt, "settings");
        assert!(!rt.state.visible);
    }
}
