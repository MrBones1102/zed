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
| 2026-12-10 | `v1.29.2` | `icon-simple.svg` at ≥ 800%: edges sharp | Pass | Sharp well past 1000%. |
| 2026-12-10 | `v1.29.2` | `diagram.svg` and `large-map.svg`: zoom and pan responsive | Pass | Debug build. `diagram.svg` re-renders in about 1 s; `large-map.svg` a little slower but usable. |
| 2026-12-10 | `v1.29.2` | `gradients-text.svg` (filter, mask, pattern): load and re-render | Pass after fix | First build took several seconds and spun up fans. Fixed by optimizing tiny-skia in dev builds and sizing the base layer to the pane. Benchmark of the same renders, before → after: base 5.6 s → 0.2 s, 1000% detail 4.5 s → 0.24 s (release: 0.15 s). |
| 2026-12-10 | `v1.29.2` | Zoom bar, shortcuts, fit-to-view | Pass | Controls confirmed working on `diagram.svg`. |
| 2026-12-10 | `v1.29.2` | Fit-to-window shows the whole image again | Pass | Fit-to-view also scales small SVGs up; the initial view does not (matches the image viewer). |
| | | PNG/JPEG in the image viewer behave as before | Pending | Image viewer code is unchanged; still check. |

## Sync to `v1.32.0` and release `lab-v1.32.0-1`

Checked on the release build (preview channel, auto-update off), from the packaged zip.

| Date | Base | Check | Result | Notes |
| --- | --- | --- | --- | --- |
| 2026-12-10 | `v1.32.0` | Release build and package | Pass | 34 min build; zip 127 MB. CLI reports `Zed preview`. |
| 2026-12-10 | `v1.32.0` | About Zed shows Zed Preview | Pass | |
| 2026-12-10 | `v1.32.0` | Auto-update can't replace the lab build | Pass | `ZED_UPDATE_EXPLANATION` compiled in, so background update polling is skipped. |
| 2026-12-10 | `v1.32.0` | Check for Updates shows the lab message | Fail (upstream bug, not fixed) | The dialog closes immediately on Windows: `auto_update::check` drops the prompt's receiver, and the Windows dialog closes when its receiver is dropped. Harmless; noted in the release notes. |
| 2026-12-10 | `v1.32.0` | `fixtures/fstrings.py` colors | Pass | |
| 2026-12-10 | `v1.32.0` | SVG zoom, pan, fit-to-view, sharpness | Pass | |
| | `v1.32.0` | SSH connect with the release build | Pending | Preview-channel remote server for 1.32.0 confirmed available from zed.dev. |
| | `v1.32.0` | PNG/JPEG in the image viewer behave as before | Pending | |
