# 0009d — MetaHuman pipeline hardening and second character

Handoff 09d. Closes the gaps the 09c pilot reported
(`0009c-metahuman.md`, which stays the record of the pipeline and of the
glTF contract; where 09d changes the contract, that note is corrected and
the change is described here).

Stage 10 changed the contract again: one file per part and reach instead
of one `.glb` a character, a grey iris, a tint mask, a standing pose and
fewer morph targets on the far levels. That is in `0020-character-body.md`;
the sizes and counts below are those of 09d.

## Textures (step 1)

The converter now writes its PNG maps to
`assets/source/metahuman/<name>/textures/` (local, like every other texture
source) and `tools/compress_textures` turns them into
`assets/textures/character/<name>/<map>.<tier>.ktx2`: BC7 sRGB for colour,
BC5 for normals, BC7 linear for `_ORM`, full mip chains, four tiers. The
jobs are the `character_*` entries of `assets/textures/compress.ron`; a new
character is added to their `each` lists. `run.py` runs them as its
`compress` stage.

- **The `.glb` links no image any more.** Bevy's glTF loader loads every
  image a file links, whatever the material settings, so a file that
  linked PNG or one fixed KTX2 could not follow the quality tiers. Each
  material instead names its maps in its `extras`, and the engine binds
  `<map>.<tier>.ktx2` when the scene is ready (`src/debug/character.rs`
  for now). Blender's review script resolves the same names to the PNG
  sources.
- **Tiers.** Ultra is the size Unreal bakes; each tier below halves it.
  Body normal and `_ORM` 8192 / 4096 / 2048 / 1024, body colour and head
  normal and `_ORM` 4096 down to 512, head colour 2048 down to 256.
- **Two additions to `compress_textures`.** `alpha: Some((cutoff: ..))`
  keeps the source's alpha in a BC7 colour map (hair cards, lashes) and
  scales each mip so the share of texels above the material's cutoff stays
  what it is at full size; plain averaging thins strands until hair
  vanishes at distance. `data: true` stores a ready-packed linear RGB map
  (`_ORM`) as it is.
- **GPU memory, one character, 15 textures** (measured in the engine at
  1920x1080; the pilot's PNG set was 900 MiB at any tier):

  | tier | texture memory |
  | --- | --- |
  | Ultra | 300.0 MiB |
  | High | 75.0 MiB |
  | Medium | 18.8 MiB |
  | Low | 4.7 MiB |

  At Ultra the two 8192 px body maps are 85 MiB each, more than half the
  total, for a body that is mostly under clothing in play. Whether Ultra
  should stop at 4096 for the body is a stage 10 question.
- **Committed.** The KTX2 files are committed through LFS, unlike the
  project's other textures (`.gitignore` has the exception): rebuilding
  them needs Unreal and Cody's Epic account. They are 400 MB a character on disk (300 MB of it the Ultra
  tier), which is what LFS will carry for each one.

## Morphs by level of detail (step 2)

`LOD_MORPHS` in `blender/contract.py`: LOD0 keeps all 40 targets, LOD1
keeps `blink_l`, `blink_r` and `jaw_open`, LOD2 has none. Targets keep
their names; a mesh lists only the ones it has, so the engine must drive
morphs by name, not by position in the list.

- **Morph memory: 116.4 MiB, from the pilot's 149.0 MiB** (measured in
  the engine). The `.glb` went from 75 MB to 61 MB.
- **That is less of a cut than expected, because the far levels were
  never the cost.** Bevy stores 48 bytes for every vertex of every target
  (position, normal and tangent differences, padded), whether the target
  moves the vertex or not. LOD0 is where the vertices are:

  | mesh (LOD0) | vertices | memory with 40 targets |
  | --- | --- | --- |
  | Head (skin, teeth, eyes, lashes) | 32,775 | 60.0 MiB |
  | Beard | 14,622 | 26.8 MiB |
  | Moustache | 11,235 | 20.6 MiB |
  | Brows | 3,858 | 7.1 MiB |

  LOD1 with its three targets is 2.0 MiB in all.
