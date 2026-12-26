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
| V01 | UAZ-469: starter cranking | V9 | 48 kHz / 24-bit WAV loop, 4.4 s, closed on its own length from a 16-bit take |
| V02 | UAZ-469: weak battery crank | V9 | 48 kHz / 24-bit WAV loop, 4.4 s, closed on its own length from a 16-bit take |
| V03 | UAZ-469: dead battery click | V9 | 48 kHz / 24-bit WAV, 2 takes |
| V04 | UAZ-469: engine catches | V9 | 48 kHz / 24-bit WAV, 1 take |
| V05 | UAZ-469: engine idle | V9 | 48 kHz / 24-bit WAV loop, 9.3 s, closed on its own length from a 16-bit take |
| V06 | UAZ-469: engine low revs | V9 | 48 kHz / 24-bit WAV loop, 9.3 s, closed on its own length from a 16-bit take |
| V07 | UAZ-469: engine mid revs | V9 | 48 kHz / 24-bit WAV loop, 9.4 s, closed on its own length from a 16-bit take |
| V08 | UAZ-469: engine high revs | V9 | 48 kHz / 24-bit WAV loop, 9.5 s, closed on its own length from a 16-bit take |
| V09 | UAZ-469: engine overrun | V9 | 48 kHz / 24-bit WAV loop, 9.4 s, closed on its own length from a 16-bit take |
| V10 | UAZ-469: engine shut down | V9 | 48 kHz / 24-bit WAV, 2 takes |
| V11 | UAZ-469: engine stall | V9 | 48 kHz / 24-bit WAV, 1 take |
| V12 | UAZ-469: overheating | V9 | 48 kHz / 24-bit WAV loop, 9.3 s, closed on its own length from a 16-bit take |
| V13 | UAZ-469: backfire | V9 | 48 kHz / 24-bit WAV, 2 takes |
| V14 | UAZ-469: gear change | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V15 | UAZ-469: gear grind | V9 | 48 kHz / 24-bit WAV, 2 takes |
| V16 | UAZ-469: transfer lever | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V17 | UAZ-469: handbrake on | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V18 | UAZ-469: handbrake release | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V19 | UAZ-469: drum brake squeal | V9 | 48 kHz / 24-bit WAV loop, 4.3 s, closed on its own length from a 16-bit take |
| V20 | UAZ-469: suspension bump | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V21 | UAZ-469: body rattle | V9 | 48 kHz / 24-bit WAV loop, 14.4 s, closed on its own length from a 16-bit take |
| V22 | UAZ-469: canvas flap | V9 | 48 kHz / 24-bit WAV loop, 14.5 s, closed on its own length from a 16-bit take |
| V23 | UAZ-469: tyres on tarmac | V9 | 48 kHz / 24-bit WAV loop, 9.4 s, closed on its own length from a 16-bit take |
| V24 | UAZ-469: tyres on gravel | V9 | 48 kHz / 24-bit WAV loop, 14.5 s, closed on its own length from a 16-bit take |
| V25 | UAZ-469: tyres on grass | V9 | 48 kHz / 24-bit WAV loop, 14.4 s, closed on its own length from a 16-bit take |
| V26 | UAZ-469: tyres in mud | V9 | 48 kHz / 24-bit WAV loop, 14.3 s, closed on its own length from a 16-bit take |
| V27 | UAZ-469: tyre skid | V9 | 48 kHz / 24-bit WAV loop, 4.3 s, closed on its own length from a 16-bit take |
| V28 | UAZ-469: vehicle impact | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V29 | UAZ-469: door open | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V30 | UAZ-469: door close | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V31 | UAZ-469: hood open | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V32 | UAZ-469: hood close | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V33 | UAZ-469: tailgate drop | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V34 | UAZ-469: tailgate lift | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V35 | UAZ-469: horn | V9 | 48 kHz / 24-bit WAV loop, 2.9 s, closed on its own length from a 16-bit take |
| V36 | UAZ-469: indicator relay tick | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V37 | UAZ-469: dashboard switch | V9 | 48 kHz / 24-bit WAV, 2 takes |
| V38 | UAZ-469: wiper sweep | V9 | 48 kHz / 24-bit WAV, 4 takes |
| V39 | UAZ-469: ignition key | V9 | 48 kHz / 24-bit WAV, 2 takes |
| V40 | UAZ-469: fuel cap | V9 | 48 kHz / 24-bit WAV, 2 takes |
| V41 | UAZ-469: getting in seat | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V42 | UAZ-469: wrench work | V9 | 48 kHz / 24-bit WAV loop, 9.3 s, closed on its own length from a 16-bit take |
| V43 | UAZ-469: wheel nuts | V9 | 48 kHz / 24-bit WAV loop, 9.4 s, closed on its own length from a 16-bit take |
| V44 | UAZ-469: jack | V9 | 48 kHz / 24-bit WAV loop, 4.5 s, closed on its own length from a 16-bit take |
| V45 | UAZ-469: fuel pour | V9 | 48 kHz / 24-bit WAV loop, 9.3 s, closed on its own length from a 16-bit take |
| V46 | UAZ-469: coolant pour | V9 | 48 kHz / 24-bit WAV loop, 9.4 s, closed on its own length from a 16-bit take |
| V47 | UAZ-469: battery fitting | V9 | 48 kHz / 24-bit WAV, 3 takes |
| V48 | UAZ-469: wheel onto hub | V9 | 48 kHz / 24-bit WAV, 3 takes |

