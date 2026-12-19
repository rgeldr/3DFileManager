# Downloads delete, folder-picker scroll, library search folders

Planning only. No application code in this change.

**Status:** not started (plan only). Implementation waits on Jason’s approval (reply **Defaults** on the open questions, or specify overrides).

**Global constraints for the implementation PR(s):**

- Karpathy: minimum code, surgical diffs; touch only what these three items require.
- TDD: write failing unit tests first for every non-visual behavior; confirm the new tests fail for the expected reason; then implement. Pure CSS/layout is exempt only when named explicitly.
- Unit tests for all new and changed functions; `npm run test:unit` must keep Vitest statement/branch/function/line gates at **80%+** (`vitest.config.ts`).
- Rust: unit-test `*_work` / DB / downloads helpers with `cargo test --lib`. Do **not** add a Tauri command harness. Do not add extra Rust function-coverage extraction. Do not regress `scripts/rust-coverage.mjs` floors (regions **81.7%**, functions **59.7%**, lines **82.0%**). The 60.05% figure is a stop line for extra extraction work, not a new floor.
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`), add tests for gaps in new/changed symbols, re-run until those gaps close. Include ratios, untested gaps, and blast radius in the implementation PR description. Static test linkage is not executed coverage.
- Version bumps only via `npm run version:bump` when shipping.
- Run `/review-bugbot` on the implementation PR (or document manual review if unavailable).
- Never commit Tauri updater signing private key/password (public repo).

---

## 1. Downloads list — right-click Delete (Recycle Bin)

### Problem

The Downloads view context menu (`DownloadsContextMenu`) exposes only **Add to library** and **Show in Explorer**. Jason wants **Delete** that sends the selected download file(s) and archive(s) to the Windows Recycle Bin, for one row and for a multi-selection.

The Downloads view is a Details list (`DownloadsGrid`), not the library icon grid. Rows are files and archives only. `list_downloads_walk` in `src-tauri/src/downloads.rs` skips directories, so Delete never targets a Downloads folder.

### Investigation — root cause

| Symptom | Cause | Key locations |
| --- | --- | --- |
| No Delete action | The Downloads menu was shipped with two items. Downloads rows have no catalog id, so they were never wired to a recycle path. | `src/components/dialogs/DownloadsContextMenu.tsx` |
| Recycle Bin for loose paths already exists | `trash::delete` runs inside `import::recycle_paths_with`. The Tauri command `recycle_paths` calls `recycle_paths_work` with **empty roots**. The frontend wrapper `api.recyclePaths` exists, but the UI today recycles import originals through `api.recycleLastImport`, not `api.recyclePaths`. Directories in a path list are skipped. A missing path is skipped and is **not** added to `failed`. | `src/api.ts`, `src-tauri/src/commands/files.rs` (`recycle_paths`, `recycle_paths_work`), `src-tauri/src/import/cleanup.rs` |
| Catalog delete is the wrong tool | Library files use `api.deleteFiles` (catalog row + recycle after `contained_library_file`). Downloads rows are absolute paths with no catalog id. | `src/hooks/useKeyboardShortcuts.ts`, `src-tauri/src/commands/files.rs` (`delete_files_work`) |
| `recycle_paths` is not Downloads-safe by itself | The command recycles any caller-supplied path. **Show in Explorer** already refuses a path outside the saved Downloads folder via `allowed_reveal_target`. Delete must use the same containment check before `trash::delete`. Do **not** tighten the existing `recycle_paths` command: import recycle uses `recycle_paths_work` with source paths that are not required to sit in Downloads. | `src-tauri/src/commands/downloads.rs` (`reveal_path`, `reveal_download_path_work`), `src-tauri/src/downloads.rs` (`allowed_reveal_target`) |
| Refresh after recycle will not update Downloads | `runDiskOp` calls `refreshLists` when `after` is omitted, and on throw. `refreshLists` returns immediately when `browse.type === "downloads"`. `recycle_paths` also emits `library-changed` with kind `files`; `useLibraryChanged` then calls `refreshLists`, which again no-ops on Downloads. | `src/hooks/useLibrary.ts` (`runDiskOp`, `refreshLists`), `src/hooks/useLibraryChanged.ts` |

**Selection contract (unchanged):** `DownloadsGrid` right-click calls `contextMenuDownloadSelection`. Right-click on an unselected row replaces the selection with that path. Right-click on an already selected row keeps the current selection. **Add to library** uses `menu.selection`. **Show in Explorer** uses `menu.path` (the right-clicked row only). **Delete** uses **`menu.selection`**.

**Delete key today:** Downloads rows live inside `.grid-wrap`, so `deleteKeyFocus` returns `"grid"`. Catalog `selected` is cleared while Downloads is open, and Downloads rows have no `data-grid-folder`, so Delete currently does nothing. Leave that unchanged unless open question #3 is overridden. `useKeyboardShortcuts` does not treat `downloadsMenu` as a blocking dialog.

### Recommended design (minimal)

1. Add a third text `menuitem` labeled **Delete** after **Show in Explorer**. This menu has no icons today; match that style.
2. Add `recycle_download_paths_work` next to the other Downloads helpers:
   - Load the saved Downloads folder. If unset or missing, return an error.
   - For each path, require `allowed_reveal_target` (canonicalize, stay inside the Downloads root, reject a redirected root). Collect rejected paths into `failed` with the existing error text; do not recycle them.
   - Recycle the allowed paths with `recycle_paths_work` / `recycle_paths_with` (same `trash::delete` path as import recycle). Pass empty roots so emptied Downloads subfolders are **not** pruned (`prune_emptied_subfolders` only walks `roots`).
   - Expose a Tauri command (for example `recycle_download_paths`) and `api.recycleDownloadPaths`. Do not call unguarded `api.recyclePaths` from the menu.
3. In `DownloadsContextMenu`, read `runDiskOp`, `refreshDownloads`, `setDownloadsSelected`, and `setError` from `LibraryModel` (already returned by `useLibrary`):
   - One path: title `Deleting "<basename>"...`, success `Deleted "<basename>"`.
   - Several paths: title `Deleting N files...`, success `Deleted N files`.
   - `cancellable: true`, cancelled `Delete cancelled`.
   - `run`: call `api.recycleDownloadPaths([...menu.selection])`. If `failed` is non-empty and the op was not cancelled, `setError(failed.join("\n"))` and still return the outcome so `after` runs. Do not throw for partial failure: `runDiskOp` skips `after` on throw, and its catch path calls `refreshLists`, which does not reload Downloads.
   - `after`: `await refreshDownloads()`. Then set Downloads selection to the intersection of the previous selection and the paths still present in the refreshed list (failed rows stay selected; recycled rows drop out). If the refresh fails, `setError` and leave selection as-is.
4. No confirmation dialog unless open question #1 is overridden. Library file Delete also recycles immediately.

### Edge cases

- Multi-select: Delete recycles every path in `menu.selection`, not only `menu.path`.
- Right-click on an unselected row: selection becomes that one path, then Delete recycles that one file.
- Archive (`.zip` / `.7z` / `.rar`): recycle the archive file itself.
- Path outside Downloads, or a symlink whose canonical target leaves Downloads: reject; do not recycle.
- Missing file: backend skip (existing `recycle_paths_work` behavior); refresh removes the stale row.
- Cancel mid-batch: already recycled files stay in the Recycle Bin; `after` still refreshes.
- `libraryBusy`: `runDiskOp` shows the existing busy error and does not start a second disk job.
- Directories are not listed; if a directory path were passed, `recycle_paths_with` would skip it.

### TDD plan (implementation PR)

Write each test, run it, and confirm it fails before writing the matching production code.

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | Rust: `recycle_download_paths_work` recycles a file inside a temp Downloads folder (or records it through the same recycle helper the other cleanup tests use) and rejects a path outside that folder without deleting it. | Containment + recycle work function |
| 2 | Rust: unset Downloads folder returns an error; a missing listed file is skipped and does not fail the batch. | Same work function |
| 3 | `DownloadsContextMenu.test.tsx`: **Delete** is present; click calls `runDiskOp`; `run` passes the full `menu.selection` to `recycleDownloadPaths`, including when `menu.path` is only one of several selected paths. | Menu item + handler |
| 4 | Same file: one selected path uses the basename title; two or more use `Deleting N files...`. | Title strings |
| 5 | Same file: `after` calls `refreshDownloads` and drops recycled paths from selection; a failed path that is still listed stays selected. Partial `failed` calls `setError` and does not skip refresh. | `after` + failure handling |
| 6 | `api.test.ts`: add the new invoke mapping if a new API method is added. Existing `recyclePaths` mapping stays. | `api.ts` |

No new Tauri command-harness test. Cover the command by unit-testing `recycle_download_paths_work`.

**Success criteria**

- Right-click one Downloads row, or a multi-selection, choose **Delete**: progress UI, selected files/archives go to the Recycle Bin, the list refreshes, selection updates.
- A path outside the saved Downloads folder is not recycled.
- Failed paths are reported. Cancel leaves remaining files on disk.
- Library `delete_files` and import **Move to Recycle Bin** stay unchanged.

---

## 2. Add to library folder picker — scroll position on navigate

### Problem

In **Add to library**, after the user scrolls the folder list and opens a subfolder, the list appears scrolled partway down instead of at the top.

### Investigation — root cause

| Symptom | Cause | Key locations |
| --- | --- | --- |
| Subfolder opens mid-list | `.folder-picker-list` is the scroll container (`max-height: 220px; overflow: auto`). The same DOM node (`listRef`) is reused when `browse` changes. Immediate children are replaced, but **`scrollTop` is never reset**. A previous offset remains, so a shorter child list opens in the middle or past the last row. | `src/components/FolderPicker.tsx` (`listRef`, `.folder-picker-list`), `src/styles/dialogs.css` (`.folder-picker-list`) |
| Not a virtualized window | The picker maps every `immediateChildFolders` row. There is no `visibleRowWindow` / `scrollTop` slice. Resetting `scrollTop` on the reused list node is sufficient. | `src/components/FolderPicker.tsx`, `src/lib/folderPicker.ts` |
| Focus / `scrollIntoView` is not the click-navigation cause | On `browseKey` change, an effect sets `focusIndex` to `-1` and, unless a text field is focused, calls `listRef.current?.focus()`. Focusing the listbox does not set its `scrollTop` to 0. The `scrollIntoView({ block: "nearest" })` effect runs only when `focusIndex >= 0`. Clicking a row changes `browse` without first setting a keyboard highlight. | `src/components/FolderPicker.tsx` (effects on `browseKey` and `focusIndex`) |
| Same bug on every folder change | Row click, twist click (the twist is inside the row `onClick`), breadcrumb, **Up**, Backspace in `AddToLibraryDialog`, and Enter all change `browse` / `browseKey`. | `FolderPicker.tsx`, `AddToLibraryDialog.tsx` |
| Library grid is a different scroller | `FileGrid` sets `scrollRootRef` `scrollTop = 0` when **`view`** (grid size / list / details) changes. That effect does not run on library folder navigation, and it does not touch the picker. The picker needs its own reset. | `src/components/FileGrid.tsx` |

`immediateChildFolders` sorts by name. After a reset, the first child is the first name in that order.

### Recommended design (surgical)

In the existing `useEffect` keyed on `browseKey`, after `setFocusIndex(-1)`:

```ts
const list = listRef.current;
if (list) {
  try {
    list.scrollTop = 0;
  } catch {
    // Some test doubles expose scrollTop as read-only.
  }
}
```

Keep the current focus behavior. Do not remount with `key={browseKey}`. Do not add virtualization.

### TDD plan (implementation PR)

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | `FolderPicker.test.tsx`: harness with enough root folders to scroll, set the listbox `scrollTop` to a non-zero value, click a folder that has a child, assert `scrollTop === 0` and the child list is showing. | Reset in the `browseKey` effect |
| 2 | Same file: from a nested folder, change place with breadcrumb and with **Up**; each asserts `scrollTop === 0`. | Same effect (browseKey already changes) |
| 3 | Same file: keyboard ArrowDown still calls `scrollIntoView` (existing test stays). After Enter into a folder, `scrollTop === 0`. | No change to the highlight scroll path except the reset on browse |

**Success criteria**

- After scrolling, click, twist, breadcrumb, **Up**, Backspace, or Enter opens the next folder list at the first row.
- Arrow keys still move the highlighted row into view.
- Creator/tag fields keep focus; the list still resets when the folder changes.

---

## 3. Library search — include matching folders

### Problem

With search text such as `MTG` and **Entire library** or **Current folder**, the center pane lists matching **files** only (`MTG Life Counter inner PBT ECC`, `MTG_Life_Counter`). A matching folder such as `MTG Life Counter` under `Games` is omitted.

### Investigation — root cause

| Symptom | Cause | Key locations |
| --- | --- | --- |
| Folders vanish as soon as search (or any filter) is active | `App.tsx` passes `centerSubfolders(...)` to `FileGrid` as `folders`. `centerSubfolders` returns `[]` whenever `browseIsFiltered` is true. A query with any letter or number counts as filtered. Unfiltered browse shows only direct children of the current place. | `src/lib/tagFilter.ts` (`centerSubfolders`, `browseIsFiltered`), `src/App.tsx` (`subfolders`) |
| File search never looks at folder names | `refreshLists` loads files with `api.listFiles`. `query_files` joins `files_fts` when `fts_match(query)` returns a MATCH string. FTS columns are `sort_name`, `original_name`, `creator`, `notes`, `tags_text`. Folder rows live in `folders` and are already in the bootstrap tree (`useLibrary` `folders`). | `src/hooks/useLibrary.ts`, `src-tauri/src/db/listing.rs`, `src-tauri/src/db/rows.rs` (`fts_match`), `src-tauri/src/db/schema.rs` |
| Scope rules for files | Entire library, or Current folder while browsing the library root, lists files with folder filter `all`. Current folder while browsing a folder lists the **subtree**. Downloads does not query the catalog; search controls are disabled. | `libraryListScope` in `src/lib/tagFilter.ts`; `src/lib/tagFilter.test.ts` (`limits filtered search to the folder subtree…`) |

**How folders render and open today**

- `FileGrid` builds `items` as folders first, then files. That order is the same in large/medium/small tiles, list, and details.
- Those views are virtualized (`visibleGridWindow` / `visibleRowWindow`) against `.grid-wrap`. Extra folder rows are just more items in that window. No separate search view.
- Tile: `folder-tile`, name under the icon, meta `Folder`. List: `ListRow`. Details: `DetailsFolderRow` (name only; size/date/creator cells empty). Label is `folder.name`, not `relpath`.
- Single click clears file selection and focuses the folder. **Double-click** calls `onOpenFolder`. `App.tsx` `onOpenFolder` sets `browse` to that folder and clears file selection. It does **not** clear `query`.
- If search text stays set after opening a folder, `libraryListScope` stays in search mode (`all` or `subtree`). The pane would still show search hits, not that folder’s unfiltered contents. Folder results are not useful unless opening one leaves search mode (open question #9).
- Right-click on a folder still uses `onFolderContextMenu`. Keep that.

**Filters today**

- Tag filter, type filter, or creator filter all make `browseIsFiltered` true, including with an empty query. Folders are hidden in those states. File tag/type/creator filters do not apply to folders (folders have no tags, types, or creator).

### Recommended design (minimal)

**A. Query tokens and folder-name match (frontend)**

Keep helpers in `src/lib/tagFilter.ts` unless that file becomes hard to follow; then use `src/lib/searchMatch.ts`.

- `searchQueryTokens(query)` — same as `fts_match`: split on whitespace, keep alphanumeric characters in each token, drop empty tokens. Cover the cases already asserted for `fts_match` in `src-tauri/src/db/tests_listing.rs` (`hello world` → `hello`, `world`; `Gate_1!` → `Gate1`; blank / `***` → no tokens).
- `folderNameMatchesTokens(name, tokens)` — case-insensitive; every token must match the **start of a word** in `name`. A word starts at the beginning of the string or after a non-alphanumeric character. So `MTG` matches `MTG Life Counter` and `MTG_Life_Counter`. `Life` matches `MTG Life Counter`. `TG` does not match `MTG`. Query `MTG Life` requires both tokens.

This is a name matcher for folders. File search stays on FTS5 `unicode61`. Do not add a folders FTS table in this change.

**B. `gridFolderRows`**

Replace the `centerSubfolders` call in `App.tsx` with `gridFolderRows`, which needs `scope: settings.searchScope`.

- Downloads: `[]` (same as today).
- No active letter/number query: keep current `centerSubfolders` behavior, including hiding folders when creator, tags, or types are set and the query is empty.
- Active query:
  - Tag and/or type filters active: `[]` (open question #4 default).
  - Creator filter active: `[]` (open question #6 default).
  - Otherwise return folders whose **name** matches the tokens, sorted with the same `localeCompare` options as `centerSubfolders`.
  - Scope, matching file search:
    - Entire library: every matching folder in the tree.
    - Current folder and `browse.type === "folder"`: matching folders in that folder’s subtree (descendants). Do not include the open folder itself (open question #10 default).
    - Current folder and library root: every matching folder in the tree, because file search at root with Current folder already uses `all`.
  - A nested match is included even when it is not a direct child of the current place. That is required for `MTG Life Counter` under `Games` while searching the library or a parent folder.

**C. Opening a folder result**

Keep the existing double-click path and folder context menu. When `onOpenFolder` runs and the query is active, also `setQuery("")` if open question #9 default stands, so the destination shows that folder’s contents. Leave creator, tags, and types unchanged.

**D. Truncation and empty state**

- Folder matches do not count toward `LIBRARY_SEARCH_LIMIT` (file cap for entire-library file search). Default: no separate folder cap (open question #7).
- Folders still render before files. The truncated-search banner stays tied to the file page.
- If at least one folder matches, `FileGrid` does not show the empty message, even when no files match.
- If nothing matches, keep `No files match the current filters`.

**E. Wiki**

Update `docs/wiki/Searching-and-Filtering.md`: a search also lists folders whose names match; double-click opens the folder; tag, type, and creator filters hide folder results under the defaults above.

### Edge cases

- Entire library vs Current folder, including Current folder at the library root.
- Nested folder match while browsing a parent or the root.
- Two folders with the same name in different parents: both rows show `folder.name`. Default label stays the name (open question #8). Optional `title={folder.relpath}` is allowed if it stays a one-line details/tile tooltip change; not required for Defaults.
- Punctuation-only query (`***`): `browseIsFiltered` is false, so the pane stays in normal folder browse. Same as file search (`fts_match` returns none).
- Search on Downloads: unchanged; controls disabled; no folder rows.
- Virtualized list/details/grid: matching folders participate in the same item window as files.
- Clearing search restores direct-child folders.

### TDD plan (implementation PR)

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | Token tests: `MTG`, `hello world`, `Gate_1!`, blank, `***`. | `searchQueryTokens` |
| 2 | Name tests: `MTG` matches `MTG Life Counter` and `MTG_Life_Counter`; `Life` matches `MTG Life Counter`; `TG` does not match `MTG`; `MTG Life` requires both tokens; case-insensitive. | `folderNameMatchesTokens` |
| 3 | `gridFolderRows`: empty query still returns direct children in name order; query `MTG` returns `MTG Life Counter` even when it is nested under `Games`. | `gridFolderRows` |
| 4 | Scope: browse `Games`, Current folder, query `MTG` excludes a matching folder outside that subtree; Entire library includes it. Current folder at root includes matches anywhere. The open folder itself is omitted when only its own name matches. | Scope filter via parent chain or `relpath` |
| 5 | Query plus tag, type, or creator filter → no folder rows. Empty query plus creator filter → no folder rows (today’s behavior). | Guards |
| 6 | `FileGrid.test.tsx`: with a folders prop that includes a search hit, large, list, and details each render the folder name; double-click calls `onOpenFolder`. | No FileGrid API change if `folders` is already the input |
| 7 | `App` / open handler: opening a folder while query is `MTG` clears the query (if #9 default). | `onOpenFolder` in `App.tsx` |
| 8 | Update the existing `centerSubfolders` test that expects `[]` for query `x` only if that function’s contract changes. Prefer leaving `centerSubfolders` as the unfiltered helper and testing the new search branch on `gridFolderRows`. | Wiring |

No new Rust command. `cargo test --lib` stays the existing suite unless a downloads recycle helper from item 1 is in the same PR.

**Success criteria**

- Search `MTG` with Entire library shows the `MTG Life Counter` folder and the matching files.
- Current folder inside `Games` shows that nested folder; Current folder does not show a match that lives outside the open folder’s subtree.
- Large, list, and details all show the folder row. Double-click opens it. With the default for #9, the query clears and the folder contents appear.
- Tag, type, and creator filters follow the approved defaults.
- `npm run test:unit` stays at 80%+; graph-coverage gaps on new/changed symbols are closed.

---

## Suggested implementation PR shape

One PR is enough if the diff stays limited to these three items. Picker scroll can ship alone if needed.

Implementation branch: `cursor/<topic>-8700`. Version bump with `npm run version:bump` only when shipping.

---

## Open questions (reply **Defaults** to accept every default)

1. **Downloads Delete confirmation** — Confirm “Send to Recycle Bin?” or recycle immediately like library file Delete?  
   **Default:** Immediate, no confirm.

2. **Downloads Delete label** — **Delete** or **Move to Recycle Bin**?  
   **Default:** **Delete**. Progress/success text uses the same “Deleting…” / “Deleted…” pattern as library files.

3. **Downloads Delete key** — Bind Delete while the Downloads list is focused?  
   **Default:** No. Context menu only.

4. **Folder results when tag or type filters are on** — Show name-matching folders?  
   **Default:** No. Hide folder rows whenever a tag or type filter is active.

5. **Folder results when Creator is set and the query is empty** — Show folders?  
   **Default:** No. Keep today’s behavior (folders hidden).

6. **Folder results when Creator and a query are both set** — Show name-matching folders?  
   **Default:** No. Creator filter still hides folder rows.

7. **Cap on folder matches** — Apply `LIBRARY_SEARCH_LIMIT` (5000) to folders?  
   **Default:** No. List matching folders first; file truncation unchanged.

8. **Match folder name or path** — Name only, or also `relpath` segments?  
   **Default:** Name only. Row label stays `folder.name`.

9. **Open a folder from search results** — Clear the search text so the folder contents show?  
   **Default:** Yes. Clear the query only. Leave creator, tags, types, and scope as they are. Double-click remains the open gesture; single click still focuses.

10. **Include the currently open folder in Current-folder search if its own name matches?**  
    **Default:** No. Descendants only.

---

## Plan-PR review notes

`/review-bugbot` is not available as a runnable command in this agent environment. This docs-only PR was reviewed by hand against the repository:

- Paths and symbols above were checked in the current tree (`DownloadsContextMenu`, `DownloadsGrid`, `recycle_paths` / `recycle_paths_work` / `recycle_paths_with`, `allowed_reveal_target`, `FolderPicker`, `centerSubfolders`, `libraryListScope`, `FileGrid` folder click vs double-click, `runDiskOp` refresh behavior).
- Item 1 now requires Downloads containment; unguarded `recycle_paths` is not treated as sufficient.
- Item 2 records that the picker is a reused overflow list, not a virtualized grid.
- Item 3 records grid/list/details rendering, double-click open, filter interaction, Current-folder-at-root scope, and the need to leave search mode when opening a folder.
- No signing secrets. No production code in this PR.

## Implementation PR checklist

- [ ] Jason approves the plan (**Defaults** or edits)
- [ ] Failing tests first, then implementation
- [ ] `npm run test:unit` (80%+ gates)
- [ ] `cargo test --lib`; rust coverage floors unchanged; no command harness
- [ ] Graph-coverage summary in the implementation PR body
- [ ] `/review-bugbot` or manual review documented
- [ ] `npm run version:bump` if releasing
- [ ] Do not merge until Jason merges
