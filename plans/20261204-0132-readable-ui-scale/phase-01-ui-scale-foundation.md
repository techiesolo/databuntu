# Phase 01 — UI scale foundation and larger default

## Context links
- Parent plan: [plan.md](plan.md)
- Depends on: none
- Docs/research: n/a

## Overview
- Date: 2026-12-04
- Priority: high
- Implementation status: done
- Review status: reviewed; post-review fixes unreviewed
- Description: Introduce a single UI scale (root font size), make every hard-coded pixel size derive from it,
  and raise the default from 13px to 18px with a light density pass.

## Key insights
- Root font size is 13px (`src/index.css`, `html { font-size: 13px }`). The shadcn mira preset uses `text-xs`
  (0.75rem) for most text, so body text renders at ~9.75px — the root cause of "chữ bé".
- Everything written in Tailwind rem classes (`h-6`, `px-2`, `text-xs`, `size-3.5`) scales automatically with
  the root size. Only these do not:
  - Glide grid: `baseFontStyle: "12px"`, `headerFontStyle: "600 12px"`, paddings in
    `src/components/result-grid/grid-theme.ts:60-63`; `rowHeight={22}` / `headerHeight={26}` in
    `src/components/result-grid/ResultGrid.tsx:77-78` and `src/features/table-editor/TableDataTab.tsx:525-526`
  - Schema tree: `ROW_HEIGHT = 22` (`src/features/explorer/SchemaTree.tsx:44`), used by the virtualizer
    (`:253`) and row style (`:348`), indent `4 + depth * 14` (`:349`)
  - Arbitrary px classes: `text-[13px]` in `src/features/console/SqlEditor.tsx:84`, `text-[11px]` in
    `src/features/history/HistoryPanel.tsx:68`
- Grid theme is computed once per theme change via `requestAnimationFrame(() => setTheme(gridTheme()))`
  (`ResultGrid.tsx:26-29`, `TableDataTab.tsx:86-93`); the same hook point must also react to scale changes.
- Pattern to copy: `src/components/theme-provider.tsx` + `theme-context.ts` (context, guarded localStorage,
  `useLayoutEffect` writing to `document.documentElement`), tested in `theme-provider.test.tsx`.

## Requirements
- R1: `UiScaleProvider` sets `document.documentElement.style.fontSize` to the current root size in px;
  default 18px.
- R2: `useUiScale()` exposes `{ rootPx, factor, px(n) }` where `factor = rootPx / 16` and `px(n)` returns
  `Math.round(n * factor)`; sizes in code are written at the 16px reference.
- R3: Grid theme takes the factor: base font `px(14)`, header `600 px(14)`, horizontal padding `px(8)`,
  vertical `px(4)`; both grids use `rowHeight = px(28)`, `headerHeight = px(32)`, and re-render when the
  scale changes.
- R4: Schema tree row height `px(28)` (virtualizer `estimateSize` and row style agree; `measure()` is called on
  change), indent `px(6) + depth * px(16)`.
- R5: No `text-[Npx]` classes remain in `src/` outside `components/ui`; SQL editor uses `text-sm` (0.875rem),
  history meta line uses `text-xs`.
- R6: Density pass: toolbars `py-1` → `py-1.5`, Shell tab triggers `h-6` → `h-7`, status bar `h-6` → `h-8`,
  console tab strip `py-1` → `py-1.5`.
- R7: `index.css` drops the fixed 13px; the provider is the single owner of root size (CSS fallback 18px so the
  first paint before React matches).

## Architecture
```
main.tsx: <ThemeProvider><UiScaleProvider><App/></UiScaleProvider></ThemeProvider>
UiScaleProvider ──layoutEffect──▶ <html style="font-size: {rootPx}px">  (rem → Tailwind, CodeMirror, dialogs)
       │
       └─ context { rootPx, factor, px } ─▶ gridTheme(factor)  ─▶ ResultGrid / TableDataTab (rowHeight, headerHeight)
                                       └▶ SchemaTree (ROW_HEIGHT, indent, virtualizer.measure)
```
- `src/components/ui-scale-context.ts` (NEW): context type, `useUiScale`, `scaleHelpers(rootPx)` pure function.
- `src/components/ui-scale-provider.tsx` (NEW): state (fixed default in this phase; zoom added in phase 02).
- `gridTheme(factor = 1)`: signature gains an optional factor; existing tests keep passing at factor 1 values
  updated to the new reference sizes.

