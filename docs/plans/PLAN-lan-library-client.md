# LAN library client — browse a host library from another PC

Planning only. No application code in this change.

**Goal.** Install the **same** Windows app (Tauri 2 NSIS installer) on a **client** machine so it can browse and use the 3D file library whose **files and catalog** live on a **host** machine, over the **local network only**. Connecting must be as simple as practical (ideally discover host → one click → done).

**Jason’s request (verbatim).** “Can you create a plan to update the 3dfile library, I want to be able to install the app on a client machine, and have it pull the files across the local network (and only the local network) it needs to be as simple as possible to connect the client”

**Assumptions.**

- One host serves **one** library at a time (the host’s configured `libraryRoot` + its `library.db`). Multiple clients may connect read-only in v1.
- No internet relay, cloud sync, or WAN exposure. All traffic stays on private/link-local addresses.
- Karpathy defaults: smallest design that meets the request; surgical diffs; state tradeoffs in §4 and §8.
- Implementation PRs follow TDD (`.cursor/rules/tdd-rules.mdc`), Vitest **80%+**, Rust `*_work` helpers + `db/tests_*.rs` / `commands/tests_*.rs`, graph-coverage on every **code** PR, `/review-bugbot`, and Windows CI green.
- This plan PR is **docs-only**; TDD and graph-coverage do not apply to authoring the plan itself.

---

## 1. Current architecture (verified Dec 2026)

### 1.1 Split: file bytes vs catalog

