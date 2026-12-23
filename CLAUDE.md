# wormwood — working rules

Rust + Bevy 0.20 + Avian 0.8 (3D physics). Built in staged handoffs; the
handoff documents live in `docs/handoffs/`. These standing rules apply to every
stage and take precedence over any tool default.

## Git

- Commit with the git identity already configured on this machine. Never set or
  override `user.name` / `user.email`, never use `--author`, never add
  `Co-Authored-By` or "Generated with" trailers. Nothing may attribute a commit
  to Claude.
- If `git config user.name` or `git config user.email` is empty, stop and ask.
- Messages: one short subject line only (`git commit -m "..."`), no body, no
  description, about 50 characters max.
- Commit at the commit points listed in each handoff. Do not push.

## License

- MIT. `LICENSE` in the repo root, copyright `2026 Hibiscus Software`.
- Every source file (`.rs`, shaders, build scripts, tools) starts with exactly:

```
/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */
```

## Source layout

- Organize by category. No flat `src/` full of files, no catch-all `utils.rs`.
- One Bevy plugin per category module, registered from `app/`.
- Same rule for `assets/` (shaders, textures, models each split by feature).
- Category modules: `app` (wiring, states, window), `core` (settings, quality
  tiers), `input` (action mapping), `physics`, `player`, `world`, `sky`,
  `weather` (the state of the air and its simulation), `audio` (engine,
  buses and everything that plays), `character` (bodies, skeleton,
  materials, morphs, worn garments; never depends on `player`), `render`
  (all camera render config),
  `ui` (menus and widgets, style in `docs/ui/WORMWOOD_UI_V3.md`), `debug`.

## Textures

- CC0 only, from Poly Haven or ambientCG. No other licenses, no textures of
  unknown origin, no AI-upscaled copies of non-CC0 sources.
- Highest resolution the source offers: 8K minimum where available, 16K if
  offered. Take the full PBR set (albedo, normal, roughness, AO, displacement).
- Ship them GPU-compressed with full mip chains (KTX2: BC7 for colour, BC5 for
  normals, or the closest format Bevy 0.20 supports). Keep the untouched
  source files under `assets/source/`. Quality tiers select resolution; Ultra
  uses the full size.
- Every texture is listed in `assets/textures/CREDITS.md`: asset name, source
  URL, license, resolution downloaded.
- Texture binaries go through Git LFS, never plain git (`.gitattributes`). If
  `git lfs` is not installed, stop and ask.
- Exception (Cody, stage 02): downloaded sources and generated textures are
  not committed at all; they stay local and are rebuilt with the two tools.
  See `docs/decisions/0006-textures-local.md`.
- Exception (Cody, after stage 02b): the procedural UI textures in
  `assets/ui/textures/` (made by `tools/ui/gen_ui_textures.py`, MIT) are
  committed through LFS; credits in `assets/ui/CREDITS.md`. See
  `docs/decisions/0007-ui-pack.md`.
- Exception (Cody, stage 08): for vegetation surfaces neither site has, other
  genuinely CC0 scans are allowed (first use: cgbookcase.com birch bark), and
  CC0 scans may be recoloured, re-outlined or remodelled by our own tools.
  Each such source is recorded in `docs/decisions/0017-vegetation.md`; sites
  with "CC0 with restrictions" terms do not qualify.
- `tools/fetch_textures` downloads the assets listed in
  `assets/textures/manifest.ron` by ID so the set is reproducible. Cody runs
  it; do not download assets unprompted.
- The only allowed exception is astronomical imagery (moon, star map), which
  neither site carries. Those use NASA public-domain data and are marked as
  such in `CREDITS.md`.

## Audio

- Use existing professional recordings. Do not synthesize a sound when a
  real recording or a convincing generated one exists. Three allowed
  sources, in this order:
  1. Sonniss GDC Game Audio Bundles. Read and follow each bundle's license:
     the raw sounds may not be redistributed on their own or used to train
     AI models, so Sonniss files, raw or processed, are never committed.
     They stay under gitignored paths and are listed in
     `assets/audio/manifest.ron` (bundle year, file name, use).
  2. Freesound filtered to CC0, or other clearly CC0 libraries. These may
     be committed through Git LFS.
  3. Cody's ElevenLabs takes (48 kHz WAV, by ID and take, under
     `assets/source/audio/elevenlabs/`). 16-bit is accepted for this source
     only. Prepare them with `tools/prep_audio` (see handoff 05, "Preparing
     ElevenLabs takes"), stitch loops with `tools/make_loop` (equal-power
     crossfades), and mark them AI-generated in `CREDITS.md`.
- Nothing else: no sounds ripped from games or films, no "free" sounds with
  unclear, attribution-required or non-commercial terms.
