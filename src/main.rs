#![windows_subsystem = "windows"]

mod autostart;
mod config;
mod feedback;
mod metrics;
mod popup;
mod renderer;
mod settings;
mod taskbar;
mod tray;
mod usage_store;

use std::cell::RefCell;
use std::rc::Rc;

use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetCursorPos, GetMessageW, GetWindowLongPtrW,
    KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, GWL_EXSTYLE,
    HWND_BOTTOM, HWND_TOPMOST, IDC_ARROW, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_POWERBROADCAST, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use config::{AppConfig, ClickAction, DockMode};
use metrics::{format_speed, Telemetry};
use popup::update_popup;
use renderer::{measure_bar_width, popup_hit_test, render_taskbar_strip, LayeredSurface, PopupHit};
use settings::{WM_OPEN_NETMGR_REQ, WM_RESET_NET_REQ, WM_SETTINGS_CHANGED};
use taskbar::{compute_position, is_excluded_app_active, is_fullscreen_active};
use tray::{
    TrayIcon, ID_TRAY_AUTOSTART, ID_TRAY_CLICKTHROUGH, ID_TRAY_EXIT, ID_TRAY_LOCK,
    ID_TRAY_NETMGR, ID_TRAY_PAUSE, ID_TRAY_POPUP, ID_TRAY_RESET_NET, ID_TRAY_RESET_POS,
    ID_TRAY_SETTINGS, ID_TRAY_TASKMGR, WM_TRAYICON,
};
use usage_store::{open_network_manager, UsageStore};

const TIMER_TELEMETRY: usize = 1;
const TIMER_WATCHDOG: usize = 2;
const TIMER_INPUT: usize = 3;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

struct AppState {
    hwnd: HWND,
    popup_hwnd: HWND,
    settings_hwnd: HWND,
    net_mgr_hwnd: HWND,
    cfg: Rc<RefCell<AppConfig>>,
    usage: Rc<RefCell<UsageStore>>,
    telemetry: Telemetry,
    bar_surf: LayeredSurface,
    popup_surf: LayeredSurface,
    tray: TrayIcon,
    taskbar_created_msg: u32,
    hovered: bool,
    tracking_mouse: bool,
    dragging: bool,
    drag_moved: bool,
    drag_start_cursor: POINT,
    drag_start_win: POINT,
    popup_open: bool,
    popup_hover_btn: i32,
    popup_selected_tab: i32,
    popup_size: (i32, i32),
    paused: bool,
    last_bar_size: (i32, i32),
    last_dpi: u32,
    hidden_by_fs: bool,
    prev_btn_down: [bool; 3],
    last_screen_tick: std::time::Instant,
}

static mut GLOBAL_STATE: *mut AppState = std::ptr::null_mut();

