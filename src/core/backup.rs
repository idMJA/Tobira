//! Encrypted backup envelope `TOBIRA-BACKUP1` and backup payload/merge logic.
//!
//! Envelope (plain JSON text): `{ format, kdf, iterations, salt, iv, data }`.
//! PBKDF2-HMAC-SHA256 + AES-256-GCM, AAD `TOBIRA-BACKUP1`.

use std::collections::BTreeMap;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use pbkdf2::pbkdf2_hmac;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::vault::{self, Account, RiotSession, VaultData};

pub const FORMAT: &str = "TOBIRA-BACKUP1";
pub const KDF: &str = "pbkdf2-sha256";
pub const DEFAULT_ITERATIONS: u32 = 120_000;
pub const MIN_ITERATIONS: u32 = 10_000;
pub const MAX_ITERATIONS: u32 = 2_000_000;
pub const SALT_BYTES: usize = 16;
pub const KEY_BYTES: usize = 32;
pub const PASSWORD_MIN_LENGTH: usize = 8;

const IV_BYTES: usize = 12;
const AAD: &[u8] = b"TOBIRA-BACKUP1";
const CHECK_PLAIN: &[u8] = b"tobira-backup-key-check";

pub fn random_bytes(size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size];
    getrandom::getrandom(&mut out).expect("OS randomness unavailable");
    out
}

pub fn derive_key(password: &str, salt: &[u8], iterations: u32) -> [u8; KEY_BYTES] {
    let mut key = [0u8; KEY_BYTES];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, iterations, &mut key);
    key
}

#[derive(Clone, Debug)]
pub struct Envelope {
    pub iterations: u32,
    pub salt: Vec<u8>,
    pub iv: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Sealed {
    pub text: String,
    pub raw_key: Vec<u8>,
    pub salt: Vec<u8>,
    pub iterations: u32,
}

#[derive(Clone, Debug)]
pub struct Opened {
    pub plain: Vec<u8>,
    pub raw_key: Vec<u8>,
    pub salt: Vec<u8>,
    pub iterations: u32,
}

pub fn seal_new(plain: &[u8], password: &str, iterations: u32) -> Sealed {
    let salt = random_bytes(SALT_BYTES);
    let raw_key = derive_key(password, &salt, iterations).to_vec();
    let text = seal_with_key(plain, &raw_key, &salt, iterations);
    Sealed {
        text,
        raw_key,
        salt,
        iterations,
    }
}

pub fn seal_with_key(plain: &[u8], raw_key: &[u8], salt: &[u8], iterations: u32) -> String {
    let cipher = Aes256Gcm::new_from_slice(raw_key).expect("AES-256 key must be 32 bytes");
    let iv = random_bytes(IV_BYTES);
    let nonce = Nonce::from_slice(&iv);
    let ct = cipher
        .encrypt(nonce, Payload { msg: plain, aad: AAD })
        .expect("AES-GCM encryption");
    let mut obj = Map::new();
    obj.insert("format".into(), json!(FORMAT));
    obj.insert("kdf".into(), json!(KDF));
    obj.insert("iterations".into(), json!(iterations));
    obj.insert("salt".into(), json!(STANDARD.encode(salt)));
    obj.insert("iv".into(), json!(STANDARD.encode(&iv)));
    obj.insert("data".into(), json!(STANDARD.encode(&ct)));
    Value::Object(obj).to_string()
}

pub fn parse(text: &str) -> Option<Envelope> {
    let root: Value = serde_json::from_str(text.trim()).ok()?;
    if root.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return None;
    }
    if root.get("kdf").and_then(Value::as_str) != Some(KDF) {
        return None;
    }
    let iterations = root.get("iterations").and_then(Value::as_i64).unwrap_or(0);
    if !(MIN_ITERATIONS as i64..=MAX_ITERATIONS as i64).contains(&iterations) {
        return None;
    }
    let salt = STANDARD.decode(root.get("salt")?.as_str()?).ok()?;
    let iv = STANDARD.decode(root.get("iv")?.as_str()?).ok()?;
    let ciphertext = STANDARD.decode(root.get("data")?.as_str()?).ok()?;
    if salt.len() < 8 || iv.len() != IV_BYTES || ciphertext.is_empty() {
        return None;
    }
    Some(Envelope {
        iterations: iterations as u32,
        salt,
        iv,
        ciphertext,
    })
}

