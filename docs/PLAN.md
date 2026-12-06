# Product plan (agent tasks)

Planning sections for upcoming work. Each section is planning-only until an implementation PR is opened. Agent implementation plans with step-by-step TDD also live under `.cursor/plans/` and `docs/plans/` when a feature needs a long standalone doc.

**Global constraints for every implementation PR derived from this file:**

- Karpathy: minimum code, surgical diffs. Touch only what the task requires.
- Test-first (TDD): write failing unit tests that specify behavior, then implement. Pure visual layout/CSS tweaks are exempt only when named explicitly in the task.
- Unit tests for all new and changed functions; `npm run test:unit` must keep Vitest statement/branch/function/line gates at **80%+** (see `vitest.config.ts`).
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`), add tests for gaps in new/changed symbols, and re-run until those gaps are closed. Include ratios and blast radius in the implementation PR description.
- Version bumps only through `npm run version:bump` / `npm run release` — never hand-edit version fields.
- After implementation, run `/review-bugbot` on the PR and fix every finding with tests (or note unavailability and do a manual review instead).
- CI (`.github/workflows/ci.yml`) must pass before merge.

---

## Folder delete — keyboard, stay-on-parent navigation, recursive context menu

**Status:** not started (plan only). Implementation waits on Jason’s approval of this PR.

**Problem (Jason).** Three related gaps in folder deletion:

1. **Delete key** removes selected files in the main grid but does nothing when the user targets a folder (focused folder tile / list row in the center pane, or equivalent).
2. After deleting a folder, the app jumps to the library **root**; it should remain in the **current parent view** and refresh the listing.
3. Need a folder context-menu action **“Delete Folder and all sub files/folders”** with a clear permanent-delete confirmation (folder name; descendant counts when cheap).

### Investigation — root causes (with references)

| # | Symptom | Root cause | Key locations |
| --- | --- | --- | --- |
| 1 | Delete key ignores folders in the main pane | Delete routing is **sidebar-only** for folders. `deleteKeyCommand` returns `"folder"` only when `focus === "sidebar"`; grid focus with zero file selection returns `null`. `focusedFolderId` reads sidebar `data-tree-key` only, not grid `data-grid-folder` / `data-folder-id`. Folder rows in list/details never enter file selection (`selected={false}` hardcoded; folder tiles have no click-to-select). | ```28:41:src/lib/deleteKey.ts```, ```19:26:src/lib/deleteKey.ts```, ```416:428:src/components/FileGrid.tsx```, ```512:531:src/components/FileGrid.tsx``` |
| 1b | Sidebar Delete key works when a tree row is focused | Already implemented: sidebar focus + `folderId` → `openDeleteFolderConfirm`. | ```33:51:src/hooks/useKeyboardShortcuts.ts```, ```107:115:src/hooks/useKeyboardShortcuts.test.ts``` |
| 2 | Navigate to root after folder delete | `performDeleteFolder` **always** calls `setBrowse({ type: "root" })` and `refreshLists({ type: "root" })` in its `after` hook, ignoring current location. A correct helper already exists for external tree updates but is not used here. | ```403:415:src/hooks/useLibrary.ts```, ```6:28:src/lib/folderBrowseFallback.ts``` |
| 3 | No recursive delete | Backend `delete_folder` rejects non-empty folders (`"Folder is not empty."`); only `remove_dir` on an empty directory + one catalog row. Context menu has a single **Delete** wired to the same empty-only flow. | ```338:367:src-tauri/src/db/folders.rs```, ```58:60:src-tauri/src/commands/library.rs```, ```67:68:src/components/dialogs/FolderContextMenu.tsx```, ```11:14:src/components/dialogs/DeleteFolderDialog.tsx``` |

### Assumptions (explicit)

| Topic | Assumption |
| --- | --- |
| **Empty vs non-empty** | Today’s `delete_folder` / UI copy (“The folder must be empty”) applies only to **empty** folders. No change to that contract for the existing **Delete** context-menu item and empty-only keyboard path. |
| **Recycle Bin vs permanent** | **Files** deleted via `delete_files` go to the **Windows Recycle Bin** (`trash::delete`). **Empty folder** delete removes an empty directory on disk permanently (no recycle). **Recursive folder delete** (new) will **recycle catalogued files** the same way as `delete_files`, then **remove the folder tree** from disk with `remove_dir_all` on the folder’s library-relative path; uncatalogued junk on disk under that tree may be removed with the directory (document in dialog). |
| **“Selected folder” in the grid** | Means the folder row/tile that has **keyboard focus** (`document.activeElement` within `.grid-wrap` and `[data-grid-folder]`), not marquee file selection. Single-click on a folder tile should **clear file selection** and focus the folder (minimal UX so Delete is predictable). |
| **Delete key on non-empty folder** | Because `delete_folder` cannot succeed, Delete key on a non-empty folder opens the **recursive** confirmation dialog (same outcome as the new context-menu item), not a dead-end error. Empty folder → existing empty-folder dialog. |
| **Navigation after delete** | If the user is browsing the deleted folder or a descendant, reuse `browseAfterFolderTreeUpdate` after `reloadTree` (parent folder, or root if parent gone). If they delete a **sibling** or sidebar folder while viewing a parent, **keep `browse` unchanged** and only `refreshLists(browse)` + `reloadTree`. Do **not** force root. |
| **Tauri command tests** | No new full command-harness integration tests; follow existing pattern: unit-test `*_work` functions and DB methods with `cargo test --lib`. Rust **function** coverage floor stays as in `scripts/rust-coverage.mjs` (do not regress). |
| **Version** | Bump only via `npm run version:bump` if the implementation PR needs it; not required for behavior-only changes unless release policy says otherwise. |

### Recommended design (minimal surface)

**A. Grid keyboard + focus (`deleteKey.ts`, `useKeyboardShortcuts.ts`, `FileGrid.tsx`)**

1. Add `focusedGridFolderId(target)` (or extend `focusedFolderId`) — walk `closest("[data-grid-folder]")` when inside `.grid-wrap`.
2. Extend `deleteKeyCommand` priority:
   - Typing / dialog open → no-op (unchanged).
   - Sidebar focus + folder id → `"folder"` (unchanged).
   - Grid focus + `selectedCount > 0` → `"files"` (unchanged).
   - Grid focus + `selectedCount === 0` + grid folder id → `"folder"`.
3. In `useKeyboardShortcuts`, resolve `folderId` for `"folder"` from sidebar **or** grid helper.
4. In `FileGrid`, add `onClick` on folder tiles / `ListRow` / `DetailsFolderRow`: clear selection (`onSelectionChange([])`), focus retained on button; optional `selected` styling when `document.activeElement` matches (or `tabIndex={0}` only — prefer matching file click pattern without adding new selection state if focus alone suffices).

**B. Open correct confirmation (`useLibrary.ts`, dialogs)**

1. Extend `openDeleteFolderConfirm(folderId)` (or split helpers) to fetch **stats** (see Rust below):
   - If `descendantFiles === 0 && descendantSubfolders === 0` (only the folder itself empty) → `deleteConfirm` state for **empty** dialog (existing).
   - Else → `deleteTreeConfirm` state for **recursive** dialog.
2. Keep `DeleteFolderDialog` for empty; add `DeleteFolderTreeDialog` for recursive copy (folder name + counts + permanent warning).
3. `performDeleteFolder` — empty path, unchanged API `api.deleteFolder`.
4. `performDeleteFolderTree` — new `api.deleteFolderTree(id)` with cancellable disk progress where feasible (match `delete_files` cancel semantics if we thread cancel through `block_on_disk`).

**C. Stay on parent after delete (`useLibrary.ts`)**

Replace `after` in both perform* functions with:

```ts
const previousFolders = foldersRef.current; // or snapshot before reloadTree
await reloadTree();
const nextFolders = /* from reloadTree / bootstrap */;
const { browse: nextBrowse } = browseAfterFolderTreeUpdate(browse, previousFolders, nextFolders);
// If deleted id === browse.id or deleted is ancestor of browse, apply nextBrowse; else keep browse
setBrowse(adjustedBrowse);
await refreshLists(adjustedBrowse);
setSelected([]);
```

Extract a small pure helper `browseAfterFolderDelete(deletedId, browse, previousFolders, nextFolders)` in `src/lib/folderBrowseFallback.ts` (TDD) so “delete sibling while in parent” does not change `browse`, and “delete current folder” moves to parent without forcing root.

**D. Rust — stats + recursive delete (`src-tauri/src/db/folders.rs`, `commands/library.rs`, `lib.rs`, `src/api.ts`)**

1. **`folder_delete_stats(id) -> { directChildFolders, directFiles, descendantFolders, descendantFiles }`** using existing `WITH RECURSIVE` pattern (see ```340:340:src-tauri/src/db/listing.rs```). Cheap counts only; no file paths loaded.
2. **`delete_folder_tree(id)`** work function:
   - Collect descendant folder ids (recursive CTE) + all `files` in those folders.
   - `trash_items` + `recycle_and_drop_files` (reuse from `commands/files.rs` — factor shared recycle helper if needed without broad refactor).
   - `remove_dir_all(library_root.join(folder_relpath))` if path exists; tolerate already-missing pieces after recycle.
   - Delete folder rows bottom-up (children before parent) or single CTE-ordered delete + FK-safe order per schema.
   - Emit `LibraryChangeKind::All` like today’s `delete_folder` command.
3. Register command in `lib.rs`; add `api.deleteFolderTree` and `api.folderDeleteStats` (names can match serde).

**E. Context menu (`FolderContextMenu.tsx`)**

- Rename/clarify existing item label to **“Delete”** (empty-only) — optional subtitle in plan: keep label **Delete** but document in tests that non-empty opens recursive from keyboard only; **or** disable empty **Delete** when non-empty with `aria-disabled` and rely on new item. **Recommended:** keep **Delete** → empty confirm only (if non-empty, either hide **Delete** or show empty dialog that explains “not empty” with button to open tree dialog — simplest: **hide** empty **Delete** when stats show non-empty; always show new **“Delete Folder and all sub files/folders”** for `folderId !== null`).
- New menuitem: **“Delete Folder and all sub files/folders”** → `openDeleteFolderTreeConfirm(id)`.

### Files to change (implementation PR)

| Area | Files |
| --- | --- |
| Delete key / focus | `src/lib/deleteKey.ts`, `src/lib/deleteKey.test.ts`, `src/hooks/useKeyboardShortcuts.ts`, `src/hooks/useKeyboardShortcuts.test.ts`, `src/components/FileGrid.tsx`, `src/components/FileGrid.test.tsx` |
| Browse after delete | `src/lib/folderBrowseFallback.ts`, `src/lib/folderBrowseFallback.test.ts`, `src/hooks/useLibrary.ts`, `src/hooks/useLibrary.test.tsx` |
| Dialogs / API | `src/components/dialogs/DeleteFolderDialog.tsx`, `src/components/dialogs/DeleteFolderTreeDialog.tsx` (new), tests, `src/components/dialogs/index.ts`, `src/components/dialogs/FolderContextMenu.tsx`, `src/components/dialogs/FolderContextMenu.test.tsx`, `src/api.ts`, `src/api.test.ts` |
| Rust | `src-tauri/src/db/folders.rs`, `src-tauri/src/db/tests_folders.rs`, `src-tauri/src/commands/library.rs`, `src-tauri/src/commands/tests_library.rs`, `src-tauri/src/lib.rs`, optionally `src-tauri/src/commands/tests_library_events.rs` if event matrix requires new command name |
| Wiring | `src/App.tsx` (if new dialog component), `src/hooks/useLibraryEffects.ts` / `dialogOpen` if new confirm state |

No wiki change required unless Jason wants Library-Maintenance updated (out of scope unless asked).

### Tests — write first (TDD)

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | `deleteKey.test.ts`: grid-focused folder + no file selection → `"folder"`; `focusedGridFolderId` on `[data-grid-folder]`. | Update `deleteKey.ts`. |
| 2 | `useKeyboardShortcuts.test.ts`: Delete on grid folder tile calls `openDeleteFolderConfirm` (mock). | Wire grid `folderId` in hook. |
| 3 | `folderBrowseFallback.test.ts`: `browseAfterFolderDelete` — sibling delete keeps parent browse; deleting browsed folder moves to parent; deleting child while inside parent stays on parent. | Replace `performDeleteFolder` `after` hook. |
| 4 | `useLibrary.test.tsx`: `performDeleteFolder` does **not** set browse to root when deleting sibling. | `useLibrary.ts`. |
| 5 | `FolderContextMenu.test.tsx`: new menu item present; calls tree confirm handler. | Menu + props from `App.tsx`. |
| 6 | `DeleteFolderTreeDialog.test.tsx`: shows name, counts, confirm/cancel. | New dialog component. |
| 7 | `src-tauri` `tests_folders.rs`: stats counts; `delete_folder_tree` removes nested files/folders on disk and catalog; empty tree edge cases. | DB + `delete_folder_tree_work`. |
| 8 | `tests_library.rs`: `delete_folder_tree_work` smoke on temp library. | Command wrapper. |

**Visual-only (TDD exempt):** CSS for disabled context-menu row or dialog spacing — behavior covered by tests above.

### Success criteria

- With focus on a folder tile/row in the main pane and no files selected, **Delete** opens the appropriate confirm dialog (empty vs recursive per stats).
- With files selected in the grid, **Delete** still deletes **files** only (no regression).
- Sidebar-focused folder **Delete** behavior unchanged for empty folders.
- After deleting a folder from a parent view, the UI stays on that **parent** (breadcrumb unchanged except removed child); list refreshes without jumping to root.
- Deleting the folder currently being browsed moves to **parent** (or root if no parent), not unconditionally root when parent exists.
- Context menu offers **“Delete Folder and all sub files/folders”**; confirm names the folder and shows descendant counts; delete only after confirm.
- Recursive delete recycles files and removes folder structure; empty-only delete still requires empty folder.
- `npm test` and `npm run test:unit` pass with Vitest **80%+** gates; `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1` passes; Rust coverage does not regress.
- Graph-coverage run on implementation diff with gaps closed; ratios and blast radius in implementation PR description.
- `/review-bugbot` run on implementation PR; findings fixed with tests or manual review documented.

### Implementation PR checklist

- [ ] Branch `cursor/folder-delete-fixes-3745` (or similar) off `main` after this plan merges or off same base.
- [ ] TDD order per table above.
- [ ] `TEMP=/tmp node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"` — document in PR.
- [ ] `/review-bugbot` on implementation PR.
- [ ] `npm run version:bump` only if required by release policy after green CI.
- [ ] Do not merge until Jason reviews.

