#![allow(non_snake_case)]

use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};

use crate::{ips, pages, server};

type HWND = *mut c_void;
type HGDIOBJ = *mut c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;

const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_READONLY: u32 = 0x0800;
const ES_NUMBER: u32 = 0x2000;
const LBS_NOTIFY: u32 = 0x0001;
const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const LB_ADDSTRING: u32 = 0x0181;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_SETCURSEL: u32 = 0x0186;
const LB_GETCURSEL: u32 = 0x0188;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;

const ID_LIST: usize = 101;
const ID_PORT: usize = 102;
const ID_DIR: usize = 103;
const ID_BROWSE: usize = 104;
const ID_START: usize = 105;
const ID_STOP: usize = 106;
const ID_COPY: usize = 107;
const ID_OPEN: usize = 108;
const ID_GUIDE: usize = 109;
const ID_REFRESH: usize = 110;

#[repr(C)]
struct WNDCLASSW {
    style: u32,
    lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    cbClsExtra: i32, cbWndExtra: i32,
    hInstance: *mut c_void, hIcon: *mut c_void, hCursor: *mut c_void, hbrBackground: *mut c_void,
    lpszMenuName: *const u16, lpszClassName: *const u16,
}
#[repr(C)]
struct MSG { hwnd: HWND, message: u32, wParam: WPARAM, lParam: LPARAM, time: u32, pt_x: i32, pt_y: i32 }
#[repr(C)]
struct RECT { left: i32, top: i32, right: i32, bottom: i32 }
#[repr(C)]
struct BROWSEINFOW {
    hwndOwner: HWND, pidlRoot: *mut c_void, pszDisplayName: *mut u16, lpszTitle: *const u16,
    ulFlags: u32, lpfn: *mut c_void, lParam: LPARAM, iImage: i32,
}
#[repr(C)]
struct ACTCTXW {
    cbSize: u32, dwFlags: u32, lpSource: *const u16,
    wProcessorArchitecture: u16, wLangId: u16,
    lpAssemblyDirectory: *const u16, lpResourceName: *const u16, lpApplicationName: *const u16,
    hModule: *mut c_void,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(lpwndclass: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: *mut c_void,
        hInstance: *mut c_void,
        lpParam: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hWnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    fn TranslateMessage(lpMsg: *const MSG) -> i32;
    fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    fn IsDialogMessageW(hDlg: HWND, lpMsg: *mut MSG) -> i32;
    fn PostQuitMessage(nExitCode: i32);
    fn SendMessageW(hWnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn SetWindowTextW(hWnd: HWND, lpString: *const u16) -> i32;
    fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
    fn EnableWindow(hWnd: HWND, bEnable: i32) -> i32;
    fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: u32, lpTimerFunc: *mut c_void) -> usize;
    fn KillTimer(hWnd: HWND, uIDEvent: usize) -> i32;
    fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
    fn SetFocus(hWnd: HWND) -> HWND;
    fn OpenClipboard(hWndNewOwner: HWND) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(uFormat: u32, hMem: *mut c_void) -> *mut c_void;
    fn LoadCursorW(hInstance: *mut c_void, lpCursorName: *const u16) -> *mut c_void;
    fn AdjustWindowRect(lpRect: *mut RECT, dwStyle: u32, bMenu: i32) -> i32;
    fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> i32;
    fn UpdateWindow(hWnd: HWND) -> i32;
    fn DestroyWindow(hWnd: HWND) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: u32,
        bUnderline: u32,
        bStrikeOut: u32,
        iCharSet: u32,
        iOutPrecision: u32,
        iClipPrecision: u32,
        iQuality: u32,
        iPitchAndFamily: u32,
        pszFaceName: *const u16,
    ) -> HGDIOBJ;
    fn CreateSolidBrush(color: u32) -> HGDIOBJ;
    fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    fn SetBkColor(hdc: *mut c_void, color: u32) -> u32;
    fn DeleteObject(obj: HGDIOBJ) -> i32;
    fn GetStockObject(index: i32) -> HGDIOBJ;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> *mut c_void;
    fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> *mut c_void;
    fn GlobalLock(hMem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(hMem: *mut c_void) -> i32;
    fn CreateActCtxW(pActCtx: *const ACTCTXW) -> *mut c_void;
    fn ActivateActCtx(hActCtx: *mut c_void, lpCookie: *mut usize) -> i32;
    fn DeactivateActCtx(dwFlags: u32, ulCookie: usize) -> i32;
    fn ReleaseActCtx(hActCtx: *mut c_void);
}

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(lpbi: *mut BROWSEINFOW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, pszPath: *mut u16) -> i32;
    fn ShellExecuteW(
        hwnd: HWND,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> *mut c_void;
}

#[link(name = "ole32")]
extern "system" {
    fn CoTaskMemFree(pv: *mut c_void);
}

// Visual styles + Win7/8/8.1/10/11 compatibility, activated at runtime.
// (Keeps the exe truly single-file: no .res/.manifest needed next to it.)
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<assemblyIdentity type="win32" name="RustHTTP" version="1.0.0.0" processorArchitecture="*"/>
<dependency><dependentAssembly>
<assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
</dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
<requestedExecutionLevel level="asInvoker" uiAccess="false"/>
</requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
<supportedOS Id="{35138b9a-5d96-4fbd-8e2d-a2440225f93a}"/>
<supportedOS Id="{4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38}"/>
<supportedOS Id="{1f676c76-80e1-4239-95bb-83d0f6d0da78}"/>
<supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
</application></compatibility>
</assembly>"#;

struct Gui {
    hwnd: HWND,
    list: HWND, port: HWND, dir: HWND, url: HWND, log: HWND, status: HWND,
    btn_start: HWND, btn_stop: HWND, btn_browse: HWND,
    btn_copy: HWND, btn_open: HWND, btn_guide: HWND, btn_refresh: HWND,
    label_colors: Vec<(HWND, u32)>,
    fonts: Vec<HGDIOBJ>,
    bg: HGDIOBJ, white_brush: HGDIOBJ, status_color: u32,
    entries: Vec<ips::IpEntry>,
    logs: VecDeque<String>,
    srv: Option<server::Handle>,
    rx: Option<Receiver<server::Msg>>,
    url_text: String,
}

// Single UI thread. Accessed through a raw pointer (never held as &mut across
// Win32 calls, because modal dialogs / repaints re-enter wndproc).
static mut G: *mut Gui = std::ptr::null_mut();

const fn rgb(r: u32, g: u32, b: u32) -> u32 { r | (g << 8) | (b << 16) }
const BG: u32 = rgb(247, 249, 252);

fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

unsafe fn get_text(h: HWND) -> String {
    let mut buf = [0u16; 4096];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), 4096);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}
