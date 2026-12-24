# LAN library client — browse and update a host library from another PC

Planning only. No application code in this change.

**Goal.** Install the **same** Windows app (Tauri 2 NSIS installer) on a **client** machine so it can browse, **upload**, and edit metadata on the 3D file library whose **files and catalog** live on a **host** machine, over the **home LAN or an approved VPN**. Connecting should be as close as possible to: find the host, click it, approve on the host.

**Jason’s request (verbatim).** “Can you create a plan to update the 3dfile library, I want to be able to install the app on a client machine, and have it pull the files across the local network (and only the local network) it needs to be as simple as possible to connect the client”

**Assumptions.**

- One host serves **one** library at a time (the host’s configured `libraryRoot` + its `library.db`). Multiple paired clients may read and write in v1.
- **Network scope (Jason, Dec 2026):** Home **Ethernet/Wi-Fi** and **VPN** paths count as allowed. The library is **not** published to the public internet: no UPnP, no relay service, no cloud hop. Clients still **refuse public IPv4** targets.
- Karpathy defaults: smallest design that meets the request; surgical diffs; locked decisions in §8.
- Implementation PRs follow TDD (`.cursor/rules/tdd-rules.mdc`), Vitest **80%+**, Rust `*_work` helpers + `db/tests_*.rs` / `commands/tests_*.rs`, graph-coverage on every **code** PR, `/review-bugbot`, and Windows CI green.
- This plan PR is **docs-only**. TDD, the 80% coverage gate, and graph-coverage do not apply to authoring the plan itself.

---

## 1. Current architecture (verified against the tree, Dec 2026)

### 1.1 Split: file bytes vs catalog

