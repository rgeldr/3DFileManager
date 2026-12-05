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