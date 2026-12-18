use local_ip_address::list_afinet_netifas;

#[derive(Clone)]
pub struct IpEntry { pub ip: String, pub label: String }

impl IpEntry {
    pub fn display(&self) -> String { format!("{}   —   {}", self.ip, self.label) }
}

/// All IPv4 addresses of this PC, plus the two special choices, ready for the GUI list.
pub fn list() -> Vec<IpEntry> {
    let mut out = vec![
        IpEntry { ip: "0.0.0.0".into(), label: "All interfaces — this PC + LAN (recommended)".into() },
        IpEntry { ip: "127.0.0.1".into(), label: "This PC only (localhost)".into() },
    ];
    if let Ok(ifas) = list_afinet_netifas() {
        for (name, ip) in ifas {
            if let std::net::IpAddr::V4(v4) = ip {
                let s = v4.to_string();
                if s == "127.0.0.1" || s == "0.0.0.0" || s.starts_with("169.254.") { continue; }
                if out.iter().any(|e| e.ip == s) { continue; }
                out.push(IpEntry { ip: s, label: name });
            }
        }
    }
    out
}

/// Best address to show/copy when bound to 0.0.0.0 (primary route, then first LAN IP).
pub fn best_lan_ip() -> Option<String> {
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(a) = sock.local_addr() {
                if let std::net::IpAddr::V4(v4) = a.ip() {
                    if !v4.is_loopback() && !v4.is_unspecified() {
                        return Some(v4.to_string());
                    }
                }
            }
        }
    }
    list().into_iter().find(|e| e.ip != "0.0.0.0" && e.ip != "127.0.0.1").map(|e| e.ip)
}
