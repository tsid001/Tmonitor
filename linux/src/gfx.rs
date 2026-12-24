use std::fs;
use std::path::Path;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

pub struct Fonts {
    pub regular: FontArc,
    pub bold: FontArc,
}

impl Fonts {
    pub fn load() -> Self {
        let reg_candidates = [
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ];
        let bold_candidates = [
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        ];
        let regular = reg_candidates
            .iter()
            .find_map(|p| fs::read(p).ok().and_then(|b| FontArc::try_from_vec(b).ok()))
            .expect("No system sans-serif TTF font found");
        let bold = bold_candidates
            .iter()
            .find_map(|p| fs::read(p).ok().and_then(|b| FontArc::try_from_vec(b).ok()))
            .unwrap_or_else(|| regular.clone());
        Self { regular, bold }
    }
}

#[inline]
pub fn rgba(rgb: u32, a: u8) -> Color {
    Color::from_rgba8(
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
        a,
    )
}

#[inline]
pub fn mul_alpha(a: u8, master: u8) -> u8 {
    ((a as u16 * master as u16) / 255) as u8
}

pub fn round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.clamp(0.0, (w * 0.5).min(h * 0.5));
    let mut pb = PathBuilder::new();
    if r <= 0.25 {
        pb.push_rect(Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    let k = r * 0.5522848;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn fill_round_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
    if let Some(path) = round_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

pub fn stroke_round_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, col: Color) {
    if let Some(path) = round_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        let mut stroke = Stroke::default();
        stroke.width = width;
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

pub fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, col: Color) {
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        let mut paint = Paint::default();
        paint.set_color(col);
        pm.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

pub fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: Color) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r.max(0.5));
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

pub fn draw_line(pm: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, col: Color) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        let mut stroke = Stroke::default();
        stroke.width = width;
        stroke.line_cap = LineCap::Round;
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

pub fn stroke_arc(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    r: f32,
    start_deg: f32,
    sweep_deg: f32,
    width: f32,
    col: Color,
) {
    if sweep_deg.abs() < 0.5 || r <= 0.5 { return; }
    let steps = (sweep_deg.abs() / 6.0).ceil().max(4.0) as usize;
    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let rad = (start_deg + sweep_deg * t).to_radians();
        let px = cx + rad.cos() * r;
        let py = cy + rad.sin() * r;
        if i == 0 { pb.move_to(px, py); } else { pb.line_to(px, py); }
    }
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        let mut stroke = Stroke::default();
        stroke.width = width;
        stroke.line_cap = LineCap::Round;
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

