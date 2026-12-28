#!/usr/bin/env bash
# Compares GNOME Initial Setup with Tuna Setup, page by page, in the same headless compositor.
#
#   scripts/compare-setup.sh [OUT]
#
# STOCK is GNOME Initial Setup 51 (default /usr/libexec/gnome-initial-setup). PATCHED is Ohio's
# build with the Online Accounts and AI Assistant pages, which it shows only with --existing-user
# (default ~/src/wt/gis-oa-build/gnome-initial-setup-51.1/b/gnome-initial-setup/gnome-initial-setup).
# OURS is tuna-setup (default: built here). PAGES="welcome done" compares only those.
# setup-pages.txt names, per page, the GIS page shown alone through a vendor.conf skip list bind
# mounted in a user namespace, and the keys that leave GIS's welcome page for it.
# Sway, grim and wtype run in the podman image SWAY_IMAGE, built from Containerfile.sway-grim
# when missing; the apps run on the host against its socket. Needs unshare, dbus, the
# Adwaita fonts and icons, /usr/bin/python3 with PyGObject (MOCK_PYTHON) and Python with Pillow and
# NumPy (PYTHON). GIS runs with UNDER_JHBUILD=1 in a throwaway home, so nothing is written.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "${1:-target/compare-setup}"
out=$(realpath "${1:-target/compare-setup}")
mkdir -p "$out/real" "$out/ours"
export STOCK=${STOCK:-/usr/libexec/gnome-initial-setup}
export PATCHED=${PATCHED:-$HOME/src/wt/gis-oa-build/gnome-initial-setup-51.1/b/gnome-initial-setup/gnome-initial-setup}
if [ -z "${OURS:-}" ]; then
  cargo build -q --manifest-path "$here/../Cargo.toml" -p tuna-setup
  OURS=${CARGO_TARGET_DIR:-$here/../target}/debug/tuna-setup
fi
export OURS
export OUT=$out MOCK=$here/../apps/tuna-settings/dev/mock-services.py
export MOCK_PYTHON=${MOCK_PYTHON:-/usr/bin/python3}
export SWAY_IMAGE=${SWAY_IMAGE:-localhost/sway-grim}
podman image exists "$SWAY_IMAGE" || podman build -q -t "$SWAY_IMAGE" -f "$here/Containerfile.sway-grim" "$here"
export SETTLE=${SETTLE:-8}
export ALL_PAGES="welcome language keyboard network privacy timezone software account password online_accounts ai_assistant summary"
export GSETTINGS_BACKEND=memory XDG_CURRENT_DESKTOP=GNOME UNDER_JHBUILD=1
export GDK_BACKEND=wayland GSK_RENDERER=cairo GTK_A11Y=none GIO_USE_VFS=local
export MOCK_WITHOUT=org.freedesktop.ModemManager1
unset DISPLAY

vendor_conf_showing() { # STOCK_PAGE
  local page
  printf '[pages]\nskip='
  for page in $ALL_PAGES; do
    [ "$page" = "$1" ] || printf '%s;' "$page"
  done
  printf '\n'
}

vendor_conf_mount_script() { # BINARY
  if [ "$1" = "$PATCHED" ]; then
    echo 'mount -t tmpfs tmpfs /usr/local && mkdir -p /usr/local/etc/gnome-initial-setup && cp "$1" /usr/local/etc/gnome-initial-setup/vendor.conf && exec "$2" --existing-user'
  else
    echo 'mount --bind "$1" /etc/gnome-initial-setup/vendor.conf && exec "$2"'
  fi
}

start_sway() { # RUN_DIR NAME
  printf 'output HEADLESS-1 mode 1960x2600 scale 2\ndefault_border none\noutput * bg #ffffff solid_color\nseat * hide_cursor 100\n' >"$1/sway.conf"
  podman run -d --rm --name "$2" --userns=keep-id --security-opt label=disable -v "$1:$1" \
    -e XDG_RUNTIME_DIR="$1" -e WLR_BACKENDS=headless -e WLR_LIBINPUT_NO_DEVICES=1 -e WLR_RENDERER=pixman \
    "$SWAY_IMAGE" sway -c "$1/sway.conf" >/dev/null
  for _ in $(seq 50); do
    [ -S "$1/wayland-1" ] && return
    sleep .1
  done
  echo "sway did not start: podman logs $2" >&2
  return 1
}

