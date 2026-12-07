#!/usr/bin/env python3
"""Writes the licenses of everything linked into rcode for one target.

usage: third_party.py TARGET OUTPUT (run from the crate folder)
"""
import json
import subprocess
import sys
from pathlib import Path

NAMES = ("license", "licence", "copying", "notice", "unlicense", "copyright")
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""


def linked_into(manifest, target):
    """The packages of the program described by this manifest."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked",
               "--manifest-path", manifest, "--filter-platform", target]
    data = json.loads(subprocess.check_output(command))
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    # Build and test dependencies are not part of the program.
    root = data["resolve"]["root"]
    linked, queue = set(), [root]
    while queue:
        for dep in nodes[queue.pop()]["deps"]:
            normal = any(k["kind"] is None for k in dep["dep_kinds"])
            if normal and dep["pkg"] not in linked:
                linked.add(dep["pkg"])
                queue.append(dep["pkg"])
    return [packages[i] for i in linked]


def main(target, output):
    linked = {}
    for manifest in ("Cargo.toml", "gui/Cargo.toml"):
        for package in linked_into(manifest, target):
            # The window uses the editor as a library: not a third party.
            if package["name"] != "rcode":
                linked[package["name"], package["version"]] = package

    listed, texts = [], {}
    for _, package in sorted(linked.items()):
        title = f"{package['name']} {package['version']}"
        entry = f"{title}\n  License: {package.get('license') or 'see the texts below'}\n"
        if package.get("repository"):
            entry += f"  {package['repository']}\n"
        folder = Path(package["manifest_path"]).parent
        files = sorted(f for f in folder.iterdir()
                       if f.is_file() and f.name.lower().startswith(NAMES))
        if not files:
            authors = ", ".join(package.get("authors") or []) or "see the repository"
            entry += f"  No license file in the package. Authors: {authors}\n"
        listed.append(entry)
        for file in files:
            text = file.read_text(encoding="utf-8", errors="replace").strip()
            # Many packages ship the very same text.
            texts.setdefault(text, []).append(f"{title} ({file.name})")

    parts = ["Third-party code included in rcode, and the Rust standard library",
             " (MIT OR Apache-2.0).\n\n", "".join(listed)]
    for text, owners in texts.items():
        parts.append(f"\n{'=' * 78}\n" + "\n".join(owners) + f"\n{'-' * 78}\n{text}\n")
    parts.append(f"\n{'=' * 78}\nMIT license, for the packages listed above without a license"
                 f" file, with the copyright of their authors\n{'-' * 78}\n{MIT}")
    Path(output).write_text("".join(parts), encoding="utf-8")
    print(f"{len(linked)} packages -> {output}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
