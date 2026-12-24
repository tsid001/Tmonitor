use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP,
};

use crate::config::AppConfig;

pub const WM_TRAYICON: u32 = WM_APP + 42;

pub const ID_TRAY_POPUP: usize = 1001;
pub const ID_TRAY_SETTINGS: usize = 1002;
pub const ID_TRAY_TASKMGR: usize = 1003;
pub const ID_TRAY_NETMGR: usize = 1011;
pub const ID_TRAY_LOCK: usize = 1004;
pub const ID_TRAY_CLICKTHROUGH: usize = 1005;
pub const ID_TRAY_AUTOSTART: usize = 1006;
pub const ID_TRAY_RESET_NET: usize = 1007;
pub const ID_TRAY_RESET_POS: usize = 1008;
pub const ID_TRAY_PAUSE: usize = 1009;
pub const ID_TRAY_EXIT: usize = 1010;

pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    added: bool,
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
        if !self.hicon.0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.hicon);
            }
        }
    }
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        let hicon = create_modern_tray_icon();
        Self {
            hwnd,
            hicon,
            added: false,
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        if visible && !self.added {
            self.add();
        } else if !visible && self.added {
            self.remove();
        }
    }

    pub fn add(&mut self) {
        unsafe {
            let mut nid = self.base_nid();
            nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
            self.added = true;
        }
    }

    pub fn remove(&mut self) {
        if !self.added {
            return;
        }
        unsafe {
            let nid = self.base_nid();
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            self.added = false;
        }
    }

    pub fn update_tooltip(&self, text: &str) {
        if !self.added {
            return;
        }
        unsafe {
            let mut nid = self.base_nid();
            nid.uFlags = NIF_TIP;
            let wide: Vec<u16> = HSTRING::from(text).as_wide().iter().copied().collect();
            let max = nid.szTip.len() - 1;
            let len = wide.len().min(max);
            nid.szTip[..len].copy_from_slice(&wide[..len]);
            nid.szTip[len] = 0;
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn base_nid(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uCallbackMessage: WM_TRAYICON,
            hIcon: self.hicon,
            ..Default::default()
        };
        let tip: Vec<u16> = HSTRING::from("Tmonitor — System Monitor")
            .as_wide()
            .iter()
            .copied()
            .collect();
        let len = tip.len().min(nid.szTip.len() - 1);
        nid.szTip[..len].copy_from_slice(&tip[..len]);
        nid
    }

    pub fn show_context_menu(hwnd: HWND, cfg: &AppConfig, paused: bool) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_POPUP, w!("Open Live Dashboard"));
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_NETMGR, w!("Network Usage Manager..."));
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_SETTINGS, w!("Settings..."));
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_TASKMGR, w!("Open Task Manager"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(
                menu,
                MF_STRING | if cfg.lock_position { MF_CHECKED } else { MF_UNCHECKED },
                ID_TRAY_LOCK,
                w!("Lock Position"),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING | if cfg.click_through { MF_CHECKED } else { MF_UNCHECKED },
                ID_TRAY_CLICKTHROUGH,
                w!("Click-Through Mode"),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING | if cfg.start_with_windows { MF_CHECKED } else { MF_UNCHECKED },
                ID_TRAY_AUTOSTART,
                w!("Start with Windows"),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING | if paused { MF_CHECKED } else { MF_UNCHECKED },
                ID_TRAY_PAUSE,
                w!("Pause Monitoring"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_RESET_NET, w!("Reset Net Session Counters"));
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_RESET_POS, w!("Reset Taskbar Position"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT, w!("Exit Tmonitor"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
        }
    }
}

/// Generates a crisp 32x32 procedural icon (4 sleek vertical telemetry bars).
fn create_modern_tray_icon() -> HICON {
    let size = 32i32;
    unsafe {
        let hdc = CreateCompatibleDC(None);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(hbm_color) = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(hdc);
            return HICON::default();
        };
        let _old = SelectObject(hdc, hbm_color);

        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        for y in 0..size {
            for x in 0..size {
                // Rounded dark badge background
                let cx = (x as f32 - 15.5).abs();
                let cy = (y as f32 - 15.5).abs();
                let corner = (cx - 9.5).max(0.0).powi(2) + (cy - 9.5).max(0.0).powi(2);
                let inside = cx <= 14.5 && cy <= 14.5 && corner <= 25.0;
                if !inside {
                    pixels[(y * size + x) as usize] = 0x00000000;
                    continue;
                }
                let mut col: u32 = 0xF0181B22; // BGRA dark slate
                // 4 colorful mini bars (CPU blue, RAM green, GPU purple, NET cyan)
                if (6..=9).contains(&x) && (12..=24).contains(&y) {
                    col = 0xFFFA_A560; // #60A5FA
                } else if (12..=15).contains(&x) && (8..=24).contains(&y) {
                    col = 0xFF99_D334; // #34D399
                } else if (18..=21).contains(&x) && (15..=24).contains(&y) {
                    col = 0xFFFC_84C0; // #C084FC
                } else if (24..=27).contains(&x) && (10..=24).contains(&y) {
                    col = 0xFFF8_BD38; // #38BDF8
                }
                pixels[(y * size + x) as usize] = col;
            }
        }

        let mask_bytes = vec![0u8; (size * size / 8) as usize];
        let hbm_mask = CreateBitmap(size, size, 1, 1, Some(mask_bytes.as_ptr() as *const _));

        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = CreateIconIndirect(&ii).unwrap_or_default();
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
        let _ = DeleteDC(hdc);
        hicon
    }
}