| Concern | Location | Key code |
| --- | --- | --- |
| **App data dir** | `%APPDATA%\3D File Library\` | `data_dir()` in `src-tauri/src/commands/runtime.rs` |
| **SQLite catalog** | `{data_dir}/library.db` | `db::open()` in `src-tauri/src/db/mod.rs` |
| **Settings (JSON)** | `{data_dir}/settings.json` — `libraryRoot`, UI prefs, MCP toggles | `src-tauri/src/settings.rs` |
| **Thumbnails** | `{data_dir}/thumbs/{sha256}.png`; `files.thumb_status` in DB | `thumb_path()` in `src-tauri/src/db/rows.rs` |
| **Tags** | `tags`, `file_tags`, denormalized `files.tags_text` + FTS | `src-tauri/src/db/tags.rs` |
| **Print pipeline / Kanban** | `files.print_status`, `print_count`, `last_printed_at`; `print_events`; `get_print_queue_board` | `src-tauri/src/db/print_events.rs`, `commands` + `PrintQueueDialog.tsx` |
| **Library root (3D files)** | User folder in `settings.json` → `AppDb::library_root()` | `stored_relpath` under root; `contained_library_file()` in `src-tauri/src/commands/open.rs` |
| **Printer profiles** | `{data_dir}/printers.json` + Credential Manager | `src-tauri/src/printers/store.rs` — **host-only** for v1 (clients do not proxy printer LAN) |

A second PC installing the app today gets an **empty** catalog until the user picks a local `libraryRoot`. File bytes and metadata are **not** automatically shared.

### 1.2 How the UI reads files, thumbs, and previews

| Flow | Mechanism |
| --- | --- |
| **Catalog listing** | Tauri `list_files`, `bootstrap`, folder APIs → `src/api.ts` → `useLibrary.ts` |
| **Thumbnails** | Rust queue `next_thumbnail` / `save_rendered_thumb` (`commands/thumbs.rs`); frontend `useThumbPump` + `convertFileSrc(thumbPath)` in `FileGrid.tsx` |
| **Mesh preview** | `Viewer.tsx` loads via `convertFileSrc(file.absolutePath)` (asset protocol scoped to local library root + thumbs in `lib.rs` / `allow_asset_scope`) |
| **Text preview** | `text_preview` → reads bytes from disk under containment |
| **Security** | Path escape blocked by `contained_library_file()` / `contained_library_dir()` |

**Implication:** A LAN client cannot rely on local `absolutePath` + asset protocol alone. It needs either **staged temp files** for `convertFileSrc`, or a **narrow remote asset URL** registered in Tauri asset scope (prefer staging for v1 — less security surface).

### 1.3 Existing network behavior (nothing serves the library today)

| Direction | What exists | Bind / scope |
| --- | --- | --- |
| **Inbound** | MCP Streamable HTTP (`tiny_http`), optional | **`127.0.0.1` only** — `mcp/server.rs`, `accept_loopback_host` in `mcp/security.rs` |
| **Inbound** | Vite dev server | `localhost:1420` (dev only) |
| **Outbound** | Moonraker HTTP + WebSocket, Bambu MQTT/TLS | User-entered printer IP on LAN |
| **Outbound** | App updater | HTTPS GitHub |

There is **no** HTTP file server, mDNS, or catalog replication. MCP is the closest **pattern** (JSON tools over HTTP) but is loopback-only and unauthenticated beyond Host checks.

### 1.4 Tests and CI

- Rust: `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1`
- Frontend: `npm run test:unit` (Vitest 80%+ gates)
- CI: `.github/workflows/ci.yml` on `windows-latest`
- Network tests today: loopback only (`mcp/tests_mcp.rs`, `printers/moonraker_client.rs` ephemeral listeners)

### 1.5 Installer

- NSIS, per-user install: `tauri.conf.json` → `bundle.targets: ["nsis"]`, `installMode: "currentUser"`
- Custom template: `src-tauri/windows/installer.nsi`
- Same `3D.File.Library_*_x64-setup.exe` for host and client; **mode** is runtime settings, not a separate installer.

---

## 2. Problem statement

Jason wants a **second Windows PC** to run 3D File Library and **see the same files and metadata** as the PC where the library already lives, without copying the whole tree up front and without exposing the library to the internet.

Constraints implied by the request:

| Constraint | Design consequence |
| --- | --- |
| **Only local network** | Host listens on private/link-local interfaces; client refuses non-private host addresses; no cloud hop. |
| **As simple as possible to connect** | Prefer **automatic discovery** + one confirmation; manual IP as fallback. |
| **Pull files across the network** | On-demand fetch for preview/open/drag; not a full mirror unless user opts in later. |
| **Same app** | Host enables “share”; client switches to “remote library” mode; reuse UI with a transport adapter. |

---

## 3. Recommended design (v1 — smallest workable)

### 3.1 Roles

| Role | User story | v1 behavior |
| --- | --- | --- |
| **Host** | “This PC has the library.” | Opt-in **Share library on local network** in settings. Runs a small **LAN library server** inside the existing Tauri process while the app is open (same as MCP lifecycle: start/stop with setting + app quit). |
| **Client** | “This PC browses that library.” | **Connect to library on network…** discovers or accepts a code/IP, stores credentials, then treats the remote host as the **sole catalog + file source** until disconnected. |

Default catalog mode on any machine remains **local library**. Remote mode is explicit.

### 3.2 Catalog and files — single source of truth on the host

| Data | v1 policy | Rationale |
| --- | --- | --- |
| **folders / files rows / tags / FTS** | **Host `library.db` only** | Avoids split-brain sync. Client queries host APIs. |
| **print_status / print_events / Kanban** | **Host only**; client **read-only** | Matches “browse and use”; writes are fewer endpoints and conflict rules. |
| **thumbnails** | **Host `thumbs/{sha256}.png`**; client **downloads on demand** into a client cache dir `{data_dir}/remote-cache/thumbs/` | Same content-addressed scheme as today. |
| **3D file bytes** | **Stream on demand** to client **temp/cache** when preview, “Open in…”, or drag needs a local path | Full library copy is out of scope for v1. |
| **settings.json UI prefs** | **Per machine** | Theme, grid, column widths stay local. |
| **printers.json / printer monitors** | **Per machine** | Client does not tunnel printer control through the host in v1. |

**Read vs write (default):** **Read-only client.** Browse, search, preview, open in external slicer, drag-out (from staged copy). No import, delete, tag edit, print-status change, or `libraryRoot` moves from the client in v1 unless Jason chooses otherwise in §8.

### 3.3 Transport and API shape

**Recommendation:** Dedicated **LAN Library HTTP API** (JSON REST + binary subpaths), **not** raw MCP exposed on the LAN.

| Topic | Choice |
| --- | --- |
| **Why not expose MCP on `0.0.0.0`?** | MCP v1 tools include tag/metadata writes and were designed for loopback + Cursor. LAN needs narrower read surface, pairing, and peer IP checks. Reuse **handler logic** (`query_files`, `thumb_path`, containment helpers), not the MCP wire verbatim. |
| **HTTP stack** | Reuse **`tiny_http`** (already in `Cargo.toml` for MCP). One listener task on the host. |
| **Auth** | Per-host **shared secret** (32-byte random, base64url). Established during **pairing** (§3.5). Client sends `Authorization: Bearer <token>` on every request. Invalid/missing → `401`. |
| **Representative endpoints (v1)** | `GET /v1/health` (no auth, version + library name), `GET /v1/bootstrap`, `GET /v1/files` (query params mirror `ListFilesArgs`), `GET /v1/files/{id}`, `GET /v1/folders/...`, `GET /v1/tags`, `GET /v1/thumbs/{sha256}` (PNG bytes), `GET /v1/files/{id}/content` (streamed file with `Content-Type` by ext), `GET /v1/print-queue` (Kanban board). |

Rust implements handlers by calling existing `AppDb` methods under the same mutex as Tauri commands. Frontend unchanged at the component level if `api.ts` delegates to **local invoke** vs **remote HTTP** based on `settings.connectionMode`.

### 3.4 LAN-only enforcement

Defense in depth (all should hold in v1):

| Layer | Host | Client |
| --- | --- | --- |
| **Bind address** | Listen only on **private and link-local** IPv4 interfaces (see below), **not** on public IPs. | N/A |
| **Peer check** | Before handling a request, reject if `peer_addr` is **not** private/link-local per [RFC 1918](https://datatracker.ietf.org/doc/html/rfc1918) (`10/8`, `172.16–31/12`, `192.168/16`) plus `169.254/16` (link-local). | Refuse to connect if configured host IP is not in those ranges (and not `.local` mDNS names that resolve only to those). |
| **No relay** | No outbound connections for library data; no STUN/TURN/UPnP port mapping. | Same. |
| **Firewall** | Document Windows Defender prompt: allow **private networks only** when the user enables sharing. | Outbound to host IP is usually allowed by default. |

**Bind strategy (recommended):** On “share enabled”, enumerate interfaces; for each IPv4 in private/link-local ranges, bind `http://{ip}:{port}/` (or use one socket per interface via `tiny_http` if needed). **Do not** bind `0.0.0.0` without peer filtering — if a single socket is used for implementation simplicity, **peer IP filtering is mandatory** on every accepted connection.

