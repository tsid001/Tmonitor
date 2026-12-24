use std::collections::{HashMap, VecDeque};
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::{AppConfig, NetUnit};

pub const HISTORY_LEN: usize = 60;

#[derive(Debug, Clone)]
pub struct ProcessEntry {
    pub name: String,
    pub cpu_pct: f32,
    pub mem_mb: f32,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct DiskDriveInfo {
    pub letter: String,
    pub used_gb: f32,
    pub total_gb: f32,
    pub free_pct: f32,
    pub util_pct: f32,
}

#[derive(Debug, Clone, Default)]
pub struct GpuShared {
    pub available: bool,
    pub name: String,
    pub util_pct: f32,
    pub vram_used_gb: f32,
    pub vram_total_gb: f32,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub cpu_name: String,
    pub cpu_total: f32,
    pub cpu_cores: Vec<f32>,
    pub cpu_temp_c: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub ram_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_free_gb: f32,
    pub gpu_available: bool,
    pub gpu_name: String,
    pub gpu_util: f32,
    pub gpu_vram_used_gb: f32,
    pub gpu_vram_total_gb: f32,
    pub gpu_temp_c: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub net_adapter_name: String,
    pub net_down_bps: f64,
    pub net_up_bps: f64,
    pub net_peak_down_bps: f64,
    pub net_peak_up_bps: f64,
    pub net_session_rx: u64,
    pub net_session_tx: u64,
    pub last_net_delta: (u64, u64, f64),
    pub ping_ms: i32,
    pub battery_present: bool,
    pub battery_percent: u8,
    pub battery_charging: bool,
    pub disk_util_pct: f32,
    pub drives: Vec<DiskDriveInfo>,
    pub fps: f32,
    pub fps_available: bool,
    pub uptime_secs: u64,
    pub top_procs: Vec<ProcessEntry>,
    pub active_net_apps: Vec<(String, u32)>,
    pub hist_cpu: VecDeque<f32>,
    pub hist_ram: VecDeque<f32>,
    pub hist_gpu: VecDeque<f32>,
    pub hist_down: VecDeque<f64>,
    pub hist_up: VecDeque<f64>,
    pub hist_cpu_temp: VecDeque<f32>,
    pub hist_disk: VecDeque<f32>,
    pub hist_fps: VecDeque<f32>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            cpu_name: "Processor".into(),
            cpu_total: 0.0,
            cpu_cores: Vec::new(),
            cpu_temp_c: None,
            cpu_power_w: None,
            ram_pct: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_free_gb: 0.0,
            gpu_available: false,
            gpu_name: String::new(),
            gpu_util: 0.0,
            gpu_vram_used_gb: 0.0,
            gpu_vram_total_gb: 0.0,
            gpu_temp_c: None,
            gpu_power_w: None,
            net_adapter_name: "Network".into(),
            net_down_bps: 0.0,
            net_up_bps: 0.0,
            net_peak_down_bps: 0.0,
            net_peak_up_bps: 0.0,
            net_session_rx: 0,
            net_session_tx: 0,
            last_net_delta: (0, 0, 0.0),
            ping_ms: -1,
            battery_present: false,
            battery_percent: 0,
            battery_charging: false,
            disk_util_pct: 0.0,
            drives: Vec::new(),
            fps: 60.0,
            fps_available: false,
            uptime_secs: 0,
            top_procs: Vec::new(),
            active_net_apps: Vec::new(),
            hist_cpu: VecDeque::with_capacity(HISTORY_LEN),
            hist_ram: VecDeque::with_capacity(HISTORY_LEN),
            hist_gpu: VecDeque::with_capacity(HISTORY_LEN),
            hist_down: VecDeque::with_capacity(HISTORY_LEN),
            hist_up: VecDeque::with_capacity(HISTORY_LEN),
            hist_cpu_temp: VecDeque::with_capacity(HISTORY_LEN),
            hist_disk: VecDeque::with_capacity(HISTORY_LEN),
            hist_fps: VecDeque::with_capacity(HISTORY_LEN),
        }
    }
}

fn push_f32(q: &mut VecDeque<f32>, v: f32) {
    if q.len() >= HISTORY_LEN { q.pop_front(); }
    q.push_back(v);
}

fn push_f64(q: &mut VecDeque<f64>, v: f64) {
    if q.len() >= HISTORY_LEN { q.pop_front(); }
    q.push_back(v);
}

