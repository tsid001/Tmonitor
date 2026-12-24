use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn generate_icon_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let half = s * 0.5;
    let rad = s * 0.22;
    let edge = s * 0.455;

    let bars: [(f32, f32, f32, f32, [u8; 3]); 4] = [
        (0.18, 0.30, 0.42, 0.78, [0x60, 0xA5, 0xFA]), // CPU blue
        (0.35, 0.47, 0.25, 0.78, [0x34, 0xD3, 0x99]), // RAM emerald
        (0.52, 0.64, 0.50, 0.78, [0xC0, 0x84, 0xFC]), // GPU purple
        (0.69, 0.81, 0.33, 0.78, [0x38, 0xBD, 0xF8]), // NET sky
    ];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let nx = fx / s;
            let ny = fy / s;

            // Signed distance to rounded squircle
            let dx = (fx - half).abs() - (edge - rad);
            let dy = (fy - half).abs() - (edge - rad);
            let ox = dx.max(0.0);
            let oy = dy.max(0.0);
            let dist = (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - rad;

            let idx = ((y * size + x) * 4) as usize;
            if dist > 0.75 {
                continue;
            }
            let alpha = ((0.75 - dist) / 1.5).clamp(0.0, 1.0);

            // Subtle vertical dark slate gradient background
            let mut r = (20.0 + ny * 8.0) as f32;
            let mut g = (24.0 + ny * 10.0) as f32;
            let mut b = (34.0 + ny * 14.0) as f32;

            // Crisp subtle border highlight
            if dist > -s * 0.045 {
                let rim = ((dist + s * 0.045) / (s * 0.045)).clamp(0.0, 1.0);
                r += rim * 42.0;
                g += rim * 48.0;
                b += rim * 64.0;
            }

            // Rounded telemetry bars
            for &(x0, x1, y0, y1, rgb) in &bars {
                let br = (x1 - x0) * 0.45;
                let cx = (x0 + x1) * 0.5;
                let cy = (y0 + y1) * 0.5;
                let hw = (x1 - x0) * 0.5 - br;
                let hh = (y1 - y0) * 0.5 - br;
                let bdx = (nx - cx).abs() - hw;
                let bdy = (ny - cy).abs() - hh;
                let bdist = (bdx.max(0.0).powi(2) + bdy.max(0.0).powi(2)).sqrt()
                    + bdx.max(bdy).min(0.0)
                    - br;
                if bdist < 0.008 {
                    let ba = ((0.008 - bdist) / 0.016).clamp(0.0, 1.0);
                    let shade = 0.85 + 0.15 * (1.0 - (ny - y0) / (y1 - y0).max(0.01));
                    r = r * (1.0 - ba) + (rgb[0] as f32 * shade) * ba;
                    g = g * (1.0 - ba) + (rgb[1] as f32 * shade) * ba;
                    b = b * (1.0 - ba) + (rgb[2] as f32 * shade) * ba;
                }
            }

            // ICO BMP uses BGRA bottom-up
            out[idx] = b.clamp(0.0, 255.0) as u8;
            out[idx + 1] = g.clamp(0.0, 255.0) as u8;
            out[idx + 2] = r.clamp(0.0, 255.0) as u8;
            out[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

fn write_ico(path: &Path) {
    let sizes = [16u32, 32u32, 48u32, 64u32];
    let mut entries: Vec<(u32, Vec<u8>)> = Vec::new();
    for &sz in &sizes {
        let rgba = generate_icon_rgba(sz);
        let and_row_bytes = (((sz + 31) / 32) * 4) as usize;
        let and_mask = vec![0u8; and_row_bytes * sz as usize];

        let mut bmp = Vec::with_capacity(40 + rgba.len() + and_mask.len());
        bmp.extend_from_slice(&40u32.to_le_bytes()); // biSize
        bmp.extend_from_slice(&(sz as i32).to_le_bytes()); // biWidth
        bmp.extend_from_slice(&((sz * 2) as i32).to_le_bytes()); // biHeight (color + AND)
        bmp.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
        bmp.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
        bmp.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
        bmp.extend_from_slice(&(rgba.len() as u32).to_le_bytes()); // biSizeImage
        bmp.extend_from_slice(&0i32.to_le_bytes());
        bmp.extend_from_slice(&0i32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());

        // Flip rows vertically (bottom-up for ICO DIB)
        let row_bytes = (sz * 4) as usize;
        for y in (0..sz as usize).rev() {
            bmp.extend_from_slice(&rgba[y * row_bytes..(y + 1) * row_bytes]);
        }
        bmp.extend_from_slice(&and_mask);
        entries.push((sz, bmp));
    }

    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    ico.extend_from_slice(&(entries.len() as u16).to_le_bytes());

    let mut offset = 6u32 + (entries.len() as u32) * 16u32;
    for (sz, data) in &entries {
        ico.push(if *sz >= 256 { 0 } else { *sz as u8 });
        ico.push(if *sz >= 256 { 0 } else { *sz as u8 });
        ico.push(0); // color count
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bit count
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in &entries {
        ico.extend_from_slice(data);
    }
    fs::write(path, ico).expect("write tmonitor.ico");
}

fn find_rc_exe() -> Option<PathBuf> {
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(read_dir) = fs::read_dir(kits) {
        let mut versions: Vec<PathBuf> = read_dir
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join("x64").join("rc.exe").exists())
            .collect();
        versions.sort();
        if let Some(last) = versions.last() {
            return Some(last.join("x64").join("rc.exe"));
        }
    }
    None
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let manifest_path = manifest_dir.join("app.manifest");
    let assets_dir = manifest_dir.join("assets");
    let _ = fs::create_dir_all(&assets_dir);
    let ico_path = assets_dir.join("tmonitor.ico");
    write_ico(&ico_path);

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("tmonitor.rc");
    let res_path = out_dir.join("tmonitor.res");

    let ico_esc = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_content = format!("1 ICON \"{ico_esc}\"\n");
    fs::write(&rc_path, rc_content).expect("write tmonitor.rc");

    if let Some(rc_exe) = find_rc_exe() {
        let status = Command::new(rc_exe)
            .args([
                "/nologo",
                "/fo",
                res_path.to_str().unwrap(),
                rc_path.to_str().unwrap(),
            ])
            .status();
        if status.map(|s| s.success()).unwrap_or(false) {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
    }

    println!("cargo:rerun-if-changed={}", manifest_path.display());
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest_path.display()
    );
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
}
