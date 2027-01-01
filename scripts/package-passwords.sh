#!/usr/bin/env bash
# Packs Passwords for this machine's architecture, with the licences of what is in it:
# OUT/tuna-passwords-ARCH.tar.gz. Usage: scripts/package-passwords.sh OUT
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(realpath -m "${1:?usage: $0 OUT}")
arch=$(uname -m)

cargo build --release --locked -p tuna-passwords
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dir=$tmp/tuna-passwords
mkdir -p "$dir" "$out"
strip -o "$dir/tuna-passwords" "${CARGO_TARGET_DIR:-target}/release/tuna-passwords"
chmod 755 "$dir/tuna-passwords"
cp LICENSE "$dir/LICENSE"
python3 scripts/licences.py tuna-passwords "$arch-unknown-linux-gnu" > "$dir/THIRD-PARTY-LICENSES"
tar --owner=0 --group=0 --numeric-owner --sort=name --mtime=@"$(git log -1 --format=%ct)" \
  -C "$tmp" -cf - tuna-passwords | gzip -9n > "$out/tuna-passwords-$arch.tar.gz"
ls -l "$out/tuna-passwords-$arch.tar.gz"
