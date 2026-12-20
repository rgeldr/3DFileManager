use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tiny_http::{Header, Method, Response, Server, StatusCode};

use super::jsonrpc::{handle_mcp_post, McpPostResult};
use super::security::{accept_loopback_host, accept_origin};
use super::tools::McpHost;

pub struct LoopbackServer {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    pub port: u16,
}

impl LoopbackServer {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn serve_loopback(host: McpHost, port: u16) -> Result<LoopbackServer, String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("MCP listen failed: {e}"))?;
    let bound = listener.local_addr().map_err(|e| e.to_string())?;
    if !bound.ip().is_loopback() {
        return Err("MCP server must bind to loopback.".into());
    }
    let port = bound.port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let server = Server::from_listener(listener, None).map_err(|e| e.to_string())?;
    let join = thread::spawn(move || {
        while !stop_flag.load(Ordering::SeqCst) {
            match server.recv_timeout(Duration::from_millis(50)) {
                Ok(Some(request)) => {
                    if let Err(err) = dispatch_request(&host, port, request) {
                        eprintln!("mcp request error: {err}");
                    }
                }
                Ok(None) => {}
                Err(_) => break,
            }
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
        .map(|h| h.value.as_str().to_string());
    let origin_header = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Origin"))
        .map(|h| h.value.as_str().to_string());
    if !accept_origin(origin_header.as_deref(), port) {
        return write_text(request, StatusCode(403), "Forbidden");
    }
    if !accept_loopback_host(host_header.as_deref(), port) {
        return write_text(request, StatusCode(403), "Forbidden");
    }
    let path = request.url().to_string();
    if path != "/mcp" && !path.starts_with("/mcp?") {
        return write_text(request, StatusCode(404), "Not found");
    }
    if request.method() != &Method::Post {
        return write_method_not_allowed(request);
    }
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body).map_err(|e| e.to_string())?;
    match handle_mcp_post(host, &body) {
        McpPostResult::Accepted => {
            let response = Response::from_string(String::new())
                .with_status_code(202)
                .with_header(Header::from_bytes(&b"Connection"[..], b"close").unwrap());
            request.respond(response).map_err(|e| e.to_string())
        }
        McpPostResult::Json(response_json) => {
            let response = Response::from_string(response_json)
                .with_status_code(200)
                .with_header(Header::from_bytes(&b"Content-Type"[..], b"application/json").unwrap())
                .with_header(Header::from_bytes(&b"Connection"[..], b"close").unwrap());
            request.respond(response).map_err(|e| e.to_string())
        }
    }
}

fn write_method_not_allowed(request: tiny_http::Request) -> Result<(), String> {
    let response = Response::from_string("Method not allowed".to_string())
        .with_status_code(StatusCode(405))
        .with_header(Header::from_bytes(&b"Content-Type"[..], b"text/plain").unwrap())
        .with_header(Header::from_bytes(&b"Allow"[..], b"POST").unwrap())
        .with_header(Header::from_bytes(&b"Connection"[..], b"close").unwrap());
    request.respond(response).map_err(|e| e.to_string())
}

fn write_text(request: tiny_http::Request, status: StatusCode, message: &str) -> Result<(), String> {
    let response = Response::from_string(message.to_string())
        .with_status_code(status)
        .with_header(Header::from_bytes(&b"Content-Type"[..], b"text/plain").unwrap())
        .with_header(Header::from_bytes(&b"Connection"[..], b"close").unwrap());
    request.respond(response).map_err(|e| e.to_string())
}
