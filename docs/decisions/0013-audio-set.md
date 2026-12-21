# 0013 — The audio set (stage 05)

## Inventory

- **Sonniss bundles:** none fetched yet. Cody has not pointed
  `tools/fetch_audio --sonniss` at a bundle, so the manifest's `sonniss`
  list is empty. When he does, the bundle file lists should be searched for
  wind, grass and rural ambience first. Real recordings take precedence
  over the ElevenLabs takes.
- **Freesound CC0:** none used.
- **ElevenLabs:** Cody's two deliveries (239 + 26 takes, all 57 IDs). The
  stage 05 set uses W01–W09, G01, G02, A01–A03, A08 and A09.

## Not committed

The ElevenLabs sources (`assets/source/audio/`, already gitignored) and the
built files (`assets/audio/**/*.wav`, about 1 GB) stay local. Only the
manifest, the credits, the levels and the tools are in git. This is the
same approach as textures (0006): the set is rebuilt with
`fetch_audio --elevenlabs <dir>`, then `prep_audio`, then `make_loop`.
**Cody to confirm**; the handoff only forbids committing Sonniss files.
Committing the built set through LFS remains possible.

## Preparation results (`prep_audio`, `make_loop`)

- **Loudness.** The measurements matched the review: W04 about -13, W05
  -15, R04 -11, R05 -14, W03 -33 and R03 -36 LUFS. Every loop take was
  normalised to -28 LUFS with a -1 dBTP ceiling, and every one-shot ID to
  -1 dBTP. Ladder gains are in `assets/data/audio_levels.ron` (W01 -11 dB to
  W05 +3.5 dB, R01 -12 dB to R05 +2 dB; a test checks they rise).
- **Clipping, for Cody to check by ear** (not repaired): W05_01 (6 samples
  at full scale), W04_03, R04_03, F09_03.
- **Mono** (correlation above 0.97): every take of W03, W09, A04, T01, T03,
  T05, T06 and F04, plus A01_04, A03_03, A05_01, A05_02, A07_02 to A07_04,
  F11_03, T04_05 and W06_02. W06 was stitched from its stereo takes only.
  W07_02 measures 0.92, so it counts as stereo; the handoff expected W07 to
  mix widths.
- **High-passed** (70 Hz, 12 dB/oct): A01_01, A01_02, A03_03, A05_01,
  A05_02, A07_03, A07_04, F03_02, F03_03, R01_02, R12_02, W02_01.
- **Loop takes skipped** (start and end more than 6 dB apart): G01 takes 1
  and 2, G02 take 2, A04 takes 3 and 4, S01 take 2. **G01 is left with one
  take**, stretched to 65 s from pieces of itself; repetition may be
  audible. Regenerating G01 is recommended.
- **R13.** No onset setting matched both the handoff's "3 + 5" and Cody's
  picks by ear. The detector uses 20 ms frames and a 20 dB rise, which keeps
  5 of the second delivery's takes. Cody's three first-delivery takes (ending
  3013, 3020 and 8156) are approved in the manifest. 8 takes in all.
- **Loops.** 40 loops, 63 to 108 s. Seams are level-matched by trimming up
  to 3 s of each end, then joined with 3 s equal-power crossfades. Every
  seam step is within the loop's own second-to-second variation, except R01
  (stage 06): 6.3 dB against 6.2 dB natural, so it needs a listen.
