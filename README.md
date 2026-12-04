# Databuntu

A fast, open-source database client built for Ubuntu Linux, inspired by IDE-style tools such as DataGrip.

> Status: **alpha** — Phase 1 (PostgreSQL) is feature-complete. Expect rough edges.

![Databuntu SQL console](docs/images/console.png)

- Backend: Rust + [Tauri 2](https://tauri.app)
- Frontend: React 19 + TypeScript + [shadcn/ui](https://ui.shadcn.com) (Radix) + Tailwind CSS 4
- Grid: Glide Data Grid · Editor: CodeMirror 6
- Roadmap: PostgreSQL → MongoDB → ClickHouse → MySQL (see [`docs/decisions/`](docs/decisions/) and [`plans/`](plans/))

## Features (PostgreSQL)

- Connections with SSL modes (`disable`, `prefer`, `require`, `verify-full`), URI paste, Test, passwords in the
  system keyring (GNOME Keyring / KWallet via Secret Service; kept in memory only when no keyring is available)
- Schema explorer: databases, schemas, tables, views, materialized views, functions, sequences, columns,
  indexes and keys, loaded lazily; filter, keyboard navigation, copy (qualified) names
- SQL console: multiple tabs restored on restart, PostgreSQL syntax highlighting, schema and alias-aware
  autocomplete, run statement / selection / script, streaming results, cancel, error position marker,
  transaction indicator, query history
- Table data editor: paging, sorting, WHERE filter, edit / insert / delete rows with SQL preview, all
  changes committed in one transaction with conflict detection; read-only for views and keyless tables
- Command palette, light / dark theme following the system, adjustable UI size (zoom, remembered across
  restarts; the zoom level in the status bar resets it)

### Keyboard shortcuts

| Action                                  | Keys                  |
| --------------------------------------- | --------------------- |
| Command palette                         | Ctrl+Shift+P          |
| New console for the selected connection | Ctrl+Shift+N          |
| Run statement under cursor / selection  | Ctrl+Enter            |
| Run whole script                        | Ctrl+Shift+Enter      |
| Cancel running query                    | Ctrl+.                |
| Open table data (explorer)              | F4                    |
| Edit cell (table editor)                | Enter or double-click |
| Zoom in / out                           | Ctrl+= / Ctrl+-       |
| Reset zoom                              | Ctrl+0                |

### Known limits in Phase 1

- A result set shows at most 100 000 rows per statement; the table editor loads up to 100 000 rows.
- Autocomplete understands aliases in simple `FROM`/`JOIN` lists, not CTEs or subqueries.
- No SSH tunnel, import/export, ER diagrams or plugins yet.

## Install

Download the `.deb` or `.AppImage` from the [releases page](https://github.com/techiesolo/databuntu/releases)
and verify it against `SHA256SUMS`.

```bash
sudo apt install ./Databuntu_*_amd64.deb
# or
chmod +x Databuntu_*_amd64.AppImage && ./Databuntu_*_amd64.AppImage
```

Configuration lives in `~/.config/databuntu/`, history and console drafts in `~/.local/share/databuntu/`.

## Build from source (Ubuntu 24.04 / 26.04)

### 1. System packages

```bash
sudo apt install -y build-essential pkg-config file wget curl \
  libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  libsecret-1-dev podman podman-compose
```

Docker with the compose plugin works instead of Podman.

For end-to-end tests you also need `xvfb` and the WebKit WebDriver
(`webkitgtk-webdriver` on 26.04, `webkit2gtk-driver` on 24.04), plus `cargo install tauri-driver --locked`.

### 2. Toolchains

- Rust stable (via [rustup](https://rustup.rs)); `rust-toolchain.toml` pins the channel and components.
- Node.js ≥ 26 and pnpm 12 (`npm install -g pnpm`).

### 3. Run and package

```bash
pnpm install
pnpm tauri dev          # development
pnpm tauri build        # .deb and .AppImage under target/release/bundle/
```

## Development database

PostgreSQL 16 and 17 with a seeded fixture (`dev/seed/`) run in containers:

```bash
dev/db.sh up            # start pg16 (:54316), pg17 (:54317) and TLS-only pg17-tls (:54318), wait until healthy
dev/db.sh psql pg17     # open psql
dev/db.sh down          # stop and delete volumes
```

Credentials: user `databuntu`, password `databuntu`, database `databuntu` (local development only).
Set `DATABUNTU_CONTAINER_ENGINE=docker` to force Docker when both engines are installed.

## Checks

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
pnpm lint && pnpm format:check && pnpm typecheck && pnpm test
```

Integration tests need the development databases; they fail (not skip) when the `DATABUNTU_TEST_*_URL`
variables are missing:

```bash
dev/db.sh up
source dev/test-env.sh
cargo test -p databuntu-postgres -p databuntu --features databuntu-postgres/integration,databuntu/integration
```

End-to-end smoke test (runs under Xvfb when there is no display):

```bash
pnpm tauri build --debug --no-bundle
pnpm e2e
```

TypeScript types for IPC are generated from Rust with `pnpm bindings`; CI fails when they are out of date.

## Troubleshooting

On NVIDIA GPUs Databuntu sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` (and `__NV_DISABLE_EXPLICIT_SYNC=1` on
Wayland) at startup unless you set them yourself; set `DATABUNTU_NO_GPU_WORKAROUND=1` to disable this.
If the window is still blank, try `WEBKIT_DISABLE_COMPOSITING_MODE=1`.

When no Secret Service is running (minimal sessions, SSH), the status bar shows "Keyring unavailable" and
saved passwords last only until Databuntu exits.

## License

[Apache-2.0](LICENSE)
