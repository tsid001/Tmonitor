use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
    GetStockObject, InvalidateRect, LineTo, MoveToEx, Pie, Rectangle, SelectObject, SetBkMode,
    SetTextColor, TextOutW, HBRUSH, HFONT, PAINTSTRUCT, PS_DOT, PS_SOLID, TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, MIB_TCP_STATE_ESTAB,
    TCP_TABLE_OWNER_PID_CONNECTIONS,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Controls::{
    TCITEMW, TCM_GETCURSEL, TCM_INSERTITEMW, TCIF_TEXT, TCN_SELCHANGE, WC_TABCONTROLW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetDlgItem, GetWindowLongPtrW,
    IsWindow, LoadCursorW, RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, ShowWindow, BS_PUSHBUTTON, CBS_DROPDOWNLIST, CB_ADDSTRING,
    CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, GWLP_USERDATA, HMENU, HWND_TOP, ICON_BIG,
    ICON_SMALL, IDC_ARROW, LB_ADDSTRING, LB_RESETCONTENT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORSTATIC, WM_DESTROY,
    WM_ERASEBKGND, WM_NOTIFY, WM_PAINT, WM_SETFONT, WM_SETICON, WNDCLASSW, WS_BORDER, WS_CAPTION,
    WS_CHILD, WS_CLIPSIBLINGS, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::config::{AppConfig, NetUnit};
use crate::metrics::{format_bytes_total, format_speed};

fn local_ymd_hour() -> (i32, u32, u32, u8) {
    unsafe {
        let st = GetLocalTime();
        (st.wYear as i32, st.wMonth as u32, st.wDay as u32, st.wHour as u8)
    }
}

pub fn today_key() -> String {
    let (y, m, d, _) = local_ymd_hour();
    format!("{:04}-{:02}-{:02}", y, m, d)
}

// Howard Hinnant's civil date <-> days since 1970-01-01 (zero-dependency exact calendar math)
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((y + if m <= 2 { 1 } else { 0 }) as i32, m as u32, d as u32)
}

fn month_short(m: u32) -> &'static str {
    match m {
        1 => "Jan", 2 => "Feb", 3 => "Mar", 4 => "Apr", 5 => "May", 6 => "Jun",
        7 => "Jul", 8 => "Aug", 9 => "Sep", 10 => "Oct", 11 => "Nov", 12 => "Dec",
        _ => "?",
    }
}

