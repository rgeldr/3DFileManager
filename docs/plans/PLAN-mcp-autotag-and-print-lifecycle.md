# MCP auto-tagging (Cursor) and print lifecycle

Planning only. No application code in this change.

**Goal.** Add two Printventory-inspired features to **3D File Library**:

1. A **local MCP server** so Cursor (or any MCP client) can find untagged files, read names/paths/thumbnails/metadata, and write tags and creator.
2. A **print lifecycle and log**: `Want → Queued → Printing → Printed` (or `Failed`), with a per-file history.

**Assumptions.**

- Cursor is the tagger. The app stores tags. Printventory’s in-app `generate_tags` / `aitagging.js` (API keys, Puter) is out of scope for v1.
- MCP and print lifecycle ship as separate implementation chains. They share SQLite, `library-changed`, and later MCP print tools.
- Implementation follows Karpathy surgical diffs, TDD (failing tests first), Vitest **80%+**, Rust `*_work` + `db/tests_*.rs` (no Tauri command harness), and graph-coverage on every **code** PR.
- `.cursor/rules/tdd-rules.mdc` applies to implementation PRs: list the test cases, write failing tests, then implement. This plan’s test tables are that list.

Printventory was inspected on **19 Dec 2026** from public `main` (`e1fe5bca`, README **2.2.9**) via GitHub API and raw files. No Printventory source is copied into this repo.

---

## 1. What Printventory actually does

Sources: `mcp-server.js`, `mcp-server.test.js`, `main.js`, `print-events.js`, `print-queue.js`, `print-history.js`, `print-queue-ui.js`, `README.md`, `GUIDE.md`, `aitagging.js`.

### 1.1 MCP

| Topic | Printventory |
| --- | --- |
| Transport | Streamable HTTP JSON-RPC 2.0. `registerMcpRoutes`: `POST /mcp` (JSON or SSE), `GET /mcp` (discovery or SSE keepalive), `DELETE /mcp` (session end). |
| Protocol | Default `2025-03-26`. `initialize` also accepts `2024-11-05`, `2025-06-18`, `2025-11-25`. |
| Desktop start | Opt-in setting `enableMcpServer`. `syncLocalHttpServer` calls `startHttpServer(port, true)`. |
| Bind | Desktop: **`127.0.0.1`**. Server/Docker: **`0.0.0.0`**, MCP always on. README: any client that can reach the endpoint can read and change the library. |
| Auth | None. |
| Client config | `buildMcpClientConfig(url)` → `{ "mcpServers": { "printventory": { "url": "http://127.0.0.1:<port>/mcp" } } }`. Default port **5000**. |
| CORS | `Access-Control-Allow-Origin: *` on the whole HTTP app. |
| Tools | Broad library API: search/get/update models, tag CRUD, `add_model_tags`, thumbnails, print history, scans, slicer open, backup. Destructive tools need `confirm: true`. |
| How Cursor tags | Agent searches (`search_models` has **no** `untagged` flag), reads `get_model` / `get_thumbnails` (filename, path, designer, notes, tags, optional thumbnail data URL), writes `add_model_tags` or `update_model`. |
| In-app AI | Separate: MCP `generate_tags` → `generateTagsHandler` → `aitagging.generateTagsForImage`. Apply merges tags and adds **`AI Tagged`**. Not required for a Cursor workflow. |
| Tests | `mcp-server.test.js`: tool list, client config JSON, `handleMcpJsonRpc` with a mock context. |

### 1.2 Print lifecycle and log

| Topic | Printventory |
| --- | --- |
| Statuses | `unprinted`, `want`, `queued`, `printing`, `printed`, `failed` (`PRINT_STATUSES` in `print-events.js`). Default idle state is **`unprinted`**, not `want`. |
| Model columns | `print_status`, `print_count`, `last_printed_at`, plus legacy `printed` kept in sync (`migratePrintLifecycle`, `refreshPrintDerivedFields`). |
| Log table | `print_events`: `model_id`, `printed_at`, `outcome` (`printed` \| `failed` \| `cancelled`), `quantity`, `notes`, `created_at`, optional `printer_id`. Filaments via `print_event_filaments`. Parts/stock via `print_event_parts` (omit in 3D File Library v1). **No duration column.** |
| After a log | `statusAfterOutcome`: `printed` → `printed`; `failed` → `failed`; `cancelled` while `printing` → `queued`. `print_count` / `last_printed_at` come from successful `printed` events (`SUM(quantity)`, `MAX(printed_at)`). |
| Delete event | `deletePrintEvent` recalculates counts. If the last successful print is removed and status is still `printed`, status returns to `unprinted`. |
| Status set | `setPrintStatus` writes status **without** inserting a log row. Queue board uses that. |
| UI | Card badge (`Printed ×N`). Click badge → log dialog. Shift-click → status menu. Toolbar `printed-select`. Details history. Optional Kanban Want/Queued/Printing/Printed/Failed (`print-queue-ui.js`). |
| MCP | `update_model.printStatus`, `search_models.printed`, `get_print_events`, `log_print_event`, `log_print_events_batch`. |

