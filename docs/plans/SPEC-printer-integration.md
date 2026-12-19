# Printer integration — Bambu Lab A1 + Elegoo Centauri Carbon (Klipper/Moonraker)

Planning only. **No application code in this document.** Target printers:

| Printer | Backend | Notes |
| --- | --- | --- |
| **Bambu Lab A1** | `BambuLanBackend` | Micro Swiss HF 0.4 mm nozzle is profile metadata only. It does not change LAN APIs. Model id on SSDP is `N2S`. |
| **Elegoo Centauri Carbon** | `MoonrakerBackend` | **Custom Klipper + Moonraker only.** Stock Elegoo firmware is a different protocol and is out of scope. The Centauri Carbon is an FDM printer. |

**Scope:** phased LAN integration from live monitoring and print-lifecycle updates through file upload and remote print control. Baseline is `main` as of Dec 2026: Tauri 2, React 19, SQLite `library.db`, schema `user_version` **4**.

This revision corrects protocol details against the catalog code and published LAN / Moonraker behavior. See §11.

---

## 1. Current architecture (baseline)

### 1.1 Stack and boundaries

| Layer | Role | Key locations |
| --- | --- | --- |
| **Frontend** | Browse, tag, preview, invoke Rust commands | `src/App.tsx`, `src/api.ts`, `src/hooks/useLibrary.ts` |
| **Tauri commands** | Disk/DB work on a blocking pool; emit events | `src-tauri/src/lib.rs` (`invoke_handler`), `src-tauri/src/commands/*.rs` |
| **SQLite catalog** | Folders, files, tags, FTS. Current `user_version` is **4** | `src-tauri/src/db/schema.rs`, `library.db` in the app data dir |
| **Settings (JSON)** | UI prefs, external programs, downloads folder | `src-tauri/src/settings.rs` → `settings.json` |
| **Cross-window refresh** | `library-changed` | `src-tauri/src/library_events.rs`, `src/lib/libraryChanged.ts`, `src/hooks/useLibraryChanged.ts` |
| **Backup** | Vacuums the whole catalog DB plus `settings.json` and library files | `src-tauri/src/backup.rs` (`VACUUM INTO` of `library.db`) |

`src-tauri/Cargo.toml` has no MQTT, HTTP client, WebSocket, or keyring crate today. Printer work adds those crates and long-lived tasks on Tauri’s Tokio runtime.

`LibraryChangeKind` today is only `files | folders | tags | settings | all`. The TypeScript union and `mergeLibraryChangeKinds` in `src/lib/libraryChanged.ts` must be updated in the same PR that adds a new kind. Until that lands, lifecycle writes should emit `files` so existing listeners refresh.

### 1.2 Open / slice workflows today

| User action | Mechanism | File types |
| --- | --- | --- |
| **Open in default app** | `open_in_default_app` → OS association | Any library file |
| **Open in OrcaSlicer / Bambu Studio / …** | `open_in_program` → `launch_for_program` passes **one absolute path** | Models and projects the slicer can open |
| **Drag to slicer** | `prepare_drag_paths` / drag-out staging | Same |
| **Embedded preview** | `preview.rs` gcode/bgcode thumbnails; mesh preview in `Viewer.tsx` | `gcode`, `bgcode`, meshes, `3mf` |

**Model vs machine-ready.** The catalog stores `files.ext` from `names::extension_of`, which is `Path::extension()` — the **last** suffix only. `benchy.gcode.3mf` is catalogued as `3mf`, the same as a model `benchy.3mf`. Eligibility for “Send to printer” must inspect the **original filename** and, for `.3mf`, the archive contents. The `ext` column alone is not enough.

| Category | How to recognize it | Role |
| --- | --- | --- |
| **Model / project** | `.stl`, `.obj`, `.step`, and a `.3mf` whose zip has **no** `Metadata/plate_N.gcode` | Input to OrcaSlicer or Bambu Studio. The app does **not** slice. |
| **Machine-ready** | `.gcode`; a `.3mf` / `.gcode.3mf` whose zip contains `Metadata/plate_N.gcode` | Upload and start on the matching printer. |
| **Not an A1 or Klipper job** | `.bgcode` (Prusa binary gcode) | Library file only. Do not upload to the A1 or to Moonraker. |

Slicing stays in the external slicer via **Open in…** or drag. An in-app slicer is out of scope.

### 1.3 Print lifecycle on `main` today

`main` has **no** print lifecycle: no `Want` / `Queued` / `Printing` column and no print log. Printer automation depends on adding that catalog feature in the same epic, before or with Phase 1.

---

## 2. Capabilities and integration levels

### Phase 0 — Printer registry and credentials