fn ema_f32(prev: f32, cur: f32, s: f32) -> f32 {
    if prev == 0.0 || s <= 0.01 { cur } else { prev * s + cur * (1.0 - s) }
}

fn ema_f64(prev: f64, cur: f64, s: f32) -> f64 {
    let sf = s as f64;
    if prev == 0.0 || sf <= 0.01 { cur } else { prev * sf + cur * (1.0 - sf) }
}

pub fn format_speed(bps: f64, unit: NetUnit, dec: usize) -> String {
    let v = bps.max(0.0);
    match unit {
        NetUnit::KiloBytes => format!("{:.*}K", dec, v / 1024.0),
        NetUnit::MegaBytes => format!("{:.*}M", dec.max(1), v / (1024.0 * 1024.0)),
        NetUnit::AutoBits => {
            let bits = v * 8.0;
            if bits >= 1_000_000_000.0 { format!("{:.1}Gb", bits / 1e9) }
            else if bits >= 1_000_000.0 { format!("{:.1}Mb", bits / 1e6) }
            else if bits >= 1_000.0 { format!("{:.0}Kb", bits / 1e3) }
            else { format!("{:.0}b", bits) }
        }
        NetUnit::AutoBytes => {
            if v >= 1024.0 * 1024.0 * 1024.0 { format!("{:.1}G", v / (1024.0 * 1024.0 * 1024.0)) }
            else if v >= 1024.0 * 1024.0 { format!("{:.1}M", v / (1024.0 * 1024.0)) }
            else if v >= 1024.0 { format!("{:.0}K", v / 1024.0) }
            else { format!("{:.0}B", v) }
        }
    }
}

pub fn format_temp(c: f32, fahrenheit: bool) -> String {
    if fahrenheit { format!("{:.0}°F", c * 9.0 / 5.0 + 32.0) } else { format!("{:.0}°", c) }
}

pub fn format_uptime(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h >= 24 {
        format!("{}d {}h", h / 24, h % 24)
    } else if h > 0 {
        format!("{}h {}m", h, m)
    } else {
        format!("{}m", m)
    }
}

fn read_cpu_name() -> String {
    if let Ok(txt) = fs::read_to_string("/proc/cpuinfo") {
        for line in txt.lines() {
            if let Some(rest) = line.strip_prefix("model name") {
                if let Some(val) = rest.split(':').nth(1) {
                    let s = val.trim()
                        .replace("CPU", "")
                        .replace("Processor", "")
                        .replace("(R)", "")
                        .replace("(TM)", "")
                        .trim()
                        .to_string();
                    let compact: String = s.split_whitespace().take(4).collect::<Vec<_>>().join(" ");
                    if !compact.is_empty() {
                        return compact;
                    }
                }
            }
        }
    }
    "CPU".into()
}

