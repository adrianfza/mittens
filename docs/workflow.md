# Workflow

How changes get into mittens. The short version is in `CONTRIBUTING.md` at the
root; this page is the reasoning and the setup.

## Rules

1. **Everything starts as an issue.** Bug, feature or task (the issue forms in
   `.github/ISSUE_TEMPLATE/` ask for the right things). An issue gets a type
   label (`type: bug`, `type: feature`, `type: task`), an area label, and a milestone.
2. **One branch per issue**, from `main`, named `<type>/<number>-<few-words>`,
   e.g. `fix/12-git-ps1-error` or `feat/18-title-bar`.
3. **Commits** use the conventional style: `feat:`, `fix:`, `docs:`, `test:`,
   `refactor:`, `chore:`. One idea per commit.
4. **Pull request** into `main` (the template asks for what changed, how it was
   tested, and `Closes #n`). CI must be green. The PR is **squash merged**, and the
   branch is deleted.
5. **`main` is protected.** No direct pushes, no force pushes, linear history,
   required checks `Format and tests`, `Windows build` and `Dependencies`,
   conversations resolved.
6. **Milestones** group issues by roadmap step (M2b, M3.5, M4, M5, M6); see the
   [roadmap](roadmap.md). A milestone is done when its issues are closed.

Issue "types" (the built-in Bug/Feature/Task field) exist only for
organization-owned repositories, so a personal repository uses the labels above
instead.

## Setting up the repository once

`scripts/github-setup.sh` does the settings that are tedious by hand. It needs
the GitHub CLI logged in (`gh auth login`) and the project already pushed to
`main`:

```sh
scripts/github-setup.sh                 # asks nothing; safe to run twice
ENFORCE_ADMINS=false scripts/github-setup.sh   # let the owner bypass the protection
```

It creates the labels, the milestones and the starter issues, sets the
repository to squash-merge only with branches deleted after the merge, and turns
on the branch protection above. The script is idempotent: what exists is left
alone.

## Keeping the repository clean

`scripts/check-tracked.sh` refuses what never belongs in the repository: build
output (a `target/` folder of a Cargo project), programs (`.exe`, `.pdb`),
archives (`.zip`, `.7z`), log files (`mittens.log` can hold what you typed),
`.env` files and any file over 2 MB (`MITTENS_MAX_FILE_KB` changes the limit).
With `--staged` it looks only at what the next commit adds, and it also refuses a
commit that deletes more than 25 files (`MITTENS_MAX_DELETED` changes that;
`MITTENS_ALLOW_DELETE=1` allows it once). A commit like that is what a missing
folder looks like to git.

Two places run it: the pre-commit hook in `scripts/hooks/` (turn it on once in
every clone with `git config core.hooksPath scripts/hooks`) and the first CI job.
`git commit --no-verify` skips the hook, but CI cannot be skipped, and the
required checks on `main` mean that a commit that broke the project cannot be
merged at all. `tests/hygiene.rs` tests the script and the hook against real
repositories.

## Documenting

Docs are part of the change. A pull request that changes a setting, a shortcut or
a behavior changes the page in `docs/` that describes it. `tests/docs.rs` fails if
a setting or a command is missing from the docs.
