# Tobira

A small authenticator for Riot Mobile, built as one shared [Rune](https://github.com/anomalyco/rune) app for desktop and Android. No server, no generic TOTP, no background service.

## What it does

- Fixed Riot Mobile TOTP: SHA-256, 6 digits, 30 seconds. Codes stay hidden until you tap them.
- Add accounts by:
  - **Android:** signing in on Riot's page inside an in-app WebView to enroll Riot Mobile automatically, or linking an existing account session; or pasting a Riot Mobile key / Tobira transfer code (`TOBIRA1-...`).
  - **Desktop:** signing in through a temporary browser window opened on Riot's account page, or pasting a Riot Mobile key / Tobira transfer code as a fallback. Tobira launches an installed Chromium-family browser (Chrome, Chromium, Brave, or Edge; override with `TOBIRA_BROWSER`) using an isolated temporary profile, waits for the Riot session cookies, then closes the browser and deletes the profile before linking the account.
- Approve Riot QR sign-ins from the dialog opened by a push request, and sign in with the QR shown on another device (**Sign in with Riot QR**). On Android, scan it with the camera; on desktop, paste the QR image or QR text from the clipboard, paste a copied image-file path, or choose a QR image file (PNG, JPG, WebP, GIF, or BMP).
- Foreground-only push approvals over FCM/MCS. Push starts while the app is active and stops when it is hidden or backgrounded; there is no background service or notification.
- Encrypted local vault. Optional Google Drive `appDataFolder` sync and password-encrypted local backup/restore; see [BACKUP.md](BACKUP.md).
- Localized into 18 languages (English, Indonesian, Spanish, Portuguese (Brazil), French, German, Russian, Turkish, Vietnamese, Polish, Italian, Filipino, Japanese, Chinese, Korean, Arabic, Thai, and Hindi), with right-to-left layout for Arabic, OLED black theme, and transfer codes for moving accounts between devices.
- Optional **App lock** (PIN or password, shared by desktop and Android) in `Settings → Security`: Tobira asks for it on launch, after 5 minutes without input, when the window is hidden/minimized, or when the Android app goes to the background. The vault and backup device keys are wrapped with a key derived from the PIN/password (PBKDF2-HMAC-SHA256) and the standalone key files/credential entries are removed while locked; the derived key itself is never stored. Forgetting the PIN/password means the vault can't be unlocked.
- Desktop shell: single running instance, tray icon (Show / Quit), and a **Launch at login** toggle in Settings.

## Previews

| Home | Add account | QR import | Approve QR |
| --- | --- | --- | --- |
| <img src="assets/previews/home.png" width="180" alt="Home screen with Riot Mobile codes"> | <img src="assets/previews/add-account.png" width="180" alt="Add account from a Riot Mobile key"> | <img src="assets/previews/scan-qr.png" width="180" alt="Import a Riot QR from the clipboard or an image file"> | <img src="assets/previews/qr-approval.png" width="180" alt="Approve a Riot QR sign-in"> |
| **Settings** | **Backup** | **App lock** | **Login request** |
| <img src="assets/previews/settings.png" width="180" alt="Settings and security options"> | <img src="assets/previews/backup.png" width="180" alt="Encrypted local backup"> | <img src="assets/previews/lock.png" width="180" alt="App lock PIN screen"> | <img src="assets/previews/push-approval.png" width="180" alt="Approve a Riot login request"> |

These are headless renders from the demo scenes in `src/scenes.rs`; run `cargo run --bin Tobira --offline -- --scene demo-home --snap home.png` to reproduce one.

## Platforms

- **Desktop** (Linux/macOS/Windows): Rune renders the native window; data lives under the platform app data directory for `moe.mja.tobira` (override with `TOBIRA_DATA_DIR`). The vault and backup device keys are kept in the OS credential store — macOS Keychain, Windows Credential Manager, or Linux Secret Service (GNOME Keyring/KWallet) — with the vault data and Drive OAuth tokens encrypted beside them. If no desktop credential store is available, the device keys fall back to `0600` files beside the vault. When App lock is enabled, the device keys live only wrapped inside `lock.json` instead. The local backup file is written beside the vault as `tobira-backup.tobira`. Closing the window keeps Tobira in the tray and locks it if App lock is on.
- **Android** (`moe.mja.tobira`, min SDK 26): the shared Rust app runs through Rune's Android runtime, with a small framework-only Kotlin host for the WebView login, Camera2 QR scanner, SAF backup/restore file picker, and clipboard/share providers. Data stays in the app's private data folder.
- Riot login cookies are kept only long enough to exchange the session. On Android, WebView cookies and storage are cleared after login; on desktop, the isolated temporary browser profile is deleted when the popup closes. The scanner decodes camera frames locally and never stores or uploads them.

## Build and run

Rune is pinned to a pre-release revision that requires Rust 1.99 or newer. The Rune CLI and toolchain may live outside `$HOME`; point `CARGO_HOME`, `RUSTUP_HOME`, and `PATH` at them as needed.

### Desktop

```sh
cargo run --bin Tobira --offline
cargo test --bin Tobira --offline
```

Headless snapshots and scenes work without opening a window, for example:

```sh
cargo run --bin Tobira --offline -- --scene demo-home --snap /tmp/tobira-home.png
```

Scenes include `demo-home`, `demo-home-id`, `demo-home-oled`, `demo-home-empty`, `demo-add`, `demo-settings`, `demo-accounts`, `demo-backup`, `demo-backup-drive`, `demo-link`, `demo-link-enroll`, `demo-scan`, `demo-lock`, `demo-qr-dialog`, `demo-push-dialog`, and the dialog variants in `src/scenes.rs`.

`rune dev` also works for live UI iteration (`src/view.rs` and `src/ui/**/*.rs` are patched in place).

### Android

You need the Android SDK, NDK, `adb`, and the Kotlin compiler on `PATH` / `ANDROID_HOME` / `ANDROID_NDK_HOME`. From the project root:

```sh
rune android build --release --abi arm64-v8a -o /tmp/tobira-apk
```

The APK is written to `/tmp/tobira-apk/Tobira-arm64-v8a.apk` and keeps the package name `moe.mja.tobira`, the `moe.mja.tobira.TobiraActivity` launcher activity, and the existing release signing setup. Kotlin sources live in `android/src/moe/mja/tobira/` and resources in `android/res/`.

### Desktop packages

```sh
rune bundle --format tar-gz,deb,appimage   # Linux
rune bundle --format app,app-zip,dmg       # macOS (requires macOS)
rune bundle --format win-zip,win-setup     # Windows
```

The Linux packages are a `.deb` for Ubuntu/Debian, an `.rpm` for Fedora/openSUSE, a `pkg.tar.zst` for Arch Linux, a `.tar.gz` for other distros, and an `.AppImage`; the Windows packages are a portable `.zip` and a `-setup.exe` installer. To build and sign locally with your own certificate/key, use `scripts/sign-linux.sh`, `scripts/sign-macos.sh`, or `scripts/sign-windows.ps1`; see [SIGNING.md](SIGNING.md) for Windows Authenticode, macOS codesign/notarization, and Linux GPG signing.

### Updates

Tobira does not check for or install updates by itself. New versions are published on [GitHub Releases](https://github.com/idMJA/Tobira/releases); download the asset for your platform and install it over the old version. User data lives in the platform app data folder (`%APPDATA%\moe.mja.tobira` on Windows, `~/.local/share/moe.mja.tobira` on Linux, `~/Library/Application Support/moe.mja.tobira` on macOS, and the app's private data folder on Android), not inside the program folder, so updates keep the vault, settings, and app lock.

- **Windows installer (`-setup.exe`):** close Tobira, run the new `-setup.exe`, and let it finish. It upgrades `%LOCALAPPDATA%\Programs\Tobira` in place and keeps your data; uninstalling first is not needed. Unsigned builds may show an Unknown publisher or SmartScreen warning.
- **Windows portable (`.zip`):** close Tobira, extract the new `.zip`, and replace the old program files with the new ones. Your data is kept in `%APPDATA%\moe.mja.tobira`.
- **Linux:** install the new `.deb` with `sudo apt install ./tobira_<version>_amd64.deb`, the `.rpm` with `sudo dnf install ./tobira-<version>-1.x86_64.rpm`, the Arch package with `sudo pacman -U ./tobira-<version>-1-x86_64.pkg.tar.zst`, or replace the old extracted folder/AppImage.
- **macOS:** replace the old `Tobira.app` with the new one.
- **Android:** install the new APK over the existing app (same signing key). Android updates it in place and keeps app data; do not uninstall first.

## Tests

```sh
cargo test --bin Tobira --offline
```

Covers TOTP/QR/transfer/vault/backup/sync/crypto/push/Drive/scan logic, desktop QR image decoding and clipboard/file import, UI and app flows through Rune's headless `Runtime`/`Tx`, Android login/scanner event handling, desktop browser login helpers/state (cookie and account-page detection, DevTools protocol client, login phases and replace dialog), settings row hover behavior, and desktop launch-at-login state. Set `TOBIRA_TEST_BROWSER=/path/to/chrome` to also run the headless browser/CDP smoke test.

## Rune pin

Both `rune` and `rune-core` are pinned to git revision `3a1c368dc7fddbf0cf7d3998d3397309da29fafa`. Update both together in `Cargo.toml`, refresh `Cargo.lock`, and re-run the tests and the Android build. `rune.toml` points the Android build at `lib_name = "tobira"`, `android/src`, and `android/res`.

## Compatibility

- Vault and backup formats are unchanged: vault `v1:` envelope, backup `TOBIRA-BACKUP1`, transfer codes `TOBIRA1-...`, backup file name `tobira-backup.tobira`.
- Package `moe.mja.tobira`; release signing uses the same key as the Android app.
- On Android, the legacy Kotlin vault (`filesDir/vault.bin`), preferences (`tobira_prefs`), and saved backup key (`tobira_backup`) are migrated automatically on first launch using the existing Keystore aliases. Legacy Drive OAuth tokens (`drive.token`) and desktop config files (`google-oauth.json` in `~/.config/tobira`) are not migrated automatically.
- On desktop, plaintext `vault.key` / `backup.wrap` files from earlier builds are migrated automatically into the OS credential store on first read when one is available; otherwise they keep the previous `0600` file behavior. Android data uses platform-specific wrapped-key formats and is not interchangeable with a desktop data directory.
- App lock is stored as `lock.json` (version 1, PBKDF2-HMAC-SHA256 + AES-256-GCM wrapping the device keys); enabling it removes `vault.key` / `backup.wrap` (and their desktop credential entries) and disabling it restores them.

## License

AGPL-3.0. See [LICENSE](LICENSE). Made by [iaMJ](https://mja.moe). Not affiliated with Riot Games.
