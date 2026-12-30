//! Vault model and its JSON representation (compatible with Tobira's `VaultJson`, version 2).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub label: String,
    pub secret: String,
    pub puuid: Option<String>,
    pub riot_id: Option<String>,
    pub riot_mobile_active: bool,
}

impl Account {
    pub fn new(id: impl Into<String>, label: impl Into<String>, secret: impl Into<String>) -> Self {
        Account {
            id: id.into(),
            label: label.into(),
            secret: secret.into(),
            puuid: None,
            riot_id: None,
            riot_mobile_active: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RiotSession {
    pub account_id: String,
    pub sso: BTreeMap<String, String>,
    pub puuid: Option<String>,
    pub riot_id: Option<String>,
    pub access_token: Option<String>,
    pub token_expires_at: i64,
    pub push_token: Option<String>,
}

impl RiotSession {
    pub fn new(account_id: impl Into<String>, sso: BTreeMap<String, String>) -> Self {
        RiotSession {
            account_id: account_id.into(),
            sso,
            puuid: None,
            riot_id: None,
            access_token: None,
            token_expires_at: 0,
            push_token: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FcmCredentials {
    pub public_key: String,
    pub private_key: String,
    pub auth_secret: String,
    pub app_id: String,
    pub android_id: String,
    pub security_token: String,
    pub gcm_token: String,
    pub fcm_token: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultData {
    pub accounts: Vec<Account>,
    pub sessions: BTreeMap<String, RiotSession>,
    pub fcm: Option<FcmCredentials>,
    pub persistent_ids: Vec<String>,
    pub push_enabled: bool,
}

impl Default for VaultData {
    fn default() -> Self {
        VaultData {
            accounts: Vec::new(),
            sessions: BTreeMap::new(),
            fcm: None,
            persistent_ids: Vec::new(),
            push_enabled: true,
        }
    }
}

impl VaultData {
    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn session(&self, account_id: &str) -> Option<&RiotSession> {
        self.sessions.get(account_id)
    }

    pub fn find_by_puuid(&self, puuid: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| {
            a.puuid.as_deref() == Some(puuid)
                || self
                    .sessions
                    .get(&a.id)
                    .and_then(|s| s.puuid.as_deref())
                    == Some(puuid)
        })
    }
}

fn opt_string(v: &Value, key: &str) -> Option<String> {
    match v.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

fn required_string(v: &Value, key: &str) -> Result<String, String> {
    match v.get(key) {
        Some(Value::String(s)) => Ok(s.clone()),
        _ => Err(format!("missing string field: {key}")),
    }
}

fn string_or(v: &Value, key: &str, default: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        _ => default.to_string(),
    }
}

fn bool_or(v: &Value, key: &str, default: bool) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        _ => default,
    }
}

fn i64_or(v: &Value, key: &str, default: i64) -> i64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(default),
        _ => default,
    }
}

fn string_map(v: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(obj)) = v.get("sso") {
        for (k, val) in obj {
            if let Value::String(s) = val {
                out.insert(k.clone(), s.clone());
            }
        }
    }
    out
}

pub fn account_to_json(a: &Account) -> Value {
    let mut obj = Map::new();
    obj.insert("id".into(), json!(a.id));
    obj.insert("label".into(), json!(a.label));
    obj.insert("secret".into(), json!(a.secret));
    if let Some(puuid) = &a.puuid {
        obj.insert("puuid".into(), json!(puuid));
    }
    if let Some(riot_id) = &a.riot_id {
        obj.insert("riotId".into(), json!(riot_id));
    }
    obj.insert("riotMobileActive".into(), json!(a.riot_mobile_active));
    Value::Object(obj)
}

pub fn account_from_json(v: &Value) -> Result<Account, String> {
    Ok(Account {
        id: required_string(v, "id")?,
        label: string_or(v, "label", "Riot account"),
        secret: required_string(v, "secret")?,
        puuid: opt_string(v, "puuid"),
        riot_id: opt_string(v, "riotId"),
        riot_mobile_active: bool_or(v, "riotMobileActive", false),
    })
}

pub fn session_to_json(s: &RiotSession) -> Value {
    let mut sso = Map::new();
    for (k, v) in &s.sso {
        sso.insert(k.clone(), json!(v));
    }
    let mut obj = Map::new();
    obj.insert("accountId".into(), json!(s.account_id));
    obj.insert("sso".into(), Value::Object(sso));
    if let Some(v) = &s.puuid {
        obj.insert("puuid".into(), json!(v));
    }
    if let Some(v) = &s.riot_id {
        obj.insert("riotId".into(), json!(v));
    }
    if let Some(v) = &s.access_token {
        obj.insert("accessToken".into(), json!(v));
    }
    obj.insert("tokenExpiresAt".into(), json!(s.token_expires_at));
    if let Some(v) = &s.push_token {
        obj.insert("pushToken".into(), json!(v));
    }
    Value::Object(obj)
}

pub fn session_from_json(v: &Value) -> Result<RiotSession, String> {
    Ok(RiotSession {
        account_id: required_string(v, "accountId")?,
        sso: string_map(v),
        puuid: opt_string(v, "puuid"),
        riot_id: opt_string(v, "riotId"),
        access_token: opt_string(v, "accessToken"),
        token_expires_at: i64_or(v, "tokenExpiresAt", 0),
        push_token: opt_string(v, "pushToken"),
    })
}

fn fcm_to_json(f: &FcmCredentials) -> Value {
    json!({
        "publicKey": f.public_key,
        "privateKey": f.private_key,
        "authSecret": f.auth_secret,
        "appId": f.app_id,
        "androidId": f.android_id,
        "securityToken": f.security_token,
        "gcmToken": f.gcm_token,
        "fcmToken": f.fcm_token,
    })
}

fn fcm_from_json(v: &Value) -> Result<FcmCredentials, String> {
    Ok(FcmCredentials {
        public_key: required_string(v, "publicKey")?,
        private_key: required_string(v, "privateKey")?,
        auth_secret: required_string(v, "authSecret")?,
        app_id: required_string(v, "appId")?,
        android_id: required_string(v, "androidId")?,
        security_token: required_string(v, "securityToken")?,
        gcm_token: required_string(v, "gcmToken")?,
        fcm_token: required_string(v, "fcmToken")?,
    })
}

pub fn encode_value(v: &VaultData) -> Value {
    let mut root = Map::new();
    root.insert("version".into(), json!(2));
    root.insert(
        "accounts".into(),
        Value::Array(v.accounts.iter().map(account_to_json).collect()),
    );
    let mut sessions = Map::new();
    for (k, s) in &v.sessions {
        sessions.insert(k.clone(), session_to_json(s));
    }
    root.insert("sessions".into(), Value::Object(sessions));
    if let Some(f) = &v.fcm {
        root.insert("fcm".into(), fcm_to_json(f));
    }
    root.insert(
        "persistentIds".into(),
        Value::Array(v.persistent_ids.iter().map(|s| json!(s)).collect()),
    );
    root.insert("pushEnabled".into(), json!(v.push_enabled));
    Value::Object(root)
}

pub fn decode_value(root: &Value) -> Result<VaultData, String> {
    if !root.is_object() {
        return Err("vault root is not an object".into());
    }
    let mut accounts = Vec::new();
    if let Some(Value::Array(arr)) = root.get("accounts") {
        for item in arr {
            accounts.push(account_from_json(item)?);
        }
    }
    let mut sessions = BTreeMap::new();
    if let Some(Value::Object(obj)) = root.get("sessions") {
        for (k, item) in obj {
            sessions.insert(k.clone(), session_from_json(item)?);
        }
    }
    let fcm = match root.get("fcm") {
        Some(Value::Object(_)) => Some(fcm_from_json(root.get("fcm").unwrap())?),
        _ => None,
    };
    let mut persistent_ids = Vec::new();
    if let Some(Value::Array(arr)) = root.get("persistentIds") {
        for item in arr {
            if let Value::String(s) = item {
                persistent_ids.push(s.clone());
            }
        }
    }
    Ok(VaultData {
        accounts,
        sessions,
        fcm,
        persistent_ids,
        push_enabled: bool_or(root, "pushEnabled", true),
    })
}

pub fn encode(v: &VaultData) -> String {
    encode_value(v).to_string()
}

pub fn decode(text: &str) -> Result<VaultData, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    decode_value(&root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> VaultData {
        let mut sessions = BTreeMap::new();
        let mut sso = BTreeMap::new();
        sso.insert("ssid".to_string(), "abc".to_string());
        let mut s = RiotSession::new("id-1", sso);
        s.puuid = Some("puuid-1".into());
        s.riot_id = Some("Player#TAG".into());
        s.access_token = Some("token".into());
        s.token_expires_at = 1_700_000_000;
        sessions.insert("id-1".into(), s);
        VaultData {
            accounts: vec![Account {
                id: "id-1".into(),
                label: "Main".into(),
                secret: "JBSWY3DPEHPK3PXP".into(),
                puuid: Some("puuid-1".into()),
                riot_id: Some("Player#TAG".into()),
                riot_mobile_active: true,
            }],
            sessions,
            fcm: Some(FcmCredentials {
                public_key: "pk".into(),
                private_key: "sk".into(),
                auth_secret: "as".into(),
                app_id: "app".into(),
                android_id: "aid".into(),
                security_token: "st".into(),
                gcm_token: "gcm".into(),
                fcm_token: "fcm".into(),
            }),
            persistent_ids: vec!["p1".into(), "p2".into()],
            push_enabled: false,
        }
    }

    #[test]
    fn round_trips_and_uses_kotlin_field_names() {
        let v = sample();
        let text = encode(&v);
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["version"], 2);
        assert_eq!(value["accounts"][0]["riotMobileActive"], true);
        assert_eq!(value["sessions"]["id-1"]["accountId"], "id-1");
        assert_eq!(value["fcm"]["authSecret"], "as");
        assert_eq!(value["pushEnabled"], false);
        assert_eq!(decode(&text).unwrap(), v);
    }

