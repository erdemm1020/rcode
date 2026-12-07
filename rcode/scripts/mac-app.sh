#!/usr/bin/env bash
# Builds rcode.app, the window as a macOS application.
# usage: scripts/mac-app.sh                      compiles, writes dist/rcode.app
#        scripts/mac-app.sh --install            ... then copies it to /Applications
#        scripts/mac-app.sh --binary PATH DIR    wraps a compiled rcode-gui into DIR
set -euo pipefail
cd "$(dirname "$0")/.."

bundle() { # binary folder
    local app=$2/rcode.app
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$1" "$app/Contents/MacOS/rcode-gui"
    cp gui/macos/rcode.icns "$app/Contents/Resources/"
    sed "s/__VERSION__/$(scripts/version.sh)/" gui/macos/Info.plist >"$app/Contents/Info.plist"
    # Signed for this machine only: not notarized.
    codesign --force --sign - "$app"
}

case ${1:-} in
--binary)
    bundle "${2:?binary}" "${3:?folder}"
    ;;
"" | --install)
    (cd gui && cargo build --locked --release)
    mkdir -p dist
    bundle gui/target/release/rcode-gui dist
    echo "dist/rcode.app"
    if [[ ${1:-} == --install ]]; then
        rm -rf /Applications/rcode.app
        cp -R dist/rcode.app /Applications/
        echo "installé : /Applications/rcode.app"
    fi
    ;;
*)
    echo "usage : scripts/mac-app.sh [--install | --binary PROGRAMME DOSSIER]" >&2
    exit 2
    ;;
esac
