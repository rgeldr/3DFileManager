# LAN library client — browse and update a host library from another PC

Planning only. No application code in this change.

**Goal.** Install the **same** Windows app (Tauri 2 NSIS installer) on a **client** machine so it can browse, **upload**, and edit metadata on the 3D file library whose **files and catalog** live on a **host** machine. Traffic stays on the **home LAN or a VPN**. The library is not published on the public internet. Connecting should be as close as possible to: find the host, click it, approve on the host.

**Jason’s original request (verbatim).** “Can you create a plan to update the 3dfile library, I want to be able to install the app on a client machine, and have it pull the files across the local network (and only the local network) it needs to be as simple as possible to connect the client”

**Jason’s later decisions (verbatim).** “Change #1 to allow the client to upload files, and edit the tags, maker, and print status. Change #3 to include a VPN connection in allowing clients, the rest of the defaults work.”

**Assumptions.**

- One host serves **one** library at a time (the host’s configured `libraryRoot` + its `library.db`). Multiple paired clients may read and write in v1.
- **Maker** in Jason’s decision is the app’s **Creator** field (`files.creator`). There is no separate maker or manufacturer column.
- Home Ethernet/Wi-Fi and VPN paths are allowed. Public internet addresses are refused. No UPnP, no relay, no cloud hop.
- Deletes, renames, moves, folder-tree edits, rescans, and library-root changes stay **host-only**, except folders that the existing import creates while unpacking an uploaded archive or folder.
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
| **Thumbnails** | `{data_dir}/thumbs/{sha256}.png`; `files.thumb_status` in DB | `thumb_path()` in `src-tauri/src/db/rows.rs`; `hydrate_with_tags` in `src-tauri/src/db/listing.rs` |
| **Tags** | `tags`, `file_tags`, denormalized `files.tags_text` + FTS5 | `src-tauri/src/db/tags.rs` |
| **Creator (maker)** | `files.creator`. UI label **Creator**. Filter, inspector, and details column all use `creator` | `Inspector.tsx`, `App.tsx`, `db/listing.rs` |
| **Notes** | `files.notes`. Inspector save writes sort name, creator, notes, and folder together | `update_file` → `update_file_work` → `db.update_file_with` |
| **Print pipeline / Kanban** | `files.print_status` (`unprinted`, `want`, `queued`, `printing`, `printed`, `failed`); `print_events`; `get_print_queue_board` | `db/print_events.rs`, `commands/print.rs`, `PrintQueueDialog.tsx`, Inspector print status |
| **Library root** | User folder in `settings.json`. Listing builds `absolute_path` as `libraryRoot` + `stored_relpath` | `contained_library_file()` in `commands/open.rs` |
| **Import staging today** | `{data_dir}/tmp-import/` | `import/archive.rs` |
| **Printers** | `{data_dir}/printers.json` + Credential Manager. Per machine; not proxied in v1 | `printers/store.rs`, `printers/secret.rs` |

The catalog is not inside the library folder. A second install does not see the host library until this feature exists.

### 1.2 How reads work today

| Flow | Mechanism |
| --- | --- |
| **Catalog listing** | `bootstrap`, `list_files` → `query_files` → `src/api.ts` → `useLibrary.ts` |
| **Thumbnails (host)** | `commands/thumbs.rs`; `useThumbPump.ts` renders from local `absolutePath`; grid uses `convertFileSrc(file.thumbPath)` |
| **Preview** | `Viewer.tsx` `convertFileSrc(file.absolutePath)`; mesh cap **150 MB** |
| **Text preview** | `text_preview` — first **4 KB** |
| **Webview** | CSP blocks LAN `fetch`. Remote I/O stays in Rust behind `invoke`. |

Remote mode rewrites `absolute_path` and `thumb_path` to **client cache paths**. The client does not run the host thumbnail pump.

### 1.3 How writes work today

