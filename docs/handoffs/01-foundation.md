# Handoff 01 — Foundation

Stage 1 of 4. New project. Stack: Rust, Bevy 0.20, Avian (3D physics).
Goal of this stage: a walkable, physically simulated empty world with a clean
render baseline that stages 02 (sky/time), 03 (grass) and 04 (clouds) build on.

The project name is the name of the current directory. Use it as the crate name.

## Standing rules (apply to every stage; write them into `CLAUDE.md` in this stage)

**Git**
- Commit with the git identity already configured on this machine. Never set or
  override `user.name` / `user.email`, never use `--author`, never add
  `Co-Authored-By` or "Generated with" trailers. Nothing may attribute a commit
  to Claude.
- If `git config user.name` or `git config user.email` is empty, stop and ask.
- Messages: one short subject line only (`git commit -m "..."`), no body, no
  description, about 50 characters max.
- Commit at the commit points listed in each handoff. Do not push.

**License**
- MIT. `LICENSE` in the repo root, copyright `2026 Hibiscus Software`.
- Every source file (`.rs`, shaders, build scripts, tools) starts with exactly:

```
/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */
```

**Source layout**
- Organize by category. No flat `src/` full of files, no catch-all `utils.rs`.
- One Bevy plugin per category module, registered from `app/`.
- Same rule for `assets/` (shaders, textures, models each split by feature).

**Textures**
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
- Texture binaries go through Git LFS, never plain git. If `git lfs` is not
  installed, stop and ask.
- Provide `tools/fetch_textures` that downloads the listed assets by ID so the
  set is reproducible. Cody runs it; do not download assets unprompted.
- The only allowed exception is astronomical imagery (moon, star map), which
  neither site carries. Those use NASA public-domain data and are marked as
  such in `CREDITS.md`.

**Engineering**
- Bevy's API changes every release. Before writing against any Bevy or Avian
  API, read the 0.20 source, examples or docs.rs for that exact version. Do not
  write from memory.
- Pin exact versions in `Cargo.toml`. Commit `Cargo.lock`.
- `cargo fmt`, `cargo clippy -- -D warnings` and `cargo build` must pass before
  every commit.
- Record non-obvious choices as short notes in `docs/decisions/`.

## Preflight (non-blocking unless stated)

1. `rustc --version`, `cargo --version`. Update the toolchain if Bevy 0.20's
   MSRV requires it.
2. `git config user.name` and `git config user.email`. Blocking if empty.
3. Resolve versions:
   - `bevy`: latest `0.20.x` on crates.io.
   - `avian3d`: the release whose version table lists Bevy 0.20 (check the
     Avian README and crates.io). If no published release supports 0.20, stop
     and report. Do not silently fall back to a git branch.
4. Note GPU, driver and OS in `docs/decisions/0001-environment.md`.

## Layout to create

```
Cargo.toml
LICENSE
CLAUDE.md
README.md
.gitignore
.cargo/config.toml          # fast linker settings, commented per platform
docs/
  handoffs/                 # copy these handoff files here
  decisions/
  screenshots/
assets/
  shaders/
  textures/                 # compressed runtime textures + CREDITS.md
  source/                   # untouched CC0 downloads (Git LFS)
  models/
tools/                      # fetch_textures and other helper scripts
src/
  main.rs                   # only builds the App and adds app::AppPlugin
  app/                      # plugin wiring, app states, window setup
  core/                     # shared resources: settings, quality tiers
  input/                    # action mapping
  physics/                  # Avian setup, layers, fixed timestep config
  player/                   # controller, camera rig
  world/                    # terrain (later: grass, wind)
  sky/                      # empty plugin stub for stages 02 and 04
  render/                   # camera render config, post-processing
  debug/                    # overlays, toggles
```

## Work

1. **Skeleton.** `Cargo.toml` with pinned deps, a `dev` feature enabling
   `bevy/dynamic_linking`, `[profile.dev] opt-level = 1`,
   `[profile.dev.package."*"] opt-level = 3`, release with thin LTO.
   Commit: `init project skeleton`
2. **Quality settings.** `core::GraphicsQuality` resource (Low, Medium, High,
   Ultra) plus a settings struct loaded from `assets/settings.ron` if present.
   Later stages read their budgets from it.
3. **Physics.** Avian plugins, gravity, collision layers enum (Terrain, Player,
   Dynamic). Debug render toggle.
   Commit: `add physics setup`
4. **Terrain.** 512 m x 512 m heightfield with gentle rolling hills from
   layered noise, mesh with correct normals and UVs, matching Avian collider.
   Neutral PBR material for now. Structure it as chunks so stage 03 can attach
   grass per chunk.
   Commit: `add terrain`
5. **Player.** Capsule character on Avian: walk, sprint, jump, slope handling,
   no jitter on slopes or at chunk seams. First-person camera with mouse look
   and cursor grab. `F1` toggles a free-fly camera. Spawn a few dynamic boxes
   to prove physics interaction.
   Commit: `add player controller`
6. **Render baseline.** HDR camera, a filmic tonemapper, temporal AA, subtle
   bloom. One placeholder directional light so the scene is visible; stage 02
   replaces it. Keep all camera render config in `render/`.
   Commit: `add render baseline`
7. **Debug.** `F3` overlay: FPS, frame time, camera position, quality tier.
   Commit: `add debug overlay`

## Acceptance

- `cargo run --features dev` opens a window; you can walk, sprint, jump and
  push boxes on the terrain without falling through or jittering.
- fmt, clippy (`-D warnings`) and build are clean.
- Every source file has the license header. `CLAUDE.md` holds the standing rules.
- `git log` shows only the configured identity, subject-only messages.

## Report back

Resolved crate versions, anything in Bevy 0.20 that differed from expectations,
measured frame time, and open questions for stage 02.
