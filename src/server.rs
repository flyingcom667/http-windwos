use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::pages;

pub struct Config { pub bind: String, pub port: u16, pub dir: PathBuf }
pub enum Msg { Log(String), Stopped }
pub struct Handle { pub stop: Arc<AtomicBool> }

pub struct Entry { pub name: String, pub is_dir: bool, pub size: u64, pub modified: Option<SystemTime> }

fn socket_addr(bind: &str, port: u16) -> String {
    if bind.contains(':') { format!("[{}]:{}", bind, port) } else { format!("{}:{}", bind, port) }
}

fn bind_error(cfg: &Config, e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    let hint = match e.kind() {
        AddrInUse => format!(
            "Port {} is already used by another program.\nTry another port (8080, 9000…), or stop that program.\nIf you just stopped this server, wait a second and retry.", cfg.port),
            PermissionDenied => format!(
                "Windows denied binding {}:{}.\nTry a port above 1024, or run as Administrator.", cfg.bind, cfg.port),
                AddrNotAvailable => format!(
                    "The address {} is not assigned to this PC.\nPress Refresh and pick an IP from the list.", cfg.bind),
                    _ => format!("Cannot bind {}:{}.", cfg.bind, cfg.port),
    };
    format!("{}\n\n({})", hint, e)
}

pub fn start(cfg: Config, tx: Sender<Msg>) -> Result<Handle, String> {
    let root = cfg.dir.canonicalize()
    .map_err(|e| format!("Cannot open folder \"{}\": {}", cfg.dir.display(), e))?;
    if !root.is_dir() { return Err(format!("Not a folder: {}", cfg.dir.display())); }

    let listener = TcpListener::bind(socket_addr(&cfg.bind, cfg.port).as_str())
    .map_err(|e| bind_error(&cfg, &e))?;
    listener.set_nonblocking(true).map_err(|e| format!("Listener error: {}", e))?;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_c = stop.clone();
    let (display_dir, bind_c, port_c) = (cfg.dir.clone(), cfg.bind.clone(), cfg.port);
    std::thread::Builder::new().name("rusthttp-accept".into()).spawn(move || {
        let _ = tx.send(Msg::Log(format!("Serving {} on {}:{}", display_dir.display(), bind_c, port_c)));
        accept_loop(listener, root, stop_c, tx);
    }).map_err(|e| format!("Thread error: {}", e))?;
    Ok(Handle { stop })
}

