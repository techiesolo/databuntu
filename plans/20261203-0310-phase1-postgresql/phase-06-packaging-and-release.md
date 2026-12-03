# Phase 06 — Polish, packaging .deb/AppImage, E2E smoke, release CI

## Context links
- Parent plan: [plan.md](plan.md)
- Depends on: phase-05
- Docs/research: [research-01](research/research-01-tauri-ipc-and-postgres.md) §2 (bundling, NVIDIA env) · [research-02](research/research-02-frontend-grid-editor.md) §5 (E2E)

## Overview
- Date: 2026-12-03
- Priority: medium
- Implementation status: done
- Review status: reviewed; post-review fixes unreviewed
- Description: Đưa P1 thành bản alpha phát hành được: theme theo hệ thống, workaround GPU, nhớ trạng thái cửa sổ, command palette, đóng gói .deb + AppImage, E2E smoke trên CI, workflow release theo tag, spike kiểm chứng contract cho Mongo.

## Key insights
- .deb phụ thuộc `libwebkit2gtk-4.1-0`, `libgtk-3-0`; AppImage 70+ MB; build trên base Ubuntu cũ nhất hỗ trợ (24.04) vì glibc (research-01 §2).
- NVIDIA: thứ tự workaround `__NV_DISABLE_EXPLICIT_SYNC=1` → `WEBKIT_DISABLE_DMABUF_RENDERER=1` → `WEBKIT_DISABLE_COMPOSITING_MODE=1`; chỉ áp khi phát hiện NVIDIA (research-01 §2).
- E2E: `@wdio/tauri-service` hoặc `tauri-driver` + WebKitWebDriver (`webkit2gtk-driver` trên 24.04, `webkitgtk-webdriver` trên 26.04), chạy dưới `xvfb-run` (research-02 §5).

## Requirements
- R1: Theme mặc định theo `prefers-color-scheme` (GNOME dark style); grid + CodeMirror dùng cùng token màu với shadcn ở cả hai theme.
- R2: Khởi động: nếu `/proc/driver/nvidia/version` tồn tại và người dùng chưa đặt biến → set `WEBKIT_DISABLE_DMABUF_RENDERER=1` (và `__NV_DISABLE_EXPLICIT_SYNC=1` khi Wayland) trước khi tạo webview; tắt được bằng `DATABUNTU_NO_GPU_WORKAROUND=1`.
- R3: Nhớ kích thước/vị trí cửa sổ (`tauri-plugin-window-state`).
- R4: Command palette `Ctrl+Shift+P` (shadcn Command): New console, Connect…, Refresh schema, Toggle theme, Open table… (tìm theo snapshot).
- R5: Cài .deb trên Ubuntu 24.04 và 26.04 sạch → có icon trong app grid, mở được, gỡ sạch.
- R6: AppImage chạy được trên 26.04.
- R7: E2E smoke tự động: mở app → tạo connection tới PG compose → connect → chạy `select 1` → thấy kết quả.
- R8: Release workflow: push tag `v0.1.0-alpha.N` → build .deb + AppImage trên ubuntu-24.04, upload vào GitHub Release draft kèm SHA256SUMS.
- R9: Spike contract Mongo (không ship): crate tạm `crates/mongo-spike` implement `Catalog::children` (databases → collections) + `execute` cho `find` trả documents; ghi kết luận contract cần đổi gì vào `docs/decisions/`.
- R10: README: ảnh chụp, cài đặt (.deb/AppImage), build từ source, biến môi trường workaround, giới hạn P1 (autocomplete, 100k dòng), lộ trình.

## Architecture
- `src-tauri/src/gpu.rs`: hàm `apply_gpu_workarounds()` gọi đầu `main()` trước `tauri::Builder`.
- `tauri.conf.json` bundle: targets `["deb", "appimage"]`, `deb.depends` kiểm tra, category `Development`, desktop entry `StartupWMClass`, icon set (256/512 px).
- E2E: `e2e/` (WebdriverIO + `@wdio/tauri-service`, spec `smoke.e2e.ts`), CI job riêng: compose PG17 service + `xvfb-run pnpm e2e`.
- Release: `.github/workflows/release.yml` dùng `tauri-apps/tauri-action` (pin SHA) hoặc `pnpm tauri build` + `gh release upload`.

## Related code files
| File | Role | Change |
|---|---|---|
| `src-tauri/src/gpu.rs` | workaround GPU | NEW |
| `src-tauri/src/main.rs` | gọi workaround | modify |
| `src-tauri/tauri.conf.json` | bundle + window-state | modify |
| `src-tauri/icons/*` | icon | NEW |
| `src/app/CommandPalette.tsx` | palette | NEW |
| `src/components/theme-provider.tsx`, `src/components/result-grid/theme.ts`, `src/features/console/editorTheme.ts` | theme đồng bộ | modify / NEW |
| `e2e/{wdio.conf.ts,smoke.e2e.ts}` | E2E | NEW |
| `.github/workflows/{ci,release}.yml` | CI | modify / NEW |
| `crates/mongo-spike/` | spike (không vào workspace default-members, xoá sau) | NEW (tạm) |
| `docs/decisions/20261203-…-core-contract-mongo-review.md` | kết luận spike | NEW |
| `README.md` | tài liệu | modify |

