#![windows_subsystem = "windows"]

mod desktop;
mod launch;
mod model;
mod panel;
mod settings;
mod theme;
mod updates;

use desktop::{Desktop, Event};
use model::{Action, Config, Kind};
use rune::{
    App, AppHandle, AppSpec, CloseResponse, Image, ImageCache, Key, KeyEvent, TextEdit, Tx,
    WindowOptions, WindowSpec,
};
use settings::Settings;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SIZE: (f32, f32) = (416., 544.);
const SETTINGS_SIZE: (f32, f32) = (810., 610.);
struct Host {
    dir: PathBuf,
    native: Desktop,
    panel: AppHandle<Panel>,
    settings: AppHandle<Settings>,
}

struct Panel {
    config: Config,
    host: Option<Host>,
    query: TextEdit,
    selected: usize,
    visible: bool,
    confirmation: Option<usize>,
    status: Option<(String, bool)>,
    last: Option<(String, u64)>,
    cache: Option<ImageCache>,
    icons: Vec<Option<Image>>,
    motion: bool,
    busy: bool,
    update: updates::State,
    update_dismissed: bool,
}

fn config_at(dir: &Path) -> Result<Config, String> {
    let file = dir.join("config.json");
    if file.try_exists().map_err(|e| e.to_string())? {
        return Config::load(&file);
    }
    let config = Config::default();
    config.save(&file)?;
    Ok(config)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Panel {
    fn new(config: Config) -> Self {
        let mut query = TextEdit::new("");
        query.focused = true;
        Self {
            config,
            host: None,
            query,
            selected: 0,
            visible: true,
            confirmation: None,
            status: None,
            last: None,
            cache: None,
            icons: vec![],
            motion: false,
            busy: false,
            update: updates::State::Idle,
            update_dismissed: false,
        }
    }
    fn set_update(&mut self, state: updates::State) {
        self.update = state.clone();
        if let Some(h) = &self.host {
            h.settings.update(move |s, _| s.update = state);
        }
    }
    fn check_updates(&mut self) {
        if self.update == updates::State::Checking {
            return;
        }
        let Some(host) = &self.host else { return };
        let panel = host.panel.clone();
        self.update_dismissed = false;
        self.set_update(updates::State::Checking);
        if std::thread::Builder::new()
            .name("version-check".into())
            .spawn(move || {
                let result = updates::check();
                panel.update(move |s, _| s.set_update(result));
            })
            .is_err()
        {
            self.set_update(updates::State::Unavailable)
        }
    }
    fn reload_icons(&mut self) {
        let Some(cache) = &self.cache else { return };
        self.icons = self
            .config
            .actions
            .iter()
            .map(|a| {
                if !a.icon.is_empty() {
                    return Some(cache.file(model::expand(&a.icon).ok()?, 20., 2.));
                }
                let path = match a.kind {
                    Kind::Exe | Kind::Shortcut => &a.target,
                    Kind::OpenWith => &a.program,
                    Kind::Shell => &self.config.shells.iter().find(|p| p.id == a.shell)?.program,
                    _ => return None,
                };
                let file = if a.kind == Kind::Shortcut {
                    model::expand(path).ok()?
                } else {
                    launch::program_path(path, self.config.is_admin(a)).ok()?
                };
                Some(cache.app_icon(file, 20.))
            })
            .collect()
    }
    fn apply(&mut self, c: Config) {
        let result = self.save(&c);
        if result.is_ok() {
            self.config = c;
            self.motion = self.config.animations && desktop::animations_enabled();
            self.confirmation = None;
            self.selected = 0;
            self.status = None;
            self.reload_icons();
        }
        if let Some(h) = &self.host {
            let response = result.map(|_| self.config.clone());
            h.settings.update(move |s, _| s.saved(response));
            if self.visible {
                h.panel.update(|s, tx| s.position(tx));
            }
        }
    }
    fn save(&self, c: &Config) -> Result<(), String> {
        if self.busy {
            return Err("Wait for the current launch to finish.".into());
        }
        c.validate()?;
        let Some(h) = &self.host else { return Ok(()) };
        launch::revoke();
        h.native.apply(c)?;
        if let Err(e) = c.save(&h.dir.join("config.json")) {
            h.native.apply(&self.config).map_err(|rollback| {
                format!("{e}. Could not restore desktop preferences. {rollback}")
            })?;
            return Err(e);
        }
        Ok(())
    }
    fn position(&self, tx: &mut Tx) {
        if let Some(h) = &self.host
            && !desktop::position_panel(self.config.monitor, SIZE)
        {
            let (pos, size) = desktop::placement(self.config.monitor, SIZE);
            h.panel.set_position(pos);
            tx.resize_window_instant(size);
        }
    }
    fn reset_query(&mut self, tx: &mut Tx) {
        self.query.clear();
        self.selected = 0;
        tx.focus("search", false);
        tx.scroll_to_instant("actions", 0., 0.);
    }
    fn show(&mut self, tx: &mut Tx) {
        self.visible = true;
        self.confirmation = None;
        self.reset_query(tx);
        self.position(tx);
        if let Some(h) = &self.host {
            h.native.panel_visible(true);
            h.panel.open();
        }
    }
    fn hide(&mut self) {
        self.visible = false;
        self.confirmation = None;
        if let Some(h) = &self.host {
            h.native.panel_visible(false);
            h.panel.hide()
        }
    }
    fn preferences(&mut self) {
        self.hide();
        if let Some(h) = &self.host {
            let c = self.config.clone();
            let p = h.panel.clone();
            let update = self.update.clone();
            h.settings.update(move |s, _| {
                if !s.dirty() {
                    *s = Settings::new(c, Some(p));
                    s.update = update;
                }
            });
            h.settings.open();
        }
    }
    fn event(&mut self, event: Event, tx: &mut Tx) {
        match event {
            Event::Toggle if self.visible => self.hide(),
            Event::Show | Event::Toggle => self.show(tx),
            Event::Settings => self.preferences(),
            Event::Quit => {
                launch::revoke();
                tx.quit()
            }
            Event::Action(id) => {
                if let Some(i) = self.config.actions.iter().position(|a| a.id == id) {
                    self.request(i, tx)
                }
            }
            Event::DisplaysChanged => self.position(tx),
            Event::Error(e) => self.error(e, tx),
        }
    }
    fn error(&mut self, e: String, tx: &mut Tx) {
        if !self.visible {
            self.show(tx)
        }
        self.status = Some((e, true));
    }
    fn request(&mut self, i: usize, tx: &mut Tx) {
        if self.busy || self.confirmation.is_some() {
            return;
        }
        let Some(a) = self.config.actions.get(i).filter(|a| a.enabled) else {
            return;
        };
        if a.confirm || (self.config.confirm_admin && self.config.is_admin(a)) {
            if !self.visible {
                self.show(tx)
            }
            self.confirmation = Some(i);
            tx.focus("cancel", true);
        } else {
            self.run(i, tx)
        }
    }
    fn run(&mut self, i: usize, tx: &mut Tx) {
        self.confirmation = None;
        tx.focus("search", false);
        let a = &self.config.actions[i];
        if !a.enabled || self.busy {
            return;
        }
        self.status = None;
        let Some(h) = &self.host else {
            self.status = Some((format!("Preview · {}", a.name), false));
            self.complete(i, tx, Ok(()));
            return;
        };
        self.busy = true;
        let panel = h.panel.clone();
        let config = self.config.clone();
        std::thread::spawn(move || {
            let target = panel.clone();
            let result = launch::run(&config, &config.actions[i], move |msg| {
                target.update(move |s, tx| s.error(msg, tx))
            });
            panel.update(move |s, tx| s.complete(i, tx, result));
        });
    }
    fn complete(&mut self, i: usize, tx: &mut Tx, result: Result<(), String>) {
        self.busy = false;
        let a = &self.config.actions[i];
        if let Err(e) = result {
            self.error(format!("{} · {e}", a.name), tx);
            return;
        }
        self.last = Some((a.id.clone(), now()));
        if let Some(h) = &self.host
            && let Err(e) = fs::write(
                h.dir.join("last.json"),
                serde_json::to_vec(&self.last).unwrap(),
            )
        {
            self.status = Some((format!("History unavailable · {e}"), true));
        }
        if a.close_panel_after_run
            .unwrap_or(self.config.close_panel_after_action)
            && !matches!(self.status, Some((_, true)))
        {
            self.hide()
        }
    }
    fn copy(&mut self, i: usize) {
        let result = launch::preview(&self.config, &self.config.actions[i]).and_then(|cmd| {
            if self.host.is_none() {
                return Ok(());
            }
            arboard::Clipboard::new()
                .and_then(|mut cb| cb.set_text(cmd))
                .map_err(|e| e.to_string())
        });
        self.status = Some(match result {
            Ok(()) => ("Command copied".into(), false),
            Err(e) => (e, true),
        });
        if let Some(h) = &self.host {
            let p = h.panel.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(2));
                p.update(|s, _| {
                    if matches!(s.status, Some((_, false))) {
                        s.status = None
                    }
                });
            });
        }
    }
    fn keys(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.confirmation.is_some() {
            if ev.key == Key::Escape {
                self.confirmation = None;
                tx.focus("search", false);
                return true;
            }
            return ev.key == Key::Enter && tx.key_repeat();
        }
        let items = self.items();
        match ev.key {
            Key::Escape => self.hide(),
            Key::Command(',') => self.preferences(),
            Key::Command('c') if ev.mods.shift => {
                if let Some(&i) = items.get(self.selected) {
                    self.copy(i)
                }
            }
            Key::Down | Key::Up if !items.is_empty() => {
                let n = items.len();
                self.selected = (self.selected + if ev.key == Key::Down { 1 } else { n - 1 }) % n;
                tx.focus("search", false);
                tx.scroll_into_view(format!("row-{}", items[self.selected]));
            }
            Key::Enter if tx.focused().is_none_or(|k| k == "search") => {
                if !tx.key_repeat()
                    && let Some(&i) = items.get(self.selected)
                {
                    self.request(i, tx)
                }
            }
            _ => return false,
        }
        true
    }
}

