use tiny_skia::Pixmap;

use crate::config::{AppConfig, NetUnit, SensorGraphStyle, SENSOR_KEYS};
use crate::gfx::{
    draw_chevron_down, draw_line, draw_text, draw_text_right, fill_pie_slice, fill_rect,
    fill_round_rect, measure_text, rgba, stroke_round_rect, Fonts,
};
use crate::metrics::format_speed;
use crate::usage_store::{format_bytes_total, format_compact_bytes, UsageStore};

// Light crisp dialog palette (matches Windows Settings & Network Manager look — clean, sharp, readable!)
const BG_WIN: u32 = 0xFFFFFF;
const BG_PANEL: u32 = 0xF7F8FA;
const BG_CTRL: u32 = 0xFFFFFF;
const BORDER: u32 = 0xD4D8E0;
const ACCENT: u32 = 0x2563EB;
const TEXT: u32 = 0x111827;
const MUTED: u32 = 0x6B7280;

pub const SET_W: u32 = 590;
pub const SET_H: u32 = 530;
pub const NM_W: u32 = 720;
pub const NM_H: u32 = 608;

#[derive(Debug, Clone)]
pub struct HitBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub id: UiAction,
}

#[derive(Debug, Clone)]
pub enum UiAction {
    SetTab(usize),
    ToggleField(&'static str),
    CycleDock,
    CycleRefresh,
    CycleSmooth,
    CycleStyle,
    CycleTheme,
    CycleRamFmt,
    CycleGpuFmt,
    CycleNetUnit,
    OrderSelect(usize),
    OrderUp,
    OrderDown,
    ScPickPrev,
    ScPickNext,
    ScToggleGraph,
    ScToggleLabel,
    ScCycleGStyle,
    ScCycleHistVar,
    MasterAlphaSet(u8),
    BgAlphaSet(u8),
    ResetDefaults,
    OpenNetMgr,
    ResetNet,
    Close,
    // Network Manager
    NmTab(usize),
    NmGran(usize),
    NmAppCycle,
    NmPieRange(usize),
    NmExportCsv,
    NmClear,
    NmRefresh,
}

fn contains(hb: &HitBox, px: f32, py: f32) -> bool {
    px >= hb.x && px <= hb.x + hb.w && py >= hb.y && py <= hb.y + hb.h
}

pub fn hit_test(hits: &[HitBox], px: f32, py: f32) -> Option<UiAction> {
    hits.iter().rev().find(|h| contains(h, px, py)).map(|h| h.id.clone())
}

// ---------------- Shared UI primitives ----------------

fn draw_tabs(pm: &mut Pixmap, hits: &mut Vec<HitBox>, fonts: &Fonts, labels: &[&str], active: usize, is_nm: bool) {
    let mut tx = 14.0;
    let ty = 12.0;
    let th = 28.0;
    for (i, lbl) in labels.iter().enumerate() {
        let tw = measure_text(&fonts.regular, 12.0, lbl) + 22.0;
        let act = i == active;
        fill_round_rect(pm, tx, ty, tw, th, 6.0, rgba(if act { BG_WIN } else { 0xEFF1F5 }, 255));
        stroke_round_rect(pm, tx, ty, tw, th, 6.0, 1.0, rgba(if act { ACCENT } else { BORDER }, 255));
        draw_text(pm, if act { &fonts.bold } else { &fonts.regular }, 12.0, tx + 11.0, ty + 7.0, lbl, if act { ACCENT } else { TEXT }, 255);
        hits.push(HitBox { x: tx, y: ty, w: tw, h: th, id: if is_nm { UiAction::NmTab(i) } else { UiAction::SetTab(i) } });
        tx += tw + 4.0;
    }
}

fn draw_check(pm: &mut Pixmap, hits: &mut Vec<HitBox>, fonts: &Fonts, x: f32, y: f32, w: f32, lbl: &str, checked: bool, act: UiAction) {
    fill_round_rect(pm, x, y + 2.0, 15.0, 15.0, 3.5, rgba(if checked { ACCENT } else { BG_CTRL }, 255));
    stroke_round_rect(pm, x, y + 2.0, 15.0, 15.0, 3.5, 1.1, rgba(if checked { ACCENT } else { BORDER }, 255));
    if checked {
        draw_line(pm, x + 3.5, y + 9.5, x + 6.5, y + 12.5, 2.0, rgba(0xFFFFFF, 255));
        draw_line(pm, x + 6.5, y + 12.5, x + 11.8, y + 6.2, 2.0, rgba(0xFFFFFF, 255));
    }
    draw_text(pm, &fonts.regular, 12.0, x + 21.0, y + 2.0, lbl, TEXT, 255);
    hits.push(HitBox { x, y, w, h: 20.0, id: act });
}

fn draw_btn(pm: &mut Pixmap, hits: &mut Vec<HitBox>, fonts: &Fonts, x: f32, y: f32, w: f32, h: f32, lbl: &str, primary: bool, act: UiAction) {
    fill_round_rect(pm, x, y, w, h, 6.0, rgba(if primary { ACCENT } else { BG_CTRL }, 255));
    stroke_round_rect(pm, x, y, w, h, 6.0, 1.0, rgba(if primary { ACCENT } else { BORDER }, 255));
    let tw = measure_text(&fonts.bold, 11.5, lbl);
    draw_text(pm, &fonts.bold, 11.5, x + (w - tw) * 0.5, y + (h - 12.0) * 0.5, lbl, if primary { 0xFFFFFF } else { TEXT }, 255);
    hits.push(HitBox { x, y, w, h, id: act });
}

fn draw_select(pm: &mut Pixmap, hits: &mut Vec<HitBox>, fonts: &Fonts, x: f32, y: f32, w: f32, val: &str, act: UiAction) {
    fill_round_rect(pm, x, y, w, 26.0, 5.0, rgba(BG_CTRL, 255));
    stroke_round_rect(pm, x, y, w, 26.0, 5.0, 1.0, rgba(BORDER, 255));
    draw_text(pm, &fonts.regular, 12.0, x + 10.0, y + 6.0, val, TEXT, 255);
    draw_chevron_down(pm, x + w - 13.0, y + 13.0, 7.5, rgba(MUTED, 255));
    hits.push(HitBox { x, y, w, h: 26.0, id: act });
}

fn draw_slider(pm: &mut Pixmap, hits: &mut Vec<HitBox>, fonts: &Fonts, x: f32, y: f32, w: f32, val: u8, min: u8, is_master: bool) {
    let pct = ((val.max(min) - min) as f32 / (255 - min) as f32).clamp(0.0, 1.0);
    fill_round_rect(pm, x, y + 8.0, w, 5.0, 2.5, rgba(0xE2E6ED, 255));
    fill_round_rect(pm, x, y + 8.0, (w * pct).max(4.0), 5.0, 2.5, rgba(ACCENT, 255));
    let tx = x + w * pct;
    fill_round_rect(pm, tx - 5.0, y + 2.0, 10.0, 17.0, 3.0, rgba(ACCENT, 255));
    draw_text(pm, &fonts.bold, 11.5, x + w + 10.0, y + 3.0, &format!("{}%", (val as f32 / 255.0 * 100.0).round() as u32), TEXT, 255);
    // Click anywhere along slider to jump
    let steps = 20;
    let sw = w / steps as f32;
    for i in 0..steps {
        let frac = (i as f32 + 0.5) / steps as f32;
        let v = (min as f32 + frac * (255 - min) as f32).round().clamp(min as f32, 255.0) as u8;
        hits.push(HitBox {
            x: x + i as f32 * sw,
            y: y - 2.0,
            w: sw + 1.0,
            h: 24.0,
            id: if is_master { UiAction::MasterAlphaSet(v) } else { UiAction::BgAlphaSet(v) },
        });
    }
}

// ---------------- Settings Window ----------------

pub struct SettingsUiState {
    pub active_tab: usize,
    pub order_sel: usize,
    pub sc_idx: usize,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self { active_tab: 0, order_sel: 0, sc_idx: 0 }
    }
}