pub struct Telemetry {
    pub snapshot: Snapshot,
    prev_cpu_total: (u64, u64),
    prev_cores: Vec<(u64, u64)>,
    prev_net: (u64, u64),
    prev_net_time: Instant,
    prev_disk_busy: u64,
    prev_disk_time: Instant,
    prev_rapl_uj: u64,
    prev_rapl_time: Instant,
    prev_proc_ticks: HashMap<u32, u64>,
    prev_proc_total: u64,
    last_proc_scan: Instant,
    last_df_scan: Instant,
    last_net_apps_scan: Instant,
    gpu_shared: Arc<Mutex<GpuShared>>,
    ping_ms: Arc<AtomicI32>,
    ping_enabled: Arc<AtomicBool>,
    ping_host: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Telemetry {
    pub fn new(cfg: &AppConfig) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let gpu_shared = Arc::new(Mutex::new(GpuShared::default()));
        let ping_ms = Arc::new(AtomicI32::new(-1));
        let ping_enabled = Arc::new(AtomicBool::new(cfg.show_ping_bar));
        let ping_host = Arc::new(Mutex::new(cfg.ping_host.clone()));

        // Background GPU probe (nvidia-smi works on native Linux & WSL 2; falls back to /sys/class/drm)
        {
            let gs = Arc::clone(&gpu_shared);
            let st = Arc::clone(&stop);
            std::thread::spawn(move || {
                loop {
                    if st.load(Ordering::Relaxed) { break; }
                    if let Some(info) = probe_gpu() {
                        if let Ok(mut g) = gs.lock() { *g = info; }
                    }
                    for _ in 0..15 {
                        if st.load(Ordering::Relaxed) { return; }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            });
        }

        // Background Ping thread (only active when ping meter is enabled)
        {
            let pms = Arc::clone(&ping_ms);
            let pen = Arc::clone(&ping_enabled);
            let phost = Arc::clone(&ping_host);
            let st = Arc::clone(&stop);
            std::thread::spawn(move || {
                loop {
                    if st.load(Ordering::Relaxed) { break; }
                    if pen.load(Ordering::Relaxed) {
                        let host = phost.lock().map(|h| h.clone()).unwrap_or_else(|_| "1.1.1.1".into());
                        let ms = run_ping(&host);
                        pms.store(ms, Ordering::Relaxed);
                    } else {
                        pms.store(-1, Ordering::Relaxed);
                    }
                    for _ in 0..25 {
                        if st.load(Ordering::Relaxed) { return; }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            });
        }

        let mut snap = Snapshot::default();
        snap.cpu_name = read_cpu_name();

        let mut t = Self {
            snapshot: snap,
            prev_cpu_total: (0, 0),
            prev_cores: Vec::new(),
            prev_net: (0, 0),
            prev_net_time: Instant::now(),
            prev_disk_busy: 0,
            prev_disk_time: Instant::now(),
            prev_rapl_uj: 0,
            prev_rapl_time: Instant::now(),
            prev_proc_ticks: HashMap::new(),
            prev_proc_total: 0,
            last_proc_scan: Instant::now() - Duration::from_secs(10),
            last_df_scan: Instant::now() - Duration::from_secs(30),
            last_net_apps_scan: Instant::now() - Duration::from_secs(10),
            gpu_shared,
            ping_ms,
            ping_enabled,
            ping_host,
            stop,
        };
        t.sample_cpu(0.0);
        t.sample_ram();
        t.sample_net(0.0, true);
        t.sample_disk_util();
        t.sample_disk_spaces();
        t.sample_processes();
        t
    }

    pub fn set_monitor_hz(&mut self, hz: f32) {
        if hz > 1.0 && hz <= 1000.0 {
            self.snapshot.fps = hz.round();
            self.snapshot.fps_available = true;
        }
    }

    pub fn reset_net_session(&mut self) {
        self.snapshot.net_session_rx = 0;
        self.snapshot.net_session_tx = 0;
        self.snapshot.net_peak_down_bps = 0.0;
        self.snapshot.net_peak_up_bps = 0.0;
    }

    pub fn update(&mut self, cfg: &AppConfig, need_procs: bool) {
        self.ping_enabled.store(cfg.show_ping_bar, Ordering::Relaxed);
        if let Ok(mut h) = self.ping_host.lock() {
            if *h != cfg.ping_host { *h = cfg.ping_host.clone(); }
        }

        let s = cfg.smoothing;
        self.sample_cpu(s);
        self.sample_ram();
        self.sample_net(s, false);
        self.sample_cpu_temp();
        self.sample_cpu_power();
        self.sample_battery();
        self.sample_disk_util();
        self.sample_uptime();

        if let Ok(g) = self.gpu_shared.lock() {
            self.snapshot.gpu_available = g.available;
            if g.available {
                self.snapshot.gpu_name = g.name.clone();
                self.snapshot.gpu_util = ema_f32(self.snapshot.gpu_util, g.util_pct, s);
                self.snapshot.gpu_vram_used_gb = g.vram_used_gb;
                self.snapshot.gpu_vram_total_gb = g.vram_total_gb;
                self.snapshot.gpu_temp_c = g.temp_c;
                self.snapshot.gpu_power_w = g.power_w;
            }
        }
        self.snapshot.ping_ms = self.ping_ms.load(Ordering::Relaxed);

        if self.last_df_scan.elapsed() >= Duration::from_secs(5) {
            self.sample_disk_spaces();
            self.last_df_scan = Instant::now();
        }
        if self.last_net_apps_scan.elapsed() >= Duration::from_secs(2) {
            self.snapshot.active_net_apps = scan_active_net_apps();
            self.last_net_apps_scan = Instant::now();
        }
        if need_procs || self.last_proc_scan.elapsed() >= Duration::from_secs(2) {
            if self.last_proc_scan.elapsed() >= Duration::from_millis(1600) {
                self.sample_processes();
                self.last_proc_scan = Instant::now();
            }
        }

        push_f32(&mut self.snapshot.hist_cpu, self.snapshot.cpu_total);
        push_f32(&mut self.snapshot.hist_ram, self.snapshot.ram_pct);
        push_f32(&mut self.snapshot.hist_gpu, self.snapshot.gpu_util);
        push_f64(&mut self.snapshot.hist_down, self.snapshot.net_down_bps);
        push_f64(&mut self.snapshot.hist_up, self.snapshot.net_up_bps);
        push_f32(&mut self.snapshot.hist_disk, self.snapshot.disk_util_pct);
        if let Some(tc) = self.snapshot.cpu_temp_c {
            push_f32(&mut self.snapshot.hist_cpu_temp, tc);
        }
        if self.snapshot.fps_available {
            push_f32(&mut self.snapshot.hist_fps, self.snapshot.fps);
        }
    }

    fn sample_cpu(&mut self, s: f32) {
        let Ok(txt) = fs::read_to_string("/proc/stat") else { return; };
        let mut core_idx = 0usize;
        for line in txt.lines() {
            if line.starts_with("cpu ") {
                if let Some((tot, idle)) = parse_cpu_line(line) {
                    if self.prev_cpu_total.0 > 0 && tot > self.prev_cpu_total.0 {
                        let dt = (tot - self.prev_cpu_total.0) as f32;
                        let di = idle.saturating_sub(self.prev_cpu_total.1) as f32;
                        let pct = ((dt - di) / dt * 100.0).clamp(0.0, 100.0);
                        self.snapshot.cpu_total = ema_f32(self.snapshot.cpu_total, pct, s);
                    }
                    self.prev_cpu_total = (tot, idle);
                }
            } else if line.starts_with("cpu") && line.as_bytes().get(3).map(|b| b.is_ascii_digit()).unwrap_or(false) {
                if let Some((tot, idle)) = parse_cpu_line(line) {
                    if self.prev_cores.len() <= core_idx {
                        self.prev_cores.push((tot, idle));
                        self.snapshot.cpu_cores.push(0.0);
                    } else {
                        let prev = self.prev_cores[core_idx];
                        if tot > prev.0 {
                            let dt = (tot - prev.0) as f32;
                            let di = idle.saturating_sub(prev.1) as f32;
                            let pct = ((dt - di) / dt * 100.0).clamp(0.0, 100.0);
                            self.snapshot.cpu_cores[core_idx] = ema_f32(self.snapshot.cpu_cores[core_idx], pct, s);
                        }
                        self.prev_cores[core_idx] = (tot, idle);
                    }
                    core_idx += 1;
                }
            }
        }
    }

    fn sample_ram(&mut self) {
        let Ok(txt) = fs::read_to_string("/proc/meminfo") else { return; };
        let (mut total_kb, mut avail_kb) = (0u64, 0u64);
        for line in txt.lines() {
            if let Some(r) = line.strip_prefix("MemTotal:") {
                total_kb = r.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0);
            } else if let Some(r) = line.strip_prefix("MemAvailable:") {
                avail_kb = r.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0);
            }
        }
        if total_kb > 0 {
            let used_kb = total_kb.saturating_sub(avail_kb);
            self.snapshot.ram_total_gb = total_kb as f32 / (1024.0 * 1024.0);
            self.snapshot.ram_used_gb = used_kb as f32 / (1024.0 * 1024.0);
            self.snapshot.ram_free_gb = avail_kb as f32 / (1024.0 * 1024.0);
            self.snapshot.ram_pct = (used_kb as f32 / total_kb as f32 * 100.0).clamp(0.0, 100.0);
        }
    }

    fn sample_net(&mut self, s: f32, prime: bool) {
        let Ok(txt) = fs::read_to_string("/proc/net/dev") else { return; };
        let (mut rx_sum, mut tx_sum) = (0u64, 0u64);
        let mut best_name = String::new();
        let mut best_bytes = 0u64;
        for line in txt.lines().skip(2) {
            let Some((iface, rest)) = line.split_once(':') else { continue; };
            let iface = iface.trim();
            if iface == "lo" || iface.starts_with("docker") || iface.starts_with("veth") {
                continue;
            }
            let cols: Vec<&str> = rest.split_whitespace().collect();
            if cols.len() >= 10 {
                let rx: u64 = cols[0].parse().unwrap_or(0);
                let tx: u64 = cols[8].parse().unwrap_or(0);
                rx_sum = rx_sum.saturating_add(rx);
                tx_sum = tx_sum.saturating_add(tx);
                if rx + tx > best_bytes {
                    best_bytes = rx + tx;
                    best_name = iface.to_string();
                }
            }
        }
        if !best_name.is_empty() {
            self.snapshot.net_adapter_name = best_name;
        }
        let now = Instant::now();
        let dt = now.duration_since(self.prev_net_time).as_secs_f64();
        if !prime && dt > 0.05 && rx_sum >= self.prev_net.0 && tx_sum >= self.prev_net.1 {
            let drx = rx_sum - self.prev_net.0;
            let dtx = tx_sum - self.prev_net.1;
            let dn = drx as f64 / dt;
            let up = dtx as f64 / dt;
            self.snapshot.net_down_bps = ema_f64(self.snapshot.net_down_bps, dn, s);
            self.snapshot.net_up_bps = ema_f64(self.snapshot.net_up_bps, up, s);
            self.snapshot.net_peak_down_bps = self.snapshot.net_peak_down_bps.max(dn);
            self.snapshot.net_peak_up_bps = self.snapshot.net_peak_up_bps.max(up);
            self.snapshot.net_session_rx = self.snapshot.net_session_rx.saturating_add(drx);
            self.snapshot.net_session_tx = self.snapshot.net_session_tx.saturating_add(dtx);
            self.snapshot.last_net_delta = (drx, dtx, dt);
        } else {
            self.snapshot.last_net_delta = (0, 0, 0.0);
        }
        self.prev_net = (rx_sum, tx_sum);
        self.prev_net_time = now;
    }

    fn sample_cpu_temp(&mut self) {
        let mut found: Option<f32> = None;
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for e in entries.flatten() {
                let p = e.path();
                let name = fs::read_to_string(p.join("name")).unwrap_or_default().trim().to_ascii_lowercase();
                if matches!(name.as_str(), "coretemp" | "k10temp" | "zenpower" | "acpitz") {
                    if let Ok(val) = fs::read_to_string(p.join("temp1_input")) {
                        if let Ok(mc) = val.trim().parse::<f32>() {
                            let c = mc / 1000.0;
                            if (5.0..=125.0).contains(&c) {
                                found = Some(c);
                                break;
                            }
                        }
                    }
                }
            }
        }
        if found.is_none() {
            if let Ok(val) = fs::read_to_string("/sys/class/thermal/thermal_zone0/temp") {
                if let Ok(mc) = val.trim().parse::<f32>() {
                    let c = mc / 1000.0;
                    if (5.0..=125.0).contains(&c) { found = Some(c); }
                }
            }
        }
        self.snapshot.cpu_temp_c = found;
    }

    fn sample_cpu_power(&mut self) {
        let path = "/sys/class/powercap/intel-rapl/intel-rapl:0/energy_uj";
        let Ok(txt) = fs::read_to_string(path) else {
            self.snapshot.cpu_power_w = None;
            return;
        };
        let Ok(uj) = txt.trim().parse::<u64>() else { return; };
        let now = Instant::now();
        let dt = now.duration_since(self.prev_rapl_time).as_secs_f64();
        if self.prev_rapl_uj > 0 && dt > 0.1 && uj >= self.prev_rapl_uj {
            let w = (uj - self.prev_rapl_uj) as f64 / 1_000_000.0 / dt;
            if w > 0.1 && w < 400.0 {
                self.snapshot.cpu_power_w = Some(w as f32);
            }
        }
        self.prev_rapl_uj = uj;
        self.prev_rapl_time = now;
    }

    fn sample_battery(&mut self) {
        let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
            self.snapshot.battery_present = false;
            return;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("BAT") {
                let cap = fs::read_to_string(e.path().join("capacity")).ok().and_then(|s| s.trim().parse::<u8>().ok());
                let status = fs::read_to_string(e.path().join("status")).unwrap_or_default();
                if let Some(c) = cap {
                    self.snapshot.battery_present = true;
                    self.snapshot.battery_percent = c.min(100);
                    self.snapshot.battery_charging = status.trim().eq_ignore_ascii_case("charging");
                    return;
                }
            }
        }
        self.snapshot.battery_present = false;
    }

