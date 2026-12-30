//! Bundled fonts and deterministic demo scenes shared by desktop and Android builds.

use crate::app;

pub const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/geist_regular.ttf"),
    include_bytes!("../assets/fonts/geist_medium.ttf"),
    include_bytes!("../assets/fonts/geist_semibold.ttf"),
    include_bytes!("../assets/fonts/jetbrains_mono_regular.ttf"),
    include_bytes!("../assets/fonts/jetbrains_mono_medium.ttf"),
    include_bytes!("../assets/fonts/jetbrains_mono_semibold.ttf"),
];

pub fn scene_demo_vault(s: &mut app::State) {
    use crate::core::vault::{Account, RiotSession, VaultData};
    use crate::i18n::AppLang;

    s.vault = VaultData::default();
    s.vault.accounts.push(Account {
        id: "demo-main".into(),
        label: "Main account".into(),
        secret: "JBSWY3DPEHPK3PXP".into(),
        puuid: Some("00000000-0000-0000-0000-000000000001".into()),
        riot_id: Some("Main#EUW".into()),
        riot_mobile_active: true,
    });
    s.vault.accounts.push(Account {
        id: "demo-alt".into(),
        label: "Smurf".into(),
        secret: "KRSXG5CTMVRXEZLU".into(),
        puuid: None,
        riot_id: Some("Smurf#NA".into()),
        riot_mobile_active: false,
    });
    let mut session = RiotSession::new("demo-alt", Default::default());
    session.riot_id = Some("Smurf#NA".into());
    session.puuid = Some("00000000-0000-0000-0000-000000000002".into());
    s.vault.sessions.insert("demo-alt".into(), session);
    s.prefs.lang = AppLang::EnUs.code().into();
    s.revealed.insert("demo-main".into());
}

