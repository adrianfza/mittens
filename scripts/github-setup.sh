#!/usr/bin/env bash
# Sets up the GitHub side of the project: labels, milestones, a first set of
# issues, repository settings and the protection of the main branch.
#
# You need the GitHub CLI, signed in once:
#     winget install GitHub.cli      (Windows)
#     gh auth login
# and the project already pushed to main. Run it from Git Bash:
#     scripts/github-setup.sh                 # adrianfza/mittens
#     scripts/github-setup.sh owner/other     # another repository
#
# It can be run again at any time: labels are updated, milestones and issues
# that exist are skipped, and the protection is set to the same rules.
# ENFORCE_ADMINS=false scripts/github-setup.sh   lets you (the owner) push to
# main directly in an emergency. By default the rules apply to you too.
set -euo pipefail

REPO=${1:-adrianfza/mittens}
ENFORCE_ADMINS=${ENFORCE_ADMINS:-true}

command -v gh >/dev/null || { echo "gh is not installed: winget install GitHub.cli"; exit 1; }
gh auth status >/dev/null 2>&1 || { echo "not signed in: run gh auth login"; exit 1; }
echo "Setting up $REPO"

# ---------------------------------------------------------------- labels
# GitHub's "issue types" only exist for organizations, so the type of an issue
# is a label that starts with "type:". The templates add them.
label() { gh label create "$1" --repo "$REPO" --color "$2" --description "$3" --force >/dev/null; echo "  label $1"; }

echo "Labels"
label "type: bug"            d73a4a "Something doesn't work"
label "type: feature"        a2eeef "Something new"
label "type: task"           7057ff "Planned work: refactor, tests, tooling"
label "type: docs"           0075ca "Documentation only"
label "area: renderer"       1d76db "GPU / GDI drawing, fonts, colors"
label "area: terminal"       0e8a16 "Parsing, scrollback, selection, protocols"
label "area: input"          fbca04 "Keyboard, mouse, clipboard"
label "area: window"         c5def5 "Window, title bar, tabs, splits"
label "area: config"         bfd4f2 "config.toml, shortcuts, themes"
label "area: shell"          5319e7 "Shell detection, MSYS2, ConPTY"
label "area: tests"          c2e0c6 "Tests, Wine screenshots, CI"
label "area: install"        f9d0c4 "Installer and packaging"
label "priority: high"       b60205 "Do this first"
label "priority: low"        e4e669 "Nice to have"
label "status: needs triage" ededed "Not looked at yet"
label "status: blocked"      000000 "Waiting for something else"

# ---------------------------------------------------------- repo settings
echo "Repository settings"
# One commit per pull request on main, and merged branches go away by themselves.
gh repo edit "$REPO" \
  --enable-issues \
  --enable-squash-merge --enable-merge-commit=false --enable-rebase-merge=false \
  --delete-branch-on-merge >/dev/null
echo "  squash merge only, branches deleted after merge"

# ------------------------------------------------------------- milestones
EXISTING_MILESTONES=$(gh api "repos/$REPO/milestones?state=all&per_page=100" --jq '.[].title' || true)
milestone() {
  if grep -Fxq "$1" <<<"$EXISTING_MILESTONES"; then echo "  milestone $1 (exists)"; return; fi
  gh api "repos/$REPO/milestones" -f title="$1" -f description="$2" >/dev/null
  echo "  milestone $1"
}

echo "Milestones"
milestone "M2b · Mouse and clipboard" "Selection, copy and paste, mouse reports for nvim, links, OSC 52, focus events, smooth scrolling."
milestone "M3.5 · Structure and docs" "Settings and shortcuts as separate classes, backend separated from the window, docs in markdown."
milestone "M4 · Window and looks"     "Hidden title bar with hover, its menu, themes, live config reload, shell profiles."
milestone "M5 · Installer"            "Inno Setup installer with a shell picker that sets up MSYS2 and zsh."
milestone "M6 · Kitty protocols"      "Kitty keyboard protocol and kitty graphics protocol, DirectWrite color emoji."

# ----------------------------------------------------------------- issues
EXISTING_ISSUES=$(gh issue list --repo "$REPO" --state all --limit 1000 --json title --jq '.[].title' || true)
# issue <title> <milestone> <labels> <body>
issue() {
  if grep -Fxq "$1" <<<"$EXISTING_ISSUES"; then echo "  issue \"$1\" (exists)"; return; fi
  gh issue create --repo "$REPO" --title "$1" --milestone "$2" --label "$3" --body "$4" >/dev/null
  echo "  issue $1"
}

