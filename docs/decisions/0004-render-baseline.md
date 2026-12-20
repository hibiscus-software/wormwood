# 0004 — Render baseline

All camera render configuration lives in `src/render/`. Other modules spawn
a camera with the `MainCamera` marker, and an `On<Add<MainCamera>>` observer
attaches:

| Component | Setting | Why |
| --------- | ------- | --- |
| `Hdr` | on | Bloom, physical light units and stage 02's sky need an HDR target. |
| `Tonemapping` | `AgX` | Filmic curve with graceful highlight roll-off and desaturation, suited to bright skies and sun. `TonyMcMapface` is the Bevy default and a close alternative. |
| `Exposure` | `SUNLIGHT` (EV100 15) | Physical exposure, so stage 02 can use real sun and sky luminance. |
| `Bloom` | `NATURAL`, intensity 0.06 | Subtle: only very bright highlights bleed. |
| `TemporalAntiAliasing` | default | Required components pull in depth and motion-vector prepasses, jitter and mip bias. Grass in stage 03 needs temporal AA for stable thin geometry. |
| `Msaa` | `Off` | Required by TAA. |

Placeholder lighting (`render/lighting.rs`): one `DirectionalLight` at 100 000
lux (`DIRECT_SUNLIGHT`), 38° elevation, with shadows; a sky-tinted
`GlobalAmbientLight` and a flat `ClearColor`. Shadow cascade count, distance
and map size come from the `GraphicsQuality` budget and are re-applied when
the tier changes. Stage 02 replaces all of this with the sky and time-of-day
system.

_Stage 02: the placeholder light, ambient and clear colour were removed. The
sun, atmosphere and exposure in `src/sky/` replace them (see 0005)._
