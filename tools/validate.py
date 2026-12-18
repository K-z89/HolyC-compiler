#!/usr/bin/env python3
"""Validate the polyglot support layer without pretending to build Rust."""
from __future__ import annotations
import argparse
import pathlib
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cc', default=shutil.which('cc') or shutil.which('gcc') or 'cc')
    parser.add_argument('--holycc', help='path to an already-built holycc executable; optional')
    args = parser.parse_args()
    build = ROOT / 'runtime' / 'tests' / 'runtime_smoke'
    source = ROOT / 'runtime' / 'tests' / 'runtime_smoke.c'
    print(f'[C] compiling runtime smoke test with {args.cc}')
    try:
        subprocess.run([args.cc, '-D_POSIX_C_SOURCE=200809L', '-std=c11', '-Wall', '-Wextra', '-Werror', str(source), '-lm', '-o', str(build)], check=True)
        subprocess.run([str(build)], check=True)
    except (OSError, subprocess.CalledProcessError) as exc:
        print(f'[FAIL] C runtime: {exc}', file=sys.stderr)
        return 1
    finally:
        build.unlink(missing_ok=True)

    if args.holycc:
        compiler = pathlib.Path(args.holycc).resolve()
        for example in ('hello.HC', 'features.HC', 'aggregates.HC', 'imports.HC', 'switch.HC', 'runtime40.HC'):
            cmd = [str(compiler), str(ROOT / 'examples' / example), '--check']
            if example == 'imports.HC':
                cmd += ['-I', str(ROOT / 'examples' / 'lib')]
            print('[HolyCC] ' + ' '.join(cmd))
            try:
                subprocess.run(cmd, check=True)
            except (OSError, subprocess.CalledProcessError) as exc:
                print(f'[FAIL] {example}: {exc}', file=sys.stderr)
                return 1
    else:
        print('[SKIP] HolyCC example checks: pass --holycc after building the Rust compiler')
    print('[OK] available polyglot checks passed')
    return 0

if __name__ == '__main__':
    raise SystemExit(main())
