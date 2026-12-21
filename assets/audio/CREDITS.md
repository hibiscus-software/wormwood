# Audio credits

Every sound the game plays, by ID (`assets/audio/manifest.ron`).

## ElevenLabs (AI-generated)

All current sounds are **AI-generated**. Cody (Hibiscus Software) made them
with ElevenLabs sound effects on a paid plan, which grants commercial use
under the ElevenLabs Terms of Service. Each was delivered as 30-second takes
at 48 kHz / 16-bit WAV, accepted for this source only. Prompts and listening
notes are in Cody's sound list.

The takes were prepared with `tools/prep_audio`: loops normalised to
-28 LUFS, one-shots to -1 dBTP per ID, and rumble high-passed where needed.
Loops were stitched with `tools/make_loop` using equal-power crossfades. See
`docs/decisions/0013-audio-set.md`. The sources and the built files are not
in the repository; `tools/fetch_audio`, `tools/prep_audio` and
`tools/make_loop` rebuild them.

| ID | Sound | Stage | Format |
| --- | --- | --- | --- |
| W01 | Wind: light air, open field | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| W02 | Wind: gentle breeze, open field | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| W03 | Wind: fresh breeze, open field | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| W04 | Wind: strong, exposed plain | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| W05 | Wind: gale | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| W06 | Wind: buffeting at the ears | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| W07 | Wind: high whistle and moan | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| W08 | Gust: light swell | 5 | 48 kHz / 24-bit WAV, 6 takes |
| W09 | Gust: strong swell | 5 | 48 kHz / 24-bit WAV, 6 takes |
| W10 | Wind: over snow | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| W11 | Wind: through bare branches | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| G01 | Grass: short dry grass, light rustle | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| G02 | Grass: short grass in strong wind | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| A01 | Ambience: overcast autumn day | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| A02 | Ambience: night | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| A03 | Ambience: autumn dawn | 5 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| A04 | Ambience: spring dawn chorus | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| A05 | Ambience: summer day | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| A06 | Ambience: summer night | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| A07 | Ambience: deep winter | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| A08 | Detail: distant crows | 5 | 48 kHz / 24-bit WAV, 8 takes |
| A09 | Detail: distant dog | 5 | 48 kHz / 24-bit WAV, 6 takes |
| R01 | Rain: drizzle on grass | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R02 | Rain: light rain on grass | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R03 | Rain: moderate steady rain | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R04 | Rain: heavy rain | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R05 | Rain: torrential downpour | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R06 | Rain surface: bare soil and mud | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R07 | Rain surface: puddles | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R08 | Rain: distant wash | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R09 | Rain surface: on leaves, under trees | 8 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R10 | Rain: heard from shelter | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R11 | Rain detail: single drop on ground | 6 | 48 kHz / 24-bit WAV, 10 takes |
| R12 | After rain: dripping | 6 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| R13 | After rain: single drip into puddle | 6 | 48 kHz / 24-bit WAV, 8 takes |
| R14 | Sleet on frozen ground | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| T01 | Thunder: very close strike | 7 | 48 kHz / 24-bit WAV, 8 takes |
| T02 | Thunder: long roll after a close strike | 7 | 48 kHz / 24-bit WAV, 6 takes |
| T03 | Thunder: mid-distance | 7 | 48 kHz / 24-bit WAV, 8 takes |
| T04 | Thunder: distant rumble | 7 | 48 kHz / 24-bit WAV, 8 takes |
| T05 | Thunder: very distant | 7 | 48 kHz / 24-bit WAV, 6 takes |
| T06 | Thunder: in-cloud, overhead | 7 | 48 kHz / 24-bit WAV, 6 takes |
| T07 | Lightning: close tearing sizzle | 7 | 48 kHz / 24-bit WAV, 4 takes |
| F01 | Leaves: birch and aspen, light breeze | 8 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| F02 | Leaves: birch and aspen, strong wind | 8 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| F03 | Pines: light wind | 8 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| F04 | Pines: strong wind | 8 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| F05 | Leaves: oak, moderate wind | 8 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| F06 | Leaves: dry autumn leaves on the tree | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| F07 | Dry reeds and tall dead weeds | 8 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| F08 | Tree: trunk creak | 8 | 48 kHz / 24-bit WAV, 8 takes |
| F09 | Tree: branches knocking | 8 | 48 kHz / 24-bit WAV, 6 takes |
| F10 | Leaves: gust skittering fallen leaves | 9 | 48 kHz / 24-bit WAV, 6 takes |
| F11 | Snow sliding off a branch | 9 | 48 kHz / 24-bit WAV, 6 takes |
| S01 | Snowfall, still air | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| S02 | Blizzard | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |
| S03 | Thaw: meltwater dripping | 9 | 48 kHz / 24-bit WAV loop, stitched from 16-bit takes |

## Sonniss GDC Game Audio Bundles

None used yet. Files from the bundles are never committed (license). They
are listed by bundle year and file name in the manifest's `sonniss` list.

## Freesound (CC0)

None used yet.
