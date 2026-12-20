# Rust release-build compiler warnings cleanup

Planning only. No application code in this change.

**Goal.** Eliminate every Rust compiler warning Jason saw during `npm run tauri build` (release profile, library crate compiled **without** `#[cfg(test)]`). Keep CI honest so the same warnings cannot return on the next Windows build.

**Trigger.** Local `npm run tauri build` on Windows reported **11** warnings (unused `pub use` re-exports in `printers/mod.rs` plus `dead_code` on symbols only referenced from unit tests). Windows CI on this docs PR reproduced the same 11 warnings during `npm run tauri build -- --no-bundle` (`file-library (lib) generated 11 warnings`) and still passed, because warnings are not errors. `cargo test --lib` on that same job printed **5** warnings, not zero: test callers hide some `dead_code`, but unused barrel re-exports still warn.

---

## 1. Audit summary

### 1.1 How release build differs from `cargo test --lib`

| Compile mode | What gets built | Why warnings diverge |
| --- | --- | --- |
| `cargo test --lib --manifest-path src-tauri/Cargo.toml` (CI **Cargo tests** step) | `file_library_lib` with `cfg(test)` enabled; all `#[cfg(test)]` modules and `commands/tests_*.rs` included | Test callers hide `dead_code` for `MemSecretStore`, `MemSecretStore::new`, `PrintersStore::path`, `next_thumbnail_work`, and `PrinterBackendKind`. They also keep two barrel names used: `crate::printers::MemSecretStore` in `commands/tests_printers.rs`, and `crate::printers::MachineState` in `moonraker_client.rs`. Unused re-exports that tests never read still warn. CI log on this PR: **5** lib-test warnings. |
| `npm run tauri build` / `cargo build --release` | Same lib **without** `cfg(test)`; production binary `file-library` from `src/main.rs` | Symbols only referenced from tests vanish from the graph → `dead_code`; redundant `pub use` lines in `printers/mod.rs` are never read → `unused_imports`. CI log on this PR: **11** lib warnings, matching Jason’s list exactly. |

Tauri’s production thumbnail path (`next_thumbnail` in `commands/thumbs.rs`) calls `claim_thumbnail_for_classify` + `classify_thumb` + `complete_thumbnail` directly. It does **not** call `next_thumbnail_work`.

### 1.2 Additional non-test warnings (static pass)

Windows CI for this docs PR (`CI / test`, run `50581390725`) compiled the release lib and printed exactly these 11 rustc warnings. No other rustc warnings appeared in that compile.

Static follow-up (ripgrep for every symbol Jason listed, remaining `printers/mod.rs` re-exports, and the `mcp/mod.rs` barrel):

- Remaining `printers/mod.rs` re-exports **are** used in production: `test_bambu`, `test_moonraker`, `PrinterManager`, `OsSecretStore`, `PrinterSecretStore`, `SecretStore`, `PrinterSnapshot`, `DEFAULT_MOONRAKER_PORT`, `DEFAULT_MQTT_PORT`, `monitor_port`, `probe_tcp`, `validate_document`, `PrinterConfig`, `PrinterKind`, `PrintersDocument`, `PrintersStore`, `PRINTERS_FILE_NAME`, `PRINTERS_FILE_VERSION`.
- `mcp/mod.rs` re-exports `mcp_status_from`, `McpController`, and `McpStatus`; all three are used from `lib.rs` / `commands/mcp.rs` / `commands/runtime.rs`.
- Other `pub(crate)` helpers in `commands/thumbs.rs` (`claim_thumbnail_for_classify`, `complete_thumbnail`, etc.) are used from production Tauri commands in the same file.
- **This cloud agent VM could not re-run `cargo check`** (local Cargo 1.83 vs a registry crate requiring `edition2024`). The Windows CI log is the authoritative warning list for this tree. The implementation PR **must** confirm zero warnings on **Windows** with `dtolnay/rust-toolchain@stable`.

---

## 2. Per-symbol classification

Exact locations are the release-build warning sites. “Prod callers” means code compiled without `cfg(test)`.