- Start each audio task with an inventory (search the bundles' file lists,
  shortlist, record the picks in `docs/decisions/`). Cody downloads the
  bundles and points `tools/fetch_audio` at them; do not download audio
  unprompted.
- Highest quality offered: 48 kHz / 24-bit WAV or FLAC minimum, 96 kHz
  where available. Untouched sources under `assets/source/audio/`.
- Loops seamless and 60 s or longer; one-shots at least 6 variations.
- Every sound is listed in `assets/audio/CREDITS.md` (name, author or
  library, source, license, format). `tools/fetch_audio` rebuilds the set
  from the manifest.
- Mix in real-world terms: distance attenuation, air absorption, no clicks,
  no audible loop points, no sudden level jumps. Playback gains per ID live
  in `assets/data/audio_levels.ron`, not in the files.
- ElevenLabs takes and the sounds built from them are not committed (about
  1 GB, rebuilt locally with the three tools, like the textures); see
  `docs/decisions/0013-audio-set.md`.

## MetaHuman assets

- The character body, head, skin, eyes and hair are MetaHuman characters:
  Epic content under the Unreal Engine EULA, not CC0. This replaces the
  MakeHuman / CC0 rule for those parts only; everything else keeps its rules.
- Cody reviewed Epic's terms on 2026-12-21 and approved use in this engine and
  committing the converted assets to this repository. Converted models and
  textures (`assets/models/character/`, `assets/textures/character/`) are
  committed through Git LFS. Raw Unreal exports stay local under
  `assets/source/metahuman/`.
- Characters are built by script, never by hand: presets in
  `tools/metahuman/presets/`, built and exported by `tools/metahuman/ue/`,
  converted by `tools/metahuman/blender/`, recorded in
  `tools/metahuman/manifest.ron`. Scripts, presets and manifests are always
  committed.
- Machine paths live in the gitignored `tools/metahuman/local.ron`. No user
  folder in any committed file.
- Cloud steps (texture download, auto-rigging) need the editor signed in to
  Cody's Epic account. If a cloud call fails for sign-in, stop and ask; never
  handle his credentials.
- Do not use MetaHuman content to train AI models.
- See `docs/decisions/0009c-metahuman.md`.

## Animation

- Animation clips are CC0 or made in-project on the project rig by default.
  Cody has accepted Epic-licensed MetaHuman content for characters, so an
  inventory may also list non-CC0 clip sources whose licence clearly allows
  use in a non-Unreal engine; those are used only after Cody approves each
  source. Sets with non-commercial terms, or content licensed for use in
  Unreal Engine only, are not allowed.
- Every clip is listed in `assets/animations/CREDITS.md`: name, source,
  licence, what was changed.
- Clips are retargeted and cleaned by a tool under `tools/`, from untouched
  sources in `assets/source/animations/`, so the set can be rebuilt.
- Clips are in-place (no root motion). The physics capsule moves the
  character; animation never does.
- The characters are MetaHumans (101 contract joints, see 0009d). One clip
  set serves the male and female bodies, which share a rig. Retargeting must
  account for their different proportions so that neither body shows sliding
  feet, clipping arms or broken poses.
- See `docs/decisions/0011-animation-sources.md`.

## Art direction

- The look of the project is fixed in `docs/art-direction.md`: photorealistic
  late-Soviet northern Ukraine (Polesia, about 51° N, mid-October), overcast-
  capable light, muted cool colour, permanent haze, subtle post-processing.
- Every stage follows it. Read it before any work on lighting, sky, weather,
  materials, ground cover or post-processing.

## Debug keys

- Function keys in use: F1 check HUD (a game key, rebindable; Shift+F1 is
  the free-fly camera), F2 physics debug, F3 overlay, F4 weather panel, F5
  character panel, F6 summon a storm cell, F7 strike lightning, F12
  screenshot. The next free one is F8.
- A new debug view takes the next free key, is bound in
  `src/input/actions.rs` and is recorded here and in `README.md`.
- The debug panels (F4, F5) share the arrow keys, Delete and Backspace;
  only one is open at a time (`input::OpenPanel`).
- The bare scroll wheel is reserved for the stage 13 orbit camera.

## Engineering

- Bevy's API changes every release. Before writing against any Bevy or Avian
  API, read the 0.20 source, examples or docs.rs for that exact version. Do not
  write from memory. The crate sources (including Bevy's `examples/` and
  `_release-content/migration-guides/`) are in `~/.cargo/registry/src/`.
- Pin exact versions in `Cargo.toml`. Commit `Cargo.lock`.
- `cargo fmt`, `cargo clippy --workspace -- -D warnings` and `cargo build` must
  pass before every commit.
- Record non-obvious choices as short notes in `docs/decisions/`.
