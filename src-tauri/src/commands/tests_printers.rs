fn scratch_printers(name: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("filelib-printer-cmd-{name}-{stamp}"))
}

fn moonraker_printer(id: &str) -> crate::printers::PrinterConfig {
    crate::printers::PrinterConfig {
        id: id.into(),
        name: "Test".into(),
        kind: crate::printers::PrinterKind::Moonraker,
        host: "127.0.0.1".into(),
        mqtt_port: 8883,
        ftps_port: 990,
        moonraker_port: 7125,
        serial: String::new(),
        cert_fingerprint: String::new(),
        enabled: true,
        profile_notes: String::new(),
    }
}

fn bambu_printer(id: &str) -> crate::printers::PrinterConfig {
    crate::printers::PrinterConfig {
        id: id.into(),
        name: "A1".into(),
        kind: crate::printers::PrinterKind::BambuLan,
        host: "127.0.0.1".into(),
        mqtt_port: 8883,
        ftps_port: 990,
        moonraker_port: 7125,
        serial: "ABC123".into(),
        cert_fingerprint: String::new(),
        enabled: true,
        profile_notes: String::new(),
    }
}

#[test]
fn list_marks_has_secret_from_store() {
    let dir = scratch_printers("list");
    let store = crate::printers::PrintersStore::new(&dir);
    store
        .save(&crate::printers::PrintersDocument {
            version: crate::printers::PRINTERS_FILE_VERSION,
            printers: vec![moonraker_printer("p1")],
        })
        .unwrap();
    let secrets = crate::printers::PrinterSecretStore::new(crate::printers::MemSecretStore::new());
    secrets.set_access("p1", "placeholder-key").unwrap();
    let list = list_printers_work(&store, &secrets).unwrap();
    assert!(list[0].has_secret);
    let on_disk = std::fs::read_to_string(store.path()).unwrap();
    assert!(!on_disk.contains("placeholder-key"));
}

#[test]
fn bambu_connection_requires_secret() {
    let dir = scratch_printers("bambu-nosecret");
    let store = crate::printers::PrintersStore::new(&dir);
    store
        .save(&crate::printers::PrintersDocument {
            version: crate::printers::PRINTERS_FILE_VERSION,
            printers: vec![bambu_printer("p1")],
        })
        .unwrap();
    let secrets = crate::printers::PrinterSecretStore::new(crate::printers::MemSecretStore::new());
    let err = test_printer_connection_work(&store, &secrets, "p1").unwrap_err();
    assert!(err.contains("access code"), "{err}");
}

#[test]
fn moonraker_connection_allows_trusted_client_without_api_key() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let _ = listener.accept();
    });
    let dir = scratch_printers("moonraker-trusted");
    let store = crate::printers::PrintersStore::new(&dir);
    let mut printer = moonraker_printer("p1");
    printer.moonraker_port = port;
    store
        .save(&crate::printers::PrintersDocument {
            version: crate::printers::PRINTERS_FILE_VERSION,
            printers: vec![printer],
        })
        .unwrap();
    let secrets = crate::printers::PrinterSecretStore::new(crate::printers::MemSecretStore::new());
    let result = test_printer_connection_work(&store, &secrets, "p1").unwrap();
    assert!(result.message.contains(&port.to_string()), "{}", result.message);
}

#[test]
fn printers_json_never_stores_secret_fields() {
    let dir = scratch_printers("nosecret-json");
    let store = crate::printers::PrintersStore::new(&dir);
    store
        .save(&crate::printers::PrintersDocument {
            version: crate::printers::PRINTERS_FILE_VERSION,
            printers: vec![bambu_printer("p1")],
        })
        .unwrap();
    let text = std::fs::read_to_string(store.path()).unwrap();
    assert!(!text.to_lowercase().contains("access"));
    assert!(!text.to_lowercase().contains("api_key"));
    assert!(!text.to_lowercase().contains("password"));
}

#[test]
fn set_printers_work_saves_non_secret_profiles() {
    let dir = scratch_printers("set-work");
    let store = crate::printers::PrintersStore::new(&dir);
    let saved = set_printers_work(&store, vec![moonraker_printer("p1")]).unwrap();
    assert_eq!(saved.len(), 1);
    let text = std::fs::read_to_string(store.path()).unwrap();
    assert!(text.contains("p1"));
    assert!(!text.to_lowercase().contains("api_key"));
}

#[test]
fn secret_work_round_trip_stays_out_of_printers_json() {
    let dir = scratch_printers("secret-work");
    let store = crate::printers::PrintersStore::new(&dir);
    set_printers_work(&store, vec![bambu_printer("p1")]).unwrap();
    let secrets = crate::printers::PrinterSecretStore::new(crate::printers::MemSecretStore::new());
    set_printer_secret_work(&secrets, "p1", "placeholder-secret").unwrap();
    assert_eq!(
        secrets.get_access("p1").unwrap().as_deref(),
        Some("placeholder-secret")
    );
    let text = std::fs::read_to_string(store.path()).unwrap();
    assert!(!text.contains("placeholder-secret"));
    clear_printer_secret_work(&secrets, "p1").unwrap();
    assert!(secrets.get_access("p1").unwrap().is_none());
}

#[test]
fn secret_work_rejects_empty_printer_id() {
    let secrets = crate::printers::PrinterSecretStore::new(crate::printers::MemSecretStore::new());
    assert!(set_printer_secret_work(&secrets, "  ", "placeholder-secret").is_err());
    assert!(clear_printer_secret_work(&secrets, "").is_err());
}

#[test]
fn printer_connection_result_serializes_message() {
    let result = PrinterConnectionResult {
        message: "Reached 127.0.0.1:7125.".into(),
    };
    let value = serde_json::to_value(&result).unwrap();
    assert_eq!(value["message"], "Reached 127.0.0.1:7125.");
}

#[cfg(not(windows))]
#[test]
fn os_secret_store_is_unavailable_off_windows() {
    use crate::printers::SecretStore;
    let store = crate::printers::OsSecretStore::new();
    assert!(store.get("svc", "acct").is_err());
    assert!(store.set("svc", "acct", "placeholder-secret").is_err());
    assert!(store.delete("svc", "acct").is_err());
}
