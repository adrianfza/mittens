#!/usr/bin/env bash
# Shared helpers for the Wine screenshot tests. Source this, don't run it.
#
# Needs: wine64 (or wine), Xvfb, xdotool, ImageMagick (`import`), python3 + Pillow.

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
EXE=${MITTENS_EXE:-$ROOT/target/x86_64-pc-windows-gnu/debug/mittens.exe}
OUT=${OUT:-$ROOT/target/wine-shots}
REF=$ROOT/tests/wine/reference
FIXTURES=$ROOT/tests/fixtures

export DISPLAY=${DISPLAY:-:99}
export WINEPREFIX=${WINEPREFIX:-$HOME/.wine-mittens}
export WINEDEBUG=-all
[ -d /usr/lib/wine ] && export PATH=/usr/lib/wine:$PATH
WINE=$(command -v wine64 || command -v wine || true)

need() {
  for tool in "$@"; do
    command -v "$tool" >/dev/null || { echo "SKIP: $tool is not installed"; exit 77; }
  done
}

prepare() {
  need xdotool import python3 Xvfb
  [ -n "$WINE" ] || { echo "SKIP: wine is not installed"; exit 77; }
  [ -f "$EXE" ] || { echo "no $EXE: build it first (see tests/README.md)"; exit 1; }
  mkdir -p "$OUT" /run/user/0 2>/dev/null
  if ! pgrep -x Xvfb >/dev/null; then
    (Xvfb "$DISPLAY" -screen 0 1280x900x24 &>/dev/null &)
    sleep 1.5
  fi
}

# The first start with the GPU renderer in a fresh Wine can be slow (shader
# compile, driver start) and then mittens falls back to GDI and says so on the
# screen. Start it once before the tests so the real runs are all warm.
warm_up() {
  "$WINE" "$EXE" --config "${CONFIG:-$ROOT/tests/wine/config.toml}" --renderer gpu --exit-after 3500 >/dev/null 2>&1
  sleep 1
}

# mittens_start <log-name> <mittens args...>: starts it, sets WID.
mittens_start() {
  local name=$1; shift
  # The tests use their own config, so a config of yours can't change the pictures.
  "$WINE" "$EXE" --config "${CONFIG:-$ROOT/tests/wine/config.toml}" "$@" > "$OUT/$name.log" 2>&1 &
  WID=""
  for _ in $(seq 1 60); do
    sleep 0.25
    WID=$(xdotool search --onlyvisible --name '^mittens' 2>/dev/null | tail -1)
    [ -n "$WID" ] && break
  done
  [ -n "$WID" ] || { echo "no window for $name (see $OUT/$name.log)"; return 1; }
  sleep "${SETTLE:-2.5}"
  xdotool windowfocus "$WID"
  sleep 0.3
}

mittens_stop() {
  pkill -f mittens.exe 2>/dev/null
  sleep 0.7
}

# shot <name>: screenshot of the window.
shot() {
  import -window "$WID" "$OUT/$1.png" 2>/dev/null
}

# shot_top <name>: only the top 72 pixels of the window, for the bars: a small change there is a
# big share of the picture, so it can't hide inside the tolerance of a whole-window comparison.
shot_top() {
  import -window "$WID" -crop 4000x72+0+0 +repage "$OUT/$1.png" 2>/dev/null
}

# shot_band <name> <y> <height>: only that strip of the window, for a change as thin as a line.
shot_band() {
  import -window "$WID" -crop "4000x$3+0+$2" +repage "$OUT/$1.png" 2>/dev/null
}

# shot_screen <name>: screenshot of the whole screen (menus are windows of
# their own, so a shot of the window doesn't have them).
shot_screen() {
  import -window root "$OUT/$1.png" 2>/dev/null
}

# record_slide <name>: films the top of the window at 60 frames a second while the pointer
# rests at the top edge and leaves again; the frames land in $OUT/<name>/f001.png...
record_slide() {
  local dir=$OUT/$1
  rm -rf "$dir"; mkdir -p "$dir"
  xdotool mousemove --window "$WID" 400 300; sleep 0.5
  eval "$(xdotool getwindowgeometry --shell "$WID")"
  ffmpeg -loglevel error -y -f x11grab -framerate 60 -video_size "${WIDTH}x100" \
    -i "$DISPLAY+$X,$Y" -t 2.6 -c:v ffv1 "$dir/cap.mkv" &
  local film=$!
  sleep 0.4
  xdotool mousemove --window "$WID" 400 2; sleep 1.2
  xdotool mousemove --window "$WID" 400 300
  wait "$film"
  ffmpeg -loglevel error -y -i "$dir/cap.mkv" "$dir/f%03d.png"
}

# same <name-a> <name-b>: two screenshots of this run must look the same.
same() {
  python3 "$ROOT/tests/wine/compare.py" "$OUT/$1.png" "$OUT/$2.png" "$OUT/$1.diff.png" \
    && echo "ok       $1 == $2" || { echo "FAILED   $1 != $2"; FAILED=1; }
}

# differ <name-a> <name-b>: two screenshots of this run must NOT look the same.
differ() {
  python3 "$ROOT/tests/wine/compare.py" "$OUT/$1.png" "$OUT/$2.png" "$OUT/$1.diff.png" >/dev/null \
    && { echo "FAILED   $1 == $2 (it should have changed)"; FAILED=1; } || echo "ok       $1 != $2"
}

# color_pixels <name> <rrggbb>: how many pixels of the screenshot are close to that color.
color_pixels() {
  python3 -I -c '
import sys
from PIL import Image
want = bytes.fromhex(sys.argv[2])
image = Image.open(sys.argv[1]).convert("RGB")
pixels = getattr(image, "get_flattened_data", image.getdata)()
print(sum(all(abs(a - b) <= 30 for a, b in zip(p, want)) for p in pixels))
' "$OUT/$1.png" "$2"
}

# has_line <file> <regex> <label>: the file must have a line like this.
has_line() {
  grep -Eq "$2" "$1" && echo "ok       $3" || { echo "FAILED   $3 (no line like $2 in $1)"; FAILED=1; }
}

# key <combo...>: press keys in the window.
key() {
  for k in "$@"; do xdotool key --window "$WID" "$k"; sleep 0.45; done
  sleep 0.5
}

# click <x> <y> [button]: mouse click at window coordinates.
click() {
  xdotool mousemove --window "$WID" "$1" "$2" click "${3:-1}"
  sleep 0.5
}

# drag <x0> <y0> <x1> <y1>
drag() {
  xdotool mousemove --window "$WID" "$1" "$2" mousedown 1
  sleep 0.2
  xdotool mousemove --window "$WID" $(( ($1 + $3) / 2 )) $(( ($2 + $4) / 2 ))
  sleep 0.2
  xdotool mousemove --window "$WID" "$3" "$4"
  sleep 0.3
  xdotool mouseup 1
  sleep 0.6
}

# check <name>: compare the screenshot with the reference image.
# With UPDATE=1 the screenshot becomes the new reference instead.
check() {
  local name=$1
  if [ -n "$UPDATE" ]; then
    mkdir -p "$REF"; cp "$OUT/$name.png" "$REF/$name.png"; echo "updated  $name"; return 0
  fi
  python3 "$ROOT/tests/wine/compare.py" "$OUT/$name.png" "$REF/$name.png" "$OUT/$name.diff.png" \
    && echo "ok       $name" || { echo "FAILED   $name"; FAILED=1; }
}
