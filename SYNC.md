# Keeping the lab fork up to date

Run this when Zed publishes a new stable release (roughly weekly), or before cutting a
lab release. Allow an afternoon. If a sync takes longer than that, the lab patches have
drifted too far: stop and make them smaller before continuing.

All commands run in Git Bash from the repo root (`C:\Users\James\Documents\GitHub\zed`).
Build commands run in PowerShell (see step 6).

## Branches

| Branch | What it is | Rule |
| --- | --- | --- |
| `main` | Mirror of upstream `main` | Never commit here. Fast-forward only. |
| `lab/main` | What the lab builds and ships | Upstream stable tags and finished features are merged here. |
| `feat/<name>` | One feature in progress | Branched from `lab/main`, merged back with `--no-ff` when its checks pass. |

We follow upstream's **stable tags** (for example `v1.32.0`), not upstream `main`. Stable
tags live on upstream's release branches, not on `main`, so merging `main` would pull in
unreleased code.

## Steps

### 1. Start clean

```bash
git switch lab/main
git status            # must show nothing to commit (untracked screenshots are fine)
git pull              # pick up anything pushed from another machine
```

### 2. Fetch upstream and find the newest stable tag

```bash
git fetch upstream --tags
git tag -l "v*" --sort=-v:refname | grep -v -- -pre | head -3
cat LAB_BASE.md       # the tag we're on now
```

The first line of the tag list is the newest stable release. If it matches `LAB_BASE.md`,
there is nothing to do: stop here.

### 3. Update the `main` mirror (optional, keeps GitHub tidy)

```bash
git switch main
git merge --ff-only upstream/main
git push
git switch lab/main
```

If `--ff-only` fails, someone committed to `main` by mistake. Don't force anything: ask
before fixing it.

### 4. Merge the new stable tag into `lab/main`

Replace `vX.Y.Z` with the tag from step 2.

```bash
git merge --no-ff vX.Y.Z -m "Merge upstream vX.Y.Z into lab/main"
```

If Git reports conflicts:

1. `git status` lists the conflicted files.
2. Files the lab changes, and what to keep:

   | File | Lab change | Resolve by |
   | --- | --- | --- |
   | `crates/grammars/src/python/highlights.scm` | f-string captures after the `(interpolation ...)` block | Take upstream's version, then re-add the lab block |
   | `crates/gpui/src/svg_renderer.rs` | `ParsedSvg::size`, `render_parsed_region` | Take upstream's version, then re-add the two functions |
   | `crates/svg_preview/src/svg_preview_view.rs`, `crates/svg_preview/Cargo.toml` | Zoom and pan | Keep the lab version, then apply upstream's change on top |
   | `Cargo.toml` | Two `tiny-skia` lines in `[profile.dev.package]` | Take upstream's version, then re-add the two lines |
   | `Cargo.lock` | Generated | Take upstream's version (`git checkout --theirs Cargo.lock`); the build in step 6 fixes it |

3. After fixing each file: `git add <file>`. When none are left: `git commit` (keep the
   default message).
4. To give up and start over: `git merge --abort`.

### 5. Bring any unfinished feature branches up to date

Merged features are already part of `lab/main`, so this only applies to `feat/*` branches
that haven't been merged yet:

```bash
git branch --no-merged lab/main      # lists unfinished feature branches
git switch feat/<name>
git rebase lab/main                  # fix conflicts the same way as step 4, then: git rebase --continue
git push --force-with-lease          # rebasing rewrites the branch, so a plain push is refused
git switch lab/main
```

Do one branch at a time and build after each.

### 6. Build

In PowerShell:

```powershell
$vs="C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools"
Import-Module "$vs\Common7\Tools\Microsoft.VisualStudio.DevShell.dll"
Enter-VsDevShell -VsInstallPath $vs -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
cd C:\Users\James\Documents\GitHub\zed
cargo build
```

Close any running test build first, or the build fails with "Access is denied" on `zed.exe`.

If the build fails on something unrelated to the lab changes, check
`docs/src/development/windows.md`: upstream sometimes raises the required Visual Studio or
Windows SDK version (see `RECON.md` for the last two times).

### 7. Run the acceptance checks

```
target\debug\zed.exe --user-data-dir C:\Users\James\zed-lab-data fixtures
```

Go through every table in `CHECKS.md` and add a row per check with today's date and the new
tag. Things to look at:

- `fixtures/fstrings.py`: `!r`, format specs and `{{ }}` keep their own colors.
- `fixtures/svg/`: zoom, pan, fit-to-view, sharp at high zoom.
- A PNG or JPEG still opens normally.

If a feature broke, fix it on a new `feat/<name>-fix` branch before releasing.

### 8. Record and push

Update `LAB_BASE.md` with the new tag, its commit (`git rev-parse vX.Y.Z^{commit}`), and
today's date. Then:

```bash
git add LAB_BASE.md CHECKS.md
git commit -m "lab: sync to upstream vX.Y.Z"
git push
```

### 9. Release (optional)

If the checks pass and the lab should get this version, follow "Making a lab release"
below.
