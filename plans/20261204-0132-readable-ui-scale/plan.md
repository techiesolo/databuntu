# Readable UI: larger default size and zoom

- Created: 2026-12-04 01:32
- Mode: fast — frontend only, ~10 existing files plus 2 new, no new dependency, follows the ThemeProvider pattern
- Source: direct request ("chữ bé, giao diện dày đặc quá, tôi muốn to hơn để dễ nhìn")

## Goal
Text and controls are comfortably large by default (body text ~15–16px instead of ~10px), and the user can
zoom the whole interface — chrome, SQL editor, result grids and schema tree together — with the choice kept
across restarts.

## Scope
In:
- One UI scale value (root font size) that every size derives from: Tailwind rem classes, CodeMirror,
  Glide grid fonts/row heights, schema tree row height and indent
- New default root size 18px (today 13px); a few paddings loosened so the layout is less dense
- Zoom in / out / reset: Ctrl+= (and Ctrl++), Ctrl+-, Ctrl+0; command palette entries; zoom % in status bar
- Persisted in localStorage, invalid values ignored
- README shortcuts + screenshot refreshed

Out:
- WebView-level zoom (`setZoom` / `zoomHotkeysEnabled`): scales canvas hit-testing and devicePixelRatio
  differently from our px values and cannot be exercised in Vitest
- A settings dialog, per-panel font sizes, separate editor font setting
- Changing shadcn component source beyond what the density pass needs

## Phases
| # | Phase | Status | File |
|---|---|---|---|
| 01 | UI scale foundation and larger default | done | [phase-01-ui-scale-foundation.md](phase-01-ui-scale-foundation.md) |
| 02 | Zoom controls, persistence, docs | pending | [phase-02-zoom-controls.md](phase-02-zoom-controls.md) |

Each phase is committed and pushed to `main` when its checks pass.

## Open questions
1. Window default 1280×800 stays; with 18px text fewer columns fit — raise to 1440×900? (plan keeps 1280×800)
