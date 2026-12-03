# Phase 01 — Scaffold, toolchain & spike rủi ro

## Context links
- Parent plan: [plan.md](plan.md)
- Depends on: none
- Docs/research: [research-01](research/research-01-tauri-ipc-and-postgres.md) §2, §4 · [research-02](research/research-02-frontend-grid-editor.md) §1–3

## Overview
- Date: 2026-12-03
- Priority: high
- Implementation status: done
- Review status: reviewed; post-review fixes unreviewed
- Description: Dựng repo chạy được end-to-end (Rust workspace + Tauri + Vite/React19/Tailwind4/shadcn) và kiểm chứng 3 rủi ro lớn nhất trước khi viết tính năng: WebKitGTK render trên Ubuntu 26.04, Glide Data Grid alpha với React 19, thông lượng IPC Raw.

## Key insights
- Repo trống (chỉ `docs/decisions/`), không có pattern sẵn → phase này đặt chuẩn cho mọi phase sau.
- Máy dev thiếu: Node, pnpm, Docker/Podman, apt deps của Tauri (`libwebkit2gtk-4.1-dev` chưa cài). Rust 1.100 có sẵn.
- Glide stable 6.0.3 chỉ React ≤18; React 19 chỉ ở `6.0.4-alpha24` (research-02 §2) → rủi ro số 1, phải spike.
- shadcn CLI 4.x mặc định Base UI từ 07/2026 → `init -b radix` để giữ Radix như decision record (research-02 §1).
- IPC: payload Raw > 1KB đi qua custom-protocol fetch; nếu protocol fail trên Linux sẽ rơi về postMessage chậm (research-01 §2) → đo thật.
- Ubuntu 26.04: WebKitWebDriver nằm trong package `webkitgtk-webdriver` (không phải `webkit2gtk-driver`).

