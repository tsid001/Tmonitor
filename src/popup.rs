use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SW_HIDE, SW_SHOW,
};

use crate::config::AppConfig;
use crate::metrics::Snapshot;
use crate::renderer::{render_dashboard_popup, LayeredSurface};

pub struct PopupPosition {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub fn compute_popup_pos(anchor_hwnd: HWND, dpi: u32) -> PopupPosition {
    let scale = dpi as f32 / 96.0;
    let w = (368.0 * scale) as i32;
    let h = (488.0 * scale) as i32;
    unsafe {
        let mut ar = RECT::default();
        let _ = GetWindowRect(anchor_hwnd, &mut ar);
        let center = windows::Win32::Foundation::POINT {
            x: (ar.left + ar.right) / 2,
            y: (ar.top + ar.bottom) / 2,
        };
        let hmon = MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            }
        };

        let gap = (8.0 * scale) as i32;
        let mut x = (ar.left + ar.right) / 2 - w / 2;
        x = x.clamp(work.left + gap, (work.right - w - gap).max(work.left + gap));

        // Open above taskbar if anchor is near bottom, otherwise below
        let y = if ar.top > (work.top + work.bottom) / 2 {
            (ar.top - h - gap).max(work.top + gap)
        } else {
            (ar.bottom + gap).min(work.bottom - h - gap)
        };

        PopupPosition { x, y, w, h }
    }
}

pub fn update_popup(
    popup_hwnd: HWND,
    anchor_hwnd: HWND,
    surf: &mut LayeredSurface,
    snap: &Snapshot,
    cfg: &AppConfig,
    dpi: u32,
    hover_btn: i32,
    selected_tab: i32,
    today_clicks: u64,
    screen_secs: u64,
    live_net_apps: &[(String, f64, f64)],
    visible: bool,
) -> (i32, i32) {
    if !visible {
        unsafe {
            let _ = ShowWindow(popup_hwnd, SW_HIDE);
        }
        return (0, 0);
    }
    let pos = compute_popup_pos(anchor_hwnd, dpi);
    let (w, h) = render_dashboard_popup(
        surf,
        popup_hwnd,
        snap,
        cfg,
        pos.x,
        pos.y,
        dpi,
        hover_btn,
        selected_tab,
        today_clicks,
        screen_secs,
        live_net_apps,
    );
    unsafe {
        let _ = SetWindowPos(
            popup_hwnd,
            HWND_TOPMOST,
            pos.x,
            pos.y,
            w,
            h,
            SWP_NOACTIVATE,
        );
        let _ = ShowWindow(popup_hwnd, SW_SHOW);
    }
    (w, h)
}