**Goal:** Add, edit, and remove printer profiles. Secrets never land in `settings.json`, `library.db`, git, logs, or a library backup.

**Deliverables:**

- SQLite `printers` table. Non-secret fields only.
- **View → Printers…**: name, kind (`bambu_lan` or `moonraker`), host, ports, Bambu serial, Moonraker auth mode. Access code and API key go to the OS credential store.
- **Test connection**: Bambu MQTT subscribe + one `pushall`; Moonraker `GET /server/info` and `GET /printer/info`.
- Backup copies `library.db` in full, so the printers table **will** be in the backup. That is safe only because secrets are not in the DB. After restore on another PC, the UI asks the user to re-enter the access code or API key (Windows Credential Manager entries do not travel with the backup).

**Verify:** Connection test works on the LAN. A backup folder grep finds no access code or API key.

### Phase 1 — Live status and automatic print lifecycle

**Goal:** Show live printer state. When a job matches a library file, update that file’s lifecycle and append a print-log row.

#### 1.A Monitoring

Normalized `PrinterSnapshot` (times stored in **seconds** at the adapter edge):

| Field | Bambu A1 (MQTT, after merging deltas) | Moonraker |
| --- | --- | --- |
| Connection | MQTT TLS session alive and reports arriving | WebSocket identified and subscribed; `webhooks.state` |
| Machine state | Map `print.gcode_state`: `IDLE`→idle, `PREPARE`/`SLICING`/`RUNNING`→printing, `PAUSE`→paused, `FINISH`→finished, `FAILED`→failed | Map `print_stats.state`: `standby`, `printing`, `paused`, `complete`, `error`, `cancelled`. Also surface Klippy `webhooks.state` (`ready`, `startup`, `error`, `shutdown`) |
| Job name | `print.subtask_name`, else basename of `print.gcode_file` | `print_stats.filename` (path relative to the gcode folder) |
| Progress | `print.mc_percent` is **0–100** and time-based. It can advance during calibration while `layer_num` is still 0 | Prefer `display_status.progress` (**0.0–1.0**, from M73). If M73 is stale, Klipper falls back to `virtual_sdcard.progress` (**0.0–1.0**, **file-byte** position, not time) |
| Time remaining | `print.mc_remaining_time` is in **minutes**. Multiply by 60 once in the adapter | No firmware “remaining” field. `print_stats.print_duration` and `total_duration` are **elapsed seconds**. Estimate remaining only when progress is time-based (M73). Do not estimate from file-byte progress |
| Nozzle / bed | `nozzle_temper`, `nozzle_target_temper`, `bed_temper`, `bed_target_temper` | `extruder.temperature` / `target`, `heater_bed.temperature` / `target` |
| Chamber | A1 has no chamber sensor. Ignore a bogus `chamber_temper` if present | Optional `temperature_sensor` only if configured |
| Filament | If an AMS / AMS Lite is attached, parse `print.ams` trays (type, color). Otherwise external spool only | Optional Spoolman. Otherwise no automatic filament identity |
| Faults | `print.hms[]` and `print.print_error`. A user cancel is often `FAILED` with `print_error` `0x0300400C`, and an abort can also return to `IDLE` | `print_stats.state` `error` or `cancelled`, plus `print_stats.message` |

**UI, first monitoring PR:**

- Sidebar **Printers**: status, name, progress while printing.
- Inspector panel when a printer is selected.
- Optional badge on a file row when that file is linked to the active job.

**Events:** Tauri event `printer-status` (`printerId`, snapshot, `revision`), coalesced to at most 1 Hz per printer.

#### 1.B Print lifecycle

One current state per file. History lives in the log.

```
Want → Queued → Printing → Printed | Failed
```

| State | Meaning | Typical source |
| --- | --- | --- |
| **Want** | User intends to print | Manual |
| **Queued** | User marked it queued, or Phase 2 upload succeeded and the printer has not started | Manual or Phase 2 |
| **Printing** | Printer reports an active job matched to this file | Phase 1 monitor |
| **Printed** | Job finished successfully | `FINISH` / `complete` |
| **Failed** | Error. Cancel is stored as outcome `cancelled` in the log and status `Failed` on the file (see §8) | `FAILED` / `error` / `cancelled`, or abort back to `IDLE` with a new `print_error` |

**Schema.** Next migration is `user_version` **5**. Create `printers` **before** any table that references it. Do not ship a `print_log.printer_id` foreign key in a migration that runs before `printers` exists.

