# File last modified date (library details panel)

Planning only. No application code in this change.

**Status:** approved by Jason (2027-01-01). **Q1 override:** inspector label is exactly **Last Modified**; grid column **Date modified** unchanged. **Q2–Q9:** defaults.

**Global constraints for the implementation PR:**

- Karpathy: state assumptions, minimum code, surgical diffs; every changed line traces to this request.
- TDD: write failing unit tests first for every non-visual behavior; confirm each new test fails for the expected reason; then implement. Pure CSS/layout is exempt only when named explicitly. This docs-only PR is exempt from TDD.
- Unit tests for all new and changed functions. `npm run test:unit` must keep Vitest statement/branch/function/line gates at **80%+** (`vitest.config.ts`). Target **80%+** unit test coverage for the repo on the implementation PR.
- Rust: unit-test any new or changed `*_work` / DB / helper paths with `cargo test --lib`. Do **not** add a Tauri command harness. Do not regress `scripts/rust-coverage.mjs` floors (regions **81.7%**, functions **59.7%**, lines **82.0%**).
- After the implementation diff exists, run `.cursor/skills/graph-coverage` from the repo root (`TEMP` must be writable; set `TEMP=/tmp` if unset):

  ```bash
  node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"
  ```

  Add unit tests for gaps in new/changed symbols, re-run until those gaps close. Include ratios, untested gaps, and blast radius in the implementation PR description. Static test linkage is not executed coverage.
- Run `/review-bugbot` on the implementation PR (or document manual review if unavailable). Fix findings. Windows `test` CI (`.github/workflows/ci.yml`, `windows-latest`) must be green.
- Never commit the Tauri updater signing private key or password (public repo).

---

## 1. Problem

Jason wants a read-only **File last modified date** in the library details panel, between **Notes** and **Print status**. Display it in the user’s local date/time.

The Details list already has a **Date modified** column (`file.mtime`). The details panel does not show that field today.

A catalog row is one file. A “model” in everyday use may be a single file, a folder of files, or an archive that was unpacked into many files. The plan defines what last-modified means in each case.

---

## 2. Current architecture (verified)

### Catalog model

Each library entry is one **file row** in SQLite (`files`). There is no separate model, pack, or folder-as-asset entity. `folders` stores tree nodes (`id`, `parent_id`, `name`, `sort_order`, `relpath`) and has **no** mtime column.

| Concept | What the app actually stores | Key locations |
| --- | --- | --- |
| Single mesh / image / other supported file | One `files` row; `stored_relpath` is the library copy | `src-tauri/src/db/schema.rs` (`files`), `src-tauri/src/db/mod.rs` (`FileRow`), `src/types.ts` (`FileRow`) |
| Folder import | `import_tree` walks files only; one row per supported file | `src-tauri/src/import/plan.rs` (`import_tree`), `src-tauri/src/import/store.rs` (`import_file`) |
| Archive import (`.zip` / `.7z` / `.rar`) | Extract to a temp dir; each supported file becomes its own row under `<import-target>/<archive-stem>/…`; `source_archive` stores the original archive file name; the archive itself is recycled after a successful import and is **not** a catalog row | `src-tauri/src/import/archive.rs` (`import_archive`, `extract_zip`, `extract_7z`, `extract_rar`, `write_archive_entry`), `Inspector.tsx` (“From archive: …”) |
| Folder of many STLs already in the library | Rescan walks supported files; **one row per file**, not one row per directory | `src-tauri/src/rescan.rs` (`WalkDir` + `is_supported_file`) |
| Folder selected in the grid | Details panel is file-only. `selectedFile` is null unless exactly one **file** id is selected | `src/hooks/useSelection.ts`, `src/App.tsx` |

Archive destination is the import target plus the archive stem (`join_rel(parent_rel, stem)`), not a hard-coded `Models/` prefix.

### Schema and `mtime`

