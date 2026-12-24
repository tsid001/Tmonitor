use std::time::{Duration, Instant};

use tiny_skia::{Color, Pixmap};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapExt;

use crate::config::{AppConfig, DisplayStyle, DockMode, SensorGraphStyle, ThemePreset};
use crate::gfx::{
    draw_text, draw_text_right, fill_circle, fill_rect, fill_round_rect, measure_text, rgba,
    save_png, stroke_round_rect, to_bgrx_over, Fonts,
};
use crate::metrics::Telemetry;
use crate::renderer::{dash_layout, menu_items, render_bar, render_dashboard, render_menu, DashCard};
use crate::ui_windows::{
    enabled_sensor_keys, hit_test, render_netmgr, render_settings, HitBox, NetMgrUiState,
    SettingsUiState, UiAction, NM_H, NM_W, SET_H, SET_W,
};
use crate::usage_store::{today_ymd_hour, UsageStore};

const SIM_W: u32 = 1280;
const SIM_H: u32 = 760;
const TOP_BAR_H: f32 = 28.0;
const PANEL_H: f32 = 48.0;

#[inline]
fn blit_at(dst: &mut Pixmap, src: &Pixmap, dx: i32, dy: i32) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    let ddata = dst.data_mut();
    let sdata = src.data();

    for sy in 0..sh {
        let ty = dy + sy;
        if ty < 0 || ty >= dh { continue; }
        for sx in 0..sw {
            let tx = dx + sx;
            if tx < 0 || tx >= dw { continue; }
            let si = ((sy * sw + sx) * 4) as usize;
            let sa = sdata[si + 3] as f32 / 255.0;
            if sa <= 0.002 { continue; }
            let di = ((ty * dw + tx) * 4) as usize;
            if sa >= 0.998 {
                ddata[di..di + 4].copy_from_slice(&sdata[si..si + 4]);
            } else {
                let inv = 1.0 - sa;
                ddata[di] = (sdata[si] as f32 + ddata[di] as f32 * inv).clamp(0.0, 255.0) as u8;
                ddata[di + 1] = (sdata[si + 1] as f32 + ddata[di + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
                ddata[di + 2] = (sdata[si + 2] as f32 + ddata[di + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
                ddata[di + 3] = 255;
            }
        }
    }
}

fn draw_wallpaper(pm: &mut Pixmap) {
    let w = pm.width() as usize;
    let h = pm.height() as usize;
    let data = pm.data_mut();
    for y in 0..h {
        let ty = y as f32 / h as f32;
        for x in 0..w {
            let tx = x as f32 / w as f32;
            // Deep obsidian-slate gradient with subtle dual glow (Ubuntu/modern Linux feel)
            let d1 = ((tx - 0.18).powi(2) + (ty - 0.18).powi(2)).sqrt();
            let d2 = ((tx - 0.84).powi(2) + (ty - 0.72).powi(2)).sqrt();
            let g1 = (1.0 - d1 * 1.35).clamp(0.0, 1.0).powi(2);
            let g2 = (1.0 - d2 * 1.25).clamp(0.0, 1.0).powi(2);
            let r = (14.0 + 18.0 * ty + 28.0 * g2 + 8.0 * g1).clamp(0.0, 255.0) as u8;
            let g = (19.0 + 22.0 * ty + 14.0 * g2 + 34.0 * g1).clamp(0.0, 255.0) as u8;
            let b = (30.0 + 34.0 * ty + 56.0 * g2 + 64.0 * g1).clamp(0.0, 255.0) as u8;
            let i = (y * w + x) * 4;
            data[i] = r;
            data[i + 1] = g;
            data[i + 2] = b;
            data[i + 3] = 255;
        }
    }
}

fn draw_window_frame(pm: &mut Pixmap, fonts: &Fonts, x: f32, y: f32, w: f32, h: f32, title: &str, dark: bool) -> (f32, f32, f32, f32) {
    // Soft shadow
    fill_round_rect(pm, x - 4.0, y + 6.0, w + 8.0, h + 4.0, 12.0, Color::from_rgba8(0, 0, 0, 75));
    // Body + header
    let body = if dark { 0x161B24 } else { 0xFFFFFF };
    let hdr = if dark { 0x1D2330 } else { 0xF1F3F7 };
    let brd = if dark { 0x334155 } else { 0xCBD5E1 };
    let title_col = if dark { 0xE2E8F0 } else { 0x1E293B };
    fill_round_rect(pm, x, y, w, h, 10.0, rgba(body, 248));
    fill_round_rect(pm, x, y, w, 30.0, 10.0, rgba(hdr, 255));
    fill_rect(pm, x, y + 20.0, w, 10.0, rgba(hdr, 255));
    stroke_round_rect(pm, x, y, w, h, 10.0, 1.0, rgba(brd, 255));
    draw_text(pm, &fonts.bold, 11.5, x + 14.0, y + 8.0, title, title_col, 255);
    // Close dot (red)
    let cx = x + w - 18.0;
    let cy = y + 15.0;
    fill_circle(pm, cx, cy, 6.5, rgba(0xEF4444, 235));
    (cx - 10.0, cy - 10.0, 20.0, 20.0)
}

fn bar_pos_in_sim(cfg: &AppConfig, bw: i32, bh: i32, float_pos: (i32, i32)) -> (i32, i32) {
    let py = SIM_H as i32 - PANEL_H as i32 + (PANEL_H as i32 - bh) / 2;
    match cfg.dock_mode {
        DockMode::AutoDockRight => (SIM_W as i32 - bw - 140 - cfg.offset_x.clamp(-60, 400), py),
        DockMode::AutoDockLeft => (12 + cfg.offset_x.clamp(-10, 400), py),
        DockMode::Floating | DockMode::Desktop => (
            float_pos.0.clamp(8, SIM_W as i32 - bw - 8),
            float_pos.1.clamp(TOP_BAR_H as i32 + 6, SIM_H as i32 - PANEL_H as i32 - bh - 6),
        ),
    }
}

struct SimState {
    cfg: AppConfig,
    store: UsageStore,
    dash_open: bool,
    dash_card: DashCard,
    menu_open: bool,
    menu_pos: (i32, i32),
    menu_hover: Option<usize>,
    set_open: bool,
    set_pos: (i32, i32),
    set_ui: SettingsUiState,
    set_hits: Vec<HitBox>,
    nm_open: bool,
    nm_pos: (i32, i32),
    nm_ui: NetMgrUiState,
    nm_hits: Vec<HitBox>,
    term_open: bool,
    term_pos: (i32, i32),
    float_pos: (i32, i32),
    paused: bool,
    // Drag tracking
    drag: Option<(DragTarget, i32, i32, i32, i32)>,
    drag_moved: bool,
    last_bar_rect: (i32, i32, i32, i32),
    last_dash_rect: (i32, i32, i32, i32),
    last_set_close: (f32, f32, f32, f32),
    last_nm_close: (f32, f32, f32, f32),
    last_term_close: (f32, f32, f32, f32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragTarget {
    Bar,
    Settings,
    NetMgr,
    Terminal,
}

fn render_sim(
    st: &mut SimState,
    tel: &Telemetry,
    fonts: &Fonts,
    wallpaper: &Pixmap,
) -> Pixmap {
    let mut pm = wallpaper.clone();

    // Top GNOME/Ubuntu-style bar
    fill_rect(&mut pm, 0.0, 0.0, SIM_W as f32, TOP_BAR_H, Color::from_rgba8(10, 12, 18, 210));
    fill_rect(&mut pm, 0.0, TOP_BAR_H - 1.0, SIM_W as f32, 1.0, Color::from_rgba8(255, 255, 255, 18));
    draw_text(&mut pm, &fonts.bold, 11.5, 16.0, 7.0, "Ubuntu 26.04 · Live Tmonitor Simulation", 0xE2E8F0, 255);
    let (y, m, d, h) = today_ymd_hour();
    let clock = format!("{:04}-{:02}-{:02}  {:02}:00 UTC", y, m, d, h);
    let cw = measure_text(&fonts.regular, 11.5, &clock);
    draw_text(&mut pm, &fonts.regular, 11.5, (SIM_W as f32 - cw) * 0.5, 7.0, &clock, 0xCBD5E1, 255);
    draw_text_right(&mut pm, &fonts.regular, 11.0, SIM_W as f32 - 16.0, 7.5, "Drag bar/windows · Click bar = Dashboard · Right-click = Menu", 0x94A3B8, 240);

    // Pre-render bar so we know exact size
    let bar_pm = render_bar(&st.cfg, &tel.snapshot, fonts, 40.0);
    let bw = bar_pm.width() as i32;
    let bh = bar_pm.height() as i32;
    let (bx, by) = bar_pos_in_sim(&st.cfg, bw, bh, st.float_pos);
    st.last_bar_rect = (bx, by, bw, bh);

    // If Desktop Layer mode, draw bar BEHIND windows!
    if st.cfg.dock_mode == DockMode::Desktop {
        blit_at(&mut pm, &bar_pm, bx, by);
    }

    // Bottom Linux Panel
    let py = SIM_H as f32 - PANEL_H;
    fill_rect(&mut pm, 0.0, py, SIM_W as f32, PANEL_H, Color::from_rgba8(12, 15, 22, 228));
    fill_rect(&mut pm, 0.0, py, SIM_W as f32, 1.0, Color::from_rgba8(255, 255, 255, 22));
    // Simulated dock launcher buttons on bottom-left (if not occupied by bar)
    if st.cfg.dock_mode != DockMode::AutoDockLeft {
        let icons = [
            (0x60A5FA, "Term", st.term_open),
            (0x34D399, "Cfg", st.set_open),
            (0xC084FC, "Net", st.nm_open),
        ];
        for (i, (col, lbl, open)) in icons.iter().enumerate() {
            let ix = 16.0 + i as f32 * 44.0;
            fill_round_rect(&mut pm, ix, py + 7.0, 34.0, 34.0, 8.0, rgba(if *open { *col } else { 0x1E2534 }, if *open { 65 } else { 220 }));
            stroke_round_rect(&mut pm, ix, py + 7.0, 34.0, 34.0, 8.0, 1.0, rgba(*col, if *open { 190 } else { 80 }));
            let tw = measure_text(&fonts.bold, 9.5, lbl);
            draw_text(&mut pm, &fonts.bold, 9.5, ix + (34.0 - tw) * 0.5, py + 18.0, lbl, 0xE2E8F0, 255);
        }
    }
    // System tray hint on far right
    draw_text_right(&mut pm, &fonts.regular, 11.0, SIM_W as f32 - 18.0, py + 17.0, &format!("{:.0} Hz  ·  WSL 2", tel.snapshot.fps), 0xCBD5E1, 240);

    // Optional mock Terminal window (real telemetry readout!)
    if st.term_open {
        let (tx, ty) = (st.term_pos.0 as f32, st.term_pos.1 as f32);
        st.last_term_close = draw_window_frame(&mut pm, fonts, tx, ty, 380.0, 164.0, "Terminal — tmonitor-linux", true);
        let lines = [
            ("ts@ubuntu:~$ ./tmonitor-linux --sim", 0x34D399),
            (&format!("CPU : {:.1}% ({})", tel.snapshot.cpu_total, tel.snapshot.cpu_name), 0xE2E8F0),
            (&format!("RAM : {:.1} / {:.1} GB ({:.0}%)", tel.snapshot.ram_used_gb, tel.snapshot.ram_total_gb, tel.snapshot.ram_pct), 0xE2E8F0),
            (&format!("GPU : {} ({:.0}%, {:.1}/{:.0}G)", tel.snapshot.gpu_name, tel.snapshot.gpu_util, tel.snapshot.gpu_vram_used_gb, tel.snapshot.gpu_vram_total_gb), 0xC084FC),
            (&format!("HZ  : {:.0} Hz (XRandR active mode)", tel.snapshot.fps), 0x38BDF8),
            ("Tip : Drag this window over the bar in Desktop mode.", 0x94A3B8),
        ];
        for (i, (txt, col)) in lines.iter().enumerate() {
            draw_text(&mut pm, &fonts.regular, 11.0, tx + 14.0, ty + 42.0 + i as f32 * 19.0, txt, *col, 255);
        }
    }

    // Settings window
    if st.set_open {
        let (sx, sy) = (st.set_pos.0 as f32, st.set_pos.1 as f32);
        st.last_set_close = draw_window_frame(&mut pm, fonts, sx, sy, SET_W as f32 + 2.0, SET_H as f32 + 31.0, "Tmonitor — Settings", false);
        let (spm, hits) = render_settings(&st.cfg, &st.set_ui, fonts);
        blit_at(&mut pm, &spm, sx as i32 + 1, sy as i32 + 30);
        stroke_round_rect(&mut pm, sx, sy, SET_W as f32 + 2.0, SET_H as f32 + 31.0, 10.0, 1.0, rgba(0xCBD5E1, 255));
        st.set_hits = hits.into_iter().map(|mut h| { h.x += 1.0; h }).collect();
    }

    // Network Usage Manager window
    if st.nm_open {
        let (nx, ny) = (st.nm_pos.0 as f32, st.nm_pos.1 as f32);
        st.last_nm_close = draw_window_frame(&mut pm, fonts, nx, ny, NM_W as f32 + 2.0, NM_H as f32 + 31.0, "Tmonitor — Network Usage Manager", false);
        let (npm, hits) = render_netmgr(&st.store, &st.nm_ui, fonts);
        blit_at(&mut pm, &npm, nx as i32 + 1, ny as i32 + 30);
        stroke_round_rect(&mut pm, nx, ny, NM_W as f32 + 2.0, NM_H as f32 + 31.0, 10.0, 1.0, rgba(0xCBD5E1, 255));
        st.nm_hits = hits.into_iter().map(|mut h| { h.x += 1.0; h }).collect();
    }

    // Non-desktop bar renders ON TOP of panel / windows
    if st.cfg.dock_mode != DockMode::Desktop {
        blit_at(&mut pm, &bar_pm, bx, by);
    }

    // Dashboard Popup
    if st.dash_open {
        let dl = dash_layout();
        let dx = bx.clamp(12, SIM_W as i32 - dl.w as i32 - 12);
        let dy = if by - dl.h as i32 - 10 > TOP_BAR_H as i32 + 6 {
            by - dl.h as i32 - 10
        } else {
            (by + bh + 10).min(SIM_H as i32 - PANEL_H as i32 - dl.h as i32 - 8)
        };
        st.last_dash_rect = (dx, dy, dl.w as i32, dl.h as i32);
        let dpm = render_dashboard(&st.cfg, &tel.snapshot, &st.store, fonts, st.dash_card);
        blit_at(&mut pm, &dpm, dx, dy);
    }

    // Right-Click Context Menu
    if st.menu_open {
        let mpm = render_menu(&st.cfg, fonts, st.paused, st.menu_hover);
        let mx = st.menu_pos.0.clamp(8, SIM_W as i32 - mpm.width() as i32 - 8);
        let my = st.menu_pos.1.clamp(TOP_BAR_H as i32 + 4, SIM_H as i32 - mpm.height() as i32 - 8);
        st.menu_pos = (mx, my);
        blit_at(&mut pm, &mpm, mx, my);
    }

    pm
}

fn in_rect(px: i32, py: i32, r: (i32, i32, i32, i32)) -> bool {
    px >= r.0 && px <= r.0 + r.2 && py >= r.1 && py <= r.1 + r.3
}

fn in_frect(px: f32, py: f32, r: (f32, f32, f32, f32)) -> bool {
    px >= r.0 && px <= r.0 + r.2 && py >= r.1 && py <= r.1 + r.3
}

fn blit_full(conn: &RustConnection, win: Window, gc: Gcontext, depth: u8, pm: &Pixmap) {
    let data = to_bgrx_over(pm, 0x0A0C10);
    let pw = pm.width() as usize;
    let ph = pm.height() as usize;
    let row_bytes = pw * 4;
    let rows_per_chunk = (196_000 / row_bytes.max(1)).clamp(1, ph);
    let mut y = 0;
    while y < ph {
        let ch = (ph - y).min(rows_per_chunk);
        let slice = &data[y * row_bytes..(y + ch) * row_bytes];
        let _ = conn.put_image(ImageFormat::Z_PIXMAP, win, gc, pw as u16, ch as u16, 0, y as i16, 0, depth, slice);
        y += ch;
    }
    let _ = conn.flush();
}

pub fn run_simulator(screenshot_out: Option<&str>) {
    let fonts = Fonts::load();
    let mut wallpaper = Pixmap::new(SIM_W, SIM_H).expect("wallpaper");
    draw_wallpaper(&mut wallpaper);

    let cfg = AppConfig::load();
    let mut tel = Telemetry::new(&cfg);

    let conn_opt = x11rb::connect(None).ok();
    if let Some((ref conn, num)) = conn_opt {
        if let Some(hz) = crate::query_monitor_hz(conn, conn.setup().roots[num].root) {
            tel.set_monitor_hz(hz);
        }
    }

    let mut st = SimState {
        cfg,
        store: UsageStore::load(),
        dash_open: true,
        dash_card: DashCard::Cpu,
        menu_open: false,
        menu_pos: (0, 0),
        menu_hover: None,
        set_open: false,
        set_pos: (56, 76),
        set_ui: SettingsUiState::default(),
        set_hits: Vec::new(),
        nm_open: false,
        nm_pos: (430, 62),
        nm_ui: NetMgrUiState::default(),
        nm_hits: Vec::new(),
        term_open: true,
        term_pos: (54, 86),
        float_pos: (480, 320),
        paused: false,
        drag: None,
        drag_moved: false,
        last_bar_rect: (0, 0, 0, 0),
        last_dash_rect: (0, 0, 0, 0),
        last_set_close: (0.0, 0.0, 0.0, 0.0),
        last_nm_close: (0.0, 0.0, 0.0, 0.0),
        last_term_close: (0.0, 0.0, 0.0, 0.0),
    };

    // Prime live metrics
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(160));
        tel.update(&st.cfg, true);
    }

    if let Some(out) = screenshot_out {
        st.set_open = true;
        st.set_ui.active_tab = 4; // Colors tab showcase
        let pm = render_sim(&mut st, &tel, &fonts, &wallpaper);
        let _ = save_png(&pm, std::path::Path::new(out));
        println!("SIM_SHOT_OK -> {out}");
        return;
    }

    let Some((conn, screen_num)) = conn_opt else {
        eprintln!("Tmonitor sim: no X11 display available");
        std::process::exit(1);
    };
    let screen = conn.setup().roots[screen_num].clone();
    let win = conn.generate_id().expect("win id");
    let aux = CreateWindowAux::new()
        .background_pixel(0)
        .event_mask(
            EventMask::EXPOSURE
                | EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::POINTER_MOTION
                | EventMask::KEY_PRESS,
        );
    conn.create_window(
        screen.root_depth,
        win,
        screen.root,
        40,
        30,
        SIM_W as u16,
        SIM_H as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        &aux,
    ).expect("create sim win");

    let gc = conn.generate_id().expect("gc");
    conn.create_gc(gc, win, &CreateGCAux::new()).expect("gc");

    let wm_protocols = conn.intern_atom(false, b"WM_PROTOCOLS").ok().and_then(|c| c.reply().ok()).map(|r| r.atom).unwrap_or(0);
    let wm_delete = conn.intern_atom(false, b"WM_DELETE_WINDOW").ok().and_then(|c| c.reply().ok()).map(|r| r.atom).unwrap_or(0);
    let _ = conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, b"Tmonitor \xe2\x80\x94 Linux Interactive Simulation");
    let _ = conn.change_property32(PropMode::REPLACE, win, wm_protocols, AtomEnum::ATOM, &[wm_delete]);

    let _ = conn.map_window(win);
    let mut pm = render_sim(&mut st, &tel, &fonts, &wallpaper);
    blit_full(&conn, win, gc, screen.root_depth, &pm);

    let mut last_tick = Instant::now();
    let mut last_sec = Instant::now();
    let mut dirty = false;

    'sim: loop {
        while let Ok(Some(ev)) = conn.poll_for_event() {
            match ev {
                Event::ClientMessage(cm) => {
                    if cm.data.as_data32()[0] == wm_delete { break 'sim; }
                }
                Event::Expose(_) => {
                    blit_full(&conn, win, gc, screen.root_depth, &pm);
                }
                Event::ButtonPress(bp) => {
                    let (px, py) = (bp.event_x as i32, bp.event_y as i32);
                    let (fx, fy) = (px as f32, py as f32);
                    st.store.record_click();

                    // 1. Context menu hit
                    if st.menu_open {
                        let items = menu_items(&st.cfg, st.paused);
                        let mh = items.len() as i32 * 28 + 12;
                        if in_rect(px, py, (st.menu_pos.0, st.menu_pos.1, 212, mh)) && bp.detail == 1 {
                            let idx = ((py - st.menu_pos.1 - 6) / 28).max(0) as usize;
                            st.menu_open = false;
                            match idx {
                                0 => st.dash_open = !st.dash_open,
                                1 => st.nm_open = true,
                                2 => st.set_open = true,
                                3 => st.term_open = true,
                                4 => st.cfg.lock_position = !st.cfg.lock_position,
                                5 => st.paused = !st.paused,
                                6 => tel.reset_net_session(),
                                7 => break 'sim,
                                _ => {}
                            }
                            let _ = st.cfg.save();
                            dirty = true;
                            continue;
                        }
                        st.menu_open = false;
                        dirty = true;
                    }

                    // 2. Right-click on bar opens context menu
                    if bp.detail == 3 && in_rect(px, py, st.last_bar_rect) {
                        st.menu_open = true;
                        st.menu_pos = (px, py - 220);
                        st.menu_hover = None;
                        dirty = true;
                        continue;
                    }

                    if bp.detail != 1 { continue; }

                    // 3. Dock launcher buttons (bottom-left)
                    let pan_y = (SIM_H as f32 - PANEL_H) as i32;
                    if st.cfg.dock_mode != DockMode::AutoDockLeft && py >= pan_y + 7 && py <= pan_y + 41 {
                        if px >= 16 && px <= 50 { st.term_open = !st.term_open; dirty = true; continue; }
                        if px >= 60 && px <= 94 { st.set_open = !st.set_open; dirty = true; continue; }
                        if px >= 104 && px <= 138 { st.nm_open = !st.nm_open; dirty = true; continue; }
                    }

                    // 4. Dashboard popup clicks
                    if st.dash_open && in_rect(px, py, st.last_dash_rect) {
                        let lx = (px - st.last_dash_rect.0) as f32;
                        let ly = (py - st.last_dash_rect.1) as f32;
                        let dl = dash_layout();
                        if in_frect(lx, ly, dl.card_cpu) { st.dash_card = DashCard::Cpu; }
                        else if in_frect(lx, ly, dl.card_ram) { st.dash_card = DashCard::Ram; }
                        else if in_frect(lx, ly, dl.card_gpu) { st.dash_card = DashCard::Gpu; }
                        else if in_frect(lx, ly, dl.card_net) { st.dash_card = DashCard::Net; }
                        else if in_frect(lx, ly, dl.btn_sysmon) { st.term_open = true; }
                        else if in_frect(lx, ly, dl.btn_netmgr) { st.nm_open = true; }
                        else if in_frect(lx, ly, dl.btn_settings) { st.set_open = true; }
                        dirty = true;
                        continue;
                    }

                    // 5. Bar click/drag
                    if in_rect(px, py, st.last_bar_rect) {
                        st.drag = Some((DragTarget::Bar, px, py, st.last_bar_rect.0, st.last_bar_rect.1));
                        st.drag_moved = false;
                        continue;
                    }

                    // 6. Network Manager window
                    if st.nm_open && in_rect(px, py, (st.nm_pos.0, st.nm_pos.1, NM_W as i32, NM_H as i32 + 30)) {
                        if in_frect(fx, fy, st.last_nm_close) {
                            st.nm_open = false;
                        } else if py < st.nm_pos.1 + 30 {
                            st.drag = Some((DragTarget::NetMgr, px, py, st.nm_pos.0, st.nm_pos.1));
                            st.drag_moved = false;
                        } else if let Some(act) = hit_test(&st.nm_hits, (px - st.nm_pos.0) as f32, (py - st.nm_pos.1 - 30) as f32) {
                            crate::handle_nm_action(&act, &mut st.store, &mut st.nm_ui);
                        }
                        dirty = true;
                        continue;
                    }

                    // 7. Settings window
                    if st.set_open && in_rect(px, py, (st.set_pos.0, st.set_pos.1, SET_W as i32, SET_H as i32 + 30)) {
                        if in_frect(fx, fy, st.last_set_close) {
                            st.set_open = false;
                        } else if py < st.set_pos.1 + 30 {
                            st.drag = Some((DragTarget::Settings, px, py, st.set_pos.0, st.set_pos.1));
                            st.drag_moved = false;
                        } else if let Some(act) = hit_test(&st.set_hits, (px - st.set_pos.0) as f32, (py - st.set_pos.1 - 30) as f32) {
                            apply_sim_set_action(&act, &mut st, &mut tel);
                        }
                        dirty = true;
                        continue;
                    }

                    // 8. Terminal window
                    if st.term_open && in_rect(px, py, (st.term_pos.0, st.term_pos.1, 380, 164)) {
                        if in_frect(fx, fy, st.last_term_close) {
                            st.term_open = false;
                        } else if py < st.term_pos.1 + 30 {
                            st.drag = Some((DragTarget::Terminal, px, py, st.term_pos.0, st.term_pos.1));
                            st.drag_moved = false;
                        }
                        dirty = true;
                    }
                }
                Event::MotionNotify(mn) => {
                    let (px, py) = (mn.event_x as i32, mn.event_y as i32);
                    if let Some((target, sx, sy, ox, oy)) = st.drag {
                        let dx = px - sx;
                        let dy = py - sy;
                        if dx.abs() > 3 || dy.abs() > 3 { st.drag_moved = true; }
                        if st.drag_moved {
                            match target {
                                DragTarget::Bar if !st.cfg.lock_position => {
                                    st.float_pos = (ox + dx, oy + dy);
                                    if st.cfg.dock_mode != DockMode::Desktop {
                                        st.cfg.dock_mode = DockMode::Floating;
                                    }
                                    dirty = true;
                                }
                                DragTarget::Settings => {
                                    st.set_pos = ((ox + dx).clamp(0, SIM_W as i32 - 200), (oy + dy).clamp(TOP_BAR_H as i32, SIM_H as i32 - 120));
                                    dirty = true;
                                }
                                DragTarget::NetMgr => {
                                    st.nm_pos = ((ox + dx).clamp(0, SIM_W as i32 - 200), (oy + dy).clamp(TOP_BAR_H as i32, SIM_H as i32 - 120));
                                    dirty = true;
                                }
                                DragTarget::Terminal => {
                                    st.term_pos = ((ox + dx).clamp(0, SIM_W as i32 - 160), (oy + dy).clamp(TOP_BAR_H as i32, SIM_H as i32 - 100));
                                    dirty = true;
                                }
                                _ => {}
                            }
                        }
                    } else if st.menu_open {
                        let idx = (py - st.menu_pos.1 - 6) / 28;
                        let nh = if idx >= 0 && idx < 8 { Some(idx as usize) } else { None };
                        if nh != st.menu_hover {
                            st.menu_hover = nh;
                            dirty = true;
                        }
                    }
                }
                Event::ButtonRelease(br) => {
                    if br.detail == 1 {
                        if let Some((DragTarget::Bar, _, _, _, _)) = st.drag {
                            if !st.drag_moved {
                                st.dash_open = !st.dash_open;
                                dirty = true;
                            }
                        }
                        st.drag = None;
                        st.drag_moved = false;
                    }
                }
                _ => {}
            }
        }

        if !st.paused && last_tick.elapsed() >= Duration::from_millis(st.cfg.refresh_ms.max(250)) {
            tel.update(&st.cfg, true);
            let (drx, dtx, dt) = tel.snapshot.last_net_delta;
            if drx + dtx > 0 {
                st.store.record_net_delta(drx, dtx, dt, &tel.snapshot.active_net_apps);
            }
            if last_sec.elapsed() >= Duration::from_secs(1) {
                st.store.record_screen_secs(last_sec.elapsed().as_secs());
                last_sec = Instant::now();
            }
            st.store.maybe_save();
            dirty = true;
            last_tick = Instant::now();
        }

        if dirty {
            pm = render_sim(&mut st, &tel, &fonts, &wallpaper);
            blit_full(&conn, win, gc, screen.root_depth, &pm);
            dirty = false;
        }
        std::thread::sleep(Duration::from_millis(16));
    }

    let _ = st.cfg.save();
    st.store.save();
}

// ---------------- Zero-dependency live web bridge (works on WSL2 without WSLg!) ----------------

fn to_bmp_bytes(pm: &Pixmap) -> Vec<u8> {
    let w = pm.width();
    let h = pm.height();
    let row_bytes = w * 4;
    let img_size = row_bytes * h;
    let file_size = 54 + img_size;
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes()); // top-down DIB
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&img_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let src = pm.data();
    for i in (0..src.len()).step_by(4) {
        out.push(src[i + 2]);
        out.push(src[i + 1]);
        out.push(src[i]);
        out.push(255);
    }
    out
}

fn handle_sim_mouse_down(st: &mut SimState, tel: &mut Telemetry, px: i32, py: i32, btn: u8) -> bool {
    let (fx, fy) = (px as f32, py as f32);
    st.store.record_click();

    if st.menu_open {
        let items = menu_items(&st.cfg, st.paused);
        let mh = items.len() as i32 * 28 + 12;
        if in_rect(px, py, (st.menu_pos.0, st.menu_pos.1, 212, mh)) && btn == 1 {
            let idx = ((py - st.menu_pos.1 - 6) / 28).max(0) as usize;
            st.menu_open = false;
            match idx {
                0 => st.dash_open = !st.dash_open,
                1 => st.nm_open = true,
                2 => st.set_open = true,
                3 => st.term_open = true,
                4 => st.cfg.lock_position = !st.cfg.lock_position,
                5 => st.paused = !st.paused,
                6 => tel.reset_net_session(),
                _ => {}
            }
            let _ = st.cfg.save();
            return true;
        }
        st.menu_open = false;
        return true;
    }

    if btn == 3 && in_rect(px, py, st.last_bar_rect) {
        st.menu_open = true;
        st.menu_pos = (px, py - 220);
        st.menu_hover = None;
        return true;
    }

    if btn != 1 { return false; }

    let pan_y = (SIM_H as f32 - PANEL_H) as i32;
    if st.cfg.dock_mode != DockMode::AutoDockLeft && py >= pan_y + 7 && py <= pan_y + 41 {
        if px >= 16 && px <= 50 { st.term_open = !st.term_open; return true; }
        if px >= 60 && px <= 94 { st.set_open = !st.set_open; return true; }
        if px >= 104 && px <= 138 { st.nm_open = !st.nm_open; return true; }
    }

    if st.dash_open && in_rect(px, py, st.last_dash_rect) {
        let lx = (px - st.last_dash_rect.0) as f32;
        let ly = (py - st.last_dash_rect.1) as f32;
        let dl = dash_layout();
        if in_frect(lx, ly, dl.card_cpu) { st.dash_card = DashCard::Cpu; }
        else if in_frect(lx, ly, dl.card_ram) { st.dash_card = DashCard::Ram; }
        else if in_frect(lx, ly, dl.card_gpu) { st.dash_card = DashCard::Gpu; }
        else if in_frect(lx, ly, dl.card_net) { st.dash_card = DashCard::Net; }
        else if in_frect(lx, ly, dl.btn_sysmon) { st.term_open = true; }
        else if in_frect(lx, ly, dl.btn_netmgr) { st.nm_open = true; }
        else if in_frect(lx, ly, dl.btn_settings) { st.set_open = true; }
        return true;
    }

    if in_rect(px, py, st.last_bar_rect) {
        st.drag = Some((DragTarget::Bar, px, py, st.last_bar_rect.0, st.last_bar_rect.1));
        st.drag_moved = false;
        return false;
    }

    if st.nm_open && in_rect(px, py, (st.nm_pos.0, st.nm_pos.1, NM_W as i32 + 2, NM_H as i32 + 31)) {
        if in_frect(fx, fy, st.last_nm_close) {
            st.nm_open = false;
        } else if py < st.nm_pos.1 + 30 {
            st.drag = Some((DragTarget::NetMgr, px, py, st.nm_pos.0, st.nm_pos.1));
            st.drag_moved = false;
        } else if let Some(act) = hit_test(&st.nm_hits, (px - st.nm_pos.0 - 1) as f32, (py - st.nm_pos.1 - 30) as f32) {
            crate::handle_nm_action(&act, &mut st.store, &mut st.nm_ui);
        }
        return true;
    }

    if st.set_open && in_rect(px, py, (st.set_pos.0, st.set_pos.1, SET_W as i32 + 2, SET_H as i32 + 31)) {
        if in_frect(fx, fy, st.last_set_close) {
            st.set_open = false;
        } else if py < st.set_pos.1 + 30 {
            st.drag = Some((DragTarget::Settings, px, py, st.set_pos.0, st.set_pos.1));
            st.drag_moved = false;
        } else if let Some(act) = hit_test(&st.set_hits, (px - st.set_pos.0 - 1) as f32, (py - st.set_pos.1 - 30) as f32) {
            apply_sim_set_action(&act, st, tel);
        }
        return true;
    }

    if st.term_open && in_rect(px, py, (st.term_pos.0, st.term_pos.1, 380, 164)) {
        if in_frect(fx, fy, st.last_term_close) {
            st.term_open = false;
        } else if py < st.term_pos.1 + 30 {
            st.drag = Some((DragTarget::Terminal, px, py, st.term_pos.0, st.term_pos.1));
            st.drag_moved = false;
        }
        return true;
    }
    false
}

fn handle_sim_mouse_move(st: &mut SimState, px: i32, py: i32) -> bool {
    if let Some((target, sx, sy, ox, oy)) = st.drag {
        let dx = px - sx;
        let dy = py - sy;
        if dx.abs() > 3 || dy.abs() > 3 { st.drag_moved = true; }
        if st.drag_moved {
            match target {
                DragTarget::Bar if !st.cfg.lock_position => {
                    st.float_pos = (ox + dx, oy + dy);
                    if st.cfg.dock_mode != DockMode::Desktop { st.cfg.dock_mode = DockMode::Floating; }
                    return true;
                }
                DragTarget::Settings => {
                    st.set_pos = ((ox + dx).clamp(0, SIM_W as i32 - 200), (oy + dy).clamp(TOP_BAR_H as i32, SIM_H as i32 - 120));
                    return true;
                }
                DragTarget::NetMgr => {
                    st.nm_pos = ((ox + dx).clamp(0, SIM_W as i32 - 200), (oy + dy).clamp(TOP_BAR_H as i32, SIM_H as i32 - 120));
                    return true;
                }
                DragTarget::Terminal => {
                    st.term_pos = ((ox + dx).clamp(0, SIM_W as i32 - 160), (oy + dy).clamp(TOP_BAR_H as i32, SIM_H as i32 - 100));
                    return true;
                }
                _ => {}
            }
        }
    } else if st.menu_open {
        let idx = (py - st.menu_pos.1 - 6) / 28;
        let nh = if idx >= 0 && idx < 8 { Some(idx as usize) } else { None };
        if nh != st.menu_hover {
            st.menu_hover = nh;
            return true;
        }
    }
    false
}

fn handle_sim_mouse_up(st: &mut SimState, btn: u8) -> bool {
    let mut dirty = false;
    if btn == 1 {
        if let Some((DragTarget::Bar, _, _, _, _)) = st.drag {
            if !st.drag_moved {
                st.dash_open = !st.dash_open;
                dirty = true;
            }
        }
        st.drag = None;
        st.drag_moved = false;
    }
    dirty
}

const WEB_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>Tmonitor — Live Linux Simulation</title>
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    background: #07090d; color: #e2e8f0;
    font-family: "Segoe UI", system-ui, sans-serif;
    display: flex; flex-direction: column; align-items: center; justify-content: center;
    min-height: 100vh; padding: 14px; overflow: hidden;
  }
  .wrap {
    position: relative;
    border-radius: 12px; overflow: hidden;
    border: 1px solid rgba(255,255,255,0.12);
    box-shadow: 0 24px 64px rgba(0,0,0,0.65);
    max-width: 100%;
  }
  img {
    display: block; max-width: calc(100vw - 28px); max-height: calc(100vh - 60px);
    width: auto; height: auto; user-select: none; -webkit-user-drag: none; cursor: default;
  }
  .bar {
    margin-top: 10px; font-size: 12px; color: #8e98a8;
    display: flex; gap: 18px; align-items: center;
  }
  .dot { display: inline-block; width: 7px; height: 7px; border-radius: 50%; background: #34d399; margin-right: 6px; box-shadow: 0 0 8px #34d399; }
</style>
</head>
<body>
  <div class="wrap">
    <img id="screen" src="/frame.bmp" alt="Live Linux Simulation" draggable="false" />
  </div>
  <div class="bar">
    <span><i class="dot"></i>Connected to Ubuntu 26.04 WSL 2 · Real /proc &amp; nvidia-smi telemetry</span>
    <span>Left-click bar: Dashboard · Right-click bar: Menu · Drag bar/windows</span>
  </div>
<script>
const img = document.getElementById('screen');
let busy = false;
let lastMove = 0;

function coords(e) {
  const r = img.getBoundingClientRect();
  return [
    Math.round((e.clientX - r.left) * 1280 / r.width),
    Math.round((e.clientY - r.top) * 760 / r.height)
  ];
}
async function send(qs) {
  try { await fetch('/ev?' + qs, { method: 'POST' }); } catch {}
  refresh();
}
function refresh() {
  if (busy) return;
  busy = true;
  const n = new Image();
  n.onload = () => { img.src = n.src; busy = false; };
  n.onerror = () => { busy = false; };
  n.src = '/frame.bmp?t=' + Date.now();
}
img.addEventListener('contextmenu', e => e.preventDefault());
img.addEventListener('mousedown', e => {
  e.preventDefault();
  const [x, y] = coords(e);
  const btn = e.button === 2 ? 3 : 1;
  send(`type=down&x=${x}&y=${y}&b=${btn}`);
});
window.addEventListener('mousemove', e => {
  const now = performance.now();
  if (now - lastMove < 35) return;
  lastMove = now;
  const [x, y] = coords(e);
  if (x >= 0 && y >= 0 && x <= 1280 && y <= 760) {
    fetch(`/ev?type=move&x=${x}&y=${y}`, { method: 'POST' }).then(() => { if (e.buttons & 1) refresh(); }).catch(()=>{});
  }
});
window.addEventListener('mouseup', e => {
  const btn = e.button === 2 ? 3 : 1;
  send(`type=up&b=${btn}`);
});
setInterval(refresh, 420);
</script>
</body>
</html>
"#;

pub fn run_web_simulator(port: u16) {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    let fonts = Fonts::load();
    let mut wallpaper = Pixmap::new(SIM_W, SIM_H).expect("wallpaper");
    draw_wallpaper(&mut wallpaper);

    let cfg = AppConfig::load();
    let mut tel = Telemetry::new(&cfg);
    // Try XRandR Hz if available
    if let Ok((conn, num)) = x11rb::connect(None) {
        if let Some(hz) = crate::query_monitor_hz(&conn, conn.setup().roots[num].root) {
            tel.set_monitor_hz(hz);
        }
    }
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(120));
        tel.update(&cfg, true);
    }

    let mut st = SimState {
        cfg,
        store: UsageStore::load(),
        dash_open: true,
        dash_card: DashCard::Cpu,
        menu_open: false,
        menu_pos: (0, 0),
        menu_hover: None,
        set_open: true,
        set_pos: (56, 70),
        set_ui: SettingsUiState::default(),
        set_hits: Vec::new(),
        nm_open: false,
        nm_pos: (420, 62),
        nm_ui: NetMgrUiState::default(),
        nm_hits: Vec::new(),
        term_open: false,
        term_pos: (54, 86),
        float_pos: (480, 320),
        paused: false,
        drag: None,
        drag_moved: false,
        last_bar_rect: (0, 0, 0, 0),
        last_dash_rect: (0, 0, 0, 0),
        last_set_close: (0.0, 0.0, 0.0, 0.0),
        last_nm_close: (0.0, 0.0, 0.0, 0.0),
        last_term_close: (0.0, 0.0, 0.0, 0.0),
    };

    let init_pm = render_sim(&mut st, &tel, &fonts, &wallpaper);
    let shared_bmp = Arc::new(Mutex::new(to_bmp_bytes(&init_pm)));
    let shared_state = Arc::new(Mutex::new((st, tel)));

    // Telemetry background ticker
    {
        let ss = Arc::clone(&shared_state);
        let sb = Arc::clone(&shared_bmp);
        let wp = wallpaper.clone();
        std::thread::spawn(move || {
            let fonts = Fonts::load();
            let mut last_sec = Instant::now();
            loop {
                let sleep_ms = {
                    let g = ss.lock().unwrap();
                    g.0.cfg.refresh_ms.max(250)
                };
                std::thread::sleep(Duration::from_millis(sleep_ms));
                let bmp = {
                    let mut g = ss.lock().unwrap();
                    let (ref mut st, ref mut tel) = *g;
                    if !st.paused {
                        tel.update(&st.cfg, true);
                        let (drx, dtx, dt) = tel.snapshot.last_net_delta;
                        if drx + dtx > 0 {
                            st.store.record_net_delta(drx, dtx, dt, &tel.snapshot.active_net_apps);
                        }
                        if last_sec.elapsed() >= Duration::from_secs(1) {
                            st.store.record_screen_secs(last_sec.elapsed().as_secs());
                            last_sec = Instant::now();
                        }
                        st.store.maybe_save();
                    }
                    let pm = render_sim(st, tel, &fonts, &wp);
                    to_bmp_bytes(&pm)
                };
                if let Ok(mut b) = sb.lock() { *b = bmp; }
            }
        });
    }

    let addr = format!("0.0.0.0:{port}");
    let listener = TcpListener::bind(&addr).expect("bind web sim port");
    println!("TMONITOR_WEB_READY http://127.0.0.1:{port}/");

    for stream in listener.incoming().flatten() {
        let mut s = stream;
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let mut buf = [0u8; 2048];
        let Ok(n) = s.read(&mut buf) else { continue; };
        if n == 0 { continue; }
        let req = String::from_utf8_lossy(&buf[..n]);
        let first_line = req.lines().next().unwrap_or("");
        let path = first_line.split_whitespace().nth(1).unwrap_or("/");

        if path.starts_with("/frame.bmp") {
            let body = shared_bmp.lock().map(|b| b.clone()).unwrap_or_default();
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: image/bmp\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(hdr.as_bytes());
            let _ = s.write_all(&body);
        } else if path.starts_with("/ev?") {
            let qs = &path[4..];
            let (mut ev_type, mut x, mut y, mut b) = ("", 0i32, 0i32, 1u8);
            for kv in qs.split('&') {
                if let Some((k, v)) = kv.split_once('=') {
                    match k {
                        "type" => ev_type = v,
                        "x" => x = v.parse().unwrap_or(0),
                        "y" => y = v.parse().unwrap_or(0),
                        "b" => b = v.parse().unwrap_or(1),
                        _ => {}
                    }
                }
            }
            let bmp_opt = {
                let mut g = shared_state.lock().unwrap();
                let (ref mut st, ref mut tel) = *g;
                let dirty = match ev_type {
                    "down" => handle_sim_mouse_down(st, tel, x, y, b),
                    "move" => handle_sim_mouse_move(st, x, y),
                    "up" => handle_sim_mouse_up(st, b),
                    _ => false,
                };
                if dirty {
                    Some(to_bmp_bytes(&render_sim(st, tel, &fonts, &wallpaper)))
                } else {
                    None
                }
            };
            if let Some(bmp) = bmp_opt {
                if let Ok(mut bbuf) = shared_bmp.lock() { *bbuf = bmp; }
            }
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        } else {
            let body = WEB_HTML.as_bytes();
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(hdr.as_bytes());
            let _ = s.write_all(body);
        }
    }
}

