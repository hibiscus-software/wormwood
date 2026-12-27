# 0054 — Weapon audio: the BRN-180 (handoff W7)

The rifle's sound: the shot by where it is heard from, its tail by the
place it was fired in, the far versions arriving late, the suppressor's
own set, the bullet's crack and what it strikes, and a sound for every
hand action the weapon tells of. Everything is driven by
`assets/data/weapon_audio.ron`, keyed by the weapon's and the part's item
id; a weapon without an entry is silent.

**Not heard, and not played.** The prepared sounds (B01 to B51) were not
on the machine this was built on: only the vehicle set was. Everything
is built and tested against the names in the manifest, with the takes
and the seconds of the list standing for the files. The game says once
at startup which IDs are not built and plays the rest. Every gain is a
first value set by the figures. What only an ear can judge is the list
at the end.

**Built since (26 December 2026).** `BRN180_Weapon_Audio.zip` was copied
in with `fetch_audio --takes` (its `wav/` folder) and built with
`prep_audio --stage 207`: 179 takes, all 56 IDs, 36 MB under
`assets/audio/weapon/`, not committed. There are no loops, so `make_loop`
has nothing to do. Still not heard. Most sounds have fewer takes than the
list asked for (three is usual, B11 and B26 two), and the delivery's own
notes call B01, B08, B11, B17, B19 and the tails B03 and B04 weak: those
are the first to replace with recordings.

## Where things are

- `audio::weapon::book`: what has been asked for and what of it plays.
  It knows nothing of the audio engine: it takes asks (sound, place,
  gain, delay) and gives orders (play this take now, fade that voice),
  so every rule of the mix is tested without a sound device.
- `audio::weapon::voices`: the orders played through bevy_seedling, in a
  pool of its own (`WeaponVoices`, 48) on a bus of its own.
- `shot`, `bullets`, `handling`, `heat`: the systems that turn the
  weapons' messages and state into asks. They change nothing of the
  weapons.
- `debug`: the Audio section of the Weapon tab (F4).

Moved out of `audio::vehicle` into `audio::engine`, because the weapons
use them as they are: the take picker and its variation (`vary`: `pick`,
`varied`, `chance`, `Variation`), `amp`, and the listener's place (`Ear`
and the system that keeps it, now in `PreUpdate`). The vehicle modules
re-export them, so nothing there changed but two import lines, and the
two tests of the picker moved with it. Added to `audio::vehicle::cabin`:
`Cabs`, which says what every cab does to a sound that is not a
vehicle's own (`foreign`). Added to the foliage sound: `Trees`, a count
of the trees round a spot from the cells it already keeps.

## The shot

- **Layers.** Close set (body, bolt, tail) out to 40 m; the far shot
  alone by 150 m; the very far one alone by 600 m, out to 2500 m. With a
  suppressor: its own close set, then B09 from 150 m to 1200 m. Each
  crossfade is equal-power (the squares of the shares sum to 1), and a
  layer under a fiftieth is not asked for. The last tenth of the reach
  fades out.
- **Level.** The voice's spatial node takes the inverse of the distance
  off beyond 10 m, and dulls it with distance as it does the vehicles.
- **Open or wooded.** By the trees (anything with a crown) within 30 m
  of the muzzle, counted from the foliage sound's index, at most once a
  second a weapon: 2 or fewer is open, 12 or more is wooded, equal power
  between. With no stand planted the place is open.