| User action | Command | Core | Remote v1 |
| --- | --- | --- | --- |
| **Add to library** | `import_paths` | `import_paths_work` → `import::import_paths`. Skips paths already inside `libraryRoot`. Directories keep relative structure. Archives unpack (`is_archive`). Collisions use `unique_file_path` after `sanitize_component`. Archive caps: **64 GB** declared, **100k** entries. | Client uploads bytes; host runs this same import on staged files. |
| **Import summary tags/creator** | `apply_bulk_meta` | After import, summary dialog saves creator and tags on new ids | Same dialog; remote command hits the host. |
| **Replace tags** | `set_tags` | `set_tags_work` | Allowed |
| **Add tags** | `add_tags_to_files`, `add_tags_under_folder` | tag merge | Allowed — existing tag UI |
| **Inspector save** | `update_file` | Writes `sort_name`, `creator`, `notes`, and maybe moves folder | Allowed only when sort name and folder are unchanged. Creator and notes may change. Rename or folder change returns the host-only error. |
| **Bulk creator** | `set_creator_under_folder`, `apply_bulk_meta` | Creator dialog | Allowed — this is editing the maker field |
| **Print status / Kanban** | `set_print_status` | `normalize_print_status`; Kanban drag and Inspector select | Allowed |
| **Log a print** | `log_print_event` | Appends history; updates status/count | Allowed so Inspector “Log print” works on the client |
| **Delete a print log row** | `delete_print_event` | Removes history and recalculates counts | **Host-only** (a delete) |
| **Delete / rename / move files, folder tree, rescan, library root, backup** | various | disk + catalog | **Host-only** |

### 1.4 Existing inbound network behavior

MCP binds **`127.0.0.1` only**, `POST /mcp`, default off. No library LAN server. No tray. `RunEvent::Exit` stops MCP via `stop_mcp_on_exit`.

### 1.5 Tests, CI, installer

Vitest 80%+; `cargo test --lib`; Rust floors in `scripts/rust-coverage.mjs`; Windows CI. Same current-user NSIS installer. Firewall prompt appears when the host first listens off loopback. The installer does not add a firewall rule.

---

## 2. Problem statement

A second Windows PC should use the host library: browse, pull files for preview/open, upload files, and edit tags, creator (maker), and print status, including the Kanban queue. VPN clients Jason allows must be able to connect. The library must not be reachable as a public internet service.

| Constraint | Design consequence |
| --- | --- |
| **Not a public service** | Refuse public IPv4. No port mapping or relay. Pairing + bearer token. |
| **LAN + VPN** | Ethernet, Wi-Fi, and VPN adapters. CGNAT `100.64.0.0/10` only on a VPN adapter (§3.4). |
| **Simple connect** | Discovery, client click, host **Allow**. Manual IPv4 if discovery fails. |
| **Same app** | Existing `invoke` commands; Rust talks to the host in remote mode. |

---

## 3. Recommended design (v1)

### 3.1 Roles

| Role | v1 behavior |
| --- | --- |
| **Host** | Opt-in **Share library on local network**. Listens while the app is open. Quit stops sharing. |
| **Client** | **Connect to library on network…** → host **Allow** → host is the catalog and file store until disconnect. |

A machine does not share and browse a remote library at the same time in v1.

### 3.2 What the client may change

Host `library.db` is authoritative. Paired clients may:

- Upload files and archives into a chosen host folder, then use the existing import summary to set creator and tags.
- Edit tags, including bulk tag actions the UI already has.
- Edit **Creator** (maker) and **notes**. Notes are included because Inspector save already writes creator and notes together. Sort name and folder stay unchanged on that save.
- Set print status from the Inspector, file actions, and the Kanban board.
- Log a print from the Inspector.

Host-only: delete files, delete print-history rows, rename, move files, folder create/rename/delete outside import, rescan, library-root changes, backup/restore.

Thumbnails are generated on the host and cached on the client. Downloaded files live under `{data_dir}/remote-cache/` until **Clear remote cache**. Clients reload after a refresh; v1 has no push channel. UI settings and printers stay per machine.

### 3.3 Transport and API

HTTP on the host with `tiny_http`. Do not expose MCP on the LAN.