- **What would cut it further, not done because each changes more than
  this step asks:** giving each hair mesh only the targets that move it
  (brows need five, not forty: about 6 MiB saved; beard and moustache
  move with most of the mouth targets, so little there); taking facial
  hair cards from Epic's next LOD at LOD0 (half the vertices, thinner
  beard); or loading LOD0 only for characters near the camera, which is
  where the real saving is and belongs to stage 10's character loading.

## Jaw (step 3)

**The jaw is morph-only; the `jaw` joint is removed from the contract.**
The skeleton has 101 joints.

- The beard and moustache cards already follow the jaw: they carry the
  face's morph targets, each card point taking the displacement of the
  skin under it. That holds for `jaw_open`, the three other jaw targets
  and every viseme, at LOD0, and for `jaw_open` at LOD1.
- A weighted jaw joint would also carry the cards, but it would move the
  same skin a second time. In the MetaHuman rig the jaw control moves 667
  joints (lips, cheeks, chin, tongue, lower teeth), and the 40 targets are
  baked from all of them, the jaw's motion included. To use a joint, the
  12 visemes and the lip shapes would have to be baked again with the jaw
  shut, and every mouth shape would then be a joint angle and a morph
  weight kept in step. One control is simpler to drive and gives the
  rig's own result.
- Cost of the choice: a morph is a straight line, a jaw swings on an arc.
  At the full 22 degrees the chin's path is short of the arc by under
  2 mm half way. And at LOD2, which has no morphs, the mouth does not
  move; that is beyond the distance where it shows.
- Nothing can be attached to the jaw separately from the head. Nothing
  asks for that.

## Pack socket (step 4)

`BB102_Socket` is the mount of the existing BB-102 backpack scenes. It is
now a child of `spine_03`, on the surface of the upper back at the same
point as `socket_back` (which stays on `spine_04`). The fitted pack scenes
were made for the earlier MakeHuman body, so their offsets are not matched:
**packs need refitting to this body** before they sit right.

## Review lighting (step 5)

Character review renders are lit by Poly Haven's "Overcast Soil (Pure
Sky)" (CC0), 8K EXR, plus the low side sun. It is in
`assets/textures/manifest.ron` (category `hdri`), fetched by
`tools/fetch_textures`, which now takes a Poly Haven HDRI as EXR when the
map key is `hdri`, and credited in `assets/textures/CREDITS.md`. It is a
tool input, not shipped, and stays local like the other sources. 16K is
offered; 8K was taken because it only lights the scene.

The first render under it showed the skin as metal: with the texture links
gone from the `.glb`, the metallic factor fell back to glTF's default of 1.
The converter now writes 0 for every material.

## Hair patches, lips, peach fuzz and lashes (step 6)

All in the converter (`LOOK` in `blender/contract.py`, overridable per
preset under `convert.look`); nothing is done by hand.

- **Back of the head.** The pilot already used Epic's densest cards
  (LOD0), so there is no denser level to take. Instead the scalp gets an
  under-colour: skin that lies under the cards is tinted 70% towards the
  hair colour in `head_BaseColor`. "Under" is measured: seven rays leave
  each skin point around its normal and the share that meets a card
  within 12 mm is its cover; the mask is painted into the head's texture
  layout, blurred and cut off below half, so the tint stops short of the
  hairline and fades in behind it. Two things were tried first and
  dropped: taking the card roots from the atlas' root-to-tip channel
  (card corners lie on texels without coverage, where the channel holds
  nothing), and a longer reach (it stained the forehead under the fringe
  and the nape). The light patches are gone; one faint lighter streak
  remains high on the back, which is card shading, not scalp.
- **Lips.** Epic finishes the lips in its skin shader; baked, they come
  out flat and pink. The lips lie in a fixed place of the head layout
  (`LIPS_UV`). Inside it they are found by how much redder they are than
  the skin around them, their saturation is cut to 65%, a quarter of the
  surrounding skin colour is mixed in, and the mask is blurred so the
  edge fades. The fine variation of real lips still has to come from the
  normal map and the skin shader.