fn app(size: (f32, f32)) -> App<Panel> {
    App::new(AppSpec {
        setup: Some(|s: &mut Panel, w| {
            s.cache = Some(ImageCache::new(w));
            s.reload_icons()
        }),
        ..AppSpec::new(
            "ReLauncher",
            size,
            || Panel::new(Config::default()),
            panel::view,
        )
    })
    .on_key_capture(Panel::keys)
}

fn start() -> Result<(), String> {
    desktop::prepare_dpi();
    rune::set_app_icon_resource(1);
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--sandbox") {
        let mut config = Config::default();
        let mut prefs = false;
        let mut flags = Vec::new();
        for arg in args {
            match arg.as_str() {
                "--light" => config.theme = model::Theme::Light,
                "--settings" => prefs = true,
                _ => flags.push(arg),
            }
        }
        if prefs {
            App::new(AppSpec::new(
                "Settings preview",
                SETTINGS_SIZE,
                || unreachable!(),
                settings::view,
            ))
            .with_state(Settings::new(config, None))
            .args(flags)
            .run();
        } else {
            app(SIZE).with_state(Panel::new(config)).args(flags).run()
        }
        return Ok(());
    }
    let dir = PathBuf::from(std::env::var_os("APPDATA").ok_or("AppData is unavailable")?)
        .join("ReLauncher");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (config, error) = match config_at(&dir) {
        Ok(c) => (c, None),
        Err(e) => (
            Config::default(),
            Some((format!("Using defaults. Check config.json · {e}"), true)),
        ),
    };
    let (pos, size) = desktop::placement(config.monitor, SIZE);
    let mut main = app(size)
        .args([])
        .keep_running()
        .window_options(
            WindowOptions::default()
                .borderless(true)
                .transparent(true)
                .resizable(false)
                .min_size((0., 0.))
                .always_on_top(true)
                .position(pos)
                .visible(!config.start_hidden)
                .windows(|w| w.skip_taskbar(true)),
        )
        .on_close_request(|s, _| {
            s.hide();
            CloseResponse::Defer
        })
        .on_quit(|_, _| launch::revoke());
    let panel = main.handle();
    let notify = panel.clone();
    let Some(native) = Desktop::start(&config, &dir, move |ev| {
        notify.update(move |s, tx| s.event(ev, tx))
    })?
    else {
        return Ok(());
    };
    let prefs = App::new(AppSpec::new(
        "ReLauncher Settings",
        SETTINGS_SIZE,
        || unreachable!(),
        settings::view,
    ))
    .with_state(Settings::new(config.clone(), Some(panel.clone())))
    .windowless()
    .on_close_request(|s, tx| {
        if s.try_close(tx) {
            CloseResponse::Close
        } else {
            CloseResponse::Defer
        }
    });
    let (settings, _) = main.window(
        WindowSpec::from_app("settings", prefs).options(
            WindowOptions::default()
                .visible(false)
                .min_size((660., 440.)),
        ),
    );
    let mut state = Panel::new(config);
    state.motion = state.config.animations && desktop::animations_enabled();
    state.visible = !state.config.start_hidden;
    if state.visible {
        native.panel_visible(true)
    }
    state.last = fs::read(dir.join("last.json"))
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok());
    state.status = error;
    state.host = Some(Host {
        dir,
        native,
        panel,
        settings,
    });
    if state.config.check_for_updates {
        state.check_updates()
    }
    main.with_state(state).run();
    Ok(())
}

fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--self-test")) {
        // Exercise the shipped binary without opening a native window, creating a profile,
        // registering a shortcut, changing the clipboard or starting an action.
        let env = rune::Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut rt = app(SIZE).headless_runtime(SIZE, env);
        rt.frame(0.);
        rt.key(KeyEvent::from(Key::Text("calc".into())));
        rt.frame(0.02);
        if rt.state.items() != [4] || rt.find("row-4").is_none() || rt.find("row-0").is_some() {
            std::process::exit(2)
        }
        rt.key(KeyEvent::from(Key::Enter));
        rt.frame(0.02);
        if !rt.state.last.is_some_and(|(id, _)| id == "calculator") {
            std::process::exit(3)
        }
        return;
    }
    if let Some(code) = launch::helper_mode() {
        std::process::exit(code)
    }
    if let Err(e) = start() {
        rfd::MessageDialog::new()
            .set_title("ReLauncher")
            .set_description(e)
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

#[cfg(test)]
mod tests;
