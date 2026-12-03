# Databuntu — GUI database client cho Ubuntu: stack & lộ trình phase

- Date: 2026-12-03
- Status: decided

## Problem
- Build database client GUI mã nguồn mở, tập trung Ubuntu Linux, trải nghiệm lấy cảm hứng từ DataGrip.
- Hỗ trợ PostgreSQL → MongoDB → ClickHouse → MySQL, chia phase.
- Ràng buộc: 1 người full-time, ngôn ngữ chính Rust, open source.
- Scope Phase 1 (PostgreSQL): schema tree + data grid (xem/sửa), SQL editor thông minh (highlight, autocomplete theo schema, chạy query, nhiều tab).
- Bối cảnh thị trường: đã có nhiều client Rust + Tauri mã nguồn mở (Tabularis, DBX, DataZen, QoreDB, VeloxDB, Tusker…) → khác biệt hoá là vấn đề sống còn, không phải tính năng.

## Options considered
### Option A — Tauri 2 + web UI (CHỌN)
- Pros: ship nhanh nhất (~2–3 tháng cho P1); ecosystem editor/grid trưởng thành nhất (CodeMirror 6, canvas grid, dock layout); dễ có contributor.
- Cons: lẫn vào đám đông Tauri DB client; WebKitGTK trên Linux yếu hơn Chromium (render, hiệu năng, bug driver GPU/Wayland).
- Risk: không có lý do để user chuyển sang nếu không khác biệt rõ.

### Option B — GTK4 + libadwaita (gtk4-rs/relm4, GtkSourceView 5, libpanel)
- Pros: native Ubuntu thật sự, nhẹ RAM, khác biệt rõ.
- Cons: tự build nhiều cho editable grid; ColumnView có báo cáo đơ UI khi nạp dữ liệu lớn; giao diện Adwaita ít giống IDE/DataGrip; ~4–5 tháng P1.

### Option C — GPUI + gpui-component
- Pros: UI kiểu IDE dày đặc, GPU, rất nhanh với kết quả lớn; có sẵn dock/table/editor.
- Cons: pre-1.0, API churn, tài liệu mỏng, accessibility yếu; ~4–6 tháng P1.

## Decision
- **Option A — Tauri 2 (Rust backend) + web frontend.** User chọn tốc độ ship và ecosystem, chấp nhận rủi ro khác biệt hoá.
- Thứ tự phase giữ nguyên: **PostgreSQL → MongoDB → ClickHouse → MySQL** (Mongo sớm để kiểm chứng abstraction document).
- SSH tunnel đẩy sang **Phase 1.5**; P1 chỉ kết nối trực tiếp + SSL/TLS.
- Khác biệt hoá phải đến từ: chất lượng autocomplete/introspection ngang DataGrip, keyboard-first, tích hợp Ubuntu (libsecret, .deb/Snap, theme theo hệ thống), hiệu năng grid với kết quả lớn.

## Implementation considerations
- **Kiến trúc crate (Cargo workspace):**
  - `core`: trait driver, connection manager, query execution + stream/paging kết quả, metadata introspection. Không phụ thuộc Tauri.
  - `driver-postgres` (P1, `tokio-postgres`), sau này `driver-mongodb`, `driver-clickhouse`, `driver-mysql`.
  - `app` (Tauri): command/IPC mỏng gọi vào `core`.
- **Abstraction thiết kế cho Mongo từ đầu, chỉ implement PG:** `ResultSet` = `Tabular | Documents`; metadata tree dạng node generic (kind + children), không hardcode table/column.
- **Kết quả lớn:** stream theo trang qua IPC (không đẩy cả result set một lần); grid ảo hoá/canvas; hỗ trợ cancel query (`pg_cancel_backend` / cancel token).
- **Frontend (đã chốt):** TypeScript + React + **shadcn/ui** (Tailwind CSS + Radix primitives) cho toàn bộ UI chrome: dialog, form connection, menu, context menu, tabs, command palette (`cmdk`), toast, resizable panel.
  - shadcn/ui **không** có data grid, dock layout hay code editor → vẫn cần: glide-data-grid (grid canvas ảo hoá), CodeMirror 6 (SQL editor), dockview hoặc `react-resizable-panels` (layout).
  - Mặc định shadcn khá thoáng → cần chỉnh token mật độ (spacing, font-size, row height) cho giao diện IDE dày đặc kiểu DataGrip; dark mode qua CSS variables, theme grid/editor đồng bộ với token shadcn.
  - Component shadcn được copy vào repo (`components/ui`) → tự chủ chỉnh sửa, không phụ thuộc version thư viện.