unsafe fn set_text(h: HWND, s: &str) { SetWindowTextW(h, w(s).as_ptr()); }
unsafe fn msg(title: &str, text: &str, icon: u32) {
    MessageBoxW((*G).hwnd, w(text).as_ptr(), w(title).as_ptr(), icon);
}
unsafe fn font(height: i32, weight: i32, face: &str) -> HGDIOBJ {
    CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, w(face).as_ptr())
}
unsafe fn ctl(class: &str, text: &str, style: u32, x: i32, y: i32, cw: i32, ch: i32, id: usize, f: HGDIOBJ) -> HWND {
    let h = CreateWindowExW(0, w(class).as_ptr(), w(text).as_ptr(), style, x, y, cw, ch,
                            (*G).hwnd, id as *mut c_void, GetModuleHandleW(std::ptr::null()), std::ptr::null_mut());
    if !f.is_null() { SendMessageW(h, WM_SETFONT, f as usize, 1); }
    h
}
unsafe fn mk_label(text: &str, x: i32, y: i32, cw: i32, ch: i32, f: HGDIOBJ, color: u32) -> HWND {
    let h = ctl("STATIC", text, WS_CHILD | WS_VISIBLE, x, y, cw, ch, 0, f);
    (*G).label_colors.push((h, color));
    h
}
unsafe fn set_status(text: &str, color: u32) {
    (*G).status_color = color;
    set_text((*G).status, text);
}
unsafe fn set_running(r: bool) {
    let g = G;
    EnableWindow((*g).btn_start, !r as i32);
    EnableWindow((*g).btn_stop, r as i32);
    EnableWindow((*g).list, !r as i32);
    EnableWindow((*g).port, !r as i32);
    EnableWindow((*g).dir, !r as i32);
    EnableWindow((*g).btn_browse, !r as i32);
    EnableWindow((*g).btn_refresh, !r as i32);
}
unsafe fn push_log(s: &str) {
    let g = G;
    let line = format!("[{}] {}", server::clock_utc(), s);
    (*g).logs.push_front(line);
    while (*g).logs.len() > 250 { (*g).logs.pop_back(); }
    let text = (*g).logs.iter().cloned().collect::<Vec<_>>().join("\r\n");
    set_text((*g).log, &text); // newest first => always visible, no scrolling tricks needed
}
unsafe fn refresh_ips() {
    let g = G;
    let entries = ips::list();
    SendMessageW((*g).list, LB_RESETCONTENT, 0, 0);
    for e in &entries {
        let t = w(&e.display());
        SendMessageW((*g).list, LB_ADDSTRING, 0, t.as_ptr() as LPARAM);
    }
    (*g).entries = entries;
    SendMessageW((*g).list, LB_SETCURSEL, 0, 0);
}
unsafe fn shell_open(target: &str) {
    let op = w("open");
    let t = w(target);
    let r = ShellExecuteW((*G).hwnd, op.as_ptr(), t.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
    if r as isize <= 32 {
        msg("Open", &format!("Windows could not open:\n{}", target), 0x10);
    }
}

unsafe fn on_start() {
    let g = G;
    if (*g).srv.is_some() { return; }
    let port_txt = get_text((*g).port);
    let dir_txt = get_text((*g).dir);
    let sel = SendMessageW((*g).list, LB_GETCURSEL, 0, 0);
    let bind = if sel >= 0 {
        (*g).entries.get(sel as usize).map(|e| e.ip.clone()).unwrap_or_else(|| "0.0.0.0".into())
    } else { "0.0.0.0".into() };

    let port: u16 = match port_txt.trim().parse() {
        Ok(p) if p > 0 => p,
        _ => { msg("Invalid port", "Port must be a number between 1 and 65535.", 0x10); return; }
    };
    let dir = PathBuf::from(dir_txt.trim());
    if !dir.is_dir() {
        msg("Invalid folder", &format!("This folder does not exist:\n{}", dir.display()), 0x10);
        return;
    }

    let (tx, rx) = channel();
    match server::start(server::Config { bind: bind.clone(), port, dir: dir.clone() }, tx) {
        Ok(h) => {
            (*g).srv = Some(h);
            (*g).rx = Some(rx);
            let host = if bind == "0.0.0.0" {
                ips::best_lan_ip().unwrap_or_else(|| "127.0.0.1".into())
            } else { bind.clone() };
            let url = format!("http://{}:{}/", host, port);
            (*g).url_text = url.clone();
            set_text((*g).url, &url);
            set_running(true);
            set_status(&format!("● Running — {}   (listening on {})", url, bind), rgb(21, 128, 61));
            push_log(&format!("Started — {}:{}  sharing  {}", bind, port, dir.display()));
        }
        Err(e) => msg("Could not start server", &e, 0x10),
    }
}
unsafe fn on_stop() {
    let g = G;
    if let Some(h) = (*g).srv.as_ref() { h.stop.store(true, Ordering::Relaxed); }
    EnableWindow((*g).btn_stop, 0);
    set_status("● Stopping…", rgb(180, 83, 9));
}
unsafe fn on_tick() {
    let g = G;
    if g.is_null() { return; }
    let mut lines = Vec::new();
    let mut stopped = false;
    if let Some(rx) = (*g).rx.as_ref() {
        while let Ok(m) = rx.try_recv() {
            match m {
                server::Msg::Log(s) => lines.push(s),
                server::Msg::Stopped => stopped = true,
            }
        }
    }
    for s in lines { push_log(&s); }
    if stopped {
        (*g).srv = None;
        set_running(false);
        set_status("● Stopped", rgb(100, 116, 139));
        (*g).url_text.clear();
        set_text((*g).url, "");
    }
}
unsafe fn on_browse() {
    let mut disp = [0u16; 4096];
    let title = w("Choose a folder to share");
    let mut bi = BROWSEINFOW {
        hwndOwner: (*G).hwnd, pidlRoot: std::ptr::null_mut(),
        pszDisplayName: disp.as_mut_ptr(), lpszTitle: title.as_ptr(),
        ulFlags: 0x0001 | 0x0010, // BIF_RETURNONLYFSDIRS | BIF_EDITBOX
        lpfn: std::ptr::null_mut(), lParam: 0, iImage: 0,
    };
    let pidl = SHBrowseForFolderW(&mut bi);
    if pidl.is_null() { return; }
    let mut path = [0u16; 4096];
    if SHGetPathFromIDListW(pidl, path.as_mut_ptr()) != 0 {
        let len = path.iter().position(|&c| c == 0).unwrap_or(0);
        set_text((*G).dir, &String::from_utf16_lossy(&path[..len]));
    }
    CoTaskMemFree(pidl);
}
unsafe fn on_copy() {
    let g = G;
    if (*g).url_text.is_empty() { msg("Copy", "Start the server first — there is no URL yet.", 0x40); return; }
    let text = w(&(*g).url_text);
    if OpenClipboard((*g).hwnd) != 0 {
        EmptyClipboard();
        let mem = GlobalAlloc(0x0002 /*GMEM_MOVEABLE*/, text.len() * 2);
        if !mem.is_null() {
            let p = GlobalLock(mem) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
                GlobalUnlock(mem);
                SetClipboardData(13 /*CF_UNICODETEXT*/, mem); // system owns mem on success
            }
        }
        CloseClipboard();
    } else {
        msg("Clipboard", "Could not open the clipboard — try again.", 0x10);
    }
}
unsafe fn on_open() {
    if (*G).url_text.is_empty() { msg("Open", "Start the server first — there is no URL yet.", 0x40); return; }
    let url = (*G).url_text.clone();
    shell_open(&url);
}
unsafe fn on_guide() {
    let p = std::env::temp_dir().join("rusthttp-cmd-guide.html");
    match std::fs::write(&p, pages::guide()) {
        Ok(_) => shell_open(&p.to_string_lossy()),
        Err(e) => msg("Guide", &format!("Could not write the guide file: {}", e), 0x10),
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            let notif = (wp >> 16) & 0xFFFF;
            if notif == 0 { // BN_CLICKED
                match id {
                    ID_START => on_start(),
                    ID_STOP => on_stop(),
                    ID_BROWSE => on_browse(),
                    ID_COPY => on_copy(),
                    ID_OPEN => on_open(),
                    ID_GUIDE => on_guide(),
                    ID_REFRESH => refresh_ips(),
                    _ => {}
                }
            } else if notif == 2 && id == ID_LIST { // LBN_DBLCLK: double-click an IP = start
                on_start();
            }
            0
        }
        WM_TIMER => { on_tick(); 0 }
        WM_CTLCOLORSTATIC => {
            let g = G;
            if !g.is_null() {
                let ctlh = lp as HWND;
                let hdc = wp as *mut c_void;
                if ctlh == (*g).url || ctlh == (*g).log {
                    SetBkColor(hdc, rgb(255, 255, 255));
                    SetTextColor(hdc, rgb(30, 41, 59));
                    return (*g).white_brush as LRESULT;
                }
                for (h, c) in (*g).label_colors.iter() {
                    if *h == ctlh {
                        SetBkColor(hdc, BG);
                        SetTextColor(hdc, if ctlh == (*g).status { (*g).status_color } else { *c });
                        return (*g).bg as LRESULT;
                    }
                }
            }
            DefWindowProcW(hwnd, m, wp, lp)
        }
        WM_CLOSE => {
            if !G.is_null() {
                if let Some(h) = (*G).srv.as_ref() { h.stop.store(true, Ordering::Relaxed); }
            }
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => { KillTimer(hwnd, 1); PostQuitMessage(0); 0 }
        _ => DefWindowProcW(hwnd, m, wp, lp),
    }
}

