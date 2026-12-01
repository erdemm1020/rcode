#!/usr/bin/env python3
"""Prints the Homebrew formula of a published version.

usage: formula.py VERSION SHA256SUMS
"""
import sys
from pathlib import Path

DOWNLOAD = "https://github.com/erdemm1020/rcode/releases/download"


def main(version, sums):
    found = {}
    for line in Path(sums).read_text().splitlines():
        digest, name = line.split()
        found[name.lstrip("*")] = digest

    def source(target):
        name = f"rcode-v{version}-{target}.tar.gz"
        if name not in found:
            sys.exit(f"{name} is missing from {sums}")
        return (f'      url "{DOWNLOAD}/v{version}/{name}"\n'
                f'      sha256 "{found[name]}"\n')

    def system(block, arm, intel):
        return (f"  {block} do\n"
                f"    on_arm do\n{source(arm)}    end\n\n"
                f"    on_intel do\n{source(intel)}    end\n"
                f"  end\n")

    print(f'''class Rcode < Formula
  desc "Small and fast terminal code editor"
  homepage "https://github.com/erdemm1020/rcode"
  version "{version}"
  license "MIT"

{system("on_macos", "aarch64-apple-darwin", "x86_64-apple-darwin")}
{system("on_linux", "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu")}
  def install
    bin.install "rcode"
    pkgshare.install "config.example.toml"
    doc.install "THIRD-PARTY-LICENSES.txt"
  end

  test do
    assert_match "rcode #{{version}}", shell_output("#{{bin}}/rcode --version")
  end
end''')


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
