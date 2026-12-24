use tiny_skia::Pixmap;

use crate::config::{
    AppConfig, DisplayStyle, GpuFormat, HistogramVariant, Palette, RamFormat, SensorGraphStyle,
    SensorProfile,
};
use crate::gfx::{
    draw_arrow_down, draw_arrow_up, draw_battery_icon, draw_gear_icon, draw_line, draw_sparkline,
    draw_text, draw_text_right, fill_circle, fill_rect, fill_round_rect, measure_text, mul_alpha,
    rgba, stroke_arc, stroke_round_rect, Fonts,
};
use crate::metrics::{format_speed, format_temp, format_uptime, Snapshot};
use crate::usage_store::{format_bytes_total, UsageStore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotKind {
    Cpu,
    Ram,
    Gpu,
    Net,
    CpuTemp,
    GpuTemp,
    Vram,
    CpuPower,
    GpuPower,
    Battery,
    DiskUtil,
    DiskSpace,
    Ping,
    NetPeak,
    Fps,
}

#[derive(Debug, Clone)]
struct Slot {
    kind: SlotKind,
    label: String,
    top_val: String,
    bot_val: String,
    accent: u32,
    pct: f32,
    show_label: bool,
    graph_on: bool,
    graph_style: SensorGraphStyle,
    hist_variant: u8,
    width: f32,
}

fn slot_key(k: SlotKind) -> &'static str {
    match k {
        SlotKind::Cpu => "cpu",
        SlotKind::Ram => "ram",
        SlotKind::Gpu => "gpu",
        SlotKind::Net => "net",
        SlotKind::CpuTemp => "cpu_temp",
        SlotKind::GpuTemp => "gpu_temp",
        SlotKind::Vram => "vram",
        SlotKind::CpuPower => "cpu_power",
        SlotKind::GpuPower => "gpu_power",
        SlotKind::Battery => "battery",
        SlotKind::DiskUtil => "disk_util",
        SlotKind::DiskSpace => "disk_space",
        SlotKind::Ping => "ping",
        SlotKind::NetPeak => "net_peak",
        SlotKind::Fps => "fps",
    }
}

fn get_prof(cfg: &AppConfig, key: &str) -> SensorProfile {
    cfg.sensor_profiles.get(key).cloned().unwrap_or_default()
}

fn threshold_color(cfg: &AppConfig, pal: &Palette, pct: f32, base: u32) -> u32 {
    if !cfg.threshold_coloring {
        return base;
    }
    if pct >= cfg.crit_threshold {
        pal.crit
    } else if pct >= cfg.warn_threshold {
        pal.warn
    } else {
        base
    }
}

fn hist_var_idx(v: HistogramVariant) -> u8 {
    match v {
        HistogramVariant::FilledArea => 0,
        HistogramVariant::LineOnly => 1,
        HistogramVariant::MiniBars => 2,
        HistogramVariant::DotPlot => 3,
    }
}

