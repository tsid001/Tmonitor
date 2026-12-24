mod config;
mod gfx;
mod metrics;
mod renderer;
mod sim;
mod ui_windows;
mod usage_store;

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as RandrExt;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapExt;

use config::{AppConfig, DisplayStyle, DockMode, SensorGraphStyle, ThemePreset};
use gfx::{save_png, to_bgra, to_bgrx_over, Fonts};
use metrics::Telemetry;
use renderer::{
    dash_layout, menu_items, render_bar, render_dashboard, render_menu, DashCard,
};
use ui_windows::{
    enabled_sensor_keys, hit_test, render_netmgr, render_settings, HitBox, NetMgrUiState,
    SettingsUiState, UiAction, NM_H, NM_W, SET_H, SET_W,
};
use usage_store::UsageStore;

struct WinBuf {
    win: Window,
    gc: Gcontext,
    w: u16,
    h: u16,
    depth: u8,
    visible: bool,
}

struct Atoms {
    wm_protocols: Atom,
    wm_delete: Atom,
    wm_type: Atom,
    wm_type_dock: Atom,
    wm_type_popup: Atom,
    wm_type_normal: Atom,
    wm_state: Atom,
    wm_state_above: Atom,
    wm_state_below: Atom,
    wm_state_sticky: Atom,
    wm_state_skip_taskbar: Atom,
    motif_hints: Atom,
}

fn intern(conn: &RustConnection, name: &str) -> Atom {
    conn.intern_atom(false, name.as_bytes()).ok().and_then(|c| c.reply().ok()).map(|r| r.atom).unwrap_or(0)
}

impl Atoms {
    fn load(conn: &RustConnection) -> Self {
        Self {
            wm_protocols: intern(conn, "WM_PROTOCOLS"),
            wm_delete: intern(conn, "WM_DELETE_WINDOW"),
            wm_type: intern(conn, "_NET_WM_WINDOW_TYPE"),
            wm_type_dock: intern(conn, "_NET_WM_WINDOW_TYPE_DOCK"),
            wm_type_popup: intern(conn, "_NET_WM_WINDOW_TYPE_POPUP_MENU"),
            wm_type_normal: intern(conn, "_NET_WM_WINDOW_TYPE_NORMAL"),
            wm_state: intern(conn, "_NET_WM_STATE"),
            wm_state_above: intern(conn, "_NET_WM_STATE_ABOVE"),
            wm_state_below: intern(conn, "_NET_WM_STATE_BELOW"),
            wm_state_sticky: intern(conn, "_NET_WM_STATE_STICKY"),
            wm_state_skip_taskbar: intern(conn, "_NET_WM_STATE_SKIP_TASKBAR"),
            motif_hints: intern(conn, "_MOTIF_WM_HINTS"),
        }
    }
}

fn find_argb_visual(screen: &Screen) -> Option<(Visualid, u8)> {
    for d in &screen.allowed_depths {
        if d.depth == 32 {
            for v in &d.visuals {
                if v.class == VisualClass::TRUE_COLOR {
                    return Some((v.visual_id, 32));
                }
            }
        }
    }
    None
}

