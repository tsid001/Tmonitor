use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayStyle {
    Compact,
    Inline,
    Pills,
    Bars,
    Sparkline,
    VerticalBars,
    Gauges,
    Cards,
    MinimalText,
    DualRow,
}

impl DisplayStyle {
    pub fn all() -> &'static [DisplayStyle] {
        &[
            DisplayStyle::Compact,
            DisplayStyle::Inline,
            DisplayStyle::Pills,
            DisplayStyle::Bars,
            DisplayStyle::Sparkline,
            DisplayStyle::VerticalBars,
            DisplayStyle::Gauges,
            DisplayStyle::Cards,
            DisplayStyle::MinimalText,
            DisplayStyle::DualRow,
        ]
    }
    pub fn name(self) -> &'static str {
        match self {
            DisplayStyle::Compact => "Compact (2-row)",
            DisplayStyle::Inline => "Inline (1-row)",
            DisplayStyle::Pills => "Pill Badges",
            DisplayStyle::Bars => "Mini Progress Bars",
            DisplayStyle::Sparkline => "Live Sparklines",
            DisplayStyle::VerticalBars => "Vertical Progress Bars",
            DisplayStyle::Gauges => "Radial Arc Gauges",
            DisplayStyle::Cards => "Micro Accent Cards",
            DisplayStyle::MinimalText => "Minimal Typography",
            DisplayStyle::DualRow => "Ultra-Narrow Dual Row",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistogramVariant {
    FilledArea,
    LineOnly,
    MiniBars,
    DotPlot,
}

impl HistogramVariant {
    pub fn all() -> &'static [HistogramVariant] {
        &[
            HistogramVariant::FilledArea,
            HistogramVariant::LineOnly,
            HistogramVariant::MiniBars,
            HistogramVariant::DotPlot,
        ]
    }
    pub fn name(self) -> &'static str {
        match self {
            HistogramVariant::FilledArea => "Filled Area",
            HistogramVariant::LineOnly => "Line Only",
            HistogramVariant::MiniBars => "Mini Bars",
            HistogramVariant::DotPlot => "Dot Plot",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SensorGraphStyle {
    Histogram,
    VerticalBar,
    Circular,
    BottomBar,
    HorizontalBar,
    UnderlayVertical,
    UnderlayHorizontal,
}

impl SensorGraphStyle {
    pub fn all() -> &'static [SensorGraphStyle] {
        &[
            SensorGraphStyle::Histogram,
            SensorGraphStyle::VerticalBar,
            SensorGraphStyle::Circular,
            SensorGraphStyle::BottomBar,
            SensorGraphStyle::HorizontalBar,
            SensorGraphStyle::UnderlayVertical,
            SensorGraphStyle::UnderlayHorizontal,
        ]
    }
    pub fn name(self) -> &'static str {
        match self {
            SensorGraphStyle::Histogram => "Histogram",
            SensorGraphStyle::VerticalBar => "Vertical Bar",
            SensorGraphStyle::Circular => "Circular Gauge",
            SensorGraphStyle::BottomBar => "Bottom Bar",
            SensorGraphStyle::HorizontalBar => "Horizontal Bar",
            SensorGraphStyle::UnderlayVertical => "Underlay (Vert)",
            SensorGraphStyle::UnderlayHorizontal => "Underlay (Horz)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiskLayoutMode {
    Compact,
    Separate,
    Stacked,
    StackedHorizontal,
}

#[allow(dead_code)]
impl DiskLayoutMode {
    pub fn all() -> &'static [DiskLayoutMode] {
        &[
            DiskLayoutMode::Compact,
            DiskLayoutMode::Separate,
            DiskLayoutMode::Stacked,
            DiskLayoutMode::StackedHorizontal,
        ]
    }
    pub fn name(self) -> &'static str {
        match self {
            DiskLayoutMode::Compact => "Compact",
            DiskLayoutMode::Separate => "Separate",
            DiskLayoutMode::Stacked => "Stacked Vert",
            DiskLayoutMode::StackedHorizontal => "Stacked Horz",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SensorProfile {
    pub custom_label: String,
    pub custom_color: Option<u32>,
    pub show_label: bool,
    pub graph_enabled: bool,
    pub graph_style: SensorGraphStyle,
    pub hist_variant: HistogramVariant,
    pub disk_layout: DiskLayoutMode,
    pub disk_filter: String,
}

impl Default for SensorProfile {
    fn default() -> Self {
        Self {
            custom_label: String::new(),
            custom_color: None,
            show_label: true,
            graph_enabled: false,
            graph_style: SensorGraphStyle::Histogram,
            hist_variant: HistogramVariant::FilledArea,
            disk_layout: DiskLayoutMode::Compact,
            disk_filter: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockMode {
    AutoDockRight,
    AutoDockLeft,
    Floating,
    Desktop,
}

impl DockMode {
    pub fn all() -> &'static [DockMode] {
        &[
            DockMode::AutoDockRight,
            DockMode::AutoDockLeft,
            DockMode::Floating,
            DockMode::Desktop,
        ]
    }
    pub fn name(self) -> &'static str {
        match self {
            DockMode::AutoDockRight => "Taskbar Right",
            DockMode::AutoDockLeft => "Taskbar Left",
            DockMode::Floating => "Floating (Drag)",
            DockMode::Desktop => "Desktop Layer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    AutoSystem,
    Obsidian,
    Frost,
    Cyber,
    Nord,
    Monochrome,
    Catppuccin,
    TokyoNight,
    Dracula,
    Gruvbox,
    OneDark,
    RosePine,
    Kanagawa,
    Everforest,
    Solarized,
    EmeraldSlate,
    Custom,
}

impl ThemePreset {
    pub fn all() -> &'static [ThemePreset] {
        &[
            ThemePreset::AutoSystem,
            ThemePreset::Obsidian,
            ThemePreset::Frost,
            ThemePreset::Cyber,
            ThemePreset::Nord,
            ThemePreset::Monochrome,
            ThemePreset::Catppuccin,
            ThemePreset::TokyoNight,
            ThemePreset::Dracula,
            ThemePreset::Gruvbox,
            ThemePreset::OneDark,
            ThemePreset::RosePine,
            ThemePreset::Kanagawa,
            ThemePreset::Everforest,
            ThemePreset::Solarized,
            ThemePreset::EmeraldSlate,
            ThemePreset::Custom,
        ]
    }
    pub fn name(self) -> &'static str {
        match self {
            ThemePreset::AutoSystem => "Auto (Dark)",
            ThemePreset::Obsidian => "Obsidian",
            ThemePreset::Frost => "Frost",
            ThemePreset::Cyber => "Cyber Neon",
            ThemePreset::Nord => "Nord",
            ThemePreset::Monochrome => "Monochrome",
            ThemePreset::Catppuccin => "Catppuccin Mocha",
            ThemePreset::TokyoNight => "Tokyo Night",
            ThemePreset::Dracula => "Dracula",
            ThemePreset::Gruvbox => "Gruvbox Dark",
            ThemePreset::OneDark => "One Dark",
            ThemePreset::RosePine => "Rose Pine",
            ThemePreset::Kanagawa => "Kanagawa",
            ThemePreset::Everforest => "Everforest",
            ThemePreset::Solarized => "Solarized",
            ThemePreset::EmeraldSlate => "Emerald Slate",
            ThemePreset::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetUnit {
    AutoBytes,
    KiloBytes,
    MegaBytes,
    AutoBits,
}

impl NetUnit {
    pub fn all() -> &'static [NetUnit] {
        &[NetUnit::AutoBytes, NetUnit::KiloBytes, NetUnit::MegaBytes, NetUnit::AutoBits]
    }
    pub fn name(self) -> &'static str {
        match self {
            NetUnit::AutoBytes => "Auto (B/K/M/G)",
            NetUnit::KiloBytes => "KB/s",
            NetUnit::MegaBytes => "MB/s",
            NetUnit::AutoBits => "Auto (bps)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RamFormat {
    Percent,
    UsedGb,
    UsedTotal,
    FreeGb,
}

impl RamFormat {
    pub fn all() -> &'static [RamFormat] {
        &[RamFormat::Percent, RamFormat::UsedGb, RamFormat::UsedTotal, RamFormat::FreeGb]
    }
    pub fn name(self) -> &'static str {
        match self {
            RamFormat::Percent => "Percent (%)",
            RamFormat::UsedGb => "Used GB",
            RamFormat::UsedTotal => "Used / Total",
            RamFormat::FreeGb => "Free GB",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuFormat {
    Percent,
    PercentTemp,
    PercentVram,
    TempOnly,
}

impl GpuFormat {
    pub fn all() -> &'static [GpuFormat] {
        &[GpuFormat::Percent, GpuFormat::PercentTemp, GpuFormat::PercentVram, GpuFormat::TempOnly]
    }
    pub fn name(self) -> &'static str {
        match self {
            GpuFormat::Percent => "Percent (%)",
            GpuFormat::PercentTemp => "% + Temp",
            GpuFormat::PercentVram => "% + VRAM",
            GpuFormat::TempOnly => "Temp Only",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    pub background: u32,
    pub bg_alpha: u8,
    pub border: u32,
    pub border_alpha: u8,
    pub text: u32,
    pub label: u32,
    pub cpu: u32,
    pub ram: u32,
    pub gpu: u32,
    pub net_down: u32,
    pub net_up: u32,
    pub warn: u32,
    pub crit: u32,
    pub is_light: bool,
}

impl Default for Palette {
    fn default() -> Self {
        palette_for(ThemePreset::Obsidian)
    }
}

pub fn palette_for(t: ThemePreset) -> Palette {
    match t {
        ThemePreset::AutoSystem | ThemePreset::Obsidian => Palette {
            background: 0x101218, bg_alpha: 230, border: 0xFFFFFF, border_alpha: 28,
            text: 0xF4F6F9, label: 0x94A0B2, cpu: 0x60A5FA, ram: 0x34D399,
            gpu: 0xC084FC, net_down: 0x38BDF8, net_up: 0xFB923C, warn: 0xFBBF24, crit: 0xF87171,
            is_light: false,
        },
        ThemePreset::Frost => Palette {
            background: 0xF4F6FA, bg_alpha: 232, border: 0x1E293B, border_alpha: 32,
            text: 0x0F172A, label: 0x475569, cpu: 0x2563EB, ram: 0x059669,
            gpu: 0x7C3AED, net_down: 0x0284C7, net_up: 0xEA580C, warn: 0xD97706, crit: 0xDC2626,
            is_light: true,
        },
        ThemePreset::Cyber => Palette {
            background: 0x090612, bg_alpha: 236, border: 0x00F5D4, border_alpha: 90,
            text: 0xE6FFF9, label: 0x8A9BB8, cpu: 0x00F5D4, ram: 0x9B5DE5,
            gpu: 0xF15BB5, net_down: 0x00BBF9, net_up: 0xFEE440, warn: 0xFEE440, crit: 0xFF3366,
            is_light: false,
        },
        ThemePreset::Nord => Palette {
            background: 0x2E3440, bg_alpha: 235, border: 0x88C0D0, border_alpha: 55,
            text: 0xECEFF4, label: 0xA8B3C5, cpu: 0x88C0D0, ram: 0xA3BE8C,
            gpu: 0xB48EAD, net_down: 0x81A1C1, net_up: 0xD08770, warn: 0xEBCB8B, crit: 0xBF616A,
            is_light: false,
        },
        ThemePreset::Monochrome => Palette {
            background: 0x141416, bg_alpha: 230, border: 0xFFFFFF, border_alpha: 40,
            text: 0xF5F5F5, label: 0x9E9EA6, cpu: 0xE5E5EA, ram: 0xD1D1D6,
            gpu: 0xC7C7CC, net_down: 0xFFFFFF, net_up: 0xB0B0B8, warn: 0xF59E0B, crit: 0xEF4444,
            is_light: false,
        },
        ThemePreset::Catppuccin => Palette {
            background: 0x1E1E2E, bg_alpha: 235, border: 0xCBA6F7, border_alpha: 48,
            text: 0xCDD6F4, label: 0x9399B2, cpu: 0x89B4FA, ram: 0xA6E3A1,
            gpu: 0xCBA6F7, net_down: 0x89DCEB, net_up: 0xFAB387, warn: 0xF9E2AF, crit: 0xF38BA8,
            is_light: false,
        },
        ThemePreset::TokyoNight => Palette {
            background: 0x1A1B26, bg_alpha: 236, border: 0x7AA2F7, border_alpha: 52,
            text: 0xC0CAF5, label: 0x8590B3, cpu: 0x7AA2F7, ram: 0x9ECE6A,
            gpu: 0xBB9AF7, net_down: 0x7DCFFF, net_up: 0xFF9E64, warn: 0xE0AF68, crit: 0xF7768E,
            is_light: false,
        },
        ThemePreset::Dracula => Palette {
            background: 0x282A36, bg_alpha: 235, border: 0xBD93F9, border_alpha: 56,
            text: 0xF8F8F2, label: 0x9AA5CE, cpu: 0x8BE9FD, ram: 0x50FA7B,
            gpu: 0xBD93F9, net_down: 0xFF79C6, net_up: 0xFFB86C, warn: 0xF1FA8C, crit: 0xFF5555,
            is_light: false,
        },
        ThemePreset::Gruvbox => Palette {
            background: 0x282828, bg_alpha: 236, border: 0xD79921, border_alpha: 52,
            text: 0xEBDBB2, label: 0xA89984, cpu: 0x83A598, ram: 0xB8BB26,
            gpu: 0xD3869B, net_down: 0x8EC07C, net_up: 0xFE8019, warn: 0xFABD2F, crit: 0xFB4934,
            is_light: false,
        },
        ThemePreset::OneDark => Palette {
            background: 0x21252B, bg_alpha: 236, border: 0x61AFEF, border_alpha: 46,
            text: 0xE6EAF0, label: 0x8E97A8, cpu: 0x61AFEF, ram: 0x98C379,
            gpu: 0xC678DD, net_down: 0x56B6C2, net_up: 0xD19A66, warn: 0xE5C07B, crit: 0xE06C75,
            is_light: false,
        },
        ThemePreset::RosePine => Palette {
            background: 0x191724, bg_alpha: 236, border: 0xC4A7E7, border_alpha: 48,
            text: 0xE0DEF4, label: 0x908CAA, cpu: 0x9CCFD8, ram: 0x31748F,
            gpu: 0xC4A7E7, net_down: 0xEBBCBA, net_up: 0xF6C177, warn: 0xF6C177, crit: 0xEB6F92,
            is_light: false,
        },
        ThemePreset::Kanagawa => Palette {
            background: 0x1F1F28, bg_alpha: 236, border: 0x7E9CD8, border_alpha: 48,
            text: 0xDCD7BA, label: 0x9CABCA, cpu: 0x7E9CD8, ram: 0x98BB6C,
            gpu: 0x957FB8, net_down: 0x7FB4CA, net_up: 0xFFA066, warn: 0xE6C384, crit: 0xE82424,
            is_light: false,
        },
        ThemePreset::Everforest => Palette {
            background: 0x272E33, bg_alpha: 236, border: 0xA7C080, border_alpha: 48,
            text: 0xD3C6AA, label: 0x9DA9A0, cpu: 0x7FBBB3, ram: 0xA7C080,
            gpu: 0xD699B6, net_down: 0x83C092, net_up: 0xE69875, warn: 0xDBBC7F, crit: 0xE67E80,
            is_light: false,
        },
        ThemePreset::Solarized => Palette {
            background: 0x002B36, bg_alpha: 236, border: 0x268BD2, border_alpha: 56,
            text: 0xEEE8D5, label: 0x93A1A1, cpu: 0x268BD2, ram: 0x859900,
            gpu: 0x6C71C4, net_down: 0x2AA198, net_up: 0xCB4B16, warn: 0xB58900, crit: 0xDC322F,
            is_light: false,
        },
        ThemePreset::EmeraldSlate => Palette {
            background: 0x0E1A18, bg_alpha: 234, border: 0x10B981, border_alpha: 60,
            text: 0xECFDF5, label: 0x86B3A4, cpu: 0x34D399, ram: 0x2DD4BF,
            gpu: 0xA78BFA, net_down: 0x38BDF8, net_up: 0xFBBF24, warn: 0xFBBF24, crit: 0xF87171,
            is_light: false,
        },
        ThemePreset::Custom => Palette {
            background: 0x101218, bg_alpha: 230, border: 0xFFFFFF, border_alpha: 28,
            text: 0xF4F6F9, label: 0x94A0B2, cpu: 0x60A5FA, ram: 0x34D399,
            gpu: 0xC084FC, net_down: 0x38BDF8, net_up: 0xFB923C, warn: 0xFBBF24, crit: 0xF87171,
            is_light: false,
        },
    }
}

pub const SENSOR_KEYS: [(&str, &str); 15] = [
    ("cpu", "CPU"),
    ("ram", "RAM"),
    ("gpu", "GPU"),
    ("net", "Internet"),
    ("cpu_temp", "CPU Temp"),
    ("gpu_temp", "GPU Temp"),
    ("vram", "VRAM"),
    ("cpu_power", "CPU Power"),
    ("gpu_power", "GPU Power"),
    ("battery", "Battery"),
    ("disk_util", "Disk Util"),
    ("disk_space", "Disk Space"),
    ("ping", "Ping"),
    ("net_peak", "Net Peak"),
    ("fps", "FPS (Hz)"),
];

pub fn default_meter_serial() -> Vec<String> {
    SENSOR_KEYS.iter().map(|(k, _)| (*k).to_string()).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub show_cpu: bool,
    pub show_ram: bool,
    pub show_gpu: bool,
    pub show_net: bool,
    pub show_ping_bar: bool,
    pub show_cpu_temp_inline: bool,
    pub temp_fahrenheit: bool,
    pub show_cpu_temp: bool,
    pub show_gpu_temp: bool,
    pub show_vram: bool,
    pub show_cpu_power: bool,
    pub show_gpu_power: bool,
    pub show_battery: bool,
    pub battery_use_icon: bool,
    pub show_disk_util: bool,
    pub show_disk_space: bool,
    pub show_net_peak: bool,
    pub show_fps: bool,
    pub static_width: bool,
    pub sensor_profiles: HashMap<String, SensorProfile>,
    pub meter_serial: Vec<String>,
    pub dock_mode: DockMode,
    pub float_x: i32,
    pub float_y: i32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub lock_position: bool,
    pub style: DisplayStyle,
    pub theme: ThemePreset,
    pub colors: Palette,
    pub master_alpha: u8,
    pub font_size: f32,
    pub label_size: f32,
    pub font_bold: bool,
    pub corner_radius: f32,
    pub padding_x: f32,
    pub metric_gap: f32,
    pub show_separators: bool,
    pub show_accent_dots: bool,
    pub popup_match_theme: bool,
    pub show_click_count: bool,
    pub show_screen_time: bool,
    pub vbar_width: f32,
    pub graph_gap: f32,
    pub graph_width: f32,
    pub graph_fill_alpha: u8,
    pub graph_stroke_alpha: u8,
    pub graph_line_width: f32,
    pub graph_show_frame: bool,
    pub threshold_coloring: bool,
    pub warn_threshold: f32,
    pub crit_threshold: f32,
    pub refresh_ms: u64,
    pub smoothing: f32,
    pub decimals: u8,
    pub ram_format: RamFormat,
    pub gpu_format: GpuFormat,
    pub net_unit: NetUnit,
    pub ping_host: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut profiles = HashMap::new();
        let mut cpu_p = SensorProfile::default();
        cpu_p.graph_enabled = false;
        cpu_p.graph_style = SensorGraphStyle::UnderlayVertical;
        profiles.insert("cpu".into(), cpu_p);

        Self {
            show_cpu: true,
            show_ram: true,
            show_gpu: true,
            show_net: true,
            show_ping_bar: false,
            show_cpu_temp_inline: true,
            temp_fahrenheit: false,
            show_cpu_temp: false,
            show_gpu_temp: false,
            show_vram: true,
            show_cpu_power: false,
            show_gpu_power: false,
            show_battery: false,
            battery_use_icon: true,
            show_disk_util: false,
            show_disk_space: false,
            show_net_peak: false,
            show_fps: true,
            static_width: true,
            sensor_profiles: profiles,
            meter_serial: default_meter_serial(),
            dock_mode: DockMode::AutoDockRight,
            float_x: 120,
            float_y: 80,
            offset_x: 10,
            offset_y: 0,
            lock_position: false,
            style: DisplayStyle::Compact,
            theme: ThemePreset::Obsidian,
            colors: palette_for(ThemePreset::Obsidian),
            master_alpha: 255,
            font_size: 13.0,
            label_size: 9.5,
            font_bold: true,
            corner_radius: 10.0,
            padding_x: 12.0,
            metric_gap: 12.0,
            show_separators: true,
            show_accent_dots: false,
            popup_match_theme: true,
            show_click_count: true,
            show_screen_time: true,
            vbar_width: 6.0,
            graph_gap: 5.0,
            graph_width: 34.0,
            graph_fill_alpha: 55,
            graph_stroke_alpha: 220,
            graph_line_width: 1.5,
            graph_show_frame: true,
            threshold_coloring: true,
            warn_threshold: 75.0,
            crit_threshold: 90.0,
            refresh_ms: 500,
            smoothing: 0.35,
            decimals: 0,
            ram_format: RamFormat::Percent,
            gpu_format: GpuFormat::PercentTemp,
            net_unit: NetUnit::AutoBytes,
            ping_host: "1.1.1.1".into(),
        }
    }
}

impl AppConfig {
    pub fn config_dir() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("tmonitor");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".config").join("tmonitor");
        }
        PathBuf::from(".").join(".tmonitor")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn is_meter_enabled(&self, key: &str) -> bool {
        match key {
            "cpu" => self.show_cpu,
            "ram" => self.show_ram,
            "gpu" => self.show_gpu,
            "net" => self.show_net,
            "cpu_temp" => self.show_cpu_temp,
            "gpu_temp" => self.show_gpu_temp,
            "vram" => self.show_vram,
            "cpu_power" => self.show_cpu_power,
            "gpu_power" => self.show_gpu_power,
            "battery" => self.show_battery,
            "disk_util" => self.show_disk_util,
            "disk_space" => self.show_disk_space,
            "ping" => self.show_ping_bar,
            "net_peak" => self.show_net_peak,
            "fps" => self.show_fps,
            _ => false,
        }
    }

    pub fn toggle_meter(&mut self, key: &str) {
        match key {
            "cpu" => self.show_cpu = !self.show_cpu,
            "ram" => self.show_ram = !self.show_ram,
            "gpu" => self.show_gpu = !self.show_gpu,
            "net" => self.show_net = !self.show_net,
            "cpu_temp" => self.show_cpu_temp = !self.show_cpu_temp,
            "gpu_temp" => self.show_gpu_temp = !self.show_gpu_temp,
            "vram" => self.show_vram = !self.show_vram,
            "cpu_power" => self.show_cpu_power = !self.show_cpu_power,
            "gpu_power" => self.show_gpu_power = !self.show_gpu_power,
            "battery" => self.show_battery = !self.show_battery,
            "disk_util" => self.show_disk_util = !self.show_disk_util,
            "disk_space" => self.show_disk_space = !self.show_disk_space,
            "ping" => self.show_ping_bar = !self.show_ping_bar,
            "net_peak" => self.show_net_peak = !self.show_net_peak,
            "fps" => self.show_fps = !self.show_fps,
            _ => {}
        }
    }

    pub fn effective_colors(&self) -> Palette {
        if self.theme == ThemePreset::Custom {
            self.colors.clone()
        } else {
            palette_for(self.theme)
        }
    }

    pub fn sanitize(&mut self) {
        self.font_size = self.font_size.clamp(9.0, 22.0);
        self.label_size = self.label_size.clamp(7.0, 15.0);
        self.corner_radius = self.corner_radius.clamp(0.0, 22.0);
        self.padding_x = self.padding_x.clamp(4.0, 28.0);
        self.metric_gap = self.metric_gap.clamp(4.0, 32.0);
        self.master_alpha = self.master_alpha.clamp(40, 255);
        self.vbar_width = self.vbar_width.clamp(3.0, 16.0);
        self.graph_gap = self.graph_gap.clamp(1.0, 16.0);
        self.graph_width = self.graph_width.clamp(16.0, 80.0);
        self.graph_line_width = self.graph_line_width.clamp(0.8, 4.0);
        self.refresh_ms = self.refresh_ms.clamp(250, 2500);
        for (k, _) in SENSOR_KEYS {
            if !self.meter_serial.iter().any(|x| x == k) {
                self.meter_serial.push(k.to_string());
            }
        }
    }

    pub fn load() -> Self {
        let p = Self::config_path();
        if let Ok(s) = fs::read_to_string(&p) {
            if let Ok(mut c) = serde_json::from_str::<AppConfig>(&s) {
                c.sanitize();
                return c;
            }
        }
        let bak = p.with_extension("json.bak");
        if let Ok(s) = fs::read_to_string(&bak) {
            if let Ok(mut c) = serde_json::from_str::<AppConfig>(&s) {
                c.sanitize();
                return c;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let p = Self::config_path();
        let tmp = p.with_extension("json.tmp");
        let bak = p.with_extension("json.bak");
        let data = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp, data).map_err(|e| e.to_string())?;
        if p.exists() {
            let _ = fs::copy(&p, &bak);
        }
        fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        Ok(())
    }
}
