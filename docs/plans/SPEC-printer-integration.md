# Printer integration — Bambu Lab A1 + Elegoo Centauri Carbon (Klipper/Moonraker)

Planning only. **No application code in this document.** Target printers:

| Printer | Backend | Notes |
| --- | --- | --- |
| **Bambu Lab A1** | `BambuLanBackend` | Micro Swiss HF 0.4 mm nozzle — profile metadata only; does not change LAN APIs. |
| **Elegoo Centauri Carbon** | `MoonrakerBackend` | Custom Klipper stack exposed via Moonraker. |

**Scope of this spec:** phased LAN integration from live monitoring + print lifecycle automation through file upload and remote print control. Assumes implementation on **`main` @ Tauri 2 / React 19 / SQLite `library.db`** as of Dec 2026.

---

## 1. Current architecture (baseline)

Understanding what exists today avoids duplicating slicer handoff and shows where printers plug in.

### 1.1 Stack and boundaries

| Layer | Role | Key locations |
| --- | --- | --- |
| **Frontend** | Browse, tag, preview, invoke Rust commands | `src/App.tsx`, `src/api.ts`, `src/hooks/useLibrary.ts` |
| **Tauri commands** | Sync disk/DB work on blocking pool; emit events | `src-tauri/src/lib.rs` (`invoke_handler`), `src-tauri/src/commands/*.rs` |
| **SQLite catalog** | Folders, files, tags, FTS | `src-tauri/src/db/schema.rs`, `library.db` beside app data dir |
| **Settings (JSON)** | UI prefs, external programs, downloads folder | `src-tauri/src/settings.rs` → `settings.json` (non-secret) |
| **Cross-window refresh** | `library-changed` Tauri event | `src-tauri/src/library_events.rs`, `src/hooks/useLibraryChanged.ts` |

There is **no** `reqwest`, MQTT, or WebSocket dependency in `src-tauri/Cargo.toml` today. Printer work adds networking crates and a long-lived Rust task in the Tauri runtime.

### 1.2 “Open / Slice” workflows today (models vs machine-ready files)

| User action | Mechanism | File types |
| --- | --- | --- |
| **Open in default app** | `open_in_default_app` → OS association | Any library file |
| **Open in OrcaSlicer / Bambu Studio / …** | `open_in_program` → `external_programs::launch_for_program` passes **one absolute path** to the configured `.exe` | Typically **models/projects**: `stl`, `3mf`, `obj`, … |
| **Drag to slicer** | `prepare_drag_paths` / drag-out staging for long paths | Same as above |
| **Embedded preview** | Rust `preview.rs` — gcode/bgcode thumbnails, mesh preview in `Viewer.tsx` | `gcode`, `bgcode`, meshes |

**Important distinction for printer integration:**

| Category | Extensions | Role |
| --- | --- | --- |
| **Model / slicer project** | `stl`, `3mf`, `obj`, `step`, … | Input to **OrcaSlicer** or **Bambu Studio**; app does **not** slice. |
| **Machine-ready job** | `gcode`, `bgcode`, **sliced** `3mf` / `gcode.3mf` (Bambu container) | Input to **printer upload / start print**. |

OrcaSlicer and Bambu Studio remain the **slice** path: either via existing **Open in…** / drag, or a future **“Slice on printer profile…”** deep link (out of scope for Phase 1–2 unless Jason wants it — see §8).

### 1.3 Print lifecycle status on `main` today

**There is no print lifecycle catalog feature on `main` yet** (no `Want` / `Queued` / `Printing` columns, no print log table). README/wiki describe organizing files, not job state.

Printer integration **depends** on introducing that lifecycle (either in the same epic or immediately before Phase 1). This spec defines the lifecycle model and how printer backends drive it automatically.

---

## 2. Capabilities and integration levels (phased)

### Phase 0 — Printer registry + credentials (prerequisite for all phases)

**Goal:** User can add/edit/remove printer profiles; secrets never land in `settings.json`, git, or library backups in plain text.