unsafe fn enable_themes() -> (*mut c_void, usize) {
    let path = std::env::temp_dir().join("rusthttp.manifest");
    if std::fs::write(&path, MANIFEST).is_err() { return (std::ptr::null_mut(), 0); }
    let src = w(&path.to_string_lossy());
    let ctx = ACTCTXW {
        cbSize: std::mem::size_of::<ACTCTXW>() as u32, dwFlags: 0, lpSource: src.as_ptr(),
        wProcessorArchitecture: 0, wLangId: 0,
        lpAssemblyDirectory: std::ptr::null(), lpResourceName: std::ptr::null(),
        lpApplicationName: std::ptr::null(), hModule: std::ptr::null_mut(),
    };
    let h = CreateActCtxW(&ctx);
    if h as isize == -1 { return (std::ptr::null_mut(), 0); }
    let mut cookie = 0usize;
    if ActivateActCtx(h, &mut cookie) == 0 { ReleaseActCtx(h); return (std::ptr::null_mut(), 0); }
    (h, cookie)
}

unsafe fn build_controls() {
    let g = G;
    let body = (*g).fonts[0];
    let title = (*g).fonts[1];
    let sec = (*g).fonts[2];
    let mono = (*g).fonts[3];

    mk_label("Rust HTTP", 16, 10, 400, 38, title, rgb(15, 23, 42));
    mk_label("Tiny file server — like python -m http.server · Windows 7 / 8 / 10 / 11",
             16, 50, 544, 22, body, rgb(100, 116, 139));
    mk_label("1 · Choose an address (IP) to listen on", 16, 78, 420, 22, sec, rgb(2, 132, 199));
    mk_label("2 · Port", 16, 236, 80, 22, sec, rgb(2, 132, 199));
    mk_label("1–65535 · try 8000, 8080, 9000", 200, 238, 360, 20, body, rgb(100, 116, 139));
    mk_label("3 · Folder to share", 16, 272, 300, 22, sec, rgb(2, 132, 199));
    mk_label("Activity — newest first", 16, 460, 300, 20, body, rgb(71, 85, 105));
    mk_label("Single small exe · no install · free & open source", 16, 600, 544, 18, body, rgb(148, 163, 184));
    (*g).status = mk_label("", 16, 392, 544, 24, body, rgb(100, 116, 139));

    (*g).list = ctl("LISTBOX", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | WS_BORDER
    | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT, 16, 104, 544, 120, ID_LIST, body);
    (*g).port = ctl("EDIT", "8000", WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER
    | ES_NUMBER | ES_AUTOHSCROLL, 100, 234, 90, 28, ID_PORT, body);
    (*g).dir = ctl("EDIT", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER
    | ES_AUTOHSCROLL, 16, 298, 440, 28, ID_DIR, body);
    (*g).btn_browse = ctl("BUTTON", "Browse…", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 464, 296, 96, 30, ID_BROWSE, body);
    (*g).btn_start = ctl("BUTTON", "▶  Start server", WS_CHILD | WS_VISIBLE | WS_TABSTOP
    | BS_DEFPUSHBUTTON, 16, 340, 264, 42, ID_START, body);
    (*g).btn_stop = ctl("BUTTON", "■  Stop", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 296, 340, 264, 42, ID_STOP, body);
    (*g).url = ctl("EDIT", "", WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL
    | ES_READONLY, 16, 422, 300, 28, 0, mono);
    (*g).btn_copy = ctl("BUTTON", "Copy", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 322, 420, 60, 30, ID_COPY, body);
    (*g).btn_open = ctl("BUTTON", "Open", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 388, 420, 60, 30, ID_OPEN, body);
    (*g).btn_guide = ctl("BUTTON", "CMD guide", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 454, 420, 106, 30, ID_GUIDE, body);
    (*g).btn_refresh = ctl("BUTTON", "Refresh", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 464, 74, 96, 28, ID_REFRESH, body);
    (*g).log = ctl("EDIT", "", WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_BORDER | ES_MULTILINE
    | ES_AUTOVSCROLL | ES_READONLY, 16, 482, 544, 110, 0, mono);
}

