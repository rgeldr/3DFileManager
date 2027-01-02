# Printer status auto-refresh and manual refresh

Planning only. No application code in this change.

**Status:** approved by Jason (2026-01-02). **Q2 override:** Moonraker WebSocket Ping interval **60 seconds** (not 30s). All other questions use the proposed defaults listed in section 7.

**Goal:** Keep the sidebar **Printers** panel current while the app is open, add a force-refresh control, and fix the stale-status bugs so a previous **Failed** / **Finished** job cannot stick after the printer starts a new one.

**Reported symptom (2026-01-02):** 3D File Library shows **Elegoo Centauri Carbon** as **Failed**, job `ECC_0.4_Keyboard-Mount-2_CCSD PLA MAX_0.2_2h19m.gcode`, nozzle **68 / 0 °C**, bed **36 / 0 °C**. Behind it, the slicer device tab shows the same printer **50% printing** `ECC_0.4_Keyboard-Mount-2_E-PLA_0.24_2h19m.gcode`, extruder **220 °C**, bed **45 °C**, layer 48/92. Printer web UI: `http://ecc.carbon2/`.

**Assumptions (stated, not verified on the LAN from this environment):**

- The Centauri is configured in this app as **Moonraker** (Klipper). Stock Elegoo SDCP is not implemented (`docs/wiki/Printers.md`, `docs/plans/SPEC-printer-integration.md`).
- The library row is one internally consistent snapshot (Failed + old filename + cooling temps + targets 0). That is an old full snapshot, not a live 220 °C / 45 °C reading with only the status label wrong.
- This Cloud Agent cannot open `ecc.carbon2`. Root cause below is from code. Which of the remaining live-printer hypotheses fired in this incident needs a one-time check on Jason’s PC (section 2.5).

**Global constraints for the implementation PR(s):**

- Karpathy: state assumptions, minimum code, surgical diffs; every changed line traces to this plan.
- TDD: write the failing repro tests first; confirm they fail for the expected reason; then implement. Pure CSS/layout for button placement is exempt only when named.
- Unit tests for all new and changed symbols; `npm run test:unit` keeps Vitest statement/branch/function/line gates at **80%+** (`vitest.config.ts`).
- Rust: unit-test helpers and monitor behavior with `cargo test --lib`. Do **not** add a Tauri command harness. Do not regress `scripts/rust-coverage.mjs` floors (regions **81.7%**, functions **59.7%**, lines **82.0%**).
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`TEMP` writable; `node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`), add tests for gaps in new/changed symbols, re-run until those gaps close. Include ratios, untested gaps, and blast radius in the implementation PR description.
- Version bumps only via `npm run version:bump` when shipping (scheme **YY.M.N**, e.g. `27.1.1`).
- Run `/review-bugbot` on the implementation PR (or document manual review if unavailable).
- Keep Windows `test` CI green (`.github/workflows/ci.yml`, `windows-latest`).
- Never commit the Tauri updater signing private key or password.

---

## 1. Current architecture (verified in repo)

### 1.1 End-to-end data flow

```
App boot (src-tauri/src/lib.rs setup)
  → PrinterManager::restart()
      → load printers.json
      → spawn one tokio task per enabled printer

Per printer (background, push):
  BambuLan   → run_bambu_monitor
               MQTT TLS :8883, subscribe device/{serial}/report
               one pushall on connect, then delta merge
               reconnect on MQTT error, 15s no-first-report, 60s no-report
  Moonraker  → run_moonraker_monitor
               WebSocket ws://host:{moonraker_port}/websocket
               identify + printer.objects.subscribe
               notify_status_update deltas
               reconnect on WS error/close only

Each monitor callback:
  → PrinterManager::store_snapshot()   // always writes the HashMap
  → if should_emit_status (connection/machine change, or ≥1s since last emit)
      → app.emit("printer-status", snapshot)  // adapter snapshot, including adapter revision

Frontend, once per AppShell mount (src/hooks/usePrinterStatus.ts):
  Promise.all(listPrinters, printerSnapshots)  // one shot; replaces snapshot state
  listen("printer-status") → mergePrinterSnapshot (revision gate) → printerStatusRows
  Sidebar → PrinterStatusList   // no refresh control
```

There is **no** ongoing HTTP poll of the printer, **no** SDCP client, and **no** frontend interval.

### 1.2 Key files

