//! One sleeping Win32 message loop owns the launcher integration. No Rune
//! state, closures or pointers are passed through public window messages.
//! The application supplies a non-blocking callback to enqueue UI events.

mod hotkeys;
mod orb;
mod screens;
mod startup;

pub use hotkeys::validate_hotkeys;
pub use screens::{animations_enabled, monitor_names, placement, position_panel, prepare_dpi};

use std::{
    io,
    path::Path,
    ptr::{null, null_mut},
    sync::{
        OnceLock,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HANDLE,
            HWND, POINT,
        },
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

use crate::model::Config;
use hotkeys::Hotkeys;
use orb::Orb;

#[derive(Debug)]
pub enum Event {
    Show,
    Toggle,
    Settings,
    Quit,
    Action(String),
    DisplaysChanged,
    Error(String),
}

enum Command {
    Apply(Box<Config>, Sender<Result<(), String>>),
    Visible(bool),
    Stop,
}

#[cfg(not(test))]
const HOST_CLASS: PCWSTR = w!("ReLauncher.Session.Host");
#[cfg(test)]
const HOST_CLASS: PCWSTR = w!("ReLauncher.Test.Host");
const ORB_CLASS: PCWSTR = w!("ReLauncher.Orb");
const TASK_CLASS: PCWSTR = w!("ReLauncher.Taskbar");
const TRAY: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const DISPLAYS: u32 = WM_APP + 3;
const WAKE: u32 = WM_APP + 4;
const CANCEL_DRAG: u32 = WM_APP + 5;
const RESTORE_TRAY: u32 = WM_APP + 6;
const TRAY_INPUT: u32 = WM_APP + 7;
const TRAY_RETRY: usize = 1;
static EXPLORER_STARTED: OnceLock<u32> = OnceLock::new();

pub struct Desktop {
    commands: Sender<Command>,
    worker: Option<JoinHandle<()>>,
    hwnd: usize,
}

impl Desktop {
    pub fn start(
        c: &Config,
        dir: &Path,
        notify: impl Fn(Event) + Send + 'static,
    ) -> Result<Option<Self>, String> {
        let config = c.clone();
        let dir = dir.to_owned();
        let (commands, rx) = mpsc::channel();
        let (ready, wait) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("ReLauncher desktop".into())
            .spawn(move || {
                let init = || -> Result<Option<(Instance, Host)>, String> {
                    let Some(instance) = Instance::acquire()? else {
                        return Ok(None);
                    };
                    let mut host = Host::new(config, &dir, Box::new(notify))?;
                    host.install();
                    Ok(Some((instance, host)))
                };
                match init() {
                    Ok(Some((_instance, mut host))) => {
                        if ready.send(Ok(Some(host.hwnd as usize))).is_ok() {
                            host.run(rx);
                        }
                    }
                    Ok(None) => {
                        let _ = ready.send(Ok(None));
                    }
                    Err(e) => {
                        let _ = ready.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let hwnd = wait
            .recv()
            .map_err(|_| "Desktop integration failed to initialize.")??;
        Ok(hwnd.map(|hwnd| Self {
            commands,
            worker: Some(worker),
            hwnd,
        }))
    }

    fn send(&self, cmd: Command) -> Result<(), String> {
        self.commands
            .send(cmd)
            .map_err(|_| "Desktop integration stopped.")?;
        if unsafe { PostMessageW(self.hwnd as HWND, WAKE, 0, 0) } == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    pub fn apply(&self, c: &Config) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.send(Command::Apply(Box::new(c.clone()), tx))?;
        rx.recv().map_err(|_| "Desktop integration stopped.")?
    }

    pub fn panel_visible(&self, visible: bool) {
        let _ = self.send(Command::Visible(visible));
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        if self.send(Command::Stop).is_ok()
            && let Some(worker) = self.worker.take()
        {
            let _ = worker.join();
        }
    }
}

struct Instance(HANDLE);
impl Instance {
    fn acquire() -> Result<Option<Self>, String> {
        // Session-local lifetime lock. The second launch conveys only "show",
        // never configuration or an action supplied by the other process.
        unsafe {
            let lock = CreateMutexW(null(), 0, w!("Local\\ReLauncher.Session"));
            if lock.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return Ok(Some(Self(lock)));
            }
            CloseHandle(lock);
            // The first process might still be registering the window class.
            for _ in 0..80 {
                let host = FindWindowW(HOST_CLASS, null());
                if !host.is_null() {
                    let mut pid = 0;
                    GetWindowThreadProcessId(host, &mut pid);
                    if pid != 0 {
                        AllowSetForegroundWindow(pid);
                    }
                    if PostMessageW(host, SHOW, 0, 0) != 0 {
                        return Ok(None);
                    }
                }
                thread::sleep(Duration::from_millis(25));
            }
        }
        Err("Could not reach the running ReLauncher session.".into())
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

// These procedures never borrow Host. Synchronous Win32 re-entry is translated
// to asynchronous messages which are drained outside the callback.
unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            TRAY => {
                PostMessageW(hwnd, TRAY_INPUT, w, l);
                0
            }
            _ if msg != 0 && EXPLORER_STARTED.get() == Some(&msg) => {
                PostMessageW(hwnd, RESTORE_TRAY, 0, 0);
                0
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                PostMessageW(hwnd, DISPLAYS, 0, 0);
                0
            }
            WAKE => {
                // A tray TrackPopupMenu nested pump consumed the UI wake.
                // Return control to Host::run before acknowledging commands.
                EndMenu();
                PostMessageW(hwnd, WAKE, 0, 0);
                0
            }
            WM_CLOSE => 0,
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

unsafe extern "system" fn orb_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            WM_CLOSE => 0,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                PostMessageW(hwnd, CANCEL_DRAG, 0, 0);
                DefWindowProcW(hwnd, msg, w, l)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

// A minimized proxy keeps one clickable taskbar button while Rune's own
// borderless tool window is hidden. Restoring it opens the same Rune panel.
unsafe extern "system" fn task_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            WM_SYSCOMMAND if matches!(w as u32 & 0xfff0, SC_RESTORE | SC_MAXIMIZE) => {
                PostMessageW(hwnd, SHOW, 0, 0);
                0
            }
            WM_ACTIVATE if w as u16 != WA_INACTIVE as u16 => {
                PostMessageW(hwnd, SHOW, 0, 0);
                0
            }
            WM_CLOSE => 0,
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

fn icon(side: i32) -> HICON {
    // Shared resource handles are owned by the module.
    unsafe {
        let h = LoadImageW(
            GetModuleHandleW(null()),
            1usize as PCWSTR,
            IMAGE_ICON,
            side,
            side,
            LR_SHARED,
        );
        if h.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            h
        }
    }
}

fn register(name: PCWSTR, proc: WNDPROC, cursor: PCWSTR) -> Result<(), String> {
    unsafe {
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(null()),
            lpfnWndProc: proc,
            lpszClassName: name,
            hCursor: LoadCursorW(null_mut(), cursor),
            hIcon: icon(32),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}

fn new_window(class: PCWSTR, ex: WINDOW_EX_STYLE, style: WINDOW_STYLE) -> Result<HWND, String> {
    let h = unsafe {
        CreateWindowExW(
            ex,
            class,
            w!("ReLauncher"),
            style,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if h.is_null() {
        Err(io::Error::last_os_error().to_string())
    } else {
        Ok(h)
    }
}

struct Host {
    hwnd: HWND,
    task: HWND,
    orb: Orb,
    hotkeys: Hotkeys,
    config: Config,
    visible: bool,
    revealed: bool,
    tray_requested: bool,
    notify: Box<dyn Fn(Event)>,
}

impl Host {
    fn new(config: Config, dir: &Path, notify: Box<dyn Fn(Event)>) -> Result<Self, String> {
        register(HOST_CLASS, Some(host_proc), IDC_ARROW)?;
        register(ORB_CLASS, Some(orb_proc), IDC_HAND)?;
        register(TASK_CLASS, Some(task_proc), IDC_ARROW)?;
        EXPLORER_STARTED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        let hwnd = new_window(HOST_CLASS, WS_EX_TOOLWINDOW, WS_POPUP)?;
        Ok(Self {
            hwnd,
            task: null_mut(),
            orb: Orb::new(dir),
            hotkeys: Hotkeys::default(),
            visible: !config.start_hidden,
            revealed: !config.start_hidden,
            tray_requested: false,
            config,
            notify,
        })
    }

    fn report(&self, result: Result<(), String>) {
        if let Err(e) = result {
            (self.notify)(Event::Error(e));
        }
    }

    fn install(&mut self) {
        self.tray_requested = true;
        if !self.install_tray() {
            (self.notify)(Event::Error(
                "Windows notification area unavailable. ReLauncher will keep trying.".into(),
            ));
        }
        let keys = self.hotkeys.update(self.hwnd, &self.config, false);
        self.report(keys);
        let task = self.taskbar(self.config.show_in_taskbar);
        self.report(task);
        let orb = self.orb.refresh(&self.config, self.revealed);
        self.report(orb);
    }

    fn taskbar(&mut self, enabled: bool) -> Result<(), String> {
        if enabled && self.task.is_null() {
            self.task = new_window(
                TASK_CLASS,
                WS_EX_APPWINDOW,
                WS_OVERLAPPEDWINDOW | WS_MINIMIZE,
            )?;
            unsafe {
                ShowWindow(self.task, SW_SHOWMINNOACTIVE);
            }
        } else if !enabled && !self.task.is_null() {
            unsafe {
                DestroyWindow(self.task);
            }
            self.task = null_mut();
        }
        Ok(())
    }

    fn apply(&mut self, next: Config) -> Result<(), String> {
        self.hotkeys.update(self.hwnd, &next, true)?;
        let revealed = self.revealed || (!self.config.show_floating_orb && next.show_floating_orb);
        let update = self
            .taskbar(next.show_in_taskbar)
            .and_then(|_| self.orb.refresh(&next, revealed))
            .and_then(|_| {
                if next.start_with_windows != self.config.start_with_windows {
                    startup::set_enabled(next.start_with_windows)
                } else {
                    Ok(())
                }
            });
        if let Err(e) = update {
            let keys = self.hotkeys.update(self.hwnd, &self.config, false);
            self.report(keys);
            let task = self.taskbar(self.config.show_in_taskbar);
            self.report(task);
            let orb = self.orb.refresh(&self.config, self.revealed);
            self.report(orb);
            return Err(e);
        }
        self.revealed = revealed;
        self.config = next;
        Ok(())
    }

    fn commands(&mut self, rx: &Receiver<Command>) -> bool {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Command::Stop => return false,
                Command::Apply(config, tx) => {
                    let _ = tx.send(self.apply(*config));
                }
                Command::Visible(visible) => {
                    self.visible = visible;
                    if visible && !self.revealed {
                        self.revealed = true;
                        let orb = self.orb.refresh(&self.config, true);
                        self.report(orb);
                    }
                }
            }
        }
        true
    }

    fn run(&mut self, rx: Receiver<Command>) {
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
            let (h, m, w, l) = (msg.hwnd, msg.message, msg.wParam, msg.lParam);
            if h == self.hwnd {
                match m {
                    WAKE => {
                        if !self.commands(&rx) {
                            return;
                        }
                    }
                    SHOW => (self.notify)(Event::Show),
                    TRAY_INPUT if l as u32 == WM_LBUTTONDBLCLK => (self.notify)(Event::Toggle),
                    TRAY_INPUT if l as u32 == WM_RBUTTONUP => self.menu(),
                    WM_HOTKEY => {
                        if let Some(event) = self.hotkeys.event(w, l) {
                            (self.notify)(event)
                        }
                    }
                    DISPLAYS => {
                        let orb = self.orb.refresh(&self.config, self.revealed);
                        self.report(orb);
                        (self.notify)(Event::DisplaysChanged);
                    }
                    WM_TIMER if self.tray_requested && w == TRAY_RETRY => {
                        self.install_tray();
                    }
                    RESTORE_TRAY if self.tray_requested => {
                        self.install_tray();
                    }
                    _ => unsafe {
                        DispatchMessageW(&msg);
                    },
                }
            } else if h == self.task && !h.is_null() && m == SHOW {
                unsafe {
                    if IsIconic(h) == 0 {
                        ShowWindow(h, SW_SHOWMINNOACTIVE);
                    }
                }
                (self.notify)(Event::Show);
            } else if h == self.orb.hwnd
                && !h.is_null()
                && ((m == WM_TIMER && w == orb::DRAG_TIMER)
                    || matches!(
                        m,
                        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP | CANCEL_DRAG
                    ))
            {
                let input = if m == CANCEL_DRAG { WM_CANCELMODE } else { m };
                match self.orb.input(input, &self.config) {
                    Ok(Some(event)) => (self.notify)(event),
                    Err(e) => (self.notify)(Event::Error(e)),
                    _ => {}
                }
            } else {
                unsafe {
                    DispatchMessageW(&msg);
                }
            }
        }
        (self.notify)(Event::Quit);
    }

    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut info = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            hIcon: icon(unsafe { GetSystemMetrics(SM_CXSMICON) }),
            ..Default::default()
        };
        let tip = if self.hotkeys.paused {
            "ReLauncher · Hotkeys paused"
        } else {
            "ReLauncher"
        };
        for (dest, src) in info.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dest = src;
        }
        info
    }

    fn install_tray(&self) -> bool {
        let data = self.tray_data();
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0 {
                KillTimer(self.hwnd, TRAY_RETRY);
                true
            } else {
                SetTimer(self.hwnd, TRAY_RETRY, 3000, None);
                false
            }
        }
    }

    fn menu(&mut self) {
        let selection = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            AppendMenuW(
                menu,
                MF_STRING,
                1,
                if self.visible {
                    w!("&Hide panel")
                } else {
                    w!("&Show panel")
                },
            );
            AppendMenuW(menu, MF_STRING, 2, w!("Se&ttings…"));
            AppendMenuW(
                menu,
                MF_STRING,
                3,
                if self.hotkeys.paused {
                    w!("&Resume hotkeys")
                } else {
                    w!("&Pause hotkeys")
                },
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 4, w!("&Quit"));
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            SetForegroundWindow(self.hwnd);
            let choice = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                p.x,
                p.y,
                0,
                self.hwnd,
                null(),
            );
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            choice
        };
        match selection {
            1 => (self.notify)(Event::Toggle),
            2 => (self.notify)(Event::Settings),
            3 => {
                let result = self.hotkeys.toggle(self.hwnd, &self.config);
                self.report(result);
                unsafe {
                    Shell_NotifyIconW(NIM_MODIFY, &self.tray_data());
                }
            }
            4 => (self.notify)(Event::Quit),
            _ => {}
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            if self.tray_requested {
                Shell_NotifyIconW(NIM_DELETE, &self.tray_data());
            }
            if !self.task.is_null() {
                DestroyWindow(self.task);
            }
            DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_restore_requests_the_panel_without_showing_an_extra_window() {
        register(TASK_CLASS, Some(task_proc), IDC_ARROW).unwrap();
        let task = new_window(TASK_CLASS, WS_EX_TOOLWINDOW, WS_POPUP).unwrap();
        let mut msg = MSG::default();
        unsafe {
            SendMessageW(task, WM_SYSCOMMAND, SC_RESTORE as usize, 0);
            let queued = PeekMessageW(&mut msg, task, SHOW, SHOW, PM_REMOVE);
            let visible = IsWindowVisible(task);
            DestroyWindow(task);
            assert_ne!(queued, 0);
            assert_eq!(visible, 0);
        }
        assert_eq!(msg.message, SHOW);
    }

    #[test]
    fn hidden_win32_host_routes_messages_and_stops_cleanly() {
        // A private class and empty hotkey list. Deliberately skip install(),
        // the session mutex, notification area, startup entries and real input.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_owned();
        let cfg = Config {
            hotkey: String::new(),
            actions: vec![],
            start_hidden: true,
            show_floating_orb: false,
            show_in_taskbar: false,
            start_with_windows: false,
            ..Default::default()
        };
        let seed = cfg.clone();
        let (commands, rx) = mpsc::channel();
        let (events, observed) = mpsc::channel();
        let (ready, wait) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut host = Host::new(
                seed,
                &path,
                Box::new(move |ev| {
                    let _ = events.send(ev);
                }),
            )
            .unwrap();
            ready.send(host.hwnd as usize).unwrap();
            host.run(rx);
            assert!(host.revealed && !host.visible);
            assert!(host.orb.hwnd.is_null() && host.task.is_null());
        });
        let timeout = Duration::from_secs(5);
        let hwnd = wait.recv_timeout(timeout).unwrap();
        let mut desktop = Desktop {
            commands,
            worker: Some(worker),
            hwnd,
        };
        assert_eq!(unsafe { IsWindowVisible(hwnd as HWND) }, 0);
        let post = |msg, data| assert_ne!(unsafe { PostMessageW(hwnd as HWND, msg, 0, data) }, 0);
        post(SHOW, 0);
        assert!(matches!(observed.recv_timeout(timeout), Ok(Event::Show)));
        post(TRAY, WM_LBUTTONDBLCLK as isize);
        assert!(matches!(observed.recv_timeout(timeout), Ok(Event::Toggle)));
        post(WM_DISPLAYCHANGE, 0);
        assert!(matches!(
            observed.recv_timeout(timeout),
            Ok(Event::DisplaysChanged)
        ));
        desktop.panel_visible(true);
        desktop.apply(&cfg).unwrap();
        desktop.panel_visible(false);
        let worker = desktop.worker.take().unwrap();
        drop(desktop);
        worker.join().unwrap();
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
}
