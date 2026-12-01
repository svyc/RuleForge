#!/usr/bin/env bash
set -euo pipefail

workflow=.github/workflows/release.yml

required_patterns=(
  'tags:'
  'x86_64-unknown-linux-gnu'
  'x86_64-pc-windows-msvc'
  'SHA256SUMS.txt'
  'windows-latest'
  'softprops/action-gh-release'
  'rustup toolchain install 1.97.1'
)

for pattern in "${required_patterns[@]}"; do
  if ! grep -Fq "$pattern" "$workflow"; then
    printf 'missing release workflow requirement: %s\n' "$pattern" >&2
    exit 1
  fi
done

cargo fmt --all -- --check
cargo test --locked --workspace
printf 'release workflow contract verified; run on tag v*.*.* in GitHub Actions.\n'
