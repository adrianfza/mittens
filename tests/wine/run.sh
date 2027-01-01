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
mkdir -p "$WINEPREFIX/drive_c/windows/Fonts"
cp "$FIXTURES/color-emoji.ttf" "$WINEPREFIX/drive_c/windows/Fonts/"
warm_up
FILTER=${1:-}
FAILED=

# A touchpad turns the wheel by less than a notch; xdotool can only turn whole ones.
WHEEL=
HOTKEY=
if command -v x86_64-w64-mingw32-gcc >/dev/null; then
  x86_64-w64-mingw32-gcc -O2 -o "$OUT/wheel.exe" "$ROOT/tests/wine/wheel.c" && WHEEL=$OUT/wheel.exe
  # A hidden window gets no key presses from xdotool; this presses the drop-down key for it.
  x86_64-w64-mingw32-gcc -O2 -o "$OUT/hotkey.exe" "$ROOT/tests/wine/hotkey.c" && HOTKEY=$OUT/hotkey.exe
fi

# scenario <name> <renderer> <fixture> <mittens args...>
# (CONFIG=<file> in front of it uses another config than tests/wine/config.toml)
scenario() {
  local name=$1 renderer=$2 fixture=$3; shift 3
  [[ -n $FILTER && $name != *$FILTER* ]] && return 0
  mittens_start "$name" --renderer "$renderer" --replay "$FIXTURES/$fixture" "$@" || { FAILED=1; return; }
}

finish() { shot "$1"; mittens_stop; check "$1"; }

zdir() { printf 'Z:%s' "$1" | tr / '\\'; }

# --init-config (what the installer runs): writes the config with the chosen
# shell, never changes a file that exists, shows no window.
if [[ -z $FILTER || init-config == *$FILTER* ]]; then
  ic=$OUT/init-config
  rm -rf "$ic"; mkdir -p "$ic"
  "$WINE" "$EXE" --init-config --shell zsh --config "$(zdir "$ic/new/config.toml")" >/dev/null 2>&1
  if grep -q '^shell = "zsh"' "$ic/new/config.toml" 2>/dev/null; then echo "ok       init-config creates the file with the shell"
  else echo "FAILED   init-config did not create the file with shell = \"zsh\""; FAILED=1; fi
  echo 'font_size = 19' > "$ic/mine.toml"
  "$WINE" "$EXE" --init-config --shell fish --config "$(zdir "$ic/mine.toml")" >/dev/null 2>&1
  if [ "$(cat "$ic/mine.toml")" = 'font_size = 19' ]; then echo "ok       init-config leaves an existing file alone"
  else echo "FAILED   init-config changed an existing config file"; FAILED=1; fi
fi

# --import-theme: a kitty theme file becomes a theme file next to the config, a second import of
# the same name is refused and leaves the first alone, a file with no colors writes nothing.
if [[ -z $FILTER || import-theme == *$FILTER* ]]; then
  it=$OUT/import-theme
  rm -rf "$it"; mkdir -p "$it"
  printf '# demo\r\nforeground #c0caf5\r\nbackground #1a1b26\r\ncolor1 #F7768E\r\n' > "$it/Demo Night.conf"
  printf 'font_size 12\r\n' > "$it/Not A Theme.conf"
  "$WINE" "$EXE" --import-theme "$(zdir "$it/Demo Night.conf")" --config "$(zdir "$it/config.toml")" >/dev/null 2>&1
  has_line "$it/themes/demo-night.toml" '^background = "#1a1b26"$' "import-theme writes the theme next to the config"
  has_line "$it/themes/demo-night.toml" '^color1 = "#f7768e"$' "import-theme writes colors in lower case"
  cp "$it/themes/demo-night.toml" "$it/first.toml"
  printf 'background #000000\r\n' > "$it/Demo Night.conf"
  if "$WINE" "$EXE" --import-theme "$(zdir "$it/Demo Night.conf")" --config "$(zdir "$it/config.toml")" >/dev/null 2>&1; then
    echo "FAILED   import-theme replaced a theme that was there"; FAILED=1
  elif cmp -s "$it/first.toml" "$it/themes/demo-night.toml"; then echo "ok       import-theme refuses to replace a theme"
  else echo "FAILED   import-theme changed the first theme"; FAILED=1; fi
  if "$WINE" "$EXE" --import-theme "$(zdir "$it/Not A Theme.conf")" --config "$(zdir "$it/config.toml")" >/dev/null 2>&1; then
    echo "FAILED   import-theme accepted a file with no colors"; FAILED=1
  elif [ ! -e "$it/themes/not-a-theme.toml" ]; then echo "ok       import-theme writes nothing for a file with no colors"
  else echo "FAILED   import-theme wrote a file for a file with no colors"; FAILED=1; fi
