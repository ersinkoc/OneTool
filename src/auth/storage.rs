//! Keep refresh rotation a single atomic file replacement. A random key per
//! login fits even credential stores too small to hold the full OAuth grant.
use super::*;
use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Generate, Key},
};
use std::io::Read;

#[cfg(test)]
mod tests;

type Nonce = aes_gcm::Nonce<aes_gcm::aead::consts::U12>;

pub(super) struct Protection {
    id: String,
    cipher: Aes256Gcm,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sealed {
    keyring_v1: String,
    nonce: [u8; 12],
    ciphertext: String,
}

#[cfg(not(test))]
mod vault {
    use super::*;
    use std::sync::LazyLock;

    // Selected once per process; a store that failed to open is not retried.
    static STORE: LazyLock<keyring_core::Result<()>> = LazyLock::new(|| {
        #[cfg(target_os = "macos")]
        let store = apple_native_keyring_store::keychain::Store::new()?;
        #[cfg(windows)]
        let store = windows_native_keyring_store::Store::new()?;
        #[cfg(all(unix, not(target_os = "macos")))]
        let store = zbus_secret_service_keyring_store::Store::new()?;
        keyring_core::set_default_store(store);
        Ok(())
    });

    fn entry(id: &str) -> Result<keyring_core::Entry> {
        ensure!(STORE.is_ok(), "OS keychain unavailable");
        keyring_core::Entry::new("com.ersinkoc.onetool.oauth", id)
            .map_err(|_| anyhow::anyhow!("OS keychain unavailable"))
    }
    pub(super) fn put(id: &str, key: &[u8]) -> Result<()> {
        entry(id)?
            .set_secret(key)
            .map_err(|_| anyhow::anyhow!("cannot save account key"))
    }
    pub(super) fn get(id: &str) -> Result<Vec<u8>> {
        entry(id)?.get_secret().map_err(|_| {
            anyhow::anyhow!("cannot read account key; unlock the OS keychain and retry")
        })
    }
    pub(super) fn remove(id: &str) -> Result<()> {
        entry(id)?
            .delete_credential()
            .map_err(|_| anyhow::anyhow!("could not remove unused account key"))
    }
}

impl Protection {
    fn create() -> Result<Self> {
        let id = Uuid::new_v4().to_string();
        let key = Key::<Aes256Gcm>::generate();
        vault::put(&id, &key)?;
        // An unverified key protects nothing; never leave it behind in the keychain.
        let retained = vault::get(&id).and_then(|stored| {
            ensure!(
                stored.as_slice() == key.as_slice(),
                "account key not retained"
            );
            Ok(())
        });
        if let Err(error) = retained {
            let _ = vault::remove(&id);
            return Err(error);
        }
        Ok(Self {
            id,
            cipher: Aes256Gcm::new(&key),
        })
    }

    fn seal(&self, state: &State) -> Result<Sealed> {
        let nonce = Nonce::generate();
        let bytes = self
            .cipher
            .encrypt(&nonce, serde_json::to_vec(state)?.as_slice())
            .map_err(|_| anyhow::anyhow!("cannot encrypt account record"))?;
        Ok(Sealed {
            keyring_v1: self.id.clone(),
            nonce: nonce.into(),
            ciphertext: URL_SAFE_NO_PAD.encode(bytes),
        })
    }
}

pub(super) fn read(file: File) -> Result<(State, Option<Protection>)> {
    let invalid = || {
        anyhow::anyhow!(
            "invalid account record; back up session.json, move it aside and run onetool login"
        )
    };
    let record: serde_json::Value =
        serde_json::from_reader(file.take(1024 * 1024)).map_err(|_| invalid())?;
    if record.get("keyring_v1").is_none() {
        return Ok((serde_json::from_value(record).map_err(|_| invalid())?, None));
    }
    let sealed: Sealed = serde_json::from_value(record).map_err(|_| invalid())?;
    let id = Uuid::parse_str(&sealed.keyring_v1)
        .map_err(|_| invalid())?
        .to_string();
    let cipher = Aes256Gcm::new_from_slice(&vault::get(&id)?).map_err(|_| invalid())?;
    let bytes = URL_SAFE_NO_PAD
        .decode(sealed.ciphertext)
        .map_err(|_| invalid())?;
    let plain = cipher
        .decrypt(&sealed.nonce.into(), bytes.as_slice())
        .map_err(|_| invalid())?;
    Ok((
        serde_json::from_slice(&plain).map_err(|_| invalid())?,
        Some(Protection { id, cipher }),
    ))
}

impl Account {
    fn new_protection(&self) -> Option<Protection> {
        if self.state.grant.is_none() || self.protection.is_some() {
            return None;
        }
        match Protection::create() {
            Ok(key) => Some(key),
            Err(_) => {
                // A single invocation may reopen the account and save a refresh.
                static WARNED: std::sync::Once = std::sync::Once::new();
                WARNED.call_once(|| crate::progress::warn(format_args!(
                    "Warning: OS keychain unavailable; OAuth tokens stored in plaintext in session.json. Keep your account directory private."
                )));
                None
            }
        }
    }

