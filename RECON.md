# Phase 0 reconnaissance (base: `v1.29.2`)

## 1. Python f-string highlighting

- Grammar: `tree-sitter-python = "0.25"` (workspace `Cargo.toml`). It already parses
  f-strings into separate nodes: `string_start`, `string_content`, `interpolation`
  (with `expression`, `type_conversion` for `!r`, `format_specifier` for `:>10`), `string_end`.
- Highlight query: `crates/grammars/src/python/highlights.scm`.
  - Line 23: `(string) @string` covers the whole f-string, interpolations included.
  - Lines 174–176: `(interpolation "{" @punctuation.special "}" @punctuation.special) @embedded`.
  - Not captured: `type_conversion` (`!r`), `format_specifier` (`:>{width}`), and the
    string prefix (`f`, `rf`).
- **Conclusion:** no grammar change is needed. The fix is a query-only change (plus possibly
  theme keys). **Not yet verified at runtime.** Hypothesis: identifiers inside `{...}` get
  `@variable`, which most themes leave unstyled, so they fall back to the enclosing string
  color. Confirm with `fixtures/fstrings.py` once a build runs.

## 2. SSH settings entry points

- Settings model: `crates/recent_projects/src/remote_connections.rs:29`
  (`RemoteSettings.ssh_connections: ExtendingVec<SshConnection>`), built from
  `settings.remote.ssh_connections` (line 116).
- Remote picker / dropdown: `crates/recent_projects/src/remote_servers.rs`
  - `enum RemoteMatch` at line 812 (`AddServer`, `AddWsl`, `AddDevContainer`,
    `ViewServerOptions { server }`, ...). Matches are pushed around line 905.
  - Confirm handlers: line 1148 (`AddServer`), 1163 (`AddWsl`), 1232 (`ViewServerOptions` →
    `view_server_options((index, connection), ..)`, defined at line 1740).
  - Rendering: `render_match` at line 1252. "Connect SSH Server" is line 1267, "Add WSL Distro"
    line 1273, the cog "View Server Options" line 1278.
  - Server-options dialog: `render_view_options` (line 2582) → `render_edit_ssh` (line 2747).
    Rows: Edit Nickname, Copy Server Address, Remove Server, Go Back. Each row is a
    `NavigableEntry`, so adding one also means bumping the entry count in `ViewServerOptionsState`.
  - Settings writes: lines ~1904, 2056, 2089, 2131 (`update_settings_file` on `ssh_connections`).
- Open settings: `zed_actions::OpenSettingsFile` (`crates/zed_actions/src/lib.rs:46`), handled by
  `open_settings_file` in `crates/zed/src/zed.rs:2737`. `zed::OpenSettingsAt { path }` opens the
  **graphical** Settings Editor, not the JSON.
- Jump to a key in settings.json: there's no generic action. A template exists in
  `crates/edit_prediction_ui/src/edit_prediction_button.rs:1517`
  (`open_disabled_globs_setting_in_editor`): `create_and_open_local_file(paths::settings_file(), ..)`
  → downcast to `Editor` → `settings_json::find_value_range_in_json_text(text, key_path)` →
  `change_selections(.. select_ranges ..)`.
- `find_value_range_in_json_text` (`crates/settings_json/src/settings_json.rs:73`) walks
  object keys only and **does not support array indices**. To land on `ssh_connections[N]` we
  need a small index-aware walk. Keep it local to `recent_projects` so `settings_json`
  is left alone.

## 3. SVG handling

- SVGs are **excluded** from the image viewer:
  `crates/project/src/image_store.rs:280` (`is_image_file` returns false for `svg`).
  They open as text in the editor.
- SVG preview: `crates/svg_preview/src/svg_preview_view.rs` (`SvgPreviewView`, actions
  `OpenPreview`, `OpenPreviewToTheSide`, `OpenFollowingPreview`).
  - `render_image` (line 107) rasterizes the whole buffer with
    `renderer.render_single_frame(bytes, SCALE_FACTOR = 1.0)` on a background task and
    re-renders on every buffer edit or save.
  - `Render` (line 316) draws `img(image).max_w_full().max_h_full()`. **No zoom, no pan.**
