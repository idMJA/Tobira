# Tobira

A small Android authenticator for Riot Mobile. Pure Android app (Kotlin + Compose), no server, no desktop app, no generic TOTP.

## What it does

- Fixed Riot Mobile TOTP: SHA-256, 6 digits, 30 seconds. Add accounts by signing in through Riot's WebView login (auto Riot Mobile enrollment) or by pasting a Riot Mobile key / Tobira transfer code (`TOBIRA1-...`).
- Approve Riot QR sign-ins, plus foreground-only push approvals. No background service or notifications.
- Encrypted local vault. Optional auto sync to Google Drive's hidden AppDataFolder and manual backup/restore to a local file. Backups are password-encrypted (PBKDF2-SHA256 + AES-256-GCM); see [BACKUP.md](BACKUP.md) for setup.
- Localizations, OLED black theme, TOTP codes hidden until tapped.

## Build

Open in Android Studio or run:

```sh
./gradlew :app:assembleDebug
```

The debug APK is written to `app/build/outputs/apk/debug/`.

## Notes

- Not affiliated with Riot Games.
- For release builds, register the signing SHA-1 as an Android OAuth client so Google Drive backup works (see [BACKUP.md](BACKUP.md)).

## License

AGPL-3.0. See [LICENSE](LICENSE). Made by [iaMJ](https://mja.moe).
