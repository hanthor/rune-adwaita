#!/usr/bin/env bash
# Builds Passwords' Flatpak from an archive that scripts/package-passwords.sh made, installs it for
# this user, and uses it in its sandbox on a display of its own: unlock a database through the
# document portal, add an entry, close. KeePassXC then has to find the entry.
# Usage: scripts/test-passwords-flatpak.sh ARCHIVES OUT   (pictures and the package end up in OUT)
set -euo pipefail
id=org.tunaos.Passwords
if [ "${1:-}" = --inside ]; then
  out=$2 db=$3
  shot() { import -window root "$out/$1.png"; }
  openbox &
  sleep 1
  flatpak run --user --file-forwarding $id @@ "$db" @@ &
  sleep 12; shot unlock
  xdotool type secret; xdotool key Return; sleep 5; shot list
  xdotool key ctrl+n; sleep 1; xdotool type "From the sandbox"; xdotool key ctrl+s; sleep 5; shot entry
  flatpak ps --columns=application | grep -q $id || { echo "it isn't running any more" >&2; exit 1; }
  xdotool key alt+F4
  for _ in $(seq 20); do
    flatpak ps --columns=application | grep -q $id || exit 0
    sleep 0.5
  done
  echo "it didn't close" >&2
  exit 1
fi
cd "$(dirname "$0")/.."
archives=$(realpath "$1") out=$(realpath -m "$2")
mkdir -p "$out"
package=$out/package
scripts/flatpark-package.sh "$archives" "$package" http://127.0.0.1:8123
desktop-file-validate "$package/$id.desktop"
appstreamcli validate --no-net "$package/$id.metainfo.xml"

work=$(mktemp -d)
python3 -m http.server -b 127.0.0.1 -d "$archives" 8123 &>"$work/http.log" &
server=$!
trap 'kill $server; rm -rf "$work"' EXIT
flatpak-builder --user --disable-rofiles-fuse --repo="$work/repo" --state-dir="$work/state" \
  --default-branch=stable "$work/build" "$package/$id.yml"
flatpak --user remote-add --if-not-exists --no-gpg-verify passwords-test "file://$work/repo"
flatpak --user install -y --noninteractive --reinstall passwords-test $id
flatpak info --user --show-permissions $id

db=$work/Mine.kdbx
cp apps/tuna-passwords/tests/data/keepassxc.kdbx "$db"
dbus-run-session -- xvfb-run -a -s "-screen 0 1100x760x24" "$0" --inside "$out" "$db"
echo secret | keepassxc-cli ls -q "$db" | tee "$out/entries.txt"
grep -qx "From the sandbox" "$out/entries.txt"
[ "$(find "$work" -maxdepth 1 -name '*.kdbx*' | wc -l)" = 1 ]
