# Core contract review against MongoDB (P1 → P2)

- Date: 2026-12-03
- Status: decided
- Evidence: throwaway spike in [`spikes/mongo/`](../../spikes/mongo/) (not part of the workspace build),
  `cargo test` against MongoDB 4.4 — 1 passed

## Problem
Phase 2 adds MongoDB. Before P1 ships, check whether `databuntu-core` (`Driver`, `Session`, `Catalog`,
`QueryEvent`, `MetaNode`, `CompletionSnapshot`, `ConnectionConfig`) can host a document database without a
rewrite, while changing it is still cheap.

## What the spike did
`MongoSession` implements `Session` + `Catalog` with the official `mongodb` 3.x driver:
- `children([])` → databases, `children([db])` → collections
- `completion_snapshot` → field names sampled from the first 50 documents of each collection
- `execute` accepts a JSON command `{"find": "<collection>", "filter": {...}}`, streams the result as
  `Columns` (union of top-level keys) + `Rows` + `Done`, honouring `ExecuteOptions.max_rows`

Observed row for `{name: "alice", address: {city, zip}, tags: [..]}`:
`[{"$oid":"…"}, "alice", {"city":"Hà Nội","zip":"100000"}, ["a","b"]]` — nesting survives only as JSON text.

## Findings

| Area | Fits as is | Needs a change in P2 |
|---|---|---|
| `Driver` / `Session` / `Catalog` async traits, cancellation token, `ExecuteOptions` | yes | — |
| `QueryEvent` streaming (`Columns`/`Rows`/`Done`/`Error`) | for a flat grid view | add `QueryEvent::Documents { documents: Vec<String> }` (relaxed Extended JSON) so the UI can offer a tree/JSON view; columns vary per document |
| `Cell` values | text works | type hints for EJSON values (`ObjectId`, dates, decimals) so the grid can render them instead of `{"$oid": …}` |
| `MetaKind` | databases | add `Collection` and `Field`; `Table` was reused in the spike |
| `CompletionSnapshot` | yes, with sampled fields | mark sampled fields as inferred (`type_name: "any"` today) |
| `ConnectionConfig` | host/port/database/user/TLS | add `DriverKind::Mongo`; driver-specific options (`authSource`, `replicaSet`, `mongodb+srv` without a port) — store an options map or the raw URI |
| `Session::execute(&str)` | a JSON command fits | P2 accepts JSON commands (`find`, `aggregate`, `count`, …); a mongosh-like syntax is a later decision |
| `transaction_status` | returns `Idle` | fine for P2; Mongo transactions are session-scoped and opt-in |
| Table editor (`table_meta`, `RowChange`, `$n::text::type` casts) | — | PostgreSQL-specific by design; keep editing behind a per-driver trait, keyed by `_id` for Mongo |

## Decision
- Keep the core traits; no rewrite is needed.
- In Phase 2, extend rather than change: `DriverKind::Mongo`, `ConnectionConfig` options, `MetaKind::{Collection, Field}`,
  `QueryEvent::Documents`, EJSON-aware cell hints.
- Move table editing behind a driver trait when the second driver needs it, not before.

## Risks & mitigations
- MongoDB ≥ 5.0 needs AVX; the current dev machine has none, so P2 development and CI must use MongoDB 4.4 locally
  or run newer servers on CI only.
- `mongodb` driver 3.x supports servers ≥ 4.0; document that floor.

## Open questions
- Query input for Mongo: JSON commands only, or a mongosh-compatible subset?
- Should the console grid flatten nested fields (`address.city`) or show documents as a tree only?
