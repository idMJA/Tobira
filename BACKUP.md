# Tobira backup

Tobira can keep an encrypted copy of the vault in two places:

- **Google Drive (automatic)** — the hidden app-private `appDataFolder` of the Google account you connect. Fixed file name: `tobira-backup.tobira`. Tobira syncs after vault changes while open, and when the app becomes active/foregrounded (on Android, when the app returns to the foreground; on desktop, while the app is open, including in the tray). It never syncs from a background Android app.
- **Local file (manual)** — `Settings → Backup → Back up to local file` / `Restore from local file`. On Android this opens the system file picker (SAF) with the suggested name `tobira-backup.tobira`; on desktop the file is written to/read from the app data folder beside the vault. Keep the file name and don't delete it.

Both use the same password-encrypted format:

- Envelope: `TOBIRA-BACKUP1`, PBKDF2-HMAC-SHA256 (120,000 iterations) + AES-256-GCM.
- Payload: accounts, linked Riot sessions (SSO cookies only; device-bound access tokens, push tokens, FCM credentials and persistent message ids are never backed up) and app preferences.
- The derived key is cached locally wrapped by a device key (`vault.key` / `backup.wrap`). On Android those device keys are wrapped by non-exportable AES-GCM keys in Android Keystore. On desktop they are stored in the OS credential store (macOS Keychain, Windows Credential Manager, or Linux Secret Service); if that store is unavailable, they remain `0600` files beside the vault. Existing plaintext desktop keys are migrated automatically on first read when the credential store is available. When App lock is enabled, both device keys are removed from those stores and wrapped inside `lock.json` under a key derived from the user's PIN or password (PBKDF2-HMAC-SHA256); the derived key is not stored. `Forget saved password` removes the cached wrapped key; the cloud/local backup files remain.

## Google Drive setup

Google Drive uses the installed-application loopback OAuth flow with PKCE and the single `drive.appdata` scope. Release builds embed the desktop OAuth client supplied at build time through `TOBIRA_GOOGLE_OAUTH_JSON`, so users only need to connect their Google account from **Backup**. The project owner must have enabled the Drive API, configured the `drive.appdata` scope, and added their Google account under **Test users** while the OAuth consent screen is in Testing mode.

For a different build or your own Google Cloud project, provide an OAuth client JSON that overrides the embedded one:

1. Open [Google Cloud Console](https://console.cloud.google.com/) and create (or pick) a project.
2. Enable **Google Drive API** (`APIs & Services → Library → Google Drive API → Enable`).
3. Configure the **OAuth consent screen** (`Google Auth Platform → Branding`): app name `Tobira`, support email, developer email. Add only this scope:
   - `https://www.googleapis.com/auth/drive.appdata`
   While the app is in Testing mode, add your own Google account under **Test users**.
4. Create an OAuth client id: `Google Auth Platform → Clients → Create client → Desktop app` (installed application type). Download the JSON.
5. Provide the JSON to Tobira in one of these ways:
   - `TOBIRA_GOOGLE_OAUTH_JSON`: the JSON contents in an environment variable, or
   - `TOBIRA_GOOGLE_OAUTH`: path to the JSON file, or
   - place it as `google-oauth.json` in the Rune config directory for `moe.mja.tobira` (for example `~/.config/moe.mja.tobira/google-oauth.json` on Linux), or
   - set `TOBIRA_GOOGLE_OAUTH_JSON` when building to embed the client in the binary.

Tapping **Connect Google Drive** opens the consent URL in the system browser, waits on a short-lived `127.0.0.1` loopback listener, and exchanges the code for tokens. The connected account email is read with Drive `about.get` using the same scope. The saved tokens in `drive.auth` are encrypted with the vault device key; legacy plaintext `drive.auth` files are migrated automatically when read.

If no client is configured, Tobira shows "Google Drive isn't set up for this build yet". If authorization is denied or expires, reconnect from the Backup screen. Nothing is uploaded without a connected account and a backup password.

## Behavior notes

- Backup filename is fixed; there is no custom or date-based file name.
- On first setup after connecting Drive: set a backup password, then Tobira uploads immediately. If the Google account already has a backup encrypted with a different password, Tobira asks before replacing it; use **Restore from Drive** with the old password instead to recover it.
- Restore always asks for the backup password and shows a preview (account count, linked sessions, labels, time, local account count). When the device already has accounts, the user chooses **Merge** (keep local accounts and add backup accounts) or **Replace local data** (backup only).
- Duplicate entries for the same Riot account (same `puuid`, same TOTP seed, or same Riot ID when neither is linked) are collapsed into one entry on merge and restore. When the duplicates differ and a linked session is available, Tobira checks Riot Mobile (`verifyRiotMobile`) and keeps the seed that Riot accepts; if the check can't be completed (offline), it prefers the entry with a linked session, then the active flag, then the local entry. Automatic sync conflict merges use the same identity dedupe with offline preference.
- Restoring from a local file while Drive is connected marks the cloud copy for replacement on the next sync.
- `Forget saved password` leaves the account, Drive connection and backup files intact but pauses automatic sync until the password is entered again (or a new password is set, which replaces the cloud backup).
- Deleting the app or losing the device: connect Google Drive on the new device, choose **Restore from Drive**, and enter the backup password. Riot push devices are re-registered automatically when the app is active/foregrounded.
