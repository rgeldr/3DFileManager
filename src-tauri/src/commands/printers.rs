use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::printers::{
    PrinterConfig, PrinterSecretStore, PrintersDocument, PrintersStore, SecretStore,
};
use crate::printers::store::{monitor_port, probe_tcp, validate_document};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterListItem {
    #[serde(flatten)]
    pub config: PrinterConfig,
    pub has_secret: bool,
}


#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterConnectionResult {
    pub message: String,
}

pub(crate) fn list_printers_work<S: SecretStore>(
    store: &PrintersStore,
    secrets: &PrinterSecretStore<S>,
) -> Result<Vec<PrinterListItem>, String> {
    let doc = store.load()?;
    Ok(doc
        .printers
        .into_iter()
        .map(|config| {
            let has_secret = secrets
                .get_access(&config.id)
                .ok()
                .flatten()
                .is_some();
            PrinterListItem { config, has_secret }
        })
        .collect())
}

pub(crate) fn set_printers_work(
    store: &PrintersStore,
    printers: Vec<PrinterConfig>,
) -> Result<Vec<PrinterConfig>, String> {
    let doc = PrintersDocument {
        version: crate::printers::store::PRINTERS_FILE_VERSION,
        printers,
    };
    validate_document(&doc)?;
    store.save(&doc)?;
    Ok(doc.printers)
}

pub(crate) fn set_printer_secret_work<S: SecretStore>(
    secrets: &PrinterSecretStore<S>,
    printer_id: &str,
    secret: &str,
) -> Result<(), String> {
    if printer_id.trim().is_empty() {
        return Err("Printer id is required.".into());
    }
    secrets.set_access(printer_id, secret)
}

pub(crate) fn clear_printer_secret_work<S: SecretStore>(
    secrets: &PrinterSecretStore<S>,
    printer_id: &str,
) -> Result<(), String> {
    if printer_id.trim().is_empty() {
        return Err("Printer id is required.".into());
    }
    secrets.clear_access(printer_id)
}

pub(crate) fn test_printer_connection_work<S: SecretStore>(
    store: &PrintersStore,
    secrets: &PrinterSecretStore<S>,
    printer_id: &str,
) -> Result<PrinterConnectionResult, String> {
    let doc = store.load()?;
    let printer = doc
        .printers
        .iter()
        .find(|p| p.id == printer_id)
        .ok_or_else(|| "That printer is not in the list.".to_string())?;
    let secret = secrets.get_access(printer_id)?;
    if secret.as_deref().unwrap_or("").is_empty() {
        return Err("Enter the access code or API key first.".into());
    }
    let port = monitor_port(printer);
    probe_tcp(&printer.host, port)?;
    Ok(PrinterConnectionResult {
        message: format!(
            "Reached {}:{}. Live protocol check completes when monitoring is enabled for this printer type.",
            printer.host, port
        ),
    })
}

#[tauri::command]
async fn list_printers(state: tauri::State<'_, AppState>) -> Result<Vec<PrinterListItem>, String> {
    let store = PrintersStore::new(&data_dir());
    let secrets = state.printer_secrets.clone();
    tauri::async_runtime::spawn_blocking(move || list_printers_work(&store, &secrets))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_printers(
    state: tauri::State<'_, AppState>,
    printers: Vec<PrinterConfig>,
) -> Result<Vec<PrinterConfig>, String> {
    let store = PrintersStore::new(&data_dir());
    let secrets = state.printer_secrets.clone();
    let removed_ids: Vec<String> = {
        let before = store.load().unwrap_or_default();
        let keep: std::collections::HashSet<_> = printers.iter().map(|p| p.id.clone()).collect();
        before
            .printers
            .into_iter()
            .filter(|p| !keep.contains(&p.id))
            .map(|p| p.id)
            .collect()
    };
    let printers_for_work = printers.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        set_printers_work(&store, printers_for_work)
    })
        .await
        .map_err(|e| e.to_string())??;
    for id in removed_ids {
        let _ = secrets.clear_access(&id);
    }
    Ok(result)
}

#[tauri::command]
async fn set_printer_secret(
    state: tauri::State<'_, AppState>,
    printer_id: String,
    secret: String,
) -> Result<(), String> {
    let secrets = state.printer_secrets.clone();
    tauri::async_runtime::spawn_blocking(move || {
        set_printer_secret_work(&secrets, &printer_id, &secret)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn clear_printer_secret(state: tauri::State<'_, AppState>, printer_id: String) -> Result<(), String> {
    let secrets = state.printer_secrets.clone();
    tauri::async_runtime::spawn_blocking(move || clear_printer_secret_work(&secrets, &printer_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn test_printer_connection(
    state: tauri::State<'_, AppState>,
    printer_id: String,
) -> Result<PrinterConnectionResult, String> {
    let store = PrintersStore::new(&data_dir());
    let secrets = state.printer_secrets.clone();
    tauri::async_runtime::spawn_blocking(move || {
        test_printer_connection_work(&store, &secrets, &printer_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printers::store::{PrinterKind, PRINTERS_FILE_VERSION};
    use crate::printers::MemSecretStore;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch(name: &str) -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("filelib-printer-cmd-{name}-{stamp}"))
    }

    #[test]
    fn list_marks_has_secret_from_store() {
        let dir = scratch("list");
        let store = PrintersStore::new(&dir);
        store
            .save(&PrintersDocument {
                version: PRINTERS_FILE_VERSION,
                printers: vec![PrinterConfig {
                    id: "p1".into(),
                    name: "Test".into(),
                    kind: PrinterKind::Moonraker,
                    host: "127.0.0.1".into(),
                    mqtt_port: 8883,
                    ftps_port: 990,
                    moonraker_port: 7125,
                    serial: String::new(),
                    cert_fingerprint: String::new(),
                    enabled: true,
                    profile_notes: String::new(),
                }],
            })
            .unwrap();
        let secrets = PrinterSecretStore::new(MemSecretStore::new());
        secrets.set_access("p1", "key").unwrap();
        let list = list_printers_work(&store, &secrets).unwrap();
        assert!(list[0].has_secret);
    }

    #[test]
    fn test_connection_requires_secret() {
        let dir = scratch("nosecret");
        let store = PrintersStore::new(&dir);
        store
            .save(&PrintersDocument {
                version: PRINTERS_FILE_VERSION,
                printers: vec![PrinterConfig {
                    id: "p1".into(),
                    name: "Test".into(),
                    kind: PrinterKind::Moonraker,
                    host: "127.0.0.1".into(),
                    mqtt_port: 8883,
                    ftps_port: 990,
                    moonraker_port: 7125,
                    serial: String::new(),
                    cert_fingerprint: String::new(),
                    enabled: true,
                    profile_notes: String::new(),
                }],
            })
            .unwrap();
        let secrets = PrinterSecretStore::new(MemSecretStore::new());
        let err = test_printer_connection_work(&store, &secrets, "p1").unwrap_err();
        assert!(err.contains("access code"));
    }
}