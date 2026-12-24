use std::f32::consts::PI;

use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1PathGeometry, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

use crate::config::{
    AppConfig, DiskLayoutMode, DisplayStyle, GpuFormat, HistogramVariant, MiniGraphMode, RamFormat,
    SensorGraphStyle, SensorProfile, ThemeColors,
};
use crate::metrics::{format_bytes_total, format_speed, Snapshot};

pub fn color_f(rgb: u32, alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb & 0xFF) as f32 / 255.0,
        a: alpha,
    }
}

pub fn format_temp(c: f32, fahrenheit: bool) -> String {
    if fahrenheit {
        format!("{:.0}°F", c * 9.0 / 5.0 + 32.0)
    } else {
        format!("{:.0}°C", c)
    }
}

pub fn format_temp_short(c: f32, fahrenheit: bool) -> String {
    if fahrenheit {
        format!("{:.0}°F", c * 9.0 / 5.0 + 32.0)
    } else {
        format!("{:.0}°", c)
    }
}

pub fn blend_threshold_color(base: u32, pct: f32, cfg: &AppConfig, colors: &ThemeColors) -> u32 {
    if !cfg.threshold_coloring {
        return base;
    }
    if pct >= cfg.crit_threshold {
        colors.crit
    } else if pct >= cfg.warn_threshold {
        colors.warn
    } else {
        base
    }
}

fn shade_rgb(rgb: u32, delta: i32) -> u32 {
    let r = (((rgb >> 16) & 0xFF) as i32 + delta).clamp(0, 255) as u32;
    let g = (((rgb >> 8) & 0xFF) as i32 + delta).clamp(0, 255) as u32;
    let b = ((rgb & 0xFF) as i32 + delta).clamp(0, 255) as u32;
    (r << 16) | (g << 8) | b
}

pub struct LayeredSurface {
    pub d2d_factory: ID2D1Factory,
    pub dwrite_factory: IDWriteFactory,
    pub rt: ID2D1DCRenderTarget,
    pub mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: windows::Win32::Graphics::Gdi::HGDIOBJ,
    pub width: i32,
    pub height: i32,
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.0.is_null() {
                SelectObject(self.mem_dc, self.old_bitmap);
                let _ = DeleteObject(self.bitmap);
            }
            if !self.mem_dc.0.is_null() {
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

impl LayeredSurface {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = d2d_factory
                .CreateDCRenderTarget(&props)
                .map_err(|e| format!("CreateDCRenderTarget: {e}"))?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let mem_dc = CreateCompatibleDC(None);
            Ok(Self {
                d2d_factory,
                dwrite_factory,
                rt,
                mem_dc,
                bitmap: HBITMAP::default(),
                old_bitmap: windows::Win32::Graphics::Gdi::HGDIOBJ::default(),
                width: 0,
                height: 0,
            })
        }
    }

    pub fn ensure_size(&mut self, w: i32, h: i32) -> bool {
        let w = w.max(8);
        let h = h.max(8);
        if self.width == w && self.height == h && !self.bitmap.0.is_null() {
            return true;
        }
        unsafe {
            if !self.bitmap.0.is_null() {
                SelectObject(self.mem_dc, self.old_bitmap);
                let _ = DeleteObject(self.bitmap);
                self.bitmap = HBITMAP::default();
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                return false;
            };
            self.old_bitmap = SelectObject(self.mem_dc, bmp);
            self.bitmap = bmp;
            self.width = w;
            self.height = h;
            let rc = RECT { left: 0, top: 0, right: w, bottom: h };
            self.rt.BindDC(self.mem_dc, &rc).is_ok()
        }
    }

    pub fn make_brush(&self, rgb: u32, alpha: f32) -> Option<ID2D1SolidColorBrush> {
        unsafe {
            let rt: ID2D1RenderTarget = self.rt.cast().ok()?;
            rt.CreateSolidColorBrush(&color_f(rgb, alpha), None).ok()
        }
    }

    pub fn make_text_format(&self, family: &str, size: f32, weight: i32, align: i32) -> Option<IDWriteTextFormat> {
        let w = match weight {
            2 => DWRITE_FONT_WEIGHT_BOLD,
            1 => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            3 => DWRITE_FONT_WEIGHT_MEDIUM,
            _ => DWRITE_FONT_WEIGHT_NORMAL,
        };
        let fam = HSTRING::from(family);
        let loc = HSTRING::from("en-us");
        unsafe {
            let fmt = self
                .dwrite_factory
                .CreateTextFormat(&fam, None, w, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &loc)
                .ok()?;
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let ta = match align {
                1 => DWRITE_TEXT_ALIGNMENT_CENTER,
                2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            };
            let _ = fmt.SetTextAlignment(ta);
            Some(fmt)
        }
    }

