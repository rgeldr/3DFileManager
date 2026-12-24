# LAN library client — browse a host library from another PC

Planning only. No application code in this change.

**Goal.** Install the **same** Windows app (Tauri 2 NSIS installer) on a **client** machine so it can browse and use the 3D file library whose **files and catalog** live on a **host** machine, over the **local network only**. Connecting should be as close as possible to: find the host, click it, approve on the host.

**Jason’s request (verbatim).** “Can you create a plan to update the 3dfile library, I want to be able to install the app on a client machine, and have it pull the files across the local network (and only the local network) it needs to be as simple as possible to connect the client”

**Assumptions.**

- One host serves **one** library at a time (the host’s configured `libraryRoot` + its `library.db`). Multiple clients may connect read-only in v1.
- “Only the local network” means a private or link-local address whose Windows route leaves through Ethernet or Wi-Fi. A VPN, tunnel, or public address is not local, even when the address itself is in a private range.
- No internet relay, cloud sync, port mapping, or WAN exposure.
- Karpathy defaults: smallest design that meets the request; surgical diffs; state tradeoffs in §4 and §8.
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
| **Printer profiles** | `{data_dir}/printers.json`. Access codes and API keys in Windows Credential Manager, service `"3D File Library"` | `src-tauri/src/printers/store.rs`, `printers/secret.rs` |

A second PC installing the app today gets an **empty** catalog until the user picks a local `libraryRoot`. File bytes and metadata are **not** shared. The catalog is **not** inside the library folder, so pointing a client at a network copy of `libraryRoot` would not bring tags, print status, or thumbnails with it.

Backup (`src-tauri/src/backup.rs`) copies the library tree, `library.db`, `settings.json`, and `printers.json`. It excludes `thumbs`, `debug.log`, `tmp-import`, and Credential Manager secrets.

### 1.2 How the UI reads files, thumbs, and previews

| Flow | Mechanism |
| --- | --- |
| **Catalog listing** | Tauri commands (`bootstrap`, `list_files`, folder APIs) → `src/api.ts` → `useLibrary.ts`. `list_files` goes through `query_files` in `commands/files.rs` and `AppDb::query_files` in `db/listing.rs`. |
| **Thumbnails on the host** | Rust queue in `commands/thumbs.rs` (`next_thumbnail`, `save_rendered_thumb`). Mesh jobs expose a local `absolutePath`. `useThumbPump.ts` calls `convertFileSrc(job.absolutePath)` and `renderMeshStill`. The grid displays `convertFileSrc(file.thumbPath)` in `FileGrid.tsx`. |
| **Mesh / image preview** | `Viewer.tsx` uses `convertFileSrc(file.absolutePath)` for meshes and images, and `convertFileSrc(file.thumbPath)` as a fallback image. Mesh preview is capped at **150 MB** (`LIMIT` in `Viewer.tsx`). The same 150 MB cap is used when classifying mesh thumbnail jobs. |
| **Text preview** | Command `text_preview` reads the first **4 KB** (`TEXT_PREVIEW_BYTES` in `commands/open.rs`). |
| **Open / drag** | `open_in_default_app`, `open_in_program`, `prepare_drag_paths` operate on a local path resolved from the catalog id. |
| **Asset protocol** | Enabled in `tauri.conf.json`. Startup allows the library root and `{data_dir}/thumbs` via `allow_asset_scope` in `lib.rs`. |
| **Webview network** | CSP `connect-src` is `'self' ipc: http://ipc.localhost asset: http://asset.localhost https://asset.localhost`. The React UI **cannot** `fetch` a LAN URL. All LAN I/O must stay in Rust, behind the existing `invoke` commands. |
| **Path safety** | `contained_library_file` canonicalizes and requires the result to stay under the library root and to be a file. |

**Implication.** A LAN client cannot use the host’s `absolutePath` or `thumbPath`. Those strings are paths on the host disk. Remote mode must return **client-local cache paths** in those same fields so `FileGrid`, `Viewer`, open, and drag keep calling `convertFileSrc` unchanged. The client must **not** run the host thumbnail pump against remote paths.

