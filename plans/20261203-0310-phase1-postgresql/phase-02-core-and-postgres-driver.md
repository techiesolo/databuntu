# Phase 02 — Core contracts + Postgres driver (không UI)

## Context links
- Parent plan: [plan.md](plan.md)
- Depends on: phase-01 (workspace, compose + seed)
- Docs/research: [research-01](research/research-01-tauri-ipc-and-postgres.md) §3, §5 · decision record §Implementation considerations

## Overview
- Date: 2026-12-03
- Priority: high
- Implementation status: done
- Review status: reviewed; post-review fixes unreviewed
- Description: Định nghĩa contract driver-agnostic trong `databuntu-core` (đủ chỗ cho Mongo sau này) và implement `databuntu-postgres`: connect + TLS, chạy query stream theo batch, cancel, introspection lazy, catalog cho autocomplete. Test bằng PG thật.

## Key insights
- `simple_query_raw` stream text rows (giữ nguyên định dạng hiển thị của Postgres, chạy được script nhiều statement) nhưng không có type OID; `prepare()` cho kiểu cột (research-01 §5) → console dùng hybrid: thử `prepare` lấy metadata cột khi SQL là 1 statement, luôn thực thi qua simple protocol.
- Cancel: `Client::cancel_token()` + `CancelToken::cancel_query(tls)` phía server, kết hợp `tokio_util::sync::CancellationToken` để dừng vòng stream phía Rust; server cancel có race → coi là best-effort (research-01 §3).
- pg_catalog nhanh hơn information_schema và có đủ object riêng của PG (matview, sequence, function) (research-01 §8).
- Không pool: mỗi phiên console 1 `Client` riêng (giữ `SET`, transaction, temp table) + 1 `Client` metadata cho mỗi connection.
- TLS: tokio-postgres-rustls 0.14 + `ring`, root CA từ `rustls-native-certs` (đọc store hệ thống Ubuntu).
- Mongo-ready: kết quả là sự kiện stream `QueryEvent`, cây metadata là node generic → không giả định table/column trong core.

## Requirements
- R1: `ConnectionConfig` (id UUID, name, host, port, database, user, ssl_mode, application_name, connect_timeout_s; không chứa password) serialize/deserialize serde, validate (port 1–65535, host không rỗng); parse được từ URI `postgres://user@host:port/db?sslmode=…` (password trong URI bị tách ra trả riêng).
- R2: `PgDriver::connect(cfg, password)` trả `PgSession`; lỗi xác thực / host không tồn tại / timeout map thành `CoreError` có `kind` phân biệt (Auth, Network, Timeout, Tls, Sql{code, position}).
- R3: `ssl_mode`: disable / prefer / require / verify-full đúng ngữ nghĩa libpq (require = mã hoá không verify cert; verify-full = verify CA + hostname).
- R4: `session.execute(sql, sink, cancel)` phát chuỗi sự kiện: `Columns{cols}` → nhiều `Rows{batch ≤ 1000}` → `Done{command_tag, rows_affected, elapsed_ms}` cho mỗi statement; lỗi SQL phát `Error{code, message, detail, hint, position}` rồi dừng.
- R5: NULL phân biệt với chuỗi `"NULL"`; bytea hiển thị hex `\x…`; giá trị > 64 KB bị cắt ở batch kèm cờ `truncated` (giá trị đầy đủ lấy qua `fetch_cell` — để phase 05).
- R6: `cancel()` trong khi `select pg_sleep(30)` → stream kết thúc với `Error{code: "57014"}` trong < 2 s.
- R7: `catalog.children(path)` trả node lazy: `[]` → databases; `[db]` → schemas (ẩn `pg_toast*`, `pg_temp*`, tuỳ chọn hiện `pg_catalog`/`information_schema`); `[db, schema]` → nhóm Tables/Views/Materialized views/Functions/Sequences; `[db, schema, "tables", t]` → nhóm Columns/Indexes/Keys.
- R8: `catalog.completion_snapshot(db)` trả trong 1 query: schemas → relations (kind) → columns (name, type) ; DB 2 000 bảng hoàn thành < 1 s trên localhost.
- R9: Tất cả identifier trong SQL sinh tự động được quote bằng hàm `quote_ident` dùng chung; giá trị luôn bind tham số.