## Implementation steps
1. `gpu.rs` + unit test logic quyết định (input: có nvidia?, wayland?, biến đã đặt?, opt-out?) → danh sách biến.
2. Theme token: CSS variables → theme Glide + CodeMirror; test snapshot mapping.
3. window-state plugin + capability.
4. CommandPalette.
5. Bundle config + icon; `pnpm tauri build` tạo .deb + AppImage.
6. Thử cài .deb trên VM/container Ubuntu 24.04 và máy 26.04 (lint bằng `lintian`).
7. E2E WebdriverIO + job CI (`xvfb-run`, compose service).
8. `release.yml` theo tag, SHA256SUMS.
9. Mongo spike → decision record → xoá crate spike (hoặc giữ ở nhánh riêng).
10. README đầy đủ.

## Todo list
- [x] GPU workaround + tests
- [ ] Theme đồng bộ grid/editor
- [ ] Window state
- [x] Command palette
- [x] Bundle .deb/AppImage + icon
- [ ] Kiểm cài trên 24.04/26.04
- [ ] E2E smoke + CI job
- [ ] Release workflow
- [x] Mongo contract spike + decision record
- [x] README

## Success criteria
- [x] `cargo clippy --workspace --all-targets --all-features -- -D warnings` exits 0; `cargo test --workspace` exits 0 (gpu decision ≥5 case)
- [x] `pnpm lint && pnpm typecheck && pnpm test` exits 0
- [x] `pnpm tauri build` exits 0 và tạo `src-tauri/target/release/bundle/deb/*.deb` + `bundle/appimage/*.AppImage`
- [x] `lintian --suppress-tags no-copyright-file <deb>` không có error
- [ ] `sudo apt install ./databuntu_*.deb && dpkg -L databuntu | grep -E 'bin/databuntu|applications/.*\.desktop'` in 2 dòng
- [x] `docker compose -f dev/compose.yml up -d --wait && xvfb-run pnpm e2e` exits 0 (smoke pass)
- [ ] CI workflow `ci.yml` xanh trên PR; `release.yml` chạy thử với tag `v0.1.0-alpha.0` tạo draft release có .deb, .AppImage, SHA256SUMS
- [x] Decision record spike Mongo tồn tại, liệt kê thay đổi contract (hoặc "không cần đổi")
- [ ] Thủ công (người dùng xác nhận): cài .deb, mở từ app grid, dark/light theo hệ thống, cửa sổ nhớ vị trí, palette hoạt động

## Risk assessment
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| E2E WebKitWebDriver flaky trên CI | Medium | Medium | Chỉ 1 smoke spec; retry 1 lần; không chặn release nếu flaky nhưng phải ghi nhận |
| .deb build trên 24.04 không chạy trên 26.04 (hoặc ngược lại) | Low | High | Build trên 24.04; kiểm cài trên cả hai |
| Workaround GPU làm chậm máy không cần | Low | Low | Chỉ khi phát hiện NVIDIA; có opt-out |
| Spike Mongo cho thấy contract phải đổi lớn | Medium | Medium | Đây là mục đích spike — đổi khi P1 còn nhỏ, trước khi có người dùng |

## Security considerations
- Release artifacts kèm SHA256SUMS; action bên thứ ba pin theo commit SHA; token CI quyền tối thiểu (`contents: write` chỉ cho release job).
- Không bật updater tự động ở P1 (tránh bề mặt ký/khoá cập nhật) — người dùng tải bản mới thủ công.
- Kiểm lại CSP/capabilities cuối cùng: không capability thừa sau khi xoá spike.
- E2E dùng credential compose local, không secret thật trong CI.

## Next steps
- Phát hành `v0.1.0-alpha`, thu feedback.
- Lập plan P1.5 (SSH tunnel, import/export) và P2 (MongoDB) dựa trên decision record spike Mongo.

## Execution notes
- Theme (R1): the result and table grids use the shadcn colour tokens (converted to rgb for Glide); the
  CodeMirror editor uses its built-in light/dark themes, not the shadcn tokens — left open.
- Window state (R3): `tauri-plugin-window-state` is registered; restoring size/position across restarts was
  not verified on a real desktop session.
- E2E (R7): the smoke test checks the statement log and run status; Glide's alpha does not expose cell text
  in the DOM, so the value itself is only verified visually (`docs/images/console.png`).
- Release workflow (R8) and the e2e CI job run only on GitHub; a tag push is needed to exercise the release.

