use std::collections::{HashMap, VecDeque};
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{w, PCSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY,
    MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    REG_VALUE_TYPE,
};
use windows::Win32::System::SystemInformation::{
    GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::config::{AppConfig, NetUnit};

pub const HISTORY_LEN: usize = 60;

#[derive(Debug, Clone)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub ram_mb: f32,
}

#[derive(Debug, Clone)]
pub struct GpuAdapterInfo {
    pub index: usize,
    pub name: String,
    pub vram_total_bytes: u64,
    pub vendor_id: u32,
    pub luid_low: u32,
    pub luid_high: i32,
}

#[derive(Debug, Clone)]
pub struct NetAdapterInfo {
    pub id: String,
    pub name: String,
    pub link_mbps: u64,
    pub up: bool,
}

#[derive(Debug, Clone)]
pub struct NetAdapterStat {
    pub name: String,
    pub down_bps: f64,
    pub up_bps: f64,
    pub link_mbps: u64,
}

#[derive(Debug, Clone)]
pub struct DiskDriveStat {
    pub label: String, // e.g. "C:"
    pub util_percent: f32,
    pub used_bytes: u64,
    pub total_bytes: u64,
    pub used_percent: f32,
}

#[derive(Debug, Clone)]
pub struct GpuProcEntry {
    pub pid: u32,
    pub name: String,
    pub gpu_percent: f32,
    pub vram_mb: f32,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub cpu_percent: f32,
    pub cpu_raw: f32,
    pub cpu_temp_c: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub cpu_cores: Vec<f32>,
    pub cpu_name: String,

    pub ram_percent: f32,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub ram_free_bytes: u64,

    pub net_down_bps: f64,
    pub net_up_bps: f64,
    pub net_down_raw: f64,
    pub net_up_raw: f64,
    pub net_session_rx: u64,
    pub net_session_tx: u64,
    pub net_peak_down_bps: f64,
    pub net_peak_up_bps: f64,
    pub net_active_adapter: String,
    pub ping_ms: i32, // -1 unavailable, -2 timeout

    pub gpu_percent: f32,
    pub gpu_available: bool,
    pub gpu_name: String,
    pub gpu_vram_used: u64,
    pub gpu_vram_total: u64,
    pub gpu_temp_c: Option<i32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_clock_mhz: Option<u32>,
    pub gpu_source: &'static str,

    pub hist_cpu: VecDeque<f32>,
    pub hist_ram: VecDeque<f32>,
    pub hist_gpu: VecDeque<f32>,
    pub hist_down: VecDeque<f64>,
    pub hist_up: VecDeque<f64>,

    pub top_cpu_procs: Vec<ProcessEntry>,
    pub top_ram_procs: Vec<ProcessEntry>,
    pub top_gpu_procs: Vec<GpuProcEntry>,
    pub net_adapter_stats: Vec<NetAdapterStat>,
    pub disks: Vec<DiskDriveStat>,
    pub disk_total_util: f32,
    pub battery_present: bool,
    pub battery_percent: u8,
    pub battery_charging: bool,
    pub hist_disk: VecDeque<f32>,
    pub hist_cpu_temp: VecDeque<f32>,
    pub fps: f32,
    pub fps_available: bool,
    pub hist_fps: VecDeque<f32>,
    pub last_net_delta: (u64, u64, f64), // (rx, tx, dt_secs)
    pub uptime_secs: u64,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            cpu_percent: 0.0,
            cpu_raw: 0.0,
            cpu_temp_c: None,
            cpu_power_w: None,
            cpu_cores: Vec::new(),
            cpu_name: "CPU".into(),
            ram_percent: 0.0,
            ram_used_bytes: 0,
            ram_total_bytes: 1,
            ram_free_bytes: 0,
            net_down_bps: 0.0,
            net_up_bps: 0.0,
            net_down_raw: 0.0,
            net_up_raw: 0.0,
            net_session_rx: 0,
            net_session_tx: 0,
            net_peak_down_bps: 0.0,
            net_peak_up_bps: 0.0,
            net_active_adapter: "Auto".into(),
            ping_ms: -1,
            gpu_percent: 0.0,
            gpu_available: false,
            gpu_name: "GPU".into(),
            gpu_vram_used: 0,
            gpu_vram_total: 0,
            gpu_temp_c: None,
            gpu_power_w: None,
            gpu_clock_mhz: None,
            gpu_source: "None",
            hist_cpu: VecDeque::with_capacity(HISTORY_LEN),
            hist_ram: VecDeque::with_capacity(HISTORY_LEN),
            hist_gpu: VecDeque::with_capacity(HISTORY_LEN),
            hist_down: VecDeque::with_capacity(HISTORY_LEN),
            hist_up: VecDeque::with_capacity(HISTORY_LEN),
            top_cpu_procs: Vec::new(),
            top_ram_procs: Vec::new(),
            top_gpu_procs: Vec::new(),
            net_adapter_stats: Vec::new(),
            disks: Vec::new(),
            disk_total_util: 0.0,
            battery_present: false,
            battery_percent: 0,
            battery_charging: false,
            hist_disk: VecDeque::with_capacity(HISTORY_LEN),
            hist_cpu_temp: VecDeque::with_capacity(HISTORY_LEN),
            fps: 0.0,
            fps_available: false,
            hist_fps: VecDeque::with_capacity(HISTORY_LEN),
            last_net_delta: (0, 0, 0.0),
            uptime_secs: 0,
        }
    }
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn push_hist_f32(q: &mut VecDeque<f32>, v: f32, max_len: usize) {
    let cap = max_len.clamp(10, 120);
    while q.len() >= cap {
        q.pop_front();
    }
    q.push_back(v);
}

fn push_hist_f64(q: &mut VecDeque<f64>, v: f64, max_len: usize) {
    let cap = max_len.clamp(10, 120);
    while q.len() >= cap {
        q.pop_front();
    }
    q.push_back(v);
}

fn ema_f32(prev: f32, next: f32, smoothing: f32) -> f32 {
    if smoothing <= 0.01 {
        next
    } else {
        prev * smoothing + next * (1.0 - smoothing)
    }
}

