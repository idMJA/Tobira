//! Riot API, parsing and session helpers ported from Tobira's `core/riot`.

use std::collections::BTreeMap;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Map, Value, json};

use super::totp;

// ---------------------------------------------------------------------------
// Config (client identifiers extracted from Riot's Android app; no user secrets)
// ---------------------------------------------------------------------------

pub const FIREBASE_PROJECT_ID: &str = "leagueconnect-1f13a";
pub const FIREBASE_APP_ID: &str = "1:595870631183:android:cdbf60becd73557e";
pub const FIREBASE_API_KEY: &str = "AIzaSyCxhfh9jZtDD2KBUUO6d7HySuzG4xjdR4o";
pub const FIREBASE_SENDER_ID: &str = "595870631183";
pub const ANDROID_PACKAGE: &str = "com.riotgames.mobile.leagueconnect";
pub const ANDROID_CERT_SHA1: &str = "BB8C141D6E2CCE36551021FB3CD05188EF4D03F2";

pub const CHROME_VERSION: &str = "94.0.4606.51";
pub const BROWSER_PACKAGE: &str = "org.chromium.linux";
pub const SDK_VERSION: &str = "w:0.6.6";
pub const AUTH_VERSION: &str = "FIS_v2";

pub const MCS_HOST: &str = "mtalk.google.com";
pub const MCS_PORTS: &str = "5228,5229,5230";
pub const MCS_VERSION: i32 = 41;

pub const GCM_SERVER_KEY_B64: &str =
    "BDOU99-h67HcA6JeFXHbSNMu7e2yNNu3RzoMj8TM4W88jITfq7ZmPvIM1Iv-4_l2LxQcYwhqby2xGpWwzjfAnG4";

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MfaFactors {
    pub email_enabled: bool,
    pub riot_mobile_enabled: bool,
    pub third_party_enabled: bool,
}

fn find_ignore_case(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || from >= h.len() || h.len() - from < n.len() {
        return None;
    }
    (from..=h.len() - n.len()).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut from = 0;
    while let Some(pos) = find_ignore_case(tag, attr, from) {
        from = pos + attr.len();
        // Word boundary before the attribute name.
        if pos > 0 {
            let prev = bytes[pos - 1];
            if prev.is_ascii_alphanumeric() || prev == b'_' {
                continue;
            }
        }
        let mut i = from;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let quote = bytes[i];
        let start = i + 1;
        let end = bytes[start..].iter().position(|&b| b == quote)? + start;
        return Some(tag[start..end].to_string());
    }
    None
}

pub fn parse_csrf_token(html: &str) -> Option<String> {
    let mut from = 0;
    while let Some(start) = find_ignore_case(html, "<meta", from) {
        let rest = &html[start..];
        let Some(end_rel) = rest.find('>') else { break };
        let tag = &rest[..=end_rel];
        from = start + end_rel + 1;
        let Some(name) = attr_value(tag, "name") else { continue };
        if !name.eq_ignore_ascii_case("csrf-token") {
            continue;
        }
        if let Some(content) = attr_value(tag, "content") {
            if !content.trim().is_empty() {
                return Some(content);
            }
        }
    }
    None
}

pub fn error_code(body: &str) -> Option<String> {
    let root: Value = serde_json::from_str(body).ok()?;
    root.get("errorCode")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

fn parse_json_or_tokener(text: &str) -> Option<Value> {
    // JSONTokener tolerates leading whitespace and a trailing semicolon/newline; parsing the
    // value out of the prefix mirrors that leniency without accepting garbage.
    let trimmed = text.trim_start();
    serde_json::from_str(trimmed).ok().or_else(|| {
        let mut stream = serde_json::Deserializer::from_str(trimmed).into_iter::<Value>();
        stream.next()?.ok()
    })
}

pub fn parse_factors(text: &str) -> Option<MfaFactors> {
    let root = parse_json_or_tokener(text)?;
    let items = match &root {
        Value::Array(arr) => arr,
        Value::Object(obj) => obj.get("factors")?.as_array()?,
        _ => return None,
    };
    let (mut email, mut mobile, mut third_party) = (false, false, false);
    for factor in items {
        let Some(obj) = factor.as_object() else { continue };
        let enabled = obj
            .get("status")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case("enabled"));
        let name = obj
            .get("factor")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        match name.as_str() {
            "email" => email = enabled,
            "riotmobile" => mobile = enabled,
            "thirdparty" => third_party = enabled,
            _ => {}
        }
    }
    Some(MfaFactors {
        email_enabled: email,
        riot_mobile_enabled: mobile,
        third_party_enabled: third_party,
    })
}

