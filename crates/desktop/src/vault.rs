use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use plif_config::SecretStore;

pub(crate) struct Vault {
    store: Box<dyn SecretStore>,
    entered: Mutex<HashMap<String, String>>,
}

impl Vault {
    pub(crate) fn new(store: Box<dyn SecretStore>) -> Self {
        Self {
            store,
            entered: Mutex::default(),
        }
    }

    fn entered(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.entered.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SecretStore for Vault {
    fn get(&self, account: &str) -> anyhow::Result<Option<String>> {
        if let Some(secret) = self.entered().get(account) {
            return Ok(Some(secret.clone()));
        }
        self.store.get(account)
    }

    fn set(&self, account: &str, secret: &str) -> anyhow::Result<()> {
        self.entered().insert(account.to_owned(), secret.to_owned());
        self.store.set(account, secret)
    }

    fn location(&self) -> &'static str {
        self.store.location()
    }
}
