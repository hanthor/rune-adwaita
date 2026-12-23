#!/usr/bin/env bash
# Compares libadwaita's own demo with the same .ui files drawn by rune-adwaita, page by page.
#
#   scripts/compare-demo.sh DEMO RESOURCES [dark|light] [OUT]
#
# DEMO is a libadwaita 1.10 `adwaita-1-demo`. RESOURCES is a folder with its `ui` and `icons`,
# taken out of it with `gresource extract`. Needs Xvfb, xdotool, ImageMagick, dbus, and Python
# with Pillow and NumPy, plus the Adwaita fonts and icon theme that the demo uses.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
demo=$(realpath "$1") resources=$(realpath "$2") scheme=${3:-dark}
mkdir -p "${4:-target/compare}"
out=$(realpath "${4:-target/compare}")/$scheme
mkdir -p "$out/real" "$out/ours" "$out/config/gtk-4.0" "$out/run"
chmod 700 "$out/run"
cargo build -q --manifest-path "$here/../Cargo.toml" -p rune-adwaita --example demo_port
port=$here/../target/debug/examples/demo_port

light=()
[ "$scheme" = light ] && light=(--light)
while read -r page _; do echo "$page"; done <"$here/demo-pages.txt" |
  xargs -P4 -I{} "$port" "$resources/ui" AdwDemoPage{} "${light[@]}" \
    --snap "$out/ours/{}.png" --settle --size 800x600 --scale 2 2>"$out/ours.log" >&2

cat >"$out/config/gtk-4.0/settings.ini" <<'INI'
[Settings]
gtk-decoration-layout=:close
gtk-font-name=Adwaita Sans 11
gtk-enable-animations=0
gtk-xft-antialias=1
gtk-xft-rgba=none
gtk-xft-hinting=0
INI
exec 3< <(exec Xvfb -displayfd 1 -screen 0 2000x2800x24 2>/dev/null)
server=$!
read -r -u 3 display
trap 'kill $server ${app:-} 2>/dev/null || true' EXIT
export DISPLAY=:$display GDK_BACKEND=x11 GSK_RENDERER=cairo GDK_SCALE=2 GTK_A11Y=none
export GSETTINGS_BACKEND=memory ADW_DISABLE_PORTAL=1 ADW_DEBUG_COLOR_SCHEME=prefer-$scheme
export XDG_CONFIG_HOME=$out/config XDG_RUNTIME_DIR=$out/run
dbus-run-session -- "$demo" >"$out/real.log" 2>&1 &
app=$!
window=
for _ in $(seq 40); do
  sleep .5
  window=$(xdotool search --onlyvisible --class . 2>/dev/null | tail -1) || true
  [ -n "$window" ] && break
done
[ -n "$window" ] || { cat "$out/real.log" >&2; exit 1; }
sleep 2
# The window's shadow is 10 points wide; keep it off the screen.
xdotool windowmove "$window" -10 -10 windowfocus "$window"
while read -r page y; do
  # Tall enough for the whole sidebar, to click the page's row.
  xdotool windowsize "$window" 1620 2820
  sleep .4
  xdotool mousemove 200 $(((y - 5) * 2)) click 1
  sleep .4
  xdotool windowsize "$window" 1620 1220 mousemove 1900 2700
  sleep .6
  import -window root -crop 1600x1200+0+0 +repage "$out/real/$page.png"
done <"$here/demo-pages.txt"
"${PYTHON:-python3}" "$here/compare_images.py" "$here/demo-pages.txt" "$out"