### 1.3 Existing network behavior

| Direction | What exists | Bind / scope |
| --- | --- | --- |
| **Inbound** | Optional MCP server (`tiny_http`) | **`127.0.0.1` only** — `serve_loopback` in `mcp/server.rs` binds `("127.0.0.1", port)` and refuses a non-loopback address. `POST /mcp` only. `accept_loopback_host` / `accept_origin` in `mcp/security.rs`. Default **off**. |
| **Inbound** | Vite dev server | `localhost:1420` (`vite.config.ts`, `tauri.conf.json` `devUrl`). Dev only. |
| **Outbound** | Moonraker HTTP + WebSocket; Bambu MQTT over TLS; TCP probe | User-entered printer host. `reqwest` is already a dependency. |
| **Outbound** | App updater | HTTPS to GitHub Releases. |

There is **no** library file server, mDNS, or catalog replication. MCP tools can **read and write** tags, creator, notes, and print status. That write surface is why MCP stays on loopback and is the wrong wire protocol to publish on the LAN.

The app has **no tray icon**. Closing the last window quits the process. Sharing can last only while the host app is open.

### 1.4 Tests and CI

- Rust: `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1`
- Frontend: `npm run test:unit` (Vitest; statement/branch/function/line thresholds **80%** in `vitest.config.ts`)
- Rust coverage floors: `scripts/rust-coverage.mjs` (regions **81.7%**, functions **59.7%**, lines **82.0%**). Do not regress.
- CI: `.github/workflows/ci.yml` on `windows-latest` (Tauri `--no-bundle`, `RUSTFLAGS=-D warnings` lib build, `npm test`, Vitest, `cargo test`)
- Network tests today bind loopback only (`mcp/tests_mcp.rs`, `printers/moonraker_client.rs`)

### 1.5 Installer

- NSIS, current-user install: `tauri.conf.json` → `bundle.targets: ["nsis"]`, `installMode: "currentUser"`
- Template: `src-tauri/windows/installer.nsi`
- Release asset name: `3D.File.Library_<version>_x64-setup.exe`
- Same installer for host and client. Host vs client is a runtime setting, not a second package.
- Current-user install is **not** elevated. The app cannot silently add a Windows Firewall rule.

---

## 2. Problem statement

Jason wants a **second Windows PC** to run 3D File Library and **see the same files and metadata** as the PC where the library already lives, without copying the whole tree up front and without exposing the library past the local network.

| Constraint | Design consequence |
| --- | --- |
| **Only local network** | Host accepts only LAN peers on LAN adapters. Client connects only to a LAN address reached through Ethernet or Wi-Fi. No cloud hop. |
| **As simple as possible to connect** | Discovery plus one click on the client, and one Allow click on the host. The client user types nothing when discovery works. Manual IPv4 is the fallback. |
| **Pull files across the network** | Fetch a file when preview, open, or drag needs it. Do not mirror the library in v1. |
| **Same app** | Host enables sharing. Client switches to remote mode. UI keeps using `src/api.ts` invoke calls; Rust chooses local disk or the remote host. |

---

## 3. Recommended design (v1)

### 3.1 Roles

| Role | User story | v1 behavior |
| --- | --- | --- |
| **Host** | “This PC has the library.” | Opt-in **Share library on local network**. The existing process listens while the app is open. Quitting the app stops sharing. |
| **Client** | “This PC browses that library.” | **Connect to library on network…** lists discovered hosts. After the host allows the client, remote mode uses the host as the catalog and file source until the user disconnects. |

Default mode on every machine stays **local library**. Remote mode is explicit. A machine does not share and browse a remote library at the same time in v1.

### 3.2 What is shared