| Topic | Choice |
| --- | --- |
| **Auth** | Bearer token after host **Allow**. Client stores it in Credential Manager. Host stores token hashes in `{data_dir}/lan-clients.json`. Every route except `GET /v1/health` and `POST /v1/pair` requires the token, including every upload step. |
| **Client HTTP** | `reqwest`, redirects disabled, IPv4 pinned after §3.4. |
| **Port** | **17341**. MCP stays **17340**. |

**Reads:** `GET /v1/bootstrap`, `/v1/files`, `/v1/files/{id}`, `/v1/folders`, `/v1/tags`, `/v1/print-queue`, `/v1/files/{id}/text-preview`, `/v1/files/{id}/print-events`, `/v1/thumbs/{sha256}`, `/v1/files/{id}/content`. File bytes open only by catalog id through `contained_library_file`. Thumb names must pass `is_sha256_hex`.

**Writes (token required):**

| Method | Path | Host work |
| --- | --- | --- |
| PUT | `/v1/files/{id}/tags` | `set_tags_work` |
| POST | `/v1/tags/add` | `add_tags_to_files` |
| POST | `/v1/folders/{id}/tags` | `add_tags_under_folder` |
| PATCH | `/v1/files/{id}/meta` | creator and/or notes only; same idea as MCP `update_file_meta` |
| POST | `/v1/meta/bulk` | `apply_bulk_meta` |
| POST | `/v1/folders/{id}/creator` | `set_creator_under_folder` |
| PUT | `/v1/files/{id}/print-status` | `set_print_status_work` |
| POST | `/v1/files/{id}/print-events` | `log_print_event_work` |
| POST | `/v1/imports` … | §3.6 |

Successful writes emit `library-changed` on the host.

**Remote `update_file`:** if the client changed only creator and/or notes, send `PATCH .../meta`. If sort name or folder changed, return “Rename and move stay on the host PC.”

### 3.4 Network rules (LAN + VPN)

**Allowed on Ethernet, Wi-Fi, or a VPN/tunnel adapter:**

- `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`
- `169.254.0.0/16`

**Allowed only when the local adapter is a VPN/tunnel** (WireGuard, OpenVPN, Wintun, Tailscale, and similar):

- `100.64.0.0/10` (CGNAT). Tailscale assigns addresses in this range. Many ISPs also put a home router’s WAN address in this range. Accepting `100.64.0.0/10` on ordinary Ethernet or Wi-Fi would treat that carrier path as local. v1 does not do that.

**Rejected:**

- Public IPv4, including `8.8.8.8`
- `100.64.0.0/10` on a non-VPN adapter
- Loopback in production (tests may bind `127.0.0.1`)
- Any IPv6 in v1, including Tailscale ULA. A Tailscale client uses the host’s **IPv4** `100.x` address.
- VPN products that assign addresses outside RFC 1918 and `100.64.0.0/10` (for example some Hamachi `25.x` setups) are not accepted in v1.

IPv4-mapped IPv6 is classified by the embedded IPv4 address.

| Side | Rule |
| --- | --- |
| **Host listen** | `0.0.0.0:{port}`. Bind address is not the security check. |
| **Host accept** | Peer and local addresses must pass the table. Local adapter must be Ethernet, Wi-Fi, or VPN/tunnel. Other virtual adapters (Hyper-V, WSL, VirtualBox host-only) are dropped. |
| **Host advertise** | Share panel lists allowed IPv4 addresses, including the VPN address, plus port 17341. |
| **Client connect** | IPv4 only. Refuse public addresses and mixed public+private DNS answers. Pin one allowed address. Route must leave by Ethernet, Wi-Fi, or VPN. No redirects. |
| **Internet** | No UPnP/NAT-PMP, no relay. Pairing is still required on a VPN. |

**What Jason should know.** Allowing VPN clients means the library is reachable by anyone who can route to the host’s VPN address **and** who is approved (or who holds a token). That is wider than one home LAN. It is still not a public listener: public IPs are refused, and the app does not open the router. `100.64.0.0/10` is accepted only on the VPN adapter so a carrier-grade WAN address is not treated as the local network.

mDNS often does not cross a VPN. The share panel’s IPv4 address is the normal VPN connect path. The client user can type that address; nothing else is required beyond host Allow.

