use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::constants::{DISCOVERY_MAGIC, DISCOVERY_PORT};

pub struct DiscoveryBeacon {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl DiscoveryBeacon {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for DiscoveryBeacon {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn start_beacon(hostname: String, port: u16) -> Result<DiscoveryBeacon, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let join = thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) else {
            return;
        };
        sock.set_broadcast(true).ok();
        let payload = beacon_payload(&hostname, port);
        while !stop_flag.load(Ordering::SeqCst) {
            for (ip, _) in super::adapters::list_share_addresses() {
                let _ = sock.send_to(&payload, (ip, DISCOVERY_PORT));
                let broadcast = Ipv4Addr::new(255, 255, 255, 255);
                let _ = sock.send_to(&payload, (broadcast, DISCOVERY_PORT));
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
    Ok(DiscoveryBeacon {
        stop,
        join: Some(join),
    })
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredHost {
    pub name: String,
    pub host: String,
    pub port: u16,
}

pub fn beacon_payload(hostname: &str, port: u16) -> Vec<u8> {
    format!("{DISCOVERY_MAGIC}|{hostname}|{port}").into_bytes()
}

pub fn source_allowed(source: Ipv4Addr, has_vpn_adapter: bool) -> bool {
    match super::addr::classify_ipv4(source) {
        super::addr::AddressPolicy::AllowedPrivate => true,
        super::addr::AddressPolicy::AllowedCgnatVpnOnly => has_vpn_adapter,
        super::addr::AddressPolicy::Rejected => false,
    }
}

pub fn local_has_vpn_adapter() -> bool {
    super::adapters::list_adapter_addresses()
        .iter()
        .any(|row| row.kind == super::addr::AdapterKind::Vpn)
}

pub fn parse_beacon(data: &[u8], source: Ipv4Addr) -> Option<DiscoveredHost> {
    let text = std::str::from_utf8(data).ok()?.trim();
    let mut parts = text.split('|');
    let magic = parts.next()?;
    if magic != DISCOVERY_MAGIC {
        return None;
    }
    let name = parts.next()?.to_string();
    let port: u16 = parts.next()?.parse().ok()?;
    Some(DiscoveredHost {
        name,
        host: source.to_string(),
        port,
    })
}

pub fn listen_once(timeout: Duration) -> Result<Vec<DiscoveredHost>, String> {
    let sock = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(timeout)).ok();
    let mut buf = [0u8; 512];
    let mut hosts = Vec::new();
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        match sock.recv_from(&mut buf) {
            Ok((len, addr)) => {
                let ip = match addr.ip() {
                    std::net::IpAddr::V4(v4) => v4,
                    std::net::IpAddr::V6(v6) => {
                        let Some(v4) = v6.to_ipv4_mapped() else {
                            continue;
                        };
                        v4
                    }
                };
                if !source_allowed(ip, local_has_vpn_adapter()) {
                    continue;
                }
                if let Some(host) = parse_beacon(&buf[..len], ip) {
                    if !hosts.iter().any(|h: &DiscoveredHost| h.host == host.host && h.port == host.port) {
                        hosts.push(host);
                    }
                }
            }
            Err(_) => break,
        }
    }
    Ok(hosts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_beacon() {
        let host = parse_beacon(b"3DFL|DESKTOP|17341", Ipv4Addr::new(192, 168, 1, 2)).unwrap();
        assert_eq!(host.name, "DESKTOP");
        assert_eq!(host.port, 17341);
    }
}