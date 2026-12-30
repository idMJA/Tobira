#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Build and GPG-sign the Linux Tobira packages.

Usage:
  scripts/sign-linux.sh [options]

Options:
  --key KEY_ID           GPG signing key ID (default: TOBIRA_GPG_KEY or the only secret key)
  --passphrase-file FILE Read the GPG passphrase from FILE
  --out-dir DIR          Output directory (default: dist/linux)
  --version VERSION      Package version (default: Cargo.toml version)
  --debug                Build the debug profile (faster, not for release)
  --skip-build           Sign packages already in --out-dir instead of running rune bundle
  -h, --help             Show this help

Environment:
  RUNE                   Path to the rune CLI (default: rune)
  GNUPGHOME              GPG home directory, if not using ~/.gnupg
  TOBIRA_GPG_KEY         Default signing key ID
  TOBIRA_GPG_PASSPHRASE  Passphrase (prefer gpg-agent or --passphrase-file on shared machines)

Output:
  SHA256SUMS, SHA256SUMS.asc, *.AppImage.asc, and Tobira-signing-key.asc in --out-dir.
EOF
}

fail() {
  echo "error: $*" >&2
  exit 1
}

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

KEY_ID="${TOBIRA_GPG_KEY:-}"
PASSPHRASE_FILE=""
OUT_DIR="dist/linux"
VERSION=""
DEBUG_BUILD=0
SKIP_BUILD=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --key)
      [[ $# -ge 2 ]] || fail "--key needs a value"
      KEY_ID="$2"
      shift 2
      ;;
    --key=*)
      KEY_ID="${1#*=}"
      shift
      ;;
    --passphrase-file)
      [[ $# -ge 2 ]] || fail "--passphrase-file needs a value"
      PASSPHRASE_FILE="$2"
      shift 2
      ;;
    --passphrase-file=*)
      PASSPHRASE_FILE="${1#*=}"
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
    --skip-build)
      SKIP_BUILD=1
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

case "$OUT_DIR" in
  /*) ;;
  *) OUT_DIR="$ROOT/$OUT_DIR" ;;
esac

if [[ -n "$PASSPHRASE_FILE" ]]; then
  case "$PASSPHRASE_FILE" in
    /*) ;;
    *) PASSPHRASE_FILE="$(pwd)/$PASSPHRASE_FILE" ;;
  esac
  [[ -f "$PASSPHRASE_FILE" ]] || fail "passphrase file not found: $PASSPHRASE_FILE"
fi

if [[ -z "$VERSION" ]]; then
  VERSION=$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)
  [[ -n "$VERSION" ]] || fail "could not read version from Cargo.toml; pass --version"
fi

cd "$ROOT"

if ! command -v gpg >/dev/null 2>&1; then
  fail "gpg not found; install GnuPG first"
fi

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  RUNE_BIN="${RUNE:-rune}"
  if ! command -v "$RUNE_BIN" >/dev/null 2>&1; then
    fail "rune CLI not found (set RUNE=/path/to/rune)"
  fi
  mkdir -p "$OUT_DIR"
  bundle_args=(bundle --version "$VERSION" --format tar-gz,deb,appimage --out-dir "$OUT_DIR")
  if [[ "$DEBUG_BUILD" -eq 1 ]]; then
    bundle_args+=(--debug)
  fi
  "$RUNE_BIN" "${bundle_args[@]}"
else
  mkdir -p "$OUT_DIR"
fi

if [[ -z "$KEY_ID" ]]; then
  keys=()
  while IFS= read -r key; do
    if [[ -n "$key" ]]; then
      keys+=("$key")
    fi
  done < <(gpg --batch --with-colons --list-secret-keys 2>/dev/null | awk -F: '$1 == "sec" { print $5 }')
  if [[ ${#keys[@]} -eq 0 ]]; then
    fail "no GPG secret key found; create one with 'gpg --full-generate-key' or import a key with 'gpg --import'"
  fi
  if [[ ${#keys[@]} -gt 1 ]]; then
    gpg --list-secret-keys --keyid-format LONG >&2
    fail "multiple GPG secret keys found; pass --key KEY_ID (or set TOBIRA_GPG_KEY)"
  fi
  KEY_ID="${keys[0]}"
fi

if ! gpg --batch --list-secret-keys "$KEY_ID" >/dev/null 2>&1; then
  fail "GPG secret key not found: $KEY_ID"
fi

shopt -s nullglob
tars=("$OUT_DIR"/Tobira-linux-*.tar.gz)
debs=("$OUT_DIR"/tobira_*_*.deb)
appimages=("$OUT_DIR"/Tobira-linux-*.AppImage)
shopt -u nullglob

[[ ${#tars[@]} -gt 0 ]] || fail "no Tobira-linux-*.tar.gz in $OUT_DIR"
[[ ${#debs[@]} -gt 0 ]] || fail "no tobira_*_*.deb in $OUT_DIR"
[[ ${#appimages[@]} -gt 0 ]] || fail "no Tobira-linux-*.AppImage in $OUT_DIR"

artifact_names=()
for file in "${tars[@]}" "${debs[@]}" "${appimages[@]}"; do
  artifact_names+=("$(basename "$file")")
done
appimage_names=()
for file in "${appimages[@]}"; do
  appimage_names+=("$(basename "$file")")
done

sign_one() {
  local target="$1"
  local gpg_args=(--batch --yes --armor --detach-sign --local-user "$KEY_ID")
  if [[ -n "$PASSPHRASE_FILE" ]]; then
    gpg_args+=(--pinentry-mode loopback --passphrase-file "$PASSPHRASE_FILE")
  elif [[ -n "${TOBIRA_GPG_PASSPHRASE:-}" ]]; then
    gpg_args+=(--pinentry-mode loopback --passphrase-fd 3)
  fi
  gpg_args+=(--output "${target}.asc" "$target")
  if [[ -z "$PASSPHRASE_FILE" && -n "${TOBIRA_GPG_PASSPHRASE:-}" ]]; then
    gpg "${gpg_args[@]}" 3<<<"$TOBIRA_GPG_PASSPHRASE"
  else
    gpg "${gpg_args[@]}"
  fi
}

(
  cd "$OUT_DIR"
  sha256sum "${artifact_names[@]}" > SHA256SUMS
  sign_one SHA256SUMS
  for appimage in "${appimage_names[@]}"; do
    sign_one "$appimage"
  done
)

gpg --batch --armor --export "$KEY_ID" > "$OUT_DIR/Tobira-signing-key.asc"
[[ -s "$OUT_DIR/Tobira-signing-key.asc" ]] || fail "failed to export public key $KEY_ID"

(
  cd "$OUT_DIR"
  gpg --batch --verify SHA256SUMS.asc SHA256SUMS
  for appimage in "${appimage_names[@]}"; do
    gpg --batch --verify "${appimage}.asc" "$appimage"
  done
  sha256sum -c SHA256SUMS
)

echo
echo "Signed Linux packages in $OUT_DIR:"
for name in "${artifact_names[@]}"; do
  echo "  $name"
done
echo "  SHA256SUMS  SHA256SUMS.asc  Tobira-signing-key.asc"