- `files.mtime INTEGER NOT NULL` is in the original `CREATE TABLE` (`schema.rs`). Current `user_version` migrations run through **5**. No later migration adds or changes `mtime`.
- Values are Unix **seconds**: `modified().duration_since(UNIX_EPOCH).as_secs()`. Sub-second fractions are dropped. A time before the epoch, or a failed `modified()`, becomes **0**.
- `imported_at` is a separate Unix-seconds stamp (`chrono_now` in `src-tauri/src/db/rows.rs`) set at insert. It is **Date added**, not last modified.
- `FileRow.mtime` is serialized as camelCase `mtime` (`src-tauri/src/db/mod.rs`). Listing hydrates it in `AppDb::hydrate_with_tags` (`src-tauri/src/db/listing.rs`).

### When `mtime` is written

| Event | What is stored | Location |
| --- | --- | --- |
| Import hard-link | Destination file metadata in the library (same inode as the source, so the source last-write time) | `import/store.rs` (`import_file`) |
| Import copy (`fs::copy`) | Destination metadata after the copy | `import/store.rs` (`store_copied_file`) |
| Rescan, same path | If path, folder, size, **or** mtime differs, `update_path` writes the disk mtime | `rescan.rs`, `db/files.rs` (`update_path`) |
| Rescan, SHA relocation | `update_path` writes the new path’s disk mtime | `rescan.rs` |
| Rescan, new file | Insert with disk mtime | `rescan.rs` |
| In-library rename | `file_mtime` of the source (same name) or destination (after rename) | `db/files.rs` (`rename_library_file`, `file_mtime`) |
| Duplicate | Destination metadata after `fs::copy` | `src-tauri/src/commands/files.rs` (`duplicate_files_work`) |

`file_mtime` (`db/files.rs`) returns seconds, or **0** if metadata, `modified()`, or the epoch conversion fails. Existing test: `file_mtime_reads_modified_time_or_zero` in `src-tauri/src/db/tests_files.rs`.

Import, rescan, and duplicate **inline** the same seconds conversion; they do not call `file_mtime`.

### When `mtime` is not written

- Inspector **Save** with the same folder: `update_file_with` updates `sort_name`, `creator`, and `notes` only (`src-tauri/src/db/listing.rs`).
- Inspector **Save** that changes folder, or a drag/move: `move_files_with` updates `stored_relpath`, `folder_id`, and `missing = 0`. It does **not** refresh `mtime` (`db/files.rs`).
- Same-volume move uses `fs::rename` (`src-tauri/src/relocate.rs` `move_file`), which normally keeps the last-write time, so the stored value usually stays correct.
- Cross-device move falls back to `relocate::copy_file`, which `File::create`s the destination and does **not** restore the source last-write time. The DB still holds the pre-move `mtime` until the next rescan.
- Metadata-only edits, tags, print status, and print history do not change `mtime`.
- An external edit of the library file is invisible until rescan (or a rename that re-reads disk).

### Archive extract timestamps

- Zip and 7z extraction write new files with `File::create` (`write_archive_entry`). They do **not** restore the archive member’s timestamp.
- RAR uses `unrar` `extract_to`. This plan does not assume RAR restores member times.
- After extract, import hard-links or copies the temp file into the library and records **that library file’s** mtime. The recycled archive’s own mtime is never stored.

### Listing, selection, and the details panel

1. `list_files` → `list_files_work` → `query_files` (`src-tauri/src/commands/files.rs`). SQL is `WHERE f.missing = 0` (`listing.rs` `query_files`). `catalog_file_by_id` also requires `missing = 0`.
2. `useLibrary.refreshLists` replaces `files[]` from `api.listFiles`. `useSelection` sets `selectedFile` only when `selected.length === 1` and that id is still in `files`.
3. `App.tsx` passes `selectedFile` to `Inspector` (`src/components/Inspector.tsx`).
4. Pinned inspector fields, in order: Sort name, Creator, Folder, Tags, Notes, Print status, Print history, then muted “File name” / “From archive”. There is **no** mtime field.
5. Unpinned: collapsed rail with only the pin. No file selected, multi-select, or a selected id that is no longer in `files`: body text **“Select a file to edit its details and preview.”**
6. Sort **Date modified** uses `ORDER BY f.mtime` (`listing.rs` `push_sort_order`). The toolbar option is in `src/App.tsx`.

### Display helper already in the UI

`formatFileDate(seconds)` in `src/components/FileGridRows.tsx`:

```ts
new Date(seconds * 1000).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" })
```