```sql
-- user_version 5, in this order
CREATE TABLE printers (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,              -- 'bambu_lan' | 'moonraker'
  host TEXT NOT NULL,
  mqtt_port INTEGER NOT NULL DEFAULT 8883,
  ftps_port INTEGER NOT NULL DEFAULT 990,
  moonraker_port INTEGER NOT NULL DEFAULT 7125,
  serial TEXT NOT NULL DEFAULT '', -- Bambu serial; case-sensitive
  api_username TEXT NOT NULL DEFAULT 'bblp',
  credential_key TEXT NOT NULL,    -- keyring entry name, never the secret
  cert_fingerprint TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1,
  profile_json TEXT NOT NULL DEFAULT '{}'
);

ALTER TABLE files ADD COLUMN print_status TEXT NOT NULL DEFAULT 'none';
ALTER TABLE files ADD COLUMN print_status_manual_until INTEGER NOT NULL DEFAULT 0;

CREATE TABLE print_log (
  id INTEGER PRIMARY KEY,
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  printer_id INTEGER REFERENCES printers(id) ON DELETE SET NULL,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  outcome TEXT NOT NULL,           -- 'printed' | 'failed' | 'cancelled'
  printer_job_name TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  filament_note TEXT NOT NULL DEFAULT ''
);

CREATE TABLE printer_jobs (
  id INTEGER PRIMARY KEY,
  printer_id INTEGER NOT NULL REFERENCES printers(id) ON DELETE CASCADE,
  file_id INTEGER REFERENCES files(id) ON DELETE SET NULL,
  external_job_key TEXT NOT NULL DEFAULT '',
  lifecycle_state TEXT NOT NULL,
  last_snapshot_json TEXT NOT NULL DEFAULT '{}',
  updated_at INTEGER NOT NULL
);
```

LAN Bambu prints often report `task_id` `"0"`. That value does **not** identify a job. `external_job_key` is `printer_id + job filename + observed start`, not `task_id` alone.

**Auto-lifecycle rules** (`PrintLifecycleService`):

1. On a stable transition into printing, resolve `file_id` by: (a) an existing `printer_jobs` link from a Phase 2 send, (b) case-insensitive basename match on `original_name` (and on the stem when the printer reports a name without extension), (c) if several files match, leave the job unlinked and ask the user. Do not fuzzy-match a single “close” name.
2. Set `print_status = 'printing'` and open a `print_log` row if this job key has no open row.
3. `FINISH` or `complete` → `printed`. `FAILED`, `error`, or `cancelled` → `failed`, with log outcome `cancelled` when the printer says the user cancelled.
4. If the printer returns to `IDLE` while a log row is open, treat that as failed/cancelled only when `print_error` or `hms` changed, or when the user cancelled in the app. A bare `IDLE` after a disconnect is not success.
5. Require the new state to hold for 3 seconds before writing. Tests inject the clock.
6. A manual edit sets `print_status_manual_until` to now+60s. Automation does not override during that window.

**Emit:** after a lifecycle write, emit `library-changed`. Use kind `files` until Rust and `src/lib/libraryChanged.ts` both know a new kind.

#### 1.C Phase 1 non-goals

- Upload or start on the A1. That is Phase 2 and needs Developer Mode on Authorization Control firmware.
- Klipper motion, heater, or macro control. Phase 1 is read-only. Pause/cancel wait for Phase 2.
- Stock Centauri firmware, resin printers, camera, cloud MQTT.

### Phase 2 — Upload sliced jobs and start / pause / cancel

**Goal:** From a machine-ready library file, pick a printer, upload if needed, start, and pause or cancel while the job runs.

#### 2.A File eligibility

| File | Bambu A1 | Moonraker / Klipper |
| --- | --- | --- |
| `.gcode` | FTPS upload, then MQTT `print.gcode_file` with the on-printer path. Confirm on hardware; some A-series builds prefer a sliced `.3mf` | `POST /server/files/upload` then `POST /printer/print/start` |
| Sliced `.3mf` or `.gcode.3mf` (zip contains `Metadata/plate_N.gcode`) | Preferred A1 job. FTPS upload, then MQTT `print.project_file` with `param` = `Metadata/plate_N.gcode` | Reject. Klipper prints gcode, not a Bambu project archive |
| Model `.3mf` (no plate gcode) or `.stl` / `.obj` | Reject: “Slice first in Bambu Studio or OrcaSlicer.” | Same |
| `.bgcode` | Reject. Prusa binary gcode is not an A1 format | Reject. Klipper expects text gcode |

**Handoff:**

1. Slice with the existing **Open in…** action (`bambu` or `orca`).
2. Save or import the sliced file into the library.
3. **Send to printer…** only when the file passes the table above.

Multi-plate projects: Phase 2 starts **plate 1** unless the send dialog lists plates found in the zip. Full plate picking can follow later.

#### 2.B Operations

