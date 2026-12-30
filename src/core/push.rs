//! Riot push: FCM registration, the MCS TLS client and Web Push ("aesgcm") decryption.
//!
//! The protocol mirrors the Kotlin implementation: register this device as a Firebase client of
//! Riot's project, keep a blocking MCS connection while Tobira is in the foreground, and decrypt
//! incoming Riot login requests locally before handing them to the UI.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use super::riot;
use super::vault::FcmCredentials;

const CHECKIN_URL: &str = "https://android.clients.google.com/checkin";
const GCM_REGISTER_URL: &str = "https://android.clients.google.com/c2dm/register3";
const FIS_URL: &str = "https://firebaseinstallations.googleapis.com/v1/";
const FCM_REGISTRATION_URL: &str = "https://fcmregistrations.googleapis.com/v1/";

pub const HEARTBEAT_INTERVAL_MS: u64 = 300_000;
pub const HEARTBEAT_ACK_TIMEOUT_MS: u64 = 90_000;
pub const TAG_HEARTBEAT_PING: u8 = 0;
pub const TAG_HEARTBEAT_ACK: u8 = 1;
pub const TAG_LOGIN_REQUEST: u8 = 2;
pub const TAG_LOGIN_RESPONSE: u8 = 3;
pub const TAG_CLOSE: u8 = 4;
pub const TAG_IQ_STANZA: u8 = 7;
pub const TAG_DATA_MESSAGE: u8 = 8;

// ---------------------------------------------------------------------------
// Proto wire format
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct ProtoWriter {
    out: Vec<u8>,
}

impl ProtoWriter {
    pub fn new() -> Self {
        Self::default()
    }

    fn write_varint(&mut self, mut value: u64) {
        loop {
            if value & !0x7F == 0 {
                self.out.push(value as u8);
                return;
            }
            self.out.push(((value & 0x7F) as u8) | 0x80);
            value >>= 7;
        }
    }

    fn tag(&mut self, field: u32, wire: u8) {
        self.write_varint((u64::from(field) << 3) | u64::from(wire));
    }

    pub fn varint(&mut self, field: u32, value: u64) -> &mut Self {
        if value != 0 {
            self.tag(field, 0);
            self.write_varint(value);
        }
        self
    }

    pub fn bool(&mut self, field: u32, value: bool) -> &mut Self {
        if value {
            self.varint(field, 1);
        }
        self
    }

    pub fn bytes(&mut self, field: u32, value: &[u8]) -> &mut Self {
        self.tag(field, 2);
        self.write_varint(value.len() as u64);
        self.out.extend_from_slice(value);
        self
    }

    pub fn string(&mut self, field: u32, value: &str) -> &mut Self {
        self.bytes(field, value.as_bytes())
    }

    pub fn fixed64(&mut self, field: u32, value: u64) -> &mut Self {
        self.tag(field, 1);
        self.out.extend_from_slice(&value.to_le_bytes());
        self
    }

    pub fn message(&mut self, field: u32, value: &ProtoWriter) -> &mut Self {
        self.bytes(field, &value.out)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.out.clone()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtoField {
    pub number: u32,
    pub wire: u8,
    pub int_value: u64,
    pub bytes: Option<Vec<u8>>,
}

impl ProtoField {
    pub fn str(&self) -> String {
        String::from_utf8_lossy(self.bytes.as_deref().unwrap_or(&[])).into_owned()
    }
}

pub fn parse_proto(data: &[u8]) -> Result<Vec<ProtoField>, String> {
    let mut pos = 0usize;
    let end = data.len();
    let mut fields = Vec::new();
    let read_varint = |pos: &mut usize| -> Result<u64, String> {
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            if *pos >= end {
                return Err("truncated protobuf".into());
            }
            let b = data[*pos];
            *pos += 1;
            result |= u64::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
            if shift >= 64 {
                return Err("varint too long".into());
            }
        }
    };
    while pos < end {
        let key = read_varint(&mut pos)?;
        let number = (key >> 3) as u32;
        match (key & 7) as u8 {
            0 => fields.push(ProtoField {
                number,
                wire: 0,
                int_value: read_varint(&mut pos)?,
                bytes: None,
            }),
            1 => {
                if pos + 8 > end {
                    return Err("truncated protobuf".into());
                }
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&data[pos..pos + 8]);
                pos += 8;
                fields.push(ProtoField {
                    number,
                    wire: 1,
                    int_value: u64::from_le_bytes(arr),
                    bytes: None,
                });
            }
            2 => {
                let len = read_varint(&mut pos)? as usize;
                if pos + len > end {
                    return Err("truncated protobuf".into());
                }
                fields.push(ProtoField {
                    number,
                    wire: 2,
                    int_value: 0,
                    bytes: Some(data[pos..pos + len].to_vec()),
                });
                pos += len;
            }
            5 => {
                if pos + 4 > end {
                    return Err("truncated protobuf".into());
                }
                pos += 4;
                fields.push(ProtoField {
                    number,
                    wire: 5,
                    int_value: 0,
                    bytes: None,
                });
            }
            wire => return Err(format!("unsupported wire type {wire}")),
        }
    }
    Ok(fields)
}

// ---------------------------------------------------------------------------
// MCS framing
// ---------------------------------------------------------------------------

pub fn frame_mcs_message(tag: u8, payload: &[u8], include_version: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 8);
    if include_version {
        out.push(41);
    }
    out.push(tag);
    let mut size = payload.len();
    loop {
        if size & !0x7F == 0 {
            out.push(size as u8);
            break;
        }
        out.push(((size & 0x7F) as u8) | 0x80);
        size >>= 7;
    }
    out.extend_from_slice(payload);
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    Timeout,
    Closed,
    Io(String),
    Protocol(String),
}

fn read_byte<R: Read>(input: &mut R) -> Result<u8, FrameError> {
    let mut b = [0u8; 1];
    loop {
        match input.read(&mut b) {
            Ok(0) => return Err(FrameError::Closed),
            Ok(_) => return Ok(b[0]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                return Err(FrameError::Timeout)
            }
            Err(e) => return Err(FrameError::Io(e.to_string())),
        }
    }
}

#[derive(Default)]
pub struct FrameState {
    first_packet: bool,
    pub in_frame: bool,
}

impl FrameState {
    pub fn new() -> Self {
        Self {
            first_packet: true,
            in_frame: false,
        }
    }

