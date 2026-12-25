---
paths:
  - "api/crates/engine/**"
  - "api/crates/patch/**"
---
- Cite the source of each formula or threshold in a comment: paper, Met Office page or standard. If it is our own judgement, say so.
- Test geometry against a scene with a known answer, such as a 10 m wall 10 m due south giving a 45 degree horizon.
- Bearings are degrees clockwise from true north. LiDAR grids use Ordnance Survey grid north, which differs from true north by up to about 4 degrees, so convert before comparing with the sun.
- Rain means 0.2 mm or more in a clock hour, in forecasts and in observations. Lighter "spits" may be mentioned but are never scored.
