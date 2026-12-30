//! Application state, routing, local persistence, and background Riot jobs.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rune::{Latest, TextEdit, Tx};

use crate::core::backup::{self, BackupContent, RestoreMode, RestoreSummary};
use crate::core::drive::{
    self, DriveAuth, DriveBackend, DriveClient, DriveError, DriveFile, OAuthClient, OAuthPending,
};
use crate::core::push::{self, FcmPushClient, PushStop};
use crate::core::qr;
use crate::core::riot::{self, EnableFailure, QrSessionInfo, RiotError};
use crate::core::riot_controller;
use crate::core::sync::{self, BackupErrorKind, SyncKey, SyncMarkers, SyncOutcome};
use crate::core::totp;
use crate::core::transfer;
use crate::core::vault::{Account, RiotSession, VaultData};
use crate::i18n::{AppLang, Strings, strings_for};
use crate::store::{
    BackupKeyState, BackupMeta, LockMode, LockSecretIssue, Prefs, RestoreCandidate, Store,
    validate_lock_secret,
};

pub const APP_LOCK_IDLE_MS: i64 = 5 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Home,
    AddAccount,
    Settings,
    SettingsAccounts,
    Backup,
    Link { account_id: String },
    Enroll,
    ScanSignIn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    AddSheet,
    Language,
    DeleteAccount { id: String },
    CopyKey { id: String },
    Transfer { id: String },
    UnlinkAll,
    BackupCreate { replace_cloud: bool },
    BackupChange,
    BackupUnlock,
    BackupForget,
    DriveDisconnect,
    DriveReplace,
    RestorePassword,
    RestorePreview,
    QrSignIn,
    PushApproval,
    ReplaceRiotMobile,
    AppLockEnable,
    AppLockChange,
    AppLockDisable,
}

