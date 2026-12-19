# Tobira backup

Tobira can keep an encrypted copy of the vault in two places:

- **Google Drive (automatic)** — the hidden app-private `appDataFolder` of the Google account you connect. Fixed file name: `tobira-backup.tobira`. Tobira checks and syncs it every time the app comes to the foreground (never in the background), and after local vault changes while open.
- **Local file (manual)** — `Settings → Backup → Back up to local file` / `Restore from local file` through Android's system file picker (SAF). The suggested file name is fixed to `tobira-backup.tobira`; keep it and don't delete it.

Both use the same password-encrypted format:

- Envelope: `TOBIRA-BACKUP1`, PBKDF2-HMAC-SHA256 (120,000 iterations) + AES-256-GCM.
- Payload: accounts, linked Riot sessions (SSO cookies only; device-bound access tokens, push tokens, FCM credentials and persistent message ids are never backed up) and app preferences.
- The derived key is cached locally, wrapped by a non-exportable Android Keystore key, so automatic sync does not ask for the password every time. `Forget saved password` removes the cached key; the cloud/local backup files remain.

## Google Drive setup (required once)

The Drive integration uses Google Identity Services' `AuthorizationClient`. No client id is stored in the APK; Google identifies the app by its package name and signing certificate SHA-1. You must register the Android OAuth client in a Google Cloud project:

1. Open [Google Cloud Console](https://console.cloud.google.com/) and create (or pick) a project.
2. Enable **Google Drive API** (`APIs & Services → Library → Google Drive API → Enable`).
3. Configure the **OAuth consent screen** (`Google Auth Platform → Branding`): app name `Moduris`, support email, developer email. Add only this scope:
   - `https://www.googleapis.com/auth/drive.appdata`
   Tobira requests only this single non-sign-in scope, so Google shows a plain approve screen instead of the granular "Select what ... can access" checkbox screen (which users often leave unticked). The connected account email is read via Drive `about.get` with the same scope. While the app is in Testing mode, add your own Google account under **Test users**.
4. Create an **Android** OAuth client id (`Google Auth Platform → Clients → Create client → Android`):
   - Package name: `moe.mja.tobira`
   - SHA-1: the signing certificate used to build the APK.
5. To get the SHA-1:
   - Debug: `keytool -list -v -keystore ~/.android/debug.keystore -alias androiddebugkey -storepass android -keypass android | grep SHA1`
   - Release: run the same command against your release keystore (add the SHA-1 of Google Play App Signing as well if distributed through Play).
6. Rebuild the APK. No code change is needed for the client id itself.

If the Android client or Drive API is missing, tapping **Connect Google Drive** returns an error such as `UNREGISTERED_ON_API_CONSOLE` (Google Play services status `[8]`; also seen as `DEVELOPER_ERROR` / status 10) and Tobira shows "Google Drive isn't set up for this build yet". Nothing is uploaded.

Current debug signing certificate (for local installs):

- Package name: `moe.mja.tobira`
- Debug SHA-1: `11:A8:97:00:B0:AB:8A:02:EE:60:B3:FD:1D:21:5E:33:61:F1:2A:D2`

Add this SHA-1 as an Android OAuth client in the same Google Cloud project. After changing the consent screen or OAuth client, it can take a few minutes for Google to propagate the change. Release builds signed with a different key need that key's SHA-1 registered too.

## Behavior notes

- Backup filename is fixed; there is no custom or date-based file name.
- On first setup after connecting Drive: set a backup password, then Tobira uploads immediately. If the Google account already has a backup encrypted with a different password, Tobira asks before replacing it; use **Restore from Drive** with the old password instead to recover it.
- Restore always asks for the backup password and shows a preview (account count, linked sessions, labels, time, local account count). When the device already has accounts, the user chooses **Merge** (keep local accounts and add backup accounts) or **Replace local data** (backup only).
- Duplicate entries for the same Riot account (same `puuid`, same TOTP seed, or same Riot ID when neither is linked) are collapsed into one entry on merge and restore. When the duplicates differ and a linked session is available, Tobira checks Riot Mobile (`verifyRiotMobile`) and keeps the seed that Riot accepts; if the check can't be completed (offline), it prefers the entry with a linked session, then the active flag, then the local entry. Automatic sync conflict merges use the same identity dedupe with offline preference.
- Restoring from a local file while Drive is connected marks the cloud copy for replacement on the next sync.
- `Forget saved password` leaves the account, Drive connection and backup files intact but pauses automatic sync until the password is entered again (or a new password is set, which replaces the cloud backup).
- Deleting the app or losing the phone: connect Google Drive on the new phone, choose **Restore from Drive**, and enter the backup password. Riot push devices are re-registered automatically when the app is foregrounded.
