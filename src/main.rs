#![windows_subsystem = "windows"]
#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::env;
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

// ============================================================================
// Embedded Simple HTML CMD Guide Page
// ============================================================================

const CMD_GUIDE_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>CMD Command Guide - Rust HTTP Server</title>
<style>
body {
font-family: "Segoe UI", Tahoma, Arial, sans-serif;
background: #f1f5f9;
color: #0f172a;
margin: 0;
padding: 24px;
line-height: 1.6;
}
.container {
max-width: 820px;
margin: 0 auto;
background: #ffffff;
border: 1px solid #cbd5e1;
border-radius: 10px;
padding: 28px 32px;
box-shadow: 0 4px 16px rgba(15, 23, 42, 0.06);
}
h1 {
margin-top: 0;
color: #1e293b;
border-bottom: 2px solid #e2e8f0;
padding-bottom: 10px;
}
h2 {
color: #334155;
margin-top: 24px;
font-size: 1.15rem;
}
pre {
background: #0f172a;
color: #e2e8f0;
padding: 12px 16px;
border-radius: 6px;
overflow-x: auto;
font-family: Consolas, "Courier New", monospace;
font-size: 0.95rem;
}
code {
background: #e2e8f0;
color: #0f172a;
padding: 2px 6px;
border-radius: 4px;
font-family: Consolas, "Courier New", monospace;
}
pre code {
background: transparent;
color: inherit;
padding: 0;
}
.tip {
background: #eff6ff;
border-left: 4px solid #3b82f6;
padding: 12px 16px;
border-radius: 4px;
margin: 16px 0;
}
.warn {
background: #fef2f2;
border-left: 4px solid #ef4444;
padding: 12px 16px;
border-radius: 4px;
margin: 16px 0;
}
</style>
</head>
<body>
<div class="container">
<h1>CMD Command Guide &mdash; Rust HTTP Server</h1>
<p>Works on <strong>Windows 7, 8, 10, and 11</strong> as a single portable <code>.exe</code> (just like <code>python3 -m http.server</code>).</p>

<h2>1. Open Command Prompt (CMD)</h2>
<p>Press <code>Win + R</code>, type <code>cmd</code>, and press <strong>Enter</strong>. Navigate to the folder containing your <code>.exe</code> or website files:</p>
<pre><code>cd /d D:\my-website</code></pre>

<h2>2. Run with GUI (Default)</h2>
<pre><code>rust-http-server.exe</code></pre>

<h2>3. Run in CMD Only (Like <code>python3 -m http.server</code>)</h2>
<p>Serve the current folder on port <code>8000</code>:</p>
<pre><code>rust-http-server.exe --no-gui</code></pre>

<p>Serve on a custom port (e.g. <code>8080</code>):</p>
<pre><code>rust-http-server.exe --no-gui 8080</code></pre>

<p>Bind to a specific IP, port, and directory:</p>
<pre><code>rust-http-server.exe --no-gui --bind 192.168.1.50 --port 8080 --dir "C:\my-site"</code></pre>

<p>Show all CLI options:</p>
<pre><code>rust-http-server.exe --help</code></pre>

<h2>4. Useful Windows CMD Networking Commands</h2>
<p>Check all IPv4 addresses on your PC:</p>
<pre><code>ipconfig</code></pre>

<p>Check if port <code>8000</code> is already used by another program:</p>
<pre><code>netstat -ano | findstr :8000</code></pre>

<p>Stop a program using PID (replace <code>1234</code> with the PID from <code>netstat</code>):</p>
<pre><code>taskkill /PID 1234 /F</code></pre>

<div class="tip">
<strong>Tip (LAN Sharing):</strong> If phones or other PCs on your Wi-Fi cannot connect, select your <code>192.168.x.x</code> IP (or <code>0.0.0.0</code>) and allow the port in Windows Firewall.
</div>

<div class="warn">
<strong>Windows Firewall (Run CMD as Administrator):</strong>
<pre><code>netsh advfirewall firewall add rule name="Rust HTTP Server 8000" dir=in action=allow protocol=TCP localport=8000</code></pre>
</div>
</div>
</body>
</html>
"#;

// ============================================================================
// Win32 FFI Declarations (Windows 7, 8, 10, 11 Compatible)
// ============================================================================

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HICON = *mut c_void;
type HCURSOR = *mut c_void;
type HBRUSH = *mut c_void;
type HFONT = *mut c_void;
type HDC = *mut c_void;
type HMENU = *mut c_void;
type HANDLE = *mut c_void;
type HGLOBAL = *mut c_void;
type COLORREF = u32;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
}

#[repr(C)]
#[derive(Copy, Clone)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt: POINT,
}

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: u32,
    style: u32,
    lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: HICON,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    fErase: i32,
    rcPaint: RECT,
    fRestore: i32,
    fIncUpdate: i32,
    rgbReserved: [u8; 32],
}

#[repr(C)]
struct DRAWITEMSTRUCT {
    CtlType: u32,
    CtlID: u32,
    itemID: u32,
    itemAction: u32,
    itemState: u32,
    hwndItem: HWND,
    hDC: HDC,
    rcItem: RECT,
    itemData: usize,
}

#[repr(C)]
struct INITCOMMONCONTROLSEX {
    dwSize: u32,
    dwICC: u32,
}

#[repr(C)]
struct BROWSEINFOW {
    hwndOwner: HWND,
    pidlRoot: *mut c_void,
    pszDisplayName: *mut u16,
    lpszTitle: *const u16,
    ulFlags: u32,
    lpfn: *const c_void,
    lParam: isize,
    iImage: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MIB_IPADDRROW {
    dwAddr: u32,
    dwIndex: u32,
    dwMask: u32,
    dwBCastAddr: u32,
    dwReasmSize: u32,
    unused1: u16,
    wType: u16,
}

#[repr(C)]
struct MIB_IPADDRTABLE {
    dwNumEntries: u32,
    table: [MIB_IPADDRROW; 1],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
    fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> HGLOBAL;
    fn GlobalLock(hMem: HGLOBAL) -> *mut c_void;
    fn GlobalUnlock(hMem: HGLOBAL) -> i32;
    fn AttachConsole(dwProcessId: u32) -> i32;
    fn AllocConsole() -> i32;
    fn CreateFileW(
        lpFileName: *const u16,
        dwDesiredAccess: u32,
        dwShareMode: u32,
        lpSecurityAttributes: *mut c_void,
        dwCreationDisposition: u32,
        dwFlagsAndAttributes: u32,
        hTemplateFile: HANDLE,
    ) -> HANDLE;
    fn WriteFile(
        hFile: HANDLE,
        lpBuffer: *const u8,
        nNumberOfBytesToWrite: u32,
        lpNumberOfBytesWritten: *mut u32,
        lpOverlapped: *mut c_void,
    ) -> i32;
    fn CloseHandle(hObject: HANDLE) -> i32;
    fn GetStdHandle(nStdHandle: u32) -> HANDLE;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        X: i32,
        Y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    fn AdjustWindowRectEx(lpRect: *mut RECT, dwStyle: u32, bMenu: i32, dwExStyle: u32) -> i32;
    fn GetSystemMetrics(nIndex: i32) -> i32;
    fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> i32;
    fn UpdateWindow(hWnd: HWND) -> i32;
    fn DestroyWindow(hWnd: HWND) -> i32;
    fn DefWindowProcW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> isize;
    fn PostQuitMessage(nExitCode: i32);
    fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    fn IsDialogMessageW(hDlg: HWND, lpMsg: *mut MSG) -> i32;
    fn TranslateMessage(lpMsg: *const MSG) -> i32;
    fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    fn PostMessageW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> i32;
    fn SendMessageW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> isize;
    fn SetWindowTextW(hWnd: HWND, lpString: *const u16) -> i32;
    fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
    fn GetWindowTextLengthW(hWnd: HWND) -> i32;
    fn EnableWindow(hWnd: HWND, bEnable: i32) -> i32;
    fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: i32) -> i32;
    fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
    fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HCURSOR;
    fn LoadIconW(hInstance: HINSTANCE, lpIconName: *const u16) -> HICON;
    fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> i32;
    fn FillRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    fn FrameRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    fn DrawTextW(
        hdc: HDC,
        lpchText: *const u16,
        cchText: i32,
        lprc: *mut RECT,
        format: u32,
    ) -> i32;
    fn OpenClipboard(hWndNewOwner: HWND) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(uFormat: u32, hMem: HANDLE) -> HANDLE;
    fn CloseClipboard() -> i32;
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
    ) -> HFONT;
    fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    fn CreatePen(iStyle: i32, cWidth: i32, color: COLORREF) -> *mut c_void;
    fn RoundRect(
        hdc: HDC,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> i32;
    fn SelectObject(hdc: HDC, h: *mut c_void) -> *mut c_void;
    fn DeleteObject(ho: *mut c_void) -> i32;
    fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    fn SetBkColor(hdc: HDC, color: COLORREF) -> COLORREF;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
}

