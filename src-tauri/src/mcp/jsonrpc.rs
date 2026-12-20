use serde_json::{json, Value};

use super::tools::McpHost;

const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    "2024-11-05",
    "2025-03-26",
    "2025-06-18",
    "2025-11-25",
];

pub enum McpPostResult {
    Json(String),
    Accepted,
}

#[cfg(test)]
pub fn handle_json_rpc(host: &McpHost, body: &str) -> String {
    match handle_mcp_post(host, body) {
        McpPostResult::Json(text) => text,
        McpPostResult::Accepted => String::new(),
    }
}

pub fn handle_mcp_post(host: &McpHost, body: &str) -> McpPostResult {
    if is_json_rpc_notification(body) {
        return McpPostResult::Accepted;
    }
    McpPostResult::Json(match handle_json_rpc_value(host, body) {
        Ok(value) => serde_json::to_string(&value).unwrap_or_else(|_| {
            serde_json::to_string(&error_response(None, -32603, "Internal error")).unwrap_or_default()
        }),
        Err(resp) => serde_json::to_string(&resp).unwrap_or_else(|_| {
            serde_json::to_string(&error_response(None, -32603, "Internal error")).unwrap_or_default()
        }),
    })
}

fn is_json_rpc_notification(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .is_some_and(|value| value.get("method").is_some() && value.get("id").is_none())
}

fn handle_json_rpc_value(host: &McpHost, body: &str) -> Result<Value, Value> {
    let parsed: Value = serde_json::from_str(body).map_err(|_| error_response(None, -32700, "Parse error"))?;
    let id = parsed.get("id").cloned();
    let method = parsed
        .get("method")
        .and_then(|v| v.as_str())
        .ok_or_else(|| error_response(id.clone(), -32600, "Invalid request"))?;
    let params = parsed.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => ok_result(id.clone(), initialize_result(&params))?,
        "notifications/initialized" => return Ok(json!({})),
        "ping" => ok_result(id.clone(), json!({}))?,
        "tools/list" => ok_result(id.clone(), json!({ "tools": host_tool_list(host) }))?,
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| error_response(id.clone(), -32602, "Missing tool name"))?;
            let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
            match host.call_tool(name, arguments) {
                Ok(value) => ok_result(id.clone(), tool_call_result(value))?,
                Err(message) => ok_result(id.clone(), tool_call_error(message))?,
            }
        }
        _ => return Err(error_response(id, -32601, "Method not found")),
    };
    Ok(result)
}

fn ok_result(id: Option<Value>, result: Value) -> Result<Value, Value> {
    Ok(success_response(id, result))
}

fn initialize_result(params: &Value) -> Value {
    let requested = params
        .get("protocolVersion")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let protocol_version = if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested) {
        requested
    } else {
        DEFAULT_PROTOCOL_VERSION
    };
    json!({
        "protocolVersion": protocol_version,
        "capabilities": {
            "tools": {}
        },
        "serverInfo": {
            "name": "3d-file-library",
            "version": env!("CARGO_PKG_VERSION"),
        }
    })
}

fn host_tool_list(host: &McpHost) -> Value {
    let _ = host;
    McpHost::tool_definitions()
}

fn tool_call_result(structured: Value) -> Value {
    json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&structured).unwrap_or_else(|_| structured.to_string()),
        }],
        "structuredContent": structured,
        "isError": false,
    })
}

fn tool_call_error(message: String) -> Value {
    json!({
        "content": [{
            "type": "text",
            "text": message.clone(),
        }],
        "isError": true,
    })
}

fn success_response(id: Option<Value>, result: Value) -> Value {
    let mut out = json!({
        "jsonrpc": "2.0",
        "result": result,
    });
    if let Some(id) = id {
        out["id"] = id;
    }
    out
}

fn error_response(id: Option<Value>, code: i64, message: &str) -> Value {
    let mut out = json!({
        "jsonrpc": "2.0",
        "error": {
            "code": code,
            "message": message,
        }
    });
    if let Some(id) = id {
        out["id"] = id;
    }
    out
}