fn decrypt(env: &Envelope, raw_key: &[u8]) -> Option<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(raw_key).ok()?;
    cipher
        .decrypt(
            Nonce::from_slice(&env.iv),
            Payload {
                msg: &env.ciphertext,
                aad: AAD,
            },
        )
        .ok()
}

pub fn open_with_password(text: &str, password: &str) -> Option<Opened> {
    let env = parse(text)?;
    let raw_key = derive_key(password, &env.salt, env.iterations).to_vec();
    let plain = decrypt(&env, &raw_key)?;
    Some(Opened {
        plain,
        raw_key,
        salt: env.salt.clone(),
        iterations: env.iterations,
    })
}

pub fn open_with_key(text: &str, raw_key: &[u8]) -> Option<Vec<u8>> {
    let env = parse(text)?;
    decrypt(&env, raw_key)
}

pub fn open_with_saved_key(text: &str, raw_key: &[u8], salt: &[u8]) -> Option<Vec<u8>> {
    let env = parse(text)?;
    if env.salt != salt {
        return None;
    }
    decrypt(&env, raw_key)
}

/// Encrypted verifier stored on-device so a forgotten saved key can be unlocked with the password.
pub fn make_key_check(raw_key: &[u8], salt: &[u8], iterations: u32) -> String {
    seal_with_key(CHECK_PLAIN, raw_key, salt, iterations)
}

pub fn verify_key_check(password: &str, check_text: &str) -> Option<Opened> {
    let opened = open_with_password(check_text, password)?;
    if opened.plain != CHECK_PLAIN {
        return None;
    }
    Some(opened)
}

pub fn sha256_hex_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn sha256_hex(text: &str) -> String {
    sha256_hex_bytes(text.as_bytes())
}

// ---------------------------------------------------------------------------
// Backup payload
// ---------------------------------------------------------------------------