| Data | v1 policy | Rationale |
| --- | --- | --- |
| **Folders, file rows, tags, search** | **Host `library.db` only.** Client queries the host. | The catalog already lives in host app data, not in `libraryRoot`. Copying `library.db` to the client would split tags and print status. |
| **Print status, print events, Kanban** | **Host only.** Client reads. | Same catalog. Writes need conflict rules this request does not ask for. |
| **Thumbnails** | Host keeps generating `{data_dir}/thumbs/{sha256}.png`. Client downloads a ready PNG into `{data_dir}/remote-cache/thumbs/{sha256}.png`. | Same content-addressed names. Client does not render host meshes for thumbnails. |
| **3D file bytes** | Fetched on demand into `{data_dir}/remote-cache/files/{id}/…` when preview, open, or drag needs a local file. | Matches “pull the files” without a full copy. |
| **UI settings** | Per machine (`theme`, grid, pane sizes). | These are not library data. |
| **Printers** | Per machine. | Printer monitoring is already a LAN client of the printer. v1 does not proxy it through the library host. |

**Read vs write (default): read-only client.** The client can browse, search, preview, open in a slicer, and drag out a staged copy. Import, delete, rename, tag edits, print-status changes, rescan, and library-root moves stay on the host. Remote-mode write commands return a clear “This library is read-only on this PC” error.

**Cache.** v1 keeps downloaded thumbs and opened files until the user chooses **Clear remote cache**. No background mirror and no LRU service in v1. If the disk fills, the failed download surfaces an error. A size cap can wait until real use shows it is needed.

**Refresh.** The client reloads the catalog when the user refreshes or reopens a view. v1 does not add a push channel. Host edits show up on the next client reload.

### 3.3 Transport

**Recommendation:** a small **read-only HTTP API** on the host, implemented with `tiny_http` (already used by MCP). Do **not** bind MCP to the LAN.

| Topic | Choice |
| --- | --- |
| **Why a separate API** | MCP can change tags and print status, and it was built for loopback. LAN needs a read-only surface, pairing, and peer checks. Handlers call the same `AppDb` methods the Tauri commands already use (`query_files`, folder listing, `thumb_path`, `contained_library_file`). Do not extract a new shared framework first. |
| **Client HTTP** | Rust `reqwest` (already in `Cargo.toml`). Redirects **disabled**. The webview never talks to the host (CSP). |
| **Auth** | After the host allows a client, the host returns a random bearer token. The client stores it in Windows Credential Manager (`lan/{hostId}`), same pattern as printer secrets. Later requests send `Authorization: Bearer …`. Missing or unknown token → `401` and no catalog body. |
| **Endpoints (v1)** | `GET /v1/health` (no auth): protocol version and display name only. `POST /v1/pair`: ask to connect; no catalog data. `GET /v1/bootstrap`, `GET /v1/files`, `GET /v1/files/{id}`, `GET /v1/folders`, `GET /v1/tags`, `GET /v1/print-queue`, `GET /v1/thumbs/{sha256}`, `GET /v1/files/{id}/content`. File and thumb routes require the bearer token. |
| **File identity** | Content and preview routes take a catalog **id**. The host loads `stored_relpath` and opens it only through `contained_library_file`. The client never sends a host filesystem path. |
| **Port** | Default **17341**. MCP stays **17340**. |

Remote `FileRow` values replace `absolute_path` and `thumb_path` with paths under the client cache (thumb path only after that PNG is cached). Components keep using those fields.

### 3.4 LAN-only enforcement

Private-range checks alone are not enough. A VPN adapter often uses `10.0.0.0/8` or `192.168.0.0/16`, and a DNS name can resolve to a public address. v1 applies every check below.

**Allowed address (IPv4), used by both sides:**

- `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` (RFC 1918)
- `169.254.0.0/16` (link-local)

**Rejected:**

- Public IPv4, including `8.8.8.8`
- Loopback `127.0.0.0/8` in production (tests may bind `127.0.0.1` explicitly)
- CGNAT `100.64.0.0/10`
- Any IPv6 address. v1 is IPv4-only. Unique-local (`fc00::/7`) and IPv6 link-local (`fe80::/10`) are still rejected in v1 so the client cannot be steered onto an unchecked AAAA record. Global IPv6 is rejected for the same reason.
- IPv4-mapped IPv6 (`::ffff:x.x.x.x`): classify the embedded IPv4 address with the rules above. Do not treat the mapped form as automatically local.

