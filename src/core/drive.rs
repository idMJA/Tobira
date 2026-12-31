//! Google Drive `appDataFolder` backup storage and installed-app OAuth.
//!
//! The REST side only needs the single `drive.appdata` scope. Authorization uses the standard
//! installed-application loopback flow with PKCE: the app opens the consent URL in the system
//! browser, waits on a short-lived loopback listener, exchanges the code, and keeps the refresh
//! token for silent background sync.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const FILE_NAME: &str = "tobira-backup.tobira";
pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
pub const DRIVE_API: &str = "https://www.googleapis.com/drive/v3";
pub const DRIVE_UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3";
pub const ABOUT_URL: &str = "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)";
const DEFAULT_AUTH_URI: &str = "https://accounts.google.com/o/oauth2/auth";
const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
const EMBEDDED_CLIENT_JSON: Option<&str> = option_env!("TOBIRA_GOOGLE_OAUTH_JSON");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriveError {
    Unauthorized,
    Cancelled,
    NotFound,
    Network(String),
    Http { status: u16, message: String },
    Config(String),
}

impl DriveError {
    pub fn message(&self) -> String {
        match self {
            DriveError::Unauthorized => "Google Drive authorization expired".into(),
            DriveError::Cancelled => "Google authorization was cancelled".into(),
            DriveError::NotFound => "Backup not found".into(),
            DriveError::Network(e) => format!("Network error: {e}"),
            DriveError::Http { status, message } => format!("HTTP {status}: {message}"),
            DriveError::Config(e) => format!("Drive is not configured: {e}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct OAuthClient {
    pub client_id: String,
    pub client_secret: String,
    pub auth_uri: String,
    pub token_uri: String,
}

impl OAuthClient {
    /// Reads the Google "installed" OAuth client JSON.
    pub fn parse(json: &str) -> Option<Self> {
        let root: Value = serde_json::from_str(json).ok()?;
        let obj = root
            .get("installed")
            .or_else(|| root.get("web"))
            .unwrap_or(&root);
        let client_id = obj.get("client_id")?.as_str()?.trim().to_string();
        let client_secret = obj
            .get("client_secret")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if client_id.is_empty() {
            return None;
        }
        let auth_uri = obj
            .get("auth_uri")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_AUTH_URI)
            .to_string();
        let token_uri = obj
            .get("token_uri")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_TOKEN_URI)
            .to_string();
        Some(OAuthClient {
            client_id,
            client_secret,
            auth_uri,
            token_uri,
        })
    }

    /// Finds the OAuth client from the environment, the app's config directory, or the build.
    pub fn load() -> Option<Self> {
        if let Ok(text) = std::env::var("TOBIRA_GOOGLE_OAUTH_JSON") {
            if let Some(client) = Self::parse(&text) {
                return Some(client);
            }
        }
        Self::candidate_paths()
            .into_iter()
            .find_map(|path| {
                std::fs::read_to_string(path)
                    .ok()
                    .and_then(|text| Self::parse(&text))
            })
            .or_else(|| EMBEDDED_CLIENT_JSON.and_then(Self::parse))
    }

    fn candidate_paths() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        if let Some(path) = std::env::var_os("TOBIRA_GOOGLE_OAUTH").filter(|v| !v.is_empty()) {
            paths.push(PathBuf::from(path));
        }
        if let Some(dirs) = rune::dirs::AppDirs::new("moe.mja.tobira") {
            paths.push(dirs.config().join("google-oauth.json"));
        }
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            paths.push(PathBuf::from(&home).join(".config/tobira/google-oauth.json"));
            paths.push(PathBuf::from(&home).join(".config/moe.mja.tobira/google-oauth.json"));
        }
        paths
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DriveAuth {
    pub refresh_token: String,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub expires_at_ms: i64,
    #[serde(default)]
    pub email: Option<String>,
}

impl DriveAuth {
    pub fn from_tokens(
        tokens: &TokenResponse,
        previous_refresh: Option<&str>,
        now_ms: i64,
    ) -> Option<Self> {
        let refresh_token = tokens
            .refresh_token
            .clone()
            .filter(|t| !t.is_empty())
            .or_else(|| previous_refresh.map(str::to_string))?;
        let expires_in = tokens.expires_in.unwrap_or(3600);
        Some(DriveAuth {
            refresh_token,
            access_token: Some(tokens.access_token.clone()),
            expires_at_ms: now_ms.saturating_add(expires_in as i64 * 1000 - 60_000),
            email: None,
        })
    }

