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
   required checks `Format and tests` and `Windows build`, conversations resolved.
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

## Documenting

Docs are part of the change. A pull request that changes a setting, a shortcut or
a behavior changes the page in `docs/` that describes it. `tests/docs.rs` fails if
a setting or a command is missing from the docs.