#[link(name = "comctl32")]
extern "system" {
    fn InitCommonControlsEx(picce: *const INITCOMMONCONTROLSEX) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: HWND,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> HINSTANCE;
    fn SHBrowseForFolderW(lpbi: *mut BROWSEINFOW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, pszPath: *mut u16) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: u32) -> i32;
    fn CoTaskMemFree(pv: *mut c_void);
}

#[link(name = "iphlpapi")]
extern "system" {
    fn GetIpAddrTable(
        pIpAddrTable: *mut MIB_IPADDRTABLE,
        pdwSize: *mut u32,
        bOrder: i32,
    ) -> u32;
}

// Win32 Constants
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const WS_OVERLAPPED: u32 = 0x00000000;
const WS_CAPTION: u32 = 0x00C00000;
const WS_SYSMENU: u32 = 0x00080000;
const WS_MINIMIZEBOX: u32 = 0x00020000;
const WS_VISIBLE: u32 = 0x10000000;
const WS_CHILD: u32 = 0x40000000;
const WS_BORDER: u32 = 0x00800000;
const WS_VSCROLL: u32 = 0x00200000;
const WS_TABSTOP: u32 = 0x00010000;
const WS_EX_CLIENTEDGE: u32 = 0x00000200;

const BS_OWNERDRAW: u32 = 0x0000000B;
const LBS_NOTIFY: u32 = 0x0001;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_MULTILINE: u32 = 0x0004;
const ES_READONLY: u32 = 0x0800;
const ES_NUMBER: u32 = 0x2000;
const SS_CENTERIMAGE: u32 = 0x0200;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_SETFONT: u32 = 0x0030;
const WM_DRAWITEM: u32 = 0x002B;
const WM_COMMAND: u32 = 0x0111;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_CTLCOLORLISTBOX: u32 = 0x0134;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_APP: u32 = 0x8000;
const WM_APP_LOG: u32 = WM_APP + 1;

const LB_ADDSTRING: u32 = 0x0180;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_SETCURSEL: u32 = 0x0186;
const LB_GETCURSEL: u32 = 0x0188;
const LB_SETITEMHEIGHT: u32 = 0x01A0;
const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;

const BN_CLICKED: u16 = 0;
const LBN_SELCHANGE: u16 = 1;
const LBN_DBLCLK: u16 = 2;

const ODS_SELECTED: u32 = 0x0001;
const ODS_DISABLED: u32 = 0x0004;

const DT_LEFT: u32 = 0x0000;
const DT_CENTER: u32 = 0x0001;
const DT_VCENTER: u32 = 0x0004;
const DT_SINGLELINE: u32 = 0x0020;
const DT_NOPREFIX: u32 = 0x0800;
const DT_END_ELLIPSIS: u32 = 0x00008000;

const SW_SHOWNORMAL: i32 = 1;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;
const MB_OK: u32 = 0x00000000;
const MB_ICONERROR: u32 = 0x00000010;
const MB_ICONINFORMATION: u32 = 0x00000040;
const TRANSPARENT: i32 = 1;
const PS_SOLID: i32 = 0;
const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;
const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
const BIF_EDITBOX: u32 = 0x0010;
const BIF_NEWDIALOGSTYLE: u32 = 0x0040;
const ATTACH_PARENT_PROCESS: u32 = 0xFFFFFFFF;
const STD_OUTPUT_HANDLE: u32 = 0xFFFFFFF5;

// Control IDs
const ID_LIST_IP: usize = 101;
const ID_BTN_REFRESH: usize = 102;
const ID_EDIT_PORT: usize = 103;
const ID_EDIT_DIR: usize = 104;
const ID_BTN_BROWSE: usize = 105;
const ID_BTN_START_STOP: usize = 106;
const ID_BTN_OPEN_BROWSER: usize = 107;
const ID_BTN_COPY_URL: usize = 108;
const ID_BTN_CMD_GUIDE: usize = 109;
const ID_BTN_CLEAR_LOG: usize = 110;
const ID_LABEL_STATUS: usize = 111;
const ID_EDIT_LOG: usize = 112;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

unsafe fn get_hwnd_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
    from_wide(&buf)
}

unsafe fn set_hwnd_text(hwnd: HWND, text: &str) {
    let wide = to_wide(text);
    SetWindowTextW(hwnd, wide.as_ptr());
}

// ============================================================================
// IPv4 Enumeration (Windows 7-11)
// ============================================================================

#[derive(Clone, Debug)]
struct IpOption {
    ip: Ipv4Addr,
    label: String,
}

fn classify_ipv4(ip: Ipv4Addr) -> &'static str {
    let oct = ip.octets();
    if ip.is_loopback() {
        "Localhost Only"
    } else if oct[0] == 10
        || (oct[0] == 172 && (16..=31).contains(&oct[1]))
        || (oct[0] == 192 && oct[1] == 168)
        {
            "Private LAN / Wi-Fi"
        } else if oct[0] == 169 && oct[1] == 254 {
            "Link-Local (APIPA)"
        } else if oct[0] == 100 && (64..=127).contains(&oct[1]) {
            "Shared / VPN"
        } else {
            "Network Interface"
        }
}

fn get_available_ips() -> Vec<IpOption> {
    let mut detected: Vec<Ipv4Addr> = Vec::new();

    unsafe {
        let mut size: u32 = 0;
        let _ = GetIpAddrTable(null_mut(), &mut size, 1);
        if size > 0 {
            let mut buf = vec![0u8; size as usize];
            let table_ptr = buf.as_mut_ptr() as *mut MIB_IPADDRTABLE;
            if GetIpAddrTable(table_ptr, &mut size, 1) == 0 {
                let count = (*table_ptr).dwNumEntries as usize;
                let rows_ptr = (*table_ptr).table.as_ptr();
                for i in 0..count {
                    let row = *rows_ptr.add(i);
                    // Ignore deleted (0x0040) or disconnected (0x0008)
                    if (row.wType & 0x0048) != 0 {
                        continue;
                    }
                    let ip = Ipv4Addr::from(row.dwAddr.to_ne_bytes());
                    if !ip.is_unspecified() && !ip.is_loopback() && !detected.contains(&ip) {
                        detected.push(ip);
                    }
                }
            }
        }
    }

    let mut options = Vec::new();
    for ip in detected {
        let kind = classify_ipv4(ip);
        options.push(IpOption {
            ip,
            label: format!("{:<16}  -  {}", ip, kind),
        });
    }
    options.push(IpOption {
        ip: Ipv4Addr::new(0, 0, 0, 0),
                 label: "0.0.0.0           -  All Interfaces (LAN + Localhost)".to_string(),
    });
    options.push(IpOption {
        ip: Ipv4Addr::new(127, 0, 0, 1),
                 label: "127.0.0.1         -  Localhost Only (This PC)".to_string(),
    });
    options
}

// ============================================================================
// HTTP Static File Server (python3 -m http.server style)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Idle,
    Running,
    Error,
}

struct SharedLog {
    lines: VecDeque<String>,
}

impl SharedLog {
    fn new() -> Self {
        Self {
            lines: VecDeque::with_capacity(200),
        }
    }

    fn push(&mut self, msg: String) {
        if self.lines.len() >= 200 {
            self.lines.pop_front();
        }
        self.lines.push_back(msg);
    }
}

struct ServerHandle {
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<thread::JoinHandle<()>>,
    bind_ip: Ipv4Addr,
    port: u16,
}