## Architecture
```
databuntu-core (không phụ thuộc tokio-postgres/Tauri)
  config.rs   ConnectionConfig, SslMode, DriverKind{Postgres}  (+ Mongo/ClickHouse/MySQL sau)
  error.rs    CoreError { kind: ErrorKind, message, sql: Option<SqlErrorInfo> } — thiserror
  result.rs   enum QueryEvent { Columns(Vec<ColumnMeta>), Rows(RowBatch), Done(StatementDone), Notice(String), Error(SqlErrorInfo) }
              ColumnMeta { name, type_name: Option<String>, type_oid: Option<u32> }
              RowBatch { rows: Vec<Vec<Cell>> }  enum Cell { Null, Text(String), Truncated{prefix, total_len} }
  meta.rs     MetaNode { id: Vec<String> /*path*/, kind: MetaKind, name, detail: Option<String>, has_children }
              MetaKind { Database, Schema, Group(GroupKind), Table, View, MatView, Function, Sequence, Column, Index, Key }
              CompletionSnapshot { schemas: Vec<{name, relations: Vec<{name, kind, columns: Vec<{name, type_name}>}>}> }
  driver.rs   #[async_trait] trait Driver { async fn connect(&self, &ConnectionConfig, Option<SecretString>) -> Result<Box<dyn Session>> }
              #[async_trait] trait Session { async fn execute(&self, sql, sink: mpsc::Sender<QueryEvent>, cancel: CancellationToken) -> Result<()>;
                                             fn canceller(&self) -> Box<dyn Canceller>; async fn close(self: Box<Self>) }
              #[async_trait] trait Catalog { async fn children(&self, path: &[String]) -> Result<Vec<MetaNode>>;
                                             async fn completion_snapshot(&self, db) -> Result<CompletionSnapshot> }
  sql.rs      quote_ident(), split_statements_hint() (chỉ cho UI chọn statement tại con trỏ — không dùng để thực thi)

databuntu-postgres
  connect.rs  build tokio_postgres::Config, TLS connector theo SslMode, spawn connection task
  session.rs  PgSession: simple_query_raw stream → QueryEvent; Canceller qua CancelToken
  values.rs   text → Cell (NULL, truncation), bytea hex
  catalog.rs  SQL pg_catalog cho từng cấp + completion snapshot (const &str, có comment)
  errors.rs   tokio_postgres::Error → CoreError (SqlState, position)
```
- Dependency mới & lý do: `tokio-postgres 0.7.18` (driver async chuẩn), `tokio-postgres-rustls 0.14` + `rustls-native-certs` (TLS không cần OpenSSL runtime), `tokio-util` (CancellationToken), `async-trait` (trait object async — `dyn` cần boxing), `thiserror`, `serde`, `uuid`, `secrecy` (password không lộ qua Debug/log), `url` (parse URI).
- Backpressure: sink là `mpsc::channel(8)` — driver chậm lại khi UI tiêu thụ chậm, không dồn RAM.
- Giới hạn an toàn console: mặc định dừng đọc sau 100 000 dòng/statement (`Done{…, limited: true}`), cấu hình được — tránh OOM khi `select * from big`.

## Related code files
| File | Role | Change |
|---|---|---|
| `crates/core/src/{lib,config,error,result,meta,driver,sql}.rs` | contracts | NEW |
| `crates/postgres/src/{lib,connect,session,values,catalog,errors}.rs` | PG driver | NEW |
| `crates/postgres/tests/integration.rs` | test PG thật (feature `integration`) | NEW |
| `crates/postgres/Cargo.toml` | feature `integration = []` | modify |
| `dev/seed/01-fixture.sql` | thêm case thiếu nếu test cần | modify |
| `dev/compose.yml` | thêm service pg17-tls (cert self-signed) cho test TLS | modify |

## Implementation steps
1. `core/config.rs`: types + validate + parse URI; unit test (URI hợp lệ, thiếu port → 5432, password tách riêng, sslmode lạ → lỗi).
2. `core/error.rs`, `core/result.rs`, `core/meta.rs`, `core/sql.rs` (`quote_ident` + unit test: chữ hoa, dấu `"`, unicode, từ khoá).
3. `core/driver.rs`: traits như Architecture.
4. `postgres/connect.rs`: map config → `tokio_postgres::Config` (`application_name=databuntu`, `connect_timeout`), TLS theo SslMode; `prefer` = thử TLS rồi fallback plaintext.
5. `postgres/errors.rs`: map SqlState/position/auth/io/timeout.
6. `postgres/values.rs`: text → Cell, truncation 64 KB.
7. `postgres/session.rs`: `execute` qua `simple_query_raw`, gom batch 1000, phát Columns khi gặp `RowDescription`, Done theo `CommandComplete`; giới hạn 100k dòng; `select!` với `cancel.cancelled()`; Canceller gọi `cancel_query`.
8. `postgres/catalog.rs`: query pg_catalog cho từng cấp R7 (dùng `regclass`, `relkind`, `format_type`, `pg_get_indexdef`, `pg_get_constraintdef`), sort theo tên; completion snapshot 1 query `json_agg` hoặc 3 query phẳng.
9. compose: thêm `pg17-tls` (port 54318, `ssl=on`, cert sinh bởi script `dev/certs/gen.sh`, cert commit không cần vì sinh khi `up`).
10. `tests/integration.rs` (`#![cfg(feature = "integration")]`), đọc `DATABUNTU_TEST_PG16_URL`/`PG17_URL`/`PG_TLS_URL`, **panic có thông báo** nếu thiếu env (không skip).
11. Viết integration test theo Success criteria; chạy với cả PG16 và PG17.