The UAZ-469 set (V01 to V48, handoff V9) is also **AI-generated** by Cody
with ElevenLabs sound effects. It was delivered as MP3 and converted to
48 kHz / 16-bit WAV before it came here, so nothing above about 16 kHz is
in it. Its loops are single takes of 3 to 15 seconds, each closed on its own
length by `tools/make_loop` (`own_length`), and its one-shots have one to
three takes, which the game varies each time it plays one. The relay tick
(V36) and the wiper sweeps (V38) are cut from one take each. See
`docs/decisions/0050-vehicle-audio.md`.

| ID | Sound | Handoff | Format |
| --- | --- | --- | --- |
| B01 | BRN-180: shot, close | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B02 | BRN-180: shot, mechanical layer | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B03 | BRN-180: shot tail, open field | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B04 | BRN-180: shot tail, forest | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B05 | BRN-180: shot, 150 to 400 m away | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B06 | BRN-180: shot, beyond 600 m | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B07 | BRN-180: burst tail overlay | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B08 | BRN-180: suppressed shot, close | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B09 | BRN-180: suppressed shot, 50 to 200 m | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B10 | BRN-180: suppressed tail | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B11 | BRN-180: first-round pop, suppressed | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B12 | Bullet: supersonic crack passing close | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B13 | Bullet: supersonic crack, 2 to 4 m off | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B14 | Bullet: subsonic bullet passing | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B15 | Bullet: ricochet | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B16 | Impact: soil | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B17 | Impact: wood | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B18 | Impact: concrete or brick | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B19 | Impact: sheet steel | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B20 | Impact: thick steel | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B21 | Impact: glass | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B22 | Impact: water | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B23 | Impact: flesh | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B24 | Spent case on hard ground | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B25 | Spent case on soil or grass | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B26 | BRN-180: dry fire | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B27 | BRN-180: selector lever | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B28 | BRN-180: charging handle pulled back | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B29 | BRN-180: charging handle let go, bolt home | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B30 | BRN-180: bolt locks back on empty | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B31 | BRN-180: bolt release | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B32 | BRN-180: magazine released and pulled out | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B33 | BRN-180: magazine pushed in and seated | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B34 | BRN-180: magazine dropped on the ground | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B35 | BRN-180: magazine pouch, stow and draw | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B36A | BRN-180: stock folded | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B36B | BRN-180: stock unfolded | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B37 | BRN-180: stock length lever and slide | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B38A | BRN-180: rifle raised | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B38B | BRN-180: rifle lowered | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B39A | BRN-180: rifle to the back | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B39B | BRN-180: rifle from the back | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B40 | BRN-180: aim, into and out of the shoulder | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B41 | BRN-180: movement rattle | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B42 | Ammunition: round pressed into a magazine | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B43 | Ammunition: round stripped out of a magazine | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B44 | Ammunition: stripper clip of ten pushed in | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B45 | Ammunition: loose rounds handled | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B46 | Ammunition: carton opened | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B47A | Weapon part fitted | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B47B | Weapon part removed | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B48A | Suppressor screwed on | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B48B | Suppressor screwed off | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B49 | Barrel change with tools | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B50 | BRN-180: stoppage, the action stopping short | W7 | 48 kHz WAV one-shot, not yet on this machine |
| B51 | Hot metal ticking as it cools | W7 | 48 kHz WAV one-shot, not yet on this machine |

The BRN-180 set (B01 to B51, weapon handoff W7) is also **AI-generated** by
Cody with ElevenLabs sound effects (`BRN180_Weapon_Audio.zip`, 26 December
2026): one-shots only, the five two-way sounds with an ID each way. It had
not been copied to the machine the handoff was built on, so its formats
and take counts are not filled in above; `tools/fetch_audio --takes`,
then `tools/prep_audio --stage 207`, build it. A cook-off (B52 of the
list) plays B01. See `docs/decisions/0054-weapon-audio.md`.

## Sonniss GDC Game Audio Bundles

None used yet. Files from the bundles are never committed (license). They
are listed by bundle year and file name in the manifest's `sonniss` list.

## Freesound (CC0)

None used yet.