### 3.5 Connecting (locked)

Discovery → client clicks the host → host **Allow** or **Deny**. No typed code.

| Step | User action |
| --- | --- |
| Host | Turn on sharing |
| Client | Pick the discovered host, or type the IPv4 shown on the host |
| Host | “Allow **CLIENT-PC** (address) to use this library?” |
| Later | Saved token reconnects. **Forget** revokes it. |

One pending request. Unanswered requests expire after two minutes.

### 3.6 Upload

Reuse **Add to library**. The client cannot pass its own disk paths to the host.

1. Client expands the selection the same way local import does (files, folders, archives).
2. `POST /v1/imports` with token, destination `folderId`, and the file list (`relativePath`, `totalBytes`). Host creates `{data_dir}/tmp-import/lan/{batchId}/`. Each relative path component is passed through `sanitize_component`. `..`, absolute paths, and empty names are rejected. Declared size over the cap is rejected before bytes are stored.
3. `PUT /v1/imports/{batchId}/files/...` streams the body to that staging path. The host counts bytes and stops if the count would exceed `totalBytes` or the cap. The staged file **keeps the original extension** so `import_paths` can still see `.zip` / `.7z` / `.stl`.
4. `POST /v1/imports/{batchId}/finish` checks every file arrived at its declared size, then calls **`import_paths_work`** on the staged paths with the destination folder. That reuses skip-unsupported, archive unpack, folder creation, duplicate handling, and `unique_file_path`. Staging is deleted after import. The JSON result is the same `ImportSummary` the UI already shows.
5. The existing summary dialog then calls `apply_bulk_meta` for creator and tags. No second metadata protocol.
6. Cancel or a failed size check deletes the staging folder and does **not** call import. A crash leaves staging under `tmp-import/lan/`; the next share start deletes leftover LAN staging folders.

**Why staging keeps the real name.** `import_paths` decides archive vs file from the path extension, and the catalog name comes from that file name. A staging file named only by upload id would import under the wrong name and would not unpack.

**Why staging is under app data.** `import_paths` skips any source path already inside `libraryRoot`. App data is normally outside the library. If a user pointed `libraryRoot` at the app data folder, LAN import would hit that same skip; the host share panel should refuse to share in that case.

| Risk | Mitigation |
| --- | --- |
| Unauthenticated upload | Token on start, PUT, finish, and cancel. |
| Path escape | Sanitized relative components only; import writes through existing library containment. |
| Collision | Staging uses a fresh batch folder. Library collisions use `unique_file_path`. |
| Partial upload | Finish requires exact byte counts. Otherwise staging is deleted and nothing is imported. |
| Size | Default **2 GiB per file** for a LAN upload. Local disk import has no separate per-file cap; the LAN cap exists because the body arrives from the network. Archives still hit the existing 64 GB / 100k unpack limits **after** the uploaded archive is within the per-file cap. A 2 GiB archive is the practical LAN limit in v1. |
| Memory | Stream to disk. Do not buffer the whole file. |
| Disk busy | Reuse the existing import/disk guard so a LAN import does not run beside a host import or rescan. |

2 GiB is a plan default, not a number Jason chose. It is listed in §8.1 only so he can change it.

### 3.7 Download, preview, open, drag

Unchanged from the previous plan revision: cache on demand, 150 MB mesh preview cap, host thumbnail worker stays on the host.

### 3.8 Security

HTTP plus bearer token (Jason). No TLS in v1. Anyone who can capture traffic on the LAN or VPN can read file bytes and the token. Pairing is host Allow. Writes need the token. Host-only commands fail on the client before a request is useful, and the host has no route for them.

### 3.9 Windows Firewall

- Current-user install. Setup does not add a firewall rule.
- The first time the host listens off loopback, Windows may show **Windows Security Alert** for `file-library.exe`.
- Allow **Private networks**. Leave **Public networks** unchecked unless the VPN’s Windows network profile is Public (below).
- **Cancel** leaves the app running and blocks clients until the app is allowed in Windows Firewall.
- If the home network profile is **Public**, a Private-only allow does not accept LAN clients. Set that network to Private.
- **VPN:** Windows often classifies a VPN connection as Public. A Private-only allow then blocks the VPN client even though the address rules allow it. The setup note should say: if the VPN client cannot connect, allow 3D File Library on the network profile Windows assigned to that VPN, or set that VPN network to Private. Do not turn the firewall off.
- Client outbound is usually allowed with no prompt.
- No tray. Quit stops sharing. Minimize does not.

