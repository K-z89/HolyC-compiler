#!/usr/bin/env python3
"""Keep every embedded tool version in sync with Cargo.toml (the single source of truth).

    python3 scripts/sync_version.py          # rewrite derived files
    python3 scripts/sync_version.py --check  # exit 1 if any derived file is stale (CI)
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DERIVED = [ROOT / "tools/workbench/cmd/holyccx/VERSION"]


def cargo_version() -> str:
    text = (ROOT / "Cargo.toml").read_text()
    m = re.search(r'^version\s*=\s*"([^"]+)"', text, re.M)
    if not m:
        sys.exit("error: no version in Cargo.toml")
    return m.group(1)


def main() -> int:
    version = cargo_version()
    stale = []
    for path in DERIVED:
        current = path.read_text().strip() if path.exists() else None
        if current != version:
            stale.append(path)
            if "--check" not in sys.argv:
                path.write_text(version + "\n")
    for path in stale:
        print(f"{'stale' if '--check' in sys.argv else 'updated'}: {path.relative_to(ROOT)} -> {version}")
    if "--check" in sys.argv and stale:
        print("run: python3 scripts/sync_version.py")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