**Optional hardening (v1.1):** Host setting “Allowed subnets” (default: all private on that NIC).

### 3.5 Connection UX — discovery, pairing, fallback

**Default flow (recommended):**

```mermaid
sequenceDiagram
  participant Host as Host app
  participant LAN as LAN mDNS
  participant Client as Client app
  Host->>Host: Enable Share library
  Host->>LAN: Advertise _3dfilelibrary._tcp
  Client->>LAN: Browse for services
  LAN-->>Client: Host name + port
  Client->>Host: GET /v1/health
  Host-->>Client: display name + needs_pairing
  Client->>Host: POST /v1/pair {code}
  Host-->>Client: bearer token
  Client->>Client: Save token (Credential Manager)
  Client->>Host: Authorized catalog requests
```

| Step | User types | Notes |
| --- | --- | --- |
| **Host enables share** | Nothing after toggling | Show **6-digit pairing code** (rotates every 10 min or on button “New code”) and **library display name** (default: Windows computer name). |
| **Client: Connect…** | **Nothing** if discovery works | List discovered hosts; user picks one → pairing dialog shows code entry **only if** token not yet trusted. |
| **Pairing** | **6 digits** (or **0** if host lists “trusted clients” and Jason later wants click-only trust — not v1 default) | One successful pair stores token; later connects skip code. |
| **Fallback** | **Host IPv4** (e.g. `192.168.1.42`) + port (default **17341**) | Advanced section: “Enter address manually”. Same pairing code step. |

**Discovery library:** Add **`mdns-sd`** (or equivalent maintained crate) for `_3dfilelibrary._tcp.local` with TXT `version=1` and `displayName=…`.

**Compare options:**