fi

for renderer in gdi gpu; do
  n() { echo "$1-$renderer"; }

  name=$(n session);   [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer shell_session.ans; finish "$name"; }
  name=$(n nvim);      [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer nvim_like.ans; finish "$name"; }
  name=$(n icons);     [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer icons.ans; finish "$name"; }
  name=$(n colors);    [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer colors.ans; finish "$name"; }
  name=$(n unicode);   [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer unicode_wide.ans; finish "$name"; }
  name=$(n marks);     [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer unicode_marks.ans; finish "$name"; }
  name=$(n smooth-scroll)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    if [ -z "$WHEEL" ]; then echo "SKIP     $name (no mingw compiler for tests/wine/wheel.c)"
    else
      scenario "$name" $renderer scrollback.ans
      shot "$name-bottom"
      xdotool mousemove --window "$WID" 500 300
      "$WINE" "$WHEEL" 100 1 >/dev/null 2>&1; sleep 1
      shot "$name"; check "$name"; differ "$name" "$name-bottom"
      drag 30 30 330 30; shot "$name-selected"; check "$name-selected"
      click 500 300
      "$WINE" "$WHEEL" -10 10 >/dev/null 2>&1; sleep 1
      shot "$name-back"; same "$name-back" "$name-bottom"
      mittens_stop
    fi
  fi
  name=$(n underlines)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer colors.ans
    shot_top "$name"; mittens_stop; check "$name"
  fi
  # The drop-down window: at the top across the screen, hidden by its key, back by it, and
  # able to start out of sight.
  name=$(n dropdown)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    if [ -z "$HOTKEY" ]; then echo "SKIP     $name (no mingw compiler for tests/wine/hotkey.c)"
    else
      scenario "$name" $renderer shell_session.ans --dropdown
      if [ -n "$WID" ]; then
        shot_screen "$name"
        key super+grave; shot_screen "$name-hidden"
        "$WINE" "$HOTKEY" >/dev/null 2>&1; sleep 1.5; shot_screen "$name-back"
        mittens_stop
        check "$name"; differ "$name-hidden" "$name"; same "$name-back" "$name"
      fi
      "$WINE" "$EXE" --config "$ROOT/tests/wine/config.toml" --renderer $renderer \
        --replay "$FIXTURES/shell_session.ans" --dropdown --hidden > "$OUT/$name-start.log" 2>&1 &
      sleep 5
      shot_screen "$name-unseen"; same "$name-unseen" "$name-hidden"
      "$WINE" "$HOTKEY" >/dev/null 2>&1; sleep 1.5; shot_screen "$name-called"
      mittens_stop
      check "$name-called"
    fi
  fi
  name=$(n git-prompt); [[ -z $FILTER || $name == *$FILTER* ]] && { scenario "$name" $renderer git_prompt.ans; finish "$name"; }

  # Color emoji: the face's yellow must be on screen, and gone with color_emoji = false.
  name=$(n color-emoji)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    CONFIG=$ROOT/tests/wine/emoji.toml scenario "$name" $renderer color_emoji.ans
    shot_band "$name" 0 130; mittens_stop; check "$name"
    CONFIG=$ROOT/tests/wine/emoji-off.toml scenario "$name-off" $renderer color_emoji.ans
    shot_band "$name-off" 0 130; mittens_stop
    on=$(color_pixels "$name" ffcc00); off=$(color_pixels "$name-off" ffcc00)
    if [ "$on" -ge 200 ] && [ "$off" -eq 0 ]; then echo "ok       $name draws the colors"
    else echo "FAILED   $name: $on yellow pixels with color, $off without"; FAILED=1; fi
  fi

  # A profile with its own theme: its tab is light, the first tab stays dark.
  name=$(n profile-theme)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    CONFIG=$ROOT/tests/wine/profile-theme.toml scenario "$name" $renderer colors.ans --commands new_tab_profile_1
    if [ -n "$WID" ]; then
      shot "$name"
      key ctrl+shift+Tab; shot "$name-first"
      mittens_stop
      check "$name"
      light=$(color_pixels "$name" eff1f5); left=$(color_pixels "$name-first" eff1f5)
      if [ "$light" -ge 100000 ] && [ "$left" -lt 20000 ]; then echo "ok       $name colors only its own tab"
      else echo "FAILED   $name: $light light pixels in its tab, $left in the first tab"; FAILED=1; fi
    fi
  fi

  name=$(n splits)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer shell_session.ans --commands split_right,split_down
    finish "$name"
  fi

  name=$(n session-file)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    sf=$OUT/$name.txt
    printf '# two splits\r\nsplit_right\r\nsplit_down   # bottom right\r\n' > "$sf"
    mittens_start "$name-commands" --renderer $renderer --replay "$FIXTURES/shell_session.ans" --commands split_right,split_down || FAILED=1
    shot "$name-commands"; mittens_stop
    mittens_start "$name-file" --renderer $renderer --replay "$FIXTURES/shell_session.ans" --session "$(zdir "$sf")" || FAILED=1
    shot "$name-file"; mittens_stop
    same "$name-commands" "$name-file"
    check "$name-file"
  fi

  name=$(n layout)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    lh=$OUT/$name-home
    rm -rf "$lh"; mkdir -p "$lh/one" "$lh/two"
    cp "$ROOT/tests/wine/config.toml" "$lh/config.toml"
    CONFIG=$lh/config.toml SETTLE=0.6 mittens_start "$name-saved" --renderer $renderer --replay "$FIXTURES/shell_session.ans" --commands split_right,split_down,new_tab,save_layout || FAILED=1
    shot "$name-saved"; mittens_stop
    check "$name-saved"
    has_line "$lh/layout.txt" '^tab current$' "save_layout writes the layout next to the config"
    has_line "$lh/layout.txt" '^      pane focus$' "the focused pane is marked"
    mittens_start "$name-commands" --renderer $renderer --replay "$FIXTURES/shell_session.ans" --commands split_right,split_down,new_tab || FAILED=1
    shot "$name-commands"; mittens_stop
    mittens_start "$name-file" --renderer $renderer --replay "$FIXTURES/shell_session.ans" --session "$(zdir "$lh/layout.txt")" || FAILED=1
    shot "$name-file"; mittens_stop
    same "$name-commands" "$name-file"

    printf 'tab\r\n  columns 40\r\n    pane folder=%s\r\n    pane focus folder=%s\r\ntab current\r\n  pane folder=%s\r\n' \
      "$(zdir "$lh/one")" "$(zdir "$lh/two")" "$(zdir "$lh/two")" > "$lh/layout.txt"
    printf 'shell = "cmd"\nstartup_session = "layout.txt"\n' >> "$lh/config.toml"
    # A real shell names the window itself, so these runs are waited for, not looked for.
    timeout 60 "$WINE" "$EXE" --config "$lh/config.toml" --renderer $renderer --commands save_layout --exit-after 3000 > "$OUT/$name-start.log" 2>&1
    has_line "$lh/layout.txt" '^  columns 40$' "startup_session opens the saved splits"
    has_line "$lh/layout.txt" '^    pane folder=.*one.?$' "the first pane starts in its folder"
    has_line "$lh/layout.txt" '^    pane focus folder=.*two.?$' "the second pane starts in its folder"
    has_line "$lh/layout.txt" '^tab current$' "the current tab is the current tab again"
    timeout 60 "$WINE" "$EXE" --config "$lh/config.toml" --renderer $renderer --no-startup-session --commands save_layout --exit-after 3000 > "$OUT/$name-plain.log" 2>&1
    has_line "$lh/layout.previous.txt" '^  columns 40$' "the layout saved before is kept"
    if grep -q '^  columns' "$lh/layout.txt"; then echo "FAILED   --no-startup-session still opened the layout"; FAILED=1
    else echo "ok       --no-startup-session opens a plain window"; fi
  fi

  name=$(n padding)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer painted.ans
    finish "$name"
  fi

  name=$(n padding-split)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer painted.ans --commands split_right,split_down
    finish "$name"
  fi

  # A real Neovim screen with a tree, a tab line and a status line, in a window a few pixels
  # larger than the text: the blocks of the status line must not stretch into the margin.
  name=$(n statusline)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer nvim_session.ans
    xdotool windowsize "$WID" 1120 566; sleep 1.5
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

  # Typography: line_height and letter_spacing make the cells bigger and keep
  # the text in the middle of them.
  name=$(n typography)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    CONFIG=$ROOT/tests/wine/typography.toml scenario "$name" $renderer shell_session.ans
    finish "$name"
  fi

  # Selecting text: a drag, a click that lets go of it, a double click (word)
  # and a triple click (line). The selection is drawn in reverse colors.
  name=$(n select)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      drag 60 60 300 100;                                          shot "$name-drag"
      click 200 300;                                               shot "$name-click"
      xdotool mousemove --window "$WID" 90 44 click --repeat 2 --delay 120 1; sleep 0.6; shot "$name-word"
      xdotool mousemove --window "$WID" 90 76 click --repeat 3 --delay 120 1; sleep 0.6; shot "$name-line"
      mittens_stop
      for part in drag click word line; do check "$name-$part"; done
    fi
  fi

  # Searching the screen: the box opens at the top right, typing marks the
  # matches (the current one in the accent color) and counts them, Enter moves
  # on to the next, a word that is not there says so, and Escape leaves nothing
  # behind.
  name=$(n search)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      shot "$name-before"
      key ctrl+shift+f;                                            shot "$name-open"
      key c a r g o;                                               shot "$name-typed"
      key Return;                                                  shot "$name-next"
      key Escape;                                                  shot "$name-closed"
      key ctrl+shift+f z z z;                                      shot "$name-none"
      key Escape
      mittens_stop
      for part in open typed next none; do check "$name-$part"; done
      same "$name-before" "$name-closed"
      differ "$name-typed" "$name-next"
      differ "$name-before" "$name-open"
    fi
  fi

  # The box belongs to one pane: moving to the other pane closes it.
  name=$(n search-pane)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer shell_session.ans --commands split_right
    if [ -n "$WID" ]; then
      key ctrl+shift+f l s;                                        shot "$name-open"
      key ctrl+shift+Left;                                         shot "$name-moved"
      mittens_stop
      check "$name-open"; check "$name-moved"
      differ "$name-open" "$name-moved"
    fi
  fi

  # The box and the hidden title bar share the top edge: when the bar slides
  # in, the box goes down under it, and comes back when the bar goes.
  name=$(n search-title)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    CONFIG=$ROOT/tests/wine/titlebar.toml scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      xdotool mousemove --window "$WID" 400 300; sleep 0.5
      key ctrl+shift+f c a r g o;                                  shot "$name-hidden"
      xdotool mousemove --window "$WID" 700 2; sleep 1.0;          shot "$name-shown"
      xdotool mousemove --window "$WID" 400 300; sleep 1.5;        shot "$name-gone"
      mittens_stop
      check "$name-hidden"; check "$name-shown"
      same "$name-gone" "$name-hidden"
      differ "$name-shown" "$name-hidden"
    fi
  fi

  # Hints: every link, path, hash and address gets a label. Typing one copies it
  # (pasting shows what), Ctrl types it, other keys go nowhere, and Escape or a
  # click leaves nothing behind. --log records what reached the program; the
  # fixture is made up, so there is nothing private in it.
  name=$(n hints)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    find "$WINEPREFIX/drive_c/users" -name mittens.log -delete
    scenario "$name" $renderer hints.ans --log
    if [ -n "$WID" ]; then
      shot "$name-before"
      key ctrl+shift+h;                                           shot "$name-open"
      key q Return;                                               shot "$name-unknown"
      key Escape;                                                 shot "$name-closed"
      key ctrl+shift+h j ctrl+shift+v
      key ctrl+shift+h ctrl+f
      key ctrl+shift+h shift+d ctrl+shift+v
      key ctrl+shift+h;                                           click 500 300; shot "$name-clicked"
      mittens_stop
      log=$(find "$WINEPREFIX/drive_c/users" -name mittens.log)
      cp "$log" "$OUT/$name-input.log"
      sent=$(sed -n 's/^.*s key  -> //p' "$log")
      expected=$(cat <<'SENT'
src\\main.rs:42:7
\"C:\\Program Files\\mittens\\notes.txt\"
https://github.com/adrianfza/mittens/blob/main/docs/hints.md
SENT
)
      if [ "$sent" = "$expected" ]; then echo "ok       $name: only the picked text reached the program"
      else echo "FAILED   $name: the program got:"; printf '%s\n' "$sent"; FAILED=1; fi
      check "$name-open"
      differ "$name-before" "$name-open"
      same "$name-open" "$name-unknown"
      same "$name-before" "$name-closed"
      same "$name-before" "$name-clicked"
    fi
  fi

  # A link is underlined while Ctrl is held with the pointer on it, and only then.
  name=$(n link-hover)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    scenario "$name" $renderer hints.ans
    if [ -n "$WID" ]; then
      xdotool mousemove --window "$WID" 200 140; sleep 0.5;  shot_band "$name-plain" 128 24
      xdotool keydown ctrl; sleep 0.6;                        shot_band "$name-held" 128 24
      xdotool mousemove --window "$WID" 200 14; sleep 0.6;    shot_band "$name-away" 128 24
      xdotool mousemove --window "$WID" 200 140; sleep 0.6
      xdotool keyup ctrl; sleep 0.6;                          shot_band "$name-released" 128 24
      mittens_stop
      check "$name-held"
      differ "$name-plain" "$name-held"
      same "$name-plain" "$name-away"
      same "$name-plain" "$name-released"
    fi
  fi

  # The git branch: the shell says where it is (OSC 9;9) and mittens reads .git/HEAD there.
  # It shows in the title bar and on the tab; a detached HEAD shows a short hash; the
  # setting turns it off.
  name=$(n git-branch)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    gd=$OUT/git-branch; rm -rf "$gd"; mkdir -p "$gd/repo/.git" "$gd/detached/.git"
    echo 'ref: refs/heads/feat/branch-demo' > "$gd/repo/.git/HEAD"
    echo '3fa9c1d5e8b2a7f0c4d6e1b9a8f7e6d5c4b3a291' > "$gd/detached/.git/HEAD"
    for d in repo detached; do
      win=$(printf 'Z:%s' "$gd/$d" | tr / '\\')
      printf '\033]9;9;"%s"\033\\\033[32muser@host\033[0m %s $ git branch\r\n* main\r\n' "$win" "$d" > "$gd/$d.ans"
    done
    for variant in repo detached off; do
      file=$gd/repo.ans; conf=$ROOT/tests/wine/git.toml
      [ "$variant" = detached ] && file=$gd/detached.ans
      [ "$variant" = off ] && conf=$ROOT/tests/wine/git-off.toml
      CONFIG=$conf mittens_start "$name-$variant" --renderer $renderer --replay "$file" || { FAILED=1; continue; }
      xdotool mousemove --window "$WID" 400 300; sleep 0.5
      shot_top "$name-$variant-tabs"
      xdotool mousemove --window "$WID" 700 2; sleep 1.2
      shot_top "$name-$variant-bar"
      mittens_stop
      check "$name-$variant-tabs"; check "$name-$variant-bar"
    done
    for part in tabs bar; do
      differ "$name-off-$part" "$name-repo-$part"
      differ "$name-detached-$part" "$name-repo-$part"
    done
  fi

  # The hidden title bar: it must stay away while the pointer only passes the
  # top edge, show when the pointer rests there, light up the button under
  # the pointer, and go again after the pointer left.
  name=$(n titlebar)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    CONFIG=$ROOT/tests/wine/titlebar.toml scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      xdotool mousemove --window "$WID" 400 300; sleep 0.5;        shot "$name-hidden"
      # Across the edge without stopping: nothing.
      xdotool mousemove --window "$WID" 400 1 mousemove --window "$WID" 400 300
      sleep 0.8;                                                    shot "$name-passed"
      # Resting at the edge: the bar.
      xdotool mousemove --window "$WID" 400 2; sleep 1.0;           shot "$name-shown"
      # On the close button: it turns red.
      xdotool mousemove --window "$WID" 1085 10; sleep 0.6;         shot "$name-close"
      # On the title: a right click opens the menu.
      xdotool mousemove --window "$WID" 300 10 click 3; sleep 1.0;  shot_screen "$name-menu"
      xdotool key Escape; sleep 0.5
      # Away from the bar: it goes after the wait.
      xdotool mousemove --window "$WID" 400 300; sleep 1.5;         shot "$name-gone"
      mittens_stop
      same "$name-passed" "$name-hidden"
      same "$name-gone" "$name-hidden"
      for part in hidden shown close menu; do check "$name-$part"; done
    fi
  fi

  # The maximize button answers the hit test with HTMAXBUTTON (Windows 11 then
  # shows its Snap Layouts flyout over it). The window gets the button's
  # clicks as non-client messages and has to turn them into SC_MAXIMIZE.
  # Wine's message trace shows that chain.
  name=$(n titlebar-maximize)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    WINEDEBUG=+message CONFIG=$ROOT/tests/wine/titlebar.toml scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      xdotool mousemove --window "$WID" 400 2; sleep 1.0
      xdotool mousemove --window "$WID" 1022 10; sleep 0.6;        shot "$name-hover"
      xdotool click 1; sleep 1.2
      mittens_stop
      check "$name-hover"
      for step in 'WM_NCHITTEST returned 00000009' \
                  'WM_NCLBUTTONDOWN dispatched +wp=00000009' \
                  'WM_NCLBUTTONDOWN returned 00000000' \
                  'WM_NCLBUTTONUP returned 00000000' \
                  'WM_SYSCOMMAND dispatched +wp=0000f030' \
                  'WM_SIZE sent from self wp=00000002'; do
        if grep -Eq "$step" "$OUT/$name.log"; then echo "ok       $name: $step"
        else echo "FAILED   $name: no '$step' in the message trace"; FAILED=1; fi
      done
    fi
  fi

  # The bar slides in and out over a few frames instead of appearing at once.
  name=$(n titlebar-slide)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    if ! command -v ffmpeg >/dev/null; then
      echo "skipped  $name (ffmpeg is not installed)"
    else
      CONFIG=$ROOT/tests/wine/titlebar.toml scenario "$name" $renderer shell_session.ans
      if [ -n "$WID" ]; then
        record_slide "$name"
        mittens_stop
        if python3 "$ROOT/tests/wine/slide_check.py" "$OUT/$name"; then echo "ok       $name"
        else echo "FAILED   $name"; FAILED=1; fi
      fi
    fi
  fi

  # Choosing from the title bar's menu: a switch is saved in the config file,
  # and the tab bar setting shows at once.
  name=$(n titlebar-menu)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    cfg=$OUT/$name.toml
    cp "$ROOT/tests/wine/titlebar.toml" "$cfg"
    CONFIG=$cfg scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      menu() {   # open the menu: rest at the top, right click on the bar
        xdotool mousemove --window "$WID" 400 2; sleep 1.0
        xdotool mousemove --window "$WID" 300 10 click 3; sleep 1.0
      }
      menu; xdotool mousemove 354 215 click 1; sleep 0.8          # Copy on select
      has_line "$cfg" '^copy_on_select = true$' "$name: copy_on_select saved"
      menu; xdotool mousemove 354 183; sleep 0.8                  # Tab bar >
      xdotool mousemove 529 199 click 1; sleep 0.8                # Always
      has_line "$cfg" '^tab_bar = "always"$' "$name: tab_bar saved"
      xdotool mousemove --window "$WID" 400 300; sleep 1.5;        shot "$name-tabs"
      mittens_stop
      check "$name-tabs"
    fi
  fi

  # The way back from the Windows title bar: Ctrl+Shift+B switches and saves.
  name=$(n titlebar-toggle)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    cfg=$OUT/$name.toml
    cp "$ROOT/tests/wine/config.toml" "$cfg"
    CONFIG=$cfg scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      key ctrl+shift+b; sleep 1
      has_line "$cfg" '^title_bar = "hover"$' "$name: hidden bar saved"
      key ctrl+shift+b; sleep 1
      has_line "$cfg" '^title_bar = "native"$' "$name: Windows bar saved"
      mittens_stop
    fi
  fi

  # Live reload: saving the config file changes the open window (a theme, a
  # bigger font), and a file with a mistake changes nothing but says so.
  name=$(n reload)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    cfg=$OUT/$name.toml
    cp "$ROOT/tests/wine/config.toml" "$cfg"
    CONFIG=$cfg scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      prepend() { { echo "$1"; cat "$cfg"; } > "$cfg.new" && mv "$cfg.new" "$cfg"; }
      shot "$name-before"
      prepend 'theme = "nord"';  sleep 2.5; shot "$name-theme"
      differ "$name-before" "$name-theme"; check "$name-theme"
      prepend 'font_size = 17';  sleep 2.5; shot "$name-font"
      differ "$name-theme" "$name-font"; check "$name-font"
      echo 'font_siez = 14' >> "$cfg"; sleep 3.5; shot "$name-mistake"
      check "$name-mistake"
      mittens_stop
    fi
  fi

  # Profiles show up in the title bar menu (when the config has some).
  name=$(n titlebar-profiles)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    cfg=$OUT/$name.toml
    { cat "$ROOT/tests/wine/titlebar.toml"; printf '\n[[profiles]]\nname = "work"\nshell = "cmd"\n[[profiles]]\nname = "zsh"\nshell = "zsh"\n'; } > "$cfg"
    CONFIG=$cfg scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      xdotool mousemove --window "$WID" 400 2; sleep 1.0
      xdotool mousemove --window "$WID" 300 10 click 3; sleep 1.0
      shot_screen "$name"
      xdotool key Escape; sleep 0.3
      mittens_stop
      check "$name"
    fi
  fi

  # The terminal's right-click menu: what it offers, and the title bar taken away and brought
  # back from it, both saved in the config file.
  name=$(n context-menu)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    cfg=$OUT/$name.toml
    cp "$ROOT/tests/wine/titlebar.toml" "$cfg"
    CONFIG=$cfg scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      terminal_menu() { xdotool mousemove --window "$WID" 300 100 click 3; sleep 1.0; }
      title_bar_choice() {
        terminal_menu
        xdotool mousemove 354 321; sleep 0.8
        xdotool mousemove "$1" "$2" click 1; sleep 1.0
      }
      terminal_menu; shot_screen "$name"; xdotool key Escape; sleep 0.5
      title_bar_choice 516 353    # No title bar
      has_line "$cfg" '^title_bar = "none"$' "$name: no title bar saved"
      xdotool mousemove --window "$WID" 400 300; sleep 8;         shot "$name-bare"
      xdotool mousemove --window "$WID" 400 2; sleep 1.2;         shot "$name-bare-top"
      same "$name-bare-top" "$name-bare"
      title_bar_choice 532 337    # Windows title bar
      has_line "$cfg" '^title_bar = "native"$' "$name: title bar brought back"
      mittens_stop
      check "$name"
    fi
  fi

  # The Settings window: its first page, Apply writes the changed setting and nothing else,
  # and Escape closes it.
  name=$(n settings-window)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    cfg=$OUT/$name.toml
    cp "$ROOT/tests/wine/config.toml" "$cfg"
    CONFIG=$cfg scenario "$name" $renderer shell_session.ans
    if [ -n "$WID" ]; then
      settings_window() { xdotool search --onlyvisible --name '^mittens settings' 2>/dev/null | tail -1; }
      xdotool mousemove 1200 880     # the pointer lights up the button it is over
      key ctrl+shift+comma; sleep 2
      dialog=$(settings_window)
      if [ -z "$dialog" ]; then echo "FAILED   $name: no Settings window"; FAILED=1
      else
        shot_screen "$name"
        xdotool mousemove --window "$dialog" 339 71 click 1; sleep 0.5     # Transparency: High
        xdotool mousemove --window "$dialog" 501 390 click 1; sleep 1.5    # Apply
        has_line "$cfg" '^opacity = 80$' "$name: the changed setting saved"
        added=$(diff "$ROOT/tests/wine/config.toml" "$cfg" | grep -c '^>')
        if [ "$added" -eq 1 ]; then echo "ok       $name: nothing else written"
        else echo "FAILED   $name: $added lines written"; FAILED=1; fi
        xdotool key Escape; sleep 3
        if [ -z "$(settings_window)" ]; then echo "ok       $name: Escape closes it"
        else echo "FAILED   $name: still open after Escape"; FAILED=1; fi
        check "$name"
      fi
      mittens_stop
    fi
  fi

  # dropdown = false: --dropdown gives the same window as a plain start.
  name=$(n dropdown-off)
  if [[ -z $FILTER || $name == *$FILTER* ]]; then
    cfg=$OUT/$name.toml
    { cat "$ROOT/tests/wine/config.toml"; echo 'dropdown = false'; } > "$cfg"
    CONFIG=$cfg SETTLE=8 scenario "$name" $renderer shell_session.ans --dropdown
    shot_screen "$name"; mittens_stop
    scenario "$name-plain" $renderer shell_session.ans
    shot_screen "$name-plain"; mittens_stop
    same "$name" "$name-plain"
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