**Deliverables:**

- SQLite `printers` table + non-secret fields in settings or DB.
- **View → Printers…** (or Settings tab): name, type (`bambu_lan` \| `moonraker`), host/IP, serial (Bambu), username `bblp`, access code / API key stored via OS credential store.
- **Test connection** button (MQTT connect or Moonraker `server/info`).
- Export/import: printer **definitions** redact secrets; user re-enters access code / API key after restore.

**Verify:** Connection test passes on Jason’s LAN; backup file grep shows no access code.

---

### Phase 1 — Live status + automatic print lifecycle (highest value, read-mostly)

**Goal:** Dashboard + inspector show live printer state; active jobs update catalog lifecycle and append print log entries without manual status edits.

#### 1.A Monitoring surface

**Per-printer live state** (normalized `PrinterSnapshot`):

| Field | Bambu (MQTT) | Moonraker |
| --- | --- | --- |
| Connection | MQTT TLS connected | HTTP/WS reachable |
| Machine state | `idle` \| `printing` \| `paused` \| `failed` \| `finished` \| `offline` \| `unknown` | `print_stats.state` + `webhooks` |
| Job name | `gcode_file` / subtask name from report JSON | `print_stats.filename` |
| Progress % | `mc_percent` / layer progress fields | `print_stats.progress` |
| Time remaining | `mc_remaining_time` (seconds) | `print_stats.print_duration` + `total_duration` estimates |
| Nozzle / bed temp | `nozzle_temper`, `bed_temper`, targets | `extruder` / `heater_bed` objects |
| Chamber / fan | If present in report | Optional Klipper objects |
| AMS / filament | AMS units, tray color, material (A1 + AMS) | Spoolman if enabled; else optional manual filament note |

**UI (minimal first PR):**

- Sidebar section **Printers** (collapsed list): status dot, name, progress bar when printing.
- Inspector **Printer** panel when a printer is selected (not a file).
- Optional badge on file row when `file_id` linked to active job.

**Events:** Tauri event `printer-status` (payload: `printerId`, `PrinterSnapshot`, `revision`) at ≤1 Hz per printer (coalesce bursts).

#### 1.B Print lifecycle (catalog feature — build with Phase 1)

**Per-file lifecycle state** (one “current” state per file; history in log):

```
Want → Queued → Printing → Printed | Failed
```

| State | Meaning | Typical source |
| --- | --- | --- |
| **Want** | User intends to print; not on a printer yet | Manual UI, or default for new “print queue” UX |
| **Queued** | Job committed: sent to printer queue or user marked “queued” | User action, or after successful upload (Phase 2) |
| **Printing** | Printer reports active job matching this file | Auto from Phase 1 monitor |
| **Printed** | Job completed successfully | Auto when printer → finished/complete |
| **Failed** | Error/cancel/filament runout treated as failure | Auto or user override |

**Schema (migration `user_version` +1):**

```sql
-- files table
ALTER TABLE files ADD COLUMN print_status TEXT NOT NULL DEFAULT 'none';
-- 'none' = unset; or use NULL + check constraint

CREATE TABLE print_log (
  id INTEGER PRIMARY KEY,
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  printer_id INTEGER REFERENCES printers(id) ON DELETE SET NULL,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  outcome TEXT NOT NULL,  -- 'printed' | 'failed' | 'cancelled'
  printer_job_name TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  filament_note TEXT NOT NULL DEFAULT ''
);

CREATE TABLE printer_jobs (
  id INTEGER PRIMARY KEY,
  printer_id INTEGER NOT NULL REFERENCES printers(id) ON DELETE CASCADE,
  file_id INTEGER REFERENCES files(id) ON DELETE SET NULL,
  external_job_key TEXT NOT NULL DEFAULT '',  -- Bambu task id / Moonraker filename
  lifecycle_state TEXT NOT NULL,
  last_snapshot_json TEXT NOT NULL DEFAULT '{}',
  updated_at INTEGER NOT NULL
);
```

