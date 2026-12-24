use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tiny_http::Server;

use super::host::LanHost;
use super::routes;

pub struct LanServer {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    pub port: u16,
}

impl LanServer {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for LanServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn serve_lan(host: LanHost, port: u16) -> Result<LanServer, String> {
    let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("LAN listen failed: {e}"))?;
    let bound = listener.local_addr().map_err(|e| e.to_string())?;
    let port = bound.port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let server = Server::from_listener(listener, None).map_err(|e| e.to_string())?;
    let join = thread::spawn(move || {
        while !stop_flag.load(Ordering::SeqCst) {
            match server.recv_timeout(Duration::from_millis(50)) {
                Ok(Some(request)) => {
                    let (peer, local) = request_addrs(&request, port);
                    let peer_v4 = peer.unwrap_or(Ipv4Addr::UNSPECIFIED);
                    let local_v4 = local.unwrap_or(Ipv4Addr::UNSPECIFIED);
                    if let Err(err) = routes::dispatch(&host, peer_v4, local_v4, request) {
                        eprintln!("lan request error: {err}");
                    }
                }
                Ok(None) => {}
                Err(_) => break,
            }
        }
    });
    Ok(LanServer {
        stop,
        join: Some(join),
        port,
    })
}

pub(crate) fn connection_local_ip(peer: Ipv4Addr, peer_port: u16, listen_port: u16) -> Option<Ipv4Addr> {
    lookup_local_ip(peer, peer_port, listen_port).or_else(|| super::adapters::local_ip_toward(peer))
}

fn request_addrs(request: &tiny_http::Request, listen_port: u16) -> (Option<Ipv4Addr>, Option<Ipv4Addr>) {
    let peer_addr = Some(*request.remote_addr());
    let peer = peer_addr.and_then(|addr| match addr.ip() {
        std::net::IpAddr::V4(v4) => Some(v4),
        std::net::IpAddr::V6(v6) => v6.to_ipv4_mapped(),
    });
    let local = peer.and_then(|peer_ip| {
        connection_local_ip(peer_ip, peer_addr.map(|a| a.port()).unwrap_or(0), listen_port)
    });
    (peer, local)
}

fn lookup_local_ip(peer: Ipv4Addr, peer_port: u16, listen_port: u16) -> Option<Ipv4Addr> {
    #[cfg(target_os = "linux")]
    {
        linux_local_ip(peer, peer_port, listen_port)
    }
    #[cfg(windows)]
    {
        windows_local_ip(peer, peer_port, listen_port)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (peer, peer_port, listen_port);
        None
    }
}

#[cfg(windows)]
fn windows_local_ip(peer: Ipv4Addr, peer_port: u16, listen_port: u16) -> Option<Ipv4Addr> {
    #[repr(C)]
    struct TcpRow {
        state: u32,
        local_addr: u32,
        local_port: u32,
        remote_addr: u32,
        remote_port: u32,
        owning_pid: u32,
    }
    #[repr(C)]
    struct TcpTable {
        num_entries: u32,
        table: [TcpRow; 1],
    }
    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetExtendedTcpTable(
            table: *mut u8,
            size: *mut u32,
            order: i32,
            af: u32,
            table_class: u32,
            reserved: u32,
        ) -> u32;
    }
    const AF_INET: u32 = 2;
    const TCP_TABLE_OWNER_PID_ALL: u32 = 5;
    let mut size = 0u32;
    unsafe {
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            AF_INET,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
    }
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let status = unsafe {
        GetExtendedTcpTable(
            buf.as_mut_ptr(),
            &mut size,
            0,
            AF_INET,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let table = buf.as_ptr() as *const TcpTable;
    let count = unsafe { (*table).num_entries } as usize;
    let rows = unsafe {
        std::slice::from_raw_parts((*table).table.as_ptr(), count)
    };
    let peer_raw = u32::from_ne_bytes(peer.octets());
    for row in rows {
        let row_remote_port = u16::from_be((row.remote_port & 0xffff) as u16);
        let row_local_port = u16::from_be((row.local_port & 0xffff) as u16);
        if row.remote_addr == peer_raw
            && row_remote_port == peer_port
            && row_local_port == listen_port
        {
            return Some(Ipv4Addr::from(row.local_addr.to_ne_bytes()));
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn linux_local_ip(peer: Ipv4Addr, peer_port: u16, listen_port: u16) -> Option<Ipv4Addr> {
    let text = std::fs::read_to_string("/proc/net/tcp").ok()?;
    linux_local_ip_from_table(&text, peer, peer_port, listen_port)
}

#[cfg(target_os = "linux")]
pub(crate) fn linux_local_ip_from_table(
    text: &str,
    peer: Ipv4Addr,
    peer_port: u16,
    listen_port: u16,
) -> Option<Ipv4Addr> {
    let peer_hex = ipv4_port_hex(peer, peer_port);
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        if !cols[2].eq_ignore_ascii_case(&peer_hex) {
            continue;
        }
        let Some((_, local_port_hex)) = cols[1].rsplit_once(':') else {
            continue;
        };
        if u16::from_str_radix(local_port_hex, 16).ok() == Some(listen_port) {
            return parse_proc_ipv4(cols[1]);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn ipv4_port_hex(ip: Ipv4Addr, port: u16) -> String {
    let o = ip.octets();
    format!(
        "{:02X}{:02X}{:02X}{:02X}:{:04X}",
        o[3], o[2], o[1], o[0], port
    )
}

#[cfg(target_os = "linux")]
fn parse_proc_ipv4(value: &str) -> Option<Ipv4Addr> {
    let (ip_hex, _) = value.split_once(':')?;
    let n = u32::from_str_radix(ip_hex, 16).ok()?;
    Some(Ipv4Addr::from(n.swap_bytes()))
}