| Layer | Host | Client |
| --- | --- | --- |
| **Listen** | One `tiny_http` listener on `0.0.0.0:{port}` so several LAN adapters work without one server object per NIC. The bind address is **not** the security boundary. | Does not listen. |
| **Accept** | Read the connection’s local address and peer address. Drop the connection unless **both** are allowed IPv4 addresses **and** the local address belongs to an **Ethernet or Wi-Fi** adapter. Drop peers that arrived on a tunnel, PPP, or other virtual adapter. | n/a |
| **Connect** | n/a | Resolve the chosen host to IPv4. Connect only if the address is allowed **and** the Windows route to it uses Ethernet or Wi-Fi. Pin that IP for the HTTP call. Do not follow redirects. A `3xx` is an error. |
| **Names** | Advertise only allowed IPv4 addresses of Ethernet/Wi-Fi adapters. | A `.local` or other name is accepted only after it resolves to one allowed IPv4 address that passes the route check. If resolution returns a public address, or both a LAN address and a public address, refuse. Manual entry is an IPv4 address, not a hostname. |
| **No relay** | No UPnP, no outbound library traffic, no cloud. | No proxy configuration for this feature. |
| **Firewall** | See §3.8. The firewall is a user-controlled extra, not the LAN check. | Outbound is usually already allowed. |

**Multiple NICs.** A PC with Ethernet and Wi-Fi on the home LAN can serve both, because both are Ethernet/Wi-Fi and both addresses are allowed. A PC with Wi-Fi plus a VPN serves Wi-Fi only. The VPN address is not advertised and connections that arrive on the VPN adapter are dropped.

**VPN.** If the only path to the host is a VPN, the client refuses. That is intentional for “only the local network.” If Jason wants VPN access, that is open question 3.

**Same subnet vs routed home LAN.** The route check allows a host on another private subnet when Windows still sends that traffic out Ethernet or Wi-Fi (a normal home router). It rejects a private address whose route leaves through a tunnel.

### 3.5 Connecting — simplest safe flow

**Recommendation: discovery, one click on the client, one Allow click on the host. The client user types nothing when discovery works.**

A 6-digit code is safer against a mistaken Allow click, but it makes the client user read a code on the host and type it. That is more friction than this request asks for. Host approval keeps an unpaired device from reading the library, and the host user sees the client’s computer name and LAN address before clicking Allow.

```mermaid
sequenceDiagram
  participant Host as Host app
  participant LAN as LAN discovery
  participant Client as Client app
  Host->>Host: Turn on Share library
  Host->>LAN: Advertise this library
  Client->>LAN: Look for libraries
  LAN-->>Client: Display name and LAN address
  Client->>Host: Ask to connect (computer name)
  Host->>Host: Show Allow / Deny
  Host-->>Client: Bearer token
  Client->>Client: Save token in Credential Manager
  Client->>Host: Read catalog, thumbs, and files
```

| Step | What the user does |
| --- | --- |
| **Host** | Turns on **Share library on local network**. Nothing else, until a client asks. |
| **Client** | Opens **Connect to library on network…**, clicks the host name. |
| **Host approval** | Sees “Allow **CLIENT-PC** (192.168.1.20) to read this library?” and clicks **Allow** or **Deny**. The window is brought forward if it was in the background. There is no tray, so the host app must be open. |
| **Later** | The saved token reconnects with no prompt. The host can **Forget** a client, which invalidates that token. |
| **Discovery fails** | Client user types the host **IPv4** address (shown on the host share panel). Port defaults to 17341. Then the same Allow click. |

**Compare:**

| Approach | Client types | Host does | Verdict |
| --- | --- | --- | --- |
| **Discovery + host Allow (default)** | Nothing | One Allow click | Simplest flow that still requires a person at the library PC. |
| **Discovery + 6-digit code** | Six digits, read off the host screen | Reads the code aloud or leaves it on screen | Extra typing. Use only if Jason rejects host approval. |
| **Manual IPv4 + host Allow (fallback)** | Host IPv4 | One Allow click | Needed when multicast discovery is blocked. |
| **IPv4 only, no discovery** | Host IPv4 every new PC | One Allow click | Fewer moving parts, worse everyday connect. Keep as fallback, not the default. |

