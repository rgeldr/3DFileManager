use serde::{Deserialize, Serialize};

use crate::printers::{
    monitor_port, probe_tcp, validate_document, PrinterConfig, PrinterKind, PrinterSecretStore,
    PrintersDocument, PrintersStore, SecretStore, PRINTERS_FILE_VERSION,
};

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

pub(crate) fn list_printers_work<S: SecretStore + Clone>(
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
        version: PRINTERS_FILE_VERSION,
        printers,
    };
    validate_document(&doc)?;
    store.save(&doc)?;
    Ok(doc.printers)
}

pub(crate) fn set_printer_secret_work<S: SecretStore + Clone>(
    secrets: &PrinterSecretStore<S>,
    printer_id: &str,
    secret: &str,
) -> Result<(), String> {
    if printer_id.trim().is_empty() {
        return Err("Printer id is required.".into());
    }
    secrets.set_access(printer_id, secret)
}

pub(crate) fn clear_printer_secret_work<S: SecretStore + Clone>(
    secrets: &PrinterSecretStore<S>,
    printer_id: &str,
) -> Result<(), String> {
    if printer_id.trim().is_empty() {
        return Err("Printer id is required.".into());
    }
    secrets.clear_access(printer_id)
}

pub(crate) fn test_printer_connection_work<S: SecretStore + Clone>(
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
    if printer.kind == PrinterKind::BambuLan && secret.as_deref().unwrap_or("").is_empty() {
        return Err("Enter the access code first.".into());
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
async fn clear_printer_secret(
    state: tauri::State<'_, AppState>,
    printer_id: String,
) -> Result<(), String> {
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