fn build_slots(cfg: &AppConfig, snap: &Snapshot, pal: &Palette, fonts: &Fonts, bar_h: f32) -> Vec<Slot> {
    let f_val = if cfg.font_bold { &fonts.bold } else { &fonts.regular };
    let val_sz = cfg.font_size;
    let lbl_sz = cfg.label_size;
    let dec = cfg.decimals as usize;
    let mut slots = Vec::new();

    let order = if cfg.meter_serial.is_empty() {
        crate::config::default_meter_serial()
    } else {
        cfg.meter_serial.clone()
    };

    for key in order {
        let k = match key.as_str() {
            "cpu" if cfg.show_cpu => SlotKind::Cpu,
            "ram" if cfg.show_ram => SlotKind::Ram,
            "gpu" if cfg.show_gpu => SlotKind::Gpu,
            "net" if cfg.show_net => SlotKind::Net,
            "cpu_temp" if cfg.show_cpu_temp => SlotKind::CpuTemp,
            "gpu_temp" if cfg.show_gpu_temp => SlotKind::GpuTemp,
            "vram" if cfg.show_vram => SlotKind::Vram,
            "cpu_power" if cfg.show_cpu_power => SlotKind::CpuPower,
            "gpu_power" if cfg.show_gpu_power => SlotKind::GpuPower,
            "battery" if cfg.show_battery && snap.battery_present => SlotKind::Battery,
            "disk_util" if cfg.show_disk_util => SlotKind::DiskUtil,
            "disk_space" if cfg.show_disk_space => SlotKind::DiskSpace,
            "ping" if cfg.show_ping_bar => SlotKind::Ping,
            "net_peak" if cfg.show_net_peak => SlotKind::NetPeak,
            "fps" if cfg.show_fps => SlotKind::Fps,
            _ => continue,
        };

        let prof = get_prof(cfg, slot_key(k));
        let (def_lbl, top_val, bot_val, base_col, pct, tmpl_top, tmpl_bot) = match k {
            SlotKind::Cpu => {
                let mut v = format!("{:.*}%", dec, snap.cpu_total);
                if cfg.show_cpu_temp_inline && !cfg.show_cpu_temp {
                    if let Some(tc) = snap.cpu_temp_c {
                        v.push(' ');
                        v.push_str(&format_temp(tc, cfg.temp_fahrenheit));
                    }
                }
                let tmpl = if cfg.show_cpu_temp_inline && !cfg.show_cpu_temp && snap.cpu_temp_c.is_some() {
                    "99% 99°"
                } else {
                    "99%"
                };
                ("CPU", v, String::new(), threshold_color(cfg, pal, snap.cpu_total, pal.cpu), snap.cpu_total, tmpl, "")
            }
            SlotKind::Ram => {
                let v = match cfg.ram_format {
                    RamFormat::Percent => format!("{:.*}%", dec, snap.ram_pct),
                    RamFormat::UsedGb => format!("{:.1}G", snap.ram_used_gb),
                    RamFormat::UsedTotal => format!("{:.1}/{:.0}G", snap.ram_used_gb, snap.ram_total_gb),
                    RamFormat::FreeGb => format!("{:.1}G", snap.ram_free_gb),
                };
                let tmpl = match cfg.ram_format {
                    RamFormat::Percent => "99%",
                    RamFormat::UsedTotal => "99.9/99G",
                    _ => "99.9G",
                };
                ("RAM", v, String::new(), threshold_color(cfg, pal, snap.ram_pct, pal.ram), snap.ram_pct, tmpl, "")
            }
            SlotKind::Gpu => {
                let v = if !snap.gpu_available {
                    "--".into()
                } else {
                    match cfg.gpu_format {
                        GpuFormat::Percent => format!("{:.*}%", dec, snap.gpu_util),
                        GpuFormat::PercentTemp => {
                            if let Some(tc) = snap.gpu_temp_c {
                                format!("{:.*}% {}", dec, snap.gpu_util, format_temp(tc, cfg.temp_fahrenheit))
                            } else {
                                format!("{:.*}%", dec, snap.gpu_util)
                            }
                        }
                        GpuFormat::PercentVram => format!("{:.*}% {:.1}G", dec, snap.gpu_util, snap.gpu_vram_used_gb),
                        GpuFormat::TempOnly => snap.gpu_temp_c.map(|tc| format_temp(tc, cfg.temp_fahrenheit)).unwrap_or_else(|| "--".into()),
                    }
                };
                let tmpl = match cfg.gpu_format {
                    GpuFormat::PercentTemp => "99% 99°",
                    GpuFormat::PercentVram => "99% 9.9G",
                    _ => "99%",
                };
                ("GPU", v, String::new(), threshold_color(cfg, pal, snap.gpu_util, pal.gpu), snap.gpu_util, tmpl, "")
            }
            SlotKind::Net => {
                let d = format_speed(snap.net_down_bps, cfg.net_unit, 1);
                let u = format_speed(snap.net_up_bps, cfg.net_unit, 1);
                let p = ((snap.net_down_bps + snap.net_up_bps) / (10.0 * 1024.0 * 1024.0) * 100.0).clamp(0.0, 100.0) as f32;
                ("NET", d, u, pal.net_down, p, "99.9M", "99.9M")
            }
            SlotKind::CpuTemp => {
                let v = snap.cpu_temp_c.map(|c| format_temp(c, cfg.temp_fahrenheit)).unwrap_or_else(|| "--".into());
                let p = snap.cpu_temp_c.unwrap_or(0.0).clamp(0.0, 100.0);
                ("CTMP", v, String::new(), threshold_color(cfg, pal, p, pal.warn), p, "99°", "")
            }
            SlotKind::GpuTemp => {
                let v = snap.gpu_temp_c.map(|c| format_temp(c, cfg.temp_fahrenheit)).unwrap_or_else(|| "--".into());
                let p = snap.gpu_temp_c.unwrap_or(0.0).clamp(0.0, 100.0);
                ("GTMP", v, String::new(), threshold_color(cfg, pal, p, pal.gpu), p, "99°", "")
            }
            SlotKind::Vram => {
                let v = if snap.gpu_available { format!("{:.1}G", snap.gpu_vram_used_gb) } else { "--".into() };
                let p = if snap.gpu_vram_total_gb > 0.0 {
                    (snap.gpu_vram_used_gb / snap.gpu_vram_total_gb * 100.0).clamp(0.0, 100.0)
                } else { 0.0 };
                ("VRAM", v, String::new(), pal.gpu, p, "9.9G", "")
            }
            SlotKind::CpuPower => {
                let v = snap.cpu_power_w.map(|w| format!("{:.0}W", w)).unwrap_or_else(|| "--".into());
                let p = snap.cpu_power_w.unwrap_or(0.0).clamp(0.0, 100.0);
                ("CPWR", v, String::new(), pal.warn, p, "99W", "")
            }
            SlotKind::GpuPower => {
                let v = snap.gpu_power_w.map(|w| format!("{:.0}W", w)).unwrap_or_else(|| "--".into());
                let p = snap.gpu_power_w.unwrap_or(0.0).clamp(0.0, 100.0);
                ("GPWR", v, String::new(), pal.gpu, p, "99W", "")
            }
            SlotKind::Battery => {
                let v = format!("{}%", snap.battery_percent);
                let col = if snap.battery_percent < 20 { pal.crit } else if snap.battery_charging { pal.ram } else { pal.text };
                ("BAT", v, String::new(), col, snap.battery_percent as f32, "100%", "")
            }
            SlotKind::DiskUtil => {
                let v = format!("{:.0}%", snap.disk_util_pct);
                ("DISK", v, String::new(), threshold_color(cfg, pal, snap.disk_util_pct, pal.net_down), snap.disk_util_pct, "99%", "")
            }
            SlotKind::DiskSpace => {
                let used_p = snap.drives.first().map(|d| 100.0 - d.free_pct).unwrap_or(0.0);
                let v = format!("{:.0}%", used_p);
                ("SPC", v, String::new(), pal.ram, used_p, "99%", "")
            }
            SlotKind::Ping => {
                let v = if snap.ping_ms >= 0 { format!("{}ms", snap.ping_ms) } else { "--".into() };
                let col = if snap.ping_ms < 0 { pal.label } else if snap.ping_ms < 45 { pal.ram } else if snap.ping_ms < 100 { pal.warn } else { pal.crit };
                ("PING", v, String::new(), col, (snap.ping_ms.max(0) as f32).min(100.0), "99ms", "")
            }
            SlotKind::NetPeak => {
                let d = format_speed(snap.net_peak_down_bps, cfg.net_unit, 1);
                let u = format_speed(snap.net_peak_up_bps, cfg.net_unit, 1);
                ("PEAK", d, u, pal.net_up, 0.0, "99.9M", "99.9M")
            }
            SlotKind::Fps => {
                let v = if snap.fps_available { format!("{:.0}Hz", snap.fps) } else { "--".into() };
                let p = (snap.fps / 144.0 * 100.0).clamp(0.0, 100.0);
                let col = if !snap.fps_available { pal.label } else if snap.fps < 30.0 { pal.crit } else if snap.fps < 55.0 { pal.warn } else { pal.ram };
                ("FPS", v, String::new(), col, p, "240Hz", "")
            }
        };

        let label = if prof.custom_label.is_empty() { def_lbl.to_string() } else { prof.custom_label };
        let accent = prof.custom_color.unwrap_or(base_col);
        let mt = if cfg.static_width { tmpl_top } else { &top_val };
        let mb = if cfg.static_width { tmpl_bot } else { &bot_val };
        let vw = measure_text(f_val, val_sz, mt).max(measure_text(f_val, val_sz, mb));
        let lw = if prof.show_label && k != SlotKind::Net && k != SlotKind::NetPeak {
            measure_text(&fonts.regular, lbl_sz, &label)
        } else { 0.0 };

        let mut w = match cfg.style {
            DisplayStyle::Inline | DisplayStyle::MinimalText => {
                if k == SlotKind::Net || k == SlotKind::NetPeak {
                    (11.0 + measure_text(f_val, val_sz - 1.0, mt)) + 8.0 + (11.0 + measure_text(f_val, val_sz - 1.0, mb))
                } else {
                    (if lw > 0.0 { lw + 4.0 } else { 0.0 }) + vw
                }
            }
            DisplayStyle::Gauges => {
                let ring = (bar_h - 12.0).clamp(18.0, 26.0);
                if k == SlotKind::Net || k == SlotKind::NetPeak {
                    11.0 + vw
                } else {
                    ring + 5.0 + vw.max(lw)
                }
            }
            DisplayStyle::Pills | DisplayStyle::Cards => vw.max(lw) + if k == SlotKind::Net || k == SlotKind::NetPeak { 23.0 } else { 12.0 },
            _ => if k == SlotKind::Net || k == SlotKind::NetPeak { 11.0 + vw } else { vw.max(lw) },
        };
        if cfg.show_accent_dots && k != SlotKind::Net && k != SlotKind::NetPeak {
            w += 8.0;
        }
        if k == SlotKind::Battery && cfg.battery_use_icon {
            w += 18.0;
        }

        // Visual extra width
        let vis_on = prof.graph_enabled || cfg.style == DisplayStyle::Sparkline;
        if vis_on {
            let gs = if prof.graph_enabled { prof.graph_style } else { SensorGraphStyle::Histogram };
            match gs {
                SensorGraphStyle::Histogram => w += cfg.graph_gap + cfg.graph_width,
                SensorGraphStyle::VerticalBar => w += cfg.graph_gap + cfg.vbar_width + 2.0,
                SensorGraphStyle::Circular => w += cfg.graph_gap + 20.0,
                SensorGraphStyle::HorizontalBar => w += cfg.graph_gap + 26.0,
                SensorGraphStyle::BottomBar | SensorGraphStyle::UnderlayVertical | SensorGraphStyle::UnderlayHorizontal => {}
            }
        }

        slots.push(Slot {
            kind: k,
            label,
            top_val,
            bot_val,
            accent,
            pct,
            show_label: prof.show_label,
            graph_on: vis_on,
            graph_style: if prof.graph_enabled { prof.graph_style } else { SensorGraphStyle::Histogram },
            hist_variant: hist_var_idx(prof.hist_variant),
            width: w.ceil().max(26.0),
        });
    }
    slots
}

