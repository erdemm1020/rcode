#!/usr/bin/env bash
# Puts an already compiled target into an archive in dist/.
# usage: scripts/package.sh TARGET
set -euo pipefail
target=${1:?usage: scripts/package.sh TARGET}
cd "$(dirname "$0")/.."
name=rcode-v$(scripts/version.sh)-$target
exe=
[[ $target == *windows* ]] && exe=.exe

rm -rf "dist/$name"
mkdir -p "dist/$name"
cp "target/$target/release/rcode$exe" ../LICENSE ../README.md config.example.toml "dist/$name/"
# On macOS the window is an application, its program linked beside the others.
if [[ $target == *darwin* ]]; then
    scripts/mac-app.sh --binary "gui/target/$target/release/rcode-gui" "dist/$name"
    ln -s rcode.app/Contents/MacOS/rcode-gui "dist/$name/rcode-gui"
else
    cp "gui/target/$target/release/rcode-gui$exe" "dist/$name/"
fi
# `rcode-tui` is the same program: a link where the system has them.
if [[ -n $exe ]]; then
    cp "target/$target/release/rcode-tui.exe" "dist/$name/"
else
    ln -s rcode "dist/$name/rcode-tui"
fi
python=$(command -v python3 || command -v python)
"$python" -I scripts/third_party.py "$target" "dist/$name/THIRD-PARTY-LICENSES.txt"

cd dist
if [[ $target == *windows* ]]; then
    7z a -bso0 "$name.zip" "$name"
else
    tar -czf "$name.tar.gz" "$name"
fi
rm -rf "$name"
