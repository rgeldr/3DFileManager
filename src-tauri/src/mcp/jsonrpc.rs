use serde_json::{json, Value};

use super::tools::McpHost;

const PROTOCOL_VERSION: &str = "2024-11-05";

pub fn handle_json_rpc(host: &McpHost, body: &str) -> String {
    match handle_json_rpc_value(host, body) {
        Ok(value) => serde_json::to_string(&value).unwrap_or_else(|_| {
            serde_json::to_string(&error_response(None, -32603, "Internal error")).unwrap_or_default()
        }),
        Err(resp) => serde_json::to_string(&resp).unwrap_or_else(|_| {
            serde_json::to_string(&error_response(None, -32603, "Internal error")).unwrap_or_default()
        }),
    }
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
    let _client_version = params.get("protocolVersion").and_then(|v| v.as_str());
    json!({
        "protocolVersion": PROTOCOL_VERSION,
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