Used by the Details **Date modified** / **Date added** columns and by the Downloads inspector **Modified** field. Covered by `src/components/FileGridRows.test.tsx`. `formatFileDate(0)` is the Unix epoch in local time, not a blank or “Unknown”.

Downloads already shows modified time (`DownloadsInspector.tsx`). This request is the **library** details panel.

### Missing and offline files

- Rescan marks catalog rows that were not seen on disk as `missing = 1` (`rescan.rs` `mark_missing`). The row keeps its last `mtime`.
- Missing rows are **excluded** from `query_files` / `list_files`, so they leave the grid. After the next list refresh, `selectedFile` becomes null if that id is gone, and the inspector shows the empty-state sentence.
- The missing-files banner and `MissingFilesDialog` list **sort names only**. They do not open the details panel.
- The frontend does not read `file.missing` for grid styling. `FileRow.missing` exists on the type; listed library rows are `missing: false`.
- `missing_files()` returns `missing = 1` rows, including `mtime`, for the review dialog / API. The dialog does not display dates.
- If a file is deleted on disk **before** rescan, the catalog row is still `missing = 0` and still listed. The inspector would still show the stored `mtime`.
- If the library folder itself is gone, rescan returns **“The library folder is missing.”** and does not mark rows. `query_files` uses `library_root().unwrap_or_default()` and can still return catalog rows with the stored `mtime`. Listing does not stat each file.
- `rename_library_file` refuses a missing disk file with “That file is missing on disk, so it can't be renamed.”
- `contained_library_file` maps a failed canonicalize to “That file is missing from the library.”

### Permission and metadata errors

- `file_mtime` (rename path): any failure → `0`.
- Import / rescan / duplicate: `modified()` failure → `0`. Import/rescan `metadata()` failure is an error for that file or the rescan (`map_err`), not a silent `0`.
- Rescan walk: `entry.metadata()` failure stores size `0` for progress only; the later per-file `metadata()` still errors if the file cannot be read.

### LAN client

- Host list uses the same `list_files_work` (`src-tauri/src/lan/routes.rs`), so rows include `mtime`.
- The client deserializes `FileRow`. `rewrite_remote_rows` / `rewrite_file_row` rewrite only `absolute_path` and `thumb_path` (`src-tauri/src/lan/session.rs`, `cache.rs`). Host `mtime` is kept.
- Client `absolute_path` points at the local remote-cache copy, whose filesystem time is the cache write, not the host file. Display must use `FileRow.mtime`, not a local `metadata()` call.

### MCP

`file_to_json` in `src-tauri/src/mcp/tools.rs` returns id, names, path, ext, creator, notes, tags, thumb status, and print fields. It does **not** include `mtime`. MCP is out of scope unless Jason asks.

### CSS

Inspector labels are already a column flex stack in `src/styles/inspector.css`. A read-only value can reuse that label layout. Extra CSS is optional.

---

## 3. Proposed design

### Semantics (defaults)

**File last modified date** for the open details panel = `FileRow.mtime` of the single selected catalog row: last-write time of **that library file**, in Unix seconds, as already stored.

| Case | Meaning | Default |
| --- | --- | --- |
| Single file | That file’s stored `mtime` | Show `file.mtime` |
| Folder of many files | Each file is its own row. The panel shows the **selected file’s** mtime, not the folder’s mtime and not the newest sibling | Per selected file |
| Archive that became many files | Each extracted file is its own row. Show **that library file’s** stored mtime. Do not show the recycled archive’s mtime. Do not try to recover original member times | Per selected file |
| Folder tile selected, nothing selected, or multi-select | No single `FileRow` | Empty-state sentence; no date field |
| External edit | Stored value until rescan (or rename) refreshes it | Same as the Details column |

This keeps the details panel, the Details **Date modified** column, and **Date modified** sort on the same number.

Rejected alternatives (need new queries or new meaning):

- Newest mtime among files in the same folder.
- The folder directory’s own mtime (not stored; `folders` has no mtime).
- The original archive file’s mtime (archive is recycled; not a row).
- `imported_at` (that is Date added).

### Live disk vs stored value (default)

**Show the stored `files.mtime` already on `FileRow`.** Do not stat the disk when the panel opens.

Reasons:

