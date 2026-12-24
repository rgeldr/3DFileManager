use std::net::Ipv4Addr;

use super::addr::{self, AdapterKind};

/// Heuristic from Windows adapter description / friendly name.
pub fn adapter_kind_from_name(name: &str) -> AdapterKind {
    let lower = name.to_ascii_lowercase();
    if lower.contains("hyper-v")
        || lower.contains("vethernet")
        || lower.contains("virtualbox")
        || lower.contains("vmware")
        || lower.contains("wsl")
        || lower.contains("loopback")
        || lower.contains("pseudo")
        || lower.contains("docker")
        || lower.contains("veth")
    {
        return AdapterKind::Other;
    }
    if lower.contains("wireguard")
        || lower.contains("wintun")
        || lower.contains("tailscale")
        || lower.contains("openvpn")
        || lower.contains("tap")
        || lower.contains("tun")
        || lower.contains("vpn")
        || lower.contains("zero tier")
        || lower.contains("zerotier")
    {
        return AdapterKind::Vpn;
    }
    if lower.contains("wi-fi") || lower.contains("wifi") || lower.contains("wireless") || lower.contains("wlan")
    {
        return AdapterKind::WiFi;
    }
    if lower.contains("ethernet")
        || lower.contains("realtek")
        || lower.contains("intel")
        || lower.starts_with("eth")
        || lower.starts_with("en")
    {
        return AdapterKind::Ethernet;
    }
    AdapterKind::Ethernet
}

#[derive(Debug, Clone)]
pub struct AdapterAddress {
    pub ip: Ipv4Addr,
    pub kind: AdapterKind,
}

#[cfg(windows)]
pub fn list_adapter_addresses() -> Vec<AdapterAddress> {
    parse_ipconfig_output(&ipconfig_output())
}

#[cfg(not(windows))]
pub fn list_adapter_addresses() -> Vec<AdapterAddress> {
    parse_ip_addr_output(&linux_ip_output())
}

#[cfg(not(windows))]
fn linux_ip_output() -> String {
    use std::process::Command;
    Command::new("ip")
        .args(["-o", "-4", "addr", "show"])
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .unwrap_or_default()
}

#[cfg(any(test, not(windows)))]
pub fn parse_ip_addr_output(text: &str) -> Vec<AdapterAddress> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let _index = parts.next();
        let Some(name) = parts.next() else {
            continue;
        };
        let mut ip = None;
        while let Some(token) = parts.next() {
            if token == "inet" {
                if let Some(cidr) = parts.next() {
                    let addr = cidr.split('/').next().unwrap_or(cidr);
                    ip = super::addr::parse_ipv4_only(addr).ok();
                }
                break;
            }
        }
        if let Some(ip) = ip {
            out.push(AdapterAddress {
                ip,
                kind: adapter_kind_from_name(name),
            });
        }
    }
    out
}

/// IPv4 addresses safe to show on the share panel.
pub fn list_share_addresses() -> Vec<(Ipv4Addr, AdapterKind)> {
    list_adapter_addresses()
        .into_iter()
        .filter(|row| addr::address_allowed_on_adapter(row.ip, row.kind, false))
        .map(|row| (row.ip, row.kind))
        .collect()
}

#[cfg(windows)]
fn ipconfig_output() -> String {
    use std::process::Command;
    Command::new("ipconfig")
        .arg("/all")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .unwrap_or_default()
}

#[cfg(any(test, windows))]
pub fn parse_ipconfig_output(text: &str) -> Vec<AdapterAddress> {
    let mut out = Vec::new();
    let mut current_kind = AdapterKind::Ethernet;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !line.starts_with(char::is_whitespace) && trimmed.ends_with(':') {
            let current_name = trimmed.trim_end_matches(':').to_string();
            current_kind = adapter_kind_from_name(&current_name);
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("ipv4 address") || lower.starts_with("ip address") {
            if let Some(rest) = trimmed.split(':').nth(1) {
                let ip_part = rest.split('(').next().unwrap_or(rest).trim();
                if let Ok(ip) = super::addr::parse_ipv4_only(ip_part) {
                    out.push(AdapterAddress {
                        ip,
                        kind: current_kind,
                    });
                }
            }
        }
    }
    out
}

pub fn classify_local_ip(local_ip: Ipv4Addr) -> AdapterKind {
    if local_ip.is_loopback() {
        return AdapterKind::Ethernet;
    }
    for row in list_adapter_addresses() {
        if row.ip == local_ip {
            return row.kind;
        }
    }
    AdapterKind::Other
}

pub fn route_adapter_kind(peer: Ipv4Addr) -> AdapterKind {
    let Ok(sock) = std::net::UdpSocket::bind(("0.0.0.0", 0)) else {
        return AdapterKind::Other;
    };
    if sock.connect((peer, 9)).is_err() {
        return AdapterKind::Other;
    }
    match sock.local_addr() {
        Ok(addr) => match addr.ip() {
            std::net::IpAddr::V4(v4) => classify_local_ip(v4),
            std::net::IpAddr::V6(v6) => v6
                .to_ipv4_mapped()
                .map(classify_local_ip)
                .unwrap_or(AdapterKind::Other),
        },
        Err(_) => AdapterKind::Other,
    }
}

pub fn local_ip_toward(peer: Ipv4Addr) -> Option<Ipv4Addr> {
    let sock = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    sock.connect((peer, 9)).ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v4) => Some(v4),
        std::net::IpAddr::V6(v6) => v6.to_ipv4_mapped(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_heuristics() {
        assert_eq!(adapter_kind_from_name("Tailscale Tunnel"), AdapterKind::Vpn);
        assert_eq!(adapter_kind_from_name("Wi-Fi"), AdapterKind::WiFi);
        assert_eq!(adapter_kind_from_name("Hyper-V Virtual Ethernet"), AdapterKind::Other);
        assert_eq!(
            adapter_kind_from_name("Ethernet adapter vEthernet (Default Switch)"),
            AdapterKind::Other
        );
        assert_eq!(adapter_kind_from_name("vEthernet (WSL)"), AdapterKind::Other);
    }

    #[test]
    fn parses_ipconfig_sample() {
        let sample = r"
Ethernet adapter Ethernet:
   IPv4 Address. . . . . . . . . . . : 192.168.1.10(Preferred)
Tailscale Tunnel:
   IPv4 Address. . . . . . . . . . . : 100.64.0.2
";
        let rows = parse_ipconfig_output(sample);
        assert!(rows.iter().any(|r| r.ip.to_string() == "192.168.1.10"));
        assert!(rows.iter().any(|r| r.ip.to_string() == "100.64.0.2" && r.kind == AdapterKind::Vpn));
    }

    #[test]
    fn parses_linux_ip_addr_sample() {
        let sample = "2: eth0    inet 192.168.1.10/24 brd 192.168.1.255 scope global eth0\n3: tailscale0    inet 100.64.0.2/32 scope global tailscale0\n";
        let rows = parse_ip_addr_output(sample);
        assert!(rows.iter().any(|r| r.ip.to_string() == "192.168.1.10"));
        assert!(rows.iter().any(|r| r.ip.to_string() == "100.64.0.2" && r.kind == AdapterKind::Vpn));
    }
}