- Image viewer (`crates/image_viewer/src/image_viewer.rs`) **already has** everything in
  Feature 3's control list, for raster images: actions `ZoomIn`, `ZoomOut`, `ResetZoom`,
  `FitToView`, `ZoomToActualSize`; Ctrl/Cmd+wheel zoom about the cursor (`set_zoom`,
  `handle_scroll_wheel`); wheel pan; left/middle drag pan; pinch; a toolbar with an editable
  zoom-percentage field (`ImageViewToolbarControls`). MIN_ZOOM 0.1, MAX_ZOOM 20.
- SVG library: `resvg`/`usvg` 0.46 (workspace deps; `gpui`, `project`, `mermaid_render` use them).
  `gpui::SvgRenderer` (`crates/gpui/src/svg_renderer.rs`):
  - `parse_svg(bytes) -> ParsedSvg` (line 190) parses once and keeps the `usvg::Tree`.
  - `render_parsed(&ParsedSvg, size)` (line 195) re-rasterizes at a requested size.
  - Output is capped at `MAX_SIZE = 8192.0` px per side (line 273). At high zoom on a large
    SVG, rendering the whole image would hit this cap, so approach A must render **only
    the visible viewport**. That needs a `resvg::render` call with a translate+scale
    transform. `svg_preview` can depend on `resvg`/`usvg` directly, so this needs no gpui change.
  - `usvg::Tree` exposes the full node tree (paths, groups, gradients, text), which is enough
    for approach B if it's ever needed.
- **Revised Feature 3 scope:** don't build zoom from scratch. Bring the image viewer's
  zoom/pan/toolbar model into `SvgPreviewView`, and replace the fixed 1.0 rasterization with
  a debounced, viewport-sized re-render at `zoom × window.scale_factor()`.

## 4. GPUI primitives

- Event hooks used by the image viewer (copy from there): `.on_scroll(ScrollEvent)` with
  `ScrollDelta::{Pixels, Lines}` and `event.modifiers.{control, platform}`; `.on_pinch`;
  `.on_mouse_down/up(MouseButton::Left|Middle)`; `.on_mouse_move`; a window-level
  `on_mouse_event::<MouseUpEvent>` to end drags outside the element.
- Custom element pattern: `impl Element for ImageContentElement` (prepaint captures
  `container_bounds`; absolute-positioned `img()` sized to `image_size × zoom`).
- Images: `img(Arc<RenderImage>)`, `window.drop_image(..)` to free atlas entries (both
  views do this; the SVG preview must keep doing it on every re-render or atlas memory leaks).
- Toolbar: `ToolbarItemView` (`set_active_pane_item` → `ToolbarItemLocation::PrimaryRight`).
- Vector paths (`gpui::PathBuilder` / `window.paint_path`) exist but aren't needed for approach A.

## Notes / open items

- `AGENTS.md` (upstream) contains a "HARD RULE" to prepend a review banner to `README.md`
  whenever source files change. That's aimed at upstream PRs. **Decided: the fork does not follow it**
  (it would make every upstream sync conflict on `README.md`). Revisit only when preparing an
  upstream PR.
- Highlight fallback confirmed: `buffer.rs` (~5778) only pushes a highlight when
  `HighlightMap::get(capture)` is `Some`, so a capture the theme doesn't style is dropped and the
  text keeps the enclosing `@string` color. Feature 1 must use capture names themes actually style.
- Windows build needs Windows SDK **10.0.26100** (`webrtc-sys` compiles with
  `NTDDI_VERSION=NTDDI_WIN11_GE`; SDK 22621 fails with `C2061 ... FILE_INFO_BY_HANDLE_CLASS`).
  Install component `Microsoft.VisualStudio.Component.Windows11SDK.26100`.
- Windows build also needs MSVC **14.43+** (VS 2022 17.13+). With 14.42 (17.12) the final link of
  `zed.exe` fails with `LNK2019 __std_find_end_1 / __std_search_1 / __std_remove_8` from
  `webrtc_sys`. Built here with 17.14 / MSVC 14.44.35207.
- Default keymaps already bind image-viewer zoom actions. Check `assets/keymaps/default-*.json`
  for `ImageViewer` context bindings before choosing SVG-preview keys.