impl ServerHandle {
    fn browser_url(&self) -> String {
        let host = if self.bind_ip.is_unspecified() {
            Ipv4Addr::new(127, 0, 0, 1)
        } else {
            self.bind_ip
        };
        format!("http://{}:{}/", host, self.port)
    }

    fn stop(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
    }
}

fn friendly_bind_error(err: &std::io::Error, ip: Ipv4Addr, port: u16) -> String {
    match err.kind() {
        std::io::ErrorKind::AddrInUse => format!(
            "Port {} is already in use on {}. Choose another port or stop the other program.",
            port, ip
        ),
        std::io::ErrorKind::PermissionDenied => format!(
            "Permission denied binding to {}:{}. Try port >= 1024 or run as Administrator.",
            ip, port
        ),
        std::io::ErrorKind::AddrNotAvailable => format!(
            "IP address {} is not available on this computer. Click 'Refresh IPs'.",
            ip
        ),
        _ => format!("Failed to start server on {}:{}: {}", ip, port, err),
    }
}

fn start_http_server<F>(
    ip: Ipv4Addr,
    port: u16,
    root_dir: PathBuf,
    log_fn: F,
) -> Result<ServerHandle, String>
where
F: Fn(String) + Send + Sync + 'static,
{
    if !root_dir.exists() {
        return Err(format!(
            "Folder does not exist: {}",
            root_dir.display()
        ));
    }
    if !root_dir.is_dir() {
        return Err(format!(
            "Selected path is not a folder: {}",
            root_dir.display()
        ));
    }

    let addr = SocketAddr::new(IpAddr::V4(ip), port);
    let listener = TcpListener::bind(addr).map_err(|e| friendly_bind_error(&e, ip, port))?;
    listener
    .set_nonblocking(true)
    .map_err(|e| format!("Failed to configure listener socket: {}", e))?;

    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop_flag);
    let logger = Arc::new(log_fn);
    let root = Arc::new(root_dir);

    logger(format!(
        "Serving HTTP on {} port {} (root: {})",
                   ip,
                   port,
                   root.display()
    ));

    let handle = thread::spawn(move || {
        while !stop_clone.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, peer)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                    let root_c = Arc::clone(&root);
                    let logger_c = Arc::clone(&logger);
                    thread::spawn(move || {
                        handle_client(stream, peer, &root_c, &*logger_c);
                    });
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    if !stop_clone.load(Ordering::Relaxed) {
                        logger(format!("Accept error: {}", e));
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        }
        logger("Server stopped.".to_string());
    });

    Ok(ServerHandle {
        stop_flag,
       join_handle: Some(handle),
       bind_ip: ip,
       port,
    })
}

fn handle_client(
    mut stream: TcpStream,
    peer: SocketAddr,
    root_dir: &Path,
    log_fn: &dyn Fn(String),
) {
    let peer_ip = peer.ip();
    let mut reader = match stream.try_clone() {
        Ok(s) => BufReader::new(s),
        Err(_) => return,
    };

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() || request_line.trim().is_empty() {
        return;
    }

    // Drain headers
    let mut line = String::new();
    for _ in 0..64 {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) if line == "\r\n" || line == "\n" => break,
            Ok(_) => {}
        }
    }

    let req_trimmed = request_line.trim_end_matches(&['\r', '\n'][..]);
    let parts: Vec<&str> = req_trimmed.split_whitespace().collect();
    if parts.len() < 2 {
        let _ = send_error_response(&mut stream, 400, "Bad Request", "Malformed HTTP request.");
        log_fn(format!("{} \"{}\" 400", peer_ip, req_trimmed));
        return;
    }

    let method = parts[0];
    let raw_target = parts[1];
    if method != "GET" && method != "HEAD" {
        let _ = send_error_response(
            &mut stream,
            405,
            "Method Not Allowed",
            "Only GET and HEAD methods are supported.",
        );
        log_fn(format!("{} \"{}\" 405", peer_ip, req_trimmed));
        return;
    }
    let head_only = method == "HEAD";

    let raw_path = raw_target.split('?').next().unwrap_or("/");
    if raw_path == "/__cmd_guide" {
        let bytes = CMD_GUIDE_HTML.as_bytes();
        let _ = send_bytes_response(
            &mut stream,
            200,
            "OK",
            "text/html; charset=utf-8",
            bytes,
            head_only,
        );
        log_fn(format!("{} \"{}\" 200", peer_ip, req_trimmed));
        return;
    }

    let decoded_path = percent_decode(raw_path);
    let safe_rel = match sanitize_rel_path(&decoded_path) {
        Some(p) => p,
        None => {
            let _ = send_error_response(&mut stream, 403, "Forbidden", "Invalid or unsafe path.");
            log_fn(format!("{} \"{}\" 403", peer_ip, req_trimmed));
            return;
        }
    };

    let full_path = root_dir.join(&safe_rel);
    if !full_path.exists() {
        let _ = send_error_response(&mut stream, 404, "Not Found", "File or directory not found.");
        log_fn(format!("{} \"{}\" 404", peer_ip, req_trimmed));
        return;
    }

    if full_path.is_dir() {
        if !raw_path.ends_with('/') {
            let location = format!("{}/", raw_path);
            let header = format!(
                "HTTP/1.1 301 Moved Permanently\r\nLocation: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                location
            );
            let _ = stream.write_all(header.as_bytes());
            log_fn(format!("{} \"{}\" 301", peer_ip, req_trimmed));
            return;
        }

        let index_html = full_path.join("index.html");
        let index_htm = full_path.join("index.htm");
        if index_html.is_file() {
            let status = serve_file(&mut stream, &index_html, head_only);
            log_fn(format!("{} \"{}\" {}", peer_ip, req_trimmed, status));
            return;
        }
        if index_htm.is_file() {
            let status = serve_file(&mut stream, &index_htm, head_only);
            log_fn(format!("{} \"{}\" {}", peer_ip, req_trimmed, status));
            return;
        }

        match build_directory_listing(&full_path, &decoded_path) {
            Ok(html) => {
                let _ = send_bytes_response(
                    &mut stream,
                    200,
                    "OK",
                    "text/html; charset=utf-8",
                    html.as_bytes(),
                                            head_only,
                );
                log_fn(format!("{} \"{}\" 200", peer_ip, req_trimmed));
            }
            Err(e) => {
                let _ = send_error_response(
                    &mut stream,
                    500,
                    "Internal Server Error",
                    &format!("Cannot read directory: {}", e),
                );
                log_fn(format!("{} \"{}\" 500", peer_ip, req_trimmed));
            }
        }
    } else if full_path.is_file() {
        let status = serve_file(&mut stream, &full_path, head_only);
        log_fn(format!("{} \"{}\" {}", peer_ip, req_trimmed, status));
    } else {
        let _ = send_error_response(&mut stream, 404, "Not Found", "Resource not found.");
        log_fn(format!("{} \"{}\" 404", peer_ip, req_trimmed));
    }
}

