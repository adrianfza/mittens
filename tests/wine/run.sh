#!/usr/bin/env bash
# Screenshot tests: start mittens under Wine with known terminal output,
# take screenshots and compare them with tests/wine/reference/*.png.
#
#   tests/wine/run.sh            run all, exit 1 if any differ
#   UPDATE=1 tests/wine/run.sh   accept the current look as the new reference
#   tests/wine/run.sh splits     only the scenarios whose name contains "splits"
#
# The reference images were made with Wine's fonts, so they only match on a
# similar setup. They catch accidental changes when you rebuild, not
# differences between Wine and real Windows.
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
prepare
warm_up
FILTER=${1:-}
FAILED=

# scenario <name> <renderer> <fixture> <mittens args...>
# (CONFIG=<file> in front of it uses another config than tests/wine/config.toml)
scenario() {
  local name=$1 renderer=$2 fixture=$3; shift 3
  [[ -n $FILTER && $name != *$FILTER* ]] && return 0
  mittens_start "$name" --renderer "$renderer" --replay "$FIXTURES/$fixture" "$@" || { FAILED=1; return; }
}

finish() { shot "$1"; mittens_stop; check "$1"; }

for renderer in gdi gpu; do
  n() { echo "$1-$renderer"; }

  name=$(n session);   [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer shell_session.ans; finish "$name"; }
  name=$(n nvim);      [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer nvim_like.ans; finish "$name"; }
  name=$(n icons);     [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer icons.ans; finish "$name"; }
  name=$(n colors);    [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer colors.ans; finish "$name"; }
  name=$(n unicode);   [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer unicode_wide.ans; finish "$name"; }

  name=$(n splits)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer shell_session.ans --commands split_right,split_down
    finish "$name"
  fi

  name=$(n tabs)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer shell_session.ans --commands split_right,new_tab,split_down,new_tab,tab_2
    finish "$name"
  fi

  # Real key presses and mouse clicks, not just --commands.
  name=$(n keys)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer shell_session.ans
    key ctrl+shift+d ctrl+shift+e ctrl+shift+Left ctrl+shift+t ctrl+shift+d alt+1
    finish "$name"
  fi

  name=$(n mouse)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer shell_session.ans --commands split_right,split_down,new_tab
    click 170 14          # the second tab
    click 100 14          # back to the first
    click 200 300         # focus the left pane
    drag 562 200 380 200  # drag the divider
    finish "$name"
  fi

  # The cursor trail: click the other pane so the cursor jumps, then look at
  # the first moments (a trail must show) and at the end (it must be gone).
  name=$(n trail)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    CONFIG=$ROOT/tests/wine/trail.toml scenario "$name" $renderer shell_session.ans --commands split_right
    if [ -n "$WID" ]; then
      xdotool mousemove --window "$WID" 150 120 click 1
      frames=()
      for i in 1 2 3 4; do import -window "$WID" "$OUT/$name-$i.png" 2>/dev/null; frames+=("$OUT/$name-$i.png"); done
      sleep 2; shot "$name-settled"; sleep 0.6; shot "$name-later"
      mittens_stop
      python3 "$ROOT/tests/wine/trail_check.py" "$OUT/$name-settled.png" "$OUT/$name-later.png" "${frames[@]}" \
        && echo "ok       $name" || { echo "FAILED   $name"; FAILED=1; }
    fi
  fi
done

[ -z "$FAILED" ] && echo "all screenshot tests passed" || { echo "some screenshot tests failed"; exit 1; }
