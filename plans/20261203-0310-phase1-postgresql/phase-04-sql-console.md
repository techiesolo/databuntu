# Phase 04 — SQL console: editor, kết quả streaming, cancel, history, autocomplete

## Context links
- Parent plan: [plan.md](plan.md)
- Depends on: phase-03 (connections, AppState, shell); phase-01 quyết định grid
- Docs/research: [research-01](research/research-01-tauri-ipc-and-postgres.md) §2–3 · [research-02](research/research-02-frontend-grid-editor.md) §2–4

## Overview
- Date: 2026-12-03
- Priority: high
- Implementation status: done
- Review status: reviewed; post-review fixes unreviewed
- Description: Trái tim của P1. Tab console gắn với 1 connection (session riêng), CodeMirror editor, chạy statement/selection/script, kết quả stream qua `ipc::Channel` vào grid ảo hoá read-only, cancel, lịch sử query, autocomplete theo catalog.

## Key insights
- Tauri không abort được `invoke` (issue #8351) → registry query trong state: `query_id → (CancellationToken, Canceller)`, command `query_cancel` riêng (research-01 §3).
- `Channel<Vec<u8>>` bị encode thành mảng số JSON → gửi `InvokeResponseBody::Raw`; batch 500–2000 dòng để đi đường fetch thay vì eval (research-01 §2). Kích thước batch chốt theo số đo spike phase 01.
- lang-sql `schema` option nhận object lồng nhau → feed từ `completion_snapshot`; giới hạn: alias chỉ trong FROM/JOIN đơn giản, không CTE/subquery/function signature (research-02 §4).
- postgres-language-server không embed được (crate `pgls_*` chưa publish) → để sau.

## Requirements
- R1: "New console" từ toolbar/context menu/`Ctrl+Shift+N` mở tab mới gắn connection đang chọn; mỗi tab có `PgSession` riêng (tạo lazy khi chạy lần đầu, đóng khi đóng tab).
- R2: `Ctrl+Enter` chạy statement tại con trỏ (hoặc selection nếu có); `Ctrl+Shift+Enter` chạy cả script.
- R3: Kết quả: mỗi statement trả result set → tab con trong panel kết quả (dưới editor, resize được); statement không trả dòng hiển thị `command_tag` + rows affected + thời gian.
- R4: Dòng đầu hiển thị < 300 ms sau khi server trả (localhost); 100 000 dòng × 20 cột load xong không đơ UI (main thread không block > 100 ms liên tục).
- R5: Nút Stop / `Ctrl+.` huỷ query đang chạy; tab hiển thị "Cancelled"; session vẫn dùng được cho query tiếp theo.
- R6: Lỗi SQL hiển thị code + message + detail/hint; có `position` → gạch đỏ vị trí trong editor.
- R7: Grid: header có tên + kiểu cột, NULL hiển thị mờ `<null>`, số căn phải khi biết kiểu, chọn ô/vùng, `Ctrl+C` copy TSV, banner "Đã giới hạn 100 000 dòng" khi `limited`.
- R8: Autocomplete: keyword PG; sau `FROM`/`JOIN` gợi ý schema/table; sau `alias.` gợi ý cột của bảng có alias trong cùng statement; snapshot nạp khi connect, refresh thủ công + sau DDL thành công (`CREATE/ALTER/DROP`).
- R9: Lịch sử: mỗi lần chạy ghi `{ts, connection_id, database, sql, duration_ms, status, rows}` vào `$XDG_DATA_HOME/databuntu/history.jsonl`, giới hạn 10 000 entry (xoay vòng); panel History tìm kiếm, double-click mở vào editor.
- R10: Nội dung tab console tự lưu (draft) vào `$XDG_DATA_HOME/databuntu/consoles/<tab_id>.sql`, mở lại app khôi phục tab.
- R11: Transaction: status bar hiện trạng thái `idle / in transaction / failed transaction` của session (theo `ReadyForQuery`); cảnh báo khi đóng tab đang mở transaction.

## Architecture
```
ConsoleTab
 ├─ SqlEditor (CodeMirror: lang-sql PG dialect, schema completion, lint marker lỗi, keymap)
 ├─ ResultsPanel ── ResultTabs ── ResultGrid (adapter → Glide | TanStack)  ◄─ ResultStore (rows theo chunk, append-only)
 └─ useQueryRunner: invoke query_run(tab_id, sql, channel) ; query_cancel(query_id)

src-tauri/commands/query.rs
  query_run(conn_id, tab_id, sql, on_event: Channel) -> {query_id}
     ├ lấy/tạo session của tab (SessionRegistry)
     ├ đăng ký CancellationToken + Canceller vào QueryRegistry
     └ spawn: core execute → mpsc → encode QueryEvent → Channel.send(Raw bytes)
  query_cancel(query_id)
  console_close(tab_id)
  history_list(filter, limit) / history_clear()
  catalog_completion(conn_id, db) -> CompletionSnapshot
```
- Wire format sự kiện: JSON UTF-8 trong `InvokeResponseBody::Raw`, mỗi message = 1 `QueryEvent` có `query_id` + `seq`; frontend decode bằng `TextDecoder` + `JSON.parse`. Đổi sang binary cột-theo-cột chỉ khi số đo R4 không đạt.
- `ResultStore`: chunk 1 000 dòng, `getCellContent(col,row)` đọc trực tiếp từ chunk (không copy ra mảng phẳng); không đưa rows vào React state (chỉ đếm dòng → re-render).
- Statement tại con trỏ: dùng tách statement của CodeMirror/lang-sql (theo `;` có hiểu chuỗi/comment/dollar-quote) — chỉ phục vụ chọn đoạn gửi đi; server vẫn parse.
- History lưu trong core (`history_store.rs`) để test không cần Tauri.

## Related code files
| File | Role | Change |
|---|---|---|
| `crates/core/src/history_store.rs` | JSONL append + rotate + search | NEW |
| `crates/postgres/src/session.rs` | phát trạng thái transaction trong `Done` | modify |
| `src-tauri/src/commands/{query,history}.rs` | commands | NEW |
| `src-tauri/src/registry.rs` | SessionRegistry, QueryRegistry | NEW |
| `src-tauri/src/commands/catalog.rs` | thêm `catalog_completion` | modify |
| `src/features/console/{ConsoleTab,SqlEditor,ResultsPanel,ResultTabs,useQueryRunner,resultStore,completion}.ts(x)` | console | NEW |
| `src/components/result-grid/{ResultGrid,glideAdapter}.tsx` | adapter grid (dùng lại ở phase 05) | NEW |
| `src/features/history/HistoryPanel.tsx` | lịch sử | NEW |
| `src/app/{Shell,EditorTabs}.tsx` | vùng tab giữa thật, khôi phục tab | modify / NEW |

## Implementation steps
1. `core/history_store.rs` + tests (append, rotate ở 10 000, search substring, file hỏng 1 dòng → bỏ qua dòng đó).
2. `session.rs`: thêm `tx_status` vào `Done` (từ ReadyForQuery); integration test `begin;` → `InTransaction`.
3. `registry.rs`: SessionRegistry theo `tab_id`, QueryRegistry theo `query_id`; 1 query/tab tại một thời điểm (query mới khi đang chạy → lỗi `Busy`).
4. `commands/query.rs`: `query_run` spawn task, encode + `Channel.send` Raw, ghi history khi xong; `query_cancel`; `console_close` (rollback nếu đang trong transaction rồi đóng).
5. `catalog_completion` + chuyển snapshot sang shape `schema` của lang-sql ở frontend (`completion.ts`), alias resolver đơn giản (regex trên statement hiện tại, có unit test).
6. `ResultGrid` adapter (interface: `columns`, `rowCount`, `getCell`, `onCopy`, editable=false); impl theo quyết định phase 01.
7. `resultStore.ts` + test (append chunk, getCell, reset khi chạy lại).
8. `SqlEditor`: keymap R2/R5, gạch lỗi theo position, draft autosave (debounce 500 ms) qua command `console_save_draft`.
9. `ResultsPanel` + `ResultTabs` + banner limited + copy TSV.
10. `EditorTabs`: mở/đóng/khôi phục tab, đánh dấu tab đang chạy; cảnh báo đóng khi trong transaction.
11. `HistoryPanel` (panel phụ trong explorer hoặc tab dưới).
12. Bench: test Rust đo encode 100k×20 < 500 ms; đo thủ công R4 bằng Performance panel (WebKit inspector `pnpm tauri dev`), ghi vào `docs/spikes/`.

## Todo list
- [x] history_store + tests
- [x] tx_status trong Done
- [x] Session/Query registry
- [x] query_run / query_cancel / console_close
- [x] completion snapshot → lang-sql schema + alias resolver
- [x] ResultGrid adapter + resultStore
- [x] SqlEditor (keymap, lỗi, draft)
- [ ] ResultsPanel/ResultTabs/copy TSV
- [x] EditorTabs + khôi phục
- [x] HistoryPanel
- [x] Đo hiệu năng R4

## Success criteria
- [x] `cargo clippy --workspace --all-targets --all-features -- -D warnings` exits 0
- [x] `cargo test --workspace` exits 0 (history_store ≥5 test)
- [x] `DATABUNTU_TEST_PG17_URL=… cargo test --workspace --features integration` exits 0, gồm: query_run stream đủ 100 000 dòng theo `seq` liên tục; cancel `pg_sleep(30)` → event Error 57014 < 2 s rồi `select 1` trên cùng tab thành công; 2 query song song trên 1 tab → `Busy`; `begin;` → `tx_status=InTransaction`; console_close khi đang transaction → rollback (dòng insert không tồn tại từ session khác)
- [x] `pnpm test` exits 0: alias resolver (`select u. from app.users u join app.orders o on …` → gợi ý cột users), snapshot→schema mapping, resultStore, keymap chọn statement tại con trỏ (có chuỗi chứa `;`, dollar-quote)
- [x] `pnpm lint && pnpm typecheck` exits 0
- [ ] Thủ công (người dùng xác nhận): `select * from app.big_table` hiện dòng đầu gần như tức thì, cuộn 100k dòng mượt, banner limited; Stop huỷ `select pg_sleep(30)`; lỗi cú pháp gạch đúng vị trí; autocomplete gợi ý bảng sau FROM và cột sau `alias.`; đóng/mở app khôi phục tab + nội dung; history tìm được query vừa chạy

## Risk assessment
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| JSON decode 100k dòng đơ main thread | Medium | High | Batch nhỏ + decode từng message; nếu vẫn đơ → decode trong Web Worker hoặc binary format |
| Glide alpha bug keystroke (#1202) | Medium | Low (P4 read-only) | Adapter cô lập; phase 05 mới cần edit |
| Autocomplete sai với SQL phức tạp | High | Low | Ghi rõ giới hạn; fallback gợi ý keyword + mọi bảng |
| Rò session khi tab đóng bất thường / app crash | Low | Medium | Đóng session khi window close; server tự dọn khi socket đứt |
| History chứa dữ liệu nhạy cảm trong SQL literal | Medium | Medium | Tuỳ chọn tắt history theo connection; nút xoá; file 0600 |

## Security considerations
- history.jsonl và drafts: quyền 0600, thư mục 0700; không ghi password (URI có password trong SQL như `dblink` là nội dung người dùng — nêu trong README).
- Không log nội dung SQL/kết quả ở mức info; chỉ debug khi bật cờ.
- `query_id`/`tab_id` do backend sinh (UUID), frontend không đoán được để huỷ query của tab khác (dù cùng user, vẫn tránh lỗi logic).
- Không `dangerouslySetInnerHTML` khi hiển thị giá trị cell / lỗi server.

## Next steps
- Phase 05 dùng lại `ResultGrid` (bật editable) và session metadata cho table editor.
