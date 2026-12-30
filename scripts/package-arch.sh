#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 3 ]]; then
  echo "usage: $0 <version> <linux-fhs-dir> <output-dir>" >&2
  exit 2
fi

version="${1#v}"
version="${version//-/_}"
stage=$(cd "$2" && pwd)
out_dir="$3"

if ! command -v makepkg >/dev/null 2>&1; then
  echo "error: makepkg is required (run on Arch Linux or inside archlinux:base-devel)" >&2
  exit 1
fi

if [[ "$(id -u)" -eq 0 ]]; then
  echo "error: makepkg must not run as root" >&2
  exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/stage" "$work/out"
cp -a "$stage/." "$work/stage/"

cat > "$work/PKGBUILD" <<EOF
pkgname=tobira
pkgver=$version
pkgrel=1
pkgdesc="Riot Mobile authenticator"
arch=('x86_64')
url="https://github.com/idMJA/Tobira"
license=('AGPL-3.0-only')
options=('!strip' '!debug')

package() {
  cd "\$startdir/stage"
  cp -a usr "\$pkgdir/"
}
EOF

(cd "$work" && PKGDEST="$work/out" makepkg --nodeps --noconfirm)

mkdir -p "$out_dir"
cp "$work/out/tobira-$version-1-x86_64.pkg.tar.zst" "$out_dir"/
