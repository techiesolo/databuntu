# P1 spike results — WebKitGTK, Glide Data Grid alpha, Tauri IPC

- Date: 2026-12-03
- Plan: [phase-01](../../plans/20261203-0310-phase1-postgresql/phase-01-scaffold-and-spike.md)
- Build: `pnpm tauri build --debug --no-bundle` (debug, unoptimised)

## Environment

| Item | Value |
|---|---|
| OS | Ubuntu 26.04.1 LTS |
| CPU | Intel Pentium Silver J5005 @ 1.50GHz, 4 cores, **no AVX** |
| Display | Headless — Xvfb 1440×900×24 (software rendering, no GPU) |
| WebKitGTK | 2.52.6 (`libwebkit2gtk-4.1`) |
| Driver | `tauri-driver` 2.x + `WebKitWebDriver` (package `webkitgtk-webdriver`) |
| Tauri | 2.13.0 · React 19.3.1 · `@glideapps/glide-data-grid` 6.0.4-alpha24 · CodeMirror lang-sql 6.10.0 |

The machine has no graphical session, so every check below was driven through WebDriver under Xvfb.
X11 vs Wayland and NVIDIA workarounds could not be tested here.

## Results

| Check | Result | Verdict |
|---|---|---|
| Window renders (root has content, styles applied) | yes (`body` background `oklch(1 0 0)`) | pass |
| Glide grid, 1 000 000 × 20, lazy `getCellContent` | canvas 1280×755 rendered | pass |
| Grid programmatic scroll, 3 s (2 000 px/frame) | 30 frames, p50 50 ms, p95 56 ms, max 1 554 ms (first frame) | acceptable for software rendering on this CPU; re-measure on a GPU desktop |
| Overlay edit (double-click → type → Enter) | value committed (`0:3=axyz`) | pass |
| Type-to-edit (select cell → type `abc` → Enter) | committed `bc` — **first keystroke dropped** | fail — upstream bug #1202 reproduced |
| IPC `ipc::Response` raw JSON, 2 000 × 20 (0.61 MB), 20 runs, incl. decode + `JSON.parse` | p50 **93 ms**, p95 125 ms | pass (target < 150 ms) |
| IPC custom protocol fallback warning | none in driver log | pass |
| CodeMirror 6 + lang-sql mount | mounted | pass |
| Schema completion after `from app.` | `orders`, `users` | pass |
| Theme toggle (class on `<html>`) | `dark` applied | pass |
| Vietnamese input via IBus | not testable headless | **needs manual check** |

## Decision — data grid

**Keep Glide Data Grid `6.0.4-alpha24`** (exact pin) behind the `ResultGrid` adapter planned in phase 04.

- Rendering, virtualisation and overlay editing work under React 19 on WebKitGTK.
- Type-to-edit loses the first keystroke (#1202). Phase 04 grids are read-only, so this does not block it.
  Phase 05 (table editor) must work around it: open the overlay editor on Enter / double-click only, or
  re-inject the first key from `onKeyDown`, and cover it with a manual test.
- Fallback stays TanStack Table + Virtual if phase 05 cannot make editing reliable.

## Decision — IPC encoding

Raw JSON bytes via `tauri::ipc::Response` / `InvokeResponseBody::Raw` are fast enough; no custom binary format.
Batches of ~1 000–2 000 rows per message keep each payload well under 1 MB.

## Toolchain notes found during the spike

- `oxlint` (Vite template default) crashes with `Illegal instruction` on CPUs without AVX → replaced by ESLint.
- `typescript-eslint` 8.74 does not support TypeScript 7 → TypeScript pinned to 6.0.x.
- Node 26 no longer ships `corepack` → pnpm installed with `npm install -g pnpm`.
- Debug Rust build of the Tauri app takes ~3.5 min from cold on this CPU.