| Approach | Pros | Cons |
| --- | --- | --- |
| **mDNS + pairing code (default)** | Zero IP typing in common home LANs; code blocks drive-by LAN snooping | Some VLANs block multicast; corporate Wi-Fi may need fallback |
| **QR code on host** (nice-to-have) | Encodes `http://192.168.x.x:17341` + short code | Camera step; still need code for auth |
| **IP only** | Simple implementation | Jason types IP; error-prone (DHCP) |

**Recommendation:** Ship **mDNS + pairing code** as default; **manual IP** in the same dialog’s “Advanced” expander.

### 3.6 Client file materialization (preview / open / drag)

| Use case | Behavior |
| --- | --- |
| **Grid thumbnails** | `GET /v1/thumbs/{sha256}` → write to client cache if missing; UI uses `convertFileSrc` on cache path. |
| **Inspector mesh preview** | First open: stream `GET /v1/files/{id}/content` to `{data_dir}/remote-cache/files/{id}/{basename}` (or temp); Viewer uses local staged path. Optional size cap (reuse Viewer 150 MB limit). |
| **Open in default app / slicer** | Stage full file to cache (or `%TEMP%` subfolder), then existing `open` paths. |
| **Drag-out** | Stage like today’s drag staging (`prepare_drag_paths`), sourced from download not library root. |
| **Eviction** | LRU cap on cache dir (setting default **20 GB**, configurable later) — v1 may ship fixed cap + “Clear remote cache” button. |

**Not in v1:** Background sync of entire library; rescan on client; import to host from client.

### 3.7 Security on the LAN

| Threat | Mitigation |
| --- | --- |
| Random device browses your prints | Pairing code + bearer token; unpaired requests get metadata-free `401`/`403`. |
| Token theft on LAN | TLS optional v2; v1 assumes trusted home LAN — token in Credential Manager, not `settings.json`. |
| Rogue Host header / CSRF | Not a browser API: no CORS; reject requests with browser-like `Origin` unless loopback tests need it. |
| Path traversal on file download | Host resolves `file_id` → `stored_relpath` through existing `contained_library_file()` only. |

Host UI copy: “Anyone on your **local network** who can guess or see your pairing code can read your library while sharing is on.”

### 3.8 Windows specifics

| Topic | Detail |
| --- | --- |
| **Installer** | Identical host/client binary. |
| **Firewall** | First bind may trigger **Windows Defender Firewall** → user should allow on **private networks only**. Document in user setup doc (post-merge). |
| **Host must be running** | Sharing stops when the app quits (v1). Tray-minimize keeps server alive. Optional future: Windows service — out of scope. |
| **Sleep / NIC** | If host sleeps, client shows offline; reconnect when host wakes. |

### 3.9 Relationship to MCP

| Component | Relationship |
| --- | --- |
| **MCP loopback server** | Unchanged. Orthogonal feature. |
| **Shared logic** | Extract catalog read paths used by MCP tools and Tauri commands into functions callable from `lan/` handlers (avoid triplicating SQL). |
| **Ports** | Default LAN port **17341**; MCP stays **17340** to avoid clash. |

---

## 4. Alternatives considered (brief)

| Alternative | Why not v1 default |
| --- | --- |
| **Full replica** (rsync/Syncthing-style copy of root + `library.db`) | Heavy; conflicts on print status; not “simple connect”. |
| **SMB share of `libraryRoot` only** | No catalog/tags on client; SQLite on SMB is unsafe; poor fit for app model. |
| **Read-write client** | Needs conflict resolution on tags/print pipeline; larger API and test matrix. |
| **WebSocket push for every catalog change** | Nice for live Kanban; v1 can poll `bootstrap` / manual refresh like multi-window `library-changed` today. |

---

## 5. Implementation plan (ordered PR stack)

Single epic after Jason approves this plan. Suggested branch prefix: `cursor/lan-library-*-9bb4`. **Version bump** only when a user-visible feature ships (`npm run version:bump`).

### PR 1 — Foundations: private IP helpers + settings schema