---

## Main grid — Rescan in context menu (parity with sidebar)

**Status:** not started (plan only). Implementation waits on Jason’s approval of this PR.

**Problem (Jason).** Users expect **Rescan** in the main grid / file view context menu, with the **same behavior** as the sidebar folder tree (folder-scoped rescan vs whole-library rescan, disk progress dialog, refresh after finish).

### Investigation — what exists today

| Surface | Rescan today? | How it works | Key locations |
| --- | --- | --- | --- |
| **Sidebar folder row** | Yes | Right-click → shared `FolderContextMenu` → `onRescan(folderId)` from `App.tsx`. | ```184:201:src/components/Sidebar.tsx```, ```413:424:src/components/Sidebar.tsx``` |
| **Sidebar library root row** | Yes | Same menu with `folderId: null` → `api.rescanLibrary()`. | ```399:399:src/components/Sidebar.tsx``` |
| **Grid folder tile / list row / details folder row** | **Yes (already wired)** | Right-click on `[data-folder-id]` → `onFolderContextMenu` in `App.tsx` → `gridFolderMenu` → **same** `FolderContextMenu` with `onRescan={onRescanFolder}`. All grid sizes (`medium` / `large` / `extraLarge`) plus `list` and `details` use `folderContext(id)` in `FileGrid.tsx`. | ```397:400:src/components/FileGrid.tsx```, ```520:530:src/App.tsx```, ```667:678:src/App.tsx```, ```118:119:src/components/dialogs/FolderContextMenu.tsx``` |
| **Shared rescan handler** | Yes | `onRescanFolder` → `runDiskOp` + `rescanTitle` + `api.rescanFolder` / `api.rescanLibrary`, `after: refreshLists`, `tree: true`. | ```245:257:src/App.tsx```, ```12:14:src/lib/appFolderHandlers.ts``` |
| **Grid empty background / padding** | **No** | Marquee selection listens on `grid-wrap` (`pointerdown` button 0 only); there is **no** `contextmenu` handler on scroll root or empty state. | ```311:357:src/components/FileGrid.tsx```, ```402:410:src/components/FileGrid.tsx``` |
| **File context menu** | No Rescan | `FileContextMenu` — open, reveal, rename, tag, delete, etc.; rescans are folder/library scoped in Rust (`rescan_folder` / `rescan_library`). | ```src/components/dialogs/FileContextMenu.tsx``` |
| **Downloads pane** | N/A | Separate grid and `DownloadsContextMenu`; out of scope. | ```450:468:src/App.tsx``` |
| **Menu bar** | Yes | **File → Rescan library** via `actions.current.rescan()` (`useSessionEffects`). | ```72:72:src/components/MenuBar.tsx``` |