fn ema_f64(prev: f64, next: f64, smoothing: f32) -> f64 {
    let s = smoothing as f64;
    if s <= 0.01 {
        next
    } else {
        prev * s + next * (1.0 - s)
    }
}

// ---- Optional dynamic NVML (zero crash if absent) ----
#[repr(C)]
struct NvmlUtilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

type FnNvmlInit = unsafe extern "C" fn() -> i32;
type FnNvmlShutdown = unsafe extern "C" fn() -> i32;
type FnNvmlDeviceGetCount = unsafe extern "C" fn(*mut u32) -> i32;
type FnNvmlDeviceGetHandleByIndex = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type FnNvmlDeviceGetName = unsafe extern "C" fn(*mut c_void, *mut i8, u32) -> i32;
type FnNvmlDeviceGetUtil = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> i32;
type FnNvmlDeviceGetMem = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> i32;
type FnNvmlDeviceGetTemp = unsafe extern "C" fn(*mut c_void, i32, *mut u32) -> i32;
type FnNvmlDeviceGetPower = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
type FnNvmlDeviceGetClock = unsafe extern "C" fn(*mut c_void, i32, *mut u32) -> i32;

struct NvmlState {
    _module: usize,
    handle: *mut c_void,
    name: String,
    fn_shutdown: Option<FnNvmlShutdown>,
    fn_util: Option<FnNvmlDeviceGetUtil>,
    fn_mem: Option<FnNvmlDeviceGetMem>,
    fn_temp: Option<FnNvmlDeviceGetTemp>,
    fn_power: Option<FnNvmlDeviceGetPower>,
    fn_clock: Option<FnNvmlDeviceGetClock>,
}

unsafe impl Send for NvmlState {}

impl Drop for NvmlState {
    fn drop(&mut self) {
        if let Some(f) = self.fn_shutdown {
            unsafe {
                let _ = f();
            }
        }
    }
}

impl NvmlState {
    fn try_load() -> Option<Self> {
        unsafe {
            let mut hmod = LoadLibraryW(w!("nvml.dll")).ok();
            if hmod.is_none() {
                hmod = LoadLibraryW(w!(r"C:\Windows\System32\nvml.dll")).ok();
            }
            if hmod.is_none() {
                hmod = LoadLibraryW(w!(
                    r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll"
                ))
                .ok();
            }
            let hmod = hmod?;

            let get = |name: PCSTR| -> Option<*const ()> {
                GetProcAddress(hmod, name).map(|f| f as *const ())
            };

            let init: FnNvmlInit = std::mem::transmute(get(PCSTR(b"nvmlInit_v2\0".as_ptr()))?);
            let shutdown: FnNvmlShutdown =
                std::mem::transmute(get(PCSTR(b"nvmlShutdown\0".as_ptr()))?);
            let get_count: FnNvmlDeviceGetCount =
                std::mem::transmute(get(PCSTR(b"nvmlDeviceGetCount_v2\0".as_ptr()))?);
            let get_handle: FnNvmlDeviceGetHandleByIndex = std::mem::transmute(get(PCSTR(
                b"nvmlDeviceGetHandleByIndex_v2\0".as_ptr(),
            ))?);
            let get_name: FnNvmlDeviceGetName =
                std::mem::transmute(get(PCSTR(b"nvmlDeviceGetName\0".as_ptr()))?);
            let get_util: FnNvmlDeviceGetUtil =
                std::mem::transmute(get(PCSTR(b"nvmlDeviceGetUtilizationRates\0".as_ptr()))?);
            let get_mem: Option<FnNvmlDeviceGetMem> = get(PCSTR(b"nvmlDeviceGetMemoryInfo\0".as_ptr()))
                .map(|p| std::mem::transmute(p));
            let get_temp: Option<FnNvmlDeviceGetTemp> =
                get(PCSTR(b"nvmlDeviceGetTemperature\0".as_ptr())).map(|p| std::mem::transmute(p));
            let get_power: Option<FnNvmlDeviceGetPower> =
                get(PCSTR(b"nvmlDeviceGetPowerUsage\0".as_ptr())).map(|p| std::mem::transmute(p));
            let get_clock: Option<FnNvmlDeviceGetClock> =
                get(PCSTR(b"nvmlDeviceGetClockInfo\0".as_ptr())).map(|p| std::mem::transmute(p));

            if init() != 0 {
                return None;
            }
            let mut count = 0u32;
            if get_count(&mut count) != 0 || count == 0 {
                let _ = shutdown();
                return None;
            }
            let mut handle: *mut c_void = std::ptr::null_mut();
            if get_handle(0, &mut handle) != 0 || handle.is_null() {
                let _ = shutdown();
                return None;
            }
            let mut buf = [0i8; 96];
            let name = if get_name(handle, buf.as_mut_ptr(), buf.len() as u32) == 0 {
                CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
            } else {
                "NVIDIA GPU".into()
            };

            Some(Self {
                _module: hmod.0 as usize,
                handle,
                name,
                fn_shutdown: Some(shutdown),
                fn_util: Some(get_util),
                fn_mem: get_mem,
                fn_temp: get_temp,
                fn_power: get_power,
                fn_clock: get_clock,
            })
        }
    }

    fn poll(&self) -> Option<(f32, u64, u64, Option<i32>, Option<f32>, Option<u32>)> {
        unsafe {
            let mut util = NvmlUtilization { gpu: 0, memory: 0 };
            if self.fn_util?(self.handle, &mut util) != 0 {
                return None;
            }
            let (mut used, mut total) = (0u64, 0u64);
            if let Some(f) = self.fn_mem {
                let mut mem = NvmlMemory {
                    total: 0,
                    free: 0,
                    used: 0,
                };
                if f(self.handle, &mut mem) == 0 {
                    used = mem.used;
                    total = mem.total;
                }
            }
            let temp = self.fn_temp.and_then(|f| {
                let mut t = 0u32;
                if f(self.handle, 0, &mut t) == 0 {
                    Some(t as i32)
                } else {
                    None
                }
            });
            let power = self.fn_power.and_then(|f| {
                let mut mw = 0u32;
                if f(self.handle, &mut mw) == 0 {
                    Some(mw as f32 / 1000.0)
                } else {
                    None
                }
            });
            let clock = self.fn_clock.and_then(|f| {
                let mut mhz = 0u32;
                if f(self.handle, 0, &mut mhz) == 0 {
                    Some(mhz)
                } else {
                    None
                }
            });
            Some((util.gpu as f32, used, total, temp, power, clock))
        }
    }
}