fn apply_sim_set_action(act: &UiAction, st: &mut SimState, tel: &mut Telemetry) {
    let cfg = &mut st.cfg;
    let ui = &mut st.set_ui;
    match act {
        UiAction::SetTab(t) => ui.active_tab = *t,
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
            let all = crate::config::RamFormat::all();
            let i = all.iter().position(|&r| r == cfg.ram_format).unwrap_or(0);
            cfg.ram_format = all[(i + 1) % all.len()];
        }
        UiAction::CycleGpuFmt => {
            let all = crate::config::GpuFormat::all();
            let i = all.iter().position(|&g| g == cfg.gpu_format).unwrap_or(0);
            cfg.gpu_format = all[(i + 1) % all.len()];
        }
        UiAction::CycleNetUnit => {
            let all = crate::config::NetUnit::all();
            let i = all.iter().position(|&n| n == cfg.net_unit).unwrap_or(0);
            cfg.net_unit = all[(i + 1) % all.len()];
        }
        UiAction::OrderSelect(i) => ui.order_sel = *i,
        UiAction::OrderUp | UiAction::OrderDown => {
            let enabled: Vec<usize> = cfg.meter_serial.iter().enumerate().filter(|(_, k)| cfg.is_meter_enabled(k)).map(|(i, _)| i).collect();
            if ui.order_sel < enabled.len() {
                let target = if matches!(act, UiAction::OrderUp) { ui.order_sel.saturating_sub(1) } else { (ui.order_sel + 1).min(enabled.len() - 1) };
                if target != ui.order_sel {
                    cfg.meter_serial.swap(enabled[ui.order_sel], enabled[target]);
                    ui.order_sel = target;
                }
            }
        }
        UiAction::ScPickPrev => {
            let len = enabled_sensor_keys(cfg).len().max(1);
            ui.sc_idx = (ui.sc_idx + len - 1) % len;
        }
        UiAction::ScPickNext => {
            let len = enabled_sensor_keys(cfg).len().max(1);
            ui.sc_idx = (ui.sc_idx + 1) % len;
        }
        UiAction::ScToggleGraph => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((k, _)) = enabled.get(ui.sc_idx.min(enabled.len().saturating_sub(1))) {
                let e = cfg.sensor_profiles.entry((*k).to_string()).or_default();
                e.graph_enabled = !e.graph_enabled;
            }
        }
        UiAction::ScToggleLabel => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((k, _)) = enabled.get(ui.sc_idx.min(enabled.len().saturating_sub(1))) {
                let e = cfg.sensor_profiles.entry((*k).to_string()).or_default();
                e.show_label = !e.show_label;
            }
        }
        UiAction::ScCycleGStyle => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((k, _)) = enabled.get(ui.sc_idx.min(enabled.len().saturating_sub(1))) {
                let e = cfg.sensor_profiles.entry((*k).to_string()).or_default();
                let all = SensorGraphStyle::all();
                let i = all.iter().position(|&s| s == e.graph_style).unwrap_or(0);
                e.graph_style = all[(i + 1) % all.len()];
            }
        }
        UiAction::ScCycleHistVar => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((k, _)) = enabled.get(ui.sc_idx.min(enabled.len().saturating_sub(1))) {
                let e = cfg.sensor_profiles.entry((*k).to_string()).or_default();
                let all = crate::config::HistogramVariant::all();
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
        UiAction::OpenNetMgr => st.nm_open = true,
        UiAction::Close => st.set_open = false,
        _ => {}
    }
    cfg.sanitize();
    let _ = cfg.save();
}
