# Research 02: Frontend shell, data grid, SQL editor, autocomplete, testing

Checked 2026-12-03 against the npm registry, crates.io, GitHub API and official docs. Versions are the `latest` dist-tags on that date.

## Version snapshot (npm `latest`)
- react 19.3.1 · vite 8.4.1 · @vitejs/plugin-react 6.3.1 · tailwindcss / @tailwindcss/vite 4.3.5 · shadcn (CLI) 4.23.1
- react-resizable-panels 4.27.0 · cmdk 1.1.1 · sonner 2.0.8 · @tanstack/react-query 5.108.4
- @glideapps/glide-data-grid 6.0.3 (2024-02-03; beta tag 6.0.4-alpha24, 2025-10-08) · @tanstack/react-table 9.3.1 · @tanstack/react-virtual 3.14.31 · ag-grid-community/ag-grid-react 36.3.0
- codemirror 6.0.2 · @codemirror/lang-sql 6.10.0 · @codemirror/autocomplete 6.20.4 · @uiw/react-codemirror 4.25.14 · monaco-editor 0.58.0 · @monaco-editor/react 4.7.0
- vitest / @vitest/browser 5.1.2 · @testing-library/react 16.3.3 · @testing-library/jest-dom 8.0.0 · @testing-library/user-event 14.6.14 · jsdom 31.0.1 · happy-dom 21.0.4
- @tauri-apps/cli + api 2.13.0 · @wdio/cli 10.2.0 · @wdio/tauri-service 1.5.1 · crate tauri-driver 2.2.0 (3.0.0-alpha.1 is a prerelease)
- Source: https://registry.npmjs.org/<pkg> and https://crates.io/api/v1/crates/<crate>