impl Dialog {
    pub fn trigger_key(&self) -> String {
        match self {
            Dialog::AddSheet => "fab-add".into(),
            Dialog::Language => "settings-language".into(),
            Dialog::DeleteAccount { id } => format!("acc-delete-{id}"),
            Dialog::CopyKey { id } => format!("acc-copy-{id}"),
            Dialog::Transfer { id } => format!("acc-transfer-{id}"),
            Dialog::UnlinkAll => "settings-unlink-all".into(),
            Dialog::BackupCreate { .. } => "backup-password-primary".into(),
            Dialog::BackupChange => "backup-password-primary".into(),
            Dialog::BackupUnlock => "backup-password-primary".into(),
            Dialog::BackupForget => "backup-password-forget".into(),
            Dialog::DriveDisconnect => "backup-drive-disconnect".into(),
            Dialog::DriveReplace => "backup-drive-replace".into(),
            Dialog::RestorePassword => "backup-local-restore".into(),
            Dialog::RestorePreview => "dialog-confirm".into(),
            Dialog::QrSignIn => "qr-row".into(),
            Dialog::PushApproval => "toggle-push".into(),
            Dialog::ReplaceRiotMobile => "desktop-login-card".into(),
            Dialog::AppLockEnable | Dialog::AppLockChange => "settings-app-lock".into(),
            Dialog::AppLockDisable => "settings-app-lock-disable".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ActivationDone {
    pub account_id: String,
    pub label: String,
    pub result: Result<(), RiotError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreSource {
    Local,
    Drive { file: DriveFile, email: Option<String> },
}

impl RestoreSource {
    pub fn is_drive(&self) -> bool {
        matches!(self, RestoreSource::Drive { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveJobKind {
    Connect,
    Sync,
    Restore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriveFailure {
    NotConfigured,
    Auth,
    Cancelled,
    Kind(BackupErrorKind),
}

fn drive_failure(err: DriveError) -> DriveFailure {
    match err {
        DriveError::Unauthorized => DriveFailure::Auth,
        DriveError::Cancelled => DriveFailure::Cancelled,
        DriveError::Config(_) => DriveFailure::NotConfigured,
        other => DriveFailure::Kind(BackupErrorKind::from_drive(&other)),
    }
}

#[derive(Clone, Debug)]
pub struct ConnectDone {
    pub auth: DriveAuth,
    pub email: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SyncDone {
    pub auth: Option<DriveAuth>,
    pub outcome: SyncOutcome,
    pub local_hash_at_start: String,
}

#[derive(Clone, Debug)]
pub struct RestoreDone {
    pub auth: Option<DriveAuth>,
    pub text: String,
    pub file: DriveFile,
    pub email: Option<String>,
}

#[derive(Clone, Debug)]
pub enum DriveJobDone {
    Connect(Result<ConnectDone, DriveFailure>),
    Sync {
        result: Result<SyncDone, DriveFailure>,
        manual: bool,
    },
    Restore(Result<RestoreDone, DriveFailure>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrRequest {
    pub suuid: String,
    pub cluster: String,
}

#[derive(Clone, Debug)]
pub struct QrInfoDone {
    pub generation: u64,
    pub account_id: String,
    pub info: Result<QrSessionInfo, RiotError>,
    pub session: Option<RiotSession>,
}

#[derive(Clone, Debug)]
pub struct QrApproveDone {
    pub generation: u64,
    pub account_id: String,
    pub result: Result<(), RiotError>,
    pub session: Option<RiotSession>,
}

#[derive(Clone, Debug)]
pub struct PushResponseDone {
    pub approve: bool,
    pub result: Result<(), &'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeoTarget {
    Push,
    Qr,
}

#[derive(Clone, Debug)]
pub struct GeoDone {
    pub generation: u64,
    pub target: GeoTarget,
    pub place: Option<String>,
}

#[derive(Clone, Debug)]
pub struct LoginSession {
    pub request_id: i64,
    pub account_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopLoginPhase {
    Waiting,
    Busy,
    ReplaceRequired,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct DesktopLoginState {
    pub phase: DesktopLoginPhase,
    pub creds: Option<crate::desktop_login::CapturedLogin>,
}

#[derive(Clone, Debug)]
pub enum LoginSuccess {
    Linked(riot_controller::LinkResult),
    Enrolled(riot_controller::EnrollResult),
}

#[derive(Clone, Debug)]
pub struct LoginDone {
    pub request_id: i64,
    pub vault: VaultData,
    pub result: Result<LoginSuccess, RiotError>,
}

#[derive(Clone, Debug)]
pub enum BackupIoDone {
    Saved(Result<(), String>),
    Read(Result<String, String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QrImportOutcome {
    Found(String),
    NoQr,
    InvalidImage,
    Empty,
}

#[derive(Clone, Debug)]
pub struct QrImportDone {
    pub outcome: QrImportOutcome,
}

static NEXT_HOST_REQUEST: AtomicI64 = AtomicI64::new(1);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn next_host_request() -> i64 {
    NEXT_HOST_REQUEST.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn login_error_is_transient(err: &RiotError) -> bool {
    matches!(
        err,
        RiotError::AccountRejected { .. }
            | RiotError::AccountSessionMissing
            | RiotError::CsrfRejected { .. }
    )
}

#[derive(Clone, Debug)]
pub enum PushEvent {
    Fcm(crate::core::vault::FcmCredentials),
    PersistentIds(Vec<String>),
    SessionPushToken { account_id: String, fcm_token: String },
    SessionAuth { account_id: String, session: RiotSession },
    Status(String),
    Push(BTreeMap<String, String>),
}

struct PushConn {
    stopped: Arc<AtomicBool>,
    client: Arc<Mutex<Option<PushStop>>>,
    session_ids: BTreeSet<String>,
}

impl PushConn {
    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Ok(guard) = self.client.lock()
            && let Some(stop) = guard.as_ref()
        {
            stop.stop();
        }
    }
}

pub fn push_should_run(vault: &VaultData) -> bool {
    vault.push_enabled && !vault.sessions.is_empty()
}

fn push_sleep(stopped: &AtomicBool, total_ms: u64) {
    let deadline = std::time::Instant::now() + Duration::from_millis(total_ms);
    while std::time::Instant::now() < deadline {
        if stopped.load(Ordering::SeqCst) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100).min(deadline - std::time::Instant::now()));
    }
}

fn register_push_devices(
    local: &mut VaultData,
    creds: &crate::core::vault::FcmCredentials,
    send: &impl Fn(PushEvent),
    stopped: &AtomicBool,
) {
    let ids: Vec<String> = local.sessions.keys().cloned().collect();
    for account_id in ids {
        if stopped.load(Ordering::SeqCst) {
            return;
        }
        let Some(session) = local.sessions.get(&account_id).cloned() else {
            continue;
        };
        if session.push_token.as_deref() == Some(creds.fcm_token.as_str()) {
            continue;
        }
        let now_s = now_ms() / 1000;
        let mut scratch = local.clone();
        let Some(token) = riot_controller::ensure_access_token(&mut scratch, &account_id, now_s)
        else {
            continue;
        };
        if let Some(updated) = scratch.sessions.get(&account_id).cloned() {
            local.sessions.insert(account_id.clone(), updated.clone());
            send(PushEvent::SessionAuth {
                account_id: account_id.clone(),
                session: updated,
            });
        }
        if stopped.load(Ordering::SeqCst) {
            return;
        }
        if riot::register_push_device(&token, &creds.fcm_token) {
            if let Some(session) = local.sessions.get_mut(&account_id) {
                session.push_token = Some(creds.fcm_token.clone());
            }
            send(PushEvent::SessionPushToken {
                account_id,
                fcm_token: creds.fcm_token.clone(),
            });
        }
    }
}

fn push_worker(
    mut local: VaultData,
    send: impl Fn(PushEvent),
    stopped: Arc<AtomicBool>,
    client_slot: Arc<Mutex<Option<PushStop>>>,
) {
    send(PushEvent::Status("connecting".into()));
    while !stopped.load(Ordering::SeqCst) {
        let creds = match local.fcm.clone() {
            Some(creds) => creds,
            None => match push::register_fcm() {
                Ok(creds) => {
                    local.fcm = Some(creds.clone());
                    send(PushEvent::Fcm(creds.clone()));
                    creds
                }
                Err(_) => {
                    send(PushEvent::Status("error".into()));
                    push_sleep(&stopped, 15_000);
                    continue;
                }
            },
        };
        if stopped.load(Ordering::SeqCst) {
            return;
        }
        register_push_devices(&mut local, &creds, &send, &stopped);
        if stopped.load(Ordering::SeqCst) {
            return;
        }
        let mut client = FcmPushClient::new(creds.clone(), local.persistent_ids.clone());
        let handle = client.stop_handle();
        if let Ok(mut guard) = client_slot.lock() {
            *guard = Some(handle);
        }
        if stopped.load(Ordering::SeqCst) {
            client.stop_handle().stop();
            return;
        }
        let send_ref = &send;
        let persistent = &mut local.persistent_ids;
        client.run(
            |data, _pid| send_ref(PushEvent::Push(data)),
            |state| send_ref(PushEvent::Status(state.to_string())),
            |ids| {
                *persistent = ids.to_vec();
                send_ref(PushEvent::PersistentIds(ids.to_vec()));
            },
        );
        if let Ok(mut guard) = client_slot.lock() {
            *guard = None;
        }
        send(PushEvent::Status("error".into()));
        let _ = push_sleep(&stopped, 15_000);
    }
}

pub fn sync_error_message(kind: BackupErrorKind, st: &Strings) -> String {
    match kind {
        BackupErrorKind::Auth => st.backup_sync_auth_failed.to_string(),
        BackupErrorKind::Network => st.backup_sync_network_failed.to_string(),
        BackupErrorKind::PasswordMismatch => st.backup_sync_password_mismatch.to_string(),
        BackupErrorKind::Corrupt => st.backup_sync_corrupt.to_string(),
        BackupErrorKind::NoKey => st.backup_sync_no_key.to_string(),
        BackupErrorKind::NoBackup => st.backup_no_backup.to_string(),
        BackupErrorKind::Io | BackupErrorKind::Unknown => st.backup_sync_generic_failed.to_string(),
    }
}

pub struct State {
    pub store: Option<Store>,
    pub vault: VaultData,
    pub prefs: Prefs,
    pub backup_meta: BackupMeta,
    pub route: Route,
    pub dialog: Option<Dialog>,
    pub flash: Option<String>,
    pub flash_until_ms: i64,
    pub revealed: BTreeSet<String>,

    pub add_name: TextEdit,
    pub add_secret: TextEdit,
    pub add_error: Option<String>,

    pub lang_search: TextEdit,
    pub delete_input: TextEdit,
    pub pw_current: TextEdit,
    pub pw_new: TextEdit,
    pub pw_confirm: TextEdit,
    pub dialog_error: Option<String>,

    pub pending_restore_text: Option<String>,
    pub restore_candidate: Option<RestoreCandidate>,
    pub restore_summary: Option<RestoreSummary>,

    pub activation: Latest<ActivationDone>,
    pub now_ms: i64,
    pub last_second: i64,
    pub activating: Option<String>,

    pub drive_job: Latest<DriveJobDone>,
    pub drive_job_active: Option<DriveJobKind>,
    pub drive_syncing: bool,
    pub drive_error: Option<BackupErrorKind>,
    pub can_replace_cloud: bool,
    pub restore_source: RestoreSource,
    pub auto_sync_due_ms: Option<i64>,

    pub qr_request: Option<QrRequest>,
    pub qr_selected: Option<String>,
    pub qr_info: Option<QrSessionInfo>,
    pub qr_info_loading: bool,
    pub qr_info_error: Option<String>,
    pub qr_place: Option<String>,
    pub qr_approve_busy: bool,
    pub qr_approve_error: Option<String>,
    qr_generation: u64,
    pub qr_info_job: Latest<QrInfoDone>,
    pub qr_approve_job: Latest<QrApproveDone>,

    pub pending_push: Option<BTreeMap<String, String>>,
    pub push_queued: VecDeque<BTreeMap<String, String>>,
    pub push_place: Option<String>,
    pub push_busy: bool,
    geo_generation: u64,
    pub geo_job: Latest<GeoDone>,
    pub push_status: String,
    pub push_response_job: Latest<PushResponseDone>,
    push_conn: Option<PushConn>,
    push_rx: Option<Receiver<PushEvent>>,
    push_waker: Option<rune::Waker>,

    pub login: Option<LoginSession>,
    pub login_job: Latest<LoginDone>,
    pub desktop_login: Option<DesktopLoginState>,
    pub scan_request: Option<i64>,
    pub qr_import_busy: bool,
    pub qr_import_error: Option<String>,
    pub qr_import_job: Latest<QrImportDone>,
    pub local_io_job: Latest<BackupIoDone>,
    pub local_io_active: bool,
    pub last_active: bool,
    pub locked: bool,
    pub lock_mode: Option<LockMode>,
    pub lock_invalid: bool,
    pub lock_input: TextEdit,
    pub lock_error: Option<String>,
    pub lock_new_mode: LockMode,
    pub lock_current: TextEdit,
    pub lock_new: TextEdit,
    pub lock_confirm: TextEdit,
    pub lock_last_activity_ms: i64,
    pub lock_last_input: Option<Instant>,
    #[cfg(not(target_os = "android"))]
    pub app_handle: Option<rune::AppHandle<State>>,
    #[cfg(not(target_os = "android"))]
    pub launch_at_login: bool,
    #[cfg(not(target_os = "android"))]
    pub login_item_status: Option<rune::LoginItemStatus>,
    #[cfg(not(target_os = "android"))]
    login_item_seq: u64,
}

impl Default for State {
    fn default() -> Self {
        Self::with_store(Store::from_env())
    }
}

impl State {
    /// A state with no data directory: exercises UI and transitions without touching disk.
    pub fn in_memory() -> Self {
        Self::with_store(None)
    }

    pub(crate) fn with_store(store: Option<Store>) -> Self {
        let locked = store.as_ref().is_some_and(|st| st.lock_enabled());
        let (vault, prefs, backup_meta) = match &store {
            Some(st) if locked => (
                VaultData::default(),
                st.load_prefs(),
                BackupMeta::default(),
            ),
            Some(st) => (
                st.load_vault().unwrap_or_default(),
                st.load_prefs(),
                st.load_backup_meta(),
            ),
            None => (VaultData::default(), Prefs::default(), BackupMeta::default()),
        };
        let lock_mode = if locked {
            store
                .as_ref()
                .and_then(|st| st.lock_info())
                .map(|info| info.mode)
        } else {
            None
        };
        let lock_invalid = locked && lock_mode.is_none();
        let now = now_ms();
        State {
            store,
            vault,
            prefs,
            backup_meta,
            route: Route::Home,
            dialog: None,
            flash: None,
            flash_until_ms: 0,
            revealed: BTreeSet::new(),
            add_name: TextEdit::default(),
            add_secret: TextEdit::default(),
            add_error: None,
            lang_search: TextEdit::default(),
            delete_input: TextEdit::default(),
            pw_current: TextEdit::default().secure(),
            pw_new: TextEdit::default().secure(),
            pw_confirm: TextEdit::default().secure(),
            dialog_error: None,
            pending_restore_text: None,
            restore_candidate: None,
            restore_summary: None,
            activation: Latest::default(),
            now_ms: now,
            last_second: now / 1000,
            activating: None,
            drive_job: Latest::default(),
            drive_job_active: None,
            drive_syncing: false,
            drive_error: None,
            can_replace_cloud: false,
            restore_source: RestoreSource::Local,
            auto_sync_due_ms: None,
            qr_request: None,
            qr_selected: None,
            qr_info: None,
            qr_info_loading: false,
            qr_info_error: None,
            qr_place: None,
            qr_approve_busy: false,
            qr_approve_error: None,
            qr_generation: 0,
            qr_info_job: Latest::default(),
            qr_approve_job: Latest::default(),
            pending_push: None,
            push_queued: VecDeque::new(),
            push_place: None,
            push_busy: false,
            geo_generation: 0,
            geo_job: Latest::default(),
            push_status: "off".into(),
            push_response_job: Latest::default(),
            push_conn: None,
            push_rx: None,
            push_waker: None,
            login: None,
            login_job: Latest::default(),
            desktop_login: None,
            scan_request: None,
            qr_import_busy: false,
            qr_import_error: None,
            qr_import_job: Latest::default(),
            local_io_job: Latest::default(),
            local_io_active: false,
            last_active: false,
            locked,
            lock_mode,
            lock_invalid,
            lock_input: TextEdit::default().secure(),
            lock_error: None,
            lock_new_mode: LockMode::Pin,
            lock_current: TextEdit::default().secure(),
            lock_new: TextEdit::default().secure(),
            lock_confirm: TextEdit::default().secure(),
            lock_last_activity_ms: now,
            lock_last_input: rune::last_input(),
            #[cfg(not(target_os = "android"))]
            app_handle: None,
            #[cfg(not(target_os = "android"))]
            launch_at_login: false,
            #[cfg(not(target_os = "android"))]
            login_item_status: None,
            #[cfg(not(target_os = "android"))]
            login_item_seq: 0,
        }
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn lang(s: &State) -> AppLang {
    AppLang::from_stored(&s.prefs.lang).unwrap_or(AppLang::EnUs)
}

pub fn strings(s: &State) -> Strings {
    strings_for(lang(s))
}

impl State {
    pub fn set_flash(&mut self, message: impl Into<String>) {
        self.flash = Some(message.into());
        self.flash_until_ms = now_ms() + 3600;
    }

    pub fn flash_visible(&self) -> bool {
        self.flash.is_some() && now_ms() < self.flash_until_ms
    }

    pub fn save_vault(&mut self) -> Result<(), String> {
        match &self.store {
            Some(st) => {
                st.save_vault(&self.vault)?;
                self.auto_sync_due_ms = Some(now_ms() + 2500);
                Ok(())
            }
            None => Err("no data directory".into()),
        }
    }

    pub fn save_prefs(&mut self) -> Result<(), String> {
        match &self.store {
            Some(st) => st.save_prefs(&self.prefs),
            None => Err("no data directory".into()),
        }
    }

    pub fn save_backup_meta(&mut self) -> Result<(), String> {
        match &self.store {
            Some(st) => st.save_backup_meta(&self.backup_meta),
            None => Err("no data directory".into()),
        }
    }

    pub fn key_state(&self) -> BackupKeyState {
        self.store
            .as_ref()
            .map(|st| st.backup_key_state(&self.backup_meta))
            .unwrap_or(BackupKeyState::None)
    }

    pub(crate) fn apply_active(&mut self, active: bool, now_ms: i64) -> bool {
        if active == self.last_active {
            return false;
        }
        self.last_active = active;
        if active {
            self.note_lock_activity(now_ms);
            if self.backup_meta.drive_connected && self.key_state() == BackupKeyState::Saved {
                self.auto_sync_due_ms = Some(now_ms);
            }
        } else {
            self.push_stop();
            self.lock_now();
        }
        true
    }

    pub fn lock_enabled(&self) -> bool {
        self.lock_mode.is_some() && !self.lock_invalid
    }

    fn note_lock_activity(&mut self, now_ms: i64) {
        self.lock_last_activity_ms = now_ms;
        self.lock_last_input = rune::last_input();
    }

    fn track_lock_input(&mut self, now_ms: i64) {
        let last = rune::last_input();
        if last.is_some() && last != self.lock_last_input {
            self.lock_last_input = last;
            self.lock_last_activity_ms = now_ms;
        }
    }

    pub fn handle_window_focus(&mut self, focused: bool) {
        if focused {
            self.note_lock_activity(now_ms());
        }
    }

    pub fn handle_window_visibility(&mut self, visible: bool) {
        self.note_lock_activity(now_ms());
        if !visible {
            self.lock_now();
        }
    }

    pub(crate) fn check_auto_lock(&mut self, now_ms: i64) -> bool {
        if self.locked || !self.lock_enabled() {
            return false;
        }
        self.track_lock_input(now_ms);
        if now_ms.saturating_sub(self.lock_last_activity_ms) >= APP_LOCK_IDLE_MS {
            return self.lock_now();
        }
        false
    }

    pub fn lock_now(&mut self) -> bool {
        if self.locked {
            return false;
        }
        let Some(st) = self.store.clone() else {
            return false;
        };
        if !st.lock_enabled() {
            return false;
        }
        self.push_stop();
        self.activation.cancel();
        self.drive_job.cancel();
        self.qr_info_job.cancel();
        self.qr_approve_job.cancel();
        self.geo_job.cancel();
        self.push_response_job.cancel();
        self.login_job.cancel();
        self.qr_import_job.cancel();
        self.local_io_job.cancel();
        if let Some(session) = self.login.take() {
            #[cfg(target_os = "android")]
            crate::android_host::close_web_login(session.request_id);
            #[cfg(not(target_os = "android"))]
            crate::desktop_login::close_browser_login(session.request_id);
        }
        self.desktop_login = None;
        st.clear_cached_keys();
        self.locked = true;
        self.lock_mode = st.lock_info().map(|info| info.mode);
        self.lock_invalid = self.lock_mode.is_none();
        self.lock_input = TextEdit::default().secure();
        self.lock_error = None;
        self.vault = VaultData::default();
        self.backup_meta = BackupMeta::default();
        self.route = Route::Home;
        self.dialog = None;
        self.flash = None;
        self.revealed.clear();
        self.pending_push = None;
        self.push_queued.clear();
        self.push_busy = false;
        self.push_place = None;
        self.scan_request = None;
        self.qr_import_busy = false;
        self.qr_import_error = None;
        self.activating = None;
        self.drive_job_active = None;
        self.drive_syncing = false;
        self.drive_error = None;
        self.can_replace_cloud = false;
        self.restore_source = RestoreSource::Local;
        self.auto_sync_due_ms = None;
        self.local_io_active = false;
        self.pending_restore_text = None;
        self.restore_candidate = None;
        self.restore_summary = None;
        self.add_name = TextEdit::default();
        self.add_secret = TextEdit::default();
        self.add_error = None;
        self.lang_search = TextEdit::default();
        self.clear_dialog_inputs();
        self.clear_qr_state();
        true
    }

    #[cfg(not(target_os = "android"))]
    pub fn refresh_launch_at_login(&mut self) {
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        self.login_item_seq = self.login_item_seq.wrapping_add(1);
        let seq = self.login_item_seq;
        let _ = rune::task::spawn("tobira login item status", move || {
            let status = rune::login_item_status();
            handle.update_if(move |s, _| {
                if s.login_item_seq != seq {
                    return false;
                }
                s.login_item_status = Some(status);
                s.launch_at_login = status.is_enabled();
                true
            });
        });
    }

    #[cfg(not(target_os = "android"))]
    pub fn toggle_launch_at_login(&mut self) {
        let target = !self.launch_at_login;
        self.launch_at_login = target;
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        self.login_item_seq = self.login_item_seq.wrapping_add(1);
        let seq = self.login_item_seq;
        let spawned = rune::task::spawn("tobira login item", move || {
            let result = rune::set_login_item(target);
            handle.update_if(move |s, _| {
                if s.login_item_seq != seq {
                    return false;
                }
                match result {
                    Ok(status) => {
                        s.login_item_status = Some(status);
                        s.launch_at_login = status.is_enabled();
                    }
                    Err(_) => s.launch_at_login = !target,
                }
                true
            });
        });
        if spawned.is_err() {
            self.launch_at_login = !target;
        }
    }

    pub fn open_dialog(&mut self, dialog: Dialog, tx: &mut Tx) {
        self.dialog_error = None;
        self.clear_dialog_inputs();
        match dialog {
            Dialog::QrSignIn => {
                self.qr_approve_error = None;
                self.qr_approve_busy = false;
            }
            Dialog::PushApproval => {
                self.push_busy = false;
                self.push_place = None;
            }
            Dialog::AddSheet => {
                self.add_name = TextEdit::default();
                self.add_secret = TextEdit::default();
                self.add_error = None;
            }
            Dialog::Language => {
                self.lang_search = TextEdit::default();
            }
            Dialog::DeleteAccount { .. } => {
                self.delete_input = TextEdit::default();
            }
            Dialog::BackupCreate { .. }
            | Dialog::BackupChange
            | Dialog::BackupUnlock
            | Dialog::RestorePassword => {
                self.pw_current = TextEdit::default().secure();
                self.pw_new = TextEdit::default().secure();
                self.pw_confirm = TextEdit::default().secure();
            }
            Dialog::AppLockEnable => {
                self.lock_new_mode = LockMode::Pin;
            }
            Dialog::AppLockChange => {
                self.lock_new_mode = self.lock_mode.unwrap_or(LockMode::Pin);
            }
            _ => {}
        }
        let focus = match dialog {
            Dialog::BackupCreate { .. } | Dialog::RestorePassword => "dialog-pw-new",
            Dialog::BackupChange => "dialog-pw-current",
            Dialog::BackupUnlock => "dialog-pw-current",
            Dialog::AppLockEnable => "dialog-lock-new-input",
            Dialog::AppLockChange | Dialog::AppLockDisable => "dialog-lock-current-input",
            Dialog::DeleteAccount { .. } => "dialog-delete-input",
            Dialog::Language => "dialog-cancel",
            _ => "dialog-cancel",
        };
        self.dialog = Some(dialog);
        tx.focus(focus, true);
        tx.instant();
    }

    pub fn close_dialog(&mut self, tx: &mut Tx) {
        if matches!(self.dialog, Some(Dialog::ReplaceRiotMobile)) {
            self.replace_riot_mobile_decline(tx);
            return;
        }
        let was_push = matches!(self.dialog, Some(Dialog::PushApproval));
        self.dialog = None;
        self.dialog_error = None;
        self.pending_restore_text = None;
        self.restore_candidate = None;
        self.restore_summary = None;
        self.restore_source = RestoreSource::Local;
        self.clear_dialog_inputs();
        self.clear_qr_state();
        if was_push {
            self.pending_push = None;
            self.push_busy = false;
            self.push_place = None;
            self.geo_generation = self.geo_generation.wrapping_add(1);
        }
        tx.instant();
    }

    fn clear_qr_state(&mut self) {
        self.qr_generation = self.qr_generation.wrapping_add(1);
        self.qr_request = None;
        self.qr_selected = None;
        self.qr_info = None;
        self.qr_info_loading = false;
        self.qr_info_error = None;
        self.qr_place = None;
        self.qr_approve_busy = false;
        self.qr_approve_error = None;
        self.geo_generation = self.geo_generation.wrapping_add(1);
    }

    fn reset_qr_import(&mut self) {
        self.qr_import_job.cancel();
        self.qr_import_busy = false;
        self.qr_import_error = None;
    }

    fn clear_dialog_inputs(&mut self) {
        self.delete_input = TextEdit::default();
        self.pw_current = TextEdit::default().secure();
        self.pw_new = TextEdit::default().secure();
        self.pw_confirm = TextEdit::default().secure();
        self.lock_current = TextEdit::default().secure();
        self.lock_new = TextEdit::default().secure();
        self.lock_confirm = TextEdit::default().secure();
        self.dialog_error = None;
    }

    pub fn go(&mut self, route: Route, tx: &mut Tx) {
        if self.route != route {
            self.reset_qr_import();
        }
        #[cfg(target_os = "android")]
        {
            match route {
                Route::Enroll => {
                    self.open_native_login(true, None, tx);
                    return;
                }
                Route::Link { account_id } => {
                    let Some(account) = self.vault.account(&account_id) else {
                        let msg = strings(self).account_not_found;
                        self.set_flash(msg);
                        tx.instant();
                        return;
                    };
                    let label = account
                        .riot_id
                        .clone()
                        .filter(|v| !v.trim().is_empty())
                        .unwrap_or_else(|| account.label.clone());
                    self.open_native_login(false, Some((account_id, label)), tx);
                    return;
                }
                Route::ScanSignIn => {
                    if self.vault.sessions.is_empty() {
                        let msg = strings(self).flash_no_linked_session;
                        self.set_flash(msg);
                        tx.instant();
                        return;
                    }
                    let request_id = next_host_request();
                    self.scan_request = Some(request_id);
                    let config = crate::android_host::scanner_config(&strings(self));
                    crate::android_host::open_scanner(request_id, &config);
                    tx.instant();
                    return;
                }
                _ => {}
            }
            self.route = route;
            tx.instant();
        }
        #[cfg(not(target_os = "android"))]
        {
            if self.desktop_login.is_some() && self.route != route {
                self.cancel_desktop_login();
            }
            match route {
                Route::Enroll => {
                    self.route = Route::Enroll;
                    self.begin_desktop_login(tx);
                }
                Route::Link { account_id } => {
                    if self.vault.account(&account_id).is_none() {
                        let msg = strings(self).account_not_found;
                        self.set_flash(msg);
                        tx.instant();
                        return;
                    }
                    self.route = Route::Link { account_id };
                    self.begin_desktop_login(tx);
                }
                other => {
                    self.route = other;
                    tx.instant();
                }
            }
        }
    }

    pub fn begin_desktop_login(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "android")]
        {
            let _ = tx;
        }
        #[cfg(not(target_os = "android"))]
        {
            if self
                .desktop_login
                .as_ref()
                .is_some_and(|d| !matches!(d.phase, DesktopLoginPhase::Failed(_)))
            {
                return;
            }
            if self.login_job.is_pending() {
                return;
            }
            let account_id = match &self.route {
                Route::Link { account_id } => Some(account_id.clone()),
                Route::Enroll => None,
                _ => return,
            };
            if let Some(id) = &account_id
                && self.vault.account(id).is_none()
            {
                let msg = strings(self).account_not_found;
                self.set_flash(msg);
                tx.instant();
                return;
            }
            let request_id = next_host_request();
            self.login = Some(LoginSession {
                request_id,
                account_id,
            });
            self.desktop_login = Some(DesktopLoginState {
                phase: DesktopLoginPhase::Waiting,
                creds: None,
            });
            if let Err(err) = crate::desktop_login::start_browser_login(request_id) {
                let st = strings(self);
                let msg = match err {
                    crate::desktop_login::StartError::NoBrowser => st.browser_login_no_browser,
                    crate::desktop_login::StartError::LaunchFailed => st.browser_login_failed,
                };
                self.login = None;
                self.desktop_login = Some(DesktopLoginState {
                    phase: DesktopLoginPhase::Failed(msg.to_string()),
                    creds: None,
                });
            }
            tx.instant();
        }
    }

    pub fn retry_desktop_login(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "android")]
        {
            let _ = tx;
        }
        #[cfg(not(target_os = "android"))]
        {
            if self.login.is_some() {
                return;
            }
            self.desktop_login = None;
            self.begin_desktop_login(tx);
        }
    }

    pub fn cancel_desktop_login(&mut self) {
        if let Some(session) = self.login.take() {
            crate::desktop_login::close_browser_login(session.request_id);
            if self.login_job.is_pending() {
                self.login_job.cancel();
            }
        }
        self.desktop_login = None;
        if matches!(self.dialog, Some(Dialog::ReplaceRiotMobile)) {
            self.dialog = None;
        }
    }

    pub fn cancel_desktop_login_action(&mut self, tx: &mut Tx) {
        self.cancel_desktop_login();
        self.go(Route::Home, tx);
    }

    pub fn replace_riot_mobile_confirm(&mut self, tx: &mut Tx) {
        self.dialog = None;
        self.dialog_error = None;
        #[cfg(target_os = "android")]
        {
            let _ = tx;
        }
        #[cfg(not(target_os = "android"))]
        {
            let Some(session) = self.login.clone() else {
                return;
            };
            let creds = self.desktop_login.as_ref().and_then(|d| d.creds.clone());
            let Some(creds) = creds else {
                return;
            };
            let Some((account_jar, sso)) = creds.parse_jars() else {
                self.login = None;
                self.desktop_login = Some(DesktopLoginState {
                    phase: DesktopLoginPhase::Failed(map_riot_error(
                        &strings(self),
                        &RiotError::AccountSessionMissing,
                    )),
                    creds: None,
                });
                tx.instant();
                return;
            };
            if let Some(state) = self.desktop_login.as_mut() {
                state.phase = DesktopLoginPhase::Busy;
            }
            self.spawn_login_job(session, account_jar, sso, creds.csrf, creds.user_agent, true);
            tx.instant();
        }
    }

    pub fn replace_riot_mobile_decline(&mut self, tx: &mut Tx) {
        self.dialog = None;
        self.dialog_error = None;
        #[cfg(target_os = "android")]
        {
            let _ = tx;
        }
        #[cfg(not(target_os = "android"))]
        {
            if let Some(session) = self.login.take() {
                crate::desktop_login::close_browser_login(session.request_id);
            }
            self.desktop_login = Some(DesktopLoginState {
                phase: DesktopLoginPhase::Failed(
                    strings(self).err_riot_mobile_already_enabled.to_string(),
                ),
                creds: None,
            });
            tx.instant();
        }
    }

    #[cfg(target_os = "android")]
    fn open_native_login(
        &mut self,
        enrolling: bool,
        link: Option<(String, String)>,
        tx: &mut Tx,
    ) {
        let request_id = next_host_request();
        let (account_id, label) = match link {
            Some((id, label)) => (Some(id), Some(label)),
            None => (None, None),
        };
        let config =
            crate::android_host::login_config(&strings(self), enrolling, label.as_deref());
        self.login = Some(LoginSession {
            request_id,
            account_id,
        });
        crate::android_host::open_web_login(request_id, &config);
        tx.instant();
    }

    pub fn back(&mut self, tx: &mut Tx) {
        let target = match self.route {
            Route::SettingsAccounts | Route::Backup => Route::Settings,
            Route::Settings => Route::Home,
            _ => Route::Home,
        };
        self.go(target, tx);
    }

    pub fn open_add_manual(&mut self, tx: &mut Tx) {
        self.add_name = TextEdit::default();
        self.add_secret = TextEdit::default();
        self.add_error = None;
        self.go(Route::AddAccount, tx);
    }

    pub fn toggle_reveal(&mut self, id: &str, tx: &mut Tx) {
        if !self.revealed.remove(id) {
            self.revealed.insert(id.to_string());
        }
        tx.instant();
    }

    pub fn copy_code(&mut self, id: &str, tx: &mut Tx) {
        let Some(account) = self.vault.account(id) else { return };
        match totp::code(&account.secret, now_ms() / 1000) {
            Ok(code) => {
                tx.copy_secret(code, Duration::from_secs(30));
            }
            Err(_) => self.set_flash(strings(self).unknown_error),
        }
    }

    pub fn home_action(&mut self, id: &str, tx: &mut Tx) {
        let Some(account) = self.vault.account(id) else { return };
        let linked = self.vault.session(id).is_some();
        if linked && !account.riot_mobile_active {
            self.start_activation(id, tx);
        } else {
            self.go(Route::Link { account_id: id.to_string() }, tx);
        }
    }

    pub fn start_activation(&mut self, id: &str, tx: &mut Tx) {
        let Some(account) = self.vault.account(id).cloned() else { return };
        if self.activating.as_deref() == Some(id) {
            return;
        }
        let label = account.label.clone();
        let mut vault = self.vault.clone();
        let account_id = id.to_string();
        let device = riot_controller::device_name();
        let now_s = now_ms() / 1000;
        self.activating = Some(id.to_string());
        self.activation.request((), move |_| {
            let result = if vault.session(&account_id).is_some() {
                riot_controller::activate_riot_mobile(&mut vault, &account_id, &device, now_s)
            } else {
                Err(RiotError::SessionNotLinked)
            };
            ActivationDone {
                account_id,
                label,
                result,
            }
        });
        tx.instant();
    }

    pub fn add_account(&mut self, tx: &mut Tx) {
        let raw = self.add_secret.text.clone();
        self.add_secret.clear();
        self.add_secret = TextEdit::default();
        self.add_secret.text.clone_from(&raw);
        let s = strings(self);
        let transfer = transfer::decode(&self.add_secret.text);
        let parsed = if transfer.is_none() {
            qr::parse_seed(&self.add_secret.text)
        } else {
            None
        };
        let authenticator = transfer.is_none() && qr::is_authenticator_qr(&self.add_secret.text);
        let Some(secret) = transfer
            .as_ref()
            .map(|t| t.secret.clone())
            .or_else(|| parsed.map(|p| p.secret))
        else {
            self.add_error = Some(if authenticator {
                s.seed_authenticator_reject.to_string()
            } else {
                s.err_paste_seed.to_string()
            });
            tx.instant();
            return;
        };
        let id = uuid_v4();
        let typed = self.add_name.text.trim();
        let label = if !typed.is_empty() {
            typed.to_string()
        } else if let Some(name) = transfer.as_ref().and_then(|t| t.name.as_deref()) {
            if name.trim().is_empty() {
                s.default_riot_account.to_string()
            } else {
                name.trim().to_string()
            }
        } else {
            s.default_riot_account.to_string()
        };
        let session = transfer.as_ref().and_then(|t| {
            if t.sso.is_empty() && t.access_token.as_deref().is_none_or(|v| v.trim().is_empty()) {
                None
            } else {
                let mut session = RiotSession::new(&id, t.sso.clone());
                session.puuid = t.puuid.clone();
                session.riot_id = t.riot_id.clone().or_else(|| t.name.clone());
                session.access_token = t.access_token.clone();
                session.token_expires_at = t.access_token.as_deref().map(riot::jwt_expiry).unwrap_or(0);
                Some(session)
            }
        });
        let account = Account {
            id: id.clone(),
            label: label.clone(),
            secret,
            puuid: transfer.as_ref().and_then(|t| t.puuid.clone()),
            riot_id: transfer
                .as_ref()
                .and_then(|t| t.riot_id.clone().or_else(|| t.name.clone())),
            riot_mobile_active: transfer.as_ref().and_then(|t| t.active).unwrap_or(transfer.is_some()),
        };
        self.vault.accounts.push(account);
        if let Some(session) = session {
            self.vault.sessions.insert(id, session);
        }
        if let Err(err) = self.save_vault() {
            self.add_error = Some(err);
            tx.instant();
            return;
        }
        self.add_name = TextEdit::default();
        self.add_secret = TextEdit::default();
        self.add_error = None;
        self.set_flash(strings(self).flash_account_added(&label));
        self.go(Route::Home, tx);
    }

    pub fn delete_account(&mut self, id: &str, tx: &mut Tx) {
        let Some(account) = self.vault.account(id).cloned() else { return };
        self.vault.accounts.retain(|a| a.id != id);
        self.vault.sessions.remove(id);
        self.revealed.remove(id);
        if let Err(err) = self.save_vault() {
            self.set_flash(err);
        } else {
            self.set_flash(strings(self).account_deleted(&account.label));
        }
        self.close_dialog(tx);
    }

    pub fn unlink_all(&mut self, tx: &mut Tx) {
        self.vault.sessions.clear();
        if let Err(err) = self.save_vault() {
            self.set_flash(err);
        }
        self.close_dialog(tx);
    }

    pub fn copy_key(&mut self, id: &str, tx: &mut Tx) {
        if let Some(account) = self.vault.account(id) {
            tx.copy_secret(account.secret.clone(), Duration::from_secs(45));
        }
        self.close_dialog(tx);
    }

    pub fn copy_transfer(&mut self, id: &str, tx: &mut Tx) {
        if let Some(account) = self.vault.account(id) {
            let code = transfer::encode(account, self.vault.session(id));
            tx.copy_secret(code, Duration::from_secs(120));
        }
        self.close_dialog(tx);
    }

    pub fn set_language(&mut self, new_lang: AppLang) {
        self.prefs.lang = new_lang.code().to_string();
        let _ = self.save_prefs();
        self.schedule_auto_sync();
    }

    pub fn toggle_oled(&mut self) {
        self.prefs.oled_black = !self.prefs.oled_black;
        let _ = self.save_prefs();
        self.schedule_auto_sync();
    }

    fn schedule_auto_sync(&mut self) {
        if self.backup_meta.drive_connected {
            self.auto_sync_due_ms = Some(now_ms() + 2500);
        }
    }

    pub fn toggle_push(&mut self) {
        self.prefs.push_enabled = !self.prefs.push_enabled;
        self.vault.push_enabled = self.prefs.push_enabled;
        let _ = self.save_prefs();
        let _ = self.save_vault();
    }

    pub fn set_lock_dialog_mode(&mut self, mode: LockMode, tx: &mut Tx) {
        if self.lock_new_mode != mode {
            self.lock_new_mode = mode;
            self.lock_new = TextEdit::default().secure();
            self.lock_confirm = TextEdit::default().secure();
            self.dialog_error = None;
            tx.focus("dialog-lock-new-input", true);
            tx.instant();
        }
    }

    pub fn unlock_submit(&mut self, tx: &mut Tx) {
        if !self.locked {
            return;
        }
        let st_strings = strings(self);
        if self.lock_invalid || self.lock_mode.is_none() {
            self.lock_error = Some(st_strings.app_lock_damaged.to_string());
            tx.instant();
            return;
        }
        let secret = self.lock_input.text.clone();
        if secret.is_empty() {
            self.lock_error = Some(st_strings.app_lock_wrong.to_string());
            tx.instant();
            return;
        }
        let Some(st) = self.store.clone() else {
            self.lock_error = Some(st_strings.app_lock_error.to_string());
            tx.instant();
            return;
        };
        match st.unlock_app_lock(&secret) {
            Ok(true) => match st.load_vault() {
                Ok(vault) => {
                    self.vault = vault;
                    self.prefs = st.load_prefs();
                    self.backup_meta = st.load_backup_meta();
                    self.locked = false;
                    self.lock_mode = st.lock_info().map(|info| info.mode).or(self.lock_mode);
                    self.lock_invalid = false;
                    self.lock_input = TextEdit::default().secure();
                    self.lock_error = None;
                    self.route = Route::Home;
                    self.dialog = None;
                    self.flash = None;
                    let now = now_ms();
                    self.note_lock_activity(now);
                    if self.backup_meta.drive_connected
                        && self.key_state() == BackupKeyState::Saved
                    {
                        self.auto_sync_due_ms = Some(now);
                    }
                    tx.instant();
                }
                Err(_) => {
                    st.clear_cached_keys();
                    self.locked = true;
                    self.lock_input = TextEdit::default().secure();
                    self.lock_error = Some(st_strings.app_lock_error.to_string());
                    tx.instant();
                }
            },
            Ok(false) => {
                self.lock_input = TextEdit::default().secure();
                self.lock_error = Some(st_strings.app_lock_wrong.to_string());
                tx.focus("lock-input", true);
                tx.instant();
            }
            Err(_) => {
                self.lock_input = TextEdit::default().secure();
                self.lock_error = Some(st_strings.app_lock_damaged.to_string());
                tx.instant();
            }
        }
    }

    pub fn enable_app_lock(&mut self, tx: &mut Tx) {
        let st_strings = strings(self);
        let mode = self.lock_new_mode;
        let secret = self.lock_new.text.clone();
        let confirm = self.lock_confirm.text.clone();
        if let Err(issue) = validate_lock_secret(mode, &secret) {
            self.dialog_error = Some(lock_issue_message(&st_strings, issue).to_string());
            tx.instant();
            return;
        }
        if secret != confirm {
            self.dialog_error = Some(st_strings.app_lock_mismatch.to_string());
            tx.instant();
            return;
        }
        let Some(st) = self.store.clone() else {
            self.dialog_error = Some(st_strings.app_lock_error.to_string());
            tx.instant();
            return;
        };
        match st.set_app_lock(mode, &secret) {
            Ok(()) => {
                self.lock_mode = Some(mode);
                self.lock_invalid = false;
                self.note_lock_activity(now_ms());
                self.set_flash(st_strings.app_lock_enabled_toast);
                self.close_dialog(tx);
            }
            Err(_) => {
                self.dialog_error = Some(st_strings.app_lock_error.to_string());
                tx.instant();
            }
        }
    }

    pub fn change_app_lock(&mut self, tx: &mut Tx) {
        let st_strings = strings(self);
        let mode = self.lock_new_mode;
        let current = self.lock_current.text.clone();
        let next = self.lock_new.text.clone();
        let confirm = self.lock_confirm.text.clone();
        if let Err(issue) = validate_lock_secret(mode, &next) {
            self.dialog_error = Some(lock_issue_message(&st_strings, issue).to_string());
            tx.instant();
            return;
        }
        if next != confirm {
            self.dialog_error = Some(st_strings.app_lock_mismatch.to_string());
            tx.instant();
            return;
        }
        let Some(st) = self.store.clone() else {
            self.dialog_error = Some(st_strings.app_lock_error.to_string());
            tx.instant();
            return;
        };
        match st.change_app_lock(&current, mode, &next) {
            Ok(true) => {
                self.lock_mode = Some(mode);
                self.lock_invalid = false;
                self.note_lock_activity(now_ms());
                self.set_flash(st_strings.app_lock_changed_toast);
                self.close_dialog(tx);
            }
            Ok(false) => {
                self.dialog_error = Some(st_strings.app_lock_wrong.to_string());
                tx.instant();
            }
            Err(_) => {
                self.dialog_error = Some(st_strings.app_lock_error.to_string());
                tx.instant();
            }
        }
    }

    pub fn disable_app_lock(&mut self, tx: &mut Tx) {
        let st_strings = strings(self);
        let current = self.lock_current.text.clone();
        let Some(st) = self.store.clone() else {
            self.dialog_error = Some(st_strings.app_lock_error.to_string());
            tx.instant();
            return;
        };
        match st.disable_app_lock(&current) {
            Ok(true) => {
                self.lock_mode = None;
                self.lock_invalid = false;
                self.set_flash(st_strings.app_lock_disabled_toast);
                self.close_dialog(tx);
            }
            Ok(false) => {
                self.dialog_error = Some(st_strings.app_lock_wrong.to_string());
                tx.instant();
            }
            Err(_) => {
                self.dialog_error = Some(st_strings.app_lock_error.to_string());
                tx.instant();
            }
        }
    }

    pub fn create_password(&mut self, tx: &mut Tx, replace_cloud: bool) {
        let s = strings(self);
        let pw = self.pw_new.text.clone();
        let confirm = self.pw_confirm.text.clone();
        if pw.chars().count() < backup::PASSWORD_MIN_LENGTH {
            self.dialog_error = Some(s.backup_password_too_short.to_string());
            tx.instant();
            return;
        }
        if pw != confirm {
            self.dialog_error = Some(s.backup_password_mismatch.to_string());
            tx.instant();
            return;
        }
        let Some(st) = self.store.clone() else {
            self.dialog_error = Some(s.unknown_error.to_string());
            tx.instant();
            return;
        };
        match st.create_backup_password(&mut self.backup_meta, &pw, replace_cloud) {
            Ok(()) => {
                self.set_flash(s.backup_password_saved_toast);
                self.close_dialog(tx);
                if self.backup_meta.drive_connected {
                    self.sync_drive(tx, true);
                }
            }
            Err(_) => {
                self.dialog_error = Some(s.unknown_error.to_string());
                tx.instant();
            }
        }
    }

    pub fn change_password(&mut self, tx: &mut Tx) {
        let s = strings(self);
        let current = self.pw_current.text.clone();
        let next = self.pw_new.text.clone();
        let confirm = self.pw_confirm.text.clone();
        if next.chars().count() < backup::PASSWORD_MIN_LENGTH {
            self.dialog_error = Some(s.backup_password_too_short.to_string());
            tx.instant();
            return;
        }
        if next != confirm {
            self.dialog_error = Some(s.backup_password_mismatch.to_string());
            tx.instant();
            return;
        }
        let Some(st) = self.store.clone() else {
            self.dialog_error = Some(s.unknown_error.to_string());
            tx.instant();
            return;
        };
        match st.change_backup_password(&mut self.backup_meta, &current, &next) {
            Ok(true) => {
                self.set_flash(s.backup_password_changed_toast);
                self.close_dialog(tx);
                if self.backup_meta.drive_connected {
                    self.sync_drive(tx, true);
                }
            }
            Ok(false) => {
                self.dialog_error = Some(s.backup_password_wrong.to_string());
                tx.instant();
            }
            Err(_) => {
                self.dialog_error = Some(s.unknown_error.to_string());
                tx.instant();
            }
        }
    }

    pub fn unlock_password(&mut self, tx: &mut Tx) {
        let s = strings(self);
        let current = self.pw_current.text.clone();
        let Some(st) = self.store.clone() else {
            self.dialog_error = Some(s.unknown_error.to_string());
            tx.instant();
            return;
        };
        match st.unlock_backup_password(&mut self.backup_meta, &current) {
            Ok(true) => {
                self.set_flash(s.backup_password_unlocked_toast);
                self.close_dialog(tx);
                if self.backup_meta.drive_connected {
                    self.sync_drive(tx, true);
                }
            }
            Ok(false) => {
                self.dialog_error = Some(s.backup_password_wrong.to_string());
                tx.instant();
            }
            Err(_) => {
                self.dialog_error = Some(s.unknown_error.to_string());
                tx.instant();
            }
        }
    }

    pub fn forget_password(&mut self, tx: &mut Tx) {
        let s = strings(self);
        if let Some(st) = self.store.clone() {
            match st.forget_backup_password(&mut self.backup_meta) {
                Ok(()) => self.set_flash(s.backup_forget_toast),
                Err(_) => self.set_flash(s.unknown_error),
            }
        }
        self.close_dialog(tx);
    }

    pub fn backup_now(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "android")]
        self.backup_now_android(tx);
        #[cfg(not(target_os = "android"))]
        self.backup_now_local_file(tx);
    }

    #[cfg(not(target_os = "android"))]
    fn backup_now_local_file(&mut self, tx: &mut Tx) {
        let s = strings(self);
        let Some(st) = self.store.clone() else {
            self.set_flash(s.backup_local_save_failed);
            return;
        };
        match st.write_local_backup(&mut self.backup_meta, &self.vault, &self.prefs, now_ms()) {
            Ok(_) => self.set_flash(s.backup_local_saved),
            Err(_) => self.set_flash(s.backup_local_save_failed),
        }
        tx.instant();
    }

    #[cfg(target_os = "android")]
    fn backup_now_android(&mut self, tx: &mut Tx) {
        if self.local_io_active {
            return;
        }
        let s = strings(self);
        let Some(st) = self.store.clone() else {
            self.set_flash(s.backup_local_save_failed);
            tx.instant();
            return;
        };
        let text = match st.seal_local_backup(&self.backup_meta, &self.vault, &self.prefs, now_ms())
        {
            Ok(text) => text,
            Err(_) => {
                self.set_flash(s.backup_local_save_failed);
                tx.instant();
                return;
            }
        };
        let options = rune::FileDialogOptions {
            title: s.backup_local_backup_now.to_string(),
            file_name: Some(crate::store::LOCAL_BACKUP_NAME.to_string()),
            ..Default::default()
        };
        self.local_io_active = true;
        tx.pick_save_file(options, move |state: &mut State, result, tx| match result {
            Ok(Some(handle)) => {
                state.local_io_job.request((), move |_| {
                    let outcome = handle
                        .write_bytes(text.as_bytes())
                        .map_err(|e| e.to_string());
                    BackupIoDone::Saved(outcome)
                });
            }
            Ok(None) => {
                state.local_io_active = false;
                tx.instant();
            }
            Err(_) => {
                state.local_io_active = false;
                let msg = strings(state).backup_local_save_failed;
                state.set_flash(msg);
                tx.instant();
            }
        });
        tx.instant();
    }

    pub fn begin_restore_local(&mut self, tx: &mut Tx) {
        #[cfg(target_os = "android")]
        self.begin_restore_local_android(tx);
        #[cfg(not(target_os = "android"))]
        self.begin_restore_local_file(tx);
    }

    #[cfg(not(target_os = "android"))]
    fn begin_restore_local_file(&mut self, tx: &mut Tx) {
        let s = strings(self);
        let Some(st) = self.store.clone() else {
            self.set_flash(s.backup_local_read_failed);
            return;
        };
        match st.read_local_backup() {
            Ok(text) => {
                self.pending_restore_text = Some(text);
                self.restore_source = RestoreSource::Local;
                self.open_dialog(Dialog::RestorePassword, tx);
            }
            Err(_) => {
                self.set_flash(s.backup_local_read_failed);
                tx.instant();
            }
        }
    }

    #[cfg(target_os = "android")]
    fn begin_restore_local_android(&mut self, tx: &mut Tx) {
        if self.local_io_active {
            return;
        }
        let s = strings(self);
        let options = rune::FileDialogOptions {
            title: s.backup_local_restore_now.to_string(),
            ..Default::default()
        };
        self.local_io_active = true;
        tx.pick_file(options, move |state: &mut State, result, tx| match result {
            Ok(Some(handle)) => {
                state.local_io_job.request((), move |_| {
                    BackupIoDone::Read(read_backup_handle(&handle))
                });
            }
            Ok(None) => {
                state.local_io_active = false;
                tx.instant();
            }
            Err(_) => {
                state.local_io_active = false;
                let msg = strings(state).backup_local_read_failed;
                state.set_flash(msg);
                tx.instant();
            }
        });
        tx.instant();
    }

    pub fn restore_password_submit(&mut self, tx: &mut Tx) {
        let s = strings(self);
        let pw = self.pw_new.text.clone();
        let Some(text) = self.pending_restore_text.clone() else {
            self.close_dialog(tx);
            return;
        };
        let Some(st) = self.store.clone() else {
            self.dialog_error = Some(s.unknown_error.to_string());
            tx.instant();
            return;
        };
        let Some(candidate) = st.unlock_backup_text(&text, &pw) else {
            self.dialog_error = Some(s.backup_wrong_password_or_corrupt.to_string());
            tx.instant();
            return;
        };
        let local = st.backup_content(&self.vault, &self.prefs);
        let summary = backup::summarize(&local, &candidate.content, candidate.created_at);
        self.restore_summary = Some(summary);
        self.restore_candidate = Some(candidate);
        self.pw_new = TextEdit::default().secure();
        self.dialog_error = None;
        self.dialog = Some(Dialog::RestorePreview);
        tx.focus("dialog-confirm", true);
        tx.instant();
    }

    pub fn restore_apply(&mut self, mode: RestoreMode, tx: &mut Tx) {
        let s = strings(self);
        let (Some(st), Some(candidate)) = (self.store.clone(), self.restore_candidate.clone()) else {
            self.set_flash(s.backup_restore_failed);
            self.close_dialog(tx);
            return;
        };
        let from_drive = self.restore_source.is_drive();
        let result = match &self.restore_source {
            RestoreSource::Local => st.apply_restore(
                &mut self.backup_meta,
                &candidate,
                &self.vault,
                &self.prefs,
                mode,
            ),
            RestoreSource::Drive { file, email } => {
                let now = now_ms();
                st.apply_drive_restore(
                    &mut self.backup_meta,
                    &candidate,
                    &self.vault,
                    &self.prefs,
                    file,
                    email.as_deref(),
                    mode,
                    now,
                )
            }
        };
        match result {
            Ok((vault, prefs)) => {
                self.vault = vault;
                self.prefs = prefs;
                if from_drive {
                    self.drive_error = None;
                    self.can_replace_cloud = false;
                }
                self.set_flash(s.backup_restore_done);
            }
            Err(_) => {
                self.set_flash(s.backup_restore_failed);
            }
        }
        self.close_dialog(tx);
    }

    pub fn drive_busy(&self) -> bool {
        self.drive_job_active.is_some() || self.drive_syncing
    }

    /// Applies vault/prefs from a pulled or merged backup, keeping device-bound push data.
    pub fn apply_backup_content(&mut self, content: &BackupContent) {
        self.vault.accounts = content.vault.accounts.clone();
        self.vault.sessions = content.vault.sessions.clone();
        self.vault.push_enabled = content.vault.push_enabled;
        self.prefs.push_enabled = content.vault.push_enabled;
        if let Some(lang) = &content.prefs.lang
            && let Some(parsed) = AppLang::from_stored(lang)
        {
            self.prefs.lang = parsed.code().to_string();
        }
        if let Some(oled) = content.prefs.oled_black {
            self.prefs.oled_black = oled;
        }
    }

    /// Starts the loopback OAuth flow in the system browser and connects Drive on completion.
    pub fn connect_drive(&mut self, tx: &mut Tx) {
        if self.drive_job_active.is_some() {
            return;
        }
        let Some(client) = OAuthClient::load() else {
            let msg = strings(self).backup_auth_not_configured;
            self.set_flash(msg);
            tx.instant();
            return;
        };
        let pending = match OAuthPending::start(client) {
            Ok(pending) => pending,
            Err(_) => {
                let msg = strings(self).backup_sync_auth_failed;
                self.set_flash(msg);
                tx.instant();
                return;
            }
        };
        if tx.open_url_redacted(&pending.url).is_err() {
            let msg = strings(self).backup_sync_auth_failed;
            self.set_flash(msg);
            tx.instant();
            return;
        }
        self.drive_job_active = Some(DriveJobKind::Connect);
        self.drive_error = None;
        self.can_replace_cloud = false;
        self.drive_job.request((), move |_| {
            let result = match pending.wait(Duration::from_secs(300)) {
                Ok(tokens) => match DriveAuth::from_tokens(&tokens, None, now_ms()) {
                    Some(auth) => {
                        let email = drive::fetch_email(&tokens.access_token);
                        Ok(ConnectDone { auth, email })
                    }
                    None => Err(DriveFailure::Auth),
                },
                Err(err) => Err(drive_failure(err)),
            };
            DriveJobDone::Connect(result)
        });
        tx.instant();
    }

    /// Runs a Drive sync in the background. Auto syncs stay silent; manual ones flash the outcome.
    pub fn sync_drive(&mut self, tx: &mut Tx, manual: bool) {
        if self.drive_job_active.is_some() || self.drive_syncing {
            return;
        }
        if !self.backup_meta.drive_connected {
            return;
        }
        let s = strings(self);
        if self.key_state() != BackupKeyState::Saved {
            if manual {
                self.set_flash(s.backup_sync_no_key);
                tx.instant();
            }
            return;
        }
        let Some(st) = self.store.clone() else {
            if manual {
                self.set_flash(s.backup_sync_generic_failed);
                tx.instant();
            }
            return;
        };
        let Some(key) = st.saved_backup_key(&self.backup_meta) else {
            self.drive_error = Some(BackupErrorKind::NoKey);
            if manual {
                self.set_flash(s.backup_sync_no_key);
                tx.instant();
            }
            return;
        };
        let local = st.backup_content(&self.vault, &self.prefs);
        let local_hash = backup::content_hash(&local);
        let markers = SyncMarkers {
            last_hash: self.backup_meta.last_hash.clone().unwrap_or_default(),
            last_remote_mod: self.backup_meta.last_remote_mod.clone().unwrap_or_default(),
            needs_upload: self.backup_meta.needs_upload,
        };
        let auth = st.load_drive_auth();
        let oauth = OAuthClient::load();
        self.drive_job_active = Some(DriveJobKind::Sync);
        self.drive_syncing = true;
        self.drive_job.request((), move |_| {
            let result = (|| -> Result<SyncDone, DriveFailure> {
                let Some(mut auth) = auth else {
                    return Err(DriveFailure::Auth);
                };
                let now = now_ms();
                let mut updated_auth = None;
                let token = if auth.access_token_valid(now) {
                    auth.access_token.clone().unwrap_or_default()
                } else {
                    let Some(client) = &oauth else {
                        return Err(DriveFailure::NotConfigured);
                    };
                    let token =
                        drive::ensure_access_token(client, &mut auth, now).map_err(drive_failure)?;
                    updated_auth = Some(auth.clone());
                    token
                };
                let backend = DriveClient::new();
                let key_view = SyncKey {
                    raw: &key.raw,
                    salt: &key.salt,
                    iterations: key.iterations,
                };
                let outcome =
                    sync::perform_sync(&backend, &token, &key_view, &local, &markers, now_ms())
                        .map_err(DriveFailure::Kind)?;
                Ok(SyncDone {
                    auth: updated_auth,
                    outcome,
                    local_hash_at_start: local_hash,
                })
            })();
            DriveJobDone::Sync { result, manual }
        });
        tx.instant();
    }

    /// Downloads the Drive backup in the background and opens the restore password dialog.
    pub fn restore_from_drive(&mut self, tx: &mut Tx) {
        if self.drive_job_active.is_some() || self.drive_syncing {
            return;
        }
        if !self.backup_meta.drive_connected {
            return;
        }
        let Some(st) = self.store.clone() else {
            let msg = strings(self).backup_sync_generic_failed;
            self.set_flash(msg);
            tx.instant();
            return;
        };
        let auth = st.load_drive_auth();
        let oauth = OAuthClient::load();
        let fallback_email = self.backup_meta.drive_email.clone();
        self.drive_job_active = Some(DriveJobKind::Restore);
        self.drive_job.request((), move |_| {
            let result = (|| -> Result<RestoreDone, DriveFailure> {
                let Some(mut auth) = auth else {
                    return Err(DriveFailure::Auth);
                };
                let now = now_ms();
                let mut updated_auth = None;
                let token = if auth.access_token_valid(now) {
                    auth.access_token.clone().unwrap_or_default()
                } else {
                    let Some(client) = &oauth else {
                        return Err(DriveFailure::NotConfigured);
                    };
                    let token =
                        drive::ensure_access_token(client, &mut auth, now).map_err(drive_failure)?;
                    updated_auth = Some(auth.clone());
                    token
                };
                let backend = DriveClient::new();
                let file = backend
                    .find_backup(&token)
                    .map_err(drive_failure)?
                    .ok_or(DriveFailure::Kind(BackupErrorKind::NoBackup))?;
                let text = backend
                    .download(&token, &file.id)
                    .map_err(drive_failure)?;
                let email = backend.fetch_email(&token).or(fallback_email);
                Ok(RestoreDone {
                    auth: updated_auth,
                    text,
                    file,
                    email,
                })
            })();
            DriveJobDone::Restore(result)
        });
        tx.instant();
    }

    pub fn disconnect_drive(&mut self, tx: &mut Tx) {
        if let Some(st) = self.store.clone() {
            let _ = st.disconnect_drive(&mut self.backup_meta);
        } else {
            self.backup_meta.drive_connected = false;
            self.backup_meta.drive_email = None;
            self.backup_meta.last_hash = None;
            self.backup_meta.last_remote_id = None;
            self.backup_meta.last_remote_mod = None;
            self.backup_meta.needs_upload = false;
            self.backup_meta.last_sync_at = 0;
        }
        let auth = self.store.as_ref().and_then(Store::load_drive_auth);
        self.drive_error = None;
        self.can_replace_cloud = false;
        if let Some(auth) = auth {
            let _ = std::thread::Builder::new()
                .name("tobira-drive-revoke".into())
                .spawn(move || {
                    let _ = drive::revoke_token(&auth.refresh_token);
                });
        }
        let msg = strings(self).backup_drive_disconnected_toast;
        self.set_flash(msg);
        self.close_dialog(tx);
    }

    pub fn replace_cloud(&mut self, tx: &mut Tx) {
        if let Some(st) = self.store.clone() {
            let _ = st.request_replace_cloud(&mut self.backup_meta);
        } else {
            self.backup_meta.needs_upload = true;
            self.backup_meta.last_remote_mod = None;
        }
        self.drive_error = None;
        self.can_replace_cloud = false;
        self.close_dialog(tx);
        self.sync_drive(tx, true);
    }

    /// Applies the result of a background Drive job. Returns true when it changed state.
    pub fn handle_drive_job(&mut self, done: DriveJobDone, tx: &mut Tx) -> bool {
        self.drive_job_active = None;
        match done {
            DriveJobDone::Connect(result) => match result {
                Ok(done) => {
                    if let Some(st) = self.store.clone() {
                        let _ = st.save_drive_auth(&done.auth);
                        let _ = st.connect_drive(&mut self.backup_meta, done.email.clone());
                    } else {
                        let was = self.backup_meta.drive_connected;
                        self.backup_meta.drive_connected = true;
                        if let Some(email) = done.email.clone().filter(|e| !e.trim().is_empty()) {
                            self.backup_meta.drive_email = Some(email);
                        }
                        if !was {
                            self.backup_meta.last_hash = None;
                            self.backup_meta.last_remote_id = None;
                            self.backup_meta.last_remote_mod = None;
                            self.backup_meta.needs_upload = false;
                        }
                    }
                    self.drive_error = None;
                    self.can_replace_cloud = false;
                    if self.key_state() == BackupKeyState::Saved {
                        self.sync_drive(tx, true);
                    } else {
                        let msg = strings(self).backup_drive_connected_toast;
                        self.set_flash(msg);
                    }
                }
                Err(failure) => {
                    let msg = match failure {
                        DriveFailure::NotConfigured => strings(self).backup_auth_not_configured,
                        _ => strings(self).backup_sync_auth_failed,
                    };
                    self.set_flash(msg);
                }
            },
            DriveJobDone::Sync { result, manual } => {
                self.drive_syncing = false;
                match result {
                    Ok(done) => {
                        if let Some(auth) = &done.auth
                            && let Some(st) = self.store.clone()
                        {
                            let _ = st.save_drive_auth(auth);
                        }
                        if done.outcome.content.is_some() {
                            let current = self
                                .store
                                .as_ref()
                                .map(|st| st.backup_content(&self.vault, &self.prefs));
                            let stale = current
                                .as_ref()
                                .is_some_and(|c| backup::content_hash(c) != done.local_hash_at_start);
                            if stale {
                                // Local data changed mid-sync; keep it and sync again shortly.
                                self.auto_sync_due_ms = Some(now_ms() + 50);
                                return true;
                            }
                            let content = done.outcome.content.clone().unwrap_or_default();
                            self.apply_backup_content(&content);
                            let _ = self.save_vault();
                            let _ = self.save_prefs();
                            self.auto_sync_due_ms = None;
                        }
                        if let Some(st) = self.store.clone() {
                            let _ = st.record_sync(&mut self.backup_meta, &done.outcome, now_ms());
                        } else {
                            self.backup_meta.last_hash = Some(done.outcome.hash.clone());
                            self.backup_meta.last_remote_id = Some(done.outcome.file.id.clone());
                            self.backup_meta.last_remote_mod = Some(
                                done.outcome.file.modified_time.clone().unwrap_or_default(),
                            );
                            self.backup_meta.last_sync_at = now_ms();
                            if done.outcome.clear_needs_upload {
                                self.backup_meta.needs_upload = false;
                            }
                        }
                        self.drive_error = None;
                        self.can_replace_cloud = false;
                        if manual {
                            let msg = if done.outcome.pulled {
                                strings(self).backup_sync_pulled
                            } else {
                                strings(self).backup_sync_synced
                            };
                            self.set_flash(msg);
                        }
                    }
                    Err(failure) => {
                        let manual_msg = match failure {
                            DriveFailure::NotConfigured => {
                                Some(strings(self).backup_auth_not_configured.to_string())
                            }
                            DriveFailure::Cancelled => {
                                Some(strings(self).backup_sync_auth_failed.to_string())
                            }
                            DriveFailure::Auth => {
                                self.drive_error = Some(BackupErrorKind::Auth);
                                self.can_replace_cloud = false;
                                Some(strings(self).backup_sync_auth_failed.to_string())
                            }
                            DriveFailure::Kind(kind) => {
                                self.drive_error = Some(kind);
                                self.can_replace_cloud = kind == BackupErrorKind::PasswordMismatch
                                    && self.key_state() == BackupKeyState::Saved;
                                Some(sync_error_message(kind, &strings(self)))
                            }
                        };
                        if manual && let Some(msg) = manual_msg {
                            self.set_flash(msg);
                        }
                    }
                }
            }
            DriveJobDone::Restore(result) => match result {
                Ok(done) => {
                    if let Some(auth) = &done.auth
                        && let Some(st) = self.store.clone()
                    {
                        let _ = st.save_drive_auth(auth);
                    }
                    self.drive_error = None;
                    self.pending_restore_text = Some(done.text);
                    self.restore_source = RestoreSource::Drive {
                        file: done.file,
                        email: done.email,
                    };
                    self.open_dialog(Dialog::RestorePassword, tx);
                }
                Err(failure) => {
                    let msg = match failure {
                        DriveFailure::NotConfigured => {
                            strings(self).backup_auth_not_configured.to_string()
                        }
                        DriveFailure::Cancelled => {
                            strings(self).backup_sync_auth_failed.to_string()
                        }
                        DriveFailure::Auth => {
                            self.drive_error = Some(BackupErrorKind::Auth);
                            self.can_replace_cloud = false;
                            strings(self).backup_sync_auth_failed.to_string()
                        }
                        DriveFailure::Kind(kind) => {
                            self.drive_error = Some(kind);
                            self.can_replace_cloud = kind == BackupErrorKind::PasswordMismatch
                                && self.key_state() == BackupKeyState::Saved;
                            sync_error_message(kind, &strings(self))
                        }
                    };
                    self.set_flash(msg);
                }
            },
        }
        true
    }

    fn linked_account_ids(&self) -> Vec<String> {
        self.vault
            .accounts
            .iter()
            .filter(|a| self.vault.sessions.contains_key(&a.id))
            .map(|a| a.id.clone())
            .collect()
    }

    fn apply_session_snapshot(&mut self, account_id: &str, session: Option<RiotSession>) {
        let Some(session) = session else { return };
        if !self.vault.sessions.contains_key(account_id) {
            return;
        }
        self.vault
            .sessions
            .insert(account_id.to_string(), session);
        let _ = self.save_vault();
    }

    fn handle_host_events(&mut self, tx: &mut Tx) -> bool {
        let events = crate::android_host::drain_events();
        let mut changed = false;
        for event in events {
            if self.handle_host_event(event, tx) {
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn handle_host_event(
        &mut self,
        event: crate::android_host::HostEvent,
        tx: &mut Tx,
    ) -> bool {
        match event {
            crate::android_host::HostEvent::LoginReady {
                request_id,
                account_jar,
                sso,
                csrf,
                user_agent,
                replace_existing,
            } => {
                let Some(session) = self
                    .login
                    .as_ref()
                    .filter(|s| s.request_id == request_id)
                    .cloned()
                else {
                    return false;
                };
                if self.login_job.is_pending() {
                    return false;
                }
                let account_jar = serde_json::from_str::<BTreeMap<String, String>>(&account_jar);
                let sso = serde_json::from_str::<BTreeMap<String, String>>(&sso);
                let (Ok(account_jar), Ok(sso)) = (account_jar, sso) else {
                    let msg = map_riot_error(&strings(self), &RiotError::AccountSessionMissing);
                    crate::android_host::login_failed(request_id, &msg);
                    return true;
                };
                self.spawn_login_job(
                    session,
                    account_jar,
                    sso,
                    csrf,
                    user_agent,
                    replace_existing,
                );
                true
            }
            crate::android_host::HostEvent::LoginClosed { request_id } => {
                if self
                    .login
                    .as_ref()
                    .is_some_and(|s| s.request_id == request_id)
                {
                    self.login_job.cancel();
                    self.login = None;
                    true
                } else {
                    false
                }
            }
            crate::android_host::HostEvent::Scanned { request_id, raw } => {
                if self.scan_request != Some(request_id) {
                    return false;
                }
                crate::android_host::close_scanner(request_id);
                self.scan_request = None;
                self.handle_qr_scan(&raw, tx);
                true
            }
            crate::android_host::HostEvent::ScannerClosed { request_id } => {
                if self.scan_request == Some(request_id) {
                    self.scan_request = None;
                    true
                } else {
                    false
                }
            }
        }
    }

    fn spawn_login_job(
        &mut self,
        session: LoginSession,
        account_jar: BTreeMap<String, String>,
        sso: BTreeMap<String, String>,
        csrf: String,
        user_agent: String,
        replace_existing: bool,
    ) {
        let mut vault = self.vault.clone();
        let device = riot_controller::device_name();
        let now_s = now_ms() / 1000;
        let request_id = session.request_id;
        let account_id = session.account_id;
        let st = strings(self);
        let busy = if account_id.is_some() {
            st.linking_status
        } else {
            st.enrolling_status
        };
        crate::android_host::login_busy(request_id, busy);
        self.login_job.request((), move |_| {
            let mut attempt = 0u8;
            let result = loop {
                // A retry drops the page CSRF token so `resolve_csrf` fetches a fresh one.
                let token = if attempt == 0 { csrf.as_str() } else { "" };
                let outcome = if let Some(id) = account_id.as_deref() {
                    riot_controller::link_session(
                        &mut vault,
                        id,
                        &account_jar,
                        token,
                        &sso,
                        Some(user_agent.as_str()),
                        &device,
                        now_s,
                    )
                    .map(LoginSuccess::Linked)
                } else {
                    riot_controller::enroll_account(
                        &mut vault,
                        &account_jar,
                        token,
                        &sso,
                        replace_existing,
                        Some(user_agent.as_str()),
                        &device,
                        now_s,
                    )
                    .map(LoginSuccess::Enrolled)
                };
                match outcome {
                    Ok(success) => break Ok(success),
                    Err(err) if login_error_is_transient(&err) && attempt < 10 => {
                        attempt += 1;
                        std::thread::sleep(Duration::from_secs(1));
                    }
                    Err(err) => break Err(err),
                }
            };
            LoginDone {
                request_id,
                vault,
                result,
            }
        });
    }

    pub(crate) fn apply_login_done(&mut self, done: LoginDone, tx: &mut Tx) {
        if !self
            .login
            .as_ref()
            .is_some_and(|s| s.request_id == done.request_id)
        {
            return;
        }
        #[cfg(not(target_os = "android"))]
        {
            self.apply_desktop_login_done(done, tx);
            return;
        }
        #[cfg(target_os = "android")]
        match done.result {
            Ok(success) => {
                self.vault = done.vault;
                let _ = self.save_vault();
                let st = strings(self);
                let msg = match success {
                    LoginSuccess::Linked(link) => {
                        if link.activated {
                            st.linked_active(&link.display)
                        } else {
                            let reason = link
                                .activation_error
                                .as_ref()
                                .map(|e| map_riot_error(&st, e))
                                .unwrap_or_else(|| st.link_failed.to_string());
                            st.linked_inactive(&link.display, &reason)
                        }
                    }
                    LoginSuccess::Enrolled(enroll) => {
                        if !enroll.session_linked {
                            st.enrolled_inactive(&enroll.display, st.session_not_linked)
                        } else if enroll.activated {
                            st.enrolled_active(&enroll.display)
                        } else {
                            let reason = enroll
                                .activation_error
                                .as_ref()
                                .map(|e| map_riot_error(&st, e))
                                .unwrap_or_else(|| st.link_failed.to_string());
                            st.enrolled_inactive(&enroll.display, &reason)
                        }
                    }
                };
                self.set_flash(msg);
                self.route = Route::Home;
                self.login = None;
                crate::android_host::close_web_login(done.request_id);
            }
            Err(RiotError::ReplaceRequired) => {
                crate::android_host::login_needs_replace(done.request_id);
            }
            Err(err) => {
                let msg = map_riot_error(&strings(self), &err);
                crate::android_host::login_failed(done.request_id, &msg);
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    fn apply_desktop_login_done(&mut self, done: LoginDone, tx: &mut Tx) {
        let request_id = done.request_id;
        match done.result {
            Ok(success) => {
                self.vault = done.vault;
                let _ = self.save_vault();
                let st = strings(self);
                let msg = match success {
                    LoginSuccess::Linked(link) => {
                        if link.activated {
                            st.linked_active(&link.display)
                        } else {
                            let reason = link
                                .activation_error
                                .as_ref()
                                .map(|e| map_riot_error(&st, e))
                                .unwrap_or_else(|| st.link_failed.to_string());
                            st.linked_inactive(&link.display, &reason)
                        }
                    }
                    LoginSuccess::Enrolled(enroll) => {
                        if !enroll.session_linked {
                            st.enrolled_inactive(&enroll.display, st.session_not_linked)
                        } else if enroll.activated {
                            st.enrolled_active(&enroll.display)
                        } else {
                            let reason = enroll
                                .activation_error
                                .as_ref()
                                .map(|e| map_riot_error(&st, e))
                                .unwrap_or_else(|| st.link_failed.to_string());
                            st.enrolled_inactive(&enroll.display, &reason)
                        }
                    }
                };
                self.set_flash(msg);
                self.route = Route::Home;
                self.login = None;
                self.desktop_login = None;
                crate::desktop_login::close_browser_login(request_id);
            }
            Err(RiotError::ReplaceRequired) => {
                if let Some(state) = self.desktop_login.as_mut() {
                    state.phase = DesktopLoginPhase::ReplaceRequired;
                } else {
                    self.desktop_login = Some(DesktopLoginState {
                        phase: DesktopLoginPhase::ReplaceRequired,
                        creds: None,
                    });
                }
                self.open_dialog(Dialog::ReplaceRiotMobile, tx);
            }
            Err(err) => {
                let msg = map_riot_error(&strings(self), &err);
                self.login = None;
                self.desktop_login = Some(DesktopLoginState {
                    phase: DesktopLoginPhase::Failed(msg),
                    creds: None,
                });
                crate::desktop_login::close_browser_login(request_id);
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    fn handle_desktop_login_events(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        for event in crate::desktop_login::drain_events() {
            match event {
                crate::desktop_login::DesktopLoginEvent::Ready { request_id, login } => {
                    let Some(session) = self
                        .login
                        .as_ref()
                        .filter(|s| s.request_id == request_id)
                        .cloned()
                    else {
                        continue;
                    };
                    if self.login_job.is_pending() {
                        continue;
                    }
                    let Some((account_jar, sso)) = login.parse_jars() else {
                        let msg = map_riot_error(&strings(self), &RiotError::AccountSessionMissing);
                        self.login = None;
                        self.desktop_login = Some(DesktopLoginState {
                            phase: DesktopLoginPhase::Failed(msg),
                            creds: None,
                        });
                        crate::desktop_login::close_browser_login(request_id);
                        changed = true;
                        continue;
                    };
                    if let Some(state) = self.desktop_login.as_mut() {
                        state.phase = DesktopLoginPhase::Busy;
                        state.creds = Some(login.clone());
                    }
                    self.spawn_login_job(
                        session,
                        account_jar,
                        sso,
                        login.csrf,
                        login.user_agent,
                        false,
                    );
                    changed = true;
                }
                crate::desktop_login::DesktopLoginEvent::Closed { request_id } => {
                    if self
                        .login
                        .as_ref()
                        .is_some_and(|s| s.request_id == request_id)
                    {
                        self.login_job.cancel();
                        self.login = None;
                        self.desktop_login = Some(DesktopLoginState {
                            phase: DesktopLoginPhase::Failed(
                                strings(self).browser_login_closed.to_string(),
                            ),
                            creds: None,
                        });
                        changed = true;
                    }
                }
                crate::desktop_login::DesktopLoginEvent::Failed { request_id } => {
                    if self
                        .login
                        .as_ref()
                        .is_some_and(|s| s.request_id == request_id)
                    {
                        self.login_job.cancel();
                        self.login = None;
                        self.desktop_login = Some(DesktopLoginState {
                            phase: DesktopLoginPhase::Failed(
                                strings(self).browser_login_failed.to_string(),
                            ),
                            creds: None,
                        });
                        changed = true;
                    }
                }
            }
        }
        if changed {
            tx.instant();
        }
        changed
    }

    pub fn paste_qr_from_clipboard(&mut self, tx: &mut Tx) {
        if self.qr_import_busy || self.locked || !matches!(self.route, Route::ScanSignIn) {
            return;
        }
        self.qr_import_error = None;
        self.qr_import_busy = true;
        tx.read_clipboard(|state: &mut State, content: &rune::ClipboardContent, tx: &mut Tx| {
            if state.locked || !matches!(state.route, Route::ScanSignIn) {
                state.qr_import_busy = false;
                tx.instant();
                return;
            }
            let source = if let Some(image) = content.image() {
                QrImportSource::Image(image.png().to_vec())
            } else if !content.files().is_empty() {
                QrImportSource::Files(content.files().iter().take(8).cloned().collect())
            } else if !content.text().is_empty() {
                QrImportSource::Text(content.text().to_string())
            } else {
                QrImportSource::Empty
            };
            state.start_qr_import(source, tx);
        });
        tx.instant();
    }

    pub fn choose_qr_image(&mut self, tx: &mut Tx) {
        if self.qr_import_busy || self.locked || !matches!(self.route, Route::ScanSignIn) {
            return;
        }
        let st = strings(self);
        let options = rune::FileDialogOptions {
            title: st.desktop_scan_choose_file.to_string(),
            filters: vec![(
                st.desktop_scan_image_filter.to_string(),
                vec![
                    "png".into(),
                    "jpg".into(),
                    "jpeg".into(),
                    "webp".into(),
                    "gif".into(),
                    "bmp".into(),
                ],
            )],
            ..Default::default()
        };
        self.qr_import_error = None;
        self.qr_import_busy = true;
        tx.pick_file(options, move |state: &mut State, result, tx| {
            match result {
                Ok(Some(handle)) => {
                    state.qr_import_job.request((), move |_| QrImportDone {
                        outcome: decode_qr_file_handle(&handle),
                    });
                }
                Ok(None) => {
                    state.qr_import_busy = false;
                }
                Err(_) => {
                    state.qr_import_busy = false;
                    let msg = strings(state).desktop_scan_bad_image;
                    state.qr_import_error = Some(msg.to_string());
                }
            }
            tx.instant();
        });
        tx.instant();
    }

    fn start_qr_import(&mut self, source: QrImportSource, tx: &mut Tx) {
        self.qr_import_busy = true;
        self.qr_import_error = None;
        self.qr_import_job.request((), move |_| QrImportDone {
            outcome: decode_qr_source(source),
        });
        tx.instant();
    }

    /// Handles a scanned Riot sign-in QR payload; returns false when the payload is not one.
    pub fn handle_qr_scan(&mut self, raw: &str, tx: &mut Tx) -> bool {
        let Some((suuid, cluster)) = qr::parse_sign_in(raw) else {
            return false;
        };
        let linked = self.linked_account_ids();
        self.qr_generation = self.qr_generation.wrapping_add(1);
        self.qr_request = Some(QrRequest { suuid, cluster });
        self.qr_selected = linked.first().cloned();
        self.qr_info = None;
        self.qr_info_error = None;
        self.qr_place = None;
        self.qr_approve_error = None;
        self.qr_info_loading = false;
        self.qr_approve_busy = false;
        self.reset_qr_import();
        self.open_dialog(Dialog::QrSignIn, tx);
        self.load_qr_info(tx);
        tx.instant();
        true
    }

    pub fn qr_select_account(&mut self, id: &str, tx: &mut Tx) {
        if self.qr_approve_busy || self.qr_selected.as_deref() == Some(id) {
            return;
        }
        if !self.linked_account_ids().iter().any(|a| a == id) {
            return;
        }
        self.qr_selected = Some(id.to_string());
        self.load_qr_info(tx);
    }

    fn load_qr_info(&mut self, tx: &mut Tx) {
        self.qr_generation = self.qr_generation.wrapping_add(1);
        let generation = self.qr_generation;
        self.qr_info = None;
        self.qr_info_error = None;
        self.qr_place = None;
        self.qr_approve_error = None;
        self.qr_info_loading = false;
        let (Some(request), Some(account_id)) = (self.qr_request.clone(), self.qr_selected.clone())
        else {
            return;
        };
        let mut vault = self.vault.clone();
        let now_s = now_ms() / 1000;
        self.qr_info_loading = true;
        self.qr_info_job.request((), move |_| {
            let info = riot_controller::qr_info(
                &mut vault,
                &account_id,
                &request.suuid,
                &request.cluster,
                now_s,
            );
            let session = vault.sessions.get(&account_id).cloned();
            QrInfoDone {
                generation,
                account_id,
                info,
                session,
            }
        });
        tx.instant();
    }

    fn lookup_geo(&mut self, target: GeoTarget, lat: f64, lon: f64, tx: &mut Tx) {
        self.geo_generation = self.geo_generation.wrapping_add(1);
        let generation = self.geo_generation;
        let lang_code = match lang(self) {
            AppLang::IdId => "id",
            AppLang::EnUs => "en",
        };
        self.geo_job.request((), move |_| {
            let place = crate::core::geocode::reverse(lat, lon, lang_code);
            GeoDone {
                generation,
                target,
                place,
            }
        });
        tx.instant();
    }

    pub fn approve_qr(&mut self, tx: &mut Tx) {
        if self.qr_approve_busy {
            return;
        }
        let (Some(request), Some(account_id)) = (self.qr_request.clone(), self.qr_selected.clone())
        else {
            return;
        };
        let mut vault = self.vault.clone();
        let now_s = now_ms() / 1000;
        let generation = self.qr_generation;
        self.qr_approve_busy = true;
        self.qr_approve_error = None;
        self.qr_approve_job.request((), move |_| {
            let result = riot_controller::qr_approve(
                &mut vault,
                &account_id,
                &request.suuid,
                &request.cluster,
                now_s,
            );
            let session = vault.sessions.get(&account_id).cloned();
            QrApproveDone {
                generation,
                account_id,
                result,
                session,
            }
        });
        tx.instant();
    }

    pub fn push_respond(&mut self, approve: bool, tx: &mut Tx) {
        if self.push_busy {
            return;
        }
        let Some(data) = self.pending_push.clone() else {
            return;
        };
        let s = strings(self);
        let account = push::find_push_account(&self.vault, data.get("puuid").map(String::as_str))
            .cloned();
        let Some(account) = account else {
            self.dialog_error = Some(s.responder_account_not_found.to_string());
            tx.instant();
            return;
        };
        let suuid = data.get("suuid").cloned().unwrap_or_default();
        let cluster = data.get("cluster").cloned().unwrap_or_default();
        let puuid = data.get("puuid").cloned().unwrap_or_default();
        let seed = account.secret.clone();
        let now_s = now_ms() / 1000;
        self.push_busy = true;
        self.dialog_error = None;
        self.push_response_job.request((), move |_| {
            let result = if suuid.is_empty() || cluster.is_empty() || puuid.is_empty() {
                Err("incomplete")
            } else if riot::respond_mfa(&suuid, &cluster, &puuid, &seed, approve, now_s) {
                Ok(())
            } else {
                Err("failed")
            };
            PushResponseDone { approve, result }
        });
        tx.instant();
    }

    pub fn handle_push_event(&mut self, event: PushEvent, tx: &mut Tx) -> bool {
        let _ = tx;
        match event {
            PushEvent::Fcm(creds) => {
                self.vault.fcm = Some(creds);
                let _ = self.save_vault();
            }
            PushEvent::PersistentIds(ids) => {
                self.vault.persistent_ids = ids;
                let _ = self.save_vault();
            }
            PushEvent::SessionPushToken {
                account_id,
                fcm_token,
            } => {
                if let Some(session) = self.vault.sessions.get_mut(&account_id) {
                    session.push_token = Some(fcm_token);
                    let _ = self.save_vault();
                }
            }
            PushEvent::SessionAuth {
                account_id,
                session,
            } => {
                self.apply_session_snapshot(&account_id, Some(session));
            }
            PushEvent::Status(status) => {
                self.push_status = status;
            }
            PushEvent::Push(data) => {
                if push::is_push_stale(&data, now_ms()) {
                    return false;
                }
                if push::find_push_account(&self.vault, data.get("puuid").map(String::as_str))
                    .is_none()
                {
                    return false;
                }
                let complete = ["puuid", "suuid", "cluster"]
                    .iter()
                    .all(|k| data.get(*k).is_some());
                if !complete {
                    return false;
                }
                self.push_queued.push_back(data);
            }
        }
        true
    }

    fn push_stop(&mut self) {
        if let Some(conn) = self.push_conn.take() {
            conn.stop();
        }
        self.push_rx = None;
        self.push_status = "off".into();
    }

    fn push_reconcile(&mut self) -> bool {
        if !app_active() {
            if self.push_conn.is_some() {
                self.push_stop();
                return true;
            }
            return false;
        }
        if !push_should_run(&self.vault) {
            if self.push_conn.is_some() {
                self.push_stop();
                return true;
            }
            return false;
        }
        let ids: BTreeSet<String> = self.vault.sessions.keys().cloned().collect();
        if self
            .push_conn
            .as_ref()
            .is_some_and(|conn| conn.session_ids == ids)
        {
            return false;
        }
        self.push_stop();
        let (tx_ev, rx) = mpsc::channel();
        let waker = self.push_waker.clone();
        let send = move |event: PushEvent| {
            if tx_ev.send(event).is_ok()
                && let Some(waker) = &waker
            {
                waker();
            }
        };
        let stopped = Arc::new(AtomicBool::new(false));
        let client_slot = Arc::new(Mutex::new(None));
        let vault = self.vault.clone();
        let stopped_thread = Arc::clone(&stopped);
        let client_thread = Arc::clone(&client_slot);
        let _ = std::thread::Builder::new()
            .name("tobira-push".into())
            .spawn(move || push_worker(vault, send, stopped_thread, client_thread));
        self.push_conn = Some(PushConn {
            stopped,
            client: client_slot,
            session_ids: ids,
        });
        self.push_rx = Some(rx);
        true
    }

    pub fn push_account_label(&self) -> String {
        let st = strings(self);
        let Some(data) = &self.pending_push else {
            return st.default_riot_account.to_string();
        };
        let fallback = push::find_push_account(self.vault_ref(), data.get("puuid").map(String::as_str))
            .map(|a| a.label.clone())
            .unwrap_or_default();
        push::push_display_name(data, &fallback, st.default_riot_account)
    }

    fn vault_ref(&self) -> &VaultData {
        &self.vault
    }

    pub fn dialog_delete_matches(&self, id: &str) -> bool {
        let Some(account) = self.vault.account(id) else { return false };
        self.delete_input.text.trim() == account.label
    }
}

pub fn uuid_v4() -> String {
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

pub fn map_riot_error(s: &Strings, err: &RiotError) -> String {
    match err {
        RiotError::CsrfRejected { .. } => s.err_csrf_rejected.to_string(),
        RiotError::AccountRejected { code, .. } => s.riot_account_rejected(*code as i64),
        RiotError::AccountSessionMissing => s.err_account_session.to_string(),
        RiotError::Enable { failure, code, .. } => match failure {
            EnableFailure::ThirdParty => s.err_third_party_mfa_enabled.to_string(),
            EnableFailure::EmailRequired => s.err_email_mfa_required.to_string(),
            EnableFailure::AlreadyEnabled => s.err_riot_mobile_already_enabled.to_string(),
            EnableFailure::Csrf => s.err_csrf_rejected.to_string(),
            EnableFailure::SessionRejected => s.err_account_session.to_string(),
            EnableFailure::Other => s.enable_mfa_failed(*code as i64),
        },
        RiotError::EnableThirdParty => s.err_third_party_mfa_enabled.to_string(),
        RiotError::EnableEmailRequired => s.err_email_mfa_required.to_string(),
        RiotError::EnableAlreadyActive => s.err_riot_mobile_already_enabled.to_string(),
        RiotError::EnableDisableFailed => s.err_riot_mobile_disable_failed.to_string(),
        RiotError::EnableFailed { code, .. } => s.enable_mfa_failed(*code as i64),
        RiotError::ReplaceRequired => s.replace_riot_mobile_prompt.to_string(),
        RiotError::LinkRejected => s.link_rejected.to_string(),
        RiotError::Rejected { code, .. } => s.riot_rejected(*code as i64),
        RiotError::AccountAlreadyAdded => s.err_account_already_added.to_string(),
        RiotError::AccountNotFound => s.account_not_found.to_string(),
        RiotError::SessionNotLinked => s.session_not_linked.to_string(),
        RiotError::SessionExpired => s.session_expired_relink.to_string(),
        RiotError::QrNotConfirmed => s.qr_not_confirmed.to_string(),
        RiotError::ActivationRejected { code } => s.activation_rejected(*code as i64),
        RiotError::Network(_) => s.unknown_error.to_string(),
    }
}

fn lock_issue_message(st: &Strings, issue: LockSecretIssue) -> &'static str {
    match issue {
        LockSecretIssue::PinFormat => st.app_lock_pin_invalid,
        LockSecretIssue::PasswordLength => st.app_lock_password_invalid,
    }
}

fn app_active() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android_host::is_foreground()
    }
    #[cfg(not(target_os = "android"))]
    {
        !rune::is_headless()
    }
}

enum QrImportSource {
    Image(Vec<u8>),
    Files(Vec<std::path::PathBuf>),
    Text(String),
    Empty,
}

fn decode_qr_file_handle(handle: &rune::FileHandle) -> QrImportOutcome {
    use std::io::Read;
    let max = crate::core::scan::MAX_QR_IMAGE_BYTES;
    if handle.size().is_some_and(|size| size == 0 || size > max as u64) {
        return QrImportOutcome::InvalidImage;
    }
    let reader = match handle.reader() {
        Ok(reader) => reader,
        Err(_) => return QrImportOutcome::InvalidImage,
    };
    let mut bytes = Vec::new();
    if reader.take(max as u64 + 1).read_to_end(&mut bytes).is_err() || bytes.len() > max {
        return QrImportOutcome::InvalidImage;
    }
    match crate::core::scan::decode_qr_image_bytes(&bytes) {
        Ok(Some(raw)) => QrImportOutcome::Found(raw),
        Ok(None) => QrImportOutcome::NoQr,
        Err(()) => QrImportOutcome::InvalidImage,
    }
}

fn decode_qr_source(source: QrImportSource) -> QrImportOutcome {
    use crate::core::scan;
    match source {
        QrImportSource::Image(bytes) => match scan::decode_qr_image_bytes(&bytes) {
            Ok(Some(raw)) => QrImportOutcome::Found(raw),
            Ok(None) => QrImportOutcome::NoQr,
            Err(()) => QrImportOutcome::InvalidImage,
        },
        QrImportSource::Files(paths) => {
            let mut saw_valid = false;
            for path in paths.iter().take(8) {
                if !path.is_file() {
                    continue;
                }
                match scan::decode_qr_image_file(path) {
                    Ok(Some(raw)) => return QrImportOutcome::Found(raw),
                    Ok(None) => saw_valid = true,
                    Err(()) => {}
                }
            }
            if saw_valid {
                QrImportOutcome::NoQr
            } else {
                QrImportOutcome::InvalidImage
            }
        }
        QrImportSource::Text(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return QrImportOutcome::Empty;
            }
            if qr::parse_sign_in(trimmed).is_some() {
                return QrImportOutcome::Found(trimmed.to_string());
            }
            let path = std::path::Path::new(trimmed);
            if path.is_file() {
                return match scan::decode_qr_image_file(path) {
                    Ok(Some(raw)) => QrImportOutcome::Found(raw),
                    Ok(None) => QrImportOutcome::NoQr,
                    Err(()) => QrImportOutcome::InvalidImage,
                };
            }
            QrImportOutcome::Found(trimmed.to_string())
        }
        QrImportSource::Empty => QrImportOutcome::Empty,
    }
}

#[cfg(target_os = "android")]
fn read_backup_handle(handle: &rune::FileHandle) -> Result<String, String> {
    use std::io::Read;
    if let Some(size) = handle.size()
        && size > crate::store::MAX_BACKUP_BYTES
    {
        return Err("backup file too large".into());
    }
    let reader = handle.reader().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    reader
        .take(crate::store::MAX_BACKUP_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > crate::store::MAX_BACKUP_BYTES {
        return Err("backup file too large".into());
    }
    String::from_utf8(bytes).map_err(|_| "backup file is not utf-8".to_string())
}

pub fn setup(s: &mut State, waker: rune::Waker) {
    s.activation.set_waker(waker.clone());
    s.drive_job.set_waker(waker.clone());
    s.qr_info_job.set_waker(waker.clone());
    s.qr_approve_job.set_waker(waker.clone());
    s.geo_job.set_waker(waker.clone());
    s.push_response_job.set_waker(waker.clone());
    s.login_job.set_waker(waker.clone());
    s.qr_import_job.set_waker(waker.clone());
    s.local_io_job.set_waker(waker.clone());
    crate::android_host::set_waker(waker.clone());
    crate::desktop_login::set_waker(waker.clone());
    s.push_waker = Some(waker);
}

pub fn poll(s: &mut State, _clock: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let now = now_ms();
    let second = now / 1000;
    if second != s.last_second {
        s.last_second = second;
        s.now_ms = now;
        changed = true;
    }

    #[cfg(target_os = "android")]
    if crate::android_host::take_backgrounded() && !s.locked && s.lock_now() {
        changed = true;
    }
    if s.apply_active(app_active(), now) {
        changed = true;
    }
    if !s.locked && s.check_auto_lock(now) {
        changed = true;
    }
    if s.locked {
        if s.push_conn.is_some() {
            s.push_stop();
            changed = true;
        }
        if changed || s.flash.is_some() {
            tx.instant();
        }
        let next_second_ms = 1000 - now.rem_euclid(1000);
        tx.wake_after(Duration::from_millis(next_second_ms.max(20) as u64));
        return changed;
    }

    if let Some(done) = s.activation.take() {
        if s.activating.as_deref() == Some(done.account_id.as_str()) {
            s.activating = None;
        }
        match done.result {
            Ok(()) => {
                if let Some(account) = s.vault.accounts.iter_mut().find(|a| a.id == done.account_id) {
                    account.riot_mobile_active = true;
                }
                let _ = s.save_vault();
                let msg = strings(s).activated(&done.label);
                s.set_flash(msg);
            }
            Err(err) => {
                let msg = map_riot_error(&strings(s), &err);
                s.set_flash(msg);
            }
        }
        changed = true;
    }

    if let Some(done) = s.drive_job.take() {
        s.handle_drive_job(done, tx);
        changed = true;
    }

    if let Some(done) = s.login_job.take() {
        s.apply_login_done(done, tx);
        changed = true;
    }

    if s.handle_host_events(tx) {
        changed = true;
    }

    #[cfg(not(target_os = "android"))]
    if s.handle_desktop_login_events(tx) {
        changed = true;
    }

    if let Some(done) = s.qr_import_job.take() {
        s.qr_import_busy = false;
        if !s.locked && matches!(s.route, Route::ScanSignIn) {
            match done.outcome {
                QrImportOutcome::Found(raw) => {
                    if !s.handle_qr_scan(&raw, tx) {
                        let msg = strings(s).desktop_scan_invalid_qr;
                        s.qr_import_error = Some(msg.to_string());
                    }
                }
                QrImportOutcome::NoQr => {
                    let msg = strings(s).desktop_scan_no_qr;
                    s.qr_import_error = Some(msg.to_string());
                }
                QrImportOutcome::InvalidImage => {
                    let msg = strings(s).desktop_scan_bad_image;
                    s.qr_import_error = Some(msg.to_string());
                }
                QrImportOutcome::Empty => {
                    let msg = strings(s).desktop_scan_empty;
                    s.qr_import_error = Some(msg.to_string());
                }
            }
        }
        changed = true;
    }

    if let Some(done) = s.local_io_job.take() {
        s.local_io_active = false;
        match done {
            BackupIoDone::Saved(result) => {
                let st = strings(s);
                match result {
                    Ok(()) => {
                        let recorded = match s.store.clone() {
                            Some(store) => {
                                store.record_local_backup(&mut s.backup_meta, now_ms())
                            }
                            None => Err("no data directory".into()),
                        };
                        match recorded {
                            Ok(()) => s.set_flash(st.backup_local_saved),
                            Err(_) => s.set_flash(st.backup_local_save_failed),
                        }
                    }
                    Err(_) => s.set_flash(st.backup_local_save_failed),
                }
            }
            BackupIoDone::Read(result) => match result {
                Ok(text) => {
                    s.pending_restore_text = Some(text);
                    s.restore_source = RestoreSource::Local;
                    s.open_dialog(Dialog::RestorePassword, tx);
                }
                Err(_) => {
                    let msg = strings(s).backup_local_read_failed;
                    s.set_flash(msg);
                }
            },
        }
        changed = true;
    }

    // Drain push worker events (channel + waker) before deciding what to run next.
    let push_events: Vec<PushEvent> = match &s.push_rx {
        Some(rx) => {
            let mut events = Vec::new();
            while let Ok(event) = rx.try_recv() {
                events.push(event);
            }
            events
        }
        None => Vec::new(),
    };
    for event in push_events {
        if s.handle_push_event(event, tx) {
            changed = true;
        }
    }

    if let Some(done) = s.push_response_job.take() {
        s.push_busy = false;
        match done.result {
            Ok(()) => {
                let st = strings(s);
                let msg = if done.approve {
                    st.responder_approved
                } else {
                    st.responder_denied
                };
                s.set_flash(msg);
                s.close_dialog(tx);
            }
            Err(kind) => {
                let st = strings(s);
                s.dialog_error = Some(match kind {
                    "incomplete" => st.responder_incomplete.to_string(),
                    "account" => st.responder_account_not_found.to_string(),
                    _ => st.responder_failed.to_string(),
                });
            }
        }
        changed = true;
    }

    if let Some(done) = s.qr_info_job.take() {
        if done.generation == s.qr_generation && matches!(s.dialog, Some(Dialog::QrSignIn)) {
            s.apply_session_snapshot(&done.account_id, done.session);
            s.qr_info_loading = false;
            match done.info {
                Ok(info) => {
                    let coords = info.lat.zip(info.lon).filter(|(lat, lon)| {
                        *lat != 0.0 || *lon != 0.0
                    });
                    s.qr_info = Some(info);
                    s.qr_info_error = None;
                    s.qr_place = None;
                    if let Some((lat, lon)) = coords {
                        s.lookup_geo(GeoTarget::Qr, lat, lon, tx);
                    }
                }
                Err(err) => {
                    s.qr_info = None;
                    let st = strings(s);
                    s.qr_info_error = Some(match err {
                        RiotError::Network(_) => st.qr_info_error.to_string(),
                        other => map_riot_error(&st, &other),
                    });
                }
            }
            changed = true;
        }
    }

    if let Some(done) = s.qr_approve_job.take() {
        if done.generation == s.qr_generation && matches!(s.dialog, Some(Dialog::QrSignIn)) {
            s.apply_session_snapshot(&done.account_id, done.session);
            s.qr_approve_busy = false;
            match done.result {
                Ok(()) => {
                    let st = strings(s);
                    let msg = st.qr_approved;
                    s.set_flash(msg);
                    s.close_dialog(tx);
                }
                Err(err) => {
                    let st = strings(s);
                    s.qr_approve_error = Some(match err {
                        RiotError::Network(_) => st.qr_approve_failed.to_string(),
                        other => map_riot_error(&st, &other),
                    });
                }
            }
            changed = true;
        }
    }

    if let Some(done) = s.geo_job.take() {
        if done.generation == s.geo_generation {
            match done.target {
                GeoTarget::Push if matches!(s.dialog, Some(Dialog::PushApproval)) => {
                    if let Some(place) = done.place {
                        s.push_place = Some(place);
                        changed = true;
                    }
                }
                GeoTarget::Qr if matches!(s.dialog, Some(Dialog::QrSignIn)) => {
                    if let Some(place) = done.place {
                        s.qr_place = Some(place);
                        changed = true;
                    }
                }
                _ => {}
            }
        }
    }

    if s.dialog.is_none()
        && s.pending_push.is_none()
        && let Some(data) = s.push_queued.pop_front()
    {
        let coords = push::push_coords(&data);
        s.pending_push = Some(data);
        s.push_place = None;
        s.open_dialog(Dialog::PushApproval, tx);
        if let Some((lat, lon)) = coords {
            s.lookup_geo(GeoTarget::Push, lat, lon, tx);
        }
        changed = true;
    }

    if s.push_reconcile() {
        changed = true;
    }

    if app_active()
        && s.auto_sync_due_ms.is_some_and(|due| now >= due)
        && s.drive_job_active.is_none()
        && !s.drive_syncing
        && s.backup_meta.drive_connected
        && s.key_state() == BackupKeyState::Saved
    {
        s.auto_sync_due_ms = None;
        s.sync_drive(tx, false);
        changed = true;
    }

    if s.flash.is_some() {
        if now >= s.flash_until_ms {
            s.flash = None;
            changed = true;
        } else {
            let left = (s.flash_until_ms - now).max(16) as u64;
            tx.wake_after(Duration::from_millis(left.min(500)));
        }
    }
    if s.flash.is_some() || changed {
        tx.instant();
    }
    let next_second_ms = 1000 - now.rem_euclid(1000);
    tx.wake_after(Duration::from_millis(next_second_ms.max(20) as u64));
    changed
}

pub fn format_time(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    let t = rune::LocalTime::at(ms);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute
    )
}

#[allow(dead_code)]
fn _keep_meal(_: OnceLock<()>) {}
