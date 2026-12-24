use std::cell::RefCell;
use std::rc::Rc;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, DeleteObject, EnumDisplaySettingsW, GetStockObject, SetBkMode, DEVMODEW,
    ENUM_CURRENT_SETTINGS, HBRUSH, HFONT, TRANSPARENT, WHITE_BRUSH,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItem, GetWindowLongPtrW,
    GetWindowTextW, IsWindow, LoadCursorW, RegisterClassW, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowTextW, ShowWindow, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX,
    BS_PUSHBUTTON, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, ES_AUTOHSCROLL,
    ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, ES_WANTRETURN, GWLP_USERDATA, HMENU, ICON_BIG,
    ICON_SMALL, IDC_ARROW, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORSTATIC,
    WM_DESTROY, WM_SETFONT, WM_SETICON, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_OVERLAPPED,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::config::AppConfig;
use crate::settings::load_embedded_icon;

/// Paste your Google Form viewform URL and optional pre-fill entry IDs here:
/// Example:
///   GOOGLE_FORM_URL = "https://docs.google.com/forms/d/e/1FAIpQL.../viewform"
///   ENTRY_TYPE      = "entry.111111111"
///   ENTRY_SUMMARY   = "entry.222222222"
///   ENTRY_DETAILS   = "entry.333333333"
///   ENTRY_SYSINFO   = "entry.444444444"
pub const GOOGLE_FORM_URL: &str = "";
pub const ENTRY_TYPE: &str = "";
pub const ENTRY_SUMMARY: &str = "";
pub const ENTRY_DETAILS: &str = "";
pub const ENTRY_SYSINFO: &str = "";

const REPO_ISSUES_URL: &str = "https://github.com/tsid001/Tmonitor/issues/new";

const ID_FB_TYPE: usize = 4101;
const ID_FB_TITLE: usize = 4102;
const ID_FB_BODY: usize = 4103;
const ID_FB_SYSINFO: usize = 4104;
const ID_FB_PREVIEW: usize = 4105;
const ID_FB_FORM: usize = 4106;
const ID_FB_COPY: usize = 4107;
const ID_FB_GITHUB: usize = 4108;
const ID_FB_CLOSE: usize = 4109;
const ID_FB_STATUS: usize = 4110;

struct FeedbackState {
    font: HFONT,
    font_mono: HFONT,
    sysinfo_text: String,
}

impl Drop for FeedbackState {
    fn drop(&mut self) {
        unsafe {
            if !self.font.0.is_null() {
                let _ = DeleteObject(self.font);
            }
            if !self.font_mono.0.is_null() {
                let _ = DeleteObject(self.font_mono);
            }
        }
    }
}

/// Strictly anonymous, minimal diagnostics — NO username, NO hostname, NO IP, NO file paths, NO history.
pub fn build_anonymous_sysinfo(cfg: &AppConfig, hwnd: HWND) -> String {
    let os_ver = read_os_build();
    let hz = read_display_hz();
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let enabled = count_enabled_sensors(cfg);
    let mut lines = vec![
        format!("Tmonitor: v{}", env!("CARGO_PKG_VERSION")),
        format!("OS: {os_ver}"),
        format!("Display: {hz} Hz · {dpi} DPI"),
        format!("Layout: {} · {} · {}", cfg.style.name(), cfg.theme.name(), cfg.dock_mode.name()),
        format!("Sensors enabled: {enabled}"),
    ];
    if cfg.temp_fahrenheit {
        lines.push("Units: Fahrenheit".into());
    }
    lines.join("\r\n")
}

fn read_os_build() -> String {
    #[repr(C)]
    struct OsVersionInfo {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }
    type RtlGetVersionFn = unsafe extern "system" fn(*mut OsVersionInfo) -> i32;
    unsafe {
        if let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) {
            if let Some(proc_) = GetProcAddress(ntdll, windows::core::s!("RtlGetVersion")) {
                let f: RtlGetVersionFn = std::mem::transmute(proc_);
                let mut info = OsVersionInfo {
                    dw_os_version_info_size: std::mem::size_of::<OsVersionInfo>() as u32,
                    dw_major_version: 0,
                    dw_minor_version: 0,
                    dw_build_number: 0,
                    dw_platform_id: 0,
                    sz_csd_version: [0; 128],
                };
                if f(&mut info) == 0 {
                    let kind = if info.dw_build_number >= 22000 { "Windows 11" } else { "Windows 10" };
                    return format!("{kind} ({}.{}.{})", info.dw_major_version, info.dw_minor_version, info.dw_build_number);
                }
            }
        }
    }
    "Windows".into()
}

