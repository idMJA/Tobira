#requires -Version 5.1
<#
.SYNOPSIS
Build and Authenticode-sign the Windows Tobira packages.

.DESCRIPTION
Builds the portable zip and self-extracting setup exe with `rune bundle --sign`,
verifies every executable with Get-AuthenticodeSignature, and writes SHA256SUMS.

Use either a PFX certificate file or a code-signing certificate already installed
in Cert:\CurrentUser\My.

.PARAMETER PfxPath
Path to a .pfx/.p12 certificate file. Defaults to TOBIRA_WINDOWS_PFX.

.PARAMETER PfxPassword
PFX password. Prefer TOBIRA_WINDOWS_PFX_PASSWORD or the interactive prompt.

.PARAMETER Thumbprint
SHA-1 thumbprint of a certificate in Cert:\CurrentUser\My. Defaults to TOBIRA_WINDOWS_THUMBPRINT.

.PARAMETER OutDir
Output directory (default: dist\windows).

.PARAMETER Version
Package version (default: Cargo.toml version).

.PARAMETER DebugBuild
Build the debug profile instead of release.

.EXAMPLE
$env:TOBIRA_WINDOWS_PFX_PASSWORD = "your-pfx-password"
.\scripts\sign-windows.ps1 -PfxPath C:\keys\tobira-authenticode.pfx

.EXAMPLE
.\scripts\sign-windows.ps1 -Thumbprint 0123456789ABCDEF0123456789ABCDEF01234567
#>
[CmdletBinding()]
param(
    [string]$PfxPath = $env:TOBIRA_WINDOWS_PFX,
    [string]$PfxPassword = $env:TOBIRA_WINDOWS_PFX_PASSWORD,
    [string]$Thumbprint = $env:TOBIRA_WINDOWS_THUMBPRINT,
    [string]$OutDir = "dist\windows",
    [string]$Version = "",
    [switch]$DebugBuild
)

$ErrorActionPreference = "Stop"

function Fail([string]$Message) {
    [Console]::Error.WriteLine("error: " + $Message)
    exit 1
}

function Find-SignTool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $bases = @()
    if ($env:ProgramFiles) {
        $bases += (Join-Path $env:ProgramFiles "Windows Kits\10\bin")
    }
    if (${env:ProgramFiles(x86)}) {
        $bases += (Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin")
    }
    foreach ($base in $bases) {
        if (Test-Path -LiteralPath $base) {
            $found = Get-ChildItem -LiteralPath $base -Filter signtool.exe -Recurse -File -ErrorAction SilentlyContinue |
                Where-Object { $_.DirectoryName -like "*\x64" } |
                Sort-Object FullName -Descending |
                Select-Object -First 1
            if ($found) { return $found.FullName }
        }
    }
    return $null
}

$CallerDir = (Get-Location).Path
$Root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))

if (-not [string]::IsNullOrWhiteSpace($PfxPath)) {
    if (-not [IO.Path]::IsPathRooted($PfxPath)) {
        $PfxPath = Join-Path $CallerDir $PfxPath
    }
    if (-not (Test-Path -LiteralPath $PfxPath -PathType Leaf)) {
        Fail "PFX file not found: $PfxPath"
    }
    $PfxPath = (Resolve-Path -LiteralPath $PfxPath).Path
}

if (-not [string]::IsNullOrWhiteSpace($Thumbprint)) {
    $Thumbprint = ($Thumbprint -replace '\s', '').ToUpperInvariant()
    if ($Thumbprint -notmatch '^[0-9A-F]{40}$') {
        Fail "Thumbprint must be a 40-character SHA-1 hex fingerprint."
    }
}

if (-not [string]::IsNullOrWhiteSpace($PfxPath) -and -not [string]::IsNullOrWhiteSpace($Thumbprint)) {
    Fail "Use either -PfxPath or -Thumbprint, not both."
}

if ([string]::IsNullOrWhiteSpace($PfxPath) -and [string]::IsNullOrWhiteSpace($Thumbprint)) {
    $installed = @(Get-ChildItem Cert:\CurrentUser\My -ErrorAction SilentlyContinue |
        Where-Object { $_.HasPrivateKey } |
        ForEach-Object { "  $($_.Thumbprint)  $($_.Subject)" })
    $listing = if ($installed.Count -gt 0) { $installed -join "`n" } else { "  (none with a private key)" }
    Fail ("No Windows signing certificate configured.`n" +
        "Pass -PfxPath C:\path\to\cert.pfx (set TOBIRA_WINDOWS_PFX_PASSWORD or enter the password when prompted),`n" +
        "or install a code-signing certificate in Cert:\CurrentUser\My and pass -Thumbprint <SHA1>.`n" +
        "Certificates in Cert:\CurrentUser\My:`n$listing")
}

