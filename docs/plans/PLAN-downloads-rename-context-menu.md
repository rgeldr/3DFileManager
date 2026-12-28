# Downloads view — Rename in context menu

Planning only. No application code in this change.

**Status:** approved (Jason, 2026-12-28).

**Approved answers:** Q1a listed files/archives only; Q2 collision error; **Q3 add F2 in Downloads** (single selected row, not typing in input/textarea/dialog); Q4 `cancellable: false`; Q5 keep `rename_parts`; Q6 keep `NamePromptDialog`; Q7 hide Rename on multi-select.

**Global constraints for the implementation PR:**

- Karpathy: state assumptions, minimum code, surgical diffs; every changed line traces to Rename. Do not refactor adjacent Downloads or catalog rename code.
- TDD: write failing unit tests first for every non-visual behavior; confirm each fails for the expected reason; then implement. Pure CSS is exempt only when named explicitly. This docs-only PR is exempt from TDD.
- Unit tests for all new and changed functions; `npm run test:unit` must keep Vitest statement/branch/function/line gates at **80%+** (`vitest.config.ts`).
- Rust: unit-test `*_work` / `downloads` helpers with `cargo test --lib`. Do **not** add a Tauri command harness. Do not add extra Rust function-coverage extraction. Do not regress `scripts/rust-coverage.mjs` floors (regions **81.7%**, functions **59.7%**, lines **82.0%**).
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`; set `TEMP=/tmp` if unset), add tests for gaps in new/changed symbols, re-run until those gaps close. Include ratios, untested gaps, and blast radius in the implementation PR description.
- Version bumps only via `npm run version:bump` when shipping.
- Run `/review-bugbot` on the implementation PR (or document manual review if unavailable).
- Never commit Tauri updater signing private key/password (public repo).

---

## Problem

In the **Downloads** Details list, the context menu (`DownloadsContextMenu`) exposes **Add to library**, **Show in Explorer**, and **Delete**. Jason asked for **Rename** so a right-clicked file, folder, or archive can be renamed from that menu.

The library catalog already renames files via **Rename** on `FileContextMenu` → `openRenameFile` → `NamePromptDialog` → `api.renameFile` → `rename_file` → `rename_file_work` → `db.rename_library_file`. Folder rename uses `openRenameFolderPrompt` → `api.renameFolder` → `rename_folder`. Downloads rows are **not** catalog entries; they are absolute paths from `list_downloads`. Catalog rename commands cannot be reused.

---

## Investigation — current behavior

| Area | Finding | Key locations |
| --- | --- | --- |
| Downloads menu | Three text items, no icons, no Rename. | `src/components/dialogs/DownloadsContextMenu.tsx`, `src/components/dialogs/DownloadsContextMenu.test.tsx` |
| What a row is | `list_downloads_walk` yields **files only**. A directory is entered (subject to caps) and then `continue`d; it is never a row. A listed file is a supported type (`is_supported_file`, including `txt`) or an archive (`zip` / `7z` / `rar`). Incomplete downloads (`.crdownload`, `.part`, `.tmp`) are skipped. | `src-tauri/src/downloads.rs` (`list_downloads_walk`, `compatible_file`, `DownloadRow`), `src-tauri/src/names.rs` (`is_archive`, `is_supported_file`), `src/supportedTypes.json` |
| Row identity | `DownloadRow.name` is the **full file name including extension** (`canonical.file_name()`). `ext` is separate. The Name column renders `row.name`. Selection and the menu key off `absolutePath`. | `src-tauri/src/downloads.rs`, `src/components/DownloadsGrid.tsx`, `src/types.ts` |
| Nested items | `relativeDir` is the Path column: empty at the Downloads root, otherwise the parent path under the saved root (for example `prints/boats`). Renaming a nested **file** changes the file name in that parent. The Path column stays the same. | `relative_dir_display` in `src-tauri/src/downloads.rs` |
| Folders | Subfolder names appear only in the Path column. There is no folder row to right-click. The attached screenshot lists files such as `1.txt` and two `Flexi Factory` rows; it does not show a directory as its own row. | `list_downloads_walk` |
| Selection | Right-click on an unselected row replaces the selection with that path. Right-click on an already selected row keeps the multi-selection. **Delete** uses `menu.selection`. **Show in Explorer** uses `menu.path` only. Catalog **Rename** always renames the right-clicked file id, even when several files are selected. | `src/lib/downloadsSelection.ts` (`contextMenuDownloadSelection`), `src/components/dialogs/FileContextMenu.tsx` |
| Containment | `allowed_reveal_target` requires a real saved root (not missing, not redirected), canonicalizes the candidate, and rejects a path outside that root. A file symlink is listed only when its canonical target stays inside Downloads; the stored `absolutePath` is the **canonical target**, not the symlink path. Recycle reuses this via `reveal_download_in_folder`. | `src-tauri/src/downloads.rs` (`allowed_reveal_target`, `reveal_download_in_folder`, `recycle_download_paths_in_saved_folder`) |
| Library file rename | Prompt initial value is `` `${file.sortName}.${file.ext}` `` (or `sortName` when `ext` is empty). `names::rename_parts` keeps the current extension unless the typed name ends with the same extension or a **supported** extension. Invalid Windows names are rejected. Collision is an error: `A file named "…" is already in this folder.` Case-only changes are not treated as unchanged (`current_name == parts.file_name` is case-sensitive) and then `fs::rename` runs. Collision scan uses `eq_ignore_ascii_case` and skips the source when canonicalize matches. `directory_has_other_name` is a **private** `fn` in `src-tauri/src/db/files.rs`. `rename_then` is `pub(crate)` and exists to roll back a catalog write; Downloads has no catalog write. | `src/hooks/useLibrary.ts` (`openRenameFile`), `src-tauri/src/names.rs`, `src-tauri/src/db/files.rs` |
| Library folder rename | Prompt title **Rename folder**. Collision is auto-suffixed with `unique_dir_name` (`name (2)`), and invalid characters are sanitized rather than rejected. | `src-tauri/src/db/folders.rs`, `src-tauri/src/names.rs` (`unique_dir_name`) |
| Disk-op UX | `runDiskOp` requires `run` to resolve `{ cancelled: boolean }`. On throw it calls `setError` and `refreshLists`. `refreshLists` returns immediately when `browse.type === "downloads"`. Success toast appears only if the progress dialog was shown (300 ms). Library file rename is `cancellable: false` and does not pass `after`, so catalog lists refresh through the default `refreshLists`. | `src/hooks/useLibrary.ts` (`runDiskOp`, `refreshLists`) |
| Downloads refresh | `useLibraryChanged` calls `refreshDownloads` only for `library-changed` kind `settings`. Kind `files` calls `refreshLists`, which no-ops on Downloads. A rename command may emit `files` for other windows, but **this** window must call `refreshDownloads` in `runDiskOp` `after`, same as Delete. | `src/hooks/useLibraryChanged.ts`, `src/lib/downloadsDelete.ts` |
| Command wiring | Downloads commands live in `src-tauri/src/commands/downloads.rs`, included from `src-tauri/src/lib.rs`. `rename_file` uses `block_on_disk` and `require_local`. `recycle_download_paths` uses `acquire_disk` + `spawn_blocking` and does **not** call `require_local`. Event-kind table is in `src-tauri/src/commands/tests_library_events.rs`. Work-function tests are in `src-tauri/src/commands/tests_downloads.rs`. | those files, `src-tauri/src/commands/runtime.rs` (`DiskOutcome` is `{ cancelled }` only) |
| Inspector | `selectedDownloadRow` is the single selected path looked up in `downloadsList`. After rename, selection must use the new `absolutePath` or the inspector goes empty. | `src/hooks/useLibrary.ts`, `src/components/DownloadsInspector.tsx` |
| Name prompt | `NamePromptDialog` trims, ignores empty OK, closes, then calls `onOk`. Validation errors surface later through `runDiskOp` / `setError`, not inline in the prompt. | `src/components/dialogs/NamePromptDialog.tsx` |

---

## Scope

### In scope (implementation PR)

1. Add **Rename** to `DownloadsContextMenu` when exactly one path is selected (`menu.selection.length === 1`). Do not render the item for zero or multiple selected paths.
2. Reuse `NamePromptDialog` through `openRenameDownload(path: string)` on `LibraryModel`, mirroring `openRenameFile`.
3. New backend command: contain the path, validate the new name, rename on disk, return the new display path.
4. After success: `refreshDownloads()`, then replace the old path in `downloadsSelected` with the returned path so the row, selection, and inspector stay aligned.
5. **F2** renames the single `downloadsSelected` path when the Downloads grid is focused and no dialog/menu blocks shortcuts (Q3).
6. Unit tests (Rust + Vitest) and graph-coverage on changed symbols.

### Default product scope

**Listed files and archives only** — whatever `list_downloads` already shows. That includes meshes (`.stl`, `.3mf`, …), other supported types (`.txt`, images, …), and archives. Renaming an archive renames the archive file; contents inside the archive are unchanged.

Downloads **subfolders are not rows**. Renaming a folder that appears only in the Path column is out of scope unless Jason chooses Q1b.

### Out of scope (unless an open question overrides)

- Emitting directory rows from `list_downloads`.
- Renaming the saved Downloads root (the settings path would go stale).
- Catalog/database updates.
- Bulk rename.
- F2 in the catalog grid (catalog has no F2 rename; Downloads adds F2 per Q3).
- Changing `recycle_paths`, `rename_file`, or `rename_folder`.

---

## Recommended design

### Menu

Insert **Rename** after **Show in Explorer** and before **Delete**. Text-only, matching the current Downloads menu.

On click: close the menu, take the single `menu.selection` path, find that row in `downloadsList` when `status === "ok"`, and open the prompt with initial value **`row.name`** (already includes the extension). If the row is missing, use the path basename. Do **not** concatenate `name` and `ext` — that would double the extension.

Catalog Rename uses the right-clicked id even during multi-select. Downloads Rename is hidden on multi-select (Q7) so one prompt cannot be mistaken for a bulk rename. Delete stays available for multi-select.

### Frontend helper

Add `src/lib/downloadsRename.ts` and `src/lib/downloadsRename.test.ts`:

- `downloadRenameLabels(path, newName)` — progress/success strings from the basename, same style as `downloadDeleteLabels`.
- Flow used by `openRenameDownload`:
  - `cancellable: false` (match `openRenameFile`).
  - `run` calls `api.renameDownloadPath(path, typedName)` and returns `{ cancelled: false }` plus the new path for `after`.
  - `after`: `await refreshDownloads()`, then set selection to the returned path (the list’s `absolutePath`, which is the canonical display path). If refresh fails, `setError` and leave selection unchanged.
  - On command throw, `runDiskOp` already `setError`s. Also call `refreshDownloads` from the rename flow’s failure path if a throw can happen after a partial disk change; a single `fs::rename` either completes or leaves the source name, so a failed rename can leave the list as-is.

`runDiskOp`’s catch path calls `refreshLists`, which does not reload Downloads. Do not rely on that catch path, and do not rely on `library-changed` kind `files`, to refresh this view.

Export `openRenameDownload` from `useLibrary.ts` next to `openRenameFile`. Prompt title **Rename**. Success string `Renamed "<typed name>"`, matching `openRenameFile`.

`App.tsx` already passes `app` into `DownloadsContextMenu`; no `App.tsx` change is required if the menu reads `openRenameDownload` from `LibraryModel`.

### API

```ts
renameDownloadPath: (path: string, name: string) =>
  invoke<{ cancelled: boolean; newPath: string }>("rename_download_path", { path, name }),