fn serve_file(stream: &mut TcpStream, path: &Path, head_only: bool) -> u16 {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(_) => {
            let _ = send_error_response(stream, 403, "Forbidden", "Unable to open file.");
            return 403;
        }
    };
    let len = match file.metadata() {
        Ok(m) => m.len(),
        Err(_) => {
            let _ = send_error_response(stream, 500, "Internal Server Error", "Metadata error.");
            return 500;
        }
    };

    let mime = guess_mime(path);
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        mime, len
    );
    if stream.write_all(header.as_bytes()).is_err() {
        return 500;
    }

    if !head_only {
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut buf = [0u8; 64 * 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if stream.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    200
}

fn send_bytes_response(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        code,
        reason,
        content_type,
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    Ok(())
}

fn send_error_response(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    message: &str,
) -> std::io::Result<()> {
    let body = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{0} {1}</title>\
<style>body{{font-family:Segoe UI,Arial,sans-serif;background:#f8fafc;color:#0f172a;padding:40px;}}\
.box{{max-width:560px;margin:0 auto;background:#fff;border:1px solid #cbd5e1;border-radius:8px;padding:24px;}}</style>\
</head><body><div class=\"box\"><h1>{0} {1}</h1><p>{2}</p></div></body></html>",
code,
html_escape(reason),
                       html_escape(message)
    );
    send_bytes_response(
        stream,
        code,
        reason,
        "text/html; charset=utf-8",
        body.as_bytes(),
                        false,
    )
}

fn build_directory_listing(dir: &Path, url_path: &str) -> std::io::Result<String> {
    let mut dirs: Vec<(String, u64)> = Vec::new();
    let mut files: Vec<(String, u64)> = Vec::new();

    for entry in fs::read_dir(dir)? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let name = entry.file_name().to_string_lossy().to_string();
        let meta = entry.metadata();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        if is_dir {
            dirs.push((name, 0));
        } else {
            files.push((name, size));
        }
    }

    dirs.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    files.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));

    let display_path = if url_path.is_empty() { "/" } else { url_path };
    let mut rows = String::new();

    if display_path != "/" {
        rows.push_str(
            "<tr><td><a href=\"../\">.. (Parent Directory)</a></td><td>-</td></tr>\n",
        );
    }

    for (name, _) in dirs {
        let href = format!("{}/", percent_encode_segment(&name));
        rows.push_str(&format!(
            "<tr><td>&#128193; <a href=\"{}\">{}/</a></td><td>Folder</td></tr>\n",
            href,
            html_escape(&name)
        ));
    }

    for (name, size) in files {
        let href = percent_encode_segment(&name);
        rows.push_str(&format!(
            "<tr><td>&#128196; <a href=\"{}\">{}</a></td><td>{}</td></tr>\n",
            href,
            html_escape(&name),
                               format_size(size)
        ));
    }

    Ok(format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>Directory listing for {0}</title>\
<style>\
body{{font-family:\"Segoe UI\",Arial,sans-serif;background:#f1f5f9;color:#0f172a;margin:0;padding:24px;}}\
.card{{max-width:860px;margin:0 auto;background:#fff;border:1px solid #cbd5e1;border-radius:10px;padding:24px;}}\
.top{{display:flex;justify-content:space-between;align-items:center;border-bottom:2px solid #e2e8f0;padding-bottom:12px;margin-bottom:16px;flex-wrap:wrap;gap:8px;}}\
h1{{margin:0;font-size:1.25rem;}} a{{color:#2563eb;text-decoration:none;}} a:hover{{text-decoration:underline;}}\
table{{width:100%;border-collapse:collapse;}} th,td{{text-align:left;padding:8px 10px;border-bottom:1px solid #e2e8f0;}}\
th{{color:#475569;font-size:0.85rem;text-transform:uppercase;}} td:last-child{{width:120px;color:#64748b;}}\
.guide{{background:#eff6ff;border:1px solid #bfdbfe;padding:6px 12px;border-radius:6px;font-size:0.9rem;}}\
</style></head><body><div class=\"card\">\
<div class=\"top\"><h1>Index of {0}</h1><a class=\"guide\" href=\"/__cmd_guide\">CMD Command Guide</a></div>\
<table><thead><tr><th>Name</th><th>Size</th></tr></thead><tbody>{1}</tbody></table>\
</div></body></html>",
html_escape(display_path),
               rows
    ))
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn sanitize_rel_path(decoded: &str) -> Option<PathBuf> {
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let mut out = PathBuf::new();
    for seg in decoded.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains(':') {
            return None;
        }
        let p = Path::new(seg);
        let mut comps = p.components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(c)), None) => out.push(c),
            _ => return None,
        }
    }
    Some(out)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn guess_mime(path: &Path) -> &'static str {
    let ext = path
    .extension()
    .and_then(|e| e.to_str())
    .unwrap_or("")
    .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

// ============================================================================
// CLI Support (--no-gui / python3 -m http.server style)
// ============================================================================

struct CliOptions {
    no_gui: bool,
    help: bool,
    bind: Ipv4Addr,
    port: u16,
    dir: PathBuf,
}

fn parse_cli_args(args: &[String]) -> Result<CliOptions, String> {
    let mut no_gui = false;
    let mut help = false;
    let mut bind = Ipv4Addr::new(0, 0, 0, 0);
    let mut port: u16 = 8000;
    let mut dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut positional_port_set = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                help = true;
                no_gui = true;
            }
            "--no-gui" | "--cli" => {
                no_gui = true;
            }
            "-b" | "--bind" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value after --bind".to_string());
                }
                bind = args[i]
                .parse::<Ipv4Addr>()
                .map_err(|_| format!("Invalid IPv4 address: {}", args[i]))?;
            }
            "-p" | "--port" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value after --port".to_string());
                }
                port = parse_port(&args[i])?;
                positional_port_set = true;
            }
            "-d" | "--directory" | "--dir" => {
                i += 1;
                if i >= args.len() {
                    return Err("Missing value after --dir".to_string());
                }
                dir = PathBuf::from(&args[i]);
            }
            val if !val.starts_with('-') && !positional_port_set => {
                port = parse_port(val)?;
                positional_port_set = true;
                no_gui = true;
            }
            other => {
                return Err(format!("Unknown argument: {}", other));
            }
        }
        i += 1;
    }

    Ok(CliOptions {
        no_gui,
       help,
       bind,
       port,
       dir,
    })
}

fn parse_port(s: &str) -> Result<u16, String> {
    let p: u16 = s
    .trim()
    .parse()
    .map_err(|_| format!("Invalid port '{}'. Must be 1..65535.", s))?;
    if p == 0 {
        return Err("Port 0 is not allowed. Choose 1..65535.".to_string());
    }
    Ok(p)
}

fn attach_cli_console() {
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            let _ = AllocConsole();
        }
    }
}

fn cli_print(msg: &str) {
    unsafe {
        let con_name = to_wide("CONOUT$");
        let h = CreateFileW(
            con_name.as_ptr(),
                            0x40000000, // GENERIC_WRITE
                            0x00000002, // FILE_SHARE_WRITE
                            null_mut(),
                            3, // OPEN_EXISTING
                            0,
                            null_mut(),
        );
        let line = format!("{}\r\n", msg);
        if !h.is_null() && h != (-1isize as HANDLE) {
            let mut written: u32 = 0;
            WriteFile(h, line.as_ptr(), line.len() as u32, &mut written, null_mut());
            CloseHandle(h);
            return;
        }
        let std_out = GetStdHandle(STD_OUTPUT_HANDLE);
        if !std_out.is_null() && std_out != (-1isize as HANDLE) {
            let mut written: u32 = 0;
            WriteFile(
                std_out,
                line.as_ptr(),
                      line.len() as u32,
                      &mut written,
                      null_mut(),
            );
        }
    }
}

fn run_cli_mode(opts: CliOptions) {
    attach_cli_console();
    if opts.help {
        cli_print("Rust HTTP Server (Windows 7/8/10/11)");
        cli_print("Usage:");
        cli_print("  rust-http-server.exe                        Launch GUI");
        cli_print("  rust-http-server.exe --no-gui [PORT]        Start HTTP server in CMD");
        cli_print("  rust-http-server.exe --no-gui -b IP -p PORT -d DIR");
        cli_print("");
        cli_print("Options:");
        cli_print("  -b, --bind <IP>         IPv4 address to bind (default: 0.0.0.0)");
        cli_print("  -p, --port <PORT>       Port 1..65535 (default: 8000)");
        cli_print("  -d, --dir <FOLDER>      Folder to serve (default: current directory)");
        cli_print("      --no-gui            Run headless in CMD");
        cli_print("  -h, --help              Show this help message");
        return;
    }

    let (tx, rx) = mpsc::channel::<()>();
    match start_http_server(opts.bind, opts.port, opts.dir, |line| cli_print(&line)) {
        Ok(server) => {
            cli_print(&format!("Open in browser: {}", server.browser_url()));
            cli_print(&format!("CMD Guide HTML:  {}__cmd_guide", server.browser_url()));
            cli_print("Press Ctrl+C or close window to stop.");
            let _ = rx.recv();
            drop(tx);
            server.stop();
        }
        Err(err) => {
            cli_print(&format!("ERROR: {}", err));
            std::process::exit(1);
        }
    }
}

// ============================================================================
// Modern Native Win32 GUI
// ============================================================================