**History:** Grid folders received the existing folder menu (including Rescan) in commit `a1c8bc8` (“Give grid folders the existing folder menu…”).

**Test gap:** `App.test.tsx` mocks `FolderContextMenu` as a stub without menu items; the “Rescan” assertion in `wires sidebar, grid, inspector, and breadcrumb handlers` fires `contextMenu` on sidebar label `"Prints"`, not on the mocked grid target. `FileGrid.test.tsx` only asserts `onFolderContextMenu` is called — not that Rescan reaches `runDiskOp`. `FolderContextMenu.test.tsx` already covers the Rescan menuitem → `onRescan(id)`.

### Assumptions (explicit)

| Topic | Assumption |
| --- | --- |
| **Folder rows in the grid** | **No new menu work** unless manual QA finds a regression; implementation PR **verifies** folder right-click still shows **Rescan** and calls `onRescanFolder` with that folder’s id (all view modes). |
| **File items** | **Do not** add Rescan to `FileContextMenu`. Rescan is defined on disk subtrees (`rescan_folder` / `rescan_library` in ```317:337:src-tauri/src/commands/library.rs```); a file selection has no narrower API. Keeps the diff minimal and avoids ambiguous “rescan which folder?” UX. |
| **Empty grid background** | **Add** a context menu on “whitespace” in the grid scroll area (and on the filtered-empty `.empty` block): open the **same** `FolderContextMenu` state as folder right-click, with `folderId` derived from **current browse** — `null` when `browse.type === "root"` (library rescan), `browse.id` when `browse.type === "folder"`. Reuse the full folder menu (not a Rescan-only item) for parity with sidebar root / folder rows. |
| **Browse vs filters** | Rescan scope follows **browse location**, not tag/type/creator/search filters (same as rescinding from sidebar while filters are active). |
| **Sidebar vs grid menu state** | Keep separate React state (`Sidebar` `contextMenu` vs `App` `gridFolderMenu`); only share handlers and `FolderContextMenu` component. |
| **Rust** | **No backend changes** expected; frontend-only unless QA exposes a command gap. |
| **Tauri command harness** | No new invoke integration tests; Vitest only per project rules. |