| Layer | Path | Role |
| --- | --- | --- |
| Boot | `src-tauri/src/lib.rs` | Creates `PrinterManager`, calls `restart()` once at setup |
| Manager | `src-tauri/src/printers/manager.rs` | In-memory snapshots, 1 Hz emit coalescing, cancel + respawn on `restart()` |
| Bambu monitor | `src-tauri/src/printers/bambu_client.rs` | MQTT session; `revision` local to each session, starts at 0 |
| Bambu mapping | `src-tauri/src/printers/bambu.rs` | `merge_report`, `gcode_state` → `MachineState`, `should_emit_status` |
| Moonraker monitor | `src-tauri/src/printers/moonraker_client.rs` | WS session; `revision` local to each session, starts at 0; 1s read timeout continues |
| Moonraker mapping | `src-tauri/src/printers/moonraker.rs` | Object merge, progress, `machine_state()` |
| Snapshot | `src-tauri/src/printers/snapshot.rs` | `PrinterSnapshot`; `offline()` sets **`revision: 0`** |
| Commands | `src-tauri/src/commands/printers.rs` | `printer_snapshots` returns the manager cache; `set_printers` / secret commands call `restart()` |
| Hook | `src/hooks/usePrinterStatus.ts` | One-shot fetch + event listener |
| Merge / labels | `src/lib/printerStatus.ts` | Drop incoming snapshot when `existing.revision > next.revision` |
| UI | `src/components/PrinterStatusList.tsx` | Name, status, progress, selected-printer detail |
| Wiring | `src/App.tsx`, `src/components/Sidebar.tsx` | `usePrinterStatus().rows` only |

Existing tests: `src/lib/printerStatus.test.ts`, `src/hooks/usePrinterStatus.test.ts`, `src/components/PrinterStatusList.test.tsx`, plus Rust tests in the printer modules. `App.test.tsx` mocks `usePrinterStatus` as `{ rows: [] }`.

### 1.3 Protocols for Jason’s printers

| Printer | App kind | Live transport | Status model |
| --- | --- | --- | --- |
| Elegoo Centauri Carbon | `moonraker` | HTTP only for **Test connection** (`GET /server/info`, `GET /printer/info`). Live path is **WebSocket push**. | Subscribe once per WS session; later frames are partial object updates |
| Bambu Lab A1 | `bambuLan` | MQTT TLS push. One `pushall` per MQTT session. | Delta merge into cached `print` object |

`ConnectionState::Connecting` exists on the snapshot type and in `printerStatusLabel`, but **no monitor assigns it**. Rows go straight from missing/offline to online on the first successful status frame, or to offline after a session error.

### 1.4 What does not update sidebar printer status

- Catalog `files.print_status` is a separate Kanban/Inspector field. `PrinterManager` uses `NoopPrintLifecycleSink`.
- Toolbar **Refresh** in `App.tsx` is shown only on Downloads and calls `refreshDownloads`.
- `useLibraryChanged` refreshes library lists, not printer snapshots.
- Saving printers (`set_printers`, `set_printer_secret`, `clear_printer_secret`) calls `printer_manager.restart()`, which **clears the backend snapshot map** and respawns monitors. The hook does not listen for that and does not refetch.

---

## 2. Root cause

The screenshot is an **old full snapshot** still on screen. Temps 68/0 and 36/0 match a finished or failed job cooling down. They do not match a mapping bug that would show **Failed** while live temps were already 220/45.

Two confirmed code bugs keep that old row on screen. A third confirmed gap means the UI never recovers on its own. Whether the **backend cache** was also stale in this incident is not knowable from the screenshot alone.

### 2.1 Confirmed: reconnect resets `revision`, and the UI drops every later snapshot

This is the strongest explanation for “previous job stuck while the printer is on a new job.”

Each Moonraker `ws_session` and each Bambu `mqtt_session_with_pin` starts `revision` at 0 and increments from there:

```94:96:src-tauri/src/printers/moonraker_client.rs
    let mut cache = Map::new();
    let mut revision = 0u64;
    while !cancel.load(Ordering::SeqCst) {
```

```143:144:src-tauri/src/printers/bambu_client.rs
    let mut cache = Map::new();
    let mut revision = 0u64;
```

The frontend keeps a snapshot only when its revision is not older than the row already shown:

```57:63:src/lib/printerStatus.ts
export function mergePrinterSnapshot(
  current: PrinterSnapshot[],
  next: PrinterSnapshot,
): PrinterSnapshot[] {
  const existing = current.find((row) => row.printerId === next.printerId);
  if (existing && existing.revision > next.revision) return current;
```