---

## 2. 3D File Library today (verified paths)

Windows Tauri 2 app. Catalog: `%APPDATA%\3D File Library\library.db` (`data_dir()` in `src-tauri/src/commands/runtime.rs`). Settings: `settings.json`, not SQLite (`src-tauri/src/settings.rs`).

| Area | Path | Notes for this plan |
| --- | --- | --- |
| Command registration | `src-tauri/src/lib.rs` `generate_handler!` | Commands live in `include!("commands/….rs")`, not `mod commands`. New command files must be included from `lib.rs`. |
| Command import test | `src-tauri/src/commands/tests_library_events.rs` | `shared_command_imports_are_centralized_in_lib_rs` currently lists `library.rs`, `settings.rs`, `files.rs`, `import_cmd.rs`, `thumbs.rs`, `downloads.rs`, `windows.rs` (not `open.rs`). Add new command files that emit `library-changed` to that list. |
| IPC parity | `src/api.ts`, `src/api.test.ts` | Every UI `invoke` must match `generate_handler!`. MCP HTTP is **not** a Tauri command. |
| Schema | `src-tauri/src/db/schema.rs` | `user_version` **1–4**. v1 `SCHEMA_BODY`; v2 `files.thumb_attempts`; v3 recreate `files_au`; v4 tag colors. Next migration is **v5**. |
| `files` | same | `creator`, `notes`, `tags_text`, `thumb_status`, `sha256`, `stored_relpath`. **`mtime` and `imported_at` are unix seconds** (`chrono_now` / `file_mtime` use `as_secs()`). UI `formatFileDate` multiplies by 1000. |
| Tags | `src-tauri/src/db/tags.rs` | `set_tags`, `add_tags_to_files`, `apply_import_meta`. `set_tags` calls `sync_tags_text` (`db/files.rs`). |
| Listing | `src-tauri/src/db/listing.rs`, `FileQuery` in `db/rows.rs`, `ListFilesArgs` in `commands/files.rs` | Filters: folder, FTS `query`, `creator`, `tag` / `tag_ids`+`tag_match`, **`exts`**. SELECT does not yet include print columns. Tags hydrated after the query. |
| Counts | `tag_counts` in `db/tags.rs`; `type_counts` in `listing.rs` | Scoped by folder/query/creator/(tags or exts). A new print filter must be threaded here or toolbar counts drift. |
| File row | `FileRow` in `db/mod.rs` and `src/types.ts`; `FileSeed` in `db/rows.rs` | Adding print fields touches SELECT, seed, hydrate, TS type, and listing tests. |
| Metadata write | `update_file_with` in `listing.rs` | Updates `sort_name`, `creator`, `notes` (and may move folders). MCP creator/notes should use this, not raw SQL. |
| Thumbs | `thumb_path` → `{data_dir}/thumbs/{sha256}.png`. `save_rendered_thumb_work` stores **PNG** bytes. App already queues its own thumbs. | MCP v1 **reads** an existing PNG. Do not add agent thumbnail writes. |
| Two DB handles | `AppState.db` and `AppState.thumbs` in `commands/runtime.rs` | MCP catalog reads/writes use **`state.db`**. Thumbnail claims stay on `state.thumbs`. |
| Events | `library_events.rs` | Kinds: `Files`, `Folders`, `Tags`, `Settings`, `All`. MCP tag writes emit `Tags`. Print writes emit `Files`. |
| Menus | `src/components/MenuBar.tsx` | **File**, **View**, **Help**. Help currently has only About. No Tools menu. |
| Filters UI | `src/App.tsx` toolbar, `TagFilter.tsx`, `TypeFilter.tsx`, `FilterPopover.tsx` | Downloads view disables this fieldset. |
| Inspector | `src/components/Inspector.tsx` | Sort name, creator, folder, tags, notes. |
| Grid | `src/components/FileGrid.tsx`, `FileGridRows.tsx` | Tiles, list, details. |
| Context menu | `src/components/dialogs/FileContextMenu.tsx` | Open in, reveal, rename, move, creator/tags, delete. Multi-select already used for bulk tags. |
| Theme | `src/styles/tokens.css`, `src/styles/index.css` | Dark/light CSS variables. New CSS must be `@import`ed from `index.css`. |
| Backup | `src-tauri/src/backup.rs` | Copies `library.db`. New tables ride along. Restore then `migrate()`. |
| Delete file | `remove_catalogued_file` | `DELETE FROM files`. `file_tags` uses `ON DELETE CASCADE`; `open()` sets `foreign_keys=ON`. `print_events` must do the same. |
| FTS trigger | `files_au` | Fires only on `sort_name`, `original_name`, `creator`, `notes`, `tags_text`. Print columns must stay out of FTS. |
| Tests | Vitest `src/**/*.test.{ts,tsx}`; Rust tests included from `lib.rs` / `db/mod.rs` | CI: `.github/workflows/ci.yml` on `windows-latest`. |
| Coverage | `.cursor/skills/graph-coverage` | Code PRs only. This docs PR has no production symbols. |

