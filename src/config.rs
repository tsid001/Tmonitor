use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_VALUE_TYPE,
};
use windows::core::w;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MetricKind {
    Cpu,
    Ram,
    Gpu,
    Net,
}

impl MetricKind {
    pub fn display_name(self) -> &'static str {
        match self {
            MetricKind::Cpu => "CPU",
            MetricKind::Ram => "RAM",
            MetricKind::Gpu => "GPU",
            MetricKind::Net => "Internet",
        }
    }
}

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
            SensorGraphStyle::Histogram => "Histogram (Sparkline)",
            SensorGraphStyle::VerticalBar => "Vertical Bar",
            SensorGraphStyle::Circular => "Circular Gauge",
            SensorGraphStyle::BottomBar => "Bottom Progress Bar",
            SensorGraphStyle::HorizontalBar => "Horizontal Bar",
            SensorGraphStyle::UnderlayVertical => "Underlay Bar (Vertical)",
            SensorGraphStyle::UnderlayHorizontal => "Underlay Bar (Horizontal)",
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
            DiskLayoutMode::Compact => "Compact (All-in-One)",
            DiskLayoutMode::Separate => "Separate Per-Drive",
            DiskLayoutMode::Stacked => "Stacked Vertical Bars",
            DiskLayoutMode::StackedHorizontal => "Stacked Horizontal Bars",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SensorProfile {
    pub custom_label: String,       // empty = use default
    pub custom_color: Option<u32>,  // None = use theme color
    pub show_label: bool,
    pub show_text: bool,
    pub graph_enabled: bool,
    pub graph_style: SensorGraphStyle,
    pub hist_variant: HistogramVariant,
    pub disk_layout: DiskLayoutMode,
    pub disk_filter: String,        // e.g. "C:,D:" (empty = all drives)
}

