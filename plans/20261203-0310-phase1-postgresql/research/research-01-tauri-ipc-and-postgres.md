# Research 01: Tauri IPC, Ubuntu build, PostgreSQL driver, secrets, introspection

Date: 2026-12-03. Versions are the latest stable releases in the crates.io sparse index (index.crates.io), checked today.

## Version pins (latest stable as of 2026-12-03)
| Crate | Version | Notes |
|---|---|---|
| tauri | 2.13.0 | 3.0.0-alpha.6 exists. Stay on 2.x. https://crates.io/crates/tauri |
| tokio-postgres | 0.7.18 | features `with-chrono-0_4`, `with-uuid-1`, `with-serde_json-1`, `array-impls` |
| postgres-types | 0.2.14 | |
| tokio-postgres-rustls | 0.14.0 | features `ring` / `aws-lc-rs` |
| postgres-native-tls | 0.5.3 | uses OpenSSL on Linux |
| deadpool-postgres | 0.15.0 | re-exports tokio-postgres 0.7.18 |
| keyring | 4.2.0 | now a thin wrapper. See section 4 |
| keyring-core | 1.1.0 | |
| zbus-secret-service-keyring-store | 1.0.1 | |
| dbus-secret-service-keyring-store | 1.1.0 | |
| linux-keyutils-keyring-store | 1.0.0 | |
| oo7 | 0.7.3 | |
| tauri-plugin-store | 2.5.1 | |
| tauri-plugin-window-state | 2.5.1 | |
| tauri-plugin-dialog | 2.9.0 | features `gtk3` / `xdg-portal` |
| tokio-util | 0.7.20 | provides `CancellationToken` |
| PostgreSQL | 19 is "current" | https://www.postgresql.org/docs/current/information-schema.html |

## 1. Sending large results from Rust to the frontend, and cancelling
- **JSON return from `#[tauri::command]`**: the return value is serialized to JSON. The docs warn this "can slow down your application if you try to return a large data". Use it for small metadata only, such as the schema tree or column info. https://v2.tauri.app/develop/calling-rust/
- **`tauri::ipc::Response`**: returns raw bytes that the frontend receives as an `ArrayBuffer`, with no JSON encoding. This is the best option for a single large payload, for example one page of rows in a compact binary or columnar format. https://v2.tauri.app/develop/calling-rust/
- **`tauri::ipc::Channel<T>`**: "the recommended mechanism for streaming data". Messages arrive in order, because the JS side buffers out-of-order messages. https://docs.rs/tauri/latest/tauri/ipc/struct.Channel.html
  - Send `InvokeResponseBody::Raw` or a `Response` through it to get an `ArrayBuffer`. `Channel<Vec<u8>>` serializes as a JSON array of numbers, so do not use it.
  - How delivery works (source of `ipc/channel.rs`): JSON payloads under 8192 bytes and raw payloads under 1024 bytes go through `webview.eval`. Larger ones are queued, and JS fetches them with `plugin:__TAURI_CHANNEL__|fetch`. https://docs.rs/crate/tauri/latest/source/src/ipc/channel.rs
  - So every message costs at least one eval plus possibly a fetch round trip. **Batch rows into chunks of about 500–2000 rows (roughly 64 KB–1 MB), not one row per message.**
- **Linux / WebKitGTK caveat**: the IPC uses a custom-protocol `fetch` and falls back to the much slower `postMessage` if the protocol fails. Watch the console for "IPC custom protocol failed". Large SQL payloads over IPC are a known pain point.
  - https://github.com/orgs/tauri-apps/discussions/11915
  - https://github.com/tauri-apps/tauri/discussions/5690
  - https://docs.rs/crate/tauri/2.9.2/source/scripts/ipc-protocol.js
- **Recommendation**:
  - Run the query in Rust and keep the full result in a Rust-side buffer (capped, e.g. 100k rows by default with "fetch more").
  - Stream batches over a `Channel` using a raw binary or compact JSON-array format: `[[v,...],...]` with string cells, not objects keyed by column.
  - The virtualized grid can request pages on demand through a command that returns `ipc::Response`.
  - Keep all commands `async` so they run off the main thread. https://v2.tauri.app/develop/calling-rust/
- **Cancelling**: Tauri has no built-in way to abort an `invoke`. The AbortController request is still open. https://github.com/tauri-apps/tauri/issues/8351
  - Pattern:
    1. `execute_query(tab_id, sql, channel)` stores `{tokio_util::sync::CancellationToken, tokio_postgres::CancelToken}` in `State<Mutex<HashMap<QueryId, ..>>>`.
    2. A separate `cancel_query(query_id)` command calls `pg_cancel.cancel_query(tls)` to stop the query on the server, then `token.cancel()` to stop the Rust stream loop via `tokio::select!`.
    3. Always remove the entry when the query finishes.
  - Example of the same pattern (separate cancel command with a oneshot token): https://instagit.com/nab138/iloader/iloader-pairing-generation-cancellation/
  - Pitfall: reloading the webview during an async command can re-invoke it. https://github.com/tauri-apps/tauri/issues/14154

