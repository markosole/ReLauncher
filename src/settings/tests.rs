use super::*;
use rune::{Env, Key, KeyEvent, Runtime};

fn sandbox() -> Runtime<Settings> {
    let s = Settings::new(Config::default(), None);
    let mut rt = Runtime::new(
        s,
        view,
        (720., 520.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    rt
}

fn tap(rt: &mut Runtime<Settings>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("missing control {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

fn input_text(rt: &mut Runtime<Settings>, value: &str) {
    rt.key(KeyEvent {
        key: Key::Text(value.into()),
        mods: Default::default(),
    });
    rt.frame(0.02);
}

#[test]
fn updates_are_optional_and_sandboxed() {
    let mut rt = sandbox();
    tap(&mut rt, "Help & updates");
    tap(&mut rt, "check-now");
    assert!(matches!(rt.state.status, Some(Err(_))));
    assert_eq!(rt.state.update, crate::updates::State::Idle);
    assert!(rt.find("download").is_none());
    rt.update(|s, _| s.update = crate::updates::State::Available(semver::Version::new(1, 10, 0)));
    rt.frame(0.02);
    assert!(rt.find("download").is_some());
    tap(&mut rt, "auto-update");
    assert!(rt.state.original.check_for_updates);
    tap(&mut rt, "save");
    assert!(!rt.state.original.check_for_updates);
}

#[test]
fn edit_then_save_is_atomic() {
    let mut rt = sandbox();
    let before = rt.state.original.clone();
    tap(&mut rt, "add");
    tap(&mut rt, "done");
    assert!(matches!(rt.state.status, Some(Err(_))));
    assert_eq!(rt.state.draft, before);
    tap(&mut rt, "name");
    input_text(&mut rt, "Project shell");
    tap(&mut rt, "done");
    assert_eq!(rt.state.draft.actions.last().unwrap().name, "Project shell");
    assert_eq!(rt.state.original, before);
    tap(&mut rt, "save");
    assert!(!rt.state.dirty());
    assert_eq!(rt.state.original.actions.len(), before.actions.len() + 1);
}

#[test]
fn draft_navigation_resets_and_discard() {
    let mut rt = sandbox();
    tap(&mut rt, "Appearance");
    tap(&mut rt, "Light");
    assert_eq!(rt.state.draft.theme, Theme::Light);
    tap(&mut rt, "Access");
    tap(&mut rt, "orb");
    assert!(!rt.state.draft.show_floating_orb);
    tap(&mut rt, "Data");
    tap(&mut rt, "reset");
    assert!(matches!(rt.state.confirm, Some(Confirm::Reset)));
    tap(&mut rt, "cancel-confirm");
    assert_eq!(rt.state.draft.theme, Theme::Light);
    tap(&mut rt, "discard");
    tap(&mut rt, "accept-confirm");
    assert_eq!(rt.state.original, rt.state.draft);
    assert!(!rt.state.dirty());
}

#[test]
fn invalid_global_hotkey_keeps_draft_editable() {
    let mut rt = sandbox();
    tap(&mut rt, "Access");
    tap(&mut rt, "global-hotkey");
    input_text(&mut rt, "+");
    tap(&mut rt, "save");
    assert!(rt.state.dirty());
    assert!(matches!(rt.state.status, Some(Err(_))));
    assert_eq!(rt.state.original, Config::default());
}

#[test]
fn native_picker_selects_action_type() {
    let mut rt = sandbox();
    tap(&mut rt, "add");
    tap(&mut rt, "type");
    rt.resolve_popup(Some("5")).unwrap();
    rt.frame(0.02);
    tap(&mut rt, "name");
    input_text(&mut rt, "Example");
    tap(&mut rt, "target");
    input_text(&mut rt, "https://example.org/");
    tap(&mut rt, "done");
    let action = rt.state.draft.actions.last().unwrap();
    assert_eq!(action.kind, Kind::Uri);
    assert_eq!(action.target, "https://example.org/");
}

#[test]
fn rename_section_rewrites_references_and_rejects_collision() {
    let mut rt = sandbox();
    tap(&mut rt, "Sections");
    tap(&mut rt, "section-0/edit");
    let old = rt.state.draft.sections[0].clone();
    let other = rt.state.draft.sections[1].clone();
    rt.state.editor.as_mut().unwrap().name = TextEdit::new(&other);
    tap(&mut rt, "done");
    assert!(matches!(rt.state.status, Some(Err(_))));
    rt.state.editor.as_mut().unwrap().name = TextEdit::new("Project Atlas");
    tap(&mut rt, "done");
    let draft = &rt.state.draft;
    draft.validate().unwrap();
    assert_eq!(draft.sections[0], "Project Atlas");
    assert!(!draft.actions.iter().any(|a| a.section == old));
}

#[test]
fn dependencies_protect_shell_and_section() {
    let mut s = sandbox().state;
    s.delete(Item::Shell(0));
    s.delete(Item::Shell(1));
    s.delete(Item::Section(0));
    assert_eq!(s.draft, s.original);
}

#[test]
fn duplicating_and_reordering_preserves_stable_ids_and_clears_the_shortcut() {
    let mut s = sandbox().state;
    s.draft.actions[0].hotkey = "Ctrl+Alt+J".into();
    s.duplicate(0);
    let copy = &s.draft.actions[1];
    let id = copy.id.clone();
    assert!(copy.hotkey.is_empty());
    assert_ne!(id, s.draft.actions[0].id);
    s.move_item(Item::Action(1), Item::Action(2));
    assert_eq!(s.draft.actions[2].id, id);
    s.move_item(Item::Action(2), Item::Section(1));
    assert_eq!(s.draft.actions[2].section, s.draft.sections[1]);
    s.validate().unwrap();
}

#[test]
fn editing_without_changes_preserves_the_catalog() {
    let c = Config::default();
    for (i, a) in c.actions.iter().enumerate() {
        let form = Editor::new(Page::Actions, Some(i), a.clone());
        assert_eq!(form.apply(&c).unwrap(), c);
    }
}

#[test]
fn dragging_the_handle_reorders_the_rendered_list() {
    let mut rt = sandbox();
    let (x, y) = rt.find("action-0/drag").unwrap();
    let (tx, ty) = rt.find("action-2").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(tx, ty);
    rt.frame(0.02);
    assert_eq!(rt.state.drop_target, Some(Item::Action(2)));
    rt.pointer_up(tx, ty);
    rt.frame(0.02);
    assert_eq!(rt.state.drop_target, None);
    assert_eq!(rt.state.draft.actions[2].id, "cmd");
    rt.state.validate().unwrap();
}

#[test]
fn sandbox_file_controls_never_open_dialogs() {
    let mut rt = sandbox();
    tap(&mut rt, "Data");
    for key in ["import", "export"] {
        tap(&mut rt, key);
        assert!(matches!(&rt.state.status,Some(Err(e)) if e.contains("sandbox")));
    }
    assert!(!rt.state.dirty());
}

#[test]
fn rejected_save_and_close_preserve_unsaved_edits() {
    let mut rt = sandbox();
    tap(&mut rt, "action-0/pin");
    rt.update(|s, tx| {
        s.saved(Err("Fixture failure".into()));
        assert!(s.dirty());
        assert!(!s.try_close(tx));
    });
    rt.frame(0.02);
    tap(&mut rt, "cancel-confirm");
    assert_ne!(
        rt.state.draft.actions[0].pinned,
        rt.state.original.actions[0].pinned
    );
}

#[test]
fn shell_creation_preserves_quoted_arguments() {
    let mut rt = sandbox();
    tap(&mut rt, "Shells");
    tap(&mut rt, "add");
    tap(&mut rt, "name");
    input_text(&mut rt, "Test shell");
    tap(&mut rt, "program");
    input_text(&mut rt, "demo.exe");
    tap(&mut rt, "args");
    input_text(&mut rt, r#""first argument" {command}"#);
    tap(&mut rt, "done");
    assert_eq!(
        rt.state.draft.shells.last().unwrap().args,
        ["first argument", "{command}"]
    );
}

#[test]
fn escape_dismisses_only_the_topmost_settings_surface() {
    let mut rt = sandbox();
    tap(&mut rt, "add");
    input_text(&mut rt, "Pending");
    rt.update(|s, tx| assert!(!s.try_close(tx)));
    rt.frame(0.02);
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.02);
    assert!(rt.state.confirm.is_none());
    assert_eq!(rt.state.editor.as_ref().unwrap().name.text, "Pending");
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.02);
    assert!(!rt.state.dirty());
    tap(&mut rt, "action-0/delete");
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.02);
    assert!(rt.state.confirm.is_none());
    assert_eq!(rt.state.draft, rt.state.original);
}
