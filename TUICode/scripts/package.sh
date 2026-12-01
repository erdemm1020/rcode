#!/usr/bin/env bash
# Puts an already compiled target into an archive in dist/.
# usage: scripts/package.sh TARGET
set -euo pipefail
target=${1:?usage: scripts/package.sh TARGET}
cd "$(dirname "$0")/.."
name=rcode-v$(scripts/version.sh)-$target
program=rcode
[[ $target == *windows* ]] && program=rcode.exe

rm -rf "dist/$name"
mkdir -p "dist/$name"
cp "target/$target/release/$program" ../LICENSE ../README.md config.example.toml "dist/$name/"
python=$(command -v python3 || command -v python)
"$python" -I scripts/third_party.py "$target" "dist/$name/THIRD-PARTY-LICENSES.txt"

cd dist
if [[ $target == *windows* ]]; then
    7z a -bso0 "$name.zip" "$name"
else
    tar -czf "$name.tar.gz" "$name"
fi
rm -rf "$name"