// ---- Optional PDH counters (GPU, GPU Proc VRAM, Disk, CPU Thermal, Power Meter) ----
struct PdhGpu {
    query: isize,
    counter: isize,
    vram_counter: isize,
    disk_counter: isize,
    thermal_counter: isize,
    power_counter: isize,
    primed: bool,
}

unsafe impl Send for PdhGpu {}

impl Drop for PdhGpu {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}

impl PdhGpu {
    fn try_new() -> Option<Self> {
        unsafe {
            let mut query: isize = 0;
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut counter: isize = 0;
            let _ = PdhAddEnglishCounterW(
                query,
                w!(r"\GPU Engine(*engtype_3D*)\Utilization Percentage"),
                0,
                &mut counter,
            );
            let mut vram_counter: isize = 0;
            let _ = PdhAddEnglishCounterW(
                query,
                w!(r"\GPU Process Memory(*)\Local Usage"),
                0,
                &mut vram_counter,
            );
            let mut disk_counter: isize = 0;
            let _ = PdhAddEnglishCounterW(
                query,
                w!(r"\PhysicalDisk(*)\% Disk Time"),
                0,
                &mut disk_counter,
            );
            let mut thermal_counter: isize = 0;
            let _ = PdhAddEnglishCounterW(
                query,
                w!(r"\Thermal Zone Information(*)\Temperature"),
                0,
                &mut thermal_counter,
            );
            let mut power_counter: isize = 0;
            let _ = PdhAddEnglishCounterW(
                query,
                w!(r"\Power Meter(*)\Power"),
                0,
                &mut power_counter,
            );
            let _ = PdhCollectQueryData(query);
            Some(Self {
                query,
                counter,
                vram_counter,
                disk_counter,
                thermal_counter,
                power_counter,
                primed: false,
            })
        }
    }

    fn read_array(counter: isize) -> Vec<(String, f64)> {
        let mut out = Vec::new();
        if counter == 0 {
            return out;
        }
        unsafe {
            let mut buf_size: u32 = 0;
            let mut item_count: u32 = 0;
            let _ = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                None,
            );
            if buf_size == 0 || item_count == 0 {
                return out;
            }
            let mut buf = vec![0u8; buf_size as usize];
            let items_ptr = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                Some(items_ptr),
            ) != 0
            {
                return out;
            }
            let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
            for item in items {
                if item.FmtValue.CStatus != 0 {
                    continue;
                }
                let v = item.FmtValue.Anonymous.doubleValue;
                if !v.is_finite() {
                    continue;
                }
                let nm = item.szName.to_string().unwrap_or_default();
                out.push((nm, v));
            }
        }
        out
    }

    fn collect(&mut self) -> bool {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return false;
            }
            if !self.primed {
                self.primed = true;
                return false;
            }
            true
        }
    }

    fn poll_gpu(&self, luid_filter: Option<(u32, i32)>) -> f32 {
        let luid_tag = luid_filter.map(|(lo, hi)| {
            format!("luid_0x{:08x}_0x{:08x}", hi as u32, lo).to_ascii_lowercase()
        });
        let mut sum = 0.0f64;
        for (name, v) in Self::read_array(self.counter) {
            if v <= 0.0 {
                continue;
            }
            if let Some(ref tag) = luid_tag {
                if !name.to_ascii_lowercase().contains(tag) {
                    continue;
                }
            }
            sum += v;
        }
        sum.clamp(0.0, 100.0) as f32
    }

    fn poll_gpu_procs(&self) -> Vec<GpuProcEntry> {
        let mut pid_util: HashMap<u32, f32> = HashMap::new();
        let mut pid_vram: HashMap<u32, f32> = HashMap::new();

        let parse_pid = |s: &str| -> Option<u32> {
            let p = s.find("pid_")?;
            let rest = &s[p + 4..];
            let end = rest.find('_').unwrap_or(rest.len());
            rest[..end].parse().ok()
        };

        for (name, v) in Self::read_array(self.counter) {
            if v > 0.0 {
                if let Some(pid) = parse_pid(&name) {
                    *pid_util.entry(pid).or_insert(0.0) += v as f32;
                }
            }
        }
        for (name, v) in Self::read_array(self.vram_counter) {
            if v > 0.0 {
                if let Some(pid) = parse_pid(&name) {
                    *pid_vram.entry(pid).or_insert(0.0) += (v / (1024.0 * 1024.0)) as f32;
                }
            }
        }

        let mut all_pids: std::collections::HashSet<u32> = pid_util.keys().copied().collect();
        for k in pid_vram.keys() {
            all_pids.insert(*k);
        }

        let mut list: Vec<GpuProcEntry> = all_pids
            .into_iter()
            .filter_map(|pid| {
                let u = pid_util.get(&pid).copied().unwrap_or(0.0).min(100.0);
                let vr = pid_vram.get(&pid).copied().unwrap_or(0.0);
                if u < 0.05 && vr < 1.0 {
                    return None;
                }
                let name = pid_exe_short(pid).unwrap_or_else(|| format!("PID {pid}"));
                Some(GpuProcEntry {
                    pid,
                    name,
                    gpu_percent: u,
                    vram_mb: vr,
                })
            })
            .collect();
        list.sort_by(|a, b| {
            b.gpu_percent
                .partial_cmp(&a.gpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.vram_mb.partial_cmp(&a.vram_mb).unwrap_or(std::cmp::Ordering::Equal))
        });
        list.truncate(5);
        list
    }

    fn poll_disk_total(&self) -> (f32, HashMap<String, f32>) {
        let mut total = 0.0f32;
        let mut per_drive = HashMap::new();
        for (name, v) in Self::read_array(self.disk_counter) {
            let pct = v.clamp(0.0, 100.0) as f32;
            if name == "_Total" {
                total = pct;
            } else {
                // Instance names look like "0 C:" or "1 D:"
                if let Some(tok) = name.split_whitespace().find(|t| t.ends_with(':')) {
                    per_drive.insert(tok.to_ascii_uppercase(), pct);
                }
            }
        }
        (total, per_drive)
    }

    fn poll_cpu_temp_c(&self) -> Option<f32> {
        let mut best: Option<f32> = None;
        for (_, kelvin) in Self::read_array(self.thermal_counter) {
            if kelvin > 250.0 && kelvin < 400.0 {
                let c = (kelvin - 273.15) as f32;
                best = Some(best.map_or(c, |b| b.max(c)));
            }
        }
        best
    }

    fn poll_power_w(&self) -> Option<f32> {
        let mut max_mw = 0.0f64;
        for (_, mw) in Self::read_array(self.power_counter) {
            if mw > 100.0 && mw < 500_000.0 {
                max_mw = max_mw.max(mw);
            }
        }
        if max_mw > 100.0 {
            Some((max_mw / 1000.0) as f32)
        } else {
            None
        }
    }
}

