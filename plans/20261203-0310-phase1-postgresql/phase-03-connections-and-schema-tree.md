# Phase 03 — Connection manager, secrets, app shell & schema tree

## Context links
- Parent plan: [plan.md](plan.md)
- Depends on: phase-02 (core + driver)
- Docs/research: [research-01](research/research-01-tauri-ipc-and-postgres.md) §7 (keyring) · [research-02](research/research-02-frontend-grid-editor.md) §1 (shadcn shell, tree)

## Overview
- Date: 2026-12-03
- Priority: high
- Implementation status: pending
- Review status: not-reviewed
- Description: Lớp app đầu tiên dùng được: lưu/sửa/xoá/test connection, mật khẩu vào Secret Service, kết nối/ngắt, shell IDE (explorer trái, vùng tab giữa, status bar), cây schema lazy ảo hoá.

## Key insights
- keyring 4.x giờ là wrapper mỏng → dùng `keyring-core 1.1` + `zbus-secret-service-keyring-store 1.0` feature `rt-tokio-crypto-rust` (thuần Rust, không cần libsecret runtime); khi không có Secret Service / bị khoá → lỗi `NoStorageAccess`/`PlatformFailure` → fallback hỏi password mỗi phiên, giữ trong RAM (research-01 §7).
- `oo7` hợp cho Flatpak sau này → đặt secrets sau trait `SecretStore` trong core.
- shadcn không có tree chính thức; PG có thể hàng nghìn bảng → tree ảo hoá tự viết trên `@tanstack/react-virtual` (research-02 §1).
- `react-resizable-panels` v4 dùng API `orientation` (research-02 §1).
- Config connection lưu file JSON tự quản lý trong core (test được không cần Tauri) thay vì `tauri-plugin-store`.
- (Từ phase 02) `PgSession` chỉ duyệt được catalog của database nó kết nối; `children([])` đánh dấu `has_children` chỉ cho database hiện tại. Muốn mở database khác trong cây → mở thêm metadata session cho database đó (quyết định khi làm phase này).

## Requirements
- R1: Connection lưu ở `$XDG_CONFIG_HOME/databuntu/connections.json` (mặc định `~/.config/…`), quyền file 0600, ghi atomic (tmp + rename), có `version: 1` để migrate sau.
- R2: Password lưu Secret Service với attribute `{service: "databuntu", connection_id}`; tuỳ chọn "Không lưu mật khẩu" → hỏi mỗi lần kết nối.
- R3: Secret Service không khả dụng → UI báo một lần, chuyển sang chế độ hỏi password; app không crash.
- R4: Dialog connection: name, host, port, database, user, password, SSL mode, "Paste URI" điền form; nút **Test** hiện thời gian + server version hoặc lỗi theo kind.
- R5: Xoá connection xoá luôn secret; đổi tên không đổi id.
- R6: Kết nối: tạo metadata session; ngắt: đóng mọi session của connection; trạng thái hiển thị trên node gốc (idle/connecting/connected/error).
- R7: Cây schema: expand lazy gọi `catalog_children`, cache theo path, nút refresh theo node; filter tên (client-side trên node đã tải); 5 000 bảng trong 1 schema cuộn mượt.
- R8: Context menu node: Refresh, Copy name, Copy qualified name; trên bảng/view: "Open data" (phase 05), "New console" (phase 04) — phase này chỉ hiện disabled.
- R9: Shell: panel trái (explorer) resize/thu gọn, vùng tab giữa (placeholder), status bar (connection đang chọn, version server); kích thước panel nhớ giữa các lần mở (localStorage).
- R10: Lỗi từ backend tới frontend có shape thống nhất `{kind, message, sql?}`; hiển thị bằng toast (sonner) hoặc inline trong dialog.

## Architecture
```
Frontend (React)                          src-tauri                              core / postgres
features/connections/                     commands/connections.rs                 core::config_store (file JSON)
  ConnectionDialog, useConnections  ──►   list/save/delete/test/connect/disconnect ─► core::secrets::SecretStore (trait)
features/explorer/                        commands/catalog.rs                       ├ KeyringStore (zbus secret service)
  SchemaTree (virtual), TreeNode   ──►   catalog_children(conn_id, path)          └ MemoryStore (fallback/session)
app/Shell (resizable panels)              state.rs: AppState {                      postgres::PgDriver / Catalog
lib/ipc.ts (typed invoke + error)           connections: RwLock<HashMap<ConnId, LiveConn>>,
                                            store, secrets }
                                          error.rs: CoreError → serde IpcError
```
- Commands (tất cả `async`, trả `Result<T, IpcError>`):
  - `connections_list() -> Vec<ConnectionConfig>`
  - `connections_save(cfg, password: Option<String>, save_password: bool) -> ConnectionConfig`
  - `connections_delete(id)`
  - `connections_test(cfg, password: Option<String>) -> {server_version, elapsed_ms}`
  - `connections_connect(id, password: Option<String>) -> {server_version}` — `NeedPassword` error nếu không có secret và không truyền password
  - `connections_disconnect(id)`
  - `catalog_children(id, path: Vec<String>) -> Vec<MetaNode>`
- Kiểu TS sinh từ Rust bằng `specta`/`tauri-specta` → không viết tay type trùng lặp (dependency mới: tránh lệch contract giữa Rust và TS — lý do đủ vì contract nhiều và sẽ còn tăng).