struct Palette {
    bg_canvas: HBRUSH,
    bg_card: HBRUSH,
    bg_header: HBRUSH,
    bg_status_idle: HBRUSH,
    bg_status_ok: HBRUSH,
    bg_status_err: HBRUSH,
    border_card: HBRUSH,
    font_title: HFONT,
    font_sub: HFONT,
    font_bold: HFONT,
    font_normal: HFONT,
    font_mono: HFONT,
}

impl Palette {
    unsafe fn new() -> Self {
        let segoe = to_wide("Segoe UI");
        let consolas = to_wide("Consolas");
        Self {
            bg_canvas: CreateSolidBrush(rgb(241, 245, 249)),
            bg_card: CreateSolidBrush(rgb(255, 255, 255)),
            bg_header: CreateSolidBrush(rgb(15, 23, 42)),
            bg_status_idle: CreateSolidBrush(rgb(226, 232, 240)),
            bg_status_ok: CreateSolidBrush(rgb(220, 252, 231)),
            bg_status_err: CreateSolidBrush(rgb(254, 226, 226)),
            border_card: CreateSolidBrush(rgb(203, 213, 225)),
            font_title: CreateFontW(
                -22, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, segoe.as_ptr(),
            ),
            font_sub: CreateFontW(
                -13, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, segoe.as_ptr(),
            ),
            font_bold: CreateFontW(
                -14, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, segoe.as_ptr(),
            ),
            font_normal: CreateFontW(
                -14, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, segoe.as_ptr(),
            ),
            font_mono: CreateFontW(
                -13, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, consolas.as_ptr(),
            ),
        }
    }

    unsafe fn destroy(&self) {
        DeleteObject(self.bg_canvas as *mut c_void);
        DeleteObject(self.bg_card as *mut c_void);
        DeleteObject(self.bg_header as *mut c_void);
        DeleteObject(self.bg_status_idle as *mut c_void);
        DeleteObject(self.bg_status_ok as *mut c_void);
        DeleteObject(self.bg_status_err as *mut c_void);
        DeleteObject(self.border_card as *mut c_void);
        DeleteObject(self.font_title as *mut c_void);
        DeleteObject(self.font_sub as *mut c_void);
        DeleteObject(self.font_bold as *mut c_void);
        DeleteObject(self.font_normal as *mut c_void);
        DeleteObject(self.font_mono as *mut c_void);
    }
}

#[derive(Copy, Clone)]
struct Controls {
    hwnd_main: HWND,
    list_ip: HWND,
    btn_refresh: HWND,
    edit_port: HWND,
    edit_dir: HWND,
    btn_browse: HWND,
    btn_start_stop: HWND,
    btn_open_browser: HWND,
    btn_copy_url: HWND,
    btn_cmd_guide: HWND,
    btn_clear_log: HWND,
    label_status: HWND,
    edit_log: HWND,
}

struct AppState {
    palette: Palette,
    controls: Option<Controls>,
    ips: Vec<IpOption>,
    server: Option<ServerHandle>,
    status_kind: StatusKind,
    status_text: String,
    log_queue: Arc<Mutex<SharedLog>>,
}

thread_local! {
    static APP_STATE: RefCell<Option<AppState>> = RefCell::new(None);
}

unsafe fn set_font(hwnd: HWND, font: HFONT) {
    SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
}

unsafe fn create_ctl(
    class_name: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    id: usize,
    hinst: HINSTANCE,
    font: HFONT,
) -> HWND {
    let cls = to_wide(class_name);
    let txt = to_wide(text);
    let hwnd = CreateWindowExW(
        ex_style,
        cls.as_ptr(),
                               txt.as_ptr(),
                               WS_CHILD | WS_VISIBLE | style,
                               x,
                               y,
                               w,
                               h,
                               parent,
                               id as HMENU,
                               hinst,
                               null_mut(),
    );
    set_font(hwnd, font);
    hwnd
}

unsafe fn populate_ip_listbox(list_ip: HWND, ips: &[IpOption]) {
    SendMessageW(list_ip, LB_RESETCONTENT, 0, 0);
    for opt in ips {
        let w = to_wide(&opt.label);
        SendMessageW(list_ip, LB_ADDSTRING, 0, w.as_ptr() as isize);
    }
    SendMessageW(list_ip, LB_SETITEMHEIGHT, 0, 20);
    if !ips.is_empty() {
        SendMessageW(list_ip, LB_SETCURSEL, 0, 0);
    }
}

unsafe fn update_status_ui(ctl: Controls, kind: StatusKind, msg: &str) {
    APP_STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.status_kind = kind;
            st.status_text = msg.to_string();
        }
    });
    set_hwnd_text(ctl.label_status, &format!("  {}", msg));
    InvalidateRect(ctl.label_status, null(), 1);
}

unsafe fn sync_running_buttons(ctl: Controls, running: bool) {
    if running {
        set_hwnd_text(ctl.btn_start_stop, "Stop Server");
        EnableWindow(ctl.btn_open_browser, 1);
        EnableWindow(ctl.btn_copy_url, 1);
        EnableWindow(ctl.list_ip, 0);
        EnableWindow(ctl.btn_refresh, 0);
        EnableWindow(ctl.edit_port, 0);
        EnableWindow(ctl.edit_dir, 0);
        EnableWindow(ctl.btn_browse, 0);
    } else {
        set_hwnd_text(ctl.btn_start_stop, "Start Server");
        EnableWindow(ctl.btn_open_browser, 0);
        EnableWindow(ctl.btn_copy_url, 0);
        EnableWindow(ctl.list_ip, 1);
        EnableWindow(ctl.btn_refresh, 1);
        EnableWindow(ctl.edit_port, 1);
        EnableWindow(ctl.edit_dir, 1);
        EnableWindow(ctl.btn_browse, 1);
    }
    InvalidateRect(ctl.btn_start_stop, null(), 1);
    InvalidateRect(ctl.btn_open_browser, null(), 1);
    InvalidateRect(ctl.btn_copy_url, null(), 1);
    InvalidateRect(ctl.btn_refresh, null(), 1);
    InvalidateRect(ctl.btn_browse, null(), 1);
}

unsafe fn append_log_line(edit_log: HWND, line: &str) {
    let existing_len = GetWindowTextLengthW(edit_log);
    if existing_len > 28000 {
        set_hwnd_text(edit_log, "");
    }
    let len = GetWindowTextLengthW(edit_log);
    SendMessageW(edit_log, EM_SETSEL, len as usize, len as isize);
    let formatted = format!("{}\r\n", line);
    let w = to_wide(&formatted);
    SendMessageW(edit_log, EM_REPLACESEL, 0, w.as_ptr() as isize);
}

