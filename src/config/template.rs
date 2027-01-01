//! The file written on first launch.

/// The commented template written to `%APPDATA%\mittens\config.toml` the first time mittens runs.
pub const DEFAULT_CONFIG: &str = r##"# mittens terminal config
# mittens notices when you save this file and applies the changes to the open
# window (a few settings, like renderer, need a restart; it tells you which).
# The settings come in groups: shell, fonts, typography, window, cursor,
# mouse, terminal, renderer, colors, shortcuts. docs/configuration.md explains each one.

# ---- Shell -------------------------------------------------------------------

# Which shell to start: "auto", "zsh", "bash", "fish", "gitbash",
# "pwsh", "powershell", "cmd", "wsl", or a full path to an .exe.
# "auto" picks the first one installed, in that order.
shell = "auto"

# Extra arguments for the shell (leave commented to use sensible defaults).
# shell_args = ["--login", "-i"]

# Where MSYS2 is installed (zsh, bash, fish and pacman come from here).
msys2_root = 'C:\msys64'

# MSYS2 environment: UCRT64 (recommended), MINGW64, CLANG64 or MSYS.
msystem = "UCRT64"

# Profiles are named ways to start a shell (see [[profiles]] at the end of this
# file). default_profile is what new panes run; leave it out to use `shell`.
# The first nine profiles open in a new tab with new_tab_profile_1 to
# new_tab_profile_9 or from the title bar menu, and `mittens --profile work`
# starts one.
# default_profile = "work"

# A file that is opened when mittens starts without --shell, --profile or
# --session. "layout.txt" reopens what save_layout (Ctrl+Shift+S) saved.
# startup_session = "layout.txt"

# Show the git branch of the folder a shell is in, in the title bar and on its
# tab. mittens only reads the .git/HEAD file for it; it never starts git.
git_branch = true

# bash, Git Bash and zsh: show the branch in the prompt, with icons in front of
# its name. The icons come from the icon font
# mittens carries; an emoji works too ("\U0001F419 \U0001F33F"). "" shows just the name. false leaves your prompt alone.
git_prompt = true
git_prompt_icons = "\uf113 \ue725"

# ---- Fonts -------------------------------------------------------------------

font_family = "Cascadia Mono"
# Fonts tried, in order, for characters font_family doesn't have. Icons
# (Nerd Font) and symbols already work: mittens carries its own icon font and
# also looks in Segoe UI Symbol, Segoe UI Emoji and the CJK fonts of Windows.
# fallback_fonts = ["Cascadia Code NF"]
font_size = 12.0        # points
# Draw emoji in color. false draws them in the color of the text.
color_emoji = true

# ---- Typography --------------------------------------------------------------

# Height of a line as a multiple of what the font asks for (0.8 to 2.5).
line_height = 1.0
# Extra pixels between letters; negative squeezes them together (-4 to 20).
letter_spacing = 0.0

# ---- Window ------------------------------------------------------------------

padding = 6             # pixels around the text
columns = 110           # starting window size, in cells
rows = 30

dark_title_bar = true

# The title bar: "hover" hides it until the pointer rests at the top edge of the
# window, the way Zen does; right click it for a menu. "native" always shows the
# usual Windows one. "none" removes it: right click for the menu, Alt+drag moves
# the window, Ctrl+Shift+, opens Settings.
title_bar = "hover"
# Milliseconds the pointer has to rest at the top edge before the bar slides in,
# so moving past the edge doesn't open it.
title_bar_delay = 100
# Milliseconds after the pointer leaves the bar before it slides away again.
title_bar_hide_delay = 250
# Milliseconds the bar takes to slide in or out; 0 shows and hides it at once.
title_bar_animation = 160

# The drop-down window, started with `mittens --dropdown`: false turns it off
# (--dropdown then opens a normal window). Then the key that calls it from any
# program, the share of the screen's height it takes (20 to 100), and the
# milliseconds it takes to slide (0 shows and hides it at once).
dropdown = true
dropdown_hotkey = "win+`"
dropdown_height = 50
dropdown_animation = 150

# How solid the window is, in percent (20 to 100). Below 100 you see what is
# behind it, text and all.
opacity = 100
# Make it fully solid while you are typing in it.
opaque_when_focused = false

# The tab bar at the top: "auto" shows it when there are two or more tabs.
# "always" or "never" to force it.
tab_bar = "auto"

# How much text in panes you are not typing in fades toward the background,
# from 0 (no fade) to 1 (invisible).
inactive_pane_dim = 0.25

# ---- Cursor ------------------------------------------------------------------

# "block", "beam" (a thin line) or "underline"
cursor_style = "beam"
# Width of the beam in pixels. 0 makes it half a cell wide.
cursor_thickness = 0