pub fn render_bar(cfg: &AppConfig, snap: &Snapshot, fonts: &Fonts, bar_h: f32) -> Pixmap {
    let pal = cfg.effective_colors();
    let slots = build_slots(cfg, snap, &pal, fonts, bar_h);
    let n = slots.len();
    let total_w = if n == 0 {
        120.0
    } else {
        cfg.padding_x * 2.0
            + slots.iter().map(|s| s.width).sum::<f32>()
            + (n - 1) as f32 * cfg.metric_gap
    };
    let w = total_w.ceil().max(80.0) as u32;
    let h = bar_h.ceil().max(32.0) as u32;
    let mut pm = Pixmap::new(w, h).expect("bar pixmap");

    let ma = cfg.master_alpha;
    let bg_a = mul_alpha(pal.bg_alpha, ma);
    let brd_a = mul_alpha(pal.border_alpha, ma);
    let txt_a = ma;
    let lbl_a = mul_alpha(230, ma);

    // Outer container
    if cfg.style != DisplayStyle::MinimalText {
        fill_round_rect(&mut pm, 0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, cfg.corner_radius, rgba(pal.background, bg_a));
        if brd_a > 0 {
            stroke_round_rect(&mut pm, 0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, cfg.corner_radius, 1.0, rgba(pal.border, brd_a));
        }
    }

    let f_val = if cfg.font_bold { &fonts.bold } else { &fonts.regular };
    let val_sz = cfg.font_size;
    let lbl_sz = cfg.label_size;
    let mut x = cfg.padding_x;

    for (i, slot) in slots.iter().enumerate() {
        let sx = x;
        let sw = slot.width;

        // Per-slot container styles
        if cfg.style == DisplayStyle::Pills {
            fill_round_rect(&mut pm, sx, 4.0, sw, h as f32 - 8.0, (h as f32 - 8.0) * 0.5, rgba(slot.accent, mul_alpha(28, ma)));
            stroke_round_rect(&mut pm, sx, 4.0, sw, h as f32 - 8.0, (h as f32 - 8.0) * 0.5, 1.0, rgba(slot.accent, mul_alpha(80, ma)));
        } else if cfg.style == DisplayStyle::Cards {
            fill_round_rect(&mut pm, sx, 3.0, sw, h as f32 - 6.0, 6.0, rgba(if pal.is_light { 0x000000 } else { 0xFFFFFF }, mul_alpha(14, ma)));
            fill_rect(&mut pm, sx, 7.0, 2.5, h as f32 - 14.0, rgba(slot.accent, mul_alpha(220, ma)));
        }

        // Underlay visuals behind text
        if slot.graph_on {
            let fa = mul_alpha(cfg.graph_fill_alpha, ma);
            if slot.graph_style == SensorGraphStyle::UnderlayVertical {
                let bh = ((slot.pct / 100.0).clamp(0.0, 1.0) * (h as f32 - 10.0)).max(2.0);
                fill_round_rect(&mut pm, sx - 2.0, h as f32 - 5.0 - bh, sw + 4.0, bh, 4.0, rgba(slot.accent, fa));
            } else if slot.graph_style == SensorGraphStyle::UnderlayHorizontal {
                let bw = ((slot.pct / 100.0).clamp(0.0, 1.0) * (sw + 4.0)).max(2.0);
                fill_round_rect(&mut pm, sx - 2.0, 5.0, bw, h as f32 - 10.0, 4.0, rgba(slot.accent, fa));
            }
        }

        let inner_x = if matches!(cfg.style, DisplayStyle::Pills | DisplayStyle::Cards) { sx + 6.0 } else { sx };
        let mut tx = inner_x;
        if cfg.show_accent_dots && slot.kind != SlotKind::Net && slot.kind != SlotKind::NetPeak {
            fill_circle(&mut pm, tx + 2.5, h as f32 * 0.5, 2.5, rgba(slot.accent, ma));
            tx += 8.0;
        }
        if slot.kind == SlotKind::Battery && cfg.battery_use_icon {
            draw_battery_icon(&mut pm, tx, (h as f32 - 10.0) * 0.5, 14.0, 10.0, snap.battery_percent, rgba(slot.accent, ma), rgba(pal.background, bg_a));
            tx += 18.0;
        }

        let is_net = slot.kind == SlotKind::Net || slot.kind == SlotKind::NetPeak;
        let val_col = if cfg.threshold_coloring && matches!(slot.kind, SlotKind::Cpu | SlotKind::Ram | SlotKind::Gpu | SlotKind::CpuTemp | SlotKind::GpuTemp | SlotKind::DiskUtil | SlotKind::Fps | SlotKind::Ping | SlotKind::Battery) {
            if slot.accent == pal.warn || slot.accent == pal.crit || slot.kind == SlotKind::Fps || slot.kind == SlotKind::Ping || slot.kind == SlotKind::Battery {
                slot.accent
            } else {
                pal.text
            }
        } else {
            pal.text
        };

        if cfg.style == DisplayStyle::Gauges && !is_net {
            let r = ((h as f32 - 14.0) * 0.5).clamp(8.0, 12.0);
            let cx = tx + r + 1.0;
            let cy = h as f32 * 0.5;
            stroke_arc(&mut pm, cx, cy, r, 135.0, 270.0, 2.6, rgba(pal.border, mul_alpha(70, ma)));
            let swp = (slot.pct / 100.0).clamp(0.0, 1.0) * 270.0;
            stroke_arc(&mut pm, cx, cy, r, 135.0, swp, 2.6, rgba(slot.accent, ma));
            tx += r * 2.0 + 6.0;
        }

        // Text drawing
        if is_net {
            if matches!(cfg.style, DisplayStyle::Inline | DisplayStyle::MinimalText) {
                let sz = (val_sz - 1.0).max(9.0);
                let ty = (h as f32 - sz) * 0.5 - 1.0;
                draw_arrow_down(&mut pm, tx + 3.5, h as f32 * 0.5 - 0.5, 8.5, rgba(pal.net_down, txt_a));
                draw_text(&mut pm, f_val, sz, tx + 10.5, ty, &slot.top_val, pal.net_down, txt_a);
                let w1 = 10.5 + measure_text(f_val, sz, &slot.top_val) + 8.0;
                draw_arrow_up(&mut pm, tx + w1 + 3.5, h as f32 * 0.5 - 0.5, 8.5, rgba(pal.net_up, txt_a));
                draw_text(&mut pm, f_val, sz, tx + w1 + 10.5, ty, &slot.bot_val, pal.net_up, txt_a);
            } else {
                let sz = (val_sz - 1.5).max(9.5);
                let top_y = (h as f32 * 0.5) - sz - 1.0;
                let bot_y = (h as f32 * 0.5) + 1.5;
                draw_arrow_down(&mut pm, tx + 3.5, top_y + sz * 0.52, 8.0, rgba(pal.net_down, txt_a));
                draw_text(&mut pm, f_val, sz, tx + 10.5, top_y, &slot.top_val, pal.net_down, txt_a);
                draw_arrow_up(&mut pm, tx + 3.5, bot_y + sz * 0.52, 8.0, rgba(pal.net_up, txt_a));
                draw_text(&mut pm, f_val, sz, tx + 10.5, bot_y, &slot.bot_val, pal.net_up, txt_a);
            }
        } else if matches!(cfg.style, DisplayStyle::Inline | DisplayStyle::MinimalText) {
            let cy_lbl = (h as f32 - lbl_sz) * 0.5;
            let cy_val = (h as f32 - val_sz) * 0.5 - 1.0;
            if slot.show_label {
                draw_text(&mut pm, &fonts.regular, lbl_sz, tx, cy_lbl, &slot.label, pal.label, lbl_a);
                tx += measure_text(&fonts.regular, lbl_sz, &slot.label) + 4.0;
            }
            draw_text(&mut pm, f_val, val_sz, tx, cy_val, &slot.top_val, val_col, txt_a);
        } else if slot.show_label {
            let top_y = 5.0;
            let bot_y = (h as f32 - val_sz - 6.0).max(top_y + lbl_sz + 1.0);
            draw_text(&mut pm, &fonts.regular, lbl_sz, tx, top_y, &slot.label, pal.label, lbl_a);
            draw_text(&mut pm, f_val, val_sz, tx, bot_y, &slot.top_val, val_col, txt_a);
        } else {
            let cy_val = (h as f32 - val_sz) * 0.5 - 1.0;
            draw_text(&mut pm, f_val, val_sz, tx, cy_val, &slot.top_val, val_col, txt_a);
        }

        // Mini progress bar style (global Bars style OR per-sensor BottomBar)
        if cfg.style == DisplayStyle::Bars || (slot.graph_on && slot.graph_style == SensorGraphStyle::BottomBar) {
            let by = h as f32 - 4.0;
            fill_round_rect(&mut pm, sx, by, sw, 2.5, 1.2, rgba(pal.border, mul_alpha(55, ma)));
            let fw = (sw * (slot.pct / 100.0).clamp(0.0, 1.0)).max(2.0);
            fill_round_rect(&mut pm, sx, by, fw, 2.5, 1.2, rgba(slot.accent, ma));
        }

        // VerticalBars global mode
        if cfg.style == DisplayStyle::VerticalBars && !slot.graph_on {
            let bx = sx + sw - cfg.vbar_width;
            fill_round_rect(&mut pm, bx, 6.0, cfg.vbar_width, h as f32 - 12.0, 2.0, rgba(pal.border, mul_alpha(45, ma)));
            let bh = ((h as f32 - 12.0) * (slot.pct / 100.0).clamp(0.0, 1.0)).max(2.0);
            fill_round_rect(&mut pm, bx, h as f32 - 6.0 - bh, cfg.vbar_width, bh, 2.0, rgba(slot.accent, ma));
        }

        // Per-sensor side visuals (Histogram, VerticalBar, Circular, HorizontalBar)
        if slot.graph_on {
            let fa = mul_alpha(cfg.graph_fill_alpha, ma);
            let sa = mul_alpha(cfg.graph_stroke_alpha, ma);
            match slot.graph_style {
                SensorGraphStyle::Histogram => {
                    let gx = sx + sw - cfg.graph_width;
                    let gy = 6.0;
                    let gw = cfg.graph_width;
                    let gh = (h as f32 - 12.0).max(12.0);
                    if cfg.graph_show_frame {
                        fill_round_rect(&mut pm, gx, gy, gw, gh, 4.0, rgba(if pal.is_light { 0x000000 } else { 0xFFFFFF }, mul_alpha(12, ma)));
                        stroke_round_rect(&mut pm, gx, gy, gw, gh, 4.0, 0.8, rgba(pal.border, mul_alpha(38, ma)));
                    }
                    let (vals, mx): (Vec<f32>, f32) = match slot.kind {
                        SlotKind::Cpu => (snap.hist_cpu.iter().copied().collect(), 100.0),
                        SlotKind::Ram => (snap.hist_ram.iter().copied().collect(), 100.0),
                        SlotKind::Gpu => (snap.hist_gpu.iter().copied().collect(), 100.0),
                        SlotKind::CpuTemp => (snap.hist_cpu_temp.iter().copied().collect(), 105.0),
                        SlotKind::DiskUtil => (snap.hist_disk.iter().copied().collect(), 100.0),
                        SlotKind::Fps => {
                            let v: Vec<f32> = snap.hist_fps.iter().copied().collect();
                            let m = v.iter().copied().fold(60.0f32, f32::max).max(120.0) * 1.15;
                            (v, m)
                        }
                        SlotKind::Net | SlotKind::NetPeak => {
                            let v: Vec<f32> = snap.hist_down.iter().map(|&d| d as f32).collect();
                            let m = v.iter().copied().fold(10240.0f32, f32::max);
                            (v, m)
                        }
                        _ => (vec![slot.pct; 8], 100.0),
                    };
                    draw_sparkline(&mut pm, &vals, mx, gx + 1.5, gy + 1.5, gw - 3.0, gh - 3.0, slot.accent, sa, fa, cfg.graph_line_width, slot.hist_variant);
                }
                SensorGraphStyle::VerticalBar => {
                    let bx = sx + sw - cfg.vbar_width;
                    fill_round_rect(&mut pm, bx, 6.0, cfg.vbar_width, h as f32 - 12.0, 2.0, rgba(pal.border, mul_alpha(50, ma)));
                    let bh = ((h as f32 - 12.0) * (slot.pct / 100.0).clamp(0.0, 1.0)).max(2.0);
                    fill_round_rect(&mut pm, bx, h as f32 - 6.0 - bh, cfg.vbar_width, bh, 2.0, rgba(slot.accent, ma));
                }
                SensorGraphStyle::Circular => {
                    let r = 8.0;
                    let cx = sx + sw - r - 1.0;
                    let cy = h as f32 * 0.5;
                    stroke_arc(&mut pm, cx, cy, r, 0.0, 360.0, 2.2, rgba(pal.border, mul_alpha(60, ma)));
                    stroke_arc(&mut pm, cx, cy, r, -90.0, (slot.pct / 100.0).clamp(0.0, 1.0) * 360.0, 2.2, rgba(slot.accent, ma));
                }
                SensorGraphStyle::HorizontalBar => {
                    let bx = sx + sw - 26.0;
                    let by = (h as f32 - 5.0) * 0.5;
                    fill_round_rect(&mut pm, bx, by, 26.0, 5.0, 2.5, rgba(pal.border, mul_alpha(50, ma)));
                    let fw = (26.0 * (slot.pct / 100.0).clamp(0.0, 1.0)).max(2.0);
                    fill_round_rect(&mut pm, bx, by, fw, 5.0, 2.5, rgba(slot.accent, ma));
                }
                _ => {}
            }
        }

        // Separator
        if cfg.show_separators && i + 1 < n && !matches!(cfg.style, DisplayStyle::Pills | DisplayStyle::Cards) {
            let sep_x = sx + sw + cfg.metric_gap * 0.5;
            draw_line(&mut pm, sep_x, 9.0, sep_x, h as f32 - 9.0, 1.0, rgba(pal.border, mul_alpha(48, ma)));
        }

        x += sw + cfg.metric_gap;
    }

    pm
}

