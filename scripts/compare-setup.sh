#!/usr/bin/env bash
# Compares GNOME Initial Setup's new-account pages with Tuna Setup's, one page at a time, in
# the same headless sway.
#
#   scripts/compare-setup.sh [OUT]
#
# It writes /etc/gnome-initial-setup/vendor.conf, so run it as root in a throwaway Fedora 45
# system, as CI does:
#
#   cargo build -p tuna-setup
#   podman run --rm -v "$PWD:/src" -w /src registry.fedoraproject.org/fedora:45 \
#     sh -c 'scripts/compare-setup-deps.sh && OURS=target/debug/tuna-setup scripts/compare-setup.sh'
#
# Both programs read the same vendor.conf, which leaves only the pages named in setup-pages.txt,
# and get the same keys. PAGES="account password" compares only those. MAX=5 fails when more
# than 5% of any page differs. Both run against imitations of the system's services
# (apps/tuna-settings/dev/mock-services.py) and save nothing (UNDER_JHBUILD=1).
# The Online Accounts and AI Assistant pages are Ohio's additions, which stock GNOME Initial
# Setup doesn't have: they are compared only with PATCHED set to Ohio's build of it, in
# --existing-user mode.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "${1:-target/compare-setup}"
out=$(realpath "${1:-target/compare-setup}")
mkdir -p "$out/real" "$out/ours"
STOCK=${STOCK:-/usr/libexec/gnome-initial-setup}
PATCHED=${PATCHED:-}
OURS=$(realpath "${OURS:?set OURS to the tuna-setup binary}")
MOCK=$here/../apps/tuna-settings/dev/mock-services.py
SETTLE=${SETTLE:-6}
ALL_PAGES="welcome language keyboard network privacy timezone software account password parental_controls parent_password online_accounts ai_assistant summary"
export GSETTINGS_BACKEND=memory XDG_CURRENT_DESKTOP=GNOME UNDER_JHBUILD=1
export GDK_BACKEND=wayland GSK_RENDERER=cairo GTK_A11Y=none GIO_USE_VFS=local
export ADW_DISABLE_PORTAL=1 GDK_DEBUG=no-portals
export GIS_ALWAYS_SHOW_NETWORK_PAGE=1 MOCK_WITHOUT=org.freedesktop.ModemManager1
export LANG=en_US.UTF-8 NO_AT_BRIDGE=1
unset DISPLAY

pages=$out/pages.txt
grep -v '^#' "$here/setup-pages.txt" >"$pages.all"
if [ -n "${PAGES:-}" ]; then
  for id in $PAGES; do grep "^$id " "$pages.all"; done >"$pages"
else
  cp "$pages.all" "$pages"
fi
[ -n "$PATCHED" ] || sed -i '/ patched$/d' "$pages"

vendor_conf() { # SHOWN,SHOWN
  local page skip=
  for page in $ALL_PAGES; do
    # The welcome page shows only while the language page is skipped.
    [ "$page" = welcome ] && continue
    case ",$1," in *",$page,"*) ;; *) skip+="$page;" ;; esac
  done
  # A page set that keeps the welcome page leaves language out, so the welcome page shows.
  printf '[pages]\nskip=%s\n' "$skip"
}

# One wtype run for all of a page's keys: each new run is a new virtual keyboard, which loses its
# first key while the app loads the keymap. wtype's Alt reaches GTK but not Rune, so the pages are
# walked without mnemonics.
press() { # RUNTIME KEY,KEY
  local key args=(-k Shift_L -s 1000)
  for key in ${2//,/ }; do
    case $key in
      wait) args+=(-s 2000) ;;
      type:*) args+=(-d 30 "${key#type:}") ;;
      *) args+=(-k "$key") ;;
    esac
    args+=(-s 1000)
  done
  XDG_RUNTIME_DIR=$1 WAYLAND_DISPLAY=wayland-1 wtype "${args[@]}"
}

shot() { # real|ours ID SHOWN KEYS BUILD
  local which=$1 id=$2 shown=$3 keys=$4 run sway mock binary=$STOCK mode=()
  if [ "$5" = patched ]; then
    binary=$PATCHED
    mode=(--existing-user)
  fi
  [ "$which" = ours ] && binary=$OURS
  run=$(mktemp -d /tmp/setup-shot.XXXXXX)
  chmod 700 "$run"
  mkdir -p "$run/home" "$run/config/gtk-4.0"
  printf '[Settings]\ngtk-font-name=Adwaita Sans 11\ngtk-enable-animations=0\n%s\n' \
    $'gtk-xft-rgba=none\ngtk-xft-hinting=0\ngtk-decoration-layout=:close' \
    >"$run/config/gtk-4.0/settings.ini"
  # Ohio's build of GNOME Initial Setup may read it under /usr/local.
  for dir in /etc /usr/local/etc; do
    mkdir -p "$dir/gnome-initial-setup"
    vendor_conf "$shown" >"$dir/gnome-initial-setup/vendor.conf"
  done
  # GNOME Initial Setup's window floats, at 1024x768 cut to the output; give both that window.
  printf '%s\n' 'output HEADLESS-1 mode 1960x2600 scale 2' 'default_border none' \
    'default_floating_border none' 'output * bg #ffffff solid_color' 'seat * hide_cursor 100' \
    'for_window [app_id=".*"] floating enable, resize set width 980 px height 768 px, move position center' \
    >"$run/sway.conf"
  XDG_RUNTIME_DIR=$run WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -c "$run/sway.conf" >"$out/$which/$id.sway.log" 2>&1 &
  sway=$!
  for _ in $(seq 100); do [ -S "$run/wayland-1" ] && break; sleep .1; done
  XDG_RUNTIME_DIR=$run WAYLAND_DISPLAY=wayland-1 HOME=$run/home XDG_CONFIG_HOME=$run/config \
    python3 "$MOCK" "$binary" "${mode[@]}" >"$out/$which/$id.log" 2>&1 &
  mock=$!
  sleep "$SETTLE"
  if [ "$keys" != - ]; then
    press "$run" "$keys" 2>>"$out/$which/$id.log"
    sleep 3
  fi
  XDG_RUNTIME_DIR=$run WAYLAND_DISPLAY=wayland-1 grim "$out/$which/$id.png" 2>>"$out/$which/$id.log" ||
    echo "$which $id: no picture" >&2
  pkill -P "$mock" || true
  kill "$mock" "$sway" 2>/dev/null || true
  wait 2>/dev/null || true
  # A document portal started on the made-up bus leaves a mount behind.
  umount -l "$run/doc" 2>/dev/null || true
  rm -rf "$run" 2>/dev/null || true
}

while read -r id shown keys build <&3; do
  shot real "$id" "$shown" "$keys" "$build"
  shot ours "$id" "$shown" "$keys" "$build"
done 3<"$pages"
MAX=${MAX:-} "${PYTHON:-python3}" "$here/compare_images.py" "$pages" "$out"
