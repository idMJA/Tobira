//! Tobira single-string account transfer format: `TOBIRA1-` + base64url(zlib(json)).

use std::collections::BTreeMap;
use std::io::{Read, Write};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde_json::{Map, Value, json};

use super::base32;
use super::vault::{Account, RiotSession};

pub const PREFIX: &str = "TOBIRA1-";
const MAX_PAYLOAD: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferPayload {
    pub name: Option<String>,
    pub secret: String,
    pub puuid: Option<String>,
    pub riot_id: Option<String>,
    pub sso: BTreeMap<String, String>,
    pub access_token: Option<String>,
    pub active: Option<bool>,
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    match v.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

pub fn encode(account: &Account, session: Option<&RiotSession>) -> String {
    let mut payload = Map::new();
    payload.insert("name".into(), json!(account.label));
    payload.insert("seed".into(), json!(account.secret));

    let puuid = account
        .puuid
        .clone()
        .or_else(|| session.and_then(|s| s.puuid.clone()));
    if let Some(puuid) = puuid {
        payload.insert("puuid".into(), json!(puuid));
    }
    let riot_id = session
        .and_then(|s| s.riot_id.clone())
        .or_else(|| account.riot_id.clone());
    if let Some(riot_id) = riot_id {
        payload.insert("riotId".into(), json!(riot_id));
    }
    if let Some(session) = session {
        if !session.sso.is_empty() {
            let mut sso = Map::new();
            for (k, v) in &session.sso {
                sso.insert(k.clone(), json!(v));
            }
            payload.insert("sso".into(), Value::Object(sso));
        }
        if let Some(token) = session.access_token.as_deref().filter(|t| !t.trim().is_empty()) {
            payload.insert("accessToken".into(), json!(token));
        }
    }
    payload.insert("active".into(), json!(account.riot_mobile_active));

    let raw = Value::Object(payload).to_string();
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(raw.as_bytes()).expect("in-memory zlib write");
    let compressed = encoder.finish().expect("in-memory zlib finish");
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(compressed))
}

pub fn decode(raw: &str) -> Option<TransferPayload> {
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    let packed = compact.strip_prefix(PREFIX)?;
    if packed.is_empty() {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(packed).ok()?;
    let mut decoder = ZlibDecoder::new(bytes.as_slice()).take((MAX_PAYLOAD + 1) as u64);
    let mut inflated = Vec::new();
    decoder.read_to_end(&mut inflated).ok()?;
    if inflated.len() > MAX_PAYLOAD {
        return None;
    }
    let text = String::from_utf8(inflated).ok()?;
    let root: Value = serde_json::from_str(&text).ok()?;
    if !root.is_object() {
        return None;
    }
    let secret = str_field(&root, "seed")?;
    if !base32::is_valid(&secret) {
        return None;
    }
    let mut sso = BTreeMap::new();
    if let Some(Value::Object(map)) = root.get("sso") {
        for (k, v) in map {
            if let Value::String(s) = v {
                if !s.is_empty() {
                    sso.insert(k.clone(), s.clone());
                }
            }
        }
    }
    let active = match root.get("active") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => Some(false),
    };
    Some(TransferPayload {
        name: str_field(&root, "name"),
        secret: base32::clean(&secret),
        puuid: str_field(&root, "puuid"),
        riot_id: str_field(&root, "riotId"),
        sso,
        access_token: str_field(&root, "accessToken"),
        active,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_account_and_session() {
        let mut account = Account::new("id", "Main", "JBSWY3DPEHPK3PXP");
        account.puuid = Some("puuid-1".into());
        account.riot_id = Some("Old#TAG".into());
        account.riot_mobile_active = true;
        let mut sso = BTreeMap::new();
        sso.insert("ssid".into(), "sess".into());
        let mut session = RiotSession::new("id", sso);
        session.riot_id = Some("Player#TAG".into());
        session.access_token = Some("tok".into());

        let code = encode(&account, Some(&session));
        assert!(code.starts_with("TOBIRA1-"));
        assert!(!code.contains('='));
        let p = decode(&code).unwrap();
        assert_eq!(p.name.as_deref(), Some("Main"));
        assert_eq!(p.secret, "JBSWY3DPEHPK3PXP");
        assert_eq!(p.puuid.as_deref(), Some("puuid-1"));
        assert_eq!(p.riot_id.as_deref(), Some("Player#TAG"));
        assert_eq!(p.sso["ssid"], "sess");
        assert_eq!(p.access_token.as_deref(), Some("tok"));
        assert_eq!(p.active, Some(true));
    }

    #[test]
    fn round_trips_without_session() {
        let account = Account::new("id", "Alt", "JBSWY3DPEHPK3PXP");
        let p = decode(&encode(&account, None)).unwrap();
        assert_eq!(p.name.as_deref(), Some("Alt"));
        assert_eq!(p.active, Some(false));
        assert!(p.sso.is_empty());
        assert_eq!(p.access_token, None);
        assert_eq!(p.puuid, None);
    }

    #[test]
    fn tolerates_whitespace_in_wrapped_code() {
        let account = Account::new("id", "Main", "JBSWY3DPEHPK3PXP");
        let code = encode(&account, None);
        let wrapped: String = code
            .as_bytes()
            .chunks(20)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join("\n ");
        assert!(decode(&wrapped).is_some());
    }

    #[test]
    fn rejects_bad_inputs() {
        assert!(decode("").is_none());
        assert!(decode("TOBIRA1-").is_none());
        assert!(decode("TOBIRA1-!!!!").is_none());
        assert!(decode("TOBIRA2-AAAA").is_none());
        // Valid zlib of JSON without a valid seed.
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(br#"{"seed":"!!!"}"#).unwrap();
        let bad = format!("TOBIRA1-{}", URL_SAFE_NO_PAD.encode(enc.finish().unwrap()));
        assert!(decode(&bad).is_none());
    }

    #[test]
    fn decodes_indonesian_free_payload_with_missing_active() {
        let raw = r#"{"seed":"jbsw y3dp-ehpk 3pxp","name":"Akun","sso":{"ssid":"","clid":"c"}}"#;
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(raw.as_bytes()).unwrap();
        let code = format!("TOBIRA1-{}", URL_SAFE_NO_PAD.encode(enc.finish().unwrap()));
        let p = decode(&code).unwrap();
        assert_eq!(p.secret, "JBSWY3DPEHPK3PXP");
        assert_eq!(p.active, None);
        assert_eq!(p.sso.len(), 1);
        assert_eq!(p.sso["clid"], "c");
    }
}