    /// Exact DirectWrite text width measurement — eliminates all wasted gap after text!
    pub fn measure_text_w(&self, text: &str, fmt: &IDWriteTextFormat) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            if let Ok(layout) = self.dwrite_factory.CreateTextLayout(&wide, fmt, 1000.0, 100.0) {
                let mut m = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut m).is_ok() {
                    return m.widthIncludingTrailingWhitespace.ceil();
                }
            }
        }
        text.len() as f32 * 6.0
    }

    pub fn draw_text(&self, text: &str, fmt: &IDWriteTextFormat, rect: D2D_RECT_F, brush: &ID2D1SolidColorBrush) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.rt.DrawText(&wide, fmt, &rect, brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }

    pub fn draw_sparkline(&self, values: &[f32], max_val: f32, rect: D2D_RECT_F, rgb: u32, stroke_alpha: f32, fill_alpha: f32, stroke_width: f32) {
        if values.len() < 2 || max_val <= 0.0001 {
            return;
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        let step = w / (values.len() - 1) as f32;
        unsafe {
            if fill_alpha > 0.005 {
                if let Ok(geom) = self.d2d_factory.CreatePathGeometry() {
                    if let Ok(sink) = geom.Open() {
                        let y0 = rect.bottom - ((values[0] / max_val).clamp(0.0, 1.0) * h);
                        sink.BeginFigure(D2D_POINT_2F { x: rect.left, y: rect.bottom }, D2D1_FIGURE_BEGIN_FILLED);
                        sink.AddLine(D2D_POINT_2F { x: rect.left, y: y0 });
                        for (i, &v) in values.iter().enumerate().skip(1) {
                            sink.AddLine(D2D_POINT_2F {
                                x: rect.left + i as f32 * step,
                                y: rect.bottom - ((v / max_val).clamp(0.0, 1.0) * h),
                            });
                        }
                        sink.AddLine(D2D_POINT_2F { x: rect.right, y: rect.bottom });
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok() {
                            if let Some(brush) = self.make_brush(rgb, fill_alpha) {
                                let g: &ID2D1PathGeometry = &geom;
                                self.rt.FillGeometry(g, &brush, None);
                            }
                        }
                    }
                }
            }
            if stroke_alpha > 0.005 {
                if let Ok(geom) = self.d2d_factory.CreatePathGeometry() {
                    if let Ok(sink) = geom.Open() {
                        let y0 = rect.bottom - ((values[0] / max_val).clamp(0.0, 1.0) * h);
                        sink.BeginFigure(D2D_POINT_2F { x: rect.left, y: y0 }, D2D1_FIGURE_BEGIN_HOLLOW);
                        for (i, &v) in values.iter().enumerate().skip(1) {
                            sink.AddLine(D2D_POINT_2F {
                                x: rect.left + i as f32 * step,
                                y: rect.bottom - ((v / max_val).clamp(0.0, 1.0) * h),
                            });
                        }
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        if sink.Close().is_ok() {
                            if let Some(brush) = self.make_brush(rgb, stroke_alpha) {
                                let sp = D2D1_STROKE_STYLE_PROPERTIES {
                                    startCap: D2D1_CAP_STYLE_ROUND,
                                    endCap: D2D1_CAP_STYLE_ROUND,
                                    lineJoin: D2D1_LINE_JOIN_ROUND,
                                    ..Default::default()
                                };
                                let ss = self.d2d_factory.CreateStrokeStyle(&sp, None).ok();
                                let g: &ID2D1PathGeometry = &geom;
                                self.rt.DrawGeometry(g, &brush, stroke_width, ss.as_ref());
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn draw_sparkline_styled(
        &self,
        values: &[f32],
        max_val: f32,
        rect: D2D_RECT_F,
        rgb: u32,
        stroke_alpha: f32,
        fill_alpha: f32,
        stroke_width: f32,
        variant: HistogramVariant,
    ) {
        if values.is_empty() || max_val <= 0.0001 {
            return;
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        match variant {
            HistogramVariant::FilledArea => {
                self.draw_sparkline(values, max_val, rect, rgb, stroke_alpha, fill_alpha, stroke_width);
            }
            HistogramVariant::LineOnly => {
                self.draw_sparkline(values, max_val, rect, rgb, stroke_alpha, 0.0, stroke_width);
            }
            HistogramVariant::MiniBars => {
                let n = values.len().min(18);
                let start = values.len().saturating_sub(n);
                let slice = &values[start..];
                let bw = (w / slice.len() as f32).max(1.5);
                if let Some(b) = self.make_brush(rgb, fill_alpha.max(0.35)) {
                    unsafe {
                        for (i, &v) in slice.iter().enumerate() {
                            let bh = ((v / max_val).clamp(0.04, 1.0)) * h;
                            let bx = rect.left + i as f32 * bw;
                            self.rt.FillRectangle(
                                &D2D_RECT_F {
                                    left: bx,
                                    top: rect.bottom - bh,
                                    right: (bx + bw - 0.8).max(bx + 0.8),
                                    bottom: rect.bottom,
                                },
                                &b,
                            );
                        }
                    }
                }
            }
            HistogramVariant::DotPlot => {
                let n = values.len().min(16);
                let start = values.len().saturating_sub(n);
                let slice = &values[start..];
                let step = if slice.len() > 1 { w / (slice.len() - 1) as f32 } else { 0.0 };
                if let Some(b) = self.make_brush(rgb, stroke_alpha) {
                    unsafe {
                        for (i, &v) in slice.iter().enumerate() {
                            let cx = rect.left + i as f32 * step;
                            let cy = rect.bottom - ((v / max_val).clamp(0.0, 1.0)) * h;
                            self.rt.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: D2D_POINT_2F { x: cx, y: cy },
                                    radiusX: stroke_width.max(1.1),
                                    radiusY: stroke_width.max(1.1),
                                },
                                &b,
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn draw_arc_gauge(&self, cx: f32, cy: f32, r: f32, pct: f32, rgb: u32, track_rgb: u32, stroke_w: f32, alpha: f32) {
        unsafe {
            // Track circle
            if let Some(tb) = self.make_brush(track_rgb, 0.22 * alpha) {
                self.rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r, radiusY: r }, &tb, stroke_w, None);
            }
            let frac = (pct / 100.0).clamp(0.02, 0.995);
            let a0 = -PI * 0.5;
            let a1 = a0 + frac * 2.0 * PI;
            let p0 = D2D_POINT_2F { x: cx + r * a0.cos(), y: cy + r * a0.sin() };
            let p1 = D2D_POINT_2F { x: cx + r * a1.cos(), y: cy + r * a1.sin() };
            if let Ok(geom) = self.d2d_factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: p1,
                        size: D2D_SIZE_F { width: r, height: r },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: if frac > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    if sink.Close().is_ok() {
                        if let Some(ab) = self.make_brush(rgb, alpha) {
                            let sp = D2D1_STROKE_STYLE_PROPERTIES {
                                startCap: D2D1_CAP_STYLE_ROUND,
                                endCap: D2D1_CAP_STYLE_ROUND,
                                ..Default::default()
                            };
                            let ss = self.d2d_factory.CreateStrokeStyle(&sp, None).ok();
                            let g: &ID2D1PathGeometry = &geom;
                            self.rt.DrawGeometry(g, &ab, stroke_w, ss.as_ref());
                        }
                    }
                }
            }
        }
    }

    pub fn draw_battery_icon(&self, x: f32, y: f32, w: f32, h: f32, pct: u8, charging: bool, rgb: u32, alpha: f32) {
        unsafe {
            let body_w = w - 2.5;
            if let Some(b) = self.make_brush(rgb, alpha) {
                self.rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: x, top: y, right: x + body_w, bottom: y + h },
                        radiusX: 1.5,
                        radiusY: 1.5,
                    },
                    &b,
                    1.0,
                    None,
                );
                // Positive terminal cap
                self.rt.FillRectangle(
                    &D2D_RECT_F { left: x + body_w + 0.5, top: y + h * 0.3, right: x + w, bottom: y + h * 0.7 },
                    &b,
                );
                let inner_w = (body_w - 3.0) * (pct as f32 / 100.0).clamp(0.08, 1.0);
                let fill_col = if charging { 0x34D399 } else if pct <= 20 { 0xF87171 } else { rgb };
                if let Some(fb) = self.make_brush(fill_col, alpha) {
                    self.rt.FillRectangle(
                        &D2D_RECT_F { left: x + 1.5, top: y + 1.5, right: x + 1.5 + inner_w, bottom: y + h - 1.5 },
                        &fb,
                    );
                }
            }
        }
    }

    /// Minimal crisp vector gear icon (pure Direct2D geometry!)
    pub fn draw_gear_icon(&self, cx: f32, cy: f32, r: f32, rgb: u32, alpha: f32) {
        unsafe {
            if let Some(b) = self.make_brush(rgb, alpha) {
                let teeth = 8;
                let sp = D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    ..Default::default()
                };
                let ss = self.d2d_factory.CreateStrokeStyle(&sp, None).ok();
                for i in 0..teeth {
                    let ang = (i as f32 / teeth as f32) * 2.0 * PI;
                    let p0 = D2D_POINT_2F { x: cx + (r * 0.62) * ang.cos(), y: cy + (r * 0.62) * ang.sin() };
                    let p1 = D2D_POINT_2F { x: cx + r * ang.cos(), y: cy + r * ang.sin() };
                    self.rt.DrawLine(p0, p1, &b, 1.9, ss.as_ref());
                }
                self.rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r * 0.62, radiusY: r * 0.62 }, &b, 1.8, None);
                self.rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r * 0.25, radiusY: r * 0.25 }, &b, 1.4, None);
            }
        }
    }

    pub fn commit(&self, hwnd: HWND, screen_x: i32, screen_y: i32) {
        self.commit_alpha(hwnd, screen_x, screen_y, 255);
    }

    pub fn commit_alpha(&self, hwnd: HWND, screen_x: i32, screen_y: i32, alpha: u8) {
        unsafe {
            let pt_dst = POINT { x: screen_x, y: screen_y };
            let size = SIZE { cx: self.width, cy: self.height };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(hwnd, None, Some(&pt_dst), Some(&size), self.mem_dc, Some(&pt_src), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotKind {
    Cpu,
    Ram,
    Gpu,
    Net,
    ExtraTempCpu,
    ExtraTempGpu,
    ExtraVram,
    ExtraCpuPower,
    ExtraGpuPower,
    ExtraBattery,
    ExtraDiskUtil,
    ExtraDiskSpace,
    ExtraPing,
    ExtraNetPeak,
    ExtraFps,
}

fn slot_key(k: SlotKind) -> &'static str {
    match k {
        SlotKind::Cpu => "cpu",
        SlotKind::Ram => "ram",
        SlotKind::Gpu => "gpu",
        SlotKind::Net => "net",
        SlotKind::ExtraTempCpu => "cpu_temp",
        SlotKind::ExtraTempGpu => "gpu_temp",
        SlotKind::ExtraVram => "vram",
        SlotKind::ExtraCpuPower => "cpu_power",
        SlotKind::ExtraGpuPower => "gpu_power",
        SlotKind::ExtraBattery => "battery",
        SlotKind::ExtraDiskUtil => "disk_util",
        SlotKind::ExtraDiskSpace => "disk_space",
        SlotKind::ExtraPing => "ping",
        SlotKind::ExtraNetPeak => "net_peak",
        SlotKind::ExtraFps => "fps",
    }
}

fn get_profile(cfg: &AppConfig, kind: SlotKind) -> SensorProfile {
    cfg.sensor_profiles.get(slot_key(kind)).cloned().unwrap_or_default()
}

fn disk_matches_filter(label: &str, filter: &str) -> bool {
    let f = filter.trim();
    if f.is_empty() {
        return true;
    }
    let lu = label.to_ascii_uppercase();
    f.split(',').any(|tok| {
        let t = tok.trim().to_ascii_uppercase();
        if t.is_empty() { return false; }
        lu == t || lu.starts_with(&t)
    })
}

struct MetricSlot {
    kind: SlotKind,
    label: String,
    value_top: String,
    value_bot: String,
    accent: u32,
    pct: f32,
    is_net: bool,
    is_battery: bool,
    show_label: bool,
    show_text: bool,
    has_graph: bool,
    graph_style: SensorGraphStyle,
    hist_variant: HistogramVariant,
    stacked_bars: Vec<f32>, // used for DiskLayoutMode::Stacked / StackedHorizontal
    stacked_horiz: bool,
    text_w: f32,
    width: f32,
}

/// Strictly per-sensor: Sensor Config ALWAYS controls each sensor's visual,
/// regardless of which Display Style mode was picked first!
fn want_graph_for(kind: SlotKind, cfg: &AppConfig) -> bool {
    cfg.sensor_profiles
        .get(slot_key(kind))
        .map(|p| p.graph_enabled)
        .unwrap_or(false)
}

pub fn format_ram_value(snap: &Snapshot, cfg: &AppConfig) -> String {
    match cfg.ram_format {
        RamFormat::Percent => if cfg.decimals > 0 { format!("{:.1}%", snap.ram_percent) } else { format!("{:.0}%", snap.ram_percent) },
        RamFormat::UsedGb => format!("{:.1}G", snap.ram_used_bytes as f64 / (1024.0 * 1024.0 * 1024.0)),
        RamFormat::UsedTotal => format!("{:.1}/{:.0}G", snap.ram_used_bytes as f64 / (1024.0 * 1024.0 * 1024.0), snap.ram_total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)),
        RamFormat::FreeGb => format!("{:.1}G", snap.ram_free_bytes as f64 / (1024.0 * 1024.0 * 1024.0)),
    }
}

pub fn format_gpu_value(snap: &Snapshot, cfg: &AppConfig) -> String {
    if !snap.gpu_available {
        return "--".into();
    }
    match cfg.gpu_format {
        GpuFormat::Percent => if cfg.decimals > 0 { format!("{:.1}%", snap.gpu_percent) } else { format!("{:.0}%", snap.gpu_percent) },
        GpuFormat::PercentTemp => {
            // Hide inline GPU temp when standalone GPU Temp meter is also enabled
            if cfg.show_gpu_temp {
                format!("{:.0}%", snap.gpu_percent)
            } else if let Some(t) = snap.gpu_temp_c {
                format!("{:.0}% {}", snap.gpu_percent, format_temp_short(t as f32, cfg.temp_fahrenheit))
            } else {
                format!("{:.0}%", snap.gpu_percent)
            }
        }
        GpuFormat::PercentVram => {
            if snap.gpu_vram_total > 0 {
                format!("{:.0}% {:.1}G", snap.gpu_percent, snap.gpu_vram_used as f64 / (1024.0 * 1024.0 * 1024.0))
            } else {
                format!("{:.0}%", snap.gpu_percent)
            }
        }
        GpuFormat::TempOnly => snap.gpu_temp_c.map(|t| format_temp(t as f32, cfg.temp_fahrenheit)).unwrap_or_else(|| format!("{:.0}%", snap.gpu_percent)),
    }
}

fn build_slots(
    surf: &LayeredSurface,
    snap: &Snapshot,
    cfg: &AppConfig,
    colors: &ThemeColors,
    scale: f32,
    val_fmt: &IDWriteTextFormat,
    net_fmt: &IDWriteTextFormat,
    lbl_fmt: &IDWriteTextFormat,
) -> Vec<MetricSlot> {
    let mut slots = Vec::new();
    let inline = cfg.style == DisplayStyle::Inline;
    let is_side = cfg.mini_graph_mode == MiniGraphMode::SideStrip;
    let gw = cfg.graph_width * scale;
    let gg = cfg.graph_gap * scale;
    let style_extra = match cfg.style {
        DisplayStyle::VerticalBars => (cfg.vbar_width + cfg.vbar_gap + 2.0) * scale,
        DisplayStyle::Gauges => 22.0 * scale,
        _ => 0.0,
    };

    let dot_w = if cfg.show_accent_dots && cfg.style != DisplayStyle::MinimalText { 7.5 * scale } else { 0.0 };

    let push_slot = |slots: &mut Vec<MetricSlot>, kind: SlotKind, label: String, vt: String, vb: String, accent: u32, pct: f32, is_net: bool, is_bat: bool, stacked: Vec<f32>, stacked_h: bool| {
        let prof = get_profile(cfg, kind);
        let eff_label = if !prof.custom_label.is_empty() { prof.custom_label } else { label };
        let eff_accent = prof.custom_color.unwrap_or(accent);
        let has_g = want_graph_for(kind, cfg);

        // When static_width is ON, measure a stable template string so bar width NEVER jitters!
        let (mv_top, mv_bot) = if cfg.static_width {
            match kind {
                SlotKind::Cpu => {
                    let s = if cfg.show_cpu_temp_inline && !cfg.show_cpu_temp {
                        if cfg.temp_fahrenheit { "99% 199°F" } else { "99% 99°" }
                    } else if cfg.decimals > 0 { "99.9%" } else { "99%" };
                    (s.to_string(), String::new())
                }
                SlotKind::Ram => (match cfg.ram_format {
                    RamFormat::UsedTotal => "15.9/16G",
                    RamFormat::UsedGb | RamFormat::FreeGb => "15.9G",
                    RamFormat::Percent => if cfg.decimals > 0 { "99.9%" } else { "99%" },
                }.to_string(), String::new()),
                SlotKind::Gpu => (match cfg.gpu_format {
                    GpuFormat::PercentTemp if !cfg.show_gpu_temp => if cfg.temp_fahrenheit { "99% 199°F" } else { "99% 99°" },
                    GpuFormat::PercentVram => "99% 9.9G",
                    GpuFormat::TempOnly => if cfg.temp_fahrenheit { "199°F" } else { "99°C" },
                    _ => if cfg.decimals > 0 { "99.9%" } else { "99%" },
                }.to_string(), String::new()),
                SlotKind::Net => (format!("{} 99.9M", cfg.label_down), format!("{} 99.9M", cfg.label_up)),
                SlotKind::ExtraPing => ("999ms".to_string(), String::new()),
                SlotKind::ExtraNetPeak => ("99.9M".to_string(), String::new()),
                SlotKind::ExtraTempCpu | SlotKind::ExtraTempGpu => (if cfg.temp_fahrenheit { "199°F" } else { "99°C" }.to_string(), String::new()),
                SlotKind::ExtraCpuPower | SlotKind::ExtraGpuPower => ("99W".to_string(), String::new()),
                SlotKind::ExtraVram => ("9.9G".to_string(), String::new()),
                SlotKind::ExtraBattery => ("100%".to_string(), String::new()),
                SlotKind::ExtraDiskUtil | SlotKind::ExtraDiskSpace => ("99%".to_string(), String::new()),
                SlotKind::ExtraFps => ("240".to_string(), String::new()),
            }
        } else {
            (vt.clone(), vb.clone())
        };

        let tw = if is_net {
            if !prof.show_text {
                0.0
            } else if inline {
                surf.measure_text_w(&mv_top, net_fmt) + 6.0 * scale + surf.measure_text_w(&mv_bot, net_fmt)
            } else {
                surf.measure_text_w(&mv_top, net_fmt).max(surf.measure_text_w(&mv_bot, net_fmt))
            }
        } else if inline {
            let lw = if prof.show_label { surf.measure_text_w(&eff_label, lbl_fmt) } else { 0.0 };
            let vw = if prof.show_text { surf.measure_text_w(&mv_top, val_fmt) } else { 0.0 };
            let gap_lv = if prof.show_label && prof.show_text { 4.0 * scale } else { 0.0 };
            dot_w + lw + gap_lv + vw
        } else if is_bat && cfg.battery_use_icon {
            let vw = if prof.show_text { surf.measure_text_w(&mv_top, val_fmt) } else { 0.0 };
            (16.0 * scale).max(vw)
        } else {
            let lw = if prof.show_label { dot_w + surf.measure_text_w(&eff_label, lbl_fmt) } else { 0.0 };
            let vw = if prof.show_text { surf.measure_text_w(&mv_top, val_fmt) } else { 0.0 };
            lw.max(vw)
        };
        // Extra anti-clip breathing room (+8px) so degree signs & bold digits never clip; keep tight if no text/label
        let tight_tw = if tw > 0.0 { tw + 8.0 * scale } else { 0.0 };
        let stack_add = if stacked.is_empty() {
            0.0
        } else if stacked_h {
            26.0 * scale
        } else {
            (stacked.len() as f32 * 5.0 + 4.0) * scale
        };
        let g_add = if has_g {
            match prof.graph_style {
                SensorGraphStyle::Histogram if is_side => gg + gw,
                SensorGraphStyle::VerticalBar => gg + cfg.vbar_width.max(4.0) * scale,
                SensorGraphStyle::Circular => gg + 20.0 * scale,
                SensorGraphStyle::HorizontalBar => gg + 26.0 * scale,
                _ => 0.0, // BottomBar, UnderlayVertical, UnderlayHorizontal, or overlay Histogram use zero extra width
            }
        } else {
            0.0
        };
        let w = if cfg.style == DisplayStyle::VerticalBars && !cfg.vbar_show_values && !is_net {
            (cfg.vbar_width + 4.0) * scale
        } else {
            tight_tw + style_extra + g_add + stack_add
        };
        slots.push(MetricSlot {
            kind,
            label: eff_label,
            value_top: vt,
            value_bot: vb,
            accent: eff_accent,
            pct,
            is_net,
            is_battery: is_bat,
            show_label: prof.show_label,
            show_text: prof.show_text,
            has_graph: has_g,
            graph_style: prof.graph_style,
            hist_variant: prof.hist_variant,
            stacked_bars: stacked,
            stacked_horiz: stacked_h,
            text_w: tight_tw,
            width: w,
        });
    };

    // Iterate ALL meters in the user's exact custom serial order!
    for key in &cfg.meter_serial {
        match key.as_str() {
            "cpu" if cfg.show_cpu => {
                let mut val = if cfg.decimals > 0 { format!("{:.1}%", snap.cpu_percent) } else { format!("{:.0}%", snap.cpu_percent) };
                if cfg.show_cpu_temp_inline && !cfg.show_cpu_temp {
                    if let Some(tc) = snap.cpu_temp_c {
                        val.push(' ');
                        val.push_str(&format_temp_short(tc, cfg.temp_fahrenheit));
                    }
                }
                let col = blend_threshold_color(colors.cpu, snap.cpu_percent, cfg, colors);
                push_slot(&mut slots, SlotKind::Cpu, cfg.label_cpu.clone(), val, String::new(), col, snap.cpu_percent, false, false, Vec::new(), false);
            }
            "ram" if cfg.show_ram => {
                let val = format_ram_value(snap, cfg);
                let col = blend_threshold_color(colors.ram, snap.ram_percent, cfg, colors);
                push_slot(&mut slots, SlotKind::Ram, cfg.label_ram.clone(), val, String::new(), col, snap.ram_percent, false, false, Vec::new(), false);
            }
            "gpu" if cfg.show_gpu => {
                let val = format_gpu_value(snap, cfg);
                let col = blend_threshold_color(colors.gpu, snap.gpu_percent, cfg, colors);
                push_slot(&mut slots, SlotKind::Gpu, cfg.label_gpu.clone(), val, String::new(), col, snap.gpu_percent, false, false, Vec::new(), false);
            }
            "net" if cfg.show_net => {
                let down = format_speed(snap.net_down_bps, cfg.net_unit, cfg.decimals);
                let up = format_speed(snap.net_up_bps, cfg.net_unit, cfg.decimals);
                push_slot(&mut slots, SlotKind::Net, "NET".into(), format!("{} {}", cfg.label_down, down), format!("{} {}", cfg.label_up, up), colors.net_down, 0.0, true, false, Vec::new(), false);
            }
            "cpu_temp" if cfg.show_cpu_temp => {
                let v = snap.cpu_temp_c.map(|t| format_temp(t, cfg.temp_fahrenheit)).unwrap_or_else(|| "--".into());
                let p = snap.cpu_temp_c.unwrap_or(0.0);
                push_slot(&mut slots, SlotKind::ExtraTempCpu, "CTMP".into(), v, String::new(), blend_threshold_color(colors.cpu, p, cfg, colors), p, false, false, Vec::new(), false);
            }
            "gpu_temp" if cfg.show_gpu_temp => {
                let v = snap.gpu_temp_c.map(|t| format_temp(t as f32, cfg.temp_fahrenheit)).unwrap_or_else(|| "--".into());
                let p = snap.gpu_temp_c.unwrap_or(0) as f32;
                push_slot(&mut slots, SlotKind::ExtraTempGpu, "GTMP".into(), v, String::new(), blend_threshold_color(colors.gpu, p, cfg, colors), p, false, false, Vec::new(), false);
            }
            "vram" if cfg.show_vram => {
                let v = if snap.gpu_vram_total > 0 { format!("{:.1}G", snap.gpu_vram_used as f64 / (1024.0 * 1024.0 * 1024.0)) } else { "--".into() };
                let p = if snap.gpu_vram_total > 0 { (snap.gpu_vram_used as f64 / snap.gpu_vram_total as f64 * 100.0) as f32 } else { 0.0 };
                push_slot(&mut slots, SlotKind::ExtraVram, "VRAM".into(), v, String::new(), blend_threshold_color(colors.gpu, p, cfg, colors), p, false, false, Vec::new(), false);
            }
            "cpu_power" if cfg.show_cpu_power => {
                let v = snap.cpu_power_w.map(|w| format!("{w:.0}W")).unwrap_or_else(|| "N/A".into());
                let p = snap.cpu_power_w.map(|w| (w / 100.0 * 100.0).min(100.0)).unwrap_or(0.0);
                push_slot(&mut slots, SlotKind::ExtraCpuPower, "CPWR".into(), v, String::new(), colors.cpu, p, false, false, Vec::new(), false);
            }
            "gpu_power" if cfg.show_gpu_power => {
                let v = snap.gpu_power_w.map(|w| format!("{w:.0}W")).unwrap_or_else(|| "--".into());
                let p = snap.gpu_power_w.map(|w| (w / 100.0 * 100.0).min(100.0)).unwrap_or(0.0);
                push_slot(&mut slots, SlotKind::ExtraGpuPower, "GPWR".into(), v, String::new(), colors.gpu, p, false, false, Vec::new(), false);
            }
            "battery" if cfg.show_battery && snap.battery_present => {
                let col = if snap.battery_charging { colors.ram } else if snap.battery_percent <= 20 { colors.crit } else { colors.text };
                push_slot(&mut slots, SlotKind::ExtraBattery, if cfg.battery_use_icon { "".into() } else { "BAT".into() }, format!("{}%", snap.battery_percent), String::new(), col, snap.battery_percent as f32, false, true, Vec::new(), false);
            }
            "disk_util" if cfg.show_disk_util => {
                let prof = get_profile(cfg, SlotKind::ExtraDiskUtil);
                let filtered: Vec<_> = snap.disks.iter().filter(|d| disk_matches_filter(&d.label, &prof.disk_filter)).collect();
                let mode = if cfg.sensor_profiles.contains_key("disk_util") { prof.disk_layout } else if cfg.disk_util_compact { DiskLayoutMode::Compact } else { DiskLayoutMode::Separate };
                match mode {
                    DiskLayoutMode::Stacked | DiskLayoutMode::StackedHorizontal => {
                        let bars: Vec<f32> = filtered.iter().take(4).map(|d| d.util_percent).collect();
                        let col = blend_threshold_color(colors.warn, snap.disk_total_util, cfg, colors);
                        push_slot(&mut slots, SlotKind::ExtraDiskUtil, "DSK".into(), format!("{:.0}%", snap.disk_total_util), String::new(), col, snap.disk_total_util, false, false, bars, mode == DiskLayoutMode::StackedHorizontal);
                    }
                    DiskLayoutMode::Separate if !filtered.is_empty() => {
                        for d in filtered.iter().take(4) {
                            let col = blend_threshold_color(colors.warn, d.util_percent, cfg, colors);
                            push_slot(&mut slots, SlotKind::ExtraDiskUtil, d.label.clone(), format!("{:.0}%", d.util_percent), String::new(), col, d.util_percent, false, false, Vec::new(), false);
                        }
                    }
                    _ => {
                        let col = blend_threshold_color(colors.warn, snap.disk_total_util, cfg, colors);
                        push_slot(&mut slots, SlotKind::ExtraDiskUtil, "DSK".into(), format!("{:.0}%", snap.disk_total_util), String::new(), col, snap.disk_total_util, false, false, Vec::new(), false);
                    }
                }
            }
            "disk_space" if cfg.show_disk_space => {
                let prof = get_profile(cfg, SlotKind::ExtraDiskSpace);
                let filtered: Vec<_> = snap.disks.iter().filter(|d| disk_matches_filter(&d.label, &prof.disk_filter)).collect();
                let mode = if cfg.sensor_profiles.contains_key("disk_space") { prof.disk_layout } else if cfg.disk_space_compact { DiskLayoutMode::Compact } else { DiskLayoutMode::Separate };
                match mode {
                    DiskLayoutMode::Stacked | DiskLayoutMode::StackedHorizontal => {
                        let bars: Vec<f32> = filtered.iter().take(4).map(|d| d.used_percent).collect();
                        let used: u64 = filtered.iter().map(|d| d.used_bytes).sum();
                        let tot: u64 = filtered.iter().map(|d| d.total_bytes).sum();
                        let p = if tot > 0 { (used as f64 / tot as f64 * 100.0) as f32 } else { 0.0 };
                        push_slot(&mut slots, SlotKind::ExtraDiskSpace, "SSD".into(), format!("{:.0}%", p), String::new(), blend_threshold_color(colors.ram, p, cfg, colors), p, false, false, bars, mode == DiskLayoutMode::StackedHorizontal);
                    }
                    DiskLayoutMode::Separate if !filtered.is_empty() => {
                        for d in filtered.iter().take(4) {
                            let free_gb = d.total_bytes.saturating_sub(d.used_bytes) as f64 / (1024.0 * 1024.0 * 1024.0);
                            push_slot(&mut slots, SlotKind::ExtraDiskSpace, d.label.clone(), format!("{free_gb:.0}G"), String::new(), blend_threshold_color(colors.ram, d.used_percent, cfg, colors), d.used_percent, false, false, Vec::new(), false);
                        }
                    }
                    _ => {
                        let used: u64 = filtered.iter().map(|d| d.used_bytes).sum();
                        let tot: u64 = filtered.iter().map(|d| d.total_bytes).sum();
                        let p = if tot > 0 { (used as f64 / tot as f64 * 100.0) as f32 } else { 0.0 };
                        push_slot(&mut slots, SlotKind::ExtraDiskSpace, "SSD".into(), format!("{:.0}%", p), String::new(), blend_threshold_color(colors.ram, p, cfg, colors), p, false, false, Vec::new(), false);
                    }
                }
            }
            "net_peak" if cfg.show_net_peak => {
                let pk = snap.net_peak_down_bps.max(snap.net_peak_up_bps);
                let pct = if pk > 100.0 { (snap.net_down_bps.max(snap.net_up_bps) / pk * 100.0).clamp(0.0, 100.0) as f32 } else { 0.0 };
                push_slot(&mut slots, SlotKind::ExtraNetPeak, "PEAK".into(), format_speed(pk, cfg.net_unit, cfg.decimals), String::new(), colors.net_down, pct, false, false, Vec::new(), false);
            }
            "ping" if cfg.show_ping_bar => {
                let p = snap.ping_ms;
                let (pt, pc) = if p >= 0 {
                    (format!("{p}ms"), if p < 40 { colors.ram } else if p < 100 { colors.warn } else { colors.crit })
                } else {
                    ("--".into(), colors.label)
                };
                push_slot(&mut slots, SlotKind::ExtraPing, "PING".into(), pt, String::new(), pc, 0.0, false, false, Vec::new(), false);
            }
            "fps" if cfg.show_fps => {
                let v = if snap.fps_available { format!("{:.0}", snap.fps) } else { "--".into() };
                let p = (snap.fps / 144.0 * 100.0).clamp(0.0, 100.0);
                let col = if !snap.fps_available { colors.label } else if snap.fps < 30.0 { colors.crit } else if snap.fps < 55.0 { colors.warn } else { colors.ram };
                push_slot(&mut slots, SlotKind::ExtraFps, "FPS".into(), v, String::new(), col, p, false, false, Vec::new(), false);
            }
            _ => {}
        }
    }

    slots
}

pub fn measure_bar_width(surf: &LayeredSurface, snap: &Snapshot, cfg: &AppConfig, dpi: u32) -> i32 {
    let scale = dpi as f32 / 96.0;
    let colors = cfg.effective_colors();
    let Some(vf) = surf.make_text_format(&cfg.font_family, cfg.font_size * scale, if cfg.font_bold { 2 } else { 1 }, 0) else { return 200; };
    let Some(nf) = surf.make_text_format(&cfg.font_family, (cfg.font_size - 1.2).max(8.0) * scale, if cfg.font_bold { 1 } else { 3 }, 0) else { return 200; };
    let Some(lf) = surf.make_text_format(&cfg.font_family, cfg.label_size * scale, 1, 0) else { return 200; };
    let slots = build_slots(surf, snap, cfg, &colors, scale, &vf, &nf, &lf);
    let pad_x = cfg.padding_x * scale;
    let gap = cfg.metric_gap * scale;
    let total_slots: f32 = slots.iter().map(|s| s.width).sum();
    let total_gaps = if slots.len() > 1 { (slots.len() - 1) as f32 * gap } else { 0.0 };
    (pad_x * 2.0 + total_slots + total_gaps).ceil().max(48.0) as i32
}

pub fn render_taskbar_strip(
    surf: &mut LayeredSurface,
    hwnd: HWND,
    snap: &Snapshot,
    cfg: &AppConfig,
    x: i32,
    y: i32,
    h: i32,
    dpi: u32,
    hovered: bool,
    paused: bool,
) -> (i32, i32) {
    let scale = dpi as f32 / 96.0;
    let colors = cfg.effective_colors();
    let Some(val_fmt) = surf.make_text_format(&cfg.font_family, cfg.font_size * scale, if cfg.font_bold { 2 } else { 1 }, 0) else { return (120, h); };
    let Some(net_fmt) = surf.make_text_format(&cfg.font_family, (cfg.font_size - 1.2).max(8.0) * scale, if cfg.font_bold { 1 } else { 3 }, 0) else { return (120, h); };
    let Some(lbl_fmt) = surf.make_text_format(&cfg.font_family, cfg.label_size * scale, 1, 0) else { return (120, h); };

    let slots = build_slots(surf, snap, cfg, &colors, scale, &val_fmt, &net_fmt, &lbl_fmt);
    let pad_x = cfg.padding_x * scale;
    let gap = cfg.metric_gap * scale;
    let total_slots: f32 = slots.iter().map(|s| s.width).sum();
    let total_gaps = if slots.len() > 1 { (slots.len() - 1) as f32 * gap } else { 0.0 };
    let w = (pad_x * 2.0 + total_slots + total_gaps).ceil().max(48.0) as i32;

    if !surf.ensure_size(w, h) {
        return (w, h);
    }

    let wf = w as f32;
    let hf = h as f32;
    let is_minimal = cfg.style == DisplayStyle::MinimalText;
    let is_pills = cfg.style == DisplayStyle::Pills;
    let is_cards = cfg.style == DisplayStyle::Cards;
    let is_side = cfg.mini_graph_mode == MiniGraphMode::SideStrip;
    let gw = cfg.graph_width * scale;
    let gg = cfg.graph_gap * scale;

    unsafe {
        surf.rt.BeginDraw();
        surf.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

        if !is_pills && !is_cards && !is_minimal {
            let base_alpha = colors.bg_alpha as f32 / 255.0;
            let bg_a = if hovered { (base_alpha + 0.08).min(0.98) } else { base_alpha };
            let bg_rect = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: 0.5, top: 0.5, right: wf - 0.5, bottom: hf - 0.5 },
                radiusX: cfg.corner_radius * scale,
                radiusY: cfg.corner_radius * scale,
            };
            if bg_a > 0.01 {
                if let Some(b) = surf.make_brush(colors.background, bg_a) {
                    surf.rt.FillRoundedRectangle(&bg_rect, &b);
                }
            }
            let border_a = if hovered { (colors.border_alpha as f32 / 255.0 + 0.14).min(0.9) } else { colors.border_alpha as f32 / 255.0 };
            if border_a > 0.01 {
                if let Some(b) = surf.make_brush(colors.border, border_a) {
                    surf.rt.DrawRoundedRectangle(&bg_rect, &b, 1.0, None);
                }
            }
        }

        let text_alpha = if paused { 0.45 } else { 1.0 };
        let label_brush = surf.make_brush(colors.label, 0.92 * text_alpha);
        let sep_brush = surf.make_brush(colors.separator, 0.16);
        let mut cursor_x = pad_x;

        for (i, slot) in slots.iter().enumerate() {
            let left = cursor_x;
            let right = left + slot.width;

            // Pills or Micro Accent Cards
            if is_pills || is_cards {
                let bg_a = ((colors.bg_alpha as f32 / 255.0) + if hovered { 0.06 } else { 0.0 }).max(0.45).min(0.96);
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: left - 3.5 * scale, top: 2.0 * scale, right: right + 3.5 * scale, bottom: hf - 2.0 * scale },
                    radiusX: if is_cards { 4.5 * scale } else { cfg.corner_radius * scale },
                    radiusY: if is_cards { 4.5 * scale } else { cfg.corner_radius * scale },
                };
                if let Some(b) = surf.make_brush(colors.background, bg_a) {
                    surf.rt.FillRoundedRectangle(&rr, &b);
                }
                if is_cards {
                    if let Some(b) = surf.make_brush(slot.accent, 0.95) {
                        surf.rt.FillRectangle(&D2D_RECT_F { left: left - 1.0 * scale, top: 2.0 * scale, right: right + 1.0 * scale, bottom: 4.5 * scale }, &b);
                    }
                } else if let Some(b) = surf.make_brush(slot.accent, if hovered { 0.55 } else { 0.30 }) {
                    surf.rt.DrawRoundedRectangle(&rr, &b, 1.0, None);
                }
            }

            // Compute exact text right boundary (ONLY ONE graph kind per sensor!)
            let g_lane_w = if slot.has_graph {
                match slot.graph_style {
                    SensorGraphStyle::Histogram if is_side => gw,
                    SensorGraphStyle::VerticalBar => cfg.vbar_width.max(4.0) * scale,
                    SensorGraphStyle::Circular => 20.0 * scale,
                    SensorGraphStyle::HorizontalBar => 26.0 * scale,
                    _ => 0.0,
                }
            } else {
                0.0
            };
            let style_extra = match cfg.style {
                DisplayStyle::VerticalBars => (cfg.vbar_width + cfg.vbar_gap + 2.0) * scale,
                DisplayStyle::Gauges => 22.0 * scale,
                _ => 0.0,
            };
            let graph_left = if g_lane_w > 0.0 { right - g_lane_w } else { right };
            // Include style_extra (Gauges/VerticalBars) so last meter text NEVER clips!
            let text_right = if g_lane_w > 0.0 {
                graph_left - gg
            } else {
                left + slot.text_w + style_extra
            };
            let style_x = left + style_extra;

            // Draw the SINGLE chosen graph kind for this sensor
            if slot.has_graph {
                let sa = cfg.graph_stroke_alpha as f32 / 255.0;
                let fa = cfg.graph_fill_alpha as f32 / 255.0;
                let sw = cfg.graph_line_width;
                let bg_a = cfg.graph_bg_alpha as f32 / 255.0;

                match slot.graph_style {
                    SensorGraphStyle::Histogram => {
                        let sr = match cfg.mini_graph_mode {
                            MiniGraphMode::SideStrip => D2D_RECT_F { left: graph_left, top: 5.0 * scale, right, bottom: hf - 5.0 * scale },
                            MiniGraphMode::BottomBand => D2D_RECT_F { left, top: hf - 11.0 * scale, right: text_right, bottom: hf - 2.5 * scale },
                            MiniGraphMode::Overlay => D2D_RECT_F { left, top: hf * 0.28, right: text_right, bottom: hf - 3.0 * scale },
                        };
                        if is_side && (cfg.graph_show_frame || bg_a > 0.005) {
                            let frame = D2D1_ROUNDED_RECT { rect: sr, radiusX: 3.0 * scale, radiusY: 3.0 * scale };
                            if bg_a > 0.005 {
                                if let Some(fb) = surf.make_brush(colors.separator, bg_a) { surf.rt.FillRoundedRectangle(&frame, &fb); }
                            }
                            if cfg.graph_show_frame {
                                if let Some(fb) = surf.make_brush(colors.border, 0.14) { surf.rt.DrawRoundedRectangle(&frame, &fb, 0.75, None); }
                            }
                        }
                        match slot.kind {
                            SlotKind::Cpu => { let v: Vec<f32> = snap.hist_cpu.iter().copied().collect(); surf.draw_sparkline_styled(&v, 100.0, sr, slot.accent, sa, fa, sw, slot.hist_variant); }
                            SlotKind::Ram => { let v: Vec<f32> = snap.hist_ram.iter().copied().collect(); surf.draw_sparkline_styled(&v, 100.0, sr, slot.accent, sa, fa, sw, slot.hist_variant); }
                            SlotKind::Gpu => { let v: Vec<f32> = snap.hist_gpu.iter().copied().collect(); surf.draw_sparkline_styled(&v, 100.0, sr, slot.accent, sa, fa, sw, slot.hist_variant); }
                            SlotKind::ExtraTempCpu => { let v: Vec<f32> = snap.hist_cpu_temp.iter().copied().collect(); surf.draw_sparkline_styled(&v, 105.0, sr, slot.accent, sa, fa, sw, slot.hist_variant); }
                            SlotKind::ExtraDiskUtil => { let v: Vec<f32> = snap.hist_disk.iter().copied().collect(); surf.draw_sparkline_styled(&v, 100.0, sr, slot.accent, sa, fa, sw, slot.hist_variant); }
                            SlotKind::ExtraFps => {
                                let v: Vec<f32> = snap.hist_fps.iter().copied().collect();
                                let mx = v.iter().copied().fold(60.0f32, f32::max);
                                surf.draw_sparkline_styled(&v, mx, sr, slot.accent, sa, fa, sw, slot.hist_variant);
                            }
                            SlotKind::Net | SlotKind::ExtraNetPeak => {
                                let max_b = if cfg.graph_net_auto_scale {
                                    snap.hist_down.iter().chain(snap.hist_up.iter()).copied().fold(10240.0f64, f64::max) as f32
                                } else {
                                    (cfg.graph_net_max_mbps * 125_000.0).max(10240.0)
                                };
                                let vd: Vec<f32> = snap.hist_down.iter().map(|&v| v as f32).collect();
                                let vu: Vec<f32> = snap.hist_up.iter().map(|&v| v as f32).collect();
                                surf.draw_sparkline_styled(&vd, max_b, sr, colors.net_down, sa, fa, sw, slot.hist_variant);
                                if slot.kind == SlotKind::Net {
                                    surf.draw_sparkline_styled(&vu, max_b, sr, colors.net_up, sa * 0.85, 0.0, sw * 0.9, slot.hist_variant);
                                }
                            }
                            _ => {}
                        }
                    }
                    SensorGraphStyle::VerticalBar => {
                        let vw = cfg.vbar_width.max(4.0) * scale;
                        let top = 5.0 * scale;
                        let bot = hf - 5.0 * scale;
                        if let Some(tb) = surf.make_brush(colors.separator, 0.20) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: graph_left, top, right: graph_left + vw, bottom: bot }, radiusX: vw * 0.4, radiusY: vw * 0.4 }, &tb);
                        }
                        let fh = (bot - top) * (slot.pct / 100.0).clamp(0.05, 1.0);
                        if let Some(fb) = surf.make_brush(slot.accent, sa.max(0.5)) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: graph_left, top: bot - fh, right: graph_left + vw, bottom: bot }, radiusX: vw * 0.4, radiusY: vw * 0.4 }, &fb);
                        }
                    }
                    SensorGraphStyle::Circular => {
                        let r = 8.0 * scale;
                        surf.draw_arc_gauge(graph_left + r + 1.5, hf * 0.5, r, slot.pct, slot.accent, colors.separator, sw.max(1.8) * scale, sa.max(0.5));
                    }
                    SensorGraphStyle::BottomBar => {
                        let bar_y = hf - 4.0 * scale;
                        let bar_h = sw.clamp(1.5, 4.0) * scale;
                        let bw = (text_right - left).max(6.0);
                        if let Some(tb) = surf.make_brush(colors.separator, 0.20) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left, top: bar_y, right: left + bw, bottom: bar_y + bar_h }, radiusX: 1.5, radiusY: 1.5 }, &tb);
                        }
                        let fw = bw * (slot.pct / 100.0).clamp(0.03, 1.0);
                        if let Some(fb) = surf.make_brush(slot.accent, sa.max(0.5)) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left, top: bar_y, right: left + fw, bottom: bar_y + bar_h }, radiusX: 1.5, radiusY: 1.5 }, &fb);
                        }
                    }
                    SensorGraphStyle::HorizontalBar => {
                        let bar_h = sw.clamp(3.0, 7.0) * scale;
                        let by = (hf - bar_h) * 0.5;
                        let bw = g_lane_w;
                        if let Some(tb) = surf.make_brush(colors.separator, 0.20) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: graph_left, top: by, right: graph_left + bw, bottom: by + bar_h }, radiusX: bar_h * 0.4, radiusY: bar_h * 0.4 }, &tb);
                        }
                        let fw = bw * (slot.pct / 100.0).clamp(0.04, 1.0);
                        if let Some(fb) = surf.make_brush(slot.accent, sa.max(0.5)) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: graph_left, top: by, right: graph_left + fw, bottom: by + bar_h }, radiusX: bar_h * 0.4, radiusY: bar_h * 0.4 }, &fb);
                        }
                    }
                    SensorGraphStyle::UnderlayVertical => {
                        let top = 3.0 * scale;
                        let bot = hf - 3.0 * scale;
                        let fh = (bot - top) * (slot.pct / 100.0).clamp(0.04, 1.0);
                        if let Some(fb) = surf.make_brush(slot.accent, fa.max(0.18)) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: left - 2.0, top: bot - fh, right: text_right + 1.0, bottom: bot }, radiusX: 3.0 * scale, radiusY: 3.0 * scale }, &fb);
                        }
                    }
                    SensorGraphStyle::UnderlayHorizontal => {
                        let top = 3.0 * scale;
                        let bot = hf - 3.0 * scale;
                        let bw = (text_right - left + 3.0).max(4.0);
                        let fw = bw * (slot.pct / 100.0).clamp(0.04, 1.0);
                        if let Some(fb) = surf.make_brush(slot.accent, fa.max(0.18)) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: left - 2.0, top, right: left - 2.0 + fw, bottom: bot }, radiusX: 3.0 * scale, radiusY: 3.0 * scale }, &fb);
                        }
                    }
                }
            }

            // Render stacked per-drive bars (Vertical OR Horizontal!)
            if !slot.stacked_bars.is_empty() {
                if slot.stacked_horiz {
                    let bx = left + slot.text_w + 1.0 * scale;
                    let bw = 22.0 * scale;
                    let n = slot.stacked_bars.len().max(1) as f32;
                    let total_h = hf - 12.0 * scale;
                    let bh = (total_h / n - 1.5 * scale).max(2.5 * scale);
                    let mut sy = 6.0 * scale;
                    for &pct in &slot.stacked_bars {
                        if let Some(tb) = surf.make_brush(colors.separator, 0.22) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx, top: sy, right: bx + bw, bottom: sy + bh }, radiusX: 1.5, radiusY: 1.5 }, &tb);
                        }
                        let fw = bw * (pct / 100.0).clamp(0.08, 1.0);
                        if let Some(fb) = surf.make_brush(blend_threshold_color(slot.accent, pct, cfg, &colors), 0.95) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx, top: sy, right: bx + fw, bottom: sy + bh }, radiusX: 1.5, radiusY: 1.5 }, &fb);
                        }
                        sy += bh + 1.5 * scale;
                    }
                } else {
                    let mut sx = left + slot.text_w + 1.0 * scale;
                    let top = 6.0 * scale;
                    let bot = hf - 6.0 * scale;
                    let bw = 3.5 * scale;
                    for &pct in &slot.stacked_bars {
                        if let Some(tb) = surf.make_brush(colors.separator, 0.20) {
                            surf.rt.FillRectangle(&D2D_RECT_F { left: sx, top, right: sx + bw, bottom: bot }, &tb);
                        }
                        let bh = (bot - top) * (pct / 100.0).clamp(0.06, 1.0);
                        if let Some(fb) = surf.make_brush(blend_threshold_color(slot.accent, pct, cfg, &colors), 0.95) {
                            surf.rt.FillRectangle(&D2D_RECT_F { left: sx, top: bot - bh, right: sx + bw, bottom: bot }, &fb);
                        }
                        sx += bw + 1.5 * scale;
                    }
                }
            }

            // Style #6: Vertical Progress Bars
            if cfg.style == DisplayStyle::VerticalBars && !slot.is_net {
                let vw = cfg.vbar_width * scale;
                let rad = if cfg.vbar_rounded { vw * 0.5 } else { 0.5 };
                let top = 5.0 * scale;
                let bot = hf - 5.0 * scale;
                if cfg.vbar_show_track {
                    if let Some(tb) = surf.make_brush(colors.separator, 0.18) {
                        surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left, top, right: left + vw, bottom: bot }, radiusX: rad, radiusY: rad }, &tb);
                    }
                }
                let fh = (bot - top) * (slot.pct / 100.0).clamp(0.05, 1.0);
                if let Some(fb) = surf.make_brush(slot.accent, 0.95 * text_alpha) {
                    surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left, top: bot - fh, right: left + vw, bottom: bot }, radiusX: rad, radiusY: rad }, &fb);
                }
                if !cfg.vbar_show_values {
                    cursor_x = right + gap;
                    continue;
                }
            }

            // Style #7: Radial Arc Gauges
            if cfg.style == DisplayStyle::Gauges && !slot.is_net {
                let gr = 9.0 * scale;
                surf.draw_arc_gauge(left + gr + 1.0, hf * 0.5, gr, slot.pct, slot.accent, colors.separator, 2.3 * scale, text_alpha);
            }

            // Draw slot content
            if slot.is_net {
                if slot.show_text {
                    if let (Some(bd), Some(bu)) = (surf.make_brush(colors.net_down, text_alpha), surf.make_brush(colors.net_up, text_alpha)) {
                        if cfg.style == DisplayStyle::Inline {
                            let w1 = surf.measure_text_w(&slot.value_top, &net_fmt);
                            surf.draw_text(&slot.value_top, &net_fmt, D2D_RECT_F { left, top: 0.0, right: left + w1 + 2.0, bottom: hf }, &bd);
                            surf.draw_text(&slot.value_bot, &net_fmt, D2D_RECT_F { left: left + w1 + 6.0 * scale, top: 0.0, right: text_right, bottom: hf }, &bu);
                        } else {
                            let mid = hf * 0.5;
                            surf.draw_text(&slot.value_top, &net_fmt, D2D_RECT_F { left, top: 2.0 * scale, right: text_right, bottom: mid + 1.0 * scale }, &bd);
                            surf.draw_text(&slot.value_bot, &net_fmt, D2D_RECT_F { left, top: mid - 1.0 * scale, right: text_right, bottom: hf - 2.0 * scale }, &bu);
                        }
                    }
                }
            } else if cfg.style == DisplayStyle::Inline {
                let mut tx = style_x;
                if cfg.show_accent_dots {
                    if let Some(ab) = surf.make_brush(slot.accent, text_alpha) {
                        let r = 2.4 * scale;
                        surf.rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: tx + r, y: hf * 0.5 }, radiusX: r, radiusY: r }, &ab);
                    }
                    tx += 7.5 * scale;
                }
                if let (Some(ref lb), Some(tb)) = (&label_brush, surf.make_brush(if cfg.threshold_coloring && slot.pct >= cfg.warn_threshold { slot.accent } else { colors.text }, text_alpha)) {
                    if slot.is_battery && cfg.battery_use_icon {
                        surf.draw_battery_icon(tx, hf * 0.5 - 4.5 * scale, 15.0 * scale, 9.0 * scale, snap.battery_percent, snap.battery_charging, slot.accent, text_alpha);
                        tx += 18.0 * scale;
                    } else if slot.show_label {
                        let lw = surf.measure_text_w(&slot.label, &lbl_fmt);
                        surf.draw_text(&slot.label, &lbl_fmt, D2D_RECT_F { left: tx, top: 0.0, right: tx + lw + 2.0, bottom: hf }, lb);
                        tx += lw + 4.0 * scale;
                    }
                    if slot.show_text {
                        surf.draw_text(&slot.value_top, &val_fmt, D2D_RECT_F { left: tx, top: 0.0, right: text_right, bottom: hf }, &tb);
                    }
                }
            } else if cfg.style == DisplayStyle::DualRow {
                let mid = hf * 0.5;
                if let (Some(ref lb), Some(vb)) = (&label_brush, surf.make_brush(colors.text, text_alpha)) {
                    if slot.show_label && slot.show_text {
                        surf.draw_text(&slot.label, &lbl_fmt, D2D_RECT_F { left: style_x, top: 2.0 * scale, right: text_right, bottom: mid }, lb);
                        surf.draw_text(&slot.value_top, &val_fmt, D2D_RECT_F { left: style_x, top: mid - 1.0, right: text_right, bottom: hf - 2.0 * scale }, &vb);
                    } else if slot.show_label {
                        surf.draw_text(&slot.label, &lbl_fmt, D2D_RECT_F { left: style_x, top: 0.0, right: text_right, bottom: hf }, lb);
                    } else if slot.show_text {
                        surf.draw_text(&slot.value_top, &val_fmt, D2D_RECT_F { left: style_x, top: 0.0, right: text_right, bottom: hf }, &vb);
                    }
                }
            } else {
                let top_h = hf * 0.44;
                let mut lx = style_x;
                let only_top = !slot.show_text;
                let drew_top = if slot.is_battery && cfg.battery_use_icon {
                    let iy = if only_top { hf * 0.5 - 4.25 * scale } else { 5.0 * scale };
                    surf.draw_battery_icon(lx, iy, 15.0 * scale, 8.5 * scale, snap.battery_percent, snap.battery_charging, slot.accent, text_alpha);
                    true
                } else if slot.show_label {
                    let ltop = if only_top { 0.0 } else { 2.0 * scale };
                    let lbot = if only_top { hf } else { top_h + 1.5 * scale };
                    if cfg.show_accent_dots && !is_minimal {
                        if let Some(ab) = surf.make_brush(slot.accent, text_alpha) {
                            let r = 2.2 * scale;
                            let ey = if only_top { hf * 0.5 } else { top_h * 0.55 + 1.5 * scale };
                            surf.rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: lx + r, y: ey }, radiusX: r, radiusY: r }, &ab);
                        }
                        lx += 7.0 * scale;
                    }
                    if let Some(ref lb) = label_brush {
                        surf.draw_text(&slot.label, &lbl_fmt, D2D_RECT_F { left: lx, top: ltop, right: text_right, bottom: lbot }, lb);
                    }
                    true
                } else {
                    false
                };
                if slot.show_text {
                    let val_color = if cfg.threshold_coloring && slot.pct >= cfg.warn_threshold { slot.accent } else { colors.text };
                    if let Some(vb) = surf.make_brush(val_color, text_alpha) {
                        let bot_pad = if cfg.style == DisplayStyle::Bars { 5.0 * scale } else { 2.0 * scale };
                        let val_top = if drew_top { top_h - 1.5 * scale } else { 0.0 };
                        surf.draw_text(&slot.value_top, &val_fmt, D2D_RECT_F { left: style_x, top: val_top, right: text_right, bottom: hf - bot_pad }, &vb);
                    }
                }

                // Style #4: Horizontal mini progress bar
                if cfg.style == DisplayStyle::Bars {
                    let bar_y = hf - 4.5 * scale;
                    let bar_h = 2.4 * scale;
                    let bw = (text_right - style_x).max(6.0);
                    if let Some(tb) = surf.make_brush(colors.separator, 0.16) {
                        surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: style_x, top: bar_y, right: style_x + bw, bottom: bar_y + bar_h }, radiusX: 1.5, radiusY: 1.5 }, &tb);
                    }
                    let fw = bw * (slot.pct / 100.0).clamp(0.0, 1.0);
                    if fw > 1.0 {
                        if let Some(fb) = surf.make_brush(slot.accent, 0.95 * text_alpha) {
                            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: style_x, top: bar_y, right: style_x + fw, bottom: bar_y + bar_h }, radiusX: 1.5, radiusY: 1.5 }, &fb);
                        }
                    }
                }
            }

            if cfg.show_separators && !is_pills && !is_cards && !is_minimal && i + 1 < slots.len() {
                if let Some(ref sb) = sep_brush {
                    let sx = right + gap * 0.5;
                    surf.rt.DrawLine(D2D_POINT_2F { x: sx, y: hf * 0.24 }, D2D_POINT_2F { x: sx, y: hf * 0.76 }, sb, 1.0, None);
                }
            }
            cursor_x = right + gap;
        }

        let _ = surf.rt.EndDraw(None, None);
    }

    surf.commit_alpha(hwnd, x, y, cfg.master_alpha);
    (w, h)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupHit {
    None,
    Card(i32),
    TaskManager,
    NetManager,
    Settings,
}