## Todo list
- [x] core: config + URI parse + tests
- [x] core: error/result/meta/sql + tests
- [x] core: traits
- [x] postgres: connect + TLS modes
- [x] postgres: error mapping
- [x] postgres: values/truncation
- [x] postgres: session execute stream + limit + cancel
- [x] postgres: catalog levels + completion snapshot
- [x] compose TLS service + cert script
- [x] integration tests PG16/PG17/TLS

## Success criteria
- [x] `cargo clippy --workspace --all-targets --all-features -- -D warnings` exits 0
- [x] `cargo test -p databuntu-core` exits 0, ≥15 passing (config/URI, quote_ident, cell conversion)
- [x] `docker compose -f dev/compose.yml up -d --wait && DATABUNTU_TEST_PG16_URL=postgres://databuntu:databuntu@127.0.0.1:54316/databuntu DATABUNTU_TEST_PG17_URL=postgres://databuntu:databuntu@127.0.0.1:54317/databuntu DATABUNTU_TEST_PG_TLS_URL=postgres://databuntu:databuntu@127.0.0.1:54318/databuntu cargo test -p databuntu-postgres --features integration` exits 0, 0 failing; các test phải có:
  - sai password → `ErrorKind::Auth`; port đóng → `ErrorKind::Network`; host blackhole + timeout 2s → `Timeout`
  - `ssl_mode=require` với pg17-tls thành công; `verify-full` với cert self-signed → `ErrorKind::Tls`; `disable` với server bắt TLS (`hostssl` only) → lỗi
  - `select 1 as a, null as b, 'NULL' as c` → Cell `Text("1")`, `Null`, `Text("NULL")`
  - script `select 1; select 2; update …` → 3 `Done` theo thứ tự, rows_affected đúng
  - `select * from app.big_table` (200k) → dừng ở 100 000, `limited = true`, các batch ≤ 1000
  - lỗi cú pháp → `Error{code:"42601", position: Some(_)}`
  - `pg_sleep(30)` + cancel sau 300 ms → kết thúc với `57014` trong < 2 s
  - catalog: các cấp R7 trả đúng tên trong seed; schema `pg_toast` bị ẩn; tên bảng có chữ hoa/dấu cách được quote đúng
  - completion snapshot chứa mọi bảng/cột của seed
- [x] `cargo test --workspace` (không feature) exits 0 khi không có DB

## Risk assessment
| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Contract core quá PG-centric → viết lại khi thêm Mongo | Medium | High | Review contract với checklist Mongo (find trả document → thêm `QueryEvent::Documents` không phá variant cũ); spike Mongo nhỏ trước khi đóng P1 (phase 06) |
| `simple_query_raw` thiếu type → UI không biết căn số | Medium | Low | `prepare()` best-effort cho statement đơn; fallback căn trái |
| Cancel race (query xong trước khi cancel tới) | High | Low | Coi cancel là best-effort; UI luôn dừng stream phía Rust |
| Test timeout flaky trong CI | Medium | Medium | Dùng địa chỉ blackhole `10.255.255.1` + timeout ngắn; nếu CI chặn thì dùng listener TCP tự mở không accept |
| Snapshot catalog chậm trên DB rất lớn (>20k bảng) | Low | Medium | Giới hạn + load theo schema khi cần; đo ở R8 |

## Security considerations
- Password chỉ đi dưới dạng `SecretString`, không bao giờ nằm trong `ConnectionConfig`, log, hay `Debug`.
- Mọi SQL do app sinh: identifier qua `quote_ident`, giá trị qua bind param — không nối chuỗi giá trị.
- SQL người dùng chạy nguyên văn là chủ đích (đây là SQL client); không cần lọc nhưng không bao giờ log nội dung query ở mức info.
- `verify-full` dùng store CA hệ thống; `require` hiển thị rõ là không verify (để phase 03 cảnh báo UI).
- `application_name=databuntu` để DBA nhận diện.

## Next steps
- Phase 03 bọc `Driver/Catalog` vào Tauri state + commands, thêm secrets.
- Phase 04 nối `execute` → `ipc::Channel`.