### 3.10 MCP

Unchanged. Loopback only.

---

## 4. Alternatives considered

| Alternative | Why not v1 |
| --- | --- |
| Client cannot upload or edit | Rejected by Jason. |
| Typed pairing code | Rejected by Jason. Host Allow is the default that stands. |
| Block VPN | Rejected by Jason. |
| TLS in v1 | Rejected by Jason. HTTP + bearer stands. |
| Allow `100.64.0.0/10` on every adapter | Would treat some ISP CGNAT WAN paths as local. VPN-adapter-only keeps Tailscale working. |
| Custom importer for uploads | Existing `import_paths` already handles archives, collisions, and folders. |

---

## 5. Implementation plan

After this plan is approved. No `LibraryBackend` trait. Remote mode branches inside existing commands.

### PR 1 — Address rules and settings

`lan/addr.rs`: RFC 1918, link-local, `100.64.0.0/10` only with a VPN adapter flag, reject public and IPv6, unwrap IPv4-mapped addresses. Adapter class: Ethernet, Wi-Fi, VPN, or other. Settings for share and remote connection, with serde defaults.

### PR 2 — Host listener, pairing, reads

Listener, pair, Allow/Deny/Forget, bearer checks, GET routes, stop on `RunEvent::Exit`. Share panel lists LAN and VPN IPv4 addresses. Allow dialog says the client may use the library.

### PR 3 — Discovery, connect, remote reads

One discovery mechanism (mDNS, or UDP if Windows CI shows mDNS is unreliable). Manual IPv4 always available. Remote read commands rewrite cache paths.

### PR 4 — Download cache

Preview, open, and drag use the cache. Remote mode does not start the local thumbnail pump.

### PR 5 — Uploads and metadata writes

Host write routes and upload staging, then `import_paths_work`. Client remote branches for import, tags, creator, notes, print status, Kanban, and log print. Host-only commands return a clear error. Inspector, Creator dialog, import summary, and Print Queue keep calling the same `api.ts` functions.

### PR 6 — Setup note

`docs/plans/USER-SETUP-lan-library-client.md`: sharing, firewall (including VPN profile), Allow, manual IPv4, host must stay open, upload cap.

**Likely files:** `src-tauri/src/lan/*`, `settings.rs`, `lib.rs`, `commands/files.rs`, `commands/import_cmd.rs`, `commands/print.rs`, `src/api.ts`, `MenuBar.tsx`, connect/share dialogs, `useLibrary.ts`, `Inspector.tsx`, `PrintQueueDialog.tsx`, `ImportSummaryDialog.tsx`, `CreatorDialog.tsx`.

---

## 6. Test plan (implementation PRs only)

This docs PR adds no tests. Each implementation PR:

1. Lists cases, writes failing tests, and confirms they fail before implementation.
2. Unit-tests every new and changed function.
3. Keeps `npm run test:unit` at **80%+** statements, branches, functions, and lines.
4. Passes `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1` and does not regress Rust coverage floors.
5. Runs graph coverage and closes gaps in new and changed symbols:

```bash
node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"
```

`TEMP` must be writable (`/tmp` if unset). Report ratios, gaps, and blast radius in the PR. Static linkage is not executed coverage.

6. Runs `/review-bugbot` and fixes findings, or records a manual review if Bugbot is unavailable.
7. Windows CI must be green.

### 6.1 Rust

