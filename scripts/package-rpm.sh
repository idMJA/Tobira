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

if ! command -v rpmbuild >/dev/null 2>&1; then
  echo "error: rpmbuild is required (install the rpm package)" >&2
  exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}

cat > "$work/SPECS/tobira.spec" <<EOF
Name:           tobira
Version:        $version
Release:        1
Summary:        Riot Mobile authenticator
License:        AGPL-3.0-only
URL:            https://github.com/idMJA/Tobira
BuildArch:      x86_64
AutoReqProv:    no

%description
Tobira is a small authenticator for Riot Mobile.

%install
mkdir -p %{buildroot}
cp -a "$stage/usr" %{buildroot}/

%files
/usr/bin/Tobira
/usr/share/applications/moe.mja.tobira.desktop
/usr/share/icons/hicolor/256x256/apps/moe.mja.tobira.png
EOF

rpmbuild -bb \
  --define "_topdir $work" \
  --define "debug_package %{nil}" \
  --define "__os_install_post %{nil}" \
  "$work/SPECS/tobira.spec"

mkdir -p "$out_dir"
cp "$work/RPMS/x86_64/tobira-$version-1.x86_64.rpm" "$out_dir"/