pub const PAYLOAD_VERSION: i64 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupPrefs {
    pub lang: Option<String>,
    pub oled_black: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupContent {
    pub vault: VaultData,
    pub prefs: BackupPrefs,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedBackup {
    pub content: BackupContent,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupPreview {
    pub account_count: usize,
    pub linked_count: usize,
    pub labels: Vec<String>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreSummary {
    pub backup_accounts: usize,
    pub backup_linked: usize,
    pub local_accounts: usize,
    pub new_accounts: usize,
    pub duplicates: usize,
    pub labels: Vec<String>,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreMode {
    Merge,
    Replace,
}

/// Device-bound material is never written to a backup.
pub fn snapshot(vault: &VaultData) -> VaultData {
    let mut sessions = BTreeMap::new();
    for (account_id, session) in &vault.sessions {
        if vault.account(account_id).is_none() {
            continue;
        }
        let mut copy = session.clone();
        copy.account_id = account_id.clone();
        copy.access_token = None;
        copy.token_expires_at = 0;
        copy.push_token = None;
        sessions.insert(account_id.clone(), copy);
    }
    VaultData {
        accounts: vault.accounts.clone(),
        sessions,
        fcm: None,
        persistent_ids: Vec::new(),
        push_enabled: vault.push_enabled,
    }
}

pub fn content(vault: &VaultData, prefs: BackupPrefs) -> BackupContent {
    BackupContent {
        vault: snapshot(vault),
        prefs,
    }
}

fn prefs_value(prefs: &BackupPrefs) -> Value {
    let mut obj = Map::new();
    if let Some(lang) = &prefs.lang {
        obj.insert("lang".into(), json!(lang));
    }
    if let Some(oled) = prefs.oled_black {
        obj.insert("oledBlack".into(), json!(oled));
    }
    Value::Object(obj)
}

fn content_value(content: &BackupContent) -> Value {
    let mut obj = Map::new();
    obj.insert(
        "vault".into(),
        vault::encode_value(&snapshot(&content.vault)),
    );
    obj.insert("prefs".into(), prefs_value(&content.prefs));
    Value::Object(obj)
}

pub fn encode(content: &BackupContent, created_at: i64) -> String {
    let mut root = Map::new();
    root.insert("version".into(), json!(PAYLOAD_VERSION));
    root.insert("createdAt".into(), json!(created_at));
    root.insert("content".into(), content_value(content));
    Value::Object(root).to_string()
}

pub fn decode(text: &str) -> Option<DecodedBackup> {
    let root: Value = serde_json::from_str(text).ok()?;
    if root.get("version").and_then(Value::as_i64) != Some(PAYLOAD_VERSION) {
        return None;
    }
    let Some(content_obj) = root.get("content").and_then(Value::as_object) else {
        return None;
    };
    let vault_obj = content_obj.get("vault")?;
    if !vault_obj.is_object() {
        return None;
    }
    let vault = snapshot(&vault::decode_value(vault_obj).ok()?);
    let prefs = match content_obj.get("prefs").and_then(Value::as_object) {
        Some(p) => BackupPrefs {
            lang: p
                .get("lang")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string),
            oled_black: p.get("oledBlack").and_then(Value::as_bool),
        },
        None => BackupPrefs::default(),
    };
    let created_at = root.get("createdAt").and_then(Value::as_i64).unwrap_or(0);
    Some(DecodedBackup {
        content: BackupContent { vault, prefs },
        created_at,
    })
}

fn linked_ids(content: &BackupContent) -> impl Iterator<Item = &String> {
    let ids = content
        .vault
        .accounts
        .iter()
        .map(|a| &a.id)
        .collect::<std::collections::BTreeSet<_>>();
    content
        .vault
        .sessions
        .keys()
        .filter(move |k| ids.contains(k))
}

pub fn preview(content: &BackupContent, created_at: i64) -> BackupPreview {
    BackupPreview {
        account_count: content.vault.accounts.len(),
        linked_count: linked_ids(content).count(),
        labels: content.vault.accounts.iter().map(|a| a.label.clone()).collect(),
        created_at,
    }
}

// Android's JSONObject.quote escapes `</` and DEL/C1 controls; match it for a stable hash.
fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    let mut prev: Option<char> = None;
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' if prev == Some('<') => out.push_str("\\/"),
            '\u{0008}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{000C}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) <= 0x1F || (0x7F..=0x9F).contains(&(c as u32)) => {
                use std::fmt::Write;
                let _ = write!(&mut out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
        prev = Some(c);
    }
    out.push('"');
    out
}

fn canonical(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => json_quote(s),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .iter()
                .map(|k| format!("{}:{}", json_quote(k), canonical(&map[*k])))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
    }
}

/// Stable hash of everything backed up, independent of JSON key order and timestamps.
pub fn content_hash(content: &BackupContent) -> String {
    sha256_hex(&canonical(&content_value(content)))
}

pub fn same_account(a: &Account, b: &Account) -> bool {
    if a.id == b.id {
        return true;
    }
    let ap = a.puuid.as_deref().filter(|s| !s.trim().is_empty());
    let bp = b.puuid.as_deref().filter(|s| !s.trim().is_empty());
    if let (Some(ap), Some(bp)) = (ap, bp) {
        return ap == bp;
    }
    if !a.secret.trim().is_empty() && a.secret == b.secret {
        return true;
    }
    if ap.is_none() && bp.is_none() {
        let ar = a.riot_id.as_deref().filter(|s| !s.trim().is_empty());
        let br = b.riot_id.as_deref().filter(|s| !s.trim().is_empty());
        if let (Some(ar), Some(br)) = (ar, br) {
            return ar.eq_ignore_ascii_case(br);
        }
    }
    false
}

pub fn summarize(local: &BackupContent, backup: &BackupContent, created_at: i64) -> RestoreSummary {
    let backup_vault = snapshot(&backup.vault);
    let duplicates = backup_vault
        .accounts
        .iter()
        .filter(|b| local.vault.accounts.iter().any(|l| same_account(l, b)))
        .count();
    let snapshot_content = BackupContent {
        vault: backup_vault.clone(),
        prefs: backup.prefs.clone(),
    };
    RestoreSummary {
        backup_accounts: backup_vault.accounts.len(),
        backup_linked: linked_ids(&snapshot_content).count(),
        local_accounts: local.vault.accounts.len(),
        new_accounts: backup_vault.accounts.len().saturating_sub(duplicates),
        duplicates,
        labels: backup_vault.accounts.iter().map(|a| a.label.clone()).collect(),
        created_at,
    }
}

pub fn merge(local: &BackupContent, remote: &BackupContent) -> BackupContent {
    merge_candidates(
        &local.vault.accounts,
        &local.vault.sessions,
        &remote.vault.accounts,
        &remote.vault.sessions,
        &local.prefs,
        local.vault.push_enabled,
    )
}

/// Union accounts and sessions by identity. When several entries share an identity the one with
/// a linked session wins, then the local one, then the active one.
pub fn merge_candidates(
    local_accounts: &[Account],
    local_sessions: &BTreeMap<String, RiotSession>,
    remote_accounts: &[Account],
    remote_sessions: &BTreeMap<String, RiotSession>,
    local_prefs: &BackupPrefs,
    push_enabled: bool,
) -> BackupContent {
    #[derive(Clone)]
    struct Candidate {
        account: Account,
        session: Option<RiotSession>,
        local: bool,
    }

    let candidates: Vec<Candidate> = local_accounts
        .iter()
        .map(|a| Candidate {
            account: a.clone(),
            session: local_sessions.get(&a.id).cloned(),
            local: true,
        })
        .chain(remote_accounts.iter().map(|a| Candidate {
            account: a.clone(),
            session: remote_sessions.get(&a.id).cloned(),
            local: false,
        }))
        .collect();

    let mut groups: Vec<Vec<Candidate>> = Vec::new();
    for candidate in candidates {
        match groups
            .iter_mut()
            .find(|g| g.iter().any(|c| same_account(&c.account, &candidate.account)))
        {
            Some(group) => group.push(candidate),
            None => groups.push(vec![candidate]),
        }
    }

    let rank = |c: &Candidate| {
        (
            c.session
                .as_ref()
                .is_some_and(|s| !s.sso.is_empty()),
            c.local,
            c.account.riot_mobile_active,
        )
    };

    let mut accounts = Vec::new();
    let mut sessions = BTreeMap::new();
    for group in groups {
        let mut chosen: Option<&Candidate> = None;
        for candidate in &group {
            let replace = match chosen {
                None => true,
                Some(cur) => rank(candidate) > rank(cur),
            };
            if replace {
                chosen = Some(candidate);
            }
        }
        let Some(chosen) = chosen else { continue };
        let account = Account {
            puuid: chosen
                .account
                .puuid
                .clone()
                .or_else(|| group.iter().find_map(|c| c.account.puuid.clone())),
            riot_id: chosen
                .account
                .riot_id
                .clone()
                .or_else(|| group.iter().find_map(|c| c.account.riot_id.clone())),
            riot_mobile_active: group.iter().any(|c| c.account.riot_mobile_active),
            ..chosen.account.clone()
        };
        let session = chosen
            .session
            .clone()
            .or_else(|| group.iter().find_map(|c| c.session.clone()));
        if let Some(mut session) = session {
            session.account_id = account.id.clone();
            sessions.insert(account.id.clone(), session);
        }
        accounts.push(account);
    }

    BackupContent {
        vault: VaultData {
            accounts,
            sessions,
            fcm: None,
            persistent_ids: Vec::new(),
            push_enabled,
        },
        prefs: local_prefs.clone(),
    }
}

/// Replaces backup data as-is (still collapsing duplicate identities inside the backup).
pub fn replace(backup: &BackupContent) -> BackupContent {
    merge_candidates(
        &[],
        &BTreeMap::new(),
        &backup.vault.accounts,
        &backup.vault.sessions,
        &backup.prefs,
        backup.vault.push_enabled,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(account_id: &str, ssid: &str) -> RiotSession {
        let mut sso = BTreeMap::new();
        if !ssid.is_empty() {
            sso.insert("ssid".into(), ssid.into());
        }
        RiotSession {
            account_id: account_id.into(),
            sso,
            puuid: None,
            riot_id: None,
            access_token: Some("secret-token".into()),
            token_expires_at: 123,
            push_token: Some("push".into()),
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn pbkdf2_matches_known_vector() {
        // password "password", salt "salt", 1 iteration, dkLen 32 (PBKDF2-HMAC-SHA256).
        let key = derive_key("password", b"salt", 1);
        assert_eq!(
            hex(&key),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        // dkLen spanning two blocks.
        let mut long = [0u8; 40];
        pbkdf2_hmac::<Sha256>(b"password", b"salt", 2, &mut long);
        assert_eq!(
            hex(&long),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43830651afcb5c862f"
        );
        let mut short = [0u8; 16];
        pbkdf2_hmac::<Sha256>(b"password", b"salt", 1, &mut short);
        assert_eq!(hex(&short), &hex(&key)[..32]);
    }

    #[test]
    fn sha256_hashes_input() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha256_hex(""), sha256_hex_bytes(b""));
    }

    #[test]
    fn seals_and_opens_with_password_and_key() {
        let plain = b"hello backup payload";
        let sealed = seal_new(plain, "correct horse", DEFAULT_ITERATIONS.min(10_000));
        let env = parse(&sealed.text).unwrap();
        assert_eq!(env.iterations, 10_000);
        assert_eq!(env.salt.len(), 16);
        assert_eq!(env.iv.len(), 12);
        assert_eq!(env.ciphertext.len(), plain.len() + 16);

        let opened = open_with_password(&sealed.text, "correct horse").unwrap();
        assert_eq!(opened.plain, plain);
        assert_eq!(opened.raw_key, sealed.raw_key);
        assert_eq!(open_with_key(&sealed.text, &sealed.raw_key).unwrap(), plain);
        assert_eq!(
            open_with_saved_key(&sealed.text, &sealed.raw_key, &sealed.salt).unwrap(),
            plain
        );
        assert!(open_with_saved_key(&sealed.text, &sealed.raw_key, b"wrong salt salt!").is_none());
        assert!(open_with_password(&sealed.text, "wrong horse!").is_none());
    }

    #[test]
    fn parse_rejects_tampered_or_weak_envelopes() {
        let sealed = seal_new(b"x", "password1", MIN_ITERATIONS);
        let mut value: Value = serde_json::from_str(&sealed.text).unwrap();
        assert_eq!(value["format"], "TOBIRA-BACKUP1");
        assert_eq!(value["kdf"], "pbkdf2-sha256");
        value["iterations"] = json!(MIN_ITERATIONS - 1);
        assert!(parse(&value.to_string()).is_none());
        value["iterations"] = json!(MAX_ITERATIONS + 1);
        assert!(parse(&value.to_string()).is_none());
        value["iterations"] = json!(MIN_ITERATIONS);
        value["kdf"] = json!("scrypt");
        assert!(parse(&value.to_string()).is_none());
        value["kdf"] = json!("pbkdf2-sha256");
        value["format"] = json!("TOBIRA-BACKUP2");
        assert!(parse(&value.to_string()).is_none());

        // Tampered ciphertext fails authentication.
        let mut value: Value = serde_json::from_str(&sealed.text).unwrap();
        let mut data = STANDARD.decode(value["data"].as_str().unwrap()).unwrap();
        data[0] ^= 1;
        value["data"] = json!(STANDARD.encode(data));
        assert!(open_with_password(&value.to_string(), "password1").is_none());
    }

    #[test]
    fn key_check_helpers() {
        let sealed = seal_new(b"payload", "password1", MIN_ITERATIONS);
        let check = make_key_check(&sealed.raw_key, &sealed.salt, sealed.iterations);
        assert!(verify_key_check("password1", &check).is_some());
        assert!(verify_key_check("password2", &check).is_none());
    }

    #[test]
    fn snapshot_strips_device_bound_material() {
        let mut vault = VaultData::default();
        vault.accounts.push(Account::new("id", "Main", "JBSWY3DPEHPK3PXP"));
        vault.sessions.insert("id".into(), session("id", "ssid"));
        vault.sessions.insert("orphan".into(), session("orphan", "x"));
        vault.push_enabled = false;
        vault.persistent_ids.push("p".into());
        let snap = snapshot(&vault);
        assert_eq!(snap.sessions.len(), 1);
        let s = &snap.sessions["id"];
        assert_eq!(s.access_token, None);
        assert_eq!(s.token_expires_at, 0);
        assert_eq!(s.push_token, None);
        assert_eq!(s.sso["ssid"], "ssid");
        assert!(!snap.push_enabled);
        assert!(snap.persistent_ids.is_empty());
        assert!(snap.fcm.is_none());
    }

    #[test]
    fn payload_round_trips() {
        let mut vault = VaultData::default();
        vault.accounts.push(Account::new("id", "Main", "JBSWY3DPEHPK3PXP"));
        vault.sessions.insert("id".into(), session("id", "ssid"));
        let content = BackupContent {
            vault,
            prefs: BackupPrefs {
                lang: Some("id_ID".into()),
                oled_black: Some(true),
            },
        };
        let text = encode(&content, 1_700_000_000_000);
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(root["version"], 1);
        assert_eq!(root["createdAt"], 1_700_000_000_000i64);
        assert_eq!(root["content"]["prefs"]["oledBlack"], true);
        assert_eq!(root["content"]["vault"]["version"], 2);
        assert!(root["content"]["vault"].get("fcm").is_none());

        let decoded = decode(&text).unwrap();
        assert_eq!(decoded.created_at, 1_700_000_000_000);
        assert_eq!(decoded.content.prefs.lang.as_deref(), Some("id_ID"));
        assert_eq!(decoded.content.vault.accounts.len(), 1);
        assert_eq!(decoded.content.vault.sessions.len(), 1);
        let p = preview(&decoded.content, decoded.created_at);
        assert_eq!(p.account_count, 1);
        assert_eq!(p.linked_count, 1);
        assert_eq!(p.labels, vec!["Main".to_string()]);
    }

    #[test]
    fn decode_rejects_wrong_version_and_missing_vault() {
        assert!(decode(r#"{"version":2,"content":{"vault":{}}}"#).is_none());
        assert!(decode(r#"{"version":1,"content":{}}"#).is_none());
        assert!(decode("{}").is_none());
    }

    #[test]
    fn canonical_hash_ignores_key_order() {
        // Keys sorted: prefs before vault; inner vault keys sorted.
        let content = BackupContent {
            vault: VaultData {
                accounts: vec![Account::new("id", "Main", "JBSWY3DPEHPK3PXP")],
                sessions: BTreeMap::new(),
                fcm: None,
                persistent_ids: vec![],
                push_enabled: true,
            },
            prefs: BackupPrefs::default(),
        };
        let v = content_value(&content);
        let expected_canonical = canonical(&v);
        assert!(expected_canonical.starts_with(r#"{"prefs":{},"vault":{"accounts":["#));
        assert!(expected_canonical.contains(r#""id":"id""#));
        assert_eq!(content_hash(&content).len(), 64);
        // Reordered construction yields the same hash.
        let mut map = Map::new();
        for (k, v) in v.as_object().unwrap().iter().rev() {
            map.insert(k.clone(), v.clone());
        }
        assert_eq!(canonical(&Value::Object(map)), expected_canonical);
    }

    #[test]
    fn same_account_identity_rules() {
        let mut a = Account::new("a", "A", "SECRET1");
        let mut b = Account::new("b", "B", "SECRET2");
        assert!(!same_account(&a, &b));
        b.secret = "SECRET1".into();
        assert!(same_account(&a, &b));

        a.puuid = Some("p1".into());
        b.puuid = Some("p2".into());
        assert!(!same_account(&a, &b));
        b.puuid = Some("p1".into());
        assert!(same_account(&a, &b));

        let mut c = Account::new("c", "C", "S3");
        let mut d = Account::new("d", "D", "S4");
        c.riot_id = Some("Name#TAG".into());
        d.riot_id = Some("name#tag".into());
        assert!(same_account(&c, &d));
        // Riot ID only counts when neither side has a puuid.
        a.riot_id = Some("Name#TAG".into());
        c.puuid = Some("x".into());
        assert!(!same_account(&a, &c));
    }

    #[test]
    fn merge_dedupes_by_identity_and_prefers_linked_session() {
        let mut local = VaultData::default();
        let mut local_acc = Account::new("local-id", "Local", "SEED1");
        local_acc.puuid = Some("puuid-1".into());
        local.accounts.push(local_acc);
        local.sessions.insert("local-id".into(), session("local-id", ""));

        let mut remote_vault = VaultData::default();
        let mut remote_acc = Account::new("remote-id", "Remote", "SEED1");
        remote_acc.puuid = Some("puuid-1".into());
        remote_acc.riot_id = Some("Remote#TAG".into());
        remote_vault.accounts.push(remote_acc);
        remote_vault.sessions.insert("remote-id".into(), session("remote-id", "remote-ssid"));
        remote_vault.accounts.push(Account::new("other", "Other", "SEED2"));

        let local_content = BackupContent {
            vault: local,
            prefs: BackupPrefs {
                lang: Some("en_US".into()),
                oled_black: Some(false),
            },
        };
        let remote_content = BackupContent {
            vault: remote_vault,
            prefs: BackupPrefs {
                lang: Some("id_ID".into()),
                oled_black: Some(true),
            },
        };
        let merged = merge(&local_content, &remote_content);
        assert_eq!(merged.vault.accounts.len(), 2);
        // Remote entry has a linked session, so it wins; local prefs win.
        assert_eq!(merged.prefs.lang.as_deref(), Some("en_US"));
        assert_eq!(merged.prefs.oled_black, Some(false));
        let winner = merged.vault.account("remote-id").unwrap();
        assert_eq!(winner.label, "Remote");
        assert_eq!(winner.puuid.as_deref(), Some("puuid-1"));
        assert_eq!(merged.vault.sessions["remote-id"].sso["ssid"], "remote-ssid");
        assert_eq!(merged.vault.sessions.len(), 1);
        assert_eq!(merged.vault.accounts[1].label, "Other");
    }

    #[test]
    fn merge_ties_prefer_local_and_union_metadata() {
        let mut local_acc = Account::new("l", "Local", "SEED");
        local_acc.puuid = None;
        local_acc.riot_id = Some("L#T".into());
        let remote_acc = Account {
            id: "r".into(),
            label: "Remote".into(),
            secret: "SEED".into(),
            puuid: Some("found-puuid".into()),
            riot_id: Some("R#T".into()),
            riot_mobile_active: true,
        };
        let merged = merge_candidates(
            &[local_acc],
            &BTreeMap::new(),
            &[remote_acc],
            &BTreeMap::new(),
            &BackupPrefs::default(),
            true,
        );
        assert_eq!(merged.vault.accounts.len(), 1);
        let a = &merged.vault.accounts[0];
        assert_eq!(a.id, "l");
        assert_eq!(a.label, "Local");
        assert_eq!(a.puuid.as_deref(), Some("found-puuid"));
        assert_eq!(a.riot_id.as_deref(), Some("L#T"));
        assert!(a.riot_mobile_active);
    }

    #[test]
    fn summarize_counts_duplicates_and_linked() {
        let local = BackupContent {
            vault: {
                let mut v = VaultData::default();
                v.accounts.push(Account::new("x", "X", "SEED"));
                v
            },
            prefs: BackupPrefs::default(),
        };
        let backup = BackupContent {
            vault: {
                let mut v = VaultData::default();
                v.accounts.push(Account::new("a", "A", "SEED"));
                v.accounts.push(Account::new("b", "B", "OTHER"));
                v.sessions.insert("a".into(), session("a", "sid"));
                v.sessions.insert("b".into(), session("b", ""));
                v.sessions.insert("ghost".into(), session("ghost", "sid"));
                v
            },
            prefs: BackupPrefs::default(),
        };
        let s = summarize(&local, &backup, 42);
        assert_eq!(s.backup_accounts, 2);
        assert_eq!(s.backup_linked, 2);
        assert_eq!(s.local_accounts, 1);
        assert_eq!(s.duplicates, 1);
        assert_eq!(s.new_accounts, 1);
        assert_eq!(s.labels, vec!["A".to_string(), "B".to_string()]);
        assert_eq!(s.created_at, 42);
    }

    #[test]
    fn replace_keeps_backup_prefs_and_collapses_duplicates() {
        let backup = BackupContent {
            vault: {
                let mut v = VaultData::default();
                v.accounts.push(Account::new("a", "A", "SEED"));
                v.accounts.push(Account::new("b", "A2", "SEED"));
                v.sessions.insert("b".into(), session("b", "sid"));
                v.push_enabled = false;
                v
            },
            prefs: BackupPrefs {
                lang: Some("id_ID".into()),
                oled_black: Some(true),
            },
        };
        let replaced = replace(&backup);
        assert_eq!(replaced.vault.accounts.len(), 1);
        assert_eq!(replaced.vault.accounts[0].id, "b");
        assert!(replaced.vault.sessions.contains_key("b"));
        assert!(!replaced.vault.push_enabled);
        assert_eq!(replaced.prefs.lang.as_deref(), Some("id_ID"));
    }

    #[test]
    fn quote_matches_android_jsonobject() {
        assert_eq!(json_quote("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(json_quote("</script>"), r#""<\/script>""#);
        assert_eq!(json_quote("a/b"), r#""a/b""#);
        assert_eq!(json_quote("line\nbreak\u{7f}"), r#""line\nbreak\u007f""#);
    }
}
