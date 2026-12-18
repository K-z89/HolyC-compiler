#!/usr/bin/env bash
# Portable environment probe for the HolyCC polyglot toolchain.
set -u
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
required=(cc go python3 ruby perl java php)
optional=(cargo rustc node tsc zig clang)
missing=0
printf 'HolyCC environment | %s\n' "$(uname -srm 2>/dev/null || echo unknown)"
for tool in "${required[@]}"; do
  if command -v "$tool" >/dev/null 2>&1; then printf '[OK]      %-8s %s\n' "$tool" "$(command -v "$tool")";
  else printf '[MISSING] %-8s required for full polyglot validation\n' "$tool"; missing=1; fi
done
for tool in "${optional[@]}"; do
  if command -v "$tool" >/dev/null 2>&1; then printf '[OPTION]  %-8s %s\n' "$tool" "$(command -v "$tool")";
  else printf '[OPTION]  %-8s not installed\n' "$tool"; fi
done
printf 'project: %s\n' "$ROOT"
exit "$missing"
