# Rust release-build compiler warnings cleanup

Planning only. No application code in this change.

**Goal.** Eliminate every Rust compiler warning Jason saw during `npm run tauri build` (release profile, library crate compiled **without** `#[cfg(test)]`). Keep CI honest so the same warnings cannot return on the next Windows build.

**Trigger.** Local `npm run tauri build` on Windows reported **11** warnings (unused `pub use` re-exports in `printers/mod.rs` plus `dead_code` on symbols only referenced from unit tests). `cargo test --lib` on CI stayed green because test modules call those symbols.

---

## 1. Audit summary

### 1.1 How release build differs from `cargo test --lib`

| Compile mode | What gets built | Why warnings diverge |
| --- | --- | --- |
| `cargo test --lib --manifest-path src-tauri/Cargo.toml` (CI **Cargo tests** step) | `file_library_lib` with `cfg(test)` enabled; all `#[cfg(test)]` modules and `commands/tests_*.rs` included | Test-only callers satisfy `dead_code` and keep some re-export names “used” inside `#[cfg(test)]` blocks (e.g. `moonraker_client` integration test imports `crate::printers::MachineState`). |
| `npm run tauri build` / `cargo build --release` | Same lib **without** `cfg(test)`; production binary `file-library` from `src/main.rs` | Symbols only referenced from tests vanish from the graph → `dead_code`; redundant `pub use` lines in `printers/mod.rs` are never read → `unused_imports`. |

Tauri’s production thumbnail path (`next_thumbnail` in `commands/thumbs.rs`) calls `claim_thumbnail_for_classify` + `classify_thumb` + `complete_thumbnail` directly. It does **not** call `next_thumbnail_work`.

### 1.2 Additional non-test warnings (static pass)

Repo-wide static audit (ripgrep for every symbol Jason listed, plus review of `src-tauri/src/**` for other `pub use` barrels and test-only `*_work` helpers):

- **No additional release-only `dead_code` / `unused_imports` were found** beyond the 11 warnings below. Other `pub(crate)` helpers in `commands/thumbs.rs` (`claim_thumbnail_for_classify`, `complete_thumbnail`, etc.) are used from production Tauri commands in the same file.
- **This cloud agent VM could not run `cargo check --bins` / `cargo clippy --bins`** (local Cargo 1.83 vs a registry crate requiring `edition2024`). The implementation PR **must** confirm zero warnings on **Windows** with the same toolchain CI uses (`dtolnay/rust-toolchain@stable` in `.github/workflows/ci.yml`).

---

## 2. Per-symbol classification

Exact locations are the release-build warning sites. “Prod callers” means code compiled without `cfg(test)`.

