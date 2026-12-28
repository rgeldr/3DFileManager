# Downloads view — Rename in context menu

Planning only. No application code in this change.

**Status:** awaiting Jason approval.

**Global constraints for the implementation PR:**

- Karpathy: minimum code, surgical diffs; touch only what Rename requires.
- TDD: write failing unit tests first for every non-visual behavior; confirm each fails for the expected reason; then implement. Pure CSS is exempt only when named explicitly. This docs-only PR is exempt from TDD.
- Unit tests for all new and changed functions; `npm run test:unit` must keep Vitest statement/branch/function/line gates at **80%+** (`vitest.config.ts`).
- Rust: unit-test `*_work` / `downloads` helpers with `cargo test --lib`. Do **not** add a Tauri command harness. Do not add extra Rust function-coverage extraction. Do not regress `scripts/rust-coverage.mjs` floors (regions **81.7%**, functions **59.7%**, lines **82.0%**).
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`), add tests for gaps in new/changed symbols, re-run until those gaps close. Include ratios, untested gaps, and blast radius in the implementation PR description.
- Version bumps only via `npm run version:bump` when shipping.
- Run `/review-bugbot` on the implementation PR (or document manual review if unavailable).
- Never commit Tauri updater signing private key/password (public repo).

---

## Problem

In the **Downloads** Details list, the context menu (`DownloadsContextMenu`) exposes **Add to library**, **Show in Explorer**, and **Delete**. Jason wants **Rename** so users can rename compatible files and archives (and folders when in scope) without leaving Downloads.

The library catalog already renames via **Rename** on `FileContextMenu` → `openRenameFile` → `NamePromptDialog` → `api.renameFile` → `rename_file_work` → `db.rename_library_file` (disk `fs::rename` + catalog row). Folder rename uses the same `NamePromptDialog` pattern via `openRenameFolderPrompt` → `api.renameFolder`. Downloads rows are **not** catalog entries; they are absolute paths from `list_downloads`.

---

## Investigation — current behavior

| Area | Finding | Key locations |
| --- | --- | --- |
| Downloads menu | Three items; no Rename. Delete follows the recycle pattern from `PLAN-downloads-and-search-qol.md`. | `src/components/dialogs/DownloadsContextMenu.tsx`, `DownloadsContextMenu.test.tsx` |
| Rows | Each row is a **file** (supported mesh/image/etc.) or **archive** (`zip` / `7z` / `rar`). `list_downloads_walk` **skips directories** as rows; it only walks into them to find compatible files. | `src-tauri/src/downloads.rs` (`list_downloads_walk`, `DownloadRow`), `src/types.ts` (`DownloadRow`) |
| Nested items | `relativeDir` (UI: Path column) is the parent path under the saved Downloads root (e.g. `8BitDo_Ultimate_Software_V2...`). Rename changes the **file or archive name in that parent directory**, not the parent folder itself. | `relative_dir_display`, `DownloadsGrid.tsx` |
| Selection | Right-click on unselected row replaces selection; on selected row keeps multi-selection. Delete uses `menu.selection`. Show in Explorer uses `menu.path` only. | `src/lib/downloadsSelection.ts`, `contextMenuDownloadSelection` |
| Containment | `allowed_reveal_target` canonicalizes, rejects paths outside the saved Downloads root, handles missing/redirected root. Recycle reuses this via `reveal_download_in_folder`. | `src-tauri/src/downloads.rs` (`allowed_reveal_target`, `recycle_download_paths_in_saved_folder`) |
| Rename validation (library files) | `names::rename_parts(current_ext, typed)` preserves extension unless the user types a different **supported** extension; validates Windows names; rejects collisions with an error (no auto-suffix). | `src-tauri/src/names.rs`, `src-tauri/src/db/files.rs` (`rename_library_file`) |
| Rename validation (library folders) | Plain folder name; `rename_folder_with` uses `unique_dir_name` on collision (auto `name (2)`). | `src-tauri/src/db/folders.rs` |
| Refresh after disk op on Downloads | `runDiskOp` default `after` calls `refreshLists`, which no-ops on Downloads. Delete uses an explicit `after: refreshDownloads` + selection trim (`downloadsSelectionAfterRefresh`). Rename must do the same. | `src/lib/downloadsDelete.ts`, `src/hooks/useLibrary.ts` (`runDiskOp`, `refreshLists`) |
| Library menu order | **Show in Explorer** then **Rename** (single-file id; no multi-file rename in catalog menu). | `src/components/dialogs/FileContextMenu.tsx` |
| UX shell | `NamePromptDialog` + `setNamePrompt` / `openRenameFile` titles: prompt **Rename**, progress `Renaming "…"…`, success `Renamed "…"`, `cancellable: false`. | `src/hooks/useLibrary.ts`, `src/components/dialogs/NamePromptDialog.tsx` |
| Events | `recycle_download_paths` emits `library-changed` kind `files`. New rename command should match so other listeners stay consistent. | `src-tauri/src/commands/downloads.rs`, `commands/tests_library_events.rs` |

---

## Scope

### In scope (implementation PR)

1. Add **Rename** to `DownloadsContextMenu` when exactly **one** path is selected (`menu.selection.length === 1`). Hide the item when zero or multiple paths are selected (not merely disabled—keeps the menu short and matches “one new name” semantics).
2. Reuse **`NamePromptDialog`** via a new hook helper (e.g. `openRenameDownload(path: string)` on `LibraryModel`, mirroring `openRenameFile`).
3. New backend path: validate containment, validate the new name, rename on disk, return the **new absolute path** for selection update.
4. Post-rename: `refreshDownloads()` and update `downloadsSelected` to replace the old path with `newPath` (and drop stale paths if refresh fails partially).
5. Unit tests (Rust + Vitest) and graph-coverage on changed symbols.

### Default product scope for “file / folder / archive”

**Listed compatible files and archives only** — whatever `list_downloads` already shows. Downloads **subfolders are not rows** today; renaming a subfolder that only appears in the Path column is **out of scope** unless Jason opts into Q1b.

Archives are renamed as single files (e.g. `pack.zip` → `pack-v2.zip`). Extracted content inside an archive is not affected until import.

### Out of scope (unless an open question overrides)

- Listing empty or non-compatible **directories** as Downloads rows.
- Renaming the saved Downloads **root** folder itself (settings path would go stale).
- Catalog/database updates (these paths are not imported).
- Bulk rename (multi-selection).
- F2 keyboard shortcut (library grid has no F2 rename today).
- Changing `recycle_paths` or library `rename_file` / `rename_folder` behavior.

---

## Recommended design

### Menu placement and handler

Insert **Rename** after **Show in Explorer** and before **Delete**, matching `FileContextMenu` ordering and text-only menu items (no icons).

On click: close menu, resolve the single selected path, look up the row in `downloadsList` (for `ext`) when `status === "ok"`, fall back to `extension_of` from the basename if needed, open name prompt with initial value `name.ext` when `ext` is non-empty else `name`.

### Frontend helper (mirror `downloadsDelete.ts`)

Add `src/lib/downloadsRename.ts` (or equivalent) with:

- `downloadRenameLabels(path, newName)` → progress/success strings (basename-based), matching `downloadDeleteLabels` style.
- `openRenameDownloadFlow({ path, ext, runDiskOp, refreshDownloads, setDownloadsSelected, setNamePrompt, setError })` calling `runDiskOp` with:
  - `cancellable: false` (same as library file rename).
  - `run: () => api.renameDownloadPath(path, typedName)`.
  - `after`: `refreshDownloads()`, then `setDownloadsSelected` replacing old path with `outcome.newPath`.

Wire `openRenameDownload` from `useLibrary.ts` using `downloadsList` / `selectedDownloadRow` state already on the model.

### API

- `api.renameDownloadPath(path: string, name: string)` → `invoke("rename_download_path", { path, name })`.
- Add mapping in `api.test.ts`.

### Rust

1. **`rename_download_path_in_folder`** (in `src-tauri/src/downloads.rs`):
   - Require saved Downloads folder (same errors as recycle/reveal).
   - `allowed_reveal_target` on `path` → canonical source `PathBuf`.
   - Reject if source is a **directory** unless Q1b adds directory rows (default: return `"Folders can't be renamed here."` or omit directory handling entirely because walk never lists them).
   - `let current_ext = extension_of(source file name)`.
   - `let parts = rename_parts(&current_ext, typed_name)?`.
   - Parent = source.parent(); dest = parent.join(&parts.file_name).
   - If dest exists (case-insensitive on Windows) and is not the source file: `Err` with the same collision message as library files: `A file named "…" is already in this folder.`
   - If source file name unchanged after normalize: return `Ok(display_path(source))` without disk IO.
   - Else `fs::rename` or `relocate::move_file` with cancel hard-false for cross-volume copy (prefer existing `move_file` / `rename_then` patterns; downloads have no DB rollback—surface IO errors clearly).
   - Return display-path string for the new absolute path (`display_path(&dest.canonicalize()?))`.

2. **`rename_download_path_work`** in `src-tauri/src/commands/downloads.rs` wrapping the above.

3. **Tauri command** `rename_download_path` on blocking thread with `acquire_disk`, emit `library-changed` kind **`files`**, register in `src-tauri/src/lib.rs`.

4. **`commands/tests_library_events.rs`**: expect `("rename_download_path", "files")`.

Reuse `directory_has_other_name` from `db/files.rs` if moved to a shared module is too broad; **prefer** a small helper in `downloads.rs` or call the existing `pub(crate) fn directory_has_other_name` if visibility allows—otherwise duplicate the minimal case-insensitive existence check to keep the diff surgical.

### Extension handling (archives and meshes)

Use **`rename_parts`** with `DownloadRow.ext` from the list when available—same rules as library rename:

- `.stl` / `.3mf` / images: stem change keeps ext; user can switch to another **supported** ext when typed.
- `.zip` / `.7z` / `.rar`: stem change keeps archive ext; typing another archive ext does **not** switch type today because `is_supported_file` excludes archives (see Q6).

### Edge cases

| Case | Behavior |
| --- | --- |
| Multi-selection | **Rename** menu item not rendered. |
| Right-click row not in selection | Selection becomes that row only (existing); Rename applies to that one path. |
| Name collision in same directory | Error dialog via `runDiskOp` throw / `setError`; list unchanged. |
| Invalid Windows name / reserved (`CON`, trailing space/dot) | `rename_parts` / `validate_windows_file_name` error text (same strings as library). |
| Path outside Downloads / symlink escape | `allowed_reveal_target` error; no rename. |
| Missing source file | Canonicalize or metadata failure → clear error; refresh may drop row. |
| Missing Downloads folder / unset | Same errors as Delete/Reveal. |
| User cancels name prompt | No disk op. |
| `libraryBusy` | `runDiskOp` shows existing busy error. |
| Nested under subfolder | Only the **file name** changes; Path column updates on refresh (`relativeDir` unchanged). |
| Open rename while `downloadsMenu` open | Menu closes first; `namePrompt` blocks Delete key via existing `dialogOpen` guard. |

---

## Files expected to change (implementation PR)

| Layer | Files |
| --- | --- |
| UI | `src/components/dialogs/DownloadsContextMenu.tsx`, `DownloadsContextMenu.test.tsx` |
| Hooks / lib | `src/hooks/useLibrary.ts`, `src/lib/downloadsRename.ts` (+ `downloadsRename.test.ts`) |
| API | `src/api.ts`, `api.test.ts` |
| Types | Optional small result type in `src/types.ts` if not inlined on API |
| Rust | `src-tauri/src/downloads.rs` (+ tests in same module), `src-tauri/src/commands/downloads.rs`, `commands/tests_downloads.rs`, `src-tauri/src/lib.rs`, `commands/tests_library_events.rs` |

No change to `list_downloads_walk` unless Q1b expands row types.

---

## TDD plan (implementation PR)

Write each test, run it, confirm it fails, then implement.

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | Rust: `rename_download_path_in_folder` renames a file inside a temp Downloads root; returns new display path. | Core rename logic |
| 2 | Rust: rejects path outside saved root; rejects collision; rejects invalid name from `rename_parts`; no-op when name unchanged. | Validation + containment |
| 3 | Rust: unset/missing Downloads folder errors. | Settings guards |
| 4 | `downloadsRename.test.ts`: labels; `after` swaps selection path when `newPath` returned. | `downloadsRename.ts` |
| 5 | `DownloadsContextMenu.test.tsx`: **Rename** visible for single selection, absent for 0 or 2+ paths; click opens rename flow (mock `openRenameDownload`). | Menu UI |
| 6 | `useLibrary.test.tsx` (optional): `openRenameDownload` sets `namePrompt` with `name.ext`. | Hook wiring |
| 7 | `api.test.ts`: invoke mapping for `rename_download_path`. | `api.ts` |
| 8 | `commands/tests_downloads.rs`: work wrapper forwards to downloads module. | Command work |

No Tauri command-harness test.

**Success criteria**

- Right-click one Downloads file or archive → **Rename** → prompt → OK: file renamed on disk, list refreshes, selection follows new path, success toast.
- Multi-select: no Rename item.
- Outside Downloads / invalid name / collision: error shown, no partial catalog corruption (no catalog involved).
- Library rename and Downloads delete/recycle unchanged.
- `npm run test:unit` and `cargo test --lib` pass; graph-coverage gaps on new symbols closed.

---

## Suggested implementation branch

`cursor/downloads-rename-context-menu-eac5`

Bump version with `npm run version:bump` only when shipping.

---

## Open questions (reply `defaults` or override by number)

**Q1 — Folder rename scope**  
Downloads does not list directories as rows today; only files/archives appear.  
- **Q1a (recommended default):** Rename applies to **listed files and archives only**. Subfolders visible only in the Path column are not rename targets in this change.  
- **Q1b:** Also emit **directory rows** in `list_downloads` (design: caps, empty folders, context menu) and support directory rename with `validate_windows_file_name` + `move_tree` (larger scope).

**Q2 — Name collision**  
- **Recommended default:** **Error** with `A file named "…" is already in this folder.` (match library **file** rename).  
- Alternative: auto-suffix like library **folder** rename (`unique_dir_name`).

**Q3 — Rename keyboard shortcut in Downloads**  
- **Recommended default:** **No** F2/R shortcut (catalog has none).  
- Alternative: F2 renames single `downloadsSelected` item when focus is grid and no dialog open.

**Q4 — Progress cancel**  
- **Recommended default:** **`cancellable: false`** (match `openRenameFile`).  
- Alternative: cancellable disk op (only matters if cross-volume copy is slow).

**Q5 — Changing archive extension via rename**  
- **Recommended default:** Keep today’s `rename_parts` behavior (archives are not `is_supported_file`; only explicit same-ext or stem-only edits).  
- Alternative: treat `is_archive` like supported for extension changes (`zip` ↔ `7z`).

**Q6 — Empty prompt / whitespace**  
- **Recommended default:** `NamePromptDialog` already ignores empty trim on OK; no change.

---

## Plan-PR review notes

`/review-bugbot` is not available as a runnable command in this agent environment. This docs-only PR was reviewed manually against the repository:

- Verified `DownloadsContextMenu` items and tests; `FileContextMenu` Rename placement; `openRenameFile` / `NamePromptDialog` flow; `list_downloads_walk` directory skip; `allowed_reveal_target` and recycle containment; `rename_parts` and library collision errors; `runDiskOp` / `refreshDownloads` delete `after` pattern; `library-changed` event table for downloads commands.
- No signing secrets. No production code in this PR.

---

## Implementation PR checklist

- [ ] Jason approves the plan (or replies `defaults` / overrides)
- [ ] Failing tests first, then implementation
- [ ] `npm run test:unit` (80%+ gates)
- [ ] `cargo test --lib`; rust coverage floors unchanged; no command harness
- [ ] Graph-coverage summary in the implementation PR body
- [ ] `/review-bugbot` or manual review documented
- [ ] `npm run version:bump` if releasing
- [ ] Do not merge until Jason merges