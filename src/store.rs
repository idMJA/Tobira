//! On-device persistence for the vault, preferences and backup key material.
//!
//! The vault uses the same `v1:` + base64(IV || AES-256-GCM ciphertext) envelope as the Kotlin
//! app. Device keys are random 256-bit values stored in the platform credential store: Android
//! Keystore on Android, and the OS credential store on desktop (macOS Keychain, Windows
//! Credential Manager, Linux Secret Service). When no desktop credential store is available the
//! key stays beside the vault with 0600 permissions.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rune::dirs::AppDirs;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::backup::{self, BackupContent, BackupPrefs, RestoreMode};
use crate::core::drive::DriveAuth;
use crate::core::sync::SyncOutcome;
use crate::core::vault::{self, VaultData};

pub const LOCAL_BACKUP_NAME: &str = "tobira-backup.tobira";
pub const MAX_BACKUP_BYTES: u64 = 1024 * 1024;
const PREFIX: &str = "v1:";
const DRIVE_AUTH_PREFIX: &str = "da1:";
const WRAP_PREFIX: &str = "k1:";
const KEYSTORE_PREFIX: &str = "ks1:";
const CREDENTIAL_PREFIX: &str = "cred1:";
#[cfg(not(target_os = "android"))]
const CREDENTIAL_SERVICE: &str = "moe.mja.tobira";
const LOCK_FILE: &str = "lock.json";
const LOCK_VERSION: u32 = 1;
const LOCK_KDF: &str = "pbkdf2-sha256";
const LOCK_CHECK_PLAIN: &[u8] = b"tobira-app-lock";
pub const LOCK_PIN_MIN_LENGTH: usize = 4;
pub const LOCK_PIN_MAX_LENGTH: usize = 12;
pub const LOCK_PASSWORD_MIN_LENGTH: usize = 8;
pub const LOCK_SECRET_MAX_LENGTH: usize = 128;
const IV_BYTES: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LockMode {
    #[default]
    Pin,
    Password,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockSecretIssue {
    PinFormat,
    PasswordLength,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppLockInfo {
    pub mode: LockMode,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LockFile {
    version: u32,
    mode: LockMode,
    kdf: String,
    iterations: u32,
    salt: String,
    verifier: String,
    vault_key: String,
    backup_wrap: String,
}

pub fn validate_lock_secret(mode: LockMode, secret: &str) -> Result<(), LockSecretIssue> {
    let len = secret.chars().count();
    match mode {
        LockMode::Pin => {
            if (LOCK_PIN_MIN_LENGTH..=LOCK_PIN_MAX_LENGTH).contains(&len)
                && secret.chars().all(|c| c.is_ascii_digit())
            {
                Ok(())
            } else {
                Err(LockSecretIssue::PinFormat)
            }
        }
        LockMode::Password => {
            if (LOCK_PASSWORD_MIN_LENGTH..=LOCK_SECRET_MAX_LENGTH).contains(&len) {
                Ok(())
            } else {
                Err(LockSecretIssue::PasswordLength)
            }
        }
    }
}

fn lock_secret_error(issue: LockSecretIssue) -> String {
    match issue {
        LockSecretIssue::PinFormat => "PIN must be 4-12 digits".to_string(),
        LockSecretIssue::PasswordLength => "password must be 8-128 characters".to_string(),
    }
}

#[cfg(target_os = "android")]
fn key_alias(name: &str) -> Option<&'static str> {
    match name {
        "vault.key" => Some("tobira.vault.v2"),
        "backup.wrap" => Some("tobira.backup.wrap.v2"),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
    cached_keys: Arc<Mutex<HashMap<String, [u8; 32]>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default)]
    pub oled_black: bool,
    #[serde(default = "default_true")]
    pub push_enabled: bool,
}

fn default_lang() -> String {
    "en_US".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            lang: default_lang(),
            oled_black: false,
            push_enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupKeyState {
    None,
    Saved,
    Locked,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupMeta {
    #[serde(default)]
    pub drive_connected: bool,
    #[serde(default)]
    pub drive_email: Option<String>,
    #[serde(default)]
    pub salt: Option<String>,
    #[serde(default)]
    pub iterations: u32,
    #[serde(default)]
    pub key_check: Option<String>,
    #[serde(default)]
    pub wrapped_key: Option<String>,
    #[serde(default)]
    pub last_hash: Option<String>,
    #[serde(default)]
    pub last_remote_id: Option<String>,
    #[serde(default)]
    pub last_remote_mod: Option<String>,
    #[serde(default)]
    pub last_sync_at: i64,
    #[serde(default)]
    pub local_backup_at: i64,
    #[serde(default)]
    pub needs_upload: bool,
}

#[derive(Clone, Debug)]
pub struct BackupKey {
    pub raw: [u8; backup::KEY_BYTES],
    pub salt: Vec<u8>,
    pub iterations: u32,
}

#[derive(Clone, Debug)]
pub struct RestoreCandidate {
    pub content: BackupContent,
    pub created_at: i64,
    pub raw_key: [u8; backup::KEY_BYTES],
    pub salt: Vec<u8>,
    pub iterations: u32,
}

fn random_bytes(size: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; size];
    getrandom::getrandom(&mut buf).map_err(|e| format!("random: {e}"))?;
    Ok(buf)
}

fn cipher(key: &[u8]) -> Result<Aes256Gcm, String> {
    Aes256Gcm::new_from_slice(key).map_err(|_| "invalid key length".to_string())
}

fn seal_bytes(plain: &[u8], key: &[u8]) -> Result<String, String> {
    let iv = random_bytes(IV_BYTES)?;
    let ct = cipher(key)?
        .encrypt(Nonce::from_slice(&iv), plain)
        .map_err(|_| "encrypt failed".to_string())?;
    let mut out = iv;
    out.extend_from_slice(&ct);
    Ok(B64.encode(out))
}

fn open_bytes(encoded: &str, key: &[u8]) -> Option<Vec<u8>> {
    let raw = B64.decode(encoded).ok()?;
    if raw.len() <= IV_BYTES {
        return None;
    }
    let (iv, ct) = raw.split_at(IV_BYTES);
    cipher(key).ok()?.decrypt(Nonce::from_slice(iv), ct).ok()
}

#[cfg(unix)]
fn set_private(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let perms = fs::Permissions::from_mode(0o600);
    fs::set_permissions(path, perms).map_err(|e| format!("permissions {}: {e}", path.display()))
}

#[cfg(not(unix))]
fn set_private(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| "path has no parent".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    set_private(&tmp)?;
    fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn desktop_credentials() -> Option<rune::credentials::Credentials> {
    if cfg!(test) {
        return None;
    }
    let credentials = rune::credentials::Credentials::system();
    credentials.is_persistent().then_some(credentials)
}

#[cfg(not(target_os = "android"))]
fn check_credential_name(name: &str) -> Result<(), String> {
    if matches!(name, "vault.key" | "backup.wrap") {
        Ok(())
    } else {
        Err(format!("unknown device key: {name}"))
    }
}

#[cfg(not(target_os = "android"))]
fn store_credential_key(
    credentials: &rune::credentials::Credentials,
    name: &str,
    raw: &[u8],
) -> Result<(), String> {
    check_credential_name(name)?;
    if raw.len() != 32 {
        return Err(format!("invalid device key: {name}"));
    }
    credentials
        .write_account(CREDENTIAL_SERVICE, name, raw)
        .map_err(|e| format!("store device key {name}: {e}"))?;
    let stored = credentials
        .read_account(CREDENTIAL_SERVICE, name)
        .map_err(|e| format!("verify device key {name}: {e}"))?;
    match stored {
        Some(entry) if entry.secret() == raw => Ok(()),
        Some(_) => Err(format!("verify device key {name}: mismatch")),
        None => Err(format!("verify device key {name}: missing")),
    }
}

#[cfg(not(target_os = "android"))]
fn load_credential_key(
    credentials: &rune::credentials::Credentials,
    name: &str,
) -> Result<Vec<u8>, String> {
    check_credential_name(name)?;
    let entry = credentials
        .read_account(CREDENTIAL_SERVICE, name)
        .map_err(|e| format!("read device key {name}: {e}"))?
        .ok_or_else(|| format!("device key {name} is missing from the OS credential store"))?;
    if entry.secret().len() != 32 {
        return Err(format!("invalid device key: {name}"));
    }
    Ok(entry.secret().to_vec())
}

impl Store {
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Store {
            dir: dir.into(),
            cached_keys: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Uses `TOBIRA_DATA_DIR` when set (tests, portable runs), otherwise the platform data folder.
    pub fn from_env() -> Option<Self> {
        if let Some(dir) = std::env::var_os("TOBIRA_DATA_DIR").filter(|v| !v.is_empty()) {
            return Some(Store::at(PathBuf::from(dir)));
        }
        AppDirs::new("moe.mja.tobira").map(|dirs| Store::at(dirs.data().to_path_buf()))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn vault_path(&self) -> PathBuf {
        self.dir.join("vault.bin")
    }

    pub fn prefs_path(&self) -> PathBuf {
        self.dir.join("prefs.json")
    }

    pub fn backup_meta_path(&self) -> PathBuf {
        self.dir.join("backup.json")
    }

    pub fn local_backup_path(&self) -> PathBuf {
        self.dir.join(LOCAL_BACKUP_NAME)
    }

    pub fn drive_auth_path(&self) -> PathBuf {
        self.dir.join("drive.auth")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.dir.join(LOCK_FILE)
    }

    pub fn lock_enabled(&self) -> bool {
        self.lock_path().exists()
    }

    pub fn lock_info(&self) -> Option<AppLockInfo> {
        self.read_lock_file()
            .ok()
            .map(|file| AppLockInfo { mode: file.mode })
    }

    fn read_lock_file(&self) -> Result<LockFile, String> {
        let text = fs::read_to_string(self.lock_path())
            .map_err(|e| format!("read app lock: {e}"))?;
        let file: LockFile = serde_json::from_str(&text)
            .map_err(|_| "invalid app lock config".to_string())?;
        if file.version != LOCK_VERSION || file.kdf != LOCK_KDF {
            return Err("unsupported app lock config".to_string());
        }
        if !(backup::MIN_ITERATIONS..=backup::MAX_ITERATIONS).contains(&file.iterations) {
            return Err("invalid app lock iterations".to_string());
        }
        let salt = B64
            .decode(&file.salt)
            .map_err(|_| "invalid app lock salt".to_string())?;
        if salt.len() < 8 {
            return Err("invalid app lock salt".to_string());
        }
        Ok(file)
    }

    fn derive_lock_key(file: &LockFile, secret: &str) -> Result<[u8; 32], String> {
        let salt = B64
            .decode(&file.salt)
            .map_err(|_| "invalid app lock salt".to_string())?;
        Ok(backup::derive_key(secret, &salt, file.iterations))
    }

    fn open_lock_keys(
        file: &LockFile,
        secret: &str,
    ) -> Result<Option<([u8; 32], [u8; 32])>, String> {
        let derived = Self::derive_lock_key(file, secret)?;
        let Some(check) = open_bytes(&file.verifier, &derived) else {
            return Ok(None);
        };
        if check != LOCK_CHECK_PLAIN {
            return Err("invalid app lock verifier".to_string());
        }
        let vault_key = open_bytes(&file.vault_key, &derived)
            .ok_or_else(|| "cannot open vault key".to_string())?;
        let backup_key = open_bytes(&file.backup_wrap, &derived)
            .ok_or_else(|| "cannot open backup key".to_string())?;
        let vault_key: [u8; 32] = vault_key
            .try_into()
            .map_err(|_| "invalid vault key".to_string())?;
        let backup_key: [u8; 32] = backup_key
            .try_into()
            .map_err(|_| "invalid backup key".to_string())?;
        Ok(Some((vault_key, backup_key)))
    }

    fn build_lock_file(
        mode: LockMode,
        secret: &str,
        vault_key: &[u8; 32],
        backup_key: &[u8; 32],
    ) -> Result<String, String> {
        let salt = random_bytes(backup::SALT_BYTES)?;
        let iterations = backup::DEFAULT_ITERATIONS;
        let derived = backup::derive_key(secret, &salt, iterations);
        let file = LockFile {
            version: LOCK_VERSION,
            mode,
            kdf: LOCK_KDF.to_string(),
            iterations,
            salt: B64.encode(&salt),
            verifier: seal_bytes(LOCK_CHECK_PLAIN, &derived)?,
            vault_key: seal_bytes(vault_key, &derived)?,
            backup_wrap: seal_bytes(backup_key, &derived)?,
        };
        serde_json::to_string_pretty(&file).map_err(|e| e.to_string())
    }

    pub fn clear_cached_keys(&self) {
        if let Ok(mut keys) = self.cached_keys.lock() {
            keys.clear();
        }
    }

    fn lock_device_keys(&self) -> Result<([u8; 32], [u8; 32]), String> {
        let vault = self.device_key("vault.key")?;
        let backup = self.device_key("backup.wrap")?;
        let vault: [u8; 32] = vault
            .try_into()
            .map_err(|_| "invalid vault key".to_string())?;
        let backup: [u8; 32] = backup
            .try_into()
            .map_err(|_| "invalid backup key".to_string())?;
        Ok((vault, backup))
    }

    fn persist_device_key(&self, name: &str, raw: &[u8]) -> Result<(), String> {
        if raw.len() != 32 {
            return Err(format!("invalid device key: {name}"));
        }
        let path = self.dir.join(name);
        if let Some(wrapped) = self.wrap_device_key(name, raw) {
            write_atomic(&path, wrapped.as_bytes())
        } else {
            write_atomic(&path, raw)
        }
    }

    fn remove_device_key_storage(&self, name: &str) -> Result<(), String> {
        let path = self.dir.join(name);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("remove {}: {e}", path.display())),
        }
        #[cfg(not(target_os = "android"))]
        if let Some(credentials) = desktop_credentials() {
            credentials
                .delete_account(CREDENTIAL_SERVICE, name)
                .map_err(|e| format!("remove device key {name}: {e}"))?;
        }
        Ok(())
    }

    pub fn set_app_lock(&self, mode: LockMode, secret: &str) -> Result<(), String> {
        validate_lock_secret(mode, secret).map_err(lock_secret_error)?;
        if self.lock_enabled() {
            return Err("app lock already enabled".to_string());
        }
        let (vault_key, backup_key) = self.lock_device_keys()?;
        let text = Self::build_lock_file(mode, secret, &vault_key, &backup_key)?;
        write_atomic(&self.lock_path(), text.as_bytes())?;
        let removal = self
            .remove_device_key_storage("vault.key")
            .and_then(|_| self.remove_device_key_storage("backup.wrap"));
        if let Err(err) = removal {
            let _ = fs::remove_file(self.lock_path());
            let _ = self.persist_device_key("vault.key", &vault_key);
            let _ = self.persist_device_key("backup.wrap", &backup_key);
            return Err(err);
        }
        Ok(())
    }

    pub fn unlock_app_lock(&self, secret: &str) -> Result<bool, String> {
        let file = self.read_lock_file()?;
        let Some((vault_key, backup_key)) = Self::open_lock_keys(&file, secret)? else {
            return Ok(false);
        };
        self.cache_device_key("vault.key", &vault_key);
        self.cache_device_key("backup.wrap", &backup_key);
        Ok(true)
    }

    pub fn change_app_lock(
        &self,
        current: &str,
        mode: LockMode,
        next: &str,
    ) -> Result<bool, String> {
        validate_lock_secret(mode, next).map_err(lock_secret_error)?;
        let file = self.read_lock_file()?;
        let Some((vault_key, backup_key)) = Self::open_lock_keys(&file, current)? else {
            return Ok(false);
        };
        let text = Self::build_lock_file(mode, next, &vault_key, &backup_key)?;
        write_atomic(&self.lock_path(), text.as_bytes())?;
        self.cache_device_key("vault.key", &vault_key);
        self.cache_device_key("backup.wrap", &backup_key);
        Ok(true)
    }

    pub fn disable_app_lock(&self, current: &str) -> Result<bool, String> {
        let file = self.read_lock_file()?;
        let Some((vault_key, backup_key)) = Self::open_lock_keys(&file, current)? else {
            return Ok(false);
        };
        self.persist_device_key("vault.key", &vault_key)?;
        if let Err(err) = self.persist_device_key("backup.wrap", &backup_key) {
            let _ = self.remove_device_key_storage("vault.key");
            return Err(err);
        }
        if let Err(err) = fs::remove_file(self.lock_path()) {
            let _ = self.remove_device_key_storage("vault.key");
            let _ = self.remove_device_key_storage("backup.wrap");
            return Err(format!("remove app lock: {err}"));
        }
        self.cache_device_key("vault.key", &vault_key);
        self.cache_device_key("backup.wrap", &backup_key);
        Ok(true)
    }

    fn cached_device_key(&self, name: &str) -> Option<[u8; 32]> {
        self.cached_keys
            .lock()
            .ok()
            .and_then(|keys| keys.get(name).copied())
    }

    fn cache_device_key(&self, name: &str, raw: &[u8]) {
        if let Ok(key) = <[u8; 32]>::try_from(raw)
            && let Ok(mut keys) = self.cached_keys.lock()
        {
            keys.insert(name.to_string(), key);
        }
    }

    #[cfg(target_os = "android")]
    fn wrap_device_key(&self, name: &str, raw: &[u8]) -> Option<String> {
        let alias = key_alias(name)?;
        let plain = B64.encode(raw);
        let blob = crate::android_host::keystore_wrap(alias, &plain)?;
        Some(format!("{KEYSTORE_PREFIX}{blob}"))
    }

    #[cfg(target_os = "android")]
    fn unwrap_device_key(&self, name: &str, blob: &str) -> Result<Vec<u8>, String> {
        let alias = key_alias(name).ok_or_else(|| format!("unknown device key: {name}"))?;
        let plain = crate::android_host::keystore_unwrap(alias, blob)
            .ok_or_else(|| format!("cannot unwrap device key: {name}"))?;
        let raw = B64
            .decode(plain)
            .map_err(|_| format!("invalid device key: {name}"))?;
        if raw.len() != 32 {
            return Err(format!("invalid device key: {name}"));
        }
        Ok(raw)
    }

    #[cfg(not(target_os = "android"))]
    fn wrap_device_key(&self, name: &str, raw: &[u8]) -> Option<String> {
        let credentials = desktop_credentials()?;
        store_credential_key(&credentials, name, raw).ok()?;
        Some(CREDENTIAL_PREFIX.to_string())
    }

    #[cfg(not(target_os = "android"))]
    fn unwrap_device_key(&self, name: &str, _blob: &str) -> Result<Vec<u8>, String> {
        let credentials = desktop_credentials()
            .ok_or_else(|| "OS credential store is unavailable".to_string())?;
        load_credential_key(&credentials, name)
    }

    fn device_key(&self, name: &str) -> Result<Vec<u8>, String> {
        if let Some(cached) = self.cached_device_key(name) {
            return Ok(cached.to_vec());
        }
        if self.lock_enabled() {
            return Err("app is locked".to_string());
        }
        let path = self.dir.join(name);
        if let Ok(bytes) = fs::read(&path) {
            if bytes.len() == 32 {
                if let Some(wrapped) = self.wrap_device_key(name, &bytes) {
                    write_atomic(&path, wrapped.as_bytes())?;
                }
                self.cache_device_key(name, &bytes);
                return Ok(bytes);
            }
            let text = std::str::from_utf8(&bytes)
                .map_err(|_| format!("invalid key file: {}", path.display()))?
                .trim();
            let wrapped = text
                .strip_prefix(KEYSTORE_PREFIX)
                .or_else(|| text.strip_prefix(CREDENTIAL_PREFIX));
            if let Some(blob) = wrapped {
                if let Some(cached) = self.cached_device_key(name) {
                    return Ok(cached.to_vec());
                }
                let raw = self.unwrap_device_key(name, blob)?;
                self.cache_device_key(name, &raw);
                return Ok(raw);
            }
            return Err(format!("unknown device key format: {name}"));
        }
        let key = random_bytes(32)?;
        if let Some(wrapped) = self.wrap_device_key(name, &key) {
            write_atomic(&path, wrapped.as_bytes())?;
        } else {
            write_atomic(&path, &key)?;
        }
        self.cache_device_key(name, &key);
        Ok(key)
    }

    fn migrate_legacy_vault(&self) -> Option<VaultData> {
        let plain = crate::android_host::legacy_vault()?;
        let vault = vault::decode(&plain).ok()?;
        self.save_vault(&vault).ok()?;
        Some(vault)
    }

    pub fn load_vault(&self) -> Result<VaultData, String> {
        let path = self.vault_path();
        if !path.exists() {
            if let Some(vault) = self.migrate_legacy_vault() {
                return Ok(vault);
            }
            return Ok(VaultData::default());
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("read vault: {e}"))?;
        let key = self.device_key("vault.key")?;
        let payload = text.trim();
        let encoded = payload
            .strip_prefix(PREFIX)
            .ok_or_else(|| "unknown vault format".to_string())?;
        let plain = open_bytes(encoded, &key).ok_or_else(|| "cannot decrypt vault".to_string())?;
        let plain = String::from_utf8(plain).map_err(|_| "vault is not UTF-8".to_string())?;
        vault::decode(&plain)
    }

    pub fn save_vault(&self, vault: &VaultData) -> Result<(), String> {
        let key = self.device_key("vault.key")?;
        let plain = vault::encode(vault);
        let sealed = seal_bytes(plain.as_bytes(), &key)?;
        write_atomic(&self.vault_path(), format!("{PREFIX}{sealed}").as_bytes())
    }

    pub fn load_prefs(&self) -> Prefs {
        if let Ok(text) = fs::read_to_string(self.prefs_path())
            && let Ok(prefs) = serde_json::from_str(&text)
        {
            return prefs;
        }
        let mut prefs = Prefs::default();
        if let Some(raw) = crate::android_host::legacy_prefs()
            && let Ok(value) = serde_json::from_str::<Value>(&raw)
        {
            if let Some(lang) = value.get("lang").and_then(Value::as_str)
                && !lang.trim().is_empty()
            {
                prefs.lang = lang.to_string();
            }
            if let Some(oled) = value.get("oled_black").and_then(Value::as_bool) {
                prefs.oled_black = oled;
            }
            let _ = self.save_prefs(&prefs);
        }
        prefs
    }

    pub fn save_prefs(&self, prefs: &Prefs) -> Result<(), String> {
        let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
        write_atomic(&self.prefs_path(), text.as_bytes())
    }

    fn migrate_legacy_backup_meta(&self, meta: &mut BackupMeta) -> bool {
        let Some(raw) = crate::android_host::legacy_backup_info() else {
            return false;
        };
        let Ok(value) = serde_json::from_str::<Value>(&raw) else {
            return false;
        };
        let Some(salt) = value
            .get("salt")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
        else {
            return false;
        };
        let iterations = value
            .get("iterations")
            .and_then(Value::as_u64)
            .map(|v| v as u32)
            .filter(|v| (backup::MIN_ITERATIONS..=backup::MAX_ITERATIONS).contains(v))
            .unwrap_or(backup::DEFAULT_ITERATIONS);
        meta.salt = Some(salt.to_string());
        meta.iterations = iterations;
        meta.key_check = value
            .get("key_check")
            .and_then(Value::as_str)
            .map(str::to_string);
        meta.local_backup_at = value
            .get("local_backup_at")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if let Some(encoded) = value.get("raw_key").and_then(Value::as_str)
            && let Ok(raw) = B64.decode(encoded)
            && let Ok(raw) = <[u8; backup::KEY_BYTES]>::try_from(raw)
        {
            if let Ok(wrapped) = self.wrap_key(&raw) {
                meta.wrapped_key = Some(wrapped);
            }
            if meta.key_check.is_none()
                && let Ok(salt_bytes) = B64.decode(salt)
            {
                meta.key_check = Some(backup::make_key_check(&raw, &salt_bytes, iterations));
            }
        }
        true
    }

    pub fn load_backup_meta(&self) -> BackupMeta {
        let path = self.backup_meta_path();
        if let Ok(text) = fs::read_to_string(&path)
            && let Ok(meta) = serde_json::from_str(&text)
        {
            return meta;
        }
        if path.exists() {
            return BackupMeta::default();
        }
        let mut meta = BackupMeta::default();
        if self.migrate_legacy_backup_meta(&mut meta) {
            let _ = self.save_backup_meta(&meta);
        }
        meta
    }

    pub fn save_backup_meta(&self, meta: &BackupMeta) -> Result<(), String> {
        let text = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
        write_atomic(&self.backup_meta_path(), text.as_bytes())
    }

    pub fn load_drive_auth(&self) -> Option<DriveAuth> {
        let text = fs::read_to_string(self.drive_auth_path()).ok()?;
        let trimmed = text.trim();
        if let Some(encoded) = trimmed.strip_prefix(DRIVE_AUTH_PREFIX) {
            let key = self.device_key("vault.key").ok()?;
            let plain = open_bytes(encoded, &key)?;
            return serde_json::from_slice(&plain).ok();
        }
        let auth: DriveAuth = serde_json::from_str(trimmed).ok()?;
        let _ = self.save_drive_auth(&auth);
        Some(auth)
    }

    pub fn save_drive_auth(&self, auth: &DriveAuth) -> Result<(), String> {
        let key = self.device_key("vault.key")?;
        let text = serde_json::to_string_pretty(auth).map_err(|e| e.to_string())?;
        let sealed = seal_bytes(text.as_bytes(), &key)?;
        write_atomic(
            &self.drive_auth_path(),
            format!("{DRIVE_AUTH_PREFIX}{sealed}").as_bytes(),
        )
    }

    pub fn clear_drive_auth(&self) {
        let _ = fs::remove_file(self.drive_auth_path());
    }

    /// Marks Drive connected. The first connection forgets sync markers so the cloud is checked.
    pub fn connect_drive(&self, meta: &mut BackupMeta, email: Option<String>) -> Result<(), String> {
        let was_connected = meta.drive_connected;
        meta.drive_connected = true;
        if let Some(email) = email.filter(|e| !e.trim().is_empty()) {
            meta.drive_email = Some(email);
        }
        if !was_connected {
            meta.last_hash = None;
            meta.last_remote_id = None;
            meta.last_remote_mod = None;
            meta.needs_upload = false;
        }
        self.save_backup_meta(meta)
    }

    pub fn disconnect_drive(&self, meta: &mut BackupMeta) -> Result<(), String> {
        meta.drive_connected = false;
        meta.drive_email = None;
        meta.last_hash = None;
        meta.last_remote_id = None;
        meta.last_remote_mod = None;
        meta.needs_upload = false;
        meta.last_sync_at = 0;
        self.clear_drive_auth();
        self.save_backup_meta(meta)
    }

    pub fn request_replace_cloud(&self, meta: &mut BackupMeta) -> Result<(), String> {
        meta.needs_upload = true;
        meta.last_remote_mod = None;
        self.save_backup_meta(meta)
    }

    pub fn record_sync(
        &self,
        meta: &mut BackupMeta,
        outcome: &SyncOutcome,
        now_ms: i64,
    ) -> Result<(), String> {
        meta.last_hash = Some(outcome.hash.clone());
        meta.last_remote_id = Some(outcome.file.id.clone());
        meta.last_remote_mod = Some(outcome.file.modified_time.clone().unwrap_or_default());
        meta.last_sync_at = now_ms;
        if outcome.clear_needs_upload {
            meta.needs_upload = false;
        }
        self.save_backup_meta(meta)
    }

    fn wrap_key(&self, raw: &[u8]) -> Result<String, String> {
        let key = self.device_key("backup.wrap")?;
        let sealed = seal_bytes(raw, &key)?;
        Ok(format!("{WRAP_PREFIX}{sealed}"))
    }

    fn unwrap_key(&self, wrapped: &str) -> Option<Vec<u8>> {
        let encoded = wrapped.strip_prefix(WRAP_PREFIX)?;
        let key = self.device_key("backup.wrap").ok()?;
        open_bytes(encoded, &key)
    }

    pub fn backup_key_state(&self, meta: &BackupMeta) -> BackupKeyState {
        if meta.salt.as_deref().unwrap_or("").is_empty() {
            return BackupKeyState::None;
        }
        if meta
            .wrapped_key
            .as_deref()
            .and_then(|w| self.unwrap_key(w))
            .is_some_and(|raw| raw.len() == backup::KEY_BYTES)
        {
            BackupKeyState::Saved
        } else {
            BackupKeyState::Locked
        }
    }

    pub fn saved_backup_key(&self, meta: &BackupMeta) -> Option<BackupKey> {
        let wrapped = meta.wrapped_key.as_deref()?;
        let salt_b64 = meta.salt.as_deref()?;
        let raw = self.unwrap_key(wrapped)?;
        let raw: [u8; backup::KEY_BYTES] = raw.try_into().ok()?;
        let salt = B64.decode(salt_b64).ok()?;
        let iterations = if meta.iterations == 0 {
            backup::DEFAULT_ITERATIONS
        } else {
            meta.iterations
        };
        Some(BackupKey {
            raw,
            salt,
            iterations,
        })
    }

    fn store_key_material(
        &self,
        meta: &mut BackupMeta,
        raw: &[u8; backup::KEY_BYTES],
        salt: &[u8],
        iterations: u32,
    ) -> Result<(), String> {
        let wrapped = self.wrap_key(raw)?;
        let check = backup::make_key_check(raw, salt, iterations);
        meta.salt = Some(B64.encode(salt));
        meta.iterations = iterations;
        meta.key_check = Some(check);
        meta.wrapped_key = Some(wrapped);
        self.save_backup_meta(meta)
    }

    fn clear_key_material(&self, meta: &mut BackupMeta) -> Result<(), String> {
        meta.wrapped_key = None;
        if !self.lock_enabled() {
            let _ = fs::remove_file(self.dir.join("backup.wrap"));
            if let Ok(mut keys) = self.cached_keys.lock() {
                keys.remove("backup.wrap");
            }
        }
        self.save_backup_meta(meta)
    }

    /// Creates a brand new backup password. Existing backups with another password cannot be read.
    pub fn create_backup_password(
        &self,
        meta: &mut BackupMeta,
        password: &str,
        replace_cloud: bool,
    ) -> Result<(), String> {
        if password.chars().count() < backup::PASSWORD_MIN_LENGTH {
            return Err("password too short".into());
        }
        let salt = random_bytes(backup::SALT_BYTES)?;
        let raw = backup::derive_key(password, &salt, backup::DEFAULT_ITERATIONS);
        self.store_key_material(meta, &raw, &salt, backup::DEFAULT_ITERATIONS)?;
        if replace_cloud {
            meta.needs_upload = true;
            meta.last_remote_mod = None;
        }
        self.save_backup_meta(meta)
    }

    pub fn change_backup_password(
        &self,
        meta: &mut BackupMeta,
        current: &str,
        next: &str,
    ) -> Result<bool, String> {
        let Some(check) = meta.key_check.as_deref() else {
            return Ok(false);
        };
        if backup::verify_key_check(current, check).is_none() {
            return Ok(false);
        }
        if next.chars().count() < backup::PASSWORD_MIN_LENGTH {
            return Err("password too short".into());
        }
        let salt = random_bytes(backup::SALT_BYTES)?;
        let raw = backup::derive_key(next, &salt, backup::DEFAULT_ITERATIONS);
        self.store_key_material(meta, &raw, &salt, backup::DEFAULT_ITERATIONS)?;
        meta.needs_upload = true;
        meta.last_remote_mod = None;
        self.save_backup_meta(meta)?;
        Ok(true)
    }

    pub fn unlock_backup_password(
        &self,
        meta: &mut BackupMeta,
        password: &str,
    ) -> Result<bool, String> {
        let Some(check) = meta.key_check.as_deref() else {
            return Ok(false);
        };
        let Some(opened) = backup::verify_key_check(password, check) else {
            return Ok(false);
        };
        let raw: [u8; backup::KEY_BYTES] = opened
            .raw_key
            .as_slice()
            .try_into()
            .map_err(|_| "invalid backup key".to_string())?;
        self.store_key_material(meta, &raw, &opened.salt, opened.iterations)?;
        Ok(true)
    }

    pub fn forget_backup_password(&self, meta: &mut BackupMeta) -> Result<(), String> {
        self.clear_key_material(meta)
    }

    pub fn backup_content(&self, vault: &VaultData, prefs: &Prefs) -> BackupContent {
        backup::content(
            vault,
            BackupPrefs {
                lang: Some(prefs.lang.clone()),
                oled_black: Some(prefs.oled_black),
            },
        )
    }

    /// Seals the current vault into the `TOBIRA-BACKUP1` local-backup envelope without writing it.
    pub fn seal_local_backup(
        &self,
        meta: &BackupMeta,
        vault: &VaultData,
        prefs: &Prefs,
        now_ms: i64,
    ) -> Result<String, String> {
        let key = self
            .saved_backup_key(meta)
            .ok_or_else(|| "no saved backup key".to_string())?;
        let content = self.backup_content(vault, prefs);
        let plain = backup::encode(&content, now_ms);
        Ok(backup::seal_with_key(
            plain.as_bytes(),
            &key.raw,
            &key.salt,
            key.iterations,
        ))
    }

    /// Records a successful local backup at `now_ms` in the persisted backup metadata.
    pub fn record_local_backup(&self, meta: &mut BackupMeta, now_ms: i64) -> Result<(), String> {
        meta.local_backup_at = now_ms;
        self.save_backup_meta(meta)
    }

    pub fn write_local_backup(
        &self,
        meta: &mut BackupMeta,
        vault: &VaultData,
        prefs: &Prefs,
        now_ms: i64,
    ) -> Result<PathBuf, String> {
        let text = self.seal_local_backup(meta, vault, prefs, now_ms)?;
        let path = self.local_backup_path();
        write_atomic(&path, text.as_bytes())?;
        meta.local_backup_at = now_ms;
        self.save_backup_meta(meta)?;
        Ok(path)
    }

    pub fn read_local_backup(&self) -> Result<String, String> {
        let path = self.local_backup_path();
        let size = fs::metadata(&path)
            .map_err(|e| format!("read local backup: {e}"))?
            .len();
        if size > MAX_BACKUP_BYTES {
            return Err("backup file too large".into());
        }
        fs::read_to_string(&path).map_err(|e| format!("read local backup: {e}"))
    }

    pub fn unlock_backup_text(&self, text: &str, password: &str) -> Option<RestoreCandidate> {
        let opened = backup::open_with_password(text, password)?;
        let plain = String::from_utf8(opened.plain.clone()).ok()?;
        let decoded = backup::decode(&plain)?;
        let raw_key: [u8; backup::KEY_BYTES] = opened.raw_key.as_slice().try_into().ok()?;
        Some(RestoreCandidate {
            content: decoded.content,
            created_at: decoded.created_at,
            raw_key,
            salt: opened.salt,
            iterations: opened.iterations,
        })
    }

    fn restored_state(
        &self,
        candidate: &RestoreCandidate,
        local_vault: &VaultData,
        local_prefs: &Prefs,
        mode: RestoreMode,
    ) -> (VaultData, Prefs, BackupContent) {
        let local = self.backup_content(local_vault, local_prefs);
        let next = match mode {
            RestoreMode::Merge => backup::merge(&local, &candidate.content),
            RestoreMode::Replace => backup::replace(&candidate.content),
        };
        let mut prefs = match mode {
            RestoreMode::Merge => local_prefs.clone(),
            RestoreMode::Replace => Prefs {
                lang: candidate
                    .content
                    .prefs
                    .lang
                    .clone()
                    .unwrap_or_else(|| local_prefs.lang.clone()),
                oled_black: candidate
                    .content
                    .prefs
                    .oled_black
                    .unwrap_or(local_prefs.oled_black),
                push_enabled: candidate.content.vault.push_enabled,
            },
        };
        let mut vault = next.vault;
        vault.fcm = local_vault.fcm.clone();
        vault.persistent_ids = local_vault.persistent_ids.clone();
        if matches!(mode, RestoreMode::Replace) {
            vault.push_enabled = prefs.push_enabled;
        }
        prefs.push_enabled = vault.push_enabled;
        let content = self.backup_content(&vault, &prefs);
        (vault, prefs, content)
    }

    /// Applies a restore, saves the restored key material and marks Drive sync as needing upload.
    pub fn apply_restore(
        &self,
        meta: &mut BackupMeta,
        candidate: &RestoreCandidate,
        local_vault: &VaultData,
        local_prefs: &Prefs,
        mode: RestoreMode,
    ) -> Result<(VaultData, Prefs), String> {
        let (vault, prefs, _) = self.restored_state(candidate, local_vault, local_prefs, mode);
        self.store_key_material(meta, &candidate.raw_key, &candidate.salt, candidate.iterations)?;
        meta.last_remote_mod = None;
        if meta.drive_connected {
            meta.needs_upload = true;
        }
        self.save_backup_meta(meta)?;
        self.save_vault(&vault)?;
        self.save_prefs(&prefs)?;
        Ok((vault, prefs))
    }

    /// Applies a backup downloaded from Google Drive and records the synced file markers.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_drive_restore(
        &self,
        meta: &mut BackupMeta,
        candidate: &RestoreCandidate,
        local_vault: &VaultData,
        local_prefs: &Prefs,
        file: &crate::core::drive::DriveFile,
        email: Option<&str>,
        mode: RestoreMode,
        now_ms: i64,
    ) -> Result<(VaultData, Prefs), String> {
        let (vault, prefs, content) = self.restored_state(candidate, local_vault, local_prefs, mode);
        self.store_key_material(meta, &candidate.raw_key, &candidate.salt, candidate.iterations)?;
        meta.drive_connected = true;
        meta.needs_upload = false;
        meta.last_hash = Some(backup::content_hash(&content));
        meta.last_remote_id = Some(file.id.clone());
        meta.last_remote_mod = Some(file.modified_time.clone().unwrap_or_default());
        meta.last_sync_at = now_ms;
        if let Some(email) = email.filter(|e| !e.trim().is_empty()) {
            meta.drive_email = Some(email.to_string());
        }
        self.save_backup_meta(meta)?;
        self.save_vault(&vault)?;
        self.save_prefs(&prefs)?;
        Ok((vault, prefs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::vault::Account;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tobira-store-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn desktop_credential_store_keeps_device_keys_separate() {
        let credentials = rune::credentials::Credentials::memory();
        let vault_key = [7u8; 32];
        let backup_key = [9u8; 32];
        store_credential_key(&credentials, "vault.key", &vault_key).unwrap();
        store_credential_key(&credentials, "backup.wrap", &backup_key).unwrap();
        assert_eq!(load_credential_key(&credentials, "vault.key").unwrap(), vault_key);
        assert_eq!(load_credential_key(&credentials, "backup.wrap").unwrap(), backup_key);
        assert!(store_credential_key(&credentials, "other", &vault_key).is_err());
        assert!(store_credential_key(&credentials, "vault.key", &[1u8; 16]).is_err());
        assert!(load_credential_key(&credentials, "missing").is_err());
    }

    #[test]
    fn app_lock_round_trip_hides_and_restores_device_keys() {
        let dir = temp("app-lock");
        let store = Store::at(&dir);
        let mut vault = VaultData::default();
        vault
            .accounts
            .push(Account::new("id", "Main", "JBSWY3DPEHPK3PXP"));
        store.save_vault(&vault).unwrap();
        let mut meta = BackupMeta::default();
        store.create_backup_password(&mut meta, "password123", false).unwrap();
        let vault_key = fs::read(dir.join("vault.key")).unwrap();
        let backup_key = fs::read(dir.join("backup.wrap")).unwrap();
        assert_eq!(vault_key.len(), 32);
        assert_eq!(backup_key.len(), 32);
        assert!(!store.lock_enabled());

        store.set_app_lock(LockMode::Pin, "1234").unwrap();
        assert!(store.lock_enabled());
        assert_eq!(store.lock_info().unwrap().mode, LockMode::Pin);
        assert!(!dir.join("vault.key").exists());
        assert!(!dir.join("backup.wrap").exists());
        let lock_text = fs::read_to_string(store.lock_path()).unwrap();
        assert!(!lock_text.contains("1234"));
        assert!(!lock_text.contains("vault.bin"));

        store.clear_cached_keys();
        assert!(store.load_vault().is_err());
        assert!(!store.unlock_app_lock("0000").unwrap());
        assert!(store.load_vault().is_err());
        assert!(store.unlock_app_lock("1234").unwrap());
        assert_eq!(store.load_vault().unwrap(), vault);
        assert_eq!(store.backup_key_state(&meta), BackupKeyState::Saved);

        store.clear_cached_keys();
        assert!(!store
            .change_app_lock("0000", LockMode::Password, "new password")
            .unwrap());
        assert!(store
            .change_app_lock("1234", LockMode::Password, "new password")
            .unwrap());
        assert_eq!(store.lock_info().unwrap().mode, LockMode::Password);
        store.clear_cached_keys();
        assert!(!store.unlock_app_lock("1234").unwrap());
        assert!(store.unlock_app_lock("new password").unwrap());
        assert_eq!(store.load_vault().unwrap(), vault);

        store.clear_cached_keys();
        assert!(!store.disable_app_lock("wrong password").unwrap());
        assert!(store.disable_app_lock("new password").unwrap());
        assert!(!store.lock_enabled());
        assert_eq!(fs::read(dir.join("vault.key")).unwrap(), vault_key);
        assert_eq!(fs::read(dir.join("backup.wrap")).unwrap(), backup_key);
        store.clear_cached_keys();
        assert_eq!(store.load_vault().unwrap(), vault);

        assert!(store.set_app_lock(LockMode::Pin, "123").is_err());
        assert!(store.set_app_lock(LockMode::Pin, "1234567890123").is_err());
        assert!(store.set_app_lock(LockMode::Pin, "12ab").is_err());
        assert!(store.set_app_lock(LockMode::Password, "short").is_err());
        assert!(validate_lock_secret(LockMode::Pin, "0000").is_ok());
        assert!(validate_lock_secret(LockMode::Password, "12345678").is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vault_round_trip_uses_v1_envelope_and_private_permissions() {
        let dir = temp("vault");
        let store = Store::at(&dir);
        let mut vault = VaultData::default();
        vault
            .accounts
            .push(Account::new("id", "Main", "JBSWY3DPEHPK3PXP"));
        store.save_vault(&vault).unwrap();
        let text = fs::read_to_string(store.vault_path()).unwrap();
        assert!(text.starts_with("v1:"));
        assert!(!text.contains("JBSWY3DPEHPK3PXP"));
        assert_eq!(store.load_vault().unwrap(), vault);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(store.vault_path()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_password_and_local_backup_round_trip() {
        let dir = temp("backup");
        let store = Store::at(&dir);
        let mut meta = BackupMeta::default();
        let mut vault = VaultData::default();
        vault
            .accounts
            .push(Account::new("id", "Main", "JBSWY3DPEHPK3PXP"));
        let mut prefs = Prefs::default();
        prefs.oled_black = true;
        prefs.lang = "id_ID".into();
        assert_eq!(store.backup_key_state(&meta), BackupKeyState::None);
        assert!(store
            .create_backup_password(&mut meta, "password123", false)
            .is_ok());
        assert_eq!(store.backup_key_state(&meta), BackupKeyState::Saved);
        let path = store
            .write_local_backup(&mut meta, &vault, &prefs, 1_700_000_000_000)
            .unwrap();
        assert_eq!(path.file_name().unwrap(), LOCAL_BACKUP_NAME);
        let text = store.read_local_backup().unwrap();
        assert!(text.contains("TOBIRA-BACKUP1"));
        assert!(!text.contains("JBSWY3DPEHPK3PXP"));
        assert!(store.unlock_backup_text(&text, "wrong-password").is_none());
        let candidate = store.unlock_backup_text(&text, "password123").unwrap();
        assert_eq!(candidate.content.vault.accounts[0].label, "Main");
        assert_eq!(candidate.content.prefs.oled_black, Some(true));

        // Local backup can be opened with its password even after the saved key is forgotten.
        store.forget_backup_password(&mut meta).unwrap();
        assert_eq!(store.backup_key_state(&meta), BackupKeyState::Locked);
        assert!(store.unlock_backup_password(&mut meta, "wrong").unwrap() == false);
        assert!(store.unlock_backup_password(&mut meta, "password123").unwrap());
        assert_eq!(store.backup_key_state(&meta), BackupKeyState::Saved);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_merge_and_replace_round_trip() {
        let dir = temp("restore");
        let store = Store::at(&dir);
        let mut meta = BackupMeta::default();
        store.create_backup_password(&mut meta, "password123", false).unwrap();
        let mut vault = VaultData::default();
        vault
            .accounts
            .push(Account::new("a1", "Backup", "JBSWY3DPEHPK3PXP"));
        let prefs = Prefs::default();
        let path = store.write_local_backup(&mut meta, &vault, &prefs, 10).unwrap();
        let text = fs::read_to_string(path).unwrap();
        let candidate = store.unlock_backup_text(&text, "password123").unwrap();

        let mut local = VaultData::default();
        local
            .accounts
            .push(Account::new("a2", "Local", "KRSXG5CTMVRXEZLU"));
        let (merged, _) = store
            .apply_restore(&mut meta, &candidate, &local, &prefs, RestoreMode::Merge)
            .unwrap();
        assert_eq!(merged.accounts.len(), 2);
        assert!(merged.fcm.is_none());

        let (replaced, _) = store
            .apply_restore(&mut meta, &candidate, &local, &prefs, RestoreMode::Replace)
            .unwrap();
        assert_eq!(replaced.accounts, vault.accounts);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn drive_auth_round_trip_is_private_and_clearable() {
        let dir = temp("drive-auth");
        let store = Store::at(&dir);
        assert!(store.load_drive_auth().is_none());
        let auth = DriveAuth {
            refresh_token: "rt".into(),
            access_token: Some("at".into()),
            expires_at_ms: 1234,
            email: Some("user@example.com".into()),
        };
        store.save_drive_auth(&auth).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(store.drive_auth_path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let sealed = fs::read_to_string(store.drive_auth_path()).unwrap();
        assert!(sealed.starts_with(DRIVE_AUTH_PREFIX));
        assert!(!sealed.contains("refresh_token"));
        assert!(!sealed.contains("user@example.com"));
        assert_eq!(store.load_drive_auth().unwrap(), auth);

        let legacy = serde_json::to_string_pretty(&auth).unwrap();
        write_atomic(&store.drive_auth_path(), legacy.as_bytes()).unwrap();
        assert_eq!(store.load_drive_auth().unwrap(), auth);
        let migrated = fs::read_to_string(store.drive_auth_path()).unwrap();
        assert!(migrated.starts_with(DRIVE_AUTH_PREFIX));
        assert!(!migrated.contains("refresh_token"));

        store.clear_drive_auth();
        assert!(store.load_drive_auth().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn connect_disconnect_replace_and_record_sync_update_meta() {
        let dir = temp("drive-meta");
        let store = Store::at(&dir);
        let mut meta = BackupMeta::default();
        meta.last_hash = Some("stale".into());
        meta.needs_upload = true;
        store.connect_drive(&mut meta, Some("a@example.com".into())).unwrap();
        assert!(meta.drive_connected);
        assert_eq!(meta.drive_email.as_deref(), Some("a@example.com"));
        // First connection resets old sync markers.
        assert!(meta.last_hash.is_none());
        assert!(!meta.needs_upload);
        assert_eq!(store.load_backup_meta().drive_email.as_deref(), Some("a@example.com"));

        store.request_replace_cloud(&mut meta).unwrap();
        assert!(meta.needs_upload);
        assert!(meta.last_remote_mod.is_none());

        let file = crate::core::drive::DriveFile {
            id: "f1".into(),
            name: "tobira-backup.tobira".into(),
            modified_time: Some("t1".into()),
        };
        let outcome = SyncOutcome {
            pulled: false,
            uploaded: true,
            content: None,
            file: file.clone(),
            hash: "h1".into(),
            clear_needs_upload: true,
        };
        store.record_sync(&mut meta, &outcome, 5000).unwrap();
        assert!(!meta.needs_upload);
        assert_eq!(meta.last_hash.as_deref(), Some("h1"));
        assert_eq!(meta.last_remote_id.as_deref(), Some("f1"));
        assert_eq!(meta.last_remote_mod.as_deref(), Some("t1"));
        assert_eq!(meta.last_sync_at, 5000);
        let reloaded = store.load_backup_meta();
        assert_eq!(reloaded.last_remote_id.as_deref(), Some("f1"));
        assert_eq!(reloaded.last_remote_mod.as_deref(), Some("t1"));

        store.disconnect_drive(&mut meta).unwrap();
        assert!(!meta.drive_connected);
        assert!(meta.drive_email.is_none());
        assert!(meta.last_hash.is_none());
        assert!(meta.last_remote_id.is_none());
        assert!(meta.last_remote_mod.is_none());
        assert!(!meta.needs_upload);
        assert_eq!(meta.last_sync_at, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn drive_restore_records_file_markers_and_keeps_device_material() {
        let dir = temp("drive-restore");
        let store = Store::at(&dir);
        let mut meta = BackupMeta::default();
        store.create_backup_password(&mut meta, "password123", false).unwrap();
        let mut backup_vault = VaultData::default();
        backup_vault
            .accounts
            .push(Account::new("a1", "Backup", "JBSWY3DPEHPK3PXP"));
        let prefs = Prefs::default();
        let path = store.write_local_backup(&mut meta, &backup_vault, &prefs, 10).unwrap();
        let text = fs::read_to_string(path).unwrap();
        let candidate = store.unlock_backup_text(&text, "password123").unwrap();

        let mut local = VaultData::default();
        local.fcm = Some(crate::core::vault::FcmCredentials {
            public_key: "pk".into(),
            private_key: "sk".into(),
            auth_secret: "as".into(),
            app_id: "aid".into(),
            android_id: "android".into(),
            security_token: "sec".into(),
            gcm_token: "gcm".into(),
            fcm_token: "fcm".into(),
        });
        local.persistent_ids.push("p1".into());
        local
            .accounts
            .push(Account::new("a2", "Local", "KRSXG5CTMVRXEZLU"));
        let file = crate::core::drive::DriveFile {
            id: "drive-file".into(),
            name: "tobira-backup.tobira".into(),
            modified_time: Some("2026-01-01T00:00:00Z".into()),
        };
        meta.drive_connected = false;
        let (merged, _) = store
            .apply_drive_restore(
                &mut meta,
                &candidate,
                &local,
                &prefs,
                &file,
                Some("me@example.com"),
                RestoreMode::Merge,
                7777,
            )
            .unwrap();
        assert_eq!(merged.accounts.len(), 2);
        assert!(merged.fcm.is_some());
        assert_eq!(merged.persistent_ids, vec!["p1".to_string()]);
        assert!(meta.drive_connected);
        assert_eq!(meta.drive_email.as_deref(), Some("me@example.com"));
        assert!(!meta.needs_upload);
        assert_eq!(meta.last_remote_id.as_deref(), Some("drive-file"));
        assert_eq!(meta.last_remote_mod.as_deref(), Some("2026-01-01T00:00:00Z"));
        assert_eq!(meta.last_sync_at, 7777);
        assert!(meta.last_hash.is_some());
        assert_eq!(store.backup_key_state(&meta), BackupKeyState::Saved);
        let _ = fs::remove_dir_all(&dir);
    }
}
