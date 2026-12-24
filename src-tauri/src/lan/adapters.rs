use std::net::Ipv4Addr;

use super::addr::{self, AdapterKind};

/// Heuristic from Windows adapter description / friendly name.
pub fn adapter_kind_from_name(name: &str) -> AdapterKind {
    let lower = name.to_ascii_lowercase();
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
    if lower.contains("wi-fi") || lower.contains("wifi") || lower.contains("wireless") {
        return AdapterKind::WiFi;
    }
    if lower.contains("ethernet") || lower.contains("realtek") || lower.contains("intel") {
        return AdapterKind::Ethernet;
    }
    if lower.contains("hyper-v")
        || lower.contains("virtualbox")
        || lower.contains("vmware")
        || lower.contains("wsl")
        || lower.contains("loopback")
        || lower.contains("pseudo")
    {
        return AdapterKind::Other;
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
    Vec::new()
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

pub fn parse_ipconfig_output(text: &str) -> Vec<AdapterAddress> {
    let mut out = Vec::new();
    let mut current_name = String::new();
    let mut current_kind = AdapterKind::Ethernet;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !line.starts_with(char::is_whitespace) && trimmed.ends_with(':') {
            current_name = trimmed.trim_end_matches(':').to_string();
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

pub fn classify_peer(peer: Ipv4Addr, local_ip: Ipv4Addr) -> AdapterKind {
    for row in list_adapter_addresses() {
        if row.ip == local_ip {
            return row.kind;
        }
    }
    let _ = peer;
    AdapterKind::Ethernet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_heuristics() {
        assert_eq!(adapter_kind_from_name("Tailscale Tunnel"), AdapterKind::Vpn);
        assert_eq!(adapter_kind_from_name("Wi-Fi"), AdapterKind::WiFi);
        assert_eq!(adapter_kind_from_name("Hyper-V Virtual Ethernet"), AdapterKind::Other);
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
}