// ---------------- Live Dashboard Popup ----------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashCard {
    Cpu,
    Ram,
    Gpu,
    Net,
}

pub struct DashLayout {
    pub w: u32,
    pub h: u32,
    pub card_cpu: (f32, f32, f32, f32),
    pub card_ram: (f32, f32, f32, f32),
    pub card_gpu: (f32, f32, f32, f32),
    pub card_net: (f32, f32, f32, f32),
    pub btn_sysmon: (f32, f32, f32, f32),
    pub btn_netmgr: (f32, f32, f32, f32),
    pub btn_settings: (f32, f32, f32, f32),
}

pub fn dash_layout() -> DashLayout {
    let w = 368.0f32;
    let h = 488.0f32;
    let pad = 14.0;
    let gap = 10.0;
    let cw = (w - pad * 2.0 - gap) * 0.5;
    let ch = 88.0;
    let y0 = 38.0;
    let by = h - 44.0;
    DashLayout {
        w: w as u32,
        h: h as u32,
        card_cpu: (pad, y0, cw, ch),
        card_ram: (pad + cw + gap, y0, cw, ch),
        card_gpu: (pad, y0 + ch + gap, cw, ch),
        card_net: (pad + cw + gap, y0 + ch + gap, cw, ch),
        btn_sysmon: (pad, by, 186.0, 32.0),
        btn_netmgr: (pad + 186.0 + 8.0, by, 108.0, 32.0),
        btn_settings: (w - pad - 34.0, by, 34.0, 32.0),
    }
}