**Gaps.** No MCP. No print status or `print_events`. “Print” in this repo means mesh Z-up preview and gcode thumbnails.

---

## 3. Adaptation (keep it small)

### 3.1 MCP auto-tagging

Port Printventory’s **desktop contract**: opt-in Streamable HTTP on loopback, copy-paste Cursor config. Do not port Express, CORS `*`, server-mode `0.0.0.0`, or the full tool list.

**HTTP crate.** `src-tauri/Cargo.toml` has no HTTP server today. Add **one** small crate (`tiny_http` is enough). Do not add `reqwest`, `axum`, or `tauri-plugin-localhost` unless a later PR proves `tiny_http` cannot speak MCP.

**Bind.** `127.0.0.1` only. Reject any other bind address in settings validation.

**Browser CSRF / DNS rebinding.** Cursor is not a browser. Still: send **no CORS headers**; require `Host` to be `127.0.0.1:<port>` or `localhost:<port>`; reject requests that send a non-empty `Origin` other than those loopback origins.

**Process.** Start the listener from Tauri `setup` when enabled; stop on quit; restart when the toggle or port changes. If the port is taken, leave MCP off and surface the error in the dialog. If `library_root` is unset, tools return a clear “no library” error.

**v1 tools** (enough for Cursor to tag; names are the MCP tool names):

| Tool | Behavior |
| --- | --- |
| `search_files` | Reuse `query_files`. Args: `query`, `folder_id`, `tag_ids`, `exts`, **`untagged_only`**, `limit` (default 50, max 500), `offset`. Returns id, names, `stored_relpath`, ext, creator, notes, tags, `thumb_status`. No thumbnail bytes. |
| `get_file` | By catalog `id` (preferred) or `stored_relpath`. Same fields as search, plus optional `include_thumbnail` → PNG base64 from `thumb_path` when the file is hashed and the cache file exists. |
| `list_tags` | Existing tag list / counts. |
| `add_file_tags` | `add_tags_to_files` (merge). |
| `set_file_tags` | `set_tags` (replace). |
| `update_file_meta` | `creator` and/or `notes` through `AppDb::update_file_with` (same SQL as the inspector save, without a folder move). No rename or delete. |
| `get_library_stats` | Existing `library_stats`. |

**Out of v1 MCP:** `set_thumbnail`, missing-thumbnail render queues, tag rename/delete, import/scan, file delete, in-app AI, print tools (those land with the lifecycle PRs).

**Untagged.** Printventory cannot filter “no tags”. We add `untagged_only`: `NOT EXISTS (SELECT 1 FROM file_tags WHERE file_id = f.id)`.

**UI.** **Help → MCP Server…** opens a dialog: enable, port, running/error, copy Cursor JSON (`3d-file-library` as the server key), experimental + local-only warning. Persist `enableMcpServer` (default **false**) and `mcpPort` (default **17340**) on `Settings` with `#[serde(default)]` so old `settings.json` still loads.

**User docs (post-merge).** Do **not** edit `README.md` or `docs/wiki/*` in implementation PRs (parallel stacks). End-user copy lives in [`docs/plans/USER-SETUP-mcp-and-print-lifecycle.md`](USER-SETUP-mcp-and-print-lifecycle.md); each implementation PR summary links there. Roll into README and GitHub Wiki only after stacks merge.