fn accept_loop(listener: TcpListener, root: PathBuf, stop: Arc<AtomicBool>, tx: Sender<Msg>) {
    let root = Arc::new(root);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, peer)) => {
                let root = root.clone();
                let tx = tx.clone();
                let _ = std::thread::Builder::new().name("rusthttp-conn".into()).spawn(move || {
                    handle_conn(stream, peer, &root, &tx);
                });
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => {
                let _ = tx.send(Msg::Log(format!("Accept error: {}", e)));
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    let _ = tx.send(Msg::Log("Server stopped.".into()));
    let _ = tx.send(Msg::Stopped);
}

fn handle_conn(mut stream: TcpStream, peer: SocketAddr, root: &Path, tx: &Sender<Msg>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_nodelay(true);
    if let Err(e) = handle_request(&mut stream, peer, root, tx) {
        use std::io::ErrorKind::*;
        match e.kind() {
            BrokenPipe | ConnectionReset | ConnectionAborted | TimedOut | WouldBlock | UnexpectedEof => {}
            _ => { let _ = tx.send(Msg::Log(format!("{} — connection error: {}", peer.ip(), e))); }
        }
    }
}

fn handle_request(stream: &mut TcpStream, peer: SocketAddr, root: &Path, tx: &Sender<Msg>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut raw = Vec::new();
    let n = reader.by_ref().take(16384).read_until(b'\n', &mut raw)?;
    if n == 0 { return Ok(()); }
    let line = String::from_utf8_lossy(&raw).into_owned();
    let mut it = line.split_whitespace();
    let method = it.next().unwrap_or("").to_string();
    let target = it.next().unwrap_or("/").to_string();

    for _ in 0..100 { // consume headers (bounded)
        let mut h = Vec::new();
        let n = reader.by_ref().take(16384).read_until(b'\n', &mut h)?;
        if n == 0 || h == b"\r\n" || h == b"\n" { break; }
    }

    let head = method == "HEAD";
    if method != "GET" && method != "HEAD" {
        return respond_html(stream, 501, "Not Implemented",
                            &pages::error_page(501, "Method not implemented", "Only GET and HEAD are supported."),
                            head, tx, peer, &method, &target);
    }

    let path_raw = target.split(|c| c == '?' || c == '#').next().unwrap_or("/").to_string();
    let decoded = percent_decode(&path_raw);

    if decoded == "/__help" || decoded == "/__cmd" {
        return respond_html(stream, 200, "OK", &pages::guide(), head, tx, peer, &method, &target);
    }

    let fs = match safe_path(root, &decoded) {
        Ok(p) => p,
        Err(code) => {
            let (t, d) = if code == 403 { ("Forbidden", "This path is not allowed.") }
            else { ("Not Found", "The requested path does not exist.") };
            return respond_html(stream, code, t, &pages::error_page(code, t, d), head, tx, peer, &method, &target);
        }
    };

    if fs.is_dir() {
        if !decoded.ends_with('/') {
            let body = pages::error_page(301, "Moved", "Directory addresses end with /.");
            let resp = format!(
                "HTTP/1.1 301 Moved Permanently\r\nLocation: {}/\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                path_raw, body.len());
            stream.write_all(resp.as_bytes())?;
            if !head { stream.write_all(body.as_bytes())?; }
            log_req(tx, peer, &method, &target, 301);
            return Ok(());
        }
        for idx in ["index.html", "index.htm"] {
            let cand = fs.join(idx);
            if cand.is_file() { return serve_file(stream, &cand, head, tx, peer, &method, &target); }
        }
        let html = pages::listing(&decoded, &collect_entries(&fs));
        return respond_html(stream, 200, "OK", &html, head, tx, peer, &method, &target);
    }
    serve_file(stream, &fs, head, tx, peer, &method, &target)
}

fn respond_html(stream: &mut TcpStream, code: u16, reason: &str, body: &str, head: bool,
                tx: &Sender<Msg>, peer: SocketAddr, method: &str, target: &str) -> std::io::Result<()> {
                    let hdr = format!(
                        "HTTP/1.1 {} {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nServer: RustHTTP/1.0\r\n\r\n",
                        code, reason, body.len());
                    stream.write_all(hdr.as_bytes())?;
                    if !head { stream.write_all(body.as_bytes())?; }
                    log_req(tx, peer, method, target, code);
                    Ok(())
                }

                fn serve_file(stream: &mut TcpStream, path: &Path, head: bool,
                              tx: &Sender<Msg>, peer: SocketAddr, method: &str, target: &str) -> std::io::Result<()> {
                                  let mut f = match std::fs::File::open(path) {
                                      Ok(f) => f,
                                      Err(e) => {
                                          let code = if e.kind() == std::io::ErrorKind::PermissionDenied { 403 } else { 404 };
                                          let reason = if code == 403 { "Forbidden" } else { "Not Found" };
                                          return respond_html(stream, code, reason,
                                                              &pages::error_page(code, reason, "Cannot open this file."), head, tx, peer, method, target);
                                      }
                                  };
                                  let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                                  let hdr = format!(
                                      "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nServer: RustHTTP/1.0\r\n\r\n",
                                      content_type(path), len);
                                  stream.write_all(hdr.as_bytes())?;
                                  log_req(tx, peer, method, target, 200);
                                  if !head { std::io::copy(&mut f, stream)?; }
                                  Ok(())
                              }

                              fn log_req(tx: &Sender<Msg>, peer: SocketAddr, method: &str, target: &str, code: u16) {
                                  let t: String = target.chars().take(160).collect();
                                  let _ = tx.send(Msg::Log(format!("{}  \"{} {}\"  {}", peer.ip(), method, t, code)));
                              }

                              /// Maps a decoded URL path into the shared root. Blocks traversal / drive / ADS tricks.
                              pub fn safe_path(root: &Path, url_path: &str) -> Result<PathBuf, u16> {
                                  let mut rel = PathBuf::new();
                                  for seg in url_path.split('/') {
                                      if seg.is_empty() || seg == "." { continue; }
                                      if seg == ".." { rel.pop(); continue; } // python-http.server-like: collapse
                                      if seg.contains(|c| c == '\\' || c == ':' || c == '\0') { return Err(403); }
                                      rel.push(seg);
                                  }
                                  let canon = root.join(&rel).canonicalize().map_err(|_| 404)?;
                                  if canon.starts_with(root) { Ok(canon) } else { Err(403) } // symlink escape guard
                              }

                              fn collect_entries(dir: &Path) -> Vec<Entry> {
                                  let mut v = Vec::new();
                                  if let Ok(rd) = std::fs::read_dir(dir) {
                                      for e in rd.flatten() {
                                          let name = e.file_name().to_string_lossy().into_owned();
                                          let (is_dir, size, modified) = match e.metadata() {
                                              Ok(m) => (m.is_dir(), m.len(), m.modified().ok()),
                                              Err(_) => (false, 0, None),
                                          };
                                          v.push(Entry { name, is_dir, size, modified });
                                      }
                                  }
                                  v.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
                                  v
                              }

                              pub fn percent_decode(s: &str) -> String {
                                  let b = s.as_bytes();
                                  let mut out: Vec<u8> = Vec::with_capacity(b.len());
                                  let mut i = 0;
                                  while i < b.len() {
                                      if b[i] == b'%' && i + 2 < b.len() {
                                          if let (Some(h), Some(l)) = ((b[i+1] as char).to_digit(16), (b[i+2] as char).to_digit(16)) {
                                              out.push((h * 16 + l) as u8);
                                              i += 3;
                                              continue;
                                          }
                                      }
                                      out.push(b[i]);
                                      i += 1;
                                  }
                                  String::from_utf8_lossy(&out).into_owned()
                              }

                              pub fn percent_encode(s: &str) -> String {
                                  let mut out = String::new();
                                  for &b in s.as_bytes() {
                                      match b {
                                          b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
                                          _ => out.push_str(&format!("%{:02X}", b)),
                                      }
                                  }
                                  out
                              }

                              pub fn content_type(path: &Path) -> &'static str {
                                  let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                                  match ext.as_str() {
                                      "html" | "htm" => "text/html; charset=utf-8",
                                      "css" => "text/css; charset=utf-8",
                                      "js" | "mjs" => "text/javascript; charset=utf-8",
                                      "json" | "map" => "application/json",
                                      "txt" | "log" | "ini" | "cfg" | "toml" | "yaml" | "yml" => "text/plain; charset=utf-8",
                                      "md" => "text/markdown; charset=utf-8",
                                      "csv" => "text/csv; charset=utf-8",
                                      "xml" => "text/xml; charset=utf-8",
                                      "rs" | "py" | "c" | "h" | "cpp" | "cs" | "go" | "bat" | "cmd" | "ps1" | "sh" => "text/plain; charset=utf-8",
                                      "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif",
                                      "svg" => "image/svg+xml", "ico" => "image/x-icon", "webp" => "image/webp", "bmp" => "image/bmp",
                                      "mp3" => "audio/mpeg", "wav" => "audio/wav", "ogg" => "audio/ogg",
                                      "mp4" => "video/mp4", "webm" => "video/webm",
                                      "pdf" => "application/pdf", "zip" => "application/zip", "gz" => "application/gzip",
                                      "wasm" => "application/wasm",
                                      "woff" => "font/woff", "woff2" => "font/woff2", "ttf" => "font/ttf",
                                      _ => "application/octet-stream",
                                  }
                              }

                              pub fn human_size(n: u64) -> String {
                                  const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
                                  let mut v = n as f64;
                                  let mut i = 0;
                                  while v >= 1024.0 && i < 4 { v /= 1024.0; i += 1; }
                                  if i == 0 { format!("{} B", n) } else { format!("{:.1} {}", v, U[i]) }
                              }

                              /// Days since epoch -> (y, m, d). Howard Hinnant's civil_from_days algorithm.
                              pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
                                  let z = z + 719468;
                                  let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
                                  let doe = (z - era * 146097) as u64;
                                  let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
                                  let y = yoe as i64 + era * 400;
                                  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
                                  let mp = (5 * doy + 2) / 153;
                                  let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
                                  let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
                                  (if m <= 2 { y + 1 } else { y }, m, d)
                              }

                              pub fn fmt_time(t: SystemTime) -> String {
                                  let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                                  let (y, m, d) = civil_from_days((secs / 86400) as i64);
                                  let rem = secs % 86400;
                                  format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, rem / 3600, (rem % 3600) / 60)
                              }

                              pub fn clock_utc() -> String {
                                  let s = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) % 86400;
                                  format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
                              }

                              #[cfg(test)]
                              mod tests {
                                  use super::*;

                                  #[test]
                                  fn decode() {
                                      assert_eq!(percent_decode("/a%20b"), "/a b");
                                      assert_eq!(percent_decode("/%E4%B8%AD"), "/中");
                                      assert_eq!(percent_decode("/bad%zz"), "/bad%zz");
                                      assert_eq!(percent_decode("/%2"), "/%2");
                                  }
                                  #[test]
                                  fn encode() { assert_eq!(percent_encode("a b.txt"), "a%20b.txt"); }
                                  #[test]
                                  fn ctype() {
                                      assert!(content_type(Path::new("x.HTML")).starts_with("text/html"));
                                      assert_eq!(content_type(Path::new("x.bin")), "application/octet-stream");
                                  }
                                  #[test]
                                  fn sizes() {
                                      assert_eq!(human_size(999), "999 B");
                                      assert_eq!(human_size(1536), "1.5 KB");
                                  }
                                  #[test]
                                  fn dates() {
                                      assert_eq!(civil_from_days(0), (1970, 1, 1));
                                      assert_eq!(civil_from_days(19723), (2024, 1, 1));
                                  }
                                  #[test]
                                  fn addr() {
                                      assert_eq!(socket_addr("0.0.0.0", 8000), "0.0.0.0:8000");
                                      assert_eq!(socket_addr("::", 8000), "[::]:8000");
                                  }
                                  #[test]
                                  fn paths() {
                                      let base = std::env::temp_dir().join(format!("rusthttp-test-{}", std::process::id()));
                                      std::fs::create_dir_all(&base).unwrap();
                                      std::fs::write(base.join("a.txt"), b"hi").unwrap();
                                      let root = base.canonicalize().unwrap();
                                      assert!(safe_path(&root, "/a.txt").is_ok());
                                      assert!(safe_path(&root, "/missing").is_err());
                                      assert_eq!(safe_path(&root, "/..\\evil"), Err(403));
                                      assert_eq!(safe_path(&root, "/C:\\evil"), Err(403));
                                      // ".." collapses to root, python-style — never escapes:
                                      assert!(safe_path(&root, "/../../etc").unwrap().starts_with(&root));
                                      std::fs::remove_file(base.join("a.txt")).ok();
                                      std::fs::remove_dir(&base).ok();
                                  }
                              }
