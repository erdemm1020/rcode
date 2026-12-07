#!/usr/bin/env bash
# Publishes a version: GitHub builds it, then the Homebrew formula is updated.
# usage: scripts/release.sh X.Y.Z
# Running it again after a failure resumes where it stopped.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=erdemm1020/rcode
tap=erdemm1020/homebrew-tap

die() {
    echo "release : $*" >&2
    exit 1
}

# Waits for the verdict of a build. A lost connection is not a failed build.
verdict() {
    local answer
    for _ in $(seq 160); do
        answer=$(gh run view "$1" --repo "$repo" --json status,conclusion \
            --jq 'select(.status == "completed") | .conclusion' 2>/dev/null) || answer=
        if [[ -n $answer ]]; then
            echo "$answer"
            return
        fi
        sleep 15
    done
    echo "sans réponse"
}

version=${1:?usage: scripts/release.sh X.Y.Z}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "version attendue sous la forme X.Y.Z"
tag=v$version
[[ $(git branch --show-current) == main ]] || die "se placer sur la branche main"
git diff --quiet HEAD -- . ../.github || die "des modifications ne sont pas enregistrées"

if [[ $(scripts/version.sh) != "$version" ]]; then
    git rev-parse -q --verify "refs/tags/$tag" >/dev/null && die "le tag $tag existe déjà"
    for manifest in Cargo.toml gui/Cargo.toml; do
        perl -pi -e 'if (!$done && /^version = /) { $_ = "version = \"'"$version"'\"\n"; $done = 1 }' \
            "$manifest"
    done
    cargo check -q
    cargo test -q
    (cd gui && cargo check -q && cargo test -q)
    git commit -q -m "rcode $version" -- Cargo.toml Cargo.lock gui/Cargo.toml gui/Cargo.lock
fi
git push -q origin main
git rev-parse -q --verify "refs/tags/$tag" >/dev/null || git tag -a "$tag" -m "rcode $version"
git push -q origin "$tag"

if ! gh release view "$tag" --repo "$repo" >/dev/null 2>&1; then
    echo "GitHub construit $tag (environ 10 minutes)…"
    run=
    for _ in $(seq 30); do
        run=$(gh run list --repo "$repo" --workflow release.yml --branch "$tag" \
            --json databaseId --jq '.[0].databaseId // empty') || run=
        [[ -n $run ]] && break
        sleep 5
    done
    [[ -n $run ]] || die "aucune construction trouvée pour $tag"
    result=$(verdict "$run")
    [[ $result == success ]] ||
        die "construction : $result (gh run view $run --repo $repo --log-failed)"
fi

# Left to the system, which empties its temporary folder by itself.
work=$(mktemp -d)
gh release download "$tag" --repo "$repo" --pattern SHA256SUMS --dir "$work"
gh repo clone "$tap" "$work/tap" -- -q
mkdir -p "$work/tap/Formula"
python3 -I scripts/formula.py "$version" "$work/SHA256SUMS" >"$work/tap/Formula/rcode.rb"
# The tap is signed like this repository, whatever the global settings say.
name=$(git config user.name)
email=$(git config user.email)
git -C "$work/tap" add Formula/rcode.rb
if ! git -C "$work/tap" diff --cached --quiet; then
    git -C "$work/tap" -c user.name="$name" -c user.email="$email" commit -q -m "rcode $version"
    git -C "$work/tap" push -q origin HEAD:main
fi
echo "rcode $version publié. Mise à jour : rcode --update"
