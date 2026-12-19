use serde_json::{json, Value};

pub fn build_mcp_client_config(port: u16) -> Value {
    json!({
        "mcpServers": {
            "3d-file-library": {
                "url": format!("http://127.0.0.1:{port}/mcp")
            }
        }
    })
}

pub fn build_mcp_client_config_text(port: u16) -> String {
    serde_json::to_string_pretty(&build_mcp_client_config(port)).unwrap_or_default()
}