| # | Symbol | File:line | Prod callers | Test callers | Classification | Recommended fix |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `run_moonraker_monitor` (re-export) | `printers/mod.rs:15` | None via `crate::printers::…`; `manager.rs` imports `moonraker_client::run_moonraker_monitor` directly | `moonraker_client.rs` `#[cfg(test)]` async tests | **Unused re-export** | Remove from `pub use moonraker_client::{…}`; keep `test_moonraker` (used from `commands/printers.rs`). |
| 2 | `PrinterBackend`, `PrinterBackendKind` (re-export) | `printers/mod.rs:17` | None | None through re-export | **Unused re-export** | Remove `pub use backend::{…}` line. |
| 3 | `NoopPrintLifecycleSink`, `PrintLifecycleSink`, `PrinterLifecycleEvent`, `PrinterLifecycleEventKind` (re-export) | `printers/mod.rs:19` | None via re-export; **prod uses** `manager.rs` + `bambu.rs` import `lifecycle::*` directly | `lifecycle.rs` tests | **Unused re-export** (types stay in prod) | Remove lifecycle `pub use` block; do **not** delete lifecycle types. |
| 4 | `MemSecretStore` (re-export) | `printers/mod.rs:21` | None; prod uses `OsSecretStore` in `lib.rs` | `commands/tests_printers.rs`, `secret.rs` `#[cfg(test)]` | **Test-only helper, wrongly re-exported** | `#[cfg(test)]` on `MemSecretStore` + impls in `secret.rs`; drop from `mod.rs` `pub use` (tests import `crate::printers::secret::MemSecretStore` or `#[cfg(test)] pub use` in `secret.rs` only). |
| 5 | `ConnectionState`, `MachineState` (re-export) | `printers/mod.rs:23` | None via re-export; prod uses `snapshot::*` from submodule paths | Many printer module tests; one `moonraker_client` test uses `crate::printers::MachineState` | **Unused re-export** | Remove from `pub use snapshot::{…}`; change that one test to `snapshot::MachineState` if needed. Keep `PrinterSnapshot` + port constants (used from `commands/printers.rs` / `store.rs`). |
| 6 | `next_thumbnail_work` | `commands/thumbs.rs:137` | None; `next_thumbnail` command duplicates the pipeline | `commands/tests_thumbs.rs:315` | **Test-only convenience** | `#[cfg(test)]` on `next_thumbnail_work` (keep `claim_thumbnail_for_classify` / `complete_thumbnail` public to the module for prod). |
| 7 | `PrinterBackendKind` | `printers/backend.rs:5` | None | `backend.rs` `#[cfg(test)]` `printer_backend_kind_maps_from_printer_kind` only | **Phase 2 seam / speculative** | See §3 — remove module or gate entire `backend.rs` until a real implementor exists. |
| 8 | `PrinterBackend` trait | `printers/backend.rs:20` | None | Same test as above (indirect) | **Phase 2 seam / speculative** | Same as #7. |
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
| `npm run tauri build -- --no-bundle` | Yes (line 35–36) | **Prints** warnings today; job does **not** fail on warnings |
| `cargo test --lib …` | Yes (line 44–45) | **No** — compiles test code that references “dead” symbols |

So Jason’s local release build and CI’s Tauri build both **show** the same warnings, but only a human (or a new gate) treats them as failures. `cargo test` alone is insufficient.

### 4.1 Prevention (implementation PR adds one lightweight gate)

Add a dedicated step after **Setup Rust** (before or after `npm run tauri build`, either is fine):

```yaml
- name: Rust release warnings (bins + lib, no tests)
  env:
    RUSTFLAGS: -D warnings
  run: cargo clippy --locked --manifest-path src-tauri/Cargo.toml --bins --lib -- -D clippy::all
```

Notes:

- `--bins --lib` matches the Tauri artifact without pulling in `#[cfg(test)]` unit test modules from `lib.rs` includes.
- `-D warnings` turns the exact `unused_imports` / `dead_code` Jason saw into hard errors.
- Keep existing `cargo test --lib` unchanged (still 368+ Rust tests).
- Optional: duplicate the same command in `.github/workflows/release.yml` so tagged releases cannot ship with warnings even if someone skips PR CI.

Do **not** rely on only `cargo test` or only Vitest for this class of defect.

---

## 5. Implementation plan (surgical file list)

Single implementation PR after Jason approves this plan. Branch: `cursor/rust-release-warnings-65d2` (or stacked topic name). **No version bump** unless shipping a release for other reasons.

### 5.1 `src-tauri/src/printers/mod.rs`

- Remove unused `pub use` lines per §2 (keep: `PrinterManager`, `test_bambu`, `test_moonraker`, `PrinterSecretStore`, `SecretStore`, `OsSecretStore`, `PrinterSnapshot`, store types, `PRINTERS_*`, port constants).
- If **Option A** for backend: remove `mod backend;` and backend `pub use`.

### 5.2 `src-tauri/src/printers/backend.rs`

- **Option A:** delete file (preferred).
- **Option B:** wrap entire file contents in `#[cfg(test)]` and use `#[cfg(test)] mod backend;` in `mod.rs`.