| # | Symbol | File:line | Prod callers | Test callers | Classification | Recommended fix |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `run_moonraker_monitor` (re-export) | `printers/mod.rs:15` | None via `crate::printers::…`; `manager.rs` imports `moonraker_client::run_moonraker_monitor` directly | `moonraker_client.rs` `#[cfg(test)]` async tests | **Unused re-export** | Remove from `pub use moonraker_client::{…}`; keep `test_moonraker` (used from `commands/printers.rs`). |
| 2 | `PrinterBackend`, `PrinterBackendKind` (re-export) | `printers/mod.rs:17` | None | None through re-export | **Unused re-export** | Remove `pub use backend::{…}` line. |
| 3 | `NoopPrintLifecycleSink`, `PrintLifecycleSink`, `PrinterLifecycleEvent`, `PrinterLifecycleEventKind` (re-export) | `printers/mod.rs:19` | None via re-export; **prod uses** `manager.rs` + `bambu.rs` import `lifecycle::*` directly | `lifecycle.rs` tests | **Unused re-export** (types stay in prod) | Remove lifecycle `pub use` block; do **not** delete lifecycle types. |
| 4 | `MemSecretStore` (re-export) | `printers/mod.rs:21` | None; prod uses `OsSecretStore` in `lib.rs` | `commands/tests_printers.rs` lines 51, 69, 91, 128, 142 via `crate::printers::MemSecretStore`. `secret.rs` tests call `MemSecretStore::new` inside the private `secret` module, so they do **not** need the barrel. | **Test-only helper, wrongly re-exported** | `#[cfg(test)]` on `MemSecretStore` + impls in `secret.rs`. Keep a test-only barrel: `#[cfg(test)] pub use secret::MemSecretStore;`. Do **not** point tests at `crate::printers::secret::MemSecretStore`: `mod secret` is private, and `commands/tests_printers.rs` is included from `lib.rs`, not from `printers`. |
| 5 | `ConnectionState`, `MachineState` (re-export) | `printers/mod.rs:23` | None via re-export; prod uses `snapshot::*` from submodule paths | `ConnectionState`: no caller uses the barrel (manager tests import `snapshot::ConnectionState`). `MachineState`: one `moonraker_client` test uses `crate::printers::MachineState` (`moonraker_client.rs:328`). That is why `cargo test` warns only about `ConnectionState`. | **Unused re-export** | Remove both names from `pub use snapshot::{…}`; change the moonraker test to `snapshot::MachineState`. Keep `PrinterSnapshot` + port constants (used from `commands/printers.rs` / `store.rs`). |
| 6 | `next_thumbnail_work` | `commands/thumbs.rs:137` | None; `next_thumbnail` command duplicates the pipeline | `commands/tests_thumbs.rs:315` only | **Test-only convenience** | `#[cfg(test)]` on `next_thumbnail_work` (keep `claim_thumbnail_for_classify` / `complete_thumbnail` public to the module for prod). |
| 7 | `PrinterBackendKind` | `printers/backend.rs:5` | None | `backend.rs` `#[cfg(test)]` `printer_backend_kind_maps_from_printer_kind` only | **Phase 2 seam / speculative** | See §3 — remove module or gate entire `backend.rs` until a real implementor exists. |
| 8 | `PrinterBackend` trait | `printers/backend.rs:20` | None | **None.** The mapping test uses `PrinterBackendKind` only. `cargo test` already reports `trait PrinterBackend is never used`. | **Phase 2 seam / speculative** | Same as #7. |
| 9 | `MemSecretStore` struct | `printers/secret.rs:46` | None | See #4 | **Test-only helper** | `#[cfg(test)]` on type + `impl` blocks. |
| 10 | `MemSecretStore::new` | `printers/secret.rs:51` | None | See #4 | **Test-only helper** | Gated with struct (#9). |
| 11 | `PrintersStore::path` | `printers/store.rs:83` | None; `load`/`save` use internal `path` field | `store.rs` `#[cfg(test)]` (`save_cert_fingerprint_updates_only_that_printer`, line 301); `commands/tests_printers.rs` (lines 55, 106, 118, 134) | **Test-only API** | `#[cfg(test)] pub fn path(&self)` |

**Still used in production (not on Jason’s warning list):** `PrintLifecycleSink` / `NoopPrintLifecycleSink` / `PrinterLifecycleEvent*` inside `manager.rs` and `bambu.rs`; `run_moonraker_monitor` inside `manager.rs`; all snapshot enums inside printer monitors. Only the **barrel re-exports** in `mod.rs` are redundant.

---

## 3. Phase 2 seams — `PrinterBackend` / `PrinterBackendKind`

**Context.**

- `docs/PLAN.md` and `docs/plans/SPEC-printer-integration.md` §5.1 describe a unified async `PrinterBackend` for Phase 2 (upload / start / pause / cancel).
- Shipped code uses **concrete monitors** (`run_bambu_monitor`, `run_moonraker_monitor`) and **JSON `printers.json`** (`PrintersStore`), not the SPEC’s SQLite `printers` row + async trait.
- `src-tauri/src/printers/backend.rs` today is a **minimal stub** (`snapshot`, `test_connection` only; no `async_trait`, no `PrinterManager` implementors). The only reference is a unit test that `PrinterKind` maps to `PrinterBackendKind`.

