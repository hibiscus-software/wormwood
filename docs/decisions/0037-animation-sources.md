# 0037 — Animation sources (stage 11)

Where the locomotion clips come from. (It was `0011-animation-sources.md`
until handoff 12, which shared a number with the weather note.)

**Decided by Cody on 2026-12-22:** Quaternius is the base set. Sources need
not be CC0: whatever is best may be used, within what each licence allows.
What was done with that is under "What was built" at the end; the survey
below is as it was written before the decision.

## What decides it

- **The repository is public.** Anything committed is redistributed to
  everyone. CC0 clips can be committed; CC BY clips can be committed with
  credit; every paid licence read here allows the clips inside the built
  game only, so paid clips would stay local and gitignored, as the Sonniss
  audio does.
- **Nothing found is both CC0 and motion capture** for this list. The CC0
  sets are keyed by hand; the motion capture is CC BY or paid.
- **Nobody has looked at the motion yet.** The judgements below come from
  clip lists, speeds measured from the files, and what the sellers and
  reviewers say. The first thing to do with any approved source is to play
  it on both bodies and look.

## Candidates

### CC0

**Quaternius, Universal Animation Library 1 and 2** (quaternius.com,
itch.io). `License.txt` in both: "CC0 1.0 Universal (CC0 1.0) Public Domain
Dedication". Clip lists read from the pack files (third-party mirrors of the
Standard and Source zips; the Pro zip of UAL1 was not opened).

- Tiers: UAL1 Standard free (43 clips), Pro $9.99 (120 clips, FBX and GLB),
  Source $14.99 (adds the .blend). UAL2 Standard free (43), Source $14.99
  (134). All tiers CC0.
- Rig: 65 joints with Unreal mannequin names under a `root` joint (`pelvis`,
  `spine_01` to `spine_03`, `thigh_l`, `calf_l`, `foot_l`, `ball_l`,
  `upperarm_l`...). The head is `Head`; there are no twist joints or
  metacarpals; three spine joints against our five. 30 fps. Every clip
  comes in place and, in a second file, with travel on `root`.
- How it was made: not stated as motion capture. The site says its assets
  are "handmade by a human using Blender" and an animator is credited. The
  loop distances are round numbers.
- **Does it read as a real adult?** Probably not on its own. Walk is about
  1.0 m/s, jog about 5.4 m/s (a fast run), sprint 8.25 m/s on a 0.67 s
  cycle, with nothing between 1.0 and 5.4 m/s. One reviewer says timing and
  contacts "will almost certainly need adjustment for production use";
  another that the upper chest bends too much on other characters. It is a
  clean, complete game set, not a recording of a person. In first person,
  where the view shows forearms, thighs and feet, it may pass; in free-fly
  and on the shadow the gait will show.

**Mesh2Motion** (CC0). Mostly the Quaternius clips again, plus four turn
clips recorded with a consumer suit. Adds nothing we need.

**KayKit Character Animations** (CC0). Cartoon characters by its own
description. Not usable.

### Not CC0, licence allows this engine (each needs Cody's approval)

**100STYLE** (Mason, Starke, Komura; zenodo.org/record/8127870). "This work
is licensed under a Creative Commons Attribution 4.0 International
License." Credit required; may be committed.

- Real motion capture (inertial suit), BVH at 60 fps, 23 joints from the
  hips, no fingers.
- Per style: idle, walk and run forward, backward and sideways. Useful
  styles: Neutral, Crouched, BentKnees, InTheDark.
- No prone, sprint, turn in place or jump.
- Reads as a real adult: yes, it is one. Needs loops cut, feet cleaned and
  hands posed.

**CMU Graphics Lab Motion Capture Database** (mocap.cs.cmu.edu). The site
did not answer; the wording as mirrored is "You may include this data in
commercially-sold products, but you may not resell this data directly, even
in converted form." Free redistribution in a repository is not addressed.

- Real optical capture, noisy, no fingers.
- Has turns in place (69_13–19), jumps and drops from a ledge (118, 16,
  81_12–13), getting up from face down (140_01–02), crouched walking
  (136_09–12).
- No belly crawl, no crouch or prone idle.