`printerStatus.test.ts` locks that rule in (“ignores an older revision”) and never considers a new session.

Sequence that matches the report:

1. App stays open across the failed CCSD job. Each status frame bumps revision. After a long job, revision is large.
2. The WebSocket or MQTT session drops (LAN blip, printer sleep, Moonraker restart, Windows sleep). Monitor emits `PrinterSnapshot::offline(...)`.
3. A new session starts. First live snapshot is revision **1**, then 2, 3, …
4. UI still holds the Failed row at revision **N**. Every new snapshot has `revision < N`, so **merge returns the old array unchanged**.
5. Backend `HashMap` has already stored the new Printing snapshot (`store_snapshot` always inserts). `printer_snapshots()` would return the live job. The UI never asks again.

The same drop happens after **Printers… Save**, because `restart()` starts new monitor tasks at revision 0 while React still holds the previous revisions. The hook’s `useEffect` deps are `[]`, so it does not remount.

A 2 hour print can emit on the order of thousands of coalesced updates. After reconnect, the UI would stay frozen until the new session’s revision **exceeded** the old N. That can look identical to “never updates.”

### 2.2 Confirmed: offline snapshots use `revision: 0` and are dropped

```49:64:src-tauri/src/printers/snapshot.rs
    pub fn offline(printer_id: impl Into<String>, updated_at: i64) -> Self {
        Self {
            ...
            revision: 0,
            updated_at,
        }
    }
```

On session error both monitors call `on_snapshot(PrinterSnapshot::offline(...))` (`moonraker_client.rs` after `ws_session` fails; `bambu_client.rs` after `mqtt_session_with_pin` fails). If the UI already applied any live revision ≥ 1, the offline event is discarded. The sidebar can keep showing **Failed** or **Printing** while the backend map is offline.

`updatedAt` is present on every snapshot and is **never read** by the frontend merge.

### 2.3 Confirmed: the UI has no recovery path

`usePrinterStatus` fetches `printerSnapshots()` once. After that it only applies `printer-status` events. There is no interval, no focus/visibility resync, and no Refresh control in `PrinterStatusList`.

That is why 2.1 and 2.2 become user-visible staleness: once a newer snapshot is dropped, nothing reads the backend cache again until the webview remounts.

Two smaller frontend gaps make the same class of bug worse:

- The initial `Promise.all` **replaces** snapshot state when it resolves. An event that arrived first can be overwritten by the older fetch result. Later events heal this only if their revisions still increase.
- An event for an unknown `printerId` reloads `listPrinters()` only, not `printerSnapshots()`.

Emit coalescing (`manager.rs` `should_emit_status`) can skip a progress-only emit for under 1s. `store_snapshot` still updates the cache, and a connection or machine-state change always emits. Coalescing does **not** explain a Failed row that survives a new print.

### 2.4 Confirmed Moonraker gap: a silent socket is treated as healthy

```97:104:src-tauri/src/printers/moonraker_client.rs
        let next = tokio::time::timeout(Duration::from_secs(1), ws.next()).await;
        let frame = match next {
            Ok(Some(Ok(frame))) => frame,
            Ok(Some(Err(err))) => return Err(redact_secret(&err.to_string(), api_key)),
            Ok(None) => return Err("Moonraker WebSocket closed.".into()),
            // Idle printers may send no status frames; keep the socket and re-check cancel.
            Err(_) => continue,
        };
```

The comment is correct: Moonraker `notify_status_update` is change-driven. An idle printer can send nothing for a long time. A Bambu-style “no status frame for 60s → reconnect” rule would false-trigger on idle Klipper and, after the merge fix, flash **Offline**.

What the code does **not** do is check that the socket is still alive. It answers inbound `Ping` with `Pong`, and it never sends its own Ping. A half-open TCP session can sit in this loop forever. The last cached snapshot (Failed, old job, cooling temps) then stays in both the backend map and the UI. Bambu already treats 60s without a report as a dead session (`bambu_client.rs`).

This gap can make the **backend** stale. It is a hypothesis for this incident until someone compares `printer_snapshots()` with the live printer (section 2.5). It is still in scope: auto-refresh that only re-reads a stale cache cannot fix it.

### 2.5 What the screenshot does *not* prove, and how to tell

