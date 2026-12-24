pub mod addr;
pub mod clients;
pub mod adapters;
pub mod auth;
pub mod batches;
pub mod cache;
pub mod client;
pub mod constants;
pub mod controller;
pub mod discovery;
pub mod host;
pub mod pairing;
pub mod query;
pub mod remote;
pub mod routes;
pub mod secrets;
pub mod server;
pub mod session;
pub mod staging;

pub use clients::PairedClient;
pub use controller::{LanController, LanShareStatus};
pub use secrets::LanSecretStore;

#[cfg(test)]
mod tests_lan;
#[cfg(test)]
mod tests_lan_helpers;