grab() { # CONTAINER FILE
  podman exec -e WAYLAND_DISPLAY=wayland-1 "$1" grim "$2"
}

leave_welcome_page() { # CONTAINER RUN_DIR KEYS
  local key presses=()
  for key in ${3//,/ }; do presses+=(-s 300 -k "$key"); done
  grab "$1" "$2/welcome.png"
  for _ in 1 2 3; do
    # A new virtual keyboard loses its first key while GTK loads the keymap.
    podman exec -e WAYLAND_DISPLAY=wayland-1 "$1" wtype -k Shift_L -s 500 "${presses[@]}"
    sleep 3
    grab "$1" "$2/now.png"
    cmp -s "$2/welcome.png" "$2/now.png" || return 0
  done
}

shot() { # real|ours ID STOCK_PAGE BINARY KEYS
  local which=$1 id=$2 stock_page=$3 binary=$4 keys=$5 run name mock
  run=$(mktemp -d /tmp/setup-shot.XXXXXX)
  name=setup-shot-$which-$id-$$
  mkdir -p "$run/home" "$run/config/gtk-4.0"
  printf '[Settings]\ngtk-font-name=Adwaita Sans 11\ngtk-enable-animations=0\n%s\n' \
    $'gtk-xft-rgba=none\ngtk-xft-hinting=0\ngtk-decoration-layout=:close' \
    >"$run/config/gtk-4.0/settings.ini"
  vendor_conf_showing "$stock_page" >"$run/vendor.conf"
  start_sway "$run" "$name" || { rm -rf "$run"; return 1; }
  local command=("$binary" --page "$id")
  if [ "$which" = real ]; then
    command=(unshare --map-root-user --mount sh -c "$(vendor_conf_mount_script "$binary")" sh "$run/vendor.conf" "$binary")
  fi
  XDG_RUNTIME_DIR=$run WAYLAND_DISPLAY=wayland-1 HOME=$run/home XDG_CONFIG_HOME=$run/config \
    "$MOCK_PYTHON" "$MOCK" "${command[@]}" >"$OUT/$which/$id.log" 2>&1 &
  mock=$!
  sleep "$SETTLE"
  if [ "$which" = real ] && [ "$keys" != - ]; then leave_welcome_page "$name" "$run" "$keys"; fi
  grab "$name" "$run/shot.png" 2>>"$OUT/$which/$id.log" && cp "$run/shot.png" "$OUT/$which/$id.png" || echo "$which $id: no picture" >&2
  pkill -P "$mock" || true
  kill "$mock" 2>/dev/null || true
  podman stop -t0 "$name" >/dev/null 2>&1 || true
  wait 2>/dev/null || true
  rm -rf "$run" 2>/dev/null || true
}
export -f grab leave_welcome_page shot vendor_conf_showing vendor_conf_mount_script start_sway

pages=$out/pages.txt
if [ -n "${PAGES:-}" ]; then
  for id in $PAGES; do grep "^$id " "$here/setup-pages.txt"; done >"$pages"
else
  cp "$here/setup-pages.txt" "$pages"
fi
while read -r id stock_page flavor keys; do
  binary=$STOCK
  [ "$flavor" = patched ] && binary=$PATCHED
  printf 'real %s %s %s %s\0' "$id" "$stock_page" "$binary" "$keys"
  printf 'ours %s %s %s -\0' "$id" "$stock_page" "$OURS"
done <"$pages" | xargs -0 -P"${JOBS:-4}" -I{} bash -c 'shot {}'
"${PYTHON:-python3}" "$here/compare_images.py" "$pages" "$out"
