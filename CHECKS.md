# Acceptance checks

Record a row for each feature before it merges into `lab/main`, and again after every sync.
Fixtures live in `fixtures/` (run `python fixtures/svg/make_large.py` once for the large SVG).

## Baseline build

| Date | Base | Platform | Result | Notes |
| --- | --- | --- | --- | --- |
| 2026-12-09 | `v1.29.2` | Windows 10 19045, VS 2022 17.14 (MSVC 14.44), SDK 26100 | `cargo build` passes | Debug build. Bundled conpty/OpenConsole copy warnings; falls back to system conpty. Launches with `--user-data-dir` (isolated settings). |

## Feature 1: f-string highlighting (`feat/fstring-highlight`)

| Date | Base | Check | Result | Notes |
| --- | --- | --- | --- | --- |
| 2026-12-09 | `v1.29.2` | Baseline: expressions inside `{}` already highlighted; `!r`, `=`, format specs in plain text color; `{{ }}` and prefix in string color | Gap confirmed | One Dark. Expression highlighting needed no change. |
| 2026-12-09 | `v1.29.2` | `fixtures/fstrings.py`: `!r`, `=`, format specs in `string.special`; `{{ }}` in `string.escape`; expressions and braces unchanged | Pass | One Dark, pixel-count comparison of before/after screenshots. |
| | | Plain, raw and byte strings unchanged (before/after on a real Python project) | Pending | Rules only match f-string nodes; still check on real code. |
| — | — | `f`/`rf` prefix colored separately | Not done | Grammar puts prefix and quote in one `string_start` token; needs a grammar change. |

## Feature 2: SSH settings entry points (`feat/ssh-settings-entry`)

| Date | Base | Check | Result | Notes |
| --- | --- | --- | --- | --- |
| | | One click from the SSH dropdown opens settings.json at `ssh_connections` | | |
| | | Server options opens settings.json at the correct entry (test all 3 in `fixtures/ssh-config-sample.json`) | | |
| | | Existing SSH connections still connect | | |

## Feature 3: SVG zoom and pan (`feat/svg-zoom`)

| Date | Base | Check | Result | Notes |
| --- | --- | --- | --- | --- |
| | | `icon-simple.svg` at ≥ 800%: edges sharp | | |
| | | `diagram.svg` and `large-map.svg`: zoom and pan responsive | | re-render times: |
| | | Fit-to-window restores the original view exactly | | |
| | | PNG/JPEG in the image viewer behave as before | | |
