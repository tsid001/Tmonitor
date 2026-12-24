# Tmonitor

A minimal, native **Rust** system monitor for **Windows 10/11** and **Linux (Beta)**.

- **Website:** [tsid001.github.io/Tmonitor](https://tsid001.github.io/Tmonitor/)
- **Windows:** [tmonitor.exe](docs/downloads/tmonitor.exe) (861 KB, portable)
- **Linux (`Beta`):** [tmonitor-linux](docs/downloads/tmonitor-linux) (1.64 MB, static x86_64 ELF)
- **Storage:** `%APPDATA%\Tmonitor\` (Windows) · `~/.config/tmonitor/` (Linux)

![Tmonitor on the Windows 11 taskbar](docs/screenshots/taskbar.png)

## Features

- **15 Sensors** — CPU, RAM, GPU, Internet (↓/↑), Net Peak, Ping, CPU/GPU Temp (°C/°F), VRAM, CPU/GPU Power, Battery, Disk Utilization, Disk Space, and FPS (active monitor Hz).
- **Per-Sensor Config** — Independent label, color, and visual style (Histogram with 4 variants, Vertical Bar, Circular Gauge, Bottom Bar, Horizontal Bar, Vertical/Horizontal Underlay).
- **10 Display Styles & 16 Themes** — Compact, Inline, Pills, Bars, Sparklines, Vertical Bars, Radial Gauges, Micro Cards, Minimal Text, and Dual Row. Includes master and background opacity sliders, threshold alerts, and presets.
- **Dock Modes** — Taskbar Right, Taskbar Left, Free Floating, or Desktop (behind windows), with fullscreen and excluded-app auto-hide.
- **Live Dashboard** — Rolling graphs, per-core CPU bars, GPU and network adapter details, switchable process lists, screen time, and daily click count.
- **Network Manager** — Per-app tracking with **Data (Y) × Time (X)** charts across Day (hourly), Week (daily), Month (daily), and Year (monthly); Daily/Weekly/Monthly totals; pie chart breakdown; peak speeds; and CSV export.
- **Stability** — Per-Monitor V2 DPI, flicker-free layered rendering, single-instance guard, sleep/resume and Explorer restart recovery.

## Screenshots

| Live Dashboard | Network Manager |
| :---: | :---: |
| ![Dashboard](docs/screenshots/dashboard.png) | ![Network Manager](docs/screenshots/netmgr-graphs.png) |

| Usage Breakdown | Linux Build (Beta) |
| :---: | :---: |
| ![Pie Chart](docs/screenshots/netmgr-pie.png) | ![Linux Beta](docs/screenshots/linux-preview.png) |

## Build & Run

**Windows**
```powershell
cargo build --release
.\target\release\tmonitor.exe
```

**Linux (Beta — pure Rust, zero C dependencies)**
```bash
chmod +x tmonitor-linux
./tmonitor-linux
```
Cross-compile from source:
```bash
cd linux
cargo build --release --target x86_64-unknown-linux-musl
```
Interactive simulation flags: `--sim` (X11 desktop simulation) · `--web` (local browser viewer on `127.0.0.1:8787`).

## Notes

- **FPS** reports the active monitor refresh rate (Hz) via `EnumDisplaySettingsW` (Windows) and XRandR (Linux).
- **Per-app network usage** uses zero-admin TCP socket attribution.
- **Linux Beta** targets X11 / XWayland with zero runtime library dependencies; panel docking varies by desktop environment (full native support on X11 and wlroots-compatible setups; floating mode on GNOME Wayland).
- **CPU temperature & power** depend on hardware sensor exposure.
