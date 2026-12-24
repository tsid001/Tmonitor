use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetClassNameW, GetForegroundWindow, GetSystemMetrics,
    GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::config::{AppConfig, DockMode};

#[derive(Debug, Clone, Copy)]
pub struct TaskbarMetrics {
    pub x: i32,
    pub y: i32,
    pub height: i32,
    pub dpi: u32,
    pub taskbar_hwnd: HWND,
    pub taskbar_rect: RECT,
    pub visible: bool,
}

pub fn get_taskbar_hwnd() -> Option<HWND> {
    unsafe {
        let hwnd = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        if hwnd.0.is_null() {
            None
        } else {
            Some(hwnd)
        }
    }
}

pub fn get_taskbar_dpi() -> u32 {
    unsafe {
        if let Some(tb) = get_taskbar_hwnd() {
            let dpi = GetDpiForWindow(tb);
            if dpi >= 96 {
                return dpi;
            }
        }
        96
    }
}

pub fn compute_position(cfg: &AppConfig, widget_w: i32, widget_h_hint: i32) -> TaskbarMetrics {
    unsafe {
        let tb = get_taskbar_hwnd().unwrap_or_default();
        let dpi = if !tb.0.is_null() && IsWindow(tb).as_bool() {
            GetDpiForWindow(tb).max(96)
        } else {
            96
        };
        let scale = dpi as f32 / 96.0;

        let mut tb_rect = RECT::default();
        let has_tb = !tb.0.is_null() && GetWindowRect(tb, &mut tb_rect).is_ok();
        let tb_h = if has_tb {
            (tb_rect.bottom - tb_rect.top).max(24)
        } else {
            (48.0 * scale) as i32
        };

        let height = if cfg.custom_height > 0 {
            ((cfg.custom_height as f32 * scale) as i32).clamp(20, 120)
        } else if matches!(cfg.dock_mode, DockMode::Floating | DockMode::Desktop) {
            widget_h_hint.max((36.0 * scale) as i32)
        } else {
            // Fit neatly inside the taskbar with a small top/bottom margin
            (tb_h - (8.0 * scale) as i32).max(24)
        };

        let mut tb_visible = true;
        if has_tb {
            let hmon = MonitorFromWindow(tb, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                // If auto-hidden taskbar is tucked off-screen
                let mr = mi.rcMonitor;
                let off_bottom = tb_rect.top >= mr.bottom - 2;
                let off_top = tb_rect.bottom <= mr.top + 2;
                let off_right = tb_rect.left >= mr.right - 2;
                let off_left = tb_rect.right <= mr.left + 2;
                if off_bottom || off_top || off_right || off_left || !IsWindowVisible(tb).as_bool()
                {
                    tb_visible = false;
                }
            }
        }

        let (x, y) = match cfg.dock_mode {
            DockMode::Floating | DockMode::Desktop => {
                let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
                let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(800);
                let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(600);
                let cx = cfg.floating_x.clamp(vx, vx + vw - widget_w.min(vw));
                let cy = cfg.floating_y.clamp(vy, vy + vh - height.min(vh));
                (cx, cy)
            }
            DockMode::AutoDockLeft => {
                let x = tb_rect.left + cfg.offset_x;
                let y = tb_rect.top + (tb_h - height) / 2 + cfg.offset_y;
                (x, y)
            }
            DockMode::AutoDockRight => {
                let mut right_anchor = tb_rect.right - (12.0 * scale) as i32;
                if has_tb {
                    if let Ok(tray) = FindWindowExW(tb, HWND::default(), w!("TrayNotifyWnd"), None)
                    {
                        if !tray.0.is_null() {
                            let mut tr = RECT::default();
                            if GetWindowRect(tray, &mut tr).is_ok() && tr.left > tb_rect.left {
                                right_anchor = tr.left;
                            }
                        }
                    }
                }
                let x = right_anchor - widget_w - cfg.offset_x;
                let y = tb_rect.top + (tb_h - height) / 2 + cfg.offset_y;
                (x, y)
            }
        };

        TaskbarMetrics {
            x,
            y,
            height,
            dpi,
            taskbar_hwnd: tb,
            taskbar_rect: tb_rect,
            visible: if matches!(cfg.dock_mode, DockMode::Floating | DockMode::Desktop) {
                true
            } else {
                tb_visible
            },
        }
    }
}

/// Returns the lowercase executable filename (e.g. "valorant.exe") of the foreground window.
pub fn get_foreground_exe_name(self_hwnd: HWND, popup_hwnd: HWND, settings_hwnd: HWND) -> Option<String> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == self_hwnd || fg == popup_hwnd || fg == settings_hwnd {
            return None;
        }
        let mut pid: u32 = 0;
        let _ = GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit('\\').next().unwrap_or(&path).to_ascii_lowercase();
        Some(name)
    }
}

/// Returns true if the foreground window matches any entry in the user's excluded apps list
/// (case-insensitive, with or without ".exe" suffix).
pub fn is_excluded_app_active(
    cfg: &AppConfig,
    self_hwnd: HWND,
    popup_hwnd: HWND,
    settings_hwnd: HWND,
) -> bool {
    if cfg.excluded_apps.is_empty() {
        return false;
    }
    let Some(fg_exe) = get_foreground_exe_name(self_hwnd, popup_hwnd, settings_hwnd) else {
        return false;
    };
    let fg_stem = fg_exe.strip_suffix(".exe").unwrap_or(&fg_exe);
    cfg.excluded_apps.iter().any(|item| {
        let needle = item.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return false;
        }
        let needle_stem = needle.strip_suffix(".exe").unwrap_or(&needle);
        fg_exe == needle || fg_stem == needle_stem
    })
}

/// Returns true if a non-desktop, non-taskbar window is covering the entire monitor
/// where the taskbar lives (e.g., fullscreen game or video player).
pub fn is_fullscreen_active(self_hwnd: HWND, popup_hwnd: HWND, settings_hwnd: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == self_hwnd || fg == popup_hwnd || fg == settings_hwnd {
            return false;
        }
        if !IsWindowVisible(fg).as_bool() {
            return false;
        }
        // Ignore shell/desktop classes
        let mut class_buf = [0u16; 64];
        let len = GetClassNameW(fg, &mut class_buf);
        if len > 0 {
            let cls = String::from_utf16_lossy(&class_buf[..len as usize]);
            if matches!(
                cls.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "Windows.UI.Core.CoreWindow"
                    | "MultitaskingViewFrame"
            ) {
                return false;
            }
        }
        let mut wr = RECT::default();
        if GetWindowRect(fg, &mut wr).is_err() {
            return false;
        }
        let target = get_taskbar_hwnd().unwrap_or(fg);
        let hmon_tb = MonitorFromWindow(target, MONITOR_DEFAULTTOPRIMARY);
        let hmon_fg = MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY);
        if hmon_tb != hmon_fg {
            return false;
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon_fg, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        wr.left <= m.left + 1
            && wr.top <= m.top + 1
            && wr.right >= m.right - 1
            && wr.bottom >= m.bottom - 1
    }
}
