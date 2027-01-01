# File last modified date (library inspector)

Planning only. No application code in this change.

**Status:** awaiting Jason approval.

**Global constraints for the implementation PR:**

- Karpathy: minimum code, surgical diffs; touch only what this feature requires.
- TDD: write failing unit tests first for every non-visual behavior; confirm the new tests fail for the expected reason; then implement. Pure CSS/layout is exempt only when named explicitly.
- Unit tests for all new and changed functions; `npm run test:unit` must keep Vitest statement/branch/function/line gates at **80%+** (`vitest.config.ts`).
- Rust: unit-test `*_work` / DB / helper paths with `cargo test --lib`. Do **not** add a Tauri command harness. Do not regress `scripts/rust-coverage.mjs` floors (regions **81.7%**, functions **59.7%**, lines **82.0%**).
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`), add tests for gaps in new/changed symbols, re-run until those gaps close. Include ratios, untested gaps, and blast radius in the implementation PR description.
- Run `/review-bugbot` on the implementation PR (or document manual review if unavailable). Windows `test` CI must be green.
- Never commit Tauri updater signing private key/password (public repo).

---

## 1. Problem

Jason wants a read-only **File last modified date** in the library **inspector** (model details panel), between **Notes** and **Print status**, as shown in the attached mock. The value should be formatted in the user’s local date/time.

The Details list view already has a **Date modified** column (`file.mtime`). The inspector does not surface that field today.

---

## 2. Current architecture (investigation)

### Catalog model

Each library entry is one **file row** in SQLite (`files`). There is no separate “model” or “folder pack” entity. A multi-part design is represented as multiple rows (often under the same `folder_id` / on-disk subfolder).

| Concept | Reality in this app | Key locations |
| --- | --- | --- |
| Single mesh file | One `files` row; `stored_relpath` points at the library copy | `src-tauri/src/db/schema.rs` (`files`), `src/types.ts` (`FileRow`) |
| Folder import | Walk imports every supported file; one row per file | `src-tauri/src/import/plan.rs` (`import_tree`), `src-tauri/src/import/store.rs` (`import_file`) |
| Archive import (zip/7z/rar) | Extract to temp; each supported file becomes a row under `Models/<archive-stem>/…`; `source_archive` records the original archive name; the archive file is recycled after successful import | `src-tauri/src/import/archive.rs`, `Inspector.tsx` (“From archive: …”) |
| On-disk folder with many STLs | Same as folder import / rescan: **one row per supported file**, not one row per directory | `src-tauri/src/rescan.rs` (`WalkDir` + `is_supported_file`) |

### `mtime` today

- **Column:** `files.mtime INTEGER NOT NULL` — Unix **seconds** (truncated from `SystemTime`; not milliseconds).
- **Written when:**
  - Import copies or hard-links into the library (`import/store.rs`: metadata of the **destination** file in the library).
  - **Rescan** matches a disk file to a catalog row by path or SHA and calls `update_path` when path, folder, size, or mtime differs (`src-tauri/src/rescan.rs`).
  - **In-library rename** updates mtime from disk via `file_mtime` (`src-tauri/src/db/files.rs`).
- **Not updated when:** user edits only metadata in the inspector (sort name, creator, notes, tags, folder via Save) unless that Save triggers a move/rename on disk.
- **Sort:** Details view and `list_files` use `f.mtime` for the “modified” sort (`src-tauri/src/db/listing.rs`, `src/App.tsx` sort field `modified`).
- **Frontend display helper:** `formatFileDate(seconds)` in `src/components/FileGridRows.tsx` — `toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" })`. Downloads inspector already uses it for **Modified** (`src/components/DownloadsInspector.tsx`).

### Loading path (frontend)