    pub fn access_token_valid(&self, now_ms: i64) -> bool {
        self.access_token.as_deref().is_some_and(|t| !t.is_empty()) && now_ms < self.expires_at_ms
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .timeout_write(Duration::from_secs(30))
        .build()
}

pub fn random_bytes(n: usize) -> Result<Vec<u8>, DriveError> {
    let mut buf = vec![0u8; n];
    getrandom::getrandom(&mut buf).map_err(|e| DriveError::Config(format!("random: {e}")))?;
    Ok(buf)
}

pub fn random_token(n: usize) -> Result<String, DriveError> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes(n)?))
}

pub fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn auth_url(
    client: &OAuthClient,
    redirect_uri: &str,
    state: &str,
    code_challenge: &str,
) -> String {
    format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&include_granted_scopes=true&state={}&code_challenge={}&code_challenge_method=S256",
        client.auth_uri,
        encode_component(&client.client_id),
        encode_component(redirect_uri),
        encode_component(SCOPE),
        encode_component(state),
        encode_component(code_challenge),
    )
}

pub fn encode_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn decode_component(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    out.push(((hi << 4) | lo) as u8);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|part| {
            let (k, v) = part.split_once('=').unwrap_or((part, ""));
            (decode_component(k), decode_component(v))
        })
        .collect()
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode_component(k), encode_component(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn parse_token_response(body: &str) -> Result<TokenResponse, DriveError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|e| DriveError::Http { status: 200, message: e.to_string() })?;
    if value.get("error").and_then(Value::as_str).is_some() {
        return Err(DriveError::Unauthorized);
    }
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if access_token.is_empty() {
        return Err(DriveError::Unauthorized);
    }
    Ok(TokenResponse {
        access_token,
        refresh_token: value
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(str::to_string),
        expires_in: value.get("expires_in").and_then(Value::as_u64),
        scope: value.get("scope").and_then(Value::as_str).map(str::to_string),
        token_type: value.get("token_type").and_then(Value::as_str).map(str::to_string),
    })
}

