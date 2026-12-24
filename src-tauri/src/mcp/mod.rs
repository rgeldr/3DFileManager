mod config;
mod controller;
mod jsonrpc;
mod security;
mod server;
mod tools;

pub use controller::{mcp_status_from, McpController, McpStatus};
pub(crate) use security::is_sha256_hex;

#[cfg(test)]
mod tests_mcp;