fn read_display_hz() -> u32 {
    unsafe {
        let mut dm = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut dm).as_bool() && dm.dmDisplayFrequency > 1 {
            return dm.dmDisplayFrequency;
        }
    }
    0
}

fn count_enabled_sensors(cfg: &AppConfig) -> usize {
    let flags = [
        cfg.show_cpu, cfg.show_ram, cfg.show_gpu, cfg.show_net, cfg.show_cpu_temp,
        cfg.show_gpu_temp, cfg.show_vram, cfg.show_cpu_power, cfg.show_gpu_power,
        cfg.show_battery, cfg.show_disk_util, cfg.show_disk_space, cfg.show_ping_bar,
        cfg.show_net_peak, cfg.show_fps,
    ];
    flags.iter().filter(|&&b| b).count()
}

pub fn open_feedback_window(owner: HWND, cfg: &Rc<RefCell<AppConfig>>) {
    unsafe {
        let class_name = w!("TmonitorFeedbackWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(feedback_wnd_proc),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: load_embedded_icon(32),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let sysinfo_text = build_anonymous_sysinfo(&cfg.borrow(), owner);
        let state = Box::new(FeedbackState {
            font: HFONT::default(),
            font_mono: HFONT::default(),
            sysinfo_text,
        });
        let ptr = Box::into_raw(state);

        if let Ok(hwnd) = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Tmonitor — Feedback & Bug Report"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            290,
            180,
            504,
            452,
            owner,
            None,
            None,
            Some(ptr as *const _),
        ) {
            let ic_big = load_embedded_icon(32);
            let ic_sm = load_embedded_icon(16);
            if !ic_big.0.is_null() {
                SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(ic_big.0 as isize));
            }
            if !ic_sm.0.is_null() {
                SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(ic_sm.0 as isize));
            }
            if IsWindow(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
        } else {
            let _ = Box::from_raw(ptr);
        }
    }
}

unsafe fn mk(parent: HWND, font: HFONT, cls: PCWSTR, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: usize) -> HWND {
    let hw = CreateWindowExW(
        Default::default(),
        cls,
        &HSTRING::from(text),
        windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | style),
        x, y, w, h, parent, HMENU(id as *mut _), None, None,
    ).unwrap_or_default();
    SendMessageW(hw, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    hw
}

unsafe fn get_text(hwnd: HWND, id: usize, max: usize) -> String {
    let mut buf = vec![0u16; max];
    let len = GetWindowTextW(GetDlgItem(hwnd, id as i32).unwrap_or_default(), &mut buf);
    String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
}

