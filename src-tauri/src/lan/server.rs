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
                    let (peer, local) = request_addrs(&request);
                    let Some(peer_v4) = peer else {
                        let _ = routes::dispatch(
                            &host,
                            Ipv4Addr::UNSPECIFIED,
                            local.unwrap_or(Ipv4Addr::UNSPECIFIED),
                            request,
                        );
                        continue;
                    };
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

fn request_addrs(request: &tiny_http::Request) -> (Option<Ipv4Addr>, Option<Ipv4Addr>) {
    let peer = request.remote_addr().and_then(|addr| match addr.ip() {
        std::net::IpAddr::V4(v4) => Some(v4),
        std::net::IpAddr::V6(v6) => v6.to_ipv4_mapped(),
    });
    let local = peer.and_then(|_| {
        // tiny_http does not expose local socket addr; pick first share address as fallback.
        super::adapters::list_share_addresses()
            .first()
            .map(|(ip, _)| *ip)
    });
    (peer, local)
}