pub fn scenes() -> &'static [(&'static str, fn(&mut app::State))] {
    &[
        ("demo-home", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Home;
        }),
        ("demo-home-id", |s| {
            scene_demo_vault(s);
            s.prefs.lang = "id_ID".into();
            s.route = app::Route::Home;
        }),
        ("demo-home-oled", |s| {
            scene_demo_vault(s);
            s.prefs.oled_black = true;
            s.route = app::Route::Home;
        }),
        ("demo-home-empty", |s| {
            s.vault = Default::default();
            s.prefs.lang = "en_US".into();
            s.route = app::Route::Home;
        }),
        ("demo-add", |s| {
            s.route = app::Route::AddAccount;
            s.add_secret.replace_text("JBSWY3DPEHPK3PXP");
        }),
        ("demo-settings", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Settings;
        }),
        ("demo-accounts", |s| {
            scene_demo_vault(s);
            s.route = app::Route::SettingsAccounts;
        }),
        ("demo-backup", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Backup;
        }),
        ("demo-backup-drive", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Backup;
            if let Some(st) = s.store.clone() {
                let _ = st.create_backup_password(&mut s.backup_meta, "demo-password", false);
                s.backup_meta.drive_connected = true;
                s.backup_meta.drive_email = Some("player@example.com".into());
                s.backup_meta.last_sync_at = 1_790_000_000_000;
                s.backup_meta.last_hash = Some("abc".into());
            }
        }),
        ("demo-backup-drive-error", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Backup;
            if let Some(st) = s.store.clone() {
                let _ = st.create_backup_password(&mut s.backup_meta, "demo-password", false);
                s.backup_meta.drive_connected = true;
                s.backup_meta.drive_email = Some("player@example.com".into());
                s.backup_meta.last_sync_at = 1_790_000_000_000;
                s.drive_error = Some(crate::core::sync::BackupErrorKind::PasswordMismatch);
                s.can_replace_cloud = true;
            }
        }),
        ("demo-link", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Link {
                account_id: "demo-alt".into(),
            };
        }),
        ("demo-link-enroll", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Enroll;
        }),
        ("demo-scan", |s| {
            scene_demo_vault(s);
            s.route = app::Route::ScanSignIn;
        }),
        ("demo-lock", |s| {
            scene_demo_vault(s);
            s.locked = true;
            s.lock_mode = Some(crate::store::LockMode::Pin);
        }),
        ("demo-add-sheet", |s| {
            scene_demo_vault(s);
            s.dialog = Some(app::Dialog::AddSheet);
        }),
        ("demo-language", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Settings;
            s.dialog = Some(app::Dialog::Language);
        }),
        ("demo-delete", |s| {
            scene_demo_vault(s);
            s.route = app::Route::SettingsAccounts;
            s.dialog = Some(app::Dialog::DeleteAccount {
                id: "demo-main".into(),
            });
        }),
        ("demo-transfer", |s| {
            scene_demo_vault(s);
            s.route = app::Route::SettingsAccounts;
            s.dialog = Some(app::Dialog::Transfer {
                id: "demo-alt".into(),
            });
        }),
        ("demo-unlink", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Settings;
            s.dialog = Some(app::Dialog::UnlinkAll);
        }),
        ("demo-backup-create", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Backup;
            s.dialog = Some(app::Dialog::BackupCreate {
                replace_cloud: false,
            });
        }),
        ("demo-backup-change", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Backup;
            s.dialog = Some(app::Dialog::BackupChange);
        }),
        ("demo-qr-dialog", |s| {
            use crate::core::riot::QrSessionInfo;
            scene_demo_vault(s);
            let mut session = crate::core::vault::RiotSession::new("demo-main", Default::default());
            session.puuid = Some("00000000-0000-0000-0000-000000000001".into());
            s.vault.sessions.insert("demo-main".into(), session);
            s.qr_request = Some(app::QrRequest {
                suuid: "6f8d0e0e-2b40-4d3c-9a5e-7c1f0a2b3c4d".into(),
                cluster: "eu".into(),
            });
            s.qr_selected = Some("demo-main".into());
            s.qr_info = Some(QrSessionInfo {
                lat: Some(52.3676),
                lon: Some(4.9041),
                timestamp_ms: Some(1_790_000_000_000),
            });
            s.dialog = Some(app::Dialog::QrSignIn);
        }),
        ("demo-qr-dialog-loading", |s| {
            scene_demo_vault(s);
            let mut session = crate::core::vault::RiotSession::new("demo-main", Default::default());
            session.puuid = Some("00000000-0000-0000-0000-000000000001".into());
            s.vault.sessions.insert("demo-main".into(), session);
            s.qr_request = Some(app::QrRequest {
                suuid: "6f8d0e0e-2b40-4d3c-9a5e-7c1f0a2b3c4d".into(),
                cluster: "eu".into(),
            });
            s.qr_selected = Some("demo-main".into());
            s.qr_info_loading = true;
            s.dialog = Some(app::Dialog::QrSignIn);
        }),
        ("demo-push-dialog", |s| {
            use std::collections::BTreeMap;
            scene_demo_vault(s);
            let mut data = BTreeMap::new();
            data.insert(
                "puuid".into(),
                "00000000-0000-0000-0000-000000000002".into(),
            );
            data.insert("suuid".into(), "6f8d0e0e-2b40-4d3c-9a5e-7c1f0a2b3c4d".into());
            data.insert("cluster".into(), "eu".into());
            data.insert("attempted_at".into(), "1790000000000".into());
            data.insert("geolocation_latitude".into(), "-6.2088".into());
            data.insert("geolocation_longitude".into(), "106.8456".into());
            data.insert("riot_id_game_name".into(), "Smurf".into());
            data.insert("riot_id_tag_line".into(), "NA".into());
            s.pending_push = Some(data);
            s.dialog = Some(app::Dialog::PushApproval);
        }),
        ("demo-push-missing", |s| {
            use std::collections::BTreeMap;
            scene_demo_vault(s);
            let mut data = BTreeMap::new();
            data.insert("puuid".into(), "unknown-puuid".into());
            data.insert("suuid".into(), "6f8d0e0e-2b40-4d3c-9a5e-7c1f0a2b3c4d".into());
            data.insert("cluster".into(), "eu".into());
            data.insert("attempted_at".into(), "1790000000000".into());
            s.pending_push = Some(data);
            s.dialog = Some(app::Dialog::PushApproval);
        }),
        ("demo-restore-preview", |s| {
            scene_demo_vault(s);
            s.route = app::Route::Backup;
            s.dialog = Some(app::Dialog::RestorePreview);
            s.restore_summary = Some(crate::core::backup::RestoreSummary {
                backup_accounts: 2,
                backup_linked: 1,
                local_accounts: 2,
                new_accounts: 1,
                duplicates: 1,
                labels: vec!["Main account".into(), "Smurf".into()],
                created_at: 1_790_000_000_000,
            });
        }),
    ]
}