pub fn render_dashboard(
    cfg: &AppConfig,
    snap: &Snapshot,
    store: &UsageStore,
    fonts: &Fonts,
    selected: DashCard,
) -> Pixmap {
    let l = dash_layout();
    let pal = if cfg.popup_match_theme { cfg.effective_colors() } else { crate::config::palette_for(crate::config::ThemePreset::Obsidian) };
    let mut pm = Pixmap::new(l.w, l.h).expect("dash pixmap");

    let card_bg = if pal.is_light { 0xE8ECF2 } else { 0x181B24 };
    let border_rgb = if pal.is_light { 0x1E293B } else { 0xFFFFFF };
    fill_round_rect(&mut pm, 0.5, 0.5, l.w as f32 - 1.0, l.h as f32 - 1.0, 14.0, rgba(pal.background, 244));
    stroke_round_rect(&mut pm, 0.5, 0.5, l.w as f32 - 1.0, l.h as f32 - 1.0, 14.0, 1.0, rgba(border_rgb, 34));

    // Header
    draw_text(&mut pm, &fonts.bold, 15.0, 15.0, 11.0, "Tmonitor Live Dashboard", pal.text, 255);
    draw_text_right(&mut pm, &fonts.regular, 11.0, l.w as f32 - 15.0, 14.0, &format!("Up {}", format_uptime(snap.uptime_secs)), pal.label, 235);

    // 2x2 KPI Cards
    let draw_card = |pm: &mut Pixmap, rect: (f32, f32, f32, f32), sel: bool, title: &str, val: &str, sub: &str, col: u32, hist: &[f32], mx: f32| {
        let (x, y, w, h) = rect;
        fill_round_rect(pm, x, y, w, h, 10.0, rgba(card_bg, 225));
        if sel {
            stroke_round_rect(pm, x, y, w, h, 10.0, 1.6, rgba(col, 240));
        } else {
            stroke_round_rect(pm, x, y, w, h, 10.0, 1.0, rgba(border_rgb, 24));
        }
        draw_text(pm, &fonts.bold, 11.0, x + 10.0, y + 8.0, title, col, 255);
        draw_text_right(pm, &fonts.bold, 16.0, x + w - 10.0, y + 5.0, val, col, 255);
        draw_text(pm, &fonts.regular, 10.0, x + 10.0, y + 27.0, sub, pal.label, 235);
        draw_sparkline(pm, hist, mx, x + 8.0, y + 46.0, w - 16.0, 34.0, col, 235, 58, 1.6, 0);
    };

    let cpu_sub = if let Some(tc) = snap.cpu_temp_c {
        format!("{} · {}", short_str(&snap.cpu_name, 16), format_temp(tc, cfg.temp_fahrenheit))
    } else {
        short_str(&snap.cpu_name, 22)
    };
    let cpu_h: Vec<f32> = snap.hist_cpu.iter().copied().collect();
    draw_card(&mut pm, l.card_cpu, selected == DashCard::Cpu, "CPU", &format!("{:.0}%", snap.cpu_total), &cpu_sub, pal.cpu, &cpu_h, 100.0);

    let ram_h: Vec<f32> = snap.hist_ram.iter().copied().collect();
    let ram_sub = format!("{:.1} / {:.1} GB", snap.ram_used_gb, snap.ram_total_gb);
    draw_card(&mut pm, l.card_ram, selected == DashCard::Ram, "RAM", &format!("{:.0}%", snap.ram_pct), &ram_sub, pal.ram, &ram_h, 100.0);

    let gpu_h: Vec<f32> = snap.hist_gpu.iter().copied().collect();
    let gpu_val = if snap.gpu_available { format!("{:.0}%", snap.gpu_util) } else { "N/A".into() };
    let gpu_sub = if snap.gpu_available {
        let pw = snap.gpu_power_w.map(|p| format!(" · {:.0}W", p)).unwrap_or_default();
        format!("{} · {:.1}/{:.0}G{}", short_str(&snap.gpu_name, 9), snap.gpu_vram_used_gb, snap.gpu_vram_total_gb, pw)
    } else {
        "No active GPU sensor".into()
    };
    draw_card(&mut pm, l.card_gpu, selected == DashCard::Gpu, "GPU", &gpu_val, &gpu_sub, pal.gpu, &gpu_h, 100.0);

    let net_h: Vec<f32> = snap.hist_down.iter().map(|&d| d as f32).collect();
    let net_mx = net_h.iter().copied().fold(10240.0f32, f32::max);
    let net_sub = format!("{} · Up {}", short_str(&snap.net_adapter_name, 12), format_speed(snap.net_up_bps, cfg.net_unit, 0));
    draw_card(&mut pm, l.card_net, selected == DashCard::Net, "NET", &format_speed(snap.net_down_bps, cfg.net_unit, 1), &net_sub, pal.net_down, &net_h, net_mx);
    draw_arrow_down(&mut pm, l.card_net.0 + 38.0, l.card_net.1 + 13.5, 7.5, rgba(pal.net_down, 255));

    // Logical Cores card
    let cy = 232.0;
    let cw = l.w as f32 - 28.0;
    fill_round_rect(&mut pm, 14.0, cy, cw, 54.0, 10.0, rgba(card_bg, 225));
    stroke_round_rect(&mut pm, 14.0, cy, cw, 54.0, 10.0, 1.0, rgba(border_rgb, 24));
    let nc = snap.cpu_cores.len().max(1);
    draw_text(&mut pm, &fonts.regular, 10.5, 24.0, cy + 7.0, &format!("Logical Cores ({nc}) · Click card above to switch list"), pal.label, 235);
    let gap = 3.0;
    let bw = ((cw - 20.0 - (nc - 1) as f32 * gap) / nc as f32).max(4.0);
    for (i, &cv) in snap.cpu_cores.iter().enumerate() {
        let bx = 24.0 + i as f32 * (bw + gap);
        let by = cy + 25.0;
        let bh = 21.0;
        fill_rect(&mut pm, bx, by, bw, bh, rgba(border_rgb, 24));
        let fh = (bh * (cv / 100.0).clamp(0.0, 1.0)).max(2.0);
        let col = threshold_color(cfg, &pal, cv, pal.cpu);
        fill_rect(&mut pm, bx, by + bh - fh, bw, fh, rgba(col, 240));
    }

    // Processes / Selected detail list
    let py = 296.0;
    let ph = 122.0;
    fill_round_rect(&mut pm, 14.0, py, cw, ph, 10.0, rgba(card_bg, 225));
    stroke_round_rect(&mut pm, 14.0, py, cw, ph, 10.0, 1.0, rgba(border_rgb, 24));
    let list_title = match selected {
        DashCard::Cpu => "Top Processes (Max CPU)",
        DashCard::Ram => "Top Processes (Memory)",
        DashCard::Gpu => "GPU & VRAM Status",
        DashCard::Net => "Active Network Apps",
    };
    draw_text(&mut pm, &fonts.regular, 10.5, 24.0, py + 8.0, list_title, pal.label, 235);
    draw_text_right(
        &mut pm,
        &fonts.regular,
        9.5,
        14.0 + cw - 10.0,
        py + 9.0,
        &format!("D {}  U {}", format_bytes_total(snap.net_session_rx), format_bytes_total(snap.net_session_tx)),
        pal.label,
        220,
    );

    match selected {
        DashCard::Net => {
            for (i, (app, conns)) in snap.active_net_apps.iter().take(5).enumerate() {
                let ry = py + 29.0 + i as f32 * 17.5;
                draw_text(&mut pm, &fonts.bold, 11.0, 24.0, ry, &short_str(app, 22), pal.text, 245);
                draw_text_right(&mut pm, &fonts.regular, 10.5, 14.0 + cw - 10.0, ry, &format!("{conns} sockets"), pal.net_down, 230);
            }
            if snap.ping_ms >= 0 {
                draw_text(&mut pm, &fonts.regular, 10.0, 24.0, py + ph - 17.0, &format!("Live Ping ({}): {} ms", cfg.ping_host, snap.ping_ms), pal.ram, 230);
            }
        }
        DashCard::Gpu => {
            let lines = [
                ("Adapter", snap.gpu_name.clone()),
                ("Utilization", format!("{:.0}%", snap.gpu_util)),
                ("VRAM", format!("{:.2} / {:.1} GB", snap.gpu_vram_used_gb, snap.gpu_vram_total_gb)),
                ("Temperature", snap.gpu_temp_c.map(|t| format_temp(t, cfg.temp_fahrenheit)).unwrap_or_else(|| "N/A".into())),
                ("Power Draw", snap.gpu_power_w.map(|w| format!("{:.1} W", w)).unwrap_or_else(|| "N/A".into())),
            ];
            for (i, (k, v)) in lines.iter().enumerate() {
                let ry = py + 29.0 + i as f32 * 17.5;
                draw_text(&mut pm, &fonts.regular, 11.0, 24.0, ry, k, pal.label, 230);
                draw_text_right(&mut pm, &fonts.bold, 11.0, 14.0 + cw - 10.0, ry, v, pal.text, 245);
            }
        }
        _ => {
            let mut procs = snap.top_procs.clone();
            if selected == DashCard::Ram {
                procs.sort_by(|a, b| b.mem_mb.partial_cmp(&a.mem_mb).unwrap_or(std::cmp::Ordering::Equal));
            }
            for (i, pr) in procs.iter().take(5).enumerate() {
                let ry = py + 29.0 + i as f32 * 17.5;
                draw_text(&mut pm, &fonts.bold, 11.0, 24.0, ry, &short_str(&pr.name, 22), pal.text, 245);
                draw_text_right(
                    &mut pm,
                    &fonts.regular,
                    10.5,
                    14.0 + cw - 10.0,
                    ry,
                    &format!("{:.1}% · {:.0} MB", pr.cpu_pct, pr.mem_mb),
                    pal.label,
                    230,
                );
            }
        }
    }

    // Bottom corner Screen time / Clicks
    let mut meta_parts = Vec::new();
    if cfg.show_screen_time {
        meta_parts.push(format!("Screen {}", format_uptime(store.today_screen_secs())));
    }
    if cfg.show_click_count {
        meta_parts.push(format!("Clicks {}", store.today_clicks()));
    }
    if !meta_parts.is_empty() {
        draw_text_right(&mut pm, &fonts.regular, 10.0, l.w as f32 - 15.0, py + ph + 7.0, &meta_parts.join(" · "), pal.label, 215);
    }

    // Action buttons
    let draw_btn = |pm: &mut Pixmap, rect: (f32, f32, f32, f32), text: &str| {
        let (x, y, w, h) = rect;
        fill_round_rect(pm, x, y, w, h, 8.0, rgba(card_bg, 240));
        stroke_round_rect(pm, x, y, w, h, 8.0, 1.0, rgba(border_rgb, 36));
        let tw = measure_text(&fonts.bold, 11.5, text);
        draw_text(pm, &fonts.bold, 11.5, x + (w - tw) * 0.5, y + 9.0, text, pal.text, 255);
    };
    draw_btn(&mut pm, l.btn_sysmon, "System Monitor");
    draw_btn(&mut pm, l.btn_netmgr, "Net Manager");
    let (gx, gy, gw, gh) = l.btn_settings;
    fill_round_rect(&mut pm, gx, gy, gw, gh, 8.0, rgba(card_bg, 240));
    stroke_round_rect(&mut pm, gx, gy, gw, gh, 8.0, 1.0, rgba(border_rgb, 36));
    draw_gear_icon(&mut pm, gx + gw * 0.5, gy + gh * 0.5, 7.5, rgba(pal.text, 240));

    pm
}