pub fn run() -> i32 {
    unsafe {
        let (act, cookie) = enable_themes();
        let hinst = GetModuleHandleW(std::ptr::null());
        let bg = CreateSolidBrush(BG);
        let cls = w("RustHTTPWnd");
        let wc = WNDCLASSW {
            style: 0, lpfnWndProc: Some(wndproc), cbClsExtra: 0, cbWndExtra: 0,
            hInstance: hinst, hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), 32512 as *const u16), // IDC_ARROW
            hbrBackground: bg, lpszMenuName: std::ptr::null(), lpszClassName: cls.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 { crate::fatal_box("RegisterClassW failed."); return 1; }

        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX; // fixed-size window
        let mut rc = RECT { left: 0, top: 0, right: 560, bottom: 624 };
        AdjustWindowRect(&mut rc, style, 0);
        let hwnd = CreateWindowExW(0, cls.as_ptr(),
                                   w("Rust HTTP — tiny file server (Windows 7/8/10/11)").as_ptr(),
                                   style, CW_USEDEFAULT, CW_USEDEFAULT, rc.right - rc.left, rc.bottom - rc.top,
                                   std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null_mut());
        if hwnd.is_null() { crate::fatal_box("CreateWindowExW failed."); return 1; }

        let gui = Gui {
            hwnd,
            list: std::ptr::null_mut(), port: std::ptr::null_mut(), dir: std::ptr::null_mut(),
            url: std::ptr::null_mut(), log: std::ptr::null_mut(), status: std::ptr::null_mut(),
            btn_start: std::ptr::null_mut(), btn_stop: std::ptr::null_mut(), btn_browse: std::ptr::null_mut(),
            btn_copy: std::ptr::null_mut(), btn_open: std::ptr::null_mut(), btn_guide: std::ptr::null_mut(),
            btn_refresh: std::ptr::null_mut(),
            label_colors: Vec::new(),
            fonts: vec![font(-16, 400, "Segoe UI"), font(-30, 700, "Segoe UI"),
            font(-16, 700, "Segoe UI"), font(-15, 400, "Consolas")],
            bg, white_brush: GetStockObject(0 /*WHITE_BRUSH*/), status_color: rgb(100, 116, 139),
            entries: Vec::new(), logs: VecDeque::new(), srv: None, rx: None, url_text: String::new(),
        };
        G = Box::into_raw(Box::new(gui));

        build_controls();
        refresh_ips();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("C:\\"));
        set_text((*G).dir, &cwd.to_string_lossy());
        EnableWindow((*G).btn_stop, 0);
        set_status("● Stopped — pick an address and press Start", rgb(100, 116, 139));

        ShowWindow(hwnd, 5 /*SW_SHOW*/);
        UpdateWindow(hwnd);
        SetTimer(hwnd, 1, 120, std::ptr::null_mut());
        SetFocus((*G).list);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let g = Box::from_raw(G);
        G = std::ptr::null_mut();
        for f in &g.fonts { DeleteObject(*f); }
        DeleteObject(g.bg);
        if !act.is_null() { DeactivateActCtx(0, cookie); ReleaseActCtx(act); }
        0
    }
}
