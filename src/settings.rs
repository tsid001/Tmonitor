use std::cell::RefCell;
use std::rc::Rc;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetStockObject,
    InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, HBRUSH, HFONT, PS_SOLID, TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::UI::Controls::Dialogs::{
    ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW,
};
use windows::Win32::UI::Controls::{
    TCITEMW, TCM_GETCURSEL, TCM_INSERTITEMW, TCIF_TEXT, TCN_SELCHANGE, TRACKBAR_CLASSW,
    WC_TABCONTROLW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItem, GetWindowLongPtrW,
    GetWindowTextW, IsWindow, LoadCursorW, LoadImageW, PostMessageW, RegisterClassW, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, BM_GETCHECK, BM_SETCHECK,
    BS_AUTOCHECKBOX, BS_PUSHBUTTON, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
    ES_AUTOHSCROLL, GWLP_USERDATA, HICON, HMENU, ICON_BIG, ICON_SMALL, IDC_ARROW, IMAGE_ICON,
    LB_ADDSTRING, LB_DELETESTRING, LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL, LR_DEFAULTCOLOR,
    SW_HIDE, SW_SHOW, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORSTATIC, WM_DESTROY,
    WM_HSCROLL, WM_NOTIFY, WM_SETFONT, WM_SETICON, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
    WS_CLIPSIBLINGS, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
const BS_OWNERDRAW_FLAG: u32 = 0x0000_000B;
const WM_DRAWITEM_MSG: u32 = 0x002B;
const ODS_SELECTED_FLAG: u32 = 0x0001;

#[repr(C)]
struct DrawItemStruct {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    hwnd_item: HWND,
    hdc: windows::Win32::Graphics::Gdi::HDC,
    rc_item: RECT,
    item_data: usize,
}

const TBM_GETPOS: u32 = 0x0400;
const TBM_SETPOS: u32 = 0x0405;
const TBM_SETRANGEMIN: u32 = 0x0407;
const TBM_SETRANGEMAX: u32 = 0x0408;
const LBS_NOTIFY_FLAG: u32 = 0x0001;
const LBS_NOINTEGRALHEIGHT_FLAG: u32 = 0x0100;

use crate::autostart;
use crate::config::{
    AppConfig, ClickAction, DiskLayoutMode, DisplayStyle, DockMode, GpuFormat, HistogramVariant,
    MiniGraphMode, NetUnit, RamFormat, SensorGraphStyle, ThemePreset,
};
use crate::metrics::{enumerate_gpu_adapters, enumerate_net_adapters, GpuAdapterInfo, NetAdapterInfo};

pub const WM_SETTINGS_CHANGED: u32 = WM_APP + 100;
pub const WM_RESET_NET_REQ: u32 = WM_APP + 101;
pub const WM_OPEN_NETMGR_REQ: u32 = WM_APP + 102;

const SENSOR_KEYS: [(&str, &str); 15] = [
    ("cpu", "CPU"),
    ("ram", "RAM"),
    ("gpu", "GPU"),
    ("net", "Internet (Net)"),
    ("cpu_temp", "CPU Temp"),
    ("gpu_temp", "GPU Temp"),
    ("vram", "VRAM"),
    ("cpu_power", "CPU Power"),
    ("gpu_power", "GPU Power"),
    ("battery", "Battery"),
    ("disk_util", "Disk Utilization"),
    ("disk_space", "Disk Space"),
    ("ping", "Ping"),
    ("net_peak", "Net Speed Peak"),
    ("fps", "FPS"),
];

// Global buttons
const ID_TAB: usize = 2000;
const ID_BTN_APPLY: usize = 2001;
const ID_BTN_RESET: usize = 2002;
const ID_BTN_EXPORT: usize = 2003;
const ID_BTN_IMPORT: usize = 2004;
const ID_BTN_FOLDER: usize = 2005;
const ID_BTN_CLOSE: usize = 2006;
const ID_BTN_RESET_NET: usize = 2007;
const ID_BTN_OPEN_NETMGR: usize = 2008;
const ID_BTN_FEEDBACK: usize = 2009;

// Tab 0: General
const ID_CHK_AUTOSTART: usize = 2101;
const ID_CHK_HIDE_FS: usize = 2102;
const ID_CHK_LOCK: usize = 2103;
const ID_CHK_CLICKTHROUGH: usize = 2104;
const ID_CHK_TRAY: usize = 2105;
const ID_CHK_TOPMOST: usize = 2106;
const ID_CMB_DOCK: usize = 2110;
const ID_EDT_OFFX: usize = 2111;
const ID_EDT_OFFY: usize = 2112;
const ID_EDT_HEIGHT: usize = 2113;
const ID_CMB_REFRESH: usize = 2114;
const ID_CMB_SMOOTH: usize = 2115;
const ID_CMB_LCLICK: usize = 2116;
const ID_CMB_DCLICK: usize = 2117;
const ID_EDT_EXCL_INPUT: usize = 2120;
const ID_BTN_EXCL_ADD: usize = 2121;
const ID_BTN_EXCL_DEL: usize = 2122;
const ID_LST_EXCL: usize = 2123;

// Tab 1: Meters & Order
const ID_CHK_CPU: usize = 2201;
const ID_CHK_RAM: usize = 2202;
const ID_CHK_GPU: usize = 2203;
const ID_CHK_NET: usize = 2204;
const ID_CHK_PINGBAR: usize = 2205;
const ID_CHK_NET_PEAK: usize = 2207;
const ID_CHK_M_CTEMP: usize = 2210;
const ID_CHK_M_GTEMP: usize = 2211;
const ID_CHK_M_VRAM: usize = 2212;
const ID_CHK_M_CPWR: usize = 2213;
const ID_CHK_M_GPWR: usize = 2214;
const ID_CHK_M_BAT: usize = 2215;
const ID_CHK_M_DSK_UTIL: usize = 2216;
const ID_CHK_M_DSK_SPC: usize = 2217;
const ID_CHK_M_FPS: usize = 2218;
const ID_LST_ORDER: usize = 2220;
const ID_BTN_ORD_UP: usize = 2221;
const ID_BTN_ORD_DN: usize = 2222;
const ID_CMB_TEMP_UNIT: usize = 2223;
const ID_CMB_DECIMALS: usize = 2224;
const ID_CMB_GPUADAPT: usize = 2225;
const ID_CMB_NETADAPT: usize = 2226;

// Tab 2: Sensor Config (Specialized per-sensor editor!)
const ID_CMB_SC_PICK: usize = 2300;
const ID_EDT_SC_LABEL: usize = 2301;
const ID_EDT_SC_COLOR: usize = 2302;
const ID_BTN_SC_PICK: usize = 2303;
const ID_BTN_SC_CLEAR_COL: usize = 2304;
const ID_CHK_SC_GRAPH: usize = 2305;
const ID_CMB_SC_GSTYLE: usize = 2306;
const ID_CMB_SC_DISK_LAY: usize = 2307;
const ID_EDT_SC_DISK_FLT: usize = 2308;
const ID_CHK_SC_BAT_ICON: usize = 2309;
const ID_CHK_SC_CPU_TINL: usize = 2310;
const ID_CMB_SC_RAMFMT: usize = 2311;
const ID_CMB_SC_GPUFMT: usize = 2312;
const ID_CMB_SC_NETUNIT: usize = 2313;
const ID_EDT_SC_PINGHOST: usize = 2314;
const ID_BTN_SC_SAVE: usize = 2315;
const ID_LBL_SC_HINT: usize = 2316;
const ID_LBL_SC_DISK_LAY: usize = 2317;
const ID_LBL_SC_DISK_FLT: usize = 2318;
const ID_LBL_SC_RAMFMT: usize = 2319;
const ID_LBL_SC_GPUFMT: usize = 2320;
const ID_LBL_SC_NETUNIT: usize = 2321;
const ID_LBL_SC_PINGHOST: usize = 2322;
const ID_LBL_SC_GSTYLE: usize = 2323;
const ID_LBL_SC_FILL: usize = 2324;
const ID_EDT_SC_FILL: usize = 2325;
const ID_LBL_SC_STRK: usize = 2326;
const ID_EDT_SC_STRK: usize = 2327;
const ID_LBL_SC_LINEW: usize = 2328;
const ID_EDT_SC_LINEW: usize = 2329;
const ID_LBL_SC_HVAR: usize = 2330;
const ID_CMB_SC_HVAR: usize = 2331;
const ID_CHK_SC_SHOW_LBL: usize = 2334;
const ID_CHK_SC_SHOW_TXT: usize = 2335;

// Tab 3: Appearance & Global Graphs
const ID_CMB_STYLE: usize = 2401;
const ID_CMB_THEME: usize = 2402;
const ID_CMB_FONT: usize = 2403;
const ID_EDT_FSIZE: usize = 2404;
const ID_EDT_LSIZE: usize = 2405;
const ID_CHK_BOLD: usize = 2406;
const ID_CHK_STATIC_W: usize = 2407;
const ID_EDT_RADIUS: usize = 2408;
const ID_EDT_PADX: usize = 2409;
const ID_EDT_GAP: usize = 2410;
const ID_CHK_SEPS: usize = 2411;
const ID_CHK_DOTS: usize = 2412;
const ID_CHK_G_MASTER: usize = 2413;
const ID_CMB_G_MODE: usize = 2414;
const ID_EDT_G_GAP: usize = 2415;
const ID_EDT_G_WIDTH: usize = 2416;
const ID_EDT_G_LINEW: usize = 2417;
const ID_EDT_G_FILL_A: usize = 2418;
const ID_EDT_G_STRK_A: usize = 2419;
const ID_CHK_G_FRAME: usize = 2420;
const ID_EDT_VBAR_W: usize = 2421;
const ID_CHK_VBAR_VALS: usize = 2422;
const ID_CHK_VBAR_ROUND: usize = 2423;
const ID_CHK_POPUP_MATCH: usize = 2424;
const ID_CHK_POPUP_CLICKS: usize = 2425;
const ID_CHK_POPUP_SCREEN: usize = 2426;

// Tab 4: Global Colors & Data
const ID_EDT_COL_BG: usize = 2501;
const ID_EDT_COL_BGA: usize = 2502;
const ID_EDT_COL_BORDER: usize = 2503;
const ID_EDT_COL_BORDERA: usize = 2504;
const ID_EDT_COL_TEXT: usize = 2505;
const ID_EDT_COL_LABEL: usize = 2506;
const ID_EDT_COL_WARN: usize = 2507;
const ID_EDT_COL_CRIT: usize = 2508;
const ID_CHK_THRESH: usize = 2509;
const ID_EDT_WARN: usize = 2510;
const ID_EDT_CRIT: usize = 2511;
const ID_EDT_PRESET_NAME: usize = 2520;
const ID_BTN_PRESET_SAVE: usize = 2521;
const ID_CMB_PRESETS: usize = 2522;
const ID_BTN_PRESET_LOAD: usize = 2523;
const ID_BTN_PRESET_DEL: usize = 2524;
const ID_SLD_MASTER_ALPHA: usize = 2525;
const ID_LBL_MASTER_ALPHA: usize = 2526;
const ID_SLD_BG_ALPHA: usize = 2527;
const ID_LBL_BG_ALPHA: usize = 2528;
const ID_LBL_SC_VBAR_W: usize = 2332;
const ID_EDT_SC_VBAR_W: usize = 2333;

const ID_PICK_BASE: usize = 2600;
const PICK_TARGETS: [usize; 6] = [
    ID_EDT_COL_BG,
    ID_EDT_COL_BORDER,
    ID_EDT_COL_TEXT,
    ID_EDT_COL_LABEL,
    ID_EDT_COL_WARN,
    ID_EDT_COL_CRIT,
];

struct SettingsState {
    owner: HWND,
    cfg: Rc<RefCell<AppConfig>>,
    tab_hwnd: HWND,
    font: HFONT,
    pages: [Vec<HWND>; 5],
    gpus: Vec<GpuAdapterInfo>,
    nets: Vec<NetAdapterInfo>,
    custom_colors: [COLORREF; 16],
    sc_enabled_keys: Vec<usize>,
    loading: bool,
}

impl Drop for SettingsState {
    fn drop(&mut self) {
        if !self.font.0.is_null() {
            unsafe { let _ = DeleteObject(self.font); }
        }
    }
}

pub fn load_embedded_icon(size: i32) -> HICON {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        LoadImageW(hinst, PCWSTR(1 as *const u16), IMAGE_ICON, size, size, LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .unwrap_or_default()
    }
}

pub fn open_or_focus(existing: &mut HWND, owner: HWND, cfg: Rc<RefCell<AppConfig>>) {
    unsafe {
        if !existing.0.is_null() && IsWindow(*existing).as_bool() {
            let _ = ShowWindow(*existing, SW_SHOW);
            let _ = SetForegroundWindow(*existing);
            return;
        }
        let class_name = w!("TmonitorSettingsWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(settings_wnd_proc),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: load_embedded_icon(32),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let state = Box::new(SettingsState {
            owner,
            cfg,
            tab_hwnd: HWND::default(),
            font: HFONT::default(),
            pages: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            gpus: enumerate_gpu_adapters(),
            nets: enumerate_net_adapters(),
            custom_colors: [COLORREF(0x00FFFFFF); 16],
            sc_enabled_keys: Vec::new(),
            loading: true,
        });
        let ptr = Box::into_raw(state);
        if let Ok(hwnd) = CreateWindowExW(
            Default::default(), class_name, w!("Tmonitor — Settings & Sensor Config"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            230, 140, 595, 590, None, None, None, Some(ptr as *const _),
        ) {
            let ic_big = load_embedded_icon(32);
            let ic_sm = load_embedded_icon(16);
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

unsafe fn mk_font() -> HFONT {
    CreateFontW(-13, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI Variable Text"))
}
unsafe fn add_ctrl(parent: HWND, page: &mut Vec<HWND>, font: HFONT, class: PCWSTR, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: usize) -> HWND {
    let hw = CreateWindowExW(
        Default::default(), class, &HSTRING::from(text),
        windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(WS_CHILD.0 | style),
        x, y, w, h, parent, HMENU(id as *mut _), None, None,
    ).unwrap_or_default();
    SendMessageW(hw, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    page.push(hw);
    hw
}
unsafe fn add_label(p: HWND, pg: &mut Vec<HWND>, f: HFONT, text: &str, x: i32, y: i32, w: i32) {
    add_ctrl(p, pg, f, w!("STATIC"), text, 0, x, y + 3, w, 20, 0);
}
unsafe fn add_check(p: HWND, pg: &mut Vec<HWND>, f: HFONT, text: &str, x: i32, y: i32, w: i32, id: usize) -> HWND {
    add_ctrl(p, pg, f, w!("BUTTON"), text, BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, x, y, w, 22, id)
}
unsafe fn add_btn(p: HWND, pg: &mut Vec<HWND>, f: HFONT, text: &str, x: i32, y: i32, w: i32, h: i32, id: usize) -> HWND {
    add_ctrl(p, pg, f, w!("BUTTON"), text, BS_PUSHBUTTON as u32 | WS_TABSTOP.0, x, y, w, h, id)
}
unsafe fn add_edit(p: HWND, pg: &mut Vec<HWND>, f: HFONT, x: i32, y: i32, w: i32, id: usize) -> HWND {
    add_ctrl(p, pg, f, w!("EDIT"), "", ES_AUTOHSCROLL as u32 | WS_TABSTOP.0 | WS_BORDER.0, x, y, w, 23, id)
}
unsafe fn add_combo(p: HWND, pg: &mut Vec<HWND>, f: HFONT, x: i32, y: i32, w: i32, id: usize, items: &[&str]) -> HWND {
    let hw = add_ctrl(p, pg, f, w!("COMBOBOX"), "", CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | WS_TABSTOP.0, x, y, w, 240, id);
    for it in items {
        let hs = HSTRING::from(*it);
        SendMessageW(hw, CB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
    }
    hw
}
unsafe fn fc(hwnd: HWND, id: usize) -> HWND { GetDlgItem(hwnd, id as i32).unwrap_or_default() }
unsafe fn gchk(hwnd: HWND, id: usize) -> bool { SendMessageW(fc(hwnd, id), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1 }
unsafe fn schk(hwnd: HWND, id: usize, v: bool) { SendMessageW(fc(hwnd, id), BM_SETCHECK, WPARAM(if v { 1 } else { 0 }), LPARAM(0)); }
unsafe fn gcmb(hwnd: HWND, id: usize) -> i32 { SendMessageW(fc(hwnd, id), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 as i32 }
unsafe fn scmb(hwnd: HWND, id: usize, i: i32) { SendMessageW(fc(hwnd, id), CB_SETCURSEL, WPARAM(i.max(0) as usize), LPARAM(0)); }
unsafe fn gtxt(hwnd: HWND, id: usize) -> String {
    let mut buf = [0u16; 128];
    let len = GetWindowTextW(fc(hwnd, id), &mut buf);
    String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
}
unsafe fn stxt(hwnd: HWND, id: usize, s: &str) { let _ = SetWindowTextW(fc(hwnd, id), &HSTRING::from(s)); }

fn parse_hex(s: &str, fallback: u32) -> u32 {
    let c = s.trim().trim_start_matches('#').trim_start_matches("0x");
    u32::from_str_radix(c, 16).unwrap_or(fallback) & 0xFFFFFF
}
fn fmt_hex(rgb: u32) -> String { format!("#{:06X}", rgb & 0xFFFFFF) }
fn rgb_to_cref(rgb: u32) -> COLORREF { COLORREF(((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)) }
fn cref_to_rgb(c: COLORREF) -> u32 { ((c.0 & 0xFF) << 16) | (c.0 & 0xFF00) | ((c.0 >> 16) & 0xFF) }

unsafe fn pick_color_into(hwnd: HWND, st: &mut SettingsState, edit_id: usize) -> bool {
    let cur = parse_hex(&gtxt(hwnd, edit_id), 0x60A5FA);
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: rgb_to_cref(cur),
        lpCustColors: st.custom_colors.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    if ChooseColorW(&mut cc).as_bool() {
        stxt(hwnd, edit_id, &fmt_hex(cref_to_rgb(cc.rgbResult)));
        return true;
    }
    false
}

unsafe fn build_ui(hwnd: HWND, st: &mut SettingsState) {
    st.font = mk_font();
    let f = st.font;
    let tab = CreateWindowExW(
        Default::default(), WC_TABCONTROLW, w!(""), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
        12, 12, 555, 482, hwnd, HMENU(ID_TAB as *mut _), None, None,
    ).unwrap_or_default();
    SendMessageW(tab, WM_SETFONT, WPARAM(f.0 as usize), LPARAM(1));
    st.tab_hwnd = tab;

    for (i, title) in ["General", "Meters", "Sensor Config", "Appearance", "Colors"].iter().enumerate() {
        let hs = HSTRING::from(*title);
        let item = TCITEMW { mask: TCIF_TEXT, pszText: windows::core::PWSTR(hs.as_ptr() as *mut u16), ..Default::default() };
        SendMessageW(tab, TCM_INSERTITEMW, WPARAM(i), LPARAM(&item as *const _ as isize));
    }

    // ---- Tab 0: General & Exclusions ----
    let p0 = &mut st.pages[0];
    add_check(hwnd, p0, f, "Start with Windows", 28, 50, 175, ID_CHK_AUTOSTART);
    add_check(hwnd, p0, f, "Auto-hide in fullscreen", 215, 50, 185, ID_CHK_HIDE_FS);
    add_check(hwnd, p0, f, "Lock position", 412, 50, 130, ID_CHK_LOCK);
    add_check(hwnd, p0, f, "Click-through", 28, 76, 175, ID_CHK_CLICKTHROUGH);
    add_check(hwnd, p0, f, "Show tray icon", 215, 76, 185, ID_CHK_TRAY);
    add_check(hwnd, p0, f, "Always on top", 412, 76, 130, ID_CHK_TOPMOST);

    add_label(hwnd, p0, f, "Dock Position:", 28, 114, 110);
    add_combo(hwnd, p0, f, 144, 114, 210, ID_CMB_DOCK, &[DockMode::AutoDockRight.name(), DockMode::AutoDockLeft.name(), DockMode::Floating.name(), DockMode::Desktop.name()]);
    add_btn(hwnd, p0, f, "Reset Net", 364, 113, 84, 25, ID_BTN_RESET_NET);
    add_btn(hwnd, p0, f, "Net Mgr", 456, 113, 84, 25, ID_BTN_OPEN_NETMGR);

    add_label(hwnd, p0, f, "Offset X / Y:", 28, 150, 110);
    add_edit(hwnd, p0, f, 144, 150, 62, ID_EDT_OFFX);
    add_edit(hwnd, p0, f, 214, 150, 62, ID_EDT_OFFY);
    add_label(hwnd, p0, f, "Height (0=Auto):", 295, 150, 110);
    add_edit(hwnd, p0, f, 412, 150, 62, ID_EDT_HEIGHT);

    add_label(hwnd, p0, f, "Refresh / Smooth:", 28, 186, 112);
    add_combo(hwnd, p0, f, 144, 186, 120, ID_CMB_REFRESH, &["250 ms", "500 ms", "1000 ms", "2000 ms"]);
    add_combo(hwnd, p0, f, 274, 186, 120, ID_CMB_SMOOTH, &["Off", "Light", "Medium", "Heavy"]);

    let acts = &[ClickAction::Popup.name(), ClickAction::TaskManager.name(), ClickAction::Settings.name(), ClickAction::ResetNet.name(), ClickAction::None.name()];
    add_label(hwnd, p0, f, "Left / Dbl Click:", 28, 222, 112);
    add_combo(hwnd, p0, f, 144, 222, 190, ID_CMB_LCLICK, acts);
    add_combo(hwnd, p0, f, 344, 222, 196, ID_CMB_DCLICK, acts);

    add_label(hwnd, p0, f, "Auto-Hide Excluded Apps / Games (e.g. cs2.exe, valorant.exe, vlc.exe):", 28, 268, 500);
    add_edit(hwnd, p0, f, 28, 292, 310, ID_EDT_EXCL_INPUT);
    add_btn(hwnd, p0, f, "Add App", 348, 291, 90, 25, ID_BTN_EXCL_ADD);
    add_btn(hwnd, p0, f, "Remove", 446, 291, 94, 25, ID_BTN_EXCL_DEL);
    add_ctrl(hwnd, p0, f, w!("LISTBOX"), "", WS_BORDER.0 | WS_VSCROLL.0 | WS_TABSTOP.0, 28, 324, 512, 150, ID_LST_EXCL);

    // ---- Tab 1: Meters & Serial Order ----
    let p1 = &mut st.pages[1];
    add_label(hwnd, p1, f, "Core Meters:", 28, 48, 120);
    add_check(hwnd, p1, f, "CPU", 28, 72, 72, ID_CHK_CPU);
    add_check(hwnd, p1, f, "RAM", 108, 72, 72, ID_CHK_RAM);
    add_check(hwnd, p1, f, "GPU", 188, 72, 72, ID_CHK_GPU);
    add_check(hwnd, p1, f, "Internet", 268, 72, 86, ID_CHK_NET);
    add_check(hwnd, p1, f, "Net Peak", 362, 72, 88, ID_CHK_NET_PEAK);
    add_check(hwnd, p1, f, "Ping", 456, 72, 68, ID_CHK_PINGBAR);

    add_label(hwnd, p1, f, "Additional Sensors:", 28, 106, 150);
    add_check(hwnd, p1, f, "CPU Temp", 28, 130, 96, ID_CHK_M_CTEMP);
    add_check(hwnd, p1, f, "GPU Temp", 132, 130, 96, ID_CHK_M_GTEMP);
    add_check(hwnd, p1, f, "VRAM", 236, 130, 76, ID_CHK_M_VRAM);
    add_check(hwnd, p1, f, "CPU Power", 320, 130, 98, ID_CHK_M_CPWR);
    add_check(hwnd, p1, f, "GPU Power", 426, 130, 98, ID_CHK_M_GPWR);

    add_check(hwnd, p1, f, "Battery", 28, 158, 90, ID_CHK_M_BAT);
    add_check(hwnd, p1, f, "Disk Util", 132, 158, 90, ID_CHK_M_DSK_UTIL);
    add_check(hwnd, p1, f, "Disk Space", 236, 158, 108, ID_CHK_M_DSK_SPC);
    add_check(hwnd, p1, f, "FPS", 352, 158, 72, ID_CHK_M_FPS);

    // Active Meter Order configurator (LBS_NOTIFY + NOINTEGRALHEIGHT prevents blank glitch)
    add_label(hwnd, p1, f, "Meter Order", 28, 198, 250);
    add_ctrl(
        hwnd,
        p1,
        f,
        w!("LISTBOX"),
        "",
        WS_BORDER.0 | WS_VSCROLL.0 | WS_TABSTOP.0 | LBS_NOTIFY_FLAG | LBS_NOINTEGRALHEIGHT_FLAG,
        28,
        222,
        200,
        104,
        ID_LST_ORDER,
    );
    add_btn(hwnd, p1, f, "Up", 238, 232, 76, 26, ID_BTN_ORD_UP);
    add_btn(hwnd, p1, f, "Down", 238, 266, 76, 26, ID_BTN_ORD_DN);

    add_label(hwnd, p1, f, "GPU Adapter:", 28, 330, 100);
    let mut g_items = vec!["Auto (Prefer Discrete)".to_string()];
    for g in &st.gpus { g_items.push(g.name.clone()); }
    let g_refs: Vec<&str> = g_items.iter().map(|s| s.as_str()).collect();
    add_combo(hwnd, p1, f, 134, 330, 404, ID_CMB_GPUADAPT, &g_refs);

    add_label(hwnd, p1, f, "Net Adapter:", 28, 366, 100);
    let mut n_items = vec!["Auto (All Active Physical)".to_string()];
    for n in &st.nets { n_items.push(n.name.clone()); }
    let n_refs: Vec<&str> = n_items.iter().map(|s| s.as_str()).collect();
    add_combo(hwnd, p1, f, 134, 366, 404, ID_CMB_NETADAPT, &n_refs);

    // Bottom clean unit row (°F placed neatly down here as requested!)
    add_label(hwnd, p1, f, "Temperature Unit:", 28, 412, 120);
    add_combo(hwnd, p1, f, 152, 412, 130, ID_CMB_TEMP_UNIT, &["Celsius (°C)", "Fahrenheit (°F)"]);
    add_label(hwnd, p1, f, "Decimals:", 305, 412, 70);
    add_combo(hwnd, p1, f, 380, 412, 110, ID_CMB_DECIMALS, &["0 (42%)", "1 (42.3%)"]);

    // ---- Tab 2: Sensor Config (strictly per-sensor, clean pro wording) ----
    let p2 = &mut st.pages[2];
    add_label(hwnd, p2, f, "Sensor", 28, 52, 100);
    add_combo(hwnd, p2, f, 132, 50, 220, ID_CMB_SC_PICK, &[]);

    add_label(hwnd, p2, f, "Label", 28, 96, 100);
    add_edit(hwnd, p2, f, 132, 96, 130, ID_EDT_SC_LABEL);

    add_label(hwnd, p2, f, "Color", 28, 134, 100);
    add_edit(hwnd, p2, f, 132, 134, 100, ID_EDT_SC_COLOR);
    add_btn(hwnd, p2, f, "Pick", 240, 133, 56, 25, ID_BTN_SC_PICK);
    add_btn(hwnd, p2, f, "Reset", 304, 133, 60, 25, ID_BTN_SC_CLEAR_COL);

    add_check(hwnd, p2, f, "Show Visual", 28, 174, 125, ID_CHK_SC_GRAPH);
    add_check(hwnd, p2, f, "Show Label", 164, 174, 125, ID_CHK_SC_SHOW_LBL);
    add_check(hwnd, p2, f, "Show Text", 300, 174, 125, ID_CHK_SC_SHOW_TXT);
    add_ctrl(hwnd, p2, f, w!("STATIC"), "Visual", 0, 28, 207, 90, 20, ID_LBL_SC_GSTYLE);
    let gs: Vec<&str> = SensorGraphStyle::all().iter().map(|s| s.name()).collect();
    add_combo(hwnd, p2, f, 132, 204, 205, ID_CMB_SC_GSTYLE, &gs);

    // Shown ONLY when Graph Kind == Histogram
    add_ctrl(hwnd, p2, f, w!("STATIC"), "Type", 0, 348, 207, 42, 20, ID_LBL_SC_HVAR);
    let hvs: Vec<&str> = HistogramVariant::all().iter().map(|v| v.name()).collect();
    add_combo(hwnd, p2, f, 394, 204, 145, ID_CMB_SC_HVAR, &hvs);

    // Dynamic visual parameters
    add_ctrl(hwnd, p2, f, w!("STATIC"), "Fill α", 0, 28, 239, 46, 20, ID_LBL_SC_FILL);
    add_edit(hwnd, p2, f, 78, 236, 48, ID_EDT_SC_FILL);
    add_ctrl(hwnd, p2, f, w!("STATIC"), "Stroke α", 0, 142, 239, 64, 20, ID_LBL_SC_STRK);
    add_edit(hwnd, p2, f, 210, 236, 48, ID_EDT_SC_STRK);
    add_ctrl(hwnd, p2, f, w!("STATIC"), "Size", 0, 274, 239, 42, 20, ID_LBL_SC_LINEW);
    add_edit(hwnd, p2, f, 320, 236, 48, ID_EDT_SC_LINEW);
    // Shown ONLY when Vertical Bar is selected
    add_ctrl(hwnd, p2, f, w!("STATIC"), "Bar W", 0, 384, 239, 46, 20, ID_LBL_SC_VBAR_W);
    add_edit(hwnd, p2, f, 434, 236, 48, ID_EDT_SC_VBAR_W);

    add_ctrl(hwnd, p2, f, w!("STATIC"), "Disk Layout:", 0, 28, 281, 185, 20, ID_LBL_SC_DISK_LAY);
    let dl: Vec<&str> = DiskLayoutMode::all().iter().map(|s| s.name()).collect();
    add_combo(hwnd, p2, f, 220, 276, 235, ID_CMB_SC_DISK_LAY, &dl);
    add_ctrl(hwnd, p2, f, w!("STATIC"), "Drive Filter (e.g. C:,D:):", 0, 28, 317, 185, 20, ID_LBL_SC_DISK_FLT);
    add_edit(hwnd, p2, f, 220, 314, 180, ID_EDT_SC_DISK_FLT);

    add_check(hwnd, p2, f, "Battery: Show vector icon", 28, 278, 260, ID_CHK_SC_BAT_ICON);
    add_check(hwnd, p2, f, "CPU: Show temp inline (when CTMP off)", 28, 278, 330, ID_CHK_SC_CPU_TINL);

    add_ctrl(hwnd, p2, f, w!("STATIC"), "RAM Format:", 0, 28, 281, 130, 20, ID_LBL_SC_RAMFMT);
    add_combo(hwnd, p2, f, 165, 276, 235, ID_CMB_SC_RAMFMT, &[RamFormat::Percent.name(), RamFormat::UsedGb.name(), RamFormat::UsedTotal.name(), RamFormat::FreeGb.name()]);
    add_ctrl(hwnd, p2, f, w!("STATIC"), "GPU Format:", 0, 28, 281, 130, 20, ID_LBL_SC_GPUFMT);
    add_combo(hwnd, p2, f, 165, 276, 235, ID_CMB_SC_GPUFMT, &[GpuFormat::Percent.name(), GpuFormat::PercentTemp.name(), GpuFormat::PercentVram.name(), GpuFormat::TempOnly.name()]);

    add_ctrl(hwnd, p2, f, w!("STATIC"), "Network Unit:", 0, 28, 281, 130, 20, ID_LBL_SC_NETUNIT);
    add_combo(hwnd, p2, f, 165, 276, 240, ID_CMB_SC_NETUNIT, &[NetUnit::AutoBytes.name(), NetUnit::KiloBytes.name(), NetUnit::MegaBytes.name(), NetUnit::AutoBits.name()]);
    add_ctrl(hwnd, p2, f, w!("STATIC"), "Ping Host:", 0, 28, 281, 130, 20, ID_LBL_SC_PINGHOST);
    add_edit(hwnd, p2, f, 165, 276, 220, ID_EDT_SC_PINGHOST);

    add_btn(hwnd, p2, f, "Apply", 28, 440, 110, 28, ID_BTN_SC_SAVE);
    add_ctrl(hwnd, p2, f, w!("STATIC"), "", 0, 150, 446, 360, 20, ID_LBL_SC_HINT);

    // ---- Tab 3: Appearance (clean, no VBar W or global mini-graph toggle) ----
    let p3 = &mut st.pages[3];
    add_label(hwnd, p3, f, "Style", 28, 52, 95);
    let styles: Vec<&str> = DisplayStyle::all().iter().map(|s| s.name()).collect();
    add_combo(hwnd, p3, f, 132, 50, 265, ID_CMB_STYLE, &styles);

    add_label(hwnd, p3, f, "Font", 28, 90, 95);
    add_combo(hwnd, p3, f, 132, 88, 210, ID_CMB_FONT, &["Segoe UI Variable Text", "Segoe UI", "Cascadia Mono", "Consolas", "Bahnschrift", "Calibri"]);
    add_edit(hwnd, p3, f, 352, 88, 48, ID_EDT_FSIZE);
    add_edit(hwnd, p3, f, 408, 88, 48, ID_EDT_LSIZE);
    add_check(hwnd, p3, f, "Bold", 466, 89, 68, ID_CHK_BOLD);

    add_label(hwnd, p3, f, "Radius / Pad / Gap", 28, 128, 125);
    add_edit(hwnd, p3, f, 160, 126, 48, ID_EDT_RADIUS);
    add_edit(hwnd, p3, f, 216, 126, 48, ID_EDT_PADX);
    add_edit(hwnd, p3, f, 272, 126, 48, ID_EDT_GAP);
    add_check(hwnd, p3, f, "Fixed Width", 336, 127, 140, ID_CHK_STATIC_W);

    add_check(hwnd, p3, f, "Separators", 28, 166, 110, ID_CHK_SEPS);
    add_check(hwnd, p3, f, "Accent Dots", 150, 166, 120, ID_CHK_DOTS);
    add_check(hwnd, p3, f, "Sync Popup Theme", 280, 166, 165, ID_CHK_POPUP_MATCH);

    add_check(hwnd, p3, f, "Click Count", 28, 198, 120, ID_CHK_POPUP_CLICKS);
    add_check(hwnd, p3, f, "Screen Time", 158, 198, 140, ID_CHK_POPUP_SCREEN);

    add_label(hwnd, p3, f, "Visual Placement", 28, 240, 120);
    let gm: Vec<&str> = MiniGraphMode::all().iter().map(|m| m.name()).collect();
    add_combo(hwnd, p3, f, 152, 238, 225, ID_CMB_G_MODE, &gm);

    add_label(hwnd, p3, f, "Visual Gap", 28, 278, 95);
    add_edit(hwnd, p3, f, 132, 276, 52, ID_EDT_G_GAP);
    add_label(hwnd, p3, f, "Width", 204, 278, 48);
    add_edit(hwnd, p3, f, 256, 276, 52, ID_EDT_G_WIDTH);
    add_check(hwnd, p3, f, "Frame Border", 328, 277, 140, ID_CHK_G_FRAME);

    // ---- Tab 4: Themes, Opacity & Presets ----
    let p4 = &mut st.pages[4];
    add_label(hwnd, p4, f, "Theme", 28, 50, 80);
    let themes: Vec<&str> = ThemePreset::all().iter().map(|t| t.name()).collect();
    add_combo(hwnd, p4, f, 114, 48, 240, ID_CMB_THEME, &themes);

    // Master Opacity Slider
    add_label(hwnd, p4, f, "Opacity", 28, 86, 80);
    let sld = add_ctrl(hwnd, p4, f, TRACKBAR_CLASSW, "", WS_TABSTOP.0, 112, 82, 240, 26, ID_SLD_MASTER_ALPHA);
    SendMessageW(sld, TBM_SETRANGEMIN, WPARAM(1), LPARAM(25));
    SendMessageW(sld, TBM_SETRANGEMAX, WPARAM(1), LPARAM(255));
    add_ctrl(hwnd, p4, f, w!("STATIC"), "100%", 0, 360, 86, 56, 20, ID_LBL_MASTER_ALPHA);

    // BG Opacity Slider
    add_label(hwnd, p4, f, "BG Opacity", 28, 116, 82);
    let bg_sld = add_ctrl(hwnd, p4, f, TRACKBAR_CLASSW, "", WS_TABSTOP.0, 112, 112, 240, 26, ID_SLD_BG_ALPHA);
    SendMessageW(bg_sld, TBM_SETRANGEMIN, WPARAM(1), LPARAM(0));
    SendMessageW(bg_sld, TBM_SETRANGEMAX, WPARAM(1), LPARAM(255));
    add_ctrl(hwnd, p4, f, w!("STATIC"), "84%", 0, 360, 116, 56, 20, ID_LBL_BG_ALPHA);

    let crows = [
        ("Background", ID_EDT_COL_BG, 0),
        ("Border", ID_EDT_COL_BORDER, 1),
        ("Text", ID_EDT_COL_TEXT, 2),
        ("Label", ID_EDT_COL_LABEL, 3),
        ("Warning", ID_EDT_COL_WARN, 4),
        ("Critical", ID_EDT_COL_CRIT, 5),
    ];
    for (i, (lbl, eid, idx)) in crows.iter().enumerate() {
        let col_x = if i < 3 { 28 } else { 292 };
        let y = 148 + (i % 3) as i32 * 36;
        add_label(hwnd, p4, f, lbl, col_x, y, 80);
        add_edit(hwnd, p4, f, col_x + 86, y, 84, *eid);
        add_btn(hwnd, p4, f, "Pick", col_x + 176, y - 1, 52, 25, ID_PICK_BASE + *idx);
    }

    add_label(hwnd, p4, f, "BG Alpha", 28, 260, 72);
    add_edit(hwnd, p4, f, 108, 258, 58, ID_EDT_COL_BGA);
    add_label(hwnd, p4, f, "Border Alpha", 190, 260, 92);
    add_edit(hwnd, p4, f, 288, 258, 58, ID_EDT_COL_BORDERA);

    add_check(hwnd, p4, f, "Alert Colors", 28, 290, 120, ID_CHK_THRESH);
    add_label(hwnd, p4, f, "Warn %", 160, 290, 58);
    add_edit(hwnd, p4, f, 222, 288, 48, ID_EDT_WARN);
    add_label(hwnd, p4, f, "Crit %", 286, 290, 50);
    add_edit(hwnd, p4, f, 340, 288, 48, ID_EDT_CRIT);

    add_label(hwnd, p4, f, "Save Preset", 28, 336, 95);
    add_edit(hwnd, p4, f, 128, 334, 185, ID_EDT_PRESET_NAME);
    add_btn(hwnd, p4, f, "Save", 322, 333, 76, 25, ID_BTN_PRESET_SAVE);

    add_label(hwnd, p4, f, "Load Preset", 28, 372, 95);
    add_combo(hwnd, p4, f, 128, 370, 185, ID_CMB_PRESETS, &[]);
    add_btn(hwnd, p4, f, "Load", 322, 369, 68, 25, ID_BTN_PRESET_LOAD);
    add_btn(hwnd, p4, f, "Delete", 398, 369, 68, 25, ID_BTN_PRESET_DEL);

    add_btn(hwnd, p4, f, "Export", 28, 422, 96, 28, ID_BTN_EXPORT);
    add_btn(hwnd, p4, f, "Import", 136, 422, 96, 28, ID_BTN_IMPORT);
    add_btn(hwnd, p4, f, "Folder", 244, 422, 96, 28, ID_BTN_FOLDER);

    // Bottom persistent action bar (Feedback / Bug Report highlighted in accent blue)
    let mut bar = Vec::new();
    add_btn(hwnd, &mut bar, f, "Reset Defaults", 12, 506, 114, 32, ID_BTN_RESET);
    add_ctrl(hwnd, &mut bar, f, w!("BUTTON"), "Feedback / Bug", BS_OWNERDRAW_FLAG | WS_TABSTOP.0, 134, 506, 128, 32, ID_BTN_FEEDBACK);
    add_btn(hwnd, &mut bar, f, "Apply && Save", 368, 506, 108, 32, ID_BTN_APPLY);
    add_btn(hwnd, &mut bar, f, "Close", 485, 506, 82, 32, ID_BTN_CLOSE);
    for b in bar { let _ = ShowWindow(b, SW_SHOW); }

    populate_sc_picker(hwnd, st);
    populate_from_config(hwnd, st);
    load_sensor_profile_ui(hwnd, st);
    show_tab_page(hwnd, st, 0);
    st.loading = false;
}

unsafe fn populate_sc_picker(hwnd: HWND, st: &mut SettingsState) {
    let cmb = fc(hwnd, ID_CMB_SC_PICK);
    let prev_key = {
        let sel = gcmb(hwnd, ID_CMB_SC_PICK);
        if sel >= 0 { st.sc_enabled_keys.get(sel as usize).copied() } else { None }
    };
    SendMessageW(cmb, windows::Win32::UI::WindowsAndMessaging::CB_RESETCONTENT, WPARAM(0), LPARAM(0));
    st.sc_enabled_keys.clear();
    let cfg = st.cfg.borrow();
    for (idx, (k, name)) in SENSOR_KEYS.iter().enumerate() {
        if is_meter_enabled(&cfg, k) {
            st.sc_enabled_keys.push(idx);
            let hs = HSTRING::from(*name);
            SendMessageW(cmb, CB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
        }
    }
    let new_sel = prev_key
        .and_then(|pk| st.sc_enabled_keys.iter().position(|&x| x == pk))
        .unwrap_or(0) as i32;
    if !st.sc_enabled_keys.is_empty() {
        scmb(hwnd, ID_CMB_SC_PICK, new_sel);
    }
}

unsafe fn current_sc_key(hwnd: HWND, st: &SettingsState) -> Option<&'static str> {
    if st.sc_enabled_keys.is_empty() {
        return None;
    }
    let sel = gcmb(hwnd, ID_CMB_SC_PICK).clamp(0, st.sc_enabled_keys.len() as i32 - 1) as usize;
    let idx = st.sc_enabled_keys[sel];
    Some(SENSOR_KEYS[idx].0)
}

unsafe fn show_tab_page(hwnd: HWND, st: &mut SettingsState, active: usize) {
    for (i, page) in st.pages.iter().enumerate() {
        let cmd = if i == active { SW_SHOW } else { SW_HIDE };
        for &hw in page { let _ = ShowWindow(hw, cmd); }
    }
    if active == 1 {
        let cfg = st.cfg.borrow().clone();
        populate_order_list(hwnd, &cfg, 0);
    } else if active == 2 {
        st.loading = true;
        populate_sc_picker(hwnd, st);
        load_sensor_profile_ui(hwnd, st);
        st.loading = false;
    }
    let _ = InvalidateRect(hwnd, None, true);
}

/// Show ONLY the dynamic controls relevant to the currently selected enabled sensor + graph kind!
unsafe fn update_sc_visibility(hwnd: HWND, st: &SettingsState) {
    let Some(key) = current_sc_key(hwnd, st) else {
        return;
    };
    let g_on = gchk(hwnd, ID_CHK_SC_GRAPH);
    let gs_i = gcmb(hwnd, ID_CMB_SC_GSTYLE).clamp(0, SensorGraphStyle::all().len() as i32 - 1) as usize;
    let gs = SensorGraphStyle::all()[gs_i];
    let hv_i = gcmb(hwnd, ID_CMB_SC_HVAR).clamp(0, HistogramVariant::all().len() as i32 - 1) as usize;
    let hv = HistogramVariant::all()[hv_i];
    let show = |id: usize, vis: bool| {
        let _ = ShowWindow(fc(hwnd, id), if vis { SW_SHOW } else { SW_HIDE });
    };

    let is_hist = gs == SensorGraphStyle::Histogram;
    let is_underlay = matches!(gs, SensorGraphStyle::UnderlayVertical | SensorGraphStyle::UnderlayHorizontal);
    let show_fill = g_on && (is_underlay || (is_hist && matches!(hv, HistogramVariant::FilledArea | HistogramVariant::MiniBars)));
    let show_strk = g_on && (!is_underlay && (!is_hist || matches!(hv, HistogramVariant::FilledArea | HistogramVariant::LineOnly | HistogramVariant::DotPlot)));
    let show_lw = g_on && !is_underlay && (!is_hist || matches!(hv, HistogramVariant::FilledArea | HistogramVariant::LineOnly | HistogramVariant::DotPlot));

    show(ID_LBL_SC_GSTYLE, g_on);
    show(ID_CMB_SC_GSTYLE, g_on);
    show(ID_LBL_SC_HVAR, g_on && is_hist);
    show(ID_CMB_SC_HVAR, g_on && is_hist);
    show(ID_LBL_SC_FILL, show_fill);
    show(ID_EDT_SC_FILL, show_fill);
    show(ID_LBL_SC_STRK, show_strk);
    show(ID_EDT_SC_STRK, show_strk);
    show(ID_LBL_SC_LINEW, show_lw);
    show(ID_EDT_SC_LINEW, show_lw);
    show(ID_LBL_SC_VBAR_W, g_on && gs == SensorGraphStyle::VerticalBar);
    show(ID_EDT_SC_VBAR_W, g_on && gs == SensorGraphStyle::VerticalBar);

    // Sensor-specific dynamic controls
    let is_disk = key == "disk_util" || key == "disk_space";
    show(ID_LBL_SC_DISK_LAY, is_disk);
    show(ID_CMB_SC_DISK_LAY, is_disk);
    show(ID_LBL_SC_DISK_FLT, is_disk);
    show(ID_EDT_SC_DISK_FLT, is_disk);
    show(ID_CHK_SC_BAT_ICON, key == "battery");
    show(ID_CHK_SC_CPU_TINL, key == "cpu");
    show(ID_LBL_SC_RAMFMT, key == "ram");
    show(ID_CMB_SC_RAMFMT, key == "ram");
    show(ID_LBL_SC_GPUFMT, key == "gpu");
    show(ID_CMB_SC_GPUFMT, key == "gpu");
    show(ID_LBL_SC_NETUNIT, key == "net" || key == "net_peak");
    show(ID_CMB_SC_NETUNIT, key == "net" || key == "net_peak");
    show(ID_LBL_SC_PINGHOST, key == "ping");
    show(ID_EDT_SC_PINGHOST, key == "ping");
}

fn is_meter_enabled(cfg: &AppConfig, key: &str) -> bool {
    match key {
        "cpu" => cfg.show_cpu,
        "ram" => cfg.show_ram,
        "gpu" => cfg.show_gpu,
        "net" => cfg.show_net,
        "cpu_temp" => cfg.show_cpu_temp,
        "gpu_temp" => cfg.show_gpu_temp,
        "vram" => cfg.show_vram,
        "cpu_power" => cfg.show_cpu_power,
        "gpu_power" => cfg.show_gpu_power,
        "battery" => cfg.show_battery,
        "disk_util" => cfg.show_disk_util,
        "disk_space" => cfg.show_disk_space,
        "ping" => cfg.show_ping_bar,
        "net_peak" => cfg.show_net_peak,
        "fps" => cfg.show_fps,
        _ => false,
    }
}

unsafe fn populate_presets_combo(hwnd: HWND) {
    let cmb = fc(hwnd, ID_CMB_PRESETS);
    SendMessageW(cmb, windows::Win32::UI::WindowsAndMessaging::CB_RESETCONTENT, WPARAM(0), LPARAM(0));
    let presets = AppConfig::list_presets();
    for p in &presets {
        let hs = HSTRING::from(p.as_str());
        SendMessageW(cmb, CB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
    }
    if !presets.is_empty() {
        scmb(hwnd, ID_CMB_PRESETS, 0);
    }
}

/// Shows ONLY currently enabled meters in their exact display order!
unsafe fn populate_order_list(hwnd: HWND, cfg: &AppConfig, sel: i32) {
    let lb = fc(hwnd, ID_LST_ORDER);
    SendMessageW(lb, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
    let mut count = 0i32;
    let keys = if cfg.meter_serial.is_empty() {
        crate::config::default_meter_serial()
    } else {
        cfg.meter_serial.clone()
    };
    for k in &keys {
        if !is_meter_enabled(cfg, k) {
            continue;
        }
        let label = SENSOR_KEYS.iter().find(|(sk, _)| sk == k).map(|(_, n)| *n).unwrap_or(k.as_str());
        let hs = HSTRING::from(label);
        SendMessageW(lb, LB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
        count += 1;
    }
    if sel >= 0 && count > 0 {
        SendMessageW(lb, LB_SETCURSEL, WPARAM(sel.min(count - 1) as usize), LPARAM(0));
    }
    let _ = InvalidateRect(lb, None, true);
}

unsafe fn populate_excluded_list(hwnd: HWND, list: &[String]) {
    let lb = fc(hwnd, ID_LST_EXCL);
    SendMessageW(lb, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
    for a in list {
        let hs = HSTRING::from(a.as_str());
        SendMessageW(lb, LB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
    }
}

unsafe fn load_sensor_profile_ui(hwnd: HWND, st: &SettingsState) {
    let Some(key) = current_sc_key(hwnd, st) else {
        return;
    };
    let cfg = st.cfg.borrow();
    let prof = cfg.sensor_profiles.get(key).cloned().unwrap_or_default();
    stxt(hwnd, ID_EDT_SC_LABEL, &prof.custom_label);
    stxt(hwnd, ID_EDT_SC_COLOR, &prof.custom_color.map(fmt_hex).unwrap_or_default());
    schk(hwnd, ID_CHK_SC_GRAPH, prof.graph_enabled);
    schk(hwnd, ID_CHK_SC_SHOW_LBL, prof.show_label);
    schk(hwnd, ID_CHK_SC_SHOW_TXT, prof.show_text);
    scmb(hwnd, ID_CMB_SC_GSTYLE, SensorGraphStyle::all().iter().position(|&s| s == prof.graph_style).unwrap_or(0) as i32);
    scmb(hwnd, ID_CMB_SC_HVAR, HistogramVariant::all().iter().position(|&v| v == prof.hist_variant).unwrap_or(0) as i32);
    stxt(hwnd, ID_EDT_SC_FILL, &cfg.graph_fill_alpha.to_string());
    stxt(hwnd, ID_EDT_SC_STRK, &cfg.graph_stroke_alpha.to_string());
    stxt(hwnd, ID_EDT_SC_LINEW, &format!("{:.1}", cfg.graph_line_width));
    stxt(hwnd, ID_EDT_SC_VBAR_W, &format!("{:.0}", cfg.vbar_width));
    scmb(hwnd, ID_CMB_SC_DISK_LAY, DiskLayoutMode::all().iter().position(|&d| d == prof.disk_layout).unwrap_or(0) as i32);
    stxt(hwnd, ID_EDT_SC_DISK_FLT, &prof.disk_filter);
    schk(hwnd, ID_CHK_SC_BAT_ICON, cfg.battery_use_icon);
    schk(hwnd, ID_CHK_SC_CPU_TINL, cfg.show_cpu_temp_inline);
    scmb(hwnd, ID_CMB_SC_RAMFMT, match cfg.ram_format { RamFormat::Percent => 0, RamFormat::UsedGb => 1, RamFormat::UsedTotal => 2, RamFormat::FreeGb => 3 });
    scmb(hwnd, ID_CMB_SC_GPUFMT, match cfg.gpu_format { GpuFormat::Percent => 0, GpuFormat::PercentTemp => 1, GpuFormat::PercentVram => 2, GpuFormat::TempOnly => 3 });
    scmb(hwnd, ID_CMB_SC_NETUNIT, match cfg.net_unit { NetUnit::AutoBytes => 0, NetUnit::KiloBytes => 1, NetUnit::MegaBytes => 2, NetUnit::AutoBits => 3 });
    stxt(hwnd, ID_EDT_SC_PINGHOST, &cfg.ping_host);
    update_sc_visibility(hwnd, st);
}

unsafe fn save_sensor_profile_ui(hwnd: HWND, st: &SettingsState) {
    let Some(key_ref) = current_sc_key(hwnd, st) else {
        return;
    };
    let key = key_ref.to_string();
    let mut cfg = st.cfg.borrow_mut();
    let graph_on = gchk(hwnd, ID_CHK_SC_GRAPH);
    let show_lbl = gchk(hwnd, ID_CHK_SC_SHOW_LBL);
    let show_txt = gchk(hwnd, ID_CHK_SC_SHOW_TXT);
    let entry = cfg.sensor_profiles.entry(key).or_default();
    entry.custom_label = gtxt(hwnd, ID_EDT_SC_LABEL);
    let col_txt = gtxt(hwnd, ID_EDT_SC_COLOR);
    entry.custom_color = if col_txt.is_empty() { None } else { Some(parse_hex(&col_txt, 0x60A5FA)) };
    entry.show_label = show_lbl;
    entry.show_text = show_txt;
    entry.graph_enabled = graph_on;
    let gi = gcmb(hwnd, ID_CMB_SC_GSTYLE).clamp(0, SensorGraphStyle::all().len() as i32 - 1) as usize;
    entry.graph_style = SensorGraphStyle::all()[gi];
    let hvi = gcmb(hwnd, ID_CMB_SC_HVAR).clamp(0, HistogramVariant::all().len() as i32 - 1) as usize;
    entry.hist_variant = HistogramVariant::all()[hvi];
    let di = gcmb(hwnd, ID_CMB_SC_DISK_LAY).clamp(0, DiskLayoutMode::all().len() as i32 - 1) as usize;
    entry.disk_layout = DiskLayoutMode::all()[di];
    entry.disk_filter = gtxt(hwnd, ID_EDT_SC_DISK_FLT);

    // Strictly per-sensor: do NOT touch global cfg.show_mini_graph!
    cfg.graph_fill_alpha = gtxt(hwnd, ID_EDT_SC_FILL).parse().unwrap_or(cfg.graph_fill_alpha);
    cfg.graph_stroke_alpha = gtxt(hwnd, ID_EDT_SC_STRK).parse().unwrap_or(cfg.graph_stroke_alpha);
    cfg.graph_line_width = gtxt(hwnd, ID_EDT_SC_LINEW).parse().unwrap_or(cfg.graph_line_width);
    cfg.vbar_width = gtxt(hwnd, ID_EDT_SC_VBAR_W).parse().unwrap_or(cfg.vbar_width);

    cfg.battery_use_icon = gchk(hwnd, ID_CHK_SC_BAT_ICON);
    cfg.show_cpu_temp_inline = gchk(hwnd, ID_CHK_SC_CPU_TINL);
    cfg.ram_format = match gcmb(hwnd, ID_CMB_SC_RAMFMT) { 1 => RamFormat::UsedGb, 2 => RamFormat::UsedTotal, 3 => RamFormat::FreeGb, _ => RamFormat::Percent };
    cfg.gpu_format = match gcmb(hwnd, ID_CMB_SC_GPUFMT) { 0 => GpuFormat::Percent, 2 => GpuFormat::PercentVram, 3 => GpuFormat::TempOnly, _ => GpuFormat::PercentTemp };
    cfg.net_unit = match gcmb(hwnd, ID_CMB_SC_NETUNIT) { 1 => NetUnit::KiloBytes, 2 => NetUnit::MegaBytes, 3 => NetUnit::AutoBits, _ => NetUnit::AutoBytes };
    let ph = gtxt(hwnd, ID_EDT_SC_PINGHOST);
    if !ph.is_empty() { cfg.ping_host = ph; }

    let _ = cfg.save();
    drop(cfg);
    let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
}

unsafe fn populate_from_config(hwnd: HWND, st: &SettingsState) {
    let cfg = st.cfg.borrow();
    schk(hwnd, ID_CHK_AUTOSTART, autostart::is_enabled());
    schk(hwnd, ID_CHK_HIDE_FS, cfg.hide_fullscreen);
    schk(hwnd, ID_CHK_LOCK, cfg.lock_position);
    schk(hwnd, ID_CHK_CLICKTHROUGH, cfg.click_through);
    schk(hwnd, ID_CHK_TRAY, cfg.show_tray_icon);
    schk(hwnd, ID_CHK_TOPMOST, cfg.keep_topmost);
    scmb(hwnd, ID_CMB_DOCK, match cfg.dock_mode { DockMode::AutoDockRight => 0, DockMode::AutoDockLeft => 1, DockMode::Floating => 2, DockMode::Desktop => 3 });
    stxt(hwnd, ID_EDT_OFFX, &cfg.offset_x.to_string());
    stxt(hwnd, ID_EDT_OFFY, &cfg.offset_y.to_string());
    stxt(hwnd, ID_EDT_HEIGHT, &cfg.custom_height.to_string());
    scmb(hwnd, ID_CMB_REFRESH, match cfg.refresh_ms { 0..=350 => 0, 351..=750 => 1, 751..=1500 => 2, _ => 3 });
    scmb(hwnd, ID_CMB_SMOOTH, if cfg.smoothing < 0.05 { 0 } else if cfg.smoothing < 0.35 { 1 } else if cfg.smoothing < 0.55 { 2 } else { 3 });
    let act_i = |a: ClickAction| match a { ClickAction::Popup => 0, ClickAction::TaskManager => 1, ClickAction::Settings => 2, ClickAction::ResetNet => 3, ClickAction::None => 4 };
    scmb(hwnd, ID_CMB_LCLICK, act_i(cfg.left_click));
    scmb(hwnd, ID_CMB_DCLICK, act_i(cfg.double_click));
    populate_excluded_list(hwnd, &cfg.excluded_apps);

    // Tab 1
    schk(hwnd, ID_CHK_CPU, cfg.show_cpu);
    schk(hwnd, ID_CHK_RAM, cfg.show_ram);
    schk(hwnd, ID_CHK_GPU, cfg.show_gpu);
    schk(hwnd, ID_CHK_NET, cfg.show_net);
    schk(hwnd, ID_CHK_NET_PEAK, cfg.show_net_peak);
    schk(hwnd, ID_CHK_PINGBAR, cfg.show_ping_bar);
    schk(hwnd, ID_CHK_M_CTEMP, cfg.show_cpu_temp);
    schk(hwnd, ID_CHK_M_GTEMP, cfg.show_gpu_temp);
    schk(hwnd, ID_CHK_M_VRAM, cfg.show_vram);
    schk(hwnd, ID_CHK_M_CPWR, cfg.show_cpu_power);
    schk(hwnd, ID_CHK_M_GPWR, cfg.show_gpu_power);
    schk(hwnd, ID_CHK_M_BAT, cfg.show_battery);
    schk(hwnd, ID_CHK_M_DSK_UTIL, cfg.show_disk_util);
    schk(hwnd, ID_CHK_M_DSK_SPC, cfg.show_disk_space);
    schk(hwnd, ID_CHK_M_FPS, cfg.show_fps);
    populate_order_list(hwnd, &cfg, 0);
    populate_presets_combo(hwnd);
    scmb(hwnd, ID_CMB_GPUADAPT, if cfg.gpu_adapter_index < 0 { 0 } else { cfg.gpu_adapter_index + 1 });
    let ni = if cfg.net_adapter.is_empty() { 0 } else { st.nets.iter().position(|n| n.id == cfg.net_adapter).map(|i| i as i32 + 1).unwrap_or(0) };
    scmb(hwnd, ID_CMB_NETADAPT, ni);
    scmb(hwnd, ID_CMB_TEMP_UNIT, if cfg.temp_fahrenheit { 1 } else { 0 });
    scmb(hwnd, ID_CMB_DECIMALS, cfg.decimals as i32);

    // Tab 3
    scmb(hwnd, ID_CMB_STYLE, DisplayStyle::all().iter().position(|&s| s == cfg.style).unwrap_or(0) as i32);
    scmb(hwnd, ID_CMB_THEME, ThemePreset::all().iter().position(|&t| t == cfg.theme).unwrap_or(0) as i32);
    let fonts = ["Segoe UI Variable Text", "Segoe UI", "Cascadia Mono", "Consolas", "Bahnschrift", "Calibri"];
    scmb(hwnd, ID_CMB_FONT, fonts.iter().position(|&fnm| fnm.eq_ignore_ascii_case(&cfg.font_family)).unwrap_or(0) as i32);
    stxt(hwnd, ID_EDT_FSIZE, &format!("{:.1}", cfg.font_size));
    stxt(hwnd, ID_EDT_LSIZE, &format!("{:.1}", cfg.label_size));
    schk(hwnd, ID_CHK_BOLD, cfg.font_bold);
    schk(hwnd, ID_CHK_STATIC_W, cfg.static_width);
    stxt(hwnd, ID_EDT_RADIUS, &format!("{:.0}", cfg.corner_radius));
    stxt(hwnd, ID_EDT_PADX, &format!("{:.0}", cfg.padding_x));
    stxt(hwnd, ID_EDT_GAP, &format!("{:.0}", cfg.metric_gap));
    schk(hwnd, ID_CHK_SEPS, cfg.show_separators);
    schk(hwnd, ID_CHK_DOTS, cfg.show_accent_dots);
    schk(hwnd, ID_CHK_POPUP_MATCH, cfg.popup_match_theme);
    schk(hwnd, ID_CHK_POPUP_CLICKS, cfg.show_click_count);
    schk(hwnd, ID_CHK_POPUP_SCREEN, cfg.show_screen_time);
    stxt(hwnd, ID_EDT_VBAR_W, &format!("{:.0}", cfg.vbar_width));
    schk(hwnd, ID_CHK_VBAR_VALS, cfg.vbar_show_values);
    schk(hwnd, ID_CHK_VBAR_ROUND, cfg.vbar_rounded);
    schk(hwnd, ID_CHK_G_MASTER, cfg.show_mini_graph);
    scmb(hwnd, ID_CMB_G_MODE, MiniGraphMode::all().iter().position(|&m| m == cfg.mini_graph_mode).unwrap_or(1) as i32);
    stxt(hwnd, ID_EDT_G_GAP, &format!("{:.1}", cfg.graph_gap));
    stxt(hwnd, ID_EDT_G_WIDTH, &format!("{:.0}", cfg.graph_width));
    stxt(hwnd, ID_EDT_G_LINEW, &format!("{:.1}", cfg.graph_line_width));
    stxt(hwnd, ID_EDT_G_FILL_A, &cfg.graph_fill_alpha.to_string());
    stxt(hwnd, ID_EDT_G_STRK_A, &cfg.graph_stroke_alpha.to_string());
    schk(hwnd, ID_CHK_G_FRAME, cfg.graph_show_frame);

    // Tab 4: Master Opacity + BG Opacity sliders + colors
    let c = cfg.effective_colors();
    SendMessageW(fc(hwnd, ID_SLD_MASTER_ALPHA), TBM_SETPOS, WPARAM(1), LPARAM(cfg.master_alpha as isize));
    stxt(hwnd, ID_LBL_MASTER_ALPHA, &format!("{}%", (cfg.master_alpha as f32 / 255.0 * 100.0).round() as u32));
    SendMessageW(fc(hwnd, ID_SLD_BG_ALPHA), TBM_SETPOS, WPARAM(1), LPARAM(c.bg_alpha as isize));
    stxt(hwnd, ID_LBL_BG_ALPHA, &format!("{}%", (c.bg_alpha as f32 / 255.0 * 100.0).round() as u32));
    stxt(hwnd, ID_EDT_COL_BG, &fmt_hex(c.background));
    stxt(hwnd, ID_EDT_COL_BGA, &c.bg_alpha.to_string());
    stxt(hwnd, ID_EDT_COL_BORDER, &fmt_hex(c.border));
    stxt(hwnd, ID_EDT_COL_BORDERA, &c.border_alpha.to_string());
    stxt(hwnd, ID_EDT_COL_TEXT, &fmt_hex(c.text));
    stxt(hwnd, ID_EDT_COL_LABEL, &fmt_hex(c.label));
    stxt(hwnd, ID_EDT_COL_WARN, &fmt_hex(c.warn));
    stxt(hwnd, ID_EDT_COL_CRIT, &fmt_hex(c.crit));
    schk(hwnd, ID_CHK_THRESH, cfg.threshold_coloring);
    stxt(hwnd, ID_EDT_WARN, &format!("{:.0}", cfg.warn_threshold));
    stxt(hwnd, ID_EDT_CRIT, &format!("{:.0}", cfg.crit_threshold));
}

unsafe fn apply_to_config(hwnd: HWND, st: &SettingsState, include_custom_colors: bool) {
    let mut cfg = st.cfg.borrow_mut();
    let auto = gchk(hwnd, ID_CHK_AUTOSTART);
    if auto != autostart::is_enabled() { let _ = autostart::set_enabled(auto); }
    cfg.start_with_windows = auto;
    cfg.hide_fullscreen = gchk(hwnd, ID_CHK_HIDE_FS);
    cfg.lock_position = gchk(hwnd, ID_CHK_LOCK);
    cfg.click_through = gchk(hwnd, ID_CHK_CLICKTHROUGH);
    cfg.show_tray_icon = gchk(hwnd, ID_CHK_TRAY);
    cfg.keep_topmost = gchk(hwnd, ID_CHK_TOPMOST);
    cfg.dock_mode = match gcmb(hwnd, ID_CMB_DOCK) { 1 => DockMode::AutoDockLeft, 2 => DockMode::Floating, 3 => DockMode::Desktop, _ => DockMode::AutoDockRight };
    cfg.offset_x = gtxt(hwnd, ID_EDT_OFFX).parse().unwrap_or(cfg.offset_x);
    cfg.offset_y = gtxt(hwnd, ID_EDT_OFFY).parse().unwrap_or(cfg.offset_y);
    cfg.custom_height = gtxt(hwnd, ID_EDT_HEIGHT).parse().unwrap_or(cfg.custom_height);
    cfg.refresh_ms = match gcmb(hwnd, ID_CMB_REFRESH) { 0 => 250, 1 => 500, 3 => 2000, _ => 1000 };
    cfg.smoothing = match gcmb(hwnd, ID_CMB_SMOOTH) { 0 => 0.0, 1 => 0.25, 2 => 0.45, _ => 0.65 };
    let idx_a = |i: i32| match i { 0 => ClickAction::Popup, 1 => ClickAction::TaskManager, 2 => ClickAction::Settings, 3 => ClickAction::ResetNet, _ => ClickAction::None };
    cfg.left_click = idx_a(gcmb(hwnd, ID_CMB_LCLICK));
    cfg.double_click = idx_a(gcmb(hwnd, ID_CMB_DCLICK));

    cfg.show_cpu = gchk(hwnd, ID_CHK_CPU);
    cfg.show_ram = gchk(hwnd, ID_CHK_RAM);
    cfg.show_gpu = gchk(hwnd, ID_CHK_GPU);
    cfg.show_net = gchk(hwnd, ID_CHK_NET);
    cfg.show_net_peak = gchk(hwnd, ID_CHK_NET_PEAK);
    cfg.show_ping_bar = gchk(hwnd, ID_CHK_PINGBAR);
    cfg.enable_ping = cfg.show_ping_bar;
    cfg.show_cpu_temp = gchk(hwnd, ID_CHK_M_CTEMP);
    cfg.show_gpu_temp = gchk(hwnd, ID_CHK_M_GTEMP);
    cfg.show_vram = gchk(hwnd, ID_CHK_M_VRAM);
    cfg.show_cpu_power = gchk(hwnd, ID_CHK_M_CPWR);
    cfg.show_gpu_power = gchk(hwnd, ID_CHK_M_GPWR);
    cfg.show_battery = gchk(hwnd, ID_CHK_M_BAT);
    cfg.show_disk_util = gchk(hwnd, ID_CHK_M_DSK_UTIL);
    cfg.show_disk_space = gchk(hwnd, ID_CHK_M_DSK_SPC);
    cfg.show_fps = gchk(hwnd, ID_CHK_M_FPS);
    let gi = gcmb(hwnd, ID_CMB_GPUADAPT);
    cfg.gpu_adapter_index = if gi <= 0 { -1 } else { gi - 1 };
    let ni = gcmb(hwnd, ID_CMB_NETADAPT);
    cfg.net_adapter = if ni <= 0 { String::new() } else { st.nets.get((ni - 1) as usize).map(|n| n.id.clone()).unwrap_or_default() };
    cfg.temp_fahrenheit = gcmb(hwnd, ID_CMB_TEMP_UNIT) == 1;
    cfg.decimals = gcmb(hwnd, ID_CMB_DECIMALS).clamp(0, 1) as u8;

    let si = gcmb(hwnd, ID_CMB_STYLE).clamp(0, DisplayStyle::all().len() as i32 - 1) as usize;
    cfg.style = DisplayStyle::all()[si];
    let ti = gcmb(hwnd, ID_CMB_THEME).clamp(0, ThemePreset::all().len() as i32 - 1) as usize;
    cfg.theme = ThemePreset::all()[ti];
    let fonts = ["Segoe UI Variable Text", "Segoe UI", "Cascadia Mono", "Consolas", "Bahnschrift", "Calibri"];
    cfg.font_family = fonts[gcmb(hwnd, ID_CMB_FONT).clamp(0, fonts.len() as i32 - 1) as usize].into();
    cfg.font_size = gtxt(hwnd, ID_EDT_FSIZE).parse().unwrap_or(cfg.font_size);
    cfg.label_size = gtxt(hwnd, ID_EDT_LSIZE).parse().unwrap_or(cfg.label_size);
    cfg.font_bold = gchk(hwnd, ID_CHK_BOLD);
    cfg.static_width = gchk(hwnd, ID_CHK_STATIC_W);
    cfg.corner_radius = gtxt(hwnd, ID_EDT_RADIUS).parse().unwrap_or(cfg.corner_radius);
    cfg.padding_x = gtxt(hwnd, ID_EDT_PADX).parse().unwrap_or(cfg.padding_x);
    cfg.metric_gap = gtxt(hwnd, ID_EDT_GAP).parse().unwrap_or(cfg.metric_gap);
    cfg.show_separators = gchk(hwnd, ID_CHK_SEPS);
    cfg.show_accent_dots = gchk(hwnd, ID_CHK_DOTS);
    cfg.popup_match_theme = gchk(hwnd, ID_CHK_POPUP_MATCH);
    cfg.show_click_count = gchk(hwnd, ID_CHK_POPUP_CLICKS);
    cfg.show_screen_time = gchk(hwnd, ID_CHK_POPUP_SCREEN);
    let gm_i = gcmb(hwnd, ID_CMB_G_MODE).clamp(0, MiniGraphMode::all().len() as i32 - 1) as usize;
    cfg.mini_graph_mode = MiniGraphMode::all()[gm_i];
    cfg.graph_gap = gtxt(hwnd, ID_EDT_G_GAP).parse().unwrap_or(cfg.graph_gap);
    cfg.graph_width = gtxt(hwnd, ID_EDT_G_WIDTH).parse().unwrap_or(cfg.graph_width);
    cfg.graph_show_frame = gchk(hwnd, ID_CHK_G_FRAME);

    cfg.threshold_coloring = gchk(hwnd, ID_CHK_THRESH);
    cfg.warn_threshold = gtxt(hwnd, ID_EDT_WARN).parse().unwrap_or(cfg.warn_threshold);
    cfg.crit_threshold = gtxt(hwnd, ID_EDT_CRIT).parse().unwrap_or(cfg.crit_threshold);
    if include_custom_colors || cfg.theme == ThemePreset::Custom {
        cfg.colors.background = parse_hex(&gtxt(hwnd, ID_EDT_COL_BG), cfg.colors.background);
        cfg.colors.bg_alpha = gtxt(hwnd, ID_EDT_COL_BGA).parse().unwrap_or(cfg.colors.bg_alpha);
        cfg.colors.border = parse_hex(&gtxt(hwnd, ID_EDT_COL_BORDER), cfg.colors.border);
        cfg.colors.border_alpha = gtxt(hwnd, ID_EDT_COL_BORDERA).parse().unwrap_or(cfg.colors.border_alpha);
        cfg.colors.text = parse_hex(&gtxt(hwnd, ID_EDT_COL_TEXT), cfg.colors.text);
        cfg.colors.label = parse_hex(&gtxt(hwnd, ID_EDT_COL_LABEL), cfg.colors.label);
        cfg.colors.warn = parse_hex(&gtxt(hwnd, ID_EDT_COL_WARN), cfg.colors.warn);
        cfg.colors.crit = parse_hex(&gtxt(hwnd, ID_EDT_COL_CRIT), cfg.colors.crit);
        if include_custom_colors { cfg.theme = ThemePreset::Custom; }
    }

    cfg.sanitize();
    let _ = cfg.save();
    drop(cfg);
    let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
}

unsafe extern "system" fn settings_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let ptr = cs.lpCreateParams as *mut SettingsState;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
            build_ui(hwnd, &mut *ptr);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
            let _ = SetBkMode(hdc, TRANSPARENT);
            LRESULT(GetStockObject(WHITE_BRUSH).0 as isize)
        }
        WM_DRAWITEM_MSG => {
            let dis = &*(lparam.0 as *const DrawItemStruct);
            if dis.ctl_id as usize == ID_BTN_FEEDBACK {
                let pressed = (dis.item_state & ODS_SELECTED_FLAG) != 0;
                let bg = if pressed { COLORREF(0x00BD561D) } else { COLORREF(0x00EB6325) }; // #2563EB accent blue (BGR)
                let brd = COLORREF(0x00D84E1D);
                let bg_clear = CreateSolidBrush(COLORREF(0x00FFFFFF));
                FillRect(dis.hdc, &dis.rc_item, bg_clear);
                let _ = DeleteObject(bg_clear);
                let br = CreateSolidBrush(bg);
                let pn = CreatePen(PS_SOLID, 1, brd);
                let ob = SelectObject(dis.hdc, br);
                let op = SelectObject(dis.hdc, pn);
                let _ = RoundRect(dis.hdc, dis.rc_item.left, dis.rc_item.top, dis.rc_item.right, dis.rc_item.bottom, 6, 6);
                SelectObject(dis.hdc, ob);
                SelectObject(dis.hdc, op);
                let _ = DeleteObject(br);
                let _ = DeleteObject(pn);
                let _ = SetBkMode(dis.hdc, TRANSPARENT);
                let _ = SetTextColor(dis.hdc, COLORREF(0x00FFFFFF));
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
                if !ptr.is_null() {
                    let of = SelectObject(dis.hdc, (*ptr).font);
                    let mut rc = dis.rc_item;
                    let mut lbl: Vec<u16> = "Feedback / Bug".encode_utf16().collect();
                    DrawTextW(dis.hdc, &mut lbl, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    SelectObject(dis.hdc, of);
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_HSCROLL => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
            if !ptr.is_null() {
                let st = &*ptr;
                if !st.loading {
                    let src = HWND(lparam.0 as *mut _);
                    if src == fc(hwnd, ID_SLD_MASTER_ALPHA) {
                        let pos = SendMessageW(src, TBM_GETPOS, WPARAM(0), LPARAM(0)).0.clamp(25, 255) as u8;
                        stxt(hwnd, ID_LBL_MASTER_ALPHA, &format!("{}%", (pos as f32 / 255.0 * 100.0).round() as u32));
                        let mut cfg = st.cfg.borrow_mut();
                        cfg.master_alpha = pos;
                        let _ = cfg.save();
                        drop(cfg);
                        let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                    } else if src == fc(hwnd, ID_SLD_BG_ALPHA) {
                        let pos = SendMessageW(src, TBM_GETPOS, WPARAM(0), LPARAM(0)).0.clamp(0, 255) as u8;
                        stxt(hwnd, ID_LBL_BG_ALPHA, &format!("{}%", (pos as f32 / 255.0 * 100.0).round() as u32));
                        stxt(hwnd, ID_EDT_COL_BGA, &pos.to_string());
                        let mut cfg = st.cfg.borrow_mut();
                        let mut eff = cfg.effective_colors();
                        eff.bg_alpha = pos;
                        cfg.colors = eff;
                        cfg.theme = ThemePreset::Custom;
                        let _ = cfg.save();
                        drop(cfg);
                        let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                    }
                }
            }
            LRESULT(0)
        }
        WM_NOTIFY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
            if !ptr.is_null() {
                let st = &mut *ptr;
                let nm = &*(lparam.0 as *const windows::Win32::UI::Controls::NMHDR);
                if nm.hwndFrom == st.tab_hwnd && nm.code == TCN_SELCHANGE {
                    let sel = SendMessageW(st.tab_hwnd, TCM_GETCURSEL, WPARAM(0), LPARAM(0)).0 as usize;
                    show_tab_page(hwnd, st, sel);
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
            if !ptr.is_null() {
                let st = &mut *ptr;
                if st.loading { return DefWindowProcW(hwnd, msg, wparam, lparam); }
                let id = wparam.0 & 0xFFFF;
                let notif = (wparam.0 >> 16) & 0xFFFF;

                if id >= ID_PICK_BASE && id < ID_PICK_BASE + PICK_TARGETS.len() {
                    if pick_color_into(hwnd, st, PICK_TARGETS[id - ID_PICK_BASE]) {
                        apply_to_config(hwnd, st, true);
                    }
                    return LRESULT(0);
                }

                match id {
                    ID_CMB_SC_PICK if notif == 1 => {
                        st.loading = true;
                        load_sensor_profile_ui(hwnd, st);
                        st.loading = false;
                    }
                    ID_BTN_SC_PICK => {
                        if pick_color_into(hwnd, st, ID_EDT_SC_COLOR) {
                            save_sensor_profile_ui(hwnd, st);
                        }
                    }
                    ID_BTN_SC_CLEAR_COL => {
                        stxt(hwnd, ID_EDT_SC_COLOR, "");
                        save_sensor_profile_ui(hwnd, st);
                    }
                    ID_BTN_SC_SAVE => save_sensor_profile_ui(hwnd, st),
                    ID_BTN_ORD_UP | ID_BTN_ORD_DN => {
                        let lb = fc(hwnd, ID_LST_ORDER);
                        let vis_sel = SendMessageW(lb, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0 as i32;
                        let mut cfg = st.cfg.borrow_mut();
                        // Map visible enabled index -> actual indices inside cfg.meter_serial
                        let enabled_idxs: Vec<usize> = cfg
                            .meter_serial
                            .iter()
                            .enumerate()
                            .filter(|(_, k)| is_meter_enabled(&cfg, k))
                            .map(|(i, _)| i)
                            .collect();
                        if vis_sel >= 0 && (vis_sel as usize) < enabled_idxs.len() {
                            let target_vis = if id == ID_BTN_ORD_UP {
                                (vis_sel - 1).max(0) as usize
                            } else {
                                (vis_sel + 1).min(enabled_idxs.len() as i32 - 1) as usize
                            };
                            if target_vis != vis_sel as usize {
                                let a = enabled_idxs[vis_sel as usize];
                                let b = enabled_idxs[target_vis];
                                cfg.meter_serial.swap(a, b);
                                let _ = cfg.save();
                                let snap_cfg = cfg.clone();
                                drop(cfg);
                                populate_order_list(hwnd, &snap_cfg, target_vis as i32);
                                let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                            }
                        }
                    }
                    ID_BTN_PRESET_SAVE => {
                        let name = gtxt(hwnd, ID_EDT_PRESET_NAME);
                        if !name.is_empty() {
                            let _ = st.cfg.borrow().save_preset(&name);
                            populate_presets_combo(hwnd);
                            stxt(hwnd, ID_EDT_PRESET_NAME, "");
                        }
                    }
                    ID_BTN_PRESET_LOAD => {
                        let sel = gcmb(hwnd, ID_CMB_PRESETS);
                        let presets = AppConfig::list_presets();
                        if let Some(name) = presets.get(sel.max(0) as usize) {
                            if let Ok(loaded) = AppConfig::load_preset(name) {
                                *st.cfg.borrow_mut() = loaded;
                                let _ = st.cfg.borrow().save();
                                st.loading = true;
                                populate_from_config(hwnd, st);
                                load_sensor_profile_ui(hwnd, st);
                                st.loading = false;
                                let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                            }
                        }
                    }
                    ID_BTN_PRESET_DEL => {
                        let sel = gcmb(hwnd, ID_CMB_PRESETS);
                        let presets = AppConfig::list_presets();
                        if let Some(name) = presets.get(sel.max(0) as usize) {
                            AppConfig::delete_preset(name);
                            populate_presets_combo(hwnd);
                        }
                    }
                    ID_BTN_APPLY => {
                        let sel_tab = SendMessageW(st.tab_hwnd, TCM_GETCURSEL, WPARAM(0), LPARAM(0)).0;
                        if sel_tab == 2 { save_sensor_profile_ui(hwnd, st); }
                        apply_to_config(hwnd, st, sel_tab == 4);
                        st.loading = true;
                        populate_from_config(hwnd, st);
                        st.loading = false;
                    }
                    ID_BTN_RESET_NET => { let _ = PostMessageW(st.owner, WM_RESET_NET_REQ, WPARAM(0), LPARAM(0)); }
                    ID_BTN_OPEN_NETMGR => { let _ = PostMessageW(st.owner, WM_OPEN_NETMGR_REQ, WPARAM(0), LPARAM(0)); }
                    ID_BTN_FEEDBACK => { crate::feedback::open_feedback_window(hwnd, &st.cfg); }
                    ID_BTN_EXCL_ADD => {
                        let txt = gtxt(hwnd, ID_EDT_EXCL_INPUT);
                        if !txt.is_empty() {
                            let mut cfg = st.cfg.borrow_mut();
                            let norm = txt.to_ascii_lowercase();
                            if !cfg.excluded_apps.iter().any(|a| a.to_ascii_lowercase() == norm) {
                                cfg.excluded_apps.push(txt);
                                let _ = cfg.save();
                            }
                            let list = cfg.excluded_apps.clone();
                            drop(cfg);
                            populate_excluded_list(hwnd, &list);
                            stxt(hwnd, ID_EDT_EXCL_INPUT, "");
                            let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                        }
                    }
                    ID_BTN_EXCL_DEL => {
                        let lb = fc(hwnd, ID_LST_EXCL);
                        let sel = SendMessageW(lb, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0 as i32;
                        if sel >= 0 {
                            let mut cfg = st.cfg.borrow_mut();
                            if (sel as usize) < cfg.excluded_apps.len() {
                                cfg.excluded_apps.remove(sel as usize);
                                let _ = cfg.save();
                            }
                            let list = cfg.excluded_apps.clone();
                            drop(cfg);
                            SendMessageW(lb, LB_DELETESTRING, WPARAM(sel as usize), LPARAM(0));
                            populate_excluded_list(hwnd, &list);
                            let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                        }
                    }
                    ID_BTN_RESET => {
                        *st.cfg.borrow_mut() = AppConfig::default();
                        let _ = st.cfg.borrow().save();
                        st.loading = true;
                        populate_from_config(hwnd, st);
                        load_sensor_profile_ui(hwnd, st);
                        st.loading = false;
                        let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                    }
                    ID_BTN_FOLDER => {
                        let dir = AppConfig::config_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = ShellExecuteW(hwnd, w!("open"), &HSTRING::from(dir.to_string_lossy().into_owned()), None, None, SW_SHOW);
                    }
                    ID_BTN_EXPORT => {
                        let out = AppConfig::config_dir().join("tmonitor_export.json");
                        let _ = st.cfg.borrow().export_to(&out);
                        let _ = ShellExecuteW(hwnd, w!("open"), w!("explorer.exe"), &HSTRING::from(format!("/select,\"{}\"", out.display())), None, SW_SHOW);
                    }
                    ID_BTN_IMPORT => {
                        let path = AppConfig::config_dir().join("tmonitor_export.json");
                        if let Ok(imported) = AppConfig::import_from(&path) {
                            *st.cfg.borrow_mut() = imported;
                            let _ = st.cfg.borrow().save();
                            st.loading = true;
                            populate_from_config(hwnd, st);
                            load_sensor_profile_ui(hwnd, st);
                            st.loading = false;
                            let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                        }
                    }
                    ID_BTN_CLOSE => { let _ = DestroyWindow(hwnd); }
                    _ if notif == 0 || notif == 1 => {
                        if matches!(
                            id,
                            ID_CHK_AUTOSTART | ID_CHK_HIDE_FS | ID_CHK_LOCK | ID_CHK_CLICKTHROUGH
                                | ID_CHK_TRAY | ID_CHK_TOPMOST | ID_CHK_CPU | ID_CHK_RAM
                                | ID_CHK_GPU | ID_CHK_NET | ID_CHK_NET_PEAK | ID_CHK_PINGBAR
                                | ID_CHK_M_CTEMP | ID_CHK_M_GTEMP | ID_CHK_M_VRAM
                                | ID_CHK_M_CPWR | ID_CHK_M_GPWR | ID_CHK_M_BAT | ID_CHK_M_DSK_UTIL
                                | ID_CHK_M_DSK_SPC | ID_CHK_M_FPS | ID_CHK_BOLD | ID_CHK_STATIC_W | ID_CHK_SEPS
                                | ID_CHK_DOTS | ID_CHK_POPUP_MATCH | ID_CHK_POPUP_CLICKS
                                | ID_CHK_POPUP_SCREEN | ID_CHK_VBAR_VALS | ID_CHK_VBAR_ROUND
                                | ID_CHK_G_MASTER | ID_CHK_G_FRAME | ID_CHK_THRESH
                                | ID_CMB_DOCK | ID_CMB_REFRESH | ID_CMB_SMOOTH | ID_CMB_LCLICK
                                | ID_CMB_DCLICK | ID_CMB_GPUADAPT | ID_CMB_NETADAPT | ID_CMB_TEMP_UNIT
                                | ID_CMB_DECIMALS | ID_CMB_STYLE | ID_CMB_THEME | ID_CMB_FONT
                                | ID_CMB_G_MODE
                        ) {
                            apply_to_config(hwnd, st, false);
                            // Keep Enabled Meter Order listbox in sync when any meter checkbox toggles!
                            if matches!(
                                id,
                                ID_CHK_CPU | ID_CHK_RAM | ID_CHK_GPU | ID_CHK_NET | ID_CHK_NET_PEAK
                                    | ID_CHK_PINGBAR | ID_CHK_M_CTEMP | ID_CHK_M_GTEMP | ID_CHK_M_VRAM
                                    | ID_CHK_M_CPWR | ID_CHK_M_GPWR | ID_CHK_M_BAT | ID_CHK_M_DSK_UTIL
                                    | ID_CHK_M_DSK_SPC | ID_CHK_M_FPS
                            ) {
                                let snap_cfg = st.cfg.borrow().clone();
                                populate_order_list(hwnd, &snap_cfg, 0);
                                st.loading = true;
                                populate_sc_picker(hwnd, st);
                                st.loading = false;
                            }
                            if id == ID_CMB_STYLE {
                                // Initialize per-sensor graph flags for the chosen mode,
                                // while keeping every sensor freely customizable in Sensor Config!
                                let mut cfg = st.cfg.borrow_mut();
                                let mode = cfg.style;
                                let want_hist = mode == DisplayStyle::Sparkline;
                                cfg.show_mini_graph = want_hist;
                                let keys: Vec<String> = if cfg.meter_serial.is_empty() {
                                    crate::config::default_meter_serial()
                                } else {
                                    cfg.meter_serial.clone()
                                };
                                for k in keys {
                                    let entry = cfg.sensor_profiles.entry(k).or_default();
                                    entry.graph_enabled = want_hist;
                                    if want_hist {
                                        entry.graph_style = SensorGraphStyle::Histogram;
                                    }
                                }
                                let _ = cfg.save();
                                drop(cfg);
                                st.loading = true;
                                load_sensor_profile_ui(hwnd, st);
                                st.loading = false;
                                let _ = PostMessageW(st.owner, WM_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
                            }
                            if id == ID_CMB_THEME {
                                st.loading = true;
                                populate_from_config(hwnd, st);
                                st.loading = false;
                            }
                        } else if matches!(
                            id,
                            ID_CHK_SC_GRAPH | ID_CHK_SC_SHOW_LBL | ID_CHK_SC_SHOW_TXT | ID_CHK_SC_BAT_ICON | ID_CHK_SC_CPU_TINL
                                | ID_CMB_SC_GSTYLE | ID_CMB_SC_HVAR | ID_CMB_SC_DISK_LAY
                                | ID_CMB_SC_RAMFMT | ID_CMB_SC_GPUFMT | ID_CMB_SC_NETUNIT
                        ) {
                            save_sensor_profile_ui(hwnd, st);
                            update_sc_visibility(hwnd, st);
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => { let _ = DestroyWindow(hwnd); LRESULT(0) }
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = Box::from_raw(ptr);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