- **Autocomplete SQL:** đánh giá `postgres-language-server` (Supabase, Rust) trước khi tự viết trên `sqlparser-rs`; cache catalog schema phía backend.
- **Secrets:** mật khẩu lưu qua libsecret (`keyring`/`oo7`), cấu hình connection ở `~/.config/databuntu/`.
- **Target & đóng gói:** Ubuntu 24.04 LTS+; phát hành `.deb` + Snap (AppImage tuỳ chọn).
- **Cắt khỏi P1 (YAGNI):** ER diagram, plugin system, schema diff, explain plan trực quan, đa nền tảng, SSH tunnel.
- **Lộ trình:**
  - P1: PostgreSQL — connection manager, schema tree, data grid xem/sửa, SQL editor + autocomplete, multi-tab, lịch sử query.
  - P1.5: SSH tunnel, import/export CSV/JSON.
  - P2: MongoDB — document viewer (tree/JSON), query editor JSON/shell-like, collection browser.
  - P3: ClickHouse (driver + dialect autocomplete, tối ưu kết quả lớn).
  - P4: MySQL (tái dùng gần như toàn bộ UI SQL).

## Risks & mitigations
- **Không khác biệt so với các Tauri client khác** → định nghĩa rõ 2–3 “killer feature” trước khi code (vd autocomplete chính xác theo ngữ cảnh, grid mượt với 1M dòng, khởi động < 1s); README so sánh trung thực.
- **Bug WebKitGTK (render trắng, lag trên NVIDIA/Wayland)** → test sớm trên Ubuntu 24.04 X11 + Wayland, NVIDIA + Intel; ghi nhận workaround (vd `WEBKIT_DISABLE_DMABUF_RENDERER`).
- **IPC chậm với result set lớn** → paging/stream nhị phân hoặc binary channel của Tauri 2; đo benchmark từ tuần đầu.
- **Autocomplete tốn thời gian hơn dự kiến** → time-box; bản đầu chỉ cần gợi ý table/column/keyword theo ngữ cảnh FROM/SELECT/WHERE.
- **Abstraction PG-centric gây viết lại khi thêm Mongo** → review trait `core` với một spike Mongo nhỏ (chỉ list collections + find) trước khi đóng P1.
- **Burnout solo** → phase nhỏ, release sớm (P1 alpha) để có feedback.

## Success metrics
- P1: kết nối PG, duyệt schema, chạy query, sửa dữ liệu ổn định trên Ubuntu 24.04.
- Hiệu năng: khởi động < 1.5s; RAM idle < 150MB; cuộn mượt kết quả 100k+ dòng; hiển thị trang đầu kết quả 1M dòng < 1s.
- Autocomplete gợi ý đúng table/column trong ≥ 90% tình huống SELECT/JOIN/WHERE thường gặp.
- Adoption: release alpha P1 trên GitHub, có ≥ 1 kênh phân phối (.deb/Snap).

## Open questions
- Layout: dockview (dock kéo thả kiểu IDE) hay `react-resizable-panels` của shadcn (đơn giản hơn) cho P1?
- `postgres-language-server` có nhúng được làm thư viện cho autocomplete không?
- License: Apache-2.0 hay MIT hay GPL-3.0?
- Killer feature cụ thể nào để khác biệt hoá?
- Định dạng lưu connection config & có hỗ trợ import từ DBeaver/DataGrip không?
