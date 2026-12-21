# 0008 — Settings menu

Decided with Cody on 2026-12-20, built after stage 03.

## What is in it

- Three tabs: **Video** (display mode, resolution, vsync, field of view),
  **Graphics** (quality preset and the tier of textures, shadows, grass and
  fog/sky; TAA, bloom, film grain, vignette, render scale, brightness) and
  **Controls** (Forward, Back, Left, Right, Sprint, Jump; mouse
  sensitivity, invert Y).
- Only options that will ship. Development tuning (clock, sky multipliers,
  fog visibilities, grading strengths, wind) stays in `settings.ron`.
- Esc and the debug keys (F1–F3, time and day keys, free-fly descend) are
  fixed and not listed; a key press on one of them while rebinding is
  ignored. Taking a key another action uses swaps the two.
- Defaults resets the showing tab only. Like every edit it is pending until
  Apply; Cancel and Back discard. Apply writes the whole `Settings` to
  `assets/settings.ron` (comments in a hand-edited file are lost; the
  example file keeps them).

## How it applies

- `core::Settings` is the one source. Systems follow it with
  `resource_changed::<Settings>`: the window (`app::window`), FOV
  (`player`), key bindings (`input`), anti-aliasing and bloom
  (`render::camera`), grading (`render::grading`), render scale
  (`render::scale`).
- Per-feature quality: `GraphicsQuality` is no longer a resource. The four
  tiers live in `QualityLevels`, and each feature watches its own resource
  (`TextureQuality`, `ShadowQuality`, `GrassQuality`, `FogQuality`), so a
  grass change does not reload textures. The fog's shadowed-shaft range
  follows the shadow tier because it must match the shadow map. The
  atmosphere's scattering tables go with the fog tier ("Fog and sky").
- TAA off removes its jitter and mip bias too and falls back to SMAA. The
  grass is built for TAA; without it the far grass shimmers.
- Render scale: Bevy 0.20's `MainPassResolutionOverride` only serves
  upscalers such as DLSS. Below 100 % the main camera renders (post-
  processing included) into a smaller image, shown full-window by a second
  camera under the UI; the UI stays sharp. At 100 % the main camera draws to
  the window directly, so the default costs nothing.
- Brightness is an exposure offset (±1 stop) in `ColorGrading`, on top of
  the sky's automatic exposure, shown as 0–100 with 50 as neutral.
- Fullscreen picks the monitor's video mode at the chosen size with the
  highest refresh. Borderless always uses the desktop resolution, so the
  resolution option is greyed out there. The default stays a 1600 × 900
  window.
- Key bindings are saved with Bevy's own key names; this turns on Bevy's
  `serialize` feature.
- There is no "keep these display settings?" countdown yet.