**Trade-offs (Jason picks one in the implementation PR):**

| Option | Action | Pros | Cons |
| --- | --- | --- | --- |
| **A — Karpathy default (recommended)** | Delete `backend.rs` and `mod backend;` until the first PR that introduces a real `MoonrakerBackend` / `BambuLanBackend` | Zero speculative code; release warnings gone; SPEC remains the contract | Re-add trait when Phase 2 starts (expected anyway — SPEC trait shape differs from today’s stub) |
| **B — Keep contract file** | `#[cfg(test)] mod backend;` or move stub + mapping test under `#[cfg(test)]` | Preserves a compile-time reminder of `PrinterKind` ↔ backend kind | Still no prod implementor; easy for the file to rot vs SPEC |
| **C — Allow dead code** | `#[allow(dead_code)]` on trait/enum | Trivial diff | Hides future warnings; violates “zero warning” goal |

**Recommendation:** **Option A** unless Jason wants a visible stub until Phase 2 wiring starts. Lifecycle types (**not** the backend trait) stay — they are already exercised in production via `NoopPrintLifecycleSink` pending `PrintLifecycleService` (SPEC §5.5, `PLAN-mcp-autotag-and-print-lifecycle.md`).

---

## 4. Why CI did not catch this

| CI step | `.github/workflows/ci.yml` | Catches release warnings? |
| --- | --- | --- |
| `npm run tauri build -- --no-bundle` | Yes (line 35–36) | **Prints** the 11 warnings today; job does **not** fail on warnings. Confirmed on this docs PR. |
| `cargo test --lib …` | Yes (line 44–45) | **Partial.** Test callers hide `dead_code` for test-only helpers (`#[cfg(test)]` compiles those callers). Unused barrel re-exports still print. This docs PR’s job showed 5 lib-test warnings and still passed. |

So Jason’s local release build and CI’s Tauri build both **show** the same 11 warnings, but only a human (or a new gate) treats them as failures. `cargo test` alone is insufficient, and it is not warning-clean either.

### 4.1 Prevention (implementation PR adds one lightweight gate)

Add a dedicated step **after** `Generate ACL manifests` (`npm run tauri build -- --no-bundle`). That step already compiles the same lib; a later Cargo command reuses the cache. Do not put a bare `cargo check` before Tauri/ACL generation unless a local run proves it works.

```yaml
- name: Rust lib warnings as errors
  env:
    RUSTFLAGS: -D warnings
  run: cargo build --locked --release --manifest-path src-tauri/Cargo.toml --lib
```

Notes:

- CI attributed all 11 warnings to `file-library (lib)`, not to the `file-library` binary. Gate the **lib**.
- `--release` matches `tauri build`. `cargo check --bins` is a weaker substitute: the binary depends on the lib, and rustc often hides dependency warnings.
- `-D warnings` turns the exact `unused_imports` / `dead_code` Jason saw into hard errors.
- Do **not** add `-D clippy::all` in this cleanup unless a baseline Windows clippy run is already clean. Clippy is a different lint set and can fail CI for unrelated nits.
- Keep existing `cargo test --lib` unchanged (368 tests on this PR).
- Optional: duplicate the same `-D warnings` lib build in `.github/workflows/release.yml` so tagged releases cannot ship with warnings even if someone skips PR CI.

Do **not** rely on only `cargo test` or only Vitest for this class of defect.

---

## 5. Implementation plan (surgical file list)

Single implementation PR after Jason approves this plan. Branch: `cursor/rust-release-warnings-65d2` (or stacked topic name). **No version bump** unless shipping a release for other reasons.

### 5.1 `src-tauri/src/printers/mod.rs`

- Remove unused `pub use` lines per §2 (keep: `PrinterManager`, `test_bambu`, `test_moonraker`, `PrinterSecretStore`, `SecretStore`, `OsSecretStore`, `PrinterSnapshot`, store types, `PRINTERS_*`, port constants).
- Drop `MemSecretStore` from the always-on `pub use secret::{…}` list. Add `#[cfg(test)] pub use secret::MemSecretStore;` so `commands/tests_printers.rs` can keep `crate::printers::MemSecretStore`.
- If **Option A** for backend: remove `mod backend;` and backend `pub use`. The mapping test in `backend.rs` goes away with the file.

### 5.2 `src-tauri/src/printers/backend.rs`

- **Option A:** delete file (preferred).
- **Option B:** wrap entire file contents in `#[cfg(test)]` and use `#[cfg(test)] mod backend;` in `mod.rs`.

### 5.3 `src-tauri/src/printers/secret.rs`

