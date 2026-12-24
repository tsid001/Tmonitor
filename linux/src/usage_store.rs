use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::AppConfig;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppBytes {
    pub rx: u64,
    pub tx: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DayNetRecord {
    pub total_rx: u64,
    pub total_tx: u64,
    pub apps: HashMap<String, AppBytes>,
    pub hourly_total: HashMap<u8, AppBytes>,
    pub hourly_apps: HashMap<String, HashMap<u8, AppBytes>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageStore {
    pub net_days: HashMap<String, DayNetRecord>,
    pub clicks_days: HashMap<String, u64>,
    pub screen_secs_days: HashMap<String, u64>,
    #[serde(skip)]
    pub peak_app_bps: HashMap<String, (f64, f64)>,
    #[serde(skip)]
    pub dirty: bool,
    #[serde(skip)]
    pub last_save_epoch: u64,
}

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
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

fn month_short(m: u32) -> &'static str {
    match m {
        1 => "Jan", 2 => "Feb", 3 => "Mar", 4 => "Apr",
        5 => "May", 6 => "Jun", 7 => "Jul", 8 => "Aug",
        9 => "Sep", 10 => "Oct", 11 => "Nov", _ => "Dec",
    }
}

pub fn now_epoch() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn today_ymd_hour() -> (i32, u32, u32, u8) {
    let secs = now_epoch() as i64;
    let days = secs.div_euclid(86400);
    let sod = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let h = (sod / 3600) as u8;
    (y, m, d, h)
}

pub fn today_key() -> String {
    let (y, m, d, _) = today_ymd_hour();
    format!("{:04}-{:02}-{:02}", y, m, d)
}

pub fn format_compact_bytes(b: u64) -> String {
    let f = b as f64;
    if f >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1}G", f / (1024.0 * 1024.0 * 1024.0))
    } else if f >= 1024.0 * 1024.0 {
        format!("{:.1}M", f / (1024.0 * 1024.0))
    } else if f >= 1024.0 {
        format!("{:.0}K", f / 1024.0)
    } else {
        format!("{}B", b)
    }
}

pub fn format_bytes_total(b: u64) -> String {
    let f = b as f64;
    if f >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", f / (1024.0 * 1024.0 * 1024.0))
    } else if f >= 1024.0 * 1024.0 {
        format!("{:.1} MB", f / (1024.0 * 1024.0))
    } else if f >= 1024.0 {
        format!("{:.0} KB", f / 1024.0)
    } else {
        format!("{} B", b)
    }
}

impl UsageStore {
    fn path() -> PathBuf {
        AppConfig::config_dir().join("usage_history.json")
    }

    pub fn load() -> Self {
        if let Ok(s) = fs::read_to_string(Self::path()) {
            if let Ok(store) = serde_json::from_str::<UsageStore>(&s) {
                return store;
            }
        }
        Self::default()
    }

    pub fn save(&mut self) {
        let dir = AppConfig::config_dir();
        let _ = fs::create_dir_all(&dir);
        let p = Self::path();
        let tmp = p.with_extension("json.tmp");
        if let Ok(data) = serde_json::to_string_pretty(self) {
            if fs::write(&tmp, data).is_ok() {
                let _ = fs::rename(&tmp, &p);
                self.dirty = false;
                self.last_save_epoch = now_epoch();
            }
        }
    }

    pub fn maybe_save(&mut self) {
        if self.dirty && now_epoch().saturating_sub(self.last_save_epoch) >= 15 {
            self.save();
        }
    }

    pub fn record_click(&mut self) {
        *self.clicks_days.entry(today_key()).or_insert(0) += 1;
        self.dirty = true;
    }

    pub fn today_clicks(&self) -> u64 {
        self.clicks_days.get(&today_key()).copied().unwrap_or(0)
    }

    pub fn record_screen_secs(&mut self, secs: u64) {
        if secs > 0 {
            *self.screen_secs_days.entry(today_key()).or_insert(0) += secs;
            self.dirty = true;
        }
    }

    pub fn today_screen_secs(&self) -> u64 {
        self.screen_secs_days.get(&today_key()).copied().unwrap_or(0)
    }

    pub fn record_net_delta(&mut self, rx: u64, tx: u64, dt_secs: f64, active_apps: &[(String, u32)]) {
        if rx == 0 && tx == 0 {
            return;
        }
        let (y, m, d, hour) = today_ymd_hour();
        let day_key = format!("{:04}-{:02}-{:02}", y, m, d);
        let rec = self.net_days.entry(day_key).or_default();
        rec.total_rx = rec.total_rx.saturating_add(rx);
        rec.total_tx = rec.total_tx.saturating_add(tx);
        let hr = rec.hourly_total.entry(hour).or_default();
        hr.rx = hr.rx.saturating_add(rx);
        hr.tx = hr.tx.saturating_add(tx);

        let total_w: u32 = active_apps.iter().map(|(_, w)| *w).sum();
        if total_w > 0 {
            let dt = dt_secs.max(0.1);
            for (app, w) in active_apps {
                let share = *w as f64 / total_w as f64;
                let arx = (rx as f64 * share) as u64;
                let atx = (tx as f64 * share) as u64;
                let ae = rec.apps.entry(app.clone()).or_default();
                ae.rx = ae.rx.saturating_add(arx);
                ae.tx = ae.tx.saturating_add(atx);
                let ah = rec.hourly_apps.entry(app.clone()).or_default().entry(hour).or_default();
                ah.rx = ah.rx.saturating_add(arx);
                ah.tx = ah.tx.saturating_add(atx);
                let pk = self.peak_app_bps.entry(app.clone()).or_insert((0.0, 0.0));
                pk.0 = pk.0.max(arx as f64 / dt);
                pk.1 = pk.1.max(atx as f64 / dt);
            }
        }
        self.dirty = true;
    }