| Check on Jason’s PC while the sidebar is stale and the slicer is live | If true | If false |
| --- | --- | --- |
| DevTools / temporary log: `printer_snapshots()` shows the new job, 220 °C, Printing | Backend is current. UI merge/revision bug (2.1–2.3) is sufficient to explain the sidebar | Backend cache is also stale. Socket/session bug (2.4 or reconnect not happening) |
| Same call shows Failed / old job / cooling temps | Monitor is not applying new Moonraker frames | — |
| Moonraker UI or `GET http://ecc.carbon2:7125/printer/objects/query?print_stats&extruder&heater_bed&webhooks` shows Printing | App is behind the printer | Printer itself is not in the state the slicer shows (wrong host, different machine) |

**H-webhook (weaker, does not match these temps):** `machine_state()` returns **Failed** when `webhooks.state` is `error` or `shutdown` *before* it reads `print_stats.state`. Moonraker tests never cover `machine_state`. A stale webhook plus fresh temps would show **Failed** with **220 °C**, not 68 °C. Leave mapping unchanged in this work unless a live query shows `print_stats.state = printing` and `webhooks.state = error` at the same time (Q9).

**H-listener race:** `listen()` is started and not awaited before the first fetch. A missed first event is possible. During an active print, later frames should still arrive unless 2.1 is also dropping them.

**Not the cause:** catalog file **Failed**, toolbar Refresh, SDCP. The app never speaks SDCP.

### 2.6 Why a cache-only Refresh button is not enough

`printer_snapshots` returns the manager `HashMap`. That heals 2.1–2.3 **after** the merge/revision fix, because the backend already has the new job. It does **not** heal 2.4: re-reading a stale cache still shows Failed. Force refresh must ask the live monitor to query the printer (or reconnect), then return the new cache. Auto-refresh of the UI can re-read the cache; the backend still needs its own liveness so that cache stays honest.

---

## 3. Proposed design

Minimum set that meets the request: fix revision/offline merge, keep Moonraker sockets honest without treating idle silence as death, resync the UI from the backend cache, and add a debounced force refresh that queries the printer.

### 3.1 Fix revision identity (backend) and merge (frontend)

**Backend — process-lifetime revision per printer** (`PrinterManager::store_snapshot`):

- Ignore the adapter’s session-local `revision`.
- Assign `previous.revision + 1`, or `1` when this printer has no stored snapshot.
- Store and **emit that rewritten snapshot**. Today the spawn closures emit the adapter snapshot; after this change they must emit the stored one.
- Keep the per-printer counter across `restart()`. `restart()` may clear the snapshot map, but the next stored snapshot must still outrank whatever the UI last saw. Simplest rule: counters live in a map that `restart()` does **not** clear.
- `PrinterSnapshot::offline` can keep `revision: 0` as a placeholder; the manager overwrites it before store/emit.

This makes the existing frontend comparison valid again: a post-reconnect Printing snapshot has a higher revision than the old Failed snapshot, and an offline snapshot does too.

**Frontend — defense in depth** (`mergePrinterSnapshot`):

Accept `next` when there is no existing row, or when any of these hold:

1. `next.revision > existing.revision`
2. `next.updatedAt > existing.updatedAt`
3. `next.connection !== existing.connection` and `next.updatedAt >= existing.updatedAt`

Do **not** accept a snapshot merely because `machineState` differs. A delayed older event must not overwrite a newer row.

Also change the initial load so it **merges** fetched snapshots with whatever events already arrived, instead of blindly replacing state.

Poll and manual refresh **replace** each printer’s row from `printer_snapshots()` (backend is source of truth). They do not run the event revision gate. If `restart()` has cleared the map, a missing snapshot still renders **Offline** via `printerStatusRows` (already the case when no snapshot exists).

### 3.2 Moonraker socket liveness (not a silence watchdog)

In `ws_session`:

- Send a WebSocket Ping on an interval (**60s**, Q2 — Jason override).
- Treat a missing Pong / failed Ping write / read error as session death, same as today’s close path: return `Err`, emit offline (now with a manager revision), backoff, reconnect, subscribe again. Subscribe already returns a full object snapshot, which replaces the session cache.
- Keep the current 1s read timeout `continue` for idle printers that send no status frames.
- Do **not** reconnect solely because no `notify_status_update` arrived.

Bambu already reconnects after 60s without a report. No Bambu silence change in this work.