1. Tauri commands list/query files → `AppDb::list_files` builds `FileRow` with `mtime` and enriches `absolute_path` under the library root (`src-tauri/src/db/listing.rs`).
2. `useLibrary` holds `files[]`; `useSelection` sets `selectedFile` only when **exactly one** file is selected (`src/hooks/useSelection.ts`).
3. `App.tsx` passes `selectedFile` to `Inspector` (`src/components/Inspector.tsx`). Form fields between preview and **Print status** are Sort name, Creator, Folder, Tags, Notes — **no mtime field**.

### Missing / offline files

- Rescan marks unseen indexed paths `missing = 1` (`rescan.rs`); row stays in DB with last known `mtime`, `size_bytes`, `stored_relpath`.
- `FileRow.missing` is exposed to the UI; grid can show missing styling; inspector does not special-case missing today.

### LAN client mode

Remote library rows are cached locally; host-provided `mtime` should flow through the same `FileRow` shape (`src-tauri/src/lan/`). Inspector should not assume local disk for display text when operating on LAN-cached rows (see open questions).

### Helper already tested

- `file_mtime(path)` → seconds or `0` (`src-tauri/src/db/files.rs`, tests in `src-tauri/src/db/tests_files.rs`).

---

## 3. Proposed design

### Semantics (default)

**“File last modified date” for a catalog row = the last modified time of the library file at `stored_relpath` for that row**, expressed as Unix seconds, same as `files.mtime` today.

| Case | Meaning of displayed date | Default |
| --- | --- | --- |
| Single `.stl` / `.3mf` / etc. | `mtime` of that file in the library | Use row’s `mtime` |
| Multi-file folder on disk | Each row is one file; inspector shows **that file’s** mtime, not the newest file in the sibling folder | Per-row `mtime` (no aggregation) |
| Archive import | Each extracted mesh is its own row; mtime is the library copy’s timestamp after import/rescan, **not** the deleted archive’s timestamp | Per-row `mtime`; optional muted hint if `sourceArchive` is set (see Q5) |
| User edits mesh in an external tool | Date updates after **rescan** (or relocation) refreshes `mtime` from disk | DB-backed value; stale until rescan |

This aligns the new inspector field with the existing **Date modified** column so sort order and inspector never disagree.

### Data layer

**No schema migration** for the default design: reuse `files.mtime`.

Optional follow-up (only if Q3 chooses live-on-open): a small Tauri command `stat_file_mtime(id)` that reads metadata for `stored_relpath` when the file exists and is not missing. Not recommended for v1 (extra I/O, LAN complexity, duplicate logic).

### UI

1. In `Inspector.tsx`, between the **Notes** `<textarea>` and **Print status** `<select>`, add a read-only block:
   - Label: **File last modified date** (Jason’s wording).
   - Value: `formatFileDate(file.mtime)` when `file.mtime > 0`.
   - When `file.mtime === 0`: show **Unknown** (metadata unreadable at last index).
   - When `file.missing`: append or secondary muted line **File missing on disk** (last known date still shown if `mtime > 0`).
2. Do not add an `<input>` (read-only); use a `<span>` / `<output>` inside `<label>` or a `<dl>` block consistent with inspector spacing. Reuse existing `.muted` for secondary text.
3. **Multi-select:** no change — inspector already shows “Select a file…” when `selectedFile` is null (`useSelection`).

### Styling

Likely a small rule in workspace/inspector CSS so the read-only value aligns with other fields. **Pure visual alignment is exempt from test-first TDD** if no new branching behavior is added.

### LAN / MCP

- LAN: display host-synced `mtime` from `FileRow`; no local `metadata()` call in v1.
- MCP: no change required; tools already expose file rows indirectly. Document in wiki only if Jason wants MCP consumers to rely on `mtime`.

---

## 4. Edge cases

| Edge case | Behavior (default) |
| --- | --- |
| `mtime === 0` | Show **Unknown** |
| `missing === true` | Show last known formatted date + muted **File missing on disk** |
| Permission error on rescan/import | `file_mtime` returns `0`; same as unknown |
| Time zone | Browser `toLocaleString` with user locale (same as Details column) |
| Sub-second precision | Truncated to seconds everywhere; consistent with grid |
| Duplicate SHA / relocated file | Rescan updates `mtime` on `update_path` |
| Inspector Save without disk move | `mtime` unchanged (correct) |
| External edit without rescan | Stale date until user runs rescan (same as Details sort) |
| Multi-select | Inspector collapsed message; no date field |
| `sourceArchive` set | Date is still the on-disk library file; “From archive” footer unchanged |

