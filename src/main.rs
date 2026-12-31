#![deny(unsafe_code)]

mod android_host;
mod app;
mod core;
mod desktop_login;
mod i18n;
mod scenes;
mod store;
mod ui;
mod view;

use rune::AppSpec;
use scenes::{FONTS, scenes};

#[cfg(not(target_os = "android"))]
use std::sync::{Arc, Mutex};

#[cfg(not(target_os = "android"))]
const APP_ID: &str = "moe.mja.tobira";
#[cfg(not(target_os = "android"))]
const TRAY_ICON: &[u8] = include_bytes!("../assets/tobira_mark_128.rgba");

#[cfg(not(target_os = "android"))]
fn install_tray(handle: rune::AppHandle<app::State>, slot: &Arc<Mutex<Option<rune::Tray>>>) {
    let icon = rune::TrayIcon::rgba(128, 128, TRAY_ICON.to_vec());
    let spec = rune::TraySpec::new(APP_ID, "Tobira", icon)
        .tooltip("Tobira — click to open")
        .menu(vec![
            rune::TrayItem::action("show", "Show Tobira"),
            rune::TrayItem::Separator,
            rune::TrayItem::action("quit", "Quit Tobira"),
        ]);
    match rune::Tray::new(spec, move |event: rune::TrayEvent| match event {
        rune::TrayEvent::Activate { token } => {
            if let Some(token) = token {
                handle.activate(token);
            } else {
                handle.open();
            }
        }
        rune::TrayEvent::Menu(id) => match id.as_str() {
            "show" => handle.open(),
            "quit" => handle.quit(),
            _ => {}
        },
        _ => {}
    }) {
        Ok(tray) => *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(tray),
        Err(err) => eprintln!("tobira: tray unavailable: {err}"),
    }
}

#[cfg(not(target_os = "android"))]
fn on_focus(s: &mut app::State, focused: bool, _tx: &mut rune::Tx) {
    s.handle_window_focus(focused);
}

#[cfg(not(target_os = "android"))]
fn on_visibility(s: &mut app::State, visible: bool, _tx: &mut rune::Tx) {
    s.handle_window_visibility(visible);
}

#[cfg(target_os = "windows")]
fn run_windows_installer() {
    use rune_update::win_install::{ProductSpec, run_if_asked_with_product};

    run_if_asked_with_product(
        || {
            Some(
                ProductSpec::new("Tobira", APP_ID, "Tobira.exe", env!("CARGO_PKG_VERSION"))
                    .with_folder("Tobira")
                    .with_scheme("")
                    .with_publisher("iaMJ")
                    .with_homepage("https://github.com/idMJA/Tobira")
                    .with_protected_data_dirs(
                        store::Store::from_env()
                            .map(|s| s.dir().to_path_buf())
                            .into_iter()
                            .collect(),
                    ),
            )
        },
        || store::Store::from_env().map(|s| s.dir().to_path_buf()),
    );
}

#[cfg(not(target_os = "android"))]
fn main() {
    #[cfg(target_os = "windows")]
    run_windows_installer();
    let headless = rune::is_headless();
    rune::set_app_id(APP_ID);
    if !headless && !rune::single_instance(APP_ID) {
        return;
    }

    let spec = AppSpec::<app::State> {
        size: (440.0, 780.0),
        min_size: Some((360.0, 520.0)),
        fonts: FONTS,
        families: ("Geist", "JetBrains Mono"),
        scenes: scenes(),
        setup: Some(app::setup),
        poll: Some(app::poll),
        ..AppSpec::new("Tobira", (440.0, 780.0), app::State::default, view::view)
    };

    let mut app = rune::App::new(spec).keep_running();
    let handle = app.handle();
    let init_handle = handle.clone();
    let ready_handle = handle.clone();
    let tray_slot: Arc<Mutex<Option<rune::Tray>>> = Arc::new(Mutex::new(None));
    let ready_tray = Arc::clone(&tray_slot);
    let mut tray_installed = false;

    app = app
        .init(move || {
            let mut state = app::State::default();
            state.app_handle = Some(init_handle);
            state
        })
        .on_ready(move |_window: &rune::WindowHandle| {
            if headless {
                return;
            }
            if !tray_installed {
                tray_installed = true;
                install_tray(ready_handle.clone(), &ready_tray);
            }
            ready_handle.update(|s: &mut app::State, _| s.refresh_launch_at_login());
        })
        .on_focus(on_focus)
        .on_visibility(on_visibility);
    app.run();

    desktop_login::shutdown_all();
    drop(tray_slot.lock().unwrap_or_else(|e| e.into_inner()).take());
    if !headless {
        rune::release_instance();
    }
}

