# 0006 — Textures stay local

**Decision (Cody, stage 02):** texture sources and generated textures are not
committed, neither to plain git nor to Git LFS. They stay on the developer's
machine and are rebuilt from the repo:

```text
cargo run -p fetch_textures --release      # sources -> assets/source/
cargo run -p compress_textures --release   # KTX2 tiers + calibration -> assets/textures/
```

This overrides the "texture binaries go through Git LFS" rule for these
files. What keeps the set reproducible is in git: `assets/textures/manifest.ron`
(what to download, by ID or exact NASA URL), `assets/textures/compress.ron`
(how to process it), `assets/textures/CREDITS.md`, and both tools. The
`.gitattributes` LFS rules stay in place for any binary that does get
committed later.

Ignored: `assets/source/`, `assets/textures/**/*.ktx2`,
`assets/textures/**/*.calibration.ron`.

Why: the stage-02 sky set alone is about 7.7 GB of sources plus 0.6 GB of
tiers, all regenerable in minutes, and committing it would make every clone
pay for it.

The game runs without them: every sky texture has a procedural fallback and
logs a warning naming the missing file.
