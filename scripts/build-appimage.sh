#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
appimagetool="${APPIMAGETOOL:-appimagetool}"
appdir="$repo_root/target/appimage/Seleksa.AppDir"
output="$repo_root/dist/Seleksa-x86_64.AppImage"

if [[ "$(uname -m)" != "x86_64" ]]; then
    printf 'Error: this script currently builds x86_64 AppImages only.\n' >&2
    exit 1
fi

if ! command -v "$appimagetool" >/dev/null 2>&1; then
    printf 'Error: appimagetool is required to build the AppImage.\n' >&2
    exit 1
fi

cd "$repo_root"
cargo build --release --locked

rm -rf "$appdir"
install -D target/release/seleksa "$appdir/usr/bin/seleksa"
install -Dm644 packaging/seleksa.desktop \
    "$appdir/usr/share/applications/seleksa.desktop"
install -Dm644 packaging/seleksa.svg \
    "$appdir/usr/share/icons/hicolor/scalable/apps/seleksa.svg"

ln -sfn usr/bin/seleksa "$appdir/AppRun"
ln -sfn usr/share/applications/seleksa.desktop "$appdir/seleksa.desktop"
ln -sfn usr/share/icons/hicolor/scalable/apps/seleksa.svg "$appdir/seleksa.svg"
ln -sfn seleksa.svg "$appdir/.DirIcon"

mkdir -p "$repo_root/dist"
rm -f "$output"
ARCH=x86_64 "$appimagetool" "$appdir" "$output"
chmod +x "$output"

printf 'Created %s\n' "$output"