fn format_compact_bytes(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1}G", b / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1}M", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        format!("{:.0}K", b / 1024.0)
    } else {
        format!("{bytes}B")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppBytes {
    pub rx: u64,
    pub tx: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DayNetRecord {
    pub total_rx: u64,
    pub total_tx: u64,
    pub apps: HashMap<String, AppBytes>,
    #[serde(default)]
    pub hourly_total: HashMap<u8, AppBytes>,
    #[serde(default)]
    pub hourly_apps: HashMap<String, HashMap<u8, AppBytes>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DayStats {
    pub clicks: u64,
    pub screen_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UsageStore {
    pub net_days: HashMap<String, DayNetRecord>,
    pub stats_days: HashMap<String, DayStats>,
    #[serde(skip)]
    pub live_app_bps: Vec<(String, f64, f64)>, // (app_name, down_bps, up_bps)
    #[serde(skip)]
    pub peak_app_bps: HashMap<String, (f64, f64)>, // short-window peak burst speed per app
    #[serde(skip)]
    last_save_tick: u32,
}

impl UsageStore {
    fn path() -> PathBuf {
        AppConfig::config_dir().join("usage_history.json")
    }

    pub fn load() -> Self {
        if let Ok(text) = fs::read_to_string(Self::path()) {
            if let Ok(store) = serde_json::from_str::<UsageStore>(&text) {
                return store;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let p = Self::path();
        let _ = fs::create_dir_all(AppConfig::config_dir());
        let tmp = AppConfig::config_dir().join("usage_history.json.tmp");
        if let Ok(json) = serde_json::to_string_pretty(self) {
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::remove_file(&p);
                let _ = fs::rename(&tmp, &p);
            }
        }
    }

    pub fn record_click(&mut self) {
        let day = today_key();
        self.stats_days.entry(day).or_default().clicks += 1;
    }

    pub fn record_screen_sec(&mut self, secs: u64) {
        let day = today_key();
        self.stats_days.entry(day).or_default().screen_secs += secs;
    }

    pub fn today_clicks(&self) -> u64 {
        self.stats_days.get(&today_key()).map(|d| d.clicks).unwrap_or(0)
    }

    pub fn today_screen_secs(&self) -> u64 {
        self.stats_days.get(&today_key()).map(|d| d.screen_secs).unwrap_or(0)
    }

    pub fn record_net_delta(&mut self, drx: u64, dtx: u64, dt_secs: f64) {
        let (y, m, d, hour) = local_ymd_hour();
        let day = format!("{:04}-{:02}-{:02}", y, m, d);
        let rec = self.net_days.entry(day).or_default();
        rec.total_rx = rec.total_rx.saturating_add(drx);
        rec.total_tx = rec.total_tx.saturating_add(dtx);
        if drx > 0 || dtx > 0 {
            let ht = rec.hourly_total.entry(hour).or_default();
            ht.rx = ht.rx.saturating_add(drx);
            ht.tx = ht.tx.saturating_add(dtx);
        }

        let active = active_tcp_app_weights();
        let total_w: u64 = active.values().sum();
        let mut live = Vec::new();
        for val in self.peak_app_bps.values_mut() {
            val.0 *= 0.985;
            val.1 *= 0.985;
        }
        if total_w > 0 && (drx > 0 || dtx > 0) {
            for (name, w) in &active {
                let frac = *w as f64 / total_w as f64;
                let arx = (drx as f64 * frac) as u64;
                let atx = (dtx as f64 * frac) as u64;
                let ab = rec.apps.entry(name.clone()).or_default();
                ab.rx = ab.rx.saturating_add(arx);
                ab.tx = ab.tx.saturating_add(atx);
                let ah = rec.hourly_apps.entry(name.clone()).or_default().entry(hour).or_default();
                ah.rx = ah.rx.saturating_add(arx);
                ah.tx = ah.tx.saturating_add(atx);
                if dt_secs > 0.05 {
                    let down = arx as f64 / dt_secs;
                    let up = atx as f64 / dt_secs;
                    live.push((name.clone(), down, up));
                    let pk = self.peak_app_bps.entry(name.clone()).or_insert((0.0, 0.0));
                    if down > pk.0 { pk.0 = down; }
                    if up > pk.1 { pk.1 = up; }
                }
            }
        }
        live.sort_by(|a, b| (b.1 + b.2).partial_cmp(&(a.1 + a.2)).unwrap_or(std::cmp::Ordering::Equal));
        live.truncate(5);
        self.live_app_bps = live;

        self.last_save_tick += 1;
        if self.last_save_tick >= 15 {
            self.last_save_tick = 0;
            self.save();
        }
    }

    pub fn clear_net(&mut self) {
        self.net_days.clear();
        self.live_app_bps.clear();
        self.peak_app_bps.clear();
        self.save();
    }

    pub fn all_recorded_apps(&self) -> Vec<String> {
        let mut totals: HashMap<String, u64> = HashMap::new();
        for rec in self.net_days.values() {
            for (a, ab) in &rec.apps {
                *totals.entry(a.clone()).or_insert(0) += ab.rx + ab.tx;
            }
        }
        let mut v: Vec<(String, u64)> = totals.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.into_iter().map(|(k, _)| k).collect()
    }

    /// Returns contiguous (time_label, rx_bytes, tx_bytes) series:
    /// - 0 (Day):   24 hourly buckets (00..23) for today
    /// - 1 (Week):  7 daily buckets ending today
    /// - 2 (Month): 30 daily buckets ending today
    /// - 3 (Year):  12 monthly buckets ending current month
    pub fn aggregate_series(&self, app_filter: Option<&str>, granularity: usize) -> Vec<(String, u64, u64)> {
        let (y, m, d, _) = local_ymd_hour();
        let today_days = days_from_civil(y, m, d);
        let today_s = format!("{:04}-{:02}-{:02}", y, m, d);

        match granularity {
            // Day -> Hourly (00..23)
            0 => {
                let mut out = Vec::with_capacity(24);
                let rec = self.net_days.get(&today_s);
                let has_hourly = rec
                    .map(|r| !r.hourly_total.is_empty())
                    .unwrap_or(false);
                let (_, _, _, cur_h) = local_ymd_hour();
                for h in 0..24u8 {
                    let (rx, tx) = match (rec, app_filter) {
                        (Some(r), Some(app)) => r
                            .hourly_apps
                            .get(app)
                            .and_then(|hm| hm.get(&h))
                            .map(|a| (a.rx, a.tx))
                            .unwrap_or_else(|| {
                                // Legacy fallback if record predates hourly tracking
                                if !has_hourly && h == cur_h {
                                    r.apps.get(app).map(|a| (a.rx, a.tx)).unwrap_or((0, 0))
                                } else {
                                    (0, 0)
                                }
                            }),
                        (Some(r), None) => r
                            .hourly_total
                            .get(&h)
                            .map(|a| (a.rx, a.tx))
                            .unwrap_or_else(|| {
                                if !has_hourly && h == cur_h {
                                    (r.total_rx, r.total_tx)
                                } else {
                                    (0, 0)
                                }
                            }),
                        (None, _) => (0, 0),
                    };
                    out.push((format!("{:02}", h), rx, tx));
                }
                out
            }
            // Week -> Daily (last 7 days)
            1 => {
                let mut out = Vec::with_capacity(7);
                for off in (0..7i64).rev() {
                    let (cy, cm, cd) = civil_from_days(today_days - off);
                    let key = format!("{:04}-{:02}-{:02}", cy, cm, cd);
                    let (rx, tx) = self.day_bytes(&key, app_filter);
                    out.push((format!("{:02}-{:02}", cm, cd), rx, tx));
                }
                out
            }
            // Month -> Daily (last 30 days)
            2 => {
                let mut out = Vec::with_capacity(30);
                for off in (0..30i64).rev() {
                    let (cy, cm, cd) = civil_from_days(today_days - off);
                    let key = format!("{:04}-{:02}-{:02}", cy, cm, cd);
                    let (rx, tx) = self.day_bytes(&key, app_filter);
                    out.push((format!("{:02}-{:02}", cm, cd), rx, tx));
                }
                out
            }
            // Year -> Monthly (last 12 months)
            _ => {
                let mut out = Vec::with_capacity(12);
                let mut months_map: BTreeMap<String, (u64, u64)> = BTreeMap::new();
                for (date, _) in &self.net_days {
                    let ym = date.get(0..7).unwrap_or(date).to_string();
                    let (rx, tx) = self.day_bytes(date, app_filter);
                    let e = months_map.entry(ym).or_insert((0, 0));
                    e.0 = e.0.saturating_add(rx);
                    e.1 = e.1.saturating_add(tx);
                }
                let mut cur_y = y;
                let mut cur_m = m as i32;
                let mut rev_keys = Vec::with_capacity(12);
                for _ in 0..12 {
                    rev_keys.push((cur_y, cur_m as u32));
                    cur_m -= 1;
                    if cur_m == 0 {
                        cur_m = 12;
                        cur_y -= 1;
                    }
                }
                rev_keys.reverse();
                for (ky, km) in rev_keys {
                    let ym = format!("{:04}-{:02}", ky, km);
                    let (rx, tx) = months_map.get(&ym).copied().unwrap_or((0, 0));
                    out.push((month_short(km).to_string(), rx, tx));
                }
                out
            }
        }
    }

    fn day_bytes(&self, key: &str, app_filter: Option<&str>) -> (u64, u64) {
        match (self.net_days.get(key), app_filter) {
            (Some(rec), Some(app)) => rec.apps.get(app).map(|a| (a.rx, a.tx)).unwrap_or((0, 0)),
            (Some(rec), None) => (rec.total_rx, rec.total_tx),
            (None, _) => (0, 0),
        }
    }

    pub fn daily_totals(&self) -> Vec<(String, u64, u64)> {
        let mut v: Vec<(String, u64, u64)> = self
            .net_days
            .iter()
            .map(|(d, r)| (d.clone(), r.total_rx, r.total_tx))
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v
    }

    pub fn weekly_totals(&self) -> Vec<(String, u64, u64)> {
        let mut map: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        for (date, rec) in &self.net_days {
            if let (Some(ys), Some(ms), Some(ds)) = (date.get(0..4), date.get(5..7), date.get(8..10)) {
                if let (Ok(y), Ok(m), Ok(d)) = (ys.parse::<i32>(), ms.parse::<u32>(), ds.parse::<u32>()) {
                    let days = days_from_civil(y, m, d);
                    // Monday = 0 .. Sunday = 6 (1970-01-01 was Thursday = 3)
                    let dow = ((days + 3).rem_euclid(7)) as i64;
                    let (wy, wm, wd) = civil_from_days(days - dow);
                    let wk = format!("{:04}-{:02}-{:02}", wy, wm, wd);
                    let e = map.entry(wk).or_insert((0, 0));
                    e.0 = e.0.saturating_add(rec.total_rx);
                    e.1 = e.1.saturating_add(rec.total_tx);
                }
            }
        }
        let mut v: Vec<(String, u64, u64)> = map.into_iter().map(|(k, (r, t))| (k, r, t)).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v
    }

    pub fn monthly_totals(&self) -> Vec<(String, u64, u64)> {
        let mut map: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        for (date, rec) in &self.net_days {
            let ym = date.get(0..7).unwrap_or(date).to_string();
            let e = map.entry(ym).or_insert((0, 0));
            e.0 = e.0.saturating_add(rec.total_rx);
            e.1 = e.1.saturating_add(rec.total_tx);
        }
        let mut v: Vec<(String, u64, u64)> = map.into_iter().map(|(k, (r, t))| (k, r, t)).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v
    }

    pub fn export_csv(&self) -> Result<PathBuf, String> {
        let out = AppConfig::config_dir().join("network_usage_export.csv");
        let mut csv = String::from("Date,App,DownloadBytes,UploadBytes,TotalBytes\n");
        let mut dates: Vec<&String> = self.net_days.keys().collect();
        dates.sort();
        for d in dates {
            if let Some(rec) = self.net_days.get(d) {
                csv.push_str(&format!("{d},__TOTAL__,{},{},{}\n", rec.total_rx, rec.total_tx, rec.total_rx + rec.total_tx));
                for (app, ab) in &rec.apps {
                    csv.push_str(&format!("{d},\"{app}\",{},{},{}\n", ab.rx, ab.tx, ab.rx + ab.tx));
                }
            }
        }
        fs::write(&out, csv).map_err(|e| e.to_string())?;
        Ok(out)
    }
}

fn pid_to_exe_name(pid: u32) -> Option<String> {
    if pid == 0 || pid == 4 { return None; }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 { return None; }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit('\\').next().unwrap_or(&path);
        Some(name.strip_suffix(".exe").unwrap_or(name).to_string())
    }
}

fn active_tcp_app_weights() -> HashMap<String, u64> {
    let mut map = HashMap::new();
    let mut pid_cache: HashMap<u32, String> = HashMap::new();
    unsafe {
        let mut size = 0u32;
        let _ = GetExtendedTcpTable(None, &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_CONNECTIONS, 0);
        if size == 0 { return map; }
        let mut buf = vec![0u8; size as usize + 256];
        if GetExtendedTcpTable(Some(buf.as_mut_ptr() as *mut _), &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) != 0 {
            return map;
        }
        let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
        let rows = std::slice::from_raw_parts(table.table.as_ptr() as *const MIB_TCPROW_OWNER_PID, table.dwNumEntries as usize);
        for row in rows {
            if row.dwState != MIB_TCP_STATE_ESTAB.0 as u32 || (row.dwRemoteAddr & 0xFF) == 127 {
                continue;
            }
            let pid = row.dwOwningPid;
            let name = pid_cache.entry(pid).or_insert_with(|| pid_to_exe_name(pid).unwrap_or_else(|| format!("PID {pid}")));
            *map.entry(name.clone()).or_insert(0) += 1;
        }
    }
    map
}

// ---- 2-Tab Network Manager Window (Time/Data Bar Graph + Daily/Weekly/Monthly Totals + Pie Chart) ----
const ID_NM_TAB: usize = 3100;
const ID_NM_APP: usize = 3101;
const ID_NM_GRAN: usize = 3102;
const ID_NM_REFRESH: usize = 3103;
const ID_NM_EXPORT: usize = 3104;
const ID_NM_CLEAR: usize = 3105;
const ID_NM_LIST_PEAK: usize = 3106;
const ID_NM_LIST_APPS: usize = 3107;
const ID_NM_SUMMARY: usize = 3108;
const ID_NM_PIE_RANGE: usize = 3109;
const ID_NM_LIST_DAILY: usize = 3110;
const ID_NM_LIST_WEEKLY: usize = 3111;
const ID_NM_LIST_MONTHLY: usize = 3112;

struct NetMgrState {
    store: Rc<RefCell<UsageStore>>,
    parent_hwnd: HWND,
    tab_hwnd: HWND,
    bar_canvas: HWND,
    pie_canvas: HWND,
    font_ui: HFONT,
    font_sm: HFONT,
    font_mono: HFONT,
    active_tab: usize,
    apps_list: Vec<String>,
    pages: [Vec<HWND>; 2],
}

impl Drop for NetMgrState {
    fn drop(&mut self) {
        unsafe {
            if !self.font_ui.0.is_null() { let _ = DeleteObject(self.font_ui); }
            if !self.font_sm.0.is_null() { let _ = DeleteObject(self.font_sm); }
            if !self.font_mono.0.is_null() { let _ = DeleteObject(self.font_mono); }
        }
    }
}

pub fn open_network_manager(existing: &mut HWND, store: Rc<RefCell<UsageStore>>) {
    unsafe {
        if !existing.0.is_null() && IsWindow(*existing).as_bool() {
            let _ = ShowWindow(*existing, SW_SHOW);
            let _ = SetForegroundWindow(*existing);
            let ptr = GetWindowLongPtrW(*existing, GWLP_USERDATA) as *mut NetMgrState;
            if !ptr.is_null() { refresh_nm(*existing, &mut *ptr); }
            return;
        }
        let cls = w!("TmonitorNetManagerWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(nm_wnd_proc),
            lpszClassName: cls,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: crate::settings::load_embedded_icon(32),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let st = Box::new(NetMgrState {
            store,
            parent_hwnd: HWND::default(),
            tab_hwnd: HWND::default(),
            bar_canvas: HWND::default(),
            pie_canvas: HWND::default(),
            font_ui: HFONT::default(),
            font_sm: HFONT::default(),
            font_mono: HFONT::default(),
            active_tab: 0,
            apps_list: Vec::new(),
            pages: [Vec::new(), Vec::new()],
        });
        let ptr = Box::into_raw(st);
        if let Ok(hwnd) = CreateWindowExW(
            Default::default(),
            cls,
            w!("Tmonitor — Network Usage Manager"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            220,
            100,
            720,
            626,
            None,
            None,
            None,
            Some(ptr as *const _),
        ) {
            let ic_big = crate::settings::load_embedded_icon(32);
            let ic_sm = crate::settings::load_embedded_icon(16);
            if !ic_big.0.is_null() {
                SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(ic_big.0 as isize));
            }
            if !ic_sm.0.is_null() {
                SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(ic_sm.0 as isize));
            }
            *existing = hwnd;
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        } else {
            let _ = Box::from_raw(ptr);
        }
    }
}

unsafe fn mk_ctrl(parent: HWND, page: &mut Vec<HWND>, font: HFONT, cls: &str, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: usize) -> HWND {
    let hw = CreateWindowExW(
        Default::default(),
        &HSTRING::from(cls),
        &HSTRING::from(text),
        windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | style),
        x, y, w, h, parent, HMENU(id as *mut _), None, None,
    ).unwrap_or_default();
    SendMessageW(hw, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    page.push(hw);
    hw
}

unsafe fn show_nm_tab(hwnd: HWND, st: &mut NetMgrState, active: usize) {
    st.active_tab = active;
    for (i, page) in st.pages.iter().enumerate() {
        let cmd = if i == active { SW_SHOW } else { SW_HIDE };
        for &hw in page {
            let _ = ShowWindow(hw, cmd);
            if i == active {
                let _ = SetWindowPos(hw, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    let _ = InvalidateRect(st.bar_canvas, None, true);
    let _ = InvalidateRect(st.pie_canvas, None, true);
    let _ = InvalidateRect(hwnd, None, true);
}

unsafe fn fill_totals_lb(lb: HWND, rows: &[(String, u64, u64)], short_lbl: bool) {
    SendMessageW(lb, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
    for (k, rx, tx) in rows.iter().take(24) {
        let lbl = if short_lbl && k.len() == 10 { &k[5..10] } else { k.as_str() };
        let line = format!("{:<7} {:>6}  ↓{:<5} ↑{:<5}", lbl, format_compact_bytes(rx + tx), format_compact_bytes(*rx), format_compact_bytes(*tx));
        let hs = HSTRING::from(line);
        SendMessageW(lb, LB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
    }
}

unsafe fn refresh_nm(hwnd: HWND, st: &mut NetMgrState) {
    let store = st.store.borrow();
    let app_cmb = GetDlgItem(hwnd, ID_NM_APP as i32).unwrap_or_default();
    let prev_sel = SendMessageW(app_cmb, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 as i32;
    let prev_name = if prev_sel > 0 { st.apps_list.get((prev_sel - 1) as usize).cloned() } else { None };
    st.apps_list = store.all_recorded_apps();
    SendMessageW(app_cmb, CB_RESETCONTENT, WPARAM(0), LPARAM(0));
    let all_s = HSTRING::from("All Apps (Total)");
    SendMessageW(app_cmb, CB_ADDSTRING, WPARAM(0), LPARAM(all_s.as_ptr() as isize));
    for a in &st.apps_list {
        let hs = HSTRING::from(a.as_str());
        SendMessageW(app_cmb, CB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
    }
    let new_sel = prev_name
        .and_then(|nm| st.apps_list.iter().position(|x| x == &nm).map(|i| i as i32 + 1))
        .unwrap_or(0);
    SendMessageW(app_cmb, CB_SETCURSEL, WPARAM(new_sel as usize), LPARAM(0));

    // Daily / Weekly / Monthly total usage lists
    fill_totals_lb(GetDlgItem(hwnd, ID_NM_LIST_DAILY as i32).unwrap_or_default(), &store.daily_totals(), true);
    fill_totals_lb(GetDlgItem(hwnd, ID_NM_LIST_WEEKLY as i32).unwrap_or_default(), &store.weekly_totals(), true);
    fill_totals_lb(GetDlgItem(hwnd, ID_NM_LIST_MONTHLY as i32).unwrap_or_default(), &store.monthly_totals(), false);

    // Peak short-term speed list
    let peak_lb = GetDlgItem(hwnd, ID_NM_LIST_PEAK as i32).unwrap_or_default();
    SendMessageW(peak_lb, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
    let mut peaks: Vec<(String, f64, f64)> = store.peak_app_bps.iter().map(|(k, &(d, u))| (k.clone(), d, u)).collect();
    peaks.sort_by(|a, b| (b.1 + b.2).partial_cmp(&(a.1 + a.2)).unwrap_or(std::cmp::Ordering::Equal));
    for (nm, dn, up) in peaks.iter().take(12) {
        if dn + up < 10.0 { continue; }
        let line = format!("{:<17} ↓{:>6} ↑{:>6}", if nm.len() > 17 { &nm[..17] } else { nm }, format_speed(*dn, NetUnit::AutoBytes, 1), format_speed(*up, NetUnit::AutoBytes, 1));
        let hs = HSTRING::from(line);
        SendMessageW(peak_lb, LB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
    }

    // All-apps cumulative list
    let apps_lb = GetDlgItem(hwnd, ID_NM_LIST_APPS as i32).unwrap_or_default();
    SendMessageW(apps_lb, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
    let mut totals: HashMap<String, (u64, u64)> = HashMap::new();
    let (mut g_rx, mut g_tx) = (0u64, 0u64);
    for rec in store.net_days.values() {
        g_rx += rec.total_rx;
        g_tx += rec.total_tx;
        for (a, ab) in &rec.apps {
            let e = totals.entry(a.clone()).or_insert((0, 0));
            e.0 += ab.rx;
            e.1 += ab.tx;
        }
    }
    let gt = (g_rx + g_tx).max(1) as f64;
    let mut sorted: Vec<(String, u64, u64)> = totals.into_iter().map(|(k, (r, t))| (k, r, t)).collect();
    sorted.sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)));
    for (nm, rx, tx) in sorted.iter().take(30) {
        let pct = ((rx + tx) as f64 / gt) * 100.0;
        let line = format!("{:<13} ↓{:>6} ↑{:>6} {:>3.0}%", if nm.len() > 13 { &nm[..13] } else { nm }, format_compact_bytes(*rx), format_compact_bytes(*tx), pct);
        let hs = HSTRING::from(line);
        SendMessageW(apps_lb, LB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
    }

    let sum_txt = format!("Total ↓ {}  ↑ {}  Combined {}  (Zero-admin TCP socket attribution)", format_bytes_total(g_rx), format_bytes_total(g_tx), format_bytes_total(g_rx + g_tx));
    let _ = SetWindowTextW(GetDlgItem(hwnd, ID_NM_SUMMARY as i32).unwrap_or_default(), &HSTRING::from(sum_txt));
    let _ = InvalidateRect(st.bar_canvas, None, true);
    let _ = InvalidateRect(st.pie_canvas, None, true);
}

unsafe extern "system" fn nm_chart_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NetMgrState;
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut cr = RECT::default();
            let _ = GetClientRect(hwnd, &mut cr);
            let bg_br = CreateSolidBrush(COLORREF(0x00FAF8F5));
            FillRect(hdc, &cr, bg_br);
            let _ = DeleteObject(bg_br);
            let border_pen = CreatePen(PS_SOLID, 1, COLORREF(0x00DCD6D0));
            let old_p = SelectObject(hdc, border_pen);
            let _ = Rectangle(hdc, cr.left, cr.top, cr.right, cr.bottom);
            SelectObject(hdc, old_p);
            let _ = DeleteObject(border_pen);

            if !ptr.is_null() {
                let st = &*ptr;
                let store = st.store.borrow();
                let old_f = SelectObject(hdc, st.font_ui);
                let _ = SetBkMode(hdc, TRANSPARENT);

                if hwnd == st.bar_canvas {
                    let app_sel = SendMessageW(GetDlgItem(st.parent_hwnd, ID_NM_APP as i32).unwrap_or_default(), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 as i32;
                    let app_filter = if app_sel > 0 { st.apps_list.get((app_sel - 1) as usize).map(|s| s.as_str()) } else { None };
                    let gran = SendMessageW(GetDlgItem(st.parent_hwnd, ID_NM_GRAN as i32).unwrap_or_default(), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 as usize;
                    let series = store.aggregate_series(app_filter, gran);

                    let pad_l = 64i32;
                    let pad_r = 16i32;
                    let pad_t = 24i32;
                    let pad_b = 34i32;
                    let plot_w = (cr.right - cr.left - pad_l - pad_r).max(40);
                    let plot_h = (cr.bottom - cr.top - pad_t - pad_b).max(40);
                    let x0 = cr.left + pad_l;
                    let y_top = cr.top + pad_t;
                    let base_y = y_top + plot_h;

                    let max_v = series
                        .iter()
                        .map(|(_, r, t)| r.max(t))
                        .copied()
                        .max()
                        .unwrap_or(0)
                        .max(1024) as f64;

                    // Subtle horizontal gridlines + Y-axis labels (Data)
                    let grid_pen = CreatePen(PS_DOT, 1, COLORREF(0x00DDDAD4));
                    let axis_pen = CreatePen(PS_SOLID, 1, COLORREF(0x0099948E));
                    let _ = SelectObject(hdc, st.font_sm);
                    let _ = SetTextColor(hdc, COLORREF(0x00555555));
                    for (frac, lbl_str) in [
                        (1.0_f64, format_compact_bytes(max_v as u64)),
                        (0.5_f64, format_compact_bytes((max_v * 0.5) as u64)),
                        (0.0_f64, "0".to_string()),
                    ] {
                        let gy = base_y - (plot_h as f64 * frac) as i32;
                        let op = SelectObject(hdc, if frac == 0.0 { axis_pen } else { grid_pen });
                        let _ = MoveToEx(hdc, x0, gy, None);
                        let _ = LineTo(hdc, x0 + plot_w, gy);
                        SelectObject(hdc, op);
                        let lw: Vec<u16> = lbl_str.encode_utf16().collect();
                        let _ = TextOutW(hdc, 10, gy - 7, &lw);
                    }
                    // Vertical Y axis line
                    let op = SelectObject(hdc, axis_pen);
                    let _ = MoveToEx(hdc, x0, y_top, None);
                    let _ = LineTo(hdc, x0, base_y);
                    SelectObject(hdc, op);
                    let _ = DeleteObject(grid_pen);
                    let _ = DeleteObject(axis_pen);

                    // Axis titles & Legend
                    let y_title = match gran {
                        0 => "Data (Today · Hourly)",
                        1 => "Data (Week · Daily)",
                        2 => "Data (Month · Daily)",
                        _ => "Data (Year · Monthly)",
                    };
                    let ytw: Vec<u16> = y_title.encode_utf16().collect();
                    let _ = TextOutW(hdc, x0, 6, &ytw);

                    let br_dn = CreateSolidBrush(COLORREF(0x00F8BD38));
                    let br_up = CreateSolidBrush(COLORREF(0x003C92FB));
                    let leg_rx = cr.right - 128;
                    FillRect(hdc, &RECT { left: leg_rx, top: 8, right: leg_rx + 10, bottom: 18 }, br_dn);
                    let dw: Vec<u16> = "Down".encode_utf16().collect();
                    let _ = TextOutW(hdc, leg_rx + 14, 5, &dw);
                    FillRect(hdc, &RECT { left: leg_rx + 56, top: 8, right: leg_rx + 66, bottom: 18 }, br_up);
                    let uw: Vec<u16> = "Up".encode_utf16().collect();
                    let _ = TextOutW(hdc, leg_rx + 70, 5, &uw);

                    // Bars (Time on X axis, Data on Y axis)
                    let n = series.len().max(1);
                    let slot_w = plot_w as f64 / n as f64;
                    let bw = ((slot_w - 3.0) * 0.44).clamp(2.0, 22.0) as i32;
                    let tick_step = match gran {
                        0 => 3, // 00, 03, 06, ...
                        2 => 5, // every 5th day in 30-day view
                        _ => 1,
                    };

                    for (i, (lbl, rx, tx)) in series.iter().enumerate() {
                        let cx = x0 + ((i as f64 + 0.5) * slot_w) as i32;
                        let h_dn = ((*rx as f64 / max_v) * plot_h as f64).max(if *rx > 0 { 2.0 } else { 0.0 }) as i32;
                        let h_up = ((*tx as f64 / max_v) * plot_h as f64).max(if *tx > 0 { 2.0 } else { 0.0 }) as i32;
                        if h_dn > 0 {
                            FillRect(hdc, &RECT { left: cx - bw, top: base_y - h_dn, right: cx, bottom: base_y }, br_dn);
                        }
                        if h_up > 0 {
                            FillRect(hdc, &RECT { left: cx + 1, top: base_y - h_up, right: cx + 1 + bw, bottom: base_y }, br_up);
                        }
                        if i % tick_step == 0 || i + 1 == n {
                            let lw: Vec<u16> = lbl.encode_utf16().collect();
                            let tx_off = (lbl.len() as i32 * 3).min(18);
                            let _ = TextOutW(hdc, cx - tx_off, base_y + 4, &lw);
                        }
                    }

                    // X-axis caption
                    let x_title = match gran { 0 => "Time (Hour of Day)", 3 => "Time (Month)", _ => "Time (Date)" };
                    let xtw: Vec<u16> = x_title.encode_utf16().collect();
                    let _ = TextOutW(hdc, x0 + plot_w / 2 - 42, cr.bottom - 16, &xtw);

                    let _ = DeleteObject(br_dn);
                    let _ = DeleteObject(br_up);
                } else if hwnd == st.pie_canvas {
                    let range = SendMessageW(GetDlgItem(st.parent_hwnd, ID_NM_PIE_RANGE as i32).unwrap_or_default(), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
                    let today = today_key();
                    let mut dates: Vec<String> = store.net_days.keys().cloned().collect();
                    dates.sort();
                    dates.reverse();
                    let filtered: Vec<String> = match range {
                        0 => dates.into_iter().filter(|d| *d == today).collect(),
                        1 => dates.into_iter().take(7).collect(),
                        _ => dates,
                    };
                    let mut agg: HashMap<String, u64> = HashMap::new();
                    for d in &filtered {
                        if let Some(rec) = store.net_days.get(d) {
                            for (a, ab) in &rec.apps {
                                *agg.entry(a.clone()).or_insert(0) += ab.rx + ab.tx;
                            }
                        }
                    }
                    let mut sorted: Vec<(String, u64)> = agg.into_iter().collect();
                    sorted.sort_by(|a, b| b.1.cmp(&a.1));
                    let top: Vec<(String, u64)> = if sorted.len() > 8 {
                        let mut v = sorted[..8].to_vec();
                        let other: u64 = sorted[8..].iter().map(|x| x.1).sum();
                        if other > 0 { v.push(("Others".into(), other)); }
                        v
                    } else {
                        sorted
                    };
                    let total: u64 = top.iter().map(|x| x.1).sum();
                    let palette: [u32; 9] = [0x00F6823B, 0x0081B910, 0x00F65C8B, 0x003C92FB, 0x00F8BD38, 0x008571FB, 0x000BBFBB, 0x008B7464, 0x00AA8866];

                    if total == 0 {
                        let msg = "No per-app network usage recorded yet for this period.";
                        let wide: Vec<u16> = msg.encode_utf16().collect();
                        let _ = SetTextColor(hdc, COLORREF(0x00666666));
                        let _ = TextOutW(hdc, 24, (cr.bottom - cr.top) / 2 - 8, &wide);
                    } else {
                        let cx = 200;
                        let cy = (cr.bottom - cr.top) / 2;
                        let r = 158;
                        let mut start_ang = -PI * 0.5;
                        for (i, (name, bytes)) in top.iter().enumerate() {
                            let frac = *bytes as f64 / total as f64;
                            let end_ang = start_ang + frac * 2.0 * PI;
                            let br = CreateSolidBrush(COLORREF(palette[i % palette.len()]));
                            let pen = CreatePen(PS_SOLID, 1, COLORREF(0x00FFFFFF));
                            let ob = SelectObject(hdc, br);
                            let op = SelectObject(hdc, pen);
                            let x1 = cx + (r as f64 * end_ang.cos()) as i32;
                            let y1 = cy + (r as f64 * end_ang.sin()) as i32;
                            let x2 = cx + (r as f64 * start_ang.cos()) as i32;
                            let y2 = cy + (r as f64 * start_ang.sin()) as i32;
                            let _ = Pie(hdc, cx - r, cy - r, cx + r, cy + r, x1, y1, x2, y2);
                            SelectObject(hdc, ob);
                            SelectObject(hdc, op);
                            let _ = DeleteObject(br);
                            let _ = DeleteObject(pen);

                            let ly = 56 + i as i32 * 36;
                            let lbr = CreateSolidBrush(COLORREF(palette[i % palette.len()]));
                            FillRect(hdc, &RECT { left: 392, top: ly + 3, right: 408, bottom: ly + 19 }, lbr);
                            let _ = DeleteObject(lbr);
                            let ltxt = format!("{:<15} {:>8} ({:>4.1}%)", if name.len() > 15 { &name[..15] } else { name }, format_bytes_total(*bytes), frac * 100.0);
                            let lw: Vec<u16> = ltxt.encode_utf16().collect();
                            let _ = SetTextColor(hdc, COLORREF(0x00222222));
                            let _ = TextOutW(hdc, 416, ly + 2, &lw);
                            start_ang = end_ang;
                        }
                    }
                }
                SelectObject(hdc, old_f);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn nm_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let ptr = cs.lpCreateParams as *mut NetMgrState;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
            let st = &mut *ptr;
            st.parent_hwnd = hwnd;
            st.font_ui = CreateFontW(-13, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI Variable Text"));
            st.font_sm = CreateFontW(-11, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI Variable Text"));
            st.font_mono = CreateFontW(-11, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Consolas"));

            let chart_cls = w!("TmonitorNmChartCanvas");
            let cwc = WNDCLASSW {
                lpfnWndProc: Some(nm_chart_wnd_proc),
                lpszClassName: chart_cls,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            let _ = RegisterClassW(&cwc);

            let tab = CreateWindowExW(
                Default::default(), WC_TABCONTROLW, w!(""), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                12, 10, 680, 540, hwnd, HMENU(ID_NM_TAB as *mut _), None, None,
            ).unwrap_or_default();
            SendMessageW(tab, WM_SETFONT, WPARAM(st.font_ui.0 as usize), LPARAM(1));
            for (i, title) in ["Usage && Graphs", "Analyze (Pie Chart)"].iter().enumerate() {
                let hs = HSTRING::from(*title);
                let item = TCITEMW { mask: TCIF_TEXT, pszText: windows::core::PWSTR(hs.as_ptr() as *mut u16), ..Default::default() };
                SendMessageW(tab, TCM_INSERTITEMW, WPARAM(i), LPARAM(&item as *const _ as isize));
            }
            st.tab_hwnd = tab;

            // Tab 0: Usage & Graphs
            let p0 = &mut st.pages[0];
            let f = st.font_ui;
            mk_ctrl(hwnd, p0, f, "STATIC", "App:", 0, 24, 50, 34, 20, 0);
            mk_ctrl(hwnd, p0, f, "COMBOBOX", "", CBS_DROPDOWNLIST as u32 | WS_TABSTOP.0, 60, 46, 185, 220, ID_NM_APP);
            let gran = mk_ctrl(hwnd, p0, f, "COMBOBOX", "", CBS_DROPDOWNLIST as u32 | WS_TABSTOP.0, 254, 46, 150, 160, ID_NM_GRAN);
            for g in ["Day (Hourly)", "Week (Daily)", "Month (Daily)", "Year (Monthly)"] {
                let hs = HSTRING::from(g);
                SendMessageW(gran, CB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
            }
            SendMessageW(gran, CB_SETCURSEL, WPARAM(0), LPARAM(0));
            mk_ctrl(hwnd, p0, f, "BUTTON", "Refresh", BS_PUSHBUTTON as u32, 420, 45, 78, 25, ID_NM_REFRESH);
            mk_ctrl(hwnd, p0, f, "BUTTON", "CSV", BS_PUSHBUTTON as u32, 506, 45, 68, 25, ID_NM_EXPORT);
            mk_ctrl(hwnd, p0, f, "BUTTON", "Clear", BS_PUSHBUTTON as u32, 582, 45, 98, 25, ID_NM_CLEAR);

            // Dedicated chart canvas placed above tab control (Y=Data, X=Time)
            let bar_c = CreateWindowExW(Default::default(), chart_cls, w!(""), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 24, 80, 656, 202, hwnd, None, None, None).unwrap_or_default();
            SetWindowLongPtrW(bar_c, GWLP_USERDATA, ptr as isize);
            st.bar_canvas = bar_c;
            p0.push(bar_c);

            // Daily / Weekly / Monthly total data usage lists
            mk_ctrl(hwnd, p0, f, "STATIC", "Daily Totals", 0, 24, 288, 200, 18, 0);
            mk_ctrl(hwnd, p0, st.font_mono, "LISTBOX", "", WS_BORDER.0 | WS_VSCROLL.0 | 0x0100, 24, 307, 212, 98, ID_NM_LIST_DAILY);

            mk_ctrl(hwnd, p0, f, "STATIC", "Weekly Totals", 0, 246, 288, 200, 18, 0);
            mk_ctrl(hwnd, p0, st.font_mono, "LISTBOX", "", WS_BORDER.0 | WS_VSCROLL.0 | 0x0100, 246, 307, 212, 98, ID_NM_LIST_WEEKLY);

            mk_ctrl(hwnd, p0, f, "STATIC", "Monthly Totals", 0, 468, 288, 200, 18, 0);
            mk_ctrl(hwnd, p0, st.font_mono, "LISTBOX", "", WS_BORDER.0 | WS_VSCROLL.0 | 0x0100, 468, 307, 212, 98, ID_NM_LIST_MONTHLY);

            // Fastest Apps + Cumulative Per-App
            mk_ctrl(hwnd, p0, f, "STATIC", "Fastest Apps (Recent Peak ↓/↑)", 0, 24, 412, 260, 18, 0);
            mk_ctrl(hwnd, p0, st.font_mono, "LISTBOX", "", WS_BORDER.0 | WS_VSCROLL.0 | 0x0100, 24, 431, 322, 106, ID_NM_LIST_PEAK);

            mk_ctrl(hwnd, p0, f, "STATIC", "Cumulative Per-App Usage", 0, 358, 412, 260, 18, 0);
            mk_ctrl(hwnd, p0, st.font_mono, "LISTBOX", "", WS_BORDER.0 | WS_VSCROLL.0 | 0x0100, 358, 431, 322, 106, ID_NM_LIST_APPS);

            // Tab 1: Analyze Pie Chart
            let p1 = &mut st.pages[1];
            mk_ctrl(hwnd, p1, f, "STATIC", "Analyze Period:", 0, 26, 52, 104, 20, 0);
            let pr = mk_ctrl(hwnd, p1, f, "COMBOBOX", "", CBS_DROPDOWNLIST as u32 | WS_TABSTOP.0, 134, 48, 150, 160, ID_NM_PIE_RANGE);
            for r in ["Today", "Last 7 Days", "All Time"] {
                let hs = HSTRING::from(r);
                SendMessageW(pr, CB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
            }
            SendMessageW(pr, CB_SETCURSEL, WPARAM(2), LPARAM(0));
            mk_ctrl(hwnd, p1, f, "BUTTON", "Refresh Chart", BS_PUSHBUTTON as u32, 298, 47, 110, 25, ID_NM_REFRESH);

            let pie_c = CreateWindowExW(Default::default(), chart_cls, w!(""), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 24, 86, 656, 452, hwnd, None, None, None).unwrap_or_default();
            SetWindowLongPtrW(pie_c, GWLP_USERDATA, ptr as isize);
            st.pie_canvas = pie_c;
            p1.push(pie_c);

            // Footer summary
            let mut dummy = Vec::new();
            mk_ctrl(hwnd, &mut dummy, f, "STATIC", "", 0, 14, 558, 676, 22, ID_NM_SUMMARY);

            refresh_nm(hwnd, st);
            show_nm_tab(hwnd, st, 0);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
            let _ = SetBkMode(hdc, TRANSPARENT);
            LRESULT(GetStockObject(WHITE_BRUSH).0 as isize)
        }
        WM_NOTIFY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NetMgrState;
            if !ptr.is_null() {
                let st = &mut *ptr;
                let nm = &*(lparam.0 as *const windows::Win32::UI::Controls::NMHDR);
                if nm.hwndFrom == st.tab_hwnd && nm.code == TCN_SELCHANGE {
                    let sel = SendMessageW(st.tab_hwnd, TCM_GETCURSEL, WPARAM(0), LPARAM(0)).0 as usize;
                    show_nm_tab(hwnd, st, sel);
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NetMgrState;
            if !ptr.is_null() {
                let st = &mut *ptr;
                match wparam.0 & 0xFFFF {
                    ID_NM_APP | ID_NM_GRAN | ID_NM_PIE_RANGE => {
                        let _ = InvalidateRect(st.bar_canvas, None, true);
                        let _ = InvalidateRect(st.pie_canvas, None, true);
                    }
                    ID_NM_REFRESH => refresh_nm(hwnd, st),
                    ID_NM_EXPORT => {
                        if let Ok(path) = st.store.borrow().export_csv() {
                            let _ = ShellExecuteW(hwnd, w!("open"), w!("explorer.exe"), &HSTRING::from(format!("/select,\"{}\"", path.display())), None, SW_SHOW);
                        }
                    }
                    ID_NM_CLEAR => {
                        st.store.borrow_mut().clear_net();
                        refresh_nm(hwnd, st);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => { let _ = DestroyWindow(hwnd); LRESULT(0) }
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NetMgrState;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = Box::from_raw(ptr);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