**Auto-lifecycle rules (Rust `PrintLifecycleService`):**

1. When snapshot transitions **into printing** with `job_name` / `filename`:
   - Resolve `file_id` by: (a) explicit `printer_jobs` link, (b) basename match against library `original_name` / `sort_name`, (c) single fuzzy candidate — else log “unlinked job” only.
   - Set `files.print_status = 'printing'`; upsert `printer_jobs`.
   - Insert `print_log` row with `started_at` if not already open for this job key.
2. **Finished** (progress 100% + state idle/finished, or Bambu `gcode_state` FINISH): `print_status = 'printed'`, close log with `outcome = 'printed'`.
3. **Failed / cancelled** from printer: `print_status = 'failed'`, close log accordingly.
4. **Debounce** rapid MQTT noise; require stable state for ≥3 s before transitions (configurable in tests).

**Manual overrides:** Inspector dropdown still allows setting `Want` / clearing status; auto logic does not fight user for 60 s after manual edit (flag `print_status_manual_until`).

**Emit:** `library-changed` with new kind `PrintStatus` (extend `LibraryChangeKind`) so all windows refresh file lists.

#### 1.C Phase 1 non-goals

- Uploading gcode / starting prints on Bambu without Developer Mode (see §3).
- Controlling Klipper from the app (optional read-only in Phase 1).
- Resin printers / Centauri’s resin mode (Centauri is FDM-focused; resin stays library-only).

---

### Phase 2 — Upload sliced jobs + start / pause / cancel

**Goal:** From a **gcode / bgcode / sliced 3mf** library file, user picks a printer → upload (if needed) → start; pause/cancel from app while job runs.

#### 2.A File eligibility

| Extension | Bambu A1 upload | Moonraker upload |
| --- | --- | --- |
| `.gcode` | FTPS to printer storage; start via MQTT | `POST /server/files/upload` + `/printer/print/start` |
| `.gcode.3mf` / sliced `.3mf` | Bambu job format (prefer after Bambu Studio export) | Usually **no** — convert or slice to gcode first |
| `.bgcode` | Bambu binary gcode — treat like gcode if firmware accepts | N/A (Klipper expects plain gcode) |
| `.stl` / raw `.3mf` | **Reject** with message: “Slice first (Open in Bambu Studio / OrcaSlicer)” | Same |

**Handoff pattern:**

1. **Slice:** Existing `open_in_program` with `bambu` or `orca` id.
2. **Export path:** User saves gcode into library (or imports from slicer output folder).
3. **Print:** New **Send to printer…** on file context menu (gcode/bgcode/sliced 3mf only).

#### 2.B Operations

| Operation | Bambu | Moonraker |
| --- | --- | --- |
| Upload | FTPS implicit TLS `:990` | Multipart upload to `gcodes` or configured root |
| Start | MQTT `project_file` / `print` sequence (signed in Dev Mode) | `POST /printer/print/start` `filename` |
| Pause | MQTT pause command | `POST /printer/print/pause` |
| Cancel | MQTT stop | `POST /printer/print/cancel` |
| Queue | Map to Bambu “print later” if exposed; else single active job | Single job typical on Klipper |

On success: set `print_status = 'queued'` or `'printing'`; create `printer_jobs` link with known `file_id`.

#### 2.C Phase 2 prerequisites

- **Bambu:** LAN-only + **Developer Mode** enabled on A1 for any **command** (§3).
- **Moonraker:** API key or `trusted_clients` for mutating endpoints.
- Optional: cache uploaded hash per `(printer_id, file sha256)` to skip re-upload.

---

### Phase 3+ (out of scope unless requested)

- Camera liveview (Bambu JPEG `:6000` on A1; not RTSP).
- AMS auto-mapping to filament inventory in library.
- Cloud Bambu MQTT (account login) — conflicts with LAN-only security story; not recommended for v1.
- Multi-plate 3MF job orchestration, build plate selection UI.
- OctoPrint, Prusa Link, other vendors.