fn query_monitor_hz(conn: &RustConnection, root: Window) -> Option<f32> {
    let res = conn.randr_get_screen_resources_current(root).ok()?.reply().ok()?;
    for &crtc in &res.crtcs {
        if let Ok(cookie) = conn.randr_get_crtc_info(crtc, 0) {
            if let Ok(info) = cookie.reply() {
                if info.width > 0 && info.height > 0 && info.mode != 0 {
                    if let Some(m) = res.modes.iter().find(|m| m.id == info.mode) {
                        let denom = (m.htotal as f64) * (m.vtotal as f64);
                        if denom > 0.0 {
                            let hz = m.dot_clock as f64 / denom;
                            if hz > 10.0 && hz <= 1000.0 {
                                return Some(hz.round() as f32);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn create_xwin(
    conn: &RustConnection,
    screen: &Screen,
    x: i16,
    y: i16,
    w: u16,
    h: u16,
    argb: Option<(Visualid, u8)>,
    override_redirect: bool,
    atoms: &Atoms,
    title: &str,
) -> Result<WinBuf, Box<dyn std::error::Error>> {
    let win = conn.generate_id()?;
    let (visual, depth, colormap) = if let Some((vid, d)) = argb {
        let cmap = conn.generate_id()?;
        conn.create_colormap(ColormapAlloc::NONE, cmap, screen.root, vid)?;
        (vid, d, Some(cmap))
    } else {
        (screen.root_visual, screen.root_depth, None)
    };

    let mut aux = CreateWindowAux::new()
        .background_pixel(0)
        .border_pixel(0)
        .override_redirect(if override_redirect { 1 } else { 0 })
        .event_mask(
            EventMask::EXPOSURE
                | EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::POINTER_MOTION
                | EventMask::STRUCTURE_NOTIFY,
        );
    if let Some(cmap) = colormap {
        aux = aux.colormap(cmap);
    }

    conn.create_window(depth, win, screen.root, x, y, w.max(1), h.max(1), 0, WindowClass::INPUT_OUTPUT, visual, &aux)?;

    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;

    // Set title & WM_DELETE_WINDOW
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, title.as_bytes())?;
    conn.change_property32(PropMode::REPLACE, win, atoms.wm_protocols, AtomEnum::ATOM, &[atoms.wm_delete])?;

    Ok(WinBuf { win, gc, w, h, depth, visible: false })
}

fn set_borderless(conn: &RustConnection, atoms: &Atoms, win: Window) {
    // MWM_HINTS_DECORATIONS (flags=2, decorations=0)
    let hints: [u32; 5] = [2, 0, 0, 0, 0];
    let _ = conn.change_property32(PropMode::REPLACE, win, atoms.motif_hints, atoms.motif_hints, &hints);
}

fn apply_dock_hints(conn: &RustConnection, atoms: &Atoms, win: Window, mode: DockMode) {
    set_borderless(conn, atoms, win);
    match mode {
        DockMode::AutoDockRight | DockMode::AutoDockLeft => {
            let _ = conn.change_property32(PropMode::REPLACE, win, atoms.wm_type, AtomEnum::ATOM, &[atoms.wm_type_dock]);
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win,
                atoms.wm_state,
                AtomEnum::ATOM,
                &[atoms.wm_state_above, atoms.wm_state_sticky, atoms.wm_state_skip_taskbar],
            );
        }
        DockMode::Floating => {
            let _ = conn.change_property32(PropMode::REPLACE, win, atoms.wm_type, AtomEnum::ATOM, &[atoms.wm_type_normal]);
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win,
                atoms.wm_state,
                AtomEnum::ATOM,
                &[atoms.wm_state_above, atoms.wm_state_sticky, atoms.wm_state_skip_taskbar],
            );
        }
        DockMode::Desktop => {
            let _ = conn.change_property32(PropMode::REPLACE, win, atoms.wm_type, AtomEnum::ATOM, &[atoms.wm_type_normal]);
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win,
                atoms.wm_state,
                AtomEnum::ATOM,
                &[atoms.wm_state_below, atoms.wm_state_sticky, atoms.wm_state_skip_taskbar],
            );
        }
    }
}

fn blit_pixmap(conn: &RustConnection, wb: &mut WinBuf, pm: &Pixmap, fallback_bg: u32) {
    let pw = pm.width().min(u16::MAX as u32) as u16;
    let ph = pm.height().min(u16::MAX as u32) as u16;
    if pw != wb.w || ph != wb.h {
        let _ = conn.configure_window(wb.win, &ConfigureWindowAux::new().width(pw as u32).height(ph as u32));
        wb.w = pw;
        wb.h = ph;
    }
    let data = if wb.depth == 32 { to_bgra(pm) } else { to_bgrx_over(pm, fallback_bg) };
    // Send in horizontal strips so large windows never exceed X11 max_request_length
    let row_bytes = pw as usize * 4;
    let rows_per_chunk = (196_000 / row_bytes.max(1)).clamp(1, ph as usize);
    let mut y = 0usize;
    while y < ph as usize {
        let ch = (ph as usize - y).min(rows_per_chunk);
        let slice = &data[y * row_bytes..(y + ch) * row_bytes];
        let _ = conn.put_image(ImageFormat::Z_PIXMAP, wb.win, wb.gc, pw, ch as u16, 0, y as i16, 0, wb.depth, slice);
        y += ch;
    }
}

fn compute_bar_pos(screen: &Screen, cfg: &AppConfig, bw: u16, bh: u16) -> (i16, i16) {
    let sw = screen.width_in_pixels as i32;
    let sh = screen.height_in_pixels as i32;
    let margin_y = 48; // keep cleanly above bottom panel/taskbar
    match cfg.dock_mode {
        DockMode::AutoDockRight => (
            (sw - bw as i32 - 12 - cfg.offset_x).max(0) as i16,
            (sh - bh as i32 - margin_y + cfg.offset_y).max(0) as i16,
        ),
        DockMode::AutoDockLeft => (
            (12 + cfg.offset_x).max(0) as i16,
            (sh - bh as i32 - margin_y + cfg.offset_y).max(0) as i16,
        ),
        DockMode::Floating | DockMode::Desktop => (
            cfg.float_x.clamp(0, (sw - bw as i32).max(0)) as i16,
            cfg.float_y.clamp(0, (sh - bh as i32).max(0)) as i16,
        ),
    }
}

fn run_render_test(out_dir: &str) {
    let dir = PathBuf::from(out_dir);
    let _ = std::fs::create_dir_all(&dir);
    let fonts = Fonts::load();
    let mut cfg = AppConfig::default();
    let mut store = UsageStore::load();
    let mut tel = Telemetry::new(&cfg);

    // Check XRandR Hz if display is reachable
    if let Ok((conn, num)) = x11rb::connect(None) {
        let root = conn.setup().roots[num].root;
        if let Some(hz) = query_monitor_hz(&conn, root) {
            tel.set_monitor_hz(hz);
        }
    }

    // Collect several real telemetry ticks for realistic sparklines
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(220));
        tel.update(&cfg, true);
        let (drx, dtx, dt) = tel.snapshot.last_net_delta;
        if drx + dtx > 0 {
            store.record_net_delta(drx, dtx, dt, &tel.snapshot.active_net_apps);
        }
    }

    println!(
        "LINUX_TELEMETRY cpu={:.1}% ({}) ram={:.1}/{:.1}GB gpu_avail={} gpu='{}' util={:.0}% vram={:.1}/{:.1}G hz={:.0} cores={}",
        tel.snapshot.cpu_total,
        tel.snapshot.cpu_name,
        tel.snapshot.ram_used_gb,
        tel.snapshot.ram_total_gb,
        tel.snapshot.gpu_available,
        tel.snapshot.gpu_name,
        tel.snapshot.gpu_util,
        tel.snapshot.gpu_vram_used_gb,
        tel.snapshot.gpu_vram_total_gb,
        tel.snapshot.fps,
        tel.snapshot.cpu_cores.len()
    );

    // 1. Default Compact bar
    let bar = render_bar(&cfg, &tel.snapshot, &fonts, 42.0);
    let _ = save_png(&bar, &dir.join("linux_bar.png"));

    // 2. Sparkline style bar
    let mut cfg_sp = cfg.clone();
    cfg_sp.style = DisplayStyle::Sparkline;
    cfg_sp.show_fps = true;
    let bar_sp = render_bar(&cfg_sp, &tel.snapshot, &fonts, 42.0);
    let _ = save_png(&bar_sp, &dir.join("linux_bar_sparkline.png"));

    // 3. Dashboard popup
    let dash = render_dashboard(&cfg, &tel.snapshot, &store, &fonts, DashCard::Cpu);
    let _ = save_png(&dash, &dir.join("linux_dashboard.png"));

    // 4. Settings tabs
    let mut st_ui = SettingsUiState::default();
    st_ui.active_tab = 1;
    let (pm_m, _) = render_settings(&cfg, &st_ui, &fonts);
    let _ = save_png(&pm_m, &dir.join("linux_settings_meters.png"));

    st_ui.active_tab = 2;
    let (pm_sc, _) = render_settings(&cfg, &st_ui, &fonts);
    let _ = save_png(&pm_sc, &dir.join("linux_settings_sensor.png"));

    st_ui.active_tab = 4;
    let (pm_c, _) = render_settings(&cfg, &st_ui, &fonts);
    let _ = save_png(&pm_c, &dir.join("linux_settings_colors.png"));

    // 5. Network Manager (live recorded data or seed preview only if empty? NO — always real!)
    let mut nm_ui = NetMgrUiState::default();
    let (pm_ng, _) = render_netmgr(&store, &nm_ui, &fonts);
    let _ = save_png(&pm_ng, &dir.join("linux_netmgr_graphs.png"));
    nm_ui.active_tab = 1;
    let (pm_np, _) = render_netmgr(&store, &nm_ui, &fonts);
    let _ = save_png(&pm_np, &dir.join("linux_netmgr_pie.png"));

    // Also test a theme switch render (Tokyo Night)
    cfg.theme = ThemePreset::TokyoNight;
    let bar_tn = render_bar(&cfg, &tel.snapshot, &fonts, 42.0);
    let _ = save_png(&bar_tn, &dir.join("linux_bar_tokyonight.png"));

    println!("RENDER_TEST_OK -> {}", dir.display());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--render-test" {
        run_render_test(&args[2]);
        return;
    }
    if args.iter().any(|a| a == "--web") {
        let port: u16 = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(8787);
        sim::run_web_simulator(port);
        return;
    }
    if args.iter().any(|a| a == "--sim") {
        let shot = args.iter().position(|a| a == "--shot").and_then(|i| args.get(i + 1)).map(|s| s.as_str());
        sim::run_simulator(shot);
        return;
    }

    let open_dashboard_arg = args.iter().any(|a| a == "--dashboard");
    let open_settings_arg = args.iter().any(|a| a == "--settings");
    let open_netmgr_arg = args.iter().any(|a| a == "--netmgr");

    let (conn, screen_num) = match x11rb::connect(None) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Tmonitor: failed to connect to X11 display: {e}");
            std::process::exit(1);
        }
    };
    let screen = conn.setup().roots[screen_num].clone();
    let atoms = Atoms::load(&conn);
    let argb = find_argb_visual(&screen);
    let fonts = Fonts::load();

    let mut cfg = AppConfig::load();
    let mut store = UsageStore::load();
    let mut tel = Telemetry::new(&cfg);
    if let Some(hz) = query_monitor_hz(&conn, screen.root) {
        tel.set_monitor_hz(hz);
    }
    tel.update(&cfg, true);

    let bar_h = 42.0;
    let init_bar = render_bar(&cfg, &tel.snapshot, &fonts, bar_h);
    let (bx, by) = compute_bar_pos(&screen, &cfg, init_bar.width() as u16, init_bar.height() as u16);

    let mut bar_win = create_xwin(&conn, &screen, bx, by, init_bar.width() as u16, init_bar.height() as u16, argb, false, &atoms, "Tmonitor").expect("bar win");
    apply_dock_hints(&conn, &atoms, bar_win.win, cfg.dock_mode);
    let _ = conn.map_window(bar_win.win);
    bar_win.visible = true;
    blit_pixmap(&conn, &mut bar_win, &init_bar, cfg.effective_colors().background);

    let dl = dash_layout();
    let mut dash_win = create_xwin(&conn, &screen, bx, (by - dl.h as i16 - 8).max(20), dl.w as u16, dl.h as u16, argb, true, &atoms, "Tmonitor Dashboard").expect("dash win");
    let mut menu_win = create_xwin(&conn, &screen, bx, by, 212, 236, argb, true, &atoms, "Tmonitor Menu").expect("menu win");
    let _ = conn.change_property32(PropMode::REPLACE, menu_win.win, atoms.wm_type, AtomEnum::ATOM, &[atoms.wm_type_popup]);

    let mut set_win = create_xwin(&conn, &screen, 160, 120, SET_W as u16, SET_H as u16, None, false, &atoms, "Tmonitor — Settings").expect("settings win");
    let mut nm_win = create_xwin(&conn, &screen, 200, 100, NM_W as u16, NM_H as u16, None, false, &atoms, "Tmonitor — Network Usage Manager").expect("netmgr win");

    let mut dash_card = DashCard::Cpu;
    let mut paused = false;
    let mut menu_hover: Option<usize> = None;
    let mut set_ui = SettingsUiState::default();
    let mut nm_ui = NetMgrUiState::default();
    let mut set_hits: Vec<HitBox> = Vec::new();
    let mut nm_hits: Vec<HitBox> = Vec::new();

    let mut dragging = false;
    let mut drag_start_root = (0i16, 0i16);
    let mut drag_start_win = (bx, by);
    let mut drag_moved = false;
    let mut cur_bar_pos = (bx, by);

    let mut last_tick = Instant::now();
    let mut last_hz_check = Instant::now();
    let mut last_screen_tick = Instant::now();

    if open_dashboard_arg {
        let px = cur_bar_pos.0.min((screen.width_in_pixels as i16 - dl.w as i16 - 8).max(8));
        let py = (cur_bar_pos.1 - dl.h as i16 - 8).max(16);
        let _ = conn.configure_window(dash_win.win, &ConfigureWindowAux::new().x(px as i32).y(py as i32));
        let _ = conn.map_window(dash_win.win);
        dash_win.visible = true;
        let dpm = render_dashboard(&cfg, &tel.snapshot, &store, &fonts, dash_card);
        blit_pixmap(&conn, &mut dash_win, &dpm, cfg.effective_colors().background);
    }
    if open_settings_arg {
        let _ = conn.map_window(set_win.win);
        set_win.visible = true;
        let (pm, h) = render_settings(&cfg, &set_ui, &fonts);
        set_hits = h;
        blit_pixmap(&conn, &mut set_win, &pm, 0xFFFFFF);
    }
    if open_netmgr_arg {
        let _ = conn.map_window(nm_win.win);
        nm_win.visible = true;
        let (pm, h) = render_netmgr(&store, &nm_ui, &fonts);
        nm_hits = h;
        blit_pixmap(&conn, &mut nm_win, &pm, 0xFFFFFF);
    }
    let _ = conn.flush();

    let redraw_all = |conn: &RustConnection,
                          cfg: &AppConfig,
                          tel: &Telemetry,
                          store: &UsageStore,
                          bar_win: &mut WinBuf,
                          dash_win: &mut WinBuf,
                          menu_win: &mut WinBuf,
                          set_win: &mut WinBuf,
                          nm_win: &mut WinBuf,
                          dash_card: DashCard,
                          paused: bool,
                          menu_hover: Option<usize>,
                          set_ui: &SettingsUiState,
                          nm_ui: &NetMgrUiState,
                          set_hits: &mut Vec<HitBox>,
                          nm_hits: &mut Vec<HitBox>| {
        let pal = cfg.effective_colors();
        let bpm = render_bar(cfg, &tel.snapshot, &fonts, bar_h);
        blit_pixmap(conn, bar_win, &bpm, pal.background);
        if dash_win.visible {
            let dpm = render_dashboard(cfg, &tel.snapshot, store, &fonts, dash_card);
            blit_pixmap(conn, dash_win, &dpm, pal.background);
        }
        if menu_win.visible {
            let mpm = render_menu(cfg, &fonts, paused, menu_hover);
            blit_pixmap(conn, menu_win, &mpm, pal.background);
        }
        if set_win.visible {
            let (spm, h) = render_settings(cfg, set_ui, &fonts);
            *set_hits = h;
            blit_pixmap(conn, set_win, &spm, 0xFFFFFF);
        }
        if nm_win.visible {
            let (npm, h) = render_netmgr(store, nm_ui, &fonts);
            *nm_hits = h;
            blit_pixmap(conn, nm_win, &npm, 0xFFFFFF);
        }
        let _ = conn.flush();
    };

    'mainloop: loop {
        while let Ok(Some(ev)) = conn.poll_for_event() {
            match ev {
                Event::ClientMessage(cm) => {
                    if cm.data.as_data32()[0] == atoms.wm_delete {
                        if cm.window == set_win.win {
                            let _ = conn.unmap_window(set_win.win);
                            set_win.visible = false;
                        } else if cm.window == nm_win.win {
                            let _ = conn.unmap_window(nm_win.win);
                            nm_win.visible = false;
                        } else {
                            break 'mainloop;
                        }
                        let _ = conn.flush();
                    }
                }
                Event::Expose(ex) => {
                    let pal = cfg.effective_colors();
                    if ex.window == bar_win.win {
                        let bpm = render_bar(&cfg, &tel.snapshot, &fonts, bar_h);
                        blit_pixmap(&conn, &mut bar_win, &bpm, pal.background);
                    } else if ex.window == dash_win.win && dash_win.visible {
                        let dpm = render_dashboard(&cfg, &tel.snapshot, &store, &fonts, dash_card);
                        blit_pixmap(&conn, &mut dash_win, &dpm, pal.background);
                    } else if ex.window == menu_win.win && menu_win.visible {
                        let mpm = render_menu(&cfg, &fonts, paused, menu_hover);
                        blit_pixmap(&conn, &mut menu_win, &mpm, pal.background);
                    } else if ex.window == set_win.win && set_win.visible {
                        let (spm, h) = render_settings(&cfg, &set_ui, &fonts);
                        set_hits = h;
                        blit_pixmap(&conn, &mut set_win, &spm, 0xFFFFFF);
                    } else if ex.window == nm_win.win && nm_win.visible {
                        let (npm, h) = render_netmgr(&store, &nm_ui, &fonts);
                        nm_hits = h;
                        blit_pixmap(&conn, &mut nm_win, &npm, 0xFFFFFF);
                    }
                    let _ = conn.flush();
                }
                Event::ButtonPress(bp) => {
                    store.record_click();
                    if bp.event == bar_win.win {
                        if bp.detail == 1 {
                            if menu_win.visible {
                                let _ = conn.unmap_window(menu_win.win);
                                menu_win.visible = false;
                            }
                            if !cfg.lock_position {
                                dragging = true;
                                drag_moved = false;
                                drag_start_root = (bp.root_x, bp.root_y);
                                drag_start_win = cur_bar_pos;
                            }
                        } else if bp.detail == 3 {
                            let mh = 236i16;
                            let mx = bp.root_x.min((screen.width_in_pixels as i16 - 220).max(4));
                            let my = if bp.root_y - mh > 8 { bp.root_y - mh } else { bp.root_y };
                            let _ = conn.configure_window(menu_win.win, &ConfigureWindowAux::new().x(mx as i32).y(my as i32).stack_mode(StackMode::ABOVE));
                            let _ = conn.map_window(menu_win.win);
                            menu_win.visible = true;
                            menu_hover = None;
                            let mpm = render_menu(&cfg, &fonts, paused, menu_hover);
                            blit_pixmap(&conn, &mut menu_win, &mpm, cfg.effective_colors().background);
                            let _ = conn.flush();
                        }
                    } else if bp.event == menu_win.win && bp.detail == 1 {
                        let items = menu_items(&cfg, paused);
                        let idx = ((bp.event_y as f32 - 6.0) / 28.0).floor() as i32;
                        let _ = conn.unmap_window(menu_win.win);
                        menu_win.visible = false;
                        if idx >= 0 && (idx as usize) < items.len() {
                            match idx {
                                0 => {
                                    dash_win.visible = !dash_win.visible;
                                    if dash_win.visible {
                                        let px = cur_bar_pos.0.min((screen.width_in_pixels as i16 - dl.w as i16 - 8).max(8));
                                        let py = (cur_bar_pos.1 - dl.h as i16 - 8).max(16);
                                        let _ = conn.configure_window(dash_win.win, &ConfigureWindowAux::new().x(px as i32).y(py as i32).stack_mode(StackMode::ABOVE));
                                        let _ = conn.map_window(dash_win.win);
                                    } else { let _ = conn.unmap_window(dash_win.win); }
                                }
                                1 => { let _ = conn.map_window(nm_win.win); nm_win.visible = true; }
                                2 => { let _ = conn.map_window(set_win.win); set_win.visible = true; }
                                3 => { launch_system_monitor(); }
                                4 => { cfg.lock_position = !cfg.lock_position; let _ = cfg.save(); }
                                5 => { paused = !paused; }
                                6 => { tel.reset_net_session(); }
                                7 => break 'mainloop,
                                _ => {}
                            }
                        }
                        redraw_all(&conn, &cfg, &tel, &store, &mut bar_win, &mut dash_win, &mut menu_win, &mut set_win, &mut nm_win, dash_card, paused, menu_hover, &set_ui, &nm_ui, &mut set_hits, &mut nm_hits);
                    } else if bp.event == dash_win.win && bp.detail == 1 {
                        let (px, py) = (bp.event_x as f32, bp.event_y as f32);
                        let in_r = |r: (f32, f32, f32, f32)| px >= r.0 && px <= r.0 + r.2 && py >= r.1 && py <= r.1 + r.3;
                        if in_r(dl.card_cpu) { dash_card = DashCard::Cpu; }
                        else if in_r(dl.card_ram) { dash_card = DashCard::Ram; }
                        else if in_r(dl.card_gpu) { dash_card = DashCard::Gpu; }
                        else if in_r(dl.card_net) { dash_card = DashCard::Net; }
                        else if in_r(dl.btn_sysmon) { launch_system_monitor(); }
                        else if in_r(dl.btn_netmgr) { let _ = conn.map_window(nm_win.win); nm_win.visible = true; }
                        else if in_r(dl.btn_settings) { let _ = conn.map_window(set_win.win); set_win.visible = true; }
                        redraw_all(&conn, &cfg, &tel, &store, &mut bar_win, &mut dash_win, &mut menu_win, &mut set_win, &mut nm_win, dash_card, paused, menu_hover, &set_ui, &nm_ui, &mut set_hits, &mut nm_hits);
                    } else if bp.event == set_win.win && bp.detail == 1 {
                        if let Some(act) = hit_test(&set_hits, bp.event_x as f32, bp.event_y as f32) {
                            handle_set_action(&act, &mut cfg, &mut set_ui, &mut tel, &conn, &screen, &atoms, &mut bar_win, &mut cur_bar_pos, &mut set_win, &mut nm_win);
                            redraw_all(&conn, &cfg, &tel, &store, &mut bar_win, &mut dash_win, &mut menu_win, &mut set_win, &mut nm_win, dash_card, paused, menu_hover, &set_ui, &nm_ui, &mut set_hits, &mut nm_hits);
                        }
                    } else if bp.event == nm_win.win && bp.detail == 1 {
                        if let Some(act) = hit_test(&nm_hits, bp.event_x as f32, bp.event_y as f32) {
                            handle_nm_action(&act, &mut store, &mut nm_ui);
                            redraw_all(&conn, &cfg, &tel, &store, &mut bar_win, &mut dash_win, &mut menu_win, &mut set_win, &mut nm_win, dash_card, paused, menu_hover, &set_ui, &nm_ui, &mut set_hits, &mut nm_hits);
                        }
                    }
                }
                Event::MotionNotify(mn) => {
                    if dragging && mn.event == bar_win.win {
                        let dx = mn.root_x - drag_start_root.0;
                        let dy = mn.root_y - drag_start_root.1;
                        if dx.abs() > 3 || dy.abs() > 3 { drag_moved = true; }
                        if drag_moved {
                            let nx = (drag_start_win.0 + dx).max(0);
                            let ny = (drag_start_win.1 + dy).max(0);
                            cur_bar_pos = (nx, ny);
                            let _ = conn.configure_window(bar_win.win, &ConfigureWindowAux::new().x(nx as i32).y(ny as i32));
                            let _ = conn.flush();
                        }
                    } else if mn.event == menu_win.win && menu_win.visible {
                        let idx = ((mn.event_y as f32 - 6.0) / 28.0).floor() as i32;
                        let nh = if idx >= 0 { Some(idx as usize) } else { None };
                        if nh != menu_hover {
                            menu_hover = nh;
                            let mpm = render_menu(&cfg, &fonts, paused, menu_hover);
                            blit_pixmap(&conn, &mut menu_win, &mpm, cfg.effective_colors().background);
                            let _ = conn.flush();
                        }
                    }
                }
                Event::ButtonRelease(br) => {
                    if br.event == bar_win.win && br.detail == 1 {
                        if drag_moved {
                            if cfg.dock_mode != DockMode::Desktop {
                                cfg.dock_mode = DockMode::Floating;
                            }
                            cfg.float_x = cur_bar_pos.0 as i32;
                            cfg.float_y = cur_bar_pos.1 as i32;
                            let _ = cfg.save();
                        } else if !menu_win.visible {
                            dash_win.visible = !dash_win.visible;
                            if dash_win.visible {
                                let px = cur_bar_pos.0.min((screen.width_in_pixels as i16 - dl.w as i16 - 8).max(8));
                                let py = (cur_bar_pos.1 - dl.h as i16 - 8).max(16);
                                let _ = conn.configure_window(dash_win.win, &ConfigureWindowAux::new().x(px as i32).y(py as i32).stack_mode(StackMode::ABOVE));
                                let _ = conn.map_window(dash_win.win);
                                let dpm = render_dashboard(&cfg, &tel.snapshot, &store, &fonts, dash_card);
                                blit_pixmap(&conn, &mut dash_win, &dpm, cfg.effective_colors().background);
                            } else {
                                let _ = conn.unmap_window(dash_win.win);
                            }
                            let _ = conn.flush();
                        }
                        dragging = false;
                        drag_moved = false;
                    }
                }
                _ => {}
            }
        }

        if !paused && last_tick.elapsed() >= Duration::from_millis(cfg.refresh_ms.max(250)) {
            if last_hz_check.elapsed() >= Duration::from_secs(5) {
                if let Some(hz) = query_monitor_hz(&conn, screen.root) {
                    tel.set_monitor_hz(hz);
                }
                last_hz_check = Instant::now();
            }
            tel.update(&cfg, dash_win.visible);
            let (drx, dtx, dt) = tel.snapshot.last_net_delta;
            if drx + dtx > 0 {
                store.record_net_delta(drx, dtx, dt, &tel.snapshot.active_net_apps);
            }
            if last_screen_tick.elapsed() >= Duration::from_secs(1) {
                store.record_screen_secs(last_screen_tick.elapsed().as_secs());
                last_screen_tick = Instant::now();
            }
            store.maybe_save();
            redraw_all(&conn, &cfg, &tel, &store, &mut bar_win, &mut dash_win, &mut menu_win, &mut set_win, &mut nm_win, dash_card, paused, menu_hover, &set_ui, &nm_ui, &mut set_hits, &mut nm_hits);
            last_tick = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(24));
    }

    let _ = cfg.save();
    store.save();
}