fn pid_exe_short(pid: u32) -> Option<String> {
    if pid == 0 || pid == 4 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = windows::Win32::System::Threading::QueryFullProcessImageNameW(
            h,
            windows::Win32::System::Threading::PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit('\\').next().unwrap_or(&path);
        Some(name.strip_suffix(".exe").unwrap_or(name).to_string())
    }
}

// ---- NtQuerySystemInformation for Per-Core CPU ----
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SystemProcessorPerformanceInfo {
    idle_time: i64,
    kernel_time: i64,
    user_time: i64,
    dpc_time: i64,
    interrupt_time: i64,
    interrupt_count: u32,
}

type FnNtQuerySystemInfo = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;

pub fn enumerate_gpu_adapters() -> Vec<GpuAdapterInfo> {
    let mut list = Vec::new();
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut idx = 0u32;
            while let Ok(adapter) = factory.EnumAdapters1(idx) {
                if let Ok(desc) = adapter.GetDesc1() {
                    let is_sw = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
                    let vram = desc.DedicatedVideoMemory as u64;
                    if !is_sw {
                        let len = desc
                            .Description
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(desc.Description.len());
                        let name = String::from_utf16_lossy(&desc.Description[..len])
                            .trim()
                            .to_string();
                        if !name.is_empty()
                            && !name.to_ascii_lowercase().contains("virtual")
                            && !name.to_ascii_lowercase().contains("basic render")
                        {
                            list.push(GpuAdapterInfo {
                                index: list.len(),
                                name,
                                vram_total_bytes: vram,
                                vendor_id: desc.VendorId,
                                luid_low: desc.AdapterLuid.LowPart,
                                luid_high: desc.AdapterLuid.HighPart,
                            });
                        }
                    }
                }
                idx += 1;
            }
        }
    }
    list
}

pub fn enumerate_net_adapters() -> Vec<NetAdapterInfo> {
    let mut list = Vec::new();
    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr).is_ok() && !table_ptr.is_null() {
            let table = &*table_ptr;
            let rows = std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);
            for row in rows {
                if !is_interesting_adapter(row) {
                    continue;
                }
                let id = format!("{}", row.InterfaceIndex);
                let name = wide_buf_to_string(&row.Description);
                let link_mbps = row.TransmitLinkSpeed / 1_000_000;
                list.push(NetAdapterInfo {
                    id,
                    name,
                    link_mbps,
                    up: row.OperStatus == IfOperStatusUp,
                });
            }
            let _ = FreeMibTable(table_ptr as *const c_void);
        }
    }
    list
}

fn wide_buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

fn is_interesting_adapter(row: &MIB_IF_ROW2) -> bool {
    // 6 = Ethernet, 71 = IEEE 802.11 Wi-Fi, 24 = Loopback, 131 = Tunnel
    let t = row.Type;
    if t == 24 || t == 131 {
        return false;
    }
    let desc = wide_buf_to_string(&row.Description).to_ascii_lowercase();
    if desc.contains("loopback")
        || desc.contains("teredo")
        || desc.contains("isatap")
        || desc.contains("miniport")
        || desc.contains("filter")
        || desc.contains("npcap")
        || desc.contains("virtual")
        || desc.contains("hyper-v")
        || desc.contains("wintun")
        || desc.contains("qos")
    {
        return false;
    }
    t == 6 || t == 71 || t == 53 || row.OperStatus == IfOperStatusUp
}

fn read_cpu_name() -> String {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let mut buf = [0u16; 128];
            let mut size = (buf.len() * 2) as u32;
            let mut ty = REG_VALUE_TYPE::default();
            let ok = RegQueryValueExW(
                hkey,
                w!("ProcessorNameString"),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok {
                let s = wide_buf_to_string(&buf);
                if !s.is_empty() {
                    return s;
                }
            }
        }
    }
    "Processor".into()
}

pub struct Telemetry {
    pub snapshot: Snapshot,
    pub gpu_adapters: Vec<GpuAdapterInfo>,
    num_cpus: usize,
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    prev_core_info: Vec<SystemProcessorPerformanceInfo>,
    nt_query: Option<FnNtQuerySystemInfo>,
    prev_net_bytes: HashMap<u64, (u64, u64)>, // LUID -> (rx, tx)
    prev_net_time: Instant,
    nvml: Option<NvmlState>,
    pdh_gpu: Option<PdhGpu>,
    ping_ms: Arc<AtomicI32>,
    ping_host: Arc<Mutex<String>>,
    ping_enabled: Arc<AtomicBool>,
    ping_stop: Arc<AtomicBool>,
    prev_proc_times: HashMap<u32, u64>,
    prev_proc_sample: Instant,
    last_proc_wall: Instant,
    prev_dwm_frames: u64,
    prev_dwm_time: Instant,
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        self.ping_stop.store(true, Ordering::Relaxed);
    }
}