**Discovery implementation.** Prefer DNS-SD / mDNS (`_3dflibrary._tcp`) with a small crate such as `mdns-sd`, advertising display name, port, and protocol version. If Windows CI shows mDNS is unreliable, fall back to a UDP broadcast on the LAN port that returns the same display name. Do not ship both in v1. The connect dialog always keeps the manual IPv4 field, so discovery failure does not block connecting.

**Pairing abuse.** Only one pending request is shown. A second request while one is pending is refused. The Allow dialog shows name and address. Deny drops the request. An unanswered request expires after two minutes.

### 3.6 Pulling a file onto the client

| Use | Behavior |
| --- | --- |
| **Grid thumbnail** | If the host row has a thumb, `GET /v1/thumbs/{sha256}` into the client thumb cache, then `thumb_path` points at that local PNG. If the host has no thumb yet, the grid shows the existing placeholder. |
| **Preview** | Download `GET /v1/files/{id}/content` into the client file cache, set `absolute_path` to that local file, then `Viewer` loads it with `convertFileSrc`. Keep the 150 MB mesh cap. |
| **Text preview** | Host still returns the first 4 KB. Client displays that text. No need to download the whole file for text preview. |
| **Open in default app or slicer** | Download the file to the cache if needed, then the existing open command uses the cache path. |
| **Drag out** | Download first, then the existing drag staging uses the cache path. |
| **Host file changed** | Cache key includes catalog id and `sha256` (or mtime + size if hash is still empty). A changed hash downloads again. |

The host thumbnail worker stays on the host. The client does not call `next_thumbnail` for remote files.

### 3.7 Security on the LAN

| Threat | Mitigation |
| --- | --- |
| Another device on the Wi-Fi lists the library | Catalog, thumb, and file routes require a token issued only after Allow. |
| User clicks Allow for the wrong PC | Dialog shows computer name and IPv4 address. Only one request at a time. |
| Token copied from `settings.json` | Token lives in Credential Manager. Host stores a hash of the token, not the token, in `{data_dir}/lan-clients.json`. |
| Path escape | File bytes are opened only by catalog id through `contained_library_file`. Thumb names must be 64 hex characters (`is_sha256_hex` already exists for MCP). |
| Redirect or DNS off the LAN | Client pins a checked IPv4 address and does not follow redirects. |
| Browser on the LAN | No CORS headers. This API is for the desktop client, not a web page. |
| Cleartext on the LAN | v1 uses HTTP plus the bearer token. Anyone who can already capture home-LAN traffic could see file bytes. TLS is open question 4. |

Host share panel copy: sharing lets a PC you approve read this library while this app is open. It does not publish the library to the internet.

### 3.8 Windows

| Topic | What actually happens |
| --- | --- |
| **Installer** | Same current-user NSIS installer. No admin prompt at install, and no firewall rule is created by setup. |
| **When the prompt appears** | The first time the host process listens on a non-loopback port, Windows may show **Windows Security Alert**: “Windows Defender Firewall has blocked some features of this app.” This is tied to `file-library.exe`, not to the installer. |
| **What the user should click** | Check **Private networks**, leave **Public networks** unchecked, click **Allow**. |
| **If the user clicks Cancel** | The app keeps running. Windows blocks inbound connections. Clients cannot connect until the user allows the app under Windows Security → Firewall → Allow an app. |
| **Public network profile** | If Windows has classified the current network as **Public**, a Private-only allow does **not** accept LAN clients. The user sets that network to **Private** in Windows network settings. The plan does not tell anyone to allow Public networks or to turn the firewall off. |
| **Client PC** | Outbound connections are allowed by default. A client usually sees no firewall prompt. |
| **Discovery and the firewall** | mDNS uses UDP 5353. On a Private network, Windows often allows this when Network Discovery is on. If the host list stays empty, use the IPv4 fallback. |
| **Host must stay open** | No tray and no service. Quit stops the listener. Minimize keeps it running. |
| **Sleep** | If the host sleeps, the client shows that the library is offline and reconnects when the host is back. |

### 3.9 MCP stays as it is