unsafe fn open_url_or_file(hwnd: HWND, target: &str) {
    let op = to_wide("open");
    let file = to_wide(target);
    let res = ShellExecuteW(hwnd, op.as_ptr(), file.as_ptr(), null(), null(), SW_SHOWNORMAL);
    if (res as usize) <= 32 {
        let title = to_wide("Open Error");
        let msg = to_wide(&format!("Could not open: {}", target));
        MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

unsafe fn open_cmd_guide(hwnd: HWND) {
    let running_url = APP_STATE.with(|cell| {
        cell.borrow()
        .as_ref()
        .and_then(|st| st.server.as_ref().map(|s| format!("{}__cmd_guide", s.browser_url())))
    });

    if let Some(url) = running_url {
        open_url_or_file(hwnd, &url);
        return;
    }

    let path = env::temp_dir().join("rust-http-cmd-guide.html");
    match fs::write(&path, CMD_GUIDE_HTML.as_bytes()) {
        Ok(()) => open_url_or_file(hwnd, &path.to_string_lossy()),
        Err(e) => {
            let title = to_wide("Error");
            let msg = to_wide(&format!("Could not create CMD guide HTML file: {}", e));
            MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
        }
    }
}

unsafe fn copy_to_clipboard(hwnd: HWND, text: &str) -> bool {
    let wide = to_wide(text);
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
    if hmem.is_null() {
        return false;
    }
    let ptr = GlobalLock(hmem) as *mut u16;
    if ptr.is_null() {
        return false;
    }
    std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
    GlobalUnlock(hmem);

    if OpenClipboard(hwnd) == 0 {
        return false;
    }
    EmptyClipboard();
    let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
    CloseClipboard();
    ok
}

unsafe fn browse_folder(hwnd: HWND) -> Option<String> {
    let mut display_buf = [0u16; 260];
    let title = to_wide("Select Root Folder to Serve");
    let mut bi = BROWSEINFOW {
        hwndOwner: hwnd,
        pidlRoot: null_mut(),
        pszDisplayName: display_buf.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_EDITBOX | BIF_NEWDIALOGSTYLE,
        lpfn: null(),
        lParam: 0,
        iImage: 0,
    };
    let pidl = SHBrowseForFolderW(&mut bi);
    if pidl.is_null() {
        return None;
    }
    let mut path_buf = [0u16; 1024];
    let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
    CoTaskMemFree(pidl);
    if ok != 0 {
        Some(from_wide(&path_buf))
    } else {
        None
    }
}

unsafe fn handle_start_stop(ctl: Controls) {
    let existing = APP_STATE.with(|cell| {
        cell.borrow_mut().as_mut().and_then(|st| st.server.take())
    });

    if let Some(srv) = existing {
        srv.stop();
        sync_running_buttons(ctl, false);
        update_status_ui(ctl, StatusKind::Idle, "Server stopped. Select an IP to start again.");
        return;
    }

    let sel_idx = SendMessageW(ctl.list_ip, LB_GETCURSEL, 0, 0);
    let selected_ip = APP_STATE.with(|cell| {
        cell.borrow().as_ref().and_then(|st| {
            if sel_idx >= 0 && (sel_idx as usize) < st.ips.len() {
                Some(st.ips[sel_idx as usize].ip)
            } else {
                None
            }
        })
    });

    let ip = match selected_ip {
        Some(ip) => ip,
        None => {
            let msg = "Please select an IP address from the list.";
            update_status_ui(ctl, StatusKind::Error, msg);
            let title = to_wide("Selection Error");
            let body = to_wide(msg);
            MessageBoxW(ctl.hwnd_main, body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
            return;
        }
    };

    let port_str = get_hwnd_text(ctl.edit_port);
    let port = match parse_port(&port_str) {
        Ok(p) => p,
        Err(err) => {
            update_status_ui(ctl, StatusKind::Error, &err);
            let title = to_wide("Port Error");
            let body = to_wide(&err);
            MessageBoxW(ctl.hwnd_main, body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
            return;
        }
    };

    let dir_str = get_hwnd_text(ctl.edit_dir).trim().to_string();
    if dir_str.is_empty() {
        let err = "Please specify a folder to serve.";
        update_status_ui(ctl, StatusKind::Error, err);
        let title = to_wide("Folder Error");
        let body = to_wide(err);
        MessageBoxW(ctl.hwnd_main, body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
        return;
    }

    let log_queue = APP_STATE.with(|cell| {
        cell.borrow().as_ref().map(|st| Arc::clone(&st.log_queue)).unwrap()
    });
    let hwnd_target = ctl.hwnd_main as usize;

    let res = start_http_server(ip, port, PathBuf::from(&dir_str), move |line| {
        if let Ok(mut q) = log_queue.lock() {
            q.push(line);
        }
        PostMessageW(hwnd_target as HWND, WM_APP_LOG, 0, 0);
    });

    match res {
        Ok(srv) => {
            let url = srv.browser_url();
            let status_msg = if ip.is_unspecified() {
                format!("Running on ALL IPs (port {})  -  Open {}", port, url)
            } else {
                format!("Running at {}", url)
            };
            APP_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.server = Some(srv);
                }
            });
            sync_running_buttons(ctl, true);
            update_status_ui(ctl, StatusKind::Running, &status_msg);
        }
        Err(err) => {
            update_status_ui(ctl, StatusKind::Error, &err);
            append_log_line(ctl.edit_log, &format!("[ERROR] {}", err));
            let title = to_wide("Server Start Failed");
            let body = to_wide(&err);
            MessageBoxW(ctl.hwnd_main, body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
        }
    }
}

unsafe fn draw_owner_button(dis: &DRAWITEMSTRUCT, font: HFONT, running: bool) {
    let hdc = dis.hDC;
    let rc = dis.rcItem;
    let disabled = (dis.itemState & ODS_DISABLED) != 0;
    let pressed = (dis.itemState & ODS_SELECTED) != 0;

    let (bg, border, fg) = match dis.CtlID as usize {
        ID_BTN_START_STOP => {
            if running {
                if pressed {
                    (rgb(185, 28, 28), rgb(153, 27, 27), rgb(255, 255, 255))
                } else {
                    (rgb(220, 38, 38), rgb(185, 28, 28), rgb(255, 255, 255))
                }
            } else if pressed {
                (rgb(67, 56, 202), rgb(55, 48, 163), rgb(255, 255, 255))
            } else {
                (rgb(79, 70, 229), rgb(67, 56, 202), rgb(255, 255, 255))
            }
        }
        ID_BTN_CMD_GUIDE => {
            if pressed {
                (rgb(219, 234, 254), rgb(59, 130, 246), rgb(30, 64, 175))
            } else {
                (rgb(239, 246, 255), rgb(147, 197, 253), rgb(29, 78, 216))
            }
        }
        _ => {
            if disabled {
                (rgb(241, 245, 249), rgb(226, 232, 240), rgb(148, 163, 184))
            } else if pressed {
                (rgb(226, 232, 240), rgb(148, 163, 184), rgb(15, 23, 42))
            } else {
                (rgb(255, 255, 255), rgb(203, 213, 225), rgb(30, 41, 59))
            }
        }
    };

    let parent_bg = CreateSolidBrush(rgb(241, 245, 249));
    FillRect(hdc, &rc, parent_bg);
    DeleteObject(parent_bg as *mut c_void);

    let brush = CreateSolidBrush(bg);
    let pen = CreatePen(PS_SOLID, 1, border);
    let old_brush = SelectObject(hdc, brush as *mut c_void);
    let old_pen = SelectObject(hdc, pen);
    RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, 8, 8);
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    DeleteObject(brush as *mut c_void);
    DeleteObject(pen);

    let text = get_hwnd_text(dis.hwndItem);
    let wide = to_wide(&text);
    let old_font = SelectObject(hdc, font as *mut c_void);
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, fg);
    let mut text_rc = rc;
    DrawTextW(
        hdc,
        wide.as_ptr(),
              -1,
              &mut text_rc,
              DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old_font);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_CREATE => {
            let hinst = GetModuleHandleW(null());
            let (f_bold, f_norm, f_mono, ips) = APP_STATE.with(|cell| {
                let borrow = cell.borrow();
                let st = borrow.as_ref().unwrap();
                (
                    st.palette.font_bold,
                 st.palette.font_normal,
                 st.palette.font_mono,
                 st.ips.clone(),
                )
            });

            let cwd = env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .to_string_lossy()
            .to_string();

            // Card 1: Network & Folder Settings
            create_ctl(
                "STATIC",
                "Select IP Address to Run:",
                0,
                0,
                30,
                88,
                260,
                20,
                hwnd,
                201,
                hinst,
                f_bold,
            );
            let btn_refresh = create_ctl(
                "BUTTON",
                "Refresh IPs",
                BS_OWNERDRAW | WS_TABSTOP,
                0,
                560,
                84,
                114,
                26,
                hwnd,
                ID_BTN_REFRESH,
                hinst,
                f_norm,
            );
            let list_ip = create_ctl(
                "LISTBOX",
                "",
                LBS_NOTIFY | WS_VSCROLL | WS_BORDER | WS_TABSTOP,
                0,
                30,
                116,
                644,
                96,
                hwnd,
                ID_LIST_IP,
                hinst,
                f_mono,
            );
            populate_ip_listbox(list_ip, &ips);

            create_ctl(
                "STATIC",
                "Port:",
                SS_CENTERIMAGE,
                0,
                30,
                222,
                40,
                26,
                hwnd,
                202,
                hinst,
                f_bold,
            );
            let edit_port = create_ctl(
                "EDIT",
                "8000",
                ES_NUMBER | ES_AUTOHSCROLL | WS_BORDER | WS_TABSTOP,
                0,
                74,
                222,
                76,
                26,
                hwnd,
                ID_EDIT_PORT,
                hinst,
                f_norm,
            );
            create_ctl(
                "STATIC",
                "Folder:",
                SS_CENTERIMAGE,
                0,
                166,
                222,
                52,
                26,
                hwnd,
                203,
                hinst,
                f_bold,
            );
            let edit_dir = create_ctl(
                "EDIT",
                &cwd,
                ES_AUTOHSCROLL | WS_BORDER | WS_TABSTOP,
                0,
                222,
                222,
                352,
                26,
                hwnd,
                ID_EDIT_DIR,
                hinst,
                f_norm,
            );
            let btn_browse = create_ctl(
                "BUTTON",
                "Browse...",
                BS_OWNERDRAW | WS_TABSTOP,
                0,
                582,
                222,
                92,
                26,
                hwnd,
                ID_BTN_BROWSE,
                hinst,
                f_norm,
            );

            // Action Buttons
            let btn_start_stop = create_ctl(
                "BUTTON",
                "Start Server",
                BS_OWNERDRAW | WS_TABSTOP,
                0,
                16,
                280,
                148,
                36,
                hwnd,
                ID_BTN_START_STOP,
                hinst,
                f_bold,
            );
            let btn_open_browser = create_ctl(
                "BUTTON",
                "Open Browser",
                BS_OWNERDRAW | WS_TABSTOP,
                0,
                176,
                280,
                136,
                36,
                hwnd,
                ID_BTN_OPEN_BROWSER,
                hinst,
                f_norm,
            );
            let btn_copy_url = create_ctl(
                "BUTTON",
                "Copy URL",
                BS_OWNERDRAW | WS_TABSTOP,
                0,
                324,
                280,
                114,
                36,
                hwnd,
                ID_BTN_COPY_URL,
                hinst,
                f_norm,
            );
            let btn_cmd_guide = create_ctl(
                "BUTTON",
                "CMD Guide (HTML)",
                                           BS_OWNERDRAW | WS_TABSTOP,
                                           0,
                                           528,
                                           280,
                                           160,
                                           36,
                                           hwnd,
                                           ID_BTN_CMD_GUIDE,
                                           hinst,
                                           f_bold,
            );

            // Status Banner
            let label_status = create_ctl(
                "STATIC",
                "  Ready - Select an IP address and click Start Server.",
                SS_CENTERIMAGE | WS_BORDER,
                0,
                16,
                328,
                672,
                32,
                hwnd,
                ID_LABEL_STATUS,
                hinst,
                f_bold,
            );

            // Card 2: Activity & Error Log
            create_ctl(
                "STATIC",
                "Server Activity & Error Log:",
                0,
                0,
                30,
                382,
                260,
                20,
                hwnd,
                204,
                hinst,
                f_bold,
            );
            let btn_clear_log = create_ctl(
                "BUTTON",
                "Clear Log",
                BS_OWNERDRAW | WS_TABSTOP,
                0,
                586,
                378,
                88,
                24,
                hwnd,
                ID_BTN_CLEAR_LOG,
                hinst,
                f_norm,
            );
            let edit_log = create_ctl(
                "EDIT",
                "",
                ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | WS_VSCROLL | WS_BORDER,
                WS_EX_CLIENTEDGE,
                30,
                408,
                644,
                148,
                hwnd,
                ID_EDIT_LOG,
                hinst,
                f_mono,
            );

            let controls = Controls {
                hwnd_main: hwnd,
                list_ip,
                btn_refresh,
                edit_port,
                edit_dir,
                btn_browse,
                btn_start_stop,
                btn_open_browser,
                btn_copy_url,
                btn_cmd_guide,
                btn_clear_log,
                label_status,
                edit_log,
            };

            APP_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.controls = Some(controls);
                }
            });
            sync_running_buttons(controls, false);
            append_log_line(
                edit_log,
                "Ready. Tip: Click 'CMD Guide (HTML)' for command-line instructions.",
            );
            0
        }

        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);

            let (bg_canvas, bg_card, bg_header, border_card, f_title, f_sub) =
            APP_STATE.with(|cell| {
                let b = cell.borrow();
                let st = b.as_ref().unwrap();
                (
                    st.palette.bg_canvas,
                 st.palette.bg_card,
                 st.palette.bg_header,
                 st.palette.border_card,
                 st.palette.font_title,
                 st.palette.font_sub,
                )
            });

            let full = RECT {
                left: 0,
                top: 0,
                right: 704,
                bottom: 580,
            };
            FillRect(hdc, &full, bg_canvas);

            // Top Dark Header Banner
            let header_rc = RECT {
                left: 0,
                top: 0,
                right: 704,
                bottom: 64,
            };
            FillRect(hdc, &header_rc, bg_header);

            SetBkMode(hdc, TRANSPARENT);
            let old_font = SelectObject(hdc, f_title as *mut c_void);
            SetTextColor(hdc, rgb(255, 255, 255));
            let title_w = to_wide("Rust HTTP Server");
            let mut trc = RECT {
                left: 20,
                top: 10,
                right: 680,
                bottom: 38,
            };
            DrawTextW(hdc, title_w.as_ptr(), -1, &mut trc, DT_LEFT | DT_SINGLELINE);

            SelectObject(hdc, f_sub as *mut c_void);
            SetTextColor(hdc, rgb(148, 163, 184));
            let sub_w = to_wide("Fast static file server for Windows 7 / 8 / 10 / 11  (python3 -m http.server style)");
            let mut src = RECT {
                left: 20,
                top: 38,
                right: 684,
                bottom: 58,
            };
            DrawTextW(hdc, sub_w.as_ptr(), -1, &mut src, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
            SelectObject(hdc, old_font);

            // Card 1
            let card1 = RECT {
                left: 16,
                top: 76,
                right: 688,
                bottom: 264,
            };
            FillRect(hdc, &card1, bg_card);
            FrameRect(hdc, &card1, border_card);

            // Card 2
            let card2 = RECT {
                left: 16,
                top: 370,
                right: 688,
                bottom: 568,
            };
            FillRect(hdc, &card2, bg_card);
            FrameRect(hdc, &card2, border_card);

            EndPaint(hwnd, &ps);
            0
        }

        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let ctl_hwnd = lparam as HWND;
            APP_STATE.with(|cell| {
                let borrow = cell.borrow();
                if let Some(st) = borrow.as_ref() {
                    if let Some(ctl) = st.controls {
                        if ctl_hwnd == ctl.label_status {
                            SetBkMode(hdc, TRANSPARENT);
                            match st.status_kind {
                                StatusKind::Idle => {
                                    SetTextColor(hdc, rgb(30, 41, 59));
                                    return st.palette.bg_status_idle as isize;
                                }
                                StatusKind::Running => {
                                    SetTextColor(hdc, rgb(22, 101, 52));
                                    return st.palette.bg_status_ok as isize;
                                }
                                StatusKind::Error => {
                                    SetTextColor(hdc, rgb(153, 27, 27));
                                    return st.palette.bg_status_err as isize;
                                }
                            }
                        }
                        if ctl_hwnd == ctl.edit_log {
                            SetTextColor(hdc, rgb(15, 23, 42));
                            SetBkColor(hdc, rgb(248, 250, 252));
                            return st.palette.bg_card as isize;
                        }
                    }
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(hdc, rgb(30, 41, 59));
                    return st.palette.bg_card as isize;
                }
                0
            })
        }

        WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, rgb(15, 23, 42));
            SetBkColor(hdc, rgb(255, 255, 255));
            APP_STATE.with(|cell| {
                cell.borrow()
                .as_ref()
                .map(|st| st.palette.bg_card as isize)
                .unwrap_or(0)
            })
        }

        WM_DRAWITEM => {
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            let (font, running) = APP_STATE.with(|cell| {
                let b = cell.borrow();
                let st = b.as_ref().unwrap();
                let f = if dis.CtlID as usize == ID_BTN_START_STOP
                || dis.CtlID as usize == ID_BTN_CMD_GUIDE
                {
                    st.palette.font_bold
                } else {
                    st.palette.font_normal
                };
                (f, st.server.is_some())
            });
            draw_owner_button(dis, font, running);
            1
        }

        WM_APP_LOG => {
            let (ctl_opt, lines) = APP_STATE.with(|cell| {
                let b = cell.borrow();
                if let Some(st) = b.as_ref() {
                    let mut drained = Vec::new();
                    if let Ok(mut q) = st.log_queue.lock() {
                        while let Some(line) = q.lines.pop_front() {
                            drained.push(line);
                        }
                    }
                    (st.controls, drained)
                } else {
                    (None, Vec::new())
                }
            });
            if let Some(ctl) = ctl_opt {
                for line in lines {
                    append_log_line(ctl.edit_log, &line);
                }
            }
            0
        }

        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let code = ((wparam >> 16) & 0xFFFF) as u16;
            let ctl_opt = APP_STATE.with(|cell| cell.borrow().as_ref().and_then(|s| s.controls));
            let ctl = match ctl_opt {
                Some(c) => c,
                None => return DefWindowProcW(hwnd, msg, wparam, lparam),
            };

            if code == BN_CLICKED {
                match id {
                    ID_BTN_REFRESH => {
                        let ips = get_available_ips();
                        populate_ip_listbox(ctl.list_ip, &ips);
                        APP_STATE.with(|cell| {
                            if let Some(st) = cell.borrow_mut().as_mut() {
                                st.ips = ips;
                            }
                        });
                        append_log_line(ctl.edit_log, "IP address list refreshed.");
                    }
                    ID_BTN_BROWSE => {
                        if let Some(path) = browse_folder(hwnd) {
                            set_hwnd_text(ctl.edit_dir, &path);
                        }
                    }
                    ID_BTN_START_STOP => {
                        handle_start_stop(ctl);
                    }
                    ID_BTN_OPEN_BROWSER => {
                        let url = APP_STATE.with(|cell| {
                            cell.borrow()
                            .as_ref()
                            .and_then(|st| st.server.as_ref().map(|s| s.browser_url()))
                        });
                        if let Some(u) = url {
                            open_url_or_file(hwnd, &u);
                        }
                    }
                    ID_BTN_COPY_URL => {
                        let url = APP_STATE.with(|cell| {
                            cell.borrow()
                            .as_ref()
                            .and_then(|st| st.server.as_ref().map(|s| s.browser_url()))
                        });
                        if let Some(u) = url {
                            if copy_to_clipboard(hwnd, &u) {
                                update_status_ui(
                                    ctl,
                                    StatusKind::Running,
                                    &format!("Copied URL to clipboard: {}", u),
                                );
                            } else {
                                let t = to_wide("Clipboard");
                                let m = to_wide("Unable to access clipboard.");
                                MessageBoxW(hwnd, m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONINFORMATION);
                            }
                        }
                    }
                    ID_BTN_CMD_GUIDE => {
                        open_cmd_guide(hwnd);
                    }
                    ID_BTN_CLEAR_LOG => {
                        set_hwnd_text(ctl.edit_log, "");
                    }
                    _ => {}
                }
            } else if id == ID_LIST_IP && code == LBN_DBLCLK {
                let running = APP_STATE.with(|cell| {
                    cell.borrow().as_ref().map(|s| s.server.is_some()).unwrap_or(false)
                });
                if !running {
                    handle_start_stop(ctl);
                }
            } else if id == ID_LIST_IP && code == LBN_SELCHANGE {
                let sel_idx = SendMessageW(ctl.list_ip, LB_GETCURSEL, 0, 0);
                let label = APP_STATE.with(|cell| {
                    cell.borrow().as_ref().and_then(|st| {
                        if sel_idx >= 0 && (sel_idx as usize) < st.ips.len() {
                            Some(format!("Selected IP: {} - Click Start Server.", st.ips[sel_idx as usize].ip))
                        } else {
                            None
                        }
                    })
                });
                if let Some(txt) = label {
                    update_status_ui(ctl, StatusKind::Idle, &txt);
                }
            }
            0
        }

        WM_CLOSE => {
            let srv = APP_STATE.with(|cell| {
                cell.borrow_mut().as_mut().and_then(|st| st.server.take())
            });
            if let Some(s) = srv {
                s.stop();
            }
            DestroyWindow(hwnd);
            0
        }

        WM_DESTROY => {
            APP_STATE.with(|cell| {
                if let Some(st) = cell.borrow_mut().take() {
                    st.palette.destroy();
                }
            });
            PostQuitMessage(0);
            0
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn run_gui_mode() {
    unsafe {
        let _ = CoInitializeEx(null_mut(), 0x2); // COINIT_APARTMENTTHREADED
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: 0x00004000 | 0x000000FF,
        };
        InitCommonControlsEx(&icc);

        let palette = Palette::new();
        let ips = get_available_ips();
        APP_STATE.with(|cell| {
            *cell.borrow_mut() = Some(AppState {
                palette,
                controls: None,
                ips,
                server: None,
                status_kind: StatusKind::Idle,
                status_text: "Ready".to_string(),
                                      log_queue: Arc::new(Mutex::new(SharedLog::new())),
            });
        });

        let hinst = GetModuleHandleW(null());
        let cls_name = to_wide("RustHttpServerMainWin");
        let wnd_title = to_wide("Rust HTTP Server - Windows 7/8/10/11");

        let wcex = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: LoadIconW(null_mut(), 32512 as *const u16),
            hCursor: LoadCursorW(null_mut(), 32512 as *const u16),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls_name.as_ptr(),
            hIconSm: LoadIconW(null_mut(), 32512 as *const u16),
        };

        if RegisterClassExW(&wcex) == 0 {
            let t = to_wide("Startup Error");
            let m = to_wide("Failed to register Win32 window class.");
            MessageBoxW(null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR);
            return;
        }

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 704,
            bottom: 580,
        };
        AdjustWindowRectEx(&mut rect, style, 0, 0);
        let win_w = rect.right - rect.left;
        let win_h = rect.bottom - rect.top;
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let pos_x = ((screen_w - win_w) / 2).max(0);
        let pos_y = ((screen_h - win_h) / 2).max(0);

        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
                                   wnd_title.as_ptr(),
                                   style,
                                   pos_x,
                                   pos_y,
                                   win_w,
                                   win_h,
                                   null_mut(),
                                   null_mut(),
                                   hinst,
                                   null_mut(),
        );

        if hwnd.is_null() {
            let t = to_wide("Startup Error");
            let m = to_wide("Failed to create application window.");
            MessageBoxW(null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR);
            return;
        }

        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