pub fn enabled_sensor_keys(cfg: &AppConfig) -> Vec<(&'static str, &'static str)> {
    cfg.meter_serial
        .iter()
        .filter_map(|k| {
            if !cfg.is_meter_enabled(k) { return None; }
            SENSOR_KEYS.iter().find(|(sk, _)| sk == k).copied()
        })
        .collect()
}

pub fn render_settings(cfg: &AppConfig, st: &SettingsUiState, fonts: &Fonts) -> (Pixmap, Vec<HitBox>) {
    let mut pm = Pixmap::new(SET_W, SET_H).expect("settings pixmap");
    let mut hits = Vec::new();
    fill_rect(&mut pm, 0.0, 0.0, SET_W as f32, SET_H as f32, rgba(BG_WIN, 255));

    draw_tabs(&mut pm, &mut hits, fonts, &["General", "Meters", "Sensor Config", "Appearance", "Colors"], st.active_tab, false);
    fill_round_rect(&mut pm, 14.0, 46.0, SET_W as f32 - 28.0, SET_H as f32 - 106.0, 8.0, rgba(BG_PANEL, 255));
    stroke_round_rect(&mut pm, 14.0, 46.0, SET_W as f32 - 28.0, SET_H as f32 - 106.0, 8.0, 1.0, rgba(BORDER, 255));

    match st.active_tab {
        0 => {
            draw_check(&mut pm, &mut hits, fonts, 30.0, 66.0, 175.0, "Lock position", cfg.lock_position, UiAction::ToggleField("lock_position"));
            draw_check(&mut pm, &mut hits, fonts, 220.0, 66.0, 175.0, "Static meter widths", cfg.static_width, UiAction::ToggleField("static_width"));
            draw_check(&mut pm, &mut hits, fonts, 410.0, 66.0, 150.0, "Sync popup theme", cfg.popup_match_theme, UiAction::ToggleField("popup_match_theme"));

            draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 114.0, "Dock Position", TEXT, 255);
            draw_select(&mut pm, &mut hits, fonts, 148.0, 108.0, 200.0, cfg.dock_mode.name(), UiAction::CycleDock);
            draw_btn(&mut pm, &mut hits, fonts, 360.0, 108.0, 92.0, 26.0, "Reset Net", false, UiAction::ResetNet);
            draw_btn(&mut pm, &mut hits, fonts, 460.0, 108.0, 98.0, 26.0, "Net Manager", false, UiAction::OpenNetMgr);

            draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 154.0, "Refresh Rate", TEXT, 255);
            draw_select(&mut pm, &mut hits, fonts, 148.0, 148.0, 140.0, &format!("{} ms", cfg.refresh_ms), UiAction::CycleRefresh);
            draw_text(&mut pm, &fonts.regular, 12.0, 310.0, 154.0, "Smoothing", TEXT, 255);
            let sm = if cfg.smoothing < 0.05 { "Off" } else if cfg.smoothing < 0.3 { "Light" } else if cfg.smoothing < 0.55 { "Medium" } else { "Heavy" };
            draw_select(&mut pm, &mut hits, fonts, 392.0, 148.0, 140.0, sm, UiAction::CycleSmooth);

            draw_check(&mut pm, &mut hits, fonts, 30.0, 198.0, 180.0, "Show daily click count", cfg.show_click_count, UiAction::ToggleField("show_click_count"));
            draw_check(&mut pm, &mut hits, fonts, 220.0, 198.0, 180.0, "Show screen time", cfg.show_screen_time, UiAction::ToggleField("show_screen_time"));

            draw_text(&mut pm, &fonts.bold, 12.0, 30.0, 246.0, "Storage & Platform", TEXT, 255);
            draw_text(&mut pm, &fonts.regular, 11.5, 30.0, 270.0, &format!("Config:  {}", AppConfig::config_path().display()), MUTED, 255);
            draw_text(&mut pm, &fonts.regular, 11.5, 30.0, 290.0, "Backend: Pure Rust · X11 / XWayland / WSLg · tiny-skia · zero C deps", MUTED, 255);
            draw_text(&mut pm, &fonts.regular, 11.5, 30.0, 310.0, "FPS:     Reads active monitor refresh rate (Hz) via XRandR", MUTED, 255);
            draw_text(&mut pm, &fonts.regular, 11.5, 30.0, 330.0, "Desktop: Places bar on _NET_WM_STATE_BELOW behind normal windows", MUTED, 255);
        }
        1 => {
            draw_text(&mut pm, &fonts.bold, 12.0, 30.0, 60.0, "Core Meters", TEXT, 255);
            let core = [("cpu", "CPU", 30.0), ("ram", "RAM", 104.0), ("gpu", "GPU", 178.0), ("net", "Internet", 252.0), ("net_peak", "Net Peak", 350.0), ("ping", "Ping", 456.0)];
            for (k, lbl, x) in core {
                draw_check(&mut pm, &mut hits, fonts, x, 82.0, 92.0, lbl, cfg.is_meter_enabled(k), UiAction::ToggleField(k));
            }
            draw_text(&mut pm, &fonts.bold, 12.0, 30.0, 114.0, "Additional Sensors", TEXT, 255);
            let ex1 = [("cpu_temp", "CPU Temp", 30.0), ("gpu_temp", "GPU Temp", 136.0), ("vram", "VRAM", 242.0), ("cpu_power", "CPU Power", 326.0), ("gpu_power", "GPU Power", 436.0)];
            for (k, lbl, x) in ex1 {
                draw_check(&mut pm, &mut hits, fonts, x, 136.0, 102.0, lbl, cfg.is_meter_enabled(k), UiAction::ToggleField(k));
            }
            let ex2 = [("battery", "Battery", 30.0), ("disk_util", "Disk Util", 136.0), ("disk_space", "Disk Space", 242.0), ("fps", "FPS (Hz)", 356.0)];
            for (k, lbl, x) in ex2 {
                draw_check(&mut pm, &mut hits, fonts, x, 162.0, 104.0, lbl, cfg.is_meter_enabled(k), UiAction::ToggleField(k));
            }

            draw_text(&mut pm, &fonts.bold, 12.0, 30.0, 198.0, "Meter Order (Enabled)", TEXT, 255);
            let enabled = enabled_sensor_keys(cfg);
            let lx = 30.0;
            let ly = 220.0;
            let lw = 230.0;
            let lh = 176.0;
            fill_round_rect(&mut pm, lx, ly, lw, lh, 6.0, rgba(BG_CTRL, 255));
            stroke_round_rect(&mut pm, lx, ly, lw, lh, 6.0, 1.0, rgba(BORDER, 255));
            for (i, (_, lbl)) in enabled.iter().take(8).enumerate() {
                let ry = ly + 4.0 + i as f32 * 21.0;
                let sel = i == st.order_sel;
                if sel {
                    fill_round_rect(&mut pm, lx + 4.0, ry, lw - 8.0, 19.0, 4.0, rgba(ACCENT, 255));
                }
                draw_text(&mut pm, if sel { &fonts.bold } else { &fonts.regular }, 11.5, lx + 12.0, ry + 3.0, lbl, if sel { 0xFFFFFF } else { TEXT }, 255);
                hits.push(HitBox { x: lx + 4.0, y: ry, w: lw - 8.0, h: 19.0, id: UiAction::OrderSelect(i) });
            }
            draw_btn(&mut pm, &mut hits, fonts, 274.0, 232.0, 82.0, 28.0, "Up", false, UiAction::OrderUp);
            draw_btn(&mut pm, &mut hits, fonts, 274.0, 268.0, 82.0, 28.0, "Down", false, UiAction::OrderDown);

            draw_check(&mut pm, &mut hits, fonts, 30.0, 412.0, 160.0, "Fahrenheit (°F)", cfg.temp_fahrenheit, UiAction::ToggleField("temp_fahrenheit"));
            draw_check(&mut pm, &mut hits, fonts, 210.0, 412.0, 180.0, "1 decimal place", cfg.decimals > 0, UiAction::ToggleField("decimals"));
        }
        2 => {
            let enabled = enabled_sensor_keys(cfg);
            if let Some((key, name)) = enabled.get(st.sc_idx.min(enabled.len().saturating_sub(1))) {
                let prof = cfg.sensor_profiles.get(*key).cloned().unwrap_or_default();
                draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 74.0, "Sensor", TEXT, 255);
                draw_btn(&mut pm, &mut hits, fonts, 130.0, 68.0, 30.0, 26.0, "‹", false, UiAction::ScPickPrev);
                fill_round_rect(&mut pm, 166.0, 68.0, 180.0, 26.0, 5.0, rgba(BG_CTRL, 255));
                stroke_round_rect(&mut pm, 166.0, 68.0, 180.0, 26.0, 5.0, 1.0, rgba(BORDER, 255));
                draw_text(&mut pm, &fonts.bold, 12.0, 178.0, 74.0, name, TEXT, 255);
                draw_btn(&mut pm, &mut hits, fonts, 352.0, 68.0, 30.0, 26.0, "›", false, UiAction::ScPickNext);

                draw_check(&mut pm, &mut hits, fonts, 30.0, 118.0, 145.0, "Show Visual", prof.graph_enabled, UiAction::ScToggleGraph);
                draw_check(&mut pm, &mut hits, fonts, 195.0, 118.0, 145.0, "Show Label", prof.show_label, UiAction::ScToggleLabel);

                if prof.graph_enabled {
                    draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 160.0, "Visual Style", TEXT, 255);
                    draw_select(&mut pm, &mut hits, fonts, 130.0, 154.0, 210.0, prof.graph_style.name(), UiAction::ScCycleGStyle);
                    if prof.graph_style == SensorGraphStyle::Histogram {
                        draw_text(&mut pm, &fonts.regular, 12.0, 354.0, 160.0, "Type", TEXT, 255);
                        draw_select(&mut pm, &mut hits, fonts, 394.0, 154.0, 160.0, prof.hist_variant.name(), UiAction::ScCycleHistVar);
                    }
                }

                // Sensor-specific format options
                let dy = 210.0;
                match *key {
                    "cpu" => draw_check(&mut pm, &mut hits, fonts, 30.0, dy, 300.0, "Show CPU temp inline (when CPU Temp off)", cfg.show_cpu_temp_inline, UiAction::ToggleField("show_cpu_temp_inline")),
                    "ram" => {
                        draw_text(&mut pm, &fonts.regular, 12.0, 30.0, dy + 5.0, "RAM Format", TEXT, 255);
                        draw_select(&mut pm, &mut hits, fonts, 130.0, dy, 210.0, cfg.ram_format.name(), UiAction::CycleRamFmt);
                    }
                    "gpu" => {
                        draw_text(&mut pm, &fonts.regular, 12.0, 30.0, dy + 5.0, "GPU Format", TEXT, 255);
                        draw_select(&mut pm, &mut hits, fonts, 130.0, dy, 210.0, cfg.gpu_format.name(), UiAction::CycleGpuFmt);
                    }
                    "net" | "net_peak" => {
                        draw_text(&mut pm, &fonts.regular, 12.0, 30.0, dy + 5.0, "Network Unit", TEXT, 255);
                        draw_select(&mut pm, &mut hits, fonts, 130.0, dy, 210.0, cfg.net_unit.name(), UiAction::CycleNetUnit);
                    }
                    "battery" => draw_check(&mut pm, &mut hits, fonts, 30.0, dy, 260.0, "Show battery vector icon", cfg.battery_use_icon, UiAction::ToggleField("battery_use_icon")),
                    _ => draw_text(&mut pm, &fonts.regular, 11.5, 30.0, dy + 4.0, "Changes apply immediately to the live bar.", MUTED, 255),
                }
            } else {
                draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 80.0, "Enable a sensor on the Meters tab first.", MUTED, 255);
            }
        }
        3 => {
            draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 74.0, "Display Style", TEXT, 255);
            draw_select(&mut pm, &mut hits, fonts, 148.0, 68.0, 260.0, cfg.style.name(), UiAction::CycleStyle);

            draw_check(&mut pm, &mut hits, fonts, 30.0, 118.0, 145.0, "Bold values", cfg.font_bold, UiAction::ToggleField("font_bold"));
            draw_check(&mut pm, &mut hits, fonts, 195.0, 118.0, 145.0, "Separators", cfg.show_separators, UiAction::ToggleField("show_separators"));
            draw_check(&mut pm, &mut hits, fonts, 360.0, 118.0, 150.0, "Accent dots", cfg.show_accent_dots, UiAction::ToggleField("show_accent_dots"));

            draw_check(&mut pm, &mut hits, fonts, 30.0, 154.0, 180.0, "Histogram frame border", cfg.graph_show_frame, UiAction::ToggleField("graph_show_frame"));
            draw_check(&mut pm, &mut hits, fonts, 230.0, 154.0, 200.0, "Threshold alert colors", cfg.threshold_coloring, UiAction::ToggleField("threshold_coloring"));

            draw_text(&mut pm, &fonts.regular, 11.5, 30.0, 208.0, "Click Display Style to cycle all 10 layouts:", MUTED, 255);
            draw_text(&mut pm, &fonts.regular, 11.0, 30.0, 230.0, "Compact · Inline · Pills · Bars · Sparklines · Vertical Bars · Gauges · Cards · Minimal · Dual Row", MUTED, 255);
        }
        _ => {
            draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 74.0, "Color Theme", TEXT, 255);
            draw_select(&mut pm, &mut hits, fonts, 148.0, 68.0, 240.0, cfg.theme.name(), UiAction::CycleTheme);

            draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 116.0, "Opacity", TEXT, 255);
            draw_slider(&mut pm, &mut hits, fonts, 148.0, 112.0, 250.0, cfg.master_alpha, 40, true);

            draw_text(&mut pm, &fonts.regular, 12.0, 30.0, 156.0, "BG Opacity", TEXT, 255);
            draw_slider(&mut pm, &mut hits, fonts, 148.0, 152.0, 250.0, cfg.effective_colors().bg_alpha, 0, false);

            // Live palette swatches
            let pal = cfg.effective_colors();
            draw_text(&mut pm, &fonts.bold, 12.0, 30.0, 206.0, "Active Palette", TEXT, 255);
            let sw = [
                ("BG", pal.background), ("Text", pal.text), ("CPU", pal.cpu), ("RAM", pal.ram),
                ("GPU", pal.gpu), ("Net Down", pal.net_down), ("Warn", pal.warn), ("Crit", pal.crit),
            ];
            for (i, (nm, col)) in sw.iter().enumerate() {
                let col_i = i % 4;
                let row_i = i / 4;
                let x = 30.0 + col_i as f32 * 130.0;
                let y = 232.0 + row_i as f32 * 44.0;
                fill_round_rect(&mut pm, x, y, 24.0, 24.0, 5.0, rgba(*col, 255));
                stroke_round_rect(&mut pm, x, y, 24.0, 24.0, 5.0, 1.0, rgba(BORDER, 255));
                draw_text(&mut pm, &fonts.regular, 11.0, x + 32.0, y + 1.0, nm, TEXT, 255);
                draw_text(&mut pm, &fonts.regular, 9.5, x + 32.0, y + 13.0, &format!("#{:06X}", col & 0xFFFFFF), MUTED, 255);
            }
        }
    }

    // Bottom bar
    draw_btn(&mut pm, &mut hits, fonts, 14.0, SET_H as f32 - 44.0, 122.0, 30.0, "Reset Defaults", false, UiAction::ResetDefaults);
    draw_btn(&mut pm, &mut hits, fonts, SET_W as f32 - 104.0, SET_H as f32 - 44.0, 90.0, 30.0, "Close", true, UiAction::Close);

    (pm, hits)
}