    pub fn next<R: Read>(&mut self, input: &mut R) -> Result<(u8, Vec<u8>), FrameError> {
        if self.first_packet {
            let version = read_byte(input)?;
            if version < 38 {
                return Err(FrameError::Protocol(format!(
                    "unsupported MCS version: {version}"
                )));
            }
            self.first_packet = false;
        }
        let tag = read_byte(input)?;
        self.in_frame = true;
        let mut size = 0usize;
        let mut shift = 0u32;
        loop {
            let b = read_byte(input)?;
            size |= usize::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift >= 35 {
                return Err(FrameError::Protocol("MCS varint too long".into()));
            }
        }
        let mut payload = vec![0u8; size];
        let mut off = 0;
        while off < size {
            match input.read(&mut payload[off..]) {
                Ok(0) => return Err(FrameError::Closed),
                Ok(n) => off += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e)
                    if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) =>
                {
                    return Err(FrameError::Timeout)
                }
                Err(e) => return Err(FrameError::Io(e.to_string())),
            }
        }
        self.in_frame = false;
        Ok((tag, payload))
    }
}

// ---------------------------------------------------------------------------
// Web Push aesgcm crypto
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushKeys {
    pub public_key: String,
    pub private_key: String,
    pub auth_secret: String,
}

pub fn b64url_encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn b64url_decode(text: &str) -> Result<Vec<u8>, String> {
    URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|e| format!("bad base64url: {e}"))
}

pub fn generate_keys() -> Result<PushKeys, String> {
    use p256::SecretKey;
    use p256::elliptic_curve::rand_core::OsRng;
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    use p256::pkcs8::EncodePrivateKey;

    let secret = SecretKey::random(&mut OsRng);
    let public = secret.public_key().to_encoded_point(false);
    let pkcs8 = secret
        .to_pkcs8_der()
        .map_err(|e| format!("pkcs8 export failed: {e}"))?;
    let mut auth_secret = [0u8; 16];
    getrandom::getrandom(&mut auth_secret).map_err(|e| format!("random failed: {e}"))?;
    Ok(PushKeys {
        public_key: b64url_encode(public.as_bytes()),
        private_key: b64url_encode(pkcs8.as_bytes()),
        auth_secret: b64url_encode(&auth_secret),
    })
}

/// Extracts a parameter from a Web Push header like `dh=...; p256ecdsa=...` or `salt=...`.
pub fn header_param(header: Option<&str>, name: &str) -> Option<String> {
    let header = header?;
    for part in header.split([';', ',']) {
        let Some(idx) = part.find('=') else { continue };
        if idx == 0 {
            continue;
        }
        if part[..idx].trim().eq_ignore_ascii_case(name) {
            let value = part[idx + 1..].trim();
            return Some(value.trim_matches('"').to_string());
        }
    }
    None
}

fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], length: usize) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(salt).expect("hmac accepts any key size");
    mac.update(ikm);
    let prk = mac.finalize().into_bytes();
    let mut out = Vec::with_capacity(length);
    let mut block: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while out.len() < length {
        let mut mac = Hmac::<Sha256>::new_from_slice(&prk).expect("hmac accepts any key size");
        mac.update(&block);
        mac.update(info);
        mac.update(&[counter]);
        block = mac.finalize().into_bytes().to_vec();
        out.extend_from_slice(&block);
        counter = counter.wrapping_add(1);
    }
    out.truncate(length);
    out
}

fn record_iv(nonce: &[u8; 12], counter: u64) -> [u8; 12] {
    let mut iv = *nonce;
    if counter == 0 {
        return iv;
    }
    let mut mask = 0u64;
    for &b in &nonce[4..12] {
        mask = (mask << 8) | u64::from(b);
    }
    let mixed = mask ^ counter;
    iv[4..12].copy_from_slice(&mixed.to_be_bytes());
    iv
}

pub fn decrypt_web_push(
    keys: &PushKeys,
    crypto_key_header: &str,
    encryption_header: &str,
    raw_data: &[u8],
) -> Result<Vec<u8>, String> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes128Gcm, Nonce};
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    use p256::pkcs8::DecodePrivateKey;
    use p256::{PublicKey, SecretKey};

    let dh = b64url_decode(
        &header_param(Some(crypto_key_header), "dh").ok_or("crypto-key missing dh")?,
    )?;
    let salt = b64url_decode(
        &header_param(Some(encryption_header), "salt").ok_or("encryption missing salt")?,
    )?;
    let auth_secret = b64url_decode(&keys.auth_secret)?;
    let private_bytes = b64url_decode(&keys.private_key)?;
    let private = SecretKey::from_pkcs8_der(&private_bytes)
        .map_err(|e| format!("invalid private key: {e}"))?;
    let our_public = private.public_key().to_encoded_point(false);
    let our_public = our_public.as_bytes();
    let remote = PublicKey::from_sec1_bytes(&dh).map_err(|e| format!("invalid EC public key: {e}"))?;
    if our_public.len() != 65 || dh.len() != 65 {
        return Err("invalid EC public key".into());
    }
    let shared = p256::ecdh::diffie_hellman(private.to_nonzero_scalar(), remote.as_affine());
    let shared = shared.raw_secret_bytes();

    let mut context = Vec::with_capacity(1 + 2 + 65 + 2 + 65);
    context.extend_from_slice(b"P-256\0");
    context.extend_from_slice(&(our_public.len() as u16).to_be_bytes());
    context.extend_from_slice(our_public);
    context.extend_from_slice(&(dh.len() as u16).to_be_bytes());
    context.extend_from_slice(&dh);

    let ikm = hkdf_sha256(
        shared.as_slice(),
        &auth_secret,
        b"Content-Encoding: auth\0",
        32,
    );
    let mut key_info = b"Content-Encoding: aesgcm\0".to_vec();
    key_info.extend_from_slice(&context);
    let key = hkdf_sha256(&ikm, &salt, &key_info, 16);
    let mut nonce_info = b"Content-Encoding: nonce\0".to_vec();
    nonce_info.extend_from_slice(&context);
    let nonce_vec = hkdf_sha256(&ikm, &salt, &nonce_info, 12);
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&nonce_vec);

    let chunk_size = 4096 + 16;
    if raw_data.is_empty() || raw_data.len() % chunk_size == 0 {
        return Err("truncated payload".into());
    }
    let cipher = Aes128Gcm::new_from_slice(&key).map_err(|e| format!("bad key: {e}"))?;
    let mut out = Vec::new();
    let mut counter = 0u64;
    let mut offset = 0usize;
    while offset < raw_data.len() {
        let len = chunk_size.min(raw_data.len() - offset);
        let record = &raw_data[offset..offset + len];
        let iv = record_iv(&nonce, counter);
        let plain = cipher
            .decrypt(Nonce::from_slice(&iv), record)
            .map_err(|_| "decryption failed".to_string())?;
        if plain.len() < 2 {
            return Err("invalid padding".into());
        }
        let pad = (usize::from(plain[0]) << 8) | usize::from(plain[1]);
        if 2 + pad > plain.len() {
            return Err("invalid padding".into());
        }
        if plain[2..2 + pad].iter().any(|&b| b != 0) {
            return Err("invalid padding".into());
        }
        out.extend_from_slice(&plain[2 + pad..]);
        offset += len;
        counter += 1;
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// FCM registration
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterError {
    Checkin,
    GcmRegister,
    FcmInstall,
    FcmRegister,
}

impl RegisterError {
    pub fn message(self) -> &'static str {
        match self {
            RegisterError::Checkin => "Google check-in failed",
            RegisterError::GcmRegister => "GCM registration failed",
            RegisterError::FcmInstall => "Firebase install failed",
            RegisterError::FcmRegister => "FCM registration failed",
        }
    }
}

