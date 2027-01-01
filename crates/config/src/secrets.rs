use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};

use crate::config::{Config, PlifHome};

const SERVICE: &str = "plif";
const KEYCHAIN_LIMIT: Duration = Duration::from_secs(30);
const FILE_LABEL: &str = "~/.plif/keys.toml";

pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>>;
    fn set(&self, account: &str, secret: &str) -> Result<()>;
    fn location(&self) -> &'static str;
}

pub struct SystemKeyring;

impl SecretStore for SystemKeyring {
    fn get(&self, account: &str) -> Result<Option<String>> {
        let account = account.to_owned();
        answer_within(KEYCHAIN_LIMIT, move || {
            let entry = keyring::Entry::new(SERVICE, &account)
                .context("the system keychain is not available")?;
            match entry.get_password() {
                Ok(secret) => Ok(Some(secret)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(error) => Err(error).context("cannot read the system keychain"),
            }
        })
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        let account = account.to_owned();
        let secret = secret.to_owned();
        answer_within(KEYCHAIN_LIMIT, move || {
            keyring::Entry::new(SERVICE, &account)
                .and_then(|entry| entry.set_password(&secret))
                .context("cannot save the key in the system keychain")
        })
    }

    fn location(&self) -> &'static str {
        if cfg!(windows) {
            "Windows Credential Manager"
        } else if cfg!(target_os = "macos") {
            "the macOS Keychain"
        } else {
            "the system keyring (Secret Service)"
        }
    }
}

fn answer_within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
        .recv_timeout(limit)
        .unwrap_or_else(|_| Err(anyhow!("the system keychain did not answer in time")))
}

pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn read(&self) -> Result<BTreeMap<String, String>> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("invalid {}", self.path.display()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => {
                Err(error).with_context(|| format!("cannot read {}", self.path.display()))
            }
        }
    }

    fn write(&self, keys: &BTreeMap<String, String>) -> Result<()> {
        let dir = self.path.parent().context("the key file needs a folder")?;
        private_dir(dir)?;
        let text = toml::to_string(keys).context("cannot serialize the keys")?;
        let mut file = tempfile::NamedTempFile::new_in(dir)
            .with_context(|| format!("cannot write {}", self.path.display()))?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.as_file().sync_all())
            .with_context(|| format!("cannot write {}", self.path.display()))?;
        file.persist(&self.path)
            .with_context(|| format!("cannot write {}", self.path.display()))?;
        Ok(())
    }

    fn remove(&self, account: &str) -> Result<()> {
        let mut keys = self.read()?;
        if keys.remove(account).is_some() {
            self.write(&keys)?;
        }
        Ok(())
    }
}

impl SecretStore for FileStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self
            .read()?
            .remove(account)
            .filter(|value| !value.trim().is_empty()))
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        let mut keys = self.read()?;
        keys.insert(account.to_owned(), secret.to_owned());
        self.write(&keys)
    }

    fn location(&self) -> &'static str {
        FILE_LABEL
    }
}

fn private_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .with_context(|| format!("cannot create {}", dir.display()))?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .with_context(|| format!("cannot restrict {}", dir.display()))?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    Ok(())
}

pub struct FallbackStore {
    primary: Box<dyn SecretStore>,
    file: FileStore,
    placed: Mutex<&'static str>,
}

impl FallbackStore {
    pub fn new(primary: Box<dyn SecretStore>, file: PathBuf) -> Self {
        let placed = Mutex::new(primary.location());
        Self {
            primary,
            file: FileStore::new(file),
            placed,
        }
    }

    pub fn system(home: &PlifHome) -> Self {
        Self::new(Box::new(SystemKeyring), home.keys_path())
    }

    fn place(&self, label: &'static str) {
        *self
            .placed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = label;
    }
}

impl SecretStore for FallbackStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        let filed = self.file.get(account);
        if let Ok(Some(secret)) = filed {
            self.place(self.file.location());
            return Ok(Some(secret));
        }
        let kept = self.primary.get(account)?;
        if kept.is_some() {
            self.place(self.primary.location());
            return Ok(kept);
        }
        filed
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        match self.primary.set(account, secret) {
            Ok(()) => {
                let _ = self.file.remove(account);
                self.place(self.primary.location());
                Ok(())
            }
            Err(_) => {
                self.file.set(account, secret)?;
                self.place(self.file.location());
                Ok(())
            }
        }
    }

    fn location(&self) -> &'static str {
        *self
            .placed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeySource {
    Environment(String),
    Keychain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKey {
    pub value: String,
    pub source: KeySource,
}

pub fn resolve_api_key(config: &Config, store: &dyn SecretStore) -> Result<Option<ApiKey>> {
    resolve_with(config, store, |name| std::env::var(name).ok())
}

fn resolve_with(
    config: &Config,
    store: &dyn SecretStore,
    environment: impl Fn(&str) -> Option<String>,
) -> Result<Option<ApiKey>> {
    if let Some(name) = config.key_env()
        && let Some(value) = environment(name).filter(|value| !value.trim().is_empty())
    {
        return Ok(Some(ApiKey {
            value: value.trim().to_owned(),
            source: KeySource::Environment(name.to_owned()),
        }));
    }
    let stored = store
        .get(&config.key_account())
        .with_context(|| match config.key_env() {
            Some(name) => format!("{name} is not set and the keychain cannot be read"),
            None => "api_key_env is not configured and the keychain cannot be read".to_owned(),
        })?;
    Ok(stored
        .filter(|value| !value.trim().is_empty())
        .map(|value| ApiKey {
            value,
            source: KeySource::Keychain,
        }))
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;