SPEC (`SPEC-printer-integration.md`) says **do not send `pushall` more often than every 5 minutes** except the initial request. That is a rate cap, not a requirement to poll `pushall`. Default: no periodic Bambu `pushall` (Q5).

### 3.3 Auto refresh (UI safety net)

In `usePrinterStatus`, while the window is visible:

- Every **15s** (Q1), call `api.printerSnapshots()` and replace snapshot state from that result. Also refresh `listPrinters()` on the same tick so a printer added in another window appears.
- This invoke is local IPC. It does not contact the printer.
- On `document.visibilitychange` to visible, and on `window` `focus`, resync immediately (debounce 500ms). The app has no visibility helper today; add the listeners in this hook.
- While `document.hidden`, pause the interval (Q7). Keep applying `printer-status` events if they arrive.
- Expose per-printer age from `snapshot.updatedAt` for the stale indicator.

If the backend cache is current, the sidebar catches up within one interval even if an event was dropped. If the backend cache is stale, the stale indicator ages and force refresh / Moonraker ping recovery are what fetch new printer data.

### 3.4 Force-refresh button

**Placement (Q4 default):** one **Refresh** control on the **Printers** section header. It refreshes every enabled printer. Per-printer buttons are unnecessary while the list is this small.

**Behavior:**

1. Click sets busy (`disabled`, `aria-busy`). Ignore another click while busy or within **2s** of the last accepted click.
2. Call a new command `refresh_printer_status` (name flexible) that:
   - asks each running monitor to query now (Moonraker: `printer.objects.query` for the same objects as subscribe, on the existing socket; Bambu: one `pushall`, still respecting the 5 minute cap except when the user explicitly clicks Refresh);
   - if the socket is down, relies on the monitor’s reconnect path rather than `PrinterManager::restart()`;
   - waits briefly for the resulting snapshots (bounded, e.g. 5s);
   - returns `printer_snapshots()`.
3. Replace UI snapshot state from the result. Reload printer profiles too.
4. On failure, keep the last rows, show the error (existing `setError` / toast path), clear busy.
5. Do **not** call `set_printers` or `restart()`. Restart drops every session and clears the cache.

Monitor query needs a small wake channel (watch or `Notify` per printer) created in `restart()` and stored on `PrinterManager`. That is the extra backend surface. Cache-only refresh is rejected as the default because of section 2.6 (Q3).

If a Bambu printer has no access code, its monitor is not started (`manager.rs`). Refresh cannot invent a session; the row stays **Offline**.

### 3.5 Stale indicator

- Helper `formatSnapshotAge(updatedAt, nowSec)` in `printerStatus.ts`.
- When a row’s snapshot is older than **45s**, show **updated Xs ago** / **updated Xm ago** on that printer row (Q6, Q8). The request asked for a stale indicator; hiding it until the printer is selected would miss the common case.
- After **120s**, use stronger styling and the hint **Try Refresh** when the row still claims to be online.
- Age uses `updatedAt` from the snapshot. A successful event, poll, or force refresh updates it. Pure layout/CSS for the label is visual; the formatter and the “show when stale” branch are unit-tested.

### 3.6 Failed / Complete clearing on a new job

No extra state machine. When a new job’s snapshot is accepted, `printerStatusLabel` and the detail pane already show the new `machineState`, `jobName`, progress, and temps. **Finished** / **Failed** remain visible while the printer itself still reports that terminal state. The bug is the new snapshot never being accepted.

`formatPrinterProgress` already hides percent unless the state is printing or paused, which is why the stale Failed row showed no 50%.

---

## 4. Edge cases

