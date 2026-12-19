# Downloads delete, folder-picker scroll, library search folders

Planning only. No application code in this change.

**Status:** not started (plan only). Implementation waits on Jason’s approval (reply **Defaults** on the open questions, or specify overrides).

**Global constraints for the implementation PR(s):**

- Karpathy: minimum code, surgical diffs; touch only what these three items require.
- TDD: failing unit tests first for every non-visual behavior; pure CSS/layout exempt only when named explicitly.
- Unit tests for all new and changed functions; `npm run test:unit` must keep Vitest statement/branch/function/line gates at **80%+** (`vitest.config.ts`).
- Rust: unit-test `*_work` / DB helpers with `cargo test --lib`; do **not** add a Tauri command harness; do not regress `scripts/rust-coverage.mjs` floors (today **59.7%** function, **81.7%** regions, **82%** lines).
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`), add tests for gaps in new/changed symbols, re-run until those gaps close; include ratios, untested gaps, and blast radius in the PR description.
- Version bumps only via `npm run version:bump` when shipping.
- Run `/review-bugbot` on the implementation PR (or document manual review if unavailable).
- Never commit Tauri updater signing private key/password (public repo).

---

## 1. Downloads context menu — Delete (Recycle Bin)

### Problem

In **Downloads**, the grid context menu (`DownloadsContextMenu`) exposes only **Add to library** and **Show in Explorer**. Jason wants **Delete** that sends the selected download file(s)/archive(s) to the Windows Recycle Bin, with correct single- and multi-select behavior.

### Investigation — root cause

| Symptom | Cause | Key locations |
| --- | --- | --- |
| No Delete action | Menu was implemented with two items only; downloads were never wired to a recycle path. | `src/components/dialogs/DownloadsContextMenu.tsx` |
| Safe recycle mechanism exists for non-catalog paths | `api.recyclePaths` → `recycle_paths` → `import::recycle_paths_with`, which calls `trash::delete` per **file** (directories in the path list are skipped intentionally). Same stack used after import (“Move to Recycle Bin”). | `src/api.ts`, `src-tauri/src/commands/files.rs`, `src-tauri/src/import/cleanup.rs` |
| Catalog file delete is different | Library files use `api.deleteFiles` (DB row + recycle); not appropriate for Downloads rows (absolute paths, no catalog id). | `src/hooks/useKeyboardShortcuts.ts`, `src-tauri/src/commands/files.rs` |

**Selection contract (unchanged):** right-click on an unselected row replaces selection; right-click inside selection keeps it. **Add to library** uses `menu.selection`; **Show in Explorer** uses `menu.path` (right-clicked row). **Delete** should use **`menu.selection`** (all selected paths), matching multi-select import.

### Recommended design (minimal)

1. Extend `DownloadsContextMenu` with a third `menuitem`, label **Delete**, placed after **Show in Explorer** (text-only buttons, same as existing items — no icons in this menu today).
2. Wire `runDiskOp` + `api.recyclePaths` from `LibraryModel` (already on `app` via `useLibrary`):
   - Title: one file → `Deleting "<basename>"...`; many → `Deleting N files...`
   - `cancellable: true`, success/cancelled strings matching inspector/grid delete tone
   - `run: () => api.recyclePaths([...menu.selection])`
   - `after`: `refreshDownloads()`; `setDownloadsSelected` remove recycled paths (or clear selection if empty intersection); surface `outcome.failed` via `setError` when not cancelled (same pattern as import summary recycle failure)
3. Do **not** add a confirmation dialog unless Jason overrides open question #1 (default: immediate recycle like Delete key on library files).

### TDD plan (implementation PR)

| Step | Test (write first, verify red) | Implementation |
| --- | --- | --- |
| 1 | `DownloadsContextMenu.test.tsx`: clicking **Delete** calls `runDiskOp` with `recyclePaths` and full `menu.selection` | Add button + handler |
| 2 | Same file: single vs multi title strings; passes `menu.selection` not only `menu.path` | Title helper inline or tiny pure function if reused |
| 3 | `after` behavior: mock `refreshDownloads`, `setDownloadsSelected`, assert paths pruned from selection | Hook `after` callback |
| 4 | Optional: `api.test.ts` already covers `recyclePaths` invoke shape — no change unless signature changes | — |

**Success criteria**

- Right-click one or more Downloads rows → **Delete** → progress dialog → files/archives in selection go to Recycle Bin; list refreshes; selection updates.
- Failed paths reported; cancel leaves files on disk.
- Directories in selection are ignored by backend (existing behavior); no crash.

---

## 2. Add to library folder picker — scroll position on navigate

### Problem

In **Add to library**, after navigating into a subfolder in `FolderPicker`, the folder list appears scrolled partway down instead of at the top.

### Investigation — root cause

| Symptom | Cause | Key locations |
| --- | --- | --- |
| Subfolder opens mid-list | `.folder-picker-list` is a single scroll container; **`scrollTop` is not reset** when `browse` / `browseKey` changes. Scrolling at the library root leaves a non-zero `scrollTop`; opening a shorter child list shows the viewport offset into empty space or middle rows. | `src/components/FolderPicker.tsx` (`.folder-picker-list` on `listRef`) |
| Not primarily focus/scrollIntoView | On folder change, `useEffect` sets `focusIndex` to `-1` and refocuses the listbox; the `scrollIntoView` effect only runs when `focusIndex >= 0` (keyboard highlight). Click navigation does not change `focusIndex` before browse changes, but the stale **`scrollTop` dominates**. | `FolderPicker.tsx` lines 34–44 |
| Contrast: main library grid resets scroll | `FileGrid` sets `node.scrollTop = 0` when the view changes. | `src/components/FileGrid.tsx` |

### Recommended design (surgical)

In the `useEffect` keyed on `browseKey` (same hook that resets `focusIndex`):

```ts
try {
  listRef.current.scrollTop = 0;
} catch {
  // test doubles may expose read-only scrollTop
}
```

Mirror the `FileGrid` comment/pattern. No new DOM container, no `key={browseKey}` remount (avoid focus loss side effects beyond today’s behavior).

### TDD plan (implementation PR)

| Step | Test (write first, verify red) | Implementation |
| --- | --- | --- |
| 1 | `FolderPicker.test.tsx`: render harness with many root folders, set `scrollTop` on listbox, click into subfolder → assert `scrollTop === 0` | `scrollTop = 0` in `browseKey` effect |
| 2 | `FolderPicker.test.tsx`: breadcrumb navigate to another folder resets scroll | Same effect covers `browseKey` |
| 3 | Existing keyboard `scrollIntoView` test remains green | No change to focus path |

**Success criteria**

- Click folder row, twisty, breadcrumb, or **Up** — list always shows from the first row.
- Keyboard navigation still scrolls the active row into view.

---

## 3. Library search — include matching folders

### Problem

With search text active (e.g. `MTG`) and **Entire library** or **Current folder** scope, results list **files** only. Folders whose names match (e.g. `MTG Life Counter` under `Games`) are omitted.

### Investigation — root cause

| Symptom | Cause | Key locations |
| --- | --- | --- |
| Folders disappear when searching | `centerSubfolders` returns `[]` whenever `browseIsFiltered` is true (including non-empty `query`). Unfiltered browse shows direct children only. | `src/lib/tagFilter.ts` (`centerSubfolders`), `src/App.tsx` (`subfolders` → `FileGrid` `folders` prop) |
| File search is FTS-backed | `list_files` / `query_files` joins `files_fts` when `fts_match(query)` builds token prefixes (`hello*` per word). | `src-tauri/src/db/listing.rs`, `src-tauri/src/db/rows.rs` (`fts_match`) |
| No folder search API | Folder names live in `folders` table / bootstrap tree only; search never queries them. | `useLibrary.refreshLists` → `api.listFiles` only |

**Grid behavior today:** `FileGrid` builds `items = [...folders, ...files]`; folder tiles/rows use `onOpenFolder` → `setBrowse({ type: "folder", id })`. Search-mode folder rows should reuse the same rendering and navigation (no catalog selection for folders).

### Recommended design (minimal)

**A. Shared name matching (frontend, mirror FTS tokens)**

Add pure helpers in `src/lib/tagFilter.ts` (or `src/lib/searchMatch.ts` if keeping `tagFilter` smaller):

- `searchQueryTokens(query: string): string[]` — same rules as `fts_match`: split whitespace, strip non-alphanumeric per token, drop empty (tests can cite Rust `fts_match` cases in `src-tauri/src/db/tests_listing.rs`).
- `folderNameMatchesTokens(name: string, tokens: string[]): boolean` — each token matches the **start of a word** in `name` (word boundary = start of string or non-alphanumeric), case-insensitive. Aligns with wiki copy in `docs/wiki/Searching-and-Filtering.md`.

**B. `searchMatchingFolders`**

New function replacing the “hide all folders when filtered” branch for **name search only**:

```ts
export function gridFolderRows(input: {
  folders: FolderRow[];
  browse: Browse;
  query: string;
  creator: string;
  selectedTagCount: number;
  selectedTypeCount: number;
  scope: SearchScope;
}): FolderRow[]
```

- No query (or whitespace-only): delegate to existing `centerSubfolders` behavior.
- Query active:
  - If **tag and/or type filters** active: return `[]` (folders have no tags/types) — see open question #4 default.
  - If **creator** filter active: return `[]` unless Jason chooses otherwise (open question #5).
  - Scope: mirror `libraryListScope` folder semantics:
    - **Entire library** + query → all folders in tree matching tokens, sorted by `localeCompare` name order.
    - **Current folder** + `browse.type === "folder"` → matching folders in **subtree** of that folder (include the folder itself if its name matches? default **no** — only descendants; open question #6).
    - **Current folder** at root → matching folders under library root subtree (equivalent to all folders whose `parentId` chain stays in scope).

**C. Wire `App.tsx`**

Replace `centerSubfolders({...})` with `gridFolderRows({ ..., scope: settings.searchScope })`.

**D. Truncation**

Folder rows do not count toward `LIBRARY_SEARCH_LIMIT` file cap (default). Optional cap on folder matches (e.g. 500) only if profiling shows need — open question #7.

**E. Wiki**

One paragraph update in `docs/wiki/Searching-and-Filtering.md`: search returns matching **folders** (name) plus files; folder results open the folder on click/double-click like normal.

### TDD plan (implementation PR)

| Step | Test (write first, verify red) | Implementation |
| --- | --- | --- |
| 1 | `searchMatch.test.ts` or `tagFilter.test.ts`: tokenization parity cases (`MTG`, `hello world`, `Gate_1!`) | `searchQueryTokens` |
| 2 | Name match: `MTG Life Counter` matches `MTG`; `Life` does not match `MTG`; multi-token AND | `folderNameMatchesTokens` |
| 3 | `gridFolderRows`: unfiltered still returns direct children; query `MTG` returns matching folder anywhere in library tree | `searchMatchingFolders` / `gridFolderRows` |
| 4 | Scope: current folder `Games` + query does not return matching folder outside subtree | Scope filter using folder parent chain / `relpath` |
| 5 | Tag or type filter active + query → no folder rows | Guard in `gridFolderRows` |
| 6 | `App.test.tsx` or `FileGrid.test.tsx`: with query, matching folder tile renders and `onOpenFolder` fires (if not already covered via integration-style test) | Wire in `App.tsx` |

**Rust:** no new commands required for MVP (folders already in bootstrap). If Jason later wants DB-side folder FTS, that is a separate PR.

**Success criteria**

- Search `MTG` (entire library) shows `MTG Life Counter` folder and matching files.
- Click/double-click folder result navigates into that folder; file selection clears (existing `onOpenFolder`).
- Creator/tag/type filters behave per approved defaults.
- `npm run test:unit` and `cargo test --lib` pass; graph-coverage gaps on new symbols closed.

---

## Suggested implementation PR shape

One PR is fine if diff stays focused; otherwise:

1. **QoL bundle:** all three items (expected small surface).
2. Or split: (2) picker scroll alone; (1)+(3) together.

Branch naming: `cursor/<topic>-8700` per cloud agent rules. Bump version with `npm run version:bump` when shipping.

---

## Open questions (reply **Defaults** to accept all defaults)

1. **Downloads Delete confirmation** — Show a “Send to Recycle Bin?” confirm for Delete, or recycle immediately like library file Delete?
   - **Default:** Immediate (no confirm).

2. **Downloads Delete label** — **Delete** vs **Move to Recycle Bin**?
   - **Default:** **Delete** (menu label); toast/progress text may say Recycle Bin where helpful.

3. **Downloads Delete keyboard** — Bind **Delete** key while Downloads grid focused?
   - **Default:** No (context menu only in v1).

4. **Folder search vs tag/type filters** — When tags and/or file types are filtered, show name-matching folders?
   - **Default:** No — folder rows only when search text (or creator-only per #5) drives the result set; tag/type filters hide folder rows.

5. **Folder search vs creator filter** — When **Creator** is set but query is empty, show folders?
   - **Default:** No change to today (folders hidden whenever creator filter active).

6. **Folder search vs creator + query** — When both creator and query active, show name-matching folders?
   - **Default:** No — creator filter still suppresses folder rows.

7. **Folder search cap** — Apply `LIBRARY_SEARCH_LIMIT` to folder matches?
   - **Default:** No cap (folder count ≪ file count); list folders first, then truncated file banner unchanged.

8. **Match folder relpath** — Match query against folder **name only**, or also path segments (`Games/MTG Life Counter`)?
   - **Default:** **Name only** (consistent with visible grid label).

---

## Manual review notes (plan PR)

`/review-bugbot` is intended for implementation PRs; this change is **docs-only**. Reviewed plan for: no signing secrets, scope bounded to three items, TDD ordering, and alignment with existing `recycle_paths` / `centerSubfolders` / `FolderPicker` behavior.

## Implementation PR checklist

- [ ] Jason approves plan ( **Defaults** or edits )
- [ ] Branch `cursor/downloads-search-qol-8700` (or split branches)
- [ ] Red → green tests per sections above
- [ ] `npm run test:unit` (80%+ gates)
- [ ] `cargo test --lib`; rust coverage floors unchanged
- [ ] Graph-coverage summary in PR body
- [ ] `/review-bugbot` or manual review documented
- [ ] `npm run version:bump` if releasing
- [ ] Do not merge until Jason merges