fn compose_markdown(is_bug: bool, body: &str, include_sys: bool, sysinfo: &str) -> String {
    let mut out = String::new();
    out.push_str(if is_bug { "### Bug Report\n" } else { "### Feedback\n" });
    if body.is_empty() {
        out.push_str("(describe the issue or suggestion)\n");
    } else {
        out.push_str(&body.replace("\r\n", "\n"));
        out.push('\n');
    }
    if include_sys {
        out.push_str("\n### Anonymous System Info\n```text\n");
        out.push_str(&sysinfo.replace("\r\n", "\n"));
        out.push_str("\n```\n");
    }
    out
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn build_google_form_url(is_bug: bool, title: &str, body: &str, sysinfo: Option<&str>) -> String {
    let base = GOOGLE_FORM_URL.trim().split('?').next().unwrap_or("");
    let mut params = Vec::new();
    if !ENTRY_TYPE.is_empty() {
        params.push(format!("{}={}", ENTRY_TYPE, url_encode(if is_bug { "Bug Report" } else { "Feedback / Idea" })));
    }
    if !ENTRY_SUMMARY.is_empty() && !title.is_empty() {
        params.push(format!("{}={}", ENTRY_SUMMARY, url_encode(title)));
    }
    if !ENTRY_DETAILS.is_empty() && !body.is_empty() {
        params.push(format!("{}={}", ENTRY_DETAILS, url_encode(&body.replace("\r\n", "\n"))));
    }
    if !ENTRY_SYSINFO.is_empty() {
        if let Some(sys) = sysinfo {
            params.push(format!("{}={}", ENTRY_SYSINFO, url_encode(&sys.replace("\r\n", "\n"))));
        }
    }
    if params.is_empty() {
        base.to_string()
    } else {
        format!("{base}?usp=pp_url&{}", params.join("&"))
    }
}

unsafe fn copy_to_clipboard(hwnd: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * 2;
    if OpenClipboard(hwnd).is_err() {
        return false;
    }
    let _ = EmptyClipboard();
    let mut ok = false;
    if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
        let ptr = GlobalLock(hmem) as *mut u16;
        if !ptr.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);
            if SetClipboardData(13, HANDLE(hmem.0)).is_ok() {
                ok = true;
            }
        }
    }
    let _ = CloseClipboard();
    ok
}

