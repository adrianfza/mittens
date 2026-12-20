# Instructions for AI coding assistants

mittens is a fast, private terminal for Windows, written in Rust. This file is
for assistants such as Codex or Claude Code working in the repository. People:
read [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/index.md](docs/index.md).

## Priorities, in this order

1. **Privacy.** No network access, telemetry, update checks or analytics in the
   program, ever. Nothing the user types may be written anywhere unless they
   passed `--log`. Don't add dependencies that phone home.
2. **Speed.** Startup and key-to-screen latency are the product. Don't add work
   to the startup path or to the frame loop without measuring (`mittens --bench`).
   Don't add a scripting language or a runtime.
3. **Correctness**, then **clear code**, then features.

## Layout

- `src/` without `win/`: the library. It must not use Windows APIs, and it is
  tested on any OS. Put logic here whenever you can.
- `src/win/`: the window, ConPTY and the renderers. Windows only.
- `docs/`: the manual. A change to a setting or command changes the docs in the
  same pull request; `tests/docs.rs` fails if you forget.
- `installer/mittens.iss`: the Inno Setup script. It can't be built off Windows;
  `tests/installer.rs` checks it against the program. Don't add network use to it
  that is on by default.
- `.gitattributes` and `tests/fixtures/*.ans`: **don't touch.** The fixtures are
  raw terminal output whose CR LF line ends matter; an editor or tool that
  "normalizes" them breaks the screen tests (this already happened once).

## Before you finish, run all of these (the CI runs the same)

```sh
cargo fmt --all --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings          # on Windows
cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings   # elsewhere
```

## Rules

- Work on a branch (`feat/...`, `fix/...`, `docs/...`), never on `main`. One
  problem per branch, one pull request per branch, linked to an issue.
- Don't commit secrets, `.env` files, logs (`mittens.log`), or `target/`.
- **No comments that say what the code does.** Name things so it reads without
  them. A comment is for what the code can't show: a workaround, a hazard, a
  `// SAFETY:` line on `unsafe`. One-line `///` on public items is fine. What a
  file is for and how the parts fit goes in `docs/` (see `docs/internals.md`).
- Don't change `tests/fixtures/*.ans` unless you mean to: they are raw terminal
  output and their CR LF bytes matter (`.gitattributes` protects them).
- Golden files (`tests/golden/`) are updated with `UPDATE_GOLDEN=1 cargo test`,
  and the diff has to be read before committing.
- New settings: add them with the `settings!` macro in the right group under
  `src/config/`, mention them in `src/config/template.rs` and
  `docs/configuration.md`. New commands: `src/keymap.rs` and `docs/shortcuts.md`.
- Keep changes small. Say what you could not test (for example, anything that
  needs a real Windows PC).

## Specialists

`.codex/agents/` (Codex) and `.claude/agents/` (Claude Code) define the same five
specialists: **analyst** (turns an idea into a small task), **designer** (how it should
work), **builder** (writes one agreed task), **reviewer** (independent review) and
**verifier** (runs the checks, proposes what else to test). Only the builder edits files.
Answer small things yourself. Hand a bounded question to one specialist when it saves
work, with the paths, the limits and the result that is needed, and never run more than
two at a time. A specialist that wrote code reports four things: the branch name, the
files changed, the checks run with their results, and a commit message.

## Active Workflow Conventions
- Default to `mattpocock/skills` (`/tdd`, `/to-spec`) for incremental feature tickets.
- Use `gstack` (`/plan-eng-review`, `/review`) only for major architectural changes or pre-merge audits.
- Never invoke multiple overlapping `/review` or `/plan` skills in the same session.