---

## 3. Bambu Lab A1 — LAN integration

### 3.1 Connection modes

| Mode | Use in 3D File Library | Notes |
| --- | --- | --- |
| **Bambu Cloud** | **Not planned v1** | Would need account OAuth + different MQTT broker; breaks offline/LAN-only goal. |
| **LAN MQTT** | **Yes** | Printer IP, port **8883**, TLS, self-signed cert, user **`bblp`**, password = **Access Code**, client id often includes serial. |
| **FTPS** | Phase 2 upload | `ftps://IP:990`, implicit TLS, same credentials. |

**Topics** (OpenBambu / community docs): subscribe `device/{serial}/report`, publish `device/{serial}/request`. On **A1/P1**, send `pushall` once after connect; merge delta reports (rate-limit `pushall` to ≥5 min on P-series; A1 less sensitive but keep conservative).

### 3.2 Firmware authorization control (critical)

Firmware **≥ 01.05.00.00** on **A1** (and similar on P/X series) introduces **Authorization Control**:

| Capability | Cloud-connected printer | LAN-only, **without** Developer Mode | LAN-only + **Developer Mode** |
| --- | --- | --- | --- |
| **MQTT status (read)** | Yes | Yes | Yes |
| **MQTT commands** (print, move, heat, pause, …) | Effectively **official apps only** | **Ignored** (unsigned) | **Yes** |
| **FTPS upload / remote start** | Via official slicer | **Blocked** for third parties | **Yes** |
| **Bambu Handy / cloud** | Yes | No (LAN-only) | No |

**Implementation stance:**