// ---------------- Context Menu ----------------

pub fn menu_items(cfg: &AppConfig, paused: bool) -> Vec<(&'static str, bool)> {
    vec![
        ("Open Live Dashboard", false),
        ("Network Usage Manager", false),
        ("Settings...", false),
        ("System Monitor", false),
        (if cfg.lock_position { "✓ Lock Position" } else { "Lock Position" }, cfg.lock_position),
        (if paused { "✓ Pause Monitoring" } else { "Pause Monitoring" }, paused),
        ("Reset Net Counters", false),
        ("Exit Tmonitor", false),
    ]
}

pub fn render_menu(cfg: &AppConfig, fonts: &Fonts, paused: bool, hover: Option<usize>) -> Pixmap {
    let pal = cfg.effective_colors();
    let items = menu_items(cfg, paused);
    let w = 212u32;
    let item_h = 28.0;
    let h = (items.len() as f32 * item_h + 12.0) as u32;
    let mut pm = Pixmap::new(w, h).expect("menu pixmap");
    let border_rgb = if pal.is_light { 0x1E293B } else { 0xFFFFFF };
    fill_round_rect(&mut pm, 0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, 10.0, rgba(pal.background, 248));
    stroke_round_rect(&mut pm, 0.5, 0.5, w as f32 - 1.0, h as f32 - 1.0, 10.0, 1.0, rgba(border_rgb, 38));
    for (i, (lbl, _)) in items.iter().enumerate() {
        let y = 6.0 + i as f32 * item_h;
        if hover == Some(i) {
            fill_round_rect(&mut pm, 6.0, y, w as f32 - 12.0, item_h - 2.0, 6.0, rgba(pal.cpu, 48));
        }
        let col = if i + 1 == items.len() { pal.crit } else { pal.text };
        draw_text(&mut pm, &fonts.regular, 12.0, 14.0, y + 6.0, lbl, col, 255);
    }
    pm
}

fn short_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        s.chars().take(max_chars).collect()
    }
}
