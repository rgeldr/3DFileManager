#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
use std::sync::{Arc, Mutex};

pub const PRINTER_SECRET_SERVICE: &str = "3D File Library";

pub trait SecretStore: Send + Sync {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, String>;
    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String>;
    fn delete(&self, service: &str, account: &str) -> Result<(), String>;
}

#[derive(Clone)]
pub struct PrinterSecretStore<S: SecretStore + Clone> {
    inner: S,
}

impl<S: SecretStore + Clone> PrinterSecretStore<S> {
    pub fn new(inner: S) -> Self {
        Self { inner }
    }

    pub fn account_for(printer_id: &str) -> String {
        format!("printer/{printer_id}")
    }

    pub fn get_access(&self, printer_id: &str) -> Result<Option<String>, String> {
        self.inner
            .get(PRINTER_SECRET_SERVICE, &Self::account_for(printer_id))
    }

    pub fn set_access(&self, printer_id: &str, secret: &str) -> Result<(), String> {
        if secret.trim().is_empty() {
            return Err("Secret cannot be empty.".into());
        }
        self.inner
            .set(PRINTER_SECRET_SERVICE, &Self::account_for(printer_id), secret)
    }

    pub fn clear_access(&self, printer_id: &str) -> Result<(), String> {
        self.inner
            .delete(PRINTER_SECRET_SERVICE, &Self::account_for(printer_id))
    }
}

#[cfg(test)]
#[derive(Clone, Default)]
pub struct MemSecretStore {
    values: Arc<Mutex<HashMap<(String, String), String>>>,
}

#[cfg(test)]
impl MemSecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(test)]
impl SecretStore for MemSecretStore {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        let map = self.values.lock().map_err(|e| e.to_string())?;
        Ok(map.get(&(service.to_string(), account.to_string())).cloned())
    }

    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String> {
        let mut map = self.values.lock().map_err(|e| e.to_string())?;
        map.insert(
            (service.to_string(), account.to_string()),
            secret.to_string(),
        );
        Ok(())
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), String> {
        let mut map = self.values.lock().map_err(|e| e.to_string())?;
        map.remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}

#[cfg(windows)]
#[derive(Clone, Default)]
pub struct OsSecretStore;

#[cfg(windows)]
impl OsSecretStore {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl SecretStore for OsSecretStore {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(service, account).map_err(|e| e.to_string())?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(err.to_string()),
        }
    }

    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(service, account).map_err(|e| e.to_string())?;
        entry.set_password(secret).map_err(|e| e.to_string())
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(service, account).map_err(|e| e.to_string())?;
        match entry.delete_password() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(err.to_string()),
        }
    }
}

#[cfg(not(windows))]
#[derive(Clone, Default)]
pub struct OsSecretStore;

#[cfg(not(windows))]
impl OsSecretStore {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(not(windows))]
impl SecretStore for OsSecretStore {
    fn get(&self, _service: &str, _account: &str) -> Result<Option<String>, String> {
        Err("Credential storage is only supported on Windows.".into())
    }

    fn set(&self, _service: &str, _account: &str, _secret: &str) -> Result<(), String> {
        Err("Credential storage is only supported on Windows.".into())
    }

    fn delete(&self, _service: &str, _account: &str) -> Result<(), String> {
        Err("Credential storage is only supported on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mem_store_round_trip() {
        let store = PrinterSecretStore::new(MemSecretStore::new());
        assert!(store.get_access("p1").unwrap().is_none());
        store.set_access("p1", "secret-code").unwrap();
        assert_eq!(
            store.get_access("p1").unwrap().as_deref(),
            Some("secret-code")
        );
        store.clear_access("p1").unwrap();
        assert!(store.get_access("p1").unwrap().is_none());
    }
}