- **Lashes: present, cheap.** They are card geometry inside Epic's face
  mesh, kept in `Head` under the `lashes` material: 1,722 triangles at
  LOD0, 150 at LOD1, one 2048 px colour map with alpha (5.3 MiB at
  Ultra). Unreal also builds them as a strand groom
  (`Eyelashes_S_Fine`), which does not export. Six styles are installed.
- **Peach fuzz: not available.** The one installed style
  (`Peachfuzz_M_Thin`) is a strand groom with no cards, the build makes
  nothing from it, and nothing exports. Getting it as geometry would mean
  generating cards for it in the editor's groom tools, which is manual,
  and tens of thousands of triangles on the face for an effect seen only
  in close-up against the light. The cheap equivalent is a soft rim
  (sheen) term in the stage 14 skin shader: no geometry, no texture.

## Female character (step 7)

`presets/pilot_female.json`: a woman of about 30, 1.66 m (1.655 m
converted), average lean build, light skin, no makeup, dark brown hair in
a low ponytail, brows and lashes, no beard.

- **The face is one of Epic's.** The male is the creator's default face.
  A second face needs a source, and moving face landmarks by script gives
  no control over the result, so a preset may name a `base`: one of the 29
  complete characters Epic ships with the plugin
  (`/MetaHumanCharacter/Optional/Presets/`). The build copies it and then
  applies the preset on top (body, skin, makeup, hair). She is `Jelena`.
  This is also the shape the addendum asks for: faces are picked whole.
- **A base arrives dressed and made up.** The first build of her had no
  trunk and two sets of brows: Jelena brings her own outfit, hair and
  brows, and the build cuts the body away under a garment (step 10). The
  build now empties every wardrobe slot the preset does not name and
  replaces the ones it does; `makeup` in the preset switches foundation,
  eye, blush and lip makeup off. The converter refuses to pick between
  two built grooms for one slot.
- **Same contract.** 101 joints in the same order with the same parents,
  the same nine sockets on the same joints, the same body parts, the same
  40 / 3 / 0 morph names by level, the same material and texture names.
  `python tools/metahuman/run.py` builds both, one after the other.
- **Structural differences from the male:** none in the contract. What
  differs is what she does not have (no `Beard` and `Moustache` parts, no
  `beard` and `moustache` materials or maps: 13 maps instead of 15) and
  things that follow the shape: the root node carries the character's
  name, the lines between body parts fall a few triangles differently
  (`Torso` 7,764 against 7,772), and her hair is another groom (30,100
  triangles against 31,488). Her top underwear is shown, his is not.
- **Cost.** 154,634 triangles at the first level (he has 175,557),
  `.glb` 34.6 MB, textures 289.3 MiB at Ultra (72.3 / 18.1 / 4.5 below,
  by the same halving), morph targets 67.8 MiB against his 116.4: beard
  and moustache were 47 MiB of his.
- **Test presets.** A preset marked `"test": true` answers a question
  about the pipeline (steps 9 and 10). It is built by name only, its
  `.glb` stays with its raw exports under `assets/source/metahuman/`, it
  has no compress jobs and is not in the manifest.

## Shared topology (step 8): yes

`python tools/metahuman/run.py topology` (`blender/topology.py`) compares
the two characters mesh by mesh.

- **Count and order both match.** All 50 meshes of the head file (head,
  teeth, eyes, lashes and the rest, at all eight levels of detail) and all
  4 body meshes are the same in both characters: the same number of
  points, texture coordinates, corners and faces, the same corners in
  every face, the same point and texture coordinate at every corner, and
  texture coordinates that are equal to the last bit. The head at the
  first level is 24,049 points, 24,408 corners, 24,002 quads; the body is
  30,455 points, 32,334 corners, 30,408 quads. Point *i* of the male is
  point *i* of the female.
- **The half-way blend is a sensible person.** No face turns over and no
  edge collapses (the shortest edge of the 50% mesh is 0.83 of the mean of
  its two ends on the head, 0.68 on the body). The picture is
  `docs/screenshots/09d/topology_blend.png`: female, 50%, male, head above
  body. The difference is kept as one morph target,
  `assets/source/metahuman/topology/pilot_female_to_pilot_male.glb`
  (2.9 MB, local).