**Cursor loop.**

1. Enable MCP; paste config into Cursor.
2. `search_files` with `untagged_only: true`.
3. `get_file` (thumbnail if present). Infer tags from name, folder path, creator, notes, image.
4. `add_file_tags`; optional `update_file_meta` for creator.
5. Server emits `library-changed` `Tags` with a dedicated source id (for example `mcp`) so open windows refresh through `useLibraryChanged.ts`.

### 3.2 Print lifecycle and log

Same state machine as Printventory, on `files` instead of `models`. No filament catalog, printers table, or parts inventory.

**Idle state.** Keep Printventory’s **`unprinted`**. The user-facing path is still Want → Queued → Printing → Printed / Failed. `unprinted` means “not in that pipeline”.

**Schema v5** (`migrate()` in `schema.rs`, same ALTER style as v2/v4). Fresh DBs still run v1 then later ALTERs, so do **not** put these columns only in `SCHEMA_BODY`.

```sql
ALTER TABLE files ADD COLUMN print_status TEXT NOT NULL DEFAULT 'unprinted';
ALTER TABLE files ADD COLUMN print_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE files ADD COLUMN last_printed_at INTEGER; -- unix seconds, same as files.mtime

CREATE TABLE print_events (
  id INTEGER PRIMARY KEY,
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  printed_at INTEGER NOT NULL,          -- unix seconds
  outcome TEXT NOT NULL,                -- printed | failed | cancelled
  quantity INTEGER NOT NULL DEFAULT 1,
  notes TEXT NOT NULL DEFAULT '',
  material TEXT NOT NULL DEFAULT '',    -- free text; Printventory uses filament ids
  printer TEXT NOT NULL DEFAULT '',     -- free text; Printventory uses printer_id
  duration_secs INTEGER,                -- not in Printventory; requested for this app
  created_at INTEGER NOT NULL
);
CREATE INDEX idx_print_events_file_id ON print_events(file_id);
CREATE INDEX idx_files_print_status ON files(print_status);
```

Use `schema_column_exists` before `ALTER`, matching v4.

**Rust.** One file: `src-tauri/src/db/print_events.rs`, `include!` from `db/mod.rs`. Functions: `normalize_print_status`, `set_print_status`, `log_print_event`, `list_print_events`, `delete_print_event`, `refresh_print_derived_fields`. Port Printventory outcomes and derived counts. Reject unknown status/outcome strings.

**Commands.** `commands/print.rs` (included from `lib.rs`): `set_print_status`, `log_print_event`, `list_print_events`, `delete_print_event`. Each command is a thin wrapper around `*_work`. Extend `ListFilesArgs` / `FileQuery` with optional `print_filter` (`all` or one status, plus `ever-printed` / `never-printed`). Pass the same filter into `tag_counts` and `type_counts`.

**UI.**

- Badge on grid/list/details rows (`PrintStatusBadge.tsx`). Hide the badge when status is `unprinted` and count is 0, so the library does not fill with “Not printed” chips.
- Inspector: status `<select>`, history list, **Log print** (outcome, quantity, datetime, material, printer, notes, optional duration). Delete a history row.
- Toolbar: `PrintStatusFilter` using `FilterPopover`, same row as Tag/Type.
- File context menu: **Set print status…** and **Log print…** for the current selection (same multi-select rule as bulk tags).
- CSS variables in `tokens.css` for both themes; `@import` a small `print-status.css`.

**Kanban (PR 5).** Modal board with columns Want / Queued / Printing / Printed / Failed (`print-queue-ui.js` pattern): list cards from `get_print_queue_board`, drag-and-drop between columns calls `set_print_status`. **Start print** on want/queued cards moves to `printing`. Dark/light styling via `tokens.css` + `print-queue.css`.

**MCP (after both MCP and lifecycle exist).** Add `set_print_status`, `log_print_event`, `list_print_events`, and `print_filter` on `search_files`. Same `*_work` functions as the UI.

**Backup / delete.** No backup format bump: the DB file already includes new tables. File delete cascades events.

---

## 4. Security

| Risk | v1 rule |
| --- | --- |
| LAN exposure | Bind `127.0.0.1` only. No server mode. |
| Auth | None on loopback (Printventory desktop). Revisit only if LAN bind is ever added. |
| CSRF / rebinding | No CORS. Allow only loopback `Host`. Reject unexpected `Origin`. |
| Paths | Resolve `stored_relpath` under the canonical library root. Reject `..` and paths outside the root. Prefer catalog `id`. |
| Writes | Tags, creator, notes, later print log/status. No delete, rename, move, import. |
| Secrets | Docs show only `http://127.0.0.1:<port>/mcp`. No API keys. |
| Public repo | No real library paths, hashes, or user data in tests or docs. Use temp dirs like existing Rust tests. |
| Stdio MCP | Not v1. A sidecar would still need IPC into the running GUI process. |