pub fn fill_pie_slice(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    r: f32,
    start_deg: f32,
    sweep_deg: f32,
    col: Color,
) {
    if sweep_deg <= 0.2 || r <= 0.5 { return; }
    let steps = (sweep_deg / 3.0).ceil().max(4.0) as usize;
    let mut pb = PathBuilder::new();
    pb.move_to(cx, cy);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let rad = (start_deg + sweep_deg * t).to_radians();
        pb.line_to(cx + rad.cos() * r, cy + rad.sin() * r);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

pub fn draw_sparkline(
    pm: &mut Pixmap,
    vals: &[f32],
    max_val: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rgb: u32,
    stroke_a: u8,
    fill_a: u8,
    line_w: f32,
    variant: u8, // 0=Filled, 1=Line, 2=MiniBars, 3=DotPlot
) {
    if vals.is_empty() || w <= 2.0 || h <= 2.0 { return; }
    let mx = max_val.max(0.001);
    let base_y = y + h;

    if variant == 2 {
        let n = vals.len().min(20);
        let start = vals.len().saturating_sub(n);
        let slice = &vals[start..];
        let bw = (w / n as f32).max(1.5);
        for (i, &v) in slice.iter().enumerate() {
            let bh = ((v / mx).clamp(0.0, 1.0) * h).max(if v > 0.0 { 1.0 } else { 0.0 });
            fill_rect(pm, x + i as f32 * bw, base_y - bh, (bw - 1.0).max(1.0), bh, rgba(rgb, fill_a.max(140)));
        }
        return;
    }

    if variant == 3 {
        let n = vals.len();
        let step = if n > 1 { w / (n - 1) as f32 } else { 0.0 };
        for (i, &v) in vals.iter().enumerate() {
            let px = x + i as f32 * step;
            let py = base_y - (v / mx).clamp(0.0, 1.0) * (h - 2.0) - 1.0;
            fill_circle(pm, px, py, (line_w * 0.9).clamp(1.0, 2.5), rgba(rgb, stroke_a));
        }
        return;
    }

    let n = vals.len();
    let step = if n > 1 { w / (n - 1) as f32 } else { w };
    let mut pts = Vec::with_capacity(n);
    for (i, &v) in vals.iter().enumerate() {
        let px = if n > 1 { x + i as f32 * step } else { x + w };
        let py = base_y - (v / mx).clamp(0.0, 1.0) * (h - 2.0) - 1.0;
        pts.push((px, py));
    }

    if variant == 0 && pts.len() >= 2 && fill_a > 0 {
        let mut pb = PathBuilder::new();
        pb.move_to(pts[0].0, base_y);
        for &(px, py) in &pts { pb.line_to(px, py); }
        pb.line_to(pts.last().unwrap().0, base_y);
        pb.close();
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(rgba(rgb, fill_a));
            paint.anti_alias = true;
            pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    if pts.len() >= 2 && stroke_a > 0 {
        let mut pb = PathBuilder::new();
        pb.move_to(pts[0].0, pts[0].1);
        for &(px, py) in &pts[1..] { pb.line_to(px, py); }
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(rgba(rgb, stroke_a));
            paint.anti_alias = true;
            let mut stroke = Stroke::default();
            stroke.width = line_w.max(0.8);
            stroke.line_cap = LineCap::Round;
            stroke.line_join = LineJoin::Round;
            pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }
}

pub fn draw_gear_icon(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: Color) {
    let teeth = 8;
    for i in 0..teeth {
        let ang = (i as f32 * 360.0 / teeth as f32).to_radians();
        let x0 = cx + ang.cos() * (r * 0.62);
        let y0 = cy + ang.sin() * (r * 0.62);
        let x1 = cx + ang.cos() * r;
        let y1 = cy + ang.sin() * r;
        draw_line(pm, x0, y0, x1, y1, (r * 0.34).max(1.8), col);
    }
    stroke_arc(pm, cx, cy, r * 0.56, 0.0, 360.0, (r * 0.28).max(1.5), col);
}

pub fn draw_arrow_down(pm: &mut Pixmap, cx: f32, cy: f32, sz: f32, col: Color) {
    let h = sz * 0.5;
    let w = sz * 0.36;
    let sw = (sz * 0.16).clamp(1.1, 1.8);
    draw_line(pm, cx, cy - h, cx, cy + h - 0.5, sw, col);
    draw_line(pm, cx - w, cy + h * 0.18, cx, cy + h - 0.3, sw, col);
    draw_line(pm, cx + w, cy + h * 0.18, cx, cy + h - 0.3, sw, col);
}

pub fn draw_arrow_up(pm: &mut Pixmap, cx: f32, cy: f32, sz: f32, col: Color) {
    let h = sz * 0.5;
    let w = sz * 0.36;
    let sw = (sz * 0.16).clamp(1.1, 1.8);
    draw_line(pm, cx, cy + h, cx, cy - h + 0.5, sw, col);
    draw_line(pm, cx - w, cy - h * 0.18, cx, cy - h + 0.3, sw, col);
    draw_line(pm, cx + w, cy - h * 0.18, cx, cy - h + 0.3, sw, col);
}

pub fn draw_chevron_down(pm: &mut Pixmap, cx: f32, cy: f32, sz: f32, col: Color) {
    let w = sz * 0.45;
    let h = sz * 0.26;
    draw_line(pm, cx - w, cy - h, cx, cy + h, 1.4, col);
    draw_line(pm, cx + w, cy - h, cx, cy + h, 1.4, col);
}

pub fn draw_battery_icon(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, pct: u8, col: Color, bg_col: Color) {
    stroke_round_rect(pm, x, y, w - 2.0, h, 2.0, 1.3, col);
    fill_rect(pm, x + w - 2.0, y + h * 0.28, 2.0, h * 0.44, col);
    let inner_w = ((w - 6.0) * (pct.min(100) as f32 / 100.0)).max(0.0);
    if inner_w > 0.5 {
        fill_rect(pm, x + 2.0, y + 2.0, inner_w, h - 4.0, col);
    } else {
        fill_rect(pm, x + 2.0, y + 2.0, 1.0, h - 4.0, bg_col);
    }
}

pub fn measure_text(font: &FontArc, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    let mut w = 0.0f32;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev { w += scaled.kern(p, gid); }
        w += scaled.h_advance(gid);
        prev = Some(gid);
    }
    w
}

/// Blends anti-aliased glyph coverage onto a premultiplied tiny-skia Pixmap.
pub fn draw_text(
    pm: &mut Pixmap,
    font: &FontArc,
    size: f32,
    x: f32,
    y_top: f32,
    text: &str,
    rgb: u32,
    alpha: u8,
) {
    if text.is_empty() || alpha == 0 { return; }
    let scaled = font.as_scaled(PxScale::from(size));
    let baseline = y_top + scaled.ascent();
    let pw = pm.width() as i32;
    let ph = pm.height() as i32;
    let data = pm.data_mut();

    let sr = ((rgb >> 16) & 0xFF) as f32 / 255.0;
    let sg = ((rgb >> 8) & 0xFF) as f32 / 255.0;
    let sb = (rgb & 0xFF) as f32 / 255.0;
    let sa_base = alpha as f32 / 255.0;

    let mut pen_x = x;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev { pen_x += scaled.kern(p, gid); }
        let glyph = gid.with_scale_and_position(PxScale::from(size), ab_glyph::point(pen_x, baseline));
        if let Some(outlined) = scaled.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px < 0 || py < 0 || px >= pw || py >= ph { return; }
                let sa = (cov * sa_base).clamp(0.0, 1.0);
                if sa <= 0.004 { return; }
                let idx = ((py * pw + px) * 4) as usize;
                // tiny-skia stores premultiplied RGBA
                let dr = data[idx] as f32 / 255.0;
                let dg = data[idx + 1] as f32 / 255.0;
                let db = data[idx + 2] as f32 / 255.0;
                let da = data[idx + 3] as f32 / 255.0;
                let inv = 1.0 - sa;
                let oa = sa + da * inv;
                let or_ = sr * sa + dr * inv;
                let og = sg * sa + dg * inv;
                let ob = sb * sa + db * inv;
                data[idx] = (or_.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 1] = (og.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 2] = (ob.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 3] = (oa.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            });
        }
        pen_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