MCP remains loopback-only, default off, port 17340. LAN sharing does not change MCP bind, auth, or tools. The two features can be enabled independently.

---

## 4. Alternatives considered

| Alternative | Why it is not the v1 default |
| --- | --- |
| **Copy the whole library to each client** | Slow first connect, stale copies, and two catalogs. The request is to pull files across the network. |
| **Windows file share of `libraryRoot` only** | The client would see files without the host catalog, tags, thumbnails, or print status. SQLite on a share is a poor fit for `library.db`. |
| **Read-write client** | Needs conflict handling for tags and print status. Larger than “browse and use.” |
| **Typed pairing code as the default** | Works, but the client user has to read and type a code. Host Allow is fewer steps. |
| **Publish MCP on the LAN** | MCP can write metadata and was limited to loopback on purpose. |

---

## 5. Implementation plan

Start only after Jason approves this plan. Each step is one implementation PR. Version bump only through `npm run version:bump` when a user-visible feature ships.

Do **not** introduce a `LibraryBackend` trait in v1. Remote mode is a branch inside the existing read commands: local `AppDb`, or the remote client. Write commands in remote mode return the read-only error.

### PR 1 — LAN address checks and settings

| Item | Detail |
| --- | --- |
| **Rust** | `src-tauri/src/lan/addr.rs`: allowed IPv4, reject public / loopback / CGNAT / IPv6, unwrap IPv4-mapped IPv6. Adapter and route checks can land here or in PR 2 if the Windows API belongs next to the listener. |
| **Settings** | `lanShareEnabled` (default false), `lanSharePort` (default 17341), `libraryDisplayName`, `connectionMode` (`local` \| `remote`), `remoteHost`, `remotePort`. Serde defaults so existing `settings.json` still loads. |
| **Tests first** | Table tests for the address cases in §6.1. Settings round-trip, including an old JSON blob with none of the new fields. |
| **Files** | `settings.rs`, new `lan/addr.rs`, `lan/mod.rs`, `lib.rs` (`mod lan`), `src/types.ts` |

### PR 2 — Host listener, pairing, read-only routes

| Item | Detail |
| --- | --- |
| **Module** | `lan/server.rs`, `lan/pair.rs`, `lan/routes.rs` |
| **Lifecycle** | Start when sharing is on and `libraryRoot` is set. Stop when sharing is turned off. On process exit, stop the listener from the existing `RunEvent::Exit` hook in `lib.rs` (MCP already stops there via `stop_mcp_on_exit`). Surface bind errors in the share panel, same idea as MCP’s last error. |
| **Pairing** | `POST /v1/pair`, pending request event to the UI, Allow / Deny / Forget. Token hash in `lan-clients.json`. |
| **Routes** | Read-only catalog, thumb, and file content. Bearer required except health and pair. |
| **Tests first** | Loopback listener for CI. Address and adapter filter unit tests, including a fake “arrived on tunnel adapter” case. `401` without token. File route refuses a catalog row whose path escapes the root. Pair deny returns no token. |
| **UI** | Share toggle, display name, this PC’s LAN IPv4, pending Allow dialog, approved client list. |

### PR 3 — Find a host and connect

| Item | Detail |
| --- | --- |
| **Discovery** | Advertise while sharing. Client browse in the connect dialog. Manual IPv4 always available. |
| **Client** | Rust commands `list_lan_hosts`, `connect_remote_library`, `disconnect_remote_library`. `reqwest` with redirects disabled and the §3.4 checks before connect. |
| **Read commands** | In remote mode, `bootstrap`, `list_files`, folder list, tags, print queue, and text preview call the host and rewrite paths to the client cache. |
| **UI** | **File → Connect to library on network…**, status text `Remote: {name}`, disconnect. |
| **Tests first** | Dialog lists a host and calls connect. Manual IPv4 is saved. Client refuses a public IP, a hostname that resolves off-LAN, and a redirect. Remote mode maps a host file row onto a cache path. |

### PR 4 — Download for preview, open, and drag