- The list payload already includes `mtime`. No new command, no migration.
- Matches the Details column, so the two views cannot disagree after the same list load.
- Works when the library drive is offline: listing still returns catalog rows.
- Works in LAN client mode: host `mtime` is already on the row; a local stat would read the cache file.
- Import, rescan, rename, and duplicate already refresh the stored value. External edits already require rescan for sort and the Details column.

Live-on-open would need a new Tauri command, containment checks, LAN branching, and a stale/missing policy. Out of scope unless Q4 is overridden.

### Data / migration

**No schema change** on the default path. Reuse `files.mtime`.

### UI

In `Inspector.tsx`, between the **Notes** label and the **Print status** label, add a read-only field:

- Label: **Last Modified** (approved label; grid stays **Date modified**)
- Value: `formatFileDate(file.mtime)` when `file.mtime > 0`
- When `file.mtime === 0`: **Unknown** (do not call `formatFileDate(0)`, which prints the epoch)
- No `<input>`. Use a `<span>` (or equivalent) inside a `<label>` so spacing matches the other fields
- Read-only: Save payload stays `{ id, sortName, creator, notes, folderId }` plus tags

Do not add the field to the Downloads inspector.

Unpinned, empty selection, and multi-select stay as they are: the form is not shown, so the new field is not shown.

### Missing / offline display (default)

- After rescan, a missing file is not in `files[]`, so the panel does not show a date for it. The existing banner and Missing files dialog stay name-only.
- Before rescan, or while the library folder is offline, the row can still be listed with `missing: false`. Show the stored date.
- If `Inspector` is ever given `file.missing === true`, still show the stored date (or **Unknown** if `mtime === 0`). Do not add a new missing banner in the panel for v1. Listed rows are not missing today; a dedicated missing layout would be unused UI.

### Styling

Prefer the existing `.inspector label` layout and no new CSS. If a one-line alignment tweak is required, that CSS-only change is **exempt from test-first TDD**. Any new branch (Unknown, missing, formatting) is not exempt.

### Out of scope (unless an open question is overridden)

- Changing how import/rescan compute or refresh `mtime`
- Refreshing `mtime` on folder move
- Live stat on panel open
- Aggregating folder or archive dates
- MCP `mtime`
- Wiki edits
- Downloads inspector
- Editing the date

---

## 4. Edge cases

| Edge case | Default behavior |
| --- | --- |
| `mtime === 0` | **Unknown** |
| `mtime > 0` | `formatFileDate(file.mtime)` (local short date + short time) |
| Time zone / locale | Browser `toLocaleString` with the user locale, same as the Details column |
| Sub-second times | Already truncated to seconds in the DB |
| Pre-1970 last-write time | Stored as `0` today → **Unknown** |
| Multi-select | Empty-state sentence; no date |
| Folder selected, no file | Same empty state |
| Unpinned panel | Collapsed rail; no date |
| File deleted, rescan not run | Row still listed; show stored date |
| File missing after rescan | Row leaves the list; panel empty state |
| Library folder offline | Rescan errors; list can still show stored dates |
| Permission error at last index | Stored `0` if `modified()` failed; **Unknown**. A hard `metadata()` error fails that import/rescan step |
| Archive-sourced row | Date is the library file; existing “From archive:” line stays |
| Cross-device folder move | Stored mtime may lag the new file until rescan (existing behavior; not changed here) |
| LAN client | Show host `mtime` from `FileRow` |
| Rerender with a new `file.mtime` | Display updates |

---

## 5. TDD plan (implementation PR)

Write each test, run it, and confirm it fails for the expected reason before writing production code.