    fn sample_disk_util(&mut self) {
        let Ok(txt) = fs::read_to_string("/proc/diskstats") else { return; };
        let mut busy_ms = 0u64;
        for line in txt.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 13 {
                let dev = cols[2];
                let is_whole = (dev.starts_with("sd") && dev.len() == 3)
                    || (dev.starts_with("nvme") && !dev.contains('p'))
                    || (dev.starts_with("vd") && dev.len() == 3);
                if is_whole {
                    busy_ms = busy_ms.saturating_add(cols[12].parse::<u64>().unwrap_or(0));
                }
            }
        }
        let now = Instant::now();
        let dt_ms = now.duration_since(self.prev_disk_time).as_secs_f64() * 1000.0;
        if self.prev_disk_busy > 0 && dt_ms > 50.0 && busy_ms >= self.prev_disk_busy {
            let pct = ((busy_ms - self.prev_disk_busy) as f64 / dt_ms * 100.0).clamp(0.0, 100.0) as f32;
            self.snapshot.disk_util_pct = ema_f32(self.snapshot.disk_util_pct, pct, 0.35);
        }
        self.prev_disk_busy = busy_ms;
        self.prev_disk_time = now;
    }

    fn sample_disk_spaces(&mut self) {
        let Ok(out) = Command::new("df").args(["-Pk", "/"]).output() else { return; };
        let txt = String::from_utf8_lossy(&out.stdout);
        let mut drives = Vec::new();
        for line in txt.lines().skip(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 6 {
                let total_kb: f32 = cols[1].parse().unwrap_or(0.0);
                let used_kb: f32 = cols[2].parse().unwrap_or(0.0);
                if total_kb > 0.0 {
                    drives.push(DiskDriveInfo {
                        letter: "/".into(),
                        total_gb: total_kb / (1024.0 * 1024.0),
                        used_gb: used_kb / (1024.0 * 1024.0),
                        free_pct: ((total_kb - used_kb) / total_kb * 100.0).clamp(0.0, 100.0),
                        util_pct: self.snapshot.disk_util_pct,
                    });
                }
            }
        }
        if !drives.is_empty() {
            self.snapshot.drives = drives;
        }
    }

    fn sample_uptime(&mut self) {
        if let Ok(txt) = fs::read_to_string("/proc/uptime") {
            if let Some(tok) = txt.split_whitespace().next() {
                if let Ok(f) = tok.parse::<f64>() {
                    self.snapshot.uptime_secs = f as u64;
                }
            }
        }
    }

    fn sample_processes(&mut self) {
        let total_now = self.prev_cpu_total.0;
        let dt_total = total_now.saturating_sub(self.prev_proc_total).max(1) as f32;
        let mut new_ticks = HashMap::new();
        let mut list = Vec::new();

        if let Ok(entries) = fs::read_dir("/proc") {
            for e in entries.flatten() {
                let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue; };
                let stat_p = e.path().join("stat");
                let Ok(stat) = fs::read_to_string(&stat_p) else { continue; };
                let Some(end_comm) = stat.rfind(')') else { continue; };
                let Some(start_comm) = stat.find('(') else { continue; };
                let name = stat[start_comm + 1..end_comm].to_string();
                let fields: Vec<&str> = stat[end_comm + 2..].split_whitespace().collect();
                if fields.len() < 22 { continue; }
                let utime: u64 = fields[11].parse().unwrap_or(0);
                let stime: u64 = fields[12].parse().unwrap_or(0);
                let rss_pages: u64 = fields[21].parse().unwrap_or(0);
                let ticks = utime.saturating_add(stime);
                new_ticks.insert(pid, ticks);
                let cpu_pct = if let Some(&pt) = self.prev_proc_ticks.get(&pid) {
                    if self.prev_proc_total > 0 {
                        (ticks.saturating_sub(pt) as f32 / dt_total * 100.0 * self.snapshot.cpu_cores.len().max(1) as f32).clamp(0.0, 100.0)
                    } else { 0.0 }
                } else { 0.0 };
                let mem_mb = (rss_pages * 4096) as f32 / (1024.0 * 1024.0);
                list.push(ProcessEntry { name, cpu_pct, mem_mb });
            }
        }
        list.sort_by(|a, b| {
            b.cpu_pct.partial_cmp(&a.cpu_pct).unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.mem_mb.partial_cmp(&a.mem_mb).unwrap_or(std::cmp::Ordering::Equal))
        });
        list.truncate(12);
        self.snapshot.top_procs = list;
        self.prev_proc_ticks = new_ticks;
        self.prev_proc_total = total_now;
    }
}