| Operation | Bambu (Developer Mode) | Moonraker |
| --- | --- | --- |
| Upload | Implicit FTPS `:990`, user `bblp`, password = access code. See §3.3 | `POST /server/files/upload` multipart: `file`, `root=gcodes`, optional `path` (subdirectory), optional `checksum` (SHA-256 hex). Leave `print` false and start separately so a failed start is visible |
| Start sliced 3mf | `print.project_file`, `url` like `ftp:///<name>.gcode.3mf`, `param` `Metadata/plate_1.gcode`, boolean calibration flags, string ids | — |
| Start gcode | `print.gcode_file` with the printer path | `POST /printer/print/start?filename=<path relative to gcodes>` |
| Pause / resume / cancel | `print.pause`, `print.resume`, `print.stop` | `POST /printer/print/pause`, `/resume`, `/cancel` |
| Confirm | Watch the status stream. An MQTT publish is not proof the print started. A later `print_error` can still abort a start that looked accepted | HTTP `ok` means Klippy accepted the request. Confirm `print_stats.state` |

On success, link `printer_jobs.file_id` and set `queued` or `printing`.

There is no separate Bambu “print queue” in this spec. One active job per printer.

#### 2.C Phase 2 prerequisites

- **Bambu:** LAN access on, and **Developer Mode** on, for firmware that enforces Authorization Control. Phase 2 stays disabled until a control probe or a user confirmation says writes work. See §3.2.
- **Moonraker:** the app’s host is in `trusted_clients`, or requests send `X-Api-Key`, and the WebSocket calls `server.connection.identify`.
- Optional: skip re-upload when the printer already has the same name and size. Do not treat that as a hash match unless Moonraker `checksum` was verified.

### Phase 3+ (out of scope unless requested)

- A1 camera (JPEG stream on TCP **6000**, not RTSP).
- AMS inventory tied to library filament records.
- Bambu Cloud MQTT.
- Stock Elegoo LAN protocol.
- Other printer brands.

---

## 3. Bambu Lab A1 — LAN integration

### 3.1 Connection

| Mode | v1 plan | Notes |
| --- | --- | --- |
| **Bambu Cloud** | Not in v1 | Needs an account session and a different broker. |
| **LAN MQTT** | Yes | `host:8883`, TLS. Username `bblp`. Password = the access code shown on the printer. |
| **FTPS** | Phase 2 | Implicit TLS on port **990**. Same username and access code. |

Local MQTT on recent A-series firmware is expected to work when **LAN Mode** is on. With LAN Mode off, community captures on A1-class firmware have seen port 8883 refuse the connection. Phase 1 therefore asks the user to enable LAN Mode. It does **not** require Developer Mode.

**Topics:** subscribe `device/{serial}/report`, publish `device/{serial}/request`. The serial is **case-sensitive**. A wrong-case serial can connect and then receive **zero** reports. Treat “connected, no reports for 15 s” as a serial/topic error.

**A1 reports are deltas**, like the P1 series, not full X1 snapshots. On connect, publish one `pushall`, then **deep-merge** every later `print` object into the cached state. Do not replace the cache with a partial report. Do not send `pushall` more often than every 5 minutes except the initial request.

Publish commands at **QoS 1**. Use a new MQTT client id on each reconnect. Keepalive about 30 s. If the socket stays up but no report arrives for about 60 s, reconnect.

`pushall` is a read. A successful `pushall` does **not** prove that print commands will be accepted.

### 3.2 Firmware Authorization Control

Starting with A1 firmware **01.05.00.00**, Authorization Control restricts third-party **commands**. Status push is documented by Bambu as unaffected.

| Capability | LAN Mode on, Developer Mode off | LAN Mode on, Developer Mode on |
| --- | --- | --- |
| MQTT status (read) | Yes | Yes |
| MQTT commands (start, pause, stop, heat, motion) | Unsigned commands are ignored or rejected on enforcing firmware | Yes |
| FTPS upload used to start a third-party print | Not a supported Phase 2 path | Yes |
| Bambu Handy / cloud | Off while LAN Only Mode is on | Off while LAN Only Mode is on |

