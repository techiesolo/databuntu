# Phase 02 — Zoom controls, persistence, docs

## Context links
- Parent plan: [plan.md](plan.md)
- Depends on: phase-01
- Docs/research: n/a

## Overview
- Date: 2026-12-04
- Priority: medium
- Implementation status: done
- Review status: reviewed; post-review fixes unreviewed
- Description: Let the user zoom the whole UI with keyboard shortcuts and palette commands, show the level in
  the status bar, persist it, and document it.

## Key insights
- Global shortcuts are window `keydown` listeners: Ctrl+Shift+N in `src/app/Shell.tsx:38-43`, Ctrl+Shift+P in
  `src/app/CommandPalette.tsx:60-65`. Zoom follows the same pattern inside the provider.
- CodeMirror binds no Ctrl+= / Ctrl+- / Ctrl+0; WebKitGTK zoom hotkeys are off unless `zoomHotkeysEnabled`
  is set (it is not in `src-tauri/tauri.conf.json`), so no conflict.
- `event.key` for Ctrl+= is `=` and Ctrl+Shift+= is `+`; Ctrl+- is `-`; on keypad `+`/`-` arrive as the same
  keys — match on `event.key`, not `code`.
- Palette already has a theme command (`CommandPalette.tsx:109`) — add zoom items next to it.
- Persistence pattern: guarded localStorage with validation (`theme-provider.tsx:12-19`, test at
  `theme-provider.test.tsx:91`).

## Requirements
- R1: Zoom steps for root size: 14, 15, 16, 17, 18, 20, 22, 24 px; default 18.
- R2: Ctrl+= / Ctrl++ steps up, Ctrl+- steps down, Ctrl+0 resets to 18; clamps at the ends; `preventDefault`
  only when handled.
- R3: Palette items "Zoom in", "Zoom out", "Reset zoom" with the shortcut shown.
- R4: Status bar shows the level as a percentage of the default (18 → `100%`, 22 → `122%`); clicking it resets.
- R5: Level stored in localStorage `databuntu-ui-scale`; missing, non-numeric or off-step values fall back to
  18; storage failures do not throw.
- R6: README: shortcuts table gains the three zoom keys; screenshot `docs/images/console.png` refreshed.

## Architecture
- `UiScaleProvider` gains `zoomIn / zoomOut / resetZoom` and `level` (percentage) on the context; owns the
  `keydown` listener and storage, exactly like ThemeProvider owns its storage.
- Consumers (`CommandPalette`, `StatusBar`) only call context functions.

## Related code files
| File | Role | Change |
|---|---|---|
| `src/components/ui-scale-context.ts` | add steps, actions to context | modify |
| `src/components/ui-scale-provider.tsx` | state, storage, shortcuts | modify |
| `src/components/ui-scale-provider.test.tsx` | tests | modify |
| `src/app/CommandPalette.tsx:109` | zoom items | modify |
| `src/app/StatusBar.tsx` | zoom indicator | modify |
| `src/app/CommandPalette.test.tsx` / `StatusBar` test (existing or NEW) | UI tests | modify / NEW |
| `README.md` | shortcuts, screenshot | modify |
| `docs/images/console.png` | screenshot | modify |

## Implementation steps
1. Steps + `nextStep(current, direction)` pure function with tests (clamping, off-step input).
2. Provider: read/validate/write storage; keydown handler; tests with `fireEvent.keyDown(window, …)`
   including that unrelated keys are not prevented.
3. Palette items and status bar indicator; tests that selecting "Zoom in" changes `<html>` font size and the
   indicator text.
4. README + screenshot via E2E.

## Todo list
- [x] Steps + tests
- [x] Provider storage + shortcuts + tests
- [x] Palette + status bar + tests
- [x] README + screenshot

## Success criteria
- [x] `pnpm lint && pnpm format:check && pnpm typecheck && pnpm test` exits 0; tests cover: Ctrl+= from 18 → 20,
      Ctrl+- at 14 stays 14, Ctrl+0 → 18, stored `"abc"` and `"19"` → 18, storage throwing → no crash,
      palette "Zoom in" → `<html>` font-size 20px and status bar `111%`
- [x] `pnpm tauri build --debug --no-bundle && pnpm e2e` exits 0
- [ ] CI on `main` green after push (`gh run list --branch main --limit 1` shows success)
- [ ] Manual (user): Ctrl+= / Ctrl+- in the running app scale editor, grid and tree together; level survives restart

## Risk assessment
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Ctrl+- / Ctrl+= swallowed while typing in inputs or the editor | Low | Low | No existing binding uses them; handle globally, test inside the editor element |
| Non-US keyboard layouts produce other `key` values for `=` | Medium | Low | Palette commands and status bar reset remain available |
| Grid re-render on every zoom step is slow with 100k rows | Low | Low | Theme object is memoised per factor; Glide only redraws visible cells |

## Security considerations
- localStorage value is parsed as a number and checked against the step list before use; nothing from storage
  reaches the DOM except a validated number.

## Next steps
- If users ask, a settings dialog with separate editor font size.

## Execution notes
- The E2E smoke test gained a step: Ctrl+= in the running app sets the root size to 20px and shows `111%`,
  Ctrl+0 returns to 18px.
- Review: 0 Critical / 0 Important, 2 Minor — both fixed (plain "Reset zoom" label; storage written from an
  effect instead of inside the state updater).