    pub(super) fn migrate(&mut self) -> Result<()> {
        // A read must not rewrite a plaintext record if the vault is unavailable.
        if let Some(key) = self.new_protection() {
            self.commit(Some(key))?;
        }
        Ok(())
    }

    pub(super) fn save(&mut self) -> Result<()> {
        self.commit(self.new_protection())
    }

    fn commit(&mut self, fresh: Option<Protection>) -> Result<()> {
        if let Err(error) = self.persist(fresh.as_ref().or(self.protection.as_ref())) {
            // Only a newly allocated key is disposable. The previous record still exists.
            if let Some(key) = fresh {
                let _ = vault::remove(&key.id);
            }
            return Err(error);
        }
        if self.state.grant.is_none() {
            if let Some(old) = self.protection.take() {
                vault::remove(&old.id)?;
            }
        } else if fresh.is_some() {
            self.protection = fresh;
        }
        Ok(())
    }

    fn persist(&self, protection: Option<&Protection>) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        if let Some(key) = protection
            && self.state.grant.is_some()
        {
            serde_json::to_writer(&mut file, &key.seal(&self.state)?)?;
        } else {
            serde_json::to_writer(&mut file, &self.state)?;
        }
        ensure!(
            file.as_file().metadata()?.len() <= 1024 * 1024,
            "account record too large"
        );
        file.as_file().sync_all()?;
        file.persist(self.dir.join("session.json"))?;
        Ok(())
    }
}

// Unit tests and acceptance subprocesses must never touch a real keychain.
#[cfg(test)]
mod vault {
    use super::*;
    use std::sync::{LazyLock, Mutex};
    static KEYS: LazyLock<Mutex<HashMap<String, Vec<u8>>>> = LazyLock::new(Default::default);
    thread_local! {
        pub(super) static OFFLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        // Simulates a keychain that accepts a key but returns different bytes.
        pub(super) static CORRUPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        pub(super) static LAST_PUT: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    }
    pub(super) fn put(id: &str, key: &[u8]) -> Result<()> {
        ensure!(
            !OFFLINE.get() && std::env::var_os("ONETOOL_TEST_ACCOUNT").is_none(),
            "offline"
        );
        KEYS.lock().unwrap().insert(id.into(), key.into());
        LAST_PUT.set(Some(id.into()));
        Ok(())
    }
    pub(super) fn get(id: &str) -> Result<Vec<u8>> {
        let mut key = KEYS
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .context("missing test key")?;
        if CORRUPT.get() {
            key[0] ^= 1;
        }
        Ok(key)
    }
    pub(super) fn contains(id: &str) -> bool {
        KEYS.lock().unwrap().contains_key(id)
    }
    pub(super) fn remove(id: &str) -> Result<()> {
        KEYS.lock().unwrap().remove(id);
        Ok(())
    }
}

#[tokio::test]
async fn migrates_fallback_and_never_downgrades_a_sealed_record() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let login = Login::at(dir.path().into())?;
    let path = dir.path().join("session.json");
    let mut account = login.account().await?;
    account.state.client = Some("fixture".into());
    account.state.grant = Some(Grant {
        access: "a".repeat(8192),
        refresh: "fixture-refresh".into(),
        expires: now()? + 300,
        scope: SCOPES.into(),
    });
    vault::OFFLINE.set(true);
    account.save()?;
    vault::OFFLINE.set(false);
    drop(account);
    assert!(fs::read_to_string(&path)?.contains("fixture-refresh"));
    readiness(dir.path())?;
    assert!(fs::read_to_string(&path)?.contains("fixture-refresh"));
    drop(login.account().await?);
    let original = fs::read(&path)?;
    let mut record: Sealed = serde_json::from_slice(&original)?;
    assert!(!fs::read_to_string(&path)?.contains("fixture-refresh"));
    readiness(dir.path())?;
    record.nonce[0] ^= 1;
    fs::write(&path, serde_json::to_vec(&record)?)?;
    assert!(login.account().await.is_err());
    fs::write(&path, &original)?;
    vault::remove(&record.keyring_v1)?;
    assert!(login.account().await.is_err());
    assert!(fs::read(path)? == original);
    Ok(())
}

#[test]
fn removes_a_key_the_keychain_did_not_retain() {
    vault::CORRUPT.set(true);
    let created = Protection::create();
    vault::CORRUPT.set(false);
    assert!(created.is_err());
    let id = vault::LAST_PUT
        .take()
        .expect("key was stored before verification");
    assert!(!vault::contains(&id), "unverified key left in the keychain");
}