```

`runDiskOp` requires `cancelled`. `newPath` is required so selection can follow a case-only rename, where the old path string may no longer match the refreshed row. Add the invoke mapping in `src/api.test.ts`.

### Rust

1. **`rename_download_path_in_saved_folder`** in `src-tauri/src/downloads.rs`:
   - Same saved-folder guards as recycle/reveal (`Choose a Downloads folder first.` / `The Downloads folder is missing.`).
   - `source = allowed_reveal_target(...)`. This renames the canonical file, which is the path the list already stores. A symlink whose target left Downloads is rejected. A symlink whose target is inside Downloads renames that target file.
   - If `source` is a directory, return an error. The walk does not list directories; this is a guard, not a folder-rename feature.
   - If `source` is not a file, return a clear error.
   - `current_ext = extension_of(source file name)`.
   - `parts = rename_parts(&current_ext, typed_name)?` — same Windows-name, reserved-name, trailing dot/space, empty, and length rules as library files. `/`, `\`, and `..` in the typed name are rejected by `validate_windows_file_name`.
   - `parent = source.parent()`. `dest = parent.join(&parts.file_name)`. Re-check that `dest`’s parent is `parent` and that `dest` stays inside the canonical Downloads root.
   - Collision: scan `parent` with the same rule as library files (`eq_ignore_ascii_case`, skip the source when canonicalize matches). A sibling file **or folder** with that name collides, including a file that Downloads does not list (for example `.exe`). Error text: `A file named "…" is already in this folder.` Do not auto-suffix.
   - Case-only rename (`Model.stl` → `model.stl`): names differ, collision scan skips the same file, then `fs::rename`. Do not treat “destination exists” as a collision without excluding the source — on Windows the destination path exists because the filesystem is case-insensitive.
   - If the on-disk name already equals `parts.file_name`, return the current display path and skip disk IO.
   - Otherwise `fs::rename(source, dest)`. Same-directory rename stays on one volume; do not call `relocate::move_file` or `rename_then`. Surface the IO error (locked file, permission, read-only).
   - Return `display_path` of the destination after canonicalize, so the frontend path matches the next `list_downloads` row. Strip the `\\?\` prefix the same way listing does (`display_path` / `stored_path_os`).

2. **`rename_download_path_work`** in `src-tauri/src/commands/downloads.rs`.

3. Tauri command `rename_download_path`: `block_on_disk` like `rename_file` (non-cancellable). Do **not** call `require_local`; other Downloads commands (`recycle_download_paths`, `reveal_path`, `list_downloads`) do not. Emit `library-changed` kind `files`. Register the command in the `invoke_handler` list in `src-tauri/src/lib.rs`.

4. Add `("rename_download_path", "files")` to the expected table in `src-tauri/src/commands/tests_library_events.rs`.

Do not change the visibility of `directory_has_other_name` unless a later change needs it. Put the Downloads collision scan in `downloads.rs`.

### Extension handling

Use `rename_parts` with the source file’s current extension:

- Stem-only edit keeps the extension: `hull.stl` + `bow` → `bow.stl`; `pack.zip` + `pack-v2` → `pack-v2.zip`.
- Typing the same extension keeps it: `bow.STL` on an `.stl` file → `bow.stl`.
- Typing a different **supported** extension switches type: `hull.stl` + `hull.obj` → `hull.obj`. The same rule means `pack.zip` + `pack.stl` → `pack.stl`, because `stl` is supported. The row stays listed.
- Typing an unsupported extension keeps the old one: `hull.stl` + `hull.zip` → `hull.zip.stl`; `pack.zip` + `pack.7z` → `pack.7z.zip`, because `7z` is not `is_supported_file` (Q5).
- After rename, `list_downloads` shows the row only if the new extension is still supported or an archive. With `rename_parts`, a listed file stays listable.

### Edge cases

| Case | Behavior |
| --- | --- |
| Multi-selection | **Rename** is not rendered. **Delete** still uses the full selection. |
| Right-click an unselected row | Selection becomes that one path; Rename applies to it. |
| Nested file under a subfolder | Only the file name changes. Path column stays the parent relative dir. |
| Folder shown only in Path | Not a row; cannot be renamed under the default scope (Q1). |
| Name collision with a listed file, an unlisted file, or a folder | Error; disk unchanged. |
| Case-only rename on Windows | Allowed; not a self-collision. Returned `newPath` and the refreshed row use the new casing. Selection follows `newPath`. |
| Case-only names on a case-sensitive volume | Treated as a normal rename. Collision scan still uses ASCII case-insensitive matching, same as library files. |
| Invalid Windows characters, reserved names (`CON`, `aux.stl`), trailing space/dot, empty, `>` 180 chars | `rename_parts` / `validate_windows_file_name` error strings. |
| Path separators or `..` in the typed name | Rejected; destination is `parent.join(file_name)` only. |
| Path outside Downloads, or symlink target outside Downloads | `allowed_reveal_target` error; no rename. |
| Missing source file | Error (`That file is not in Downloads.` from canonicalize, or equivalent). |
| Unset or missing Downloads folder | Same errors as Delete/Reveal. |
| Destination would leave the Downloads root | Reject before rename. |
| User cancels the prompt or submits blank | No disk op. |
| `libraryBusy` | Existing busy error; no second disk job. |
| File locked, permission denied, read-only | IO error via `runDiskOp` → `setError`. |
| Prompt closes before the command returns | Same as library rename; errors use the existing error UI. |
| `namePrompt` open | `dialogOpen` is true, so Downloads Delete is blocked. |
| Inspector | Single selection updated to `newPath`; inspector reads the refreshed row. |
| Sort order | Row may move after refresh; selection is by path, not index. |

---

## Files expected to change (implementation PR)

| Layer | Files |
| --- | --- |
| UI | `src/components/dialogs/DownloadsContextMenu.tsx`, `src/components/dialogs/DownloadsContextMenu.test.tsx` |
| Hooks / lib | `src/hooks/useLibrary.ts`, `src/hooks/useLibrary.test.tsx`, `src/hooks/useKeyboardShortcuts.ts`, `src/hooks/useKeyboardShortcuts.test.ts`, `src/lib/downloadsRename.ts`, `src/lib/downloadsRename.test.ts` |
| API | `src/api.ts`, `src/api.test.ts` |
| Rust | `src-tauri/src/downloads.rs` (helper + tests in that module), `src-tauri/src/commands/downloads.rs`, `src-tauri/src/commands/tests_downloads.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/commands/tests_library_events.rs` |

`src/App.tsx` stays unchanged if the menu uses `LibraryModel`. `list_downloads_walk` stays unchanged unless Q1b is chosen. `src/types.ts` stays unchanged if the invoke result is typed on `api.ts`.

---

## TDD plan (implementation PR)

Write each test, run it, and confirm it fails before writing the matching production code.

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | Rust: rename a file inside a temp Downloads root, including a nested file; returned path equals the new display path; nested `relativeDir` is unchanged after `list_downloads`. | Core rename + containment |
| 2 | Rust: reject a path outside the saved root; reject a collision with another file and with a folder; reject `a:b` and `..\\x.stl`; no-op when the name is unchanged. | Validation |
| 3 | Rust: case-only rename succeeds and is not reported as a collision; returned path reflects the new name when the filesystem stores that casing. Collision with a different file that differs only by ASCII case is rejected. | Case handling |
| 4 | Rust: unset folder and missing folder error; missing source errors; directory path errors. | Guards |
| 5 | Rust: `pack.zip` stem rename keeps `.zip`; `pack.zip` + `pack.7z` becomes `pack.7z.zip` under the default `rename_parts` rule. | Archive extension |
| 6 | `downloadsRename.test.ts`: labels; `after` refreshes Downloads and replaces the old selection path with `newPath`. | `downloadsRename.ts` |
| 7 | `DownloadsContextMenu.test.tsx`: **Rename** present for one selected path, absent for two; click calls `openRenameDownload` with that path. Existing Add / Show / Delete tests stay. | Menu |
| 8 | `useLibrary.test.tsx`: `openRenameDownload` sets `namePrompt.value` to the row’s full `name` (for example `hull.stl`), not `hull.stl.stl`. | Hook |
| 9 | `api.test.ts`: invoke mapping for `rename_download_path`. | `api.ts` |
| 10 | `commands/tests_downloads.rs`: `rename_download_path_work` renames inside the saved folder and rejects a path outside it. | Work wrapper |
| 11 | `commands/tests_library_events.rs`: `rename_download_path` emits `files` once. | Command emit |

No Tauri command-harness test.

**Success criteria**

- Right-click one listed Downloads file or archive → **Rename** → OK: the file is renamed on disk, the list refreshes, selection and inspector follow the new path.
- Nested file rename keeps the Path column and updates the Name column.
- Case-only rename succeeds and selection still matches the row.
- Multi-select: no Rename item.
- Outside Downloads, invalid name, or collision: error shown; no file outside Downloads is touched; catalog rename is unchanged.
- `npm run test:unit` stays at 80%+; `cargo test --lib` passes; graph-coverage gaps on new/changed symbols are closed.

---

## Suggested implementation branch

`cursor/downloads-rename-context-menu-eac5`

Bump version with `npm run version:bump` only when shipping.

---

## Open questions (reply `defaults` or override by number)

**Q1 — Folder rename**  
Jason asked to rename files, folders, and archives. Directories are not Downloads rows today, so there is nothing to right-click for a folder.  
- **Q1a (recommended default):** Rename listed files and archives only. Path-column subfolders are not rename targets in this change.  
- **Q1b:** Also list directories and support folder rename. That needs walk/cap/UI design, `validate_windows_file_name` (reject, do not silently sanitize), `fs::rename` / `move_tree`, and a selection remap for every nested listed file whose `absolutePath` and `relativeDir` change. Larger than this menu item.

**Q2 — Name collision**  
- **Recommended default:** Error with `A file named "…" is already in this folder.` (match library file rename).  
- Alternative: auto-suffix (`name (2).stl`).

**Q3 — Keyboard shortcut**  
- **Recommended default:** No F2 in Downloads.  
- Alternative: F2 renames the single `downloadsSelected` path when the grid is focused and no dialog is open.

**Q4 — Progress cancel**  
- **Recommended default:** `cancellable: false` (match `openRenameFile`). Same-directory `fs::rename` does not need a cancel path.

**Q5 — Archive extension changes**  
- **Recommended default:** Keep `rename_parts`: stem edits keep `.zip` / `.7z` / `.rar`; typing `.7z` on a `.zip` becomes `name.7z.zip`. Typing a supported extension such as `.stl` on an archive does change the extension, same as library files.  
- Alternative: treat archive extensions as switchable (`zip` ↔ `7z`) and do not allow an archive to become a supported non-archive type through rename.

**Q6 — Empty prompt**  
- **Recommended default:** Keep `NamePromptDialog` (trim; blank OK closes and does nothing).

**Q7 — Multi-select menu**  
- **Recommended default:** Hide **Rename** when more than one path is selected.  
- Alternative: show **Rename** and rename only `menu.path` (the right-clicked row), matching catalog `FileContextMenu`, which renames the clicked file even when several files are selected.

---

## Plan-PR review notes

Second pass against the repository (this revision):

- `DownloadRow.name` is the full file name. The prompt must use `row.name`. The previous draft’s `name.ext` initial value would double the extension.
- `directory_has_other_name` is private, not `pub(crate)`.
- Same-directory rename uses `fs::rename`. `move_file` / `rename_then` are the wrong helpers here.
- `runDiskOp` needs `{ cancelled }`; the command must also return `newPath`.
- `library-changed` kind `files` does not refresh the Downloads list.
- Case-only Windows rename, unlisted-file collisions, symlink-to-canonical rename, nested Path column, archive `rename_parts` behavior, and `runDiskOp` catch/`refreshLists` no-op are specified above.
- Q5 in the extension section previously pointed at Q6; archive extensions are Q5.
- `/review-bugbot` is not available as a runnable command in this agent environment. Manual review only. No production code in this PR. No signing secrets.

---

## Implementation PR checklist

- [x] Jason approves the plan (defaults + Q3 F2)
- [ ] Failing tests first, then implementation
- [ ] `npm run test:unit` (80%+ gates)
- [ ] `cargo test --lib`; rust coverage floors unchanged; no command harness
- [ ] Graph-coverage summary in the implementation PR body
- [ ] `/review-bugbot` or manual review documented
- [ ] `npm run version:bump` if releasing
- [ ] Do not merge until Jason merges