fn token_request(client: &OAuthClient, pairs: &[(&str, &str)]) -> Result<TokenResponse, DriveError> {
    let body = form_body(pairs);
    let resp = agent()
        .post(&client.token_uri)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("Accept", "application/json")
        .send_string(&body);
    match resp {
        Ok(resp) => {
            let text = resp.into_string().map_err(|e| DriveError::Network(e.to_string()))?;
            parse_token_response(&text)
        }
        Err(ureq::Error::Status(code, resp)) => {
            let text = resp.into_string().unwrap_or_default();
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let message = value
                .get("error_description")
                .or_else(|| value.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("token request failed")
                .to_string();
            if code == 400 || code == 401 {
                Err(DriveError::Unauthorized)
            } else {
                Err(DriveError::Http { status: code, message })
            }
        }
        Err(ureq::Error::Transport(t)) => Err(DriveError::Network(t.to_string())),
    }
}

pub fn exchange_code(
    client: &OAuthClient,
    code: &str,
    redirect_uri: &str,
    code_verifier: &str,
) -> Result<TokenResponse, DriveError> {
    let mut pairs = vec![
        ("code", code),
        ("client_id", client.client_id.as_str()),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code"),
        ("code_verifier", code_verifier),
    ];
    if !client.client_secret.is_empty() {
        pairs.push(("client_secret", client.client_secret.as_str()));
    }
    token_request(client, &pairs)
}

pub fn refresh_access_token(
    client: &OAuthClient,
    refresh_token: &str,
) -> Result<TokenResponse, DriveError> {
    let mut pairs = vec![
        ("refresh_token", refresh_token),
        ("client_id", client.client_id.as_str()),
        ("grant_type", "refresh_token"),
    ];
    if !client.client_secret.is_empty() {
        pairs.push(("client_secret", client.client_secret.as_str()));
    }
    token_request(client, &pairs)
}

/// Returns a valid access token, refreshing and updating `auth` when it expired.
pub fn ensure_access_token(
    client: &OAuthClient,
    auth: &mut DriveAuth,
    now_ms: i64,
) -> Result<String, DriveError> {
    if auth.access_token_valid(now_ms) {
        return Ok(auth.access_token.clone().unwrap_or_default());
    }
    let tokens = refresh_access_token(client, &auth.refresh_token)?;
    let expires_in = tokens.expires_in.unwrap_or(3600);
    auth.access_token = Some(tokens.access_token.clone());
    auth.expires_at_ms = now_ms.saturating_add(expires_in as i64 * 1000 - 60_000);
    if let Some(refresh) = tokens.refresh_token.filter(|t| !t.is_empty()) {
        auth.refresh_token = refresh;
    }
    Ok(tokens.access_token)
}

/// A loopback OAuth listener waiting for the browser redirect.
pub struct OAuthPending {
    listener: TcpListener,
    client: OAuthClient,
    state: String,
    redirect_uri: String,
    verifier: String,
    pub url: String,
}

impl OAuthPending {
    pub fn start(client: OAuthClient) -> Result<Self, DriveError> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|e| DriveError::Config(format!("listen: {e}")))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| DriveError::Config(format!("listen nonblocking: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| DriveError::Config(format!("local addr: {e}")))?
            .port();
        let redirect_uri = format!("http://127.0.0.1:{port}/");
        let state = random_token(24)?;
        let verifier = random_token(48)?;
        let challenge = pkce_challenge(&verifier);
        let url = auth_url(&client, &redirect_uri, &state, &challenge);
        Ok(OAuthPending {
            listener,
            client,
            state,
            redirect_uri,
            verifier,
            url,
        })
    }

    /// Local redirect URI the browser returns to.
    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    /// Blocks until the callback arrives (or `timeout` elapses), then exchanges the code.
    pub fn wait(self, timeout: Duration) -> Result<TokenResponse, DriveError> {
        let deadline = Instant::now() + timeout;
        loop {
            if Instant::now() >= deadline {
                return Err(DriveError::Cancelled);
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(result) = self.handle_connection(stream) {
                        return result;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(DriveError::Network(e.to_string())),
            }
        }
    }

    fn handle_connection(&self, mut stream: TcpStream) -> Option<Result<TokenResponse, DriveError>> {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let mut buf = [0u8; 8192];
        let n = stream.read(&mut buf).unwrap_or(0);
        let request = String::from_utf8_lossy(&buf[..n]);
        let first = request.lines().next().unwrap_or("");
        let mut parts = first.split_whitespace();
        let _method = parts.next()?;
        let target = parts.next().unwrap_or("/");
        let (_, query) = target.split_once('?').unwrap_or(("", ""));
        let params = parse_pairs(query);
        let get = |name: &str| {
            params
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        };
        let code = get("code");
        let state = get("state");
        let error = get("error");
        if code.is_none() && error.is_none() {
            let _ = write_http(&mut stream, "404 Not Found", "Waiting for Google sign-in...");
            return None;
        }
        if error.is_some() || state.as_deref() != Some(self.state.as_str()) {
            let _ = write_http(&mut stream, "400 Bad Request", "Google sign-in was cancelled or invalid.");
            return Some(Err(DriveError::Cancelled));
        }
        let code = code.unwrap_or_default();
        let result = exchange_code(&self.client, &code, &self.redirect_uri, &self.verifier);
        let (status, body) = match &result {
            Ok(_) => ("200 OK", "Tobira is connected to Google Drive. You can close this tab."),
            Err(_) => ("500 Internal Server Error", "Tobira couldn't finish connecting. Return to the app."),
        };
        let _ = write_http(&mut stream, status, body);
        Some(result)
    }
}

fn write_http(stream: &mut TcpStream, status: &str, message: &str) -> std::io::Result<()> {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Tobira</title><style>body{{font-family:system-ui,sans-serif;background:#0a0d12;color:#e8e6e1;display:grid;place-items:center;min-height:100vh;margin:0}}main{{max-width:420px;padding:32px;text-align:center}}p{{color:#aaa;line-height:1.5}}</style></head><body><main><h2>Tobira</h2><p>{message}</p></main></body></html>"
    );
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())
}

/// Revokes the refresh token so connecting again can pick another Google account.
pub fn revoke_token(refresh_token: &str) -> Result<(), DriveError> {
    let body = form_body(&[("token", refresh_token)]);
    let resp = agent()
        .post("https://oauth2.googleapis.com/revoke")
        .set("Content-Type", "application/x-www-form-urlencoded")
        .send_string(&body);
    match resp {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, _)) if code == 400 || code == 401 => {
            Err(DriveError::Unauthorized)
        }
        Err(ureq::Error::Status(code, _)) => Err(DriveError::Http {
            status: code,
            message: "token revocation failed".into(),
        }),
        Err(ureq::Error::Transport(t)) => Err(DriveError::Network(t.to_string())),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveFile {
    pub id: String,
    pub name: String,
    pub modified_time: Option<String>,
}

pub trait DriveBackend: Send + Sync {
    fn find_backup(&self, token: &str) -> Result<Option<DriveFile>, DriveError>;
    fn download(&self, token: &str, file_id: &str) -> Result<String, DriveError>;
    fn upload(
        &self,
        token: &str,
        file_id: Option<&str>,
        content: &str,
    ) -> Result<DriveFile, DriveError>;
    fn delete(&self, token: &str, file_id: &str) -> Result<(), DriveError>;
    fn fetch_email(&self, token: &str) -> Option<String>;
}

#[derive(Clone, Debug)]
pub struct DriveClient {
    agent: ureq::Agent,
    api: String,
    upload_api: String,
    about_url: String,
}

impl Default for DriveClient {
    fn default() -> Self {
        Self::new()
    }
}

impl DriveClient {
    pub fn new() -> Self {
        DriveClient {
            agent: agent(),
            api: DRIVE_API.to_string(),
            upload_api: DRIVE_UPLOAD.to_string(),
            about_url: ABOUT_URL.to_string(),
        }
    }

    pub fn with_endpoints(api: &str, upload_api: &str, about_url: &str) -> Self {
        DriveClient {
            agent: agent(),
            api: api.to_string(),
            upload_api: upload_api.to_string(),
            about_url: about_url.to_string(),
        }
    }

    fn error_from_status(code: u16, response: ureq::Response) -> DriveError {
        let text = response.into_string().unwrap_or_default();
        let message = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .and_then(|e| e.get("message").and_then(Value::as_str))
                    .or_else(|| v.get("error").and_then(Value::as_str))
                    .map(str::to_string)
            })
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| format!("HTTP {code}"));
        match code {
            401 => DriveError::Unauthorized,
            404 => DriveError::NotFound,
            _ => DriveError::Http { status: code, message },
        }
    }

    fn call(
        &self,
        method: &str,
        url: &str,
        token: &str,
        content_type: Option<&str>,
        body: Option<&[u8]>,
    ) -> Result<String, DriveError> {
        let mut req = self
            .agent
            .request(method, url)
            .set("Authorization", &format!("Bearer {token}"))
            .set("Accept", "application/json");
        if let Some(ct) = content_type {
            req = req.set("Content-Type", ct);
        }
        let result = match body {
            Some(bytes) => req.send_bytes(bytes),
            None => req.call(),
        };
        match result {
            Ok(resp) => resp.into_string().map_err(|e| DriveError::Network(e.to_string())),
            Err(ureq::Error::Status(code, resp)) => Err(Self::error_from_status(code, resp)),
            Err(ureq::Error::Transport(t)) => Err(DriveError::Network(t.to_string())),
        }
    }
}

