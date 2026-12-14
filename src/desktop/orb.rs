use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, SIZE},
    Graphics::Gdi::*,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture, VK_LBUTTON},
        WindowsAndMessaging::*,
    },
};

use super::{
    Config, Event, ORB_CLASS, icon, new_window,
    screens::{Screen, animations_enabled, layout_id, nearest, screens},
};
use crate::model::{Theme, write_atomic};

type Pos = (i32, i32);
pub(super) const DRAG_TIMER: usize = 2;

struct Drag {
    start: Pos,
    offset: Pos,
    slop: i32,
    moved: bool,
}

impl Drag {
    fn update(&mut self, p: Pos) -> Option<Pos> {
        self.moved |= (p.0 - self.start.0).abs().max((p.1 - self.start.1).abs()) > self.slop;
        self.moved
            .then_some((p.0 - self.offset.0, p.1 - self.offset.1))
    }
}

pub(super) struct Orb {
    pub hwnd: HWND,
    file: PathBuf,
    saved: BTreeMap<String, Pos>,
    screens: Vec<Screen>,
    pos: Pos,
    side: i32,
    drag: Option<Drag>,
    motion: bool,
}

impl Orb {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("orb.json");
        let saved = std::fs::metadata(&file)
            .ok()
            .filter(|m| m.len() <= 256 * 1024)
            .and_then(|_| std::fs::read(&file).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Self {
            hwnd: null_mut(),
            file,
            saved,
            screens: screens(),
            pos: (0, 0),
            side: 0,
            drag: None,
            motion: false,
        }
    }

    pub fn refresh(&mut self, cfg: &Config, revealed: bool) -> Result<(), String> {
        if self.drag.take().is_some() {
            self.release();
        }
        if !cfg.show_floating_orb || !revealed {
            if !self.hwnd.is_null() {
                unsafe {
                    DestroyWindow(self.hwnd);
                }
                self.hwnd = null_mut();
            }
            return Ok(());
        }
        if self.hwnd.is_null() {
            self.hwnd = new_window(
                ORB_CLASS,
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                WS_POPUP,
            )?;
        }
        self.screens = screens();
        self.motion = cfg.animations && animations_enabled();
        let primary = self.screens[0];
        let saved = self.saved.get(&layout_id(&self.screens)).copied();
        let display = saved.map(|p| nearest(&self.screens, p)).unwrap_or(primary);
        self.side = diameter(cfg, display);
        let margin = (24. * display.scale()) as i32;
        let fallback = (
            display.left + display.width - self.side - margin,
            display.top + display.height - self.side - margin,
        );
        self.pos = display.clamp(saved.unwrap_or(fallback), self.side);
        self.paint(cfg)?;
        unsafe {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }

    fn release(&self) {
        unsafe {
            KillTimer(self.hwnd, DRAG_TIMER);
            ReleaseCapture();
        }
    }

    pub fn input(&mut self, msg: u32, cfg: &Config) -> Result<Option<Event>, String> {
        // A no-activate window only gets captured movement over its visible
        // region. Sample during a drag so fast gestures cannot lose mouse-up.
        let msg = if msg == WM_TIMER {
            if self.drag.is_none() {
                return Ok(None);
            }
            if unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } < 0 {
                WM_MOUSEMOVE
            } else {
                WM_LBUTTONUP
            }
        } else {
            msg
        };
        let mut cursor = POINT::default();
        unsafe {
            GetCursorPos(&mut cursor);
        }
        let p = (cursor.x, cursor.y);
        match msg {
            WM_LBUTTONDOWN => {
                self.drag = Some(Drag {
                    start: p,
                    offset: (p.0 - self.pos.0, p.1 - self.pos.1),
                    slop: (nearest(&self.screens, p).scale() * 5.).round() as i32,
                    moved: false,
                });
                unsafe {
                    SetCapture(self.hwnd);
                    SetTimer(self.hwnd, DRAG_TIMER, 16, None);
                }
                self.paint(cfg)?;
            }
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                let Some(drag) = &mut self.drag else {
                    return Ok(None);
                };
                let was_dragging = drag.moved;
                if let Some(raw) = drag.update(p) {
                    let display = nearest(&self.screens, p);
                    let size = diameter(cfg, display);
                    let previous = self.pos;
                    self.pos = display.clamp(raw, size);
                    if !was_dragging || size != self.side {
                        self.side = size;
                        self.paint(cfg)?;
                    } else if previous != self.pos {
                        unsafe {
                            SetWindowPos(
                                self.hwnd,
                                HWND_TOPMOST,
                                self.pos.0,
                                self.pos.1,
                                0,
                                0,
                                SWP_NOACTIVATE | SWP_NOSIZE,
                            );
                        }
                    }
                }
                if msg == WM_LBUTTONUP {
                    let moved = self.drag.take().is_some_and(|d| d.moved);
                    self.release();
                    if moved {
                        self.saved.insert(layout_id(&self.screens), self.pos);
                        let data =
                            serde_json::to_vec_pretty(&self.saved).map_err(|e| e.to_string())?;
                        write_atomic(&self.file, &data)
                            .map_err(|e| format!("Cannot remember orb position · {e}"))?;
                    } else {
                        self.paint(cfg)?;
                        return Ok(Some(Event::Show));
                    }
                }
            }
            WM_CANCELMODE | WM_CAPTURECHANGED => {
                if self.drag.take().is_some() {
                    unsafe {
                        KillTimer(self.hwnd, DRAG_TIMER);
                    }
                    self.paint(cfg)?;
                }
            }
            WM_RBUTTONUP => return Ok(Some(Event::Settings)),
            _ => {}
        }
        Ok(None)
    }

    // One top-down premultiplied BGRA DIB per visual change. Ordinary dragging
    // uses SetWindowPos and doesn't allocate or rasterize any pixels.
    fn paint(&self, cfg: &Config) -> Result<(), String> {
        let side = self.side;
        let pressed = self.drag.as_ref().is_some_and(|d| !d.moved);
        let origin = POINT {
            x: self.pos.0,
            y: self.pos.1,
        };
        let size = SIZE { cx: side, cy: side };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: ((cfg.orb_opacity as u16 * 255 + 50) / 100) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let error = || "Unable to draw the floating orb.".to_string();
        // SAFETY: The DC and its selected bitmap are private to the worker.
        // 32bpp DIB rows have exactly side u32s. GDI and Rust access them serially.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(error());
            }
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                return Err(error());
            }
            let old = SelectObject(dc, bmp);
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (side * side) as usize);
            circle(pixels, side, cfg.theme, pressed, self.motion);
            let glyph =
                (side as f32 * if pressed && self.motion { 0.63 } else { 0.66 }).round() as i32;
            let pad = (side - glyph) / 2;
            let drawn = DrawIconEx(
                dc,
                pad,
                pad,
                icon(glyph),
                glyph,
                glyph,
                0,
                null_mut(),
                DI_NORMAL,
            );
            GdiFlush();
            // The icon fits inside the solid center and legacy GDI may clear
            // alpha on covered pixels, even for an opaque destination.
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (side * side) as usize);
            for y in pad..pad + glyph {
                for x in pad..pad + glyph {
                    pixels[(y * side + x) as usize] |= 0xff000000;
                }
            }
            let ok = UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &origin,
                &size,
                dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            );
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            if ok == 0 || drawn == 0 {
                return Err(error());
            }
        }
        Ok(())
    }
}