## 2. Building and running Tauri on Ubuntu
- **Build dependencies** (official): `sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`. https://v2.tauri.app/start/prerequisites/
- **NVIDIA / Wayland workarounds**, in the order the docs recommend (earliest keeps acceleration). https://v2.tauri.app/develop/debug/linux-graphics/
  1. Kernel parameter `nvidia_drm.modeset=1` (drivers older than 545).
  2. `__NV_DISABLE_EXPLICIT_SYNC=1`: fixes the Wayland "Error 71" crash with no performance cost.
  3. `WEBKIT_DISABLE_DMABUF_RENDERER=1`: fixes blank windows and DMABUF errors, but loses the fast rendering path.
  4. `WEBKIT_DISABLE_COMPOSITING_MODE=1`: last resort for crashes on resize.
- **Setting them in code**: the docs show setting them in `main()` before the builder, with `unsafe std::env::set_var` (Rust 2024), but warn to apply them only to affected systems.
  - The `webkit2gtk-nvidia-quirk` crate applies them conditionally: DMABUF off on X11, explicit sync off on Wayland. https://docs.rs/crate/webkit2gtk-nvidia-quirk/latest/source/src/lib.rs
  - Upstream bug: https://bugs.webkit.org/show_bug.cgi?id=261874
  - **Recommendation**: detect NVIDIA (`/proc/driver/nvidia/version`) plus the session type, apply the matching variable only if the user has not set it, and offer a settings toggle.
- **.deb packaging**: depends on `libwebkit2gtk-4.1-0` and `libgtk-3-0`. Add extra dependencies in `bundle > linux > deb`. https://v2.tauri.app/distribute/debian/
- **AppImage packaging**: 70+ MB, built with linuxdeploy, cannot be cross-compiled for ARM. https://v2.tauri.app/distribute/appimage/
- **glibc**: build both on the oldest supported base, such as Ubuntu 22.04 in CI. Building on 26.04 locally produces binaries that need a newer glibc. 24.04 is our floor, so build on an `ubuntu-24.04` runner.
- **Plugins**:
  - `tauri-plugin-store` 2.5.1: non-secret settings and connection metadata.
  - `tauri-plugin-window-state` 2.5.1: window geometry.
  - `tauri-plugin-dialog` 2.9.0: file pickers for SSL certificates and import/export; consider the `xdg-portal` feature.
  - Each plugin needs capability permissions in `src-tauri/capabilities/*.json`.

## 3. PostgreSQL in Rust (tokio-postgres 0.7.18)
- **Streaming rows**: `Client::query_raw(&stmt, params) -> RowStream` and `query_typed_raw` (no prepare round trip) return a `Stream` of `Row`. `simple_query_raw(&str) -> SimpleQueryStream` streams text rows. https://docs.rs/tokio-postgres/latest/tokio_postgres/struct.Client.html
- **Column types**: `prepare()` returns a `Statement`, and its `.columns()` gives each column's `Type`, which has `oid()`, `name()`, `schema()` and `kind()`. `Type::from_oid` only covers built-in types; custom types arrive as `Type::new(..)` with `Kind::Enum`, `Kind::Domain` and so on. https://docs.rs/tokio-postgres/latest/tokio_postgres/types/struct.Type.html
- **Converting values to display strings**:
  - **Extended protocol** (`query_raw`): tokio-postgres asks for binary results, so you need a `FromSql` per type. Use built-in mappings plus chrono, uuid and serde_json; add `rust_decimal` or keep NUMERIC as raw. Add a catch-all `FromSql` that `accepts` every type and renders raw bytes, valid as UTF-8 for enums and text-like types, hex otherwise.
  - **Simple protocol** (`simple_query_raw`): every value is text produced by Postgres's own output functions, so display is exact, like psql, and multi-statement scripts work.
    - It emits `RowDescription(Arc<[SimpleColumn]>)`, `Row` and `CommandComplete(u64)`. https://docs.rs/tokio-postgres/latest/tokio_postgres/enum.SimpleQueryMessage.html
    - But `SimpleColumn` exposes only `name()`, with no type OID. https://docs.rs/tokio-postgres/latest/tokio_postgres/struct.SimpleColumn.html
  - **Recommendation (hybrid)**:
    - **SQL editor**: run user SQL with `simple_query_raw` (text values, scripts work). For single-statement queries, call `prepare()` first to get column types for alignment, editing and NULL handling; if `prepare` fails, fall back to text-only.
    - **Data grid** (`SELECT * FROM t LIMIT/OFFSET` or keyset paging plus UPDATE): prepared statements with typed params. Send edited values as text with explicit casts (`$1::text::<coltype>`) so arbitrary types round-trip.
- **Cancelling a query**: `client.cancel_token()` gives a `CancelToken` (Clone). `cancel_query(tls)` opens a new connection and sends a cancel request. It is racy and the server does not confirm. `cancel_query_raw(stream, tls)` takes a stream you already opened. https://docs.rs/tokio-postgres/latest/tokio_postgres/struct.CancelToken.html
- **TLS**: prefer `tokio-postgres-rustls` 0.14.0 with the `ring` feature: pure Rust, no OpenSSL runtime dependency for the AppImage. It needs a rustls `ClientConfig` with `rustls-native-certs` or `webpki-roots`, plus custom verifiers for sslmode `require` (no verification), `verify-ca` and `verify-full`.
  - `postgres-native-tls` 0.5.3 is the simpler alternative but links OpenSSL.
  - Reuse the same connector for `cancel_query`.