impl Telemetry {
    pub fn new(cfg: &AppConfig) -> Self {
        let mut sys_info = SYSTEM_INFO::default();
        unsafe { GetSystemInfo(&mut sys_info) };
        let num_cpus = (sys_info.dwNumberOfProcessors as usize).max(1);

        let nt_query = unsafe {
            LoadLibraryW(w!("ntdll.dll")).ok().and_then(|h| {
                GetProcAddress(h, PCSTR(b"NtQuerySystemInformation\0".as_ptr()))
                    .map(|f| std::mem::transmute::<_, FnNtQuerySystemInfo>(f))
            })
        };

        let gpu_adapters = enumerate_gpu_adapters();
        let nvml = NvmlState::try_load();
        let pdh_gpu = PdhGpu::try_new();

        let ping_ms = Arc::new(AtomicI32::new(-1));
        let ping_host = Arc::new(Mutex::new(cfg.ping_host.clone()));
        let ping_enabled = Arc::new(AtomicBool::new(cfg.enable_ping));
        let ping_stop = Arc::new(AtomicBool::new(false));

        // Spawn lightweight background ping worker
        {
            let p_ms = Arc::clone(&ping_ms);
            let p_host = Arc::clone(&ping_host);
            let p_en = Arc::clone(&ping_enabled);
            let p_stop = Arc::clone(&ping_stop);
            std::thread::Builder::new()
                .name("tmonitor-ping".into())
                .spawn(move || {
                    let mut last_good: i32 = -1;
                    let mut misses: u32 = 0;
                    while !p_stop.load(Ordering::Relaxed) {
                        if p_en.load(Ordering::Relaxed) {
                            let host = p_host
                                .lock()
                                .map(|s| s.clone())
                                .unwrap_or_else(|_| "1.1.1.1".into());
                            let mut ms = icmp_ping(&host);
                            if ms < 0 {
                                // Quick retry + secondary fallback host so ping doesn't blink out
                                ms = icmp_ping(&host);
                            }
                            if ms < 0 && host != "8.8.8.8" {
                                ms = icmp_ping("8.8.8.8");
                            }
                            if ms >= 0 {
                                last_good = ms;
                                misses = 0;
                                p_ms.store(ms, Ordering::Relaxed);
                            } else {
                                misses += 1;
                                if misses <= 3 && last_good >= 0 {
                                    p_ms.store(last_good, Ordering::Relaxed);
                                } else {
                                    p_ms.store(-2, Ordering::Relaxed);
                                }
                            }
                        } else {
                            last_good = -1;
                            misses = 0;
                            p_ms.store(-1, Ordering::Relaxed);
                        }
                        for _ in 0..20 {
                            if p_stop.load(Ordering::Relaxed) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                })
                .ok();
        }

        let mut snap = Snapshot::default();
        snap.cpu_name = read_cpu_name();
        snap.cpu_cores = vec![0.0; num_cpus];

        let mut t = Self {
            snapshot: snap,
            gpu_adapters,
            num_cpus,
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            prev_core_info: Vec::new(),
            nt_query,
            prev_net_bytes: HashMap::new(),
            prev_net_time: Instant::now(),
            nvml,
            pdh_gpu,
            ping_ms,
            ping_host,
            ping_enabled,
            ping_stop,
            prev_proc_times: HashMap::new(),
            prev_proc_sample: Instant::now(),
            last_proc_wall: Instant::now() - Duration::from_secs(10),
            prev_dwm_frames: 0,
            prev_dwm_time: Instant::now(),
        };
        // Prime initial counters
        t.sample_cpu(0.0);
        t.sample_net(cfg, 0.0, true);
        t.sample_ram();
        t.sample_fps(0.0, true);
        t
    }

    pub fn update_ping_config(&self, enabled: bool, host: &str) {
        self.ping_enabled.store(enabled, Ordering::Relaxed);
        if let Ok(mut h) = self.ping_host.lock() {
            *h = host.to_string();
        }
    }

    pub fn reset_net_session(&mut self) {
        self.snapshot.net_session_rx = 0;
        self.snapshot.net_session_tx = 0;
        self.snapshot.net_peak_down_bps = 0.0;
        self.snapshot.net_peak_up_bps = 0.0;
    }

    pub fn update(&mut self, cfg: &AppConfig, need_procs: bool) {
        let s = cfg.smoothing;
        self.sample_cpu(s);
        self.sample_ram();
        self.sample_net(cfg, s, false);
        self.sample_battery();
        if cfg.show_fps {
            self.sample_fps(s, false);
        }

        let pdh_ok = self.pdh_gpu.as_mut().map(|p| p.collect()).unwrap_or(false);
        self.sample_gpu(cfg, s, pdh_ok);
        if pdh_ok {
            let (temp_c, pwr_w, disk_tot, per_drive, gpu_procs) = if let Some(ref pdh) = self.pdh_gpu {
                let (dt, pd) = pdh.poll_disk_total();
                let gp = if need_procs { Some(pdh.poll_gpu_procs()) } else { None };
                (pdh.poll_cpu_temp_c(), pdh.poll_power_w(), dt, pd, gp)
            } else {
                (None, None, 0.0, HashMap::new(), None)
            };
            self.snapshot.cpu_temp_c = temp_c;
            self.snapshot.cpu_power_w = pwr_w;
            self.snapshot.disk_total_util = ema_f32(self.snapshot.disk_total_util, disk_tot, s);
            self.sample_disk_spaces(&per_drive);
            if let Some(gp) = gpu_procs {
                self.snapshot.top_gpu_procs = gp;
            }
        } else {
            self.sample_disk_spaces(&HashMap::new());
        }

        self.snapshot.ping_ms = self.ping_ms.load(Ordering::Relaxed);
        self.snapshot.uptime_secs =
            unsafe { windows::Win32::System::SystemInformation::GetTickCount64() / 1000 };

        let hlen = cfg.graph_history_len;
        push_hist_f32(&mut self.snapshot.hist_cpu, self.snapshot.cpu_percent, hlen);
        push_hist_f32(&mut self.snapshot.hist_ram, self.snapshot.ram_percent, hlen);
        push_hist_f32(&mut self.snapshot.hist_gpu, self.snapshot.gpu_percent, hlen);
        push_hist_f64(&mut self.snapshot.hist_down, self.snapshot.net_down_bps, hlen);
        push_hist_f64(&mut self.snapshot.hist_up, self.snapshot.net_up_bps, hlen);
        push_hist_f32(&mut self.snapshot.hist_disk, self.snapshot.disk_total_util, hlen);
        if let Some(tc) = self.snapshot.cpu_temp_c {
            push_hist_f32(&mut self.snapshot.hist_cpu_temp, tc, hlen);
        }
        if cfg.show_fps && self.snapshot.fps_available {
            push_hist_f32(&mut self.snapshot.hist_fps, self.snapshot.fps, hlen);
        }

        if need_procs && self.last_proc_wall.elapsed() >= Duration::from_millis(1800) {
            self.sample_processes();
            self.last_proc_wall = Instant::now();
        }
    }

    fn sample_fps(&mut self, smoothing: f32, prime_only: bool) {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_dwm_time).as_secs_f64();
        unsafe {
            let mut ti = DWM_TIMING_INFO {
                cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
                ..Default::default()
            };
            if DwmGetCompositionTimingInfo(windows::Win32::Foundation::HWND::default(), &mut ti).is_ok() {
                let cur = if ti.cFrameDisplayed > 0 { ti.cFrameDisplayed } else { ti.cFrameConfirmed };
                if !prime_only && dt > 0.05 && self.prev_dwm_frames > 0 && cur >= self.prev_dwm_frames {
                    let df = (cur - self.prev_dwm_frames) as f64;
                    let raw_fps = (df / dt).clamp(0.0, 500.0) as f32;
                    self.snapshot.fps = ema_f32(self.snapshot.fps, raw_fps, smoothing);
                    self.snapshot.fps_available = true;
                } else if prime_only {
                    self.snapshot.fps_available = true;
                }
                self.prev_dwm_frames = cur;
                self.prev_dwm_time = now;
            }
        }
    }

    fn sample_battery(&mut self) {
        unsafe {
            let mut sps = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut sps).is_ok() {
                if sps.BatteryFlag != 128 && sps.BatteryLifePercent <= 100 {
                    self.snapshot.battery_present = true;
                    self.snapshot.battery_percent = sps.BatteryLifePercent;
                    self.snapshot.battery_charging = sps.ACLineStatus == 1;
                } else {
                    self.snapshot.battery_present = false;
                }
            }
        }
    }

