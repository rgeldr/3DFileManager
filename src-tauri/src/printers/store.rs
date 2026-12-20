use std::fs;
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const PRINTERS_FILE_VERSION: u32 = 1;
pub const PRINTERS_FILE_NAME: &str = "printers.json";

fn default_mqtt_port() -> u16 {
    crate::printers::DEFAULT_MQTT_PORT
}

fn default_ftps_port() -> u16 {
    990
}

fn default_moonraker_port() -> u16 {
    crate::printers::DEFAULT_MOONRAKER_PORT
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrinterKind {
    BambuLan,
    Moonraker,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PrinterConfig {
    pub id: String,
    pub name: String,
    pub kind: PrinterKind,
    pub host: String,
    #[serde(default = "default_mqtt_port")]
    pub mqtt_port: u16,
    #[serde(default = "default_ftps_port")]
    pub ftps_port: u16,
    #[serde(default = "default_moonraker_port")]
    pub moonraker_port: u16,
    #[serde(default)]
    pub serial: String,
    #[serde(default)]
    pub cert_fingerprint: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub profile_notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PrintersDocument {
    pub version: u32,
    pub printers: Vec<PrinterConfig>,
}

impl Default for PrintersDocument {
    fn default() -> Self {
        Self {
            version: PRINTERS_FILE_VERSION,
            printers: Vec::new(),
        }
    }
}

pub struct PrintersStore {
    path: PathBuf,
}

impl PrintersStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join(PRINTERS_FILE_NAME),
        }
    }

    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<PrintersDocument, String> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(PrintersDocument::default());
            }
            Err(err) => return Err(err.to_string()),
        };
        let mut doc: PrintersDocument = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        validate_document(&doc)?;
        doc.printers.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(doc)
    }

    pub fn save(&self, doc: &PrintersDocument) -> Result<(), String> {
        validate_document(doc)?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let on_disk = PrintersDocument {
            version: PRINTERS_FILE_VERSION,
            printers: doc.printers.clone(),
        };
        let text = serde_json::to_string_pretty(&on_disk).map_err(|e| e.to_string())?;
        fs::write(&self.path, text).map_err(|e| e.to_string())
    }

    pub fn save_cert_fingerprint(&self, printer_id: &str, fingerprint: &str) -> Result<(), String> {
        let mut doc = self.load()?;
        let Some(printer) = doc.printers.iter_mut().find(|row| row.id == printer_id) else {
            return Err("That printer is not in the list.".into());
        };
        printer.cert_fingerprint = fingerprint.trim().to_string();
        self.save(&doc)
    }
}

pub fn validate_document(doc: &PrintersDocument) -> Result<(), String> {
    if doc.version != PRINTERS_FILE_VERSION {
        return Err(format!(
            "Unsupported printers file version {}.",
            doc.version
        ));
    }
    let mut ids = std::collections::HashSet::new();
    for printer in &doc.printers {
        validate_printer(printer)?;
        if !ids.insert(printer.id.clone()) {
            return Err(format!("Duplicate printer id \"{}\".", printer.id));
        }
    }
    Ok(())
}

pub fn validate_printer(printer: &PrinterConfig) -> Result<(), String> {
    if printer.id.trim().is_empty() {
        return Err("Printer id is required.".into());
    }
    if printer.name.trim().is_empty() {
        return Err("Printer name is required.".into());
    }
    if printer.host.trim().is_empty() {
        return Err("Printer host or IP is required.".into());
    }
    match printer.kind {
        PrinterKind::BambuLan => {
            if printer.serial.trim().is_empty() {
                return Err("Bambu printers need the serial number (case-sensitive).".into());
            }
        }
        PrinterKind::Moonraker => {}
    }
    Ok(())
}

/// Shallow reachability check used before protocol-specific tests land in later PRs.
pub fn probe_tcp(host: &str, port: u16) -> Result<(), String> {
    let addr = format!("{host}:{port}");
    let mut addrs = addr
        .to_socket_addrs()
        .map_err(|_| format!("Could not resolve \"{host}\"."))?;
    let target = addrs
        .next()
        .ok_or_else(|| format!("Could not resolve \"{host}\"."))?;
    std::net::TcpStream::connect_timeout(&target, std::time::Duration::from_secs(5))
        .map_err(|err| format!("Could not reach {host}:{port}. {err}"))?;
    Ok(())
}

