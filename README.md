# wormwood

An open, walkable outdoor world built with [Bevy](https://bevy.org) 0.20 and
[Avian](https://github.com/avianphysics/avian) 0.8 physics.

## Running

```sh
cargo run --features dev     # fast iteration build (dynamic linking)
cargo run --release          # optimized build
```

Requires Rust 1.97.1 or newer and Git LFS for texture assets.

## Controls

| Input             | Action                              |
| ----------------- | ----------------------------------- |
| Left click        | Capture the mouse                   |
| Esc               | Release the mouse                   |
| Mouse             | Look                                |
| W A S D           | Move                                |
| Shift             | Sprint (or fly faster)              |
| Space             | Jump (free-fly: up)                 |
| Ctrl              | Free-fly: down                      |
| F1                | Toggle free-fly camera              |
| F2                | Toggle physics debug rendering      |
| F3                | Toggle debug overlay                |
| [ / ]             | Scrub time backward / forward       |
| P                 | Pause or resume the world clock     |
| - / =             | Halve / double the time scale       |
| PageDown / PageUp | Previous / next day                 |

## Settings

Copy `assets/settings.example.ron` to `assets/settings.ron` to override the
graphics quality tier (Low, Medium, High, Ultra), mouse sensitivity, field of
view, vsync, the world clock (day length, latitude, longitude, start date) and
sky multipliers (moonlight, stars, drawn sun size). A game day lasts 8 real hours by default.

## Textures

Texture sources are CC0 only (Poly Haven, ambientCG). To fetch the source set
listed in `assets/textures/manifest.ron`:

```sh
cargo run -p fetch_textures --release
```

See `assets/textures/CREDITS.md` for attribution.

## Layout

`src/` is organized by category, one Bevy plugin each: `app`, `core`, `input`,
`physics`, `player`, `world`, `sky`, `render`, `debug`. Design notes live in
`docs/decisions/`, stage handoffs in `docs/handoffs/`.

## License

MIT, see `LICENSE`.
