use std::ptr::null_mut;

use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

/// Called before any window is created. A manifest may already have set this.
pub fn prepare_dpi() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn animations_enabled() -> bool {
    let mut enabled = 0i32;
    unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0) != 0
            && enabled != 0
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Screen {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
    primary: bool,
}

impl Screen {
    pub fn scale(self) -> f32 {
        self.dpi as f32 / 96.0
    }

    pub fn clamp(self, (x, y): (i32, i32), side: i32) -> (i32, i32) {
        (
            x.clamp(self.left, self.left + (self.width - side).max(0)),
            y.clamp(self.top, self.top + (self.height - side).max(0)),
        )
    }

    fn panel(self, (w, h): (f32, f32)) -> ((i32, i32), (f32, f32)) {
        let scale = self.scale();
        let width = w.min(self.width as f32 / scale);
        let height = h.min((self.height as f32 * 0.68 / scale).floor());
        let x = self.left + (self.width - (width * scale).round() as i32) / 2;
        let y = self.top + (self.height - (height * scale).round() as i32) / 2;
        ((x, y), (width, height))
    }
}

unsafe extern "system" fn collect(h: HMONITOR, _dc: HDC, _rect: *mut RECT, data: isize) -> i32 {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: EnumDisplayMonitors calls synchronously, with a live monitor and
    // exclusive access to the Vec passed in screens(). No pointers escape.
    unsafe {
        if GetMonitorInfoW(h, &mut info) != 0 {
            let r = info.rcWork;
            let (mut dpi, mut vertical) = (96, 96);
            if GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) != 0 {
                dpi = 96;
            }
            if r.right > r.left && r.bottom > r.top {
                (*(data as *mut Vec<Screen>)).push(Screen {
                    left: r.left,
                    top: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                    dpi: dpi.clamp(48, 768),
                    primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
                });
            }
        }
    }
    1
}

pub(super) fn screens() -> Vec<Screen> {
    let mut out: Vec<Screen> = vec![];
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(collect),
            &raw mut out as isize,
        );
    }
    out.sort_by_key(|s| (!s.primary, s.left, s.top));
    if out.is_empty() {
        out.push(Screen {
            left: 0,
            top: 0,
            width: unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(320),
            height: unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(360),
            dpi: 96,
            primary: true,
        });
    }
    out
}

pub fn monitor_names() -> Vec<String> {
    screens()
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let role = if s.primary { " · Primary" } else { "" };
            format!("{i}{role} · {} × {}", s.width, s.height)
        })
        .collect()
}

fn chosen(screens: &[Screen], index: usize) -> Screen {
    *screens.get(index).unwrap_or(&screens[0])
}

/// Returns an outer position in physical pixels and a content size in UI points.
pub fn placement(index: usize, desired: (f32, f32)) -> ((i32, i32), (f32, f32)) {
    chosen(&screens(), index).panel(desired)
}

/// Run on the Rune event thread. Only the panel has this title on that thread.
/// A generic inner-size request adds the system caption and resize margins a
/// second time on borderless MSVC windows, so size the bare outer rect directly.
pub fn position_panel(index: usize, desired: (f32, f32)) -> bool {
    use windows_sys::Win32::{Foundation::HWND, System::Threading::GetCurrentThreadId};
    unsafe extern "system" fn find(hwnd: HWND, context: isize) -> i32 {
        let mut title = [0u16; 32];
        let len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
        if title[..len as usize]
            .iter()
            .copied()
            .eq("ReLauncher".encode_utf16())
        {
            // EnumThreadWindows is synchronous and context points at the local handle.
            unsafe { *(context as *mut HWND) = hwnd };
            return 0;
        }
        1
    }
    let monitor = chosen(&screens(), index);
    let ((x, y), (w, h)) = monitor.panel(desired);
    let mut hwnd: HWND = null_mut();
    unsafe {
        EnumThreadWindows(GetCurrentThreadId(), Some(find), &raw mut hwnd as isize);
        if hwnd.is_null() {
            return false;
        }
        let width = (w * monitor.scale()).round() as i32;
        let height = (h * monitor.scale()).round() as i32;
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) != 0
            && (
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
            ) == (x, y, width, height)
        {
            return true;
        }
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE) != 0
    }
}

pub(super) fn nearest(screens: &[Screen], point: (i32, i32)) -> Screen {
    *screens
        .iter()
        .min_by_key(|s| {
            let (x, y) = s.clamp(point, 1);
            let dx = x as i64 - point.0 as i64;
            let dy = y as i64 - point.1 as i64;
            dx.saturating_pow(2).saturating_add(dy.saturating_pow(2))
        })
        .expect("screens always returns a primary fallback")
}

pub(super) fn layout_id(screens: &[Screen]) -> String {
    screens
        .iter()
        .map(|s| format!("{},{}:{}x{}@{}", s.left, s.top, s.width, s.height, s.dpi))
        .collect::<Vec<_>>()
        .join(";")
}

#[cfg(test)]
mod tests {
    use super::*;
    const PRIMARY: Screen = Screen {
        left: 0,
        top: 40,
        width: 1920,
        height: 1040,
        dpi: 96,
        primary: true,
    };
    const LEFT: Screen = Screen {
        left: -2560,
        top: -360,
        width: 2560,
        height: 1400,
        dpi: 144,
        primary: false,
    };

    #[test]
    fn repeated_panel_placement_keeps_exact_borderless_size() {
        use windows_sys::core::w;
        // A private, hidden popup on this test thread keeps the fixture off
        // the user's taskbar and away from any already running launcher.
        unsafe {
            let handle = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("ReLauncher"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(!handle.is_null());
            let primary = chosen(&screens(), 0);
            let ((x, y), (w, h)) = primary.panel(crate::SIZE);
            for _ in 0..3 {
                assert!(position_panel(0, crate::SIZE));
                let mut rect = RECT::default();
                assert_ne!(GetWindowRect(handle, &mut rect), 0);
                assert_eq!((rect.left, rect.top), (x, y));
                assert_eq!(rect.right - rect.left, (w * primary.scale()).round() as i32);
                assert_eq!(rect.bottom - rect.top, (h * primary.scale()).round() as i32);
                assert_eq!(IsWindowVisible(handle), 0);
            }
            DestroyWindow(handle);
        }
    }

    #[test]
    fn center_in_work_area_at_mixed_dpi() {
        assert_eq!(PRIMARY.panel((400., 500.)), ((760, 310), (400., 500.)));
        assert_eq!(LEFT.panel((400., 500.)), ((-1580, -35), (400., 500.)));
        let (_, (_, h)) = LEFT.panel((400., 1200.));
        assert_eq!(h, 634.);
    }

    #[test]
    fn missing_display_falls_back_to_primary() {
        let monitors = [PRIMARY, LEFT];
        assert!(!chosen(&monitors, 1).primary);
        assert!(chosen(&monitors, 99).primary);
        assert!(nearest(&monitors, (-25, 100)).left < 0);
        assert_ne!(layout_id(&monitors), layout_id(&[PRIMARY]));
    }

    #[test]
    fn orb_always_stays_in_work_area() {
        assert_eq!(LEFT.clamp((-5, -800), 78), (-78, -360));
        assert_eq!(PRIMARY.clamp((i32::MIN, i32::MAX), 52), (0, 1028));
        assert_eq!(nearest(&[PRIMARY], (i32::MIN, i32::MAX)).top, 40);
    }
}