### Recommended design (minimal)

**1. Extract a single “open grid folder menu” helper in `App.tsx` (or `src/lib/openFolderContextMenu.ts` if tests need purity)**

Today `onFolderContextMenu` duplicates sidebar’s stats-token + `folderDeleteStats` pattern (```520:529:src/App.tsx```). Factor:

```ts
openGridFolderMenu(event, folderId: number | null) {
  setFileMenu(null);
  const statsToken = ++gridFolderMenuToken.current;
  setGridFolderMenu({ x, y, folderId, statsToken });
  if (folderId != null) { /* folderDeleteStats → folderMenuWithDeleteStats */ }
}
```

Wire folder tile handler: `onFolderContextMenu={(e, id) => openGridFolderMenu(e, id)}`.

**2. `FileGrid.tsx` — background `contextmenu`**

- New optional prop: `onBackgroundContextMenu?: (event: React.MouseEvent) => void` **or** pass `backgroundFolderId: number | null` and handle inside `FileGrid` (prefer callback so `App` owns menu state).
- On `scrollRootRef` element (the parent already passes `gridScrollRef` from `App`): `onContextMenu` when `event.target` is the root or non-interactive chrome (not `button`, `[data-file-id]`, `[data-folder-id]`, `[data-sort-header]`, details header controls). Call `event.preventDefault()`; invoke callback.
- On **empty** state (`items.length === 0`), attach the same handler to the `.empty` wrapper so “no results” views still offer Rescan for the browsed folder.
- Do **not** interfere with marquee (`pointerdown` remains button 0 only).

**3. `App.tsx` — browse → folder id**

```ts
const browseFolderId = browse.type === "folder" ? browse.id : null;
// onBackgroundContextMenu → openGridFolderMenu(event, browseFolderId)
```

Skip when `onDownloads` or library not ready.

**4. Tests (TDD)**

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | `FileGrid.test.tsx`: right-click on scroller padding (not on a tile) calls `onBackgroundContextMenu` once; right-click on file/folder still does not. | Background handler on scroll root + empty div. |
| 2 | `App.test.tsx`: use `vi.mock("./components/dialogs", async (importActual) => ({ ...await importActual(), /* keep lightweight mocks for heavy dialogs only, real FolderContextMenu */}))` **or** test `openGridFolderMenu` via extracted pure helper + integration click on `folder-context-target` → **Rescan** → `runDiskOp` with `api.rescanFolder`. | Helper extraction + real menu in test. |
| 3 | `FolderContextMenu.test.tsx` | No change unless copy/order adjustments (unchanged expected). |
| 4 | Optional `FileGrid.test.tsx`: Rescan path not required at FileGrid layer if App tests cover end-to-end. | — |

**Visual-only (TDD exempt):** none expected.

### Files to change (implementation PR)

| Area | Files |
| --- | --- |
| Grid background menu | `src/components/FileGrid.tsx`, `src/components/FileGrid.test.tsx` |
| Wiring / DRY open menu | `src/App.tsx`, optionally `src/lib/openGridFolderMenu.ts` + `src/lib/openGridFolderMenu.test.ts` if logic is extracted |
| Tests | `src/App.test.tsx` (grid Rescan + background menu): stop stubbing `FolderContextMenu` for items under test |
| Docs | None required; optional one line in `docs/wiki/Library-Maintenance.md` only if Jason wants UI docs updated |

**No changes:** `FolderContextMenu.tsx` (Rescan already present), `src-tauri/**`, `api.ts` (unless a missing export is found).

### Success criteria

- Right-click a **folder** in the main grid (any view mode: medium/large/extra large/list/details) → **Rescan** appears and runs the same disk op as sidebar (`rescanTitle`, cancellable, `refreshLists` + tree refresh).
- Right-click **empty grid background** (or empty filtered state) while browsing a folder → **Rescan** rescans **that browsed folder** (`api.rescanFolder(browse.id)`).
- At **library root** browse, right-click empty grid background → **Rescan** runs **library** rescan (`folderId: null` → `api.rescanLibrary()`), matching sidebar root row.
- **File** right-click menu still has **no** Rescan.
- **Downloads** view unchanged.
- `npm test` and `npm run test:unit` pass (**80%+** Vitest gates); `cargo test` unchanged green.
- Graph-coverage on implementation diff with gaps in **new/changed** symbols closed; ratios and blast radius in implementation PR description.
- `/review-bugbot` on implementation PR; findings fixed with tests or manual review noted.
- CI (`.github/workflows/ci.yml`) passes.

### Open questions (for Jason)