- **Pooling**: deadpool-postgres 0.15.0 is not needed for the core design. A desktop client wants session affinity: each editor tab keeps its own `Client` so `SET`, temp tables, transactions and cancel work against that session. https://docs.rs/deadpool-postgres/latest/deadpool_postgres/
  - **Recommendation**: per connection profile, one shared "metadata" `Client` for introspection and grid paging, plus one dedicated `Client` per SQL tab, opened lazily and closed with the tab.
  - Spawn each `Connection` future on tokio and surface its error as a "disconnected" event to the UI.
  - Add deadpool later only if the background metadata work needs concurrency.

## 4. Storing passwords on Linux
- **keyring 4.2.0 has been restructured**: the API now lives in `keyring-core` 1.1.0 and each store is a separate crate. The README advises apps to depend on `keyring-core` plus the stores they choose. https://github.com/open-source-cooperative/keyring-rs and https://docs.rs/keyring/latest/keyring/
  - keyring's default `v1` feature turns on `zbus-secret-service-keyring-store` on Linux (from the crate's feature table in the index). The `cli` feature also pulls in the dbus, keyutils and db stores; avoid it.
- **Linux stores**:
  - `zbus-secret-service-keyring-store` 1.0.1: pure-Rust D-Bus via zbus. Enable exactly one of `rt-tokio-crypto-rust`, `rt-tokio-crypto-openssl`, … **Pick `rt-tokio-crypto-rust`.**
  - `dbus-secret-service-keyring-store` 1.1.0: uses libdbus.
  - `linux-keyutils-keyring-store` 1.0.0: kernel keyring; not persistent across reboots, so only suitable as a session cache.
  - https://docs.rs/zbus-secret-service-keyring-store/latest/zbus_secret_service_keyring_store/
- **When no Secret Service is running, or it is locked**: operations fail with `keyring_core::Error::NoStorageAccess(_)` (locked or blocked) or `PlatformFailure(_)` (D-Bus or service missing). A missing secret is `NoEntry`. https://docs.rs/keyring-core/latest/keyring_core/error/enum.Error.html
  - Headless setups and WSL have known issues (WSL has no "default" collection; the workaround is `gnome-keyring-daemon --unlock`).
  - KWallet only handles UTF-8 secrets.
- **oo7 0.7.3** (linux-credentials): picks the portal file backend when sandboxed (Flatpak) and the D-Bus Secret Service on the host. `Keyring::new()` returns `Result`; the docs describe no fallback. https://docs.rs/oo7/latest/oo7/ and https://github.com/linux-credentials/oo7
  - Better if a Flatpak build is planned. For .deb/AppImage, keyring-core with the zbus store is the more common choice.
- **Recommendation**: `keyring-core` + `zbus-secret-service-keyring-store` (`rt-tokio-crypto-rust`). Keep secrets behind a `SecretStore` trait so oo7 can be added for Flatpak later. On `NoStorageAccess` / `PlatformFailure`, fall back to "ask for the password each time, keep it in memory for the session". Never store plaintext without the user explicitly opting in.

## 5. Schema introspection: pg_catalog vs information_schema
- `information_schema` is SQL-standard and portable, but "do[es] not … contain information about PostgreSQL-specific features": no materialized views, index details, partitions, sequences ownership, or function volatility. https://www.postgresql.org/docs/current/information-schema.html
- Its views are deep joins with per-row privilege filtering (`pg_has_role` / `has_*_privilege` calls), which makes them noticeably slower on databases with thousands of tables. `pg_catalog` queries run on indexed catalogs and return OIDs, which are stable keys for the tree. https://www.postgresql.org/docs/current/catalogs.html
- **Recommendation**: use `pg_catalog` only, loading lazily one tree level at a time.
  - **Schemas**: `pg_namespace`, excluding `pg_toast*`, `pg_temp*` and, optionally, `pg_catalog` / `information_schema`.
  - **Relations**: `pg_class` with `relkind IN ('r','p','v','m','f','S')`, filtered by `relnamespace`; skip partition children with `relispartition`.
  - **Columns**: `pg_attribute` (`attnum > 0 AND NOT attisdropped`) joined to `format_type(atttypid, atttypmod)`, with `pg_attrdef` for defaults.
  - **Indexes**: `pg_index` + `pg_get_indexdef`. **Constraints**: `pg_constraint` + `pg_get_constraintdef`.
  - **Functions**: `pg_proc` (`prokind` f/p/a/w) + `pg_get_function_identity_arguments`.
  - **Autocomplete cache**: load one bulk query per database (relation name, schema, column name, type) into memory, refreshed on demand or after DDL in the editor.
  - Use `has_table_privilege` only when a "hide inaccessible" option is on.