fn opt_bool(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::String(s) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

pub fn verify_accepted(code: u16, body: &str) -> bool {
    if !(200..=299).contains(&code) {
        return false;
    }
    if body.trim().is_empty() {
        return true;
    }
    let Ok(root) = serde_json::from_str::<Value>(body) else {
        return true;
    };
    let Some(obj) = root.as_object() else {
        return true;
    };
    for key in ["verified", "success"] {
        if let Some(v) = obj.get(key) {
            if !v.is_null() && !opt_bool(v) {
                return false;
            }
        }
    }
    if let Some(err) = obj.get("error") {
        if !err.is_null() {
            let blank = match err {
                Value::String(s) => s.trim().is_empty(),
                _ => false,
            };
            if !blank {
                return false;
            }
        }
    }
    if obj
        .get("status")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("error"))
    {
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnableFailure {
    Csrf,
    ThirdParty,
    EmailRequired,
    AlreadyEnabled,
    SessionRejected,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RiotError {
    CsrfRejected { error_code: Option<String> },
    AccountRejected { code: u16, error_code: Option<String> },
    AccountSessionMissing,
    Enable { failure: EnableFailure, code: u16, error_code: Option<String> },
    EnableThirdParty,
    EnableEmailRequired,
    EnableAlreadyActive,
    EnableDisableFailed,
    EnableFailed { code: u16, error_code: Option<String> },
    ReplaceRequired,
    LinkRejected,
    Rejected { code: u16, error_code: Option<String> },
    AccountAlreadyAdded,
    AccountNotFound,
    SessionNotLinked,
    SessionExpired,
    QrNotConfirmed,
    ActivationRejected { code: u16 },
    Network(String),
}

impl std::fmt::Display for RiotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for RiotError {}

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RiotUser {
    pub puuid: Option<String>,
    pub display_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MintResult {
    pub token: String,
    pub sso: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QrSessionInfo {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub timestamp_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MfaVerifyResult {
    pub code: u16,
    pub accepted: bool,
}

// ---------------------------------------------------------------------------
// HTTP plumbing
// ---------------------------------------------------------------------------

const ACCOUNT_HOST: &str = "https://account.riotgames.com";
const AUTH_HOST: &str = "https://auth.riotgames.com";
const RSO_HOST: &str = "https://authenticate.riotgames.com";
const MPS_URL: &str = "https://riot-geo.mps.si.riotgames.com/mps/v1/app/riotmobile-mfa/device";
const MFA_VERIFY_URL: &str = "https://api.account.riotgames.com/mfa/v1/factor/riotmobile/verify";
const MFA_FACTORS_URL: &str = "https://account.riotgames.com/api/mfa/v2/factors";
const MFA_ENABLE_URL: &str = "https://account.riotgames.com/api/mfa/v2/factors/riotmobile/enable";

const WEB_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0.0.0 Safari/537.36";
const RSO_UA: &str =
    "RiotGamesApi/26.3.0.0 rso-authenticator (Android;12.31;SKQ1.211019.001 test-keys;) ritoplus/5.3.0";
const JSON_MEDIA: &str = "application/json; charset=utf-8";

pub const SSO_COOKIE_NAMES: &[&str] = &["ssid", "clid", "csid", "tdid", "sub", "ccid", "asid"];

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(20))
        .build()
}

struct HttpResp {
    status: u16,
    body: String,
    set_cookies: Vec<String>,
}

fn exec(result: Result<ureq::Response, ureq::Error>) -> Result<HttpResp, RiotError> {
    let resp = match result {
        Ok(resp) => resp,
        Err(ureq::Error::Status(_, resp)) => resp,
        Err(e) => return Err(RiotError::Network(e.to_string())),
    };
    let status = resp.status() as u16;
    let set_cookies = resp
        .all("set-cookie")
        .into_iter()
        .map(str::to_string)
        .collect();
    let body = resp.into_string().map_err(|e| RiotError::Network(e.to_string()))?;
    Ok(HttpResp {
        status,
        body,
        set_cookies,
    })
}

fn cookie_header(cookies: &BTreeMap<String, String>) -> String {
    cookies
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn error_suffix(body: &str) -> Option<String> {
    error_code(body)
}

fn lower(body: &str) -> String {
    body.to_ascii_lowercase()
}

pub fn parse_cookie_header(header: Option<&str>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(header) = header else { return out };
    for part in header.split(';') {
        let Some(idx) = part.find('=') else { continue };
        if idx == 0 {
            continue;
        }
        let name = part[..idx].trim();
        let value = part[idx + 1..].trim();
        if !name.is_empty() {
            out.insert(name.to_string(), value.to_string());
        }
    }
    out
}

struct BrowserHints {
    user_agent: String,
    ch_ua: String,
    mobile: &'static str,
    platform: &'static str,
}

fn browser_hints(user_agent: Option<&str>) -> BrowserHints {
    let ua = user_agent
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(WEB_UA)
        .to_string();
    let major = ua
        .find("Chrome/")
        .map(|i| &ua[i + 7..])
        .map(|rest| rest.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "150".to_string());
    let android = ua.to_ascii_lowercase().contains("android");
    let brand = if android { "Android WebView" } else { "Google Chrome" };
    let platform = if android {
        "\"Android\""
    } else if ua.contains("iPhone") || ua.contains("iPad") {
        "\"iOS\""
    } else if ua.contains("Mac OS X") {
        "\"macOS\""
    } else {
        "\"Windows\""
    };
    let mobile = if ua.contains("Mobile") { "?1" } else { "?0" };
    BrowserHints {
        user_agent: ua,
        ch_ua: format!("\"Not_A Brand\";v=\"8\", \"Chromium\";v=\"{major}\", \"{brand}\";v=\"{major}\""),
        mobile,
        platform,
    }
}

fn browser_headers(req: ureq::Request, h: &BrowserHints) -> ureq::Request {
    req.set("accept-language", "en-US,en;q=0.9")
        .set("cache-control", "no-cache")
        .set("pragma", "no-cache")
        .set("user-agent", &h.user_agent)
        .set("sec-ch-ua", &h.ch_ua)
        .set("sec-ch-ua-mobile", h.mobile)
        .set("sec-ch-ua-platform", h.platform)
}

fn account_api_request(
    method: &str,
    url: &str,
    cookies: &BTreeMap<String, String>,
    csrf: &str,
    user_agent: Option<&str>,
) -> ureq::Request {
    let h = browser_hints(user_agent);
    let req = browser_headers(agent().request(method, url), &h)
        .set("accept", "application/json")
        .set("content-type", "application/json")
        .set("priority", "u=1, i")
        .set("sec-fetch-dest", "empty")
        .set("sec-fetch-mode", "cors")
        .set("sec-fetch-site", "same-origin")
        .set("cookie", &cookie_header(cookies))
        .set("csrf-token", csrf)
        .set("origin", ACCOUNT_HOST)
        .set("referer", &format!("{ACCOUNT_HOST}/"));
    req
}

fn str_field(obj: &Map<String, Value>, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

pub fn fetch_user(
    account_cookies: &BTreeMap<String, String>,
    csrf: &str,
    user_agent: Option<&str>,
) -> Result<RiotUser, RiotError> {
    let req = account_api_request(
        "GET",
        &format!("{ACCOUNT_HOST}/api/account/v1/user"),
        account_cookies,
        csrf,
        user_agent,
    );
    let resp = exec(req.call())?;
    if !(200..300).contains(&resp.status) {
        let code = error_suffix(&resp.body);
        if (resp.status == 401 || resp.status == 403) && lower(&resp.body).contains("csrf") {
            return Err(RiotError::CsrfRejected { error_code: code });
        }
        return Err(RiotError::AccountRejected {
            code: resp.status,
            error_code: code,
        });
    }
    let root: Value = if resp.body.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&resp.body).map_err(|e| RiotError::Network(e.to_string()))?
    };
    let obj = root.as_object().cloned().unwrap_or_default();
    let alias = obj.get("alias").and_then(Value::as_object);
    let game = alias.and_then(|a| str_field(a, "game_name"));
    let tag = alias.and_then(|a| str_field(a, "tag_line"));
    let username = str_field(&obj, "username");
    let display = match (game, tag) {
        (Some(game), Some(tag)) => format!("{game}#{tag}"),
        (Some(game), None) => game,
        _ => username.unwrap_or_else(|| "Riot account".to_string()),
    };
    let puuid = str_field(&obj, "puuid").or_else(|| str_field(&obj, "sub"));
    Ok(RiotUser {
        puuid,
        display_name: display,
    })
}

pub fn fetch_csrf_token(
    account_cookies: &BTreeMap<String, String>,
    user_agent: Option<&str>,
) -> Option<String> {
    let h = browser_hints(user_agent);
    let req = browser_headers(agent().request("GET", &format!("{ACCOUNT_HOST}/")), &h)
        .set(
            "accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8",
        )
        .set("priority", "u=0, i")
        .set("sec-fetch-dest", "document")
        .set("sec-fetch-mode", "navigate")
        .set("sec-fetch-site", "none")
        .set("sec-fetch-user", "?1")
        .set("upgrade-insecure-requests", "1")
        .set("cookie", &cookie_header(account_cookies));
    let resp = exec(req.call()).ok()?;
    if !(200..300).contains(&resp.status) {
        return None;
    }
    parse_csrf_token(&resp.body)
}

pub fn mfa_factors(
    account_cookies: &BTreeMap<String, String>,
    csrf: &str,
    user_agent: Option<&str>,
) -> Result<Option<MfaFactors>, RiotError> {
    let req = account_api_request("GET", MFA_FACTORS_URL, account_cookies, csrf, user_agent);
    let resp = match exec(req.call()) {
        Ok(resp) => resp,
        Err(_) => return Ok(None),
    };
    if !(200..300).contains(&resp.status) {
        if resp.status == 401 || resp.status == 403 {
            let code = error_suffix(&resp.body);
            if lower(&resp.body).contains("csrf") {
                return Err(RiotError::CsrfRejected { error_code: code });
            }
            return Err(RiotError::AccountRejected {
                code: resp.status,
                error_code: code,
            });
        }
        return Ok(None);
    }
    Ok(parse_factors(&resp.body))
}

fn post_enable(
    account_cookies: &BTreeMap<String, String>,
    csrf: &str,
    user_agent: Option<&str>,
) -> Result<HttpResp, RiotError> {
    let req = account_api_request("POST", MFA_ENABLE_URL, account_cookies, csrf, user_agent)
        .set("content-type", JSON_MEDIA);
    exec(req.send_string("{}"))
}

pub fn disable_riot_mobile(
    account_cookies: &BTreeMap<String, String>,
    csrf: &str,
    user_agent: Option<&str>,
) -> bool {
    let req = account_api_request(
        "DELETE",
        &format!("{MFA_FACTORS_URL}/riotmobile"),
        account_cookies,
        csrf,
        user_agent,
    );
    matches!(exec(req.call()), Ok(resp) if (200..300).contains(&resp.status))
}

fn enable_secret(text: &str) -> Option<String> {
    let root: Value = serde_json::from_str(text).ok()?;
    let secret = root.get("secret").and_then(Value::as_str)?;
    if secret.trim().is_empty() || !super::base32::is_valid(secret) {
        return None;
    }
    Some(super::base32::clean(secret))
}

fn enable_error(code: u16, text: &str) -> RiotError {
    let low = lower(text);
    let error_code = error_suffix(text);
    if low.contains("csrf") {
        return RiotError::Enable {
            failure: EnableFailure::Csrf,
            code,
            error_code,
        };
    }
    if low.contains("thirdparty")
        || low.contains("third party")
        || low.contains("third-party")
        || low.contains("authenticator")
    {
        return RiotError::Enable {
            failure: EnableFailure::ThirdParty,
            code,
            error_code,
        };
    }
    if low.contains("email") {
        return RiotError::Enable {
            failure: EnableFailure::EmailRequired,
            code,
            error_code,
        };
    }
    if code == 409 || low.contains("already") {
        return RiotError::Enable {
            failure: EnableFailure::AlreadyEnabled,
            code,
            error_code,
        };
    }
    if code == 401 || code == 403 {
        return RiotError::Enable {
            failure: EnableFailure::SessionRejected,
            code,
            error_code,
        };
    }
    RiotError::Enable {
        failure: EnableFailure::Other,
        code,
        error_code,
    }
}

pub fn enable_riot_mobile(
    account_cookies: &BTreeMap<String, String>,
    csrf: &str,
    allow_replace: bool,
    user_agent: Option<&str>,
) -> Result<String, RiotError> {
    let resp = post_enable(account_cookies, csrf, user_agent)?;
    if let Some(secret) = enable_secret(&resp.body) {
        return Ok(secret);
    }
    let low = lower(&resp.body);
    let already = resp.status == 409 || low.contains("already") || (200..300).contains(&resp.status);
    if !already {
        return Err(enable_error(resp.status, &resp.body));
    }
    if !allow_replace {
        return Err(RiotError::ReplaceRequired);
    }
    if !disable_riot_mobile(account_cookies, csrf, user_agent) {
        return Err(RiotError::Enable {
            failure: EnableFailure::Other,
            code: resp.status,
            error_code: Some("disable-failed".into()),
        });
    }
    let retry = post_enable(account_cookies, csrf, user_agent)?;
    if let Some(secret) = enable_secret(&retry.body) {
        return Ok(secret);
    }
    let retry_low = lower(&retry.body);
    if retry.status == 409
        || retry_low.contains("already")
        || (200..300).contains(&retry.status)
    {
        return Err(RiotError::Enable {
            failure: EnableFailure::AlreadyEnabled,
            code: retry.status,
            error_code: error_suffix(&retry.body),
        });
    }
    Err(enable_error(retry.status, &retry.body))
}

pub fn mint_access_token(sso: &BTreeMap<String, String>) -> Option<MintResult> {
    if sso.get("ssid").is_none_or(|s| s.is_empty()) {
        return None;
    }
    let payload = json!({
        "client_id": "ritoplus",
        "nonce": "1",
        "redirect_uri": "http://localhost/redirect",
        "response_type": "token id_token",
        "scope": "openid account link ban lol summoner offline_access riot://riot.authenticator/session.auth",
    });
    let filtered: BTreeMap<String, String> = sso
        .iter()
        .filter(|(k, _)| SSO_COOKIE_NAMES.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let req = agent()
        .post(&format!("{AUTH_HOST}/api/v1/authorization"))
        .set("Content-Type", JSON_MEDIA)
        .set("User-Agent", WEB_UA)
        .set("Cookie", &cookie_header(&filtered))
        .send_string(&payload.to_string());
    let resp = match req {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(_) => return None,
    };
    let status = resp.status();
    let set_cookies = resp
        .all("set-cookie")
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    let body = resp.into_string().ok()?;
    if !(200..300).contains(&status) {
        return None;
    }
    let root: Value = serde_json::from_str(&body).ok()?;
    if root.get("type").and_then(Value::as_str) != Some("response") {
        return None;
    }
    let uri = root
        .get("response")?
        .get("parameters")?
        .get("uri")?
        .as_str()
        .unwrap_or("");
    let start = uri.find("access_token=")? + "access_token=".len();
    let rest = &uri[start..];
    let end = rest.find('&').unwrap_or(rest.len());
    let token = rest[..end].to_string();
    let mut updated = filtered;
    for header in set_cookies {
        let pair = header.split(';').next().unwrap_or("");
        let Some(idx) = pair.find('=') else { continue };
        if idx == 0 {
            continue;
        }
        let name = pair[..idx].trim();
        let value = pair[idx + 1..].trim();
        if SSO_COOKIE_NAMES.contains(&name) && !value.is_empty() {
            updated.insert(name.to_string(), value.to_string());
        }
    }
    Some(MintResult { token, sso: updated })
}

pub fn jwt_expiry(token: &str) -> i64 {
    let Some(part) = token.split('.').nth(1) else {
        return 0;
    };
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(part) else {
        return 0;
    };
    let Ok(root) = serde_json::from_slice::<Value>(&bytes) else {
        return 0;
    };
    root.get("exp").and_then(Value::as_i64).unwrap_or(0)
}

pub fn is_jwt_valid(token: Option<&str>, now_seconds: i64) -> bool {
    let Some(token) = token.filter(|t| !t.trim().is_empty()) else {
        return false;
    };
    let exp = jwt_expiry(token);
    exp == 0 || exp > now_seconds
}

fn rso_request(
    path: &str,
    access_token: &str,
    body: Option<Value>,
) -> Result<Value, RiotError> {
    let req = agent()
        .request(if body.is_some() { "POST" } else { "GET" }, &format!("{RSO_HOST}{path}"))
        .set("Authorization", &format!("Bearer {access_token}"))
        .set("Content-Type", "application/json")
        .set("Accept", "application/json")
        .set("User-Agent", RSO_UA);
    let result = match body {
        Some(body) => req.send_string(&body.to_string()),
        None => req.call(),
    };
    let resp = exec(result)?;
    if !(200..300).contains(&resp.status) {
        return Err(RiotError::Rejected {
            code: resp.status,
            error_code: error_suffix(&resp.body),
        });
    }
    if resp.body.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&resp.body).map_err(|e| RiotError::Network(e.to_string()))
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn qr_session_info(
    access_token: &str,
    suuid: &str,
    cluster: &str,
) -> Result<QrSessionInfo, RiotError> {
    let path = format!(
        "/api/v1/session/info?suuid={}&cluster={}",
        url_encode(suuid),
        url_encode(cluster)
    );
    let root = rso_request(&path, access_token, None)?;
    let mut info = QrSessionInfo {
        lat: None,
        lon: None,
        timestamp_ms: None,
    };
    for key in ["request", "auth_session"] {
        let Some(node) = root.get(key).and_then(Value::as_object) else {
            continue;
        };
        if let Some(geo) = node.get("geolocation").and_then(Value::as_object) {
            let la = geo.get("lat").and_then(Value::as_f64);
            let lo = geo.get("lon").and_then(Value::as_f64);
            if let (Some(la), Some(lo)) = (la, lo) {
                if la != 0.0 || lo != 0.0 {
                    info.lat = Some(la);
                    info.lon = Some(lo);
                }
            }
        }
        if info.timestamp_ms.is_none() {
            if let Some(ts) = node.get("timestamp") {
                if !ts.is_null() {
                    info.timestamp_ms = match ts {
                        Value::String(s) => s.parse::<i64>().ok(),
                        Value::Number(n) => n.as_i64().filter(|v| *v > 0),
                        _ => None,
                    };
                }
            }
        }
        if info.lat.is_some() {
            break;
        }
    }
    Ok(info)
}

pub fn qr_approve(
    access_token: &str,
    suuid: &str,
    cluster: &str,
    remember: bool,
) -> Result<bool, RiotError> {
    let body = json!({"suuid": suuid, "cluster": cluster, "remember": remember});
    let root = rso_request("/api/v1/session/authentication", access_token, Some(body))?;
    let empty = root.as_object().is_some_and(|o| o.is_empty());
    Ok(empty || root.get("success").and_then(Value::as_bool).unwrap_or(false))
}

pub fn register_push_device(access_token: &str, fcm_token: &str) -> bool {
    let body = json!({
        "device_token": fcm_token,
        "platform": "android",
        "locale": "en-US",
    });
    let req = agent()
        .request("PUT", MPS_URL)
        .set("Authorization", &format!("Bearer {access_token}"))
        .set("Content-Type", JSON_MEDIA)
        .set("Accept", "application/json");
    matches!(exec(req.send_string(&body.to_string())), Ok(resp) if (200..300).contains(&resp.status))
}

pub fn verify_riot_mobile(
    access_token: &str,
    seed_base32: &str,
    device: &str,
    now_seconds: i64,
) -> Result<MfaVerifyResult, RiotError> {
    let otp = totp::code(seed_base32, now_seconds).map_err(RiotError::Network)?;
    let body = json!({"device": device, "otp": otp});
    let req = agent()
        .post(MFA_VERIFY_URL)
        .set("Authorization", &format!("Bearer {access_token}"))
        .set("Content-Type", JSON_MEDIA)
        .set("Accept", "application/json");
    let resp = exec(req.send_string(&body.to_string()))?;
    Ok(MfaVerifyResult {
        code: resp.status,
        accepted: verify_accepted(resp.status, &resp.body),
    })
}

pub fn respond_mfa(
    suuid: &str,
    cluster: &str,
    puuid: &str,
    seed_base32: &str,
    approve: bool,
    now_seconds: i64,
) -> bool {
    let Ok(otp) = totp::code(seed_base32, now_seconds) else {
        return false;
    };
    let body = json!({
        "suuid": suuid,
        "cluster": cluster,
        "puuid": puuid,
        "totp": otp,
        "action": if approve { "approve" } else { "deny" },
        "known_value": Value::Null,
    });
    let req = agent()
        .post(&format!("{RSO_HOST}/api/v1/session/totp-verification"))
        .set("Content-Type", "application/json")
        .set("Accept", "application/json");
    matches!(exec(req.send_string(&body.to_string())), Ok(resp) if (200..300).contains(&resp.status))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_csrf_meta_tag() {
        let html = r#"<html><head><meta data-x="1" content="tok123" name='csrf-token'><meta name="other" content="no"></head></html>"#;
        assert_eq!(parse_csrf_token(html).as_deref(), Some("tok123"));
        let upper = r#"<META NAME="CSRF-TOKEN" CONTENT="abc"></META>"#;
        assert_eq!(parse_csrf_token(upper).as_deref(), Some("abc"));
        // Attribute names must be word-bounded ("xname" is not "name").
        assert!(parse_csrf_token(r#"<meta xname="csrf-token" content="abc">"#).is_none());
        assert!(parse_csrf_token(r#"<meta name="csrf-token" content="  ">"#).is_none());
        assert!(parse_csrf_token("").is_none());
    }

    #[test]
    fn parses_error_code_and_factors() {
        assert_eq!(error_code(r#"{"errorCode":"BAD"}"#).as_deref(), Some("BAD"));
        assert_eq!(error_code(r#"{"errorCode":" "}"#), None);
        assert_eq!(error_code("nope"), None);

        let arr = r#"[{"factor":"email","status":"enabled"},{"factor":"riotMobile","status":"disabled"},{"factor":"thirdParty","status":"ENABLED"}]"#;
        let f = parse_factors(arr).unwrap();
        assert!(f.email_enabled);
        assert!(!f.riot_mobile_enabled);
        assert!(f.third_party_enabled);

        let obj = r#"{"factors":[{"factor":"riotmobile","status":"enabled"}]}"#;
        let f = parse_factors(obj).unwrap();
        assert!(f.riot_mobile_enabled);
        assert!(!f.email_enabled);

        assert!(parse_factors(r#"{"other":[]}"#).is_none());
        assert!(parse_factors("junk").is_none());
    }

    #[test]
    fn verify_accepted_semantics() {
        assert!(!verify_accepted(400, ""));
        assert!(verify_accepted(200, ""));
        assert!(verify_accepted(204, "  "));
        assert!(verify_accepted(200, "not json"));
        assert!(verify_accepted(200, r#"{"verified":true}"#));
        assert!(!verify_accepted(200, r#"{"verified":false}"#));
        assert!(!verify_accepted(200, r#"{"success":false}"#));
        assert!(verify_accepted(200, r#"{"verified":null}"#));
        assert!(!verify_accepted(200, r#"{"error":"bad"}"#));
        assert!(verify_accepted(200, r#"{"error":null}"#));
        assert!(!verify_accepted(200, r#"{"status":"ERROR"}"#));
        assert!(verify_accepted(200, r#"{"status":"ok"}"#));
    }

    #[test]
    fn parses_cookie_header() {
        let map = parse_cookie_header(Some("ssid=abc; clid=1=2; =skip; csid=x; sub="));
        assert_eq!(map["ssid"], "abc");
        assert_eq!(map["clid"], "1=2");
        assert_eq!(map["csid"], "x");
        assert!(!map.contains_key(""));
        assert!(parse_cookie_header(None).is_empty());
    }

    #[test]
    fn jwt_expiry_and_validity() {
        // {"exp":1700000000,"x":1}
        let payload = URL_SAFE_NO_PAD.encode(br#"{"exp":1700000000}"#);
        let token = format!("hdr.{payload}.sig");
        assert_eq!(jwt_expiry(&token), 1_700_000_000);
        assert!(is_jwt_valid(Some(&token), 1_699_999_999));
        assert!(!is_jwt_valid(Some(&token), 1_700_000_000));
        assert!(!is_jwt_valid(None, 0));
        assert!(!is_jwt_valid(Some(""), 0));
        // Tokens without an exp claim are treated as valid.
        let no_exp = format!("h.{}.s", URL_SAFE_NO_PAD.encode(b"{}"));
        assert_eq!(jwt_expiry(&no_exp), 0);
        assert!(is_jwt_valid(Some(&no_exp), 0));
        assert_eq!(jwt_expiry("garbage"), 0);
    }

    #[test]
    fn url_encoding_matches_java_urlencoder() {
        assert_eq!(url_encode("a b/c:d?e&f"), "a+b%2Fc%3Ad%3Fe%26f");
        assert_eq!(url_encode("A-z_0.9*"), "A-z_0.9*");
        assert_eq!(url_encode("é"), "%C3%A9");
    }

    #[test]
    fn browser_hints_mirror_kotlin() {
        let h = browser_hints(None);
        assert!(h.user_agent.contains("Chrome/150"));
        assert_eq!(h.mobile, "?0");
        assert_eq!(h.platform, "\"Windows\"");
        let android = browser_hints(Some("Mozilla/5.0 (Linux; Android 12) Chrome/120.0 Mobile Safari/537.36"));
        assert!(android.ch_ua.contains("Android WebView"));
        assert_eq!(android.mobile, "?1");
        assert_eq!(android.platform, "\"Android\"");
    }
}
