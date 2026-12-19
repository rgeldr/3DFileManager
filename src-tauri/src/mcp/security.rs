pub fn accept_loopback_host(host: Option<&str>, port: u16) -> bool {
    let Some(host) = host else {
        return false;
    };
    let host = host.trim().to_ascii_lowercase();
    let expected = format!("127.0.0.1:{port}");
    let local = format!("localhost:{port}");
    host == expected || host == local
}

pub fn accept_origin(origin: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    if origin.trim().is_empty() {
        return true;
    }
    let lower = origin.trim().to_ascii_lowercase();
    lower.starts_with("http://127.0.0.1:") || lower.starts_with("http://localhost:")
}