| Scenario | Behavior |
| --- | --- |
| Printer offline or asleep | Row shows **Offline** once the offline snapshot is accepted. Monitor keeps reconnecting with backoff 1→30s. Force refresh returns the offline cache and the error if the query cannot run. |
| Half-open Moonraker socket | Ping/pong fails, session ends, reconnect + subscribe loads current objects. UI poll would otherwise keep showing the last cache. |
| Idle Moonraker printer | No status frames is normal. Ping keeps the session. UI poll re-reads the unchanged cache. No Offline flicker. |
| IP / hostname change | User edits the profile. `set_printers` → `restart()`. UI poll/focus resync picks up new snapshots. Revisions keep increasing, so events apply. |
| Multiple printers | One header Refresh and one cache poll cover every enabled printer. One printer’s failure does not block the others. |
| App sleep / resume | On focus/visible, UI resyncs. Monitors reconnect through existing error paths; Moonraker ping speeds detection of a socket that died during sleep. |
| Concurrent poll and Refresh | One in-flight promise in the hook. A second caller awaits the same promise. |
| Refresh spam | 2s debounce plus busy disable. Bambu `pushall` on Refresh is user-initiated; automatic path does not `pushall`. |
| `restart()` clears cache | Brief **Offline** until the first new snapshot is allowed. Poll uses replace, so the UI does not keep a pre-restart Failed row. |
| New job after Failed / Finished | Accepted snapshot replaces job name, state, temps, progress. |
| Bambu missing access code | Monitor not started. Row **Offline**. Refresh does not start MQTT. |
| Initial fetch vs early event | Initial load merges; newer event wins. |
| `Connecting` | Still unused. Out of scope unless a later change wants a reconnect label. |

---

## 5. Test plan (TDD)

Write each test, run it, and confirm it fails for the stated reason before the matching production change. Rust monitor tests use the existing local fake servers (Moonraker tests already bind `127.0.0.1:0` and speak WebSocket). Extend those fakes; do not require Jason’s printer.

### 5.1 Failing repro tests first

| Step | Failing test | Expected failure today | Then implement |
| --- | --- | --- | --- |
| 1 | `printerStatus.test.ts`: UI holds Failed, revision 40, job CCSD…. Incoming Printing snapshot, revision 1, new job name, `updatedAt` newer. Merge must show Printing and the new job. | Current merge keeps revision 40 | Merge accepts newer `updatedAt` (and, after step 3, higher manager revision) |
| 2 | Same file: UI holds Failed revision 40. Incoming offline snapshot revision 0, newer `updatedAt`. Label must become Offline. | Offline dropped | Same merge rule |
| 3 | `manager.rs`: store Failed with adapter revision 40; store Printing with adapter revision 1. `snapshots()` revision must increase, and the stored row must be the Printing job. | Manager stores adapter revision 1, which is lower | Manager assigns monotonic revision |
| 4 | `usePrinterStatus.test.ts` (file already exists): emit Failed rev 40; stop events; `printerSnapshots` resolves Printing with the new job. After the poll interval, the row shows Printing. | Hook never polls | 15s visible poll + replace |
| 5 | Same file: Refresh/`refresh()` calls the refresh API (or `printerSnapshots` until the command exists), sets busy, and a second call inside 2s does not invoke again. | No refresh API on the hook | Force refresh + debounce |
| 6 | Moonraker fake WS: complete subscribe as Failed / old temps; drop the socket; accept a second connection; subscribe as Printing / new filename / 220 °C. Collected snapshots after reconnect must be applicable (manager revision higher than the Failed snapshot). | Second session revisions restart at 1 | Covered by step 3 once the monitor stores through the manager; add a monitor-level test that the post-reconnect callback fires with the new job |
| 7 | Moonraker fake WS: subscribe once, then send no status frames and no Pong. Session must end after the ping timeout. | Loop continues forever on read timeout | Ping/pong liveness |
| 8 | Moonraker fake WS: subscribe, stay idle, answer Pings, send no status frames for longer than the ping interval. Session stays up. | (guards the idle case) | Same liveness change must not use silence as death |

Step 1 is the screenshot-class repro and must land as a red test before merge logic changes.

### 5.2 Other unit tests for new and changed code

| Area | Tests |
| --- | --- |
| `mergePrinterSnapshot` | Older `updatedAt` and lower revision still ignored; connection change with equal/newer `updatedAt` applied; machine-state change alone with older `updatedAt` ignored |
| Initial hook load | Event applied, then stale `printerSnapshots` resolve: newer event kept |
| Visibility / focus | Hidden: interval does not call `printerSnapshots`. Visible/focus: one resync |
| `formatSnapshotAge` | 12s → `12s`; 120s → `2m`; below 45s the row helper says not stale |
| `PrinterStatusList` | Refresh button calls `onRefresh`; disabled while `refreshing`; stale text rendered when the row says stale. Existing empty/list/detail tests stay green. Update props. |
| `api.ts` | Invoke mapping for the new refresh command |
| `App.test.tsx` mock | `usePrinterStatus` mock returns the new fields the shell passes down |
| Refresh command work function | Debounce/in-flight; does not call `restart`; returns cache after fake monitors publish |
| Bambu Refresh `pushall` | Fake or extracted helper: user refresh may send `pushall`; automatic poll must not |
| Existing coalescing tests | Still pass. Add: offline store still updates the map |