#[cfg(target_os = "android")]
fn main() {
    let spec = AppSpec::<app::State> {
        size: (440.0, 780.0),
        min_size: Some((360.0, 520.0)),
        fonts: FONTS,
        families: ("Geist", "JetBrains Mono"),
        scenes: scenes(),
        setup: Some(app::setup),
        poll: Some(app::poll),
        ..AppSpec::new("Tobira", (440.0, 780.0), app::State::default, view::view)
    };
    rune::run(spec);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::vault::{Account, RiotSession, VaultData};
    use crate::store::Store;
    use rune::{Env, Runtime};

    fn temp_state(name: &str) -> (app::State, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "tobira-app-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let state = app::State::with_store(Some(Store::at(&dir)));
        (state, dir)
    }

    fn tap(rt: &mut Runtime<app::State>, key: &str) {
        rt.frame(0.0);
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    fn pump_until(rt: &mut Runtime<app::State>, mut done: impl FnMut(&app::State) -> bool) {
        for _ in 0..300 {
            rt.update(|s, tx| {
                app::poll(s, 0.0, tx);
            });
            rt.frame(1.0 / 60.0);
            if done(&rt.state) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("timed out waiting for state");
    }

    fn qr_png_bytes() -> Vec<u8> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAGQAAABkAQMAAABKLAcXAAAABlBMVEUAAAD///+l2Z/dAAAAAnRSTlP//8i138cAAAAJcEhZcwAACxIAAAsSAdLdfvwAAACQSURBVDiNvdPBCQQxDENRdfD771IdaLEHlhyjgV1fzMshsY2jnKE/SBIWkyqRYG/qJHA21ZLeiTlplRA4esiVpLnmnBlXmrDY3EixZrgqBYOZUycF2U7cCTwv2+oUwBiZTknknXAlSWwNTw/XYt73VtFJ0y8mL8Te80IRzy++V6be7D9utFs+e/Cd2Z3O+L0+m6LyVxtZqQkAAAAASUVORK5CYII=")
            .unwrap()
    }

    fn scan_test_state(name: &str) -> (app::State, std::path::PathBuf) {
        let (mut s, dir) = temp_state(name);
        s.vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        s.vault
            .sessions
            .insert("a1".into(), RiotSession::new("a1", Default::default()));
        s.route = app::Route::ScanSignIn;
        (s, dir)
    }

    #[test]
    fn tapping_fab_opens_sheet_and_manual_goes_to_add_account() {
        let mut rt = Runtime::new(app::State::in_memory(), view::view, (440.0, 780.0), Env::default());
        tap(&mut rt, "fab-add");
        assert_eq!(rt.state.dialog, Some(app::Dialog::AddSheet));
        tap(&mut rt, "sheet-add-manual");
        assert_eq!(rt.state.dialog, None);
        assert_eq!(rt.state.route, app::Route::AddAccount);
    }

    #[test]
    fn safe_area_and_snackbar_stay_within_viewport() {
        let mut rt = Runtime::new(
            app::State::in_memory(),
            view::view,
            (360.0, 800.0),
            Env::new(true, 3.0),
        );
        rt.set_safe_area([48.0, 0.0, 24.0, 0.0]);
        rt.frame(0.0);
        let rect_of = |rt: &Runtime<app::State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(key))
                .map(|e| e.rect)
                .unwrap_or_else(|| panic!("missing {key}"))
        };
        assert!(rect_of(&rt, "topbar")[1] >= 48.0, "top bar clears status bar");
        let fab = rect_of(&rt, "fab-add");
        assert!(fab[1] + fab[3] <= 800.0 - 24.0, "fab clears navigation bar");

        tap(&mut rt, "qr-row");
        assert!(rt.state.flash.is_some());
        let toast = rect_of(&rt, "snackbar");
        assert!(toast[0] >= 18.0, "snackbar starts inside viewport");
        assert!(toast[0] + toast[2] <= 360.0 - 18.0, "snackbar fits viewport width");
        assert!(toast[3] > 44.0, "long snackbar text wraps onto multiple lines");
    }

    #[test]
    fn push_dialog_prefers_place_name_over_coordinates() {
        use std::collections::BTreeMap;
        let mut s = app::State::in_memory();
        s.vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        let mut data = BTreeMap::new();
        data.insert("puuid".into(), "a1".into());
        data.insert("suuid".into(), "s1".into());
        data.insert("cluster".into(), "eu".into());
        data.insert("attempted_at".into(), "1790000000000".into());
        data.insert("geolocation_latitude".into(), "-6.2088".into());
        data.insert("geolocation_longitude".into(), "106.8456".into());
        s.pending_push = Some(data);
        s.dialog = Some(app::Dialog::PushApproval);
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());

        fn details(rt: &Runtime<app::State>) -> String {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("push-details"))
                .and_then(|e| e.text)
                .unwrap_or_default()
        }

        rt.frame(0.0);
        assert!(details(&rt).contains("-6.209, 106.846"));
        rt.update(|s, _| s.push_place = Some("Jakarta Selatan, Indonesia".into()));
        rt.frame(0.0);
        let shown = details(&rt);
        assert!(shown.contains("Jakarta Selatan, Indonesia"));
        assert!(!shown.contains("-6.209"));
    }

    #[test]
    fn add_account_saves_seed_and_flashes() {
        let (mut s, dir) = temp_state("add");
        let mut tx = rune::Tx::default();
        s.route = app::Route::AddAccount;
        s.add_secret.replace_text("JBSWY3DPEHPK3PXP");
        s.add_account(&mut tx);
        assert_eq!(s.route, app::Route::Home);
        assert_eq!(s.vault.accounts.len(), 1);
        let acc = &s.vault.accounts[0];
        assert_eq!(acc.label, "Riot account");
        assert_eq!(acc.secret, "JBSWY3DPEHPK3PXP");
        assert!(s.flash.as_deref().unwrap().contains("Riot account"));
        let reloaded = Store::at(&dir).load_vault().unwrap();
        assert_eq!(reloaded.accounts.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn add_transfer_code_restores_session_and_active_flag() {
        let (mut s, dir) = temp_state("transfer");
        let mut tx = rune::Tx::default();
        let source = Account {
            id: "src".into(),
            label: "From Phone".into(),
            secret: "JBSWY3DPEHPK3PXP".into(),
            puuid: Some("00000000-0000-0000-0000-000000000009".into()),
            riot_id: Some("Phone#EUW".into()),
            riot_mobile_active: false,
        };
        let mut session = RiotSession::new("src", [("ssid".to_string(), "abc".to_string())].into_iter().collect());
        session.riot_id = Some("Phone#EUW".into());
        let code = crate::core::transfer::encode(&source, Some(&session));
        s.add_secret.replace_text(&code);
        s.add_account(&mut tx);
        assert_eq!(s.vault.accounts.len(), 1);
        let acc = &s.vault.accounts[0];
        assert_eq!(acc.label, "From Phone");
        assert!(!acc.riot_mobile_active);
        assert_eq!(acc.puuid.as_deref(), Some("00000000-0000-0000-0000-000000000009"));
        assert_eq!(s.vault.sessions.len(), 1);
        let ss = s.vault.sessions.values().next().unwrap();
        assert_eq!(ss.sso.get("ssid").map(String::as_str), Some("abc"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_seed_sets_error_and_keeps_route() {
        let (mut s, dir) = temp_state("badseed");
        let mut tx = rune::Tx::default();
        s.route = app::Route::AddAccount;
        s.add_secret.replace_text("not a seed");
        s.add_account(&mut tx);
        assert_eq!(s.route, app::Route::AddAccount);
        assert!(s.vault.accounts.is_empty());
        assert!(s.add_error.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn backup_password_local_backup_and_restore_merge_flow() {
        let (mut s, dir) = temp_state("backup");
        let mut tx = rune::Tx::default();
        s.vault.accounts.push(Account {
            id: "a1".into(),
            label: "Alpha".into(),
            secret: "JBSWY3DPEHPK3PXP".into(),
            puuid: None,
            riot_id: None,
            riot_mobile_active: true,
        });
        // password mismatch / too short validation
        s.open_dialog(app::Dialog::BackupCreate { replace_cloud: false }, &mut tx);
        s.pw_new.replace_text("short");
        s.pw_confirm.replace_text("short");
        s.create_password(&mut tx, false);
        assert_eq!(s.dialog_error.as_deref(), Some(s.i18n_short()));
        s.pw_new.replace_text("correct horse");
        s.pw_confirm.replace_text("different horse");
        s.create_password(&mut tx, false);
        assert_eq!(s.dialog_error.as_deref(), Some(app::strings(&s).backup_password_mismatch));
        s.pw_new.replace_text("correct horse");
        s.pw_confirm.replace_text("correct horse");
        s.create_password(&mut tx, false);
        assert_eq!(s.dialog, None);
        assert_eq!(s.key_state(), crate::store::BackupKeyState::Saved);

        s.backup_now(&mut tx);
        assert!(s.backup_meta.local_backup_at > 0);
        assert!(dir.join("tobira-backup.tobira").exists());

        // change password with wrong current fails, right succeeds
        s.open_dialog(app::Dialog::BackupChange, &mut tx);
        s.pw_current.replace_text("wrong");
        s.pw_new.replace_text("new password");
        s.pw_confirm.replace_text("new password");
        s.change_password(&mut tx);
        assert_eq!(s.dialog_error.as_deref(), Some(app::strings(&s).backup_password_wrong));
        s.pw_current.replace_text("correct horse");
        s.change_password(&mut tx);
        assert_eq!(s.dialog, None);
        // old backup file still decrypts with old password
        s.begin_restore_local(&mut tx);
        assert_eq!(s.dialog, Some(app::Dialog::RestorePassword));
        s.pw_new.replace_text("bad password");
        s.restore_password_submit(&mut tx);
        assert!(s.dialog_error.is_some());
        s.pw_new.replace_text("correct horse");
        s.restore_password_submit(&mut tx);
        assert_eq!(s.dialog, Some(app::Dialog::RestorePreview));
        assert_eq!(s.restore_summary.as_ref().unwrap().backup_accounts, 1);
        s.restore_apply(crate::core::backup::RestoreMode::Merge, &mut tx);
        assert_eq!(s.dialog, None);
        assert_eq!(s.vault.accounts.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    impl app::State {
        fn i18n_short(&self) -> &'static str {
            app::strings(self).backup_password_too_short
        }
    }

    #[test]
    fn delete_requires_exact_label_and_removes_session() {
        let (mut s, dir) = temp_state("delete");
        let mut tx = rune::Tx::default();
        s.vault.accounts.push(Account::new("id1", "Main", "JBSWY3DPEHPK3PXP"));
        s.vault.sessions.insert("id1".into(), RiotSession::new("id1", Default::default()));
        s.open_dialog(app::Dialog::DeleteAccount { id: "id1".into() }, &mut tx);
        s.delete_input.replace_text("Mai");
        assert!(!s.dialog_delete_matches("id1"));
        s.delete_input.replace_text("Main");
        assert!(s.dialog_delete_matches("id1"));
        s.delete_account("id1", &mut tx);
        assert!(s.vault.accounts.is_empty());
        assert!(s.vault.sessions.is_empty());
        assert_eq!(s.dialog, None);
        assert!(s.flash.as_deref().unwrap().contains("Main"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_preferences_persist() {
        let (mut s, dir) = temp_state("prefs");
        s.toggle_oled();
        s.toggle_push();
        s.set_language(crate::i18n::AppLang::IdId);
        let st = Store::at(&dir);
        let prefs = st.load_prefs();
        assert!(prefs.oled_black);
        assert!(!prefs.push_enabled);
        assert_eq!(prefs.lang, "id_ID");
        let vault = st.load_vault().unwrap_or_default();
        assert!(!vault.push_enabled);
        let strings = app::strings(&s);
        assert_eq!(strings.back, "Kembali");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn drive_connect_and_sync_jobs_update_state() {
        use crate::core::backup;
        use crate::core::drive::testing::MemoryDrive;
        use crate::core::drive::DriveAuth;
        use crate::core::sync::{self, BackupErrorKind, SyncKey, SyncMarkers};
        use crate::store::BackupKeyState;

        let (mut s, dir) = temp_state("drive-sync");
        let mut tx = rune::Tx::default();
        let auth = DriveAuth {
            refresh_token: "rt".into(),
            access_token: Some("at".into()),
            expires_at_ms: i64::MAX / 2,
            email: None,
        };
        let done = app::DriveJobDone::Connect(Ok(app::ConnectDone {
            auth: auth.clone(),
            email: Some("me@example.com".into()),
        }));
        s.handle_drive_job(done, &mut tx);
        assert!(s.backup_meta.drive_connected);
        assert_eq!(s.backup_meta.drive_email.as_deref(), Some("me@example.com"));
        assert_eq!(Store::at(&dir).load_drive_auth().unwrap(), auth);
        assert_eq!(s.flash.as_deref(), Some("Google Drive connected"));
        assert!(s.drive_job_active.is_none());

        let st = Store::at(&dir);
        st.create_backup_password(&mut s.backup_meta, "password123", false)
            .unwrap();
        assert_eq!(s.key_state(), BackupKeyState::Saved);
        s.vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        let key = st.saved_backup_key(&s.backup_meta).unwrap();
        let key_view = SyncKey {
            raw: &key.raw,
            salt: &key.salt,
            iterations: key.iterations,
        };
        let backend = MemoryDrive::new();
        let local = st.backup_content(&s.vault, &s.prefs);
        let outcome = sync::perform_sync(
            &backend,
            "at",
            &key_view,
            &local,
            &SyncMarkers::default(),
            1000,
        )
        .unwrap();
        assert!(outcome.uploaded);
        s.handle_drive_job(
            app::DriveJobDone::Sync {
                result: Ok(app::SyncDone {
                    auth: None,
                    outcome: outcome.clone(),
                    local_hash_at_start: backup::content_hash(&local),
                }),
                manual: true,
            },
            &mut tx,
        );
        assert_eq!(s.drive_error, None);
        assert_eq!(s.backup_meta.last_hash.as_deref(), Some(outcome.hash.as_str()));
        assert_eq!(
            s.backup_meta.last_remote_id.as_deref(),
            Some(outcome.file.id.as_str())
        );
        assert_eq!(
            s.backup_meta.last_remote_mod.as_deref(),
            outcome.file.modified_time.as_deref()
        );
        assert!(s.backup_meta.last_sync_at > 0);
        assert!(!s.drive_syncing);
        assert_eq!(s.flash.as_deref(), Some("Backup synced"));
        assert_eq!(
            Store::at(&dir).load_backup_meta().last_remote_id.as_deref(),
            Some(outcome.file.id.as_str())
        );

        // Remote gains an account while local stays put: pull applies remote content.
        let mut remote_content = local.clone();
        remote_content
            .vault
            .accounts
            .push(Account::new("a2", "Alt", "KRSXG5CTMVRXEZLU"));
        let sealed = sync::seal_content(&remote_content, &key_view, 1500);
        let touched = backend.touch_remote(&sealed).unwrap();
        let markers = SyncMarkers {
            last_hash: s.backup_meta.last_hash.clone().unwrap(),
            last_remote_mod: s.backup_meta.last_remote_mod.clone().unwrap(),
            needs_upload: false,
        };
        let pull = sync::perform_sync(&backend, "at", &key_view, &local, &markers, 2000).unwrap();
        assert!(pull.pulled);
        s.handle_drive_job(
            app::DriveJobDone::Sync {
                result: Ok(app::SyncDone {
                    auth: None,
                    outcome: pull.clone(),
                    local_hash_at_start: backup::content_hash(&local),
                }),
                manual: true,
            },
            &mut tx,
        );
        let labels: Vec<_> = s.vault.accounts.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, vec!["Main", "Alt"]);
        assert_eq!(
            s.backup_meta.last_remote_id.as_deref(),
            Some(touched.id.as_str())
        );
        assert_eq!(Store::at(&dir).load_vault().unwrap().accounts.len(), 2);
        assert_eq!(
            s.flash.as_deref(),
            Some("Backup restored from Google Drive")
        );

        // A stale pull (local changed mid-sync) must not clobber the newer local vault.
        let before = backup::content_hash(&st.backup_content(&s.vault, &s.prefs));
        s.handle_drive_job(
            app::DriveJobDone::Sync {
                result: Ok(app::SyncDone {
                    auth: None,
                    outcome: pull,
                    local_hash_at_start: "stale-hash".into(),
                }),
                manual: true,
            },
            &mut tx,
        );
        assert_eq!(
            backup::content_hash(&st.backup_content(&s.vault, &s.prefs)),
            before
        );
        assert!(s.auto_sync_due_ms.is_some());

        // Password mismatch surfaces the replace-cloud action.
        s.handle_drive_job(
            app::DriveJobDone::Sync {
                result: Err(app::DriveFailure::Kind(BackupErrorKind::PasswordMismatch)),
                manual: true,
            },
            &mut tx,
        );
        assert_eq!(s.drive_error, Some(BackupErrorKind::PasswordMismatch));
        assert!(s.can_replace_cloud);
        assert_eq!(
            s.flash.as_deref(),
            Some(app::strings(&s).backup_sync_password_mismatch)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn drive_restore_job_opens_dialogs_and_records_remote_file() {
        use crate::core::backup::{self, BackupContent, BackupPrefs};
        use crate::core::drive::DriveFile;
        use crate::core::sync::BackupErrorKind;
        use crate::store::BackupKeyState;

        let (mut s, dir) = temp_state("drive-restore");
        let mut tx = rune::Tx::default();
        let mut remote_vault = VaultData::default();
        remote_vault
            .accounts
            .push(Account::new("r1", "Remote", "KRSXG5CTMVRXEZLU"));
        let content = BackupContent {
            vault: backup::snapshot(&remote_vault),
            prefs: BackupPrefs {
                lang: Some("id_ID".into()),
                oled_black: Some(true),
            },
        };
        let plain = backup::encode(&content, 1234);
        let sealed = backup::seal_new(plain.as_bytes(), "password123", backup::DEFAULT_ITERATIONS);
        let file = DriveFile {
            id: "remote-1".into(),
            name: "tobira-backup.tobira".into(),
            modified_time: Some("2026-02-02T00:00:00Z".into()),
        };
        let done = app::DriveJobDone::Restore(Ok(app::RestoreDone {
            auth: None,
            text: sealed.text,
            file: file.clone(),
            email: Some("me@example.com".into()),
        }));
        s.handle_drive_job(done, &mut tx);
        assert_eq!(s.dialog, Some(app::Dialog::RestorePassword));
        assert!(s.restore_source.is_drive());
        s.pw_new.replace_text("wrong password");
        s.restore_password_submit(&mut tx);
        assert!(s.dialog_error.is_some());
        s.pw_new.replace_text("password123");
        s.restore_password_submit(&mut tx);
        assert_eq!(s.dialog, Some(app::Dialog::RestorePreview));
        s.restore_apply(crate::core::backup::RestoreMode::Replace, &mut tx);
        assert_eq!(s.dialog, None);
        assert!(!s.restore_source.is_drive());
        assert_eq!(s.vault.accounts.len(), 1);
        assert_eq!(s.vault.accounts[0].label, "Remote");
        assert_eq!(s.prefs.lang, "id_ID");
        assert!(s.prefs.oled_black);
        assert!(s.backup_meta.drive_connected);
        assert_eq!(s.backup_meta.drive_email.as_deref(), Some("me@example.com"));
        assert_eq!(s.backup_meta.last_remote_id.as_deref(), Some("remote-1"));
        assert_eq!(
            s.backup_meta.last_remote_mod.as_deref(),
            Some("2026-02-02T00:00:00Z")
        );
        assert!(s.backup_meta.last_sync_at > 0);
        assert_eq!(s.key_state(), BackupKeyState::Saved);
        assert_eq!(
            Store::at(&dir).load_backup_meta().last_remote_id.as_deref(),
            Some("remote-1")
        );
        assert_eq!(s.flash.as_deref(), Some("Backup restored"));
        assert_eq!(s.vault.accounts.len(), 1);

        let done = app::DriveJobDone::Restore(Err(app::DriveFailure::Kind(BackupErrorKind::NoBackup)));
        s.handle_drive_job(done, &mut tx);
        assert_eq!(s.drive_error, Some(BackupErrorKind::NoBackup));
        assert_eq!(s.dialog, None);
        assert_eq!(s.flash.as_deref(), Some(app::strings(&s).backup_no_backup));

        // Connect failure without client config shows the dedicated message.
        s.handle_drive_job(
            app::DriveJobDone::Connect(Err(app::DriveFailure::NotConfigured)),
            &mut tx,
        );
        assert_eq!(
            s.flash.as_deref(),
            Some(app::strings(&s).backup_auth_not_configured)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn qr_scan_opens_approval_dialog_for_linked_account() {
        let (mut s, dir) = temp_state("qr-scan");
        let mut tx = rune::Tx::default();
        s.vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        s.vault
            .accounts
            .push(Account::new("a2", "Alt", "KRSXG5CTMVRXEZLU"));
        s.vault
            .sessions
            .insert("a2".into(), RiotSession::new("a2", Default::default()));
        assert!(!s.handle_qr_scan("not a sign-in", &mut tx));
        assert!(s.handle_qr_scan("abc-1:eu", &mut tx));
        assert_eq!(s.dialog, Some(app::Dialog::QrSignIn));
        assert_eq!(
            s.qr_request,
            Some(app::QrRequest {
                suuid: "abc-1".into(),
                cluster: "eu".into()
            })
        );
        assert_eq!(s.qr_selected.as_deref(), Some("a2"));
        s.close_dialog(&mut tx);
        assert_eq!(s.dialog, None);
        assert!(s.qr_request.is_none());
        assert!(s.qr_selected.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scan_view_pastes_qr_text_image_and_copied_file_from_clipboard() {
        for (name, content) in [
            (
                "scan-clip-text",
                rune::ClipboardContent::new("abc-1:eu"),
            ),
            (
                "scan-clip-image",
                rune::ClipboardContent::new("caption").with_image(
                    rune::ClipboardImage::from_png(qr_png_bytes()).unwrap(),
                ),
            ),
        ] {
            let (s, dir) = scan_test_state(name);
            let board = rune::clipboard::memory();
            board.set_content(content);
            let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
            rt.use_clipboard(&board);
            rt.frame(0.0);
            assert!(rt.find("scan-paste-clipboard").is_some());
            assert!(rt.find("scan-choose-file").is_some());
            assert!(rt.find("link-use-manual").is_some());
            tap(&mut rt, "scan-paste-clipboard");
            pump_until(&mut rt, |s| s.dialog == Some(app::Dialog::QrSignIn));
            assert_eq!(
                rt.state.qr_request,
                Some(app::QrRequest {
                    suuid: "abc-1".into(),
                    cluster: "eu".into()
                })
            );
            assert_eq!(rt.state.qr_selected.as_deref(), Some("a1"));
            assert!(rt.state.qr_import_error.is_none());
            let _ = std::fs::remove_dir_all(dir);
        }

        let (s, dir) = scan_test_state("scan-clip-files");
        let png_path = dir.join("riot-qr.png");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&png_path, qr_png_bytes()).unwrap();
        let board = rune::clipboard::memory();
        board.set_content(
            rune::ClipboardContent::default().with_files(vec![png_path.clone()]),
        );
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
        rt.use_clipboard(&board);
        rt.frame(0.0);
        tap(&mut rt, "scan-paste-clipboard");
        pump_until(&mut rt, |s| s.dialog == Some(app::Dialog::QrSignIn));
        assert_eq!(rt.state.qr_request.as_ref().map(|q| q.suuid.as_str()), Some("abc-1"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scan_view_reports_empty_clipboard_and_non_riot_text() {
        let (s, dir) = scan_test_state("scan-clip-errors");
        let board = rune::clipboard::memory();
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
        rt.use_clipboard(&board);
        rt.frame(0.0);
        tap(&mut rt, "scan-paste-clipboard");
        pump_until(&mut rt, |s| !s.qr_import_busy);
        assert_eq!(rt.state.dialog, None);
        assert_eq!(
            rt.state.qr_import_error.as_deref(),
            Some(app::strings(&rt.state).desktop_scan_empty)
        );

        board.set_text("definitely not a riot qr");
        tap(&mut rt, "scan-paste-clipboard");
        pump_until(&mut rt, |s| !s.qr_import_busy);
        assert_eq!(rt.state.dialog, None);
        assert_eq!(
            rt.state.qr_import_error.as_deref(),
            Some(app::strings(&rt.state).desktop_scan_invalid_qr)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scan_view_chooses_qr_image_file_and_rejects_bad_image() {
        let (s, dir) = scan_test_state("scan-choose-file");
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("qr.png");
        let bad = dir.join("bad.png");
        std::fs::write(&good, qr_png_bytes()).unwrap();
        std::fs::write(&bad, b"not an image").unwrap();
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
        rt.frame(0.0);
        tap(&mut rt, "scan-choose-file");
        let (kind, options) = rt.file_dialog().expect("choose file dialog should open");
        assert_eq!(kind, rune::FileDialogKind::Open);
        assert_eq!(options.title, app::strings(&rt.state).desktop_scan_choose_file);
        assert_eq!(options.filters.len(), 1);
        assert!(options.filters[0].1.iter().any(|ext| ext == "png"));
        rt.resolve_file_dialog(Some(good)).unwrap();
        pump_until(&mut rt, |s| s.dialog == Some(app::Dialog::QrSignIn));
        assert_eq!(rt.state.qr_request.as_ref().map(|q| q.cluster.as_str()), Some("eu"));

        rt.update(|s, tx| {
            s.close_dialog(tx);
            s.qr_import_error = None;
            s.qr_import_busy = false;
        });
        rt.frame(0.0);
        tap(&mut rt, "scan-choose-file");
        rt.resolve_file_dialog(Some(bad)).unwrap();
        pump_until(&mut rt, |s| !s.qr_import_busy);
        assert_eq!(rt.state.dialog, None);
        assert_eq!(
            rt.state.qr_import_error.as_deref(),
            Some(app::strings(&rt.state).desktop_scan_bad_image)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn push_event_queues_and_poll_opens_approval_dialog() {
        use std::collections::BTreeMap;
        use std::time::{SystemTime, UNIX_EPOCH};
        let (mut s, dir) = temp_state("push-event");
        let mut tx = rune::Tx::default();
        let mut account = Account::new("a1", "Main", "JBSWY3DPEHPK3PXP");
        account.puuid = Some("p1".into());
        s.vault.accounts.push(account);
        s.vault
            .sessions
            .insert("a1".into(), RiotSession::new("a1", Default::default()));
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let mut data = BTreeMap::new();
        data.insert("puuid".into(), "p1".into());
        data.insert("suuid".into(), "s1".into());
        data.insert("cluster".into(), "eu".into());
        data.insert("attempted_at".into(), now.to_string());

        // Unknown account and stale requests are ignored.
        let mut unknown = data.clone();
        unknown.insert("puuid".into(), "nope".into());
        assert!(!s.handle_push_event(app::PushEvent::Push(unknown), &mut tx));
        let mut stale = data.clone();
        stale.insert("attempted_at".into(), (now - 500_000).to_string());
        assert!(!s.handle_push_event(app::PushEvent::Push(stale), &mut tx));
        let mut incomplete = data.clone();
        incomplete.remove("suuid");
        assert!(!s.handle_push_event(app::PushEvent::Push(incomplete), &mut tx));
        assert!(s.push_queued.is_empty());

        assert!(s.handle_push_event(app::PushEvent::Push(data), &mut tx));
        assert_eq!(s.push_queued.len(), 1);
        app::poll(&mut s, 0.0, &mut tx);
        assert_eq!(s.dialog, Some(app::Dialog::PushApproval));
        assert!(s.pending_push.is_some());
        assert!(s.push_queued.is_empty());
        assert_eq!(s.push_account_label(), "Main");
        s.close_dialog(&mut tx);
        assert!(s.pending_push.is_none());

        // Push credentials and persistent ids persist locally.
        let creds = crate::core::vault::FcmCredentials {
            public_key: "pub".into(),
            private_key: "priv".into(),
            auth_secret: "auth".into(),
            app_id: "wp:app#1".into(),
            android_id: "1".into(),
            security_token: "2".into(),
            gcm_token: "g".into(),
            fcm_token: "fcm".into(),
        };
        assert!(s.handle_push_event(app::PushEvent::Fcm(creds.clone()), &mut tx));
        assert_eq!(s.vault.fcm.as_ref().map(|c| c.fcm_token.as_str()), Some("fcm"));
        assert!(s.handle_push_event(
            app::PushEvent::PersistentIds(vec!["pid".into()]),
            &mut tx
        ));
        assert_eq!(s.vault.persistent_ids, vec!["pid".to_string()]);
        assert!(s.handle_push_event(
            app::PushEvent::SessionPushToken {
                account_id: "a1".into(),
                fcm_token: "fcm".into()
            },
            &mut tx
        ));
        assert_eq!(
            s.vault.sessions.get("a1").and_then(|x| x.push_token.as_deref()),
            Some("fcm")
        );
        let saved = Store::at(&dir).load_vault().unwrap();
        assert_eq!(saved.fcm.map(|c| c.fcm_token), Some("fcm".to_string()));
        assert_eq!(saved.persistent_ids, vec!["pid".to_string()]);
        assert_eq!(
            saved.sessions.get("a1").and_then(|x| x.push_token.clone()),
            Some("fcm".to_string())
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn push_dialog_renders_and_missing_account_blocks_response() {
        use std::collections::BTreeMap;
        let (mut s, dir) = temp_state("push-dialog");
        let mut tx = rune::Tx::default();
        s.vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        let mut data = BTreeMap::new();
        data.insert("puuid".into(), "unknown".into());
        data.insert("suuid".into(), "s1".into());
        data.insert("cluster".into(), "eu".into());
        s.pending_push = Some(data);
        s.dialog = Some(app::Dialog::PushApproval);
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
        rt.frame(0.0);
        assert!(rt.find("push-allow").is_some());
        assert!(rt.find("push-deny").is_some());
        tap(&mut rt, "push-allow");
        assert!(!rt.state.push_busy);
        assert!(rt.state.dialog_error.is_none());
        rt.state.push_respond(true, &mut tx);
        assert!(rt.state.dialog_error.is_some());
        assert!(!rt.state.push_busy);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn login_errors_classify_transient_retries() {
        use crate::core::riot::RiotError;
        assert!(app::login_error_is_transient(&RiotError::AccountSessionMissing));
        assert!(app::login_error_is_transient(&RiotError::AccountRejected {
            code: 400,
            error_code: None,
        }));
        assert!(app::login_error_is_transient(&RiotError::CsrfRejected {
            error_code: None,
        }));
        assert!(!app::login_error_is_transient(&RiotError::ReplaceRequired));
        assert!(!app::login_error_is_transient(&RiotError::Network("x".into())));
        assert!(!app::login_error_is_transient(&RiotError::Rejected {
            code: 401,
            error_code: None,
        }));
    }

    #[test]
    fn login_done_applies_vault_and_closes_session() {
        let (mut s, dir) = temp_state("login-done");
        s.vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        s.login = Some(app::LoginSession {
            request_id: 7,
            account_id: Some("a1".into()),
        });
        let mut vault = s.vault.clone();
        let mut session = RiotSession::new(
            "a1",
            [("ssid".to_string(), "ok".to_string())].into_iter().collect(),
        );
        session.puuid = Some("p1".into());
        session.riot_id = Some("Main#EUW".into());
        vault.sessions.insert("a1".into(), session);
        vault.accounts[0].riot_mobile_active = true;
        let done = app::LoginDone {
            request_id: 7,
            vault,
            result: Ok(app::LoginSuccess::Linked(
                crate::core::riot_controller::LinkResult {
                    display: "Main#EUW".into(),
                    activated: true,
                    activation_error: None,
                },
            )),
        };
        let mut tx = rune::Tx::default();
        s.apply_login_done(done, &mut tx);
        assert!(s.vault.sessions.contains_key("a1"));
        assert_eq!(s.route, app::Route::Home);
        assert!(s.login.is_none());
        assert!(s.flash.as_deref().unwrap().contains("Main#EUW"));
        let reloaded = Store::at(&dir).load_vault().unwrap();
        assert_eq!(reloaded.sessions.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn login_done_replace_required_keeps_session_and_ignores_stale_id() {
        use crate::core::riot::RiotError;
        let (mut s, dir) = temp_state("login-replace");
        s.route = app::Route::Settings;
        s.login = Some(app::LoginSession {
            request_id: 9,
            account_id: None,
        });
        let mut tx = rune::Tx::default();
        s.apply_login_done(
            app::LoginDone {
                request_id: 10,
                vault: s.vault.clone(),
                result: Ok(app::LoginSuccess::Linked(
                    crate::core::riot_controller::LinkResult {
                        display: "Other#EUW".into(),
                        activated: true,
                        activation_error: None,
                    },
                )),
            },
            &mut tx,
        );
        assert_eq!(s.login.as_ref().map(|l| l.request_id), Some(9));
        s.apply_login_done(
            app::LoginDone {
                request_id: 9,
                vault: s.vault.clone(),
                result: Err(RiotError::ReplaceRequired),
            },
            &mut tx,
        );
        assert_eq!(s.login.as_ref().map(|l| l.request_id), Some(9));
        assert_eq!(s.route, app::Route::Settings);
        assert_eq!(s.dialog, Some(app::Dialog::ReplaceRiotMobile));
        assert_eq!(
            s.desktop_login.as_ref().map(|d| &d.phase),
            Some(&app::DesktopLoginPhase::ReplaceRequired)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn host_events_handle_login_close_and_scanner_lifecycle() {
        use crate::android_host::HostEvent;
        let (mut s, dir) = temp_state("host-events");
        let mut tx = rune::Tx::default();
        s.login = Some(app::LoginSession {
            request_id: 11,
            account_id: None,
        });
        assert!(!s.handle_host_event(HostEvent::LoginClosed { request_id: 99 }, &mut tx));
        assert!(s.login.is_some());
        assert!(s.handle_host_event(HostEvent::LoginClosed { request_id: 11 }, &mut tx));
        assert!(s.login.is_none());

        s.scan_request = Some(21);
        assert!(!s.handle_host_event(HostEvent::ScannerClosed { request_id: 20 }, &mut tx));
        assert_eq!(s.scan_request, Some(21));
        assert!(s.handle_host_event(
            HostEvent::Scanned {
                request_id: 21,
                raw: "https://example.com/not-riot".into(),
            },
            &mut tx
        ));
        assert!(s.scan_request.is_none());
        assert!(s.dialog.is_none());

        s.login = Some(app::LoginSession {
            request_id: 13,
            account_id: None,
        });
        assert!(!s.handle_host_event(
            HostEvent::LoginReady {
                request_id: 14,
                account_jar: "not json".into(),
                sso: "{}".into(),
                csrf: String::new(),
                user_agent: String::new(),
                replace_existing: false,
            },
            &mut tx,
        ));
        assert!(s.login.is_some());
        assert!(s.handle_host_event(
            HostEvent::LoginReady {
                request_id: 13,
                account_jar: "not json".into(),
                sso: "{}".into(),
                csrf: String::new(),
                user_agent: String::new(),
                replace_existing: false,
            },
            &mut tx,
        ));
        assert!(s.login.is_some());
        assert!(!s.login_job.is_pending());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn active_transition_schedules_sync_only_when_visible_and_key_saved() {
        let (mut s, dir) = temp_state("active-gate");
        let store = s.store.clone().unwrap();
        s.backup_meta.drive_connected = true;
        assert!(s.apply_active(true, 100));
        assert!(s.auto_sync_due_ms.is_none());
        assert!(!s.apply_active(true, 150));

        store
            .create_backup_password(&mut s.backup_meta, "correct horse", false)
            .unwrap();
        s.last_active = false;
        assert!(s.apply_active(true, 200));
        assert_eq!(s.auto_sync_due_ms, Some(200));

        s.auto_sync_due_ms = None;
        assert!(s.apply_active(false, 300));
        assert!(s.auto_sync_due_ms.is_none());
        assert_eq!(s.push_status, "off");
        assert!(!s.apply_active(false, 350));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_launch_at_login_toggle_updates_state() {
        let mut rt = Runtime::new(
            app::State::in_memory(),
            view::view,
            (440.0, 780.0),
            Env::default(),
        );
        rt.update(|s, _| s.route = app::Route::Settings);
        rt.frame(0.0);
        assert!(rt.find("toggle-launch-at-login").is_some());
        assert!(!rt.state.launch_at_login);
        tap(&mut rt, "toggle-launch-at-login");
        assert!(rt.state.launch_at_login);
        tap(&mut rt, "toggle-launch-at-login");
        assert!(!rt.state.launch_at_login);
    }

    #[test]
    fn desktop_login_start_failure_and_waiting_state() {
        use crate::desktop_login::StartError;
        let mut s = app::State::in_memory();
        let mut tx = rune::Tx::default();

        crate::desktop_login::set_test_start_result(Err(StartError::NoBrowser));
        s.go(app::Route::Enroll, &mut tx);
        assert_eq!(s.route, app::Route::Enroll);
        match s.desktop_login.as_ref().map(|d| &d.phase) {
            Some(app::DesktopLoginPhase::Failed(msg)) => {
                assert_eq!(msg, app::strings(&s).browser_login_no_browser);
            }
            other => panic!("unexpected phase: {other:?}"),
        }
        assert!(s.login.is_none());

        crate::desktop_login::set_test_start_result(Ok(()));
        s.retry_desktop_login(&mut tx);
        assert!(matches!(
            s.desktop_login.as_ref().map(|d| &d.phase),
            Some(app::DesktopLoginPhase::Waiting)
        ));
        assert!(s.login.is_some());
        s.cancel_desktop_login();
        assert!(s.desktop_login.is_none());
        assert!(s.login.is_none());

        // Link on a missing account flashes instead of opening a browser.
        s.go(
            app::Route::Link {
                account_id: "missing".into(),
            },
            &mut tx,
        );
        assert_eq!(s.route, app::Route::Enroll);
        assert!(s.desktop_login.is_none());
    }

    #[test]
    fn desktop_login_events_close_and_reject_captured_session() {
        use crate::desktop_login::{
            CapturedLogin, DesktopLoginEvent, push_event_for_test,
        };
        let mut s = app::State::in_memory();
        let mut tx = rune::Tx::default();

        s.login = Some(app::LoginSession {
            request_id: 31,
            account_id: None,
        });
        s.desktop_login = Some(app::DesktopLoginState {
            phase: app::DesktopLoginPhase::Waiting,
            creds: None,
        });
        push_event_for_test(DesktopLoginEvent::Closed { request_id: 31 });
        app::poll(&mut s, 0.0, &mut tx);
        assert!(s.login.is_none());
        match s.desktop_login.as_ref().map(|d| &d.phase) {
            Some(app::DesktopLoginPhase::Failed(msg)) => {
                assert_eq!(msg, app::strings(&s).browser_login_closed);
            }
            other => panic!("unexpected phase: {other:?}"),
        }

        s.login = Some(app::LoginSession {
            request_id: 32,
            account_id: None,
        });
        s.desktop_login = Some(app::DesktopLoginState {
            phase: app::DesktopLoginPhase::Waiting,
            creds: None,
        });
        push_event_for_test(DesktopLoginEvent::Failed { request_id: 32 });
        app::poll(&mut s, 0.0, &mut tx);
        assert!(s.login.is_none());
        match s.desktop_login.as_ref().map(|d| &d.phase) {
            Some(app::DesktopLoginPhase::Failed(msg)) => {
                assert_eq!(msg, app::strings(&s).browser_login_failed);
            }
            other => panic!("unexpected phase: {other:?}"),
        }

        // A Ready event with malformed captured jars fails without spawning a network job.
        s.login = Some(app::LoginSession {
            request_id: 33,
            account_id: None,
        });
        s.desktop_login = Some(app::DesktopLoginState {
            phase: app::DesktopLoginPhase::Waiting,
            creds: None,
        });
        push_event_for_test(DesktopLoginEvent::Ready {
            request_id: 33,
            login: CapturedLogin {
                account_jar: "not json".into(),
                sso: "{}".into(),
                csrf: String::new(),
                user_agent: "Chrome/1".into(),
            },
        });
        app::poll(&mut s, 0.0, &mut tx);
        assert!(s.login.is_none());
        assert!(!s.login_job.is_pending());
        assert!(matches!(
            s.desktop_login.as_ref().map(|d| &d.phase),
            Some(app::DesktopLoginPhase::Failed(_))
        ));
    }

    #[test]
    fn desktop_login_card_renders_phases_and_cancel_returns_home() {
        let mut s = app::State::in_memory();
        s.route = app::Route::Enroll;
        s.desktop_login = Some(app::DesktopLoginState {
            phase: app::DesktopLoginPhase::Waiting,
            creds: None,
        });
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
        rt.frame(0.0);
        assert!(rt.find("desktop-login-card").is_some());
        assert!(rt.find("browser-login-cancel").is_some());
        assert!(rt.find("link-use-manual").is_some());
        tap(&mut rt, "browser-login-cancel");
        assert_eq!(rt.state.route, app::Route::Home);
        assert!(rt.state.desktop_login.is_none());

        let mut s = app::State::in_memory();
        s.route = app::Route::Enroll;
        s.desktop_login = Some(app::DesktopLoginState {
            phase: app::DesktopLoginPhase::Busy,
            creds: None,
        });
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
        rt.frame(0.0);
        assert!(rt.find("desktop-login-card").is_some());
        assert!(rt.find("browser-login-retry").is_none());
        assert!(rt.find("browser-login-cancel").is_none());
        assert!(rt.find("link-use-manual").is_none());

        let mut s = app::State::in_memory();
        s.route = app::Route::Link {
            account_id: "missing".into(),
        };
        s.desktop_login = Some(app::DesktopLoginState {
            phase: app::DesktopLoginPhase::Failed("boom".into()),
            creds: None,
        });
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
        rt.frame(0.0);
        assert!(rt.find("browser-login-retry").is_some());
        assert!(rt.find("browser-login-cancel").is_some());
        assert!(rt.find("link-use-manual").is_none());
    }

    #[test]
    fn replace_riot_mobile_dialog_renders_and_declines() {
        let mut s = app::State::in_memory();
        s.route = app::Route::Enroll;
        s.login = Some(app::LoginSession {
            request_id: 41,
            account_id: None,
        });
        s.desktop_login = Some(app::DesktopLoginState {
            phase: app::DesktopLoginPhase::ReplaceRequired,
            creds: None,
        });
        s.dialog = Some(app::Dialog::ReplaceRiotMobile);
        let mut rt = Runtime::new(s, view::view, (440.0, 780.0), Env::default());
        rt.frame(0.0);
        assert!(rt.find("dialog-confirm").is_some());
        assert!(rt.find("dialog-cancel").is_some());
        tap(&mut rt, "dialog-cancel");
        assert_eq!(rt.state.dialog, None);
        assert!(rt.state.login.is_none());
        match rt.state.desktop_login.as_ref().map(|d| &d.phase) {
            Some(app::DesktopLoginPhase::Failed(msg)) => {
                assert_eq!(msg, app::strings(&rt.state).err_riot_mobile_already_enabled);
            }
            other => panic!("unexpected phase: {other:?}"),
        }
    }

    #[test]
    fn settings_rows_highlight_rectangular_on_hover_and_open_dialogs() {
        let mut rt = Runtime::new(
            app::State::in_memory(),
            view::view,
            (440.0, 780.0),
            Env::default(),
        );
        rt.update(|s, _| s.route = app::Route::Settings);
        rt.frame(0.0);

        let row_info = |rt: &Runtime<app::State>, key: &str| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(key))
                .map(|e| (e.effective_fill, e.radius))
        };
        let (before, radius) = row_info(&rt, "settings-language").expect("language row");
        assert_eq!(radius, 0.0, "preference rows must paint square highlights");
        let (x, y) = rt.find("settings-language").unwrap();
        rt.pointer_move(x, y);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let (after, _) = row_info(&rt, "settings-language").expect("language row");
        assert_ne!(after, before, "settings row should highlight on hover");
        assert!(after.is_some());

        tap(&mut rt, "settings-language");
        assert_eq!(rt.state.dialog, Some(app::Dialog::Language));

        // Language picker rows highlight too, also with square corners.
        rt.frame(0.0);
        let (before, radius) = row_info(&rt, "lang-en_US").expect("lang row");
        assert_eq!(radius, 0.0, "language rows must paint square highlights");
        let (lx, ly) = rt.find("lang-en_US").unwrap();
        rt.pointer_move(lx, ly);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let (after, _) = row_info(&rt, "lang-en_US").expect("lang row");
        assert_ne!(after, before, "language row should highlight on hover");
        assert!(after.is_some());

        // Standalone settings cards keep their rounded card corners on hover.
        rt.update(|s, _| s.close_dialog(&mut rune::Tx::default()));
        rt.frame(0.0);
        let (before, radius) = row_info(&rt, "settings-accounts").expect("accounts card");
        assert_eq!(radius, 18.0);
        let (ax, ay) = rt.find("settings-accounts").unwrap();
        rt.pointer_move(ax, ay);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let (after, _) = row_info(&rt, "settings-accounts").expect("accounts card");
        assert_ne!(after, before);
    }
    #[test]
    fn language_picker_lists_all_languages_and_saves_new_choice() {
        let mut rt = Runtime::new(
            app::State::in_memory(),
            view::view,
            (440.0, 780.0),
            Env::default(),
        );
        rt.update(|s, _| s.route = app::Route::Settings);
        rt.frame(0.0);
        tap(&mut rt, "settings-language");
        for lang in crate::i18n::AppLang::ALL {
            assert!(
                rt.find(&format!("lang-{}", lang.code())).is_some(),
                "missing picker row for {}",
                lang.code()
            );
        }
        tap(&mut rt, "lang-es_ES");
        assert_eq!(rt.state.prefs.lang, "es_ES");
        assert_eq!(rt.state.dialog, None);
        assert_eq!(app::strings(&rt.state).language_title, "Idioma");
    }

    #[test]
    fn app_lock_starts_locked_and_unlocks_without_loading_vault() {
        let dir = std::env::temp_dir().join(format!(
            "tobira-app-lock-start-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::at(&dir);
        let mut vault = VaultData::default();
        vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        store.save_vault(&vault).unwrap();
        store
            .set_app_lock(crate::store::LockMode::Pin, "1234")
            .unwrap();
        drop(store);

        let mut s = app::State::with_store(Some(Store::at(&dir)));
        let mut tx = rune::Tx::default();
        assert!(s.locked);
        assert_eq!(s.lock_mode, Some(crate::store::LockMode::Pin));
        assert!(s.vault.accounts.is_empty());
        assert!(!dir.join("vault.key").exists());

        s.lock_input.replace_text("0000");
        s.unlock_submit(&mut tx);
        assert!(s.locked);
        assert!(s.lock_error.is_some());
        assert!(s.vault.accounts.is_empty());

        s.lock_input.replace_text("1234");
        s.unlock_submit(&mut tx);
        assert!(!s.locked);
        assert_eq!(s.vault.accounts.len(), 1);
        assert_eq!(s.vault.accounts[0].label, "Main");

        assert!(s.lock_now());
        assert!(s.locked);
        assert!(s.vault.accounts.is_empty());
        assert!(s.store.as_ref().unwrap().load_vault().is_err());

        s.lock_input.replace_text("1234");
        s.unlock_submit(&mut tx);
        assert!(!s.locked);
        assert_eq!(s.vault.accounts.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_lock_enable_change_and_disable_from_settings() {
        let (mut s, dir) = temp_state("app-lock-settings");
        let mut tx = rune::Tx::default();
        s.vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        s.save_vault().unwrap();
        let store = s.store.clone().unwrap();

        s.open_dialog(app::Dialog::AppLockEnable, &mut tx);
        s.lock_new.replace_text("12");
        s.lock_confirm.replace_text("12");
        s.enable_app_lock(&mut tx);
        assert!(s.dialog_error.is_some());
        assert!(!store.lock_enabled());

        s.lock_new.replace_text("password123");
        s.lock_confirm.replace_text("password123");
        s.set_lock_dialog_mode(crate::store::LockMode::Password, &mut tx);
        s.lock_new.replace_text("password123");
        s.lock_confirm.replace_text("password123");
        s.enable_app_lock(&mut tx);
        assert_eq!(s.dialog, None);
        assert_eq!(s.lock_mode, Some(crate::store::LockMode::Password));
        assert!(store.lock_enabled());
        assert!(!dir.join("vault.key").exists());

        s.open_dialog(app::Dialog::AppLockChange, &mut tx);
        s.lock_current.replace_text("wrong password");
        s.set_lock_dialog_mode(crate::store::LockMode::Pin, &mut tx);
        s.lock_new.replace_text("4321");
        s.lock_confirm.replace_text("4321");
        s.change_app_lock(&mut tx);
        assert!(s.dialog_error.is_some());
        assert_eq!(s.lock_mode, Some(crate::store::LockMode::Password));

        s.lock_current.replace_text("password123");
        s.change_app_lock(&mut tx);
        assert_eq!(s.dialog, None);
        assert_eq!(s.lock_mode, Some(crate::store::LockMode::Pin));
        assert_eq!(store.lock_info().unwrap().mode, crate::store::LockMode::Pin);

        s.open_dialog(app::Dialog::AppLockDisable, &mut tx);
        s.lock_current.replace_text("password123");
        s.disable_app_lock(&mut tx);
        assert!(s.dialog_error.is_some());
        assert!(store.lock_enabled());

        s.lock_current.replace_text("4321");
        s.disable_app_lock(&mut tx);
        assert_eq!(s.dialog, None);
        assert_eq!(s.lock_mode, None);
        assert!(!store.lock_enabled());
        assert!(dir.join("vault.key").exists());
        store.clear_cached_keys();
        assert_eq!(store.load_vault().unwrap().accounts.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_lock_auto_locks_on_idle_background_and_hidden_window() {
        let (mut s, dir) = temp_state("app-lock-auto");
        let mut tx = rune::Tx::default();
        s.vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        s.save_vault().unwrap();
        let store = s.store.clone().unwrap();
        store
            .set_app_lock(crate::store::LockMode::Pin, "1234")
            .unwrap();
        s.lock_mode = Some(crate::store::LockMode::Pin);
        s.locked = false;
        s.last_active = true;
        let now = app::now_ms();
        s.lock_last_activity_ms = now;
        s.lock_last_input = rune::last_input();

        assert!(!s.check_auto_lock(now + app::APP_LOCK_IDLE_MS - 1));
        assert!(!s.locked);
        assert!(s.check_auto_lock(now + app::APP_LOCK_IDLE_MS));
        assert!(s.locked);
        assert!(s.vault.accounts.is_empty());

        s.lock_input.replace_text("1234");
        s.unlock_submit(&mut tx);
        assert!(!s.locked);
        s.last_active = true;
        assert!(s.apply_active(false, now + app::APP_LOCK_IDLE_MS + 10));
        assert!(s.locked);
        assert!(s.vault.accounts.is_empty());

        s.lock_input.replace_text("1234");
        s.unlock_submit(&mut tx);
        assert!(!s.locked);
        s.handle_window_visibility(false);
        assert!(s.locked);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn locked_state_renders_lock_screen_only() {
        let dir = std::env::temp_dir().join(format!(
            "tobira-app-lock-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::at(&dir);
        let mut vault = VaultData::default();
        vault
            .accounts
            .push(Account::new("a1", "Main", "JBSWY3DPEHPK3PXP"));
        store.save_vault(&vault).unwrap();
        store
            .set_app_lock(crate::store::LockMode::Pin, "1234")
            .unwrap();
        let state = app::State::with_store(Some(Store::at(&dir)));
        let mut rt = Runtime::new(state, view::view, (440.0, 780.0), Env::default());
        rt.frame(0.0);
        assert!(rt.find("lock-input").is_some());
        assert!(rt.find("lock-unlock").is_some());
        assert!(rt.find("fab-add").is_none());
        assert!(rt.find("open-settings").is_none());
        rt.update(|s, _| s.lock_input.replace_text("1234"));
        rt.frame(1.0 / 60.0);
        tap(&mut rt, "lock-unlock");
        assert!(!rt.state.locked);
        assert_eq!(rt.state.vault.accounts.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

}
