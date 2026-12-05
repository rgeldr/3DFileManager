# Product plan (agent tasks)

Planning sections for upcoming work. Each section is planning-only until an implementation PR is opened. Agent implementation plans with step-by-step TDD also live under `.cursor/plans/` and `docs/plans/` when a feature needs a long standalone doc.

**Global constraints for every implementation PR derived from this file:**

- Karpathy: minimum code, surgical diffs. Touch only what the task requires.
- Test-first (TDD): write failing unit tests that specify behavior, then implement. Pure visual layout/CSS tweaks are exempt only when named explicitly in the task.
- Unit tests for all new and changed functions; `npm run test:unit` must keep Vitest statement/branch/function/line gates at **80%+** (see `vitest.config.ts`).
- After the implementation diff exists, run `.cursor/skills/graph-coverage` (`node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"`), add tests for gaps in new/changed symbols, and re-run until those gaps are closed. Include ratios and blast radius in the implementation PR description.
- Version bumps only through `npm run version:bump` / `npm run release` — never hand-edit version fields.

---

## Inspector 3D preview — easier rotation on all axes

**Status:** not started (plan only).

**Problem (Jason).** The 3D object preview in the right inspector feels odd when spinning the model to see all angles. Users expect easy control over rotation on all three axes.

### Investigation findings

