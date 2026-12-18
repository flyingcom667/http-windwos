use crate::server::{self, Entry};

const CSS: &str = r#"
*{box-sizing:border-box;margin:0;padding:0}
body{font-family:'Segoe UI',system-ui,-apple-system,Arial,sans-serif;background:#0b1220;color:#dbe4f3;line-height:1.55;
background-image:radial-gradient(1000px 500px at 80% -10%,rgba(56,189,248,.14),transparent),radial-gradient(800px 400px at -10% 110%,rgba(99,102,241,.12),transparent)}
.wrap{max-width:960px;margin:0 auto;padding:36px 22px 70px}
a{color:#5cc8ff;text-decoration:none}a:hover{text-decoration:underline}
.top{display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:22px}
.brand{font-size:22px;font-weight:700;color:#fff}.brand span{color:#38bdf8}
.pill{font-size:12px;border:1px solid #2b3b57;border-radius:999px;padding:5px 12px;color:#9fb2d0;background:#101a2e}
.card{background:#111a2e;border:1px solid #22304b;border-radius:14px;padding:22px 24px;margin:16px 0;box-shadow:0 10px 30px rgba(0,0,0,.25)}
h1{font-size:26px;color:#fff;margin-bottom:6px;word-break:break-all}
h2{font-size:17px;color:#8fd3ff;margin-bottom:10px}
.sub{color:#93a5c4;font-size:14px;margin-bottom:8px}
table{width:100%;border-collapse:collapse;font-size:14.5px}
th{text-align:left;color:#8fa3c2;font-weight:600;font-size:12.5px;text-transform:uppercase;letter-spacing:.06em;padding:8px 10px;border-bottom:1px solid #263650}
td{padding:9px 10px;border-bottom:1px solid #1a2740;vertical-align:top}
tr:hover td{background:#152139}
.name{word-break:break-all}.sz,.dt{color:#93a5c4;white-space:nowrap}
code,pre{font-family:Consolas,'Courier New',monospace}
pre{background:#0a1120;border:1px solid #22304b;border-radius:10px;padding:14px 16px;overflow-x:auto;font-size:13.5px;color:#c9e6ff;margin:10px 0}
code.inl{background:#0a1120;border:1px solid #22304b;border-radius:6px;padding:1px 7px;font-size:13px;color:#c9e6ff}
.foot{margin-top:26px;color:#6d7f9e;font-size:12.5px}
ul{margin:6px 0 6px 20px}li{margin:4px 0}
"#;

pub fn html_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"), '\'' => o.push_str("&#39;"), _ => o.push(c),
        }
    }
    o
}

fn page(title: &str, body: &str) -> String {
    let mut s = String::with_capacity(body.len() + CSS.len() + 512);
    s.push_str("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><link rel=\"icon\" href=\"data:,\"><title>");
    s.push_str(&html_escape(title));
    s.push_str("</title><style>");
    s.push_str(CSS);
    s.push_str("</style></head><body><div class=\"wrap\">");
    s.push_str(body);
    s.push_str("</div></body></html>");
    s
}

pub fn listing(url_path: &str, entries: &[Entry]) -> String {
    let mut b = String::new();
    b.push_str("<div class=\"top\"><div class=\"brand\">⚡ Rust<span>HTTP</span></div><a class=\"pill\" href=\"/__help\">CMD guide →</a></div>");
    b.push_str(&format!("<h1>Index of {}</h1><div class=\"sub\">{} item(s) · click a file to view or download</div>",
                        html_escape(url_path), entries.len()));

    let mut crumbs = String::from("<div class=\"sub\"><a href=\"/\">🏠 root</a>");
    let mut acc = String::new();
    for seg in url_path.split('/').filter(|s| !s.is_empty()) {
        acc.push('/');
        acc.push_str(&server::percent_encode(seg));
        crumbs.push_str(&format!(" / <a href=\"{}/\">{}</a>", acc, html_escape(seg)));
    }
    crumbs.push_str("</div>");
    b.push_str(&crumbs);

    b.push_str("<div class=\"card\"><table><tr><th>Name</th><th>Size</th><th>Modified (UTC)</th></tr>");
    if url_path != "/" {
        b.push_str("<tr><td class=\"name\">📁 <a href=\"../\">..</a></td><td class=\"sz\">—</td><td class=\"dt\"></td></tr>");
    }
    for e in entries {
        let icon = if e.is_dir { "📁" } else { "📄" };
        let slash = if e.is_dir { "/" } else { "" };
        let href = format!("{}{}", server::percent_encode(&e.name), slash);
        let size = if e.is_dir { "—".to_string() } else { server::human_size(e.size) };
        let dt = e.modified.map(server::fmt_time).unwrap_or_default();
        b.push_str(&format!(
            "<tr><td class=\"name\">{} <a href=\"{}\">{}</a></td><td class=\"sz\">{}</td><td class=\"dt\">{}</td></tr>",
            icon, href, html_escape(&e.name), size, dt));
    }
    b.push_str("</table></div><div class=\"foot\">Served by RustHTTP — single-exe file server · Windows 7/8/8.1/10/11 · <a href=\"/__help\">CMD guide</a></div>");
    page(&format!("Index of {}", url_path), &b)
}

pub fn error_page(code: u16, title: &str, detail: &str) -> String {
    let b = format!(
        "<div class=\"top\"><div class=\"brand\">⚡ Rust<span>HTTP</span></div><a class=\"pill\" href=\"/__help\">CMD guide →</a></div>\
<div class=\"card\" style=\"text-align:center;padding:48px 24px\">\
<h1 style=\"font-size:52px\">{}</h1><div class=\"sub\" style=\"font-size:16px\">{}</div>\
<p style=\"margin:10px 0 22px\">{}</p><a class=\"pill\" href=\"/\">← Back to files</a></div>",
code, html_escape(title), html_escape(detail));
    page(&format!("{} {}", code, title), &b)
}

const GUIDE_BODY: &str = r#"
<div class="top"><div class="brand">⚡ Rust<span>HTTP</span></div><div class="pill">one exe · no install · Win 7/8/8.1/10/11</div></div>
<h1>CMD guide — run it like <code class="inl">python -m http.server</code></h1>
<div class="sub">RustHTTP is a single small .exe. No Python, no runtime, no DLLs. Double-click for the GUI, or use Command Prompt:</div>

<div class="card">
<h2>1 · Quick start (GUI)</h2>
<ul>
<li>Double-click <code class="inl">rusthttp.exe</code></li>
<li>Pick the <b>IP address</b> to listen on (0.0.0.0 = this PC + everyone on your LAN)</li>
<li>Set a <b>port</b> (8000), choose the <b>folder</b>, press <b>▶ Start server</b></li>
<li>Press <b>Open</b> to test in your browser, <b>Copy</b> to share the link</li>
</ul>
</div>

<div class="card">
<h2>2 · Command Prompt (cmd.exe)</h2>
<pre>
:: open the GUI (same as double-click)
rusthttp.exe

:: serve the CURRENT folder on port 8000, all interfaces
:: same as:  python -m http.server
rusthttp.exe --nogui

:: choose a port
:: same as:  python -m http.server 9000
rusthttp.exe --nogui 9000

:: pick IP + port + folder
:: same as:  python -m http.server 9000 --bind 127.0.0.1 --directory C:\share
rusthttp.exe --nogui --bind 127.0.0.1 --port 9000 --dir "C:\share"

:: help
rusthttp.exe --help
</pre>
<table>
<tr><th>Option</th><th>Meaning</th><th>Default</th></tr>
<tr><td><code class="inl">--nogui</code></td><td>run in the console instead of the GUI</td><td>GUI</td></tr>
<tr><td><code class="inl">-b, --bind &lt;IP&gt;</code></td><td>address to listen on (0.0.0.0, 127.0.0.1, a LAN IP, ::)</td><td>0.0.0.0</td></tr>
<tr><td><code class="inl">-p, --port &lt;N&gt;</code></td><td>TCP port 1–65535</td><td>8000</td></tr>
<tr><td><code class="inl">-d, --dir &lt;PATH&gt;</code></td><td>folder to share</td><td>current folder</td></tr>
<tr><td><code class="inl">-h, --help</code></td><td>show usage</td><td>—</td></tr>
</table>
</div>

<div class="card">
<h2>3 · Handy commands</h2>
<pre>
:: find your PC's IP addresses
ipconfig

:: allow the port through Windows Firewall (run CMD as Administrator)
netsh advfirewall firewall add rule name="RustHTTP 8000" dir=in action=allow protocol=TCP localport=8000

:: test from this PC
curl http://127.0.0.1:8000/

:: from a phone / another PC on the same Wi-Fi or LAN, open:
http://YOUR-PC-IP:8000/
</pre>
</div>

<div class="card">
<h2>4 · Good to know</h2>
<ul>
<li>Press <code class="inl">Ctrl+C</code> to stop the console server; use <b>■ Stop</b> in the GUI.</li>
<li>This guide is always served at <code class="inl">/__help</code> while the server runs.</li>
<li>No <code class="inl">index.html</code> in a folder? You get a clean clickable file listing.</li>
<li>Read-only sharing: only <code class="inl">GET</code>/<code class="inl">HEAD</code>; path traversal is blocked.</li>
<li>32-bit Windows 7/8/10: use <code class="inl">rusthttp-windows-x86.exe</code>. 64-bit: <code class="inl">rusthttp-windows-x64.exe</code>.</li>
<li>IPv4 addresses are listed in the GUI; for IPv6 use the CLI, e.g. <code class="inl">--bind ::</code>.</li>
</ul>
</div>
<div class="foot">RustHTTP · built with Rust + native Win32 · works on Windows 7 SP1 / 8 / 8.1 / 10 / 11</div>
"#;

pub fn guide() -> String { page("Rust HTTP — CMD guide", GUIDE_BODY) }