No Tauri command-harness test. Cover the command by unit-testing the work function the command calls.

`machine_state` webhook precedence: add a characterization test of **current** behavior only if Q9 stays “leave mapping.” Do not change mapping in this PR by default.

### 5.3 Success criteria

1. Red tests in 5.1 fail on current `main` for the revision/merge/no-poll reasons above, then pass after the fix.
2. Simulated reconnect: Failed old job is replaced by the new Printing job without remounting the webview.
3. Simulated offline after a live revision shows **Offline**.
4. Visible window: a dropped UI event is healed by the next cache poll (≤15s) when the backend cache is current.
5. Refresh queries the printer path, shows busy, debounces, and does not `restart()` monitors.
6. Idle Moonraker fake that answers Pings stays connected with no status frames.
7. Moonraker fake that stops answering Pings reconnects.
8. `npm run test:unit` and `cargo test --lib` pass; Vitest 80% gates and Rust coverage floors hold.
9. Graph-coverage gaps on new/changed symbols are closed; implementation PR records ratios, gaps, blast radius.
10. `/review-bugbot` run, or manual review documented. Windows `test` CI green.
11. Manual on Jason’s PC: while the Centauri prints, sidebar job, percent, and temps follow within one poll interval; Refresh updates immediately; after a Wi-Fi drop the row goes Offline and then recovers to the live job.

---

## 6. Implementation order (follow-up PR)

1. Red repro tests: merge drops post-reconnect revision; offline revision 0 dropped; hook never re-reads snapshots.
2. Manager monotonic revision + emit the stored snapshot. Merge accepts newer `updatedAt` / connection change. Initial load merges.
3. Moonraker Ping/pong liveness, with idle-stays-up and dead-socket tests on the local fake WS.
4. Monitor query wake + `refresh_printer_status` work function. Moonraker `objects.query`; Bambu user `pushall`.
5. Hook poll, visibility/focus, refresh, stale age. Replace on poll.
6. `PrinterStatusList` header Refresh + row stale text. Wire `App` / `Sidebar`. CSS for the header button is visual-only.
7. `api.ts` + `App.test.tsx` mock. Wiki one-liner for Refresh if user docs mention the sidebar.
8. Graph-coverage, fill gaps, `/review-bugbot`, Windows CI. Version bump only when shipping.

Out of scope: SDCP, print start/upload, catalog `print_status` wiring, changing webhook/`print_stats` precedence, periodic Bambu `pushall`.

---

## 7. Open questions (defaults)

| ID | Question | Proposed default |
| --- | --- | --- |
| **Q1** | UI cache poll interval while the window is visible? | **15 seconds**. Local IPC only. |
| **Q2** | Moonraker liveness? | **WebSocket Ping every 60s** (Jason-approved); reconnect if Pong/write fails. Do **not** reconnect just because status frames paused. |
| **Q3** | What does the Refresh button do? | **Query the live monitors**, then return snapshots. Cache-only re-read is not enough if the backend socket is stale. Debounce **2s**. Never `restart()`. |
| **Q4** | Refresh scope? | **One button** on the Printers section header, all enabled printers. |
| **Q5** | Periodic Bambu `pushall` in this work? | **No**. SPEC’s 5 minutes is a maximum rate, and Bambu already reconnects after 60s without a report. User Refresh may send one `pushall`. |
| **Q6** | Stale thresholds? | Show age after **45s**; stronger warning after **120s**. |
| **Q7** | Pause the UI poll while the window is hidden? | **Yes**. Resync on visible and on window focus. |
| **Q8** | Where to show “updated Xs ago”? | **On the printer row** when that row is stale, including when it is not selected. |
| **Q9** | Change Moonraker `machine_state` so `print_stats` printing beats `webhooks.state` error? | **No** in this PR. The screenshot’s cooling temps indicate a whole stale snapshot. Revisit only if a live objects query shows printing + webhook error together. |

Reply with answers or **defaults** to approve the plan as written.

---

## 8. References

- User setup: `docs/wiki/Printers.md`
- Integration spec: `docs/plans/SPEC-printer-integration.md`
- Screenshot: library **Failed** / CCSD job / 68 °C vs slicer **50% printing** / E-PLA job / 220 °C (Jason, 2026-01-02)
