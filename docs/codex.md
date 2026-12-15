# Working with Codex

The project is set up so that an AI assistant such as Codex (the free OpenAI account works)
can take a small task and do it well. The rules it has to follow are in
[AGENTS.md](../AGENTS.md), which Codex reads by itself. This page is for you: how to give it a
task, and how to check what it did.

## Giving it a task

1. Open a terminal in the project folder and start Codex there.
2. Paste the **standing prompt**, [codex-prompt.txt](codex-prompt.txt): it says what to read
   first, what it must not touch, how to check its work and how to report. Add a short
   **task** under it (see below). Every batch of work from Claude comes with a ready file,
   `CODEX-PROMPT-<n>.txt`, which is the standing prompt plus the next suitable task.
3. Let it write its plan first. If the plan is wider than the task, say so before it edits.

A good task is one problem, a few files, and a result you can check. A task looks like this:

```text
TASK: <one sentence>
Branch: <type>/<name>
Files you may change: <list>
Do not change: <list>
Done when: <what you can see or run to know it is done>
```

Free accounts have a usage limit, so small tasks that finish are better than big ones that run
out half way. Do not give it two tasks in one session.

## Checking what it did

Do this before you merge anything it made:

1. `git status` and `git diff --stat`: only the files the task allowed, and nothing else.
2. Run the three checks yourself (they are the same as in the CI):
   `cargo fmt --all --check`, `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`.
3. Read the diff. Be suspicious of: tests that cannot fail, comments that repeat the code,
   `#[allow]`, deleted tests, changed fixtures, new dependencies.
4. For anything you can see (a window, the title bar, colors), try it by hand. The report says what
   it could not check.
5. Open a pull request from its branch, link the issue, wait for the CI, then merge.

If it did something you did not ask for, throw the branch away (`git switch main`,
`git branch -D <branch>`) and give it a narrower task.

## Why the rules are like this

- It works on **a branch** and does not commit: you decide what goes into the project.
- It **does not touch the fixtures, the installer or the workflows**: those break in ways the
  tests find late.
- It **never opens `mittens.log`**: that file has everything you typed, passwords included, and
  must not be sent to any AI service (see [privacy](privacy.md)).
- It **says what it did not verify**: an assistant that only says "done" hides the part you
  have to check.