pub fn render_dashboard_popup(
    surf: &mut LayeredSurface,
    hwnd: HWND,
    snap: &Snapshot,
    cfg: &AppConfig,
    x: i32,
    y: i32,
    dpi: u32,
    hover_btn: i32,
    selected_tab: i32,
    today_clicks: u64,
    screen_secs: u64,
    live_net_apps: &[(String, f64, f64)],
) -> (i32, i32) {
    let scale = dpi as f32 / 96.0;
    let w = (368.0 * scale) as i32;
    let h = (488.0 * scale) as i32;
    if !surf.ensure_size(w, h) {
        return (w, h);
    }
    let wf = w as f32;
    let hf = h as f32;
    let dark = cfg.is_effective_dark();
    let colors = cfg.effective_colors();

    let (bg, card, border, txt, muted) = if cfg.popup_match_theme {
        let base_bg = if colors.bg_alpha > 0 { colors.background } else if dark { 0x16181E } else { 0xF7F8FC };
        let card_col = shade_rgb(base_bg, if dark { 14 } else { 10 });
        (base_bg, card_col, colors.border, colors.text, colors.label)
    } else if dark {
        (0x16181E, 0x20242D, 0xFFFFFF, 0xF3F5F9, 0x8F98A8)
    } else {
        (0xF7F8FC, 0xFFFFFF, 0x0F172A, 0x111827, 0x64748B)
    };

    let f_title = surf.make_text_format(&cfg.font_family, 13.0 * scale, 1, 0);
    let f_sub = surf.make_text_format(&cfg.font_family, 9.0 * scale, 0, 0);
    let f_sub_r = surf.make_text_format(&cfg.font_family, 9.0 * scale, 0, 2);
    let f_big = surf.make_text_format(&cfg.font_family, 15.5 * scale, 2, 2);
    let f_lbl = surf.make_text_format(&cfg.font_family, 10.0 * scale, 1, 0);
    let f_row = surf.make_text_format(&cfg.font_family, 10.0 * scale, 0, 0);
    let f_row_r = surf.make_text_format(&cfg.font_family, 10.0 * scale, 1, 2);
    let f_btn = surf.make_text_format(&cfg.font_family, 10.0 * scale, 1, 1);

    unsafe {
        surf.rt.BeginDraw();
        surf.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

        let outer = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: 1.0, top: 1.0, right: wf - 1.0, bottom: hf - 1.0 }, radiusX: 14.0 * scale, radiusY: 14.0 * scale };
        if let Some(b) = surf.make_brush(bg, 0.96) { surf.rt.FillRoundedRectangle(&outer, &b); }
        if let Some(b) = surf.make_brush(border, if dark { 0.16 } else { 0.10 }) { surf.rt.DrawRoundedRectangle(&outer, &b, 1.0, None); }

        let bt = surf.make_brush(txt, 1.0);
        let bm = surf.make_brush(muted, 1.0);
        let pad = 14.0 * scale;

        // Header
        let hrs = snap.uptime_secs / 3600;
        let mins = (snap.uptime_secs % 3600) / 60;
        if let (Some(ref ft), Some(ref fsr), Some(ref bt), Some(ref bm)) = (&f_title, &f_sub_r, &bt, &bm) {
            surf.draw_text("Tmonitor Live Dashboard", ft, D2D_RECT_F { left: pad, top: 9.0 * scale, right: wf - 110.0 * scale, bottom: 29.0 * scale }, bt);
            surf.draw_text(&format!("Up {hrs}h {mins}m"), fsr, D2D_RECT_F { left: wf - 120.0 * scale, top: 9.0 * scale, right: wf - pad, bottom: 29.0 * scale }, bm);
        }

        // 2x2 Clickable metric cards
        let card_w = (wf - pad * 2.0 - 10.0 * scale) * 0.5;
        let card_h = 88.0 * scale;
        let draw_card = |surf: &LayeredSurface, cx: f32, cy: f32, title: &str, sub: &str, val: &str, accent: u32, hist: &[f32], max_v: f32, selected: bool| {
            let rr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: cx, top: cy, right: cx + card_w, bottom: cy + card_h }, radiusX: 10.0 * scale, radiusY: 10.0 * scale };
            if let Some(b) = surf.make_brush(card, if selected { 0.98 } else if dark { 0.82 } else { 0.92 }) { surf.rt.FillRoundedRectangle(&rr, &b); }
            let (bc, ba, bw) = if selected { (accent, 0.9, 1.6) } else { (border, if dark { 0.08 } else { 0.07 }, 1.0) };
            if let Some(b) = surf.make_brush(bc, ba) { surf.rt.DrawRoundedRectangle(&rr, &b, bw, None); }
            if let (Some(ref fl), Some(ref fs), Some(ref fb), Some(ab), Some(ref mb)) = (&f_lbl, &f_sub, &f_big, surf.make_brush(accent, 1.0), &bm) {
                surf.draw_text(title, fl, D2D_RECT_F { left: cx + 10.0 * scale, top: cy + 5.0 * scale, right: cx + 70.0 * scale, bottom: cy + 23.0 * scale }, &ab);
                surf.draw_text(val, fb, D2D_RECT_F { left: cx + 52.0 * scale, top: cy + 3.0 * scale, right: cx + card_w - 10.0 * scale, bottom: cy + 27.0 * scale }, &ab);
                surf.draw_text(sub, fs, D2D_RECT_F { left: cx + 10.0 * scale, top: cy + 23.0 * scale, right: cx + card_w - 8.0 * scale, bottom: cy + 39.0 * scale }, mb);
            }
            surf.draw_sparkline(hist, max_v, D2D_RECT_F { left: cx + 8.0 * scale, top: cy + 42.0 * scale, right: cx + card_w - 8.0 * scale, bottom: cy + card_h - 7.0 * scale }, accent, 0.9, 0.22, 1.4);
        };

        let y1 = 36.0 * scale;
        let y2 = y1 + card_h + 10.0 * scale;

        let cpu_h: Vec<f32> = snap.hist_cpu.iter().copied().collect();
        let cpu_t = snap.cpu_temp_c.map(|t| format!(" · {}", format_temp(t, cfg.temp_fahrenheit))).unwrap_or_default();
        let cpu_sub = format!("{}{cpu_t}", if snap.cpu_name.len() > 16 { &snap.cpu_name[..16] } else { &snap.cpu_name });
        draw_card(surf, pad, y1, "CPU", &cpu_sub, &format!("{:.0}%", snap.cpu_percent), colors.cpu, &cpu_h, 100.0, selected_tab == 0);

        let ram_h: Vec<f32> = snap.hist_ram.iter().copied().collect();
        let ram_sub = format!("{:.1} / {:.1} GB", snap.ram_used_bytes as f64 / (1024.0 * 1024.0 * 1024.0), snap.ram_total_bytes as f64 / (1024.0 * 1024.0 * 1024.0));
        draw_card(surf, pad + card_w + 10.0 * scale, y1, "RAM", &ram_sub, &format!("{:.0}%", snap.ram_percent), colors.ram, &ram_h, 100.0, selected_tab == 1);

        // GPU card shows short GPU name + VRAM + Power (W)!
        let gpu_h: Vec<f32> = snap.hist_gpu.iter().copied().collect();
        let gname = snap.gpu_name.replace("NVIDIA GeForce ", "").replace("AMD Radeon(TM) ", "Radeon ");
        let gname_short = if gname.len() > 11 { &gname[..11] } else { &gname };
        let gpwr = snap.gpu_power_w.map(|w| format!(" · {w:.0}W")).unwrap_or_default();
        let gpu_sub = if snap.gpu_vram_total > 0 {
            format!("{gname_short} · {:.1}/{:.0}G{gpwr}", snap.gpu_vram_used as f64 / (1024.0 * 1024.0 * 1024.0), snap.gpu_vram_total as f64 / (1024.0 * 1024.0 * 1024.0))
        } else {
            format!("{gname_short}{gpwr}")
        };
        let gpu_val = if snap.gpu_available { format!("{:.0}%", snap.gpu_percent) } else { "--".into() };
        draw_card(surf, pad, y2, "GPU", &gpu_sub, &gpu_val, colors.gpu, &gpu_h, 100.0, selected_tab == 2);

        // NET card shows active adapter name in small font!
        let net_h: Vec<f32> = snap.hist_down.iter().map(|&v| v as f32).collect();
        let net_max = net_h.iter().copied().fold(10240.0f32, f32::max);
        let adp = if snap.net_active_adapter.len() > 16 { &snap.net_active_adapter[..16] } else { &snap.net_active_adapter };
        let net_sub = format!("{adp} · ↑{}", format_speed(snap.net_up_bps, cfg.net_unit, cfg.decimals));
        draw_card(surf, pad + card_w + 10.0 * scale, y2, "NET ↓", &net_sub, &format_speed(snap.net_down_bps, cfg.net_unit, cfg.decimals), colors.net_down, &net_h, net_max, selected_tab == 3);

        // Per-core CPU mini-bars
        let cores_y = y2 + card_h + 10.0 * scale;
        let cores_h = 42.0 * scale;
        if let Some(b) = surf.make_brush(card, if dark { 0.85 } else { 0.95 }) {
            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: pad, top: cores_y, right: wf - pad, bottom: cores_y + cores_h }, radiusX: 10.0 * scale, radiusY: 10.0 * scale }, &b);
        }
        if let (Some(ref fs), Some(ref bm)) = (&f_sub, &bm) {
            surf.draw_text(&format!("Logical Cores ({}) · Click card above to switch list", snap.cpu_cores.len()), fs, D2D_RECT_F { left: pad + 10.0 * scale, top: cores_y + 2.0 * scale, right: wf - pad - 10.0 * scale, bottom: cores_y + 18.0 * scale }, bm);
        }
        if !snap.cpu_cores.is_empty() {
            let n = snap.cpu_cores.len() as f32;
            let inner_w = wf - pad * 2.0 - 20.0 * scale;
            let bw = (inner_w / n - 2.0 * scale).max(3.0);
            let max_bh = 17.0 * scale;
            let base_y = cores_y + cores_h - 6.0 * scale;
            for (i, &pct) in snap.cpu_cores.iter().enumerate() {
                let bx = pad + 10.0 * scale + i as f32 * (inner_w / n);
                if let Some(tb) = surf.make_brush(border, 0.12) { surf.rt.FillRectangle(&D2D_RECT_F { left: bx, top: base_y - max_bh, right: bx + bw, bottom: base_y }, &tb); }
                let bh = (pct / 100.0).clamp(0.04, 1.0) * max_bh;
                if let Some(fb) = surf.make_brush(blend_threshold_color(colors.cpu, pct, cfg, &colors), 0.92) { surf.rt.FillRectangle(&D2D_RECT_F { left: bx, top: base_y - bh, right: bx + bw, bottom: base_y }, &fb); }
            }
        }

        // Dynamic List Card
        let procs_y = cores_y + cores_h + 10.0 * scale;
        let procs_h = 122.0 * scale;
        if let Some(b) = surf.make_brush(card, if dark { 0.85 } else { 0.95 }) {
            surf.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: pad, top: procs_y, right: wf - pad, bottom: procs_y + procs_h }, radiusX: 10.0 * scale, radiusY: 10.0 * scale }, &b);
        }
        let panel_title = match selected_tab {
            1 => "Top Processes (Max RAM)",
            2 => "Top GPU Processes (Util / VRAM)",
            3 => "Top Network Apps (Up / Down)",
            _ => "Top Processes (Max CPU)",
        };
        if let (Some(ref fl), Some(ref fsr), Some(ref bm)) = (&f_lbl, &f_sub_r, &bm) {
            surf.draw_text(panel_title, fl, D2D_RECT_F { left: pad + 10.0 * scale, top: procs_y + 4.0 * scale, right: wf * 0.65, bottom: procs_y + 22.0 * scale }, bm);
            surf.draw_text(&format!("↓{}  ↑{}", format_bytes_total(snap.net_session_rx), format_bytes_total(snap.net_session_tx)), fsr, D2D_RECT_F { left: wf * 0.56, top: procs_y + 4.0 * scale, right: wf - pad - 10.0 * scale, bottom: procs_y + 22.0 * scale }, bm);
        }
        if let (Some(ref fr), Some(ref frr), Some(ref bt), Some(ref bm)) = (&f_row, &f_row_r, &bt, &bm) {
            match selected_tab {
                1 => {
                    for (i, p) in snap.top_ram_procs.iter().take(5).enumerate() {
                        let ry = procs_y + 24.0 * scale + i as f32 * 18.5 * scale;
                        surf.draw_text(&p.name, fr, D2D_RECT_F { left: pad + 10.0 * scale, top: ry, right: wf - 125.0 * scale, bottom: ry + 18.0 * scale }, bt);
                        surf.draw_text(&format!("{:.0} MB · {:.1}%", p.ram_mb, p.cpu_percent), frr, D2D_RECT_F { left: wf - 135.0 * scale, top: ry, right: wf - pad - 10.0 * scale, bottom: ry + 18.0 * scale }, bm);
                    }
                }
                2 => {
                    if snap.top_gpu_procs.is_empty() {
                        surf.draw_text("No active GPU processes detected", fr, D2D_RECT_F { left: pad + 10.0 * scale, top: procs_y + 34.0 * scale, right: wf - pad - 10.0 * scale, bottom: procs_y + 56.0 * scale }, bm);
                    } else {
                        for (i, g) in snap.top_gpu_procs.iter().take(5).enumerate() {
                            let ry = procs_y + 24.0 * scale + i as f32 * 18.5 * scale;
                            surf.draw_text(&g.name, fr, D2D_RECT_F { left: pad + 10.0 * scale, top: ry, right: wf - 135.0 * scale, bottom: ry + 18.0 * scale }, bt);
                            surf.draw_text(&format!("{:.1}% · {:.0} MB", g.gpu_percent, g.vram_mb), frr, D2D_RECT_F { left: wf - 145.0 * scale, top: ry, right: wf - pad - 10.0 * scale, bottom: ry + 18.0 * scale }, bm);
                        }
                    }
                }
                3 => {
                    if live_net_apps.is_empty() {
                        surf.draw_text(&format!("Active: {}", snap.net_active_adapter), fr, D2D_RECT_F { left: pad + 10.0 * scale, top: procs_y + 30.0 * scale, right: wf - pad - 10.0 * scale, bottom: procs_y + 50.0 * scale }, bt);
                    } else {
                        for (i, (nm, dn, up)) in live_net_apps.iter().take(4).enumerate() {
                            let ry = procs_y + 24.0 * scale + i as f32 * 18.5 * scale;
                            surf.draw_text(nm, fr, D2D_RECT_F { left: pad + 10.0 * scale, top: ry, right: wf - 145.0 * scale, bottom: ry + 18.0 * scale }, bt);
                            surf.draw_text(&format!("↓{} ↑{}", format_speed(*dn, cfg.net_unit, cfg.decimals), format_speed(*up, cfg.net_unit, cfg.decimals)), frr, D2D_RECT_F { left: wf - 150.0 * scale, top: ry, right: wf - pad - 10.0 * scale, bottom: ry + 18.0 * scale }, bm);
                        }
                    }
                }
                _ => {
                    for (i, p) in snap.top_cpu_procs.iter().take(5).enumerate() {
                        let ry = procs_y + 24.0 * scale + i as f32 * 18.5 * scale;
                        surf.draw_text(&p.name, fr, D2D_RECT_F { left: pad + 10.0 * scale, top: ry, right: wf - 125.0 * scale, bottom: ry + 18.0 * scale }, bt);
                        surf.draw_text(&format!("{:.1}% · {:.0} MB", p.cpu_percent, p.ram_mb), frr, D2D_RECT_F { left: wf - 135.0 * scale, top: ry, right: wf - pad - 10.0 * scale, bottom: ry + 18.0 * scale }, bm);
                    }
                }
            }
        }

        // Info strip directly below list card: live Ping (left) + Clicks / Screen Time (right)
        let info_y = procs_y + procs_h + 4.0 * scale;
        if let (Some(ref fs), Some(ref fsr), Some(ref bm)) = (&f_sub, &f_sub_r, &bm) {
            if selected_tab == 3 || cfg.enable_ping {
                let ptxt = if snap.ping_ms >= 0 { format!("Ping ({}): {} ms", cfg.ping_host, snap.ping_ms) } else { format!("Ping ({}): --", cfg.ping_host) };
                surf.draw_text(&ptxt, fs, D2D_RECT_F { left: pad + 4.0 * scale, top: info_y, right: wf * 0.48, bottom: info_y + 18.0 * scale }, bm);
            }
            let mut rparts = Vec::new();
            if cfg.show_screen_time {
                let sh = screen_secs / 3600;
                let sm = (screen_secs % 3600) / 60;
                rparts.push(format!("Screen {sh}h {sm}m"));
            }
            if cfg.show_click_count {
                rparts.push(format!("Clicks {today_clicks}"));
            }
            if !rparts.is_empty() {
                surf.draw_text(&rparts.join(" · "), fsr, D2D_RECT_F { left: wf * 0.42, top: info_y, right: wf - pad - 4.0 * scale, bottom: info_y + 18.0 * scale }, bm);
            }
        }

        // Footer: Task Manager + Net Manager + Minimal Vector Gear Icon
        let by = hf - 40.0 * scale;
        let bh = 28.0 * scale;
        let gear_w = 30.0 * scale;
        let nm_w = 92.0 * scale;
        let tm_w = wf - pad * 2.0 - gear_w - nm_w - 14.0 * scale;

        let draw_btn = |bx: f32, bw: f32, lbl: &str, is_h: bool| {
            let brr = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx, top: by, right: bx + bw, bottom: by + bh }, radiusX: 7.0 * scale, radiusY: 7.0 * scale };
            if let Some(b) = surf.make_brush(card, if is_h { 0.99 } else { 0.86 }) { surf.rt.FillRoundedRectangle(&brr, &b); }
            if let Some(b) = surf.make_brush(border, if is_h { 0.30 } else { 0.14 }) { surf.rt.DrawRoundedRectangle(&brr, &b, 1.0, None); }
            if !lbl.is_empty() {
                if let (Some(ref fb), Some(fg)) = (&f_btn, surf.make_brush(txt, 1.0)) {
                    surf.draw_text(lbl, fb, D2D_RECT_F { left: bx, top: by, right: bx + bw, bottom: by + bh }, &fg);
                }
            }
        };

        draw_btn(pad, tm_w, "Task Manager", hover_btn == 10);
        draw_btn(pad + tm_w + 7.0 * scale, nm_w, "Net Manager", hover_btn == 12);
        let gx = pad + tm_w + 7.0 * scale + nm_w + 7.0 * scale;
        draw_btn(gx, gear_w, "", hover_btn == 11);
        surf.draw_gear_icon(gx + gear_w * 0.5, by + bh * 0.5, 8.0 * scale, if hover_btn == 11 { colors.cpu } else { txt }, 0.95);

        let _ = surf.rt.EndDraw(None, None);
    }

    surf.commit_alpha(hwnd, x, y, cfg.master_alpha);
    (w, h)
}

