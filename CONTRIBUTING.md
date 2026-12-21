# Working on mittens

Every change starts as an issue, is made on its own branch, and reaches `main`
through a pull request. `main` is protected, so nothing else can get there.

```
issue ──▶ branch ──▶ commits ──▶ pull request ──▶ checks pass ──▶ squash merge ──▶ branch deleted
```

## 1. The issue

- Open it from the templates: **Bug report**, **Feature request** or **Task**.
  Blank issues are switched off on purpose.
- The template adds a **type** label (`type: bug`, `type: feature`, `type: task`,
  `type: docs`). GitHub's own "issue types" exist only for organizations, so a
  label does that job here.
- Add an **area** label (`area: renderer`, `area: input`, `area: window`, ...)
  and, if it matters, a **priority** label.
- Give it a **milestone**. A milestone is a release goal (`M2b · Mouse and
  clipboard`, `M4 · Window and looks`, ...). The list is in the roadmap in
  [README.md](README.md#roadmap) and in `scripts/github-setup.sh`.
- One problem per issue. If a task has several parts, make them checkboxes in
  the issue, or split them into smaller issues.

## 2. The branch

Branch from an up-to-date `main`, one branch per issue:

```sh
git switch main && git pull
git switch -c feat/12-hidden-title-bar
```

Name: `<type>/<issue number>-<few-words>`

| prefix      | for                                   |
|-------------|---------------------------------------|
| `feat/`     | something new                         |
| `fix/`      | a bug                                 |
| `refactor/` | same behavior, better structure       |
| `docs/`     | documentation only                    |
| `test/`     | tests only                            |
| `chore/`    | build, CI, tooling                    |

## 3. The commits

Small commits that each build and pass the tests. Start the message with the
same prefix as the branch, in the imperative:

```
feat: show the title bar after a hover delay
fix: keep the selection when the screen scrolls
docs: explain the cursor trail options
```

Explain *why* in the body when it isn't obvious.

## 4. The pull request

- Push the branch and open a pull request. The template asks what changed, which
  issue it closes (`Closes #12`), how it was checked and for screenshots of
  anything visible.
- The title is written like a commit message (`feat: ...`), because it becomes
  the commit on `main`.
- Link the milestone and labels from the issue.
- CI runs **Format and tests** (Linux), **Windows build** (clippy with warnings
  as errors, the tests, a release build whose `mittens.exe` is attached to the
  run) and **Dependencies** (`cargo deny`: no network crates, no known
  advisories). All must be green.
- Answer every review comment (the conversation must be resolved).
- Merge with **Squash and merge**. The branch is deleted automatically and the
  issue closes by itself.

### Releases

A release is a tag, built by the **Release** workflow into a draft you publish by
hand. See [Releasing](docs/releasing.md).

### Rules on `main`

These are set by `scripts/github-setup.sh` and apply to everyone, the owner too:

- changes only through a pull request
- the checks **Format and tests**, **Windows build** and **Dependencies** must pass
- no force pushes, no deleting the branch
- linear history (squash merges only)

## 5. Before you commit and push

Turn on the commit check once in every clone:

```sh
git config core.hooksPath scripts/hooks
```

It refuses a commit that adds build output (`target/`), programs, archives, logs,
`.env` files or files over 2 MB, or that deletes more than 25 files. Always read
`git status` before you commit: a long list of `deleted:` lines means a folder is
missing, and that is the moment to stop. See [Keeping the repository
clean](docs/workflow.md#keeping-the-repository-clean).

Before you push:

```sh
cargo fmt --all
cargo clippy --all-targets
cargo test
```

For anything that changes how the window looks, also run the screenshot tests
(they need Wine, see [tests/README.md](tests/README.md)) or try the build on
Windows with `tests/windows/smoke.ps1`. If a picture changes on purpose, update
the references with `UPDATE=1 tests/wine/run.sh` and look at them in the pull
request.

Anything you can see or configure is written down in [docs/](docs/index.md) in
the same pull request.

## Line endings

`.gitattributes` decides them, so you don't have to: text files are LF on every
system, and `tests/fixtures/` is never touched (those files need their CR LF).
If `cargo test` says a fixture "has lines but no carriage returns", restore it
with `git checkout -- tests/fixtures`.

## First time setup of the repository

1. Put the project in the repository and push it to `main` once, while it is
   still unprotected:
   ```sh
   git add . && git commit -m "chore: add the project" && git push origin main
   ```
2. Install the GitHub CLI and sign in: `winget install GitHub.cli`, then
   `gh auth login`.
3. Run `scripts/github-setup.sh` from Git Bash. It creates the labels,
   milestones and a first set of issues, turns on squash merging and protects
   `main`. You can run it again whenever you change it.
4. From now on: issue, branch, pull request.