| Concern | Location | Key code |
| --- | --- | --- |
| **App data dir** | `%APPDATA%\3D File Library\` (`dirs::data_dir()` + `3D File Library`) | `data_dir()` in `src-tauri/src/commands/runtime.rs` |
| **SQLite catalog** | `{data_dir}/library.db`. Current schema `user_version` **5** | `db::open()` in `src-tauri/src/db/mod.rs`; migrations in `src-tauri/src/db/schema.rs` |
| **Settings (JSON)** | `{data_dir}/settings.json` — `libraryRoot`, UI prefs, `enableMcpServer` (default false), `mcpPort` (default 17340) | `src-tauri/src/settings.rs` |
| **Thumbnails** | `{data_dir}/thumbs/{sha256}.png`; `files.thumb_status` in DB. Listing sets `thumb_path` only when status is `ok` and `sha256` is non-empty | `thumb_path()` in `src-tauri/src/db/rows.rs`; `hydrate_with_tags` in `src-tauri/src/db/listing.rs` |
| **Tags** | `tags`, `file_tags`, denormalized `files.tags_text` + FTS5 | `src-tauri/src/db/tags.rs` |
| **Print pipeline / Kanban** | `files.print_status`, `print_count`, `last_printed_at`; `print_events`; command `get_print_queue_board` | `src-tauri/src/db/print_events.rs`, `commands/print.rs`, `PrintQueueDialog.tsx` |
| **Library root (3D files)** | User folder in `settings.json` → `libraryRoot`. Listing builds `absolute_path` as `libraryRoot` joined with `stored_relpath` | `hydrate_with_tags` in `db/listing.rs`; containment in `contained_library_file()` / `contained_library_dir()` in `commands/open.rs` |
| **Import temp** | `{data_dir}/tmp-import/` | `src-tauri/src/import/archive.rs` |
| **Printer profiles** | `{data_dir}/printers.json`. Secrets in Credential Manager | `printers/store.rs`, `printers/secret.rs` — **per machine**; not proxied through the library host in v1 |

A second PC installing the app today gets an **empty** catalog until the user picks a local `libraryRoot`. File bytes and metadata are **not** shared unless this feature is implemented.

### 1.2 How reads work today

| Flow | Mechanism |
| --- | --- |
| **Catalog listing** | `bootstrap`, `list_files` → `query_files` (`commands/files.rs`, `db/listing.rs`) → `src/api.ts` → `useLibrary.ts` |
| **Thumbnails (host)** | `commands/thumbs.rs` queue; `useThumbPump.ts` renders meshes from local `absolutePath`; grid uses `convertFileSrc(file.thumbPath)` |
| **Preview** | `Viewer.tsx` — `convertFileSrc(file.absolutePath)`; mesh cap **150 MB** |
| **Text preview** | `text_preview` — first **4 KB** |
| **Webview** | CSP blocks LAN `fetch`. All remote I/O stays in Rust behind `invoke`. |

**Remote read implication.** Host disk paths in `absolute_path` / `thumb_path` must be rewritten to **client cache paths** so the UI keeps using `convertFileSrc`. The client does **not** run the host thumbnail pump on remote rows.

### 1.3 How writes work today (host-local only)

These are what the LAN feature must mirror on the host for paired clients. The UI field **Creator** is the maker/manufacturer string (`files.creator`).

| User action | Tauri command | Core work | Notes |
| --- | --- | --- | --- |
| **Import files / archives** | `import_paths` | `import_paths_work` → `import::import_paths` | Local paths only. `unique_file_path` in `import/store.rs` handles name collisions. Archives capped at **64 GB** declared size, **100k** entries (`import/archive.rs`). Emits `import-progress`, `library-changed`. Uses `acquire_disk` / import cancel. |
| **Replace tags on one file** | `set_tags` | `set_tags_work` → `db.set_tags` | Inspector tag editor |
| **Merge tags on files** | `add_tags_to_files`, `apply_bulk_meta` | `db.add_tags_to_files` | Bulk tag flows |
| **Save inspector metadata** | `update_file` | `update_file_work` → `db.update_file_with` | Updates `sort_name`, `creator`, `notes`, optional **folder move**. Can relocate files on disk — **not** exposed to remote clients in v1. |
| **Creator-only style edit** | (no dedicated command) | MCP `update_file_meta` | Updates `creator` / `notes` only, keeps `sort_name` and `folder_id` — **model for remote maker edits** |
| **Kanban / badge status** | `set_print_status` | `set_print_status_work` → `db.set_print_status` | `PrintQueueDialog.tsx` calls `api.setPrintStatus` |
| **Print log row** | `log_print_event` | `log_print_event_work` | History dialog; recalculates `print_count` |
| **Delete print log row** | `delete_print_event` | `delete_print_event_work` | Optional for remote if the history UI is exposed on the client |

**Stay host-only in v1 (assumption):** `delete_files`, `rename_file` (sort name on disk), `move_files`, folder create/delete/tree ops, `rescan_library` / `rescan_folder`, `set_library_root` / `move_library_root`, backup/restore. Remote callers get a clear error unless a future Jason decision opens them.

### 1.4 Existing inbound network behavior

MCP: **`127.0.0.1` only**, `POST /mcp`, optional, default off. No library LAN server today. No tray; quit stops listeners (`RunEvent::Exit` stops MCP via `stop_mcp_on_exit`).

### 1.5 Tests and CI

Vitest **80%+**; Rust `cargo test --lib`; coverage floors in `scripts/rust-coverage.mjs`; Windows CI in `.github/workflows/ci.yml`.

### 1.6 Installer

Same current-user NSIS installer for host and client. Firewall prompt appears when the host first listens on a non-loopback port.

---

## 2. Problem statement

Jason wants a **second Windows PC** to run 3D File Library against the library on the first PC: browse, pull files for preview/open, **upload new files**, and edit **tags**, **creator (maker)**, and **print status** — without exposing the library on the public internet.

| Constraint | Design consequence |
| --- | --- |
| **Not on the public internet** | No relay, no port mapping; refuse **public** peer addresses; pairing + bearer token. |
| **LAN + VPN (Jason)** | Accept home LAN and VPN/tunnel adapters; allow CGNAT **100.64.0.0/10** when used by VPN/carrier paths. |
| **Simple connect** | Discovery → client click → host **Allow** (no typed code). Manual IPv4 fallback. |
| **Pull across the network** | On-demand download for preview/open/drag; uploads are explicit. |
| **Same app** | Remote mode in Rust behind existing `invoke` / `api.ts`. |

---

## 3. Recommended design (v1)

### 3.1 Roles

| Role | v1 behavior |
| --- | --- |
| **Host** | Opt-in **Share library on local network**. Listens while the app is open; quit stops sharing. |
| **Client** | **Connect to library on network…** → host **Allow** → uses host as catalog + file store until disconnect. |

One machine does not host-share and browse-remote at once in v1.

### 3.2 Catalog, cache, and what the client may change

| Data | Policy |
| --- | --- |
| **Catalog** | Host `library.db` is authoritative. |
| **Client may write (Jason)** | **Upload** files into a chosen host folder (same rules as `import_paths`). **Tags** (`set_tags`, `add_tags_to_files` / bulk flows). **Creator (maker)** and **notes** via the same SQL path as MCP `update_file_meta` (no rename, no folder move). **Print status** and **Kanban** (`set_print_status`). **Print log** (`log_print_event`, `delete_print_event`) when the UI already calls those commands. |
| **Host-only** | Delete files, rename on disk, move between folders, folder tree edits, rescan, library-root changes, backup/restore. |
| **Thumbs** | Host generates; client downloads PNGs into `{data_dir}/remote-cache/thumbs/`. |
| **Pull cache** | Downloaded file bytes under `{data_dir}/remote-cache/files/` for preview/open/drag. **Clear remote cache** remains user-driven. |
| **UI settings, printers** | Per machine. |

After host writes (local UI or LAN), clients refresh on the next reload; v1 has no push channel.

### 3.3 Transport and API

**HTTP API** on the host using `tiny_http`. **Do not** expose MCP on the LAN.

| Topic | Choice |
| --- | --- |
| **Auth** | Bearer token after host **Allow**. Token in Credential Manager on the client; host keeps token hashes in `{data_dir}/lan-clients.json`. **All** catalog/file/upload/write routes require a valid token except `health` and `pair`. |
| **Client HTTP** | `reqwest`, redirects disabled, pinned IPv4 after §3.4 checks. |
| **Port** | **17341** default; MCP **17340**. |

**Read endpoints**

| Method | Path | Maps to |
| --- | --- | --- |
| GET | `/v1/health` | Version + display name |
| POST | `/v1/pair` | Pairing request |
| GET | `/v1/bootstrap` | Local `bootstrap` payload |
| GET | `/v1/files` | `query_files` / `list_files` args |
| GET | `/v1/files/{id}` | One row |
| GET | `/v1/folders` | Folder tree |
| GET | `/v1/tags` | Tag counts |
| GET | `/v1/print-queue` | `get_print_queue_board` |
| GET | `/v1/files/{id}/text-preview` | First 4 KB |
| GET | `/v1/thumbs/{sha256}` | PNG bytes; `is_sha256_hex` |
| GET | `/v1/files/{id}/content` | Stream file via `contained_library_file` |

**Write endpoints (token required)**

| Method | Path | Host handler |
| --- | --- | --- |
| PUT | `/v1/files/{id}/tags` | `set_tags_work` |
| POST | `/v1/files/tags/add` | `add_tags_to_files` / `apply_bulk_meta` |
| PATCH | `/v1/files/{id}/meta` | Body: `creator`, `notes` optional — same as MCP `update_file_meta` |
| PUT | `/v1/files/{id}/print-status` | `set_print_status_work` |
| POST | `/v1/files/{id}/print-events` | `log_print_event_work` |
| DELETE | `/v1/print-events/{eventId}` | `delete_print_event_work` |
| POST | `/v1/imports` | See §3.6 |

Each successful write emits `library-changed` on the host (same kinds as local commands) so open host windows refresh.

**Remote invoke mapping.** In `connectionMode === 'remote'`, existing commands call the HTTP API instead of `AppDb`:

| Client command | Remote behavior |
| --- | --- |
| `import_paths` | Upload then host import (§3.6) |
| `set_tags`, `add_tags_to_files`, `apply_bulk_meta` | Tag endpoints |
| `update_file` | If only creator/notes changed and sort name + folder unchanged, `PATCH .../meta`. Otherwise return host-only error (rename/move). |
| `set_print_status`, `log_print_event`, `delete_print_event` | Print endpoints |
| `get_print_queue_board`, reads | GET endpoints |

### 3.4 Private network enforcement (LAN + VPN)

**Goal:** Peers on home LAN or on an intentional VPN may connect. Random **public internet** hosts may not.

**Allowed IPv4 ranges** (peer and local socket addresses):

| Range | Role |
| --- | --- |
| `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` | RFC 1918 home/office LAN |
| `169.254.0.0/16` | IPv4 link-local |
| **`100.64.0.0/10`** | **CGNAT / many VPNs (Jason)** — allowed in v1. Still refuse if the address is classified **public** by exclusion below. |

**Always rejected:** Public IPv4 (e.g. `8.8.8.8`, carrier/public WAN), loopback in production (tests may use `127.0.0.1`), **any IPv6** in v1 (including ULA and link-local, to avoid unchecked AAAA). IPv4-mapped IPv6 unwraps to the IPv4 rules.

**Adapter / route rules**

| Side | Rule |
| --- | --- |
| **Host accept** | Listener on `0.0.0.0:{port}`. Per connection: **peer** and **local** addresses must be allowed IPv4. **Local** adapter type must be **Ethernet**, **Wi-Fi**, or **VPN/tunnel** (WireGuard, OpenVPN TAP/TUN, Wintun, etc.). Drop if local side is an unexpected virtual type. |
| **Host advertise** | Discovery lists allowed IPv4 addresses on Ethernet, Wi-Fi, **and VPN** adapters (so VPN clients can use manual IP or see a VPN address). |
| **Client connect** | Resolve to IPv4; refuse public addresses; refuse mixed A answers (public + private). Pin one allowed address. Route must leave via Ethernet, Wi-Fi, or **VPN** adapter. |
| **No internet exposure** | No UPnP/NAT-PMP, no cloud relay, no binding requirement on a public WAN IP. |

**VPN note.** Tailscale/WireGuard peers often appear in **100.64.0.0/10** or **10.0.0.0/8**. Those are allowed when the adapter is a VPN client and the peer address passes the table above. mDNS may not cross VPN; **manual IPv4** on the share panel stays important.

### 3.5 Connecting — discovery + host Allow (locked)

Discovery → client clicks host → host **Allow** or **Deny**. No typed pairing code (**Jason**, Dec 2026).

| Step | User action |
| --- | --- |
| Host | Enable **Share library on local network** |
| Client | **Connect to library on network…** → pick discovered host (or enter IPv4 in Advanced) |
| Host | “Allow **CLIENT-PC** (address) to use this library?” → **Allow** / **Deny** |
| Later | Stored token reconnects silently; **Forget** revokes |

Share panel shows LAN and VPN IPv4 addresses and port **17341**.

### 3.6 Uploads (client → host)

**UX:** Reuse **Add to library** / `import_paths` on the client: user picks local files or archives, destination folder, optional tags/creator in the summary dialog — same as today. In remote mode, Rust **does not** call host `import_paths` with client paths. It **uploads bytes** to the host, then the host imports from its own temp files.

**Protocol (v1, keep small):**

1. `POST /v1/imports` — JSON: `folderId`, optional `relativeName` (basename only, sanitized), `totalBytes`, `sha256` optional. Returns `uploadId`. Host rejects if `totalBytes` over cap or name invalid.
2. `PUT /v1/imports/{uploadId}` — raw body chunk(s). Host writes `{data_dir}/tmp-import/lan/{uploadId}` with a max-size counter.
3. `POST /v1/imports/{uploadId}/finish` — Host closes the file, runs **`import_paths_work`** on that single temp path (same as local import), applies optional tags/creator from finish body if the existing import summary flow allows, deletes temp on success, returns `ImportSummary` JSON. On failure, delete partial file and return error.

**Upload safety**

| Risk | Mitigation |
| --- | --- |
| Unauthenticated write | `finish` and chunk `PUT` require bearer token. |
| Path escape | Only basename / sanitizer from `names::sanitize_component`; final path via `import/store` + `library_root` containment. |
| Oversized body | **Per-file cap** default **2 GiB** for LAN upload in v1 (HTTP practical limit; raise later). Archives still subject to `MAX_ARCHIVE_BYTES` / entry caps inside `import_paths`. |
| Partial upload | Abort deletes `tmp-import/lan/{uploadId}`; `finish` without complete byte count fails. |
| Name collision | Reuse `unique_file_path` when committing into the library tree. |
| Disk busy | Host serializes imports with existing disk/import guards so LAN upload does not run concurrent with host `import_paths` / rescan. |
| Malicious peer | Token + Allow list; only paired clients. |

**Size note:** Local import allows very large archives when read from disk; LAN upload uses a lower default cap to bound memory/time. Jason can raise the cap in settings later if needed.

### 3.7 Download / preview / open (unchanged core)

Client caches thumbs and file bytes on demand; host thumb worker stays on the host. Mesh preview keeps **150 MB** cap on the client.

### 3.8 Security summary

| Topic | v1 (Jason: HTTP + token, no TLS) |
| --- | --- |
| Cleartext | HTTP on LAN/VPN with bearer token. Sniffing on the same VPN/LAN can read bytes. TLS deferred. |
| Pairing | Host Allow; one pending request; 2-minute expiry. |
| Writes | Token only; host-only operations rejected in client command layer. |

### 3.9 Windows and firewall

Same as prior revision: current-user installer; firewall prompt when listening; allow **Private** networks; **Public** profile blocks inbound even after allow; client outbound usually needs no rule; host must stay open (no tray).

### 3.10 MCP

Unchanged loopback MCP. LAN API is separate.

---

## 4. Alternatives considered

| Alternative | Why not v1 |
| --- | --- |
| Read-only client | **Rejected by Jason** — client uploads and metadata writes required. |
| Typed 6-digit code | **Rejected by Jason** — host Allow is simpler. |
| VPN blocked | **Rejected by Jason** — VPN paths allowed with rules in §3.4. |
| TLS in v1 | **Rejected by Jason** — HTTP + bearer. |
| Expose MCP on LAN | Wrong surface; loopback by design. |

---

## 5. Implementation plan

After Jason merged this plan PR. No `LibraryBackend` trait in v1 — branch inside existing commands.

### PR 1 — Address helpers + settings

`lan/addr.rs`: allowed IPv4 including **100.64.0.0/10**, reject public/IPv6; adapter classification (Ethernet / Wi-Fi / VPN). Settings for share + remote connection.

### PR 2 — Host server, pairing, read routes

Listener, `pair`, GET catalog/thumb/file routes, bearer auth, `RunEvent::Exit` cleanup. Share UI + Allow dialog (**“use this library”**, not read-only).

### PR 3 — Discovery + client connect + read invoke mapping

mDNS or UDP discovery (one mechanism), connect/disconnect, read paths via HTTP, cache path rewrite.

### PR 4 — Download cache for preview / open / drag

Cache dirs + asset scope; no local thumb pump on remote rows.

### PR 5 — Write routes + remote invoke + upload

Host: PATCH meta, tags, print, import upload/finish. Client: `import_paths`, tag/meta/print commands in remote mode; Inspector and Print Queue work against host. Host-only commands return explicit errors.

### PR 6 — `USER-SETUP-lan-library-client.md` + setup copy for firewall, VPN manual IP, upload limit.

**Likely files:** `src-tauri/src/lan/*`, `commands/files.rs`, `commands/import_cmd.rs`, `commands/print.rs`, `import/*` (reuse only), `settings.rs`, `MenuBar.tsx`, connect/share dialogs, `useLibrary.ts`, `Inspector.tsx` (remote `update_file` guard), `PrintQueueDialog.tsx` (already uses `set_print_status`).

---

## 6. Test plan (implementation PRs only)

Docs PR: **no tests.** Implementation:

1. TDD — failing tests before code.
2. Vitest **80%+**; Rust floors unchanged.
3. Graph-coverage on new/changed symbols; close gaps; report in PR.
4. `/review-bugbot` or manual review.
5. Windows CI green.

### 6.1 Rust (additions for writes + VPN)

| # | Case |
| --- | --- |
| 1–3 | Address table: RFC1918, link-local, **100.64.x**, public, IPv6 rejected |
| 4 | VPN adapter: allowed local + peer on 100.64.0.0/10 |
| 5 | `PUT /tags` without token → `401` |
| 6 | `PATCH /meta` updates creator only; does not change `sort_name` or folder |
| 7 | `PUT /print-status` invalid status rejected |
| 8 | Upload over cap rejected; partial file removed on abort |
| 9 | `finish` runs import; collision uses `unique_file_path`; path stays in `library_root` |
| 10 | Host-only: remote `delete_files` path never hits host (client command fails first) |

### 6.2 Vitest

| # | Case |
| --- | --- |
| 1–3 | Connect + Allow (unchanged) |
| 4 | Remote mode shows connected host name (**not** read-only badge) |
| 5 | Inspector save calls meta/tags via invoke in remote mode |
| 6 | Print queue drag calls `setPrintStatus` in remote mode |
| 7 | Import in remote mode uses upload (mock invoke), not local-only paths on host |

### 6.3 Manual (two PCs + optional VPN)

| # | Scenario |
| --- | --- |
| 1 | Browse, upload an STL, tag it, set creator, move card on print queue — all visible on host |
| 2 | VPN: client connects via VPN IPv4, upload + tag works |
| 3 | Public IP refused on client |
| 4 | Deny / Forget token / host quit |
| 5 | Firewall Public profile blocks until set Private |

---

## 7. Risks

| Risk | Mitigation |
| --- | --- |
| Concurrent edits from two clients | Last writer wins on host DB (same as two host windows today). No CRDT in v1. |
| Large upload over VPN | 2 GiB default cap; progress events; cancel |
| HTTP cleartext | Jason accepted; document in setup doc |
| mDNS on VPN | Manual IP on share panel |
| Import vs rescan lock | Reuse disk/import busy guards |

---

## 8. Design decisions — locked (Jason, Dec 2026)

| # | Topic | Decision |
| --- | --- | --- |
| 1 | **Client writes** | **Upload**, **tags**, **creator (maker)**, **notes**, **print status / Kanban**, **print log** APIs. **Not** delete/rename/move folders/rescan/library-root. |
| 2 | **Pairing** | **Host Allow** — no typed code. |
| 3 | **VPN** | **Allowed** — Ethernet, Wi-Fi, VPN adapters; **100.64.0.0/10** allowed; public IPs refused; no internet publishing. |
| 4 | **Transport security** | **HTTP + bearer token** — no TLS in v1. |
| 5 | **Host lifetime** | Sharing stops when host app **quits** — no background service. |

Plan implementation may proceed after this docs PR merges.

### 8.1 Optional follow-ups (not blocking)

| Topic | Default if silent |
| --- | --- |
| Per-file LAN upload cap | **2 GiB** in v1 (settings override later) |
| Client `delete_print_event` | Expose if print history UI is used on remote |

---

## 9. Approval

**Implementation PR checklist** (`docs/PLAN.md`): failing tests first; unit tests; Vitest 80%+; graph-coverage gaps closed; `/review-bugbot`; Windows CI green; link `USER-SETUP-lan-library-client.md`.

---

## Plan-PR review notes

- **Jason (Dec 2026):** Client writes (upload, tags, maker/creator, print status); VPN allowed including CGNAT; other defaults locked (§8).
- **Maker** = UI **Creator** = `files.creator` / MCP `creator`.
- Upload path reuses `import_paths_work` after staged bytes on host `tmp-import/lan/`.
- `/review-bugbot` not runnable here; docs-only PR.
- TDD / graph-coverage apply to **implementation** PRs only, not this plan document.