fn parse_cpu_line(line: &str) -> Option<(u64, u64)> {
    let vals: Vec<u64> = line.split_whitespace().skip(1).filter_map(|v| v.parse().ok()).collect();
    if vals.len() < 4 { return None; }
    let total: u64 = vals.iter().sum();
    let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0));
    Some((total, idle))
}

fn probe_gpu() -> Option<GpuShared> {
    // 1. NVIDIA via nvidia-smi (works on native Linux & WSL 2)
    if let Ok(out) = Command::new("nvidia-smi")
        .args(["--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw", "--format=csv,noheader,nounits"])
        .output()
    {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = txt.lines().next() {
                let p: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                if p.len() >= 6 {
                    let name = p[0]
                        .replace("NVIDIA GeForce ", "")
                        .replace("NVIDIA ", "")
                        .trim()
                        .to_string();
                    return Some(GpuShared {
                        available: true,
                        name,
                        util_pct: p[1].parse().unwrap_or(0.0),
                        vram_used_gb: p[2].parse::<f32>().unwrap_or(0.0) / 1024.0,
                        vram_total_gb: p[3].parse::<f32>().unwrap_or(0.0) / 1024.0,
                        temp_c: p[4].parse().ok(),
                        power_w: p[5].parse().ok(),
                    });
                }
            }
        }
    }
    // 2. AMD / Intel DRM sysfs fallback
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with("card") || name.contains('-') { continue; }
            let dev = e.path().join("device");
            if let Ok(busy) = fs::read_to_string(dev.join("gpu_busy_percent")) {
                let util: f32 = busy.trim().parse().unwrap_or(0.0);
                let vused = fs::read_to_string(dev.join("mem_info_vram_used"))
                    .ok().and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0) as f32 / (1024.0 * 1024.0 * 1024.0);
                let vtot = fs::read_to_string(dev.join("mem_info_vram_total"))
                    .ok().and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0) as f32 / (1024.0 * 1024.0 * 1024.0);
                return Some(GpuShared {
                    available: true,
                    name: "GPU".into(),
                    util_pct: util,
                    vram_used_gb: vused,
                    vram_total_gb: vtot,
                    temp_c: None,
                    power_w: None,
                });
            }
        }
    }
    None
}