---

## 5. TDD plan (implementation PR)

Write each test, run it, confirm it fails, then implement.

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | `Inspector.test.tsx`: with a single selected file, **File last modified date** label appears between Notes and Print status; value matches `formatFileDate(file.mtime)`. | `Inspector.tsx` field |
| 2 | Same file: `mtime: 0` shows **Unknown**. | Conditional display |
| 3 | Same file: `missing: true` shows missing hint and still shows date when `mtime > 0`. | Missing copy |
| 4 | Same file: changing `file.mtime` on rerender updates the displayed text. | Bind to `file.mtime` |
| 5 | (Only if a new pure helper is extracted, e.g. `formatInspectorMtime(file)` in `src/lib/`): Vitest for that helper. Prefer inline use of `formatFileDate` + small JSX branches to avoid extra module. | Helper or inline |
| 6 | Rust: **no new production Rust** on default path. If Q3 adds live stat, add unit tests beside `file_mtime` for missing path and success. | Optional command |

**Exempt:** CSS-only tweaks for label/value alignment.

**Success criteria**

- Pinned inspector with one file selected shows **File last modified date** between Notes and Print status, formatted like the Details **Date modified** column.
- Missing and zero-mtime cases are handled per table above.
- `npm run test:unit` and Windows CI `test` job green; Rust floors unchanged.
- Graph-coverage run on implementation PR with gaps closed.

---

## 6. Implementation checklist (post-approval)

1. Add inspector UI + tests (steps 1–4).
2. Optional: one line in `docs/wiki/Organizing-Files.md` under inspector bullets (metadata section).
3. Graph-coverage + unit gap fill.
4. `/review-bugbot` or manual review note in PR.

---

## 7. Open questions (reply with “defaults” to accept all proposed defaults)

| Id | Question | Proposed default |
| --- | --- | --- |
| **Q1** | Label text: **File last modified date** vs match grid **Date modified**? | **File last modified date** (inspector label); keep grid column name unchanged. |
| **Q2** | Multi-part models in one folder: show **this file’s** mtime only, or **newest mtime among supported files in the same library subfolder**? | **This file only** (per catalog row). Aggregation would need new queries and ambiguous folder boundaries. |
| **Q3** | Read **live from disk** when the inspector opens vs show **DB `mtime`** (refreshed on import/rescan/rename)? | **DB `mtime` only** for v1 (no new command, matches Details column, works for LAN cache). |
| **Q4** | When `missing`, show last known date, hide the field, or show only “Missing”? | **Show last known formatted date** plus muted **File missing on disk**. |
| **Q5** | For `sourceArchive` rows, add a footnote that the date is the **library file**, not the original archive? | **No extra footnote**; existing **From archive:** line is enough. |
| **Q6** | Should opening the inspector trigger a **lightweight mtime refresh** for that one file (stat disk, update DB if changed)? | **No** in v1; user runs rescan to pick up external edits (consistent with sort). |
| **Q7** | Include **time** in the format or date-only? | **Short date + short time** via existing `formatFileDate` (same as Details/Downloads). |
| **Q8** | LAN client: if host row is stale until sync, is DB-backed display acceptable? | **Yes**; same as other metadata on cached rows. |

---

## 8. Assumptions stated

- Jason’s screenshot refers to the **library** inspector (`Inspector.tsx`), not the Downloads inspector (which already shows **Modified**).
- “File last modified” means filesystem last-write time of the **catalogued asset file**, not `imported_at`, not print history, and not DB metadata edit time.
- Implementation scope is display-only; changing when/how `mtime` is indexed is out of scope unless Q3/Q6 are overridden.