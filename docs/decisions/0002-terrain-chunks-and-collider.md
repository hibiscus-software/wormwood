# 0002 — Terrain: chunked meshes over one heightfield collider

## Decision

- The terrain is a 513 x 513 sample heightmap (1 m spacing, 512 m square,
  centred on the origin), generated once at startup from fBm Perlin noise plus
  a very low-frequency swell.
- Rendering uses an 8 x 8 grid of 64 m chunks (`TerrainChunk`, children of a
  `Terrain` entity). Stage 03 attaches grass per chunk via `TerrainChunk`'s
  `coord` and `bounds`.
- Physics uses **one** static `Collider::heightfield` for the whole map, not
  one per chunk.

## Why

- Per-chunk colliders put internal edges at every chunk seam, where a sliding
  capsule can catch on a "ghost" contact and jitter. A single heightfield has
  no seams at all. parry's heightfield is a regular grid, so one large field
  costs no more to query than several small ones.
- Chunk edge vertices read the same global samples as their neighbours, and
  vertex normals come from central differences over the global grid, so the
  render seams are watertight and lit continuously.
- The mesh splits each cell along the same diagonal as parry's heightfield
  (from (x0, z1) to (x1, z0)), and `Heightmap::height_at` interpolates on that
  same split. The visual surface, the collision surface and the CPU height
  query therefore agree exactly. The unit test
  `collider_matches_heightmap` checks this with ray casts.

## Gotcha: heightfield orientation

`Collider::heightfield(heights, scale)` takes `heights[outer][inner]` with the
outer index along **X** and the inner index along **Z**, as Avian's doc says.
Reading parry alone suggests the opposite (its rows advance along Z), but
parry's `Array2` is column-major and Avian flattens row by row, so the two
transpositions cancel out. Indexing it the "parry way" gave an 11 m mismatch in
the test.