    fn sample_disk_spaces(&mut self, util_map: &HashMap<String, f32>) {
        let mut drives = Vec::new();
        unsafe {
            let mask = GetLogicalDrives();
            for i in 0..26u32 {
                if (mask & (1 << i)) == 0 {
                    continue;
                }
                let letter = (b'A' + i as u8) as char;
                let root = format!("{letter}:\\");
                let hroot = windows::core::HSTRING::from(root.as_str());
                // DRIVE_FIXED = 3
                if GetDriveTypeW(&hroot) != 3 {
                    continue;
                }
                let mut free_avail = 0u64;
                let mut total = 0u64;
                let mut total_free = 0u64;
                if GetDiskFreeSpaceExW(
                    &hroot,
                    Some(&mut free_avail),
                    Some(&mut total),
                    Some(&mut total_free),
                )
                .is_ok()
                    && total > 0
                {
                    let used = total.saturating_sub(total_free);
                    let lbl = format!("{letter}:");
                    let util = util_map.get(&lbl).copied().unwrap_or(0.0);
                    drives.push(DiskDriveStat {
                        label: lbl,
                        util_percent: util,
                        used_bytes: used,
                        total_bytes: total,
                        used_percent: ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32,
                    });
                }
            }
        }
        self.snapshot.disks = drives;
    }

    fn sample_cpu(&mut self, smoothing: f32) {
        unsafe {
            let (mut idle, mut kernel, mut user) =
                (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
                let i = filetime_to_u64(idle);
                let k = filetime_to_u64(kernel);
                let u = filetime_to_u64(user);
                if self.prev_kernel > 0 {
                    let di = i.saturating_sub(self.prev_idle);
                    let dk = k.saturating_sub(self.prev_kernel);
                    let du = u.saturating_sub(self.prev_user);
                    let total = dk.saturating_add(du);
                    if total > 0 {
                        let busy = total.saturating_sub(di);
                        let raw = ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
                        self.snapshot.cpu_raw = raw;
                        self.snapshot.cpu_percent = ema_f32(self.snapshot.cpu_percent, raw, smoothing);
                    }
                }
                self.prev_idle = i;
                self.prev_kernel = k;
                self.prev_user = u;
            }

            // Per-core CPU usage via NtQuerySystemInformation(8 = SystemProcessorPerformanceInformation)
            if let Some(ntq) = self.nt_query {
                let mut cur = vec![SystemProcessorPerformanceInfo::default(); self.num_cpus];
                let byte_len =
                    (cur.len() * std::mem::size_of::<SystemProcessorPerformanceInfo>()) as u32;
                let mut ret_len = 0u32;
                if ntq(8, cur.as_mut_ptr() as *mut c_void, byte_len, &mut ret_len) == 0 {
                    let count = (ret_len as usize)
                        / std::mem::size_of::<SystemProcessorPerformanceInfo>();
                    if self.prev_core_info.len() == count && count > 0 {
                        if self.snapshot.cpu_cores.len() != count {
                            self.snapshot.cpu_cores.resize(count, 0.0);
                        }
                        for idx in 0..count {
                            let di = cur[idx].idle_time.saturating_sub(self.prev_core_info[idx].idle_time);
                            let dk = cur[idx].kernel_time.saturating_sub(self.prev_core_info[idx].kernel_time);
                            let du = cur[idx].user_time.saturating_sub(self.prev_core_info[idx].user_time);
                            let total = dk.saturating_add(du);
                            if total > 0 {
                                let busy = total.saturating_sub(di).max(0);
                                let pct = ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
                                self.snapshot.cpu_cores[idx] = ema_f32(self.snapshot.cpu_cores[idx], pct, 0.25);
                            }
                        }
                    }
                    cur.truncate(count);
                    self.prev_core_info = cur;
                }
            }
        }
    }

