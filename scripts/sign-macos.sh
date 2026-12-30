#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Build and sign the macOS Tobira app, zip, and DMG.

Usage:
  scripts/sign-macos.sh [options]

Options:
  --identity ID            Codesign identity (default: APPLE_SIGN_IDENTITY)
  --p12 FILE               Import a .p12/.pfx code-signing certificate into a temporary keychain
  --p12-password-file FILE Read the P12 password from FILE
  --adhoc                  Ad-hoc sign only (runs on this Mac; Gatekeeper rejects it elsewhere)
  --notarize               Notarize and staple with Apple (requires a Developer ID identity)
  --notary-profile NAME    Keychain profile for `xcrun notarytool` (sets APPLE_NOTARY_PROFILE)
  --out-dir DIR            Output directory (default: dist/macos)
  --version VERSION        Package version (default: Cargo.toml version)
  --debug                  Build the debug profile (faster, not for release)
  -h, --help               Show this help

Environment:
  RUNE                     Path to the rune CLI (default: rune)
  APPLE_SIGN_IDENTITY      Default codesign identity
  APPLE_NOTARY_PROFILE     Default notarytool keychain profile
  APPLE_NOTARY_KEY, APPLE_NOTARY_KEY_ID, APPLE_NOTARY_ISSUER_ID
                           Alternative App Store Connect API key credentials
  TOBIRA_P12_PASSWORD      P12 password (otherwise prompted)

Output:
  Tobira.app, Tobira-macos-*.app.zip, Tobira-macos-*.dmg, and SHA256SUMS in --out-dir.
EOF
}

fail() {
  echo "error: $*" >&2
  exit 1
}

if [[ "$(uname -s)" != "Darwin" ]]; then
  fail "scripts/sign-macos.sh must run on macOS"
fi

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

IDENTITY="${APPLE_SIGN_IDENTITY:-}"
IDENTITY_EXPLICIT=0
ADHOC=0
NOTARIZE=0
NOTARY_PROFILE=""
P12_PATH=""
P12_PASSWORD=""
P12_PASSWORD_FILE=""
P12_PASSWORD_SET=0
OUT_DIR="dist/macos"
VERSION=""
DEBUG_BUILD=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --identity)
      [[ $# -ge 2 ]] || fail "--identity needs a value"
      IDENTITY="$2"
      IDENTITY_EXPLICIT=1
      shift 2
      ;;
    --identity=*)
      IDENTITY="${1#*=}"
      IDENTITY_EXPLICIT=1
      shift
      ;;
    --p12)
      [[ $# -ge 2 ]] || fail "--p12 needs a value"
      P12_PATH="$2"
      shift 2
      ;;
    --p12=*)
      P12_PATH="${1#*=}"
      shift
      ;;
    --p12-password-file)
      [[ $# -ge 2 ]] || fail "--p12-password-file needs a value"
      P12_PASSWORD_FILE="$2"
      shift 2
      ;;
    --p12-password-file=*)
      P12_PASSWORD_FILE="${1#*=}"
      shift
      ;;
    --adhoc)
      ADHOC=1
      shift
      ;;
    --notarize)
      NOTARIZE=1
      shift
      ;;
    --notary-profile)
      [[ $# -ge 2 ]] || fail "--notary-profile needs a value"
      NOTARY_PROFILE="$2"
      shift 2
      ;;
    --notary-profile=*)
      NOTARY_PROFILE="${1#*=}"
      shift
      ;;
    --out-dir)
      [[ $# -ge 2 ]] || fail "--out-dir needs a value"
      OUT_DIR="$2"
      shift 2
      ;;
    --out-dir=*)
      OUT_DIR="${1#*=}"
      shift
      ;;
    --version)
      [[ $# -ge 2 ]] || fail "--version needs a value"
      VERSION="$2"
      shift 2
      ;;
    --version=*)
      VERSION="${1#*=}"
      shift
      ;;
    --debug)
      DEBUG_BUILD=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      usage >&2
      fail "unknown option: $1"
      ;;
  esac
done

if [[ "$ADHOC" -eq 1 && "$IDENTITY_EXPLICIT" -eq 1 && "$IDENTITY" != "-" ]]; then
  fail "--adhoc cannot be combined with --identity"
fi
if [[ "$ADHOC" -eq 1 && -n "$P12_PATH" ]]; then
  fail "--adhoc cannot be combined with --p12"