| Topic | What the code does today | Why it feels odd |
| --- | --- | --- |
| **Library** | [three.js](https://threejs.org/) `^0.180.0` (`package.json`). Inspector mesh preview is built entirely in `src/components/Viewer.tsx`. | — |
| **Controls** | `OrbitControls` from `three/addons/controls/OrbitControls.js` (`Viewer.tsx` lines 125–126). `enableDamping = true`; no other options are set (defaults apply). | **OrbitControls is not free 3-axis rotation.** Drag maps to **azimuth** (around world **+Y**) and **polar angle** (elevation). There is **no roll**. You cannot “twist” the view around the camera forward axis. Near the poles (`minPolarAngle` 0 / `maxPolarAngle` π by default), horizontal drag slows and can feel like the view **flips or fights** (gimbal-like behavior while still clamped to Y-up). |
| **Scene up-axis** | Three.js default **Y-up**. Loaders add geometry with **no reorientation**: `STLLoader`, `OBJLoader`, `ThreeMFLoader` (`Viewer.tsx` 169–181). | Many print meshes (STL/3MF from slicers/CAD) are authored **Z-up**. They appear “on their side” in a Y-up scene, so “drag up/down” does not match the model’s natural axes and orbit feels wrong even when centering is correct. |
| **Pivot / centering** | After load, axis-aligned bounding box center is subtracted so the group orbits around the origin; `controls.target` is `(0,0,0)` (`Viewer.tsx` 183–193). | Pivot at geometric center is reasonable; this is **not** the main issue unless a file has far-off stray geometry (then the pivot feels wrong — out of scope unless reported). |
| **Camera framing** | Inline in `Viewer.tsx`: `radius = max(extent) * 0.6`, `camera.position.set(radius, radius*0.75, radius)`, `lookAt(0,0,0)`. | Thumb/worker path uses a **different** `fitCamera` in `src/workers/meshParse.worker.ts` and `src/lib/renderThumb.ts` (FOV-based distance, direction `(1,0.8,1)`). Preview vs thumbnail may start from inconsistent angles (minor; optional unify). |
| **Pane size / input** | Preview height defaults 240px, resizable via `src/components/Inspector.tsx` + `src/hooks/usePreviewSplitter.ts` + `src/lib/previewSplit.ts`. Canvas is `width/height: 100%` (`src/styles/inspector.css`). | Small target + damping lag can make fine rotation feel mushy. No touch-specific tuning. |
| **User docs** | Wiki says “Drag to orbit” (`docs/wiki/Preview-and-Details.md`). | Docs match OrbitControls, not true arbitrary-axis inspection. |

**Concrete file map**

- `src/components/Inspector.tsx` — hosts `<Viewer file={file} />` in the pinned right pane.
- `src/components/Viewer.tsx` — WebGL renderer, `OrbitControls`, loaders, centering, animation loop.
- `src/components/Viewer.test.tsx` — unit tests for helpers and text preview only; **no tests for mesh controls or framing**.
- `src/lib/renderThumb.ts`, `src/workers/meshParse.worker.ts` — shared mesh load + `fitCamera` for thumbnails (not used by `Viewer` today).

### Recommended approach (primary)

**Replace `OrbitControls` with `TrackballControls`** (`three/addons/controls/TrackballControls.js`) in the inspector mesh preview only.

**Rationale**

- **Smallest behavioral fix** for “rotate on all three axes”: trackball rotates the camera in screen space without locking world Y, so users can roll and inspect undersides without polar clamp weirdness.
- Same three.js addon import style as today; no new dependencies.
- Surgical: one component plus a tiny extracted helper module for setup/tests; thumbnails and workers stay unchanged.

**Implementation sketch**

1. Add `src/lib/previewOrbit.ts` (name can be `previewTrackball.ts`) exporting:
   - `createPreviewControls(camera, domElement)` → configured `TrackballControls` (consider slightly lower damping or `rotateSpeed` tune for a ~240px pane).
   - `framePreviewGroup(group, camera)` — move today's bounding-box center + camera distance math out of `Viewer.tsx` (pure functions, unit-testable).
   - `applyPrintUpAxis(group)` — optional **single** fixed rotation (e.g. `group.rotation.x = -Math.PI / 2`) applied **once after load** so typical Z-up STLs sit upright in Y-up; document assumption below.
2. `Viewer.tsx`: swap control type; call helpers after load; on cleanup, `controls.dispose()` as today.
3. **Minimal chrome** (still small diff): a compact row above or over the canvas with **Reset view** (restore initial camera + target from `framePreviewGroup`) and **preset views** Front / Top / Side / Iso (set camera position on a sphere around origin; keep target at center). No axis gizmo in the first PR unless tests stay trivial.

**Assumptions**

- “All three axes” means **free inspection rotation** (including roll), not CAD-style constraint to model X/Y/Z gizmos.
- One **global** Z-up→Y-up correction for mesh previews is acceptable for STL/OBJ/3MF in this app (slicer norm). Files already authored Y-up will look rotated; if that shows up in practice, follow-up can gate correction by format or user setting (out of scope here).
- Scope is **inspector live preview** only, not thumbnail rendering or `meshParse.worker.ts`.
- No persistence of camera pose across file changes (reset on each load) unless tests later require it.

### Alternatives (brief)

| Option | Pros | Cons |
| --- | --- | --- |
| **ArcballControls** | Modern arcball feel, similar freedom to trackball | Slightly newer API surface; same integration cost; pick if trackball feels archaic in manual test |
| **Keep OrbitControls** + Shift-drag for roll | Familiar orbit for some users | Non-standard; still polar clamps; more code than swapping controls |
| **Axis rotate buttons (+/-90°)** only | Very explicit | Poor for continuous inspection; best as **supplement** to trackball, not replacement |
| **Axis sliders** | Fine control | Heavy UI in a 240px-tall pane; accessibility burden |
| **Three.js ViewHelper / external axis gizmo** | Visual orientation | Extra UI complexity and test surface; defer |
| **Unify `fitCamera` with worker/thumb** | Consistent default angle everywhere | Nice cleanup; not required to fix inspector rotation |

### Files to change (implementation PR)

| File | Change |
| --- | --- |
| `src/lib/previewTrackball.ts` (new) | `createPreviewControls`, `framePreviewGroup`, `cameraPresetPosition(preset, radius)`, optional `applyPrintUpAxis` |
| `src/lib/previewTrackball.test.ts` (new) | TDD specs for framing math, preset directions, up-axis rotation |
| `src/components/Viewer.tsx` | Use trackball + helpers; wire Reset / preset buttons |
| `src/components/Viewer.test.tsx` | Tests for preset/reset **behavior** via exported helpers or shallow controls mock; extend if UI buttons get `aria-label`s |
| `src/styles/inspector.css` | Minimal layout for preview toolbar (named exempt: spacing/position only if tests cover behavior separately) |
| `docs/wiki/Preview-and-Details.md` | Update copy: drag to rotate freely; mention Reset / view buttons |

Do **not** change: `package.json` version, thumb worker framing (unless optionally unified in a follow-up).

### Tests (write first — TDD)

1. **`previewTrackball.test.ts`**
   - `framePreviewGroup` centers object at origin and places camera at finite distance proportional to bbox (assert vector lengths / target zero).
   - `cameraPresetPosition('top' | 'front' | …)` returns unit-scaled directions consistent with presets (e.g. top ≈ +Y).
   - `applyPrintUpAxis` applies exactly one −90° X rotation (or chosen convention).
2. **`Viewer.test.tsx`** (if toolbar added)
   - Renders Reset and preset buttons with accessible names when mesh preview is ready (mock fetch/load path or test button wiring through extracted callbacks).
3. **Regression**
   - Existing `Viewer` helper tests and inspector splitter tests stay green (`npm run test:unit`).

### Success criteria

- With a mesh file selected, dragging the preview rotates the model **without** Y-up orbit lock or pole flip behavior; user can bring any face toward the camera including roll.
- **Reset view** returns to the same framed pose as initial load.
- Preset buttons jump to recognizable orthographic-ish views (front/top/side/iso) centered on the model.
- Typical Z-up STL appears upright after load (per assumption).
- `npm run test:unit` passes with **80%+** coverage gates; graph-coverage report on the implementation PR shows new/changed symbols covered.
- Wiki preview section matches behavior.

### Implementation PR checklist

- [ ] Branch `cursor/inspector-3d-rotation-2ac5` (or similar) off `main`
- [ ] TDD tests merged with feature code
- [ ] `node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"` — document ratios and close gaps
- [ ] `npm run version:bump` once tests pass (November/October rules in `scripts/version.mjs`)
- [ ] No merge until Jason reviews; optional `/review-bugbot` per team habit

---

## GitHub Actions — Windows release build and installer upload

**Status:** not started (plan only).

**Problem (Jason).** Releases are built and published manually on a Windows machine (`README.md` § Release). There is no `.github/workflows/` today. Goal: a GitHub build that runs tests, produces the NSIS installer, creates a GitHub Release for the version tag, and attaches the installer (and updater artifacts).

### Investigation findings

| Topic | Location / behavior |
| --- | --- |
| **App stack** | **Tauri 2** desktop app: React 19 + Vite 7 + TypeScript in `src/`; Rust crate `file-library` in `src-tauri/`. Entry: `src-tauri/src/main.rs`, commands in `src-tauri/src/lib.rs`. |
| **Windows installer** | `src-tauri/tauri.conf.json` → `bundle.targets`: **`["nsis"]`** only (no MSI). Custom NSIS template: `src-tauri/windows/installer.nsi`. `bundle.windows.nsis.installMode`: `currentUser`. Product name **3D File Library** → NSIS filename pattern `3D File Library_<version>_x64-setup.exe`; GitHub asset names use dots instead of spaces (`3D.File.Library_<version>_x64-setup.exe`, per `README.md`). |
| **Tauri CLI wrapper** | `package.json` `"tauri": "node scripts/with-mingw.mjs"`. On **MSVC** hosts (default on `windows-latest` in Actions), `scripts/with-mingw.mjs` delegates to `@tauri-apps/cli` unchanged. MinGW wiring applies only when the effective Rust triple contains `windows-gnu` (`scripts/mingw-target.mjs`). |
| **Version fields (must stay in sync)** | `package.json` `version`, `src-tauri/tauri.conf.json` `version`, `src-tauri/Cargo.toml` `version` (+ `src-tauri/Cargo.lock` package entry). Bumped together by `scripts/version.mjs`. |
| **`npm run version:check`** | `node scripts/version.mjs check` — asserts all three versions match, `YY.MM.N` pattern, and **`YY.MM` is the current calendar month** (`scripts/version.mjs` `check()`). Invoked automatically via `tauri.conf.json` `build.beforeBuildCommand`: `npm run version:check && npm run build`. A stale month in `main` **fails any `tauri build` until `npm run version:bump`**. |
| **`npm run version:bump`** | `node scripts/version.mjs bump` — increments `N` within the current month or resets to `.1` on month rollover. Writes `package.json`, `package-lock.json`, `tauri.conf.json`, `Cargo.toml`, `Cargo.lock`. **Does not** create git tags, changelog, or GitHub releases. |
| **`npm run release`** | `tauri build && node scripts/make-latest-json.mjs` (`package.json`). **Does not** tag or publish. Requires a **signed** build: `scripts/make-latest-json.mjs` exits if `src-tauri/target/release/bundle/nsis/<name>_<version>_x64-setup.exe.sig` is missing. |
| **Updater (in use)** | `@tauri-apps/plugin-updater` in `package.json`; Rust `tauri-plugin-updater`; config `src-tauri/tauri.conf.json` `plugins.updater` (pubkey + `latest.json` URL on `rgeldr/3DFileManager` releases). Frontend: `src/lib/appUpdate.ts`. `bundle.createUpdaterArtifacts`: **true**. **CI release must sign** (`TAURI_SIGNING_*`) and upload **`.exe`**, **`.exe.sig`**, and **`latest.json`**. |
| **Release signing (local today)** | `README.md` § Release: set `TAURI_SIGNING_PRIVATE_KEY` and optional `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in PowerShell before build. Pubkey committed in `tauri.conf.json`; private key must not be committed. |
| **Release notes for `latest.json`** | `scripts/make-latest-json.mjs`: `process.env.RELEASE_NOTES` or default ``Release ${version}``. GitHub Release body can be generated separately (see design below). |
| **Git tags (existing convention)** | **No `v` prefix.** Tag equals app version, e.g. `26.11.2`. `latest.json` URLs use `releases/download/26.11.2/` (`README.md`). |
| **Tests** | `npm test` — `scripts/version.test.mjs`, `scripts/mingw-target.test.mjs`, `scripts/check-capabilities.mjs`, `scripts/check-capabilities-windows.mjs`, `scripts/rust-coverage.test.mjs`. **`check-capabilities*.mjs` require** `src-tauri/gen/schemas/acl-manifests.json` (generated after a Tauri/cargo build). `npm run test:unit` — Vitest with **80%** statement/branch/function/line floors (`vitest.config.ts`). `npm run test:coverage:rust` — `scripts/rust-coverage.mjs` (`cargo llvm-cov`, production ignore regex, region/function/line floors in that script). `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1` (`README.md`). |
| **GitHub Actions** | **None** today (no `.github/workflows/`). |

### Recommended design (simplest fit for current release flow)

Two workflows: **CI** (continuous validation) and **Release** (tag-driven publish). Keep version bumps and tagging **manual** on Jason’s machine; automation only validates, builds, and uploads.

#### Workflow A — `ci.yml` (push to `main`, pull_request)

| Step | Purpose |
| --- | --- |
| Runner | `windows-latest` (matches ship target; catches Windows-only tests in `check-capabilities-windows.mjs`). |
| Toolchains | `actions/setup-node` (read version from `package.json` / lockfile, `cache: npm`) + `dtolnay/rust-toolchain@stable` (or `swatinem/rust-cache`) with `cache-key` including `src-tauri/Cargo.lock`. |
| Install | `npm ci` |
| ACL manifest | One-time **`npm run tauri build -- --no-bundle`** *or* `cargo build --manifest-path src-tauri/Cargo.toml` so `src-tauri/gen/schemas/acl-manifests.json` exists before `npm test`. Prefer **`--no-bundle`** if supported by CLI version (^2.8.4) to avoid NSIS work on every PR; fallback: full `cargo build` in `src-tauri`. |
| Tests | `npm test` → `npm run test:unit` → `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1`. |
| Rust coverage gate (optional on PR) | **Recommend PR + `main`:** install `cargo llvm-cov` (e.g. `tauri-apps/tauri-action` docs or `cargo install cargo-llvm-cov`), then `npm run test:coverage:rust`. Omit on draft PRs only if runtime is a problem. |
| **No** release, **no** signing secrets required on fork PRs (use `pull_request` without secrets; same test steps). |

**Worth it:** Yes. Catches regressions before tagging; mirrors local test commands in `README.md`. Does not replace release signing requirements.

#### Workflow B — `release.yml` (tag push + `workflow_dispatch`)

**Triggers**

1. **`push` tags** matching `26.*` (numeric `YY.MM.N` — aligns with existing tags; **not** `v*`).
2. **`workflow_dispatch`** with optional input `version` for dry runs on a branch (implementation: checkout ref, verify input matches `npm run version:check` output when provided).

**Permissions**

```yaml
permissions:
  contents: write
```

(Default `GITHUB_TOKEN` can create releases and upload assets when `contents: write` is set.)

**Job steps (single job, `windows-latest`)**

1. Checkout (full history optional; tags need fetch-depth 0 if using changelog tools).
2. Setup Node + Rust (same as CI, with caching).
3. `npm ci`
4. **Tag ↔ version check** (new script; see Tests below): e.g. `node scripts/version.mjs check-tag` with `GITHUB_REF_NAME` or dispatch input — must equal agreed project version from `version.mjs` `agreedVersion()`. Reject `v26.11.2` unless we explicitly add strip logic (prefer **document** “tag without v” to match `README.md`).
5. Run same test suite as CI **before** bundle (including generate ACL manifest if not already from build).
6. **Signing env** (repository secrets, required for this app’s updater):
   - `TAURI_SIGNING_PRIVATE_KEY` — key file contents or path string (match local PowerShell pattern in `README.md`).
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — if the key is password-protected.
7. **Build + updater manifest:** `npm run release` (runs `version:check`, frontend build, `tauri build`, `make-latest-json.mjs`). Optional: set `RELEASE_NOTES` from a workflow input or from assembled GitHub release notes.
8. **Upload artifacts to GitHub Release** for the tag:
   - `3D.File.Library_<version>_x64-setup.exe` (note dot substitution),
   - matching `.exe.sig`,
   - `latest.json` from `src-tauri/target/release/bundle/nsis/`.

**Release creation options (pick one in implementation PR)**

| Approach | Notes |
| --- | --- |
| **`tauri-apps/tauri-action@v0`** with `releaseId` / tag | Common for Tauri; can wire `releaseBody` / artifacts path under `src-tauri/target/release/bundle/nsis/`. |
| **`softprops/action-gh-release`** | Explicit asset glob; create release if missing. |

**Release notes source (recommended)**

- **GitHub Release body:** `generate_release_notes: true` for compare-to-previous-tag, **or** require Jason to paste notes into `workflow_dispatch` input / a short `RELEASE_NOTES` secret-free env when cutting the tag.
- **`latest.json` `notes` field:** set `RELEASE_NOTES` in the workflow from the same input so in-app updater text matches the release (default in `make-latest-json.mjs` is generic).

**Code signing (Authenticode)**

- **Default in CI:** unsigned NSIS `.exe` beyond Tauri updater signing. Windows **SmartScreen** may warn on first download; expected until an optional cert is added.
- **Later (optional secrets):** `WINDOWS_CERTIFICATE` (base64 PFX) + password for `sign-cli` / NSIS signing hooks in `installer.nsi` (comment mentions uninstaller signing). Not required for MVP if Jason accepts SmartScreen + updater `.sig` verification only.

**What we do not change**

- Version numbers still change only via `npm run version:bump` on a merged PR, never by the workflow.
- No changelog generator in repo today; do not add one unless Jason asks.

### Files to add or change (implementation PR)

| File | Change |
| --- | --- |
| `.github/workflows/ci.yml` | New — test pipeline on PR / `main` push. |
| `.github/workflows/release.yml` | New — tag + manual dispatch; tests → signed `npm run release` → GitHub Release assets. |
| `scripts/version.mjs` | Add subcommand e.g. `check-tag <tag>` comparing tag to `agreedVersion()` (optional: normalize strip leading `v` with a warning). |
| `scripts/version.test.mjs` | TDD cases for `check-tag` behavior. |
| `package.json` | Optional: `"version:check-tag": "node scripts/version.mjs check-tag"` for local use. |
| `README.md` | Short § “CI release” pointing to tag push + required secrets (surgical add only). |

Pure YAML workflow files are **exempt from TDD**; behavior is validated by a trial tag run.

### How Jason cuts a release (PowerShell, after CI workflows exist)

1. On `main`, with tests passing locally if desired:
   ```powershell
   npm run version:bump
   ```
2. Commit the bump (implementation PRs already do this per repo practice); merge to `main`.
3. Create and push a tag **equal to the new version** (no `v` prefix), e.g. `26.12.1`:
   ```powershell
   git pull origin main
   git tag 26.12.1
   git push origin 26.12.1
   ```
4. GitHub Actions **release** workflow runs: tests → signed build → Release **26.12.1** with installer + `.sig` + `latest.json`.
5. Verify on the repo **Releases** page: download `3D.File.Library_26.12.1_x64-setup.exe`, and that `latest.json` on that release matches what the app fetches (`docs/wiki/Updating.md`).

Optional manual fallback (unchanged): local signing per `README.md` § Release, manual upload to GitHub.

**Dry run without pushing a tag:** `workflow_dispatch` on `release.yml` from a branch that already has the intended version bump and repo secrets configured.

### Tests (implementation PR)

1. **TDD first:** extend `scripts/version.test.mjs` for `check-tag` — match, mismatch, missing tag, reject/warn on `v` prefix per chosen rule.
2. **Integration proof:** push a **test tag** (e.g. patch bump on a test branch or `workflow_dispatch`) and confirm a Release with downloadable assets. Delete test release/tag afterward if needed.
3. **graph-coverage:** run `node .cursor/skills/graph-coverage/scripts/graph-coverage.mjs --summary --out "$TEMP/graph-coverage.json"` on the implementation diff; close gaps in new/changed JS; keep Vitest **80%+** gates; include ratios and blast radius in the PR description.

### Success criteria

- Pushing tag `YY.MM.N` (matching synced version files) starts **release** workflow on `windows-latest`, runs the full test suite, and **fails** if tests or `version:check` fail.
- Successful run creates (or updates) a GitHub **Release** for that tag with **`.exe`**, **`.exe.sig`**, and **`latest.json`** attached.
- Tag `26.xx.x` that does not match `package.json` / `tauri.conf.json` / `Cargo.toml` **fails** the tag check step before build.
- **CI** workflow on PRs to `main` runs tests without publishing.
- Implementing agent documents graph-coverage results in the PR; new script code has unit tests.

### Assumptions

- Repository remains **`rgeldr/3DFileManager`**; `make-latest-json.mjs` download URLs stay correct without edits when tag matches version.
- Jason stores the **existing** updater private key matching `plugins.updater.pubkey` in GitHub Actions secrets (not a new keypair).
- Release tags stay **without** a `v` prefix, consistent with `README.md` and `latest.json` URLs.
- `windows-latest` provides WebView2 / NSIS tooling sufficient for Tauri 2.8 bundler (standard Tauri Action assumption).

### Open questions

1. Should **every** push to `main` run `npm run test:coverage:rust` (slower, needs `llvm-cov`), or only **release** and nightly?
2. For **fork PRs**, is skipping `test:coverage:rust` acceptable to save minutes?
3. Should GitHub Release notes be **only** auto-generated, or should Jason pass **custom** `RELEASE_NOTES` via dispatch input every time?
4. Optional **Authenticode** certificate for the NSIS `.exe` — add now vs later?

### Implementation PR checklist

- [ ] Branch `cursor/github-release-ci-0e30` (or similar) off `main`
- [ ] TDD for `check-tag` (or equivalent) before wiring workflows
- [ ] Add `ci.yml` + `release.yml`; configure repo secrets (`TAURI_SIGNING_PRIVATE_KEY`, password if needed)
- [ ] Confirm `Settings → Actions → General → Workflow permissions` allow **Read and write** for releases (or rely on explicit `permissions: contents: write`)
- [ ] Trial tag or `workflow_dispatch`; attach screenshot or release URL in PR
- [ ] Graph-coverage report on PR; `npm run version:bump` only if implementation PR policy requires it
- [ ] Do not merge until Jason reviews