fn apply_click_through(hwnd: HWND, enable: bool) {
    unsafe {
        let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if enable {
            ex |= WS_EX_TRANSPARENT.0 as isize;
        } else {
            ex &= !(WS_EX_TRANSPARENT.0 as isize);
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
    }
}

fn launch_task_manager(hwnd: HWND) {
    unsafe {
        let _ = ShellExecuteW(hwnd, w!("open"), w!("taskmgr.exe"), None, None, SW_SHOW);
    }
}

fn exec_click_action(st: &mut AppState, action: ClickAction) {
    match action {
        ClickAction::Popup => {
            st.popup_open = !st.popup_open;
            let cfg = st.cfg.borrow().clone();
            // Automatically run background ICMP ping when Ping meter is shown OR dashboard popup is open
            st.telemetry.update_ping_config(cfg.show_ping_bar || st.popup_open, &cfg.ping_host);
            if st.popup_open {
                st.telemetry.update(&cfg, true);
            }
            refresh_popup(st);
        }
        ClickAction::TaskManager => launch_task_manager(st.hwnd),
        ClickAction::Settings => {
            settings::open_or_focus(&mut st.settings_hwnd, st.hwnd, Rc::clone(&st.cfg));
        }
        ClickAction::ResetNet => {
            st.telemetry.reset_net_session();
            refresh_bar(st);
            if st.popup_open {
                refresh_popup(st);
            }
        }
        ClickAction::None => {}
    }
}

fn refresh_bar(st: &mut AppState) {
    let cfg = st.cfg.borrow().clone();
    let dpi = taskbar::get_taskbar_dpi();
    st.last_dpi = dpi;
    let est_w = measure_bar_width(&st.bar_surf, &st.telemetry.snapshot, &cfg, dpi);
    let tb = compute_position(&cfg, est_w, st.last_bar_size.1);

    // Fullscreen, excluded app, & auto-hide handling (Desktop mode sits behind windows)
    let is_desktop = cfg.dock_mode == DockMode::Desktop;
    let excl_active = !is_desktop && is_excluded_app_active(&cfg, st.hwnd, st.popup_hwnd, st.settings_hwnd);
    let should_hide = excl_active
        || (!is_desktop
            && cfg.hide_fullscreen
            && is_fullscreen_active(st.hwnd, st.popup_hwnd, st.settings_hwnd))
        || !tb.visible;
    if should_hide {
        if !st.hidden_by_fs {
            unsafe {
                let _ = ShowWindow(st.hwnd, SW_HIDE);
            }
            st.hidden_by_fs = true;
            if st.popup_open {
                st.popup_open = false;
                refresh_popup(st);
            }
        }
        return;
    } else if st.hidden_by_fs {
        st.hidden_by_fs = false;
        unsafe {
            let _ = ShowWindow(st.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    let (w, h) = render_taskbar_strip(
        &mut st.bar_surf,
        st.hwnd,
        &st.telemetry.snapshot,
        &cfg,
        tb.x,
        tb.y,
        tb.height,
        dpi,
        st.hovered,
        st.paused,
    );
    st.last_bar_size = (w, h);

    unsafe {
        if is_desktop {
            let _ = SetWindowPos(st.hwnd, HWND_BOTTOM, tb.x, tb.y, w, h, SWP_NOACTIVATE);
        } else if cfg.keep_topmost {
            let _ = SetWindowPos(
                st.hwnd,
                HWND_TOPMOST,
                tb.x,
                tb.y,
                w,
                h,
                SWP_NOACTIVATE,
            );
        }
        let _ = ShowWindow(st.hwnd, SW_SHOWNOACTIVATE);
    }

    // Keep tray tooltip fresh & helpful
    let snap = &st.telemetry.snapshot;
    let tip = format!(
        "Tmonitor | CPU {:.0}% · RAM {:.0}% · GPU {:.0}% · ↓{}",
        snap.cpu_percent,
        snap.ram_percent,
        snap.gpu_percent,
        format_speed(snap.net_down_bps, cfg.net_unit, 0)
    );
    st.tray.update_tooltip(&tip);
}

fn refresh_popup(st: &mut AppState) {
    let cfg = st.cfg.borrow().clone();
    let (clicks, screen_s, live_net) = {
        let u = st.usage.borrow();
        (u.today_clicks(), u.today_screen_secs(), u.live_app_bps.clone())
    };
    st.popup_size = update_popup(
        st.popup_hwnd,
        st.hwnd,
        &mut st.popup_surf,
        &st.telemetry.snapshot,
        &cfg,
        st.last_dpi,
        st.popup_hover_btn,
        st.popup_selected_tab,
        clicks,
        screen_s,
        &live_net,
        st.popup_open,
    );
}

fn reload_config_effects(st: &mut AppState) {
    let cfg = st.cfg.borrow().clone();
    apply_click_through(st.hwnd, cfg.click_through);
    st.tray.set_visible(cfg.show_tray_icon);
    st.telemetry.update_ping_config(cfg.show_ping_bar || st.popup_open, &cfg.ping_host);
    unsafe {
        let _ = KillTimer(st.hwnd, TIMER_TELEMETRY);
        SetTimer(st.hwnd, TIMER_TELEMETRY, cfg.refresh_ms, None);
    }
    refresh_bar(st);
    if st.popup_open {
        refresh_popup(st);
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let st_ptr = GLOBAL_STATE;
    if !st_ptr.is_null() {
        let st = &mut *st_ptr;
        if msg == st.taskbar_created_msg && st.taskbar_created_msg != 0 {
            // Windows Explorer restarted — re-register tray icon & re-dock!
            let show_tray = st.cfg.borrow().show_tray_icon;
            st.tray.remove();
            if show_tray {
                st.tray.add();
            }
            st.hidden_by_fs = false;
            refresh_bar(st);
            return LRESULT(0);
        }
    }

    match msg {
        WM_TIMER => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                if wparam.0 == TIMER_TELEMETRY {
                    if !st.paused {
                        let cfg = st.cfg.borrow().clone();
                        st.telemetry.update(&cfg, st.popup_open);
                        let (drx, dtx, dt) = st.telemetry.snapshot.last_net_delta;
                        if dt > 0.05 {
                            st.usage.borrow_mut().record_net_delta(drx, dtx, dt);
                        }
                    }
                    let elapsed = st.last_screen_tick.elapsed().as_secs();
                    if elapsed >= 1 {
                        st.last_screen_tick = std::time::Instant::now();
                        st.usage.borrow_mut().record_screen_sec(elapsed);
                    }
                    refresh_bar(st);
                    if st.popup_open {
                        refresh_popup(st);
                    }
                } else if wparam.0 == TIMER_INPUT {
                    // Lightweight zero-hook click edge detector (LMB=0x01, RMB=0x02, MMB=0x04)
                    for (idx, vk) in [0x01i32, 0x02, 0x04].iter().enumerate() {
                        let down = (GetAsyncKeyState(*vk) as u16 & 0x8000) != 0;
                        if down && !st.prev_btn_down[idx] {
                            st.usage.borrow_mut().record_click();
                        }
                        st.prev_btn_down[idx] = down;
                    }
                } else if wparam.0 == TIMER_WATCHDOG {
                    // Watchdog guards Z-order, fullscreen auto-hide, and taskbar moves
                    let cfg = st.cfg.borrow().clone();
                    if cfg.dock_mode == DockMode::Desktop {
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_BOTTOM,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                        );
                    } else if cfg.keep_topmost && !st.hidden_by_fs {
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                        );
                    }
                    // Dismiss popup when clicking elsewhere
                    if st.popup_open {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = pt;
                    }
                    refresh_bar(st);
                }
            }
            LRESULT(0)
        }
        WM_SETTINGS_CHANGED => {
            if !st_ptr.is_null() {
                reload_config_effects(&mut *st_ptr);
            }
            LRESULT(0)
        }
        WM_RESET_NET_REQ => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                st.telemetry.reset_net_session();
                refresh_bar(st);
                if st.popup_open {
                    refresh_popup(st);
                }
            }
            LRESULT(0)
        }
        WM_OPEN_NETMGR_REQ => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                open_network_manager(&mut st.net_mgr_hwnd, Rc::clone(&st.usage));
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED | WM_POWERBROADCAST => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                st.hidden_by_fs = false;
                refresh_bar(st);
                if st.popup_open {
                    refresh_popup(st);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                if st.dragging {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let dx = pt.x - st.drag_start_cursor.x;
                    let dy = pt.y - st.drag_start_cursor.y;
                    if dx.abs() > 3 || dy.abs() > 3 {
                        st.drag_moved = true;
                        let mut cfg = st.cfg.borrow_mut();
                        if !matches!(cfg.dock_mode, DockMode::Floating | DockMode::Desktop) {
                            cfg.dock_mode = DockMode::Floating;
                        }
                        cfg.floating_x = st.drag_start_win.x + dx;
                        cfg.floating_y = st.drag_start_win.y + dy;
                        drop(cfg);
                        refresh_bar(st);
                    }
                } else {
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                        st.tracking_mouse = true;
                    }
                    if !st.hovered {
                        st.hovered = true;
                        refresh_bar(st);
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                st.tracking_mouse = false;
                st.hovered = false;
                refresh_bar(st);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                let locked = st.cfg.borrow().lock_position;
                st.drag_moved = false;
                if !locked {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let mut wr = windows::Win32::Foundation::RECT::default();
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr);
                    st.dragging = true;
                    st.drag_start_cursor = pt;
                    st.drag_start_win = POINT {
                        x: wr.left,
                        y: wr.top,
                    };
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                let was_drag = st.drag_moved;
                if st.dragging {
                    st.dragging = false;
                    let _ = ReleaseCapture();
                    if was_drag {
                        let _ = st.cfg.borrow().save();
                    }
                }
                if !was_drag {
                    let act = st.cfg.borrow().left_click;
                    exec_click_action(st, act);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                let act = st.cfg.borrow().double_click;
                exec_click_action(st, act);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if !st_ptr.is_null() {
                let st = &*st_ptr;
                TrayIcon::show_context_menu(hwnd, &st.cfg.borrow(), st.paused);
            }
            LRESULT(0)
        }
        WM_TRAYICON => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                let evt = lparam.0 as u32;
                if evt == WM_RBUTTONUP {
                    TrayIcon::show_context_menu(hwnd, &st.cfg.borrow(), st.paused);
                } else if evt == WM_LBUTTONUP {
                    exec_click_action(st, ClickAction::Popup);
                } else if evt == WM_LBUTTONDBLCLK {
                    settings::open_or_focus(&mut st.settings_hwnd, st.hwnd, Rc::clone(&st.cfg));
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                match wparam.0 & 0xFFFF {
                    ID_TRAY_POPUP => exec_click_action(st, ClickAction::Popup),
                    ID_TRAY_NETMGR => {
                        open_network_manager(&mut st.net_mgr_hwnd, Rc::clone(&st.usage));
                    }
                    ID_TRAY_SETTINGS => {
                        settings::open_or_focus(&mut st.settings_hwnd, st.hwnd, Rc::clone(&st.cfg));
                    }
                    ID_TRAY_TASKMGR => launch_task_manager(hwnd),
                    ID_TRAY_LOCK => {
                        let mut cfg = st.cfg.borrow_mut();
                        cfg.lock_position = !cfg.lock_position;
                        let _ = cfg.save();
                    }
                    ID_TRAY_CLICKTHROUGH => {
                        let val = {
                            let mut cfg = st.cfg.borrow_mut();
                            cfg.click_through = !cfg.click_through;
                            let _ = cfg.save();
                            cfg.click_through
                        };
                        apply_click_through(st.hwnd, val);
                    }
                    ID_TRAY_AUTOSTART => {
                        let cur = autostart::is_enabled();
                        let _ = autostart::set_enabled(!cur);
                        let mut cfg = st.cfg.borrow_mut();
                        cfg.start_with_windows = !cur;
                        let _ = cfg.save();
                    }
                    ID_TRAY_RESET_NET => {
                        st.telemetry.reset_net_session();
                        if st.popup_open {
                            refresh_popup(st);
                        }
                    }
                    ID_TRAY_RESET_POS => {
                        {
                            let mut cfg = st.cfg.borrow_mut();
                            cfg.dock_mode = DockMode::AutoDockRight;
                            cfg.offset_x = 6;
                            cfg.offset_y = 0;
                            let _ = cfg.save();
                        }
                        refresh_bar(st);
                    }
                    ID_TRAY_PAUSE => {
                        st.paused = !st.paused;
                        refresh_bar(st);
                    }
                    ID_TRAY_EXIT => {
                        PostQuitMessage(0);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let st_ptr = GLOBAL_STATE;
    match msg {
        WM_MOUSEMOVE => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                let px = (lparam.0 & 0xFFFF) as i16 as i32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let hb = match popup_hit_test(px, py, st.popup_size.0, st.popup_size.1, st.last_dpi) {
                    PopupHit::TaskManager => 10,
                    PopupHit::Settings => 11,
                    PopupHit::NetManager => 12,
                    _ => -1,
                };
                if hb != st.popup_hover_btn {
                    st.popup_hover_btn = hb;
                    refresh_popup(st);
                }
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                if st.popup_hover_btn != -1 {
                    st.popup_hover_btn = -1;
                    refresh_popup(st);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                let px = (lparam.0 & 0xFFFF) as i16 as i32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                match popup_hit_test(px, py, st.popup_size.0, st.popup_size.1, st.last_dpi) {
                    PopupHit::Card(idx) => {
                        st.popup_selected_tab = idx;
                        refresh_popup(st);
                    }
                    PopupHit::TaskManager => {
                        st.popup_open = false;
                        refresh_popup(st);
                        launch_task_manager(st.hwnd);
                    }
                    PopupHit::NetManager => {
                        st.popup_open = false;
                        refresh_popup(st);
                        open_network_manager(&mut st.net_mgr_hwnd, Rc::clone(&st.usage));
                    }
                    PopupHit::Settings => {
                        st.popup_open = false;
                        refresh_popup(st);
                        settings::open_or_focus(&mut st.settings_hwnd, st.hwnd, Rc::clone(&st.cfg));
                    }
                    PopupHit::None => {}
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if !st_ptr.is_null() {
                let st = &mut *st_ptr;
                st.popup_open = false;
                refresh_popup(st);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    unsafe {
        // 1. Single-instance guard so Tmonitor can never duplicate
        let _mutex = CreateMutexW(None, true, w!("Global\\Tmonitor_SingleInstance_Mutex_v1"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }

        // 2. Per-Monitor V2 DPI Awareness for razor-sharp rendering on all monitors
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // 3. Load persistent config (atomic JSON + .bak fallback)
        let cfg = Rc::new(RefCell::new(AppConfig::load()));
        let refresh_ms = cfg.borrow().refresh_ms;
        let show_tray = cfg.borrow().show_tray_icon;
        let click_through = cfg.borrow().click_through;

        // 4. Register window classes
        let main_cls = w!("TmonitorBarWindow");
        let wc_main = WNDCLASSW {
            lpfnWndProc: Some(main_wnd_proc),
            lpszClassName: main_cls,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            style: windows::Win32::UI::WindowsAndMessaging::CS_DBLCLKS,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc_main);

        let pop_cls = w!("TmonitorPopupWindow");
        let wc_pop = WNDCLASSW {
            lpfnWndProc: Some(popup_wnd_proc),
            lpszClassName: pop_cls,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc_pop);

        let start_desktop = cfg.borrow().dock_mode == DockMode::Desktop;
        let ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
            | if start_desktop { Default::default() } else { WS_EX_TOPMOST }
            | if click_through { WS_EX_TRANSPARENT } else { Default::default() };

        let Ok(hwnd) = CreateWindowExW(
            ex_style,
            main_cls,
            w!("Tmonitor"),
            WS_POPUP,
            0,
            0,
            240,
            40,
            None,
            None,
            None,
            None,
        ) else {
            return;
        };

        let Ok(popup_hwnd) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            pop_cls,
            w!("Tmonitor Dashboard"),
            WS_POPUP,
            0,
            0,
            368,
            488,
            None,
            None,
            None,
            None,
        ) else {
            return;
        };

        let Ok(bar_surf) = LayeredSurface::new() else {
            return;
        };
        let Ok(popup_surf) = LayeredSurface::new() else {
            return;
        };

        let mut tray = TrayIcon::new(hwnd);
        if show_tray {
            tray.add();
        }

        let taskbar_created_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        let telemetry = Telemetry::new(&cfg.borrow());
        let usage = Rc::new(RefCell::new(UsageStore::load()));

        let state = Box::new(AppState {
            hwnd,
            popup_hwnd,
            settings_hwnd: HWND::default(),
            net_mgr_hwnd: HWND::default(),
            cfg,
            usage,
            telemetry,
            bar_surf,
            popup_surf,
            tray,
            taskbar_created_msg,
            hovered: false,
            tracking_mouse: false,
            dragging: false,
            drag_moved: false,
            drag_start_cursor: POINT::default(),
            drag_start_win: POINT::default(),
            popup_open: false,
            popup_hover_btn: -1,
            popup_selected_tab: 0,
            popup_size: (368, 488),
            paused: false,
            last_bar_size: (240, 40),
            last_dpi: taskbar::get_taskbar_dpi(),
            hidden_by_fs: false,
            prev_btn_down: [false; 3],
            last_screen_tick: std::time::Instant::now(),
        });

        GLOBAL_STATE = Box::into_raw(state);
        let st = &mut *GLOBAL_STATE;

        // Initial sample & render
        let cfg_clone = st.cfg.borrow().clone();
        st.telemetry.update(&cfg_clone, false);
        refresh_bar(st);

        // Start telemetry, watchdog & lightweight click-edge timers
        SetTimer(hwnd, TIMER_TELEMETRY, refresh_ms, None);
        SetTimer(hwnd, TIMER_WATCHDOG, 750, None);
        SetTimer(hwnd, TIMER_INPUT, 55, None);

        // Standard Win32 message loop
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Clean shutdown & flush daily stats/network usage
        let ptr = GLOBAL_STATE;
        GLOBAL_STATE = std::ptr::null_mut();
        if !ptr.is_null() {
            let st_box = Box::from_raw(ptr);
            st_box.usage.borrow().save();
        }
    }
}