| Item | Detail |
| --- | --- |
| **Rust** | `net/private_ip.rs`: `is_private_peer(Ipv4Addr)`, `local_private_bind_addrs()` |
| **Settings** | `connectionMode: local \| remote`, `remoteHost`, `remotePort` (default 17341), `lanShareEnabled`, `lanSharePort`, `libraryDisplayName`; serde defaults for old JSON |
| **Tests first** | Table-driven tests for RFC1918 + link-local edges; settings round-trip |
| **Files** | `src-tauri/src/settings.rs`, new `src-tauri/src/net/mod.rs`, `commands/settings.rs` or `commands/lan_settings.rs`, `src/types.ts`, `src/api.ts` stubs |

### PR 2 — Host LAN server (read-only catalog + thumbs + file stream)

| Item | Detail |
| --- | --- |
| **Module** | `src-tauri/src/lan/` — `server.rs`, `auth.rs`, `handlers.rs`, `security.rs` (peer filter) |
| **Pairing** | In-memory code + token store (persist token hash in host `settings.json` or separate `lan-auth.json`); `POST /v1/pair` |
| **Server lifecycle** | Tauri setup/manager like `McpController`; start when `lanShareEnabled` && `library_root` set |
| **Tests first** | `lan/tests_lan.rs`: loopback server on `127.0.0.1` **allowed** for CI; **reject** synthetic public peer via unit test on filter fn; handler tests for list + thumb + ranged file GET |
| **Firewall** | Log bind failures clearly |

### PR 3 — mDNS advertisement and browse (host + client)

| Item | Detail |
| --- | --- |
| **Deps** | `mdns-sd` in `Cargo.toml` |
| **Host** | Register service when sharing enabled |
| **Client** | Browse ~3 s on dialog open; merge with manual list |
| **Tests** | Minimal: mock or skip integration on CI if flaky; unit-test TXT record builder |

### PR 4 — Client remote backend + UI connect flow

| Item | Detail |
| --- | --- |
| **Rust** | `RemoteLibraryClient` (reqwest) implementing the same shapes as `bootstrap` / `list_files` / etc.; Tauri commands `connect_remote_library`, `disconnect_remote_library`, `list_lan_hosts` |
| **State** | `AppState` enum: `Local(AppDb)` vs `Remote(RemoteLibraryClient)` — or facade trait `LibraryBackend` used by commands (surgical: start with read-only commands only) |
| **Frontend** | **File → Connect to library on network…** (or Settings → Library): discovery list, pairing code field, advanced IP, status pill “Remote: {name}” |
| **Secrets** | Store bearer per host id in Credential Manager (`lan/host/{hostId}`) like printer secrets |
| **Tests first** | Vitest dialog flow; Rust tests with `tiny_http` mock host |

### PR 5 — Staging cache + preview/open/drag integration

| Item | Detail |
| --- | --- |
| **Commands** | `ensure_remote_file_local`, integrate with `Viewer`, `open_in_program`, `prepare_drag_paths` when in remote mode |
| **Asset scope** | Add cache dirs to `allow_asset_scope` |
| **Tests** | Download + containment; Viewer test with mocked path |

### PR 6 — Polish, user doc, README pointer

| Item | Detail |
| --- | --- |
| **Doc** | `docs/plans/USER-SETUP-lan-library-client.md` (connection, firewall, pairing, fallback IP) |
| **README** | Short pointer only in this PR or after merge (follow MCP plan rule: avoid parallel README wars — link user doc from PR summaries) |

**Likely touched areas (cumulative):** `src-tauri/src/lib.rs`, `commands/*.rs`, `db/*` (no schema change required if host-authoritative), `src/api.ts`, `src/hooks/useLibrary.ts`, `App.tsx`, `MenuBar.tsx`, `settings` UI, `Cargo.toml`, `capabilities/default.json` (if new permissions), `.github/workflows/ci.yml` only if new env needed.

---

## 6. Test plan (implementation PRs)

Per `.cursor/rules/tdd-rules.mdc` and `docs/PLAN.md`:

1. **List cases** in each PR description (tables below).
2. **Write failing tests** (Rust + Vitest) before production code.
3. **Green** `npm run test:unit` and `cargo test --lib -- --test-threads=1`.
4. **Graph coverage** on changed symbols:

```bash
node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"
```