    fn sample_ram(&mut self) {
        unsafe {
            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut mem).is_ok() && mem.ullTotalPhys > 0 {
                let total = mem.ullTotalPhys;
                let avail = mem.ullAvailPhys;
                let used = total.saturating_sub(avail);
                self.snapshot.ram_total_bytes = total;
                self.snapshot.ram_free_bytes = avail;
                self.snapshot.ram_used_bytes = used;
                self.snapshot.ram_percent = ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
            }
        }
    }

    fn sample_net(&mut self, cfg: &AppConfig, smoothing: f32, prime_only: bool) {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_net_time).as_secs_f64();
        self.prev_net_time = now;

        let mut total_rx_delta: u64 = 0;
        let mut total_tx_delta: u64 = 0;
        let mut cur_map: HashMap<u64, (u64, u64)> = HashMap::new();
        let mut best_name = String::new();
        let mut best_delta = 0u64;
        let mut adapter_stats: Vec<NetAdapterStat> = Vec::new();

        unsafe {
            let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut table_ptr).is_ok() && !table_ptr.is_null() {
                let table = &*table_ptr;
                let rows =
                    std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);
                for row in rows {
                    if row.OperStatus != IfOperStatusUp {
                        continue;
                    }
                    if !is_interesting_adapter(row) {
                        continue;
                    }
                    let id_str = format!("{}", row.InterfaceIndex);
                    if !cfg.net_adapter.is_empty() && cfg.net_adapter != id_str {
                        continue;
                    }
                    let luid = row.InterfaceLuid.Value;
                    let rx = row.InOctets;
                    let tx = row.OutOctets;
                    cur_map.insert(luid, (rx, tx));

                    if let Some(&(prx, ptx)) = self.prev_net_bytes.get(&luid) {
                        // Guard against counter resets / overflow jumps (> 100 GB/s impossible)
                        let drx = rx.saturating_sub(prx);
                        let dtx = tx.saturating_sub(ptx);
                        if drx < 100_000_000_000 && dtx < 100_000_000_000 {
                            total_rx_delta = total_rx_delta.saturating_add(drx);
                            total_tx_delta = total_tx_delta.saturating_add(dtx);
                            let desc = wide_buf_to_string(&row.Description);
                            if !prime_only && dt > 0.05 {
                                adapter_stats.push(NetAdapterStat {
                                    name: desc.clone(),
                                    down_bps: drx as f64 / dt,
                                    up_bps: dtx as f64 / dt,
                                    link_mbps: row.TransmitLinkSpeed / 1_000_000,
                                });
                            }
                            let sum = drx.saturating_add(dtx);
                            if sum >= best_delta {
                                best_delta = sum;
                                best_name = desc;
                            }
                        }
                    }
                }
                let _ = FreeMibTable(table_ptr as *const c_void);
            }
        }
        self.prev_net_bytes = cur_map;

        if !prime_only && dt > 0.05 {
            self.snapshot.last_net_delta = (total_rx_delta, total_tx_delta, dt);
            adapter_stats.sort_by(|a, b| {
                let ta = a.down_bps + a.up_bps;
                let tb = b.down_bps + b.up_bps;
                tb.partial_cmp(&ta).unwrap_or(std::cmp::Ordering::Equal)
            });
            adapter_stats.truncate(5);
            self.snapshot.net_adapter_stats = adapter_stats;
            let down_raw = total_rx_delta as f64 / dt;
            let up_raw = total_tx_delta as f64 / dt;
            self.snapshot.net_down_raw = down_raw;
            self.snapshot.net_up_raw = up_raw;
            if cfg.show_net_peak {
                if down_raw > self.snapshot.net_peak_down_bps {
                    self.snapshot.net_peak_down_bps = down_raw;
                }
                if up_raw > self.snapshot.net_peak_up_bps {
                    self.snapshot.net_peak_up_bps = up_raw;
                }
            }
            self.snapshot.net_down_bps = ema_f64(self.snapshot.net_down_bps, down_raw, smoothing);
            self.snapshot.net_up_bps = ema_f64(self.snapshot.net_up_bps, up_raw, smoothing);
            self.snapshot.net_session_rx =
                self.snapshot.net_session_rx.saturating_add(total_rx_delta);
            self.snapshot.net_session_tx =
                self.snapshot.net_session_tx.saturating_add(total_tx_delta);
            if !best_name.is_empty() {
                self.snapshot.net_active_adapter = best_name;
            }
        }
    }

    fn pick_selected_gpu(&self, cfg: &AppConfig) -> Option<&GpuAdapterInfo> {
        if self.gpu_adapters.is_empty() {
            return None;
        }
        if cfg.gpu_adapter_index >= 0 {
            if let Some(a) = self
                .gpu_adapters
                .iter()
                .find(|g| g.index == cfg.gpu_adapter_index as usize)
            {
                return Some(a);
            }
        }
        // Auto: prefer NVIDIA/AMD discrete with largest VRAM
        self.gpu_adapters
            .iter()
            .max_by_key(|g| {
                let discrete_bonus: u64 = if g.vendor_id == 0x10DE {
                    1_000_000_000_000
                } else {
                    0
                };
                discrete_bonus + g.vram_total_bytes
            })
    }

    fn sample_gpu(&mut self, cfg: &AppConfig, smoothing: f32, pdh_ok: bool) {
        let selected = self.pick_selected_gpu(cfg).cloned();
        let want_nvidia = selected
            .as_ref()
            .map(|g| g.vendor_id == 0x10DE)
            .unwrap_or(self.nvml.is_some());

        if want_nvidia {
            if let Some(ref nvml) = self.nvml {
                if let Some((pct, used, total, temp, power, clock)) = nvml.poll() {
                    self.snapshot.gpu_available = true;
                    self.snapshot.gpu_percent = ema_f32(self.snapshot.gpu_percent, pct, smoothing);
                    self.snapshot.gpu_name = nvml.name.clone();
                    self.snapshot.gpu_vram_used = used;
                    self.snapshot.gpu_vram_total = total;
                    self.snapshot.gpu_temp_c = temp;
                    self.snapshot.gpu_power_w = power;
                    self.snapshot.gpu_clock_mhz = clock;
                    self.snapshot.gpu_source = "NVML";
                    return;
                }
            }
        }

        // Fallback to PDH GPU Engine counters for AMD / Intel / non-NVML
        let luid = selected.as_ref().map(|g| (g.luid_low, g.luid_high));
        if pdh_ok {
            if let Some(ref pdh) = self.pdh_gpu {
                let pct = pdh.poll_gpu(luid);
                self.snapshot.gpu_available = true;
                self.snapshot.gpu_percent = ema_f32(self.snapshot.gpu_percent, pct, smoothing);
                if let Some(ref g) = selected {
                    self.snapshot.gpu_name = g.name.clone();
                    self.snapshot.gpu_vram_total = g.vram_total_bytes;
                }
                self.snapshot.gpu_temp_c = None;
                self.snapshot.gpu_power_w = None;
                self.snapshot.gpu_clock_mhz = None;
                self.snapshot.gpu_source = "PDH";
                return;
            }
        }

        self.snapshot.gpu_available = false;
        self.snapshot.gpu_source = "Unavailable";
    }

    fn sample_processes(&mut self) {
        let now = Instant::now();
        let dt_100ns = now.duration_since(self.prev_proc_sample).as_secs_f64() * 10_000_000.0;
        self.prev_proc_sample = now;

        let mut next_times: HashMap<u32, u64> = HashMap::new();
        let mut entries: Vec<ProcessEntry> = Vec::new();

        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return;
            };
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut pe).is_ok() {
                loop {
                    let pid = pe.th32ProcessID;
                    if pid != 0 && pid != 4 {
                        if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                            let mut ct = FILETIME::default();
                            let mut et = FILETIME::default();
                            let mut kt = FILETIME::default();
                            let mut ut = FILETIME::default();
                            let mut cpu_pct = 0.0f32;
                            if GetProcessTimes(h, &mut ct, &mut et, &mut kt, &mut ut).is_ok() {
                                let total = filetime_to_u64(kt).saturating_add(filetime_to_u64(ut));
                                if let Some(&prev) = self.prev_proc_times.get(&pid) {
                                    if dt_100ns > 1.0 {
                                        let delta = total.saturating_sub(prev) as f64;
                                        cpu_pct = ((delta / (dt_100ns * self.num_cpus as f64))
                                            * 100.0)
                                            .clamp(0.0, 100.0)
                                            as f32;
                                    }
                                }
                                next_times.insert(pid, total);
                            }
                            let mut pmc = PROCESS_MEMORY_COUNTERS {
                                cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                                ..Default::default()
                            };
                            let ram_mb = if K32GetProcessMemoryInfo(
                                h,
                                &mut pmc,
                                std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            )
                            .as_bool()
                            {
                                pmc.WorkingSetSize as f32 / (1024.0 * 1024.0)
                            } else {
                                0.0
                            };
                            let _ = CloseHandle(h);
                            let name = wide_buf_to_string(&pe.szExeFile);
                            let short = name.strip_suffix(".exe").unwrap_or(&name).to_string();
                            entries.push(ProcessEntry {
                                pid,
                                name: short,
                                cpu_percent: cpu_pct,
                                ram_mb,
                            });
                        }
                    }
                    if Process32NextW(snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }

        self.prev_proc_times = next_times;

        let mut by_cpu = entries.clone();
        by_cpu.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        by_cpu.truncate(5);

        let mut by_ram = entries;
        by_ram.sort_by(|a, b| {
            b.ram_mb
                .partial_cmp(&a.ram_mb)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        by_ram.truncate(5);

        self.snapshot.top_cpu_procs = by_cpu;
        self.snapshot.top_ram_procs = by_ram;
    }
}

fn icmp_ping(host: &str) -> i32 {
    let ip: std::net::Ipv4Addr = match host.parse() {
        Ok(addr) => addr,
        Err(_) => {
            // Simple blocking resolve fallback via std::net
            use std::net::ToSocketAddrs;
            match format!("{host}:80").to_socket_addrs() {
                Ok(mut addrs) => match addrs.find_map(|a| match a.ip() {
                    std::net::IpAddr::V4(v4) => Some(v4),
                    _ => None,
                }) {
                    Some(v4) => v4,
                    None => return -1,
                },
                Err(_) => return -1,
            }
        }
    };
    let dest = u32::from_ne_bytes(ip.octets());
    unsafe {
        let Ok(icmp) = IcmpCreateFile() else {
            return -1;
        };
        if icmp == HANDLE(-1isize as *mut c_void) {
            return -1;
        }
        let send_data = [0u8; 8];
        let mut reply_buf = [0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + 32];
        let ret = IcmpSendEcho(
            icmp,
            dest,
            send_data.as_ptr() as *const c_void,
            send_data.len() as u16,
            None,
            reply_buf.as_mut_ptr() as *mut c_void,
            reply_buf.len() as u32,
            1500,
        );
        let _ = IcmpCloseHandle(icmp);
        if ret > 0 {
            let reply = &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY);
            if reply.Status == 0 {
                return reply.RoundTripTime as i32;
            }
        }
        -2
    }
}