fn handle_set_action(
    act: &UiAction,
    cfg: &mut AppConfig,
    st: &mut SettingsUiState,
    tel: &mut Telemetry,
    conn: &RustConnection,
    screen: &Screen,
    atoms: &Atoms,
    bar_win: &mut WinBuf,
    cur_bar_pos: &mut (i16, i16),
    set_win: &mut WinBuf,
    nm_win: &mut WinBuf,
) {
    match act {
        UiAction::SetTab(t) => st.active_tab = *t,
        UiAction::ToggleField("lock_position") => cfg.lock_position = !cfg.lock_position,
        UiAction::ToggleField("static_width") => cfg.static_width = !cfg.static_width,
        UiAction::ToggleField("popup_match_theme") => cfg.popup_match_theme = !cfg.popup_match_theme,
        UiAction::ToggleField("show_click_count") => cfg.show_click_count = !cfg.show_click_count,
        UiAction::ToggleField("show_screen_time") => cfg.show_screen_time = !cfg.show_screen_time,
        UiAction::ToggleField("temp_fahrenheit") => cfg.temp_fahrenheit = !cfg.temp_fahrenheit,
        UiAction::ToggleField("decimals") => cfg.decimals = if cfg.decimals == 0 { 1 } else { 0 },
        UiAction::ToggleField("show_cpu_temp_inline") => cfg.show_cpu_temp_inline = !cfg.show_cpu_temp_inline,
        UiAction::ToggleField("battery_use_icon") => cfg.battery_use_icon = !cfg.battery_use_icon,
        UiAction::ToggleField("font_bold") => cfg.font_bold = !cfg.font_bold,
        UiAction::ToggleField("show_separators") => cfg.show_separators = !cfg.show_separators,
        UiAction::ToggleField("show_accent_dots") => cfg.show_accent_dots = !cfg.show_accent_dots,
        UiAction::ToggleField("graph_show_frame") => cfg.graph_show_frame = !cfg.graph_show_frame,
        UiAction::ToggleField("threshold_coloring") => cfg.threshold_coloring = !cfg.threshold_coloring,
        UiAction::ToggleField(k) => cfg.toggle_meter(k),
        UiAction::CycleDock => {
            let all = DockMode::all();
            let i = all.iter().position(|&m| m == cfg.dock_mode).unwrap_or(0);
            cfg.dock_mode = all[(i + 1) % all.len()];
            apply_dock_hints(conn, atoms, bar_win.win, cfg.dock_mode);
            let (nx, ny) = compute_bar_pos(screen, cfg, bar_win.w, bar_win.h);
            *cur_bar_pos = (nx, ny);
            let _ = conn.configure_window(bar_win.win, &ConfigureWindowAux::new().x(nx as i32).y(ny as i32));
        }
        UiAction::CycleRefresh => {
            cfg.refresh_ms = match cfg.refresh_ms { 0..=300 => 500, 301..=750 => 1000, 751..=1500 => 2000, _ => 250 };
        }
        UiAction::CycleSmooth => {
            cfg.smoothing = if cfg.smoothing < 0.05 { 0.25 } else if cfg.smoothing < 0.3 { 0.45 } else if cfg.smoothing < 0.55 { 0.65 } else { 0.0 };
        }
        UiAction::CycleStyle => {
            let all = DisplayStyle::all();
            let i = all.iter().position(|&s| s == cfg.style).unwrap_or(0);
            cfg.style = all[(i + 1) % all.len()];
        }
        UiAction::CycleTheme => {
            let all = ThemePreset::all();
            let i = all.iter().position(|&t| t == cfg.theme).unwrap_or(0);
            cfg.theme = all[(i + 1) % all.len()];
        }
        UiAction::CycleRamFmt => {
            let all = config::RamFormat::all();
            let i = all.iter().position(|&r| r == cfg.ram_format).unwrap_or(0);
            cfg.ram_format = all[(i + 1) % all.len()];
        }
        UiAction::CycleGpuFmt => {
            let all = config::GpuFormat::all();
            let i = all.iter().position(|&g| g == cfg.gpu_format).unwrap_or(0);
            cfg.gpu_format = all[(i + 1) % all.len()];
        }
        UiAction::CycleNetUnit => {
            let all = config::NetUnit::all();
            let i = all.iter().position(|&n| n == cfg.net_unit).unwrap_or(0);
            cfg.net_unit = all[(i + 1) % all.len()];
        }
        UiAction::OrderSelect(i) => st.order_sel = *i,
        UiAction::OrderUp | UiAction::OrderDown => {
            let enabled: Vec<usize> = cfg.meter_serial.iter().enumerate().filter(|(_, k)| cfg.is_meter_enabled(k)).map(|(i, _)| i).collect();
            if st.order_sel < enabled.len() {
                let target = if matches!(act, UiAction::OrderUp) { st.order_sel.saturating_sub(1) } else { (st.order_sel + 1).min(enabled.len() - 1) };
                if target != st.order_sel {
                    cfg.meter_serial.swap(enabled[st.order_sel], enabled[target]);
                    st.order_sel = target;
                }
            }
        }
        UiAction::ScPickPrev => {
            let len = enabled_sensor_keys(cfg).len().max(1);
            st.sc_idx = (st.sc_idx + len - 1) % len;
        }
        UiAction::ScPickNext => {
            let len = enabled_sensor_keys(cfg).len().max(1);
            st.sc_idx = (st.sc_idx + 1) % len;
        }
        UiAction::ScToggleGraph => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((k, _)) = enabled.get(st.sc_idx.min(enabled.len().saturating_sub(1))) {
                let e = cfg.sensor_profiles.entry((*k).to_string()).or_default();
                e.graph_enabled = !e.graph_enabled;
            }
        }
        UiAction::ScToggleLabel => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((k, _)) = enabled.get(st.sc_idx.min(enabled.len().saturating_sub(1))) {
                let e = cfg.sensor_profiles.entry((*k).to_string()).or_default();
                e.show_label = !e.show_label;
            }
        }
        UiAction::ScCycleGStyle => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((k, _)) = enabled.get(st.sc_idx.min(enabled.len().saturating_sub(1))) {
                let e = cfg.sensor_profiles.entry((*k).to_string()).or_default();
                let all = SensorGraphStyle::all();
                let i = all.iter().position(|&s| s == e.graph_style).unwrap_or(0);
                e.graph_style = all[(i + 1) % all.len()];
            }
        }
        UiAction::ScCycleHistVar => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((k, _)) = enabled.get(st.sc_idx.min(enabled.len().saturating_sub(1))) {
                let e = cfg.sensor_profiles.entry((*k).to_string()).or_default();
                let all = config::HistogramVariant::all();
                let i = all.iter().position(|&v| v == e.hist_variant).unwrap_or(0);
                e.hist_variant = all[(i + 1) % all.len()];
            }
        }
        UiAction::MasterAlphaSet(v) => cfg.master_alpha = *v,
        UiAction::BgAlphaSet(v) => {
            let mut eff = cfg.effective_colors();
            eff.bg_alpha = *v;
            cfg.colors = eff;
            cfg.theme = ThemePreset::Custom;
        }
        UiAction::ResetDefaults => *cfg = AppConfig::default(),
        UiAction::ResetNet => tel.reset_net_session(),
        UiAction::OpenNetMgr => {
            let _ = conn.map_window(nm_win.win);
            nm_win.visible = true;
        }
        UiAction::Close => {
            let _ = conn.unmap_window(set_win.win);
            set_win.visible = false;
        }
        _ => {}
    }
    cfg.sanitize();
    let _ = cfg.save();
}

fn handle_nm_action(act: &UiAction, store: &mut UsageStore, st: &mut NetMgrUiState) {
    match act {
        UiAction::NmTab(t) => st.active_tab = *t,
        UiAction::NmGran(g) => st.gran = *g,
        UiAction::NmAppCycle => {
            let len = store.all_recorded_apps().len() + 1;
            st.app_idx = (st.app_idx + 1) % len;
        }
        UiAction::NmPieRange(r) => st.pie_range = *r,
        UiAction::NmRefresh => st.status_msg.clear(),
        UiAction::NmExportCsv => {
            st.status_msg = match store.export_csv() {
                Ok(p) => format!("Exported CSV: {}", p.display()),
                Err(e) => format!("Export failed: {e}"),
            };
        }
        UiAction::NmClear => {
            store.clear_all();
            st.app_idx = 0;
            st.status_msg = "Usage history cleared.".into();
        }
        _ => {}
    }
}

fn launch_system_monitor() {
    for cmd in ["gnome-system-monitor", "plasma-systemmonitor", "ksysguard", "xfce4-taskmanager", "x-terminal-emulator"] {
        if Command::new(cmd).spawn().is_ok() {
            return;
        }
    }
}