| Item | Detail |
| --- | --- |
| **Cache** | Download on preview, open, and drag. Add the cache directories to the asset protocol scope. |
| **Guard** | Remote mode does not start the local thumbnail pump. Write commands return the read-only error. |
| **Tests first** | Preview path is inside the cache dir. Open uses the cached file. A second preview with the same hash does not download again. Write command fails in remote mode. |

### PR 5 — Short user setup note

Add `docs/plans/USER-SETUP-lan-library-client.md`: turn on sharing, firewall Private allow, connect, Allow, IPv4 fallback, host must stay open. Link it from the implementation PR. Leave README and the wiki until Jason asks to fold the note in.

**Likely files:** `src-tauri/src/lib.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/lan/*`, `src-tauri/src/commands/files.rs`, `commands/library.rs`, `commands/open.rs`, `commands/thumbs.rs`, `commands/print.rs`, `src-tauri/Cargo.toml` (discovery crate only), `src/api.ts`, `src/types.ts`, `src/components/MenuBar.tsx`, new connect and share dialogs, `src/hooks/useLibrary.ts` only where remote errors must show. `capabilities/default.json` stays unchanged if the webview still uses only `invoke`.

---

## 6. Test plan (implementation PRs only)

This docs PR does not add tests. Each implementation PR follows `.cursor/rules/tdd-rules.mdc` and `docs/PLAN.md`:

1. List the cases in the PR, write the failing tests, and confirm they fail for the expected reason **before** implementation.
2. Unit-test every new and changed function.
3. `npm run test:unit` keeps Vitest at **80%+** statements, branches, functions, and lines.
4. `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1` passes. Do not regress `scripts/rust-coverage.mjs` floors.
5. After the diff exists, run graph coverage (`TEMP` must be writable; use `/tmp` if unset):

```bash
node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"
```

Add unit tests for gaps in new and changed symbols, run the command again, and confirm those gaps are closed. Put coverage ratios, remaining gaps, and blast radius in the implementation PR description. Static test linkage is not executed coverage.

6. Run `/review-bugbot` on the implementation PR and fix the findings. If Bugbot is unavailable, record a manual review.
7. Windows CI (`.github/workflows/ci.yml`) must be green.

### 6.1 Rust

| # | Case | Where |
| --- | --- | --- |
| 1 | `192.168.1.10`, `10.0.0.2`, `172.16.0.1`, `169.254.1.1` allowed | `lan/addr.rs` |
| 2 | `8.8.8.8`, `127.0.0.1`, `100.64.0.1`, `::1`, `fd00::1`, `fe80::1`, `2001:db8::1` rejected | `lan/addr.rs` |
| 3 | `::ffff:192.168.1.10` allowed; `::ffff:8.8.8.8` rejected | `lan/addr.rs` |
| 4 | Connection whose local adapter is a tunnel is dropped even if both addresses are RFC 1918 | `lan/server.rs` |
| 5 | `/v1/files` without a bearer token returns `401` and no file names | `lan/routes.rs` |
| 6 | File content uses catalog id and `contained_library_file`; `..` in `stored_relpath` is refused | `lan/routes.rs` |
| 7 | Thumb route rejects a name that is not 64 hex characters | `lan/routes.rs` |
| 8 | Deny pairing returns no token; Forget makes the old token fail | `lan/pair.rs` |
| 9 | Listener does not start when `libraryRoot` is unset | `lan/server.rs` |
| 10 | Client refuses a public IP, a redirect, and a name that resolves to a public address | remote client tests |
| 11 | Sharing off, or app exit, stops the listener | `lan/server.rs` |

CI may bind the test server to `127.0.0.1`. Production pairing and catalog checks still use the LAN rules above. Loopback is a test bind, not a supported client target.

### 6.2 Vitest

| # | Case |
| --- | --- |
| 1 | Connect dialog shows a discovered host and connects on click, with no code field |
| 2 | Manual IPv4 fallback is available when the list is empty |
| 3 | Host Allow dialog shows client name and address; Deny calls the deny command |
| 4 | Remote mode shows the host display name and the read-only state |
| 5 | `api.ts` still uses `invoke`; no LAN `fetch` from the UI |

### 6.3 Manual check on two Windows PCs

