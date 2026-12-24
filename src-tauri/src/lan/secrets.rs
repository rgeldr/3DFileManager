use crate::printers::secret::{SecretStore, PRINTER_SECRET_SERVICE};

#[derive(Clone)]
pub struct LanSecretStore<S: SecretStore + Clone> {
    inner: S,
}

impl<S: SecretStore + Clone> LanSecretStore<S> {
    pub fn new(inner: S) -> Self {
        Self { inner }
    }

    pub fn account_for(host: &str, port: u16) -> String {
        format!("lan/{host}:{port}")
    }

    pub fn get_token(&self, host: &str, port: u16) -> Result<Option<String>, String> {
        self.inner
            .get(PRINTER_SECRET_SERVICE, &Self::account_for(host, port))
    }

    pub fn set_token(&self, host: &str, port: u16, token: &str) -> Result<(), String> {
        if token.trim().is_empty() {
            return Err("Token cannot be empty.".into());
        }
        self.inner
            .set(PRINTER_SECRET_SERVICE, &Self::account_for(host, port), token)
    }

    pub fn clear_token(&self, host: &str, port: u16) -> Result<(), String> {
        self.inner
            .delete(PRINTER_SECRET_SERVICE, &Self::account_for(host, port))
    }
}

pub type DefaultLanSecrets = LanSecretStore<crate::printers::OsSecretStore>;