Default path adds **no new Rust production code**. Existing Rust coverage for mtime computation stays: `file_mtime_reads_modified_time_or_zero`, plus rescan/import tests that already persist `mtime`. Do not add a Tauri command harness.

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | `Inspector.test.tsx`: pinned inspector with one file shows the label **Last Modified**. In document order it sits after **Notes** and before **Print status**. | Field in `Inspector.tsx` |
| 2 | Same file: the value equals `formatFileDate(file.mtime)` for a known `mtime` (for example `1_700_000_000`). The value is not an editable textbox. | Format with existing helper |
| 3 | Same file: `mtime: 0` shows **Unknown**, and does not show the epoch string from `formatFileDate(0)`. | Zero branch |
| 4 | Same file: rerender with a different `mtime` updates the text. | Bind to `file.mtime` |
| 5 | Same file: `file={null}` still shows **Select a file to edit its details and preview.** and does not show the new label. Unpinned still hides Sort name and the new label. | No change to empty/unpinned paths; lock with tests if the new markup could leak |
| 6 | Same file: `missing: true` with `mtime > 0` still shows the formatted stored date (defensive; listed rows are not missing). | Render stored date even if `missing` |
| 7 | Only if a new pure helper is extracted: Vitest for that helper. Prefer calling `formatFileDate` inline. | Helper or inline |
| 8 | Only if Q4 adds a live stat command: Rust unit tests for a present file, a missing path, and an unreadable path, next to `file_mtime`. | Optional command |

**Exempt from test-first:** CSS-only alignment, if any.

**Success criteria**

- One selected library file, panel pinned: **File last modified date** appears between Notes and Print status, local short date and time, read-only.
- `mtime === 0` shows **Unknown**.
- Multi-select / no selection / unpinned: no date field.
- Details **Date modified** column and sort stay unchanged.
- `npm run test:unit` stays at Vitest **80%+**. Rust floors do not regress. Windows `test` CI is green.
- Graph-coverage run on the implementation diff; gaps in new/changed symbols closed; ratios, gaps, and blast radius in that PR.
- `/review-bugbot` run, or manual review documented; findings fixed.

---

## 6. Implementation checklist (after approval)

1. Write the failing Vitest cases in section 5; confirm they fail.
2. Add the inspector field; make those tests pass.
3. Run `npm run test:unit` and `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib`.
4. Run graph-coverage; add tests for gaps in new/changed symbols; re-run until closed.
5. `/review-bugbot` or a documented manual review.
6. Windows `test` CI green.

---

## 7. Open questions

Reply **defaults** to accept every proposed default.

1. **Q1 — Label.** Use **Last Modified**, **File last modified date**, or match the grid’s **Date modified**?  
   **Approved:** **Last Modified** in the inspector only. Grid column **Date modified** unchanged.

2. **Q2 — Folder of many files.** Show the selected file’s mtime, the newest mtime among files in that folder, or the folder directory’s own mtime?  
   **Default:** selected file only. The catalog has no folder mtime, and the panel edits one file.

3. **Q3 — Archive that became many files.** Show each library file’s mtime, the original archive’s mtime, or an attempt to restore member timestamps?  
   **Default:** each library file’s stored mtime. The archive is recycled and is not a row. Zip/7z extract already writes new files without restoring member times.

4. **Q4 — Live disk vs stored value.** Stat the file when the panel opens, or show DB `mtime` (updated on import, rescan, rename, duplicate)?  
   **Default:** stored `mtime` only. Same number as the Details column; works offline and in LAN client mode.

5. **Q5 — Missing / offline.** After rescan, missing files leave the list. Before rescan or while the library folder is offline, the row can still be selected. What should the panel show?  
   **Default:** show the stored date whenever a listed file is selected. After rescan, the missing file is gone from the list and the panel shows the empty state. Do not add a new missing banner in the panel.

6. **Q6 — Zero / unreadable mtime.** Show **Unknown**, hide the field, or show the epoch via `formatFileDate(0)`?  
   **Default:** **Unknown**.

7. **Q7 — Format.** Date and time, or date only?  
   **Default:** short date + short time via existing `formatFileDate`.

8. **Q8 — LAN client.** Is the host-synced `mtime` on the cached row acceptable?  
   **Default:** yes. Do not stat the local cache file.

9. **Q9 — Cross-device folder move.** Today a cross-device move can change the file’s disk time without updating `files.mtime` until rescan. Refresh mtime on move as part of this work?  
   **Default:** no. Out of scope; rescan already refreshes mtime.

---

## 8. Assumptions

- The screenshot is the library details panel (`Inspector.tsx`), not the Downloads inspector.
- “File last modified” means the library file’s filesystem last-write time, not `imported_at`, print history, or metadata-edit time.
- Implementation is display-only on the default path.
- Jason can approve by answering the questions or by saying **defaults**.