| # | Scenario |
| --- | --- |
| 1 | Host enables sharing, allows Private networks on the firewall prompt, client discovers the host, host clicks Allow, client sees folders and thumbnails |
| 2 | Client opens an STL in the associated app and drags a file out |
| 3 | Discovery blocked: client connects by typing the IPv4 address shown on the host |
| 4 | Host clicks Deny: client gets no library listing |
| 5 | Host network profile Public, firewall allowed for Private only: client cannot connect until the profile is Private |
| 6 | Firewall prompt cancelled: client cannot connect until the app is allowed |
| 7 | Host quits: client shows the library offline |
| 8 | Client pointed at a public IP is refused before any library request |

---

## 7. Risks

| Risk | Mitigation |
| --- | --- |
| Multicast discovery blocked | Manual IPv4 fallback. Choose mDNS or UDP broadcast from a Windows CI result, not both. |
| Firewall prompt cancelled or network marked Public | Share panel says what to click. Setup note repeats it. |
| Large preview over Wi-Fi | Keep the 150 MB mesh cap. Show download progress on preview and open. |
| SQLite lock during a download | Read the catalog row, release the DB lock, then stream the file. Do not hold `AppDb` while sending bytes. |
| Cache fills the disk | Clear-cache command. Failed write shows an error. |
| Scope creep | v1 stays read-only, IPv4, one remote host, no VPN, no TLS. |

---

## 8. Open questions for Jason

These change the design. Defaults apply unless Jason says otherwise.

1. **Read-only client.** Default: the client can browse, preview, open, and drag, and cannot change tags, print status, or files. Should the client also edit tags or print status in v1?
2. **Host approval vs typed code.** Default: client clicks the host, host clicks Allow, client types nothing. Prefer a 6-digit code typed on the client instead?
3. **VPN.** Default: a route through a VPN or tunnel is not the local network, even if the address is private. Should a VPN count as local?
4. **HTTP on the LAN.** Default: HTTP plus a bearer token, because TLS certificates are awkward on a home LAN. Require TLS in v1?
5. **Host app must stay open.** Default: yes. Sharing stops when the host app quits. A background service is out of v1.

---

## 9. Approval

Plan only. Implementation waits on Jason’s review of this docs PR.

**Implementation PR checklist** (`docs/PLAN.md`):

- [ ] Failing tests first
- [ ] Unit tests for new and changed code; Vitest 80%+; Rust coverage floors not reduced
- [ ] Graph-coverage on new and changed code; gaps closed
- [ ] `/review-bugbot` findings fixed, or manual review recorded
- [ ] Windows CI green
- [ ] Link `docs/plans/USER-SETUP-lan-library-client.md` from the implementation PRs

---

## Plan-PR review notes

`/review-bugbot` is not available as a runnable command in this environment, and this docs PR had no Bugbot review comments. Manual review against the tree found and corrected:

- MCP is loopback `POST /mcp` JSON-RPC, not a LAN or Streamable-HTTP library server. Schema `user_version` is **5**. Text preview is 4 KB. Mesh preview and mesh thumb jobs use a 150 MB cap.
- The webview CSP cannot call a LAN URL, so the client must use Rust `reqwest` and keep `src/api.ts` on `invoke`.
- The app has no tray. The earlier “tray keeps sharing alive” claim was wrong.
- LAN-only needs more than RFC 1918: VPN adapters, several NICs, IPv6, DNS answers, IPv4-mapped addresses, and redirects.
- Default connect is discovery plus host Allow, not a typed 6-digit code.
- Windows Firewall: current-user install cannot add the rule; the prompt appears when the host starts listening; Private allow does not help if the network profile is Public; Cancel blocks clients.
- This PR changes documentation only. TDD and graph-coverage apply to later implementation PRs, not to this plan.
- Graph coverage was run on this docs branch for the repository rule. The diff adds no TypeScript or Rust symbols, so there are no new coverage gaps to close. Static linkage is not executed coverage. Repo-wide ratios from that run: node 1123/1265 direct (88.8%), edge 7248/8466 (85.6%). Blast radius for the docs diff is empty.