- **Phase 1** works on stock **LAN-only** A1: read-only MQTT is enough for monitoring + lifecycle.
- **Phase 2** must detect Dev Mode (capability flag from MQTT field or failed command probe) and show actionable UI: *Enable LAN-only → Developer Mode on the printer (Settings on screen). See [Bambu wiki](https://wiki.bambulab.com/en/knowledge-sharing/enable-developer-mode).*
- **Do not** document bypassing firmware; optional path: stay on older firmware (user tradeoff — security vs control).

**Bambu Connect:** Desktop linking uses official auth; third-party apps should not depend on reverse-engineering Connect tokens for a **public** repo.

### 3.3 Rust crates and TLS (Tauri backend)

| Concern | Recommended crate / approach |
| --- | --- |
| MQTT client | [`rumqttc`](https://crates.io/crates/rumqttc) (async) |
| TLS to Bambu | [`rustls`](https://crates.io/crates/rustls) + **custom verifier** OR one-time pin of printer cert fingerprint in profile |
| Cert handling | On first connect, fetch peer cert, show SHA-256 fingerprint in UI, store `expected_cert_fp` in printer row; reject MITM on later connects |
| FTPS | [`suppaftp`](https://crates.io/crates/suppaftp) with `native-tls` or `rustls-ftp` (evaluate Windows MSVC build in CI); implicit FTPS port 990 |
| Async runtime | Tauri 2 on Tokio — `rumqttc` on dedicated async task; bridge snapshots to sync code via `tokio::sync::watch` channel |

**Example MQTT options sketch:**

```rust
// Pseudocode — implement in bambu_lan.rs
MqttOptions::new(client_id, host, 8883)
  .set_credentials("bblp", access_code)
  .set_transport(Transport::tls_with_config(tls_config))
```

Parse JSON payloads into `BambuReport` struct; map `gcode_state`, `mc_percent`, `mc_remaining_time`, `subtask_name`, `ams` blocks per OpenBambu field list.

### 3.4 A1-specific notes

- **Nozzle:** Store “0.4 mm HF” in `printers.notes` or profile JSON for display; no API field.
- **Camera:** Optional future — MJPEG-like stream port **6000**, not needed for lifecycle.
- **AMS:** If present, parse AMS status array for filament color/type in snapshot.

---

## 4. Elegoo Centauri Carbon — Moonraker / Klipper

### 4.1 Deployment assumptions

Jason runs **custom Klipper** with **Moonraker** on the printer or a host on the LAN.

| Setting | Typical value | Notes |
| --- | --- | --- |
| Base URL | `http://centauri.local:7125` or reverse proxy `http://192.168.x.x:80` | Spec asks user to confirm host + port |
| TLS | Often **HTTP** on LAN | Support optional `https` if reverse proxy |
| Auth | `X-Api-Key` header and/or Moonraker `trusted_clients` for JSON-RPC over WebSocket |

Discover: `GET /server/info`, `GET /printer/objects/query?print_stats&extruder&heater_bed&display_status`.

### 4.2 REST endpoints (Phase 2)

| Action | Method | Path |
| --- | --- | --- |
| Upload | `POST` | `/server/files/upload` (path=`gcodes/…`) |
| Start | `POST` | `/printer/print/start` `{"filename":"…"}` |
| Pause | `POST` | `/printer/print/pause` |
| Resume | `POST` | `/printer/print/resume` |
| Cancel | `POST` | `/printer/print/cancel` |
| File list | `GET` | `/server/files/list?root=gcodes` |

Use **library file path** → stream bytes from `contained_library_file` (same containment rules as `open.rs`).

### 4.3 WebSocket (Phase 1 live updates)

Connect `ws://host:7125/websocket` (or `wss://`), JSON-RPC:

- `printer.objects.subscribe` with objects: `print_stats`, `extruder`, `heater_bed`, `display_status`, optional `idle_timeout`.
- Handle `notify_status_update` → map to `PrinterSnapshot`.

**Rust crates:**

| Crate | Role |
| --- | --- |
| [`reqwest`](https://crates.io/crates/reqwest) | REST upload/start (json + multipart) |
| [`tokio-tungstenite`](https://crates.io/crates/tokio-tungstenite) | WebSocket client |
| `serde_json` | Already in project |

Reconnect with exponential backoff; surface `offline` in UI.

### 4.4 Centauri-specific risks

- Custom Klipper macro names may differ; **start print** must use standard Moonraker contract.
- Large gcode upload over Wi‑Fi may need progress UI (reuse disk-op progress pattern).
- If Moonraker binds localhost only, app cannot reach from PC — user must fix bind address (documentation only).

---

## 5. Shared printer abstraction, storage, security

### 5.1 `PrinterBackend` trait (Rust)

```rust
pub enum PrinterKind { BambuLan, Moonraker }

pub struct PrinterSnapshot { /* normalized fields §2 */ }

#[async_trait::async_trait]
pub trait PrinterBackend: Send {
    fn id(&self) -> i64;
    async fn connect(&mut self) -> Result<(), PrinterError>;
    async fn disconnect(&mut self);
    async fn snapshot(&self) -> PrinterSnapshot;
    async fn subscribe(&mut self, tx: watch::Sender<PrinterSnapshot>) -> Result<(), PrinterError>;
    // Phase 2:
    async fn upload_job(&self, local_path: &Path, remote_name: &str) -> Result<(), PrinterError>;
    async fn start_print(&self, remote_name: &str) -> Result<(), PrinterError>;
    async fn pause_print(&self) -> Result<(), PrinterError>;
    async fn cancel_print(&self) -> Result<(), PrinterError>;
    fn capabilities(&self) -> PrinterCapabilities; // read_only, upload, control
}
```

Implementations: `BambuLanBackend`, `MoonrakerBackend`. Factory from `printers` DB row + secrets.

**Manager:** `PrinterManager` in Tauri `setup` spawns one task per enabled printer; pauses when app locked/sleep optional v2.

### 5.2 SQLite `printers` table

```sql
CREATE TABLE printers (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,  -- 'bambu_lan' | 'moonraker'
  host TEXT NOT NULL,
  port INTEGER NOT NULL,  -- 8883 mqtt, 7125 moonraker, or 990 ftps auxiliary
  serial TEXT NOT NULL DEFAULT '',
  api_username TEXT NOT NULL DEFAULT 'bblp',
  credential_key TEXT NOT NULL,  -- keyring entry name, NOT the secret
  cert_fingerprint TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1,
  profile_json TEXT NOT NULL DEFAULT '{}'  -- nozzle, build volume, notes
);
```

Non-secret defaults (host, name, serial) may mirror into `settings.json` under `printers: []` **only as ids** or stay DB-only; **prefer DB-only** to keep one source of truth.

### 5.3 Credential storage (public repo safety)

| Secret | Store | Never |
| --- | --- | --- |
| Bambu Access Code | Windows Credential Manager via [`keyring`](https://crates.io/crates/keyring) entry `3DFileLibrary/printer/{id}/access_code` | `settings.json`, `library.db`, logs, PR artifacts |
| Moonraker API key | Same pattern `…/api_key` | Plaintext export |

**Backup/restore:**

- `export_library_backup` today bundles DB + files — **exclude** `credential_key` resolution; after restore printers show “re-enter access code”.
- Debug logs: redact MQTT passwords and API keys (extend `debug.log` hygiene).

**CI:** Unit tests use injected `CredentialStore` trait with in-memory fake; no real secrets.

### 5.4 Tauri commands (sketch)

| Command | Phase |
| --- | --- |
| `list_printers`, `upsert_printer`, `delete_printer`, `test_printer_connection` | 0 |
| `printer_snapshots` (bulk read) | 1 |
| `send_file_to_printer`, `printer_pause`, `printer_cancel` | 2 |
| `set_print_status` (manual lifecycle) | 1 |

Frontend: `src/api.ts` mirrors; types in `src/types.ts`.

### 5.5 Hooking print lifecycle + log

```
PrinterBackend.subscribe
    → PrinterManager coalesce
    → PrintLifecycleService::on_snapshot(printer_id, snap)
         → db::print_log / files.print_status / printer_jobs
    → emit library-changed (PrintStatus) + printer-status
```

**File ↔ job linking UI (Phase 1):** When starting monitoring, optional “Link current job to file…” if basename match is ambiguous.

---

## 6. Effort, risks, testing strategy

### 6.1 Suggested PR breakdown (implementation after this spec merges)

| PR | Contents | Depends on |
| --- | --- | --- |
| **A** | Print lifecycle schema + manual UI (`Want`…`Failed`, `print_log`) | — |
| **B** | `printers` table, keyring, printer settings UI, test connection | — |
| **C** | `PrinterBackend` + `MoonrakerBackend` WS subscribe + Phase 1 UI | A, B |
| **D** | `BambuLanBackend` MQTT read + mapping | B |
| **E** | `PrintLifecycleService` automation + file linking | A, C or D |
| **F** | Moonraker upload/start/pause/cancel | C, A |
| **G** | Bambu FTPS + MQTT commands + capability detection | D, A |

Rough relative size: **A** medium, **B** small, **C** medium, **D** medium-large (TLS + JSON), **E** medium, **F** medium, **G** medium-large.

### 6.2 Main technical risks

| Risk | Mitigation |
| --- | --- |
| Bambu unsigned commands silently fail without Dev Mode | `capabilities().control == false` + clear UI; Phase 1 still valuable |
| Job name ≠ library filename | Link table + user prompt; log unlinked jobs |
| MQTT cert rotation | Re-pin fingerprint flow |
| Tauri + long-lived MQTT on Windows sleep | Reconnect logic; test laptop sleep |
| FTPS crate build on `windows-latest` CI | Add crate early in PR G; feature-flag tests |
| Multi-window lifecycle races | SQLite transactions + `library-changed` |
| Scope creep into slicing | Reject non-gcode upload; keep Orca/Bambu handoff |

### 6.3 Testing strategy (no physical printers in CI)

**Rust unit tests (majority):**

- Fixture JSON files: `src-tauri/tests/fixtures/bambu/report_idle.json`, `report_printing.json`, `moonraker/notify_status_update.json`.
- `BambuReport::from_json` → `PrinterSnapshot` mapping.
- `PrintLifecycleService` state machine: idle→printing→printed; pause; cancel; debounce.
- Basename matcher: `benchy.gcode` ↔ `Benchy.gcode`.
- Mock `PrinterBackend` for manager tests.

**TypeScript / Vitest:**

- Printer sidebar component renders snapshots.
- File context menu hides **Send to printer** on `stl`.
- Lifecycle badge in details column when `print_status` set.

**Integration:** Manual QA checklist on Jason’s A1 + Centauri (document in PR template).

**Coverage targets:** Same as repo norms — **80%+** Vitest gates on touched TS; `cargo test --lib`; **graph-coverage** on each implementation PR with gaps closed.

**Docs-only PR:** graph-coverage N/A.

---

## 7. UI / UX sketches (concise)

- **File context menu:** **Send to printer…** (Phase 2, eligible exts); **Mark as Want to print** (Phase 1).
- **Inspector:** Print status dropdown + last 5 `print_log` rows for selected file.
- **Printers pane:** Card per printer with temps, progress, job name link → file if resolved.
- **Errors:** Toast via existing `setError` pattern; never dump stack traces with secrets.

---

## 8. Open questions with recommended defaults

| # | Question | Recommended default |
| --- | --- | --- |
| 1 | **A1 firmware today:** LAN-only + Dev Mode enabled? | Assume **LAN-only yes**, **Dev Mode yes** for Jason (needed for Phase 2). Phase 1 ships without Dev Mode requirement. Document how to check on printer screen. |
| 2 | **Centauri Moonraker URL** | `http://<static LAN IP>:7125`; no reverse proxy until Jason says otherwise. API key in Moonraker `moonraker.conf`. |
| 3 | **Priority: monitoring vs upload** | **Phase 1 first** (monitor + auto lifecycle), then Phase 2. Delivers value even if Dev Mode deferred. |
| 4 | **Print lifecycle before printers** | **Ship PR A** (manual lifecycle) in parallel with printer registry **B** if needed; automation **E** requires both. |
| 5 | **Slicer handoff vs in-app slice** | **Keep external slicers** only; no embedded Orca. Optional button **Open in Bambu Studio** before **Send** on 3mf. |
| 6 | **Link job to file** | Auto basename match; if multiple hits, picker dialog. Default **case-insensitive** match on `*.gcode` / `*.gcode.3mf`. |
| 7 | **Failed vs cancelled** | User setting: treat cancel as **Failed** vs separate outcome `cancelled` in log only (default: `cancelled` in log, file status **Failed**). |
| 8 | **Multiple printers** | Support **N** printers from day one in schema; Jason has 2. |
| 9 | **Bambu .3mf upload** | Phase 2: support **Bambu sliced 3mf** when FTPS accepts; raw 3mf → error with “slice first”. |
| 10 | **Resin files on Centauri** | Out of scope; Centauri integration is **FDM gcode** only. |

---

## 9. References

- [Bambu authorization blog (2025)](https://blog.bambulab.com/firmware-update-introducing-new-authorization-control-system-2/)
- [OpenBambu LAN protocols](https://wiki.openbambu.org/reference/lan-protocols)
- [Bambu Developer Mode](https://wiki.bambulab.com/en/knowledge-sharing/enable-developer-mode)
- [Moonraker API](https://moonraker.readthedocs.io/en/latest/web_api.html)
- In-repo: `docs/plans/downloads-folder.md` (pattern for planning docs), `docs/PLAN.md` (implementation constraints)

---

## 10. Implementation checklist (for future PRs)

- [ ] Jason approves this spec
- [ ] PR A–G per §6.1
- [ ] Manual QA on A1 (read + control) and Centauri Moonraker
- [ ] Wiki page **Printers** (user-facing setup steps)
- [ ] `/review-bugbot` on each code PR per team habit