// ---------------- Network Usage Manager Window ----------------

pub struct NetMgrUiState {
    pub active_tab: usize,
    pub gran: usize,
    pub app_idx: usize,
    pub pie_range: usize,
    pub status_msg: String,
}

impl Default for NetMgrUiState {
    fn default() -> Self {
        Self { active_tab: 0, gran: 0, app_idx: 0, pie_range: 2, status_msg: String::new() }
    }
}

pub fn render_netmgr(store: &UsageStore, st: &NetMgrUiState, fonts: &Fonts) -> (Pixmap, Vec<HitBox>) {
    let mut pm = Pixmap::new(NM_W, NM_H).expect("netmgr pixmap");
    let mut hits = Vec::new();
    fill_rect(&mut pm, 0.0, 0.0, NM_W as f32, NM_H as f32, rgba(BG_WIN, 255));

    draw_tabs(&mut pm, &mut hits, fonts, &["Usage & Graphs", "Analyze (Pie Chart)"], st.active_tab, true);
    fill_round_rect(&mut pm, 14.0, 46.0, NM_W as f32 - 28.0, NM_H as f32 - 84.0, 8.0, rgba(BG_PANEL, 255));
    stroke_round_rect(&mut pm, 14.0, 46.0, NM_W as f32 - 28.0, NM_H as f32 - 84.0, 8.0, 1.0, rgba(BORDER, 255));

    if st.active_tab == 0 {
        let apps = store.all_recorded_apps();
        let app_lbl = if st.app_idx == 0 {
            "All Apps (Total)".to_string()
        } else {
            apps.get(st.app_idx - 1).cloned().unwrap_or_else(|| "All Apps (Total)".into())
        };
        let app_filter = if st.app_idx > 0 { apps.get(st.app_idx - 1).map(|s| s.as_str()) } else { None };

        draw_text(&mut pm, &fonts.regular, 11.5, 28.0, 62.0, "App:", TEXT, 255);
        draw_select(&mut pm, &mut hits, fonts, 60.0, 56.0, 175.0, &app_lbl, UiAction::NmAppCycle);

        let glbls = ["Day (Hourly)", "Week (Daily)", "Month (Daily)", "Year (Monthly)"];
        draw_select(&mut pm, &mut hits, fonts, 244.0, 56.0, 138.0, glbls[st.gran.min(3)], UiAction::NmGran((st.gran + 1) % 4));
        draw_btn(&mut pm, &mut hits, fonts, 480.0, 56.0, 74.0, 26.0, "Refresh", false, UiAction::NmRefresh);
        draw_btn(&mut pm, &mut hits, fonts, 562.0, 56.0, 64.0, 26.0, "CSV", false, UiAction::NmExportCsv);
        draw_btn(&mut pm, &mut hits, fonts, 634.0, 56.0, 60.0, 26.0, "Clear", false, UiAction::NmClear);

        // Bar Graph (Data on Y, Time on X)
        let cx = 28.0;
        let cy = 92.0;
        let cw = NM_W as f32 - 56.0;
        let ch = 198.0;
        fill_round_rect(&mut pm, cx, cy, cw, ch, 6.0, rgba(0xFAFBFC, 255));
        stroke_round_rect(&mut pm, cx, cy, cw, ch, 6.0, 1.0, rgba(BORDER, 255));

        let series = store.aggregate_series(app_filter, st.gran);
        let max_v = series.iter().map(|(_, r, t)| (*r).max(*t)).max().unwrap_or(0).max(1024) as f64;
        let pad_l = 58.0;
        let pad_r = 16.0;
        let pad_t = 26.0;
        let pad_b = 34.0;
        let x0 = cx + pad_l;
        let y_top = cy + pad_t;
        let plot_w = cw - pad_l - pad_r;
        let plot_h = ch - pad_t - pad_b;
        let base_y = y_top + plot_h;

        for (frac, lbl) in [(1.0f64, format_compact_bytes(max_v as u64)), (0.5, format_compact_bytes((max_v * 0.5) as u64)), (0.0, "0".into())] {
            let gy = base_y - (plot_h as f64 * frac) as f32;
            draw_line(&mut pm, x0, gy, x0 + plot_w, gy, 1.0, rgba(if frac == 0.0 { 0x9CA3AF } else { 0xE5E7EB }, 255));
            draw_text_right(&mut pm, &fonts.regular, 10.0, x0 - 6.0, gy - 6.0, &lbl, MUTED, 255);
        }
        draw_line(&mut pm, x0, y_top, x0, base_y, 1.0, rgba(0x9CA3AF, 255));

        let y_title = match st.gran { 0 => "Data (Today · Hourly)", 1 => "Data (Week · Daily)", 2 => "Data (Month · Daily)", _ => "Data (Year · Monthly)" };
        draw_text(&mut pm, &fonts.regular, 10.5, x0, cy + 7.0, y_title, MUTED, 255);
        fill_rect(&mut pm, cx + cw - 118.0, cy + 9.0, 9.0, 9.0, rgba(0x38BDF8, 255));
        draw_text(&mut pm, &fonts.regular, 10.0, cx + cw - 105.0, cy + 7.0, "Down", TEXT, 255);
        fill_rect(&mut pm, cx + cw - 62.0, cy + 9.0, 9.0, 9.0, rgba(0xFB923C, 255));
        draw_text(&mut pm, &fonts.regular, 10.0, cx + cw - 49.0, cy + 7.0, "Up", TEXT, 255);

        let n = series.len().max(1);
        let slot_w = plot_w / n as f32;
        let bw = ((slot_w - 3.0) * 0.44).clamp(2.0, 22.0);
        let step = match st.gran { 0 => 3, 2 => 5, _ => 1 };
        for (i, (lbl, rx, tx)) in series.iter().enumerate() {
            let mid = x0 + (i as f32 + 0.5) * slot_w;
            let hd = (*rx as f64 / max_v * plot_h as f64) as f32;
            let hu = (*tx as f64 / max_v * plot_h as f64) as f32;
            if *rx > 0 { fill_rect(&mut pm, mid - bw, base_y - hd.max(2.0), bw, hd.max(2.0), rgba(0x38BDF8, 255)); }
            if *tx > 0 { fill_rect(&mut pm, mid + 1.0, base_y - hu.max(2.0), bw, hu.max(2.0), rgba(0xFB923C, 255)); }
            if i % step == 0 || i + 1 == n {
                let lw = measure_text(&fonts.regular, 9.5, lbl);
                draw_text(&mut pm, &fonts.regular, 9.5, mid - lw * 0.5, base_y + 4.0, lbl, MUTED, 255);
            }
        }
        let xt = match st.gran { 0 => "Time (Hour of Day)", 3 => "Time (Month)", _ => "Time (Date)" };
        let xtw = measure_text(&fonts.regular, 10.0, xt);
        draw_text(&mut pm, &fonts.regular, 10.0, x0 + (plot_w - xtw) * 0.5, cy + ch - 16.0, xt, MUTED, 255);

        // Daily / Weekly / Monthly Totals lists
        let ly = 300.0;
        let bw3 = (cw - 16.0) / 3.0;
        let draw_tot_box = |pm: &mut Pixmap, x: f32, title: &str, rows: Vec<(String, u64, u64)>, short: bool| {
            draw_text(pm, &fonts.bold, 11.0, x, ly, title, TEXT, 255);
            fill_round_rect(pm, x, ly + 17.0, bw3, 96.0, 5.0, rgba(BG_CTRL, 255));
            stroke_round_rect(pm, x, ly + 17.0, bw3, 96.0, 5.0, 1.0, rgba(BORDER, 255));
            for (i, (k, rx, tx)) in rows.iter().take(5).enumerate() {
                let ry = ly + 22.0 + i as f32 * 17.5;
                let lbl = if short && k.len() == 10 { &k[5..10] } else { k.as_str() };
                draw_text(pm, &fonts.regular, 10.5, x + 7.0, ry, lbl, TEXT, 255);
                draw_text_right(pm, &fonts.regular, 9.5, x + bw3 - 7.0, ry, &format!("{}  D:{} U:{}", format_compact_bytes(rx + tx), format_compact_bytes(*rx), format_compact_bytes(*tx)), MUTED, 255);
            }
            if rows.is_empty() {
                draw_text(pm, &fonts.regular, 10.5, x + 8.0, ly + 26.0, "No data yet", MUTED, 255);
            }
        };
        draw_tot_box(&mut pm, cx, "Daily Totals", store.daily_totals(), true);
        draw_tot_box(&mut pm, cx + bw3 + 8.0, "Weekly Totals", store.weekly_totals(), true);
        draw_tot_box(&mut pm, cx + (bw3 + 8.0) * 2.0, "Monthly Totals", store.monthly_totals(), false);

        // Fastest Apps & Cumulative Per-App
        let py = 424.0;
        let hw = (cw - 12.0) * 0.5;
        draw_text(&mut pm, &fonts.bold, 11.0, cx, py, "Fastest Apps (Recent Peak D / U)", TEXT, 255);
        fill_round_rect(&mut pm, cx, py + 17.0, hw, 114.0, 5.0, rgba(BG_CTRL, 255));
        stroke_round_rect(&mut pm, cx, py + 17.0, hw, 114.0, 5.0, 1.0, rgba(BORDER, 255));
        let mut peaks: Vec<(String, f64, f64)> = store.peak_app_bps.iter().map(|(k, &(d, u))| (k.clone(), d, u)).collect();
        peaks.sort_by(|a, b| (b.1 + b.2).partial_cmp(&(a.1 + a.2)).unwrap_or(std::cmp::Ordering::Equal));
        for (i, (nm, d, u)) in peaks.iter().take(6).enumerate() {
            let ry = py + 22.0 + i as f32 * 17.0;
            draw_text(&mut pm, &fonts.regular, 10.5, cx + 8.0, ry, &nm.chars().take(18).collect::<String>(), TEXT, 255);
            draw_text_right(&mut pm, &fonts.regular, 10.0, cx + hw - 8.0, ry, &format!("D:{} U:{}", format_speed(*d, NetUnit::AutoBytes, 1), format_speed(*u, NetUnit::AutoBytes, 1)), MUTED, 255);
        }

        let rx_box = cx + hw + 12.0;
        draw_text(&mut pm, &fonts.bold, 11.0, rx_box, py, "Cumulative Per-App Usage", TEXT, 255);
        fill_round_rect(&mut pm, rx_box, py + 17.0, hw, 114.0, 5.0, rgba(BG_CTRL, 255));
        stroke_round_rect(&mut pm, rx_box, py + 17.0, hw, 114.0, 5.0, 1.0, rgba(BORDER, 255));
        let cum = store.cumulative_apps();
        let (gr, gt) = store.totals_sum();
        let gtot = (gr + gt).max(1) as f64;
        for (i, (nm, r, t)) in cum.iter().take(6).enumerate() {
            let ry = py + 22.0 + i as f32 * 17.0;
            let pct = (r + t) as f64 / gtot * 100.0;
            draw_text(&mut pm, &fonts.regular, 10.5, rx_box + 8.0, ry, &nm.chars().take(15).collect::<String>(), TEXT, 255);
            draw_text_right(&mut pm, &fonts.regular, 10.0, rx_box + hw - 8.0, ry, &format!("D:{} U:{} {:2.0}%", format_compact_bytes(*r), format_compact_bytes(*t), pct), MUTED, 255);
        }
    } else {
        // Tab 1: Analyze (Pie Chart)
        let rlbls = ["Today", "Last 7 Days", "All Time"];
        draw_text(&mut pm, &fonts.regular, 12.0, 28.0, 62.0, "Analyze Period:", TEXT, 255);
        draw_select(&mut pm, &mut hits, fonts, 130.0, 56.0, 160.0, rlbls[st.pie_range.min(2)], UiAction::NmPieRange((st.pie_range + 1) % 3));
        draw_btn(&mut pm, &mut hits, fonts, 304.0, 56.0, 100.0, 26.0, "Refresh Chart", false, UiAction::NmRefresh);

        let cx = 28.0;
        let cy = 94.0;
        let cw = NM_W as f32 - 56.0;
        let ch = 460.0;
        fill_round_rect(&mut pm, cx, cy, cw, ch, 6.0, rgba(BG_CTRL, 255));
        stroke_round_rect(&mut pm, cx, cy, cw, ch, 6.0, 1.0, rgba(BORDER, 255));

        let rows = store.pie_breakdown(st.pie_range);
        let tot: u64 = rows.iter().map(|(_, b)| *b).sum();
        if tot == 0 {
            draw_text(&mut pm, &fonts.regular, 13.0, cx + 220.0, cy + 210.0, "No attributed app traffic recorded yet.", MUTED, 255);
        } else {
            let palette = [0x3B82F6, 0x10B981, 0x8B5CF6, 0xF97316, 0x0EA5E9, 0xEC4899, 0xA3A30E, 0x64748B, 0x475569];
            let mut top: Vec<(String, u64)> = rows.iter().take(8).cloned().collect();
            let rest: u64 = rows.iter().skip(8).map(|(_, b)| *b).sum();
            if rest > 0 { top.push(("Others".into(), rest)); }
            let px = cx + 200.0;
            let py = cy + ch * 0.5;
            let pr = 152.0;
            let mut ang = -90.0f32;
            for (i, (nm, b)) in top.iter().enumerate() {
                let sweep = (*b as f64 / tot as f64 * 360.0) as f32;
                let col = palette[i % palette.len()];
                fill_pie_slice(&mut pm, px, py, pr, ang, sweep, rgba(col, 255));
                ang += sweep;

                let ly = cy + 68.0 + i as f32 * 34.0;
                fill_round_rect(&mut pm, cx + 390.0, ly + 2.0, 14.0, 14.0, 3.0, rgba(col, 255));
                draw_text(&mut pm, &fonts.regular, 12.0, cx + 412.0, ly + 2.0, &nm.chars().take(16).collect::<String>(), TEXT, 255);
                let pct = *b as f64 / tot as f64 * 100.0;
                draw_text_right(&mut pm, &fonts.regular, 11.5, cx + cw - 24.0, ly + 2.0, &format!("{} ({:.1}%)", format_bytes_total(*b), pct), MUTED, 255);
            }
        }
    }

    let (gr, gt) = store.totals_sum();
    let foot = if st.status_msg.is_empty() {
        format!("Total Down {} · Up {} · Combined {}  (Zero-admin /proc TCP socket attribution)", format_bytes_total(gr), format_bytes_total(gt), format_bytes_total(gr + gt))
    } else {
        st.status_msg.clone()
    };
    draw_text(&mut pm, &fonts.regular, 11.0, 18.0, NM_H as f32 - 26.0, &foot, MUTED, 255);

    (pm, hits)
}