# Cursor trail, the smear kitty has: when the cursor jumps, a thin line
# stretches from where it was to where it is, then catches up. This is how
# long (milliseconds) the cursor must stay at its new place before the trail
# follows it, so programs that move the cursor around while redrawing don't
# smear. 0 turns the trail off.
cursor_trail = 3
# Seconds the front and the back of the trail take to catch up with the cursor.
cursor_trail_decay = [0.1, 0.4]
# Jumps of up to this many cells get no trail.
cursor_trail_start_threshold = 2
# How thick the trail is, in pixels. 0 makes it as big as the cursor, like kitty's.
cursor_trail_thickness = 2
# Color of the trail: "#rrggbb", or "cursor" to use the cursor color.
cursor_trail_color = "#ffffff"

# ---- Mouse and clipboard -----------------------------------------------------

# Select with the mouse (double click: a word, triple
# click: a line, ctrl+alt+drag: a rectangle, shift+click: extend), copy with
# ctrl+shift+c or ctrl+insert, paste with ctrl+shift+v, shift+insert or the
# middle button. ctrl+click opens a link. Programs that use the mouse
# themselves (nvim, tmux) get it instead; hold shift to select anyway.
#
# Copy to the clipboard as soon as the mouse button is let go.
copy_on_select = false
# What a right click does: "menu" (copy, paste, split, theme, settings...),
# "paste" (it copies the selection first, if there is one) or "none". In a
# program that uses the mouse, hold Shift.
right_click = "menu"
# A touchpad (or a fine wheel) moves the scrollback by pixels; false moves it
# by whole lines.
smooth_scroll = true

# ---- Terminal ----------------------------------------------------------------

scrollback = 10000      # lines kept above the screen
# Programs can put text on the clipboard with an escape code (OSC 52).
# "write" allows that, "read-write" lets them read it too, "off" neither.
osc52 = "write"
# When a program rings the bell: "flash" (flash the taskbar button while mittens
# isn't the window in front, and mark the tab with a "!" when the bell rang in
# a tab you are not looking at), "sound", "both" or "none".
bell = "flash"
# Lets programs ask for the kitty keyboard protocol (Ctrl+I apart from Tab,
# Shift+Enter, key releases). Off until you try it: see docs/kitty-keyboard.md.
kitty_keyboard = false

# ---- Renderer ----------------------------------------------------------------

# "auto" draws with the GPU (Direct3D 11) and falls back to GDI if that fails.
# "gpu" or "gdi" forces one.
renderer = "auto"

# ---- Colors ------------------------------------------------------------------

# A color theme: catppuccin-mocha, dracula, gruvbox-dark, kanagawa, nord,
# one-dark, rose-pine, solarized-dark, tokyo-night, and the light ones
# catppuccin-latte, gruvbox-light, one-light, solarized-light. Your own are
# files in a "themes" folder next to this file (themes\mine.toml is
# theme = "mine"). Leave it commented for mittens' own colors.
# theme = "catppuccin-mocha"

# Colors you set here go on top of the theme, one at a time. Whatever you leave
# out stays as the theme (or mittens) has it.
[colors]
# foreground = "#d8dee9"
# background = "#14161b"
# cursor     = "#ffffff"
# One color of the palette: color0 to color15
# (black, red, green, yellow, blue, magenta, cyan, white, then the bright ones).
# color1 = "#e06c75"
# Or all 16 together:
# palette = [
#   "#1d2027", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#c8ccd4",
#   "#5c6370", "#ef8189", "#a9d48a", "#f0d08f", "#7cc0f7", "#d68ef0", "#6fcbd6", "#ffffff",
# ]

# ---- Shortcuts ---------------------------------------------------------------

# Only the ones you want to change need to be here;
# "none" turns a default off. Defaults:
#   ctrl+shift+t new tab           ctrl+shift+w close pane   ctrl+shift+q close tab
#   ctrl+shift+d split right       ctrl+shift+e split down   ctrl+shift+enter split the longer way
#   ctrl+shift+arrows move focus   ctrl+shift+alt+arrows resize pane
#   ctrl+shift+z zoom pane         ctrl+tab / ctrl+shift+tab switch tab   alt+1..9 go to tab
#   ctrl+shift+m menu              ctrl+shift+, settings window
# Commands: new_tab close_pane close_tab split_right split_down split_auto
#   focus_left/right/up/down next_pane prev_pane resize_left/right/up/down
#   toggle_zoom next_tab prev_tab tab_1..tab_9 move_tab_left move_tab_right
#   copy paste select_all font_bigger font_smaller font_reset scroll_page_up scroll_page_down
#   toggle_tab_bar toggle_title_bar menu settings
[keys]
# "ctrl+shift+t" = "new_tab"
# "ctrl+shift+1" = "new_tab_profile_1"

# ---- Profiles ----------------------------------------------------------------

# Named ways to start a shell. Only `name` and `shell` are needed.
# [[profiles]]
# name  = "work"
# shell = "pwsh"                  # the same values as `shell` above
# cwd   = 'C:\work'               # the folder to start in
# env   = { EDITOR = "nvim" }     # extra environment variables
# title = "Work"                  # shown instead of the shell's name
# shell_args = ["-NoLogo"]        # unset: the arguments that suit the shell
# theme = "dracula"               # colors of this profile's panes only
#
# [[profiles]]
# name  = "zsh"
# shell = "zsh"
"##;
