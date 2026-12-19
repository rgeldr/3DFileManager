# MCP auto-tagging (Cursor) and print lifecycle

Planning only. No application code in this change.

**Goal.** Bring [Printventory](https://github.com/TechJeeper/Printventory)-style **Cursor + MCP library access** (so an agent can read untagged or under-tagged files and write tags/creator/metadata) and a **print lifecycle + full print log** (`Want → Queued → Printing → Printed / Failed`) into **3D File Library**, using this repo’s Tauri 2 + Rust + SQLite + React stack and existing tag/creator/inspector patterns.

**Assumptions.**

- Jason’s primary auto-tag flow is **Cursor (or any MCP client) as the intelligence**; the desktop app exposes a **local MCP bridge** and durable library writes. Built-in cloud AI inside the app (Printventory’s `generate_tags` / `aitagging.js`) is **out of scope** for v1 unless a later phase explicitly adds it.
- MCP and print lifecycle can ship in **separate implementation PR chains**, but they share SQLite, `library-changed` events, and optional MCP tools for status/log writes.
- Implementation follows repo rules: Karpathy surgical diffs, TDD (failing tests first), Vitest **80%+** gates, Rust `*_work` + `db/tests_*.rs` (no Tauri command harness), and graph-coverage on every code PR.

---

## 1. What Printventory does (reference)

Sources inspected via GitHub REST / raw `main` (Dec 2025): `mcp-server.js`, `mcp-server.test.js`, `main.js`, `print-events.js`, `print-queue.js`, `print-history.js`, `print-queue-ui.js`, `README.md`, `GUIDE.md`. No Printventory code is vendored into this repository.

### 1.1 MCP server

| Topic | Printventory behavior |
| --- | --- |
| **Transport** | **Streamable HTTP** JSON-RPC 2.0 at `POST /mcp` (also GET for discovery/SSE keepalive, DELETE for session). See `registerMcpRoutes` in `mcp-server.js`. |
| **Protocol** | Declares MCP `2025-03-26` (negotiates several versions on `initialize`). |
| **When it runs** | **Desktop:** optional toggle `enableMcpServer`; starts a **local HTTP server** while the app runs (`syncLocalHttpServer` → `startHttpServer(port, true)`). **Server/Docker mode:** MCP always on; may bind `0.0.0.0`. |
| **Binding** | Desktop MCP uses **`127.0.0.1` only** (`localhostOnly = true`). LAN/server mode uses `0.0.0.0` — README warns that **any client that can reach the endpoint** can read and change library data. |
| **Auth** | **No API token** on the MCP route. Safety model: loopback + user opt-in + experimental disclaimer. |
| **Client config** | `buildMcpClientConfig(url)` → `{ "mcpServers": { "printventory": { "url": "http://127.0.0.1:<port>/mcp" } } }`. Dialog copies JSON for Cursor / Claude Desktop / VS Code. |
| **CORS** | Permissive (`Access-Control-Allow-Origin: *`) on the HTTP app — relevant only if something other than localhost calls it. |
| **Tool surface** | Large set: `search_models`, `get_model`, `update_model`, tag CRUD, `add_model_tags`, thumbnails (`get_models_missing_thumbnails`, `set_thumbnail`), print history (`get_print_events`, `log_print_event`, `log_print_events_batch`), `update_model` / batch with `printStatus`, scans, destructive ops with `confirm: true`, etc. |
| **Cursor auto-tag pattern** | Agent connects via MCP → lists candidates (`search_models`, `get_models_missing_thumbnails`, or filters) → reads **filename, path, designer, notes, tags, thumbnail** (`get_model`, `get_thumbnails`) → writes tags (`add_model_tags`, `update_model`). Optional in-app AI: `generate_tags` tool calls `generateTagsHandler` → `aitagging.generateTagsForImage` (thumbnail + settings API key) — **not** required for Cursor-only workflows. |
| **Tests** | `mcp-server.test.js`: tool list smoke, `buildMcpClientConfig`, `handleMcpJsonRpc` with mock context (Node `node mcp-server.test.js`). |

### 1.2 Print lifecycle and log

| Topic | Printventory behavior |
| --- | --- |
| **Status enum** | `unprinted`, `want`, `queued`, `printing`, `printed`, `failed` (`PRINT_STATUSES` in `print-events.js`). |
| **File-level fields** | On `models`: `print_status`, `print_count`, `last_printed_at`, legacy `printed` flag kept in sync (`migratePrintLifecycle`, `refreshPrintDerivedFields`). |
| **Event log** | Table `print_events`: `model_id`, `printed_at`, `outcome` (`printed` \| `failed` \| `cancelled`), `quantity`, `notes`, `created_at`, optional `printer_id`; junction `print_event_filaments`; optional parts/stock (`print_event_parts`) — **parts/stock can be omitted in 3D File Library v1**. |
| **Transitions** | `setPrintStatus`, `logPrintEvent` updates status via `statusAfterOutcome` (e.g. failed → `failed`, printed → `printed`, cancelled while printing → `queued`). Queue helpers: `print-queue.js` (`startPrint`, `moveToStatus`, `getQueueBoard`). |
| **Derived counts** | `print_count` / `last_printed_at` recomputed from successful `printed` events (`refreshPrintDerivedFields`). |
| **UI** | Card **badges** (`badgeText`, CSS `print-status-*`); **click** → log print dialog; **Shift+click** → status menu. **Filter** toolbar (`printed`, per-status, ever/never printed). **Details** history list. **Print queue** modal: Kanban columns Want / Queued / Printing / Printed / Failed with drag-and-drop (`print-queue-ui.js`). |
| **MCP** | `update_model.printStatus`, `search_models.printed` filter, `get_print_events`, `log_print_event`, `log_print_events_batch`. |

---

## 2. 3D File Library architecture (integration points)

| Area | Location | Relevance |
| --- | --- | --- |
| **Commands** | `src-tauri/src/lib.rs` `generate_handler!` | Register new `mcp_*` settings commands, print lifecycle commands, optional `get_mcp_connection_info`. |
| **DB migrations** | `src-tauri/src/db/schema.rs` (`user_version` v1–v4 today) | v5+: `files.print_status`, `print_count`, `last_printed_at`; new `print_events` (+ optional filament link table deferred). |
| **Tags / creator** | `src-tauri/src/db/tags.rs`, `commands/files.rs` | MCP writes should call existing `add_tags_to_files`, `set_tags`, `update_file_with`, `sync_tags_text` — never bypass FTS sync. |
| **Listing / filters** | `src-tauri/src/db/listing.rs`, `ListFilesArgs` | Add `print_status` / `print_filter` query arm analogous to `tag_ids`. |
| **Thumbnails** | `commands/thumbs.rs`, `db/thumbs.rs` | MCP: expose thumb bytes or cache path for agents (mirror `get_models_missing_thumbnails`). |
| **Events** | `src-tauri/src/library_events.rs` | After MCP or UI mutations: `emit_library_changed` with `Tags` / `Files` as today. |
| **Frontend IPC** | `src/api.ts` + `src/api.test.ts` handler parity | New methods only when the UI needs them; MCP stays server-side in Rust. |
| **Inspector** | `src/components/Inspector.tsx` | Print status control, print history list, “Log print” action. |
| **Filters** | `src/App.tsx` toolbar, `TagFilter.tsx` pattern | New `PrintStatusFilter` popover. |
| **Theming** | `src/styles/tokens.css`, `tagColor.ts` / `TagChip.tsx` | Status badge colors for dark/light via CSS variables (no hardcoded hex in components). |
| **Settings** | `src-tauri/src/settings.rs`, `MenuBar.tsx` | `enableMcpServer`, `mcpPort` (camelCase on frontend). |
| **Tests** | Vitest co-located `*.test.ts(x)`; Rust `db/tests_*.rs`, `commands/tests_*.rs` | TDD entry point for all new logic. |
| **Coverage** | `.cursor/skills/graph-coverage` | Run on each implementation PR; close gaps in new/changed symbols. |

**Gap today.** No MCP code. No print status columns or `print_events` table. “Print” in the codebase means **Z-up mesh preview** and **gcode thumbnails**, not job lifecycle.

---

## 3. Adaptation design (3D File Library)

### 3.1 MCP auto-tagging (Cursor-first)

**Principle:** Port Printventory’s **contract** (streamable HTTP MCP + rich library tools), not its Electron/Express stack. Implement the server **inside the Tauri process** (recommended: small Rust HTTP server on a background thread, or `tauri-plugin-localhost` only if it cleanly supports MCP streamable HTTP — otherwise `hyper`/`axum` with explicit `127.0.0.1` bind).

**v1 tool set (smaller than Printventory, extensible):**

| Tool | Purpose |
| --- | --- |
| `search_files` | Paginated list with `query` (FTS), `folder_id`, `tag_ids`, `ext`, **`untagged_only`**, **`max_tags`**, `missing_thumb_only` |
| `get_file` | By `id` or `stored_relpath` / absolute path under library root: metadata, tags, creator, notes, thumb status; **`include_thumbnail`** optional base64 |
| `list_tags` / `list_tag_counts` | Same data as UI filters |
| `add_file_tags` | Merge tags (uses `add_tags_to_files`) |
| `set_file_tags` | Replace tags (`set_tags`) |
| `set_creator` / `update_file_meta` | `sort_name`, `creator`, `notes` via existing update paths |
| `list_files_missing_thumbnails` | For agent rendering pipeline (`exclude_ids`, `limit`, `offset`) |
| `set_thumbnail` | Write thumb via existing thumb store (PNG/JPEG base64) |
| `get_library_stats` | Counts for agent planning |

**Defer to later MCP phases:** filament catalog, collections, duplicate hash groups, scan/import, destructive file delete, Printventory’s `generate_tags` (in-app AI).

**Untagged definition (see open decisions):** default = **zero tags** on the file row.

**Settings UI:** Help or Tools menu → **MCP Server** dialog: enable toggle, port, running indicator, copy-paste Cursor `mcp.json` snippet (`3d-file-library` server name), link to `docs/wiki/` page. Mirror Printventory copy: experimental, local-only, quit app to stop listener.

**Agent workflow (document in wiki):**

1. Enable MCP in app; add config to Cursor.
2. Agent calls `list_files_missing_thumbnails` or `search_files` with `untagged_only: true`.
3. For each file: `get_file` (and optional thumbnail); infer tags from name, path, creator, notes, image.
4. `add_file_tags` (merge) and optionally `set_creator`.
5. App emits `library-changed`; UI refreshes like manual tag edits.

### 3.2 Print lifecycle and log

**Principle:** Match Printventory’s **state machine + append-only event log**, adapted to `files` instead of `models`.

**Schema (migration v5):**

```sql
-- files (ALTER)
print_status TEXT NOT NULL DEFAULT 'unprinted',
print_count INTEGER NOT NULL DEFAULT 0,
last_printed_at INTEGER NULL,  -- unix ms, consistent with files.mtime

-- print_events (new)
CREATE TABLE print_events (
  id INTEGER PRIMARY KEY,
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  printed_at INTEGER NOT NULL,
  outcome TEXT NOT NULL,  -- printed | failed | cancelled
  quantity INTEGER NOT NULL DEFAULT 1,
  notes TEXT NOT NULL DEFAULT '',
  material TEXT NOT NULL DEFAULT '',
  printer TEXT NOT NULL DEFAULT '',
  duration_secs INTEGER NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX idx_print_events_file_id ON print_events(file_id);
CREATE INDEX idx_print_events_printed_at ON print_events(printed_at);
```

**Rust module** `src-tauri/src/print_lifecycle/` (or `db/print_events.rs`): pure functions ported from Printventory’s `print-events.js` semantics — `normalize_print_status`, `log_print_event`, `set_print_status`, `refresh_print_derived_fields`, `list_print_events`, `delete_print_event`.

**Tauri commands** (names illustrative): `get_print_events`, `log_print_event`, `delete_print_event`, `set_print_status`, `list_print_queue_board` (optional phase).

**UI (match existing patterns):**

- **Grid/list badge** on each file tile (`PrintStatusBadge.tsx`), tokens in `src/styles/print-status.css`.
- **Inspector:** status `<select>` or segmented control; scrollable **history** table; **Log print** button opening dialog (outcome, quantity, datetime, material, printer, notes, duration).
- **Toolbar filter:** `PrintStatusFilter` popover (statuses + ever/never printed).
- **Context menu:** “Set print status…”, “Log print…”.
- **Queue board (phase 2):** modal Kanban like `print-queue-ui.js` — drag between columns calls `set_print_status`.

**MCP tools (phase tied to lifecycle PR):** `get_print_events`, `log_print_event`, `set_print_status`, extend `search_files` with `print_status` filter.

---

## 4. Security review (implementation requirement)

| Risk | Mitigation (default) |
| --- | --- |
| **Remote exploitation** | Bind MCP HTTP to **`127.0.0.1` only** on desktop; reject `0.0.0.0` in v1. Document that enabling LAN exposure is **not supported** until auth exists. |
| **Stdio vs HTTP** | Default **HTTP loopback** for Printventory/Cursor parity. Stdio MCP (Cursor spawns sidecar) is optional future work — avoids open port but worse ergonomy for a always-running GUI app. |
| **No secrets in repo** | MCP config examples use only `http://127.0.0.1:<port>/mcp`. No API keys in 3D File Library for Cursor tagging v1. |
| **Path traversal** | All MCP path arguments canonicalized under `library_root`; reject `..` and paths outside root (same as import/listing). |
| **Destructive ops** | v1 MCP **read + tag/meta + thumb + print log** only; no `delete_file` MCP until a `confirm: true` pattern exists. |
| **Public repo safety** | Plan and docs never embed real library paths, tokens, or user data. |
| **CORS** | If Rust server sets CORS, prefer **omit or restrict** to loopback origins rather than Printventory’s `*` (tighten vs reference). |

---

## 5. TDD implementation plan (phased PRs)

Each phase: **failing tests → implement → `npm run test:unit` + `cargo test --lib` → graph-coverage → PR**. Version bump via `npm run version:bump` only when shipping user-visible features (policy per existing releases).

### Phase A — MCP foundation (Rust HTTP + JSON-RPC shell)

**Scope:** Settings fields; start/stop listener with app lifecycle; `initialize` / `tools/list` / `ping`; `get_library_stats` only.

| Step | Tests first | Verify |
| --- | --- | --- |
| A1 | `settings.rs` / TS settings test: round-trip `enableMcpServer`, `mcpPort`, reject invalid port | Unit |
| A2 | `mcp/jsonrpc.rs` unit tests: parse `tools/call`, error shapes | `cargo test` |
| A3 | Integration test with `reqwest` to `127.0.0.1:0` ephemeral: POST `initialize` returns serverInfo | `cargo test` (loopback) |
| A4 | UI dialog stub: shows off state, copy disabled | Vitest smoke |

**Files (expected):** `src-tauri/src/mcp/mod.rs`, `commands/mcp.rs`, `settings.rs`, `lib.rs`, `src/components/McpServerDialog.tsx`, `docs/wiki/MCP-Server.md`.

### Phase B — MCP read/write for tagging

| Step | Tests first | Verify |
| --- | --- | --- |
| B1 | `search_files` / `get_file` SQL tests in `db/tests_mcp_listing.rs` | untagged filter, pagination |
| B2 | MCP handler tests: `add_file_tags` invokes tag merge + `tags_text` sync | DB + MCP unit |
| B3 | `list_files_missing_thumbnails` respects `exclude_ids` | Rust |
| B4 | `set_thumbnail` writes thumb cache | existing thumb tests extended |
| B5 | `api.test.ts` unchanged unless UI commands added | parity |

### Phase C — MCP settings + docs + Cursor workflow

| Step | Tests first | Verify |
| --- | --- | --- |
| C1 | Dialog copies JSON matching `build_mcp_client_config(port)` | Vitest |
| C2 | Wiki walkthrough (manual checklist in PR description) | — |

### Phase D — Print lifecycle schema + Rust core

| Step | Tests first | Verify |
| --- | --- | --- |
| D1 | Migration test: v4→v5 adds columns/tables; backfill `print_status` from empty | `db/tests_schema.rs` |
| D2 | Port Printventory scenarios: log printed increments count; failed status; delete event recalculates | `db/tests_print_events.rs` |
| D3 | `list_files` filter by `print_status` | `db/tests_tag_filter.rs` pattern |

### Phase E — Print lifecycle UI

| Step | Tests first | Verify |
| --- | --- | --- |
| E1 | `PrintStatusBadge.test.tsx`: labels, `printed ×N` | Vitest |
| E2 | `PrintStatusFilter.test.tsx`: filter state → `list_files` args | Vitest |
| E3 | `LogPrintDialog.test.tsx`: submits `log_print_event` | Vitest |
| E4 | Inspector section renders history from `get_print_events` | Vitest |
| E5 | Light/dark snapshot or class tokens present | CSS vars |

### Phase F — Print queue board (optional)

| Step | Tests first | Verify |
| --- | --- | --- |
| F1 | `get_print_queue_board` returns columns | Rust |
| F2 | `PrintQueueDialog.test.tsx`: drag calls `set_print_status` | Vitest |

### Phase G — MCP print tools

| Step | Tests first | Verify |
| --- | --- | --- |
| G1 | MCP `log_print_event` / `set_print_status` delegate to same `*_work` as UI | Rust MCP tests |

**Suggested PR merge order:** A → B → C (MCP usable for tagging) → D → E → G → F.

**`docs/PLAN.md`:** After Jason approves this plan, add a short index section pointing here (can be a one-line follow-up docs PR or bundled with Phase A).

---

## 6. Test and coverage expectations

- **Vitest:** maintain **80%+** statement/branch/function/line (`vitest.config.ts`).
- **Rust:** no regression vs `scripts/rust-coverage.mjs` floors; add `#[cfg(test)]` for all new pure functions.
- **Graph coverage:** per `.cursor/rules/graph-coverage.mdc`, report summary + blast radius in each implementation PR; add unit tests until new/changed symbols are linked.
- **No Tauri e2e harness** for MCP; use loopback HTTP tests in Rust instead.

---

## 7. Risks

| Risk | Note |
| --- | --- |
| **Port clash** | Default port must avoid Printventory `5000` and common dev ports; use configurable default (e.g. `17340`). |
| **MCP spec drift** | Pin protocol version constant; extend supported set intentionally. |
| **FTS desync** | Any tag write must use `db/tags.rs` helpers. |
| **Multi-window** | MCP mutations must `emit_library_changed` like `set_tags`. |
| **Scope creep** | Filament catalog, Spoolman, parts inventory, in-app AI tagging — defer. |
| **Windows firewall** | Loopback-only should not prompt; document if user switches to LAN in a future release. |

---

## 8. Open design decisions (reply **Defaults** to accept all)

1. **MCP transport** — Streamable HTTP on loopback vs stdio sidecar.  
   **Default:** Streamable HTTP on **`127.0.0.1`** (Printventory parity).

2. **Default MCP port** — Fixed `5000` vs dedicated port.  
   **Default:** **`17340`**, user-configurable in Settings.

3. **In-app AI `generate_tags`** — Port Printventory `aitagging.js` vs Cursor-only.  
   **Default:** **Cursor-only** for v1; document optional in-app AI as future work.

4. **Print status storage** — DB columns vs tags like `want` / `queued`.  
   **Default:** **Dedicated columns** on `files` + `print_events` log (Printventory model).

5. **Initial status for existing files** — All `unprinted` vs infer from tags.  
   **Default:** **`unprinted`** for all existing rows at migration.

6. **Untagged-only MCP filter** — Zero tags vs fewer than N tags.  
   **Default:** **`untagged_only` = zero tags**; optional `max_tags` integer.

7. **Filament / printer fields** — Full filament catalog vs text on events.  
   **Default:** **Free-text `material` and `printer` on `print_events` only** in v1.

8. **Print queue Kanban** — Ship with first lifecycle UI vs follow-up.  
   **Default:** **Phase F** after badges + inspector log + filter.

9. **MCP enabled at first launch** — On vs off.  
   **Default:** **Off**; explicit opt-in with experimental warning.

10. **MCP authentication** — None vs random local token.  
    **Default:** **None on loopback** (Printventory model); reassess if LAN binding is ever added.

11. **Cancel outcome** — Support `cancelled` events like Printventory.  
    **Default:** **Yes**; revert `printing` → `queued` when cancelled.

12. **Link gcode files to STL status** — Same row vs separate.  
    **Default:** **Per catalog row** (no automatic STL↔gcode pairing in v1).

---

## 9. Approval

This document is **plan-only**. Implementation PRs wait on Jason’s approval (merge of this plan PR or explicit “go” on phases).

**Checklist for implementation PRs (from `docs/PLAN.md`):**

- [ ] TDD: failing tests committed or described before behavior change
- [ ] `npm run test:unit` + Rust lib tests green
- [ ] Graph-coverage run and gaps in new/changed code closed
- [ ] `/review-bugbot` on implementation PR (or documented manual review)
- [ ] CI green before merge