Report node/edge ratios, untested gaps in new/changed code, and blast radius in each **code** PR body. Close gaps with unit tests. Static linkage is not executed coverage.

5. **`/review-bugbot`** on each code PR; fix findings.
6. **Windows CI** (`.github/workflows/ci.yml`) must pass.

### 6.1 Rust unit tests (representative)

| # | Case | Module |
| --- | --- | --- |
| 1 | Private peer accepts `192.168.1.1`, rejects `8.8.8.8` | `net/private_ip.rs` |
| 2 | Pairing code validates length/expiry | `lan/auth.rs` |
| 3 | Bearer required on `/v1/files` | `lan/handlers.rs` |
| 4 | File GET refuses path outside library root | `lan/handlers.rs` + containment |
| 5 | Thumb GET returns 404 when missing | `lan/handlers.rs` |
| 6 | Server does not start when `library_root` unset | `lan/server.rs` |

### 6.2 Vitest (representative)

| # | Case | File |
| --- | --- | --- |
| 1 | Connect dialog shows discovered host | `ConnectRemoteLibraryDialog.test.tsx` |
| 2 | Pairing submits code to API | same |
| 3 | Advanced manual IP persisted in settings | same |
| 4 | `api.ts` routes to remote commands when `connectionMode === 'remote'` | `api.test.ts` |
| 5 | Status bar shows remote library name | `App.test.tsx` or menu test |

### 6.3 Manual QA (Windows)

| # | Scenario |
| --- | --- |
| 1 | Host enables share; firewall allows private; client discovers and pairs |
| 2 | Client lists files, shows thumbs, opens STL in default app |
| 3 | Client on manual IP when mDNS blocked (phone hotspot / guest VLAN) |
| 4 | Host disables share → client errors gracefully |
| 5 | Verify no listener on public interface (bind scan / `netstat` on host) |

---

## 7. Risks

| Risk | Mitigation |
| --- | --- |
| mDNS blocked | Manual IP fallback; document |
| Large file preview over Wi-Fi | Staging progress UI; reuse size limits |
| SQLite lock contention | Host serves reads from same `AppDb` mutex as UI — keep transactions short; avoid long streams holding DB lock (read path + file handle only) |
| Cache disk growth | Cap + clear cache |
| Scope creep (write path, printer proxy) | v1 read-only; §8 decisions |

---

## 8. Open questions for Jason

Only items that **change** the design:

1. **Client write access** — Is **read-only** on the client acceptable for v1 (browse, preview, open, drag), with tags/print status/import only on the host?  
   **Plan default:** read-only client.

2. **Host must stay open** — Is it acceptable that sharing ends when the host app quits (no background service)?  
   **Plan default:** yes for v1.

3. **Discovery default** — Approve **mDNS + 6-digit pairing** as default with **manual IP** fallback?  
   **Plan default:** yes.

4. **HTTPS on LAN** — v1 **HTTP + bearer token** on trusted home LAN, or require TLS (self-signed cert friction)?  
   **Plan default:** HTTP v1; TLS as follow-up if needed.

5. **Multiple libraries / multiple hosts** — v1 supports **one active remote host** at a time; enough?  
   **Plan default:** one remote connection.

---

## 9. Approval

Plan only. Implementation waits on Jason’s review of this docs PR (merge or noted exceptions to §8).

**Code PR checklist** (from `docs/PLAN.md`):

- [ ] Failing tests first
- [ ] `npm run test:unit` and Rust lib tests green
- [ ] Graph-coverage on new/changed code; gaps closed
- [ ] `/review-bugbot` or documented manual review
- [ ] Windows CI green before merge
- [ ] Link `docs/plans/USER-SETUP-lan-library-client.md` from implementation PRs (add that file in PR 6)

---

## Plan-PR review notes

`/review-bugbot` is not required for docs-only plan PRs; manual review against `main` tree:

- Verified paths against `src-tauri/src/commands/runtime.rs`, `settings.rs`, `db/schema.rs`, `mcp/server.rs`, `mcp/security.rs`, `commands/open.rs`, `printers/*`, `tauri.conf.json`, and `.github/workflows/ci.yml`.
- No production code in this PR.
- TDD and graph-coverage apply to **implementation** PRs only, not this document.