impl Default for SensorProfile {
    fn default() -> Self {
        Self {
            custom_label: String::new(),
            custom_color: None,
            show_label: true,
            show_text: true,
            graph_enabled: false,
            graph_style: SensorGraphStyle::Histogram,
            hist_variant: HistogramVariant::FilledArea,
            disk_layout: DiskLayoutMode::Compact,
            disk_filter: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MiniGraphMode {
    Overlay,
    SideStrip,
    BottomBand,
}

impl MiniGraphMode {
    pub fn all() -> &'static [MiniGraphMode] {
        &[
            MiniGraphMode::Overlay,
            MiniGraphMode::SideStrip,
            MiniGraphMode::BottomBand,
        ]
    }
    pub fn name(self) -> &'static str {
        match self {
            MiniGraphMode::Overlay => "Behind Values (Overlay)",
            MiniGraphMode::SideStrip => "Beside Values (Dedicated)",
            MiniGraphMode::BottomBand => "Bottom Edge Strip",
        }
    }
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
pub enum DockMode {
    AutoDockRight,
    AutoDockLeft,
    Floating,
    Desktop,
}

impl DockMode {
    pub fn name(self) -> &'static str {
        match self {
            DockMode::AutoDockRight => "Taskbar Right (near Tray)",
            DockMode::AutoDockLeft => "Taskbar Left",
            DockMode::Floating => "Free Floating (Draggable)",
            DockMode::Desktop => "Desktop (Behind Windows)",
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
    Transparent,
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
            ThemePreset::AutoSystem => "Auto (System)",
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
            ThemePreset::Transparent => "Transparent",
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
    pub fn name(self) -> &'static str {
        match self {
            NetUnit::AutoBytes => "Auto (B/K/M/G B/s)",
            NetUnit::KiloBytes => "KB/s",
            NetUnit::MegaBytes => "MB/s",
            NetUnit::AutoBits => "Auto (Kbps/Mbps/Gbps)",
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
    pub fn name(self) -> &'static str {
        match self {
            RamFormat::Percent => "Percentage (45%)",
            RamFormat::UsedGb => "Used (7.2G)",
            RamFormat::UsedTotal => "Used/Total (7.2/16G)",
            RamFormat::FreeGb => "Free (8.2G)",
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
    pub fn name(self) -> &'static str {
        match self {
            GpuFormat::Percent => "Usage %",
            GpuFormat::PercentTemp => "Usage % + Temp",
            GpuFormat::PercentVram => "Usage % + VRAM",
            GpuFormat::TempOnly => "Temperature Only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClickAction {
    Popup,
    TaskManager,
    Settings,
    ResetNet,
    None,
}

impl ClickAction {
    pub fn name(self) -> &'static str {
        match self {
            ClickAction::Popup => "Open Live Dashboard",
            ClickAction::TaskManager => "Open Task Manager",
            ClickAction::Settings => "Open Settings",
            ClickAction::ResetNet => "Reset Net Counters",
            ClickAction::None => "Nothing",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeColors {
    pub background: u32, // 0xRRGGBB
    pub bg_alpha: u8,
    pub border: u32,
    pub border_alpha: u8,
    pub text: u32,
    pub label: u32,
    pub separator: u32,
    pub cpu: u32,
    pub ram: u32,
    pub gpu: u32,
    pub net_down: u32,
    pub net_up: u32,
    pub warn: u32,
    pub crit: u32,
}

impl Default for ThemeColors {
    fn default() -> Self {
        Self::obsidian()
    }
}

impl ThemeColors {
    pub fn obsidian() -> Self {
        Self {
            background: 0x16181D,
            bg_alpha: 215,
            border: 0xFFFFFF,
            border_alpha: 28,
            text: 0xF3F5F9,
            label: 0x9AA3B2,
            separator: 0xFFFFFF,
            cpu: 0x60A5FA,
            ram: 0x34D399,
            gpu: 0xC084FC,
            net_down: 0x38BDF8,
            net_up: 0xFB923C,
            warn: 0xFBBF24,
            crit: 0xF87171,
        }
    }
    pub fn frost() -> Self {
        Self {
            background: 0xF4F6FA,
            bg_alpha: 225,
            border: 0x0F172A,
            border_alpha: 26,
            text: 0x111827,
            label: 0x5B6474,
            separator: 0x0F172A,
            cpu: 0x2563EB,
            ram: 0x059669,
            gpu: 0x7C3AED,
            net_down: 0x0284C7,
            net_up: 0xEA580C,
            warn: 0xD97706,
            crit: 0xDC2626,
        }
    }
    pub fn cyber() -> Self {
        Self {
            background: 0x0A0E14,
            bg_alpha: 230,
            border: 0x00F5D4,
            border_alpha: 70,
            text: 0xE6F7FF,
            label: 0x7FA3B8,
            separator: 0x00F5D4,
            cpu: 0x00F5D4,
            ram: 0x39FF14,
            gpu: 0xF15BB5,
            net_down: 0x00BBF9,
            net_up: 0xFEE440,
            warn: 0xFF9F1C,
            crit: 0xFF3366,
        }
    }
    pub fn nord() -> Self {
        Self {
            background: 0x2E3440,
            bg_alpha: 225,
            border: 0x88C0D0,
            border_alpha: 45,
            text: 0xECEFF4,
            label: 0x9CA7BA,
            separator: 0x4C566A,
            cpu: 0x88C0D0,
            ram: 0xA3BE8C,
            gpu: 0xB48EAD,
            net_down: 0x81A1C1,
            net_up: 0xEBCB8B,
            warn: 0xD08770,
            crit: 0xBF616A,
        }
    }
    pub fn solarized() -> Self {
        Self {
            background: 0x002B36,
            bg_alpha: 228,
            border: 0x586E75,
            border_alpha: 65,
            text: 0xEEE8D5,
            label: 0x839496,
            separator: 0x586E75,
            cpu: 0x268BD2,
            ram: 0x859900,
            gpu: 0x6C71C4,
            net_down: 0x2AA198,
            net_up: 0xCB4B16,
            warn: 0xB58900,
            crit: 0xDC322F,
        }
    }
    pub fn monochrome(dark: bool) -> Self {
        if dark {
            Self {
                background: 0x101012,
                bg_alpha: 205,
                border: 0xFFFFFF,
                border_alpha: 24,
                text: 0xFFFFFF,
                label: 0x8E8E93,
                separator: 0xFFFFFF,
                cpu: 0xE5E7EB,
                ram: 0xD1D5DB,
                gpu: 0xF3F4F6,
                net_down: 0xE5E7EB,
                net_up: 0xA1A1AA,
                warn: 0xFBBF24,
                crit: 0xF87171,
            }
        } else {
            Self {
                background: 0xFFFFFF,
                bg_alpha: 215,
                border: 0x000000,
                border_alpha: 22,
                text: 0x111111,
                label: 0x6B7280,
                separator: 0x000000,
                cpu: 0x111827,
                ram: 0x374151,
                gpu: 0x1F2937,
                net_down: 0x111827,
                net_up: 0x4B5563,
                warn: 0xD97706,
                crit: 0xDC2626,
            }
        }
    }
    pub fn transparent(dark: bool) -> Self {
        let mut c = if dark { Self::obsidian() } else { Self::frost() };
        c.bg_alpha = 0;
        c.border_alpha = 0;
        c
    }
    pub fn catppuccin() -> Self {
        Self { background: 0x1E1E2E, bg_alpha: 230, border: 0xCBA6F7, border_alpha: 42, text: 0xCDD6F4, label: 0x9399B2, separator: 0x585B70, cpu: 0x89B4FA, ram: 0xA6E3A1, gpu: 0xCBA6F7, net_down: 0x89DCEB, net_up: 0xFAB387, warn: 0xF9E2AF, crit: 0xF38BA8 }
    }
    pub fn tokyo_night() -> Self {
        Self { background: 0x1A1B26, bg_alpha: 232, border: 0x7AA2F7, border_alpha: 40, text: 0xC0CAF5, label: 0x7982A9, separator: 0x414868, cpu: 0x7AA2F7, ram: 0x9ECE6A, gpu: 0xBB9AF7, net_down: 0x7DCFFF, net_up: 0xFF9E64, warn: 0xE0AF68, crit: 0xF7768E }
    }
    pub fn dracula() -> Self {
        Self { background: 0x282A36, bg_alpha: 230, border: 0xBD93F9, border_alpha: 45, text: 0xF8F8F2, label: 0x8B94B3, separator: 0x44475A, cpu: 0x8BE9FD, ram: 0x50FA7B, gpu: 0xBD93F9, net_down: 0xFF79C6, net_up: 0xFFB86C, warn: 0xF1FA8C, crit: 0xFF5555 }
    }
    pub fn gruvbox() -> Self {
        Self { background: 0x282828, bg_alpha: 232, border: 0xD79921, border_alpha: 42, text: 0xEBDBB2, label: 0xA89984, separator: 0x504945, cpu: 0x83A598, ram: 0xB8BB26, gpu: 0xD3869B, net_down: 0x8EC07C, net_up: 0xFE8019, warn: 0xFABD2F, crit: 0xFB4934 }
    }
    pub fn one_dark() -> Self {
        Self { background: 0x21252B, bg_alpha: 230, border: 0x61AFEF, border_alpha: 36, text: 0xABB2BF, label: 0x7F848E, separator: 0x3E4451, cpu: 0x61AFEF, ram: 0x98C379, gpu: 0xC678DD, net_down: 0x56B6C2, net_up: 0xD19A66, warn: 0xE5C07B, crit: 0xE06C75 }
    }
    pub fn rose_pine() -> Self {
        Self { background: 0x191724, bg_alpha: 230, border: 0xEBBCBA, border_alpha: 38, text: 0xE0DEF4, label: 0x908CAA, separator: 0x403D52, cpu: 0x9CCFD8, ram: 0x31748F, gpu: 0xC4A7E7, net_down: 0xEBBCBA, net_up: 0xF6C177, warn: 0xF6C177, crit: 0xEB6F92 }
    }
    pub fn kanagawa() -> Self {
        Self { background: 0x1F1F28, bg_alpha: 232, border: 0x7E9CD8, border_alpha: 38, text: 0xDCD7BA, label: 0x9893A5, separator: 0x54546D, cpu: 0x7E9CD8, ram: 0x98BB6C, gpu: 0x957FB8, net_down: 0x7FB4CA, net_up: 0xFFA066, warn: 0xE6C384, crit: 0xE46876 }
    }
    pub fn everforest() -> Self {
        Self { background: 0x2B3339, bg_alpha: 230, border: 0xA7C080, border_alpha: 42, text: 0xD3C6AA, label: 0x859289, separator: 0x475258, cpu: 0x7FBBB3, ram: 0xA7C080, gpu: 0xD699B6, net_down: 0x83C092, net_up: 0xE69875, warn: 0xDBBC7F, crit: 0xE67E80 }
    }
    pub fn emerald_slate() -> Self {
        Self { background: 0x0F171A, bg_alpha: 228, border: 0x10B981, border_alpha: 48, text: 0xECFDF5, label: 0x6EE7B7, separator: 0x1F3A3D, cpu: 0x34D399, ram: 0x10B981, gpu: 0xA78BFA, net_down: 0x2DD4BF, net_up: 0xFBBF24, warn: 0xF59E0B, crit: 0xEF4444 }
    }
}

pub fn is_system_dark_mode() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let mut val: u32 = 1;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut ty = REG_VALUE_TYPE::default();
            let ok = RegQueryValueExW(
                hkey,
                w!("SystemUsesLightTheme"),
                None,
                Some(&mut ty),
                Some(&mut val as *mut u32 as *mut u8),
                Some(&mut size),
            )
            .is_ok();
            let _ = RegCloseKey(hkey);
            if ok {
                return val == 0;
            }
        }
    }
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    // Metrics visibility & order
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
    pub disk_util_compact: bool,
    pub show_disk_space: bool,
    pub disk_space_compact: bool,
    pub show_net_peak: bool,
    pub show_fps: bool,
    pub static_width: bool,
    pub sensor_profiles: HashMap<String, SensorProfile>,
    pub meter_serial: Vec<String>,
    pub metric_order: Vec<MetricKind>,

    // Labels
    pub label_cpu: String,
    pub label_ram: String,
    pub label_gpu: String,
    pub label_down: String,
    pub label_up: String,

    // Style & Theme
    pub style: DisplayStyle,
    pub theme: ThemePreset,
    pub colors: ThemeColors,
    pub master_alpha: u8,
    pub font_family: String,
    pub font_size: f32,
    pub label_size: f32,
    pub font_bold: bool,
    pub corner_radius: f32,
    pub padding_x: f32,
    pub metric_gap: f32,
    pub show_separators: bool,
    pub show_accent_dots: bool,
    pub show_mini_graph: bool,
    pub mini_graph_mode: MiniGraphMode,
    pub graph_cpu: bool,
    pub graph_ram: bool,
    pub graph_gpu: bool,
    pub mini_graph_net: bool,
    pub graph_width: f32,
    pub graph_gap: f32,
    pub graph_line_width: f32,
    pub graph_fill_alpha: u8,
    pub graph_stroke_alpha: u8,
    pub graph_bg_alpha: u8,
    pub graph_show_frame: bool,
    pub graph_net_auto_scale: bool,
    pub graph_net_max_mbps: f32,
    pub graph_history_len: usize,
    pub graph_extra: bool,
    pub vbar_width: f32,
    pub vbar_gap: f32,
    pub vbar_rounded: bool,
    pub vbar_show_track: bool,
    pub vbar_show_values: bool,
    pub popup_match_theme: bool,
    pub show_click_count: bool,
    pub show_screen_time: bool,
    pub threshold_coloring: bool,
    pub warn_threshold: f32,
    pub crit_threshold: f32,

    // Layout & Docking
    pub dock_mode: DockMode,
    pub offset_x: i32,
    pub offset_y: i32,
    pub floating_x: i32,
    pub floating_y: i32,
    pub custom_height: i32, // 0 = auto fit taskbar
    pub lock_position: bool,
    pub click_through: bool,
    pub hide_fullscreen: bool,
    pub keep_topmost: bool,
    pub excluded_apps: Vec<String>,

    // Telemetry options
    pub refresh_ms: u32,
    pub smoothing: f32, // 0.0 (instant) .. 0.8 (very smooth)
    pub net_unit: NetUnit,
    pub net_adapter: String, // "" = Auto all active physical
    pub ram_format: RamFormat,
    pub gpu_format: GpuFormat,
    pub gpu_adapter_index: i32, // -1 = auto prefer discrete
    pub decimals: u8,           // 0 or 1
    pub ping_host: String,
    pub enable_ping: bool,

    // Interaction & System
    pub left_click: ClickAction,
    pub double_click: ClickAction,
    pub start_with_windows: bool,
    pub show_tray_icon: bool,
    pub pause_on_battery_saver: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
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
            show_vram: false,
            show_cpu_power: false,
            show_gpu_power: false,
            show_battery: false,
            battery_use_icon: true,
            show_disk_util: false,
            disk_util_compact: true,
            show_disk_space: false,
            disk_space_compact: true,
            show_net_peak: false,
            show_fps: false,
            static_width: true,
            sensor_profiles: HashMap::new(),
            meter_serial: default_meter_serial(),
            metric_order: vec![
                MetricKind::Cpu,
                MetricKind::Ram,
                MetricKind::Gpu,
                MetricKind::Net,
            ],
            label_cpu: "CPU".into(),
            label_ram: "RAM".into(),
            label_gpu: "GPU".into(),
            label_down: "↓".into(),
            label_up: "↑".into(),

            style: DisplayStyle::Compact,
            theme: ThemePreset::AutoSystem,
            colors: ThemeColors::obsidian(),
            master_alpha: 255,
            font_family: "Segoe UI Variable Text".into(),
            font_size: 11.5,
            label_size: 9.0,
            font_bold: false,
            corner_radius: 7.0,
            padding_x: 10.0,
            metric_gap: 12.0,
            show_separators: true,
            show_accent_dots: true,
            show_mini_graph: false,
            mini_graph_mode: MiniGraphMode::SideStrip,
            graph_cpu: true,
            graph_ram: true,
            graph_gpu: true,
            mini_graph_net: true,
            graph_width: 34.0,
            graph_gap: 2.0,
            graph_line_width: 1.2,
            graph_fill_alpha: 60,
            graph_stroke_alpha: 230,
            graph_bg_alpha: 20,
            graph_show_frame: true,
            graph_net_auto_scale: true,
            graph_net_max_mbps: 100.0,
            graph_history_len: 60,
            graph_extra: true,
            vbar_width: 5.0,
            vbar_gap: 2.0,
            vbar_rounded: true,
            vbar_show_track: true,
            vbar_show_values: true,
            popup_match_theme: true,
            show_click_count: true,
            show_screen_time: true,
            threshold_coloring: true,
            warn_threshold: 75.0,
            crit_threshold: 90.0,

            dock_mode: DockMode::AutoDockRight,
            offset_x: 6,
            offset_y: 0,
            floating_x: 100,
            floating_y: 100,
            custom_height: 0,
            lock_position: false,
            click_through: false,
            hide_fullscreen: true,
            keep_topmost: true,
            excluded_apps: Vec::new(),

            refresh_ms: 1000,
            smoothing: 0.25,
            net_unit: NetUnit::AutoBytes,
            net_adapter: String::new(),
            ram_format: RamFormat::Percent,
            gpu_format: GpuFormat::PercentTemp,
            gpu_adapter_index: -1,
            decimals: 0,
            ping_host: "1.1.1.1".into(),
            enable_ping: true,

            left_click: ClickAction::Popup,
            double_click: ClickAction::TaskManager,
            start_with_windows: false,
            show_tray_icon: true,
            pause_on_battery_saver: false,
        }
    }
}

impl AppConfig {
    pub fn effective_colors(&self) -> ThemeColors {
        let dark = is_system_dark_mode();
        match self.theme {
            ThemePreset::AutoSystem => {
                if dark {
                    ThemeColors::obsidian()
                } else {
                    ThemeColors::frost()
                }
            }
            ThemePreset::Obsidian => ThemeColors::obsidian(),
            ThemePreset::Frost => ThemeColors::frost(),
            ThemePreset::Cyber => ThemeColors::cyber(),
            ThemePreset::Nord => ThemeColors::nord(),
            ThemePreset::Solarized => ThemeColors::solarized(),
            ThemePreset::Monochrome => ThemeColors::monochrome(dark),
            ThemePreset::Catppuccin => ThemeColors::catppuccin(),
            ThemePreset::TokyoNight => ThemeColors::tokyo_night(),
            ThemePreset::Dracula => ThemeColors::dracula(),
            ThemePreset::Gruvbox => ThemeColors::gruvbox(),
            ThemePreset::OneDark => ThemeColors::one_dark(),
            ThemePreset::RosePine => ThemeColors::rose_pine(),
            ThemePreset::Kanagawa => ThemeColors::kanagawa(),
            ThemePreset::Everforest => ThemeColors::everforest(),
            ThemePreset::EmeraldSlate => ThemeColors::emerald_slate(),
            ThemePreset::Transparent => ThemeColors::transparent(dark),
            ThemePreset::Custom => self.colors.clone(),
        }
    }

    pub fn is_effective_dark(&self) -> bool {
        let c = self.effective_colors();
        if c.bg_alpha == 0 {
            return is_system_dark_mode();
        }
        let r = ((c.background >> 16) & 0xFF) as f32;
        let g = ((c.background >> 8) & 0xFF) as f32;
        let b = (c.background & 0xFF) as f32;
        (0.299 * r + 0.587 * g + 0.114 * b) < 128.0
    }

    pub fn sanitize(&mut self) {
        self.enable_ping = self.show_ping_bar;
        self.master_alpha = self.master_alpha.clamp(25, 255);
        self.font_size = self.font_size.clamp(8.5, 18.0);
        self.label_size = self.label_size.clamp(7.0, 14.0);
        self.corner_radius = self.corner_radius.clamp(0.0, 20.0);
        self.padding_x = self.padding_x.clamp(2.0, 24.0);
        self.metric_gap = self.metric_gap.clamp(2.0, 32.0);
        self.graph_width = self.graph_width.clamp(16.0, 80.0);
        self.graph_gap = self.graph_gap.clamp(0.0, 16.0);
        self.graph_line_width = self.graph_line_width.clamp(0.5, 3.0);
        self.graph_net_max_mbps = self.graph_net_max_mbps.clamp(1.0, 10_000.0);
        self.graph_history_len = self.graph_history_len.clamp(20, 120);
        self.vbar_width = self.vbar_width.clamp(2.0, 14.0);
        self.vbar_gap = self.vbar_gap.clamp(0.0, 8.0);
        self.refresh_ms = self.refresh_ms.clamp(250, 5000);
        self.smoothing = self.smoothing.clamp(0.0, 0.85);
        self.warn_threshold = self.warn_threshold.clamp(20.0, 95.0);
        self.crit_threshold = self.crit_threshold.clamp(self.warn_threshold, 100.0);
        self.decimals = self.decimals.min(1);
        if self.metric_order.len() != 4 {
            self.metric_order = vec![
                MetricKind::Cpu,
                MetricKind::Ram,
                MetricKind::Gpu,
                MetricKind::Net,
            ];
        }
        // Ensure meter_serial always contains every known meter key once
        for k in default_meter_serial() {
            if !self.meter_serial.contains(&k) {
                self.meter_serial.push(k);
            }
        }
        if !self.show_cpu && !self.show_ram && !self.show_gpu && !self.show_net {
            self.show_cpu = true;
        }
    }

    pub fn config_dir() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("Tmonitor")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn backup_path() -> PathBuf {
        Self::config_dir().join("config.json.bak")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&text) {
                cfg.sanitize();
                return cfg;
            }
        }
        // Fallback to backup file if main was corrupted
        let bak = Self::backup_path();
        if let Ok(text) = fs::read_to_string(&bak) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&text) {
                cfg.sanitize();
                let _ = cfg.save();
                return cfg;
            }
        }
        let cfg = Self::default();
        let _ = cfg.save();
        cfg
    }

    /// Atomic save: write temp file -> backup existing -> rename temp over target
    pub fn save(&self) -> Result<(), String> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("create_dir failed: {e}"))?;
        let path = Self::config_path();
        let bak = Self::backup_path();
        let tmp = dir.join("config.json.tmp");
        let json = serde_json::to_string_pretty(self).map_err(|e| format!("serialize: {e}"))?;
        fs::write(&tmp, &json).map_err(|e| format!("write tmp: {e}"))?;
        if path.exists() {
            let _ = fs::copy(&path, &bak);
        }
        // On Windows rename fails if destination exists, so remove target first (or overwrite via replace).
        let _ = fs::remove_file(&path);
        fs::rename(&tmp, &path).map_err(|e| format!("rename: {e}"))?;
        Ok(())
    }

    pub fn export_to(&self, path: &std::path::Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn import_from(path: &std::path::Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut cfg: AppConfig = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        cfg.sanitize();
        Ok(cfg)
    }

    pub fn presets_dir() -> PathBuf {
        Self::config_dir().join("presets")
    }

    pub fn list_presets() -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(Self::presets_dir()) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        out.push(stem.to_string());
                    }
                }
            }
        }
        out.sort();
        out
    }

    pub fn save_preset(&self, name: &str) -> Result<(), String> {
        let clean: String = name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
            .collect();
        let clean = clean.trim();
        if clean.is_empty() {
            return Err("Invalid preset name".into());
        }
        let dir = Self::presets_dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        self.export_to(&dir.join(format!("{clean}.json")))
    }

    pub fn load_preset(name: &str) -> Result<Self, String> {
        Self::import_from(&Self::presets_dir().join(format!("{name}.json")))
    }

    pub fn delete_preset(name: &str) {
        let _ = fs::remove_file(Self::presets_dir().join(format!("{name}.json")));
    }
}

pub fn default_meter_serial() -> Vec<String> {
    vec![
        "cpu", "ram", "gpu", "net", "cpu_temp", "gpu_temp", "vram", "cpu_power", "gpu_power",
        "battery", "disk_util", "disk_space", "ping", "net_peak", "fps",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}
