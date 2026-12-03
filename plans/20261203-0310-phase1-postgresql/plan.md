# Databuntu P1 — PostgreSQL client (Tauri 2 + React + shadcn/ui)

- Created: 2026-12-03 03:10
- Mode: hard (greenfield, nhiều dependency mới, bề mặt bảo mật: credential + SQL)
- Source: [docs/decisions/20261203-databuntu-architecture.md](../../docs/decisions/20261203-databuntu-architecture.md)
- Research: [research-01 Tauri IPC & Postgres](research/research-01-tauri-ipc-and-postgres.md) · [research-02 Frontend grid/editor](research/research-02-frontend-grid-editor.md)

## Goal
Một desktop app chạy trên Ubuntu 24.04+/26.04: lưu connection PostgreSQL (mật khẩu trong keyring),
duyệt schema dạng cây, chạy SQL trong editor nhiều tab với autocomplete theo schema, xem kết quả lớn
mượt trong grid ảo hoá, sửa dữ liệu bảng có PK, cancel query; đóng gói .deb + AppImage.

## Scope
In:
- Cargo workspace: `databuntu-core` (contract, không phụ thuộc Tauri) + `databuntu-postgres` + `src-tauri`
- Connection: host/port/db/user, SSL mode (disable/prefer/require/verify-full), test connection
- Schema tree lazy (database → schema → tables/views/matviews/functions/sequences → columns/indexes)
- SQL console: multi-tab, chạy statement/selection/script, stream kết quả theo batch, cancel, lịch sử query
- Autocomplete: keyword + schema/table/column (CodeMirror lang-sql + catalog backend), alias FROM/JOIN đơn giản
- Table data editor: paging, ORDER BY, WHERE tự do, sửa ô / thêm / xoá dòng → preview SQL → commit trong transaction
- Theme sáng/tối theo hệ thống, UI dày đặc kiểu IDE; packaging .deb/AppImage; CI GitHub Actions
- License Apache-2.0, pnpm, Postgres test qua Docker/Podman compose (PG 16 + 17)

Out (cố ý):
- SSH tunnel, import/export (→ P1.5); MongoDB/ClickHouse/MySQL (→ P2–P4)
- ER diagram, explain plan trực quan, schema diff, DDL editor GUI, plugin system
- Dock kéo thả (dockview) — P1 dùng `react-resizable-panels`; Snap/Flatpak; macOS/Windows
- Autocomplete qua postgres-language-server (không embed được; cân nhắc sidecar LSP sau)
- Connection pooling (deadpool) — mỗi tab console 1 `Client` riêng giữ session/transaction

## Phases
| # | Phase | Status | File |
|---|---|---|---|
| 01 | Scaffold, toolchain & spike rủi ro (WebKitGTK, glide alpha, IPC) | pending | [phase-01-scaffold-and-spike.md](phase-01-scaffold-and-spike.md) |
| 02 | Core contracts + Postgres driver (không UI) | pending | [phase-02-core-and-postgres-driver.md](phase-02-core-and-postgres-driver.md) |
| 03 | Connection manager, secrets, app shell & schema tree | pending | [phase-03-connections-and-schema-tree.md](phase-03-connections-and-schema-tree.md) |
| 04 | SQL console: editor, kết quả streaming, cancel, history, autocomplete | pending | [phase-04-sql-console.md](phase-04-sql-console.md) |
| 05 | Table data editor (xem/sửa/thêm/xoá dòng) | pending | [phase-05-table-data-editor.md](phase-05-table-data-editor.md) |
| 06 | Polish, packaging .deb/AppImage, E2E smoke, release CI | pending | [phase-06-packaging-and-release.md](phase-06-packaging-and-release.md) |

Status: pending | done | blocked

## Open questions
1. Glide Data Grid chỉ hỗ trợ React 19 ở bản alpha (`6.0.4-alpha24`, bug #1189/#1202). Phase 01 có cổng quyết định; nếu fail → TanStack Table + Virtual. Chấp nhận rủi ro này?
2. Docker hay Podman trên máy dev (compose file viết tương thích cả hai)?
3. Lịch sử query lưu bao lâu / giới hạn bao nhiêu dòng (đề xuất: 10 000 entry, JSONL, có nút xoá)?
4. Có cần hỗ trợ kết nối bằng connection URI (`postgres://…`) và `~/.pgpass` ngay P1 không (đề xuất: URI có, pgpass không)?
5. Tên app ID/bundle: `io.github.techiesolo.databuntu`?
