# Phase 05 — Table data editor (xem/sửa/thêm/xoá dòng)

## Context links
- Parent plan: [plan.md](plan.md)
- Depends on: phase-04 (ResultGrid adapter, registry, tabs)
- Docs/research: [research-01](research/research-01-tauri-ipc-and-postgres.md) §5 (typed statements + `::text` cast) · [research-02](research/research-02-frontend-grid-editor.md) §2

## Overview
- Date: 2026-12-03
- Priority: medium
- Implementation status: done
- Review status: reviewed; post-review fixes unreviewed
- Description: "Open data" trên bảng/view mở tab grid có paging, sort, filter WHERE; với bảng có PK/unique NOT NULL key: sửa ô, thêm, xoá dòng, xem trước SQL rồi commit trong 1 transaction.

## Key insights
- Đọc dữ liệu bằng prepared statement với cột `::text` để có giá trị hiển thị nhất quán + type OID từ `prepare()`; ghi bằng `$n::text::<format_type>` → server tự parse theo kiểu thật, không cần map kiểu từng loại ở Rust (research-01 §5).
- Không có PK/unique key → không xác định được dòng an toàn → read-only (không dùng `ctid` vì không ổn định qua VACUUM FULL/UPDATE).
- Paging bằng `LIMIT/OFFSET` đủ cho P1 (bảng 200k OK); keyset pagination để sau.
- Glide edit có bug keystroke đầu (#1202) → phải test thủ công; fallback là mở editor bằng Enter/double-click.

## Requirements
- R1: "Open data" (context menu / Enter trên node bảng) mở tab `schema.table`, tải trang 500 dòng, cuộn tới cuối tự tải trang tiếp (tối đa 100 000 dòng đã tải).
- R2: Click header → `ORDER BY` cột (asc/desc/none, nhiều cột với Shift); ô WHERE tự do (text gửi nguyên vào `WHERE (…)`) — lỗi hiển thị như console.
- R3: Bảng có PK hoặc unique key NOT NULL → editable; không có → banner "Read-only: bảng không có khoá chính" và tắt edit. View/matview luôn read-only.
- R4: Sửa ô: ô đổi màu, giữ bản gốc; set NULL qua context menu "Set NULL" (phím tắt để sau, tránh trùng keymap console); giá trị bị truncate (> 64 KB) không cho sửa inline, chỉ mở dialog xem/sửa đầy đủ (`fetch_cell`).
- R5: Thêm dòng (dòng mới ở cuối, cột có default hiển thị `<default>` và bỏ khỏi INSERT nếu không nhập); xoá dòng (đánh dấu gạch ngang).
- R6: "Preview" hiển thị SQL sẽ chạy (đã điền literal để đọc, nhưng thực thi bằng param); "Submit" chạy tất cả trong `BEGIN … COMMIT`; lỗi bất kỳ → `ROLLBACK`, giữ nguyên thay đổi pending, chỉ ra dòng lỗi; "Revert" bỏ hết pending.
- R7: UPDATE/DELETE dùng `WHERE` theo khoá với giá trị gốc; nếu `rows_affected != 1` cho bất kỳ câu nào → ROLLBACK + báo "dòng đã bị thay đổi/xoá bởi phiên khác".
- R8: Sau commit thành công: tải lại các dòng bị ảnh hưởng (theo khoá) để hiển thị giá trị server (default, trigger).
- R9: Tab có pending changes: đánh dấu `●`, cảnh báo khi đóng.

## Architecture
```
TableDataTab
 ├─ Toolbar: WHERE input, Refresh, Add row, Delete, Revert, Preview, Submit, "N changes"
 ├─ ResultGrid (editable=true khi có key)  ◄─ PageStore (trang 500) + ChangeSet (pending)
 └─ PreviewDialog (SQL read-only, CodeMirror)

src-tauri/commands/table.rs
  table_meta(conn, db, schema, table) -> { columns: [{name, type_name, type_oid, nullable, has_default, is_generated}], key: Option<Vec<col>>, kind }
  table_page(conn, db, schema, table, where_sql?, order_by[], offset, limit) -> RowBatch (Raw)
  table_fetch_cell(conn, …, key_values, column) -> String
  table_apply(conn, …, changes: ChangeSet) -> ApplyResult { refreshed_rows } | ApplyError { index, error }
  table_preview(…, changes) -> String

crates/postgres/src/table.rs
  build_select / build_update / build_insert / build_delete → (sql, params: Vec<Option<String>>)
  — identifier qua quote_ident, giá trị qua $n::text::<type>, cột generated/identity always bị loại khỏi INSERT/UPDATE
```
- Session: table editor dùng session riêng mỗi tab (giống console) để transaction submit không chen với console.
- `ChangeSet` = `{ updates: [{key, set: {col: Option<String>}}], inserts: [{values}], deletes: [{key}] }`; thứ tự thực thi: delete → update → insert.

## Related code files
| File | Role | Change |
|---|---|---|
| `crates/core/src/table.rs` | TableMeta, ChangeSet, ApplyResult types | NEW |
| `crates/postgres/src/table.rs` | SQL builder + meta query + apply | NEW |
| `crates/postgres/tests/integration.rs` | test table editor | modify |
| `src-tauri/src/commands/table.rs` | commands | NEW |
| `src/features/table-editor/{TableDataTab,Toolbar,PageStore,changeSet,PreviewDialog,CellDialog}.ts(x)` | UI | NEW |
| `src/components/result-grid/glideAdapter.tsx` | bật edit, màu ô thay đổi | modify |
| `src/features/explorer/TreeNode.tsx` | bật "Open data" | modify |

## Implementation steps
1. `core/table.rs` types.
2. `postgres/table.rs`: `table_meta` (pg_attribute, pg_index chọn PK trước, rồi unique index không partial, mọi cột NOT NULL; `attgenerated`, `attidentity`).
3. SQL builders + unit test chuỗi SQL kỳ vọng (tên có hoa/dấu cách/`"`; NULL; generated column bị loại).
4. `table_page` (prepared, `::text` các cột, ORDER BY quote, WHERE người dùng bọc ngoặc), `table_fetch_cell`.
5. `apply`: BEGIN, chạy theo thứ tự, kiểm tra rows_affected, COMMIT/ROLLBACK, refresh rows; `preview` render literal bằng `quote_literal` phía server (`select quote_literal($1)`) hoặc hàm escape tương đương có test.
6. Commands + bindings.
7. `PageStore` (lazy page), `changeSet.ts` (thêm/sửa/xoá/revert, sửa lại về giá trị gốc thì xoá khỏi changeset) + tests.
8. `TableDataTab` + Toolbar + PreviewDialog + CellDialog; adapter grid editable, NULL, `<default>`.
9. Bật "Open data" trong tree; cảnh báo đóng tab có pending.

## Todo list
- [x] Types core
- [x] table_meta (PK/unique, generated, identity)
- [x] SQL builders + unit tests
- [x] table_page / fetch_cell
- [x] apply transaction + conflict detection + refresh
- [x] preview
- [x] Commands
- [x] PageStore + changeSet + tests
- [x] UI tab, preview, cell dialog, grid edit
- [x] Open data từ tree

## Success criteria
- [x] `cargo clippy --workspace --all-targets --all-features -- -D warnings` exits 0
- [x] `cargo test -p databuntu-postgres` exits 0 (builder: ≥10 test, gồm identifier đặc biệt, NULL, generated bị loại, composite key)
- [x] `DATABUNTU_TEST_PG17_URL=… cargo test -p databuntu-postgres --features integration` exits 0, gồm:
  - bảng không PK → `key = None`; bảng composite PK → key 2 cột; unique-nullable không được chọn
  - update jsonb/uuid/timestamptz/numeric/array/enum qua `::text::type` thành công, đọc lại đúng
  - ChangeSet có 1 câu lỗi (vi phạm NOT NULL) → không thay đổi nào được lưu (kiểm từ session khác)
  - dòng bị session khác xoá trước khi submit → ApplyError conflict, ROLLBACK
  - WHERE người dùng sai cú pháp → Error 42601
- [x] `pnpm test` exits 0: changeSet (sửa về giá trị gốc → hết pending; xoá dòng mới thêm → bỏ khỏi inserts), PageStore paging
- [x] `pnpm lint && pnpm typecheck` exits 0
- [ ] Thủ công (người dùng xác nhận): mở `app.users`, sort, filter, sửa 2 ô + thêm 1 + xoá 1, Preview đúng, Submit, dữ liệu đổi trong console; mở bảng không PK → read-only banner; gõ trực tiếp vào ô (kiểm bug Glide #1202)

## Risk assessment
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Ghi đè dữ liệu do khoá sai | Low | High | Chỉ PK/unique NOT NULL; kiểm rows_affected == 1; transaction |
| Glide edit bug (#1202) | Medium | Medium | Test thủ công; workaround mở editor bằng Enter; fallback TanStack theo adapter |
| Cast `::text::type` lỗi với kiểu đặc biệt (domain, composite, range) | Medium | Low | Test các kiểu seed; lỗi trả về rõ ràng, không mất dữ liệu nhờ transaction |
| OFFSET chậm ở trang sâu | Low | Low | Giới hạn 100k dòng đã tải; keyset để sau |

## Security considerations
- WHERE/ORDER từ người dùng: WHERE là SQL tự do có chủ đích (người dùng đã có quyền chạy SQL trong console) nhưng luôn bọc `WHERE (…)` và chạy dưới quyền DB của họ; ORDER BY chỉ nhận tên cột có trong `table_meta` (whitelist), quote bằng `quote_ident`.
- Giá trị ghi luôn qua bind param; preview literal chỉ để hiển thị, không bao giờ thực thi.
- Không dùng `ctid`/heuristic xác định dòng.

## Next steps
- Phase 06 hoàn thiện, đóng gói, E2E smoke dùng luồng connect → console → table edit.
