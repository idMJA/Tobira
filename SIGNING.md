# Signing releases

The Android APK is signed with the release keystore. Desktop signing is optional and is enabled by adding the GitHub Actions secrets below. Without them, Windows packages build unsigned and Linux packages are published without a GPG signature.

## Windows (Authenticode)

Windows shows "Unknown publisher" and SmartScreen warnings for unsigned `Tobira.exe` and `Tobira-windows-x86_64-setup.exe`. To show a publisher name, use a code-signing certificate from a trusted CA (DigiCert, Sectigo, GlobalSign, SSL.com, etc.). A self-signed certificate does not remove warnings on other people's PCs.

EV certificates usually earn SmartScreen trust faster; OV certificates build reputation over time. Some CAs only provide a hardware token or cloud signing service — if your certificate cannot be exported as a `.pfx`, use the CA's signing tool through `WINDOWS_SIGN_CMD` or Azure Trusted Signing instead.

### 1. Export the certificate as PFX

On Windows, install the certificate in `Cert:\CurrentUser\My`, then export it:

```powershell
$password = Read-Host -AsSecureString "PFX password"
Export-PfxCertificate `
  -FilePath .\tobira-authenticode.pfx `
  -Cert (Get-ChildItem Cert:\CurrentUser\My\<THUMBPRINT>) `
  -Password $password
```

Convert it to base64 so it can be stored in a GitHub secret:

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes("$PWD\tobira-authenticode.pfx")) |
  Set-Content -NoNewline .\tobira-authenticode.b64
```

On Linux/macOS:

```sh
base64 -w0 tobira-authenticode.pfx > tobira-authenticode.b64   # macOS: base64 -i ...
```

### 2. Add GitHub secrets

Repository → **Settings → Secrets and variables → Actions → New repository secret**:

| Secret | Value |
| --- | --- |
| `TOBIRA_WINDOWS_PFX_BASE64` | contents of `tobira-authenticode.b64` |
| `TOBIRA_WINDOWS_PFX_PASSWORD` | the PFX password |

Or with GitHub CLI:

```sh
gh secret set TOBIRA_WINDOWS_PFX_BASE64 < tobira-authenticode.b64
gh secret set TOBIRA_WINDOWS_PFX_PASSWORD
```

Delete the `.b64` file afterwards and keep the `.pfx` somewhere safe. Never commit either file.

### 3. What the build does

When `TOBIRA_WINDOWS_PFX_BASE64` is present, the workflow decodes the PFX to a temporary file, finds `signtool.exe` in the Windows SDK, and lets Rune sign the executable and the `-setup.exe` installer with SHA-256 and a timestamp. A verification step checks `Get-AuthenticodeSignature` and fails the build if the status is not `Valid`.

To test locally on Windows:

```powershell
$env:WINDOWS_SIGN_PFX = "C:\keys\tobira-authenticode.pfx"
$env:WINDOWS_SIGN_PFX_PASS = "your-pfx-password"
rune bundle --sign --format win-zip,win-setup --out-dir dist\windows

Get-AuthenticodeSignature .\dist\windows\Tobira-windows-x86_64-setup.exe |
  Format-List Status, SignerCertificate
signtool verify /pa /v .\dist\windows\Tobira-windows-x86_64-setup.exe
```

Even with a valid signature, a brand-new OV certificate may still trigger SmartScreen until it builds reputation; EV certificates and Microsoft Trusted Signing generally receive trust much sooner. Signing proves the publisher and tamper-evidence — it is not an antivirus scan.

## Linux (GPG)

Linux does not display a Windows-style unsigned warning, but a GPG signature lets users verify that downloads came from you and were not modified. When `TOBIRA_GPG_PRIVATE_KEY_BASE64` is present, the workflow publishes:

- `SHA256SUMS` plus `SHA256SUMS.asc`
- `Tobira-linux-x86_64.AppImage.asc`
- `Tobira-signing-key.asc` (the public key)

### 1. Generate a signing key

On a trusted machine:

```sh
gpg --full-generate-key
gpg --list-secret-keys --keyid-format LONG
```

Use RSA 4096 or Ed25519, set a passphrase, and note the key ID from the `sec` line.

### 2. Export and store the secrets

```sh
gpg --armor --export-secret-keys <KEY_ID> > tobira-gpg-private.asc
base64 -w0 tobira-gpg-private.asc > tobira-gpg-private.b64
gh secret set TOBIRA_GPG_PRIVATE_KEY_BASE64 < tobira-gpg-private.b64
gh secret set TOBIRA_GPG_PASSPHRASE
```

| Secret | Value |
| --- | --- |
| `TOBIRA_GPG_PRIVATE_KEY_BASE64` | base64 of the armored **private** key |
| `TOBIRA_GPG_PASSPHRASE` | the key passphrase |

Keep an offline backup of the private key, delete the local `.b64` after uploading, and never commit `tobira-gpg-private.asc`.

### 3. Verify a download

```sh
gpg --import Tobira-signing-key.asc
gpg --verify SHA256SUMS.asc SHA256SUMS
sha256sum -c SHA256SUMS
gpg --verify Tobira-linux-x86_64.AppImage.asc Tobira-linux-x86_64.AppImage
```

Then install as usual, for example on Ubuntu/Debian:

```sh
sudo apt install ./tobira_<version>_amd64.deb
```

A standalone `.deb` is not signed internally the way a signed APT repository is; the detached GPG signature on `SHA256SUMS` is the direct-download verification. If you later host an APT repository, sign its `Release` file with the same key.
