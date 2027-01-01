use std::collections::HashMap;
use std::sync::Mutex;

use std::time::Duration;

use super::*;
use crate::provider::ProviderKind;

#[derive(Default)]
struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn location(&self) -> &'static str {
        "memory"
    }
}

#[test]
fn the_environment_wins_over_the_keychain() {
    let store = MemoryStore::default();
    store.set("deepseek", "sk-keychain").unwrap();

    let key = resolve_with(&Config::default(), &store, |name| {
        (name == "DEEPSEEK_API_KEY").then(|| " sk-env ".to_owned())
    })
    .unwrap()
    .unwrap();

    assert_eq!(key.value, "sk-env");
    assert_eq!(
        key.source,
        KeySource::Environment("DEEPSEEK_API_KEY".to_owned())
    );
}

#[test]
fn the_keychain_is_used_when_the_environment_is_empty() {
    let store = MemoryStore::default();
    store.set("deepseek", "sk-keychain").unwrap();

    let key = resolve_with(&Config::default(), &store, |_| Some("  ".to_owned()))
        .unwrap()
        .unwrap();

    assert_eq!(key.value, "sk-keychain");
    assert_eq!(key.source, KeySource::Keychain);
}

#[test]
fn compatible_providers_only_read_their_own_entry() {
    let store = MemoryStore::default();
    store.set("deepseek", "sk-deepseek").unwrap();
    let config = Config {
        provider: ProviderKind::OpenaiCompatible,
        base_url: Some("http://localhost:1234/v1".to_owned()),
        ..Config::default()
    };

    assert_eq!(resolve_with(&config, &store, |_| None).unwrap(), None);

    store
        .set("openai-compatible@localhost:1234", "sk-local")
        .unwrap();
    assert_eq!(
        resolve_with(&config, &store, |_| None)
            .unwrap()
            .unwrap()
            .value,
        "sk-local"
    );
}

struct NoKeychain;

impl SecretStore for NoKeychain {
    fn get(&self, _account: &str) -> Result<Option<String>> {
        anyhow::bail!("the system keychain is not available")
    }

    fn set(&self, _account: &str, _secret: &str) -> Result<()> {
        anyhow::bail!("the system keychain is not available")
    }

    fn location(&self) -> &'static str {
        "nowhere"
    }
}

#[test]
fn a_machine_without_a_keychain_is_told_which_variable_to_set() {
    let error = resolve_with(&Config::default(), &NoKeychain, |_| None).unwrap_err();
    assert!(error.to_string().contains("DEEPSEEK_API_KEY"), "{error:#}");

    let compatible = Config {
        provider: ProviderKind::OpenaiCompatible,
        ..Config::default()
    };
    let error = resolve_with(&compatible, &NoKeychain, |_| None).unwrap_err();
    assert!(error.to_string().contains("api_key_env"), "{error:#}");
}

#[test]
fn a_refused_keychain_saves_the_key_in_the_private_file_and_keeps_it_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plif").join("keys.toml");
    let first = FallbackStore::new(Box::new(NoKeychain), path.clone());
    first.set("deepseek", "sk-kept").unwrap();
    assert_eq!(first.location(), FILE_LABEL);
    drop(first);

    let second = FallbackStore::new(Box::new(NoKeychain), path);
    assert_eq!(second.get("deepseek").unwrap(), Some("sk-kept".to_owned()));
}

#[test]
fn a_working_keychain_is_preferred_and_drops_the_file_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plif").join("keys.toml");
    FileStore::new(path.clone())
        .set("deepseek", "sk-old")
        .unwrap();
    let store = FallbackStore::new(Box::new(MemoryStore::default()), path.clone());

    store.set("deepseek", "sk-new").unwrap();

    assert_eq!(store.get("deepseek").unwrap(), Some("sk-new".to_owned()));
    assert_eq!(FileStore::new(path).get("deepseek").unwrap(), None);
    assert_eq!(store.location(), "memory");
}

#[test]
fn a_key_saved_in_the_file_wins_over_an_older_one_in_the_keychain() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plif").join("keys.toml");
    let keychain = MemoryStore::default();
    keychain.set("deepseek", "sk-old").unwrap();
    FileStore::new(path.clone())
        .set("deepseek", "sk-new")
        .unwrap();
    let store = FallbackStore::new(Box::new(keychain), path);

    assert_eq!(store.get("deepseek").unwrap(), Some("sk-new".to_owned()));
}

#[test]
fn a_damaged_key_file_does_not_hide_the_keychain() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keys.toml");
    std::fs::write(&path, "not [ toml").unwrap();
    let keychain = MemoryStore::default();
    keychain.set("deepseek", "sk-safe").unwrap();
    let store = FallbackStore::new(Box::new(keychain), path);

    assert_eq!(store.get("deepseek").unwrap(), Some("sk-safe".to_owned()));
}

#[test]
fn a_keychain_that_refuses_reads_falls_back_to_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plif").join("keys.toml");
    FileStore::new(path.clone())
        .set("deepseek", "sk-file")
        .unwrap();
    let store = FallbackStore::new(Box::new(NoKeychain), path);

    assert_eq!(store.get("deepseek").unwrap(), Some("sk-file".to_owned()));
}

#[cfg(unix)]
#[test]
fn the_key_file_and_its_folder_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("plif");
    let path = folder.join("keys.toml");
    FileStore::new(path.clone())
        .set("deepseek", "sk-private")
        .unwrap();

    let file_mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    let folder_mode = std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777;
    assert_eq!(file_mode, 0o600);
    assert_eq!(folder_mode, 0o700);
}

#[test]
fn a_keychain_that_never_answers_gives_up_after_the_limit() {
    let started = std::time::Instant::now();
    let result: Result<()> = answer_within(Duration::from_millis(100), || {
        std::thread::sleep(Duration::from_secs(5));
        Ok(())
    });

    assert!(result.is_err());
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_key_found_in_the_file_is_reported_as_stored_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plif").join("keys.toml");
    FileStore::new(path.clone())
        .set("deepseek", "sk-file")
        .unwrap();
    let store = FallbackStore::new(Box::new(NoKeychain), path);

    store.get("deepseek").unwrap();

    assert_eq!(store.location(), FILE_LABEL);
}