fi
if [[ "$ADHOC" -eq 1 ]]; then
  IDENTITY="-"
fi

case "$OUT_DIR" in
  /*) ;;
  *) OUT_DIR="$ROOT/$OUT_DIR" ;;
esac

if [[ -n "$P12_PATH" ]]; then
  case "$P12_PATH" in
    /*) ;;
    *) P12_PATH="$(pwd)/$P12_PATH" ;;
  esac
  [[ -f "$P12_PATH" ]] || fail "P12 file not found: $P12_PATH"
fi

if [[ -n "$P12_PASSWORD_FILE" ]]; then
  case "$P12_PASSWORD_FILE" in
    /*) ;;
    *) P12_PASSWORD_FILE="$(pwd)/$P12_PASSWORD_FILE" ;;
  esac
  [[ -f "$P12_PASSWORD_FILE" ]] || fail "P12 password file not found: $P12_PASSWORD_FILE"
  IFS= read -r P12_PASSWORD < "$P12_PASSWORD_FILE" || true
  P12_PASSWORD_SET=1
elif [[ -n "${TOBIRA_P12_PASSWORD+x}" ]]; then
  P12_PASSWORD="$TOBIRA_P12_PASSWORD"
  P12_PASSWORD_SET=1
fi

if [[ -n "$P12_PATH" && "$P12_PASSWORD_SET" -eq 0 ]]; then
  if [[ -t 0 ]]; then
    printf 'P12 password: ' >&2
    IFS= read -r -s P12_PASSWORD
    printf '\n' >&2
    P12_PASSWORD_SET=1
  else
    fail "P12 password required; set TOBIRA_P12_PASSWORD or use --p12-password-file"
  fi
fi

if [[ -z "$VERSION" ]]; then
  VERSION=$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)
  [[ -n "$VERSION" ]] || fail "could not read version from Cargo.toml; pass --version"
fi

cd "$ROOT"

RUNE_BIN="${RUNE:-rune}"
if ! command -v "$RUNE_BIN" >/dev/null 2>&1; then
  fail "rune CLI not found (set RUNE=/path/to/rune)"
fi
for tool in codesign security shasum; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    fail "$tool not found"
  fi
done

TMP_DIR=""
TMP_KEYCHAIN=""
SAVED_KEYCHAINS=()

cleanup() {
  set +e
  set +u
  if [[ -n "$TMP_KEYCHAIN" ]]; then
    if [[ ${#SAVED_KEYCHAINS[@]} -gt 0 ]]; then
      security list-keychains -d user -s "${SAVED_KEYCHAINS[@]}" >/dev/null 2>&1
    fi
    security delete-keychain "$TMP_KEYCHAIN" >/dev/null 2>&1
  fi
  if [[ -n "$TMP_DIR" ]]; then
    rm -rf "$TMP_DIR"
  fi
}
trap cleanup EXIT

save_user_keychains() {
  local line cleaned
  SAVED_KEYCHAINS=()
  while IFS= read -r line; do
    cleaned=$(printf '%s' "$line" | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' -e 's/^"//' -e 's/"$//')
    if [[ -n "$cleaned" ]]; then
      SAVED_KEYCHAINS+=("$cleaned")
    fi
  done < <(security list-keychains -d user)
}

if [[ -n "$P12_PATH" ]]; then
  TMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/tobira-sign.XXXXXX")
  chmod 700 "$TMP_DIR"
  TMP_KEYCHAIN="$TMP_DIR/signing.keychain-db"
  tmp_password=$(openssl rand -hex 24)
  security create-keychain -p "$tmp_password" "$TMP_KEYCHAIN"
  security set-keychain-settings -lut 21600 "$TMP_KEYCHAIN"
  security unlock-keychain -p "$tmp_password" "$TMP_KEYCHAIN"
  save_user_keychains
  if [[ ${#SAVED_KEYCHAINS[@]} -gt 0 ]]; then
    security list-keychains -d user -s "$TMP_KEYCHAIN" "${SAVED_KEYCHAINS[@]}"
  else
    security list-keychains -d user -s "$TMP_KEYCHAIN"
  fi
  security import "$P12_PATH" -k "$TMP_KEYCHAIN" -P "$P12_PASSWORD" -T /usr/bin/codesign >/dev/null
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$tmp_password" "$TMP_KEYCHAIN" >/dev/null
  unset tmp_password

  if [[ -z "$IDENTITY" ]]; then
    IDENTITY=$(security find-identity -v -p codesigning "$TMP_KEYCHAIN" |
      sed -n 's/^[[:space:]]*[0-9][0-9]*) [0-9A-Fa-f]* "\(.*\)".*$/\1/p' |
      head -n 1)
    [[ -n "$IDENTITY" ]] || fail "no code-signing identity found in $P12_PATH"
  fi
fi

if [[ -z "$IDENTITY" ]]; then
  IDENTITY="-"
fi

SIGN_MODE="adhoc"
if [[ "$IDENTITY" != "-" ]]; then
  SIGN_MODE="identity"
fi

if [[ -n "$NOTARY_PROFILE" ]]; then
  export APPLE_NOTARY_PROFILE="$NOTARY_PROFILE"
fi

if [[ "$NOTARIZE" -eq 1 ]]; then
  if [[ "$SIGN_MODE" == "adhoc" ]]; then
    fail "notarization requires a Developer ID identity; ad-hoc signing cannot be notarized"
  fi
  if [[ -z "${APPLE_NOTARY_PROFILE:-}" ]]; then
    if [[ -z "${APPLE_NOTARY_KEY:-}" || -z "${APPLE_NOTARY_KEY_ID:-}" || -z "${APPLE_NOTARY_ISSUER_ID:-}" ]]; then
      fail "notarization needs --notary-profile (or APPLE_NOTARY_PROFILE). Create one with: xcrun notarytool store-credentials tobira-notary --apple-id <email> --team-id <TEAMID> --password <app-specific-password>"
    fi
  fi
  if ! command -v xcrun >/dev/null 2>&1; then
    fail "xcrun not found; install Xcode command line tools"
  fi
fi

if [[ "$SIGN_MODE" == "adhoc" ]]; then
  echo "No Developer ID identity configured; using ad-hoc signing (local use only)." >&2
  echo "Pass --identity or --p12 for a distributable / notarized build." >&2
fi

mkdir -p "$OUT_DIR"
bundle_args=(bundle --version "$VERSION" --format app,app-zip,dmg --out-dir "$OUT_DIR" --sign-identity "$IDENTITY")
if [[ "$DEBUG_BUILD" -eq 1 ]]; then
  bundle_args+=(--debug)
fi
if [[ "$NOTARIZE" -eq 1 ]]; then
  bundle_args+=(--notarize)
fi
"$RUNE_BIN" "${bundle_args[@]}"

shopt -s nullglob
zips=("$OUT_DIR"/Tobira-macos-*.app.zip)
dmgs=("$OUT_DIR"/Tobira-macos-*.dmg)
shopt -u nullglob
[[ ${#zips[@]} -gt 0 ]] || fail "no Tobira-macos-*.app.zip in $OUT_DIR"
[[ ${#dmgs[@]} -gt 0 ]] || fail "no Tobira-macos-*.dmg in $OUT_DIR"
APP_PATH="$OUT_DIR/Tobira.app"
[[ -d "$APP_PATH" ]] || fail "no Tobira.app in $OUT_DIR"

codesign --verify --deep --strict --verbose=2 "$APP_PATH"
if [[ "$SIGN_MODE" == "identity" ]]; then
  signer=$(codesign -dv --verbose=4 "$APP_PATH" 2>&1 | sed -n 's/^Authority=//p' | head -n 1 || true)
  echo "Signed: ${signer:-$IDENTITY}"
fi

if [[ "$NOTARIZE" -eq 1 ]]; then
  xcrun stapler validate "$APP_PATH"
  for dmg in "${dmgs[@]}"; do
    xcrun stapler validate "$dmg"
  done
fi

artifact_names=()
for file in "${zips[@]}" "${dmgs[@]}"; do
  artifact_names+=("$(basename "$file")")
done
(
  cd "$OUT_DIR"
  shasum -a 256 "${artifact_names[@]}" > SHA256SUMS
  shasum -a 256 -c SHA256SUMS
)

echo
echo "Signed macOS packages in $OUT_DIR:"
echo "  Tobira.app"
for name in "${artifact_names[@]}"; do
  echo "  $name"
done
echo "  SHA256SUMS"