---

## 5. TDD implementation PRs

Each code PR: failing tests first → implement → `npm run test:unit` and `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1` → graph-coverage on changed symbols → CI. Version bump only through `npm run version:bump` when a user-visible feature ships.

Do **not** add a Tauri command harness. Drive DB and `*_work` tests with a temp `AppDb`. Drive MCP with handler unit tests; one loopback test may bind `127.0.0.1:0` using `std::net` plus the chosen HTTP crate.

### PR 1 — MCP tagging

Help menu, settings, loopback server, v1 tools, wiki.

| Step | Failing tests first | Verify |
| --- | --- | --- |
| 1 | Settings round-trip; default off; default port 17340; reject port 0 and bind other than loopback | `commands/tests_settings.rs` + settings load |
| 2 | JSON-RPC: `initialize`, `tools/list`, unknown method, `tools/call` error shape | `cargo test` |
| 3 | Bind `127.0.0.1:0`; POST `initialize`; reject wrong `Host` | `cargo test` |
| 4 | `search_files` `untagged_only`; pagination; `get_file` by id; missing id | `db/tests_listing.rs` or new `db/tests_mcp.rs` |
| 5 | `add_file_tags` merges and updates `tags_text`; `set_file_tags` replaces; `update_file_meta` sets creator | existing tag tests + MCP work tests |
| 6 | Dialog: off state, copy payload matches `build_mcp_client_config` | Vitest |
| 7 | `api.test.ts` samples for new UI commands; `mutating_commands_emit_one_library_changed_with_the_right_kind` includes `set_mcp_enabled` / `set_mcp_port` as `settings` | Vitest / cargo |

Expected files: `src-tauri/src/mcp/` (jsonrpc + tools), `commands/mcp.rs`, `settings.rs`, `lib.rs`, `src/components/McpServerDialog.tsx`, `MenuBar.tsx`. **No** `README.md` or `docs/wiki/*` in this stack.

### PR 2 — Print schema and listing

| Step | Failing tests first | Verify |
| --- | --- | --- |
| 1 | Open v4 DB → v5 columns/table; existing rows `unprinted` / count 0; migrate twice is idempotent | `db/mod.rs` migrate test + `tests_schema.rs` |
| 2 | Log `printed` ×2 → count 2 and `last_printed_at`; `failed` sets status; delete last printed event returns count 0 | `db/tests_print_events.rs` |
| 3 | `cancelled` while `printing` → `queued`; unknown status rejected | same |
| 4 | `query_files` print filter; tag/type counts honor the same filter | `tests_listing.rs`, `tests_tag_filter.rs`, `tests_type_filter.rs` |
| 5 | Delete file removes its events | `tests_files.rs` |

### PR 3 — Print UI

| Step | Failing tests first | Verify |
| --- | --- | --- |
| 1 | Badge hidden for untouched `unprinted`; `Printed ×N` otherwise | Vitest |
| 2 | Filter writes `printFilter` into `listFiles` / count calls | Vitest |
| 3 | Log dialog calls `logPrintEvent`; inspector lists `listPrintEvents` | Vitest |
| 4 | Context menu actions target the selection | Vitest |
| 5 | `api.test.ts` samples; mutating print commands emit `Files` in `tests_library_events.rs` | Vitest / cargo |

Browser-check dark and light after this PR (badges, inspector, filter).

### PR 4 — MCP print tools

Failing MCP tests: `set_print_status` / `log_print_event` change the same rows as the UI work functions; `search_files` accepts `print_filter`.

### PR 5 — Print queue Kanban

| Step | Failing tests first | Verify |
| --- | --- | --- |
| 1 | `get_print_queue_board` returns five columns with file ids/names | `db/tests_print_events.rs` or `tests_print_queue.rs` |
| 2 | `set_print_status` from board column keys matches queue transitions | Rust |
| 3 | `PrintQueueDialog.test.tsx`: drop handler calls `setPrintStatus`; start print → `printing` | Vitest |
| 4 | Menu or toolbar entry opens board; `tokens.css` column/card colors in dark and light | Vitest + manual |

