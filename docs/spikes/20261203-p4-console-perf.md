# P4 console performance — 100 000-row result

- Date: 2026-12-03
- Plan: [phase-04](../../plans/20261203-0310-phase1-postgresql/phase-04-sql-console.md) R4
- Build: debug (`pnpm tauri build --debug --no-bundle`), driven through WebDriver under Xvfb
- Machine: Intel Pentium Silver J5005 (4 cores, no AVX), software rendering, PostgreSQL 17 on localhost
- Query: `select * from app.big_table` (200 000 rows × 5 columns, capped at 100 000)

## Measurements

| Run | UI refresh during streaming | First rows visible | Total until `ok` | Frame gap p50 / p95 / max |
|---|---|---|---|---|
| 1 | every animation frame | 424 ms | 4.5 s | 59 / 193 / 579 ms |
| 2 | throttled, 150 ms | 560 ms | 4.5 s | 42 / 125 / 311 ms |
| 3 | throttled, 150 ms, leading edge (shipped) | 353 ms | 4.5 s | 70 / 212 / 323 ms |

"First rows visible" includes WebDriver key dispatch and a 25 ms polling interval.
Frame gaps are `requestAnimationFrame` intervals while the result streams in.

### Release build (phase 06)

Same machine and scenario, `pnpm tauri build` (release, optimised):

| Build | First rows visible | Total until `ok` | Backend time | Frame gap p50 / p95 / max |
|---|---|---|---|---|
| release | 305 ms | 1.2 s | 305 ms | 200 / 503 / 503 ms (6 frames) |

The backend is ~10× faster in release, so batches arrive in a burst and the main thread spends that
burst decoding and rendering: fewer, longer frames.

## Verdict against R4

- First rows < 300 ms: **borderline** — 305 ms on the release build, 353–560 ms on debug.
- Main thread never blocked > 100 ms: **not met on this machine** (release max 503 ms; debug max 311–579 ms).
- Run-to-run variance is large; the environment (debug build, no GPU, slow CPU) is the worst case.

## Follow-ups

- Re-measure on a desktop with a GPU before deciding on more work.
- If still over budget: decode batches in a Web Worker, and send larger batches less often
  (the backend already streams 1 000-row batches; the UI throttle is `UI_REFRESH_MS` in
  `src/features/console/useQueryRunner.ts`).
