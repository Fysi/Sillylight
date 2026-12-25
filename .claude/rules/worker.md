---
paths:
  - "api/worker/**"
  - "api/crates/api/**"
---
- Handlers live in `crates/api`. `worker/` only connects bindings to its traits.
- D1 migrations are append-only once on main.
- A queue message can arrive twice. Consumers must give the same result the second time.
- Workers' own logs record URLs, so coordinates never go in a path, and query-string redaction stays on.
