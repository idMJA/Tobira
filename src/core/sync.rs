//! Backup sync state machine shared by desktop and Android.
//!
//! The rules mirror the Kotlin `BackupManager.performSync`: upload-only when the remote file has
//! not moved, push when local data changed, pull when only the remote moved, and union-merge
//! (then upload) when both sides changed. Everything except network IO is pure so it can be
//! exercised offline with an in-memory Drive backend.

use crate::core::backup::{self, BackupContent};
use crate::core::drive::{DriveBackend, DriveError, DriveFile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupErrorKind {
    Auth,
    Network,
    PasswordMismatch,
    Corrupt,
    NoKey,
    NoBackup,
    Io,
    Unknown,
}

impl BackupErrorKind {
    pub fn from_drive(err: &DriveError) -> Self {
        match err {
            DriveError::Unauthorized => BackupErrorKind::Auth,
            DriveError::NotFound => BackupErrorKind::NoBackup,
            DriveError::Network(_) => BackupErrorKind::Network,
            DriveError::Cancelled => BackupErrorKind::Auth,
            DriveError::Http { .. } | DriveError::Config(_) => BackupErrorKind::Unknown,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncMarkers {
    pub last_hash: String,
    pub last_remote_mod: String,
    pub needs_upload: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct SyncKey<'a> {
    pub raw: &'a [u8],
    pub salt: &'a [u8],
    pub iterations: u32,
}

#[derive(Clone, Debug)]
pub struct SyncOutcome {
    /// The local vault must be replaced with `content` (pull or merge).
    pub pulled: bool,
    pub uploaded: bool,
    pub content: Option<BackupContent>,
    pub file: DriveFile,
    /// Hash to persist as `last_hash` after applying `content` (if any).
    pub hash: String,
    pub clear_needs_upload: bool,
}

pub fn seal_content(content: &BackupContent, key: &SyncKey<'_>, now_ms: i64) -> String {
    let plain = backup::encode(content, now_ms);
    backup::seal_with_key(plain.as_bytes(), key.raw, key.salt, key.iterations)
}

pub fn perform_sync(
    backend: &dyn DriveBackend,
    token: &str,
    key: &SyncKey<'_>,
    local: &BackupContent,
    markers: &SyncMarkers,
    now_ms: i64,
) -> Result<SyncOutcome, BackupErrorKind> {
    let map = BackupErrorKind::from_drive;
    let local_hash = backup::content_hash(local);
    let remote = backend.find_backup(token).map_err(|e| map(&e))?;
    let last_hash = markers.last_hash.as_str();
    let last_mod = markers.last_remote_mod.as_str();
    let remote_mod = |file: &DriveFile| file.modified_time.clone().unwrap_or_default();

    let upload = |file_id: Option<&str>, content: &BackupContent| -> Result<DriveFile, BackupErrorKind> {
        let sealed = seal_content(content, key, now_ms);
        backend.upload(token, file_id, &sealed).map_err(|e| map(&e))
    };
    let unchanged = |file: DriveFile, hash: String, clear: bool, pulled: bool, uploaded: bool| SyncOutcome {
        pulled,
        uploaded,
        content: None,
        file,
        hash,
        clear_needs_upload: clear,
    };

    // Both sides are where the last sync left them.
    if !markers.needs_upload
        && let Some(remote) = &remote
        && !last_mod.is_empty()
        && remote_mod(remote) == last_mod
        && local_hash == last_hash
    {
        return Ok(unchanged(remote.clone(), local_hash, false, false, false));
    }

    // Only local data changed and the remote file was not touched since the last sync.
    if !markers.needs_upload
        && let Some(remote) = &remote
        && !last_mod.is_empty()
        && remote_mod(remote) == last_mod
        && !last_hash.is_empty()
        && local_hash != last_hash
    {
        let uploaded = upload(Some(&remote.id), local)?;
        return Ok(unchanged(uploaded, local_hash, false, false, true));
    }

    // Password changed or the user chose to replace the cloud backup.
    if markers.needs_upload {
        let uploaded = upload(remote.as_ref().map(|r| r.id.as_str()), local)?;
        return Ok(unchanged(uploaded, local_hash, true, false, true));
    }

    let Some(remote) = remote else {
        let uploaded = upload(None, local)?;
        return Ok(unchanged(uploaded, local_hash, false, false, true));
    };

    let remote_text = backend
        .download(token, &remote.id)
        .map_err(|e| map(&e))?;
    let remote_plain = backup::open_with_saved_key(&remote_text, key.raw, key.salt)
        .ok_or(BackupErrorKind::PasswordMismatch)?;
    let remote_text = String::from_utf8(remote_plain).map_err(|_| BackupErrorKind::Corrupt)?;
    let decoded = backup::decode(&remote_text).ok_or(BackupErrorKind::Corrupt)?;
    let remote_content = decoded.content;
    let remote_hash = backup::content_hash(&remote_content);

    if remote_hash == local_hash {
        return Ok(unchanged(remote, local_hash, false, false, false));
    }
    // Only the remote changed since the last sync.
    if !last_hash.is_empty() && remote_hash == last_hash {
        let uploaded = upload(Some(&remote.id), local)?;
        return Ok(unchanged(uploaded, local_hash, false, false, true));
    }
    // Only the local data changed (remote moved to our last synced content).
    if !last_hash.is_empty() && local_hash == last_hash {
        return Ok(SyncOutcome {
            pulled: true,
            uploaded: false,
            content: Some(remote_content),
            file: remote,
            hash: remote_hash,
            clear_needs_upload: false,
        });
    }
    // Fresh device: adopt the cloud backup instead of merging into an empty vault.
    if local.vault.accounts.is_empty() && !remote_content.vault.accounts.is_empty() {
        return Ok(SyncOutcome {
            pulled: true,
            uploaded: false,
            content: Some(remote_content),
            file: remote,
            hash: remote_hash,
            clear_needs_upload: false,
        });
    }
    // Both sides changed: union by identity, keep local preferences, push the merged result.
    let merged = backup::merge(local, &remote_content);
    let merged_hash = backup::content_hash(&merged);
    let uploaded = upload(Some(&remote.id), &merged)?;
    Ok(SyncOutcome {
        pulled: true,
        uploaded: true,
        content: Some(merged),
        file: uploaded,
        hash: merged_hash,
        clear_needs_upload: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::backup::{BackupContent, BackupPrefs};
    use crate::core::drive::testing::MemoryDrive;
    use crate::core::vault::{Account, VaultData};

    fn content(labels: &[&str], oled: bool) -> BackupContent {
        let mut vault = VaultData::default();
        for label in labels {
            let secret: String = label
                .bytes()
                .cycle()
                .take(16)
                .map(|b| (b'A' + (b % 26)) as char)
                .collect();
            vault
                .accounts
                .push(Account::new(format!("id-{label}"), *label, secret));
        }
        BackupContent {
            vault,
            prefs: BackupPrefs {
                lang: Some("en_US".into()),
                oled_black: Some(oled),
            },
        }
    }

    struct Key([u8; 32], [u8; 16]);
    impl Key {
        fn new() -> Self {
            Key([7u8; 32], [9u8; 16])
        }
        fn view(&self) -> SyncKey<'_> {
            SyncKey {
                raw: &self.0,
                salt: &self.1,
                iterations: 120_000,
            }
        }
        fn seal(&self, content: &BackupContent, now: i64) -> String {
            seal_content(content, &self.view(), now)
        }
    }

    fn markers(last_hash: &str, last_mod: &str, needs_upload: bool) -> SyncMarkers {
        SyncMarkers {
            last_hash: last_hash.into(),
            last_remote_mod: last_mod.into(),
            needs_upload,
        }
    }

    #[test]
    fn first_sync_uploads_local_and_records_hash() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        let local = content(&["Main"], false);
        let out = perform_sync(
            &drive,
            "token",
            &key.view(),
            &local,
            &markers("", "", false),
            1000,
        )
        .unwrap();
        assert!(out.uploaded && !out.pulled);
        assert!(out.content.is_none());
        assert_eq!(out.hash, backup::content_hash(&local));
        assert!(out.file.id.starts_with("file-"));
        let (file, text) = drive.stored().unwrap();
        assert_eq!(file.id, out.file.id);
        assert!(text.contains("TOBIRA-BACKUP1"));
        let plain = backup::open_with_saved_key(&text, &key.0, &key.1).unwrap();
        let decoded = backup::decode(&String::from_utf8(plain).unwrap()).unwrap();
        assert_eq!(decoded.content, local);
    }

    #[test]
    fn unchanged_sync_does_not_upload_or_download() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        let local = content(&["Main"], false);
        let first = perform_sync(&drive, "t", &key.view(), &local, &markers("", "", false), 1000).unwrap();
        let mod_time = first.file.modified_time.clone().unwrap();
        let second = perform_sync(
            &drive,
            "t",
            &key.view(),
            &local,
            &markers(&first.hash, &mod_time, false),
            2000,
        )
        .unwrap();
        assert!(!second.uploaded && !second.pulled);
        assert!(second.content.is_none());
        assert_eq!(second.file.id, first.file.id);
        assert_eq!(drive.stored().unwrap().0.modified_time.as_deref(), Some(mod_time.as_str()));
    }

    #[test]
    fn local_change_uploads_when_remote_untouched() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        let local = content(&["Main"], false);
        let first = perform_sync(&drive, "t", &key.view(), &local, &markers("", "", false), 1000).unwrap();
        let mod_time = first.file.modified_time.clone().unwrap();
        let changed = content(&["Main", "Alt"], true);
        let out = perform_sync(
            &drive,
            "t",
            &key.view(),
            &changed,
            &markers(&first.hash, &mod_time, false),
            2000,
        )
        .unwrap();
        assert!(out.uploaded && !out.pulled);
        assert!(out.content.is_none());
        assert_ne!(out.file.modified_time.as_deref(), Some(mod_time.as_str()));
        assert_eq!(out.hash, backup::content_hash(&changed));
        let (_, text) = drive.stored().unwrap();
        let plain = backup::open_with_saved_key(&text, &key.0, &key.1).unwrap();
        let decoded = backup::decode(&String::from_utf8(plain).unwrap()).unwrap();
        assert_eq!(decoded.content, changed);
    }

    #[test]
    fn remote_change_pulls_and_applies() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        let local = content(&["Main"], false);
        let first = perform_sync(&drive, "t", &key.view(), &local, &markers("", "", false), 1000).unwrap();
        let mod_time = first.file.modified_time.clone().unwrap();
        let remote = content(&["Main", "Remote"], true);
        let remote_sealed = key.seal(&remote, 1500);
        let touched = drive.touch_remote(&remote_sealed).unwrap();
        let out = perform_sync(
            &drive,
            "t",
            &key.view(),
            &local,
            &markers(&first.hash, &mod_time, false),
            2000,
        )
        .unwrap();
        assert!(out.pulled && !out.uploaded);
        assert_eq!(out.file.id, touched.id);
        assert_eq!(out.hash, backup::content_hash(&remote));
        assert_eq!(out.content.unwrap(), remote);
    }

    #[test]
    fn fresh_device_adopts_remote_instead_of_merging() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        let remote = content(&["A", "B"], true);
        let seeded = drive.seed_backup(&key.seal(&remote, 1000));
        let local = content(&[], false);
        let out = perform_sync(
            &drive,
            "t",
            &key.view(),
            &local,
            &markers("", "", false),
            2000,
        )
        .unwrap();
        assert!(out.pulled && !out.uploaded);
        assert_eq!(out.file.id, seeded.id);
        assert_eq!(out.content.unwrap(), remote);
    }

    #[test]
    fn divergent_changes_merge_and_upload_with_local_prefs() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        let remote_base = content(&["Shared"], false);
        let seeded = drive.seed_backup(&key.seal(&remote_base, 1000));
        let base_hash = backup::content_hash(&remote_base);
        // Remote gained an account.
        let remote = content(&["Shared", "Remote"], true);
        let touched = drive.touch_remote(&key.seal(&remote, 1500)).unwrap();
        // Local still has the old base in history plus its own new account and prefs.
        let local = content(&["Shared", "Local"], false);
        let out = perform_sync(
            &drive,
            "t",
            &key.view(),
            &local,
            &markers(&base_hash, seeded.modified_time.as_deref().unwrap(), false),
            2000,
        )
        .unwrap();
        assert!(out.pulled && out.uploaded);
        let merged = out.content.clone().unwrap();
        let labels: Vec<_> = merged.vault.accounts.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, vec!["Shared", "Local", "Remote"]);
        assert_eq!(merged.prefs.oled_black, Some(false));
        assert_eq!(out.hash, backup::content_hash(&merged));
        assert_eq!(out.file.id, touched.id);
        let (_, uploaded) = drive.stored().unwrap();
        let plain = backup::open_with_saved_key(&uploaded, &key.0, &key.1).unwrap();
        let decoded = backup::decode(&String::from_utf8(plain).unwrap()).unwrap();
        assert_eq!(decoded.content, merged);
    }

    #[test]
    fn password_change_uploads_without_downloading() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        let local = content(&["Main"], false);
        // Remote content is undecryptable with the new key; needs_upload must overwrite it.
        let remote = drive.seed_backup("not even an envelope");
        let out = perform_sync(
            &drive,
            "t",
            &key.view(),
            &local,
            &markers("", remote.modified_time.as_deref().unwrap(), true),
            2000,
        )
        .unwrap();
        assert!(out.uploaded && !out.pulled);
        assert!(out.clear_needs_upload);
        assert_eq!(out.file.id, remote.id);
    }

    #[test]
    fn wrong_password_on_remote_reports_mismatch() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        let other = Key([1u8; 32], [2u8; 16]);
        drive.seed_backup(&other.seal(&content(&["Other"], false), 1000));
        let local = content(&["Main"], false);
        let err = perform_sync(
            &drive,
            "t",
            &key.view(),
            &local,
            &markers("", "", false),
            2000,
        )
        .unwrap_err();
        assert_eq!(err, BackupErrorKind::PasswordMismatch);
    }

    #[test]
    fn corrupt_remote_payload_reports_corrupt() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        drive.seed_backup(&key.seal(&content(&["Other"], false), 1000));
        // Re-upload an envelope holding a valid payload but a broken plaintext.
        let sealed = backup::seal_with_key(b"not json", &key.0, &key.1, 120_000);
        let lock_id = drive.stored().unwrap().0.id;
        drive.upload("t", Some(&lock_id), &sealed).unwrap();
        let err = perform_sync(
            &drive,
            "t",
            &key.view(),
            &content(&["Main"], false),
            &markers("", "", false),
            2000,
        )
        .unwrap_err();
        assert_eq!(err, BackupErrorKind::Corrupt);
    }

    #[test]
    fn drive_errors_map_to_error_kinds() {
        let drive = MemoryDrive::new();
        let key = Key::new();
        *drive.fail_find.lock().unwrap() = Some(DriveError::Unauthorized);
        let err = perform_sync(&drive, "t", &key.view(), &content(&["Main"], false), &markers("", "", false), 1)
            .unwrap_err();
        assert_eq!(err, BackupErrorKind::Auth);
        *drive.fail_find.lock().unwrap() = Some(DriveError::Network("down".into()));
        let err = perform_sync(&drive, "t", &key.view(), &content(&["Main"], false), &markers("", "", false), 1)
            .unwrap_err();
        assert_eq!(err, BackupErrorKind::Network);
    }
}
