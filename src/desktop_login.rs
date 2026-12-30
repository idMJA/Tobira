//! Desktop browser sign-in: opens an isolated Chromium-family popup for Riot's sign-in page
//! and captures the resulting session cookies over the DevTools protocol.
//!
//! Android builds get inert stubs so the shared app compiles unchanged.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedLogin {
    pub account_jar: String,
    pub sso: String,
    pub csrf: String,
    pub user_agent: String,
}

impl CapturedLogin {
    pub fn parse_jars(&self) -> Option<(BTreeMap<String, String>, BTreeMap<String, String>)> {
        let account = serde_json::from_str::<BTreeMap<String, String>>(&self.account_jar).ok()?;
        let sso = serde_json::from_str::<BTreeMap<String, String>>(&self.sso).ok()?;
        if account.is_empty() || !sso.contains_key("ssid") {
            return None;
        }
        Some((account, sso))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopLoginEvent {
    Ready {
        request_id: i64,
        login: CapturedLogin,
    },
    Closed {
        request_id: i64,
    },
    Failed {
        request_id: i64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    NoBrowser,
    LaunchFailed,
}

static EVENTS: Mutex<VecDeque<DesktopLoginEvent>> = Mutex::new(VecDeque::new());
static WAKER: Mutex<Option<rune::Waker>> = Mutex::new(None);

pub fn set_waker(waker: rune::Waker) {
    if let Ok(mut slot) = WAKER.lock() {
        *slot = Some(waker);
    }
}

fn wake() {
    let waker = WAKER.lock().ok().and_then(|slot| slot.clone());
    if let Some(waker) = waker {
        waker();
    }
}

fn queue_event(event: DesktopLoginEvent) {
    if let Ok(mut queue) = EVENTS.lock() {
        queue.push_back(event);
    }
    wake();
}

pub fn drain_events() -> Vec<DesktopLoginEvent> {
    EVENTS
        .lock()
        .map(|mut queue| queue.drain(..).collect())
        .unwrap_or_default()
}

#[cfg(not(target_os = "android"))]
mod imp {
    use std::collections::{BTreeMap, HashMap};
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Condvar, LazyLock, Mutex};
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::{CapturedLogin, DesktopLoginEvent, StartError, queue_event};

    static SESSIONS: LazyLock<Mutex<HashMap<i64, Arc<SessionControl>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    static SESSIONS_DONE: Condvar = Condvar::new();

    struct SessionControl {
        stop: AtomicBool,
    }

    impl SessionControl {
        fn stop(&self) {
            self.stop.store(true, Ordering::SeqCst);
        }

        fn is_stopped(&self) -> bool {
            self.stop.load(Ordering::SeqCst)
        }
    }

    #[cfg(test)]
    thread_local! {
        static TEST_START: std::cell::RefCell<Option<Result<(), StartError>>> =
            const { std::cell::RefCell::new(None) };
    }

    #[cfg(test)]
    pub fn set_test_start_result(result: Result<(), StartError>) {
        TEST_START.with(|slot| *slot.borrow_mut() = Some(result));
    }

    #[cfg(test)]
    pub fn push_event_for_test(event: DesktopLoginEvent) {
        queue_event(event);
    }

    fn unregister(request_id: i64) {
        if let Ok(mut sessions) = SESSIONS.lock() {
            sessions.remove(&request_id);
        }
        SESSIONS_DONE.notify_all();
    }

    pub fn close_browser_login(request_id: i64) {
        let control = SESSIONS
            .lock()
            .ok()
            .and_then(|sessions| sessions.get(&request_id).cloned());
        if let Some(control) = control {
            control.stop();
        }
    }

    #[allow(dead_code)]
    pub fn shutdown_all() {
        let controls: Vec<Arc<SessionControl>> = SESSIONS
            .lock()
            .map(|sessions| sessions.values().cloned().collect())
            .unwrap_or_default();
        for control in &controls {
            control.stop();
        }
        if let Ok(mut sessions) = SESSIONS.lock() {
            let deadline = Instant::now() + Duration::from_secs(4);
            while !sessions.is_empty() {
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                let Ok((guard, timeout)) =
                    SESSIONS_DONE.wait_timeout(sessions, deadline.saturating_duration_since(now))
                else {
                    break;
                };
                sessions = guard;
                if timeout.timed_out() {
                    break;
                }
            }
        }
    }

    pub fn start_browser_login(request_id: i64) -> Result<(), StartError> {
        #[cfg(test)]
        {
            let override_result = TEST_START.with(|slot| slot.borrow_mut().take());
            if let Some(result) = override_result {
                return result;
            }
        }
        let browser = find_browser().ok_or(StartError::NoBrowser)?;
        let profile = create_profile_dir().ok_or(StartError::LaunchFailed)?;
        let control = Arc::new(SessionControl {
            stop: AtomicBool::new(false),
        });
        if let Ok(mut sessions) = SESSIONS.lock() {
            sessions.insert(request_id, Arc::clone(&control));
        }
        let thread_profile = profile.clone();
        let spawned = std::thread::Builder::new()
            .name("tobira-browser-login".into())
            .spawn(move || {
                let event = run_browser(request_id, &browser, &thread_profile, &control);
                cleanup_profile(&thread_profile);
                unregister(request_id);
                if let Some(event) = event
                    && !control.is_stopped()
                {
                    queue_event(event);
                }
            });
        if spawned.is_err() {
            unregister(request_id);
            cleanup_profile(&profile);
            return Err(StartError::LaunchFailed);
        }
        Ok(())
    }

    fn run_browser(
        request_id: i64,
        browser: &Path,
        profile: &Path,
        control: &SessionControl,
    ) -> Option<DesktopLoginEvent> {
        let mut cmd = Command::new(browser);
        cmd.arg(format!("--user-data-dir={}", profile.display()))
            .arg("--remote-debugging-port=0")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--password-store=basic")
            .arg("--disable-sync")
            .arg("--disable-extensions")
            .arg("--disable-default-apps")
            .arg("--disable-features=Translate,MediaRouter")
            .arg("--window-size=520,820")
            .arg("--app=https://account.riotgames.com/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(_) => return Some(DesktopLoginEvent::Failed { request_id }),
        };
        let (event, mut ws) = capture_loop(request_id, &mut child, profile, control);
        if let Some(client) = ws.as_mut() {
            let _ = client.send_raw(&json!({"id": 0, "method": "Browser.close"}));
        }
        drop(ws);
        for _ in 0..15 {
            match child.try_wait() {
                Ok(Some(_)) => return event,
                Ok(None) => std::thread::sleep(Duration::from_millis(60)),
                Err(_) => break,
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        event
    }

    enum PortWait {
        Port(u16),
        Stopped,
        Failed,
    }

    fn wait_for_port(child: &mut Child, profile: &Path, control: &SessionControl) -> PortWait {
        let port_file = profile.join("DevToolsActivePort");
        let deadline = Instant::now() + Duration::from_secs(25);
        loop {
            if control.is_stopped() {
                return PortWait::Stopped;
            }
            if matches!(child.try_wait(), Ok(Some(_))) {
                return PortWait::Failed;
            }
            if let Ok(text) = std::fs::read_to_string(&port_file) {
                if let Some(port) = text
                    .lines()
                    .next()
                    .and_then(|line| line.trim().parse::<u16>().ok())
                {
                    return PortWait::Port(port);
                }
            }
            if Instant::now() >= deadline {
                return PortWait::Failed;
            }
            if interruptible_sleep(100, control) {
                return PortWait::Stopped;
            }
        }
    }

    fn capture_loop(
        request_id: i64,
        child: &mut Child,
        profile: &Path,
        control: &SessionControl,
    ) -> (Option<DesktopLoginEvent>, Option<WsClient>) {
        let port = match wait_for_port(child, profile, control) {
            PortWait::Port(port) => port,
            PortWait::Stopped => return (None, None),
            PortWait::Failed => {
                return (
                    Some(DesktopLoginEvent::Failed { request_id }),
                    None,
                );
            }
        };
        let target_deadline = Instant::now() + Duration::from_secs(10);
        let target_id = loop {
            if control.is_stopped() {
                return (None, None);
            }
            if child_exited(child) {
                return (Some(DesktopLoginEvent::Closed { request_id }), None);
            }
            if let Some(id) = find_page_target(port) {
                break id;
            }
            if Instant::now() >= target_deadline {
                return (Some(DesktopLoginEvent::Failed { request_id }), None);
            }
            if interruptible_sleep(100, control) {
                return (None, None);
            }
        };
        let mut ws = {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if control.is_stopped() {
                    return (None, None);
                }
                if child_exited(child) {
                    return (Some(DesktopLoginEvent::Closed { request_id }), None);
                }
                match WsClient::connect(port, &format!("/devtools/page/{target_id}")) {
                    Ok(client) => break client,
                    Err(_) if Instant::now() < deadline => {
                        if interruptible_sleep(100, control) {
                            return (None, None);
                        }
                    }
                    Err(_) => return (Some(DesktopLoginEvent::Failed { request_id }), None),
                }
            }
        };

        let deadline = Instant::now() + Duration::from_secs(15 * 60);
        let mut consecutive_errors = 0u32;
        loop {
            if control.is_stopped() {
                return (None, Some(ws));
            }
            if child_exited(child) {
                return (Some(DesktopLoginEvent::Closed { request_id }), Some(ws));
            }
            if Instant::now() >= deadline {
                return (Some(DesktopLoginEvent::Failed { request_id }), Some(ws));
            }
            match evaluate_page(&mut ws) {
                Some(state) => {
                    consecutive_errors = 0;
                    if on_account_page(&state.href, &state.ready) {
                        if let Some(cookies) = fetch_cookies(&mut ws) {
                            if let Some(login) =
                                captured_from_cookies(&cookies, now_ms(), &state)
                            {
                                return (
                                    Some(DesktopLoginEvent::Ready { request_id, login }),
                                    Some(ws),
                                );
                            }
                        }
                    }
                }
                None => {
                    consecutive_errors += 1;
                    if consecutive_errors > 150 {
                        return (Some(DesktopLoginEvent::Failed { request_id }), Some(ws));
                    }
                }
            }
            if interruptible_sleep(450, control) {
                return (None, Some(ws));
            }
        }
    }

    fn interruptible_sleep(ms: u64, control: &SessionControl) -> bool {
        let mut remaining = ms;
        while remaining > 0 {
            if control.is_stopped() {
                return true;
            }
            let step = remaining.min(50);
            std::thread::sleep(Duration::from_millis(step));
            remaining -= step;
        }
        control.is_stopped()
    }

    fn child_exited(child: &mut Child) -> bool {
        matches!(child.try_wait(), Ok(Some(_)))
    }

    struct PageState {
        href: String,
        ready: String,
        csrf: String,
        ua: String,
    }

    fn evaluate_page(ws: &mut WsClient) -> Option<PageState> {
        let expression = r#"(function(){try{return JSON.stringify({href:String(location.href||""),ready:String(document.readyState||""),csrf:(document.querySelector('meta[name="csrf-token"]')||{}).content||"",ua:String(navigator.userAgent||"")});}catch(e){return "";}})()"#;
        let result = ws
            .call(
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": false,
                }),
            )
            .ok()?;
        let text = result
            .get("result")?
            .get("value")?
            .as_str()?;
        if text.is_empty() {
            return None;
        }
        let value: Value = serde_json::from_str(text).ok()?;
        Some(PageState {
            href: value.get("href")?.as_str()?.to_string(),
            ready: value.get("ready")?.as_str()?.to_string(),
            csrf: value
                .get("csrf")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            ua: value
                .get("ua")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        })
    }

    fn fetch_cookies(ws: &mut WsClient) -> Option<Vec<Value>> {
        let result = ws.call("Storage.getCookies", json!({})).ok()?;
        result.get("cookies")?.as_array().cloned()
    }

    fn captured_from_cookies(
        cookies: &[Value],
        now: i64,
        state: &PageState,
    ) -> Option<CapturedLogin> {
        if state.ua.trim().is_empty() {
            return None;
        }
        let (account, _auth, sso) = jars_from_cookie_values(cookies, now);
        if !sso.contains_key("ssid") || account.is_empty() {
            return None;
        }
        Some(CapturedLogin {
            account_jar: serde_json::to_string(&account).ok()?,
            sso: serde_json::to_string(&sso).ok()?,
            csrf: state.csrf.clone(),
            user_agent: state.ua.clone(),
        })
    }

    pub(super) fn on_account_page(href: &str, ready: &str) -> bool {
        if ready != "complete" {
            return false;
        }
        let Some(rest) = href.strip_prefix("https://") else {
            return false;
        };
        let (host, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        if !host.eq_ignore_ascii_case("account.riotgames.com") {
            return false;
        }
        let lower = path.to_ascii_lowercase();
        !(lower.contains("/log-in")
            || lower.contains("/login")
            || lower.contains("/oauth2/")
            || lower.contains("/sign-in")
            || lower.contains("/authorize"))
    }

    fn cookie_host_matches(host: &str, domain: &str) -> bool {
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        if domain.is_empty() {
            return false;
        }
        host == domain || host.ends_with(&format!(".{domain}"))
    }

    pub(super) fn jars_from_cookie_values(
        cookies: &[Value],
        now_ms: i64,
    ) -> (BTreeMap<String, String>, BTreeMap<String, String>, BTreeMap<String, String>) {
        let mut account = BTreeMap::new();
        let mut auth = BTreeMap::new();
        for cookie in cookies {
            let Some(obj) = cookie.as_object() else {
                continue;
            };
            let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
            let value = obj.get("value").and_then(Value::as_str).unwrap_or("");
            let domain = obj.get("domain").and_then(Value::as_str).unwrap_or("");
            if name.is_empty() || value.is_empty() {
                continue;
            }
            let expires = obj
                .get("expires")
                .and_then(Value::as_f64)
                .unwrap_or(-1.0);
            if expires > 0.0 && (expires * 1000.0) as i64 <= now_ms {
                continue;
            }
            if cookie_host_matches("account.riotgames.com", domain) {
                account.insert(name.to_string(), value.to_string());
            }
            if cookie_host_matches("auth.riotgames.com", domain) {
                auth.insert(name.to_string(), value.to_string());
            }
        }
        let mut sso = BTreeMap::new();
        for name in crate::core::riot::SSO_COOKIE_NAMES {
            if let Some(value) = auth.get(*name).or_else(|| account.get(*name))
                && !value.is_empty()
            {
                sso.insert((*name).to_string(), value.clone());
            }
        }
        (account, auth, sso)
    }

    fn find_browser() -> Option<PathBuf> {
        if let Some(raw) = std::env::var_os("TOBIRA_BROWSER") {
            let path = PathBuf::from(raw);
            if path.components().count() > 1 || path.is_absolute() {
                if is_executable_file(&path) {
                    return Some(path);
                }
            } else if let Some(found) = find_in_path(&path.to_string_lossy()) {
                return Some(found);
            }
        }
        #[cfg(target_os = "macos")]
        {
            for candidate in [
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                "/Applications/Chromium.app/Contents/MacOS/Chromium",
                "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
                "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            ] {
                let path = PathBuf::from(candidate);
                if is_executable_file(&path) {
                    return Some(path);
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            for var in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
                if let Some(base) = std::env::var_os(var) {
                    for rel in [
                        "Google\\Chrome\\Application\\chrome.exe",
                        "Chromium\\Application\\chrome.exe",
                        "BraveSoftware\\Brave-Browser\\Application\\brave.exe",
                        "Microsoft\\Edge\\Application\\msedge.exe",
                    ] {
                        let path = PathBuf::from(&base).join(rel);
                        if is_executable_file(&path) {
                            return Some(path);
                        }
                    }
                }
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let candidates: &[&str] = &[
            "google-chrome-stable",
            "google-chrome",
            "chromium",
            "chromium-browser",
            "brave-browser",
            "brave",
            "microsoft-edge-stable",
            "microsoft-edge",
        ];
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let candidates: &[&str] = &["google-chrome", "chromium", "brave", "msedge"];
        for candidate in candidates {
            if let Some(found) = find_in_path(candidate) {
                return Some(found);
            }
        }
        None
    }

    fn find_in_path(name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
            #[cfg(target_os = "windows")]
            {
                let exe = dir.join(format!("{name}.exe"));
                if is_executable_file(&exe) {
                    return Some(exe);
                }
            }
        }
        None
    }

    fn is_executable_file(path: &Path) -> bool {
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        if !meta.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            meta.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            true
        }
    }

    fn create_profile_dir() -> Option<PathBuf> {
        let mut bytes = [0u8; 8];
        getrandom::getrandom(&mut bytes).ok()?;
        let suffix: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let dir = std::env::temp_dir().join(format!(
            "tobira-browser-login-{}-{suffix}",
            std::process::id()
        ));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).ok()?;
        Some(dir)
    }

    fn cleanup_profile(dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
    }

    fn find_page_target(port: u16) -> Option<String> {
        let raw = http_get_json(port, "/json/list")?;
        let items = raw.as_array()?;
        let mut fallback = None;
        for item in items {
            if item.get("type").and_then(Value::as_str) != Some("page") {
                continue;
            }
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            let url = item.get("url").and_then(Value::as_str).unwrap_or("");
            if url.contains("riotgames.com") {
                return Some(id.to_string());
            }
            if !url.starts_with("devtools://") && fallback.is_none() {
                fallback = Some(id.to_string());
            }
        }
        fallback
    }

    fn http_get_json(port: u16, path: &str) -> Option<Value> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(600)).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .ok()?;
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .ok()?;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).ok()?;
        let mut raw = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => raw.extend_from_slice(&tmp[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    break;
                }
                Err(_) => return None,
            }
        }
        let body = parse_http_body(&raw)?;
        serde_json::from_str(&body).ok()
    }

    fn parse_http_body(raw: &[u8]) -> Option<String> {
        let split = find_bytes(raw, b"\r\n\r\n")?;
        let head = std::str::from_utf8(&raw[..split]).ok()?;
        let mut lines = head.split("\r\n");
        let status = lines.next()?;
        if !status.contains(" 200") {
            return None;
        }
        let mut content_length = None;
        let mut chunked = false;
        for line in lines {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            if key.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse::<usize>().ok();
            } else if key.eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
        }
        let body = &raw[split + 4..];
        if chunked {
            let decoded = decode_chunked(body)?;
            return String::from_utf8(decoded).ok();
        }
        if let Some(len) = content_length {
            if body.len() < len {
                return None;
            }
            return String::from_utf8(body[..len].to_vec()).ok();
        }
        String::from_utf8(body.to_vec()).ok()
    }

    fn decode_chunked(mut rest: &[u8]) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            let pos = find_bytes(rest, b"\r\n")?;
            let size_line = std::str::from_utf8(&rest[..pos]).ok()?;
            let size_text = size_line.split(';').next()?.trim();
            let size = usize::from_str_radix(size_text, 16).ok()?;
            rest = &rest[pos + 2..];
            if size == 0 {
                break;
            }
            if rest.len() < size + 2 {
                return None;
            }
            out.extend_from_slice(&rest[..size]);
            rest = &rest[size + 2..];
        }
        Some(out)
    }

    fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        if needle.is_empty() || haystack.len() < needle.len() {
            return None;
        }
        (0..=haystack.len() - needle.len()).find(|&i| &haystack[i..i + needle.len()] == needle)
    }

    pub(super) struct WsClient {
        stream: TcpStream,
        buf: Vec<u8>,
        next_id: u64,
    }

    impl WsClient {
        pub(super) fn connect(port: u16, path: &str) -> Result<Self, String> {
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            let mut stream =
                TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| e.to_string())?;
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .map_err(|e| e.to_string())?;
            stream
                .set_write_timeout(Some(Duration::from_secs(3)))
                .map_err(|e| e.to_string())?;
            let mut key_bytes = [0u8; 16];
            getrandom::getrandom(&mut key_bytes).map_err(|e| e.to_string())?;
            use base64::Engine;
            let key = base64::engine::general_purpose::STANDARD.encode(key_bytes);
            let request = format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
            );
            stream
                .write_all(request.as_bytes())
                .map_err(|e| e.to_string())?;
            let mut raw = Vec::new();
            loop {
                if let Some(pos) = find_bytes(&raw, b"\r\n\r\n") {
                    let head = std::str::from_utf8(&raw[..pos]).map_err(|e| e.to_string())?;
                    let status = head.lines().next().unwrap_or("");
                    if !status.contains(" 101") {
                        return Err("websocket handshake rejected".into());
                    }
                    let rest = raw[pos + 4..].to_vec();
                    return Ok(Self {
                        stream,
                        buf: rest,
                        next_id: 0,
                    });
                }
                let mut tmp = [0u8; 1024];
                let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
                if n == 0 {
                    return Err("websocket handshake closed".into());
                }
                raw.extend_from_slice(&tmp[..n]);
                if raw.len() > 16384 {
                    return Err("websocket handshake too large".into());
                }
            }
        }

        pub(super) fn send_raw(&mut self, value: &Value) -> Result<(), String> {
            let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
            self.write_frame(0x1, text.as_bytes())
        }

        fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), String> {
            let mut frame = Vec::with_capacity(payload.len() + 14);
            frame.push(0x80 | opcode);
            let len = payload.len();
            if len < 126 {
                frame.push(0x80 | len as u8);
            } else if len <= u16::MAX as usize {
                frame.push(0x80 | 126);
                frame.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                frame.push(0x80 | 127);
                frame.extend_from_slice(&(len as u64).to_be_bytes());
            }
            let mut mask = [0u8; 4];
            getrandom::getrandom(&mut mask).map_err(|e| e.to_string())?;
            frame.extend_from_slice(&mask);
            for (i, b) in payload.iter().enumerate() {
                frame.push(b ^ mask[i % 4]);
            }
            self.stream.write_all(&frame).map_err(|e| e.to_string())?;
            self.stream.flush().map_err(|e| e.to_string())
        }

        fn need(&mut self, n: usize) -> Result<(), String> {
            while self.buf.len() < n {
                let mut tmp = [0u8; 4096];
                let read = self.stream.read(&mut tmp).map_err(|e| e.to_string())?;
                if read == 0 {
                    return Err("websocket closed".into());
                }
                self.buf.extend_from_slice(&tmp[..read]);
            }
            Ok(())
        }

        fn read_frame(&mut self) -> Result<(bool, u8, Vec<u8>), String> {
            self.need(2)?;
            let b0 = self.buf[0];
            let b1 = self.buf[1];
            let fin = b0 & 0x80 != 0;
            let opcode = b0 & 0x0f;
            let masked = b1 & 0x80 != 0;
            let mut len = (b1 & 0x7f) as usize;
            let mut header = 2usize;
            if len == 126 {
                self.need(4)?;
                len = u16::from_be_bytes([self.buf[2], self.buf[3]]) as usize;
                header = 4;
            } else if len == 127 {
                self.need(10)?;
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&self.buf[2..10]);
                len = u64::from_be_bytes(arr) as usize;
                header = 10;
            }
            if len > 16 * 1024 * 1024 {
                return Err("websocket frame too large".into());
            }
            let mask = if masked {
                self.need(header + 4)?;
                let mut mask = [0u8; 4];
                mask.copy_from_slice(&self.buf[header..header + 4]);
                header += 4;
                Some(mask)
            } else {
                None
            };
            self.need(header + len)?;
            let mut payload = self.buf[header..header + len].to_vec();
            self.buf.drain(..header + len);
            if let Some(mask) = mask {
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
            }
            Ok((fin, opcode, payload))
        }

        pub(super) fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
            self.next_id += 1;
            let id = self.next_id;
            self.send_raw(&json!({"id": id, "method": method, "params": params}))?;
            let mut fragments: Option<Vec<u8>> = None;
            loop {
                let (fin, opcode, payload) = self.read_frame()?;
                match opcode {
                    0x9 => self.write_frame(0xA, &payload)?,
                    0xA => {}
                    0x8 => return Err("websocket closed".into()),
                    0x1 | 0x2 => {
                        if let Some(buf) = fragments.as_mut() {
                            buf.extend_from_slice(&payload);
                        } else {
                            fragments = Some(payload);
                        }
                        if fin {
                            let complete = fragments.take().unwrap_or_default();
                            if let Some(value) = response_for(&complete, id)? {
                                return Ok(value);
                            }
                        }
                    }
                    0x0 => {
                        if let Some(buf) = fragments.as_mut() {
                            buf.extend_from_slice(&payload);
                            if fin {
                                let complete = fragments.take().unwrap_or_default();
                                if let Some(value) = response_for(&complete, id)? {
                                    return Ok(value);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn response_for(message: &[u8], id: u64) -> Result<Option<Value>, String> {
        let Ok(value) = serde_json::from_slice::<Value>(message) else {
            return Ok(None);
        };
        if value.get("id").and_then(Value::as_u64) != Some(id) {
            return Ok(None);
        }
        if let Some(err) = value.get("error") {
            return Err(err.to_string());
        }
        Ok(Some(value.get("result").cloned().unwrap_or(Value::Null)))
    }

    fn now_ms() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::net::TcpListener;

        #[test]
        fn cookie_jars_filter_hosts_expiry_and_sso_names() {
            let now = 1_800_000_000_000i64;
            let cookies = vec![
                json!({"name":"ssid","value":"sess","domain":".riotgames.com","expires":-1}),
                json!({"name":"clid","value":"cl","domain":".riotgames.com","expires":now as f64 / 1000.0 + 60.0}),
                json!({"name":"a12l-csrf-prod","value":"csrf-cookie","domain":"account.riotgames.com","expires":-1}),
                json!({"name":"old","value":"gone","domain":".riotgames.com","expires":now as f64 / 1000.0 - 60.0}),
                json!({"name":"other","value":"x","domain":"example.com","expires":-1}),
                json!({"name":"empty","value":"","domain":".riotgames.com","expires":-1}),
            ];
            let (account, auth, sso) = jars_from_cookie_values(&cookies, now);
            assert_eq!(account.get("ssid").map(String::as_str), Some("sess"));
            assert_eq!(account.get("a12l-csrf-prod").map(String::as_str), Some("csrf-cookie"));
            assert!(!account.contains_key("old"));
            assert!(!account.contains_key("other"));
            assert!(!account.contains_key("empty"));
            assert_eq!(auth.get("ssid").map(String::as_str), Some("sess"));
            assert!(!auth.contains_key("a12l-csrf-prod"));
            assert_eq!(sso.get("ssid").map(String::as_str), Some("sess"));
            assert_eq!(sso.get("clid").map(String::as_str), Some("cl"));
            assert!(!sso.contains_key("a12l-csrf-prod"));
            assert_eq!(sso.len(), 2);

            // Without ssid, capture is not complete.
            let incomplete = vec![json!({"name":"clid","value":"cl","domain":".riotgames.com","expires":-1})];
            let state = PageState {
                href: "https://account.riotgames.com/".into(),
                ready: "complete".into(),
                csrf: String::new(),
                ua: "Chrome/1".into(),
            };
            assert!(captured_from_cookies(&incomplete, now, &state).is_none());
            let full = vec![json!({"name":"ssid","value":"sess","domain":".riotgames.com","expires":-1})];
            let captured = captured_from_cookies(&full, now, &state).unwrap();
            assert_eq!(captured.user_agent, "Chrome/1");
            let sso_json: BTreeMap<String, String> = serde_json::from_str(&captured.sso).unwrap();
            assert_eq!(sso_json.get("ssid").map(String::as_str), Some("sess"));
        }

        #[test]
        fn captured_login_parses_valid_jars_only() {
            let ok = crate::desktop_login::CapturedLogin {
                account_jar: r#"{"ssid":"sess"}"#.into(),
                sso: r#"{"ssid":"sess","clid":"c"}"#.into(),
                csrf: "csrf".into(),
                user_agent: "Chrome/1".into(),
            };
            let (account, sso) = ok.parse_jars().unwrap();
            assert_eq!(account.get("ssid").map(String::as_str), Some("sess"));
            assert_eq!(sso.get("clid").map(String::as_str), Some("c"));

            let no_ssid = crate::desktop_login::CapturedLogin {
                sso: r#"{"clid":"c"}"#.into(),
                ..ok.clone()
            };
            assert!(no_ssid.parse_jars().is_none());
            let empty_account = crate::desktop_login::CapturedLogin {
                account_jar: "{}".into(),
                ..ok.clone()
            };
            assert!(empty_account.parse_jars().is_none());
            let bad_json = crate::desktop_login::CapturedLogin {
                account_jar: "not json".into(),
                ..ok
            };
            assert!(bad_json.parse_jars().is_none());
        }

        #[test]
        fn account_page_detection_waits_for_complete_account_url() {
            assert!(on_account_page("https://account.riotgames.com/", "complete"));
            assert!(on_account_page("http://account.riotgames.com/", "complete") == false);
            assert!(!on_account_page("https://account.riotgames.com/log-in", "complete"));
            assert!(!on_account_page("https://account.riotgames.com/login", "complete"));
            assert!(!on_account_page("https://account.riotgames.com/oauth2/authorize", "complete"));
            assert!(!on_account_page("https://account.riotgames.com/", "loading"));
            assert!(!on_account_page("https://auth.riotgames.com/", "complete"));
            assert!(!on_account_page("https://account.riotgames.com.evil.test/", "complete"));
        }

        #[test]
        fn websocket_client_round_trip_against_local_mock() {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut raw = Vec::new();
                let mut tmp = [0u8; 1024];
                loop {
                    let n = stream.read(&mut tmp).unwrap();
                    raw.extend_from_slice(&tmp[..n]);
                    if find_bytes(&raw, b"\r\n\r\n").is_some() {
                        break;
                    }
                }
                stream
                    .write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n")
                    .unwrap();
                // Read the masked client request frame.
                let mut head = [0u8; 2];
                stream.read_exact(&mut head).unwrap();
                let mut len = (head[1] & 0x7f) as usize;
                assert_ne!(head[1] & 0x80, 0);
                if len == 126 {
                    let mut ext = [0u8; 2];
                    stream.read_exact(&mut ext).unwrap();
                    len = u16::from_be_bytes(ext) as usize;
                }
                let mut mask = [0u8; 4];
                stream.read_exact(&mut mask).unwrap();
                let mut payload = vec![0u8; len];
                stream.read_exact(&mut payload).unwrap();
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
                let req: Value = serde_json::from_slice(&payload).unwrap();
                assert_eq!(req["method"], "Runtime.evaluate");
                // Send a ping followed by the response to exercise control-frame handling.
                stream.write_all(&[0x89, 0x02, b'h', b'i']).unwrap();
                // Read the pong (masked).
                let mut pong_head = [0u8; 2];
                stream.read_exact(&mut pong_head).unwrap();
                assert_eq!(pong_head[0], 0x8A);
                let mut pong_mask = [0u8; 4];
                stream.read_exact(&mut pong_mask).unwrap();
                let mut pong = vec![0u8; (pong_head[1] & 0x7f) as usize];
                stream.read_exact(&mut pong).unwrap();
                let body = serde_json::to_vec(&json!({
                    "id": req["id"],
                    "result": {"result": {"value": "{\"href\":\"https://account.riotgames.com/\",\"ready\":\"complete\",\"csrf\":\"\",\"ua\":\"Chrome/1\"}"}}
                }))
                .unwrap();
                let mut frame = vec![0x81];
                if body.len() < 126 {
                    frame.push(body.len() as u8);
                } else {
                    frame.push(126);
                    frame.extend_from_slice(&(body.len() as u16).to_be_bytes());
                }
                frame.extend_from_slice(&body);
                stream.write_all(&frame).unwrap();
            });
            let mut ws = WsClient::connect(port, "/devtools/page/mock").unwrap();
            let state = evaluate_page(&mut ws).unwrap();
            assert_eq!(state.href, "https://account.riotgames.com/");
            assert_eq!(state.ready, "complete");
            server.join().unwrap();
        }

        #[test]
        fn headless_chrome_smoke_when_browser_env_set() {
            let Ok(browser) = std::env::var("TOBIRA_TEST_BROWSER") else {
                return;
            };
            let profile = create_profile_dir().unwrap();
            let mut child = Command::new(browser)
                .arg(format!("--user-data-dir={}", profile.display()))
                .arg("--headless=new")
                .arg("--remote-debugging-port=0")
                .arg("--no-first-run")
                .arg("--no-default-browser-check")
                .arg("--password-store=basic")
                .arg("about:blank")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let control = SessionControl {
                stop: AtomicBool::new(false),
            };
            let port = match wait_for_port(&mut child, &profile, &control) {
                PortWait::Port(port) => port,
                _ => panic!("headless browser did not open a devtools port"),
            };
            let deadline = Instant::now() + Duration::from_secs(10);
            let target = loop {
                if let Some(id) = find_page_target(port) {
                    break id;
                }
                assert!(Instant::now() < deadline, "no page target");
                std::thread::sleep(Duration::from_millis(100));
            };
            let mut ws = WsClient::connect(port, &format!("/devtools/page/{target}")).unwrap();
            let result = ws
                .call(
                    "Runtime.evaluate",
                    json!({"expression": "1 + 1", "returnByValue": true}),
                )
                .unwrap();
            assert_eq!(result["result"]["value"].as_i64(), Some(2));
            let cookies = fetch_cookies(&mut ws).unwrap();
            assert!(cookies.is_empty());
            let _ = ws.send_raw(&json!({"id": 0, "method": "Browser.close"}));
            drop(ws);
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                if let Ok(Some(_)) = child.try_wait() {
                    break;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            cleanup_profile(&profile);
        }
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::{StartError};

    pub fn start_browser_login(_request_id: i64) -> Result<(), StartError> {
        Err(StartError::NoBrowser)
    }

    pub fn close_browser_login(_request_id: i64) {}

    #[allow(dead_code)]
    pub fn shutdown_all() {}
}

#[allow(unused_imports)]
pub use imp::{close_browser_login, shutdown_all, start_browser_login};
#[cfg(all(test, not(target_os = "android")))]
pub use imp::{push_event_for_test, set_test_start_result};