unsafe extern "system" fn feedback_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let ptr = cs.lpCreateParams as *mut FeedbackState;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
            let st = &mut *ptr;
            st.font = CreateFontW(-13, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI Variable Text"));
            st.font_mono = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Consolas"));
            let f = st.font;

            mk(hwnd, f, w!("STATIC"), "Type", 0, 18, 20, 60, 20, 0);
            let cmb = mk(hwnd, f, w!("COMBOBOX"), "", CBS_DROPDOWNLIST as u32 | WS_TABSTOP.0, 90, 16, 190, 120, ID_FB_TYPE);
            for it in ["Bug Report", "Feedback / Idea"] {
                let hs = HSTRING::from(it);
                SendMessageW(cmb, CB_ADDSTRING, WPARAM(0), LPARAM(hs.as_ptr() as isize));
            }
            SendMessageW(cmb, CB_SETCURSEL, WPARAM(0), LPARAM(0));

            mk(hwnd, f, w!("STATIC"), "Summary", 0, 18, 54, 65, 20, 0);
            mk(hwnd, f, w!("EDIT"), "", ES_AUTOHSCROLL as u32 | WS_BORDER.0 | WS_TABSTOP.0, 90, 50, 380, 24, ID_FB_TITLE);

            mk(hwnd, f, w!("STATIC"), "Details", 0, 18, 86, 65, 20, 0);
            mk(hwnd, f, w!("EDIT"), "", ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_WANTRETURN as u32 | WS_VSCROLL.0 | WS_BORDER.0 | WS_TABSTOP.0, 90, 84, 380, 110, ID_FB_BODY);

            let chk = mk(hwnd, f, w!("BUTTON"), "Include anonymous system info (optional — no name, IP, or files)", BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, 18, 206, 452, 22, ID_FB_SYSINFO);
            SendMessageW(chk, BM_SETCHECK, WPARAM(1), LPARAM(0));

            mk(hwnd, st.font_mono, w!("EDIT"), &st.sysinfo_text, ES_MULTILINE as u32 | ES_READONLY as u32 | WS_BORDER.0, 18, 234, 452, 96, ID_FB_PREVIEW);

            let init_status = if GOOGLE_FORM_URL.trim().is_empty() {
                "No account needed once Google Form URL is configured."
            } else {
                "No account needed — opens pre-filled Google Form."
            };
            mk(hwnd, f, w!("STATIC"), init_status, 0, 18, 338, 452, 20, ID_FB_STATUS);

            mk(hwnd, f, w!("BUTTON"), "Open Google Form", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 18, 366, 144, 32, ID_FB_FORM);
            mk(hwnd, f, w!("BUTTON"), "Copy", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 172, 366, 74, 32, ID_FB_COPY);
            mk(hwnd, f, w!("BUTTON"), "GitHub Issue", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 256, 366, 116, 32, ID_FB_GITHUB);
            mk(hwnd, f, w!("BUTTON"), "Close", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 392, 366, 78, 32, ID_FB_CLOSE);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
            let _ = SetBkMode(hdc, TRANSPARENT);
            LRESULT(GetStockObject(WHITE_BRUSH).0 as isize)
        }
        WM_COMMAND => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FeedbackState;
            if !ptr.is_null() {
                let st = &*ptr;
                let id = wparam.0 & 0xFFFF;
                match id {
                    ID_FB_SYSINFO => {
                        let on = SendMessageW(GetDlgItem(hwnd, ID_FB_SYSINFO as i32).unwrap_or_default(), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1;
                        let txt = if on { st.sysinfo_text.as_str() } else { "(system info excluded — nothing extra will be attached)" };
                        let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_PREVIEW as i32).unwrap_or_default(), &HSTRING::from(txt));
                    }
                    ID_FB_FORM => {
                        if GOOGLE_FORM_URL.trim().is_empty() {
                            let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_STATUS as i32).unwrap_or_default(), w!("Google Form URL not set yet — use Copy or GitHub Issue."));
                            return LRESULT(0);
                        }
                        let is_bug = SendMessageW(GetDlgItem(hwnd, ID_FB_TYPE as i32).unwrap_or_default(), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 == 0;
                        let title = get_text(hwnd, ID_FB_TITLE, 256);
                        let body = get_text(hwnd, ID_FB_BODY, 2048);
                        let inc = SendMessageW(GetDlgItem(hwnd, ID_FB_SYSINFO as i32).unwrap_or_default(), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1;
                        let url = build_google_form_url(is_bug, &title, &body, if inc { Some(&st.sysinfo_text) } else { None });
                        let _ = ShellExecuteW(hwnd, w!("open"), &HSTRING::from(url), None, None, SW_SHOW);
                        let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_STATUS as i32).unwrap_or_default(), w!("Opened pre-filled Google Form in browser."));
                    }
                    ID_FB_COPY => {
                        let is_bug = SendMessageW(GetDlgItem(hwnd, ID_FB_TYPE as i32).unwrap_or_default(), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 == 0;
                        let title = get_text(hwnd, ID_FB_TITLE, 256);
                        let body = get_text(hwnd, ID_FB_BODY, 4096);
                        let inc = SendMessageW(GetDlgItem(hwnd, ID_FB_SYSINFO as i32).unwrap_or_default(), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1;
                        let md = format!("**{}**\n\n{}", if title.is_empty() { "Tmonitor Report" } else { &title }, compose_markdown(is_bug, &body, inc, &st.sysinfo_text));
                        let msg = if copy_to_clipboard(hwnd, &md) { "Copied anonymous report to clipboard." } else { "Clipboard copy failed." };
                        let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_STATUS as i32).unwrap_or_default(), &HSTRING::from(msg));
                    }
                    ID_FB_GITHUB => {
                        let is_bug = SendMessageW(GetDlgItem(hwnd, ID_FB_TYPE as i32).unwrap_or_default(), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 == 0;
                        let title = get_text(hwnd, ID_FB_TITLE, 256);
                        let body = get_text(hwnd, ID_FB_BODY, 2048);
                        let inc = SendMessageW(GetDlgItem(hwnd, ID_FB_SYSINFO as i32).unwrap_or_default(), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1;
                        let label = if is_bug { "bug" } else { "feedback" };
                        let eff_title = if title.is_empty() {
                            if is_bug { "[Bug] " } else { "[Feedback] " }
                        } else {
                            &title
                        };
                        let md = compose_markdown(is_bug, &body, inc, &st.sysinfo_text);
                        let url = format!("{REPO_ISSUES_URL}?labels={label}&title={}&body={}", url_encode(eff_title), url_encode(&md));
                        let _ = ShellExecuteW(hwnd, w!("open"), &HSTRING::from(url), None, None, SW_SHOW);
                        let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_STATUS as i32).unwrap_or_default(), w!("Opened pre-filled GitHub issue in browser."));
                    }
                    ID_FB_CLOSE => {
                        let _ = DestroyWindow(hwnd);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FeedbackState;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = Box::from_raw(ptr);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
