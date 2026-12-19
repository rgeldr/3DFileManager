use std::io::Read;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use tiny_http::{Header, Method, Response, Server, StatusCode};

use super::jsonrpc::handle_json_rpc;
use super::security::{accept_loopback_host, accept_origin};
use super::tools::McpHost;

pub struct LoopbackServer {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    pub port: u16,
}

impl LoopbackServer {
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn serve_loopback(host: McpHost, port: u16) -> Result<LoopbackServer, String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("MCP listen failed: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let server = Server::from_listener(listener, None).map_err(|e| e.to_string())?;
    let join = thread::spawn(move || {
        while !stop_flag.load(Ordering::SeqCst) {
            for request in server.incoming_requests() {
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                if let Err(err) = dispatch_request(&host, port, request) {
                    eprintln!("mcp request error: {err}");
                }
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
    });
    Ok(LoopbackServer {
        stop,
        join: Some(join),
        port,
    })
}

fn dispatch_request(host: &McpHost, port: u16, mut request: tiny_http::Request) -> Result<(), String> {
    let host_header = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .map(|h| h.value.as_str());
    let origin_header = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Origin"))
        .map(|h| h.value.as_str());
    if !accept_origin(origin_header) {
        return write_text(request, StatusCode(403), "Forbidden");
    }
    if !accept_loopback_host(host_header, port) {
        return write_text(request, StatusCode(403), "Forbidden");
    }
    let path = request.url().to_string();
    if path != "/mcp" && !path.starts_with("/mcp?") {
        return write_text(request, StatusCode(404), "Not found");
    }
    if request.method() != &Method::Post {
        return write_text(request, StatusCode(405), "Method not allowed");
    }
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body).map_err(|e| e.to_string())?;
    let response_json = handle_json_rpc(host, &body);
    let response = Response::from_string(response_json)
        .with_status_code(200)
        .with_header(Header::from_bytes(&b"Content-Type"[..], b"application/json").unwrap());
    request.respond(response).map_err(|e| e.to_string())
}

fn write_text(mut request: tiny_http::Request, status: StatusCode, message: &str) -> Result<(), String> {
    let response = Response::from_string(message.to_string())
        .with_status_code(status)
        .with_header(Header::from_bytes(&b"Content-Type"[..], b"text/plain").unwrap());
    request.respond(response).map_err(|e| e.to_string())
}