Expected: `get_print_queue_board` command, `PrintQueueDialog.tsx`, `print-queue.css` imported from `index.css`.

**Merge order:** 1 → 2 → 3 → 4 → **5** (stacked). PR 1 does not depend on print schema.

After approval, add a short pointer in `docs/PLAN.md`. Do not rewrite that file in this docs PR.

---

## 6. Coverage

- Vitest 80% statements/branches/functions/lines (`vitest.config.ts`).
- Rust: do not regress `scripts/rust-coverage.mjs` floors.
- Graph coverage on **code** PRs: `node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`. Close untested new/changed symbols. Report ratios and blast radius. Static linkage is not executed coverage.
- This plan PR changes docs only.

---

## 7. Risks

| Risk | Mitigation |
| --- | --- |
| Port 5000 clashes with Printventory | Default **17340**, configurable. |
| Second SQLite writer | MCP locks `AppState.db` like other commands; keep transactions short. |
| FTS drift | Tag writes only through `db/tags.rs`. |
| Multi-window stale UI | Emit `library-changed` after MCP and print writes; extend `tests_library_events.rs`. |
| Listing SELECT / `FileRow` drift | One PR updates SQL, `FileSeed`, Rust `FileRow`, TS `FileRow`, and tests together. |
| Toolbar count mismatch | Print filter on `list_files`, `list_tag_counts`, and `list_type_counts`. |
| Scope | No filament DB, Spoolman, parts, or in-app AI. Kanban ships in PR 5. |

---

## 8. Design decisions — locked (Jason: **Defaults**, PR #77, 19 Dec 2026)

All fourteen defaults below are **approved** for implementation. **Amendment (19 Dec 2026):** Jason asked to **include the Kanban print-queue board** — item **8** is updated; ship as **PR 5** stacked after PR 4. No other design churn unless Jason reopens an item.

## 8a. Open design decisions (reference; defaults accepted)

1. **MCP transport** — Streamable HTTP on loopback, or stdio sidecar.  
   **Default:** Streamable HTTP on **`127.0.0.1`**.

2. **Default port** — Printventory `5000`, or a dedicated port.  
   **Default:** **`17340`**, editable in the MCP dialog.

3. **Who generates tags** — Cursor via MCP, or also port Printventory `aitagging.js`.  
   **Default:** **Cursor only** for v1.

4. **Print status storage** — columns + event table, or tags named `want` / `queued`.  
   **Default:** **`files.print_*` columns + `print_events`**.

5. **Status of existing files after migration** — `unprinted`, or infer from tags.  
   **Default:** **`unprinted`**.

6. **MCP untagged filter** — zero tags, or “few tags”.  
   **Default:** **`untagged_only` means zero tags**. No `max_tags` in v1.

7. **Material and printer on a log row** — catalog tables, or free text.  
   **Default:** **free-text `material` and `printer`**.

8. **Kanban queue** — with the first lifecycle UI, or stacked PR 5.  
   **Locked:** **included — PR 5** Kanban board (Want / Queued / Printing / Printed / Failed), stacked after MCP print tools (PR 4).

9. **MCP on first launch** — on or off.  
   **Default:** **off**.

10. **MCP auth token** — none, or a random local token.  
    **Default:** **none on loopback**, plus Host/Origin checks.

11. **`cancelled` log outcome** — include Printventory’s third outcome.  
    **Default:** **yes**; `printing` + `cancelled` → `queued`.

12. **STL vs gcode rows** — one status per catalog file, or link pairs.  
    **Default:** **per catalog row**, no automatic pairing.

13. **MCP thumbnail writes** — copy Printventory `set_thumbnail`, or read-only thumbs.  
    **Default:** **read existing PNG cache only**. The app already generates thumbnails.

14. **Duration on the log** — omit like Printventory, or store seconds.  
    **Default:** **optional `duration_secs`**, because the requested log includes duration.

---

## 9. Approval

Plan only. Implementation waits on Jason’s review of [PR 77](https://github.com/rgeldr/3DFileManager/pull/77) (merge or “Defaults” / noted exceptions).

**Code PR checklist** (`docs/PLAN.md`):

- [ ] Failing tests first
- [ ] `npm run test:unit` and Rust lib tests green
- [ ] Graph-coverage on new/changed code
- [ ] `/review-bugbot` or documented manual review
- [ ] CI green before merge
- [ ] PR description links `docs/plans/USER-SETUP-mcp-and-print-lifecycle.md` (no `README.md` edits in stack)