    #[test]
    fn decodes_legacy_v1_and_defaults() {
        let text = r#"{
            "version": 1,
            "accounts": [
                {"id":"a","label":"Acc","secret":"JBSWY3DPEHPK3PXP","issuer":"Riot","algorithm":"SHA1","digits":6,"period":30,"puuid":"","riotMobileActive":true}
            ],
            "sessions": {"a": {"accountId":"a","sso":{"ssid":"x"},"tokenExpiresAt":5}}
        }"#;
        let v = decode(text).unwrap();
        assert_eq!(v.accounts[0].label, "Acc");
        assert_eq!(v.accounts[0].puuid, None);
        assert!(v.accounts[0].riot_mobile_active);
        assert_eq!(v.sessions["a"].sso["ssid"], "x");
        assert_eq!(v.sessions["a"].token_expires_at, 5);
        assert!(v.push_enabled);
        assert!(v.fcm.is_none());
    }

    #[test]
    fn accepts_missing_collections_and_rejects_bad_fields() {
        // Kotlin's JSONObject opt* readers treat an empty object as an empty vault.
        let empty = decode("{}").unwrap();
        assert_eq!(empty, VaultData::default());
        assert!(decode(r#"{"accounts":[{"id":"x"}]}"#).is_err());
        assert!(decode(r#"{"accounts":[{"secret":"x"}]}"#).is_err());
        assert!(decode("not json").is_err());
        assert!(decode("[]").is_err());
    }

    #[test]
    fn defaults_label_like_kotlin() {
        let v = decode(r#"{"accounts":[{"id":"x","secret":"ABC"}]}"#).unwrap();
        assert_eq!(v.accounts[0].label, "Riot account");
    }
}