- Add `#[cfg(test)]` to `MemSecretStore` struct and both `impl` blocks.
- Leave `commands/tests_printers.rs` on `crate::printers::MemSecretStore` (five call sites). The test-only re-export in `mod.rs` keeps that path valid. Do not import the private `secret` module from `lib.rs` tests.

### 5.4 `src-tauri/src/printers/store.rs`

- Add `#[cfg(test)]` to `pub fn path(&self)`.

### 5.5 `src-tauri/src/commands/thumbs.rs`

- Add `#[cfg(test)]` to `next_thumbnail_work` only.

### 5.6 `src-tauri/src/printers/moonraker_client.rs` (if needed)

- In the `#[cfg(test)]` module, replace `crate::printers::MachineState` (`moonraker_client.rs:328`) with `crate::printers::snapshot::MachineState` after the snapshot re-export trim.

### 5.7 `.github/workflows/ci.yml` (+ optional `release.yml`)

- Add §4.1 `cargo build --release --lib` step with `RUSTFLAGS: -D warnings`.

**Out of scope:** TypeScript changes, behavioral changes to printers/thumbs/MCP, SPEC edits.

---

## 6. Verification (implementation PR)

Compiler-warning work is **not** verified by new failing runtime tests. Success means **zero warnings** on the release graph and **unchanged behavior**.

| Check | Command / criterion |
| --- | --- |
| Warning gate (new) | `RUSTFLAGS=-D warnings cargo build --locked --release --manifest-path src-tauri/Cargo.toml --lib` → **0 errors** on `windows-latest` |
| Release parity | `npm run tauri build -- --no-bundle` → no `warning:` lines in Rust compile output |
| Rust tests | `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1` → all pass (**368** tests on this docs PR) |
| Frontend unit | `npm run test:unit` → Vitest pass, 80%+ coverage gates (**720** tests on this docs PR) |
| Meta npm | `npm test` → scripts pass |
| Windows CI | Full `.github/workflows/ci.yml` **`test`** job green |
| Graph coverage | Per `.cursor/rules/graph-coverage.mdc`: `node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`; document ratios/gaps/blast radius in the implementation PR body; add tests only if the cleanup exposes new untested **production** paths (unlikely for `#[cfg(test)]` gates) |
| Review | `/review-bugbot` on the implementation PR (or document manual review) |

**TDD note:** Follow `.cursor/rules/tdd-rules.mdc` for behavioral features. For this warning cleanup, the “red → green” loop is: introduce the CI `-D warnings` lib build (or run it locally) so warnings **fail the build**, apply §5 edits, re-run until that command and `tauri build` are clean. Do not add tests whose only purpose is to call `PrintersStore::path` or `next_thumbnail_work` from non-test code.

---

## 7. Decisions (Jason — before implementation PR)

1. **`PrinterBackend` stub:** Option **A** (delete until Phase 2 implementor), **B** (test-only module), or **C** (`allow(dead_code)`) — §3.
2. **CI gate:** Approve adding `cargo build --release --lib` with `RUSTFLAGS=-D warnings` to `ci.yml` (and optionally `release.yml`).

---

## Plan-PR review notes

`/review-bugbot` is not available as a runnable command in this agent environment, and this PR has no Bugbot review comments. Manual review against the tree and against Windows CI logs for this PR:

- Docs-only: the branch diff vs `main` is `docs/plans/PLAN-rust-release-warnings-cleanup.md` only.
- Windows `CI / test` printed the same 11 release warnings Jason listed, with the same file:line sites. No extra rustc warnings.
- `cargo test --lib` printed 5 warnings (unused barrel re-exports plus unused `PrinterBackend`). Tests hide the other `dead_code` items.
- Corrected plan bugs found in review: `PrinterBackend` has no test caller; `mod secret` is private so tests cannot import `crate::printers::secret::MemSecretStore`; CI should deny rustc warnings on the **lib**, not introduce unverified `clippy::all`.
- Remaining `printers/mod.rs` and `mcp/mod.rs` re-exports have production callers.
- No signing secrets. No production code in this PR.

## Implementation PR checklist

- [ ] Jason approves §7 decisions
- [ ] Apply §5 file changes
- [ ] Add §4.1 CI `-D warnings` lib build
- [ ] `RUSTFLAGS=-D warnings cargo build --release --lib` clean on Windows
- [ ] `npm run tauri build -- --no-bundle` warning-free
- [ ] `cargo test --lib` and `npm run test:unit` green
- [ ] Graph-coverage summary in implementation PR body (per repo skill)
- [ ] `/review-bugbot` or manual review on implementation PR
- [ ] Do **not** merge until Jason merges