Developer Mode is enabled on the printer only **after** LAN Only Mode: Settings → LAN Only Mode → Developer Mode. See [Bambu’s Developer Mode page](https://wiki.bambulab.com/en/knowledge-sharing/enable-developer-mode).

**Detection caveats:**

- A1/P1 reports do **not** carry the X1-style `fun` bitfield. Do not key the UI off `fun` for this printer.
- A successful status subscription does not prove writes work.
- Phase 2 enables controls only after the user confirms Developer Mode, or after a no-op write probe that the printer accepts. If a command comes back `verify failed`, mark the printer monitor-only and show the Developer Mode steps.
- Some firmware builds have been observed to accept LAN commands with the toggle off. The app still assumes enforcing firmware and does not tell the user that control is available until the probe or the user’s confirmation says so.
- This public repo does not implement Bambu Connect signing, cloud tokens, or any firmware bypass. Staying on pre-authorization firmware is the user’s choice and is not the recommended path.

**Phase 1** needs LAN Mode, IP, serial, and access code. **Phase 2** also needs Developer Mode on enforcing firmware.

### 3.3 TLS, MQTT, and FTPS in the Tauri backend

The printer certificate is issued by Bambu’s device CA. The common name is the **serial number**, not the IP. Dialing the IP with normal hostname checks fails with a name mismatch.

| Concern | Approach |
| --- | --- |
| MQTT | [`rumqttc`](https://crates.io/crates/rumqttc) |
| TLS identity | Set SNI / server name to the **serial**. Prefer trusting Bambu’s published device CA. Also pin the leaf SHA-256 on first successful connect and show that fingerprint in the printer dialog |
| rustls caveat | A1-class printers have been observed to present an **X.509 version 1** certificate. rustls/webpki rejects v1 (`UnsupportedCertVersion`). The Bambu TLS config needs a verifier that can accept that pinned leaf. Do **not** turn certificate checks off for the whole process, and do not reuse that verifier for the app updater |
| FTPS | Implicit TLS, port 990, passive mode. The data connection uses a separate high port, so a firewall rule for 990 alone is not enough. Open the data channel TLS handshake **after** the `150` reply. Prefer `PROT P`. Some A1 firmware hangs on a protected data channel; fall back to `PROT C` only for that printer and record it on the profile. Reuse the control connection’s TLS session on the data connection when the server requires it |
| FTPS crate | Evaluate [`suppaftp`](https://crates.io/crates/suppaftp) on the Windows MSVC CI build in the FTPS PR. The passive-port and `150` timing issues matter more than the crate name |
| Runtime | One async task per printer. Snapshots cross to command handlers through a watch channel |

After FTPS upload, compare remote size with the local size before sending the start command.

### 3.4 A1-specific notes

- Store “0.4 mm HF” in `profile_json` for display.
- Camera stays out of Phase 1 and 2.
- AMS Lite is optional. If `ams` is absent, the snapshot has no tray list.
- SSDP discovery (UDP 2021) may pre-fill IP and serial. Manual IP entry is required either way. Discovery is not part of the first monitoring PR.

---

## 4. Elegoo Centauri Carbon — Moonraker

This backend talks to **Moonraker**. It applies only after Jason’s custom Klipper install is reachable. Stock Centauri software is not Moonraker.

### 4.1 Deployment

| Setting | Default | Notes |
| --- | --- | --- |
| Base URL | `http://<lan-ip>:7125` | Moonraker’s default port. Port 80 only if a reverse proxy is actually in front |
| TLS | HTTP on the LAN unless the proxy terminates TLS | `https` / `wss` optional |
| Auth | `trusted_clients` includes the PC, **or** API key | Untrusted HTTP calls send `X-Api-Key`. Browser-style WebSocket clients that cannot set headers use a oneshot token; the Rust client can send the key on identify instead |

Connection test: `GET /server/info`, then `GET /printer/info`. If Klippy is `shutdown` or `error`, show that state and do not offer Start.

Moonraker must listen on the LAN address. A localhost-only bind is a printer-side config fix, documented in the wiki, not worked around by the app.

### 4.2 REST (Phase 2)

| Action | Request |
| --- | --- |
| Upload | `POST /server/files/upload` as `multipart/form-data`. Fields: `file`, `root=gcodes`, optional `path` for a subdirectory, optional `checksum` (SHA-256). Success is **201**. `path` is **not** `gcodes/...`; the gcode root is the `root` field |
| Start | `POST /printer/print/start?filename=<name relative to the gcode folder>` |
| Pause / resume / cancel | `POST /printer/print/pause`, `/printer/print/resume`, `/printer/print/cancel` |
| List | `GET /server/files/list?root=gcodes` |

Read upload bytes through `contained_library_file` in `src-tauri/src/commands/open.rs`, the same containment check used for Open.

Do not set upload `print=true` in v1. Start is a separate call so the UI can show “uploaded, start failed.”

### 4.3 WebSocket (Phase 1)

1. Connect `ws://<host>:<port>/websocket`.
2. If the client is not trusted, call JSON-RPC `server.connection.identify` with `api_key` (and client name/version/type).
3. Call `printer.objects.subscribe`. The **response** is the initial snapshot (`eventtime`, `status`).
4. Apply later `notify_status_update` messages. `params[0]` contains **only changed fields**. Merge them into the cached objects. `params[1]` is Klipper’s monotonic event time, not a Unix timestamp.

Subscribe at least:

```json
{
  "print_stats": null,
  "virtual_sdcard": ["progress", "is_active", "file_path"],
  "display_status": ["progress", "message"],
  "extruder": ["temperature", "target"],
  "heater_bed": ["temperature", "target"],
  "webhooks": ["state", "state_message"]
}
```

`print_stats` has **no** `progress` field. A query string helper `GET /printer/objects/query?print_stats&extruder&heater_bed` is fine for a one-shot test. The live path is the WebSocket subscription.

Reconnect with backoff. After reconnect, subscribe again and replace the cache from the subscribe response.

| Crate | Role |
| --- | --- |
| [`reqwest`](https://crates.io/crates/reqwest) | REST, JSON, multipart |
| [`tokio-tungstenite`](https://crates.io/crates/tokio-tungstenite) | WebSocket |
| `serde_json` | Already in the project |

### 4.4 Centauri risks

- Start, pause, and cancel use the standard Moonraker print endpoints, not custom macro names. Macros may still wrap those endpoints on the printer; if start returns an error, show Klippy’s message.
- Progress without M73 in the sliced file is file-byte progress. The UI labels remaining time as unknown rather than inventing a countdown from byte position.
- Large uploads need a progress indicator. Reuse the existing disk-operation progress pattern.

---

## 5. Shared abstraction, storage, security

### 5.1 `PrinterBackend`

```rust
pub enum PrinterKind { BambuLan, Moonraker }

pub struct PrinterSnapshot { /* normalized fields in §2.1; times in seconds */ }

#[async_trait::async_trait]
pub trait PrinterBackend: Send {
    fn id(&self) -> i64;
    async fn connect(&mut self) -> Result<(), PrinterError>;
    async fn disconnect(&mut self);
    fn snapshot(&self) -> PrinterSnapshot;
    async fn subscribe(&mut self, tx: watch::Sender<PrinterSnapshot>) -> Result<(), PrinterError>;
    // Phase 2
    async fn upload_job(&self, local_path: &Path, remote_name: &str) -> Result<(), PrinterError>;
    async fn start_print(&self, remote_name: &str) -> Result<(), PrinterError>;
    async fn pause_print(&self) -> Result<(), PrinterError>;
    async fn resume_print(&self) -> Result<(), PrinterError>;
    async fn cancel_print(&self) -> Result<(), PrinterError>;
    fn capabilities(&self) -> PrinterCapabilities; // monitor, upload, control
}
```

`BambuLanBackend` and `MoonrakerBackend` are built from a `printers` row plus a secret loaded through `CredentialStore`. `PrinterManager` starts in Tauri `setup`, one task per enabled printer.

Phase 2 commands are refused when `capabilities().control` is false. The Bambu backend sets that only after Developer Mode is confirmed or the write probe succeeds.

### 5.2 Storage

Printer rows live in `library.db` (schema in §2.1). Do not duplicate host or serial into `settings.json`.

`credential_key` is the keyring entry name, for example `3DFileLibrary/printer/{id}/access_code`. The secret itself is not a column.

### 5.3 Credentials

| Secret | Store | Must not appear in |
| --- | --- | --- |
| Bambu access code | Windows Credential Manager through the [`keyring`](https://crates.io/crates/keyring) crate | `settings.json`, `library.db`, `debug.log`, backups, test fixtures, git |
| Moonraker API key | Same, `…/api_key` | Same |

`export_library_backup` runs `VACUUM INTO` on `library.db` and writes `settings.json`. Both are safe for printer setup only while secrets stay in the credential store. Restore copies the DB, including `credential_key` names. It cannot restore Credential Manager secrets. The printers UI shows “Access code needed” until the user enters it again.

Tests inject an in-memory `CredentialStore`. CI never opens the real credential store and never needs a printer.

If the credential store is unavailable, printer setup fails with a clear error. There is no plaintext fallback file.

### 5.4 Commands

| Command | Phase |
| --- | --- |
| `list_printers`, `upsert_printer`, `delete_printer`, `test_printer_connection` | 0 |
| `printer_snapshots`, `set_print_status` | 1 |
| `send_file_to_printer`, `printer_pause`, `printer_resume`, `printer_cancel` | 2 |

`src/api.ts` and `src/types.ts` mirror these. `send_file_to_printer` takes a catalog `fileId`, not a path from the page.

### 5.5 Lifecycle hookup

```
backend subscribe
  → merge deltas into PrinterSnapshot (seconds, 0–100 or 0–1 normalized once)
  → PrintLifecycleService
       → printer_jobs, files.print_status, print_log
  → emit printer-status and library-changed
```

Phase 1 can show an unlinked job. The user can link it to a file. Phase 2 creates the link at send time, so matching does not depend on the filename.

---

## 6. Effort, risks, testing

### 6.1 Implementation PRs

These are separate from this docs PR. No production code lands until Jason approves the spec.

| PR | Contents | Depends on |
| --- | --- | --- |
| **A** | Migration 5: `printers`, `print_status`, `print_log`, `printer_jobs`. Manual lifecycle UI | — |
| **B** | Keyring `CredentialStore`, printer settings UI, connection test | A |
| **C** | `PrinterBackend` + Moonraker WebSocket subscribe, delta merge, Phase 1 printer UI | A, B |
| **D** | Bambu MQTT read path: TLS/SNI/pin, `pushall`, delta merge, minute-to-second conversion | B |
| **E** | `PrintLifecycleService`, file linking, print log automation | A, and C or D |
| **F** | Moonraker upload, start, pause, resume, cancel | C, A |
| **G** | Bambu FTPS, `project_file` / `gcode_file`, pause/stop, Developer Mode gate | D, A |

Relative size: **A** medium, **B** small-to-medium, **C** medium, **D** large (TLS and delta merge), **E** medium, **F** medium, **G** large (FTPS dialect plus control gating).

Phase 1 is PRs A–E. Phase 2 is F and G. Moonraker can reach Phase 2 without Bambu Developer Mode.

### 6.2 Risks

| Risk | Mitigation |
| --- | --- |
| Commands silently ignored without Developer Mode | Control flag stays false until confirmation or probe; UI explains LAN Mode vs Developer Mode |
| `mc_remaining_time` treated as seconds | Convert minutes to seconds in the Bambu adapter; unit test the conversion |
| Partial MQTT report wipes cached fields | Deep-merge; fixture test with a delta that omits `gcode_state` |
| `foo.gcode.3mf` classified as a model because `ext` is `3mf` | Classify from the filename and zip contents |
| Wrong-case serial yields a silent empty subscription | Surface “no reports”; compare serial exactly as entered |
| rustls rejects the printer’s v1 certificate | Bambu-only verifier with CA trust or pinned leaf |
| FTPS hangs on the data channel | Passive mode, handshake after `150`, `PROT P` then `PROT C` fallback |
| Cancel looks like idle | Keep the open log row; close it from `print_error` / explicit cancel |
| Backup copies `library.db` | Secrets never stored in SQLite |
| Moonraker byte progress used as a time ETA | Show remaining time only for M73 / Bambu time-based progress |
| New `library-changed` kind ignored by the frontend | Update `libraryChanged.ts` in the same PR, or emit `files` |

### 6.3 Tests (no printers in CI)

**Rust:**

- Fixtures: full Bambu `pushall` report, a later delta, `FAILED` + cancel `print_error`, Moonraker subscribe response, `notify_status_update` delta, upload 201 body.
- `mc_remaining_time: 45` becomes 2700 seconds.
- Delta merge keeps `gcode_state` when the next report only updates temperatures.
- Lifecycle: printing → finished; printing → failed; cancel; 3 s debounce; manual-override window; `IDLE` without a new error does not mark Printed.
- Basename match is case-insensitive and does not pick a winner when two files match.
- `classify_print_file("part.gcode.3mf")` is machine-ready only when the zip fixture contains `Metadata/plate_1.gcode`. `part.3mf` without that entry is a model. `.stl` and `.bgcode` are rejected for send.
- Moonraker merge: `print_stats` delta updates `state` and leaves `filename` intact.
- Upload request builder sets `root=gcodes` and does not put `gcodes/` into `path` unless a subdirectory was chosen.
- Credential store fake: upsert printer does not write the secret into SQLite.

**TypeScript:**

- Printer list renders a snapshot.
- **Send to printer** is hidden for `.stl` and shown for `.gcode`.
- Lifecycle label appears when `printStatus` is set.
- `mergeLibraryChangeKinds` covers any new kind in the same PR that adds it.

**Manual QA** on the A1 and the Centauri, recorded in the implementation PR: LAN Mode read path, Developer Mode start/pause/cancel, Moonraker subscribe and upload.

Coverage stays at the repo gates: Vitest 80%+ on touched frontend, `cargo test --lib`, and graph-coverage on each code PR. This docs PR does not run graph-coverage.

---

## 7. UI sketch

- File menu: **Mark as want to print** in Phase 1. **Send to printer…** in Phase 2 for eligible files only.
- Inspector: lifecycle control and the last print-log rows for the selected file.
- Printers: one card per printer with state, temperatures, job name, and a link to the matched file.
- Errors use the existing `setError` path. Messages never include the access code or API key.

---

## 8. Open questions and recommended defaults

| # | Question | Recommended default |
| --- | --- | --- |
| 1 | Is the A1 on LAN Only Mode, and is Developer Mode on? | Enable **LAN Only Mode** before Phase 1. Enable **Developer Mode** before Phase 2. Phase 1 does not wait on Developer Mode. |
| 2 | Centauri Moonraker URL and auth? | `http://<static LAN IP>:7125`. Put the PC in Moonraker `trusted_clients`, or store an API key in Credential Manager. Confirm the custom Klipper install is what is actually running. |
| 3 | Monitoring before upload and start? | **Yes. Phase 1 first**, then Phase 2. |
| 4 | Lifecycle schema before printer networking? | **Yes. PR A first**, including the `printers` table so foreign keys are valid. Registry UI and keyring follow in PR B. |
| 5 | In-app slicing? | **No.** Open Bambu Studio or OrcaSlicer, then send a sliced file. |
| 6 | How to link a running job to a library file? | Phase 2 send creates the link. Phase 1 uses a case-insensitive basename match and asks when more than one file matches. |
| 7 | Cancelled print: Failed or a separate file status? | File status **Failed**. Log outcome **cancelled**. |
| 8 | How many printers? | Schema allows many. Jason has two. |
| 9 | Which Bambu files can be sent? | Sliced `.gcode.3mf` / sliced `.3mf` via `project_file`. Plain `.gcode` via `gcode_file` after a hardware check. Raw model `.3mf` is rejected. |
| 10 | Stock Centauri firmware? | **Out of scope.** Moonraker backend only. |
| 11 | Remaining time on the Centauri? | Show it only when the job reports M73 progress. Otherwise show elapsed time and percent, and leave remaining blank. |

---

## 9. References

- [Bambu authorization control](https://blog.bambulab.com/firmware-update-introducing-new-authorization-control-system-2/)
- [Bambu Developer Mode](https://wiki.bambulab.com/en/knowledge-sharing/enable-developer-mode)
- [OpenBambu LAN protocols](https://wiki.openbambu.org/reference/lan-protocols)
- [OpenBambu MQTT commands](https://github.com/Doridian/OpenBambuAPI/blob/main/mqtt.md)
- [Moonraker printer API](https://moonraker.readthedocs.io/en/latest/external_api/printer/)
- [Moonraker file upload](https://moonraker.readthedocs.io/en/latest/external_api/file_manager/)
- [Moonraker authorization](https://moonraker.readthedocs.io/en/latest/external_api/authorization/)
- In-repo: `src-tauri/src/names.rs` (`extension_of`), `src-tauri/src/backup.rs`, `src-tauri/src/db/schema.rs`, `src/lib/libraryChanged.ts`

---

## 10. Checklist for later implementation PRs

- [ ] Jason approves this spec
- [ ] PRs A–G in §6.1
- [ ] Manual QA on the A1 and the Centauri Moonraker host
- [ ] Wiki page for printer setup, including LAN Only Mode and Developer Mode
- [ ] `/review-bugbot` on each code PR, or a manual review if Bugbot is unavailable

---

## 11. Corrections made in review

These were wrong or missing in the first draft of this spec:

- `mc_remaining_time` is minutes, not seconds.
- Moonraker `print_stats` has no `progress`. Progress is `display_status.progress` or `virtual_sdcard.progress`, both 0.0–1.0.
- Moonraker durations are elapsed seconds. Remaining time is not a native field.
- Upload uses form fields `root` and optional `path`. `path=gcodes/...` was the wrong shape.
- WebSocket subscribe returns the initial state; `notify_status_update` is a partial merge. Untrusted sockets must identify.
- `.bgcode` is Prusa binary gcode, not a Bambu format.
- `extension_of` stores `gcode.3mf` as `3mf`, so send eligibility cannot use `ext` alone.
- Backup vacuums the entire `library.db`. Secrets must stay out of SQLite, not merely out of the export UI.
- `print_log` cannot reference `printers` before that table exists. Current schema version is 4; the next is 5.
- A new `library-changed` kind must be added to the TypeScript union in the same change.
- A1 TLS needs the serial as the certificate name, and rustls may reject the printer’s X.509 v1 certificate.
- FTPS needs passive data ports, a post-`150` data handshake, and a possible `PROT C` fallback on A1 firmware.
- A1 reports are deltas and need `pushall` plus a merge. The serial is case-sensitive.
- LAN print `task_id` `"0"` is not a job id.
- Developer Mode is not visible as a `fun` flag on A1/P1.
- The Centauri Carbon has no resin mode. Stock firmware is not Moonraker.
- Phase 1 Bambu monitoring needs LAN Mode and the access code. It does not need Developer Mode.