### 5.3 `src-tauri/src/printers/secret.rs`

- Add `#[cfg(test)]` to `MemSecretStore` struct and both `impl` blocks.
- Update `commands/tests_printers.rs` imports to `crate::printers::secret::MemSecretStore` (five call sites).

### 5.4 `src-tauri/src/printers/store.rs`

- Add `#[cfg(test)]` to `pub fn path(&self)`.

### 5.5 `src-tauri/src/commands/thumbs.rs`

- Add `#[cfg(test)]` to `next_thumbnail_work` only.

### 5.6 `src-tauri/src/printers/moonraker_client.rs` (if needed)

- In `#[cfg(test)]` module, replace `crate::printers::MachineState` with `crate::printers::snapshot::MachineState` after snapshot re-export trim.

### 5.7 `.github/workflows/ci.yml` (+ optional `release.yml`)

- Add §4.1 `cargo clippy` step with `RUSTFLAGS: -D warnings`.

**Out of scope:** TypeScript changes, behavioral changes to printers/thumbs/MCP, SPEC edits.

---

## 6. Verification (implementation PR)

Compiler-warning work is **not** verified by new failing runtime tests. Success means **zero warnings** on the release graph and **unchanged behavior**.

| Check | Command / criterion |
| --- | --- |
| Warning gate (new) | `RUSTFLAGS=-D warnings cargo clippy --locked --manifest-path src-tauri/Cargo.toml --bins --lib` → **0 errors** on `windows-latest` |
| Release parity | `npm run tauri build -- --no-bundle` → no `warning:` lines in Rust compile output |
| Rust tests | `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1` → all pass (368+ tests) |
| Frontend unit | `npm run test:unit` → Vitest pass, 80%+ coverage gates (720+ tests) |
| Meta npm | `npm test` → scripts pass |
| Windows CI | Full `.github/workflows/ci.yml` **`test`** job green |
| Graph coverage | Per `.cursor/rules/graph-coverage.mdc`: `node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`; document ratios/gaps/blast radius in the implementation PR body; add tests only if the cleanup exposes new untested **production** paths (unlikely for `#[cfg(test)]` gates) |
| Review | `/review-bugbot` on the implementation PR (or document manual review) |

**TDD note:** Follow `.cursor/rules/tdd-rules.mdc` for behavioral features. For this warning cleanup, the “red → green” loop is: introduce the CI clippy step (or run locally) so warnings **fail the build**, apply §5 edits, re-run until clippy and `tauri build` are clean. Do not add tests whose only purpose is to call `PrintersStore::path` or `next_thumbnail_work` from non-test code.

---

## 7. Decisions (Jason — before implementation PR)

1. **`PrinterBackend` stub:** Option **A** (delete until Phase 2 implementor), **B** (test-only module), or **C** (`allow(dead_code)`) — §3.
2. **CI gate:** Approve adding `cargo clippy --bins --lib` with `-D warnings` to `ci.yml` (and optionally `release.yml`).

---

## Plan-PR review notes

This docs-only PR was reviewed against the current tree (`printers/mod.rs` barrel, `manager.rs` import paths, `thumbs.rs` `next_thumbnail` vs `next_thumbnail_work`, `SPEC-printer-integration.md` Phase 1/2 table, `.github/workflows/ci.yml` steps). No production Rust or TypeScript was modified.

## Implementation PR checklist

- [ ] Jason approves §7 decisions
- [ ] Apply §5 file changes
- [ ] Add §4.1 CI clippy step
- [ ] `RUSTFLAGS=-D warnings cargo clippy --bins --lib` clean on Windows
- [ ] `npm run tauri build -- --no-bundle` warning-free
- [ ] `cargo test --lib` and `npm run test:unit` green
- [ ] Graph-coverage summary in implementation PR body (per repo skill)
- [ ] `/review-bugbot` or manual review on implementation PR
- [ ] Do **not** merge until Jason merges