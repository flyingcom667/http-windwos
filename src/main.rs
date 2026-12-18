// Release builds use the WINDOWS subsystem (no console flash on double-click).
// CLI mode attaches to the parent cmd console at runtime.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ips;
mod pages;
mod server;
#[cfg(windows)]
mod gui;

use std::io::Write;
use std::path::PathBuf;

const USAGE: &str = "\
RustHTTP 1.0.0 - tiny single-file HTTP file server (Windows 7/8/8.1/10/11)

USAGE:
rusthttp.exe                          Open the GUI (pick IP / port / folder)
rusthttp.exe [PORT]                   Serve current folder (like: python -m http.server)
rusthttp.exe --nogui [OPTIONS]        Serve without GUI

OPTIONS:
-b, --bind <IP>      Address to listen on         (default: 0.0.0.0 = all interfaces)
-p, --port <PORT>    Port number 1-65535          (default: 8000)
-d, --dir <PATH>     Folder to share              (default: current folder)
-h, --help           Show this help

EXAMPLES:
rusthttp.exe 9000
rusthttp.exe --nogui --bind 127.0.0.1 --port 9000 --dir \"C:\\share\"

While running:  http://127.0.0.1:8000/   |   CMD guide page: /__help   |   Ctrl+C stops
";

struct Cli {
    nogui: bool,
    help: bool,
    bind: Option<String>,
    port: u16,
    dir: Option<String>,
    error: Option<String>,
}

fn parse_args(args: &[String]) -> Cli {
    let mut c = Cli { nogui: false, help: false, bind: None, port: 8000, dir: None, error: None };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--nogui" | "--cli" => c.nogui = true,
            "-h" | "--help" | "/?" => c.help = true,
            "-b" | "--bind" => {
                i += 1;
                match args.get(i) {
                    Some(v) => { c.bind = Some(v.clone()); c.nogui = true; }
                    None => c.error = Some("--bind needs a value, e.g. --bind 127.0.0.1".into()),
                }
            }
            "-p" | "--port" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<u16>().ok()) {
                    Some(p) if p > 0 => { c.port = p; c.nogui = true; }
                    _ => c.error = Some("--port needs a number 1-65535".into()),
                }
            }
            "-d" | "--dir" | "--directory" => {
                i += 1;
                match args.get(i) {
                    Some(v) => { c.dir = Some(v.clone()); c.nogui = true; }
                    None => c.error = Some("--dir needs a folder path".into()),
                }
            }
            _ => match a.parse::<u16>() {
                Ok(p) if p > 0 => { c.port = p; c.nogui = true; }
                _ => c.error = Some(format!("Unknown argument: {}  (try --help)", a)),
            },
        }
        i += 1;
    }
    c
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = parse_args(&args);
    let code = if cli.help || cli.nogui || cli.error.is_some() {
        run_cli(cli)
    } else {
        run_gui()
    };
    std::process::exit(code);
}

#[cfg(windows)]
fn run_gui() -> i32 { gui::run() }
#[cfg(not(windows))]
fn run_gui() -> i32 { eprintln!("The GUI is Windows-only. Use --nogui."); 1 }

fn run_cli(cli: Cli) -> i32 {
    let mut out = console_output();
    if let Some(err) = cli.error {
        let _ = writeln!(out, "Error: {}\n", err);
        let _ = out.write_all(USAGE.as_bytes());
        return 2;
    }
    if cli.help {
        let _ = out.write_all(USAGE.as_bytes());
        return 0;
    }

    let dir = cli.dir.map(PathBuf::from)
    .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    if !dir.is_dir() {
        let _ = writeln!(out, "Error: folder does not exist: {}", dir.display());
        return 2;
    }
    let bind = cli.bind.unwrap_or_else(|| "0.0.0.0".into());

    let (tx, rx) = std::sync::mpsc::channel();
    match server::start(server::Config { bind: bind.clone(), port: cli.port, dir: dir.clone() }, tx) {
        Ok(_) => {}
        Err(e) => { let _ = writeln!(out, "Error: {}", e); return 1; }
    }

    let _ = writeln!(out, "\nRustHTTP 1.0.0 - single-file HTTP server");
    let _ = writeln!(out, "  Folder : {}", dir.display());
    let _ = writeln!(out, "  Bind   : {}:{}", bind, cli.port);
    if bind == "0.0.0.0" {
        let _ = writeln!(out, "  URLs   : http://127.0.0.1:{}/  (this PC)", cli.port);
        for e in ips::list() {
            if e.ip != "0.0.0.0" && e.ip != "127.0.0.1" {
                let _ = writeln!(out, "           http://{}:{}/  ({})", e.ip, cli.port, e.label);
            }
        }
    } else {
        let _ = writeln!(out, "  URL    : http://{}:{}/", bind, cli.port);
    }
    let _ = writeln!(out, "  Guide  : http://127.0.0.1:{}/__help   -  Ctrl+C stops\n", cli.port);

    for msg in rx {
        match msg {
            server::Msg::Log(s) => { let _ = writeln!(out, "{}", s); }
            server::Msg::Stopped => break,
        }
    }
    0
}

/// GUI-subsystem exe has no stdout when started from cmd — attach to the parent console.
#[cfg(windows)]
fn console_output() -> Box<dyn Write> {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
        fn AllocConsole() -> i32;
    }
    unsafe {
        if AttachConsole(u32::MAX) == 0 { // ATTACH_PARENT_PROCESS = (DWORD)-1
            AllocConsole();               // started from Explorer with --nogui: give it a console
        }
    }
    match std::fs::OpenOptions::new().write(true).open("CONOUT$") {
        Ok(f) => Box::new(f),
        Err(_) => Box::new(std::io::stdout()),
    }
}
#[cfg(not(windows))]
fn console_output() -> Box<dyn Write> { Box::new(std::io::stdout()) }

#[cfg(windows)]
pub fn fatal_box(msg: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let t: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    let c: Vec<u16> = "RustHTTP".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x10); }
}