## Related code files
| File | Role | Change |
|---|---|---|
| `crates/core/src/config_store.rs` | đọc/ghi connections.json | NEW |
| `crates/core/src/secrets.rs` | trait SecretStore + MemoryStore | NEW |
| `src-tauri/src/secrets_keyring.rs` | KeyringStore (Secret Service) | NEW |
| `src-tauri/src/{state,error}.rs` | AppState, IpcError | NEW |
| `src-tauri/src/commands/{mod,connections,catalog}.rs` | commands | NEW |
| `src-tauri/src/lib.rs` | đăng ký state/commands, export bindings specta | modify |
| `src/lib/ipc.ts`, `src/lib/bindings.ts` (generated) | client IPC có kiểu | NEW |
| `src/app/Shell.tsx`, `src/app/StatusBar.tsx` | layout | NEW |
| `src/features/connections/{ConnectionDialog,ConnectionForm,useConnections}.tsx` | UI connection | NEW |
| `src/features/explorer/{SchemaTree,TreeNode,useCatalog}.tsx` | cây schema | NEW |
| `src/components/ui/*` | shadcn: dialog, input, select, button, context-menu, resizable, sonner, tooltip, scroll-area | NEW (CLI) |

## Implementation steps
1. `core/config_store.rs`: load (file thiếu → rỗng; JSON hỏng → backup `.corrupt-<ts>` + rỗng + cảnh báo), save atomic 0600; unit test với tempdir.
2. `core/secrets.rs`: trait `SecretStore { get, set, delete }` + `MemoryStore`; test.
3. `src-tauri/secrets_keyring.rs`: impl qua keyring-core + zbus store; wrapper fallback → MemoryStore khi lỗi NoStorageAccess/PlatformFailure, ghi trạng thái `secrets_available`.
4. `state.rs` + `error.rs` (IpcError serde, không chứa password).
5. Commands connections + catalog; đăng ký; sinh `bindings.ts` bằng tauri-specta khi build debug.
6. `lib/ipc.ts`: wrapper ném `IpcError` có kiểu; `mockIPC` helper cho test.
7. Thêm component shadcn cần thiết qua CLI.
8. `Shell.tsx`: `ResizablePanelGroup orientation="horizontal"` (explorer | main), status bar; nhớ layout.
9. `ConnectionDialog`: form + Paste URI + Test + Save; validation phía client giống core.
10. `SchemaTree`: flatten node đã expand → `useVirtualizer`; icon theo `MetaKind`; keyboard ←/→/↑/↓/Enter; context menu.
11. Vitest: form validation, paste URI, tree expand/collapse với `mockIPC`, hiển thị lỗi NeedPassword → prompt.
12. Rust tests: config_store, secrets fallback (giả lập lỗi bằng store luôn trả lỗi), command connect/disconnect với PG thật (feature integration).

## Todo list
- [ ] config_store + tests
- [ ] SecretStore trait + MemoryStore + KeyringStore + fallback
- [ ] AppState, IpcError
- [ ] Commands connections/catalog + specta bindings
- [ ] ipc.ts typed wrapper
- [ ] Shell layout + status bar
- [ ] ConnectionDialog (URI, Test, Save)
- [ ] SchemaTree ảo hoá + context menu + keyboard
- [ ] Vitest + Rust tests

## Success criteria
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings` exits 0
- [ ] `cargo test --workspace` exits 0 (config_store: file thiếu, file hỏng → backup, quyền 0600; MemoryStore; fallback khi store lỗi)
- [ ] `DATABUNTU_TEST_PG17_URL=… cargo test -p databuntu --features integration` exits 0 (connect → catalog_children 3 cấp → disconnect)
- [ ] `pnpm lint && pnpm typecheck` exits 0; `git diff --exit-code src/lib/bindings.ts` sau `pnpm tauri build --debug --no-bundle` (bindings không lệch)
- [ ] `pnpm test` exits 0, ≥10 passing
- [ ] Thủ công (người dùng xác nhận): tạo connection tới PG17 compose, Test hiện version, Save, kết nối, mở cây tới cột của `app.big_table`; `secret-tool search service databuntu` thấy entry; xoá connection → entry biến mất; `stat -c %a ~/.config/databuntu/connections.json` in `600`

## Risk assessment
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Secret Service không chạy (session tối giản, SSH, WSL) | Medium | Medium | Fallback MemoryStore + thông báo rõ |
| tauri-specta chưa theo kịp Tauri 2.13 | Medium | Low | Nếu lỗi: viết type TS tay + test snapshot JSON shape phía Rust |
| Tree tự viết thiếu a11y | Medium | Low | role="tree"/"treeitem", aria-expanded, keyboard nav |
| File config hỏng do tắt máy khi ghi | Low | Medium | Ghi atomic + backup khi parse lỗi |

## Security considerations
- Password không ghi đĩa ngoài Secret Service; không có trong connections.json, log, IpcError, hay localStorage.
- Password đi qua IPC một lần lúc save/connect; frontend không giữ lại sau khi submit form.
- File config 0600, thư mục 0700.
- `ssl_mode=disable`/`prefer` hiển thị cảnh báo khi host không phải localhost.
- Commands kiểm tra `conn_id` tồn tại; path catalog chỉ dùng làm tham số bind/so khớp, không nối vào SQL.

## Next steps
- Phase 04 thêm session console theo connection và tab editor vào vùng giữa.
