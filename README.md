# Databuntu

A fast, open-source database client built for Ubuntu Linux, inspired by IDE-style tools such as DataGrip.

> Status: early development (Phase 1 — PostgreSQL). Not usable yet.

- Backend: Rust + [Tauri 2](https://tauri.app)
- Frontend: React 19 + TypeScript + [shadcn/ui](https://ui.shadcn.com) (Radix) + Tailwind CSS 4
- Grid: Glide Data Grid · Editor: CodeMirror 6
- Roadmap: PostgreSQL → MongoDB → ClickHouse → MySQL (see [`docs/decisions/`](docs/decisions/) and [`plans/`](plans/))

## Build from source (Ubuntu 24.04 / 26.04)

### 1. System packages

```bash
sudo apt install -y build-essential pkg-config file wget curl \
  libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  libsecret-1-dev podman podman-compose
```

Docker with the compose plugin works instead of Podman.

For end-to-end tests you also need `xvfb` and the WebKit WebDriver
(`webkitgtk-webdriver` on 26.04, `webkit2gtk-driver` on 24.04).

### 2. Toolchains

- Rust stable (via [rustup](https://rustup.rs)); `rust-toolchain.toml` pins the channel and components.
- Node.js ≥ 26 and pnpm 12 (`npm install -g pnpm`).

### 3. Run

```bash
pnpm install
pnpm tauri dev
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

Driver integration tests need the development databases:

```bash
dev/db.sh up
source dev/test-env.sh
cargo test -p databuntu-postgres --features integration
```

They fail (not skip) when the `DATABUNTU_TEST_*_URL` variables are missing.

## Troubleshooting

WebKitGTK may render a blank window on some NVIDIA / Wayland setups. Try, in order:

```bash
__NV_DISABLE_EXPLICIT_SYNC=1 pnpm tauri dev
WEBKIT_DISABLE_DMABUF_RENDERER=1 pnpm tauri dev
WEBKIT_DISABLE_COMPOSITING_MODE=1 pnpm tauri dev
```

## License

[Apache-2.0](LICENSE)