1. **Already on folder tiles:** If your build already shows Rescan on grid folders, is the main ask **empty-background / current-folder** Rescan only? (This plan assumes yes; folder-tile work is verify-only.)
2. **Full menu on background:** Should whitespace right-click show the **entire** `FolderContextMenu` (New folder, Tag contents, …) or **only Rescan**? Default here: **full menu** (matches sidebar root).
3. **Wiki:** Update `docs/wiki/Library-Maintenance.md` to mention grid context menus?

### Implementation PR checklist

- [ ] Branch `cursor/grid-rescan-context-menu-2b5f` (or similar) off `main` after this plan merges or same base.
- [ ] TDD per table above; confirm folder-tile Rescan manually or via test once `FolderContextMenu` is un-stubbed in `App.test.tsx`.
- [ ] `TEMP=/tmp node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"` — document in PR.
- [ ] `/review-bugbot` on implementation PR.
- [ ] `npm run version:bump` only if release policy requires it.
- [ ] Do not merge until Jason reviews.

---

## Inspector 3D preview — easier rotation on all axes

**Status:** not started (plan only).

**Problem (Jason).** The 3D object preview in the right inspector feels odd when spinning the model to see all angles. Users expect easy control over rotation on all three axes.

### Investigation findings

| Topic | What the code does today | Why it feels odd |
| --- | --- | --- |
| **Library** | [three.js](https://threejs.org/) `^0.180.0` (`package.json`). Inspector mesh preview is built entirely in `src/components/Viewer.tsx`. | — |
| **Controls** | `OrbitControls` from `three/addons/controls/OrbitControls.js` (`Viewer.tsx` lines 125–126). `enableDamping = true`; no other options are set (defaults apply). | **OrbitControls is not free 3-axis rotation.** Drag maps to **azimuth** (around world **+Y**) and **polar angle** (elevation). There is **no roll**. You cannot “twist” the view around the camera forward axis. Near the poles (`minPolarAngle` 0 / `maxPolarAngle` π by default), horizontal drag slows and can feel like the view **flips or fights** (gimbal-like behavior while still clamped to Y-up). |
| **Scene up-axis** | Three.js default **Y-up**. Loaders add geometry with **no reorientation**: `STLLoader`, `OBJLoader`, `ThreeMFLoader` (`Viewer.tsx` 169–181). | Many print meshes (STL/3MF from slicers/CAD) are authored **Z-up**. They appear “on their side” in a Y-up scene, so “drag up/down” does not match the model’s natural axes and orbit feels wrong even when centering is correct. |
| **Pivot / centering** | After load, axis-aligned bounding box center is subtracted so the group orbits around the origin; `controls.target` is `(0,0,0)` (`Viewer.tsx` 183–193). | Pivot at geometric center is reasonable; this is **not** the main issue unless a file has far-off stray geometry (then the pivot feels wrong — out of scope unless reported). |
| **Camera framing** | Inline in `Viewer.tsx`: `radius = max(extent) * 0.6`, `camera.position.set(radius, radius*0.75, radius)`, `lookAt(0,0,0)`. | Thumb/worker path uses a **different** `fitCamera` in `src/workers/meshParse.worker.ts` and `src/lib/renderThumb.ts` (FOV-based distance, direction `(1,0.8,1)`). Preview vs thumbnail may start from inconsistent angles (minor; optional unify). |
| **Pane size / input** | Preview height defaults 240px, resizable via `src/components/Inspector.tsx` + `src/hooks/usePreviewSplitter.ts` + `src/lib/previewSplit.ts`. Canvas is `width/height: 100%` (`src/styles/inspector.css`). | Small target + damping lag can make fine rotation feel mushy. No touch-specific tuning. |
| **User docs** | Wiki says “Drag to orbit” (`docs/wiki/Preview-and-Details.md`). | Docs match OrbitControls, not true arbitrary-axis inspection. |

**Concrete file map**

- `src/components/Inspector.tsx` — hosts `<Viewer file={file} />` in the pinned right pane.
- `src/components/Viewer.tsx` — WebGL renderer, `OrbitControls`, loaders, centering, animation loop.
- `src/components/Viewer.test.tsx` — unit tests for helpers and text preview only; **no tests for mesh controls or framing**.
- `src/lib/renderThumb.ts`, `src/workers/meshParse.worker.ts` — shared mesh load + `fitCamera` for thumbnails (not used by `Viewer` today).

### Recommended approach (primary)

**Replace `OrbitControls` with `TrackballControls`** (`three/addons/controls/TrackballControls.js`) in the inspector mesh preview only.

**Rationale**

- **Smallest behavioral fix** for “rotate on all three axes”: trackball rotates the camera in screen space without locking world Y, so users can roll and inspect undersides without polar clamp weirdness.
- Same three.js addon import style as today; no new dependencies.
- Surgical: one component plus a tiny extracted helper module for setup/tests; thumbnails and workers stay unchanged.

**Implementation sketch**

1. Add `src/lib/previewOrbit.ts` (name can be `previewTrackball.ts`) exporting:
   - `createPreviewControls(camera, domElement)` → configured `TrackballControls` (consider slightly lower damping or `rotateSpeed` tune for a ~240px pane).
   - `framePreviewGroup(group, camera)` — move today's bounding-box center + camera distance math out of `Viewer.tsx` (pure functions, unit-testable).
   - `applyPrintUpAxis(group)` — optional **single** fixed rotation (e.g. `group.rotation.x = -Math.PI / 2`) applied **once after load** so typical Z-up STLs sit upright in Y-up; document assumption below.
2. `Viewer.tsx`: swap control type; call helpers after load; on cleanup, `controls.dispose()` as today.
3. **Minimal chrome** (still small diff): a compact row above or over the canvas with **Reset view** (restore initial camera + target from `framePreviewGroup`) and **preset views** Front / Top / Side / Iso (set camera position on a sphere around origin; keep target at center). No axis gizmo in the first PR unless tests stay trivial.

**Assumptions**

- “All three axes” means **free inspection rotation** (including roll), not CAD-style constraint to model X/Y/Z gizmos.
- One **global** Z-up→Y-up correction for mesh previews is acceptable for STL/OBJ/3MF in this app (slicer norm). Files already authored Y-up will look rotated; if that shows up in practice, follow-up can gate correction by format or user setting (out of scope here).
- Scope is **inspector live preview** only, not thumbnail rendering or `meshParse.worker.ts`.
- No persistence of camera pose across file changes (reset on each load) unless tests later require it.

### Alternatives (brief)

| Option | Pros | Cons |
| --- | --- | --- |
| **ArcballControls** | Modern arcball feel, similar freedom to trackball | Slightly newer API surface; same integration cost; pick if trackball feels archaic in manual test |
| **Keep OrbitControls** + Shift-drag for roll | Familiar orbit for some users | Non-standard; still polar clamps; more code than swapping controls |
| **Axis rotate buttons (+/-90°)** only | Very explicit | Poor for continuous inspection; best as **supplement** to trackball, not replacement |
| **Axis sliders** | Fine control | Heavy UI in a 240px-tall pane; accessibility burden |
| **Three.js ViewHelper / external axis gizmo** | Visual orientation | Extra UI complexity and test surface; defer |
| **Unify `fitCamera` with worker/thumb** | Consistent default angle everywhere | Nice cleanup; not required to fix inspector rotation |

### Files to change (implementation PR)

| File | Change |
| --- | --- |
| `src/lib/previewTrackball.ts` (new) | `createPreviewControls`, `framePreviewGroup`, `cameraPresetPosition(preset, radius)`, optional `applyPrintUpAxis` |
| `src/lib/previewTrackball.test.ts` (new) | TDD specs for framing math, preset directions, up-axis rotation |
| `src/components/Viewer.tsx` | Use trackball + helpers; wire Reset / preset buttons |
| `src/components/Viewer.test.tsx` | Tests for preset/reset **behavior** via exported helpers or shallow controls mock; extend if UI buttons get `aria-label`s |
| `src/styles/inspector.css` | Minimal layout for preview toolbar (named exempt: spacing/position only if tests cover behavior separately) |
| `docs/wiki/Preview-and-Details.md` | Update copy: drag to rotate freely; mention Reset / view buttons |

Do **not** change: `package.json` version, thumb worker framing (unless optionally unified in a follow-up).

### Tests (write first — TDD)

1. **`previewTrackball.test.ts`**
   - `framePreviewGroup` centers object at origin and places camera at finite distance proportional to bbox (assert vector lengths / target zero).
   - `cameraPresetPosition('top' | 'front' | …)` returns unit-scaled directions consistent with presets (e.g. top ≈ +Y).
   - `applyPrintUpAxis` applies exactly one −90° X rotation (or chosen convention).
2. **`Viewer.test.tsx`** (if toolbar added)
   - Renders Reset and preset buttons with accessible names when mesh preview is ready (mock fetch/load path or test button wiring through extracted callbacks).
3. **Regression**
   - Existing `Viewer` helper tests and inspector splitter tests stay green (`npm run test:unit`).

### Success criteria

- With a mesh file selected, dragging the preview rotates the model **without** Y-up orbit lock or pole flip behavior; user can bring any face toward the camera including roll.
- **Reset view** returns to the same framed pose as initial load.
- Preset buttons jump to recognizable orthographic-ish views (front/top/side/iso) centered on the model.
- Typical Z-up STL appears upright after load (per assumption).
- `npm run test:unit` passes with **80%+** coverage gates; graph-coverage report on the implementation PR shows new/changed symbols covered.
- Wiki preview section matches behavior.

### Implementation PR checklist

- [ ] Branch `cursor/inspector-3d-rotation-2ac5` (or similar) off `main`
- [ ] TDD tests merged with feature code
- [ ] `node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"` — document ratios and close gaps
- [ ] `npm run version:bump` once tests pass (November/October rules in `scripts/version.mjs`)
- [ ] No merge until Jason reviews; optional `/review-bugbot` per team habit

---

## GitHub Actions — Windows release build and installer upload

**Status:** not started (plan only).

**Problem (Jason).** Releases are built and published manually on a Windows machine (`README.md` § Release). There is no `.github/workflows/` today. Goal: a GitHub build that runs tests, produces the NSIS installer, creates a GitHub Release for the version tag, and attaches the installer (and updater artifacts).

### Investigation findings

| Topic | Location / behavior |
| --- | --- |
| **App stack** | **Tauri 2** desktop app: React 19 + Vite 7 + TypeScript in `src/`; Rust crate `file-library` in `src-tauri/`. Entry: `src-tauri/src/main.rs`, commands in `src-tauri/src/lib.rs`. |
| **Windows installer** | `src-tauri/tauri.conf.json` → `bundle.targets`: **`["nsis"]`** only (no MSI). Custom NSIS template: `src-tauri/windows/installer.nsi`. `bundle.windows.nsis.installMode`: `currentUser`. Product name **3D File Library** → NSIS filename pattern `3D File Library_<version>_x64-setup.exe`; GitHub asset names use dots instead of spaces (`3D.File.Library_<version>_x64-setup.exe`, per `README.md`). |
| **Tauri CLI wrapper** | `package.json` `"tauri": "node scripts/with-mingw.mjs"`. On **MSVC** hosts (default on `windows-latest` in Actions), `scripts/with-mingw.mjs` delegates to `@tauri-apps/cli` unchanged. MinGW wiring applies only when the effective Rust triple contains `windows-gnu` (`scripts/mingw-target.mjs`). |
| **Version fields (must stay in sync)** | `package.json` `version`, `src-tauri/tauri.conf.json` `version`, `src-tauri/Cargo.toml` `version` (+ `src-tauri/Cargo.lock` package entry). Bumped together by `scripts/version.mjs`. |
| **`npm run version:check`** | `node scripts/version.mjs check` — asserts all three versions match, `YY.MM.N` pattern, and **`YY.MM` is the current calendar month** (`scripts/version.mjs` `check()`). Invoked automatically via `tauri.conf.json` `build.beforeBuildCommand`: `npm run version:check && npm run build`. A stale month in `main` **fails any `tauri build` until `npm run version:bump`**. |
| **`npm run version:bump`** | `node scripts/version.mjs bump` — increments `N` within the current month or resets to `.1` on month rollover. Writes `package.json`, `package-lock.json`, `tauri.conf.json`, `Cargo.toml`, `Cargo.lock`. **Does not** create git tags, changelog, or GitHub releases. |
| **`npm run release`** | `tauri build && node scripts/make-latest-json.mjs` (`package.json`). **Does not** tag or publish. Requires a **signed** build: `scripts/make-latest-json.mjs` exits if `src-tauri/target/release/bundle/nsis/<name>_<version>_x64-setup.exe.sig` is missing. |
| **Updater (in use)** | `@tauri-apps/plugin-updater` in `package.json`; Rust `tauri-plugin-updater`; config `src-tauri/tauri.conf.json` `plugins.updater` (pubkey + `latest.json` URL on `rgeldr/3DFileManager` releases). Frontend: `src/lib/appUpdate.ts`. `bundle.createUpdaterArtifacts`: **true**. **CI release must sign** (`TAURI_SIGNING_*`) and upload **`.exe`**, **`.exe.sig`**, and **`latest.json`**. |
| **Release signing (local today)** | `README.md` § Release: set `TAURI_SIGNING_PRIVATE_KEY` and optional `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in PowerShell before build. Pubkey committed in `tauri.conf.json`; private key must not be committed. |
| **Release notes for `latest.json`** | `scripts/make-latest-json.mjs`: `process.env.RELEASE_NOTES` or default ``Release ${version}``. GitHub Release body can be generated separately (see design below). |
| **Git tags (existing convention)** | **No `v` prefix.** Tag equals app version, e.g. `26.11.2`. `latest.json` URLs use `releases/download/26.11.2/` (`README.md`). |
| **Tests** | `npm test` — `scripts/version.test.mjs`, `scripts/mingw-target.test.mjs`, `scripts/check-capabilities.mjs`, `scripts/check-capabilities-windows.mjs`, `scripts/rust-coverage.test.mjs`. **`check-capabilities*.mjs` require** `src-tauri/gen/schemas/acl-manifests.json` (generated after a Tauri/cargo build). `npm run test:unit` — Vitest with **80%** statement/branch/function/line floors (`vitest.config.ts`). `npm run test:coverage:rust` — `scripts/rust-coverage.mjs` (`cargo llvm-cov`, production ignore regex, region/function/line floors in that script). `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1` (`README.md`). |
| **GitHub Actions** | **None** today (no `.github/workflows/`). |

### Recommended design (simplest fit for current release flow)

Two workflows: **CI** (continuous validation) and **Release** (tag-driven publish). Keep version bumps and tagging **manual** on Jason’s machine; automation only validates, builds, and uploads.

#### Workflow A — `ci.yml` (push to `main`, pull_request)

| Step | Purpose |
| --- | --- |
| Runner | `windows-latest` (matches ship target; catches Windows-only tests in `check-capabilities-windows.mjs`). |
| Toolchains | `actions/setup-node` (read version from `package.json` / lockfile, `cache: npm`) + `dtolnay/rust-toolchain@stable` (or `swatinem/rust-cache`) with `cache-key` including `src-tauri/Cargo.lock`. |
| Install | `npm ci` |
| ACL manifest | One-time **`npm run tauri build -- --no-bundle`** *or* `cargo build --manifest-path src-tauri/Cargo.toml` so `src-tauri/gen/schemas/acl-manifests.json` exists before `npm test`. Prefer **`--no-bundle`** if supported by CLI version (^2.8.4) to avoid NSIS work on every PR; fallback: full `cargo build` in `src-tauri`. |
| Tests | `npm test` → `npm run test:unit` → `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1`. |
| Rust coverage gate (optional on PR) | **Recommend PR + `main`:** install `cargo llvm-cov` (e.g. `tauri-apps/tauri-action` docs or `cargo install cargo-llvm-cov`), then `npm run test:coverage:rust`. Omit on draft PRs only if runtime is a problem. |
| **No** release, **no** signing secrets required on fork PRs (use `pull_request` without secrets; same test steps). |

**Worth it:** Yes. Catches regressions before tagging; mirrors local test commands in `README.md`. Does not replace release signing requirements.

#### Workflow B — `release.yml` (tag push + `workflow_dispatch`)

**Triggers**

1. **`push` tags** matching `26.*` (numeric `YY.MM.N` — aligns with existing tags; **not** `v*`).
2. **`workflow_dispatch`** with optional input `version` for dry runs on a branch (implementation: checkout ref, verify input matches `npm run version:check` output when provided).

**Permissions**

```yaml
permissions:
  contents: write
```

(Default `GITHUB_TOKEN` can create releases and upload assets when `contents: write` is set.)

**Job steps (single job, `windows-latest`)**

1. Checkout (full history optional; tags need fetch-depth 0 if using changelog tools).
2. Setup Node + Rust (same as CI, with caching).
3. `npm ci`
4. **Tag ↔ version check** (new script; see Tests below): e.g. `node scripts/version.mjs check-tag` with `GITHUB_REF_NAME` or dispatch input — must equal agreed project version from `version.mjs` `agreedVersion()`. Reject `v26.11.2` unless we explicitly add strip logic (prefer **document** “tag without v” to match `README.md`).
5. Run same test suite as CI **before** bundle (including generate ACL manifest if not already from build).
6. **Signing env** (repository secrets, required for this app’s updater):
   - `TAURI_SIGNING_PRIVATE_KEY` — key file contents or path string (match local PowerShell pattern in `README.md`).
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — if the key is password-protected.
7. **Build + updater manifest:** `npm run release` (runs `version:check`, frontend build, `tauri build`, `make-latest-json.mjs`). Optional: set `RELEASE_NOTES` from a workflow input or from assembled GitHub release notes.
8. **Upload artifacts to GitHub Release** for the tag:
   - `3D.File.Library_<version>_x64-setup.exe` (note dot substitution),
   - matching `.exe.sig`,
   - `latest.json` from `src-tauri/target/release/bundle/nsis/`.

**Release creation options (pick one in implementation PR)**

| Approach | Notes |
| --- | --- |
| **`tauri-apps/tauri-action@v0`** with `releaseId` / tag | Common for Tauri; can wire `releaseBody` / artifacts path under `src-tauri/target/release/bundle/nsis/`. |
| **`softprops/action-gh-release`** | Explicit asset glob; create release if missing. |

**Release notes source (recommended)**

- **GitHub Release body:** `generate_release_notes: true` for compare-to-previous-tag, **or** require Jason to paste notes into `workflow_dispatch` input / a short `RELEASE_NOTES` secret-free env when cutting the tag.
- **`latest.json` `notes` field:** set `RELEASE_NOTES` in the workflow from the same input so in-app updater text matches the release (default in `make-latest-json.mjs` is generic).

**Code signing (Authenticode)**

- **Default in CI:** unsigned NSIS `.exe` beyond Tauri updater signing. Windows **SmartScreen** may warn on first download; expected until an optional cert is added.
- **Later (optional secrets):** `WINDOWS_CERTIFICATE` (base64 PFX) + password for `sign-cli` / NSIS signing hooks in `installer.nsi` (comment mentions uninstaller signing). Not required for MVP if Jason accepts SmartScreen + updater `.sig` verification only.

**What we do not change**

- Version numbers still change only via `npm run version:bump` on a merged PR, never by the workflow.
- No changelog generator in repo today; do not add one unless Jason asks.

### Files to add or change (implementation PR)

| File | Change |
| --- | --- |
| `.github/workflows/ci.yml` | New — test pipeline on PR / `main` push. |
| `.github/workflows/release.yml` | New — tag + manual dispatch; tests → signed `npm run release` → GitHub Release assets. |
| `scripts/version.mjs` | Add subcommand e.g. `check-tag <tag>` comparing tag to `agreedVersion()` (optional: normalize strip leading `v` with a warning). |
| `scripts/version.test.mjs` | TDD cases for `check-tag` behavior. |
| `package.json` | Optional: `"version:check-tag": "node scripts/version.mjs check-tag"` for local use. |
| `README.md` | Short § “CI release” pointing to tag push + required secrets (surgical add only). |

Pure YAML workflow files are **exempt from TDD**; behavior is validated by a trial tag run.

### How Jason cuts a release (PowerShell, after CI workflows exist)

1. On `main`, with tests passing locally if desired:
   ```powershell
   npm run version:bump
   ```
2. Commit the bump (implementation PRs already do this per repo practice); merge to `main`.
3. Create and push a tag **equal to the new version** (no `v` prefix), e.g. `26.12.1`:
   ```powershell
   git pull origin main
   git tag 26.12.1
   git push origin 26.12.1
   ```
4. GitHub Actions **release** workflow runs: tests → signed build → Release **26.12.1** with installer + `.sig` + `latest.json`.
5. Verify on the repo **Releases** page: download `3D.File.Library_26.12.1_x64-setup.exe`, and that `latest.json` on that release matches what the app fetches (`docs/wiki/Updating.md`).

Optional manual fallback (unchanged): local signing per `README.md` § Release, manual upload to GitHub.

**Dry run without pushing a tag:** `workflow_dispatch` on `release.yml` from a branch that already has the intended version bump and repo secrets configured.

### Tests (implementation PR)

1. **TDD first:** extend `scripts/version.test.mjs` for `check-tag` — match, mismatch, missing tag, reject/warn on `v` prefix per chosen rule.
2. **Integration proof:** push a **test tag** (e.g. patch bump on a test branch or `workflow_dispatch`) and confirm a Release with downloadable assets. Delete test release/tag afterward if needed.
3. **graph-coverage:** run `node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"` on the implementation diff; close gaps in new/changed JS; keep Vitest **80%+** gates; include ratios and blast radius in the PR description.

### Success criteria

- Pushing tag `YY.MM.N` (matching synced version files) starts **release** workflow on `windows-latest`, runs the full test suite, and **fails** if tests or `version:check` fail.
- Successful run creates (or updates) a GitHub **Release** for that tag with **`.exe`**, **`.exe.sig`**, and **`latest.json`** attached.
- Tag `26.xx.x` that does not match `package.json` / `tauri.conf.json` / `Cargo.toml` **fails** the tag check step before build.
- **CI** workflow on PRs to `main` runs tests without publishing.
- Implementing agent documents graph-coverage results in the PR; new script code has unit tests.

### Assumptions

- Repository remains **`rgeldr/3DFileManager`**; `make-latest-json.mjs` download URLs stay correct without edits when tag matches version.
- Jason stores the **existing** updater private key matching `plugins.updater.pubkey` in GitHub Actions secrets (not a new keypair).
- Release tags stay **without** a `v` prefix, consistent with `README.md` and `latest.json` URLs.
- `windows-latest` provides WebView2 / NSIS tooling sufficient for Tauri 2.8 bundler (standard Tauri Action assumption).

### Open questions

1. Should **every** push to `main` run `npm run test:coverage:rust` (slower, needs `llvm-cov`), or only **release** and nightly?
2. For **fork PRs**, is skipping `test:coverage:rust` acceptable to save minutes?
3. Should GitHub Release notes be **only** auto-generated, or should Jason pass **custom** `RELEASE_NOTES` via dispatch input every time?
4. Optional **Authenticode** certificate for the NSIS `.exe` — add now vs later?

### Implementation PR checklist

- [ ] Branch `cursor/github-release-ci-0e30` (or similar) off `main`
- [ ] TDD for `check-tag` (or equivalent) before wiring workflows
- [ ] Add `ci.yml` + `release.yml`; configure repo secrets (`TAURI_SIGNING_PRIVATE_KEY`, password if needed)
- [ ] Confirm `Settings → Actions → General → Workflow permissions` allow **Read and write** for releases (or rely on explicit `permissions: contents: write`)
- [ ] Trial tag or `workflow_dispatch`; attach screenshot or release URL in PR
- [ ] Graph-coverage report on PR; `npm run version:bump` only if implementation PR policy requires it
- [ ] Do not merge until Jason reviews