if (-not [string]::IsNullOrWhiteSpace($Thumbprint)) {
    if (-not (Test-Path -LiteralPath "Cert:\CurrentUser\My\$Thumbprint")) {
        Fail "Certificate $Thumbprint was not found in Cert:\CurrentUser\My."
    }
    $cert = Get-Item -LiteralPath "Cert:\CurrentUser\My\$Thumbprint"
    if (-not $cert.HasPrivateKey) {
        Fail "Certificate $Thumbprint has no private key in Cert:\CurrentUser\My."
    }
}

if (-not [string]::IsNullOrWhiteSpace($PfxPath)) {
    $envPasswordSet = $null -ne $env:TOBIRA_WINDOWS_PFX_PASSWORD
    if (-not $PSBoundParameters.ContainsKey("PfxPassword") -and -not $envPasswordSet) {
        $secure = Read-Host -AsSecureString "PFX password (leave blank if none)"
        $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
        try {
            $PfxPassword = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
        } finally {
            [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
        }
    }
}

$runeExe = if ([string]::IsNullOrWhiteSpace($env:RUNE)) { "rune" } else { $env:RUNE }
$runeCmd = Get-Command $runeExe -ErrorAction SilentlyContinue
if (-not $runeCmd) {
    Fail "rune CLI not found. Install it with 'cargo install --git https://github.com/anomalyco/rune --rev 3a1c368dc7fddbf0cf7d3998d3397309da29fafa rune-cli --locked' or set RUNE."
}

$signtool = Find-SignTool
if (-not $signtool) {
    Fail "signtool.exe not found. Install the Windows SDK (Windows Kits 10) or add signtool.exe to PATH."
}
$env:PATH = (Split-Path -Parent $signtool) + [IO.Path]::PathSeparator + $env:PATH

if ([IO.Path]::IsPathRooted($OutDir)) {
    $OutFull = [IO.Path]::GetFullPath($OutDir)
} else {
    $OutFull = [IO.Path]::GetFullPath((Join-Path $Root $OutDir))
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    $cargoToml = Join-Path $Root "Cargo.toml"
    $match = Select-String -LiteralPath $cargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if (-not $match) {
        Fail "Could not read version from Cargo.toml; pass -Version."
    }
    $Version = $match.Matches[0].Groups[1].Value
}

foreach ($name in @(
    "WINDOWS_SIGN_CMD",
    "WINDOWS_SIGN_SHA1",
    "WINDOWS_SIGN_PFX",
    "WINDOWS_SIGN_PFX_PASS",
    "WINDOWS_SIGN_DLIB",
    "WINDOWS_SIGN_DMDF"
)) {
    Remove-Item -Path ("Env:" + $name) -ErrorAction SilentlyContinue
}

$env:WINDOWS_SIGN_TOOL = "signtool"
if (-not [string]::IsNullOrWhiteSpace($PfxPath)) {
    $env:WINDOWS_SIGN_PFX = $PfxPath
    if ($null -ne $PfxPassword) {
        $env:WINDOWS_SIGN_PFX_PASS = $PfxPassword
    }
} else {
    $env:WINDOWS_SIGN_SHA1 = $Thumbprint
}

Set-Location $Root
if (-not (Test-Path -LiteralPath $OutFull)) {
    New-Item -ItemType Directory -Path $OutFull -Force | Out-Null
}

$bundleArgs = @("bundle", "--version", $Version, "--format", "win-zip,win-setup", "--out-dir", $OutFull, "--sign")
if ($DebugBuild) {
    $bundleArgs += "--debug"
}

& $runeCmd.Source @bundleArgs
if ($LASTEXITCODE -ne 0) {
    Fail "rune bundle failed with exit code $LASTEXITCODE"
}

$exes = @(Get-ChildItem -LiteralPath $OutFull -Recurse -Filter *.exe -File)
if ($exes.Count -eq 0) {
    Fail "No Windows executables found in $OutFull."
}

foreach ($exe in $exes) {
    $sig = Get-AuthenticodeSignature -LiteralPath $exe.FullName
    if ([string]$sig.Status -ne "Valid") {
        Fail "Signature verification failed for $($exe.FullName): $($sig.Status) $($sig.StatusMessage)"
    }
    Write-Host ("Signed: {0} - {1}" -f $exe.Name, $sig.SignerCertificate.Subject)
}

$artifacts = @()
$artifacts += @(Get-ChildItem -LiteralPath $OutFull -Filter "*-windows-*.zip" -File)
$artifacts += @(Get-ChildItem -LiteralPath $OutFull -Filter "*-windows-*-setup.exe" -File)
if ($artifacts.Count -eq 0) {
    Fail "No Windows zip or setup executable found in $OutFull."
}
$artifacts = @($artifacts | Sort-Object Name)

$lines = foreach ($file in $artifacts) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash.ToLowerInvariant()
    "$hash  $($file.Name)"
}
Set-Content -LiteralPath (Join-Path $OutFull "SHA256SUMS") -Value $lines -Encoding ASCII

Write-Host ""
Write-Host "Signed Windows packages in $OutFull:"
foreach ($file in $artifacts) {
    Write-Host ("  " + $file.FullName)
}
Write-Host ("  " + (Join-Path $OutFull "SHA256SUMS"))