// ============================================================================
// Entry Point & Unit Tests
// ============================================================================

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 {
        match parse_cli_args(&args) {
            Ok(opts) if opts.no_gui || opts.help => {
                run_cli_mode(opts);
            }
            Ok(_) => {
                run_gui_mode();
            }
            Err(err) => {
                attach_cli_console();
                cli_print(&format!("Error: {}", err));
                cli_print("Run with --help for usage.");
                std::process::exit(1);
            }
        }
    } else {
        run_gui_mode();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_rel_path_blocks_traversal() {
        assert!(sanitize_rel_path("/../secret.txt").is_none());
        assert!(sanitize_rel_path("/a/../../b").is_none());
        assert!(sanitize_rel_path("/C:/Windows").is_none());
        assert!(sanitize_rel_path("/a\\b").is_none());
        assert_eq!(
            sanitize_rel_path("/docs/hello.html"),
                   Some(PathBuf::from("docs").join("hello.html"))
        );
    }

    #[test]
    fn test_percent_decode() {
        assert_eq!(percent_decode("/my%20file%2B1.txt"), "/my file+1.txt");
    }

    #[test]
    fn test_parse_port_and_cli() {
        assert_eq!(parse_port("8080").unwrap(), 8080);
        assert!(parse_port("0").is_err());
        assert!(parse_port("99999").is_err());

        let args = vec![
            "app.exe".to_string(),
            "--no-gui".to_string(),
            "--bind".to_string(),
            "127.0.0.1".to_string(),
            "--port".to_string(),
            "9000".to_string(),
        ];
        let opts = parse_cli_args(&args).unwrap();
        assert!(opts.no_gui);
        assert_eq!(opts.bind, Ipv4Addr::new(127, 0, 0, 1));
        assert_eq!(opts.port, 9000);
    }
}