# done_issue <title> <milestone> <labels> <body>: work that is already in the
# first import of the project. It is created and closed straight away, so the
# milestone shows what was done and the history is in one place.
done_issue() {
  if grep -Fxq "$1" <<<"$EXISTING_ISSUES"; then echo "  issue \"$1\" (exists)"; return; fi
  local url
  url=$(gh issue create --repo "$REPO" --title "$1" --milestone "$2" --label "$3" --body "$4")
  gh issue close "$url" --repo "$REPO" --reason completed \
    --comment "Done before the repository was created; it is in the first commit. Docs: docs/index.md." >/dev/null
  echo "  issue $1 (closed, done)"
}

echo "Issues"
issue "feat: smooth (pixel) scrolling" "M2b · Mouse and clipboard" "type: feature,area: input,priority: low" "Scroll the scrollback by pixels with the wheel and touchpad instead of whole lines.

- [ ] Keep a pixel offset next to the line offset
- [ ] Draw the partial line at the top
- [ ] Config option \`smooth_scroll\` (default on)

kitty: \`pixel_scroll\` is not there, but its touchpad scrolling is pixel based."

issue "feat: underline the link under the pointer while Ctrl is held" "M2b · Mouse and clipboard" "type: feature,area: input,priority: low" "Ctrl+click opens a link and the pointer turns into a hand, but the link itself is not marked.

- [ ] Find the link under the pointer when Ctrl is pressed or the pointer moves
- [ ] Draw an underline under the whole link (it can wrap over lines)
- [ ] Remove it when Ctrl is released"

issue "task: try mouse, selection and OSC 52 on a real Windows PC" "M2b · Mouse and clipboard" "type: task,area: tests,priority: high" "The logic is tested and the screenshots match under Wine, but Wine has no real shell behind the pane.

- [ ] nvim with \`:set mouse=a\`: click, drag, scroll, split resize
- [ ] tmux and htop with the mouse
- [ ] Drag-select, double click, triple click, Ctrl+Alt rectangle, Shift+click
- [ ] Copy with Ctrl+Shift+C and paste with Ctrl+Shift+V, right click, middle click
- [ ] OSC 52: \`printf '\\e]52;c;%s\\a' \$(printf hello | base64)\` puts hello on the clipboard
- [ ] Add what is worth keeping to \`tests/windows/smoke.ps1\`"

done_issue "task: split Config into setting groups and a shortcuts class" "M3.5 · Structure and docs" "type: task,area: config,priority: high" "One class per kind of setting (fonts, typography, colors, window, cursor, mouse, shell) and one for shortcuts, like kitty's \`kitty.conf\` sections.

- [x] Study how kitty groups its options (\`kitty/options/definition.py\`)
- [x] \`FontSettings\`, \`ColorSettings\`, \`WindowSettings\`, \`CursorSettings\`, \`MouseSettings\`, \`ShellSettings\`
- [x] \`Shortcuts\` (what \`[keys]\` is now)
- [x] The \`config.toml\` file keeps working (same names)
- [x] Tests for every group"

done_issue "task: separate the terminal core (backend) from the window (UI)" "M3.5 · Structure and docs" "type: task,area: terminal,area: window,priority: high" "The core (terminal, selection, layout, keymap, config) must not know about Windows, and the window must only draw and forward messages.

- [x] List what \`src/win/app.rs\` still decides by itself
- [x] Move tab/pane state and commands into the library (\`Session\`)
- [x] The window sends events in and draws what it gets back
- [x] Describe the split in \`docs/architecture.md\`"

done_issue "docs: write docs/ in markdown, like nvim's help" "M3.5 · Structure and docs" "type: docs,priority: high" "Everything mittens does is explained in \`docs/\`, one topic per file, easy to search.

- [x] \`docs/index.md\` with a table of contents
- [x] One file per area: configuration, shortcuts, mouse, cursor trail, shells, architecture, testing, workflow
- [x] Every option in \`config.toml\` appears in the docs
- [x] A check in CI that every command and option is documented"

done_issue "feat: hide the title bar and show it on hover (like Zen)" "M4 · Window and looks" "type: feature,area: window,priority: high" "The window has no title bar until the pointer rests at the top edge for a moment. Moving across it quickly must not open it.

- [x] Borderless window that still resizes, snaps and keeps its shadow
- [x] Hover delay (config \`title_bar_delay\`, default 350 ms) and a wait before it hides (\`title_bar_hide_delay\`, 600 ms)
- [x] Minimize, maximize and close buttons, drag to move, double click to maximize
- [x] Config \`title_bar = \"hover\" | \"native\"\`"

done_issue "feat: right click on the title bar opens a menu with a few options" "M4 · Window and looks" "type: feature,area: window" "A window menu like Git Bash's: Restore, Move, Size, Minimize, Maximize, Copy title, Options, New window, Close, plus a few simple settings (tab bar, font size, cursor trail, title bar mode).

- [x] Native popup menu
- [x] Changes apply at once and are written to the config
- [x] \"Options…\" opens the config file"

issue "task: try the hidden title bar on a real Windows PC" "M4 · Window and looks" "type: task,area: window,priority: high" "The behavior is tested under Wine, which has no window manager. Things only a real Windows shows:

- [ ] The window keeps its shadow and rounded corners (Windows 11) without a frame
- [ ] Resize from every edge and corner; the cursor changes
- [ ] Drag by the bar, snap to an edge or corner, double click to maximize and restore
- [ ] Maximized: nothing hangs over the edge of the screen, with the taskbar at any side and auto-hidden
- [ ] Two monitors with different DPI: the bar and the resize border keep their size
- [ ] Switching \`title_bar\` from the menu while running
- [ ] If something is wrong, \`title_bar = \"native\"\` is the way out; note what it was"

issue "feat: slide the title bar in and out" "M4 · Window and looks" "type: feature,area: window,priority: low" "Like Zen, the bar slides down instead of appearing at once. It is a terminal row drawn over the first row, so move its origin a few pixels per frame over about 120 ms (and skip it when the user turned animations off in Windows)."

issue "feat: Windows 11 snap layouts on the maximize button" "M4 · Window and looks" "type: feature,area: window,priority: low" "Hovering the maximize button of a native window shows the snap layouts flyout (\`HTMAXBUTTON\`). The bar's buttons are drawn and handled by mittens, so the flyout doesn't show. Answer \`WM_NCHITTEST\` with \`HTMAXBUTTON\` over the button and keep the hover and press look working from the non-client messages."

issue "feat: themes" "M4 · Window and looks" "type: feature,area: config" "Ship a few themes and let \`theme = \"name\"\` pick one (kitty's \`themes/\`)."

issue "feat: reload the config while running" "M4 · Window and looks" "type: feature,area: config" "Watch \`config.toml\` and apply changes without restarting; show the error in the window when the file is wrong."

issue "feat: shell profiles" "M4 · Window and looks" "type: feature,area: shell" "Named profiles (shell, arguments, folder, colors) and a menu or shortcut to open a tab with one."

issue "feat: installer with a shell picker" "M5 · Installer" "type: feature,area: install,priority: high" "Inno Setup installer. The user picks the shells; it sets up MSYS2 with zsh and pacman when asked.

- [ ] Detect installed shells and offer the missing ones
- [ ] Install MSYS2 and zsh unattended
- [ ] Start menu entry, \"Open mittens here\" in Explorer
- [ ] Per-user install without admin rights"

issue "feat: DirectWrite color emoji" "M6 · Kitty protocols" "type: feature,area: renderer" "Draw emoji in color (COLR/CBDT) through DirectWrite in both renderers."

issue "feat: kitty keyboard protocol" "M6 · Kitty protocols" "type: feature,area: input" "Disambiguate keys (Ctrl+I vs Tab, Ctrl+Shift+letters) for programs that ask with \`CSI > 1 u\`."

issue "feat: kitty graphics protocol" "M6 · Kitty protocols" "type: feature,area: renderer,area: terminal" "Show images in the terminal (\`kitten icat\`, yazi, nvim image plugins)."

# ------------------------------------------------------ branch protection
echo "Protecting main"
gh api -X PUT "repos/$REPO/branches/main/protection" --input - >/dev/null <<JSON
{
  "required_status_checks": { "strict": false, "contexts": ["Format and tests", "Windows build", "Dependencies"] },
  "enforce_admins": $ENFORCE_ADMINS,
  "required_pull_request_reviews": { "required_approving_review_count": 0, "dismiss_stale_reviews": true },
  "restrictions": null,
  "required_linear_history": true,
  "required_conversation_resolution": true,
  "allow_force_pushes": false,
  "allow_deletions": false
}
JSON
echo "  main needs a pull request and green checks; no force pushes; linear history"

echo "Done. Open https://github.com/$REPO/issues"
