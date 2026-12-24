use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use serde_json::{json, Value};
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
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItem, GetWindowLongPtrW,
    GetWindowTextW, IsWindow, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, BM_GETCHECK, BM_SETCHECK,
    BS_AUTOCHECKBOX, BS_PUSHBUTTON, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
    ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, ES_WANTRETURN, GWLP_USERDATA, HMENU,
    ICON_BIG, ICON_SMALL, IDC_ARROW, SW_SHOW, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_SETFONT, WM_SETICON, WNDCLASSW, WS_BORDER, WS_CAPTION,
    WS_CHILD, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::config::AppConfig;
use crate::settings::load_embedded_icon;

/// Paste your deployed Cloudflare Worker URL here (no trailing slash), e.g.:
/// "https://tmonitor-feedback.your-name.workers.dev"
pub const FEEDBACK_ENDPOINT: &str = "";

const REPO_ISSUES_URL: &str = "https://github.com/tsid001/Tmonitor/issues/new";
const WM_FB_RESULT: u32 = WM_APP + 210;

const ID_FB_TYPE: usize = 4101;
const ID_FB_TITLE: usize = 4102;
const ID_FB_BODY: usize = 4103;
const ID_FB_SYSINFO: usize = 4104;
const ID_FB_PREVIEW: usize = 4105;
const ID_FB_SEND: usize = 4106;
const ID_FB_COPY: usize = 4107;
const ID_FB_GITHUB: usize = 4108;
const ID_FB_CLOSE: usize = 4109;
const ID_FB_STATUS: usize = 4110;