fn run_ping(host: &str) -> i32 {
    let Ok(out) = Command::new("ping").args(["-c", "1", "-W", "1", host]).output() else {
        return -2;
    };
    if !out.status.success() { return -2; }
    let txt = String::from_utf8_lossy(&out.stdout);
    if let Some(idx) = txt.find("time=") {
        let rest = &txt[idx + 5..];
        if let Some(end) = rest.find(' ') {
            if let Ok(ms) = rest[..end].parse::<f32>() {
                return ms.round() as i32;
            }
        }
    }
    -2
}

/// Zero-admin per-app active TCP socket count via /proc/net/tcp{,6} + /proc/<pid>/fd
fn scan_active_net_apps() -> Vec<(String, u32)> {
    let mut inodes: HashMap<String, u32> = HashMap::new();
    for path in ["/proc/net/tcp", "/proc/net/tcp6"] {
        if let Ok(txt) = fs::read_to_string(path) {
            for line in txt.lines().skip(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 10 && cols[3] == "01" { // TCP_ESTABLISHED
                    let inode = cols[9];
                    if inode != "0" {
                        *inodes.entry(inode.to_string()).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    if inodes.is_empty() { return Vec::new(); }

    let mut counts: HashMap<String, u32> = HashMap::new();
    if let Ok(entries) = fs::read_dir("/proc") {
        for e in entries.flatten() {
            let Ok(_pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue; };
            let fd_dir = e.path().join("fd");
            let Ok(fds) = fs::read_dir(fd_dir) else { continue; };
            let mut hits = 0u32;
            for fd in fds.flatten() {
                if let Ok(target) = fs::read_link(fd.path()) {
                    let s = target.to_string_lossy();
                    if let Some(inode) = s.strip_prefix("socket:[").and_then(|x| x.strip_suffix(']')) {
                        if let Some(c) = inodes.get(inode) {
                            hits += *c;
                        }
                    }
                }
            }
            if hits > 0 {
                let comm = fs::read_to_string(e.path().join("comm")).unwrap_or_else(|_| "app".into()).trim().to_string();
                *counts.entry(comm).or_insert(0) += hits;
            }
        }
    }
    let mut v: Vec<(String, u32)> = counts.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(16);
    v
}
