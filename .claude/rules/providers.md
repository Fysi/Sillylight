---
paths:
  - "api/crates/providers/**"
  - "api/crates/region-*/**"
---
- Parse against recorded bytes, never JSON written from memory. WeatherNext 3 is the exception: its fixtures are hand-made in the real shape.
- Convert to core unit types at the boundary. Raw floats don't leave the adapter.
- Upstream times are UTC until proven otherwise. Test one day on each side of both UK clock changes.
- A missing upstream value is `None`, not zero.
