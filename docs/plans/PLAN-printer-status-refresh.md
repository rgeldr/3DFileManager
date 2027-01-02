# Printer status auto-refresh and manual refresh

Planning only. No application code in this change.

**Status:** awaiting Jason approval.

**Goal:** Keep the sidebar **Printers** panel in sync with live printer state while the app is open, add a manual refresh control, and fix the staleness bug so a prior **Failed** / **Finished** job cannot block a new active print.

**Reported symptom (2026-01-02):** 3D File Library shows **Elegoo Centauri Carbon** as **Failed** with job `ECC_0.4_Keyboard-Mount-2_CCSD PLA MAX_0.2_2h19m.gcode`, nozzle **68 / 0 °C**, bed **36 / 0 °C**. Orca Slicer’s device tab (same printer, live) shows **50% printing** `ECC_0.4_Keyboard-Mount-2_E-PLA_0.24_2h19m.gcode`, extruder **220 °C**, bed **45 °C**, layer 48/92. Printer web UI: `http://ecc.carbon2/` (Moonraker on Klipper; stock Elegoo SDCP LAN is **not** implemented in this repo).

**Global constraints for the implementation PR(s):**

- Karpathy: state assumptions, minimum code, surgical diffs; every changed line traces to this plan.
- TDD: failing unit tests first for every non-visual behavior; confirm expected failure reason; then implement. Pure CSS/layout for button placement is exempt only when named.
- Unit tests for all new and changed symbols; `npm run test:unit` keeps Vitest statement/branch/function/line gates at **80%+** (`vitest.config.ts`).
- Rust: unit-test `*_work` / protocol helpers with `cargo test --lib`. Do **not** add a Tauri command harness. Do not regress `scripts/rust-coverage.mjs` floors.
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`), add tests for gaps in new/changed symbols, re-run until those gaps close. Include ratios, untested gaps, and blast radius in the implementation PR description.
- Version bumps only via `npm run version:bump` when shipping (scheme **YY.M.N**, e.g. `27.1.1`).
- Run `/review-bugbot` on the implementation PR (or document manual review if unavailable).
- Keep Windows `test` CI green.
- Never commit Tauri updater signing private key or password.

---

## 1. Current architecture (evidence from codebase)

### 1.1 End-to-end data flow

```
App boot (lib.rs setup)
  → PrinterManager::restart()
      → load printers.json → spawn one tokio task per enabled printer

