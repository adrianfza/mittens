# Releasing

A release is a git tag. Pushing the tag starts the **Release** workflow
(`.github/workflows/release.yml`), which builds everything on a Windows runner
and leaves a **draft** GitHub release for you to look at before anyone sees it.

## What a release contains

| File | What it is |
|---|---|
| `mittens-setup-<version>.exe` | The installer (see [The installer](installer.md)) |
| `mittens-<version>-windows-x64.zip` | `mittens.exe`, the README, the docs and `get-conpty.ps1`: unzip anywhere, no installer |
| `SHA256SUMS.txt` | The SHA-256 of both files, so a download can be checked |

The release notes are generated from the merged pull requests.

## Making one

1. Everything for the release is merged and CI on `main` is green.
2. Raise `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, and
   merge that as its own pull request (`chore: release 0.2.0`). The installer
   takes its version from the same line, so they cannot disagree.
3. Tag the merged commit and push the tag:

   ```
   git switch main && git pull
   git tag v0.2.0
   git push origin v0.2.0
   ```

   The workflow stops if the tag is not `v` plus the version in `Cargo.toml`, or
   if the tagged commit is not on `main`.
4. Open **Actions → Release** and wait for the green check. A **draft** appears
   under **Releases**.
5. Install it from the draft on a PC (or in Windows Sandbox) before you publish:
   the installer has never been through a real run yet. Edit the notes if you
   like, then **Publish release**.

A version with a dash (`0.3.0-rc1`) is marked as a pre-release.

## Trying the workflow without a release

**Actions → Release → Run workflow** builds the same files and keeps them as a
download of the run for 14 days; it creates no release and needs no tag.

## Good to know

- The workflow uses no third-party action for the release itself: the build
  steps use GitHub's own actions and the Rust toolchain action CI uses, and the
  draft is created with the `gh` command that is already on the runner.
- Nothing is signed yet, so Windows SmartScreen may say "unknown publisher" the
  first time. Signing needs a certificate, which is a decision and a cost; the
  checksums are what you can verify until then:

  ```
  Get-FileHash .\mittens-setup-0.2.0.exe -Algorithm SHA256
  ```
- The release build starts from an empty cache on purpose, so a release never
  carries something left over from an earlier build.