pub fn popup_hit_test(px: i32, py: i32, w: i32, h: i32, dpi: u32) -> PopupHit {
    let scale = dpi as f32 / 96.0;
    let pad = 14.0 * scale;
    let pxf = px as f32;
    let pyf = py as f32;
    let wf = w as f32;
    let hf = h as f32;

    let by = hf - 40.0 * scale;
    let bh = 28.0 * scale;
    if pyf >= by && pyf <= by + bh {
        let gear_w = 30.0 * scale;
        let nm_w = 92.0 * scale;
        let tm_w = wf - pad * 2.0 - gear_w - nm_w - 14.0 * scale;
        let nm_x = pad + tm_w + 7.0 * scale;
        let gx = nm_x + nm_w + 7.0 * scale;
        if pxf >= pad && pxf <= pad + tm_w { return PopupHit::TaskManager; }
        if pxf >= nm_x && pxf <= nm_x + nm_w { return PopupHit::NetManager; }
        if pxf >= gx && pxf <= gx + gear_w { return PopupHit::Settings; }
    }

    let card_w = (wf - pad * 2.0 - 10.0 * scale) * 0.5;
    let card_h = 88.0 * scale;
    let y1 = 36.0 * scale;
    let y2 = y1 + card_h + 10.0 * scale;
    let x1 = pad;
    let x2 = pad + card_w + 10.0 * scale;
    if pyf >= y1 && pyf <= y1 + card_h {
        if pxf >= x1 && pxf <= x1 + card_w { return PopupHit::Card(0); }
        if pxf >= x2 && pxf <= x2 + card_w { return PopupHit::Card(1); }
    }
    if pyf >= y2 && pyf <= y2 + card_h {
        if pxf >= x1 && pxf <= x1 + card_w { return PopupHit::Card(2); }
        if pxf >= x2 && pxf <= x2 + card_w { return PopupHit::Card(3); }
    }
    PopupHit::None
}
