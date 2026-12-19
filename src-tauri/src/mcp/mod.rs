mod config;
mod controller;
mod jsonrpc;
mod security;
mod server;
mod tools;

pub use config::build_mcp_client_config;
pub use controller::{mcp_status_from, McpController, McpRuntimeStatus, McpStatus};
pub use jsonrpc::handle_json_rpc;
pub use security::{accept_loopback_host, accept_origin};
pub use server::serve_loopback;
pub use tools::McpHost;

#[cfg(test)]
mod tests_mcp;