#!/usr/bin/env bash
# Compares GNOME Settings with Tuna Settings, panel by panel, in the same made-up computer.
#
#   scripts/compare-settings.sh GNOME_CONTROL_CENTER SCHEMAS [OUT]
#
# GNOME_CONTROL_CENTER is a GNOME Settings 51 binary. SCHEMAS is a folder of compiled GSettings
# schemas that has GNOME's and not Tuna Desktop's, so that Tuna's own settings stay hidden and
# every difference is a mistake. PANELS="mouse sound" compares only those. Needs sway, grim, dbus
# and Python with Pillow, NumPy and what apps/tuna-settings/dev/mock-services.py needs, plus the
# Adwaita fonts and icon theme. Nothing of the user's own settings is read or changed.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
real=$(realpath "$1") schemas=$(realpath "$2")
mkdir -p "${3:-target/compare-settings}"
out=$(realpath "${3:-target/compare-settings}")
mkdir -p "$out/real" "$out/ours"
cargo build -q --manifest-path "$here/../Cargo.toml" -p tuna-settings
export REAL=$real OURS=$here/../target/debug/tuna-settings OUT=$out
export MOCK=$here/../apps/tuna-settings/dev/mock-services.py
export GSETTINGS_SCHEMA_DIR=$schemas GSETTINGS_BACKEND=memory XDG_CURRENT_DESKTOP=GNOME
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
export GDK_BACKEND=wayland GSK_RENDERER=cairo GTK_A11Y=none GIO_USE_VFS=local
export MOCK_WITHOUT=org.freedesktop.ModemManager1
unset WAYLAND_DISPLAY DISPLAY
cat >"$out/sway.conf" <<'CONF'
output HEADLESS-1 mode 1960x2600 scale 2
default_border none
default_floating_border none
output * bg #ffffff solid_color
seat * hide_cursor 100
CONF

shot() { # real|ours ID PANEL...
  local which=$1 id=$2 run app compositor
  shift 2
  run=$(mktemp -d)
  mkdir -p "$run/home" "$run/config/gtk-4.0"
  printf '[Settings]\ngtk-font-name=Adwaita Sans 11\ngtk-enable-animations=0\n%s\n' \
    $'gtk-xft-rgba=none\ngtk-xft-hinting=0\ngtk-decoration-layout=:close' \
    >"$run/config/gtk-4.0/settings.ini"
  export XDG_RUNTIME_DIR=$run HOME=$run/home XDG_CONFIG_HOME=$run/config
  sway -c "$OUT/sway.conf" >"$run/sway.log" 2>&1 &
  compositor=$!
  for _ in $(seq 50); do
    WAYLAND_DISPLAY=$(cd "$run" && ls | grep -m1 '^wayland-[0-9]*$') && break
    sleep .1
  done
  export WAYLAND_DISPLAY
  app=$OURS
  [ "$which" = real ] && app=$REAL
  "$MOCK" "$app" "$@" >"$OUT/$which/$id.log" 2>&1 &
  local mock=$!
  if [ "$which" = real ]; then sleep 8; else sleep 4; fi
  grim "$OUT/$which/$id.png" || echo "$which $id: no picture" >&2
  pkill -P "$mock" || true
  kill "$mock" "$compositor" 2>/dev/null || true
  wait 2>/dev/null || true
  rm -rf "$run"
}
export -f shot

pages=$out/pages.txt
if [ -n "${PANELS:-}" ]; then
  for id in $PANELS; do grep "^$id " "$here/settings-pages.txt"; done >"$pages"
else
  cp "$here/settings-pages.txt" "$pages"
fi
while read -r id panel; do
  printf 'ours %s %s\0real %s %s\0' "$id" "$id" "$id" "$panel"
done <"$pages" | xargs -0 -P"${JOBS:-5}" -I{} bash -c 'shot {}'
"${PYTHON:-python3}" "$here/compare_images.py" "$pages" "$out"