**VanillaLoop, Male Locomotion Set** (Fab, $54.99 personal tier). Fab
Standard License: "usage is not limited to Unreal Engine"; "you may not
Distribute Content on a standalone basis to third parties except to your
collaborators ... in a private online repository"; shipped only "as
incorporated in the Project" with end users restricted "from extracting".
The listing is tagged NoAI.

- By its listing: 1,731 motion-captured clips on the Unreal 5 mannequin,
  one FBX per clip, in place and with root motion. Idle, walk, run, sprint,
  crouch and prone with loops in eight or ten directions, starts, stops,
  turns in place, transitions "between standing, crouching and prone",
  jumps as start, air loop and landing "with long falls and heavy
  landings".
- The only single source found that covers the whole list with motion
  capture.
- Could not be committed: local and gitignored, rebuilt by the retarget
  tool. The shipped game would need its clips in a packed archive, not
  loose glTF.
- The personal tier is for under $100,000 a year in revenue at purchase.

**MoCap Online, Mobility Pro** ($99.99). Motion capture, eight directions
at three speeds, crouch, jumps; no prone. Licence: "binary-only"
distribution, a single computer, and "AI usage is strictly prohibited ...
retargeting, synthesis, generation, or any AI-related processing". That
last clause is awkward for a project built this way. Not recommended.

**Mixamo** (Adobe). Free, usable in games. The rule against handing out the
raw files is known only from a forum post; converted clips in a public
repository would break it. Would have to stay local. Catalogue not checked
(needs a login).

### Not allowed

| Source | Why |
| --- | --- |
| Epic Game Animation Sample, Lyra, Animation Starter Pack | Unreal Engine only |
| Ubisoft LaFAN1 (has crawling and crouching) | CC BY-NC-ND |
| Bandai Namco Research, AMASS, SFU, Motorica | Non-commercial |
| Reallusion ActorCore | Must be shipped encrypted; no sharing of files |
| Rokoko library | Licence tied to an account; no clear right to ship |
| Truebones | Terms could not be read |

## Clip by clip

Quaternius names; "paid" means UAL1 Pro unless UAL2 is named.

| Needed | CC0 (Quaternius) | Motion capture instead |
| --- | --- | --- |
| Standing idle | `Idle_Loop` (free) | 100STYLE Neutral idle; VanillaLoop |
| Walk, 8 directions | `Walk_Fwd/Bwd/L/R` and four diagonals (UAL2 Source) | 100STYLE Neutral walk, 4 directions plus blending; VanillaLoop |
| Jog, 8 directions | `Jog_Fwd_Loop` (free), seven more (paid) | 100STYLE Neutral run, 4 plus blending; VanillaLoop |
| Sprint forward | `Sprint_Loop` (free) | VanillaLoop |
| Turn in place | `Turn90_L`, `Turn90_R` (paid) | CMU 69_13–19; VanillaLoop |
| Crouch idle | `Crouch_Idle_Loop` (free) | 100STYLE Crouched idle; VanillaLoop |
| Crouch walk, 8 directions | `Crouch_Fwd_Loop` (free), seven more (paid) | 100STYLE Crouched walk, 4 plus blending; VanillaLoop |
| Prone idle | `Crawl_Idle_Loop` (paid; flat on the belly, pelvis 0.16 m up) | VanillaLoop only |
| Crawl forward, back, left, right | `Crawl_Fwd/Bwd/Left/Right_Loop` (paid) | VanillaLoop only |
| Stand to prone and back | `Crawl_Enter`, `Crawl_Exit` (paid) | CMU 140_01–02 (up only); VanillaLoop |
| Crouch to prone and back | none | VanillaLoop |
| Jump start, air loop | `Jump_Start`, `Jump_Loop` (free) | CMU 118; VanillaLoop |
| Light landing | `Jump_Land` (free) | CMU; VanillaLoop |
| Heavy landing | none | CMU 81_12–13 (drop from a ledge); VanillaLoop |

## Gaps and how they would be filled

With Quaternius alone, two clips have no source:

- **Crouch to prone and back.** Keyframed in Blender on the project rig
  from the two end poses and the second half of `Crawl_Enter`, or chained
  through standing as the handoff allows. Keyframing is the better result.
- **Heavy landing.** `Jump_Land` with the handoff's additive knee bend
  scaled by fall speed, plus a longer recovery keyframed on the project
  rig.