impl Drop for Orb {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

fn diameter(cfg: &Config, display: Screen) -> i32 {
    (cfg.orb_size.clamp(32, 96) as f32 * display.scale()).round() as i32
}

fn circle(pixels: &mut [u32], side: i32, theme: Theme, pressed: bool, motion: bool) {
    let (fill, edge) = match theme {
        Theme::Dark => (if pressed { 0x22334b } else { 0x0d1117 }, 0x49576b),
        Theme::Light => (if pressed { 0xe2edfc } else { 0xffffff }, 0xb0becf),
    };
    let mid = side as f32 / 2.;
    let radius = mid * if pressed && motion { 0.96 } else { 1. };
    for y in 0..side {
        for x in 0..side {
            let dist = radius - (x as f32 + 0.5 - mid).hypot(y as f32 + 0.5 - mid);
            let alpha = (255.0 * (dist + 0.5).clamp(0., 1.)) as u32;
            let color: u32 = if dist <= 1. { edge } else { fill };
            let channel = |shift: u32| (((color >> shift) & 255) * alpha / 255) << shift;
            pixels[(y * side + x) as usize] = alpha << 24 | channel(16) | channel(8) | channel(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_never_turns_back_into_click() {
        let mut drag = Drag {
            start: (-100, 50),
            offset: (20, 20),
            slop: 5,
            moved: false,
        };
        assert_eq!(drag.update((-104, 54)), None);
        assert_eq!(drag.update((-110, 50)), Some((-130, 30)));
        assert_eq!(drag.update((-100, 50)), Some((-120, 30)));
    }

    #[test]
    fn orb_has_transparent_corners_and_opaque_center() {
        let mut px = vec![0; 52 * 52];
        circle(&mut px, 52, Theme::Dark, false, true);
        assert_eq!(px[0], 0);
        assert_eq!(px[26 * 52 + 26], 0xff0d1117);
        assert!(px.iter().any(|p| (1..255).contains(&(p >> 24))));
    }

    #[test]
    fn render_hidden_layered_orb_with_native_icon() {
        let dir = tempfile::tempdir().unwrap();
        let mut orb = Orb::new(dir.path());
        super::super::register(ORB_CLASS, Some(super::super::orb_proc), IDC_HAND).unwrap();
        orb.hwnd = new_window(
            ORB_CLASS,
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            WS_POPUP,
        )
        .unwrap();
        for (size, theme, opacity) in [(52, Theme::Dark, 100), (78, Theme::Light, 60)] {
            orb.side = size;
            let cfg = Config {
                theme,
                orb_opacity: opacity,
                ..Default::default()
            };
            orb.paint(&cfg).unwrap();
            let mut r = windows_sys::Win32::Foundation::RECT::default();
            unsafe {
                assert_eq!(IsWindowVisible(orb.hwnd), 0);
                assert_ne!(GetWindowRect(orb.hwnd, &mut r), 0);
            }
            assert_eq!((r.right - r.left, r.bottom - r.top), (size, size));
        }
    }
}