pub fn draw_text_right(
    pm: &mut Pixmap,
    font: &FontArc,
    size: f32,
    right_x: f32,
    y_top: f32,
    text: &str,
    rgb: u32,
    alpha: u8,
) {
    let w = measure_text(font, size, text);
    draw_text(pm, font, size, right_x - w, y_top, text, rgb, alpha);
}

/// Convert premultiplied RGBA Pixmap to X11 little-endian BGRA bytes.
pub fn to_bgra(pm: &Pixmap) -> Vec<u8> {
    let src = pm.data();
    let mut out = vec![0u8; src.len()];
    for i in (0..src.len()).step_by(4) {
        out[i] = src[i + 2];     // B
        out[i + 1] = src[i + 1]; // G
        out[i + 2] = src[i];     // R
        out[i + 3] = src[i + 3]; // A
    }
    out
}

/// Convert premultiplied RGBA Pixmap to opaque BGRX composited over a solid RGB background.
pub fn to_bgrx_over(pm: &Pixmap, bg_rgb: u32) -> Vec<u8> {
    let src = pm.data();
    let br = ((bg_rgb >> 16) & 0xFF) as f32;
    let bg = ((bg_rgb >> 8) & 0xFF) as f32;
    let bb = (bg_rgb & 0xFF) as f32;
    let mut out = vec![0u8; src.len()];
    for i in (0..src.len()).step_by(4) {
        let a = src[i + 3] as f32 / 255.0;
        let inv = 1.0 - a;
        let r = (src[i] as f32 + br * inv).clamp(0.0, 255.0) as u8;
        let g = (src[i + 1] as f32 + bg * inv).clamp(0.0, 255.0) as u8;
        let b = (src[i + 2] as f32 + bb * inv).clamp(0.0, 255.0) as u8;
        out[i] = b;
        out[i + 1] = g;
        out[i + 2] = r;
        out[i + 3] = 255;
    }
    out
}

/// Zero-dependency PNG writer (uncompressed zlib stored blocks + CRC32 + Adler32).
pub fn save_png(pm: &Pixmap, path: &Path) -> Result<(), String> {
    let w = pm.width();
    let h = pm.height();
    let src = pm.data();
    // Un-premultiply RGBA for standard PNG
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0); // filter byte None
        for x in 0..w as usize {
            let i = (y * w as usize + x) * 4;
            let a = src[i + 3];
            if a == 0 {
                raw.extend_from_slice(&[0, 0, 0, 0]);
            } else if a == 255 {
                raw.extend_from_slice(&[src[i], src[i + 1], src[i + 2], 255]);
            } else {
                let af = a as f32 / 255.0;
                raw.push((src[i] as f32 / af).clamp(0.0, 255.0) as u8);
                raw.push((src[i + 1] as f32 / af).clamp(0.0, 255.0) as u8);
                raw.push((src[i + 2] as f32 / af).clamp(0.0, 255.0) as u8);
                raw.push(a);
            }
        }
    }

    let mut z = Vec::with_capacity(raw.len() + raw.len() / 65535 * 5 + 16);
    z.extend_from_slice(&[0x78, 0x01]);
    let mut off = 0usize;
    while off < raw.len() {
        let chunk = (raw.len() - off).min(65535);
        let last = off + chunk == raw.len();
        z.push(if last { 1 } else { 0 });
        let len = chunk as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(&raw[off..off + chunk]);
        off += chunk;
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = Vec::new();
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // RGBA
    write_chunk(&mut out, *b"IHDR", &ihdr);
    write_chunk(&mut out, *b"IDAT", &z);
    write_chunk(&mut out, *b"IEND", &[]);
    fs::write(path, out).map_err(|e| e.to_string())
}

fn write_chunk(out: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(data);
    let mut buf = Vec::with_capacity(4 + data.len());
    buf.extend_from_slice(&tag);
    buf.extend_from_slice(data);
    out.extend_from_slice(&crc32(&buf).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &byte in data {
        c ^= byte as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}