Per printer (background):
  BambuLan          → run_bambu_monitor (MQTT TLS :8883, device/{serial}/report)
  Moonraker         → run_moonraker_monitor (WebSocket ws://host:7125/websocket)

Monitor on each delta:
  → PrinterManager::store_snapshot()  (always updates in-memory HashMap)
  → if should_emit_status (state/connection change OR ≥1s since last emit)
      → app.emit("printer-status", PrinterSnapshot)

Frontend (mount once):
  usePrinterStatus:
    Promise.all(listPrinters, printerSnapshots)   // one-shot
    listen("printer-status") → mergePrinterSnapshot → printerStatusRows
  Sidebar → PrinterStatusList (no refresh UI today)
```

**Key files**

| Layer | Path | Role |
| --- | --- | --- |
| Rust manager | `src-tauri/src/printers/manager.rs` | Snapshot cache, 1 Hz emit coalescing, monitor lifecycle |
| Bambu monitor | `src-tauri/src/printers/bambu_client.rs` | MQTT session, `pushall` once, 15s / 60s watchdogs, reconnect backoff |
| Bambu mapping | `src-tauri/src/printers/bambu.rs` | Delta merge, `gcode_state` → `MachineState` |
| Moonraker monitor | `src-tauri/src/printers/moonraker_client.rs` | WS identify + `printer.objects.subscribe`, reconnect on error/close |
| Moonraker mapping | `src-tauri/src/printers/moonraker.rs` | Object merge, progress, `machine_state()` |
| Snapshot type | `src-tauri/src/printers/snapshot.rs` | `PrinterSnapshot`, `offline()` uses **`revision: 0`** |
| Commands | `src-tauri/src/commands/printers.rs` | `printer_snapshots` (read cache only; no refresh command) |
| Hook | `src/hooks/usePrinterStatus.ts` | One-shot fetch + event listener only |
| Merge / labels | `src/lib/printerStatus.ts` | `mergePrinterSnapshot`, `printerStatusLabel`, row formatting |
| UI | `src/components/PrinterStatusList.tsx` | List + detail; no header actions |

### 1.2 Protocols (Jason’s printers)

| Printer | Kind in app | Live transport | Notes |
| --- | --- | --- | --- |
| Elegoo Centauri Carbon (Klipper) | `moonraker` | HTTP test + **WebSocket push** | No SDCP; docs assume custom Moonraker LAN (`docs/wiki/Printers.md`) |
| Bambu Lab A1 | `bambuLan` | **MQTT TLS** push + delta | Serial case-sensitive; access code in keyring |

There is **no** HTTP polling path for ongoing status—only push (MQTT/WS) plus the frontend’s single `printer_snapshots` read on mount.

### 1.3 What is *not* wired to sidebar status

- Catalog `files.print_status` (Kanban/Inspector) is separate; `NoopPrintLifecycleSink` does not update file rows from live monitors (`src-tauri/src/printers/lifecycle.rs`).
- Toolbar **Refresh** (`App.tsx`) calls `refreshDownloads` only—not printers.
- `useLibraryChanged` debounces library refreshes; it does **not** touch printer snapshots.

---

## 2. Root cause analysis

### 2.1 Primary cause for Jason’s screenshot (high confidence, code-backed)

**The UI has no recovery path when live updates stop arriving, and Moonraker has no “stale socket” watchdog.**

1. **Frontend loads snapshots once** (`usePrinterStatus.ts` lines 11–18). Ongoing updates depend entirely on `printer-status` events. There is no interval, no window-focus resync, and no manual refresh.

2. **Moonraker monitor treats a silent WebSocket as healthy.** In `moonraker_client.rs`, a 1s read timeout **`continue`s** the loop without reconnecting (comment: idle printers may send no frames). Unlike Bambu’s **60s no-report → reconnect** (`bambu_client.rs` lines 188–190), Moonraker never forces reconnect on prolonged silence.

3. **If the last emitted snapshot was a failed prior job** (low temps, targets 0, **Failed**), the UI will **freeze on that state** until the webview remounts or a new event arrives—even while the printer is actively printing a different job (matches the screenshot).

**Why the backend map can be correct while the UI is wrong:** `store_snapshot` always updates Rust’s `HashMap`, but the frontend only learns via emitted events. If the UI previously applied snapshot revision *N* and then stops receiving events (missed emits, listener gap, or user never got updates after a coalesced window), it never calls `printer_snapshots()` again.

### 2.2 Confirmed bug: offline / reconnect snapshots dropped in the UI (high confidence)

`PrinterSnapshot::offline()` sets **`revision: 0`** (`snapshot.rs` lines 49–64). Frontend merge rejects any incoming snapshot whose `revision` is less than the current row:

```57:63:src/lib/printerStatus.ts
export function mergePrinterSnapshot(
  current: PrinterSnapshot[],
  next: PrinterSnapshot,
): PrinterSnapshot[] {
  const existing = current.find((row) => row.printerId === next.printerId);
  if (existing && existing.revision > next.revision) return current;
```

On disconnect, monitors call `on_snapshot(PrinterSnapshot::offline(...))` (`moonraker_client.rs` 160–166, `bambu_client.rs` ~97). The UI **discards** those events when it still holds a live revision *N* > 0 (`printerStatus.test.ts` lines 72–77 codify “ignore older revision” without an offline exception). Symptom: sidebar can show **Printing** or **Failed** while the backend has moved to **offline**, until app restart.

### 2.3 Contributing causes (medium confidence)

| Issue | Evidence | Typical symptom |
| --- | --- | --- |
| **Moonraker `webhooks.state` precedence** | `machine_state()` returns **Failed** if `webhooks.state` is `error` or `shutdown` *before* reading `print_stats.state` (`moonraker.rs` 97–105) | **Failed** while `print_stats` is `printing` if webhook object is stale in merged cache |
| **Emit coalescing** | `store_snapshot` may skip `printer-status` emit when progress ticks &lt;1s and connection/machine unchanged (`manager.rs` 70–77) | UI lags up to ~1s on progress; not permanent staleness if events flow |
| **Bambu: no periodic `pushall`** | Single `pushall` on connect; spec mentions ≤5 min refresh—not implemented | Rare drift after long idle on Bambu; mitigated by 60s report watchdog |
| **Bambu without secret** | Monitor not started if access code empty (`manager.rs` 120–122) | Permanent **Offline** until secret saved + `restart()` |

### 2.4 Hypotheses that need the real printer to confirm (logging distinguishes)

| ID | Hypothesis | How to verify |
| --- | --- | --- |
| H1 | Half-open Moonraker WS: TCP up, no `notify_status_update` for minutes | Log last frame time in monitor; compare to Moonraker UI; force refresh should still show stale **backend** cache if true |
| H2 | WS reconnects but **subscribe `result` not re-applied** after partial session failure | Trace `revision` resets and first post-reconnect snapshot in logs |
| H3 | Partial object merge leaves **`webhooks.state: error`** while other objects update | Log merged cache keys on each snapshot; compare to `curl`/Mainsail API |
| H4 | Tauri events dropped / listener registered late | Log emit count in Rust vs receive count in frontend; periodic `printer_snapshots` should heal regardless |

**Assumption for implementation:** Fixing **H1–H4 class issues** does not require LAN access: fake transports + periodic resync + merge rules are testable offline. Post-merge validation on Jason’s ECC at `http://ecc.carbon2/` is still recommended.

---

## 3. Proposed design

### 3.1 Fix underlying staleness (backend + frontend)

**A. Frontend merge rules** (`src/lib/printerStatus.ts`)

- Treat a snapshot as **authoritative** when any of:
  - `next.revision > existing.revision` (current behavior), **or**
  - `next.updatedAt > existing.updatedAt`, **or**
  - **connection** or **machineState** changed vs existing (covers offline with `revision: 0`), **or**
  - `next.connection === "offline"` (always apply disconnect).
- Add `isSnapshotNewer(current, next): boolean` helper (unit-tested) used by `mergePrinterSnapshot` and by full-list replace on poll.

**B. Moonraker stale-socket watchdog** (`moonraker_client.rs`)

- Track `last_status_instant` (updated on subscribe `result` and `notify_status_update`).
- If `last_status_instant` is older than **90s** while WS read loop continues, **close session with error** → existing reconnect/backoff path → fresh subscribe (aligns with Bambu’s 60s spirit; 90s default avoids false positives on very idle printers—see Q2).
- Optional: on reconnect after prior session had updates, reset object cache (already happens via new `ws_session` local `cache`).

**C. Moonraker `machine_state` priority** (`moonraker.rs`)

- When `print_stats.state` is `printing` or `paused`, **do not** map to **Failed** solely from `webhooks.state` unless Klippy is in `shutdown` (not merely historical `error` message). Prefer live print stats for active jobs.
- When `print_stats.state` transitions `standby`/`complete` from `printing`, clear stale job fields as today.

**D. Bambu parity (small)**

- Consider periodic `pushall` every **5 minutes** on idle/connected session (SPEC mentions; optional in this PR if scope grows—default **yes** in Q5).

### 3.2 Auto refresh (frontend + light backend support)

**Periodic resync (safety net)** — default **every 15s** when window visible (Q1):

- Extend `usePrinterStatus` with `setInterval` → `api.printerSnapshots()` → merge each row with `mergePrinterSnapshot` / replace map by `isSnapshotNewer`.
- On `document.visibilitychange` to **visible**, resync immediately (debounced 500ms).
- When hidden: **pause** interval (save battery/LAN); still accept `printer-status` events if they arrive.
- Track `lastSyncedAt` per printer (from snapshot `updatedAt` or sync clock). Surface **stale indicator** in UI when `now - lastSyncedAt > 45s` while printer is enabled (see 3.4).

**No change required** to Rust for periodic poll—it already exposes truth via `printer_snapshots`. Optionally add `printer_refresh` later if we need to poke monitors; **not required** if watchdog + resync are sufficient (Q3).

### 3.3 Force-refresh button

**Placement (proposed default):** Section header row **Printers** with a small icon/text **Refresh** on the right (mirrors toolbar refresh pattern). **One control refreshes all enabled printers** (simpler, matches single `printer_snapshots` call). Per-printer overflow refresh is optional follow-up (Q4).

**Behavior:**

1. Click → set `refreshing` true (disable button, `aria-busy`).
2. `await api.printerSnapshots()` (and optionally new `api.refreshPrinterStatus()` if Q3 = backend poke).
3. Merge into React state; update `lastSyncedAt`.
4. On error: show non-blocking toast or inline “Couldn’t refresh printers” (reuse existing `setError` / toast pattern from `App.tsx` if wired through props).
5. **Debounce:** ignore clicks within **2s** of last manual refresh (`useRef` timestamp).
6. Does **not** call `printer_manager.restart()` (avoids dropping MQTT/WS sessions and spamming printers).

Wire `refreshPrinterStatus` from `usePrinterStatus` return value `{ rows, refresh, staleByPrinterId, lastSyncedAt }` into `App.tsx` → `Sidebar` → `PrinterStatusList`.

### 3.4 Stale indicator

- Next to status badge or in detail pane: **“updated 2m ago”** when snapshot age &gt; **45s** (amber) or &gt; **120s** (stronger warning).
- When age exceeds threshold **and** connection is `online`, show hint: “Try Refresh”.
- Pure presentation helpers: `formatSnapshotAge(updatedAt, nowSec)` in `printerStatus.ts` (unit-tested with injected clock).

---

## 4. Edge cases

| Scenario | Behavior |
| --- | --- |
| Printer offline / asleep | Show **Offline**; resync keeps trying; stale indicator reflects last `updatedAt`; manual refresh cheap (reads cache—monitor still reconnecting in background) |
| IP / hostname change | User fixes in Printers dialog → `setPrinters` → `restart()`; UI refetches list on unknown `printerId` in events (existing) |
| Multiple printers | One refresh button + one poll merges all snapshots; per-row stale age |
| App sleep / laptop resume | `visibilitychange` → immediate resync; Moonraker/Bambu reconnect via existing backoff |
| Concurrent manual + auto refresh | Single in-flight promise in hook (`refreshInFlight` ref); coalesce overlapping calls |
| Failed → new job | Fixed by live events + merge rules + Moonraker state priority + resync; new job name/progress overwrite old **Failed** row |
| Finished idle | May show **Finished** until idle delta; acceptable; resync pulls latest |
| Bambu missing access code | Still **Offline**; refresh does not fix until secret set (unchanged) |
| `printer_snapshots` vs emitted revision | Poll uses same merge helper; backend map is source of truth |

---

## 5. Test plan (TDD)

Write each failing test, run it, confirm it fails for the **expected reason**, then implement.

### 5.1 Frontend — staleness and refresh

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 1 | `printerStatus.test.ts`: applying `offline` snapshot with `revision: 0` **replaces** a prior `printing` snapshot at `revision: 5` | `isSnapshotNewer` + merge rules |
| 2 | Same file: newer `updatedAt` wins even if `revision` equal (tie-break) | merge rules |
| 3 | `printerStatus.test.ts`: `formatSnapshotAge` thresholds | stale copy helper |
| 4 | `usePrinterStatus.test.ts` (new): mock `api.printerSnapshots`; interval tick updates state; visibility visible triggers resync | hook interval + visibility |
| 5 | Same: manual `refresh()` coalesces concurrent calls | in-flight guard |
| 6 | `PrinterStatusList.test.tsx`: Refresh button calls `onRefresh`, disabled while busy, shows stale hint when prop set | UI |

### 5.2 Rust — Moonraker watchdog and state mapping

| Step | Failing test first | Then implement |
| --- | --- | --- |
| 7 | `moonraker.rs` unit test: `print_stats.state = printing` + `webhooks.state = error` → **Printing** (not Failed) per new rules | `machine_state()` |
| 8 | `moonraker_client.rs` test with **fake clock / injected timeout policy** (extract `max_silence_secs` const): silence &gt; threshold forces session end | watchdog |
| 9 | Existing `manager.rs` coalescing tests remain green; add test that offline snapshot still **stores** even when revision 0 | document backend already stores; optional emit-always-on-connection-change audit |

### 5.3 Integration-style (no Tauri harness)

| Step | Test | Purpose |
| --- | --- | --- |
| 10 | Simulate event stream in `usePrinterStatus.test.ts`: emit printing@rev3, then stop events, then poll returns printing@rev10 → UI updates | reproduces “stale Failed until poll” |
| 11 | Simulate `printer-status` offline@rev0 after printing@rev3 → UI shows Offline | reproduces merge bug |

### 5.4 Success criteria (verifiable)

1. With a **simulated** stuck Failed snapshot, auto resync within **15s** (or immediately on manual refresh) shows new **Printing** job data.
2. Simulated Moonraker silence &gt; threshold triggers reconnect (test observes session error path).
3. Offline events always update the UI even after high revision live data.
4. Refresh button debounced; does not call `set_printers` / monitor restart.
5. `npm run test:unit` and `cargo test --lib` pass; coverage gates unchanged.
6. **Manual (Jason):** While ECC prints, sidebar tracks job name, % and temps within one resync interval; after forcing Wi‑Fi glitch, UI shows Offline then recovers.

---

## 6. Implementation task outline (for follow-up PR)

1. **Rust:** Moonraker watchdog + `machine_state` tweak + tests.
2. **Rust (optional):** Bambu 5-minute `pushall` if Q5 = yes.
3. **TS:** `isSnapshotNewer`, merge fix, age formatting.
4. **TS:** `usePrinterStatus` — poll, visibility, `refresh`, stale map.
5. **UI:** `PrinterStatusList` header refresh + stale label; `Sidebar` / `App` props; `printers.css` tweaks.
6. **API:** Only add `refresh_printer_status` command if Q3 = backend poke.
7. Run graph-coverage; fill gaps; `/review-bugbot`; version bump when shipping.

---

## 7. Open questions (defaults)

| ID | Question | Proposed default |
| --- | --- | --- |
| **Q1** | Auto-resync interval while window visible? | **15 seconds** |
| **Q2** | Moonraker max silence before WS reconnect? | **90 seconds** |
| **Q3** | Should manual refresh only read `printer_snapshots`, or also **poke** monitors (e.g. re-send Moonraker subscribe / Bambu `pushall`)? | **Read cache only** first; add poke command only if Jason still sees staleness after merge + watchdog + poll |
| **Q4** | Refresh control scope? | **One button for all printers** in the Printers section header |
| **Q5** | Add periodic Bambu `pushall` (≤5 min) in the same PR? | **Yes**, low risk, matches SPEC |
| **Q6** | Stale warning thresholds? | Amber **45s**, strong **120s** since last snapshot `updatedAt` |
| **Q7** | Pause auto poll when window hidden? | **Yes**; resync on visible |
| **Q8** | Show stale age in list row vs detail only? | **Detail pane only** when a printer is selected (less noisy) |

Reply with answers or **“defaults”** to approve the plan as written.

---

## 8. References

- User setup: `docs/wiki/Printers.md`
- Original integration spec: `docs/plans/SPEC-printer-integration.md`
- Screenshot: Centauri **Failed** stale vs Orca **50% printing** (Jason, 2026-01-02)