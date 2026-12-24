# Tmonitor

A minimal, native **Rust + Win32 + Direct2D** system monitor for the Windows 10/11 taskbar and desktop.

- **Download:** [tmonitor.exe](docs/downloads/tmonitor.exe) (861 KB, portable) · [Website](https://tsid001.github.io/Tmonitor/)
- **Storage:** `%APPDATA%\Tmonitor\` (atomic JSON with automatic `.bak` recovery)
- **Requirements:** Windows 10/11 · Standard user privileges · Zero dependencies

![Tmonitor on the Windows 11 taskbar](docs/screenshots/taskbar.png)

## Features

- **15 Sensors** — CPU, RAM, GPU, Internet (↓/↑), Net Peak, Ping, CPU/GPU Temp (°C/°F), VRAM, CPU/GPU Power, Battery, Disk Utilization, Disk Space, and FPS. Toggle and reorder freely.
- **Per-Sensor Config** — Independent label, color, and visual style (Histogram with 4 variants, Vertical Bar, Circular Gauge, Bottom Bar, Horizontal Bar, Vertical/Horizontal Underlay).
- **10 Display Styles & 16 Themes** — Compact, Inline, Pills, Bars, Sparklines, Vertical Bars, Radial Gauges, Micro Cards, Minimal Text, and Dual Row. Includes master and background opacity sliders, threshold alerts, and custom presets.
- **Dock Modes** — Taskbar Right, Taskbar Left, Free Floating, or Desktop (behind windows), with fullscreen and excluded-app auto-hide.
- **Live Dashboard** — Rolling graphs, per-core CPU bars, GPU and network adapter details, sortable process lists, screen time, and daily click count.
- **Network Manager** — Per-app data tracking with **Data (Y) × Time (X)** charts across Day (hourly), Week (daily), Month (daily), and Year (monthly); Daily/Weekly/Monthly totals; pie chart breakdown; peak speeds; and CSV export.
- **Stability** — Per-Monitor V2 DPI, flicker-free layered rendering, single-instance guard, sleep/resume and Explorer restart recovery.

## Screenshots

| Live Dashboard | Network Manager |
| :---: | :---: |
| ![Dashboard](docs/screenshots/dashboard.png) | ![Network Manager](docs/screenshots/netmgr-graphs.png) |

| Usage Breakdown | Colors & Opacity |
| :---: | :---: |
| ![Pie Chart](docs/screenshots/netmgr-pie.png) | ![Settings](docs/screenshots/settings.png) |

## Build & Run

```powershell
cargo build --release
.\target\release\tmonitor.exe
```

Left-click the widget for the dashboard. Right-click the widget or tray icon for **Settings** or **Network Usage Manager**.

## Notes

- **FPS** reports DWM compositor frames (desktop, windowed, borderless games, video). Exclusive fullscreen bypassing DWM requires ETW/PresentMon.
- **Per-app network usage** uses zero-admin TCP socket attribution.
- **CPU temperature & power** depend on hardware sensor exposure.