## 1. shadcn/ui with Vite + Tailwind v4 + React 19
- Official Vite guide (https://ui.shadcn.com/docs/installation/vite):
  1. `pnpm create vite@latest` (React + TypeScript template)
  2. `pnpm add tailwindcss @tailwindcss/vite`, then replace `src/index.css` with `@import "tailwindcss";` (Tailwind v4 has no tailwind.config.js and no PostCSS step)
  3. Add `"baseUrl": "."` and `"paths": {"@/*": ["./src/*"]}` to both `tsconfig.json` and `tsconfig.app.json`
  4. `pnpm add -D @types/node`. In `vite.config.ts`: `plugins: [react(), tailwindcss()]` and `resolve.alias['@'] = path.resolve(__dirname, './src')`
  5. `pnpm dlx shadcn@latest init`, then `pnpm dlx shadcn@latest add <component>`
- Tailwind v4 and React 19 are supported (changelog: Tailwind v4 in Feb 2025, React 19 in Oct 2024): https://ui.shadcn.com/docs/tailwind-v4, https://ui.shadcn.com/docs/react-19, https://ui.shadcn.com/docs/changelog
- **Change since 2025:** Base UI has been the default primitive library since July 2026. Radix is not deprecated: use `shadcn init -b radix` to keep it. React Aria variants also exist. https://ui.shadcn.com/docs/changelog/2026-07-base-ui-default
  - Pick one library at init and pin it in CI with `-b`. Radix has the most third-party examples (context-menu, menubar). Base UI is now the default path.
- Dark mode without next-themes: copy the docs' own `ThemeProvider` (`components/theme-provider.tsx`).
  - It holds `"dark" | "light" | "system"`, stored in localStorage under the key `vite-ui-theme`.
  - It toggles the `dark` or `light` class on `<html>`, and `"system"` follows `prefers-color-scheme`.
  - Source: https://ui.shadcn.com/docs/dark-mode/vite
  - For a desktop app, default to `system`. WebKitGTK reports the GTK dark preference through `prefers-color-scheme`.
- Components for the IDE shell (all in the official list, https://ui.shadcn.com/docs/components):
  - Resizable wraps react-resizable-panels v4. The wrappers use `orientation` rather than `direction`, and the v4 primitives are renamed `Group` and `Separator`. https://ui.shadcn.com/docs/components/resizable
  - Also available: Tabs, Context Menu, Menubar, Command (cmdk), Dialog / Alert Dialog, Dropdown Menu, Tooltip, Scroll Area, Collapsible, Kbd, Sidebar, Table / Data Table.
  - Toasts: Sonner is still available (https://ui.shadcn.com/docs/components/sonner). A new Base UI-based **Toast** component was added in July 2026 (https://ui.shadcn.com/docs/components/toast).
  - **No official tree view in the core set.** A "File Tree" exists only under AI Elements. Options:
    - (a) Build the explorer from Collapsible + Sidebar menu items, plus Context Menu.
    - (b) Better for large schemas: a virtualized tree (flatten the visible nodes and render them with @tanstack/react-virtual) using shadcn styling. Postgres catalogs can have thousands of tables, so (b) is the safer choice for Phase 1.
  - Use Sidebar only for the left activity rail. Its layout logic is app-page oriented. Use Resizable for the main splits.
- Density tips:
  - `shadcn create` styles (https://ui.shadcn.com/docs/changelog/2025-12-shadcn-create): **Mira** = "compact, made for dense interfaces", and **Nova** = reduced padding. Rhea was later added as a compact Luma (https://ui.shadcn.com/docs/changelog/2026-05-rhea). Overview: https://www.shadcnblocks.com/blog/shadcn-component-styles-vega-nova-maia-lyra-mira
  - Start from Mira, then set `html { font-size: 13px }`. Tailwind v4 spacing derives from `--spacing` (default 0.25rem), so all spacing scales with it. Alternatively override `--spacing` in `@theme`.
  - Set `--radius` to about 0.25rem. Use `text-xs` for trees and tabs, and `h-7` / `h-6` buttons (the `size="sm"` / `icon-sm` variants).
  - Use a monospace font (JetBrains Mono or Ubuntu Mono) for the grid and editor. Turn off hover animations.

## 2. Data grid
- **Glide Data Grid** (https://github.com/glideapps/glide-data-grid, MIT):
  - Canvas-rendered and built for "millions of rows". The grid calls `getCellContent([col,row])` only for visible cells, so it pairs naturally with a paged row cache (fetch row windows from Rust on `onVisibleRegionChanged`).
  - Has built-in editing (overlay editors, `onCellEdited`), multi-selection, copy/paste, frozen columns, and resizable or movable columns.
  - Maintenance is the risk. The last stable release is 6.0.3 (Feb 2024), and its peer range is React ≤18.
  - React 19 is declared only in **6.0.4-alpha24** (npm `beta` tag) and alpha25 on GitHub (Jan 2026). The last commit on main was 2026-01-21.
  - React 19 issues are still open: #1189 (incompatibility, https://github.com/glideapps/glide-data-grid/issues/1189) and #1202 (the first type-to-edit drops keystrokes, https://github.com/glideapps/glide-data-grid/issues/1202). Fix PR #1203 is open.
  - Package size is about 3.7 MB unpacked.
- **TanStack Table v9 + TanStack Virtual v3** (MIT, actively released in Oct–Nov 2026):
  - Headless, so every DOM cell, the editor, keyboard navigation, range selection and clipboard must be built by us.
  - 1M rows works with virtualized rows and columns, but the DOM costs more than canvas when scrolling fast with many columns.
  - Gives the most control and the most work.
- **AG Grid Community 36.3.0** (MIT, about 22 MB unpacked, heavy):
  - The Infinite Row Model is in Community ("Enterprise is not required for infinite scrolling", https://www.ag-grid.com/react-data-grid/infinite-scrolling/).
  - **Cell range selection and enhanced copy/paste are Enterprise-only** (https://www.ag-grid.com/react-data-grid/community-vs-enterprise/). Those are must-haves for a DataGrip-like result grid.
- **Recommendation: Glide Data Grid, pinned to `6.0.4-alpha24`** (React 19 peer), behind a thin `ResultGrid` adapter. The adapter takes `getRow(i)`, `rowCount`, `columns` and an `onEdit` callback.
  - Mitigate #1202 by preloading editors (or apply the PR #1203 patch via `patch-package`).
  - Keep TanStack Table + Virtual as the documented fallback if Glide stalls.
  - Backend contract: the Rust side holds a cursor or a server-side page cache and serves `fetch_rows(query_id, offset, limit)` in pages of about 500–2,000 rows. The frontend keeps an LRU of pages.

## 3. SQL editor
- **CodeMirror 6 + @codemirror/lang-sql 6.10.0** (https://github.com/codemirror/lang-sql):
  - `sql({ dialect: PostgreSQL, schema, defaultSchema: 'public', defaultTable?, upperCaseKeywords })`
  - The `schema` option accepts nested objects (`{public: {users: ['id','email']}}`), column arrays of strings or `Completion` objects (with type and detail info), or `{self, children}` nodes.
  - Since 6.7.x it does simple alias resolution: `getAliases` scans `FROM` / `JOIN t alias` in the current statement (https://github.com/codemirror/lang-sql/blob/main/src/complete.ts).
  - Wrapper: `@uiw/react-codemirror` 4.25.14 (peer react ≥17, released 2026-12-01, https://github.com/uiwjs/react-codemirror). Themes come from `@uiw/codemirror-theme-*`.
  - Rebuilding the `sql()` extension when the schema changes is cheap. Use a `Compartment` to reconfigure it.
- **Monaco 0.58.0**:
  - About 80 MB unpacked, and it needs web workers plus Vite worker configuration. It has no built-in Postgres schema completion (you write the completion providers).
  - WebKitGTK concerns: worker creation issues in Tauri (https://github.com/tauri-apps/tauri/discussions/9595). Linux IME preedit is disabled by wry (https://github.com/tauri-apps/wry/pull/1724). There are also general WebKitGTK rendering quirks (https://v2.tauri.app/develop/debug/linux-graphics/).
  - CodeMirror uses native contenteditable and is lighter on WebKit.
- **Recommendation: CodeMirror 6 via @uiw/react-codemirror.** Add-ons: `@codemirror/lint` for diagnostics from the backend parse, `sql-formatter` 15.10.0 for formatting, and run-statement-at-cursor using the Lezer syntax tree, or splitting by `;` in Rust with pg_query.

## 4. Deeper autocomplete
- **postgres-language-server** (https://github.com/supabase-community/postgres-language-server):
  - MIT license, about 5.3k stars, very active (pushed 2026-12-02). Latest release is 0.28.2 (2026-10-14), still pre-1.0.
  - Its crates were renamed `pgt_*` to `pgls_*` (`pgls_completions`, `pgls_catalog`, `pgls_query`, `pgls_treesitter`, `pgls_wasm`, ...).
  - They are workspace-internal at version `0.0.0` and **not published on crates.io** (`pgt_completions` and `pgls_completions` both return "does not exist").
  - Embedding means a git dependency on an unstable internal API, with tree-sitter and libpg_query (C build, clang) in the build. That is feasible but brittle.
  - It is supported as an LSP, CLI or WASM module (README). For a Phase-2 upgrade, run the binary as a Tauri sidecar over LSP stdio and bridge it with a CodeMirror LSP client. Note that the server connects to the database itself.
- Context-detection crates for the Rust backend:
  - `pg_query` 18.1.0 (2026-10-27, real Postgres parser via libpg_query; use it for statement splitting, validation and fingerprints): https://crates.io/crates/pg_query
  - `sqlparser` 0.64.0 (2026-11-09, pure Rust, has a PostgreSQL dialect, tolerant enough for partial SQL): https://crates.io/crates/sqlparser
- **Phase-1 recommendation:** use lang-sql schema completion, fed by a backend catalog command.
  - The command reads `pg_catalog` / `information_schema` for schemas, tables, views, columns (with type), functions and keywords. It returns `Completion` objects with type and detail, and is cached per connection with a "refresh schema" action.
  - Known limitations to document:
    - Aliases resolve only in simple `FROM`/`JOIN` lists of the current statement. CTE names and columns, subquery aliases, `USING` and `LATERAL` are not resolved.
    - Without a qualifier, columns are not scoped to the tables in `FROM` (only `defaultTable`).
    - There is no function-signature or argument help, no type-aware or join-condition suggestions, and no search_path awareness beyond `defaultSchema`.
  - Optional cheap improvement: a custom `CompletionSource` that calls `pg_query` or `sqlparser` in Rust to extract the referenced tables. It is not needed for Phase 1.

## 5. Testing
- Unit and component tests: Vitest 5 + jsdom (or happy-dom) + Testing Library.
  - Install: `pnpm add -D vitest jsdom @testing-library/react @testing-library/jest-dom @testing-library/user-event`
  - Configure `test: { environment: 'jsdom', setupFiles: './src/test/setup.ts' }` in vite.config, and import `@testing-library/jest-dom/vitest` in the setup file.
  - Run with `pnpm vitest run`.
  - Canvas grids (Glide) and CodeMirror layout cannot be tested well in jsdom. Test the adapters and the data layer, or use Vitest Browser Mode (`@vitest/browser` 5.1.2).
- Mock Tauri IPC with `mockIPC`, `mockWindows` and `clearMocks` from `@tauri-apps/api/mocks`. Call `clearMocks()` in `afterEach`. jsdom needs a `crypto.getRandomValues` polyfill. https://v2.tauri.app/develop/tests/mocking/
- E2E on Linux (https://v2.tauri.app/develop/tests/webdriver/):
  - The docs now lead with **@wdio/tauri-service**. Scaffold with `npm create wdio@latest ./`, choose Desktop Testing, then Tauri. Its embedded provider uses the `tauri-plugin-wdio-webdriver` plugin and works on all OSes.
  - The classic path is still documented (https://v2.tauri.app/develop/tests/webdriver/manual-setup/):
    1. `cargo install tauri-driver --locked` (2.2.0)
    2. Install the native `WebKitWebDriver` and check it with `which WebKitWebDriver`
    3. Point WebdriverIO at tauri-driver (port 4444) with capability `'tauri:options': { application: './src-tauri/target/debug/databuntu' }`
  - **Ubuntu package names:** 24.04 uses `webkit2gtk-driver`. On 26.04 the binary is in **`webkitgtk-webdriver`** (2.52.6, which replaces `webkit2gtk-driver` << 2.45.5). Run `sudo apt install webkitgtk-webdriver`. Sources: https://packages.ubuntu.com/search?keywords=webkit2gtk-driver and local `apt-cache show`.
  - In headless CI on Ubuntu, wrap the run in `xvfb-run`.
- Suggested scripts: `"test": "vitest run"`, `"test:e2e": "pnpm tauri build --debug && wdio run wdio.conf.ts"`, and `cargo test` for the backend.