    pub fn clear_all(&mut self) {
        self.net_days.clear();
        self.peak_app_bps.clear();
        self.dirty = true;
        self.save();
    }

    pub fn all_recorded_apps(&self) -> Vec<String> {
        let mut totals: HashMap<String, u64> = HashMap::new();
        for rec in self.net_days.values() {
            for (a, b) in &rec.apps {
                *totals.entry(a.clone()).or_insert(0) += b.rx + b.tx;
            }
        }
        let mut v: Vec<(String, u64)> = totals.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.into_iter().map(|(k, _)| k).collect()
    }

    pub fn aggregate_series(&self, app_filter: Option<&str>, gran: usize) -> Vec<(String, u64, u64)> {
        let (y, m, d, _hr) = today_ymd_hour();
        let today_days = days_from_civil(y, m, d);
        match gran {
            // Day -> Hourly (00..23)
            0 => {
                let day_key = format!("{:04}-{:02}-{:02}", y, m, d);
                let rec = self.net_days.get(&day_key);
                let mut out = Vec::with_capacity(24);
                for h in 0..24u8 {
                    let (rx, tx) = match (rec, app_filter) {
                        (Some(r), Some(app)) => r
                            .hourly_apps
                            .get(app)
                            .and_then(|mp| mp.get(&h))
                            .map(|b| (b.rx, b.tx))
                            .unwrap_or((0, 0)),
                        (Some(r), None) => r.hourly_total.get(&h).map(|b| (b.rx, b.tx)).unwrap_or((0, 0)),
                        _ => (0, 0),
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
                let mut months_map: BTreeMap<String, (u64, u64)> = BTreeMap::new();
                for date in self.net_days.keys() {
                    let ym = date.get(0..7).unwrap_or(date).to_string();
                    let (rx, tx) = self.day_bytes(date, app_filter);
                    let e = months_map.entry(ym).or_insert((0, 0));
                    e.0 = e.0.saturating_add(rx);
                    e.1 = e.1.saturating_add(tx);
                }
                let mut cur_y = y;
                let mut cur_m = m as i32;
                let mut keys = Vec::with_capacity(12);
                for _ in 0..12 {
                    keys.push((cur_y, cur_m as u32));
                    cur_m -= 1;
                    if cur_m == 0 {
                        cur_m = 12;
                        cur_y -= 1;
                    }
                }
                keys.reverse();
                keys.into_iter()
                    .map(|(ky, km)| {
                        let ym = format!("{:04}-{:02}", ky, km);
                        let (rx, tx) = months_map.get(&ym).copied().unwrap_or((0, 0));
                        (month_short(km).to_string(), rx, tx)
                    })
                    .collect()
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
        let mut v: Vec<(String, u64, u64)> = self.net_days.iter().map(|(d, r)| (d.clone(), r.total_rx, r.total_tx)).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v
    }

    pub fn weekly_totals(&self) -> Vec<(String, u64, u64)> {
        let mut map: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        for (date, rec) in &self.net_days {
            if let (Some(ys), Some(ms), Some(ds)) = (date.get(0..4), date.get(5..7), date.get(8..10)) {
                if let (Ok(y), Ok(m), Ok(d)) = (ys.parse::<i32>(), ms.parse::<u32>(), ds.parse::<u32>()) {
                    let days = days_from_civil(y, m, d);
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

    pub fn pie_breakdown(&self, range: usize) -> Vec<(String, u64)> {
        let today = today_key();
        let mut dates: Vec<&String> = self.net_days.keys().collect();
        dates.sort();
        dates.reverse();
        let filtered: Vec<&String> = match range {
            0 => dates.into_iter().filter(|d| **d == today).collect(),
            1 => dates.into_iter().take(7).collect(),
            _ => dates,
        };
        let mut agg: HashMap<String, u64> = HashMap::new();
        for d in filtered {
            if let Some(rec) = self.net_days.get(d) {
                for (a, ab) in &rec.apps {
                    *agg.entry(a.clone()).or_insert(0) += ab.rx + ab.tx;
                }
            }
        }
        let mut v: Vec<(String, u64)> = agg.into_iter().filter(|(_, b)| *b > 0).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v
    }

    pub fn export_csv(&self) -> Result<PathBuf, String> {
        let out = AppConfig::config_dir().join("network_usage_export.csv");
        let _ = fs::create_dir_all(AppConfig::config_dir());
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

    pub fn totals_sum(&self) -> (u64, u64) {
        self.net_days.values().fold((0u64, 0u64), |acc, r| (acc.0 + r.total_rx, acc.1 + r.total_tx))
    }

    pub fn cumulative_apps(&self) -> Vec<(String, u64, u64)> {
        let mut map: HashMap<String, (u64, u64)> = HashMap::new();
        for rec in self.net_days.values() {
            for (a, b) in &rec.apps {
                let e = map.entry(a.clone()).or_insert((0, 0));
                e.0 += b.rx;
                e.1 += b.tx;
            }
        }
        let mut v: Vec<(String, u64, u64)> = map.into_iter().map(|(k, (r, t))| (k, r, t)).collect();
        v.sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)));
        v
    }
}