- **Where the order lives.** It is in the DNA files, which is where the
  test reads it (`dna.py` now reads the `geom` layer). It is *not* in the
  FBX files and therefore not in the `.glb`: Unreal's FBX export merges
  points that lie close together, so counts drift by a vertex or two with
  the shape of the character and every index after the first merge shifts.
  Nothing in the game needs the order today. Morphs are driven by name,
  garments and hair follow joints. If something later does (one set of
  morph deltas for every head, moving a garment fit from one body to
  another by point index), the converter has to take its points from the
  DNA instead of the FBX; the reader is there.
- **What it buys now.** One texture layout for every head and every body:
  a mask painted in that layout (lips, scalp, what a garment hides, see
  step 10) lands on the same place of every character. One morph list,
  one joint list, one set of sockets.

## Colour (step 9)

`test_male_tone` is `pilot_male` built again with a much darker skin (skin
picker 0.80, 0.35 instead of 0.16, 0.55) and brown eyes instead of
grey-green. `python tools/metahuman/run.py colour` (`blender/colour.py`)
compares the two; the sheet is `docs/screenshots/09d/colour_variation.png`
(columns: pilot, rebuilt dark, dark head on the pilot's tinted body).

What a change of colour changes: the head and body colour maps, the
scatter maps the converter derives from them, and the eye colour map.
Normals, `_ORM`, teeth, lashes and the hair, brow and beard cards are
identical to the bit.

- **Eye colour: a parameter, yes.** In the eye colour map only the iris
  (7% of the map, a disc of radius 0.155 around the centre) changes with
  the eye colour. One grey iris pattern put through a colour ramp gives
  the rebuilt iris to a mean of 5 steps of 255 (95% within 17), so the
  stage 14 eye shader can take one shared eye map and an iris colour (two
  colours, inner and outer, if the ramp is to be kept). A small iris
  texture per colour would do the same at about 512 px. The white of the
  eye also darkened by about 12 steps with the skin; that is a second,
  small tint.
- **One body and hands set, tinted: yes, with one mask.** The body colour
  of the dark build was predicted from the pilot's body and nothing but
  the two *heads*: a ramp per colour channel, learnt from how the head's
  skin changed. Untinted the body is 88 steps off on average; tinted it
  is 10 (95% within 27), and at the neck and on the trunk the join does
  not show. What remains is the palms, soles and nails, which stay
  lighter on dark skin than a tint of light skin makes them. One mask in
  the body layout (shared by every body, step 8) that eases the tint
  there closes that. For the range this game needs (light northern skin)
  the ramp is close to a plain multiply.
- **Not shown by this test.** It used one face at two tones. Matching a
  body to a *different* head means reading the head's skin colour from
  the neck edge of its map and building the ramp from that; the neck of
  head and body already differ a little within one character (the
  pilot's head skin averages 166, 123, 100, his body 184, 128, 111), so
  the match must be made at the seam, not on averages. That is stage 10
  or 14 work and is not done here.
- **Per sex, not per head.** Male and female bodies differ in the normal
  and `_ORM` maps as well as in colour (and she has the top underwear), so
  there is one body set per sex, tinted per head.
- **Shared files.** `teeth_BaseColor`, `teeth_Normal`, `lashes_BaseColor`
  and `eye_Normal` are byte-for-byte the same in every character built so
  far. A library of heads should keep one copy.

## Clothing (step 10)

`test_male_garment` and `test_female_garment` are the two characters
wearing Epic's one garment (`WI_DefaultGarment`, a T-shirt and shorts).
`python tools/metahuman/run.py garment` renders them:
`docs/screenshots/09d/garment.png` (male with it on, male with it on over
the uncut body, male with it removed, female with it on).

How it arrives:

- **One skinned mesh,** `built/<name>/Clothing/<name>_Outfits.fbx`, four
  levels of detail (25,258 / 7,632 / 2,082 / 1,034 triangles on the male),
  shirt and shorts as two materials, on the body's 341-joint skeleton.
- **Skinned to Epic's helper joints.** At the first level it uses 62
  joints with up to 12 influences a vertex, and 56% of its weight sits on
  52 joints the contract does not keep (`upperarm_bicep`, `thigh_fwd`,
  `clavicle_pec`, the twist correctives). The converter moves that weight
  to the nearest kept joint and keeps the four largest, exactly as it
  does for the body, so garment and body still bend together.
- **Fitted per body by Unreal.** The garment holds one fit per body shape
  (A to F) and the build picks and refits one: the male got shape A, the
  female shape B, different meshes (25,258 and 24,989 triangles). It sits
  well on both.
- **No colour map.** Each piece brings a normal map, an occlusion map, a
  mask and a stitch mask at 4096, and the look is otherwise made in
  Unreal's cloth material from shared tiling weave maps and a colour
  parameter. Nothing ready to ship as PBR maps; the test renders it in a
  flat colour.

The questions of the addendum:

- **Does the body still exist under the garment? Not in the built mesh.**
  The build cuts away every body face the garment covers: 13,424 of
  60,816 triangles at the first level (the whole trunk, the upper arms,
  the thighs). The build's separate geometry export
  (`built/Export/Geometry/<name>_Body.fbx`) is always whole.
- **Can the converter keep the whole body and list what a garment hides?
  Yes, and it does** for a preset with `outfits`: the body comes from the
  geometry export, the cut mesh is read only to learn which faces went,
  and those faces become parts of their own, `<Part>_under_LOD<n>`,
  beside `<Part>_LOD<n>`. The same set is written as a mask in the body's
  texture layout (`outfit_hidden.png`, 1024 px). That mask is identical,
  texel for texel, on the male and the female, because the layout is
  shared: **one mask per garment serves every body.** For removable
  clothing in fixed slots the mask is the form to keep: the engine adds
  up the masks of what is worn and the skin shader drops the covered
  texels. Splitting the body into ever smaller parts does not scale past
  a few garments.
- **Is hiding needed at all?** In the rest pose the whole body does not
  show through this garment (second column of the sheet). It will in
  motion, and hidden skin is also skin not shaded, so keep the mask.
- **Do male and female need separate fits? Yes.** The skeletons have the
  same joints but different proportions, and the surfaces differ; Unreal
  itself ships a fit per body shape. Two meshes per garment, one per sex.
- **What a project-made garment must match:** the contract's 101 joints
  by name, at most four influences, weights that follow the body's under
  it (copy them from the nearest body surface); modelled on that sex's
  body in its exported rest pose, in metres; three levels of detail named
  `<Garment>_LOD0..2`; materials that name their maps in `extras` like
  every other part, with tiered KTX2 beside the character textures; and
  one hidden-skin mask in the body layout. It does not need Epic's helper
  joints, cloth assets or materials.

Two things the test found on the way: the geometry export has the body's
texture coordinates one tile to the right (the converter moves them
back), and Epic's preset characters arrive already dressed, which is why
`build_character.py` now empties every wardrobe slot a preset does not
name.

## Review set and load test (step 11)

`python tools/metahuman/run.py` rebuilds both characters end to end (every
preset not marked `"test": true`); adding `review` renders the set.

- `docs/screenshots/09d/<name>/`: the nine views at 2048 px, `_plain` and
  `_sss`, under the overcast HDRI with the low side sun (step 5), for
  `pilot_male` and `pilot_female`.
- `topology_blend.png` (step 8), `colour_variation.png` (step 9),
  `garment.png` (step 10).
- `load_test_both.png`: both characters in the engine at Ultra, 1920x1080.
  `WORMWOOD_CHARACTER` now takes several characters,
  `name,x,z;name,x,z`. Nothing rejected, no missing texture.

  | | `pilot_male` | `pilot_female` |
  | --- | --- | --- |
  | triangles LOD0 / 1 / 2 | 175,557 / 39,168 / 13,466 | 154,634 / 33,124 / 10,048 |
  | textures, Ultra | 300.0 MiB (15) | 289.3 MiB |
  | morph data | 116.4 MiB | 67.8 MiB |

  The female is lighter because she has no beard or moustache: their
  cards carry the 40 targets at LOD0.
- Reconverting the male with the finished converter gives a file with the
  same joints, parts, vertex and triangle counts, morph names and material
  names as the committed one, but not the same bytes. The committed file
  was kept.

## Answers

- **Shared topology: yes.** All MetaHuman heads and bodies have the same
  vertex count and the same vertex order (compared in the DNA files, 50 of
  50 head meshes and 4 of 4 body meshes, UVs identical). One garment, one
  hair fit and one morph list serve every head. Do not compare through
  FBX: its export welds points and reorders them.
- **Eye colour by parameter: yes.** One shared grey iris pattern and a
  colour ramp reproduce the baked iris to a mean of 5 steps of 255.
- **Body tinted to the head: yes, with one exception.** One body and hands
  set per sex, tinted by a ramp taken from the head's skin, comes within a
  mean of 10 steps (88 untinted). Palms, soles and nails are off by more
  and need a mask that keeps them out of the tint. Normals and `_ORM` do
  not change with tone at all.
- **Clothing.** MetaHuman cuts the body away under a garment; the
  converter keeps the whole body and writes the hidden part as its own
  primitives plus a mask, so a garment can be taken off. Male and female
  need separate fits (same topology, different shape). A project-made
  garment must match the 101 contract joints with at most four influences
  a vertex, be fitted to that sex's body in the A-pose, and come with its
  list of hidden body faces.
- **Jaw: morph only.** The jaw joint is gone from the contract;
  `jaw_open` drives it.

## Remaining look problems

Seen in the step 11 renders. None blocks stage 10.

- **Male hair cards.** Grey-white patches at the back and sides where
  cards catch the sky, a ragged outline at the crown, a thin temple.
  Better than the pilot (step 6), not solved; it is the card groom
  itself.
- **Beard edge.** Single strands read as dark wires where the beard thins
  out on the cheek and under the lip at the closest view.
- **Female hairline.** A hard edge at the forehead and one loose wisp in
  front of the ear.
- **Eyes.** The sclera is too red at the corners on both, most on the
  female, and both stare: there is no eye-occlusion or tear-line mesh
  (dropped in 09c), so the lid casts no shadow on the eye.
- **Male brows** are thin and light against the hair.
- **Head and body tone** meet at the neck with a slight step on the male.
- **No peach fuzz** (step 6: the groom is not available to the build).
- `_plain` and `_sss` differ little in Blender; the engine's skin shading
  is still the plain PBR material.

## For stage 10

Stage 10 was written for a MakeHuman body. With the character coming from
this pipeline:

- **A `character` module, not `debug`.** Binding the tiered maps to the
  materials named in `extras` lives in `src/debug/character.rs`; it is
  needed by anything that shows a character.
- **Drive morphs by name.** Lists differ by level of detail (40 / 3 / 0)
  and by part.
- **Keep LOD0 morph data to the near character.** 116 MiB a bearded male
  is paid per distinct mesh loaded; faces at distance should load LOD1
  down only.
- **Cap the body at 4096 at Ultra,** or keep 8192 for the first-person
  body only: the two 8192 maps are 170 of the 300 MiB.
- **Share what does not vary:** teeth, lashes and eye normal maps are the
  same files for every character; body normals and `_ORM` are one set per
  sex.
- **One body set per sex, tinted per head,** with the palm, sole and nail
  mask above. Eye colour as a ramp parameter.
- **Garments per sex, with hidden-skin lists.** Hide the listed body
  primitives when a slot is filled; never ship a cut body.
- **Packs and worn gear attach to `BB102_Socket`** on `spine_03`, not to
  a MakeHuman bone name.
- **Eye height and capsule come from the character** (male 1.80 m, female
  1.66 m), not from one constant.
- **A skin and eye material** (scatter, eye shadowing) is the largest
  remaining gain in look; the `scatter` map is already exported. 09c put
  it in stage 14.