fn parse_file(value: &Value) -> Option<DriveFile> {
    let id = value.get("id")?.as_str()?.to_string();
    if id.is_empty() {
        return None;
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(FILE_NAME)
        .to_string();
    let modified_time = value
        .get("modifiedTime")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Some(DriveFile {
        id,
        name,
        modified_time,
    })
}

impl DriveBackend for DriveClient {
    fn find_backup(&self, token: &str) -> Result<Option<DriveFile>, DriveError> {
        let q = format!("name = '{FILE_NAME}' and trashed = false");
        let url = format!(
            "{}/files?spaces=appDataFolder&q={}&orderBy={}&pageSize=10&fields={}",
            self.api,
            encode_component(&q),
            encode_component("modifiedTime desc"),
            encode_component("files(id,name,modifiedTime)")
        );
        let body = self.call("GET", &url, token, None, None)?;
        let value: Value = serde_json::from_str(&body)
            .map_err(|e| DriveError::Http { status: 200, message: e.to_string() })?;
        let files = value.get("files").and_then(Value::as_array);
        Ok(files.and_then(|list| list.iter().find_map(parse_file)))
    }

    fn download(&self, token: &str, file_id: &str) -> Result<String, DriveError> {
        let url = format!("{}/files/{}?alt=media", self.api, encode_component(file_id));
        self.call("GET", &url, token, None, None)
    }

    fn upload(
        &self,
        token: &str,
        file_id: Option<&str>,
        content: &str,
    ) -> Result<DriveFile, DriveError> {
        let id = match file_id {
            Some(id) => id.to_string(),
            None => {
                let url = format!(
                    "{}/files?fields={}",
                    self.api,
                    encode_component("id,name,modifiedTime")
                );
                let meta = format!(
                    "{{\"name\":\"{FILE_NAME}\",\"parents\":[\"appDataFolder\"]}}"
                );
                let body = self.call(
                    "POST",
                    &url,
                    token,
                    Some("application/json; charset=utf-8"),
                    Some(meta.as_bytes()),
                )?;
                let value: Value = serde_json::from_str(&body)
                    .map_err(|e| DriveError::Http { status: 200, message: e.to_string() })?;
                value
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .ok_or_else(|| DriveError::Http {
                        status: 500,
                        message: "Google Drive did not return a file id".into(),
                    })?
            }
        };
        let url = format!(
            "{}/files/{}?uploadType=media&fields={}",
            self.upload_api,
            encode_component(&id),
            encode_component("id,name,modifiedTime")
        );
        let body = self.call(
            "PATCH",
            &url,
            token,
            Some("application/octet-stream"),
            Some(content.as_bytes()),
        )?;
        let value: Value = serde_json::from_str(&body)
            .map_err(|e| DriveError::Http { status: 200, message: e.to_string() })?;
        Ok(parse_file(&value).unwrap_or(DriveFile {
            id,
            name: FILE_NAME.to_string(),
            modified_time: None,
        }))
    }

    fn delete(&self, token: &str, file_id: &str) -> Result<(), DriveError> {
        let url = format!("{}/files/{}", self.api, encode_component(file_id));
        self.call("DELETE", &url, token, None, None)?;
        Ok(())
    }

    fn fetch_email(&self, token: &str) -> Option<String> {
        let body = self.call("GET", &self.about_url, token, None, None).ok()?;
        let value: Value = serde_json::from_str(&body).ok()?;
        value
            .get("user")?
            .get("emailAddress")?
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }
}

pub fn fetch_email(token: &str) -> Option<String> {
    DriveClient::new().fetch_email(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CLIENT: &str = r#"{
        "installed": {
            "client_id": "123.apps.googleusercontent.com",
            "project_id": "p",
            "auth_uri": "https://accounts.google.com/o/oauth2/auth",
            "token_uri": "https://oauth2.googleapis.com/token",
            "client_secret": "secret",
            "redirect_uris": ["http://localhost"]
        }
    }"#;

    #[test]
    fn parses_installed_oauth_client() {
        let c = OAuthClient::parse(SAMPLE_CLIENT).unwrap();
        assert_eq!(c.client_id, "123.apps.googleusercontent.com");
        assert_eq!(c.client_secret, "secret");
        assert!(c.auth_uri.starts_with("https://accounts.google.com"));
    }

    #[test]
    fn parses_embedded_oauth_client_when_configured() {
        if let Some(json) = EMBEDDED_CLIENT_JSON {
            let c = OAuthClient::parse(json).expect("embedded OAuth client");
            assert!(c.client_id.ends_with(".apps.googleusercontent.com"));
            assert!(!c.client_secret.is_empty());
            assert_eq!(c.auth_uri, DEFAULT_AUTH_URI);
            assert_eq!(c.token_uri, DEFAULT_TOKEN_URI);
        }
    }

    #[test]
    fn pkce_challenge_is_deterministic_url_safe() {
        let challenge = pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn auth_url_encodes_scope_and_pkce() {
        let client = OAuthClient::parse(SAMPLE_CLIENT).unwrap();
        let url = auth_url(&client, "http://127.0.0.1:4567/", "st ate", "chal");
        assert!(url.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.appdata"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("state=st%20ate"));
        assert!(url.contains("access_type=offline"));
    }

    #[test]
    fn component_round_trip() {
        let raw = "a b+c/d?e&f=g%";
        assert_eq!(decode_component(&encode_component(raw)), raw);
    }

    #[test]
    fn loopback_exchanges_code_and_returns_url() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let client = OAuthClient {
            client_id: "id".into(),
            client_secret: String::new(),
            auth_uri: "https://example.test/auth".into(),
            token_uri: format!("http://127.0.0.1:{port}/token"),
        };
        // Token endpoint is exercised only if a callback arrives; no browser in unit tests.
        let pending = OAuthPending::start(client).unwrap();
        assert!(pending.url.starts_with("https://example.test/auth?"));
        assert!(pending.url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A"));
    }

    #[test]
    fn token_response_parsing() {
        let t = parse_token_response(
            r#"{"access_token":"at","refresh_token":"rt","expires_in":3600}"#,
        )
        .unwrap();
        assert_eq!(t.access_token, "at");
        assert_eq!(t.refresh_token.as_deref(), Some("rt"));
        assert!(parse_token_response(r#"{"error":"invalid_grant"}"#).is_err());
    }

    #[test]
    fn loopback_callback_exchanges_code_with_token_endpoint() {
        use std::sync::{Arc, Mutex};
        let token_listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let token_url = format!(
            "http://127.0.0.1:{}/token",
            token_listener.local_addr().unwrap().port()
        );
        let seen = Arc::new(Mutex::new(String::new()));
        let seen_server = seen.clone();
        std::thread::spawn(move || {
            let (mut stream, _) = token_listener.accept().unwrap();
            let mut raw = Vec::new();
            let mut header_end = None;
            let mut chunk = [0u8; 1024];
            loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&chunk[..n]);
                if header_end.is_none()
                    && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    header_end = Some(pos + 4);
                }
                if let Some(end) = header_end {
                    let head = String::from_utf8_lossy(&raw[..end]).to_lowercase();
                    let need = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if raw.len() >= end + need {
                        break;
                    }
                }
            }
            *seen_server.lock().unwrap() = String::from_utf8_lossy(&raw).into_owned();
            let body = r#"{"access_token":"at-1","refresh_token":"rt-1","expires_in":3600,"scope":"https://www.googleapis.com/auth/drive.appdata","token_type":"Bearer"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        });
        let client = OAuthClient {
            client_id: "cid".into(),
            client_secret: "csecret".into(),
            auth_uri: "https://example.test/auth".into(),
            token_uri: token_url,
        };
        let pending = OAuthPending::start(client).unwrap();
        let redirect = pending.redirect_uri().to_string();
        let state = pending.state.clone();
        let caller = std::thread::spawn(move || {
            let addr = redirect
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_string();
            let mut stream = TcpStream::connect(addr).unwrap();
            let req = format!(
                "GET /?code=auth-code-1&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            stream.read_to_string(&mut out).unwrap();
            out
        });
        let tokens = pending.wait(Duration::from_secs(5)).unwrap();
        let page = caller.join().unwrap();
        assert!(page.contains("200 OK"));
        assert!(page.contains("connected to Google Drive"));
        assert_eq!(tokens.access_token, "at-1");
        assert_eq!(tokens.refresh_token.as_deref(), Some("rt-1"));
        let request = seen.lock().unwrap().clone();
        assert!(request.contains("code=auth-code-1"), "{request}");
        assert!(request.contains("code_verifier="), "{request}");
        assert!(request.contains("client_secret=csecret"), "{request}");
        assert!(request.contains("grant_type=authorization_code"), "{request}");
        assert!(request.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A"), "{request}");
    }

    #[test]
    fn loopback_rejects_wrong_state_and_empty_wait_times_out() {
        let client = OAuthClient {
            client_id: "cid".into(),
            client_secret: String::new(),
            auth_uri: "https://example.test/auth".into(),
            token_uri: "http://127.0.0.1:1/token".into(),
        };
        let pending = OAuthPending::start(client.clone()).unwrap();
        let redirect = pending.redirect_uri().to_string();
        let caller = std::thread::spawn(move || {
            let addr = redirect
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_string();
            let mut stream = TcpStream::connect(addr).unwrap();
            let req = "GET /?code=abc&state=wrong HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
            stream.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            stream.read_to_string(&mut out).unwrap();
            out
        });
        let err = pending.wait(Duration::from_secs(5)).unwrap_err();
        assert_eq!(err, DriveError::Cancelled);
        assert!(caller.join().unwrap().contains("400 Bad Request"));

        let pending = OAuthPending::start(client).unwrap();
        let started = Instant::now();
        let err = pending.wait(Duration::from_millis(120)).unwrap_err();
        assert_eq!(err, DriveError::Cancelled);
        assert!(started.elapsed() >= Duration::from_millis(100));
    }

    #[test]
    fn drive_auth_tracks_expiry_and_refresh_fallback() {
        let tokens = TokenResponse {
            access_token: "at".into(),
            refresh_token: Some("rt".into()),
            expires_in: Some(3600),
            ..Default::default()
        };
        let auth = DriveAuth::from_tokens(&tokens, None, 1_000).unwrap();
        assert!(auth.access_token_valid(2_000));
        assert!(!auth.access_token_valid(auth.expires_at_ms));
        let mut refreshed = DriveAuth::from_tokens(&tokens, Some("old"), 0).unwrap();
        assert_eq!(refreshed.refresh_token, "rt");
        refreshed.refresh_token = "old".into();
        let tokens_without_refresh = TokenResponse {
            access_token: "new".into(),
            refresh_token: None,
            expires_in: Some(60),
            ..Default::default()
        };
        let next = DriveAuth::from_tokens(&tokens_without_refresh, Some(&refreshed.refresh_token), 0)
            .unwrap();
        assert_eq!(next.refresh_token, "old");
    }
}

/// In-memory Drive backend used by unit tests.
#[cfg(test)]
pub mod testing {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    pub struct MemoryDrive {
        files: Mutex<BTreeMap<String, (DriveFile, String)>>,
        counter: AtomicU64,
        next_id: AtomicU64,
        pub email: Option<String>,
        pub fail_find: Mutex<Option<DriveError>>,
        pub fail_upload: Mutex<Option<DriveError>>,
    }

    impl MemoryDrive {
        pub fn new() -> Self {
            MemoryDrive {
                files: Mutex::new(BTreeMap::new()),
                counter: AtomicU64::new(1),
                next_id: AtomicU64::new(1),
                email: None,
                fail_find: Mutex::new(None),
                fail_upload: Mutex::new(None),
            }
        }

        pub fn seed_backup(&self, content: &str) -> DriveFile {
            let id = self.make_id();
            let file = DriveFile {
                id: id.clone(),
                name: FILE_NAME.into(),
                modified_time: Some(self.next_time()),
            };
            self.files
                .lock()
                .unwrap()
                .insert(id, (file.clone(), content.to_string()));
            file
        }

        pub fn stored(&self) -> Option<(DriveFile, String)> {
            let lock = self.files.lock().unwrap();
            lock.values().next().cloned()
        }

        pub fn touch_remote(&self, content: &str) -> Option<DriveFile> {
            let id = {
                let lock = self.files.lock().unwrap();
                lock.keys().next().cloned()?
            };
            let file = DriveFile {
                id: id.clone(),
                name: FILE_NAME.into(),
                modified_time: Some(self.next_time()),
            };
            self.files
                .lock()
                .unwrap()
                .insert(id, (file.clone(), content.to_string()));
            Some(file)
        }

        fn make_id(&self) -> String {
            format!("file-{}", self.next_id.fetch_add(1, Ordering::SeqCst))
        }

        fn next_time(&self) -> String {
            format!("2026-01-01T00:00:{:02}Z", self.counter.fetch_add(1, Ordering::SeqCst))
        }
    }

    impl Default for MemoryDrive {
        fn default() -> Self {
            Self::new()
        }
    }

    impl DriveBackend for MemoryDrive {
        fn find_backup(&self, _token: &str) -> Result<Option<DriveFile>, DriveError> {
            if let Some(err) = self.fail_find.lock().unwrap().take() {
                return Err(err);
            }
            let lock = self.files.lock().unwrap();
            Ok(lock
                .values()
                .max_by(|a, b| a.0.modified_time.cmp(&b.0.modified_time))
                .map(|(file, _)| file.clone()))
        }

        fn download(&self, _token: &str, file_id: &str) -> Result<String, DriveError> {
            let lock = self.files.lock().unwrap();
            lock.get(file_id)
                .map(|(_, text)| text.clone())
                .ok_or(DriveError::NotFound)
        }

        fn upload(
            &self,
            _token: &str,
            file_id: Option<&str>,
            content: &str,
        ) -> Result<DriveFile, DriveError> {
            if let Some(err) = self.fail_upload.lock().unwrap().take() {
                return Err(err);
            }
            let mut lock = self.files.lock().unwrap();
            let id = match file_id {
                Some(id) if lock.contains_key(id) => id.to_string(),
                _ => self.make_id(),
            };
            let file = DriveFile {
                id: id.clone(),
                name: FILE_NAME.into(),
                modified_time: Some(self.next_time()),
            };
            lock.insert(id, (file.clone(), content.to_string()));
            Ok(file)
        }

        fn delete(&self, _token: &str, file_id: &str) -> Result<(), DriveError> {
            self.files.lock().unwrap().remove(file_id);
            Ok(())
        }

        fn fetch_email(&self, _token: &str) -> Option<String> {
            self.email.clone()
        }
    }
}