struct DohResolver;

fn split_netloc(netloc: &str) -> (&str, u16) {
    if let Some(rest) = netloc.strip_prefix('[') {
        if let Some((host, port)) = rest.split_once("]:") {
            return (host, port.parse().unwrap_or(443));
        }
    }
    match netloc.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => {
            (host, port.parse().unwrap_or(443))
        }
        _ => (netloc, 443),
    }
}

fn resolve_via_doh(host: &str, port: u16) -> Vec<SocketAddr> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(8))
        .build();
    let encoded = riot::url_encode(host);
    let urls = [
        format!("https://cloudflare-dns.com/dns-query?name={encoded}&type=A"),
        format!("https://1.1.1.1/dns-query?name={encoded}&type=A"),
        format!("https://dns.google/resolve?name={encoded}&type=A"),
    ];
    for url in urls {
        let Ok(resp) = agent.get(&url).set("accept", "application/dns-json").call() else {
            continue;
        };
        let Ok(text) = resp.into_string() else { continue };
        let Ok(root) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        let Some(answers) = root.get("Answer").and_then(|v| v.as_array()) else { continue };
        let mut out = Vec::new();
        for answer in answers {
            if answer.get("type").and_then(|v| v.as_i64()) != Some(1) {
                continue;
            }
            let Some(ip) = answer.get("data").and_then(|v| v.as_str()) else { continue };
            if let Ok(ip) = ip.trim().parse::<std::net::IpAddr>() {
                out.push(SocketAddr::new(ip, port));
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    Vec::new()
}

impl ureq::Resolver for DohResolver {
    fn resolve(&self, netloc: &str) -> io::Result<Vec<SocketAddr>> {
        let system: Vec<SocketAddr> = netloc
            .to_socket_addrs()
            .map(|iter| iter.collect())
            .unwrap_or_default();
        if system
            .iter()
            .any(|a| !a.ip().is_loopback() && !a.ip().is_unspecified())
        {
            return Ok(system);
        }
        let (host, port) = split_netloc(netloc);
        let resolved = resolve_via_doh(host, port);
        if !resolved.is_empty() {
            return Ok(resolved);
        }
        if !system.is_empty() {
            return Ok(system);
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("cannot resolve {host}"),
        ))
    }
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .resolver(DohResolver)
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(20))
        .timeout_write(Duration::from_secs(20))
        .build()
}

pub fn checkin_payload(android_id: Option<u64>, security_token: Option<u64>) -> Vec<u8> {
    let mut chrome = ProtoWriter::new();
    chrome
        .varint(1, 3) // PLATFORM_LINUX
        .string(2, riot::CHROME_VERSION)
        .varint(3, 1); // CHANNEL_STABLE
    let mut checkin = ProtoWriter::new();
    checkin
        .varint(12, 3) // DEVICE_CHROME_BROWSER
        .message(13, &chrome);
    let mut payload = ProtoWriter::new();
    payload.message(4, &checkin).varint(22, 0).varint(14, 3);
    if let (Some(id), Some(token)) = (android_id, security_token) {
        payload.varint(2, id).fixed64(13, token);
    }
    payload.to_bytes()
}

fn base_request(agent: &ureq::Agent, method: &str, url: &str) -> ureq::Request {
    agent
        .request(method, url)
        .set("X-Android-Package", riot::ANDROID_PACKAGE)
        .set("X-Android-Cert", riot::ANDROID_CERT_SHA1)
}

fn accept_response(result: Result<ureq::Response, ureq::Error>) -> Option<ureq::Response> {
    match result {
        Ok(resp) => Some(resp),
        Err(ureq::Error::Status(_, resp)) => Some(resp),
        Err(_) => None,
    }
}

