# Signing releases

Each desktop platform has a script that builds the packages, signs them with your own certificate/key, verifies the signatures, and writes `SHA256SUMS`. Keys stay on your machine and are never stored in the repository.

| Platform | Command | Needs |
| --- | --- | --- |
| Linux | `./scripts/sign-linux.sh` | GPG secret key |
| macOS | `./scripts/sign-macos.sh --identity "Developer ID Application: ..." --notarize --notary-profile tobira-notary` | Apple Developer ID certificate |
| Windows | `.\scripts\sign-windows.ps1 -PfxPath C:\keys\tobira-authenticode.pfx` | Trusted code-signing certificate (PFX or installed thumbprint) |

Outputs go to `dist/linux`, `dist/macos`, and `dist\windows` by default. Run with `--help` (or `Get-Help .\scripts\sign-windows.ps1`) for all options, including `--version`, `--out-dir`, and `--debug`.

## Linux (GPG)

Create a signing key if you do not have one, or import an existing private key with `gpg --import`:

```sh
gpg --full-generate-key
gpg --list-secret-keys --keyid-format LONG
```

Then build and sign:

```sh
./scripts/sign-linux.sh --key <KEY_ID>
```

If you have only one GPG secret key, omit `--key`. For a passphrase-protected key, gpg-agent prompts normally; for non-interactive use pass `--passphrase-file FILE` or set `TOBIRA_GPG_PASSPHRASE`.

The script creates `Tobira-linux-*.tar.gz`, `tobira_*_amd64.deb`, `Tobira-linux-*.AppImage`, plus `SHA256SUMS`, `SHA256SUMS.asc`, `*.AppImage.asc`, and the public key `Tobira-signing-key.asc`.

Verify a download:

```sh
gpg --import Tobira-signing-key.asc
gpg --verify SHA256SUMS.asc SHA256SUMS
sha256sum -c SHA256SUMS
gpg --verify Tobira-linux-x86_64.AppImage.asc Tobira-linux-x86_64.AppImage
```

A standalone `.deb` is not signed internally like an APT repository; the detached signature on `SHA256SUMS` covers all packages.

## macOS (codesign + notarization)

Ad-hoc signing works immediately on this Mac, but Gatekeeper blocks ad-hoc builds copied to other Macs:

```sh
./scripts/sign-macos.sh --adhoc
```

For distribution, use an Apple Developer ID Application certificate. Put it in your login keychain (or pass a `.p12` with `--p12`), then list identities:

```sh
security find-identity -v -p codesigning
```

Store a `notarytool` keychain profile once (use an app-specific password from your Apple ID account page):

```sh
xcrun notarytool store-credentials tobira-notary \
  --apple-id "you@example.com" \
  --team-id "TEAMID" \
  --password "app-specific-password"
```

Build, sign, notarize, and staple:

```sh
./scripts/sign-macos.sh \
  --identity "Developer ID Application: Your Name (TEAMID)" \
  --notarize --notary-profile tobira-notary
```

Or let the script import a `.p12` into a temporary keychain (it is deleted on exit) and detect its identity:

```sh
./scripts/sign-macos.sh \
  --p12 ~/Downloads/tobira-developer-id.p12 \
  --notarize --notary-profile tobira-notary
```

The P12 password is prompted securely; `TOBIRA_P12_PASSWORD` and `--p12-password-file FILE` are also supported. Instead of a keychain profile, you can set `APPLE_NOTARY_KEY`, `APPLE_NOTARY_KEY_ID`, and `APPLE_NOTARY_ISSUER_ID` for an App Store Connect API key.

The script writes `Tobira.app`, `Tobira-macos-*.app.zip`, `Tobira-macos-*.dmg`, and `SHA256SUMS`, and verifies the signature/stapled ticket. Manual checks:

```sh
codesign --verify --deep --strict --verbose=2 dist/macos/Tobira.app
xcrun stapler validate dist/macos/Tobira-macos-*.dmg
shasum -a 256 -c dist/macos/SHA256SUMS
```

## Windows (Authenticode)

Windows needs a code-signing certificate from a trusted CA (DigiCert, Sectigo, GlobalSign, SSL.com, etc.) to show a real publisher and avoid SmartScreen warnings. A self-signed certificate is only useful for local testing; other PCs still show an unknown publisher warning.

Use either an exported PFX or a certificate installed in `Cert:\CurrentUser\My`.

```powershell
# Installed certificate:
Get-ChildItem Cert:\CurrentUser\My | Format-Table Thumbprint, Subject
.\scripts\sign-windows.ps1 -Thumbprint <SHA1_THUMBPRINT>

# PFX (prompts for the password securely):
.\scripts\sign-windows.ps1 -PfxPath C:\keys\tobira-authenticode.pfx

# Or provide the PFX password through the environment:
$env:TOBIRA_WINDOWS_PFX_PASSWORD = "your-pfx-password"
.\scripts\sign-windows.ps1 -PfxPath C:\keys\tobira-authenticode.pfx
```

The script finds `signtool.exe` in the Windows SDK, signs the executable inside the portable package and the `-setup.exe` installer (SHA-256 with timestamp), and fails if any executable is not `Valid`. It writes `Tobira-windows-x86_64.zip`, `Tobira-windows-x86_64-setup.exe`, and `SHA256SUMS`.

Manual checks:

```powershell
Get-AuthenticodeSignature .\dist\windows\Tobira-windows-x86_64-setup.exe |
  Format-List Status, SignerCertificate
signtool verify /pa /v .\dist\windows\Tobira-windows-x86_64-setup.exe
Get-FileHash .\dist\windows\Tobira-windows-x86_64-setup.exe -Algorithm SHA256
```

Even with a valid signature, a brand-new OV certificate may still trigger SmartScreen until it builds reputation; EV certificates are usually trusted sooner. Signing proves the publisher and tamper-evidence, not an antivirus scan.

## Optional GitHub Actions secrets

The release workflow can also sign in CI with the same certificates/keys. Add these repository secrets under **Settings → Secrets and variables → Actions**:

| Secret | Used for |
| --- | --- |
| `TOBIRA_WINDOWS_PFX_BASE64` | base64 of the Windows PFX file |
| `TOBIRA_WINDOWS_PFX_PASSWORD` | PFX password |
| `TOBIRA_GPG_PRIVATE_KEY_BASE64` | base64 of the armored GPG private key |
| `TOBIRA_GPG_PASSPHRASE` | GPG key passphrase |

With GitHub CLI:

```sh
base64 -w0 tobira-authenticode.pfx > tobira-authenticode.b64
gh secret set TOBIRA_WINDOWS_PFX_BASE64 < tobira-authenticode.b64
gh secret set TOBIRA_WINDOWS_PFX_PASSWORD

gpg --armor --export-secret-keys <KEY_ID> > tobira-gpg-private.asc
base64 -w0 tobira-gpg-private.asc > tobira-gpg-private.b64
gh secret set TOBIRA_GPG_PRIVATE_KEY_BASE64 < tobira-gpg-private.b64
gh secret set TOBIRA_GPG_PASSPHRASE
```

Delete the temporary `.b64` files afterwards. If the secrets are absent, the workflow still builds unsigned Windows packages and Linux packages without GPG signatures. The Android APK uses the existing `TOBIRA_KEYSTORE_*` secrets.