- **Late.** Everything is late by distance over 343 m/s; a shot under
  3 m from the ear (one's own) is not late. The book hands a sound to
  the audio thread up to 40 ms early with the exact start time, so the
  delay does not snap to frames.
- **Runs.** Shots closer together than 0.2 s (or 1.6 intervals) are a
  run. Each shot of a run is placed the weapon's own interval after the
  one before, never before now: fixed steps tell several shots in one
  frame and none in the next, and a 700 rpm burst must not sound
  uneven. From the fourth shot the wash (B07) lies under an
  unsuppressed run, held 0.5 s past the last shot, one voice a weapon.
- **Tails.** A weapon's new tail fades its last one over 60 ms.
- **First round.** A suppressor's first round after its rest is B10: the
  same rule the muzzle flash uses (`effects::muzzle::flash_of`).
- **In a cab.** A shot is heard through every cab between it and the
  listener (the vehicles' own figures); fired inside the shut cab the
  listener sits in, it is duller still (`in_cab_hz`).

## Voices

At most 24 (`max_voices`), counted in the book. When full, the least
important voice that is not more important than the new sound goes, in
this order: hot metal, wash, case, hand, tail, strike, bolt, crack,
shot. Strikes are at most 8, the nearest kept; cases at most 6; hot
metal one a weapon and 3 in all. No sound plays the same take twice
running.

## Headroom

B01 is at +3 dB, 6 dB over the loudest vehicle sound. By the levels the
prep tool sets, one close shot alone peaks about 2 dB over full scale
before the bus, and a burst with its tails more. So the weapons have
their own bus with a limiter (2 ms attack, 120 ms release, 1 dB of
headroom) ahead of the effects bus. The master already had seedling's
own limiter; that one now only ever sees the sum. Both figures need an
ear and a meter with the real files.

## What the messages gave, and did not

- `DryFire` is **not** sent on a misfire: the action reports
  `WeaponStopped { kind: Misfire }` and returns. So the hammer's sound
  for a misfire is asked by the stoppage. If W6 ever sends both, the
  click is not doubled.
- Stoppages as they happen: Stovepipe, FailureToFeed, DoubleFeed play
  B50 and the shot before them has no bolt sound; Misfire plays the dry
  fire at once; FailureToExtract and NoLockBack play it 85 ms after
  (the hammer of the shot that does not come). Told again while stopped:
  nothing, but a trigger press on FailureToExtract or NoLockBack clicks
  6 dB down. `WeaponUnfit` clicks 6 dB down, once a press.
- A cook-off is a `ShotFired` and is heard as one.
- `MagazineOut`, `MagazineIn`, `MagazineDropped`, `PouchStowed`,
  `PouchDrawn` come from `weapon::reload` (handoff W4b, record 0048)
  and play B32, B33, B34, B35 and B35 at the weapon
  (`handling::magazines`). A magazine they told of is not heard again
  as a part; one fitted or removed in the Gear screen still plays B33
  and B32 as any part plays its fit and remove. A magazine check lifts
  the magazine and seats it again without it leaving the weapon: it
  sends `MagazineOut` and `MagazineIn` for the two sounds.
- There are no messages for a part fitted or removed, or a carton
  opened: those are read off the items when they change. A whole weapon
  put together at once (more than three parts in a frame) is one sound.
- Rounds by hand: one click a round; from a carton on clips, one sound
  a clip. B45 (loose rounds poured) is listed and used by nothing yet.
- A spent case's landing is found by its fall stopping; a live round
  has no body to watch and is heard 0.45 s after it leaves the port.
- Hot metal (B51): starts over 150 °C, stops under 80 °C, not within
  2 s of a shot, louder the hotter, 0.5 to 3 s between takes.

## Names that differ from the handoff

- The cues are named after the messages where a message asks for them;
  the stock and carry cues have their own names (`StockFolded`,
  `Raised`, `ToBack`, ...) because one message covers several sounds.
- B36, B38, B39, B47 and B48 are two IDs each (A and B) in the manifest:
  the two halves of each are different sounds, and one ID is one sound.
- `weapon::debug::TabDrawn` was widened to the crate so the Audio
  section draws after the weapon's own.
- `SpentCase` counts how often its entity has been thrown, so a reused
  case is not taken for one that landed.

## Tests

`audio::weapon::tests`, on the figures: the samples and gains at 0, 40,
150, 600 and 2000 m (printed by `mix_by_distance`), the delay, the power
through each crossfade, a 30-round burst (voices, takes, even spacing,
the wash), the crack before the shot at 300 m, each stoppage once, a
cook-off, hot metal's marks, the nearest strikes, the data against the
list, and what the burst costs the book a frame (printed by
`burst_cost`).

## For Cody's ear

See the handoff report; nothing here has been listened to.