## Related code files
| File | Role | Change |
|---|---|---|
| `src/index.css` | root font size | modify (13px → 18px fallback) |
| `src/components/ui-scale-context.ts` | context + pure helpers | NEW |
| `src/components/ui-scale-provider.tsx` | applies root size | NEW |
| `src/components/ui-scale-provider.test.tsx` | tests | NEW |
| `src/main.tsx` | mount provider | modify |
| `src/components/result-grid/grid-theme.ts` (+ `.test.ts`) | scaled fonts/paddings | modify |
| `src/components/result-grid/ResultGrid.tsx:26-29,77-78` | row/header height, theme refresh | modify |
| `src/features/table-editor/TableDataTab.tsx:86-93,400,442,525-526` | same + toolbar padding | modify |
| `src/features/explorer/SchemaTree.tsx:44,253,348-349` | row height, indent | modify |
| `src/features/console/SqlEditor.tsx:84` | `text-[13px]` → `text-sm` | modify |
| `src/features/history/HistoryPanel.tsx:68` | `text-[11px]` → `text-xs` | modify |
| `src/app/Shell.tsx:49,83,86`, `src/app/StatusBar.tsx:9`, `src/features/console/{ConsoleTab.tsx:112,Workspace.tsx:36}` | density | modify |
| `src/test/setup.ts` | reset root font size between tests | modify |

## Implementation steps
1. `ui-scale-context.ts`: `scaleHelpers(rootPx)` + context + hook; unit test the helper (16 → factor 1,
   18 → px(28) = 32, rounding).
2. `ui-scale-provider.tsx` mirroring ThemeProvider; mount in `main.tsx`; test that it writes 18px to `<html>`.
3. `grid-theme.ts` takes `factor`; update its test expectations; wire `useUiScale` into ResultGrid and
   TableDataTab (theme effect depends on `[resolvedTheme, factor]`).
4. SchemaTree: replace `ROW_HEIGHT` constant with `px(28)`; call `virtualizer.measure()` when it changes.
5. Replace the two arbitrary px classes; density pass on the listed toolbars.
6. `index.css`: remove `font-size: 13px`, set 18px fallback.
7. Run all checks; build debug app and take an E2E screenshot to eyeball the result.

## Todo list
- [x] Scale context + helper tests
- [x] Provider + mount + test
- [x] Grids scaled
- [x] Schema tree scaled
- [x] px classes removed, density pass
- [x] Checks + screenshot

## Success criteria
- [x] `pnpm lint && pnpm format:check && pnpm typecheck && pnpm test` exits 0; new tests cover helper rounding,
      provider writing `font-size: 18px`, `gridTheme(1.125)` → `baseFontStyle` `"16px"`
- [x] `grep -rnE "text-\[[0-9]+px\]" src --include=*.tsx | grep -v components/ui` prints nothing
- [x] `grep -rn "ROW_HEIGHT = 22\|rowHeight={22}\|font-size: 13px" src` prints nothing
- [x] `pnpm tauri build --debug --no-bundle && DATABUNTU_E2E_SCREENSHOT=$PWD/docs/images/console.png pnpm e2e`
      exits 0 (smoke still passes at the new size)
- [x] Visual check of the screenshot: console text, grid cells and tree rows clearly larger, nothing clipped

## Risk assessment
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Glide overlay editor or row markers misaligned at new row height | Medium | Medium | Overlay uses grid's own metrics; verify by editing a cell in the screenshot run / manual check |
| Fixed-width dialogs (`sm:max-w-sm`) now too narrow, fields wrap | Medium | Low | Check connection dialog in E2E screenshot; widen to `sm:max-w-md` only where it breaks |
| Tree virtualizer keeps stale sizes after change | Low | Medium | `measure()` on factor change; covered by a SchemaTree test rendering at two scales |
| E2E XPath depends on layout | Low | Low | Selectors are role/label based, not size based |

## Security considerations
- n/a — presentation only; no IPC, storage or permissions change in this phase.

## Next steps
- Phase 02 adds zoom controls on top of the provider's state.

## Execution notes
- Also scaled: grid column widths, Glide row-marker font (`markerFontStyle`), and tree rows now give the
  detail text zero flex basis so names such as `postgres` are not truncated before their description.
- Review: 1 Important (no test re-measured the tree on a live scale change) — fixed with a rerender test that
  fails when `virtualizer.measure()` is removed.