| # | Case |
| --- | --- |
| 1 | RFC 1918 and `169.254.1.1` allowed on Ethernet/Wi-Fi |
| 2 | `100.64.0.1` allowed only when the adapter is VPN; rejected on Ethernet |
| 3 | `8.8.8.8`, loopback in production rules, and IPv6 rejected; `::ffff:192.168.1.10` follows IPv4 rules |
| 4 | Accept path drops a non-VPN, non-LAN adapter |
| 5 | Write and upload routes without a token return `401` |
| 6 | `PATCH` meta changes `creator` and leaves `sort_name` and folder unchanged |
| 7 | Invalid print status rejected; Kanban status `queued` accepted |
| 8 | Upload rejects `..` in a relative path and a body larger than the declared size |
| 9 | Finish with a short file imports nothing and deletes staging |
| 10 | Finish imports a staged `.zip` through `import_paths`; a colliding name gets `unique_file_path`; result stays under `libraryRoot` |
| 11 | Staged file keeps its extension |
| 12 | Host has no delete/rename/rescan LAN route |

### 6.2 Vitest

| # | Case |
| --- | --- |
| 1 | Connect dialog lists a host and connects with no code field |
| 2 | Manual IPv4 field is available |
| 3 | Allow dialog shows client name and address |
| 4 | Remote Inspector save sends creator and notes, and blocks a sort-name change |
| 5 | Print queue drag calls `setPrintStatus` in remote mode |
| 6 | Remote Add to library uploads, then the summary dialog can save creator and tags |
| 7 | `api.ts` still uses `invoke` only |

### 6.3 Manual

| # | Scenario |
| --- | --- |
| 1 | Client uploads an STL, sets Creator, tags it, and moves its Kanban card; host shows the same |
| 2 | Client uploads a zip; host library gets the unpacked files |
| 3 | VPN: client connects with the host VPN IPv4, uploads, and edits a tag |
| 4 | Public IPv4 is refused |
| 5 | Deny, Forget, and host quit |
| 6 | Firewall Public profile blocks until the profile used by that connection is allowed or set Private |

---

## 7. Risks

| Risk | Mitigation |
| --- | --- |
| Two clients edit the same file | Last write wins, same as two windows on the host today. |
| VPN discovery fails | Share panel shows the VPN IPv4 address. |
| VPN firewall profile is Public | Setup note in §3.9. |
| `100.64.0.0/10` on a VPN is reachable beyond the house | Pairing and token still required. Documented in §3.4. |
| Large upload | 2 GiB cap, streamed to disk, cancel deletes staging. |
| HTTP cleartext | Jason accepted. Setup note says so. |
| Import vs rescan | Existing disk/import guard. |

---

## 8. Design decisions — locked (Jason, Dec 2026)

| # | Topic | Decision |
| --- | --- | --- |
| 1 | **Client writes** | Upload files. Edit tags, **Creator** (maker), and print status, including Kanban. Notes travel with the existing Inspector save. |
| 2 | **Pairing** | Host **Allow**. No typed code. |
| 3 | **VPN** | VPN clients allowed. Public internet addresses refused. No port mapping or relay. |
| 4 | **Transport** | HTTP + bearer token. No TLS in v1. |
| 5 | **Host lifetime** | Sharing stops when the host app quits. |

### 8.1 Still worth a word from Jason (defaults apply if he says nothing)

| Topic | Default in this plan |
| --- | --- |
| LAN upload cap | **2 GiB per file**, because the bytes come over the network. Local import is not newly capped. |
| `100.64.0.0/10` | Allowed **only on a VPN adapter**, so Tailscale works and an ISP CGNAT WAN address is not treated as local. |

No other open design questions. Implementation waits on approval of this plan.

---

## 9. Approval

**Implementation PR checklist:** failing tests first; unit tests for new and changed code; Vitest 80%+; graph-coverage gaps closed; `/review-bugbot`; Windows CI green; link the setup note.

---

## Plan-PR review notes

- Maker maps to **Creator** / `files.creator`. No separate maker field exists.
- Upload must stage the real filename and extension, then call `import_paths_work`. Import summary still uses `apply_bulk_meta`.
- `delete_print_event` stays host-only. Kanban uses `set_print_status`.
- VPN allowed. `100.64.0.0/10` accepted only on VPN adapters.
- `/review-bugbot` is not runnable here. This docs PR has no Bugbot comments. Review was manual.
- TDD and graph-coverage apply to implementation PRs, not this plan.