Nothing needs recording by Cody under any of the plans.

## Recommendation

1. **Quaternius UAL1 Pro and UAL2 Source as the committed base set**
   ($9.99 + $14.99; the two free tiers already cover idle, forward walk,
   jog, sprint, crouch idle and forward, and the three jump clips). CC0, so
   the public repository builds and runs for anyone, and the retarget tool
   has a full set with mannequin joint names to be built against.
2. **Then look at it on both bodies, in first person and in free-fly.** If
   the gait passes, stop there.
3. **If it does not, VanillaLoop's set replaces it clip for clip,** kept
   local. It is the one motion-capture source that also has prone, the
   stance transitions and heavy landings, and it is on the same joint
   names, so the tool needs no new mapping. The repository would keep the
   Quaternius set as what a fresh clone plays.
4. 100STYLE with CMU is the alternative to (3) if every clip must be
   committed: real motion for standing and crouched movement with credit,
   but no prone, and much more cleanup (cutting loops, feet, hands).

## Questions for Cody

- Approve Quaternius UAL1 Pro and UAL2 Source as the base set?
- If the base set does not pass: approve VanillaLoop (Fab Standard License,
  local only), or 100STYLE and CMU (CC BY 4.0 and CMU's terms, committed
  with credit), or neither?
- `/assets/source/` is gitignored as a whole, and the handoff puts the
  untouched animation sources there under LFS. Proposal: commit CC0
  sources only (an exception for `assets/source/animations/`), keep any
  paid source local.

## Not verified

- The motion itself: no clip has been watched.
- UAL1 Pro's contents (the seller says it holds all 120 clips; the Source
  zip was the one read).
- VanillaLoop's contents beyond its listing text; whether its FBX files
  carry anything of Epic's besides joint names.
- CMU's wording on the live site; Mixamo's terms from Adobe itself.

## What was built

**Sources.** `tools/retarget_animation/fetch.py` downloads the two full
libraries (in place and with travel) into
`assets/source/animations/quaternius/`, which stays local and gitignored
like every other source; the script and its checksums are what is
committed. The full libraries are sold on itch.io and could not be bought
from the tool, so they come from a public mirror of the CC0 files
(github.com/tilakpatell/tilakverse-assets, pinned to a commit). The mirror
was checked against the author's own free downloads from itch.io: all 86
clips the two share are byte for byte the same, from the same exporter,
with the same licence file. Buying the packs from the author is still the
decent thing to do.

**Tool.** `tools/retarget_animation/retarget.py` is plain Python with
numpy and reads and writes glTF itself. It runs under Blender's Python as
the handoff asks (`blender --background --python retarget.py -- <root>`)
or any other, with the same bytes out: nothing in it needs Blender, and
doing the arithmetic on the files directly is what makes it repeatable.

**One set for both bodies.** Rotations for all 101 joints and a
translation for the pelvis only, written for the male body. The female
body plays the same clips with the pelvis's travel about its rest place
scaled by leg length (0.817 / 0.841); its ground contact is then within
2.7 cm of the male body's on every clip, so no second set was built.
Stage 12's IK takes up what is left.

**What the files showed.**

- The jog is a bounding run: 6.0 m/s with the feet down for 5 frames of
  28, a stride of 5.6 m. The walk is 1.0 m/s. Nothing lies between.
- Several strafes slide in the source itself (the jog to the side travels
  3.2 m/s over feet that move 2.0 m/s). The speed written for each clip
  is the one measured from the planted feet, so the engine can keep them
  still.
- `Crouch_Bwd_R_Loop` is broken in the library (it does not loop and
  hardly travels). Ours is the mirror of the clip to the back and left.
- `Jump_Start` opens on a crouch before the feet leave the ground.

**Made in the tool** (no source has them): `crouch_to_prone`,
`prone_to_crouch` (the first played backwards) and `land_bend`: a heavy
landing made from `Jump_Land`, stored as an additive clip (the turn of
each joint from the standing pose it ends in) and laid over the pose
through Bevy's additive blend node, as much of it as the fall was hard.
See `assets/animations/CREDITS.md`.

**Still to judge:** the motion on the real bodies in the engine. Stick
figures of every clip on both bodies look right (poses, contact, arm
swing); that is not the same as watching it.