pub fn monitor_port(printer: &PrinterConfig) -> u16 {
    match printer.kind {
        PrinterKind::BambuLan => printer.mqtt_port,
        PrinterKind::Moonraker => printer.moonraker_port,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("filelib-printers-{name}-{stamp}"))
    }

    #[test]
    fn empty_file_loads_as_default_document() {
        let dir = scratch("empty");
        let store = PrintersStore::new(&dir);
        let doc = store.load().unwrap();
        assert_eq!(doc, PrintersDocument::default());
        assert_eq!(PrintersDocument::default().version, PRINTERS_FILE_VERSION);
        assert!(PrintersDocument::default().printers.is_empty());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = scratch("roundtrip");
        let store = PrintersStore::new(&dir);
        let doc = PrintersDocument {
            version: PRINTERS_FILE_VERSION,
            printers: vec![
                PrinterConfig {
                    id: "b1".into(),
                    name: "A1".into(),
                    kind: PrinterKind::BambuLan,
                    host: "192.168.1.10".into(),
                    mqtt_port: 8883,
                    ftps_port: 990,
                    moonraker_port: 7125,
                    serial: "ABC123".into(),
                    cert_fingerprint: String::new(),
                    enabled: true,
                    profile_notes: "HF 0.4".into(),
                },
                PrinterConfig {
                    id: "m1".into(),
                    name: "Centauri".into(),
                    kind: PrinterKind::Moonraker,
                    host: "192.168.1.20".into(),
                    mqtt_port: 8883,
                    ftps_port: 990,
                    moonraker_port: 7125,
                    serial: String::new(),
                    cert_fingerprint: String::new(),
                    enabled: true,
                    profile_notes: String::new(),
                },
            ],
        };
        store.save(&doc).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.printers.len(), 2);
        assert!(loaded.printers.iter().any(|p| p.id == "b1"));
    }

    #[test]
    fn bambu_requires_serial() {
        let err = validate_printer(&PrinterConfig {
            id: "x".into(),
            name: "X".into(),
            kind: PrinterKind::BambuLan,
            host: "10.0.0.1".into(),
            mqtt_port: 8883,
            ftps_port: 990,
            moonraker_port: 7125,
            serial: String::new(),
            cert_fingerprint: String::new(),
            enabled: true,
            profile_notes: String::new(),
        })
        .unwrap_err();
        assert!(err.contains("serial"));
    }

    #[test]
    fn probe_tcp_reaches_a_local_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let _ = listener.accept();
        });
        probe_tcp("127.0.0.1", port).unwrap();
    }

    #[test]
    fn save_cert_fingerprint_updates_only_that_printer() {
        let dir = scratch("pin");
        let store = PrintersStore::new(&dir);
        store
            .save(&PrintersDocument {
                version: PRINTERS_FILE_VERSION,
                printers: vec![PrinterConfig {
                    id: "b1".into(),
                    name: "A1".into(),
                    kind: PrinterKind::BambuLan,
                    host: "10.0.0.8".into(),
                    mqtt_port: 8883,
                    ftps_port: 990,
                    moonraker_port: 7125,
                    serial: "01ABCDEF".into(),
                    cert_fingerprint: String::new(),
                    enabled: true,
                    profile_notes: String::new(),
                }],
            })
            .unwrap();
        store.save_cert_fingerprint("b1", "abcd").unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.printers[0].cert_fingerprint, "abcd");
        let text = std::fs::read_to_string(store.path()).unwrap();
        assert!(!text.to_lowercase().contains("access"));
        let err = store.save_cert_fingerprint("missing", "abcd").unwrap_err();
        assert!(err.contains("not in the list"), "{err}");
    }

    #[test]
    fn default_ports_match_lan_protocols() {
        assert_eq!(default_mqtt_port(), 8883);
        assert_eq!(default_ftps_port(), 990);
        assert_eq!(default_moonraker_port(), 7125);
        assert!(default_enabled());
        let bambu = PrinterConfig {
            id: "b".into(),
            name: "A1".into(),
            kind: PrinterKind::BambuLan,
            host: "10.0.0.1".into(),
            mqtt_port: default_mqtt_port(),
            ftps_port: default_ftps_port(),
            moonraker_port: default_moonraker_port(),
            serial: "ABC".into(),
            cert_fingerprint: String::new(),
            enabled: default_enabled(),
            profile_notes: String::new(),
        };
        assert_eq!(monitor_port(&bambu), 8883);
    }

    #[test]
    fn document_rejects_duplicate_ids() {
        let printer = PrinterConfig {
            id: "dup".into(),
            name: "One".into(),
            kind: PrinterKind::Moonraker,
            host: "10.0.0.2".into(),
            mqtt_port: 8883,
            ftps_port: 990,
            moonraker_port: 7125,
            serial: String::new(),
            cert_fingerprint: String::new(),
            enabled: true,
            profile_notes: String::new(),
        };
        let doc = PrintersDocument {
            version: PRINTERS_FILE_VERSION,
            printers: vec![printer.clone(), printer],
        };
        assert!(validate_document(&doc).is_err());
    }
}