fn checkin(
    agent: &ureq::Agent,
    mut android_id: Option<u64>,
    mut security_token: Option<u64>,
) -> Option<(u64, u64)> {
    for attempt in 0..3 {
        let payload = checkin_payload(android_id, security_token);
        let req = base_request(agent, "POST", CHECKIN_URL)
            .set("Content-Type", "application/x-protobuf");
        if let Some(resp) = accept_response(req.send_bytes(&payload))
            && (200..300).contains(&resp.status())
        {
            let mut body = Vec::new();
            if resp.into_reader().read_to_end(&mut body).is_ok()
                && let Ok(fields) = parse_proto(&body)
            {
                let new_id = fields
                    .iter()
                    .find(|f| f.number == 7)
                    .map(|f| f.int_value);
                let new_token = fields
                    .iter()
                    .find(|f| f.number == 8)
                    .map(|f| f.int_value);
                if let (Some(id), Some(token)) = (new_id, new_token) {
                    return Some((id, token));
                }
            }
        }
        android_id = None;
        security_token = None;
        if attempt < 2 {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    None
}

struct GcmRegistration {
    token: String,
    app_id: String,
}

fn gcm_register(agent: &ureq::Agent, android_id: u64, security_token: u64) -> Option<GcmRegistration> {
    let app_id = format!("wp:{}#{}", riot::ANDROID_PACKAGE, uuid_v4());
    let aid = android_id.to_string();
    let sec = security_token.to_string();
    let form = format!(
        "app={}&X-subtype={}&device={}&sender={}",
        riot::url_encode(riot::BROWSER_PACKAGE),
        riot::url_encode(&app_id),
        riot::url_encode(&aid),
        riot::url_encode(riot::GCM_SERVER_KEY_B64),
    );
    for attempt in 0..2 {
        let req = base_request(agent, "POST", GCM_REGISTER_URL)
            .set("Authorization", &format!("AidLogin {aid}:{sec}"))
            .set("Content-Type", "application/x-www-form-urlencoded");
        if let Some(resp) = accept_response(req.send_string(&form))
            && let Ok(text) = resp.into_string()
            && !text.contains("Error")
            && let Some((_, token)) = text.split_once('=')
        {
            let token = token.trim();
            if !token.is_empty() {
                return Some(GcmRegistration {
                    token: token.to_string(),
                    app_id: app_id.clone(),
                });
            }
        }
        if attempt == 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    None
}

struct FcmInstallation {
    auth_token: String,
    refresh_token: String,
    fid: String,
}

fn fcm_install(agent: &ureq::Agent) -> Option<FcmInstallation> {
    let mut fid_bytes = [0u8; 17];
    getrandom::getrandom(&mut fid_bytes).ok()?;
    fid_bytes[0] = 0x70 + (fid_bytes[0] % 0x10);
    let fid = STANDARD.encode(fid_bytes);
    let heartbeat = STANDARD.encode(br#"{"heartbeats":[],"version":2}"#);
    let body = serde_json::json!({
        "appId": riot::FIREBASE_APP_ID,
        "authVersion": riot::AUTH_VERSION,
        "fid": fid,
        "sdkVersion": riot::SDK_VERSION,
    })
    .to_string();
    let url = format!(
        "{FIS_URL}projects/{}/installations",
        riot::FIREBASE_PROJECT_ID
    );
    let req = base_request(agent, "POST", &url)
        .set("Content-Type", "application/json; charset=utf-8")
        .set("x-firebase-client", &heartbeat)
        .set("x-goog-api-key", riot::FIREBASE_API_KEY);
    let resp = accept_response(req.send_string(&body))?;
    if !(200..300).contains(&resp.status()) {
        return None;
    }
    let text = resp.into_string().ok()?;
    let root: serde_json::Value = serde_json::from_str(&text).ok()?;
    let auth_token = root
        .get("authToken")?
        .get("token")?
        .as_str()?
        .to_string();
    let refresh_token = root
        .get("refreshToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let new_fid = root
        .get("fid")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(fid);
    Some(FcmInstallation {
        auth_token,
        refresh_token,
        fid: new_fid,
    })
}

fn fcm_register(
    agent: &ureq::Agent,
    gcm_token: &str,
    installation_token: &str,
    keys: &PushKeys,
) -> Option<String> {
    let web = serde_json::json!({
        "applicationPubKey": serde_json::Value::Null,
        "auth": keys.auth_secret,
        "endpoint": format!("https://fcm.googleapis.com/fcm/send/{gcm_token}"),
        "p256dh": keys.public_key,
    });
    let body = serde_json::json!({ "web": web }).to_string();
    let url = format!(
        "{FCM_REGISTRATION_URL}projects/{}/registrations",
        riot::FIREBASE_PROJECT_ID
    );
    let req = base_request(agent, "POST", &url)
        .set("Content-Type", "application/json; charset=utf-8")
        .set("x-goog-api-key", riot::FIREBASE_API_KEY)
        .set("x-goog-firebase-installations-auth", installation_token);
    let resp = accept_response(req.send_string(&body))?;
    if !(200..300).contains(&resp.status()) {
        return None;
    }
    let text = resp.into_string().ok()?;
    let token = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|root| root.get("token").and_then(|v| v.as_str()).map(str::to_string))
        .filter(|s| !s.is_empty());
    Some(token.unwrap_or_else(|| gcm_token.to_string()))
}

/// Registers this device as a Firebase client of Riot's project. Blocking.
pub fn register_fcm() -> Result<FcmCredentials, RegisterError> {
    let agent = http_agent();
    let (android_id, security_token) =
        checkin(&agent, None, None).ok_or(RegisterError::Checkin)?;
    let gcm = gcm_register(&agent, android_id, security_token).ok_or(RegisterError::GcmRegister)?;
    let keys = generate_keys().map_err(|_| RegisterError::FcmInstall)?;
    let install = fcm_install(&agent).ok_or(RegisterError::FcmInstall)?;
    let fcm_token = fcm_register(&agent, &gcm.token, &install.auth_token, &keys)
        .ok_or(RegisterError::FcmRegister)?;
    let _ = (install.refresh_token, install.fid);
    Ok(FcmCredentials {
        public_key: keys.public_key,
        private_key: keys.private_key,
        auth_secret: keys.auth_secret,
        app_id: gcm.app_id,
        android_id: android_id.to_string(),
        security_token: security_token.to_string(),
        gcm_token: gcm.token,
        fcm_token,
    })
}

// ---------------------------------------------------------------------------
// MCS push client
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct PushStop {
    stopped: Arc<AtomicBool>,
    socket: Arc<Mutex<Option<TcpStream>>>,
}

impl PushStop {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Ok(guard) = self.socket.lock()
            && let Some(stream) = guard.as_ref()
        {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}

pub struct FcmPushClient {
    creds: FcmCredentials,
    persistent_ids: VecDeque<String>,
    stopped: Arc<AtomicBool>,
    socket: Arc<Mutex<Option<TcpStream>>>,
}

fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

impl FcmPushClient {
    pub fn new(creds: FcmCredentials, initial_persistent_ids: Vec<String>) -> Self {
        FcmPushClient {
            creds,
            persistent_ids: initial_persistent_ids.into(),
            stopped: Arc::new(AtomicBool::new(false)),
            socket: Arc::new(Mutex::new(None)),
        }
    }

    pub fn stop_handle(&self) -> PushStop {
        PushStop {
            stopped: Arc::clone(&self.stopped),
            socket: Arc::clone(&self.socket),
        }
    }

    pub fn run(
        &mut self,
        mut on_push: impl FnMut(BTreeMap<String, String>, &str),
        mut on_state: impl FnMut(&str),
        mut on_persistent_ids: impl FnMut(&[String]),
    ) {
        let mut backoff_ms = 2_000u64;
        while !self.stop_handle().is_stopped() {
            match self.connect_and_listen(&mut on_push, &mut on_state, &mut on_persistent_ids) {
                Ok(()) => backoff_ms = 2_000,
                Err(err) => {
                    if self.stop_handle().is_stopped() {
                        break;
                    }
                    let _ = err;
                    on_state("reconnecting");
                }
            }
            self.clear_socket();
            if self.stop_handle().is_stopped() {
                break;
            }
            self.sleep(backoff_ms);
            backoff_ms = (backoff_ms * 2).min(30_000);
        }
        self.clear_socket();
    }

    fn sleep(&self, total_ms: u64) {
        let deadline = Instant::now() + Duration::from_millis(total_ms);
        while Instant::now() < deadline {
            if self.stop_handle().is_stopped() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100).min(deadline - Instant::now()));
        }
    }

    fn clear_socket(&self) {
        if let Ok(mut guard) = self.socket.lock()
            && let Some(stream) = guard.take()
        {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn connect_socket(&self) -> Result<TcpStream, String> {
        let stop = self.stop_handle();
        let mut last_err = String::from("MCS unreachable");
        for port_text in riot::MCS_PORTS.split(',') {
            let Some(port) = port_text.trim().parse::<u16>().ok() else {
                continue;
            };
            let addrs: Vec<SocketAddr> = (riot::MCS_HOST, port)
                .to_socket_addrs()
                .map(|iter| iter.collect())
                .unwrap_or_default();
            for addr in addrs {
                match TcpStream::connect_timeout(&addr, Duration::from_secs(15)) {
                    Ok(stream) => {
                        let _ = stream.set_nodelay(true);
                        if stop.is_stopped() {
                            return Err("MCS connection closed".into());
                        }
                        if let Ok(mut guard) = self.socket.lock() {
                            *guard = Some(stream.try_clone().map_err(|e| e.to_string())?);
                        }
                        return Ok(stream);
                    }
                    Err(e) => last_err = e.to_string(),
                }
            }
        }
        Err(last_err)
    }

    fn connect_and_listen(
        &mut self,
        on_push: &mut impl FnMut(BTreeMap<String, String>, &str),
        on_state: &mut impl FnMut(&str),
        on_persistent_ids: &mut impl FnMut(&[String]),
    ) -> Result<(), String> {
        use rustls::pki_types::ServerName;

        let config = tls_config()?;
        let tcp = self.connect_socket()?;
        let server_name = ServerName::try_from(riot::MCS_HOST).map_err(|e| e.to_string())?;
        let conn = rustls::ClientConnection::new(config, server_name).map_err(|e| e.to_string())?;
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        tls.sock
            .set_write_timeout(Some(Duration::from_secs(20)))
            .map_err(|e| e.to_string())?;
        tls.sock
            .set_read_timeout(Some(Duration::from_secs(20)))
            .map_err(|e| e.to_string())?;
        while tls.conn.is_handshaking() {
            tls.conn
                .complete_io(&mut tls.sock)
                .map_err(|e| format!("MCS handshake failed: {e}"))?;
            if self.stop_handle().is_stopped() {
                return Err("MCS connection closed".into());
            }
        }
        let _ = tls
            .sock
            .set_read_timeout(Some(Duration::from_millis(HEARTBEAT_INTERVAL_MS)));
        on_state("connecting");

        let mut frames = FrameState::new();
        let mut first_outgoing = true;
        let mut send = |tls: &mut rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
                        tag: u8,
                        payload: &[u8]|
         -> Result<(), String> {
            let bytes = frame_mcs_message(tag, payload, first_outgoing);
            first_outgoing = false;
            tls.write_all(&bytes).map_err(|e| e.to_string())?;
            tls.flush().map_err(|e| e.to_string())
        };

        let id_u64 = self.creds.android_id.parse::<u64>().unwrap_or(0);
        let mut node = ProtoWriter::new();
        node.string(1, "new_vc").string(2, "1");
        let mut caps = ProtoWriter::new();
        caps.string(1, "")
            .bool(2, true)
            .varint(3, HEARTBEAT_INTERVAL_MS);
        let mut login = ProtoWriter::new();
        login
            .string(1, riot::CHROME_VERSION)
            .string(2, "mcs.android.com")
            .string(3, &self.creds.android_id)
            .string(4, &self.creds.android_id)
            .string(5, &self.creds.security_token)
            .string(6, &format!("android-{id_u64:x}"))
            .message(8, &node);
        for pid in &self.persistent_ids {
            login.string(10, pid);
        }
        login
            .message(13, &caps)
            .bool(14, true)
            .varint(16, 2)
            .varint(17, 1);
        send(&mut tls, TAG_LOGIN_REQUEST, &login.to_bytes())?;

        let mut input_stream_id: u64 = 0;
        let mut last_reported_stream_id: i64 = -1;
        let mut heartbeat_sent_at: Option<Instant> = None;
        let mut logged_in = false;

        while !self.stop_handle().is_stopped() {
            let next = frames.next(&mut tls);
            let (tag, payload) = match next {
                Ok(v) => v,
                Err(FrameError::Timeout) => {
                    if frames.in_frame {
                        return Err("MCS frame timed out".into());
                    }
                    if heartbeat_sent_at.is_some() {
                        return Err("MCS heartbeat timed out".into());
                    }
                    let mut ping = ProtoWriter::new();
                    if last_reported_stream_id != input_stream_id as i64 {
                        ping.varint(2, input_stream_id);
                        last_reported_stream_id = input_stream_id as i64;
                    }
                    send(&mut tls, TAG_HEARTBEAT_PING, &ping.to_bytes())?;
                    heartbeat_sent_at = Some(Instant::now());
                    tls.sock
                        .set_read_timeout(Some(Duration::from_millis(HEARTBEAT_ACK_TIMEOUT_MS)))
                        .map_err(|e| e.to_string())?;
                    continue;
                }
                Err(err) => return Err(format!("MCS read failed: {err:?}")),
            };
            if heartbeat_sent_at.take().is_some() {
                tls.sock
                    .set_read_timeout(Some(Duration::from_millis(HEARTBEAT_INTERVAL_MS)))
                    .map_err(|e| e.to_string())?;
            }
            match tag {
                TAG_HEARTBEAT_PING => {
                    input_stream_id += 1;
                    let mut ack = ProtoWriter::new();
                    if last_reported_stream_id != input_stream_id as i64 {
                        ack.varint(2, input_stream_id);
                        last_reported_stream_id = input_stream_id as i64;
                    }
                    send(&mut tls, TAG_HEARTBEAT_ACK, &ack.to_bytes())?;
                }
                TAG_HEARTBEAT_ACK => input_stream_id += 1,
                TAG_LOGIN_RESPONSE => {
                    input_stream_id += 1;
                    let fields = parse_proto(&payload).map_err(|e| e)?;
                    if fields.iter().any(|f| f.number == 3) {
                        return Err("MCS login rejected".into());
                    }
                    logged_in = true;
                    self.persistent_ids.clear();
                    on_persistent_ids(&[]);
                    on_state("connected");
                }
                TAG_CLOSE => return Err("MCS closed by server".into()),
                TAG_IQ_STANZA => input_stream_id += 1,
                TAG_DATA_MESSAGE => {
                    input_stream_id += 1;
                    if logged_in {
                        let outbound = handle_data_message(
                            &payload,
                            &self.creds,
                            &mut self.persistent_ids,
                            on_push,
                            on_persistent_ids,
                        );
                        for (tag, payload) in outbound {
                            send(&mut tls, tag, &payload)?;
                        }
                    }
                }
                _ => input_stream_id += 1,
            }
        }
        Ok(())
    }
}

fn handle_data_message(
    payload: &[u8],
    creds: &FcmCredentials,
    persistent_ids: &mut VecDeque<String>,
    on_push: &mut impl FnMut(BTreeMap<String, String>, &str),
    on_persistent_ids: &mut impl FnMut(&[String]),
) -> Vec<(u8, Vec<u8>)> {
    let mut outbound = Vec::new();
    let Ok(fields) = parse_proto(payload) else {
        return outbound;
    };
    let mut persistent_id = String::new();
    let mut raw_data: Vec<u8> = Vec::new();
    let mut app_data: BTreeMap<String, String> = BTreeMap::new();
    for field in &fields {
        match field.number {
            7 => {
                let Some(bytes) = field.bytes.as_deref() else { continue };
                let Ok(sub) = parse_proto(bytes) else { continue };
                let mut key = String::new();
                let mut value = String::new();
                for x in &sub {
                    if x.number == 1 {
                        key = x.str();
                    }
                    if x.number == 2 {
                        value = x.str();
                    }
                }
                if !key.is_empty() {
                    app_data.insert(key, value);
                }
            }
            9 => persistent_id = field.str(),
            21 => raw_data = field.bytes.clone().unwrap_or_default(),
            _ => {}
        }
    }

    if !persistent_id.is_empty() {
        let mut ack = ProtoWriter::new();
        let mut inner = ProtoWriter::new();
        inner.string(1, &persistent_id);
        let mut sub = ProtoWriter::new();
        sub.varint(1, 12).bytes(2, &inner.to_bytes());
        ack.varint(2, 1).string(3, "").message(7, &sub);
        outbound.push((TAG_IQ_STANZA, ack.to_bytes()));
        persistent_ids.push_back(persistent_id.clone());
        while persistent_ids.len() > 256 {
            persistent_ids.pop_front();
        }
        on_persistent_ids(persistent_ids.make_contiguous());
    }

    if app_data.get("message_type").map(String::as_str) == Some("deleted_messages") {
        return outbound;
    }
    if raw_data.is_empty() {
        return outbound;
    }
    let Some(crypto_key) = app_data.get("crypto-key") else {
        return outbound;
    };
    let Some(encryption) = app_data.get("encryption") else {
        return outbound;
    };
    let keys = PushKeys {
        public_key: creds.public_key.clone(),
        private_key: creds.private_key.clone(),
        auth_secret: creds.auth_secret.clone(),
    };
    let Ok(plain) = decrypt_web_push(&keys, crypto_key, encryption, &raw_data) else {
        return outbound;
    };
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(&plain) else {
        return outbound;
    };
    let data_obj = match root.get("data") {
        Some(v) if v.is_object() => v,
        _ => &root,
    };
    let mut data = BTreeMap::new();
    if let Some(obj) = data_obj.as_object() {
        for (k, v) in obj {
            match v {
                serde_json::Value::String(s) => {
                    data.insert(k.clone(), s.clone());
                }
                serde_json::Value::Number(n) => {
                    data.insert(k.clone(), n.to_string());
                }
                serde_json::Value::Bool(b) => {
                    data.insert(k.clone(), b.to_string());
                }
                _ => {}
            }
        }
    }
    if !data.is_empty() {
        on_push(data, &persistent_id);
    }
    outbound
}

// ---------------------------------------------------------------------------
// Responder helpers
// ---------------------------------------------------------------------------

pub fn find_push_account<'a>(
    vault: &'a super::vault::VaultData,
    puuid: Option<&str>,
) -> Option<&'a super::vault::Account> {
    let puuid = puuid.filter(|p| !p.is_empty())?;
    vault
        .accounts
        .iter()
        .find(|a| a.puuid.as_deref() == Some(puuid))
        .or_else(|| {
            vault.accounts.iter().find(|a| {
                vault
                    .sessions
                    .get(&a.id)
                    .and_then(|s| s.puuid.as_deref())
                    == Some(puuid)
            })
        })
}

pub fn is_push_stale(data: &BTreeMap<String, String>, now_ms: i64) -> bool {
    let Some(attempted) = data
        .get("attempted_at")
        .and_then(|v| v.parse::<i64>().ok())
    else {
        return false;
    };
    now_ms - attempted > 180_000
}

pub fn push_display_name(data: &BTreeMap<String, String>, fallback: &str, default_name: &str) -> String {
    let game = data
        .get("riot_id_game_name")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let tag = data
        .get("riot_id_tag_line")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    match (game, tag) {
        (Some(g), Some(t)) => format!("{g}#{t}"),
        (Some(g), None) => g.to_string(),
        _ => {
            if fallback.trim().is_empty() {
                default_name.to_string()
            } else {
                fallback.to_string()
            }
        }
    }
}

/// Formats `attempted_at` (epoch milliseconds) as local `HH:mm`.
pub fn push_time(attempted_at: Option<&String>) -> Option<String> {
    let ms = attempted_at?.trim().parse::<i64>().ok()?;
    let t = rune::LocalTime::at(ms);
    Some(format!("{:02}:{:02}", t.hour, t.minute))
}

/// Parses the push geolocation, returning None when absent, invalid or both zero.
pub fn push_coords(data: &BTreeMap<String, String>) -> Option<(f64, f64)> {
    let lat = data.get("geolocation_latitude")?.trim().parse::<f64>().ok()?;
    let lon = data.get("geolocation_longitude")?.trim().parse::<f64>().ok()?;
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    Some((lat, lon))
}

pub fn format_coords(lat: f64, lon: f64) -> String {
    format!("{lat:.3}, {lon:.3}")
}

/// Formats latitude/longitude with three decimals, or None when absent or both zero.
pub fn push_location(data: &BTreeMap<String, String>) -> Option<String> {
    push_coords(data).map(|(lat, lon)| format_coords(lat, lon))
}

pub fn respond_push(
    data: &BTreeMap<String, String>,
    seed_base32: &str,
    approve: bool,
    now_seconds: i64,
) -> Result<(), &'static str> {
    let puuid = data.get("puuid").map(String::as_str).filter(|s| !s.is_empty());
    let suuid = data.get("suuid").map(String::as_str).filter(|s| !s.is_empty());
    let cluster = data.get("cluster").map(String::as_str).filter(|s| !s.is_empty());
    let (Some(puuid), Some(suuid), Some(cluster)) = (puuid, suuid, cluster) else {
        return Err("incomplete");
    };
    if riot::respond_mfa(suuid, cluster, puuid, seed_base32, approve, now_seconds) {
        Ok(())
    } else {
        Err("failed")
    }
}

fn uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    let _ = getrandom::getrandom(&mut bytes);
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes128Gcm, Nonce};
    use p256::SecretKey;
    use p256::elliptic_curve::rand_core::OsRng;
    use p256::elliptic_curve::sec1::ToEncodedPoint;

    fn encrypt_for_test(keys: &PushKeys, plain: &[u8]) -> (String, String, Vec<u8>) {
        let our_public = b64url_decode(&keys.public_key).unwrap();
        let server_private = SecretKey::random(&mut OsRng);
        let server_public = server_private.public_key().to_encoded_point(false);
        let server_public = server_public.as_bytes();
        let peer = p256::PublicKey::from_sec1_bytes(&our_public).unwrap();
        let shared = p256::ecdh::diffie_hellman(server_private.to_nonzero_scalar(), peer.as_affine());
        let auth_secret = b64url_decode(&keys.auth_secret).unwrap();
        let mut context = Vec::new();
        context.extend_from_slice(b"P-256\0");
        context.extend_from_slice(&(our_public.len() as u16).to_be_bytes());
        context.extend_from_slice(&our_public);
        context.extend_from_slice(&(server_public.len() as u16).to_be_bytes());
        context.extend_from_slice(server_public);
        let ikm = hkdf_sha256(shared.raw_secret_bytes().as_slice(), &auth_secret, b"Content-Encoding: auth\0", 32);
        let salt = [3u8; 16];
        let mut key_info = b"Content-Encoding: aesgcm\0".to_vec();
        key_info.extend_from_slice(&context);
        let key = hkdf_sha256(&ikm, &salt, &key_info, 16);
        let mut nonce_info = b"Content-Encoding: nonce\0".to_vec();
        nonce_info.extend_from_slice(&context);
        let nonce_vec = hkdf_sha256(&ikm, &salt, &nonce_info, 12);
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&nonce_vec);
        let cipher = Aes128Gcm::new_from_slice(&key).unwrap();

        // Non-final records are padded to the full plaintext record size (4096) with the 2-byte
        // pad-length header; the final record must stay strictly shorter than that.
        let capacity = 4093usize;
        let total = plain.len().div_ceil(capacity);
        let mut raw = Vec::new();
        for (index, chunk) in plain.chunks(capacity).enumerate() {
            let pad_len = if index + 1 < total { 1 } else { 0 };
            let mut block = Vec::with_capacity(2 + pad_len + chunk.len());
            block.extend_from_slice(&(pad_len as u16).to_be_bytes());
            block.resize(2 + pad_len, 0);
            block.extend_from_slice(chunk);
            let iv = record_iv(&nonce, index as u64);
            let encrypted = cipher.encrypt(Nonce::from_slice(&iv), block.as_slice()).unwrap();
            raw.extend_from_slice(&encrypted);
        }
        let crypto_key = format!("dh={}", b64url_encode(server_public));
        let encryption = format!("salt={}", b64url_encode(&salt));
        (crypto_key, encryption, raw)
    }

    #[test]
    fn proto_writer_reader_round_trip() {
        let mut inner = ProtoWriter::new();
        inner.string(1, "hello").varint(2, 300);
        let mut msg = ProtoWriter::new();
        msg.string(2, "mcs").message(8, &inner).bool(14, true).fixed64(13, 0x0102030405060708);
        let fields = parse_proto(&msg.to_bytes()).unwrap();
        assert_eq!(fields[0].number, 2);
        assert_eq!(fields[0].str(), "mcs");
        assert_eq!(fields[1].number, 8);
        let nested = parse_proto(fields[1].bytes.as_deref().unwrap()).unwrap();
        assert_eq!(nested[0].str(), "hello");
        assert_eq!(nested[1].int_value, 300);
        assert_eq!(fields[2].number, 14);
        assert_eq!(fields[2].int_value, 1);
        assert_eq!(fields[3].number, 13);
        assert_eq!(fields[3].int_value, 0x0102030405060708);
        assert!(parse_proto(&[0x0a, 0x05, 1]).is_err());
    }

    #[test]
    fn checkin_payload_has_expected_shape() {
        let fresh = checkin_payload(None, None);
        let fields = parse_proto(&fresh).unwrap();
        assert!(fields.iter().any(|f| f.number == 4 && f.wire == 2));
        assert!(fields.iter().any(|f| f.number == 14 && f.int_value == 3));
        assert!(!fields.iter().any(|f| f.number == 2));
        let resumed = checkin_payload(Some(123), Some(456));
        let fields = parse_proto(&resumed).unwrap();
        assert!(fields.iter().any(|f| f.number == 2 && f.int_value == 123));
        assert!(fields.iter().any(|f| f.number == 13 && f.int_value == 456));
    }

    #[test]
    fn mcs_framing_round_trip_and_version_check() {
        let framed = frame_mcs_message(TAG_LOGIN_REQUEST, b"abc", true);
        assert_eq!(framed, vec![41, 2, 3, b'a', b'b', b'c']);
        let mut state = FrameState::new();
        let mut input = &framed[..];
        let (tag, payload) = state.next(&mut input).unwrap();
        assert_eq!(tag, 2);
        assert_eq!(payload, b"abc");
        let mut bad = &[37u8, 2, 0][..];
        assert!(matches!(FrameState::new().next(&mut bad), Err(FrameError::Protocol(_))));
        let mut eof: &[u8] = &[];
        assert!(matches!(FrameState::new().next(&mut eof), Err(FrameError::Closed)));
    }

    #[test]
    fn header_param_parses_web_push_headers() {
        assert_eq!(
            header_param(Some("dh=abc; p256ecdsa=xyz"), "DH").as_deref(),
            Some("abc")
        );
        assert_eq!(header_param(Some("salt=\"s1\""), "salt").as_deref(), Some("s1"));
        assert_eq!(header_param(None, "salt"), None);
        assert_eq!(header_param(Some("noseparator"), "salt"), None);
    }

    #[test]
    fn web_push_generate_keys_shape() {
        let keys = generate_keys().unwrap();
        assert_eq!(b64url_decode(&keys.public_key).unwrap().len(), 65);
        assert_eq!(b64url_decode(&keys.auth_secret).unwrap().len(), 16);
        assert!(b64url_decode(&keys.private_key).unwrap().len() > 100);
        assert!(!keys.public_key.contains('='));
    }

    #[test]
    fn web_push_decrypts_single_and_multiple_records() {
        let keys = generate_keys().unwrap();
        let plain = br#"{"data":{"puuid":"p1","suuid":"s1","cluster":"eu","attempted_at":"1700000000000"}}"#;
        let (crypto_key, encryption, raw) = encrypt_for_test(&keys, plain);
        let decoded = decrypt_web_push(&keys, &crypto_key, &encryption, &raw).unwrap();
        assert_eq!(decoded, plain);

        let long: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        let (crypto_key, encryption, raw) = encrypt_for_test(&keys, &long);
        assert!(raw.len() > 4096 + 16);
        let decoded = decrypt_web_push(&keys, &crypto_key, &encryption, &raw).unwrap();
        assert_eq!(decoded, long);

        // Wrong auth secret fails.
        let mut wrong = keys.clone();
        wrong.auth_secret = b64url_encode(&[9u8; 16]);
        assert!(decrypt_web_push(&wrong, &crypto_key, &encryption, &raw).is_err());
    }

    #[test]
    fn data_message_decrypts_and_acks_persistent_id() {
        let keys = generate_keys().unwrap();
        let creds = FcmCredentials {
            public_key: keys.public_key.clone(),
            private_key: keys.private_key.clone(),
            auth_secret: keys.auth_secret.clone(),
            app_id: "wp:test#1".into(),
            android_id: "1".into(),
            security_token: "2".into(),
            gcm_token: "g".into(),
            fcm_token: "f".into(),
        };
        let json = br#"{"data":{"puuid":"p1","suuid":"s1","cluster":"eu","attempted_at":"1700000000000"}}"#;
        let (crypto_key, encryption, raw) = encrypt_for_test(&keys, json);

        let mut app = ProtoWriter::new();
        let mut kv = ProtoWriter::new();
        kv.string(1, "crypto-key").string(2, &crypto_key);
        app.message(7, &kv);
        let mut kv = ProtoWriter::new();
        kv.string(1, "encryption").string(2, &encryption);
        app.message(7, &kv);
        let mut payload = app.to_bytes();
        let mut pid = ProtoWriter::new();
        pid.string(9, "pid-1");
        payload.extend_from_slice(&pid.to_bytes());
        let mut raw_field = ProtoWriter::new();
        raw_field.bytes(21, &raw);
        payload.extend_from_slice(&raw_field.to_bytes());

        let mut persistent = VecDeque::new();
        let mut pushed: Vec<BTreeMap<String, String>> = Vec::new();
        let mut reported: Vec<Vec<String>> = Vec::new();
        let outbound = handle_data_message(
            &payload,
            &creds,
            &mut persistent,
            &mut |data, _| pushed.push(data),
            &mut |ids| reported.push(ids.to_vec()),
        );
        assert_eq!(pushed.len(), 1);
        assert_eq!(pushed[0].get("puuid").map(String::as_str), Some("p1"));
        assert_eq!(pushed[0].get("cluster").map(String::as_str), Some("eu"));
        assert_eq!(reported, vec![vec!["pid-1".to_string()]]);
        assert_eq!(outbound.len(), 1);
        assert_eq!(outbound[0].0, TAG_IQ_STANZA);
        let ack = parse_proto(&outbound[0].1).unwrap();
        assert!(ack.iter().any(|f| f.number == 2 && f.int_value == 1));
        assert!(ack.iter().any(|f| f.number == 7));
    }

    #[test]
    fn responder_helpers_match_kotlin() {
        use crate::core::vault::{Account, RiotSession, VaultData};
        let mut vault = VaultData::default();
        vault.accounts.push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        let mut session = RiotSession::new("a1", BTreeMap::new());
        session.puuid = Some("p1".into());
        vault.sessions.insert("a1".into(), session);
        assert_eq!(find_push_account(&vault, Some("p1")).map(|a| a.id.as_str()), Some("a1"));
        assert!(find_push_account(&vault, Some("")).is_none());
        assert!(find_push_account(&vault, None).is_none());
        let mut data = BTreeMap::new();
        data.insert("attempted_at".into(), "1000".into());
        assert!(!is_push_stale(&data, 1000 + 180_000));
        assert!(is_push_stale(&data, 1000 + 180_001));
        assert!(!is_push_stale(&BTreeMap::new(), 0));
        data.insert("riot_id_game_name".into(), "Faker".into());
        data.insert("riot_id_tag_line".into(), "KR1".into());
        assert_eq!(push_display_name(&data, "Fallback", "Riot"), "Faker#KR1");
        data.remove("riot_id_tag_line");
        assert_eq!(push_display_name(&data, "Fallback", "Riot"), "Faker");
        let empty = BTreeMap::new();
        assert_eq!(push_display_name(&empty, " ", "Riot account"), "Riot account");
        data.insert("geolocation_latitude".into(), "-6.2".into());
        data.insert("geolocation_longitude".into(), "106.8".into());
        assert_eq!(push_coords(&data), Some((-6.2, 106.8)));
        assert_eq!(push_location(&data).as_deref(), Some("-6.200, 106.800"));
        data.insert("geolocation_latitude".into(), "0".into());
        data.insert("geolocation_longitude".into(), "0".into());
        assert!(push_coords(&data).is_none());
        assert!(push_location(&data).is_none());
        data.insert("geolocation_latitude".into(), "91".into());
        data.insert("geolocation_longitude".into(), "106.8".into());
        assert!(push_coords(&data).is_none());
        assert!(push_time(None).is_none());
        assert!(push_time(Some(&"not-a-number".to_string())).is_none());
        assert!(push_time(Some(&"1700000000000".to_string())).is_some());
    }

    #[test]
    fn respond_push_validates_request_data() {
        let data = BTreeMap::new();
        assert_eq!(respond_push(&data, "JBSWY3DPEHPK3PXP", true, 0), Err("incomplete"));
        let mut data = BTreeMap::new();
        data.insert("puuid".into(), "p".into());
        data.insert("suuid".into(), "s".into());
        data.insert("cluster".into(), "eu".into());
        // Network call is not exercised here; junk seed fails TOTP generation and reports failed.
        assert_eq!(respond_push(&data, "!!!not-base32!!!", true, 0), Err("failed"));
    }
}
