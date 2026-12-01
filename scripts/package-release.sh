#!/usr/bin/env bash
set -euo pipefail

bin_dir=${1:-target/release}
version=${2:-$(grep -m1 '^version = ' Cargo.toml | sed 's/version = "//; s/"//')}
out=${3:-dist}

mkdir -p "$out"

linux="$bin_dir/ruleforge"
windows="$bin_dir/ruleforge.exe"

if [[ -x "$linux" ]]; then
  stage="$out/ruleforge-$version-x86_64-linux"
  rm -rf "$stage"
  mkdir -p "$stage"
  cp "$linux" "$stage/ruleforge"
  cp README.md LICENSE "$stage/"
  tar -C "$out" -czf "$out/ruleforge-$version-x86_64-linux.tar.gz" "$(basename "$stage")"
fi

if [[ -f "$windows" ]]; then
  stage="$out/ruleforge-$version-x86_64-windows"
  rm -rf "$stage"
  mkdir -p "$stage"
  cp "$windows" "$stage/ruleforge.exe"
  cp README.md LICENSE "$stage/"
  if command -v zip >/dev/null 2>&1; then
    (cd "$out" && zip -qr "ruleforge-$version-x86_64-windows.zip" "$(basename "$stage")")
  fi
fi

cd "$out"
archives=()
while IFS= read -r -d '' archive; do
  archives+=("$(basename "$archive")")
done < <(find . -maxdepth 1 -type f \( -name 'ruleforge-*.tar.gz' -o -name 'ruleforge-*.zip' \) -print0)
if ((${#archives[@]} > 0)); then
  sha256sum "${archives[@]}" > SHA256SUMS.txt
else
  printf 'no release archive was found\n' >&2
  exit 1
fi
sha256sum --check SHA256SUMS.txt
