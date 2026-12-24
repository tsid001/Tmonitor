# Tmonitor

A small, modern, minimal, ultra-solid **Windows 10/11 taskbar & desktop system monitor** written in native **Rust + Win32 + Direct2D + DirectWrite**.

- **Download**: [Tmonitor Website & Direct Download](https://tsid001.github.io/Tmonitor/) · [`docs/downloads/tmonitor.exe`](docs/downloads/tmonitor.exe) (**~860 KB**, single portable file)
- **Config & History**: `%APPDATA%\Tmonitor\` (`config.json` with atomic writes + `.bak` recovery, `usage_history.json`)
- **Single-instance**: Protected by a named mutex; never spawns duplicates
- **Zero admin required**: Runs smoothly with standard user permissions

![Tmonitor on Windows Taskbar](docs/screenshots/taskbar.png)

## Key Features
- **15 Real-Time Sensors** (custom serial order & individual toggles)
  - Core: **CPU**, **RAM**, **GPU**, **Internet (↓/↑)**, **Net Speed Peak**, **Ping** (auto-enabled background ICMP)
  - Extra: **CPU Temp**, **GPU Temp** (°C/°F), **VRAM**, **CPU Power**, **GPU Power**, **Battery** (label or vector icon), **Disk Utilization**, **Disk Space** (compact/separate/stacked layouts + drive filter), and **FPS** (zero-admin DWM compositor FPS)
- **Dock Modes**
  - **Taskbar Right** (near tray), **Taskbar Left**, **Free Floating** (draggable), and **Desktop (Behind Windows)**
- **Per-Sensor Config & 10 Display Styles**
  - Styles: Compact (2-row), Inline (1-row), Pill Badges, Mini Progress Bars, Live Sparklines, Vertical Progress Bars, Radial Arc Gauges, Micro Accent Cards, Minimal Typography, Ultra-Narrow Dual Row
  - Independent **Show Visual** & **Show Label** toggles, custom labels & colors, and visual styles (Histogram with 4 variants, Vertical Bar, Circular Gauge, Bottom Bar, Horizontal Bar, Vertical/Horizontal Underlay)
- **Themes, Transparency & Presets**
  - 16 built-in themes + Custom Colors, **Master Opacity** & **BG Opacity** sliders, hex pickers, alert thresholds, and save/load/delete custom presets
- **Live Dashboard Popup**
  - Click the bar for rolling graphs, per-core CPU bars, GPU info (name/VRAM/power), active network adapter, clickable card filtering (max CPU / GPU VRAM / Net speed), screen time, and daily mouse click count
- **Network Usage Manager**
  - Separate window tracking cumulative and hourly per-app usage
  - Bar graph with **Data on Y-axis** & **Time on X-axis**: **Day (Hourly)**, **Week (Daily)**, **Month (Daily)**, **Year (Monthly)**
  - **Daily Totals**, **Weekly Totals**, and **Monthly Totals** lists
  - **Analyze (Pie Chart)** tab, fastest recent apps, CSV export, and app filtering
- **Rock-Solid Build**
  - Per-Monitor V2 DPI aware, Explorer-restart recovery (`TaskbarCreated`), sleep/resume resilience, fullscreen auto-hide, and custom excluded apps list

## Screenshots

| Live Dashboard | Network Usage Manager |
| :---: | :---: |
| ![Dashboard](docs/screenshots/dashboard.png) | ![Network Manager](docs/screenshots/netmgr-graphs.png) |

| Usage Analyzer (Pie Chart) | Settings (Colors & Opacity) |
| :---: | :---: |
| ![Pie Chart](docs/screenshots/netmgr-pie.png) | ![Settings](docs/screenshots/settings.png) |

## Build from Source
```powershell
cargo build --release
```
Output binary: `target\release\tmonitor.exe`

## Run
```powershell
.\target\release\tmonitor.exe
```
Left-click for the Live Dashboard. Right-click the bar or tray icon for **Settings...** or **Network Usage Manager...**.

## Telemetry Notes
Because Tmonitor requires zero admin privileges or kernel drivers:
- **FPS** reports DWM compositor frames (desktop, windowed, borderless fullscreen games, video). Exclusive fullscreen bypassing DWM requires ETW/PresentMon.
- **Per-app network usage** uses zero-admin TCP socket attribution.
- **CPU temperature/power** depend on exposed hardware/vendor sensors.