// Minimal zero-dependency WinHTTP bindings (built into Windows)
#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy: *const u16,
        proxy_bypass: *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpConnect(
        session: *mut c_void,
        server_name: *const u16,
        server_port: u16,
        reserved: u32,
    ) -> *mut c_void;
    fn WinHttpOpenRequest(
        connect: *mut c_void,
        verb: *const u16,
        object_name: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSendRequest(
        request: *mut c_void,
        headers: *const u16,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: *mut c_void,
        info_level: u32,
        name: *const u16,
        buffer: *mut c_void,
        buffer_len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(
        request: *mut c_void,
        buffer: *mut c_void,
        bytes_to_read: u32,
        bytes_read: *mut u32,
    ) -> i32;
    fn WinHttpSetTimeouts(
        handle: *mut c_void,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpCloseHandle(handle: *mut c_void) -> i32;
}

const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

fn parse_https_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.trim().strip_prefix("https://")?;
    let (host_port, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match host_port.split_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (host_port.to_string(), 443),
    };
    if host.is_empty() {
        return None;
    }
    Some((host, port, path))
}

fn post_json_https(url: &str, json_body: &str) -> Result<(u32, String), String> {
    let (host, port, path) = parse_https_url(url).ok_or_else(|| "Invalid endpoint URL".to_string())?;
    let agent: Vec<u16> = "Tmonitor/1.0\0".encode_utf16().collect();
    let host_w: Vec<u16> = host.encode_utf16().chain(std::iter::once(0)).collect();
    let verb_w: Vec<u16> = "POST\0".encode_utf16().collect();
    let path_w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let hdr_w: Vec<u16> = "Content-Type: application/json\r\n\0".encode_utf16().collect();
    let body = json_body.as_bytes();

    unsafe {
        let session = WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() {
            return Err("Network session failed".into());
        }
        WinHttpSetTimeouts(session, 5000, 5000, 8000, 10000);

        let conn = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if conn.is_null() {
            WinHttpCloseHandle(session);
            return Err("Connection failed".into());
        }

        let req = WinHttpOpenRequest(
            conn,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
            return Err("Request creation failed".into());
        }

        let sent = WinHttpSendRequest(
            req,
            hdr_w.as_ptr(),
            (hdr_w.len() - 1) as u32,
            body.as_ptr() as *const c_void,
            body.len() as u32,
            body.len() as u32,
            0,
        );
        if sent == 0 || WinHttpReceiveResponse(req, std::ptr::null_mut()) == 0 {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
            return Err("Could not reach feedback server".into());
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let mut idx = 0u32;
        let _ = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut u32 as *mut c_void,
            &mut status_len,
            &mut idx,
        );

        let mut resp = Vec::new();
        let mut buf = [0u8; 1024];
        loop {
            let mut read = 0u32;
            if WinHttpReadData(req, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) == 0 || read == 0 {
                break;
            }
            resp.extend_from_slice(&buf[..read as usize]);
            if resp.len() > 8192 {
                break;
            }
        }

        WinHttpCloseHandle(req);
        WinHttpCloseHandle(conn);
        WinHttpCloseHandle(session);

        Ok((status, String::from_utf8_lossy(&resp).to_string()))
    }
}

struct SendResult {
    ok: bool,
    message: String,
}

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

            let init_status = if FEEDBACK_ENDPOINT.trim().is_empty() {
                "No account needed once Cloudflare relay URL is configured."
            } else {
                "No account needed — sent anonymously."
            };
            mk(hwnd, f, w!("STATIC"), init_status, 0, 18, 338, 452, 20, ID_FB_STATUS);

            mk(hwnd, f, w!("BUTTON"), "Send Anonymously", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 18, 366, 140, 32, ID_FB_SEND);
            mk(hwnd, f, w!("BUTTON"), "Copy", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 168, 366, 76, 32, ID_FB_COPY);
            mk(hwnd, f, w!("BUTTON"), "GitHub Issue", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 254, 366, 118, 32, ID_FB_GITHUB);
            mk(hwnd, f, w!("BUTTON"), "Close", BS_PUSHBUTTON as u32 | WS_TABSTOP.0, 392, 366, 78, 32, ID_FB_CLOSE);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
            let _ = SetBkMode(hdc, TRANSPARENT);
            LRESULT(GetStockObject(WHITE_BRUSH).0 as isize)
        }
        WM_FB_RESULT => {
            let res = Box::from_raw(lparam.0 as *mut SendResult);
            let _ = EnableWindow(GetDlgItem(hwnd, ID_FB_SEND as i32).unwrap_or_default(), true);
            let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_STATUS as i32).unwrap_or_default(), &HSTRING::from(res.message));
            if res.ok {
                let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_TITLE as i32).unwrap_or_default(), w!(""));
                let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_BODY as i32).unwrap_or_default(), w!(""));
            }
            LRESULT(0)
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
                    ID_FB_SEND => {
                        let endpoint = FEEDBACK_ENDPOINT.trim();
                        let is_bug = SendMessageW(GetDlgItem(hwnd, ID_FB_TYPE as i32).unwrap_or_default(), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 == 0;
                        let title = get_text(hwnd, ID_FB_TITLE, 128);
                        let body = get_text(hwnd, ID_FB_BODY, 3000);
                        let inc = SendMessageW(GetDlgItem(hwnd, ID_FB_SYSINFO as i32).unwrap_or_default(), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1;

                        if title.is_empty() && body.is_empty() {
                            let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_STATUS as i32).unwrap_or_default(), w!("Please enter a summary or details first."));
                            return LRESULT(0);
                        }
                        if endpoint.is_empty() {
                            let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_STATUS as i32).unwrap_or_default(), w!("Relay URL not set yet — use GitHub Issue or Copy for now."));
                            return LRESULT(0);
                        }

                        let payload = json!({
                            "type": if is_bug { "bug" } else { "feedback" },
                            "title": title,
                            "body": body.replace("\r\n", "\n"),
                            "sysinfo": if inc { st.sysinfo_text.replace("\r\n", "\n") } else { String::new() },
                        }).to_string();
                        let ep = endpoint.to_string();
                        let hwnd_val = hwnd.0 as isize;

                        let _ = EnableWindow(GetDlgItem(hwnd, ID_FB_SEND as i32).unwrap_or_default(), false);
                        let _ = SetWindowTextW(GetDlgItem(hwnd, ID_FB_STATUS as i32).unwrap_or_default(), w!("Sending anonymously..."));

                        std::thread::spawn(move || {
                            let result = match post_json_https(&ep, &payload) {
                                Ok((200..=299, resp)) => {
                                    let num = serde_json::from_str::<Value>(&resp)
                                        .ok()
                                        .and_then(|v| v.get("issue").and_then(|n| n.as_u64()))
                                        .unwrap_or(0);
                                    let msg = if num > 0 {
                                        format!("Sent anonymously! Thank you (Issue #{num}).")
                                    } else {
                                        "Sent anonymously! Thank you.".into()
                                    };
                                    SendResult { ok: true, message: msg }
                                }
                                Ok((code, resp)) => {
                                    let err = serde_json::from_str::<Value>(&resp)
                                        .ok()
                                        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(|s| s.to_string()))
                                        .unwrap_or_else(|| format!("HTTP {code}"));
                                    SendResult { ok: false, message: format!("Send failed ({err}). Use Copy or GitHub Issue.") }
                                }
                                Err(e) => SendResult { ok: false, message: format!("{e}. Use Copy or GitHub Issue.") },
                            };
                            let boxed = Box::into_raw(Box::new(result));
                            let _ = PostMessageW(HWND(hwnd_val as *mut _), WM_FB_RESULT, WPARAM(0), LPARAM(boxed as isize));
                        });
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