// ---- Crisp formatting helpers (tabular friendly) ----
pub fn format_speed(bps: f64, unit: NetUnit, decimals: u8) -> String {
    let bps = bps.max(0.0);
    match unit {
        NetUnit::AutoBits => {
            let bits = bps * 8.0;
            if bits >= 1_000_000_000.0 {
                format!("{:.1}G", bits / 1_000_000_000.0)
            } else if bits >= 1_000_000.0 {
                format!("{:.1}M", bits / 1_000_000.0)
            } else if bits >= 1_000.0 {
                format!("{:.0}K", bits / 1_000.0)
            } else {
                format!("{:.0}b", bits)
            }
        }
        NetUnit::KiloBytes => format!("{:.0}K", bps / 1024.0),
        NetUnit::MegaBytes => format!("{:.1}M", bps / (1024.0 * 1024.0)),
        NetUnit::AutoBytes => {
            if bps >= 1024.0 * 1024.0 * 1024.0 {
                format!("{:.1}G", bps / (1024.0 * 1024.0 * 1024.0))
            } else if bps >= 1024.0 * 1024.0 {
                if decimals > 0 || bps < 10.0 * 1024.0 * 1024.0 {
                    format!("{:.1}M", bps / (1024.0 * 1024.0))
                } else {
                    format!("{:.0}M", bps / (1024.0 * 1024.0))
                }
            } else if bps >= 1024.0 {
                format!("{:.0}K", bps / 1024.0)
            } else {
                format!("{:.0}B", bps)
            }
        }
    }
}

pub fn format_bytes_total(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}