## Requirements
- R1: `pnpm tauri dev` mở cửa sổ app trên Ubuntu 26.04 (X11 và Wayland) không trắng màn hình.
- R2: Cargo workspace gồm `crates/core`, `crates/postgres`, `src-tauri`; `cargo clippy -D warnings` sạch.
- R3: Frontend có Tailwind 4 + shadcn (Radix, style dày đặc), alias `@/*`, ThemeProvider light/dark/system.
- R4: Spike grid: trang `/spike/grid` render Glide grid 1 000 000 dòng × 20 cột qua `getCellContent` lazy, cuộn mượt; gõ để edit 1 ô hoạt động (kiểm bug #1202).
- R5: Spike IPC: command trả 2 000 dòng × 20 cột (~1–2 MB) dạng `ipc::Response` Raw (JSON bytes) → frontend decode; ghi lại thời gian p50 trên 20 lần.
- R6: Spike editor: CodeMirror 6 + lang-sql (PostgreSQL dialect) mount trong WebKitGTK, gõ tiếng Việt (IBus) không lỗi.
- R7: Docker/Podman compose chạy PG 16 + PG 17 với script seed fixture.
- R8: CI GitHub Actions: fmt, clippy, cargo test, pnpm lint/typecheck/test.
- R9: LICENSE Apache-2.0, README tối thiểu (build từ source trên Ubuntu).

## Architecture
```
databuntu/
├── Cargo.toml              # [workspace] members = crates/*, src-tauri ; resolver = "3"
├── crates/
│   ├── core/               # databuntu-core: types + traits (phase 02)
│   └── postgres/           # databuntu-postgres (phase 02)
├── src-tauri/              # databuntu (Tauri 2.13 app) — commands mỏng gọi core
├── src/                    # React 19 + TS frontend
│   ├── components/ui/      # shadcn copy-in
│   ├── features/           # connections/, explorer/, console/, table-editor/
│   ├── lib/ipc.ts          # wrapper invoke/Channel có kiểu
│   └── spike/              # xoá ở cuối phase 01 sau khi ghi kết quả
├── dev/compose.yml         # postgres:16, postgres:17 ; dev/seed/*.sql
├── package.json · pnpm-lock.yaml · vite.config.ts · tsconfig*.json · eslint.config.js
└── .github/workflows/ci.yml
```
- Versions khởi điểm (research): tauri 2.13.0, react 19.3.x, vite 8.4.x, tailwindcss 4.3.x, shadcn CLI 4.23.x, @glideapps/glide-data-grid 6.0.4-alpha24 (pin exact), @uiw/react-codemirror 4.25.x, @codemirror/lang-sql 6.10.x, vitest 5.1.x.
- Dependency mới, lý do: Glide (grid canvas ảo hoá + edit built-in, không có tương đương miễn phí đủ tốt); CodeMirror (nhẹ hơn Monaco ~80MB, không cần worker trên WebKitGTK).
- Cổng quyết định grid: R4 fail (crash, không gõ được, lag rõ) → chọn TanStack Table 9 + Virtual 3, ghi vào `docs/decisions/` và cập nhật phase 04/05.

## Related code files
| File | Role | Change |
|---|---|---|
| `Cargo.toml` | workspace root | NEW |
| `crates/core/{Cargo.toml,src/lib.rs}` | placeholder crate | NEW |
| `crates/postgres/{Cargo.toml,src/lib.rs}` | placeholder crate | NEW |
| `src-tauri/` (tauri.conf.json, capabilities/default.json, src/main.rs, src/lib.rs) | app | NEW |
| `src-tauri/src/spike.rs` | command benchmark IPC | NEW (xoá cuối phase) |
| `package.json`, `vite.config.ts`, `tsconfig.json`, `tsconfig.app.json`, `components.json` | frontend config | NEW |
| `src/main.tsx`, `src/App.tsx`, `src/index.css`, `src/components/theme-provider.tsx` | shell tối thiểu | NEW |
| `src/spike/{GridSpike,IpcSpike,EditorSpike}.tsx` | spike | NEW (xoá cuối phase) |
| `dev/compose.yml`, `dev/seed/01-fixture.sql` | test DB | NEW |
| `.github/workflows/ci.yml` | CI | NEW |
| `LICENSE`, `README.md`, `.gitignore`, `rust-toolchain.toml`, `.editorconfig` | repo hygiene | NEW |
| `docs/spikes/20261203-p1-spike-results.md` | số đo + quyết định grid | NEW |

## Implementation steps
1. Cài prerequisites (ghi vào README): apt `libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libsecret-1-dev`; Node LTS (qua fnm/nvm) + `corepack enable pnpm`; Docker hoặc Podman + compose.
2. `rust-toolchain.toml` (stable, components rustfmt/clippy); root `Cargo.toml` workspace + `[workspace.lints]` (clippy pedantic tối thiểu: `unwrap_used = "warn"` ngoài tests).
3. Tạo `crates/core`, `crates/postgres` rỗng (lib + 1 unit test smoke).
4. Scaffold Vite React-TS ở root, thêm Tailwind 4 (`@tailwindcss/vite`), alias `@/*` ở tsconfig + vite.
5. `pnpm dlx shadcn@latest init -b radix` style dày đặc (Mira) ; chỉnh `index.css`: root 13px, `--spacing`/`--radius` nhỏ; thêm ThemeProvider theo docs Vite.
6. `pnpm tauri init` → `src-tauri/`, đặt identifier (open question 5), CSP chặt (`default-src 'self'; connect-src ipc: http://ipc.localhost`), capability tối thiểu.
7. Spike IPC: `src-tauri/src/spike.rs` command sinh 2 000×20 chuỗi → `tauri::ipc::Response::new(json_bytes)`; `IpcSpike.tsx` gọi 20 lần, in p50/p95, decode bằng `TextDecoder` + `JSON.parse`. Kiểm console không có "IPC custom protocol failed".
8. Spike grid: `GridSpike.tsx` Glide alpha, 1M dòng sinh trên frontend, `getCellContent` lazy, bật edit text cell.
9. Spike editor: `EditorSpike.tsx` CodeMirror + `sql({ dialect: PostgreSQL, schema: {...mock} })`, thử IBus tiếng Việt.
10. Chạy trên X11 và Wayland (nếu có NVIDIA: thử biến môi trường workaround theo thứ tự research-01 §4), ghi kết quả + quyết định grid vào `docs/spikes/20261203-p1-spike-results.md`.
11. `dev/compose.yml` (postgres:16-alpine port 54316, postgres:17-alpine port 54317, user/pass `databuntu`/`databuntu`, mount `dev/seed`), seed: 2 schema, ~10 bảng (đủ kiểu: int, bigint, numeric, text, bool, timestamptz, date, uuid, jsonb, bytea, arrays, enum, NULL), 1 view, 1 matview, 1 function, bảng 200k dòng, bảng không PK.
12. ESLint (typescript-eslint, react-hooks) + Prettier; Vitest + jsdom + Testing Library + 1 test ThemeProvider.
13. Scripts `package.json`: `dev`, `build`, `typecheck` (`tsc -b --noEmit`), `lint`, `test` (`vitest run`), `tauri`.
14. `.github/workflows/ci.yml`: ubuntu-24.04, apt deps, rust cache, pnpm cache; jobs `rust` (fmt/clippy/test) và `web` (lint/typecheck/test).
15. Xoá `src/spike/` và `spike.rs` sau khi ghi kết quả (giữ benchmark IPC thành test bench ở phase 04 nếu cần).
16. LICENSE Apache-2.0, README (giới thiệu, prerequisites, `pnpm install && pnpm tauri dev`, chạy compose).

## Todo list
- [x] Prerequisites cài xong + ghi README
- [x] Rust workspace + toolchain + lints
- [x] Vite + React 19 + Tailwind 4 + shadcn (Radix, dense) + ThemeProvider
- [x] Tauri init, CSP, capabilities
- [x] Spike IPC đo p50/p95
- [x] Spike Glide alpha 1M dòng + edit
- [ ] Spike CodeMirror + IBus
- [x] Ghi kết quả spike + quyết định grid
- [x] compose PG16/17 + seed fixture
- [x] ESLint/Prettier/Vitest
- [x] CI workflow
- [x] Xoá code spike
- [x] LICENSE + README

## Success criteria
- [x] `cargo fmt --all --check` exits 0
- [x] `cargo clippy --workspace --all-targets -- -D warnings` exits 0
- [x] `cargo test --workspace` exits 0, ≥2 passing, 0 failing
- [x] `pnpm lint && pnpm typecheck` exits 0
- [x] `pnpm test` exits 0, ≥1 passing
- [x] `pnpm tauri build --debug --no-bundle` exits 0
- [x] `docker compose -f dev/compose.yml up -d --wait` (hoặc `podman compose`) exits 0, rồi `docker compose -f dev/compose.yml exec pg17 psql -U databuntu -c 'select count(*) from app.big_table'` in `200000`
- [x] `docs/spikes/20261203-p1-spike-results.md` tồn tại, có: p50 IPC (mục tiêu < 150 ms cho 2 000×20), kết quả grid (cuộn/edit), editor IBus, môi trường X11/Wayland, quyết định grid
- [ ] Người dùng xác nhận: `pnpm tauri dev` mở cửa sổ có nội dung, toggle dark/light hoạt động

## Risk assessment
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Glide alpha lỗi với React 19 | Medium | High | Cổng quyết định; fallback TanStack Table+Virtual; adapter `ResultGrid` ở phase 04 cô lập lib |
| WebKitGTK trắng màn hình (NVIDIA/Wayland) | Medium | High | Thử workaround env theo thứ tự; phase 06 tự set khi phát hiện NVIDIA |
| IPC Raw chậm / rơi về postMessage | Low | High | Đo ở spike; nếu chậm → batch nhỏ hơn hoặc encoding binary cột-theo-cột |
| Tauri CLI / shadcn đổi flag | Medium | Low | Ghi version chính xác vào README + lockfile |
| Ubuntu 26.04 khác tên package so với docs | High | Low | Ghi tên package thực tế vào README |

## Security considerations
- CSP chặt ngay từ đầu, không `unsafe-eval`; không load script remote.
- Capabilities Tauri tối thiểu (chỉ core + plugin cần thiết), không bật `shell`/`fs` rộng.
- Credential compose chỉ dùng local dev, bind `127.0.0.1`, không dùng cho gì khác.
- Lockfile (`Cargo.lock`, `pnpm-lock.yaml`) commit; pin exact version Glide alpha.

## Next steps
- Phase 02 dùng compose + seed để chạy integration test driver.
- Quyết định grid (Glide vs TanStack) quyết định adapter ở phase 04.
