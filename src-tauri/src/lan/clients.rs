use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::auth;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedClient {
    pub id: String,
    pub name: String,
    pub address: String,
    pub token_hash: String,
    pub paired_at: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ClientsDocument {
    clients: Vec<PairedClient>,
}

pub fn clients_path(data_dir: &Path) -> PathBuf {
    data_dir.join("lan-clients.json")
}

pub fn load_clients(data_dir: &Path) -> Result<Vec<PairedClient>, String> {
    let path = clients_path(data_dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let doc: ClientsDocument = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(doc.clients)
}

pub fn save_clients(data_dir: &Path, clients: &[PairedClient]) -> Result<(), String> {
    let path = clients_path(data_dir);
    let doc = ClientsDocument {
        clients: clients.to_vec(),
    };
    let raw = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| e.to_string())
}

pub fn find_by_token_hash<'a>(clients: &'a [PairedClient], hash: &str) -> Option<&'a PairedClient> {
    clients.iter().find(|c| c.token_hash == hash)
}

pub fn revoke_client(clients: &mut Vec<PairedClient>, id: &str) -> bool {
    let before = clients.len();
    clients.retain(|c| c.id != id);
    clients.len() < before
}

pub fn pair_client(
    data_dir: &Path,
    name: String,
    address: String,
    token: &str,
    now: i64,
) -> Result<(PairedClient, String), String> {
    let mut clients = load_clients(data_dir)?;
    let id = format!("{now}-{}", clients.len());
    let entry = PairedClient {
        id: id.clone(),
        name,
        address,
        token_hash: auth::hash_token(token),
        paired_at: now,
    };
    clients.push(entry.clone());
    save_clients(data_dir, &clients)?;
    Ok((entry, token.to_string()))
}